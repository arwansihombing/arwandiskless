use anyhow::{Context, Result};
use arwan_shared::{AppConfig, IpcCommand, IpcEnvelope, IpcResponse, MasterImageMeta};
use chrono::Utc;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;

/// Copies a validated master image into the server's master image directory, computes
/// its SHA-256 prefix, and publishes metadata to `arwan-diskless-service` via local IPC.
pub fn publish_master_image(
    cfg: &AppConfig,
    source_image: &Path,
    profile_tag: &str,
    set_active: bool,
) -> Result<()> {
    let file_name = source_image
        .file_name()
        .context("Invalid source image path")?
        .to_string_lossy()
        .to_string();

    fs::create_dir_all(&cfg.storage.master_images_dir)?;
    let dest = cfg.storage.master_images_dir.join(&file_name);
    if source_image != dest {
        fs::copy(source_image, &dest).with_context(|| {
            format!(
                "Failed copying {} to {}",
                source_image.display(),
                dest.display()
            )
        })?;
    }

    let size_bytes = fs::metadata(&dest)?.len();
    let sha_prefix = hash_head_sha256(&dest)?;
    let ext = dest
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("RAW")
        .to_ascii_uppercase();

    let meta = MasterImageMeta {
        display_name: file_name.clone(),
        file_name,
        format: ext,
        size_bytes,
        published_at_utc: Utc::now(),
        is_active: set_active,
        injected_nic_drivers: vec![],
        hardware_profile_tag: profile_tag.to_string(),
        sha256_prefix: sha_prefix,
    };

    let auth_token = fs::read_to_string(&cfg.server.ipc_token_path)
        .with_context(|| {
            format!(
                "Cannot read IPC token at {}",
                cfg.server.ipc_token_path.display()
            )
        })?
        .trim()
        .to_string();

    let mut stream = TcpStream::connect(&cfg.server.ipc_bind)?;
    let env = IpcEnvelope {
        auth_token,
        command: IpcCommand::RegisterPublishedImage(meta),
    };
    let mut line = serde_json::to_string(&env)?;
    line.push('\n');
    stream.write_all(line.as_bytes())?;
    stream.flush()?;

    let mut resp_line = String::new();
    BufReader::new(stream).read_line(&mut resp_line)?;
    match serde_json::from_str::<IpcResponse>(&resp_line)? {
        IpcResponse::Ack { .. } => Ok(()),
        IpcResponse::Error { message, .. } => anyhow::bail!("Server rejected publish: {}", message),
        other => anyhow::bail!("Unexpected IPC response: {:?}", other),
    }
}

fn hash_head_sha256(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut buf = vec![0u8; 4 * 1024 * 1024]; // Hash first 4 MB header/GPT/EFI fingerprint
    let n = file.read(&mut buf)?;
    let digest = Sha256::digest(&buf[..n]);
    Ok(format!("{:x}", digest)[..16].to_string())
}
