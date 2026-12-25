use arwan_shared::{BootStage, ClientRecord, HardwareProfile};
use chrono::Utc;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::net::Ipv4Addr;

pub struct ClientRegistry {
    max_clients: usize,
    clients: RwLock<HashMap<String, ClientRecord>>,
}

impl ClientRegistry {
    pub fn new(max_clients: usize) -> Self {
        Self {
            max_clients,
            clients: RwLock::new(HashMap::new()),
        }
    }

    pub fn upsert_stage(&self, mac: &str, ip: Ipv4Addr, stage: BootStage) {
        let mut guard = self.clients.write();
        if !guard.contains_key(mac) && guard.len() >= self.max_clients {
            return;
        }
        let next_idx = guard.len() + 1;
        let entry = guard.entry(mac.to_string()).or_insert_with(|| ClientRecord {
            client_id: format!("PC-{:02}", next_idx),
            mac_address: mac.to_string(),
            ip_address: ip,
            stage,
            iscsi_session_active: false,
            writeback_ram_bytes: 0,
            writeback_ssd_bytes: 0,
            hardware: HardwareProfile {
                profile_id: "default-uefi-x64".into(),
                nic_pci_id: "PCI\\VEN_10EC&DEV_8125".into(),
                nic_name: "Realtek Gaming 2.5GbE / 1GbE".into(),
                gpu_pci_id: "PCI\\VEN_10DE&DEV_2882".into(),
                gpu_name: "NVIDIA GeForce RTX 4060".into(),
                uefi_secure_boot: true,
                tpm_2_0_present: true,
                hvci_enabled: true,
            },
            last_boot_duration_ms: None,
            last_seen_utc: Utc::now(),
            writeback_resets: 0,
        });
        entry.ip_address = ip;
        entry.stage = stage;
        entry.last_seen_utc = Utc::now();
    }

    pub fn update_stage_only(&self, key: &str, stage: BootStage) {
        let mut guard = self.clients.write();
        if let Some(c) = guard.get_mut(key) {
            c.stage = stage;
            c.last_seen_utc = Utc::now();
        }
    }

    pub fn set_iscsi_active(&self, key: &str, active: bool) {
        let mut guard = self.clients.write();
        if let Some(c) = guard.get_mut(key) {
            c.iscsi_session_active = active;
            if !active {
                c.stage = BootStage::Offline;
                c.writeback_ram_bytes = 0;
                c.writeback_ssd_bytes = 0;
            }
            c.last_seen_utc = Utc::now();
        }
    }

    pub fn update_writeback_usage(&self, key: &str, ram_bytes: u64, ssd_bytes: u64) {
        let mut guard = self.clients.write();
        if let Some(c) = guard.get_mut(key) {
            c.writeback_ram_bytes = ram_bytes;
            c.writeback_ssd_bytes = ssd_bytes;
            c.last_seen_utc = Utc::now();
        }
    }

    pub fn record_writeback_reset(&self, key: &str) {
        let mut guard = self.clients.write();
        if let Some(c) = guard.get_mut(key) {
            c.writeback_ram_bytes = 0;
            c.writeback_ssd_bytes = 0;
            c.writeback_resets += 1;
            c.last_seen_utc = Utc::now();
        }
    }

    pub fn list(&self) -> Vec<ClientRecord> {
        let mut items: Vec<ClientRecord> = self.clients.read().values().cloned().collect();
        items.sort_by(|a, b| a.client_id.cmp(&b.client_id));
        items
    }
}
