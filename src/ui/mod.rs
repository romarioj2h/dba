//! UI layout and panels.

pub mod query_tab;
pub mod sidebar;
pub mod widgets;
pub mod workspace;

use crate::app::{DbaApp, StatusKind};
use eframe::egui;

pub fn render(app: &mut DbaApp, ui: &mut egui::Ui) {
    egui::Panel::top("top_bar").show(ui, |ui| {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("DBA")
                    .size(20.0)
                    .strong()
                    .color(egui::Color32::from_rgb(64, 132, 224)),
            );
            ui.label(egui::RichText::new("Database Admin").weak());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(session) = &app.session {
                    ui.label(
                        egui::RichText::new(format!("● {}", session.connection_name))
                            .color(egui::Color32::from_rgb(60, 170, 100)),
                    );
                } else {
                    ui.label(egui::RichText::new("Not connected").weak());
                }
            });
        });
        ui.add_space(4.0);
    });

    egui::Panel::bottom("status_bar").show(ui, |ui| {
        ui.add_space(2.0);
        let color = match app.status.kind {
            StatusKind::Info => ui.visuals().text_color(),
            StatusKind::Success => egui::Color32::from_rgb(40, 150, 85),
            StatusKind::Error => egui::Color32::from_rgb(210, 65, 65),
        };
        ui.add(
            egui::Label::new(egui::RichText::new(&app.status.text).color(color)).truncate(),
        );
        ui.add_space(2.0);
    });

    egui::Panel::left("sidebar")
        .default_size(300.0)
        .min_size(240.0)
        .max_size(420.0)
        .show(ui, |ui| {
            sidebar::render(app, ui);
        });

    egui::CentralPanel::default().show(ui, |ui| {
        workspace::render(app, ui);
    });

    sidebar::render_connection_form(app, ui.ctx());
    sidebar::render_delete_confirm(app, ui.ctx());
}
