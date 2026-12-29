//! Reusable widgets: result grid and error/empty placeholders.

use crate::db::QueryResult;
use eframe::egui;

/// Direction requested by keyboard list navigation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListNav {
    Next,
    Prev,
    First,
    Last,
}

/// Consume Up/Down/Home/End when keyboard navigation is allowed (i.e. no text
/// field is focused and no dialog is open).
pub fn consume_list_nav(ui: &egui::Ui, enabled: bool) -> Option<ListNav> {
    if !enabled || ui.text_edit_focused() {
        return None;
    }
    ui.input_mut(|input| {
        if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
            Some(ListNav::Next)
        } else if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
            Some(ListNav::Prev)
        } else if input.consume_key(egui::Modifiers::NONE, egui::Key::Home) {
            Some(ListNav::First)
        } else if input.consume_key(egui::Modifiers::NONE, egui::Key::End) {
            Some(ListNav::Last)
        } else {
            None
        }
    })
}

/// Compute the destination index for a navigation key, clamped to the list.
/// Returns `None` for an empty list.
pub fn moved_index(current: Option<usize>, nav: ListNav, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let last = len - 1;
    let index = match nav {
        ListNav::Next => match current {
            Some(i) => (i + 1).min(last),
            None => 0,
        },
        ListNav::Prev => match current {
            Some(i) => i.saturating_sub(1),
            None => last,
        },
        ListNav::First => 0,
        ListNav::Last => last,
    };
    Some(index)
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_clamps_and_handles_empty_lists() {
        assert_eq!(moved_index(Some(0), ListNav::Next, 3), Some(1));
        assert_eq!(moved_index(Some(2), ListNav::Next, 3), Some(2));
        assert_eq!(moved_index(Some(0), ListNav::Prev, 3), Some(0));
        assert_eq!(moved_index(Some(1), ListNav::Prev, 3), Some(0));
        assert_eq!(moved_index(None, ListNav::Next, 3), Some(0));
        assert_eq!(moved_index(None, ListNav::Prev, 3), Some(2));
        assert_eq!(moved_index(Some(1), ListNav::First, 3), Some(0));
        assert_eq!(moved_index(Some(1), ListNav::Last, 3), Some(2));
        assert_eq!(moved_index(Some(0), ListNav::Next, 0), None);
        assert_eq!(moved_index(None, ListNav::First, 0), None);
    }
}
