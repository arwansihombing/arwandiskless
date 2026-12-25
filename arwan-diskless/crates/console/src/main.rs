#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod ipc_client;

use anyhow::Result;
use arwan_shared::AppConfig;

fn main() -> Result<()> {
    let cfg_path = AppConfig::default_config_path();
    let cfg = AppConfig::load_or_default(&cfg_path).unwrap_or_default();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Arwan Diskless Console — Management Companion")
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([1024.0, 680.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Arwan Diskless Console",
        options,
        Box::new(move |cc| Ok(Box::new(app::ConsoleApp::new(cc, cfg)))),
    )
    .map_err(|e| anyhow::anyhow!("eframe error: {}", e))?;

    Ok(())
}
