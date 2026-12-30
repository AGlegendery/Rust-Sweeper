#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cleaner;
mod model;
mod scanner;
mod theme;
mod ui;

use ui::RustSweeperApp;

fn main() -> eframe::Result<()> {
    // Keep at least one core free for the GUI/compositor event loop during heavy scans
    let worker_threads = std::thread::available_parallelism()
        .map(|n| n.get().saturating_sub(1).clamp(1, 8))
        .unwrap_or(4);
    let _ = rayon::ThreadPoolBuilder::new()
        .num_threads(worker_threads)
        .build_global();

    let options = eframe::NativeOptions {
        // On Linux/Wayland, Mesa's eglSwapBuffers with swap_interval=1 (vsync=true) can block
        // the main event loop indefinitely when the window is occluded or on another workspace,
        // preventing xdg_wm_base::pong replies and triggering Hyprland's ANR dialog.
        // Wayland compositors already present tear-free frames.
        vsync: !cfg!(target_os = "linux"),
        viewport: egui::ViewportBuilder::default()
            .with_title("Rust Sweeper")
            .with_app_id("rust-sweeper")
            .with_inner_size([1160.0, 740.0])
            .with_min_inner_size([880.0, 560.0]),
        ..Default::default()
    };

    let initial_path = std::env::args().nth(1).map(std::path::PathBuf::from);

    eframe::run_native(
        "Rust Sweeper",
        options,
        Box::new(move |cc| Ok(Box::new(RustSweeperApp::new(cc, initial_path)))),
    )
}
