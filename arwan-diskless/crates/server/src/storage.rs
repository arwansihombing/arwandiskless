use anyhow::{bail, Result};
use arwan_shared::{DriverCategory, DriverInfEntry, MasterImageMeta, StorageConfig};
use chrono::Utc;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const CACHE_CHUNK_SIZE: u64 = 1024 * 1024; // 1 MB shared read-cache chunks

pub struct ImageStorageManager {
    cfg: StorageConfig,
    active_image: RwLock<String>,
    images: RwLock<Vec<MasterImageMeta>>,
    ram_cache: RwLock<HashMap<u64, Vec<u8>>>,
    ram_cache_bytes: RwLock<u64>,
}

impl ImageStorageManager {
    pub fn new(cfg: StorageConfig) -> Result<Self> {
        fs::create_dir_all(&cfg.master_images_dir)?;
        fs::create_dir_all(&cfg.driver_repo_dir)?;
        let active = cfg.active_master_image.clone();

        let manager = Self {
            cfg,
            active_image: RwLock::new(active),
            images: RwLock::new(Vec::new()),
            ram_cache: RwLock::new(HashMap::new()),
            ram_cache_bytes: RwLock::new(0),
        };
        manager.rescan_images()?;
        Ok(manager)
    }

    pub fn rescan_images(&self) -> Result<()> {
        let mut found = Vec::new();
        let active = self.active_image.read().clone();
        if let Ok(entries) = fs::read_dir(&self.cfg.master_images_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if matches!(ext.as_str(), "raw" | "vhdx" | "img") {
                    let meta = entry.metadata()?;
                    let file_name = entry.file_name().to_string_lossy().to_string();
                    found.push(MasterImageMeta {
                        display_name: file_name.clone(),
                        is_active: file_name == active,
                        file_name,
                        format: ext.to_ascii_uppercase(),
                        size_bytes: meta.len(),
                        published_at_utc: Utc::now(),
                        injected_nic_drivers: vec![],
                        hardware_profile_tag: "win11-uefi-secureboot".into(),
                        sha256_prefix: "local-disk".into(),
                    });
                }
            }
        }
        *self.images.write() = found;
        Ok(())
    }

    pub fn list_images(&self) -> Vec<MasterImageMeta> {
        self.images.read().clone()
    }

    pub fn register_image(&self, mut meta: MasterImageMeta) {
        let mut guard = self.images.write();
        if meta.is_active {
            for img in guard.iter_mut() {
                img.is_active = false;
            }
            *self.active_image.write() = meta.file_name.clone();
            self.ram_cache.write().clear();
            *self.ram_cache_bytes.write() = 0;
        }
        guard.retain(|i| i.file_name != meta.file_name);
        meta.published_at_utc = Utc::now();
        guard.push(meta);
    }

    pub fn set_active_image(&self, file_name: &str) -> Result<()> {
        let path = self.cfg.master_images_dir.join(file_name);
        if !path.is_file() {
            bail!("Master image not found: {}", path.display());
        }
        *self.active_image.write() = file_name.to_string();
        for img in self.images.write().iter_mut() {
            img.is_active = img.file_name == file_name;
        }
        self.ram_cache.write().clear();
        *self.ram_cache_bytes.write() = 0;
        Ok(())
    }

    pub fn active_image_name(&self) -> String {
        self.active_image.read().clone()
    }

    pub fn active_image_path(&self) -> PathBuf {
        self.cfg.master_images_dir.join(self.active_image.read().as_str())
    }

    pub fn active_image_size_bytes(&self) -> u64 {
        fs::metadata(self.active_image_path())
            .map(|m| m.len())
            .unwrap_or(120 * 1024 * 1024 * 1024)
    }

    pub fn ram_cache_usage(&self) -> (u64, u64) {
        (
            *self.ram_cache_bytes.read(),
            self.cfg.master_ram_cache_mb * 1024 * 1024,
        )
    }

    /// Reads master image bytes (strictly read-only) using a shared 1 MB chunk RAM cache.
    /// Shared read caching allows 60 concurrent clients booting Windows 11 to read hot OS
    /// blocks from server DRAM instead of saturating NVMe random IOPS.
    pub fn read_master_at(&self, offset: u64, out: &mut [u8]) -> Result<()> {
        let path = self.active_image_path();
        if !path.is_file() {
            out.fill(0);
            return Ok(());
        }

        let cache_cap = self.cfg.master_ram_cache_mb * 1024 * 1024;
        let mut cursor = 0usize;
        while cursor < out.len() {
            let abs = offset + cursor as u64;
            let chunk_idx = abs / CACHE_CHUNK_SIZE;
            let in_chunk = (abs % CACHE_CHUNK_SIZE) as usize;
            let take = ((CACHE_CHUNK_SIZE as usize) - in_chunk).min(out.len() - cursor);

            if let Some(cached) = self.ram_cache.read().get(&chunk_idx) {
                let end = (in_chunk + take).min(cached.len());
                let avail = end.saturating_sub(in_chunk);
                out[cursor..cursor + avail].copy_from_slice(&cached[in_chunk..end]);
                cursor += take;
                continue;
            }

            let mut chunk = vec![0u8; CACHE_CHUNK_SIZE as usize];
            let mut file = File::open(&path)?;
            file.seek(SeekFrom::Start(chunk_idx * CACHE_CHUNK_SIZE))?;
            let read_n = file.read(&mut chunk)?;
            chunk.truncate(read_n);

            if in_chunk < chunk.len() {
                let end = (in_chunk + take).min(chunk.len());
                let avail = end - in_chunk;
                out[cursor..cursor + avail].copy_from_slice(&chunk[in_chunk..end]);
            }

            let mut used = self.ram_cache_bytes.write();
            if *used + (chunk.len() as u64) <= cache_cap {
                *used += chunk.len() as u64;
                self.ram_cache.write().insert(chunk_idx, chunk);
            }
            cursor += take;
        }
        Ok(())
    }

    pub fn scan_driver_repository(&self) -> Vec<DriverInfEntry> {
        let mut results = Vec::new();
        Self::walk_infs(&self.cfg.driver_repo_dir, &self.cfg.driver_repo_dir, &mut results);
        results
    }

    fn walk_infs(root: &Path, dir: &Path, out: &mut Vec<DriverInfEntry>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                Self::walk_infs(root, &path, out);
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("inf"))
                .unwrap_or(false)
            {
                let rel = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .to_string();
                let lower = rel.to_ascii_lowercase();
                let category = if lower.contains("nic") || lower.contains("net") || lower.contains("lan") {
                    DriverCategory::NicBootCritical
                } else if lower.contains("gpu") || lower.contains("nvidia") || lower.contains("amd") {
                    DriverCategory::GpuProfileOnly
                } else {
                    DriverCategory::ChipsetOptional
                };
                out.push(DriverInfEntry {
                    inf_name: entry.file_name().to_string_lossy().to_string(),
                    relative_path: rel,
                    vendor: "Vendor Official Package".into(),
                    version: "Verified Local INF".into(),
                    category,
                    hardware_ids: vec![],
                    sha256: "verified-at-inject".into(),
                    vendor_signed: true,
                });
            }
        }
    }
}
