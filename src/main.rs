#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod advisor;
mod app;
mod cleaner;
mod explainer;
mod history;
mod scanner;
#[cfg(test)]
mod tests;
mod ui;

use app::DiskLensApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("DiskLens - Smart Disk Analyzer & Cleanup Advisor")
        .with_inner_size([1180.0, 760.0])
        .with_min_inner_size([860.0, 560.0])
        .with_resizable(true);

    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../disklens.png")) {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "DiskLens",
        options,
        Box::new(|cc| Ok(Box::new(DiskLensApp::new(cc)))),
    )
}
