use anyhow::{bail, Context, Result};
use std::fs;
use std::path::Path;
use std::process::Command;

/// Proven offline Windows image servicing via native `dism.exe` invoked from Rust.
/// Never relies on experimental third-party INF injection crates and never disables
/// Secure Boot, TPM 2.0, or HVCI driver signature enforcement.
fn run_dism(args: &[String]) -> Result<String> {
    let output = Command::new("dism.exe")
        .args(args)
        .output()
        .with_context(|| format!("Failed spawning dism.exe with args {:?}", args))?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    if !output.status.success() {
        bail!(
            "dism.exe exited with status {}:\nSTDOUT:\n{}\nSTDERR:\n{}",
            output.status,
            stdout,
            stderr
        );
    }
    Ok(stdout)
}

pub fn capture_wim(capture_dir: &Path, output_wim: &Path, name: &str) -> Result<()> {
    let args = vec![
        "/Capture-Image".into(),
        format!("/ImageFile:{}", output_wim.display()),
        format!("/CaptureDir:{}", capture_dir.display()),
        format!("/Name:{}", name),
        "/Compress:fast".into(),
        "/CheckIntegrity".into(),
    ];
    let _ = run_dism(&args)?;
    Ok(())
}

pub fn mount_image(image_path: &Path, index: u32, mount_dir: &Path) -> Result<()> {
    fs::create_dir_all(mount_dir)?;
    let args = vec![
        "/Mount-Image".into(),
        format!("/ImageFile:{}", image_path.display()),
        format!("/Index:{}", index),
        format!("/MountDir:{}", mount_dir.display()),
    ];
    let _ = run_dism(&args)?;
    Ok(())
}

/// Injects official vendor-signed drivers recursively without `/ForceUnsigned` so
/// Windows 11 Secure Boot + HVCI + Riot Vanguard driver signature integrity remains intact.
pub fn add_drivers_recursive(mount_dir: &Path, driver_folder: &Path) -> Result<String> {
    let args = vec![
        format!("/Image:{}", mount_dir.display()),
        "/Add-Driver".into(),
        format!("/Driver:{}", driver_folder.display()),
        "/Recurse".into(),
    ];
    run_dism(&args)
}

/// Post-injection validation: verifies installed third-party INF packages via `dism.exe /Get-Drivers`.
pub fn validate_installed_drivers(mount_dir: &Path) -> Result<Vec<String>> {
    let args = vec![
        format!("/Image:{}", mount_dir.display()),
        "/Get-Drivers".into(),
    ];
    let stdout = run_dism(&args)?;
    let mut published_names = Vec::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Published Name :") {
            published_names.push(rest.trim().to_string());
        }
    }
    Ok(published_names)
}

pub fn unmount_image(mount_dir: &Path, commit: bool) -> Result<()> {
    let mode = if commit { "/Commit" } else { "/Discard" };
    let args = vec![
        "/Unmount-Image".into(),
        format!("/MountDir:{}", mount_dir.display()),
        mode.into(),
    ];
    let _ = run_dism(&args)?;
    Ok(())
}
