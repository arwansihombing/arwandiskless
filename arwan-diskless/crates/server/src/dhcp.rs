use crate::service::ServerContext;
use anyhow::Result;
use arwan_shared::{BootStage, ComponentKind, DhcpConfig, DhcpMode};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tokio::net::UdpSocket;
use tokio::sync::{watch, Semaphore};
use tracing::{debug, info, warn};

const DHCP_MAGIC_COOKIE: [u8; 4] = [99, 130, 83, 99];
const DHCP_DISCOVER: u8 = 1;
const DHCP_OFFER: u8 = 2;
const DHCP_REQUEST: u8 = 3;
const DHCP_ACK: u8 = 5;

struct LeaseTable {
    mac_to_ip: HashMap<String, Ipv4Addr>,
    next_host_octet: u32,
    start_u32: u32,
    end_u32: u32,
}

impl LeaseTable {
    fn new(start: Ipv4Addr, end: Ipv4Addr) -> Self {
        let s = u32::from(start);
        let e = u32::from(end).max(s);
        Self {
            mac_to_ip: HashMap::new(),
            next_host_octet: s,
            start_u32: s,
            end_u32: e,
        }
    }

    fn allocate(&mut self, mac: &str) -> Ipv4Addr {
        if let Some(ip) = self.mac_to_ip.get(mac) {
            return *ip;
        }
        let ip = Ipv4Addr::from(self.next_host_octet);
        self.next_host_octet = if self.next_host_octet >= self.end_u32 {
            self.start_u32
        } else {
            self.next_host_octet + 1
        };
        self.mac_to_ip.insert(mac.to_string(), ip);
        ip
    }
}

/// Pure-Rust DHCP/ProxyDHCP server built for 60+ concurrent PXE boot storms.
/// Dispatches packets into a bounded parallel worker semaphore so a single slow
/// socket write never stalls other clients booting simultaneously.
pub async fn run_dhcp_server(
    ctx: Arc<ServerContext>,
    mut shutdown_rx: watch::Receiver<bool>,
) -> Result<()> {
    let (bind_ip, dhcp_cfg) = {
        let cfg = ctx.config.read();
        (cfg.server.bind_ip, cfg.dhcp.clone())
    };
    let bind_addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, dhcp_cfg.bind_port);
    let socket = Arc::new(UdpSocket::bind(bind_addr).await?);
    socket.set_broadcast(true)?;

    info!(
        %bind_addr,
        mode = ?dhcp_cfg.mode,
        workers = dhcp_cfg.worker_concurrency,
        "DHCP PXE boot server listening"
    );

    let leases = Arc::new(Mutex::new(LeaseTable::new(
        dhcp_cfg.pool_start,
        dhcp_cfg.pool_end,
    )));
    let sem = Arc::new(Semaphore::new(dhcp_cfg.worker_concurrency.max(64)));
    let metrics = Arc::clone(ctx.metrics.get(&ComponentKind::Dhcp).expect("dhcp metrics"));

    let mut recv_buf = vec![0u8; 1500];
    loop {
        tokio::select! {
            _ = shutdown_rx.changed() => {
                info!("DHCP server stopping");
                break;
            }
            res = socket.recv_from(&mut recv_buf) => {
                let (len, peer) = res?;
                if len < 240 {
                    continue;
                }
                let packet = recv_buf[..len].to_vec();
                let permit = match sem.clone().try_acquire_owned() {
                    Ok(p) => p,
                    Err(_) => {
                        warn!("DHCP worker semaphore saturated during boot storm");
                        continue;
                    }
                };

                let sock = Arc::clone(&socket);
                let leases_ref = Arc::clone(&leases);
                let cfg_clone = dhcp_cfg.clone();
                let ctx_clone = Arc::clone(&ctx);
                let m = Arc::clone(&metrics);

                tokio::spawn(async move {
                    let _permit = permit;
                    m.active_connections.fetch_add(1, Ordering::Relaxed);
                    m.total_requests.fetch_add(1, Ordering::Relaxed);
                    if let Err(err) = handle_dhcp_packet(
                        &sock,
                        &packet,
                        peer,
                        bind_ip,
                        &cfg_clone,
                        &leases_ref,
                        &ctx_clone,
                    )
                    .await
                    {
                        debug!("Ignored/failed DHCP packet from {}: {}", peer, err);
                    }
                    m.active_connections.fetch_sub(1, Ordering::Relaxed);
                });
            }
        }
    }
    Ok(())
}

async fn handle_dhcp_packet(
    socket: &UdpSocket,
    pkt: &[u8],
    _peer: SocketAddr,
    server_ip: Ipv4Addr,
    cfg: &DhcpConfig,
    leases: &Mutex<LeaseTable>,
    ctx: &ServerContext,
) -> Result<()> {
    // Only BOOTREQUEST (op == 1) with valid RFC 2131 magic cookie.
    if pkt[0] != 1 || pkt[236..240] != DHCP_MAGIC_COOKIE {
        return Ok(());
    }

    let xid = &pkt[4..8];
    let flags = &pkt[10..12];
    let chaddr = &pkt[28..34];
    let mac = format!(
        "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
        chaddr[0], chaddr[1], chaddr[2], chaddr[3], chaddr[4], chaddr[5]
    );

    let (msg_type, is_ipxe, client_arch) = parse_dhcp_options(&pkt[240..]);
    let reply_type = match msg_type {
        Some(DHCP_DISCOVER) => DHCP_OFFER,
        Some(DHCP_REQUEST) => DHCP_ACK,
        _ => return Ok(()),
    };

    let assigned_ip = match cfg.mode {
        DhcpMode::Authoritative => leases.lock().allocate(&mac),
        DhcpMode::Proxy => Ipv4Addr::UNSPECIFIED,
    };

    // Volatile write-back guarantee: on fresh PXE DISCOVER (firmware reboot),
    // immediately reset any stale client write-back delta.
    if msg_type == Some(DHCP_DISCOVER) && !is_ipxe {
        if ctx.config.read().writeback.reset_on_pxe_discover {
            if let Err(err) = ctx.writeback.reset_client(&mac) {
                warn!(%mac, "Failed resetting write-back on PXE DISCOVER: {:#}", err);
            } else {
                ctx.registry.record_writeback_reset(&mac);
                ctx.push_log(
                    "INFO",
                    "writeback",
                    format!("Volatile write-back discarded for rebooting client {}", mac),
                );
            }
        }
        ctx.registry.upsert_stage(&mac, assigned_ip, BootStage::DhcpDiscover);
    }

    // Two-stage UEFI PXE -> iPXE -> HTTP script chainloading:
    // Stage 1: UEFI PXE firmware (Arch 0x0007/0x0009) receives TFTP bootfile `ipxe.efi`.
    // Stage 2: iPXE itself sends DHCP with Option 77 ("iPXE") and receives HTTP boot script URL.
    let bootfile = if is_ipxe {
        format!("{}?mac={}", cfg.ipxe_script_url, mac)
    } else {
        let _ = client_arch; // UEFI x64 enforced for Windows 11 + Vanguard Secure Boot
        cfg.uefi_ipxe_bootfile.clone()
    };

    let reply = build_dhcp_reply(
        reply_type,
        xid,
        flags,
        chaddr,
        assigned_ip,
        server_ip,
        cfg,
        &bootfile,
    );

    let dest = SocketAddrV4::new(Ipv4Addr::BROADCAST, 68);
    socket.send_to(&reply, dest).await?;
    Ok(())
}

fn parse_dhcp_options(opts: &[u8]) -> (Option<u8>, bool, Option<u16>) {
    let mut i = 0;
    let mut msg_type = None;
    let mut is_ipxe = false;
    let mut arch = None;

    while i < opts.len() {
        let code = opts[i];
        if code == 255 {
            break;
        }
        if code == 0 {
            i += 1;
            continue;
        }
        if i + 1 >= opts.len() {
            break;
        }
        let len = opts[i + 1] as usize;
        let start = i + 2;
        let end = (start + len).min(opts.len());
        let val = &opts[start..end];

        match code {
            53 if !val.is_empty() => msg_type = Some(val[0]),
            77 if val == b"iPXE" => is_ipxe = true,
            93 if val.len() >= 2 => arch = Some(u16::from_be_bytes([val[0], val[1]])),
            _ => {}
        }
        i = end;
    }

    (msg_type, is_ipxe, arch)
}

#[allow(clippy::too_many_arguments)]
fn build_dhcp_reply(
    reply_type: u8,
    xid: &[u8],
    flags: &[u8],
    chaddr: &[u8],
    yiaddr: Ipv4Addr,
    siaddr: Ipv4Addr,
    cfg: &DhcpConfig,
    bootfile: &str,
) -> Vec<u8> {
    let mut out = vec![0u8; 300];
    out[0] = 2; // BOOTREPLY
    out[1] = 1; // Ethernet
    out[2] = 6; // MAC len
    out[4..8].copy_from_slice(xid);
    out[10..12].copy_from_slice(flags);
    out[16..20].copy_from_slice(&yiaddr.octets());
    out[20..24].copy_from_slice(&siaddr.octets()); // next-server (siaddr)
    out[28..34].copy_from_slice(chaddr);

    // Boot file name field (bytes 108..236)
    let bf_bytes = bootfile.as_bytes();
    let copy_len = bf_bytes.len().min(127);
    out[108..108 + copy_len].copy_from_slice(&bf_bytes[..copy_len]);

    out[236..240].copy_from_slice(&DHCP_MAGIC_COOKIE);

    let mut o = Vec::with_capacity(128);
    // Option 53: Message Type
    o.extend_from_slice(&[53, 1, reply_type]);
    // Option 54: Server Identifier
    o.extend_from_slice(&[54, 4]);
    o.extend_from_slice(&siaddr.octets());

    if cfg.mode == DhcpMode::Authoritative {
        // Option 51: Lease Time
        o.extend_from_slice(&[51, 4]);
        o.extend_from_slice(&cfg.lease_seconds.to_be_bytes());
        // Option 1: Subnet Mask
        o.extend_from_slice(&[1, 4]);
        o.extend_from_slice(&cfg.subnet_mask.octets());
        // Option 3: Router
        o.extend_from_slice(&[3, 4]);
        o.extend_from_slice(&cfg.gateway.octets());
        // Option 6: DNS
        o.extend_from_slice(&[6, 4]);
        o.extend_from_slice(&cfg.dns_server.octets());
    } else {
        // Option 60: PXEClient for ProxyDHCP
        let tag = b"PXEClient";
        o.push(60);
        o.push(tag.len() as u8);
        o.extend_from_slice(tag);
    }

    // Option 66: TFTP Server Name (next-server)
    let server_str = siaddr.to_string();
    o.push(66);
    o.push(server_str.len() as u8);
    o.extend_from_slice(server_str.as_bytes());

    // Option 67: Bootfile Name
    let bf_opt_len = bf_bytes.len().min(255);
    o.push(67);
    o.push(bf_opt_len as u8);
    o.extend_from_slice(&bf_bytes[..bf_opt_len]);

    // End option
    o.push(255);

    out.truncate(240);
    out.extend_from_slice(&o);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ipxe_option_and_arch() {
        let opts = [
            53, 1, DHCP_DISCOVER, // DHCPDISCOVER
            77, 4, b'i', b'P', b'X', b'E', // User Class = iPXE
            93, 2, 0x00, 0x07, // UEFI x64
            255,
        ];
        let (mt, ipxe, arch) = parse_dhcp_options(&opts);
        assert_eq!(mt, Some(DHCP_DISCOVER));
        assert!(ipxe);
        assert_eq!(arch, Some(7));
    }
}
