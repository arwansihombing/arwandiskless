mod dism;
mod driver_repo;
mod publisher;
mod winpe_iscsi;

use anyhow::Result;
use arwan_shared::{AppConfig, DriverCategory};
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "arwan-image-tool",
    about = "Arwan Diskless Master Image Upload Tool — capture, DISM NIC/GPU driver injection, validation, and publish"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Capture a Windows 11 reference volume into a WIM image using native dism.exe
    Capture {
        #[arg(long)]
        capture_dir: PathBuf,
        #[arg(long)]
        output_wim: PathBuf,
        #[arg(long, default_value = "ArwanWin11Master")]
        name: String,
    },
    /// Inject Boot-Critical NIC drivers into boot.wim and offline OS image, plus profile GPU drivers
    InjectDrivers {
        #[arg(long)]
        image_path: PathBuf,
        #[arg(long, default_value_t = 1)]
        index: u32,
        #[arg(long)]
        mount_dir: PathBuf,
        #[arg(long)]
        repo_dir: PathBuf,
        #[arg(long)]
        nic_pci_id: String,
        #[arg(long)]
        gpu_pci_id: Option<String>,
        #[arg(long)]
        is_winpe_boot_wim: bool,
    },
    /// Publish a validated master image to Arwan Diskless Server and optionally set active
    Publish {
        #[arg(long)]
        source_image: PathBuf,
        #[arg(long, default_value = "win11-uefi-secureboot")]
        profile_tag: String,
        #[arg(long)]
        set_active: bool,
    },
    /// Scan local driver repository and print PCI hardware ID coverage
    ScanRepo {
        #[arg(long)]
        repo_dir: PathBuf,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let cfg = AppConfig::load_or_default(&AppConfig::default_config_path()).unwrap_or_default();

    match cli.command {
        Some(Commands::Capture {
            capture_dir,
            output_wim,
            name,
        }) => {
            dism::capture_wim(&capture_dir, &output_wim, &name)?;
            println!("Captured Windows 11 image to {}", output_wim.display());
            Ok(())
        }
        Some(Commands::InjectDrivers {
            image_path,
            index,
            mount_dir,
            repo_dir,
            nic_pci_id,
            gpu_pci_id,
            is_winpe_boot_wim,
        }) => {
            let repo = driver_repo::LocalDriverRepository::scan(&repo_dir)?;
            let nic_matches = repo.find_by_pci_id(&nic_pci_id, DriverCategory::NicBootCritical);
            if nic_matches.is_empty() {
                anyhow::bail!(
                    "Boot-critical NIC driver for {} not found in local repository {}. \
                     Auto-downloading at boot is prohibited; stage official vendor INF first.",
                    nic_pci_id,
                    repo_dir.display()
                );
            }

            dism::mount_image(&image_path, index, &mount_dir)?;
            let work_res = (|| -> Result<()> {
                for drv in &nic_matches {
                    let drv_dir = repo_dir.join(&drv.relative_path);
                    let parent = drv_dir.parent().unwrap_or(&repo_dir);
                    dism::add_drivers_recursive(&mount_dir, parent)?;
                }

                if is_winpe_boot_wim {
                    winpe_iscsi::write_winpe_startnet(
                        &mount_dir,
                        &cfg.server.bind_ip.to_string(),
                        cfg.iscsi.bind_port,
                        &cfg.iscsi.target_iqn_prefix,
                    )?;
                } else if let Some(gpu_id) = gpu_pci_id {
                    // GPU drivers are non-boot-critical for SAN boot; injected only into OS profile images
                    for gpu in repo.find_by_pci_id(&gpu_id, DriverCategory::GpuProfileOnly) {
                        let drv_dir = repo_dir.join(&gpu.relative_path);
                        let parent = drv_dir.parent().unwrap_or(&repo_dir);
                        dism::add_drivers_recursive(&mount_dir, parent)?;
                    }
                }

                let installed = dism::validate_installed_drivers(&mount_dir)?;
                println!(
                    "Post-injection DISM validation succeeded ({} third-party INF entries registered).",
                    installed.len()
                );
                Ok(())
            })();

            match work_res {
                Ok(_) => dism::unmount_image(&mount_dir, true)?,
                Err(err) => {
                    let _ = dism::unmount_image(&mount_dir, false);
                    return Err(err);
                }
            }
            Ok(())
        }
        Some(Commands::Publish {
            source_image,
            profile_tag,
            set_active,
        }) => {
            publisher::publish_master_image(&cfg, &source_image, &profile_tag, set_active)?;
            println!("Published {} to Arwan Diskless Server.", source_image.display());
            Ok(())
        }
        Some(Commands::ScanRepo { repo_dir }) => {
            let repo = driver_repo::LocalDriverRepository::scan(&repo_dir)?;
            println!("Scanned {} validated local INF packages:", repo.entries.len());
            for e in &repo.entries {
                println!(
                    "  - [{:?}] {} ({}) HWIDs: {}",
                    e.category,
                    e.inf_name,
                    e.relative_path,
                    e.hardware_ids.join(", ")
                );
            }
            Ok(())
        }
        None => run_desktop_gui(cfg),
    }
}

fn run_desktop_gui(cfg: AppConfig) -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Arwan Diskless — Master Image Upload Tool")
            .with_inner_size([1080.0, 720.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Arwan Image Tool",
        options,
        Box::new(move |cc| {
            let mut style = (*cc.egui_ctx.style()).clone();
            style
                .text_styles
                .insert(egui::TextStyle::Body, egui::FontId::proportional(15.0));
            style
                .text_styles
                .insert(egui::TextStyle::Button, egui::FontId::proportional(15.0));
            style
                .text_styles
                .insert(egui::TextStyle::Heading, egui::FontId::proportional(21.0));
            cc.egui_ctx.set_style(style);
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(ImageToolGui::new(cfg)))
        }),
    )
    .map_err(|e| anyhow::anyhow!("eframe error: {}", e))
}

struct ImageToolGui {
    cfg: AppConfig,
    image_path: String,
    mount_dir: String,
    nic_pci_id: String,
    gpu_pci_id: String,
    profile_tag: String,
    set_active: bool,
    log_output: String,
}

impl ImageToolGui {
    fn new(cfg: AppConfig) -> Self {
        Self {
            cfg,
            image_path: r"D:\Staging\win11-24h2-valorant-clean.raw".into(),
            mount_dir: r"D:\Staging\Mount".into(),
            nic_pci_id: r"PCI\VEN_10EC&DEV_8125".into(),
            gpu_pci_id: r"PCI\VEN_10DE&DEV_2882".into(),
            profile_tag: "win11-uefi-secureboot-rtx4060".into(),
            set_active: true,
            log_output: "Ready. Select a master image to validate, inject drivers via dism.exe, or publish to server.\n".into(),
        }
    }
}

impl eframe::App for ImageToolGui {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Arwan Diskless — Master Image Upload Tool");
            ui.label("Offline DISM driver injection (NIC boot-critical vs GPU profile-only) & Master Image Publisher");
            ui.separator();

            egui::Grid::new("tool_form")
                .num_columns(2)
                .spacing([14.0, 10.0])
                .show(ui, |ui| {
                    ui.label("Master Image Path (WIM/VHDX/RAW):");
                    ui.text_edit_singleline(&mut self.image_path);
                    ui.end_row();

                    ui.label("Offline DISM Mount Folder:");
                    ui.text_edit_singleline(&mut self.mount_dir);
                    ui.end_row();

                    ui.label("Boot-Critical NIC PCI ID:");
                    ui.text_edit_singleline(&mut self.nic_pci_id);
                    ui.end_row();

                    ui.label("Profile-Only GPU PCI ID:");
                    ui.text_edit_singleline(&mut self.gpu_pci_id);
                    ui.end_row();

                    ui.label("Hardware Profile Tag:");
                    ui.text_edit_singleline(&mut self.profile_tag);
                    ui.end_row();
                });

            ui.checkbox(&mut self.set_active, "Set as Active Master Image after publish");
            ui.add_space(10.0);

            ui.horizontal(|ui| {
                if ui.button("Scan Local Driver Repo").clicked() {
                    match driver_repo::LocalDriverRepository::scan(&self.cfg.storage.driver_repo_dir) {
                        Ok(repo) => {
                            self.log_output.push_str(&format!(
                                "Found {} validated INF entries in {}\n",
                                repo.entries.len(),
                                self.cfg.storage.driver_repo_dir.display()
                            ));
                        }
                        Err(e) => self.log_output.push_str(&format!("Repo scan failed: {:#}\n", e)),
                    }
                }
                if ui.button("Publish Image to Server").clicked() {
                    let src = PathBuf::from(&self.image_path);
                    match publisher::publish_master_image(
                        &self.cfg,
                        &src,
                        &self.profile_tag,
                        self.set_active,
                    ) {
                        Ok(_) => self
                            .log_output
                            .push_str("Published master image and notified ArwanDisklessService.\n"),
                        Err(e) => self.log_output.push_str(&format!("Publish failed: {:#}\n", e)),
                    }
                }
            });

            ui.add_space(10.0);
            ui.separator();
            ui.label("Operation Log:");
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.monospace(&self.log_output);
            });
        });
    }
}
