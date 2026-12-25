use crate::dhcp::run_dhcp_server;
use crate::http_boot::run_http_boot_server;
use crate::ipc::{ensure_ipc_token, run_ipc_server};
use crate::iscsi::run_iscsi_target;
use crate::registry::ClientRegistry;
use crate::storage::ImageStorageManager;
use crate::tftp::run_tftp_server;
use crate::writeback::WritebackEngine;
use anyhow::Result;
use arwan_shared::{
    AppConfig, ComponentKind, ComponentState, ComponentStatus, LogEntry, ServiceSnapshot,
};
use chrono::Utc;
use parking_lot::RwLock;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tracing::{error, info, warn};

pub const WINDOWS_SERVICE_NAME: &str = "ArwanDisklessService";
const MAX_LOG_ENTRIES: usize = 2000;

pub struct ComponentMetrics {
    pub active_connections: AtomicUsize,
    pub total_requests: AtomicU64,
    pub last_error: RwLock<Option<String>>,
}

impl Default for ComponentMetrics {
    fn default() -> Self {
        Self {
            active_connections: AtomicUsize::new(0),
            total_requests: AtomicU64::new(0),
            last_error: RwLock::new(None),
        }
    }
}

struct ManagedTask {
    shutdown_tx: watch::Sender<bool>,
    handle: JoinHandle<()>,
}

pub struct ServerContext {
    pub config: RwLock<AppConfig>,
    pub config_path: PathBuf,
    pub started_at: Instant,
    pub registry: Arc<ClientRegistry>,
    pub storage: Arc<ImageStorageManager>,
    pub writeback: Arc<WritebackEngine>,
    pub metrics: HashMap<ComponentKind, Arc<ComponentMetrics>>,
    tasks: RwLock<HashMap<ComponentKind, ManagedTask>>,
    logs: RwLock<VecDeque<LogEntry>>,
}

impl ServerContext {
    pub fn new(config: AppConfig, config_path: PathBuf) -> Result<Arc<Self>> {
        let storage = Arc::new(ImageStorageManager::new(config.storage.clone())?);
        let writeback = Arc::new(WritebackEngine::new(config.writeback.clone())?);
        let registry = Arc::new(ClientRegistry::new(config.server.max_clients));

        let mut metrics = HashMap::new();
        for kind in [
            ComponentKind::Dhcp,
            ComponentKind::Tftp,
            ComponentKind::HttpBoot,
            ComponentKind::Iscsi,
        ] {
            metrics.insert(kind, Arc::new(ComponentMetrics::default()));
        }

        let ctx = Arc::new(Self {
            config: RwLock::new(config),
            config_path,
            started_at: Instant::now(),
            registry,
            storage,
            writeback,
            metrics,
            tasks: RwLock::new(HashMap::new()),
            logs: RwLock::new(VecDeque::with_capacity(MAX_LOG_ENTRIES)),
        });

        ctx.push_log(
            "INFO",
            "master-service",
            "Arwan Diskless master Windows Service initialized (always-on control & data plane).",
        );
        Ok(ctx)
    }

    pub fn push_log(&self, level: &str, component: &str, message: impl Into<String>) {
        let mut guard = self.logs.write();
        if guard.len() >= MAX_LOG_ENTRIES {
            guard.pop_front();
        }
        guard.push_back(LogEntry {
            timestamp_utc: Utc::now(),
            level: level.to_string(),
            component: component.to_string(),
            message: message.into(),
        });
    }

    pub fn recent_logs(&self, limit: usize) -> Vec<LogEntry> {
        let guard = self.logs.read();
        let take = limit.min(guard.len());
        guard.iter().rev().take(take).cloned().collect()
    }

    pub fn start_component(self: &Arc<Self>, kind: ComponentKind) -> Result<()> {
        let mut guard = self.tasks.write();
        if let Some(existing) = guard.get(&kind) {
            if !existing.handle.is_finished() {
                return Ok(());
            }
        }

        let (tx, rx) = watch::channel(false);
        let ctx = Arc::clone(self);
        let metrics = Arc::clone(self.metrics.get(&kind).expect("component metrics"));
        *metrics.last_error.write() = None;

        let handle = tokio::spawn(async move {
            let result = match kind {
                ComponentKind::Dhcp => run_dhcp_server(Arc::clone(&ctx), rx).await,
                ComponentKind::Tftp => run_tftp_server(Arc::clone(&ctx), rx).await,
                ComponentKind::HttpBoot => run_http_boot_server(Arc::clone(&ctx), rx).await,
                ComponentKind::Iscsi => run_iscsi_target(Arc::clone(&ctx), rx).await,
            };
            if let Err(err) = result {
                let msg = format!("{:?} exited with error: {:#}", kind, err);
                error!("{}", msg);
                *metrics.last_error.write() = Some(msg.clone());
                ctx.push_log("ERROR", kind.display_name(), msg);
            }
        });

        guard.insert(
            kind,
            ManagedTask {
                shutdown_tx: tx,
                handle,
            },
        );
        self.push_log(
            "INFO",
            kind.display_name(),
            format!("Started component {}", kind.display_name()),
        );
        Ok(())
    }

    pub fn stop_component(&self, kind: ComponentKind) -> Result<()> {
        let mut guard = self.tasks.write();
        if let Some(task) = guard.remove(&kind) {
            let _ = task.shutdown_tx.send(true);
            task.handle.abort();
            self.push_log(
                "WARN",
                kind.display_name(),
                format!(
                    "Stopped component {} (master Windows Service remains active)",
                    kind.display_name()
                ),
            );
        }
        Ok(())
    }

    pub fn restart_component(self: &Arc<Self>, kind: ComponentKind) -> Result<()> {
        self.stop_component(kind)?;
        self.start_component(kind)
    }

    pub fn snapshot(&self) -> ServiceSnapshot {
        let cfg = self.config.read();
        let tasks = self.tasks.read();
        let clients = self.registry.list();
        let wb_totals = self.writeback.total_usage();
        let (ram_used, ram_cap) = self.storage.ram_cache_usage();

        let components = [
            (
                ComponentKind::Dhcp,
                format!("{}:{}", cfg.server.bind_ip, cfg.dhcp.bind_port),
            ),
            (
                ComponentKind::Tftp,
                format!("{}:{}", cfg.server.bind_ip, cfg.tftp.bind_port),
            ),
            (
                ComponentKind::HttpBoot,
                format!("{}:{}", cfg.server.bind_ip, cfg.http_boot.bind_port),
            ),
            (
                ComponentKind::Iscsi,
                format!("{}:{}", cfg.server.bind_ip, cfg.iscsi.bind_port),
            ),
        ]
        .into_iter()
        .map(|(kind, bind)| {
            let m = self.metrics.get(&kind).expect("metrics");
            let last_error = m.last_error.read().clone();
            let state = match tasks.get(&kind) {
                Some(task) if !task.handle.is_finished() => ComponentState::Running,
                _ if last_error.is_some() => ComponentState::Faulted,
                _ => ComponentState::Stopped,
            };
            ComponentStatus {
                name: kind.display_name().to_string(),
                bind,
                state,
                active_connections: m.active_connections.load(Ordering::Relaxed),
                total_requests: m.total_requests.load(Ordering::Relaxed),
                last_error,
            }
        })
        .collect();

        ServiceSnapshot {
            service_uptime_secs: self.started_at.elapsed().as_secs(),
            master_service_always_on: true,
            active_master_image: self.storage.active_image_name(),
            clients_online: clients
                .iter()
                .filter(|c| c.stage != arwan_shared::BootStage::Offline)
                .count(),
            total_registered_clients: clients.len(),
            active_iscsi_sessions: clients.iter().filter(|c| c.iscsi_session_active).count(),
            total_writeback_ram_bytes: wb_totals.0,
            total_writeback_ssd_bytes: wb_totals.1,
            master_ram_cache_used_bytes: ram_used,
            master_ram_cache_capacity_bytes: ram_cap,
            components,
        }
    }
}

pub async fn run_master_service(
    config_path: PathBuf,
    mut scm_stop_rx: Option<watch::Receiver<bool>>,
) -> Result<()> {
    let config = AppConfig::load_or_default(&config_path)?;
    let ipc_token = ensure_ipc_token(&config.server.ipc_token_path)?;
    let ctx = ServerContext::new(config.clone(), config_path)?;

    if config.dhcp.enabled {
        ctx.start_component(ComponentKind::Dhcp)?;
    }
    if config.tftp.enabled {
        ctx.start_component(ComponentKind::Tftp)?;
    }
    if config.http_boot.enabled {
        ctx.start_component(ComponentKind::HttpBoot)?;
    }
    if config.iscsi.enabled {
        ctx.start_component(ComponentKind::Iscsi)?;
    }

    let (ipc_shutdown_tx, ipc_shutdown_rx) = watch::channel(false);
    let ipc_ctx = Arc::clone(&ctx);
    let ipc_handle = tokio::spawn(async move {
        if let Err(err) = run_ipc_server(ipc_ctx, ipc_token, ipc_shutdown_rx).await {
            error!("IPC listener stopped with error: {:#}", err);
        }
    });

    info!(
        "Arwan Diskless master service running. Console companion connects via IPC at {}",
        config.server.ipc_bind
    );

    match scm_stop_rx.as_mut() {
        Some(rx) => {
            let _ = rx.changed().await;
            warn!("Received Windows SCM shutdown/stop event; draining subsystems.");
        }
        None => {
            let _ = tokio::signal::ctrl_c().await;
            warn!("Received Ctrl+C in foreground mode; draining subsystems.");
        }
    }

    let _ = ipc_shutdown_tx.send(true);
    let _ = ipc_handle.await;
    for kind in [
        ComponentKind::Dhcp,
        ComponentKind::Tftp,
        ComponentKind::HttpBoot,
        ComponentKind::Iscsi,
    ] {
        let _ = ctx.stop_component(kind);
    }

    Ok(())
}

#[cfg(windows)]
mod windows_scm {
    use super::{run_master_service, WINDOWS_SERVICE_NAME};
    use anyhow::Result;
    use arwan_shared::AppConfig;
    use std::ffi::OsString;
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::time::Duration;
    use tokio::sync::watch;
    use windows_service::service::{
        ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus,
        ServiceType,
    };
    use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
    use windows_service::{define_windows_service, service_dispatcher};

    static CONFIG_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);

    define_windows_service!(ffi_service_main, my_service_main);

    pub fn start(config_path: PathBuf) -> Result<()> {
        if let Ok(mut guard) = CONFIG_PATH.lock() {
            *guard = Some(config_path);
        }
        service_dispatcher::start(WINDOWS_SERVICE_NAME, ffi_service_main)?;
        Ok(())
    }

    fn my_service_main(_arguments: Vec<OsString>) {
        let cfg = CONFIG_PATH
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
            .unwrap_or_else(AppConfig::default_config_path);
        let (stop_tx, stop_rx) = watch::channel(false);

        let event_handler = move |control_event| -> ServiceControlHandlerResult {
            match control_event {
                ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
                ServiceControl::Stop | ServiceControl::Shutdown => {
                    let _ = stop_tx.send(true);
                    ServiceControlHandlerResult::NoError
                }
                _ => ServiceControlHandlerResult::NotImplemented,
            }
        };

        let status_handle =
            match service_control_handler::register(WINDOWS_SERVICE_NAME, event_handler) {
                Ok(h) => h,
                Err(_) => return,
            };

        let _ = status_handle.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: ServiceState::StartPending,
            controls_accepted: ServiceControlAccept::empty(),
            exit_code: ServiceExitCode::Win32(0),
            checkpoint: 1,
            wait_hint: Duration::from_secs(5),
            process_id: None,
        });

        let _ = status_handle.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: ServiceState::Running,
            controls_accepted: ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN,
            exit_code: ServiceExitCode::Win32(0),
            checkpoint: 0,
            wait_hint: Duration::default(),
            process_id: None,
        });

        if let Ok(rt) = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            let _ = rt.block_on(run_master_service(cfg, Some(stop_rx)));
        }

        let _ = status_handle.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: ServiceState::Stopped,
            controls_accepted: ServiceControlAccept::empty(),
            exit_code: ServiceExitCode::Win32(0),
            checkpoint: 0,
            wait_hint: Duration::default(),
            process_id: None,
        });
    }
}

#[cfg(windows)]
pub fn start_windows_service_dispatcher(config_path: PathBuf) -> Result<()> {
    windows_scm::start(config_path)
}
