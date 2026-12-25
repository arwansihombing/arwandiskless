use anyhow::Result;
use arwan_shared::{DriverCategory, DriverInfEntry};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;

/// Local validated driver repository manager.
/// Enforces two strict rules:
///   1. NIC drivers are Boot-Critical (required inside boot.wim + OS image to establish iSCSI SAN boot).
///   2. GPU drivers are Non-Boot-Critical (injected per hardware profile into OS image only, needed for Valorant).
///   3. Drivers are NEVER auto-downloaded during client boot; admin stages verified vendor packages offline.
pub struct LocalDriverRepository {
    pub entries: Vec<DriverInfEntry>,
}

/// Official vendor driver pack sources for admin-initiated offline repository staging.
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct OfficialVendorPack {
    pub vendor: &'static str,
    pub category: DriverCategory,
    pub official_index_url: &'static str,
    pub note: &'static str,
}

#[allow(dead_code)]
pub fn official_vendor_catalog() -> Vec<OfficialVendorPack> {
    vec![
        OfficialVendorPack {
            vendor: "Intel Network Adapter (Wired Ethernet)",
            category: DriverCategory::NicBootCritical,
            official_index_url: "https://www.intel.com/content/www/us/en/download/15084/intel-ethernet-adapter-complete-driver-pack.html",
            note: "Extract NDIS68 / Win11 x64 INF/SYS/CAT into D:\\ArwanDriverRepo\\nic\\intel",
        },
        OfficialVendorPack {
            vendor: "Realtek PCIe GbE / 2.5GbE Family",
            category: DriverCategory::NicBootCritical,
            official_index_url: "https://www.realtek.com/Download/List?cate_id=584",
            note: "Extract NetAdapterCx Win11 x64 INF/SYS/CAT into D:\\ArwanDriverRepo\\nic\\realtek",
        },
        OfficialVendorPack {
            vendor: "NVIDIA GeForce Game Ready WHQL (Profile-Only)",
            category: DriverCategory::GpuProfileOnly,
            official_index_url: "https://www.nvidia.com/en-us/drivers/",
            note: "Stage WHQL-signed Display.Driver INF per RTX/GTX hardware profile in D:\\ArwanDriverRepo\\gpu\\nvidia",
        },
        OfficialVendorPack {
            vendor: "AMD Adrenalin WHQL (Profile-Only)",
            category: DriverCategory::GpuProfileOnly,
            official_index_url: "https://www.amd.com/en/support/download/drivers.html",
            note: "Stage WHQL-signed Packages\\Drivers\\Display\\WT6A_INF in D:\\ArwanDriverRepo\\gpu\\amd",
        },
    ]
}

impl LocalDriverRepository {
    pub fn scan(repo_root: &Path) -> Result<Self> {
        let mut entries = Vec::new();
        if repo_root.exists() {
            Self::walk(repo_root, repo_root, &mut entries)?;
        }
        Ok(Self { entries })
    }

    pub fn find_by_pci_id(&self, pci_id: &str, category: DriverCategory) -> Vec<&DriverInfEntry> {
        let needle = pci_id.to_ascii_uppercase();
        self.entries
            .iter()
            .filter(|e| {
                e.category == category
                    && e.hardware_ids
                        .iter()
                        .any(|h| h.to_ascii_uppercase().contains(&needle))
            })
            .collect()
    }

    fn walk(root: &Path, dir: &Path, out: &mut Vec<DriverInfEntry>) -> Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                Self::walk(root, &path, out)?;
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("inf"))
                .unwrap_or(false)
            {
                let content = fs::read(&path)?;
                let sha256 = format!("{:x}", Sha256::digest(&content));
                let text = String::from_utf8_lossy(&content);
                let hwids = extract_pci_hwids(&text);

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

                // Require matching signed .cat catalog file beside INF for Secure Boot + HVCI hygiene.
                let has_cat = path.with_extension("cat").is_file();

                out.push(DriverInfEntry {
                    inf_name: entry.file_name().to_string_lossy().to_string(),
                    relative_path: rel,
                    vendor: extract_inf_field(&text, "Provider").unwrap_or_else(|| "Vendor".into()),
                    version: extract_inf_field(&text, "DriverVer").unwrap_or_else(|| "Unknown".into()),
                    category,
                    hardware_ids: hwids,
                    sha256,
                    vendor_signed: has_cat,
                });
            }
        }
        Ok(())
    }
}

fn extract_pci_hwids(inf_text: &str) -> Vec<String> {
    let mut ids = Vec::new();
    for line in inf_text.lines() {
        let upper = line.to_ascii_uppercase();
        if let Some(pos) = upper.find("PCI\\VEN_") {
            let token: String = upper[pos..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '\\' | '&' | '_'))
                .collect();
            if token.len() >= 18 && !ids.contains(&token) {
                ids.push(token);
            }
        }
    }
    ids
}

fn extract_inf_field(inf_text: &str, key: &str) -> Option<String> {
    for line in inf_text.lines() {
        let trimmed = line.trim();
        if trimmed.to_ascii_lowercase().starts_with(&key.to_ascii_lowercase()) {
            if let Some((_, val)) = trimmed.split_once('=') {
                return Some(val.trim().trim_matches('"').to_string());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_pci_hardware_ids_from_inf() {
        let sample = "%RTL8125.DeviceDesc% = RTL8125.ndi, PCI\\VEN_10EC&DEV_8125&REV_05\n";
        let ids = extract_pci_hwids(sample);
        assert_eq!(ids, vec!["PCI\\VEN_10EC&DEV_8125&REV_05"]);
    }
}
