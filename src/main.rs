//! DBA — native database admin tool built with Rust and egui.

mod app;
mod db;
mod db_value;
mod model;
mod query;
mod session;
mod ui;

use app::DbaApp;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 780.0])
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "DBA — Database Admin",
        options,
        Box::new(|cc| Ok(Box::new(DbaApp::new(cc)))),
    )
}
