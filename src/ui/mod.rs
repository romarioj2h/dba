//! UI layout and panels.

pub mod cells;
pub mod data_tab;
pub mod query_tab;
pub mod sidebar;
pub mod tab_bar;
pub mod tables;
pub mod widgets;
pub mod workspace;

use crate::app::{DbaApp, StatusKind};
use crate::settings::Theme;
use eframe::egui;

pub fn render(app: &mut DbaApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let mut requested_theme: Option<Theme> = None;

    egui::Panel::top("top_bar").show(ui, |ui| {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add(
                egui::Image::new((app.icon_texture.id(), egui::vec2(26.0, 26.0)))
                    .corner_radius(6.0),
            );
            ui.add_space(2.0);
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
                ui.separator();
                egui::ComboBox::from_id_salt("theme_selector")
                    .selected_text(app.settings.theme.label())
                    .width(76.0)
                    .show_ui(ui, |ui| {
                        for theme in [Theme::Dark, Theme::Light] {
                            if ui
                                .selectable_label(app.settings.theme == theme, theme.label())
                                .clicked()
                            {
                                requested_theme = Some(theme);
                            }
                        }
                    });
                ui.label(egui::RichText::new("Theme:").weak());
            });
        });
        ui.add_space(4.0);
    });
    if let Some(theme) = requested_theme {
        app.set_theme(&ctx, theme);
    }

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
