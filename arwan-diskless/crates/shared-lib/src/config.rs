use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub server: ServerConfig,
    pub dhcp: DhcpConfig,
    pub tftp: TftpConfig,
    pub http_boot: HttpBootConfig,
    pub iscsi: IscsiConfig,
    pub storage: StorageConfig,
    pub writeback: WritebackConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerConfig {
    pub bind_ip: Ipv4Addr,
    pub hostname: String,
    pub ipc_bind: String,
    pub ipc_token_path: PathBuf,
    pub log_dir: PathBuf,
    pub max_clients: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DhcpMode {
    Authoritative,
    Proxy,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DhcpConfig {
    pub enabled: bool,
    pub mode: DhcpMode,
    pub bind_port: u16,
    pub pool_start: Ipv4Addr,
    pub pool_end: Ipv4Addr,
    pub subnet_mask: Ipv4Addr,
    pub gateway: Ipv4Addr,
    pub dns_server: Ipv4Addr,
    pub lease_seconds: u32,
    pub uefi_ipxe_bootfile: String,
    pub ipxe_script_url: String,
    pub worker_concurrency: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TftpConfig {
    pub enabled: bool,
    pub bind_port: u16,
    pub root_dir: PathBuf,
    pub default_blksize: u16,
    pub max_blksize: u16,
    pub default_windowsize: u16,
    pub max_concurrent_transfers: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HttpBootConfig {
    pub enabled: bool,
    pub bind_port: u16,
    pub boot_assets_dir: PathBuf,
    pub ram_cache_boot_wim: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IscsiConfig {
    pub enabled: bool,
    pub bind_port: u16,
    pub target_iqn_prefix: String,
    pub max_sessions: usize,
    pub max_recv_data_segment_length: u32,
    pub first_burst_length: u32,
    pub max_burst_length: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageConfig {
    pub master_images_dir: PathBuf,
    pub active_master_image: String,
    pub master_ram_cache_mb: u64,
    pub driver_repo_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WritebackConfig {
    pub ssd_scratch_dir: PathBuf,
    pub ram_cache_per_client_mb: u64,
    pub max_writeback_per_client_gb: u64,
    pub block_size_bytes: u32,
    pub reset_on_disconnect: bool,
    pub reset_on_pxe_discover: bool,
}

impl AppConfig {
    pub fn default_config_path() -> PathBuf {
        #[cfg(windows)]
        {
            if let Ok(program_data) = std::env::var("ProgramData") {
                return PathBuf::from(program_data)
                    .join("ArwanDiskless")
                    .join("config.toml");
            }
            PathBuf::from(r"C:\ProgramData\ArwanDiskless\config.toml")
        }
        #[cfg(not(windows))]
        {
            PathBuf::from("./config/config.toml")
        }
    }

    pub fn load_or_default(path: &Path) -> Result<Self> {
        if path.exists() {
            let raw = fs::read_to_string(path)
                .with_context(|| format!("Failed reading config at {}", path.display()))?;
            let cfg: Self = toml::from_str(&raw)
                .with_context(|| format!("Invalid TOML in {}", path.display()))?;
            Ok(cfg)
        } else {
            Ok(Self::default())
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let body = toml::to_string_pretty(self)?;
        fs::write(path, body)?;
        Ok(())
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            server: ServerConfig {
                bind_ip: Ipv4Addr::new(192, 168, 10, 1),
                hostname: "arwan-diskless-01".to_string(),
                ipc_bind: "127.0.0.1:47890".to_string(),
                ipc_token_path: PathBuf::from(r"C:\ProgramData\ArwanDiskless\ipc.token"),
                log_dir: PathBuf::from(r"C:\ProgramData\ArwanDiskless\logs"),
                max_clients: 64,
            },
            dhcp: DhcpConfig {
                enabled: true,
                mode: DhcpMode::Authoritative,
                bind_port: 67,
                pool_start: Ipv4Addr::new(192, 168, 10, 101),
                pool_end: Ipv4Addr::new(192, 168, 10, 180),
                subnet_mask: Ipv4Addr::new(255, 255, 255, 0),
                gateway: Ipv4Addr::new(192, 168, 10, 1),
                dns_server: Ipv4Addr::new(192, 168, 10, 1),
                lease_seconds: 28_800,
                uefi_ipxe_bootfile: "ipxe.efi".to_string(),
                ipxe_script_url: "http://192.168.10.1:8080/boot.ipxe".to_string(),
                worker_concurrency: 128,
            },
            tftp: TftpConfig {
                enabled: true,
                bind_port: 69,
                root_dir: PathBuf::from(r"C:\ProgramData\ArwanDiskless\tftpboot"),
                default_blksize: 1468,
                max_blksize: 1468,
                default_windowsize: 8,
                max_concurrent_transfers: 128,
            },
            http_boot: HttpBootConfig {
                enabled: true,
                bind_port: 8080,
                boot_assets_dir: PathBuf::from(r"C:\ProgramData\ArwanDiskless\httpboot"),
                ram_cache_boot_wim: true,
            },
            iscsi: IscsiConfig {
                enabled: true,
                bind_port: 3260,
                target_iqn_prefix: "iqn.2026-01.id.arwandiskless".to_string(),
                max_sessions: 128,
                max_recv_data_segment_length: 262_144,
                first_burst_length: 262_144,
                max_burst_length: 1_048_576,
            },
            storage: StorageConfig {
                master_images_dir: PathBuf::from(r"D:\ArwanImages"),
                active_master_image: "win11-24h2-valorant-clean.raw".to_string(),
                master_ram_cache_mb: 16_384,
                driver_repo_dir: PathBuf::from(r"D:\ArwanDriverRepo"),
            },
            writeback: WritebackConfig {
                ssd_scratch_dir: PathBuf::from(r"E:\ArwanWriteback"),
                ram_cache_per_client_mb: 128,
                max_writeback_per_client_gb: 32,
                block_size_bytes: 4096,
                reset_on_disconnect: true,
                reset_on_pxe_discover: true,
            },
        }
    }
}
