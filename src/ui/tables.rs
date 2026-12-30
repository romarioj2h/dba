//! Table list panel with keyboard navigation.

use crate::db::TableInfo;
use crate::session::Session;
use crate::ui::widgets;
use eframe::egui;

pub fn render_tables_list(session: &mut Session, dialogs_open: bool, ui: &mut egui::Ui) {
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(format!("TABLES · {}", session.selected_database))
            .small()
            .weak(),
    )
    .on_hover_text("Use ↑/↓ or Home/End to highlight tables, Enter to open");
    ui.add_space(2.0);
    let filter_response = ui.add(
        egui::TextEdit::singleline(&mut session.table_filter)
            .id(egui::Id::new("table_filter_input"))
            .hint_text("Filter tables…")
            .desired_width(f32::INFINITY),
    );
    ui.add_space(4.0);
    let filter = session.table_filter.trim().to_lowercase();
    let tables: Vec<TableInfo> = session
        .tables
        .iter()
        .filter(|t| filter.is_empty() || t.name.to_lowercase().contains(&filter))
        .cloned()
        .collect();

    let current_idx = session
        .highlighted_table
        .as_ref()
        .and_then(|sel| tables.iter().position(|t| &t.name == sel));
    let mut scroll_selected = false;

    // Arrow Down in the search box jumps into the filtered table list.
    if filter_response.has_focus() && !dialogs_open {
        let down = ui.input_mut(|input| {
            input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)
        });
        if down {
            if let Some(idx) =
                widgets::moved_index(current_idx, widgets::ListNav::Next, tables.len())
            {
                session.highlight_table(tables[idx].name.clone());
                scroll_selected = true;
                filter_response.surrender_focus();
            }
        }
    }

    // Arrows only move the highlight; rows are loaded when Enter is pressed.
    if let Some(nav) = widgets::consume_list_nav(ui, !dialogs_open) {
        if let Some(idx) = widgets::moved_index(current_idx, nav, tables.len()) {
            session.highlight_table(tables[idx].name.clone());
            scroll_selected = true;
        }
    }
    let open_highlighted = !dialogs_open
        && !ui.text_edit_focused()
        && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
    if open_highlighted {
        if let Some(name) = session.highlighted_table.clone() {
            session.select_table(name);
            scroll_selected = true;
        }
    }

    let picked = egui::ScrollArea::vertical()
        .id_salt("tables_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let mut picked: Option<String> = None;
            if tables.is_empty() {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(if session.tables.is_empty() {
                        "No tables in this database."
                    } else {
                        "No tables match the filter."
                    })
                    .weak(),
                );
            }
            for table in &tables {
                let highlighted =
                    session.highlighted_table.as_deref() == Some(table.name.as_str());
                let opened = session.selected_table.as_deref() == Some(table.name.as_str());
                let icon = if table.kind == "view" { "◧" } else { "▤" };
                let label = if opened {
                    format!("{icon} {}  ●", table.name)
                } else {
                    format!("{icon} {}", table.name)
                };
                let resp = ui
                    .selectable_label(highlighted, label)
                    .on_hover_text(format!("{} ({})", table.name, table.kind));
                if highlighted && scroll_selected {
                    resp.scroll_to_me(Some(egui::Align::Center));
                }
                if resp.clicked() {
                    picked = Some(table.name.clone());
                }
            }
            picked
        })
        .inner;
    if let Some(name) = picked {
        session.select_table(name);
    }
    if let Some(err) = &session.table_error {
        ui.add_space(4.0);
        ui.colored_label(egui::Color32::from_rgb(210, 65, 65), format!("✖ {err}"));
    }
}
