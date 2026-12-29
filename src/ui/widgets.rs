//! Reusable widgets: result grid and error/empty placeholders.

use crate::db::QueryResult;
use eframe::egui;

/// Render a scrollable, striped data grid with selectable cells.
pub fn result_grid(
    ui: &mut egui::Ui,
    id_salt: &str,
    columns: &[String],
    rows: &[Vec<String>],
) {
    egui::ScrollArea::both()
        .id_salt(id_salt)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new(id_salt)
                .striped(true)
                .spacing([18.0, 5.0])
                .min_col_width(40.0)
                .show(ui, |ui| {
                    for (idx, column) in columns.iter().enumerate() {
                        let _ = idx;
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(column).strong().color(
                                    ui.visuals().strong_text_color(),
                                ),
                            )
                            .selectable(true),
                        );
                    }
                    ui.end_row();
                    for row in rows {
                        for cell in row {
                            if cell == "NULL" {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new("NULL").italics().weak(),
                                    )
                                    .selectable(true),
                                );
                            } else {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(cell).monospace(),
                                    )
                                    .selectable(true),
                                );
                            }
                        }
                        ui.end_row();
                    }
                });
        });
}

/// Render an empty-query-result banner.
pub fn result_banner(ui: &mut egui::Ui, result: &QueryResult) {
    if result.columns.is_empty() {
        ui.label(
            egui::RichText::new(&result.message)
                .color(egui::Color32::from_rgb(40, 150, 85)),
        );
    } else {
        let suffix = if result.truncated {
            " (result truncated)"
        } else {
            ""
        };
        ui.label(
            egui::RichText::new(format!("{} row(s){suffix}", result.rows.len())).weak(),
        );
    }
}

pub fn error_label(ui: &mut egui::Ui, message: &str) {
    ui.add(
        egui::Label::new(
            egui::RichText::new(format!("✖ {message}"))
                .color(egui::Color32::from_rgb(210, 65, 65)),
        )
        .wrap(),
    );
}
