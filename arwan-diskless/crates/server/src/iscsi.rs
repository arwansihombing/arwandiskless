use crate::service::ServerContext;
use anyhow::{bail, Result};
use arwan_shared::{BootStage, ComponentKind};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{watch, Semaphore};
use tracing::{debug, info, warn};

const BHS_LEN: usize = 48;

// iSCSI Request Opcodes (RFC 7143)
const OP_NOP_OUT: u8 = 0x00;
const OP_SCSI_CMD: u8 = 0x01;
const OP_LOGIN_REQ: u8 = 0x03;
const OP_TEXT_REQ: u8 = 0x04;
const OP_LOGOUT_REQ: u8 = 0x06;

// iSCSI Response Opcodes (RFC 7143)
const OP_NOP_IN: u8 = 0x20;
const OP_SCSI_RESP: u8 = 0x21;
const OP_LOGIN_RESP: u8 = 0x23;
const OP_TEXT_RESP: u8 = 0x24;
const OP_SCSI_DATA_IN: u8 = 0x25;
const OP_LOGOUT_RESP: u8 = 0x26;

// SCSI Primary / Block Commands (SPC-4 / SBC-3)
const SCSI_TEST_UNIT_READY: u8 = 0x00;
const SCSI_INQUIRY: u8 = 0x12;
const SCSI_MODE_SENSE_6: u8 = 0x1A;
const SCSI_READ_CAPACITY_10: u8 = 0x25;
const SCSI_READ_10: u8 = 0x28;
const SCSI_WRITE_10: u8 = 0x2A;
const SCSI_SYNC_CACHE_10: u8 = 0x35;
const SCSI_READ_16: u8 = 0x88;
const SCSI_WRITE_16: u8 = 0x8A;
const SCSI_SERVICE_ACTION_IN_16: u8 = 0x9E; // READ CAPACITY (16)
const SCSI_REPORT_LUNS: u8 = 0xA0;

const SECTOR_SIZE: u64 = 512;

/// Pure-Rust RFC 7143 iSCSI Target (TCP 3260) designed for Windows native iSCSI Initiator.
/// Zero custom kernel drivers required on clients.
/// Exports multi-LUN per client session:
///   - LUN 0: Read-only Master Windows 11 Image overlaid with volatile per-client write-back
///   - LUN 1: Dedicated volatile Write-Back scratch LUN (cleared automatically on disconnect/reboot)
pub async fn run_iscsi_target(
    ctx: Arc<ServerContext>,
    mut shutdown_rx: watch::Receiver<bool>,
) -> Result<()> {
    let iscsi_cfg = ctx.config.read().iscsi.clone();
    let bind_addr = SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, iscsi_cfg.bind_port);
    let listener = TcpListener::bind(bind_addr).await?;
    let sem = Arc::new(Semaphore::new(iscsi_cfg.max_sessions.max(64)));
    let metrics = Arc::clone(ctx.metrics.get(&ComponentKind::Iscsi).expect("iscsi metrics"));

    info!(
        %bind_addr,
        iqn_prefix = %iscsi_cfg.target_iqn_prefix,
        max_sessions = iscsi_cfg.max_sessions,
        "Pure-Rust iSCSI Target listening (multi-LUN: LUN 0 Master + LUN 1 Volatile Write-back)"
    );

    loop {
        tokio::select! {
            _ = shutdown_rx.changed() => {
                info!("iSCSI Target stopping");
                break;
            }
            res = listener.accept() => {
                let (stream, peer) = res?;
                let _ = stream.set_nodelay(true);
                let permit = match sem.clone().try_acquire_owned() {
                    Ok(p) => p,
                    Err(_) => {
                        warn!(%peer, "iSCSI max_sessions limit reached");
                        continue;
                    }
                };
                let ctx_clone = Arc::clone(&ctx);
                let m = Arc::clone(&metrics);
                tokio::spawn(async move {
                    let _permit = permit;
                    m.active_connections.fetch_add(1, Ordering::Relaxed);
                    let mut session = IscsiSession::new(peer, Arc::clone(&ctx_clone));
                    if let Err(err) = session.run(stream, &m).await {
                        debug!(%peer, "iSCSI session closed: {:#}", err);
                    }
                    session.on_disconnect();
                    m.active_connections.fetch_sub(1, Ordering::Relaxed);
                });
            }
        }
    }
    Ok(())
}

struct IscsiSession {
    peer: SocketAddr,
    ctx: Arc<ServerContext>,
    client_key: String,
    stat_sn: u32,
    exp_cmd_sn: u32,
    max_cmd_sn: u32,
    tsih: u16,
}

impl IscsiSession {
    fn new(peer: SocketAddr, ctx: Arc<ServerContext>) -> Self {
        Self {
            peer,
            ctx,
            client_key: peer.ip().to_string(),
            stat_sn: 0,
            exp_cmd_sn: 0,
            max_cmd_sn: 64,
            tsih: 1,
        }
    }

    fn on_disconnect(&self) {
        self.ctx.registry.set_iscsi_active(&self.client_key, false);
        if self.ctx.config.read().writeback.reset_on_disconnect {
            if let Err(err) = self.ctx.writeback.reset_client(&self.client_key) {
                warn!(client = %self.client_key, "Failed resetting write-back on disconnect: {:#}", err);
            } else {
                self.ctx.registry.record_writeback_reset(&self.client_key);
                self.ctx.push_log(
                    "INFO",
                    "iscsi-target",
                    format!(
                        "iSCSI session closed for {} — volatile write-back discarded.",
                        self.client_key
                    ),
                );
            }
        }
    }

    async fn run(
        &mut self,
        mut stream: TcpStream,
        metrics: &crate::service::ComponentMetrics,
    ) -> Result<()> {
        let mut bhs = [0u8; BHS_LEN];
        loop {
            match stream.read_exact(&mut bhs).await {
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(()),
                Err(e) => return Err(e.into()),
            }

            metrics.total_requests.fetch_add(1, Ordering::Relaxed);
            let opcode = bhs[0] & 0x3F;
            let data_seg_len =
                ((bhs[5] as usize) << 16) | ((bhs[6] as usize) << 8) | (bhs[7] as usize);
            let padded_len = (data_seg_len + 3) & !3;

            let mut data = vec![0u8; padded_len];
            if padded_len > 0 {
                stream.read_exact(&mut data).await?;
            }
            data.truncate(data_seg_len);

            let itt = u32::from_be_bytes([bhs[16], bhs[17], bhs[18], bhs[19]]);
            let cmd_sn = u32::from_be_bytes([bhs[24], bhs[25], bhs[26], bhs[27]]);
            if cmd_sn >= self.exp_cmd_sn {
                self.exp_cmd_sn = cmd_sn.wrapping_add(1);
                self.max_cmd_sn = self.exp_cmd_sn.wrapping_add(64);
            }

            match opcode {
                OP_LOGIN_REQ => self.handle_login(&mut stream, &bhs, itt, &data).await?,
                OP_TEXT_REQ => self.handle_text(&mut stream, itt, &data).await?,
                OP_NOP_OUT => self.handle_nop(&mut stream, &bhs, itt).await?,
                OP_SCSI_CMD => self.handle_scsi_cmd(&mut stream, &bhs, itt, &data).await?,
                OP_LOGOUT_REQ => {
                    self.handle_logout(&mut stream, itt).await?;
                    return Ok(());
                }
                other => {
                    warn!(peer = %self.peer, opcode = other, "Unsupported iSCSI opcode");
                    bail!("Unsupported iSCSI opcode 0x{:02X}", other);
                }
            }
        }
    }

    async fn handle_login(
        &mut self,
        stream: &mut TcpStream,
        req_bhs: &[u8; BHS_LEN],
        itt: u32,
        data: &[u8],
    ) -> Result<()> {
        let params = parse_kv_pairs(data);
        if let Some(target_name) = params.get("TargetName") {
            if let Some(slug) = target_name.rsplit("client-").next() {
                if !slug.is_empty() {
                    self.client_key = slug.to_string();
                }
            }
        } else if let Some(init_name) = params.get("InitiatorName") {
            self.client_key = init_name.clone();
        }

        let transit = (req_bhs[1] & 0x80) != 0;
        let csg = (req_bhs[1] >> 2) & 0x03;
        let nsg = req_bhs[1] & 0x03;
        let next_flags = if transit {
            0x80 | (csg << 2) | nsg
        } else {
            csg << 2
        };

        let cfg = self.ctx.config.read().iscsi.clone();
        let mut resp_kv = Vec::new();
        if csg == 0 {
            resp_kv.push("AuthMethod=None".to_string());
        } else {
            resp_kv.push("HeaderDigest=None".to_string());
            resp_kv.push("DataDigest=None".to_string());
            resp_kv.push(format!(
                "MaxRecvDataSegmentLength={}",
                cfg.max_recv_data_segment_length
            ));
            resp_kv.push(format!("FirstBurstLength={}", cfg.first_burst_length));
            resp_kv.push(format!("MaxBurstLength={}", cfg.max_burst_length));
            resp_kv.push("InitialR2T=No".to_string());
            resp_kv.push("ImmediateData=Yes".to_string());
            resp_kv.push("MaxConnections=1".to_string());
            resp_kv.push("DataPDUInOrder=Yes".to_string());
            resp_kv.push("DataSequenceInOrder=Yes".to_string());
            resp_kv.push("ErrorRecoveryLevel=0".to_string());
        }
        let payload = encode_kv_pairs(&resp_kv);

        let mut resp = [0u8; BHS_LEN];
        resp[0] = OP_LOGIN_RESP;
        resp[1] = next_flags;
        write_data_seg_len(&mut resp, payload.len());
        resp[8..14].copy_from_slice(&req_bhs[8..14]); // ISID echo
        if transit && nsg == 3 {
            resp[14..16].copy_from_slice(&self.tsih.to_be_bytes());
            self.ctx.registry.set_iscsi_active(&self.client_key, true);
            self.ctx
                .registry
                .update_stage_only(&self.client_key, BootStage::IscsiMounted);
        }
        resp[16..20].copy_from_slice(&itt.to_be_bytes());
        self.write_sn(&mut resp);
        send_pdu(stream, &resp, &payload).await
    }

    async fn handle_text(
        &mut self,
        stream: &mut TcpStream,
        itt: u32,
        data: &[u8],
    ) -> Result<()> {
        let params = parse_kv_pairs(data);
        let (bind_ip, port, prefix) = {
            let cfg = self.ctx.config.read();
            (
                cfg.server.bind_ip,
                cfg.iscsi.bind_port,
                cfg.iscsi.target_iqn_prefix.clone(),
            )
        };

        let mut kv = Vec::new();
        if params.get("SendTargets").map(String::as_str) == Some("All") {
            let target_iqn = format!("{}:master", prefix);
            kv.push(format!("TargetName={}", target_iqn));
            kv.push(format!("TargetAddress={}:{},1", bind_ip, port));
        }
        let payload = encode_kv_pairs(&kv);

        let mut resp = [0u8; BHS_LEN];
        resp[0] = OP_TEXT_RESP;
        resp[1] = 0x80; // Final bit
        write_data_seg_len(&mut resp, payload.len());
        resp[16..20].copy_from_slice(&itt.to_be_bytes());
        resp[20..24].copy_from_slice(&0xFFFF_FFFFu32.to_be_bytes()); // TTT
        self.write_sn(&mut resp);
        send_pdu(stream, &resp, &payload).await
    }

    async fn handle_nop(
        &mut self,
        stream: &mut TcpStream,
        req_bhs: &[u8; BHS_LEN],
        itt: u32,
    ) -> Result<()> {
        let mut resp = [0u8; BHS_LEN];
        resp[0] = OP_NOP_IN;
        resp[1] = 0x80;
        resp[8..16].copy_from_slice(&req_bhs[8..16]);
        resp[16..20].copy_from_slice(&itt.to_be_bytes());
        resp[20..24].copy_from_slice(&0xFFFF_FFFFu32.to_be_bytes());
        self.write_sn(&mut resp);
        send_pdu(stream, &resp, &[]).await
    }

    async fn handle_logout(&mut self, stream: &mut TcpStream, itt: u32) -> Result<()> {
        let mut resp = [0u8; BHS_LEN];
        resp[0] = OP_LOGOUT_RESP;
        resp[1] = 0x80;
        resp[16..20].copy_from_slice(&itt.to_be_bytes());
        self.write_sn(&mut resp);
        send_pdu(stream, &resp, &[]).await
    }

    async fn handle_scsi_cmd(
        &mut self,
        stream: &mut TcpStream,
        req_bhs: &[u8; BHS_LEN],
        itt: u32,
        write_data: &[u8],
    ) -> Result<()> {
        // Big-endian single-level LUN in bytes 8..10
        let lun = u16::from_be_bytes([req_bhs[8], req_bhs[9]]);
        let cdb = &req_bhs[32..48];
        let scsi_op = cdb[0];

        match scsi_op {
            SCSI_TEST_UNIT_READY | SCSI_SYNC_CACHE_10 => {
                self.send_scsi_status(stream, itt, 0x00).await
            }
            SCSI_REPORT_LUNS => {
                // Report 2 LUNs: LUN 0 (Master OS + COW) and LUN 1 (Dedicated Volatile Write-Back)
                let mut payload = vec![0u8; 24];
                payload[0..4].copy_from_slice(&16u32.to_be_bytes()); // 2 * 8 bytes
                // LUN 0 = 0x0000... (already zeroed)
                // LUN 1 = 0x0001...
                payload[16..18].copy_from_slice(&1u16.to_be_bytes());
                self.send_data_in_with_status(stream, itt, &payload).await
            }
            SCSI_INQUIRY => {
                let mut inq = vec![0u8; 36];
                inq[0] = 0x00; // Direct-access block device
                inq[2] = 0x05; // SPC-3
                inq[3] = 0x02; // Response data format
                inq[4] = 31;   // Additional length
                inq[8..16].copy_from_slice(b"ARWAN   ");
                let prod = if lun == 0 {
                    b"DISKLESS-MASTER "
                } else {
                    b"VOLATILE-WB-LUN "
                };
                inq[16..32].copy_from_slice(prod);
                inq[32..36].copy_from_slice(b"0100");
                let alloc = (cdb[4] as usize).min(inq.len());
                self.send_data_in_with_status(stream, itt, &inq[..alloc]).await
            }
            SCSI_MODE_SENSE_6 => {
                let payload = [0x03, 0x00, 0x00, 0x00];
                self.send_data_in_with_status(stream, itt, &payload).await
            }
            SCSI_READ_CAPACITY_10 => {
                let total_bytes = self.lun_size_bytes(lun);
                let last_lba = (total_bytes / SECTOR_SIZE).saturating_sub(1);
                let lba32 = last_lba.min(u32::MAX as u64) as u32;
                let mut payload = [0u8; 8];
                payload[0..4].copy_from_slice(&lba32.to_be_bytes());
                payload[4..8].copy_from_slice(&(SECTOR_SIZE as u32).to_be_bytes());
                self.send_data_in_with_status(stream, itt, &payload).await
            }
            SCSI_SERVICE_ACTION_IN_16 if (cdb[1] & 0x1F) == 0x10 => {
                // READ CAPACITY (16)
                let total_bytes = self.lun_size_bytes(lun);
                let last_lba = (total_bytes / SECTOR_SIZE).saturating_sub(1);
                let mut payload = [0u8; 32];
                payload[0..8].copy_from_slice(&last_lba.to_be_bytes());
                payload[8..12].copy_from_slice(&(SECTOR_SIZE as u32).to_be_bytes());
                self.send_data_in_with_status(stream, itt, &payload).await
            }
            SCSI_READ_10 => {
                let lba = u32::from_be_bytes([cdb[2], cdb[3], cdb[4], cdb[5]]) as u64;
                let blocks = u16::from_be_bytes([cdb[7], cdb[8]]) as u64;
                let buf = self.read_lun(lun, lba * SECTOR_SIZE, (blocks * SECTOR_SIZE) as usize)?;
                self.send_data_in_with_status(stream, itt, &buf).await
            }
            SCSI_READ_16 => {
                let lba = u64::from_be_bytes([
                    cdb[2], cdb[3], cdb[4], cdb[5], cdb[6], cdb[7], cdb[8], cdb[9],
                ]);
                let blocks = u32::from_be_bytes([cdb[10], cdb[11], cdb[12], cdb[13]]) as u64;
                let buf = self.read_lun(lun, lba * SECTOR_SIZE, (blocks * SECTOR_SIZE) as usize)?;
                self.send_data_in_with_status(stream, itt, &buf).await
            }
            SCSI_WRITE_10 => {
                let lba = u32::from_be_bytes([cdb[2], cdb[3], cdb[4], cdb[5]]) as u64;
                self.write_lun(lun, lba * SECTOR_SIZE, write_data)?;
                self.send_scsi_status(stream, itt, 0x00).await
            }
            SCSI_WRITE_16 => {
                let lba = u64::from_be_bytes([
                    cdb[2], cdb[3], cdb[4], cdb[5], cdb[6], cdb[7], cdb[8], cdb[9],
                ]);
                self.write_lun(lun, lba * SECTOR_SIZE, write_data)?;
                self.send_scsi_status(stream, itt, 0x00).await
            }
            _ => self.send_scsi_status(stream, itt, 0x00).await,
        }
    }

    fn lun_size_bytes(&self, lun: u16) -> u64 {
        if lun == 0 {
            self.ctx.storage.active_image_size_bytes()
        } else {
            self.ctx.config.read().writeback.max_writeback_per_client_gb * 1024 * 1024 * 1024
        }
    }

    fn read_lun(&self, lun: u16, offset: u64, len: usize) -> Result<Vec<u8>> {
        let mut out = vec![0u8; len];
        if lun == 0 {
            // Read base blocks from read-only Master Image (with shared RAM read cache),
            // then overlay any dirty volatile write-back blocks written by this client.
            self.ctx.storage.read_master_at(offset, &mut out)?;
            self.ctx
                .writeback
                .overlay_read(&self.client_key, 0, offset, &mut out)?;
        } else {
            self.ctx
                .writeback
                .overlay_read(&self.client_key, lun, offset, &mut out)?;
        }
        Ok(out)
    }

    fn write_lun(&self, lun: u16, offset: u64, data: &[u8]) -> Result<()> {
        // Master image is strictly read-only; all writes on LUN 0 and LUN 1 go into
        // the client's volatile RAM + dedicated SSD scratch write-back area.
        self.ctx
            .writeback
            .write_delta(&self.client_key, lun, offset, data)?;
        let (ram_b, ssd_b) = self.ctx.writeback.client_usage(&self.client_key);
        self.ctx
            .registry
            .update_writeback_usage(&self.client_key, ram_b, ssd_b);
        Ok(())
    }

    async fn send_data_in_with_status(
        &mut self,
        stream: &mut TcpStream,
        itt: u32,
        payload: &[u8],
    ) -> Result<()> {
        let mut resp = [0u8; BHS_LEN];
        resp[0] = OP_SCSI_DATA_IN;
        resp[1] = 0x81; // Final (0x80) + Status Present (0x01)
        resp[3] = 0x00; // SCSI Status = GOOD
        write_data_seg_len(&mut resp, payload.len());
        resp[16..20].copy_from_slice(&itt.to_be_bytes());
        resp[20..24].copy_from_slice(&0xFFFF_FFFFu32.to_be_bytes());
        self.write_sn(&mut resp);
        send_pdu(stream, &resp, payload).await
    }

    async fn send_scsi_status(
        &mut self,
        stream: &mut TcpStream,
        itt: u32,
        scsi_status: u8,
    ) -> Result<()> {
        let mut resp = [0u8; BHS_LEN];
        resp[0] = OP_SCSI_RESP;
        resp[1] = 0x80;
        resp[3] = scsi_status;
        resp[16..20].copy_from_slice(&itt.to_be_bytes());
        self.write_sn(&mut resp);
        send_pdu(stream, &resp, &[]).await
    }

    fn write_sn(&mut self, bhs: &mut [u8; BHS_LEN]) {
        bhs[24..28].copy_from_slice(&self.stat_sn.to_be_bytes());
        self.stat_sn = self.stat_sn.wrapping_add(1);
        bhs[28..32].copy_from_slice(&self.exp_cmd_sn.to_be_bytes());
        bhs[32..36].copy_from_slice(&self.max_cmd_sn.to_be_bytes());
    }
}

fn write_data_seg_len(bhs: &mut [u8; BHS_LEN], len: usize) {
    bhs[5] = ((len >> 16) & 0xFF) as u8;
    bhs[6] = ((len >> 8) & 0xFF) as u8;
    bhs[7] = (len & 0xFF) as u8;
}

async fn send_pdu(stream: &mut TcpStream, bhs: &[u8; BHS_LEN], payload: &[u8]) -> Result<()> {
    stream.write_all(bhs).await?;
    if !payload.is_empty() {
        stream.write_all(payload).await?;
        let pad = (4 - (payload.len() % 4)) % 4;
        if pad > 0 {
            let zeros = [0u8; 3];
            stream.write_all(&zeros[..pad]).await?;
        }
    }
    stream.flush().await?;
    Ok(())
}

fn parse_kv_pairs(data: &[u8]) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    for entry in data.split(|&b| b == 0) {
        if entry.is_empty() {
            continue;
        }
        let s = String::from_utf8_lossy(entry);
        if let Some((k, v)) = s.split_once('=') {
            map.insert(k.to_string(), v.to_string());
        }
    }
    map
}

fn encode_kv_pairs(pairs: &[String]) -> Vec<u8> {
    let mut out = Vec::new();
    for p in pairs {
        out.extend_from_slice(p.as_bytes());
        out.push(0);
    }
    out
}
