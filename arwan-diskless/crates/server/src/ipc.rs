use crate::service::ServerContext;
use anyhow::Result;
use arwan_shared::{IpcCommand, IpcEnvelope, IpcResponse};
use rand::RngCore;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tracing::{info, warn};

/// Generates or loads a 256-bit local IPC authentication token.
/// Console UI and Image Tool read this local token to authenticate commands against the service.
pub fn ensure_ipc_token(token_path: &Path) -> Result<String> {
    if token_path.is_file() {
        let existing = fs::read_to_string(token_path)?.trim().to_string();
        if existing.len() >= 32 {
            return Ok(existing);
        }
    }
    if let Some(parent) = token_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut raw = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut raw);
    let token: String = raw.iter().map(|b| format!("{:02x}", b)).collect();
    fs::write(token_path, &token)?;
    Ok(token)
}

/// Token-authenticated local loopback IPC server (127.0.0.1 only).
/// Console companion (`arwan-diskless-console.exe`) opens/closes freely without affecting
/// the always-on Windows Service.
pub async fn run_ipc_server(
    ctx: Arc<ServerContext>,
    auth_token: String,
    mut shutdown_rx: watch::Receiver<bool>,
) -> Result<()> {
    let bind = ctx.config.read().server.ipc_bind.clone();
    let listener = TcpListener::bind(&bind).await?;
    info!(%bind, "Local IPC control endpoint listening (token-authenticated)");

    loop {
        tokio::select! {
            _ = shutdown_rx.changed() => {
                info!("IPC server stopping");
                break;
            }
            res = listener.accept() => {
                let (stream, _) = res?;
                let ctx_clone = Arc::clone(&ctx);
                let token_clone = auth_token.clone();
                tokio::spawn(async move {
                    if let Err(err) = handle_ipc_conn(stream, ctx_clone, &token_clone).await {
                        warn!("IPC client error: {:#}", err);
                    }
                });
            }
        }
    }
    Ok(())
}

async fn handle_ipc_conn(
    stream: TcpStream,
    ctx: Arc<ServerContext>,
    expected_token: &str,
) -> Result<()> {
    let (reader, mut writer) = stream.into_split();
    let mut lines = BufReader::new(reader).lines();

    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<IpcEnvelope>(&line) {
            Ok(env) if env.auth_token == expected_token => dispatch_command(&ctx, env.command),
            Ok(_) => IpcResponse::Error {
                code: 401,
                message: "Invalid IPC authentication token".into(),
            },
            Err(err) => IpcResponse::Error {
                code: 400,
                message: format!("Malformed IPC request: {}", err),
            },
        };
        let mut encoded = serde_json::to_string(&response)?;
        encoded.push('\n');
        writer.write_all(encoded.as_bytes()).await?;
        writer.flush().await?;
    }
    Ok(())
}

fn dispatch_command(ctx: &Arc<ServerContext>, cmd: IpcCommand) -> IpcResponse {
    match cmd {
        IpcCommand::Ping => IpcResponse::Pong {
            server_version: env!("CARGO_PKG_VERSION").to_string(),
        },
        IpcCommand::GetDashboard => IpcResponse::Dashboard(ctx.snapshot()),
        IpcCommand::ListClients => IpcResponse::Clients(ctx.registry.list()),
        IpcCommand::ListImages => IpcResponse::Images(ctx.storage.list_images()),
        IpcCommand::ListDrivers => IpcResponse::Drivers(ctx.storage.scan_driver_repository()),
        IpcCommand::GetRecentLogs { limit } => IpcResponse::Logs(ctx.recent_logs(limit)),
        IpcCommand::StartComponent(kind) => match ctx.start_component(kind) {
            Ok(_) => IpcResponse::Ack {
                message: format!("Started {}", kind.display_name()),
            },
            Err(e) => IpcResponse::Error {
                code: 500,
                message: e.to_string(),
            },
        },
        IpcCommand::StopComponent(kind) => match ctx.stop_component(kind) {
            Ok(_) => IpcResponse::Ack {
                message: format!("Stopped {}", kind.display_name()),
            },
            Err(e) => IpcResponse::Error {
                code: 500,
                message: e.to_string(),
            },
        },
        IpcCommand::RestartComponent(kind) => match ctx.restart_component(kind) {
            Ok(_) => IpcResponse::Ack {
                message: format!("Restarted {}", kind.display_name()),
            },
            Err(e) => IpcResponse::Error {
                code: 500,
                message: e.to_string(),
            },
        },
        IpcCommand::SetActiveImage { file_name } => match ctx.storage.set_active_image(&file_name) {
            Ok(_) => {
                ctx.push_log(
                    "INFO",
                    "storage",
                    format!("Active master image switched to {}", file_name),
                );
                IpcResponse::Ack {
                    message: format!("Active image set to {}", file_name),
                }
            }
            Err(e) => IpcResponse::Error {
                code: 404,
                message: e.to_string(),
            },
        },
        IpcCommand::RegisterPublishedImage(meta) => {
            let name = meta.file_name.clone();
            ctx.storage.register_image(meta);
            ctx.push_log(
                "INFO",
                "storage",
                format!("Published master image registered: {}", name),
            );
            IpcResponse::Ack {
                message: format!("Registered image {}", name),
            }
        }
        IpcCommand::ResetClientWriteback { mac_address } => {
            match ctx.writeback.reset_client(&mac_address) {
                Ok(_) => {
                    ctx.registry.record_writeback_reset(&mac_address);
                    IpcResponse::Ack {
                        message: format!("Write-back cleared for {}", mac_address),
                    }
                }
                Err(e) => IpcResponse::Error {
                    code: 500,
                    message: e.to_string(),
                },
            }
        }
    }
}
