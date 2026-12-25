use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BootStage {
    Offline,
    DhcpDiscover,
    TftpIpxe,
    HttpWinPe,
    IscsiMounted,
    WindowsReady,
    Error,
}

impl BootStage {
    pub fn label(&self) -> &'static str {
        match self {
            BootStage::Offline => "Offline",
            BootStage::DhcpDiscover => "PXE / DHCP",
            BootStage::TftpIpxe => "TFTP iPXE",
            BootStage::HttpWinPe => "HTTP WinPE",
            BootStage::IscsiMounted => "iSCSI LUN Active",
            BootStage::WindowsReady => "Windows 11 Ready",
            BootStage::Error => "Boot Error",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareProfile {
    pub profile_id: String,
    pub nic_pci_id: String,
    pub nic_name: String,
    pub gpu_pci_id: String,
    pub gpu_name: String,
    pub uefi_secure_boot: bool,
    pub tpm_2_0_present: bool,
    pub hvci_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientRecord {
    pub client_id: String,
    pub mac_address: String,
    pub ip_address: Ipv4Addr,
    pub stage: BootStage,
    pub iscsi_session_active: bool,
    pub writeback_ram_bytes: u64,
    pub writeback_ssd_bytes: u64,
    pub hardware: HardwareProfile,
    pub last_boot_duration_ms: Option<u64>,
    pub last_seen_utc: DateTime<Utc>,
    pub writeback_resets: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DriverCategory {
    NicBootCritical,
    GpuProfileOnly,
    ChipsetOptional,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverInfEntry {
    pub inf_name: String,
    pub relative_path: String,
    pub vendor: String,
    pub version: String,
    pub category: DriverCategory,
    pub hardware_ids: Vec<String>,
    pub sha256: String,
    pub vendor_signed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MasterImageMeta {
    pub file_name: String,
    pub display_name: String,
    pub format: String,
    pub size_bytes: u64,
    pub published_at_utc: DateTime<Utc>,
    pub is_active: bool,
    pub injected_nic_drivers: Vec<String>,
    pub hardware_profile_tag: String,
    pub sha256_prefix: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ComponentState {
    Running,
    Stopped,
    Faulted,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentStatus {
    pub name: String,
    pub bind: String,
    pub state: ComponentState,
    pub active_connections: usize,
    pub total_requests: u64,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceSnapshot {
    pub service_uptime_secs: u64,
    pub master_service_always_on: bool,
    pub active_master_image: String,
    pub clients_online: usize,
    pub total_registered_clients: usize,
    pub active_iscsi_sessions: usize,
    pub total_writeback_ram_bytes: u64,
    pub total_writeback_ssd_bytes: u64,
    pub master_ram_cache_used_bytes: u64,
    pub master_ram_cache_capacity_bytes: u64,
    pub components: Vec<ComponentStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub timestamp_utc: DateTime<Utc>,
    pub level: String,
    pub component: String,
    pub message: String,
}
