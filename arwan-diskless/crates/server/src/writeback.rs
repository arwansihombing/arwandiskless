use anyhow::Result;
use arwan_shared::WritebackConfig;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;

/// Dual-layer volatile write-back area for a single diskless client.
/// Layer 1: RAM cache up to `ram_limit_bytes` (default 128 MB, matching Simple-Iscsi pattern).
/// Layer 2: Dedicated physical SSD scratch file (`<ssd_scratch_dir>/<client_id>.wb`).
/// On every client reboot or iSCSI disconnect, both RAM and SSD scratch are immediately discarded.
struct ClientWritebackSlot {
    ram_blocks: HashMap<(u16, u64), Vec<u8>>,
    ssd_offsets: HashMap<(u16, u64), u64>,
    ssd_file: Option<File>,
    ssd_path: PathBuf,
    ssd_next_offset: u64,
    ram_bytes: u64,
    ssd_bytes: u64,
}

impl ClientWritebackSlot {
    fn new(ssd_path: PathBuf) -> Self {
        Self {
            ram_blocks: HashMap::new(),
            ssd_offsets: HashMap::new(),
            ssd_file: None,
            ssd_path,
            ssd_next_offset: 0,
            ram_bytes: 0,
            ssd_bytes: 0,
        }
    }

    fn ensure_ssd_file(&mut self) -> Result<&mut File> {
        if self.ssd_file.is_none() {
            let f = OpenOptions::new()
                .create(true)
                .read(true)
                .write(true)
                .truncate(true)
                .open(&self.ssd_path)?;
            self.ssd_file = Some(f);
        }
        Ok(self.ssd_file.as_mut().expect("ssd file open"))
    }

    fn purge(&mut self) -> Result<()> {
        self.ram_blocks.clear();
        self.ssd_offsets.clear();
        self.ssd_file = None;
        self.ssd_next_offset = 0;
        self.ram_bytes = 0;
        self.ssd_bytes = 0;
        if self.ssd_path.exists() {
            let _ = fs::remove_file(&self.ssd_path);
        }
        Ok(())
    }
}

pub struct WritebackEngine {
    cfg: WritebackConfig,
    slots: RwLock<HashMap<String, ClientWritebackSlot>>,
}

impl WritebackEngine {
    pub fn new(cfg: WritebackConfig) -> Result<Self> {
        fs::create_dir_all(&cfg.ssd_scratch_dir)?;
        // Volatile guarantee on service boot: purge any leftover scratch files from prior power loss.
        if let Ok(entries) = fs::read_dir(&cfg.ssd_scratch_dir) {
            for entry in entries.flatten() {
                if entry.path().extension().and_then(|e| e.to_str()) == Some("wb") {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        Ok(Self {
            cfg,
            slots: RwLock::new(HashMap::new()),
        })
    }

    fn sanitize_filename(client_key: &str) -> String {
        client_key
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect()
    }

    pub fn write_delta(&self, client_key: &str, lun: u16, offset: u64, data: &[u8]) -> Result<()> {
        let block_size = self.cfg.block_size_bytes.max(512) as u64;
        let ram_limit = self.cfg.ram_cache_per_client_mb * 1024 * 1024;
        let max_total = self.cfg.max_writeback_per_client_gb * 1024 * 1024 * 1024;

        let mut slots = self.slots.write();
        let slot = slots.entry(client_key.to_string()).or_insert_with(|| {
            let path = self
                .cfg
                .ssd_scratch_dir
                .join(format!("{}.wb", Self::sanitize_filename(client_key)));
            ClientWritebackSlot::new(path)
        });

        let mut cursor = 0usize;
        while cursor < data.len() {
            let abs_off = offset + cursor as u64;
            let block_idx = abs_off / block_size;
            let in_block = (abs_off % block_size) as usize;
            let take = ((block_size as usize) - in_block).min(data.len() - cursor);
            let key = (lun, block_idx);

            if let Some(existing) = slot.ram_blocks.get_mut(&key) {
                existing[in_block..in_block + take].copy_from_slice(&data[cursor..cursor + take]);
            } else if slot.ram_bytes + block_size <= ram_limit {
                let mut block = vec![0u8; block_size as usize];
                block[in_block..in_block + take].copy_from_slice(&data[cursor..cursor + take]);
                slot.ram_blocks.insert(key, block);
                slot.ram_bytes += block_size;
            } else {
                if slot.ram_bytes + slot.ssd_bytes + block_size > max_total {
                    anyhow::bail!(
                        "Client {} exceeded volatile write-back quota ({} GB)",
                        client_key,
                        self.cfg.max_writeback_per_client_gb
                    );
                }
                let ssd_off = if let Some(&existing_off) = slot.ssd_offsets.get(&key) {
                    existing_off
                } else {
                    let off = slot.ssd_next_offset;
                    slot.ssd_next_offset += block_size;
                    slot.ssd_offsets.insert(key, off);
                    slot.ssd_bytes += block_size;
                    off
                };
                let f = slot.ensure_ssd_file()?;
                f.seek(SeekFrom::Start(ssd_off + in_block as u64))?;
                f.write_all(&data[cursor..cursor + take])?;
            }
            cursor += take;
        }
        Ok(())
    }

    pub fn overlay_read(
        &self,
        client_key: &str,
        lun: u16,
        offset: u64,
        out: &mut [u8],
    ) -> Result<()> {
        let block_size = self.cfg.block_size_bytes.max(512) as u64;
        let mut slots = self.slots.write();
        let Some(slot) = slots.get_mut(client_key) else {
            return Ok(());
        };

        let mut cursor = 0usize;
        while cursor < out.len() {
            let abs_off = offset + cursor as u64;
            let block_idx = abs_off / block_size;
            let in_block = (abs_off % block_size) as usize;
            let take = ((block_size as usize) - in_block).min(out.len() - cursor);
            let key = (lun, block_idx);

            if let Some(block) = slot.ram_blocks.get(&key) {
                out[cursor..cursor + take].copy_from_slice(&block[in_block..in_block + take]);
            } else if let Some(&ssd_off) = slot.ssd_offsets.get(&key) {
                if let Some(f) = slot.ssd_file.as_mut() {
                    f.seek(SeekFrom::Start(ssd_off + in_block as u64))?;
                    let _ = f.read_exact(&mut out[cursor..cursor + take]);
                }
            }
            cursor += take;
        }
        Ok(())
    }

    /// Discards all volatile write-back state (RAM + dedicated SSD file) for one client.
    pub fn reset_client(&self, client_key: &str) -> Result<()> {
        let mut slots = self.slots.write();
        if let Some(mut slot) = slots.remove(client_key) {
            slot.purge()?;
        }
        Ok(())
    }

    pub fn client_usage(&self, client_key: &str) -> (u64, u64) {
        let slots = self.slots.read();
        slots
            .get(client_key)
            .map(|s| (s.ram_bytes, s.ssd_bytes))
            .unwrap_or((0, 0))
    }

    pub fn total_usage(&self) -> (u64, u64) {
        let slots = self.slots.read();
        slots.values().fold((0u64, 0u64), |(r, s), slot| {
            (r + slot.ram_bytes, s + slot.ssd_bytes)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volatile_writeback_resets_completely_on_reboot() {
        let dir = std::env::temp_dir().join(format!("arwan_wb_test_{}", uuid::Uuid::new_v4()));
        let cfg = WritebackConfig {
            ssd_scratch_dir: dir.clone(),
            ram_cache_per_client_mb: 1,
            max_writeback_per_client_gb: 1,
            block_size_bytes: 4096,
            reset_on_disconnect: true,
            reset_on_pxe_discover: true,
        };
        let engine = WritebackEngine::new(cfg).unwrap();
        engine.write_delta("AA:BB:CC:DD:EE:01", 0, 0, b"valorant-test-delta").unwrap();

        let mut read_back = vec![0u8; 19];
        engine.overlay_read("AA:BB:CC:DD:EE:01", 0, 0, &mut read_back).unwrap();
        assert_eq!(&read_back, b"valorant-test-delta");

        engine.reset_client("AA:BB:CC:DD:EE:01").unwrap();
        assert_eq!(engine.client_usage("AA:BB:CC:DD:EE:01"), (0, 0));

        let mut after_reboot = vec![0u8; 19];
        engine.overlay_read("AA:BB:CC:DD:EE:01", 0, 0, &mut after_reboot).unwrap();
        assert_eq!(after_reboot, vec![0u8; 19]);
        let _ = fs::remove_dir_all(dir);
    }
}
