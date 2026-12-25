use crate::service::ServerContext;
use anyhow::Result;
use arwan_shared::{ComponentKind, TftpConfig};
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::UdpSocket;
use tokio::sync::{watch, Semaphore};
use tracing::{debug, info, warn};

const OP_RRQ: u16 = 1;
const OP_DATA: u16 = 3;
const OP_ACK: u16 = 4;
const OP_ERROR: u16 = 5;
const OP_OACK: u16 = 6;

/// Pure-Rust concurrent TFTP server (UDP 69) supporting RFC 2348 `blksize`, `tsize`,
/// and RFC 7440 `windowsize` so 60 clients can pull `ipxe.efi` in milliseconds.
/// Large payloads (`boot.wim`) are served over HTTP, keeping TFTP strictly for the small stage-1 binary.
pub async fn run_tftp_server(
    ctx: Arc<ServerContext>,
    mut shutdown_rx: watch::Receiver<bool>,
) -> Result<()> {
    let tftp_cfg = ctx.config.read().tftp.clone();
    std::fs::create_dir_all(&tftp_cfg.root_dir)?;

    let bind_addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, tftp_cfg.bind_port);
    let socket = UdpSocket::bind(bind_addr).await?;
    info!(
        %bind_addr,
        root = %tftp_cfg.root_dir.display(),
        blksize = tftp_cfg.default_blksize,
        windowsize = tftp_cfg.default_windowsize,
        "TFTP boot server listening"
    );

    let sem = Arc::new(Semaphore::new(tftp_cfg.max_concurrent_transfers.max(64)));
    let metrics = Arc::clone(ctx.metrics.get(&ComponentKind::Tftp).expect("tftp metrics"));
    let mut buf = vec![0u8; 1500];

    loop {
        tokio::select! {
            _ = shutdown_rx.changed() => {
                info!("TFTP server stopping");
                break;
            }
            res = socket.recv_from(&mut buf) => {
                let (len, peer) = res?;
                if len < 4 {
                    continue;
                }
                let opcode = u16::from_be_bytes([buf[0], buf[1]]);
                if opcode != OP_RRQ {
                    continue;
                }
                let req = buf[2..len].to_vec();
                let permit = match sem.clone().try_acquire_owned() {
                    Ok(p) => p,
                    Err(_) => {
                        warn!(%peer, "TFTP concurrency limit reached");
                        continue;
                    }
                };
                let cfg = tftp_cfg.clone();
                let m = Arc::clone(&metrics);
                tokio::spawn(async move {
                    let _permit = permit;
                    m.active_connections.fetch_add(1, Ordering::Relaxed);
                    m.total_requests.fetch_add(1, Ordering::Relaxed);
                    if let Err(err) = serve_rrq(peer, &req, &cfg).await {
                        debug!(%peer, "TFTP transfer error: {:#}", err);
                    }
                    m.active_connections.fetch_sub(1, Ordering::Relaxed);
                });
            }
        }
    }
    Ok(())
}

fn sanitize_relative_path(root: &Path, filename: &str) -> Option<PathBuf> {
    let cleaned = filename.trim_start_matches('/').replace('\\', "/");
    let rel = Path::new(&cleaned);
    let mut safe = PathBuf::from(root);
    for comp in rel.components() {
        match comp {
            Component::Normal(seg) => safe.push(seg),
            _ => return None,
        }
    }
    Some(safe)
}

fn parse_rrq_fields(payload: &[u8]) -> Option<(String, HashMap<String, String>)> {
    let parts: Vec<&[u8]> = payload.split(|&b| b == 0).collect();
    if parts.len() < 2 {
        return None;
    }
    let filename = String::from_utf8_lossy(parts[0]).to_string();
    let mut options = HashMap::new();
    let mut idx = 2;
    while idx + 1 < parts.len() {
        if parts[idx].is_empty() {
            break;
        }
        let k = String::from_utf8_lossy(parts[idx]).to_ascii_lowercase();
        let v = String::from_utf8_lossy(parts[idx + 1]).to_string();
        options.insert(k, v);
        idx += 2;
    }
    Some((filename, options))
}

async fn serve_rrq(peer: SocketAddr, req: &[u8], cfg: &TftpConfig) -> Result<()> {
    let transfer_sock = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)).await?;
    transfer_sock.connect(peer).await?;

    let (filename, opts) = match parse_rrq_fields(req) {
        Some(parsed) => parsed,
        None => {
            send_error(&transfer_sock, 4, "Malformed RRQ").await?;
            return Ok(());
        }
    };

    let path = match sanitize_relative_path(&cfg.root_dir, &filename) {
        Some(p) if p.is_file() => p,
        _ => {
            send_error(&transfer_sock, 1, "File not found").await?;
            return Ok(());
        }
    };

    let data = tokio::fs::read(&path).await?;
    let mut blksize: usize = 512;
    let mut windowsize: usize = 1;
    let mut oack_pairs: Vec<(String, String)> = Vec::new();

    if let Some(req_blk) = opts.get("blksize").and_then(|v| v.parse::<u16>().ok()) {
        let negotiated = req_blk.clamp(512, cfg.max_blksize.max(512));
        blksize = negotiated as usize;
        oack_pairs.push(("blksize".into(), negotiated.to_string()));
    }
    if opts.contains_key("tsize") {
        oack_pairs.push(("tsize".into(), data.len().to_string()));
    }
    if let Some(req_win) = opts.get("windowsize").and_then(|v| v.parse::<u16>().ok()) {
        let negotiated = req_win.clamp(1, cfg.default_windowsize.max(1));
        windowsize = negotiated as usize;
        oack_pairs.push(("windowsize".into(), negotiated.to_string()));
    }

    if !oack_pairs.is_empty() {
        let mut pkt = Vec::with_capacity(64);
        pkt.extend_from_slice(&OP_OACK.to_be_bytes());
        for (k, v) in oack_pairs {
            pkt.extend_from_slice(k.as_bytes());
            pkt.push(0);
            pkt.extend_from_slice(v.as_bytes());
            pkt.push(0);
        }
        transfer_sock.send(&pkt).await?;
        wait_for_ack(&transfer_sock, 0).await?;
    }

    let total_blocks = (data.len() / blksize) + 1;
    let mut block_idx: usize = 0;

    while block_idx < total_blocks {
        let window_end = (block_idx + windowsize).min(total_blocks);
        let mut retries = 0u8;

        loop {
            for b in block_idx..window_end {
                let block_num = ((b + 1) & 0xFFFF) as u16;
                let offset = b * blksize;
                let end = (offset + blksize).min(data.len());
                let slice = if offset < data.len() {
                    &data[offset..end]
                } else {
                    &[]
                };

                let mut pkt = Vec::with_capacity(4 + slice.len());
                pkt.extend_from_slice(&OP_DATA.to_be_bytes());
                pkt.extend_from_slice(&block_num.to_be_bytes());
                pkt.extend_from_slice(slice);
                transfer_sock.send(&pkt).await?;
            }

            let expected_ack = (window_end & 0xFFFF) as u16;
            match wait_for_ack(&transfer_sock, expected_ack).await {
                Ok(_) => break,
                Err(_) if retries < 5 => {
                    retries += 1;
                }
                Err(err) => return Err(err),
            }
        }
        block_idx = window_end;
    }

    Ok(())
}

async fn wait_for_ack(sock: &UdpSocket, expected_block: u16) -> Result<()> {
    let mut ack_buf = [0u8; 64];
    let n = tokio::time::timeout(Duration::from_secs(3), sock.recv(&mut ack_buf)).await??;
    if n >= 4 {
        let op = u16::from_be_bytes([ack_buf[0], ack_buf[1]]);
        let blk = u16::from_be_bytes([ack_buf[2], ack_buf[3]]);
        if op == OP_ACK && blk == expected_block {
            return Ok(());
        }
    }
    anyhow::bail!("Unexpected or missing TFTP ACK for block {}", expected_block)
}

async fn send_error(sock: &UdpSocket, code: u16, msg: &str) -> Result<()> {
    let mut pkt = Vec::with_capacity(5 + msg.len());
    pkt.extend_from_slice(&OP_ERROR.to_be_bytes());
    pkt.extend_from_slice(&code.to_be_bytes());
    pkt.extend_from_slice(msg.as_bytes());
    pkt.push(0);
    sock.send(&pkt).await?;
    Ok(())
}
