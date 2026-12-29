//! Main workspace: database selector, table list, data/schema/query tabs.

use crate::app::{DbaApp, MainTab};
use crate::db::TableInfo;
use crate::session::Session;
use crate::ui::{query_tab, widgets};
use eframe::egui;

pub fn render(app: &mut DbaApp, ui: &mut egui::Ui) {
    let DbaApp {
        session,
        tab,
        query,
        status,
        form,
        pending_delete,
        ..
    } = app;
    let dialogs_open = form.is_some() || pending_delete.is_some();
    let Some(session) = session.as_mut() else {
        render_welcome(ui);
        return;
    };

    let database_names = session.db.databases.clone();
    let mut switch_to: Option<String> = None;
    let mut refresh = false;
    ui.horizontal_wrapped(|ui| {
        ui.heading(&session.connection_name);
        ui.add(
            egui::Label::new(egui::RichText::new(&session.endpoint).weak().small()).truncate(),
        );
        ui.separator();
        ui.label("Database:");
        egui::ComboBox::from_id_salt("database_selector")
            .selected_text(session.selected_database.clone())
            .width(140.0)
            .show_ui(ui, |ui| {
                let current = session.selected_database.clone();
                for name in &database_names {
                    if ui
                        .selectable_label(current == *name, name)
                        .clicked()
                        && current != *name
                    {
                        switch_to = Some(name.clone());
                    }
                }
            });
        if ui.button("⟳ Refresh").clicked() {
            refresh = true;
        }
    });
    if let Some(name) = switch_to {
        session.switch_database(name);
    }
    if refresh {
        session.reload_tables();
    }
    ui.separator();

    egui::Panel::left("tables_panel")
        .default_size(230.0)
        .min_size(170.0)
        .max_size(360.0)
        .show(ui, |ui| {
            render_tables_list(session, dialogs_open, ui);
        });

    egui::CentralPanel::default().show(ui, |ui| {
        // Left/Right cycle through Data / Schema / Query unless typing.
        if !dialogs_open && !ui.text_edit_focused() {
            let mut new_tab: Option<MainTab> = None;
            ui.input_mut(|input| {
                if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
                    new_tab = Some(next_tab(*tab, true));
                } else if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
                    new_tab = Some(next_tab(*tab, false));
                }
            });
            if let Some(next) = new_tab {
                *tab = next;
            }
        }
        ui.horizontal(|ui| {
            ui.selectable_value(tab, MainTab::Data, "▤ Data");
            ui.selectable_value(tab, MainTab::Schema, "⚙ Schema");
            ui.selectable_value(tab, MainTab::Query, "▶ Query");
        });
        ui.separator();
        match tab {
            MainTab::Data => render_data_tab(session, ui),
            MainTab::Schema => render_schema_tab(session, ui),
            MainTab::Query => {
                query_tab::render_query_tab(query, session, ui);
                if let Some(outcome) = query.run_status.take() {
                    *status = match outcome {
                        Ok(msg) => crate::app::StatusMessage::success(msg),
                        Err(err) => crate::app::StatusMessage::error(err),
                    };
                }
            }
        }
    });
}

fn next_tab(tab: MainTab, forward: bool) -> MainTab {
    const ORDER: [MainTab; 3] = [MainTab::Data, MainTab::Schema, MainTab::Query];
    let idx = ORDER.iter().position(|t| *t == tab).unwrap_or(0);
    let next = if forward {
        (idx + 1) % ORDER.len()
    } else {
        (idx + ORDER.len() - 1) % ORDER.len()
    };
    ORDER[next]
}

fn render_welcome(ui: &mut egui::Ui) {
    ui.vertical_centered(|ui| {
        ui.add_space(70.0);
        ui.label(
            egui::RichText::new("Welcome to DBA")
                .size(30.0)
                .strong()
                .color(egui::Color32::from_rgb(64, 132, 224)),
        );
        ui.add_space(8.0);
        ui.label("A native database admin tool for MySQL.");
        ui.add_space(20.0);
        ui.label("Get started:");
        ui.label("1. Click “+ New Connection” in the sidebar.");
        ui.label("2. Enter the host, port, user, password and optional database.");
        ui.label("3. Press Open (or double-click the connection).");
        ui.add_space(20.0);
        ui.label(
            egui::RichText::new(
                "Browse databases, tables and columns, page through table rows, \
                 inspect table schemas and run SQL queries.",
            )
            .weak(),
        );
    });
}

fn render_tables_list(session: &mut Session, dialogs_open: bool, ui: &mut egui::Ui) {
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(format!("TABLES · {}", session.selected_database))
            .small()
            .weak(),
    )
    .on_hover_text("Use ↑/↓ or Home/End to move between tables");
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
        .selected_table
        .as_ref()
        .and_then(|sel| tables.iter().position(|t| &t.name == sel));
    let mut scroll_selected = false;

    // Arrow Down in the search box jumps into the filtered table list.
    if filter_response.has_focus() && !dialogs_open {
        let down = ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown));
        if down {
            if let Some(idx) = widgets::moved_index(current_idx, widgets::ListNav::Next, tables.len())
            {
                let name = tables[idx].name.clone();
                if session.selected_table.as_deref() != Some(name.as_str()) {
                    session.select_table(name);
                }
                scroll_selected = true;
                filter_response.surrender_focus();
            }
        }
    }

    if let Some(nav) = widgets::consume_list_nav(ui, !dialogs_open) {
        if let Some(idx) = widgets::moved_index(current_idx, nav, tables.len()) {
            let name = tables[idx].name.clone();
            if session.selected_table.as_deref() != Some(name.as_str()) {
                session.select_table(name);
            }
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
                let selected = session.selected_table.as_deref() == Some(table.name.as_str());
                let icon = if table.kind == "view" { "◧" } else { "▤" };
                let resp = ui
                    .selectable_label(selected, format!("{icon} {}", table.name))
                    .on_hover_text(format!("{} ({})", table.name, table.kind));
                if selected && scroll_selected {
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

fn render_data_tab(session: &mut Session, ui: &mut egui::Ui) {
    let Some(table) = session.selected_table.clone() else {
        ui.add_space(24.0);
        ui.label(
            egui::RichText::new("Select a table from the left panel to view its rows.").weak(),
        );
        return;
    };
    let page = session.table_view.page;
    let total_rows = session.table_view.total_rows;
    let page_size = session.table_view.page_size;
    let pages = session.page_count().max(1);
    let mut new_page: Option<usize> = None;
    let mut new_page_size: Option<usize> = None;
    let mut reload = false;

    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(&table).strong());
        ui.label(egui::RichText::new(format!("{total_rows} row(s)")).weak());
        ui.separator();
        if ui
            .add_enabled(page > 0, egui::Button::new("◀ Prev"))
            .clicked()
        {
            new_page = Some(page.saturating_sub(1));
        }
        ui.label(format!("Page {} / {}", page + 1, pages));
        if ui
            .add_enabled(page + 1 < pages, egui::Button::new("Next ▶"))
            .clicked()
        {
            new_page = Some(page + 1);
        }
        ui.separator();
        ui.label("Rows per page:");
        egui::ComboBox::from_id_salt("page_size_selector")
            .selected_text(page_size.to_string())
            .width(64.0)
            .show_ui(ui, |ui| {
                for size in [10usize, 25, 50, 100, 250] {
                    if ui.selectable_label(page_size == size, size.to_string()).clicked() {
                        new_page_size = Some(size);
                    }
                }
            });
        if ui.button("⟳").on_hover_text("Reload rows").clicked() {
            reload = true;
        }
    });

    if let Some(size) = new_page_size {
        session.set_page_size(size);
    } else if let Some(target) = new_page {
        session.set_page(target);
    } else if reload {
        session.reload_table();
    }

    ui.add_space(4.0);
    if let Some(err) = &session.table_error {
        widgets::error_label(ui, err);
        return;
    }
    let result = session.current_page();
    if result.columns.is_empty() {
        ui.label(egui::RichText::new("This table has no columns.").weak());
    } else if result.rows.is_empty() {
        ui.add_space(12.0);
        ui.label(egui::RichText::new("No rows on this page.").weak());
        widgets::result_grid(ui, "table_rows_grid", &result.columns, &result.rows);
    } else {
        widgets::result_grid(ui, "table_rows_grid", &result.columns, &result.rows);
    }
}

fn render_schema_tab(session: &mut Session, ui: &mut egui::Ui) {
    let Some(table) = session.selected_table.clone() else {
        ui.add_space(24.0);
        ui.label(egui::RichText::new("Select a table to inspect its schema.").weak());
        return;
    };
    ui.label(egui::RichText::new(format!("Schema for “{table}”")).strong());
    ui.add_space(6.0);
    ui.label(egui::RichText::new("COLUMNS").small().weak());
    ui.add_space(2.0);
    if session.schema_columns.is_empty() {
        ui.label(egui::RichText::new("No column information available.").weak());
    } else {
        egui::ScrollArea::horizontal()
            .id_salt("schema_columns_scroll")
            .show(ui, |ui| {
                egui::Grid::new("schema_columns_grid")
                    .striped(true)
                    .spacing([18.0, 5.0])
                    .show(ui, |ui| {
                        for header in ["#", "Name", "Type", "Nullable", "Default", "Key", "Extra"] {
                            ui.label(egui::RichText::new(header).strong());
                        }
                        ui.end_row();
                        for (idx, col) in session.schema_columns.iter().enumerate() {
                            ui.label((idx + 1).to_string());
                            ui.label(egui::RichText::new(&col.name).monospace());
                            let type_text = if col.col_type.is_empty() {
                                "—".to_string()
                            } else {
                                col.col_type.clone()
                            };
                            ui.label(egui::RichText::new(type_text).monospace());
                            ui.label(if col.nullable { "YES" } else { "NO" });
                            ui.label(
                                egui::RichText::new(
                                    col.default_value.as_deref().unwrap_or("—"),
                                )
                                .monospace(),
                            );
                            let key_text = match col.key.as_str() {
                                "PRI" => "PK",
                                "UNI" => "UNI",
                                "MUL" => "MUL",
                                _ => "—",
                            };
                            ui.label(key_text);
                            let extra = if col.extra.is_empty() { "—" } else { col.extra.as_str() };
                            ui.label(egui::RichText::new(extra).monospace());
                            ui.end_row();
                        }
                    });
            });
    }
    ui.add_space(12.0);
    ui.label(egui::RichText::new("CREATE STATEMENT").small().weak());
    ui.add_space(2.0);
    match &session.schema_sql {
        Some(sql) => {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                egui::ScrollArea::horizontal()
                    .id_salt("schema_sql_scroll")
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(egui::RichText::new(sql).monospace())
                                .selectable(true),
                        );
                    });
            });
        }
        None => {
            ui.label(egui::RichText::new("No CREATE statement available.").weak());
        }
    }
}
