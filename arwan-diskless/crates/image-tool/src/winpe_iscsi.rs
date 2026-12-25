use anyhow::Result;
use std::fs;
use std::path::Path;

/// Generates `Windows\System32\startnet.cmd` inside the mounted WinPE `boot.wim`.
/// Configures Microsoft's native Windows iSCSI Initiator (`msiscsi` + `iscsicli.exe`)
/// to attach LUN 0 (Master Windows 11 OS) and LUN 1 (Volatile Write-Back scratch)
/// without installing any unsigned or custom third-party `.sys` kernel driver.
pub fn write_winpe_startnet(
    winpe_mount_dir: &Path,
    server_ip: &str,
    iscsi_port: u16,
    iqn_prefix: &str,
) -> Result<()> {
    let sys32 = winpe_mount_dir.join("Windows").join("System32");
    fs::create_dir_all(&sys32)?;
    let startnet_path = sys32.join("startnet.cmd");

    let script = format!(
        "@echo off\r\n\
         echo [Arwan Diskless WinPE] Initializing network stack...\r\n\
         wpeinit\r\n\
         echo [Arwan Diskless WinPE] Starting native Microsoft iSCSI Initiator (msiscsi)...\r\n\
         net start msiscsi\r\n\
         echo [Arwan Diskless WinPE] Discovering Arwan Diskless Target {server_ip}:{iscsi_port}...\r\n\
         iscsicli QAddTargetPortal {server_ip} {iscsi_port}\r\n\
         iscsicli QLoginTarget {iqn_prefix}:master\r\n\
         echo [Arwan Diskless WinPE] Target LUN 0 (Master RO) + LUN 1 (Volatile Write-Back) attached.\r\n\
         echo [Arwan Diskless WinPE] UEFI Secure Boot, TPM 2.0, and HVCI remain unmodified.\r\n"
    );

    fs::write(startnet_path, script)?;
    Ok(())
}
