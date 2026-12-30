#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cleaner;
mod model;
mod scanner;
mod theme;
mod ui;

use ui::RustSweeperApp;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Rust Sweeper")
            .with_app_id("rust-sweeper")
            .with_inner_size([1160.0, 740.0])
            .with_min_inner_size([880.0, 560.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Rust Sweeper",
        options,
        Box::new(|cc| Ok(Box::new(RustSweeperApp::new(cc)))),
    )
}
