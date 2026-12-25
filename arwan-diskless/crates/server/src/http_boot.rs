use crate::service::ServerContext;
use anyhow::Result;
use arwan_shared::{BootStage, ComponentKind};
use parking_lot::RwLock;
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tracing::{debug, info};

/// Pure-Rust HTTP/1.1 boot payload server (zero web UI; serves strictly iPXE scripts,
/// wimboot, BCD, boot.sdi, and RAM-cached boot.wim for 60 concurrent clients).
pub async fn run_http_boot_server(
    ctx: Arc<ServerContext>,
    mut shutdown_rx: watch::Receiver<bool>,
) -> Result<()> {
    let (bind_ip, http_cfg) = {
        let cfg = ctx.config.read();
        (cfg.server.bind_ip, cfg.http_boot.clone())
    };
    std::fs::create_dir_all(&http_cfg.boot_assets_dir)?;

    let bind_addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, http_cfg.bind_port);
    let listener = TcpListener::bind(bind_addr).await?;
    let ram_cache: Arc<RwLock<HashMap<PathBuf, Arc<Vec<u8>>>>> =
        Arc::new(RwLock::new(HashMap::new()));
    let metrics = Arc::clone(
        ctx.metrics
            .get(&ComponentKind::HttpBoot)
            .expect("http_boot metrics"),
    );

    info!(
        %bind_addr,
        assets = %http_cfg.boot_assets_dir.display(),
        ram_cache = http_cfg.ram_cache_boot_wim,
        "HTTP/iPXE boot payload server listening"
    );

    loop {
        tokio::select! {
            _ = shutdown_rx.changed() => {
                info!("HTTP boot server stopping");
                break;
            }
            res = listener.accept() => {
                let (stream, peer) = res?;
                let ctx_clone = Arc::clone(&ctx);
                let cache_clone = Arc::clone(&ram_cache);
                let m = Arc::clone(&metrics);
                let assets_dir = http_cfg.boot_assets_dir.clone();
                let use_ram_cache = http_cfg.ram_cache_boot_wim;

                tokio::spawn(async move {
                    m.active_connections.fetch_add(1, Ordering::Relaxed);
                    m.total_requests.fetch_add(1, Ordering::Relaxed);
                    if let Err(err) = handle_http_boot_conn(
                        stream,
                        bind_ip,
                        &assets_dir,
                        use_ram_cache,
                        &cache_clone,
                        &ctx_clone,
                    )
                    .await
                    {
                        debug!(%peer, "HTTP boot connection ended: {:#}", err);
                    }
                    m.active_connections.fetch_sub(1, Ordering::Relaxed);
                });
            }
        }
    }
    Ok(())
}

async fn handle_http_boot_conn(
    mut stream: TcpStream,
    server_ip: Ipv4Addr,
    assets_dir: &Path,
    use_ram_cache: bool,
    ram_cache: &RwLock<HashMap<PathBuf, Arc<Vec<u8>>>>,
    ctx: &ServerContext,
) -> Result<()> {
    let mut header_buf = [0u8; 4096];
    let n = stream.read(&mut header_buf).await?;
    if n == 0 {
        return Ok(());
    }
    let req_text = String::from_utf8_lossy(&header_buf[..n]);
    let first_line = req_text.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_target = parts.next().unwrap_or("/");

    if method != "GET" && method != "HEAD" {
        write_response(&mut stream, "405 Method Not Allowed", "text/plain", b"Method Not Allowed", method == "HEAD").await?;
        return Ok(());
    }

    let (path_part, query_part) = raw_target.split_once('?').unwrap_or((raw_target, ""));
    let mac = extract_query_param(query_part, "mac").unwrap_or_else(|| "00:00:00:00:00:00".into());

    if path_part == "/boot.ipxe" {
        let (http_port, iscsi_port, iqn) = {
            let cfg = ctx.config.read();
            let http_port = cfg.http_boot.bind_port;
            let iscsi_port = cfg.iscsi.bind_port;
            let iqn = format!(
                "{}:client-{}",
                cfg.iscsi.target_iqn_prefix,
                mac.replace(':', "").to_ascii_lowercase()
            );
            (http_port, iscsi_port, iqn)
        };

        ctx.registry.update_stage_only(&mac, BootStage::HttpWinPe);

        // Two-mode UEFI boot script:
        // Primary path uses HTTP wimboot + boot.wim with pre-configured Windows iSCSI Initiator
        // to preserve UEFI Secure Boot + TPM 2.0 + HVCI for Windows 11 & Riot Vanguard.
        // Fallback option supports direct iPXE sanboot to the client's dedicated target IQN.
        let script = format!(
            "#!ipxe\n\
             set server-ip {server_ip}\n\
             set boot-url http://{server_ip}:{http_port}\n\
             set initiator-iqn iqn.2026-01.id.arwandiskless:initiator-{mac_slug}\n\
             set keep-san 1\n\
             echo Arwan Diskless UEFI Boot — MAC {mac}\n\
             echo Target IQN: {iqn} (LUN 0 Master RO + LUN 1 Volatile Write-Back)\n\
             kernel ${{boot-url}}/wimboot gui\n\
             initrd --name BCD ${{boot-url}}/boot/BCD BCD\n\
             initrd --name boot.sdi ${{boot-url}}/boot/boot.sdi boot.sdi\n\
             initrd --name boot.wim ${{boot-url}}/sources/boot.wim boot.wim\n\
             boot || sanboot iscsi:{server_ip}::{iscsi_port}:0:{iqn}\n",
            mac_slug = mac.replace(':', "").to_ascii_lowercase()
        );

        write_response(
            &mut stream,
            "200 OK",
            "text/plain; charset=utf-8",
            script.as_bytes(),
            method == "HEAD",
        )
        .await?;
        return Ok(());
    }

    let safe_path = match resolve_safe_asset(assets_dir, path_part) {
        Some(p) if p.is_file() => p,
        _ => {
            write_response(&mut stream, "404 Not Found", "text/plain", b"Boot asset not found", method == "HEAD").await?;
            return Ok(());
        }
    };

    let bytes = if use_ram_cache {
        let cached = ram_cache.read().get(&safe_path).cloned();
        if let Some(hit) = cached {
            hit
        } else {
            let loaded = Arc::new(tokio::fs::read(&safe_path).await?);
            ram_cache.write().insert(safe_path.clone(), Arc::clone(&loaded));
            loaded
        }
    } else {
        Arc::new(tokio::fs::read(&safe_path).await?)
    };

    write_response(
        &mut stream,
        "200 OK",
        "application/octet-stream",
        &bytes,
        method == "HEAD",
    )
    .await?;
    Ok(())
}

async fn write_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
    head_only: bool,
) -> Result<()> {
    let header = format!(
        "HTTP/1.1 {status}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Accept-Ranges: bytes\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes()).await?;
    if !head_only {
        stream.write_all(body).await?;
    }
    stream.flush().await?;
    Ok(())
}

fn extract_query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key && !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}

fn resolve_safe_asset(root: &Path, uri_path: &str) -> Option<PathBuf> {
    let trimmed = uri_path.trim_start_matches('/');
    let mut out = PathBuf::from(root);
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(s) => out.push(s),
            _ => return None,
        }
    }
    Some(out)
}
