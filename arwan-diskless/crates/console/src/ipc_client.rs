use anyhow::{Context, Result};
use arwan_shared::{AppConfig, IpcCommand, IpcEnvelope, IpcResponse};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::time::Duration;

pub struct IpcClient {
    addr: String,
    token_path: std::path::PathBuf,
}

impl IpcClient {
    pub fn from_config(cfg: &AppConfig) -> Self {
        Self {
            addr: cfg.server.ipc_bind.clone(),
            token_path: cfg.server.ipc_token_path.clone(),
        }
    }

    pub fn send(&self, command: IpcCommand) -> Result<IpcResponse> {
        let auth_token = fs::read_to_string(&self.token_path)
            .with_context(|| {
                format!(
                    "Unable to read IPC auth token at {}. Is ArwanDisklessService running?",
                    self.token_path.display()
                )
            })?
            .trim()
            .to_string();

        let mut stream = TcpStream::connect(&self.addr)
            .with_context(|| format!("Unable to connect to local service IPC at {}", self.addr))?;
        stream.set_read_timeout(Some(Duration::from_secs(3)))?;
        stream.set_write_timeout(Some(Duration::from_secs(3)))?;

        let envelope = IpcEnvelope {
            auth_token,
            command,
        };
        let mut raw = serde_json::to_string(&envelope)?;
        raw.push('\n');
        stream.write_all(raw.as_bytes())?;
        stream.flush()?;

        let mut reader = BufReader::new(stream);
        let mut resp_line = String::new();
        reader.read_line(&mut resp_line)?;
        let resp: IpcResponse = serde_json::from_str(&resp_line)?;
        Ok(resp)
    }
}
