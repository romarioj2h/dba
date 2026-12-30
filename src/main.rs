//! DBA — native database admin tool built with Rust and egui.

mod app;
mod autocomplete;
mod db;
mod db_introspect;
mod db_value;
mod desktop;
mod icon;
mod model;
mod query;
mod row_edit;
mod session;
mod settings;
mod tabs;
mod ui;

use app::DbaApp;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 780.0])
            .with_min_inner_size([900.0, 600.0])
            .with_app_id("dba")
            .with_icon(icon::app_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "DBA — Database Admin",
        options,
        Box::new(|cc| Ok(Box::new(DbaApp::new(cc)))),
    )
}
