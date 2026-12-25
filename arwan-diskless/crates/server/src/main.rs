mod dhcp;
mod http_boot;
mod ipc;
mod iscsi;
mod registry;
mod service;
mod storage;
mod tftp;
mod writeback;

use anyhow::Result;
use arwan_shared::AppConfig;
use clap::Parser;
use std::path::PathBuf;
use tracing::info;
use tracing_subscriber::EnvFilter;

#[derive(Debug, Parser)]
#[command(
    name = "arwan-diskless-service",
    about = "Arwan Diskless native Windows Service (DHCP, TFTP, HTTP/iPXE, iSCSI, volatile write-back)"
)]
struct Args {
    /// Run in foreground terminal mode for local diagnostics instead of Windows SCM.
    #[arg(long)]
    foreground: bool,

    /// Optional explicit path to config.toml
    #[arg(long)]
    config: Option<PathBuf>,
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(true)
        .try_init();
}

fn main() -> Result<()> {
    init_tracing();
    let args = Args::parse();
    let cfg_path = args.config.unwrap_or_else(AppConfig::default_config_path);

    if args.foreground {
        info!(config = %cfg_path.display(), "Starting Arwan Diskless Service in foreground mode");
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?;
        return rt.block_on(service::run_master_service(cfg_path, None));
    }

    #[cfg(windows)]
    {
        service::start_windows_service_dispatcher(cfg_path)
    }

    #[cfg(not(windows))]
    {
        info!("Non-Windows target detected; falling back to foreground runtime");
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?;
        rt.block_on(service::run_master_service(cfg_path, None))
    }
}
