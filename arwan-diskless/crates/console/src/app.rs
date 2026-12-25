use crate::ipc_client::IpcClient;
use arwan_shared::{
    AppConfig, ClientRecord, ComponentKind, ComponentState, DriverCategory, DriverInfEntry,
    IpcCommand, IpcResponse, LogEntry, MasterImageMeta, ServiceSnapshot,
};
use egui::{Color32, FontId, RichText, TextStyle};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Dashboard,
    Clients,
    Images,
    Drivers,
    Logs,
}

pub struct ConsoleApp {
    ipc: IpcClient,
    active_tab: NavTab,
    last_refresh: Instant,
    connected: bool,
    status_banner: String,
    snapshot: Option<ServiceSnapshot>,
    clients: Vec<ClientRecord>,
    images: Vec<MasterImageMeta>,
    drivers: Vec<DriverInfEntry>,
    logs: Vec<LogEntry>,
    client_search: String,
}

impl ConsoleApp {
    pub fn new(cc: &eframe::CreationContext<'_>, cfg: AppConfig) -> Self {
        configure_readable_style(&cc.egui_ctx);
        let mut app = Self {
            ipc: IpcClient::from_config(&cfg),
            active_tab: NavTab::Dashboard,
            last_refresh: Instant::now() - Duration::from_secs(10),
            connected: false,
            status_banner: "Connecting to ArwanDisklessService via local IPC...".into(),
            snapshot: None,
            clients: Vec::new(),
            images: Vec::new(),
            drivers: Vec::new(),
            logs: Vec::new(),
            client_search: String::new(),
        };
        app.refresh_all();
        app
    }

    fn refresh_all(&mut self) {
        self.last_refresh = Instant::now();
        match self.ipc.send(IpcCommand::GetDashboard) {
            Ok(IpcResponse::Dashboard(snap)) => {
                self.connected = true;
                self.snapshot = Some(snap);
                self.status_banner =
                    "Connected to ArwanDisklessService (Master Windows Service stays running 24/7 even if console closes)."
                        .into();
            }
            Ok(IpcResponse::Error { message, .. }) => {
                self.connected = false;
                self.status_banner = format!("IPC error: {}", message);
                return;
            }
            Err(err) => {
                self.connected = false;
                self.status_banner = format!("Disconnected: {}", err);
                return;
            }
            _ => {}
        }

        if let Ok(IpcResponse::Clients(c)) = self.ipc.send(IpcCommand::ListClients) {
            self.clients = c;
        }
        if let Ok(IpcResponse::Images(imgs)) = self.ipc.send(IpcCommand::ListImages) {
            self.images = imgs;
        }
        if let Ok(IpcResponse::Drivers(d)) = self.ipc.send(IpcCommand::ListDrivers) {
            self.drivers = d;
        }
        if let Ok(IpcResponse::Logs(l)) = self.ipc.send(IpcCommand::GetRecentLogs { limit: 200 }) {
            self.logs = l;
        }
    }

    fn send_action(&mut self, cmd: IpcCommand) {
        match self.ipc.send(cmd) {
            Ok(IpcResponse::Ack { message }) => {
                self.status_banner = message;
                self.refresh_all();
            }
            Ok(IpcResponse::Error { message, .. }) => {
                self.status_banner = format!("Action rejected: {}", message);
            }
            Err(err) => {
                self.status_banner = format!("Action failed: {}", err);
            }
            _ => {}
        }
    }
}

/// Enforces minimum 15px body font, 20px headings, and high contrast on dark slate canvas.
fn configure_readable_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.text_styles.insert(TextStyle::Heading, FontId::proportional(22.0));
    style.text_styles.insert(TextStyle::Body, FontId::proportional(15.0));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(15.0));
    style.text_styles.insert(TextStyle::Monospace, FontId::monospace(14.5));
    style.text_styles.insert(TextStyle::Small, FontId::proportional(14.0));
    style.spacing.item_spacing = egui::vec2(10.0, 10.0);
    style.spacing.button_padding = egui::vec2(14.0, 8.0);
    ctx.set_style(style);
    ctx.set_visuals(egui::Visuals::dark());
}

impl eframe::App for ConsoleApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.last_refresh.elapsed() >= Duration::from_secs(2) {
            self.refresh_all();
        }
        ctx.request_repaint_after(Duration::from_secs(2));

        egui::TopBottomPanel::top("top_header").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Arwan Diskless Console");
                ui.separator();
                let conn_color = if self.connected {
                    Color32::from_rgb(74, 222, 128)
                } else {
                    Color32::from_rgb(248, 113, 113)
                };
                ui.label(
                    RichText::new(if self.connected {
                        "Service IPC: Connected"
                    } else {
                        "Service IPC: Disconnected"
                    })
                    .color(conn_color)
                    .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Refresh Now").clicked() {
                        self.refresh_all();
                    }
                });
            });
            ui.label(RichText::new(&self.status_banner).color(Color32::LIGHT_GRAY));
        });

        egui::SidePanel::left("nav_sidebar")
            .exact_width(230.0)
            .show(ctx, |ui| {
                ui.add_space(8.0);
                ui.label(RichText::new("Navigation").strong().size(16.0));
                ui.separator();
                for (tab, label) in [
                    (NavTab::Dashboard, "Dashboard & Services"),
                    (NavTab::Clients, "Clients (60-Seat Fleet)"),
                    (NavTab::Images, "Master Images"),
                    (NavTab::Drivers, "Driver Repository"),
                    (NavTab::Logs, "Service Logs"),
                ] {
                    if ui.selectable_label(self.active_tab == tab, label).clicked() {
                        self.active_tab = tab;
                    }
                }
                ui.add_space(24.0);
                ui.separator();
                ui.label(
                    RichText::new(
                        "Closing this window does NOT stop ArwanDisklessService. \
                         Use Windows Service Manager (services.msc) only for full host maintenance.",
                    )
                    .size(14.0)
                    .color(Color32::from_rgb(180, 190, 205)),
                );
            });

        egui::CentralPanel::default().show(ctx, |ui| match self.active_tab {
            NavTab::Dashboard => self.render_dashboard(ui),
            NavTab::Clients => self.render_clients(ui),
            NavTab::Images => self.render_images(ui),
            NavTab::Drivers => self.render_drivers(ui),
            NavTab::Logs => self.render_logs(ui),
        });
    }
}

impl ConsoleApp {
    fn render_dashboard(&mut self, ui: &mut egui::Ui) {
        ui.heading("Server Dashboard & Component Controls");
        ui.add_space(8.0);

        let Some(snap) = self.snapshot.clone() else {
            ui.label("No telemetry received from ArwanDisklessService yet.");
            return;
        };

        egui::Grid::new("kpi_grid")
            .num_columns(4)
            .spacing([20.0, 12.0])
            .show(ui, |ui| {
                ui.label(RichText::new(format!("Clients Online: {}", snap.clients_online)).strong());
                ui.label(
                    RichText::new(format!("Active iSCSI Sessions: {}", snap.active_iscsi_sessions))
                        .strong(),
                );
                ui.label(
                    RichText::new(format!(
                        "Write-Back RAM: {:.1} MB",
                        snap.total_writeback_ram_bytes as f64 / (1024.0 * 1024.0)
                    ))
                    .strong(),
                );
                ui.label(
                    RichText::new(format!(
                        "Write-Back SSD: {:.2} GB",
                        snap.total_writeback_ssd_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
                    ))
                    .strong(),
                );
                ui.end_row();
            });

        ui.add_space(12.0);
        ui.label(format!(
            "Active Master Image (Read-Only): {}  |  Master RAM Read Cache: {:.1} / {:.1} GB  |  Service Uptime: {}s",
            snap.active_master_image,
            snap.master_ram_cache_used_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
            snap.master_ram_cache_capacity_bytes as f64 / (1024.0 * 1024.0 * 1024.0),
            snap.service_uptime_secs
        ));

        ui.add_space(16.0);
        ui.separator();
        ui.heading("Individual Network Subsystems");
        ui.label("Start, stop, or restart individual protocols without stopping the master Windows Service.");
        ui.add_space(8.0);

        let kinds = [
            ComponentKind::Dhcp,
            ComponentKind::Tftp,
            ComponentKind::HttpBoot,
            ComponentKind::Iscsi,
        ];

        egui::Grid::new("subsystems_grid")
            .striped(true)
            .num_columns(5)
            .spacing([18.0, 10.0])
            .show(ui, |ui| {
                ui.label(RichText::new("Subsystem").strong());
                ui.label(RichText::new("Bind Endpoint").strong());
                ui.label(RichText::new("State").strong());
                ui.label(RichText::new("Active / Total").strong());
                ui.label(RichText::new("Controls").strong());
                ui.end_row();

                for (idx, comp) in snap.components.iter().enumerate() {
                    let kind = kinds[idx];
                    ui.label(&comp.name);
                    ui.monospace(&comp.bind);
                    let (state_text, color) = match comp.state {
                        ComponentState::Running => ("Running", Color32::from_rgb(74, 222, 128)),
                        ComponentState::Stopped => ("Stopped", Color32::from_rgb(251, 191, 36)),
                        ComponentState::Faulted => ("Faulted", Color32::from_rgb(248, 113, 113)),
                    };
                    ui.label(RichText::new(state_text).color(color).strong());
                    ui.monospace(format!("{} / {}", comp.active_connections, comp.total_requests));
                    ui.horizontal(|ui| {
                        if ui.button("Start").clicked() {
                            self.send_action(IpcCommand::StartComponent(kind));
                        }
                        if ui.button("Stop").clicked() {
                            self.send_action(IpcCommand::StopComponent(kind));
                        }
                        if ui.button("Restart").clicked() {
                            self.send_action(IpcCommand::RestartComponent(kind));
                        }
                    });
                    ui.end_row();
                }
            });
    }

    fn render_clients(&mut self, ui: &mut egui::Ui) {
        ui.heading("Client Registry & Volatile Write-Back Status");
        ui.horizontal(|ui| {
            ui.label("Filter by PC / MAC / IP:");
            ui.text_edit_singleline(&mut self.client_search);
        });
        ui.add_space(8.0);

        let query = self.client_search.to_ascii_lowercase();
        let clients = self.clients.clone();
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("clients_table")
                .striped(true)
                .num_columns(7)
                .spacing([14.0, 8.0])
                .show(ui, |ui| {
                    for hdr in [
                        "Client",
                        "MAC Address",
                        "IP",
                        "Boot Stage",
                        "Write-Back (RAM / SSD)",
                        "Hardware Profile (NIC / GPU)",
                        "Action",
                    ] {
                        ui.label(RichText::new(hdr).strong());
                    }
                    ui.end_row();

                    for c in clients.iter().filter(|c| {
                        query.is_empty()
                            || c.client_id.to_ascii_lowercase().contains(&query)
                            || c.mac_address.to_ascii_lowercase().contains(&query)
                            || c.ip_address.to_string().contains(&query)
                    }) {
                        ui.label(&c.client_id);
                        ui.monospace(&c.mac_address);
                        ui.monospace(c.ip_address.to_string());
                        ui.label(c.stage.label());
                        ui.monospace(format!(
                            "{:.1} MB / {:.2} GB",
                            c.writeback_ram_bytes as f64 / (1024.0 * 1024.0),
                            c.writeback_ssd_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
                        ));
                        ui.label(format!("{} | {}", c.hardware.nic_name, c.hardware.gpu_name));
                        if ui.button("Reset Write-Back").clicked() {
                            self.send_action(IpcCommand::ResetClientWriteback {
                                mac_address: c.mac_address.clone(),
                            });
                        }
                        ui.end_row();
                    }
                });
        });
    }

    fn render_images(&mut self, ui: &mut egui::Ui) {
        ui.heading("Master Images (Read-Only Base)");
        ui.label("Clients read from the active master image and write deltas to volatile per-client write-back.");
        ui.add_space(8.0);

        let images = self.images.clone();
        egui::Grid::new("images_table")
            .striped(true)
            .num_columns(5)
            .spacing([16.0, 10.0])
            .show(ui, |ui| {
                for hdr in ["Image File", "Format", "Size (GB)", "Published", "State / Action"] {
                    ui.label(RichText::new(hdr).strong());
                }
                ui.end_row();

                for img in images {
                    ui.monospace(&img.file_name);
                    ui.label(&img.format);
                    ui.monospace(format!(
                        "{:.2}",
                        img.size_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
                    ));
                    ui.monospace(img.published_at_utc.format("%Y-%m-%d %H:%M UTC").to_string());
                    if img.is_active {
                        ui.label(RichText::new("Active Master").color(Color32::from_rgb(74, 222, 128)).strong());
                    } else if ui.button("Set Active").clicked() {
                        self.send_action(IpcCommand::SetActiveImage {
                            file_name: img.file_name,
                        });
                    }
                    ui.end_row();
                }
            });
    }

    fn render_drivers(&mut self, ui: &mut egui::Ui) {
        ui.heading("Local Validated Driver Repository");
        ui.label("NIC drivers are boot-critical (injected to boot.wim + OS). GPU drivers are profile-only. Vendor binaries remain vendor-signed.");
        ui.add_space(8.0);

        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("drivers_table")
                .striped(true)
                .num_columns(4)
                .spacing([16.0, 8.0])
                .show(ui, |ui| {
                    for hdr in ["INF File", "Category", "Repository Path", "Signing"] {
                        ui.label(RichText::new(hdr).strong());
                    }
                    ui.end_row();

                    for d in &self.drivers {
                        ui.monospace(&d.inf_name);
                        let cat_label = match d.category {
                            DriverCategory::NicBootCritical => "NIC (Boot-Critical)",
                            DriverCategory::GpuProfileOnly => "GPU (Profile-Only)",
                            DriverCategory::ChipsetOptional => "Chipset",
                        };
                        ui.label(cat_label);
                        ui.monospace(&d.relative_path);
                        ui.label(if d.vendor_signed { "Vendor Signed" } else { "Unverified" });
                        ui.end_row();
                    }
                });
        });
    }

    fn render_logs(&mut self, ui: &mut egui::Ui) {
        ui.heading("Master Service Log Stream");
        ui.add_space(6.0);
        egui::ScrollArea::vertical().show(ui, |ui| {
            for entry in &self.logs {
                let color = match entry.level.as_str() {
                    "ERROR" => Color32::from_rgb(248, 113, 113),
                    "WARN" => Color32::from_rgb(251, 191, 36),
                    _ => Color32::from_rgb(226, 232, 240),
                };
                ui.monospace(
                    RichText::new(format!(
                        "[{}] {:<5} {:<16} {}",
                        entry.timestamp_utc.format("%H:%M:%S"),
                        entry.level,
                        entry.component,
                        entry.message
                    ))
                    .color(color),
                );
            }
        });
    }
}
