//! Main workspace: database selector, table list, workspace tab strip and active tab.

use crate::app::{DbaApp, StatusMessage};
use crate::session::Session;
use crate::tabs::{TableTab, TableTabView, WorkspaceTab};
use crate::ui::{data_tab, query_tab, tab_bar, tables};
use eframe::egui;

pub fn render(app: &mut DbaApp, ui: &mut egui::Ui) {
    let DbaApp {
        session,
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
            tables::render_tables_list(session, dialogs_open, ui);
        });

    egui::CentralPanel::default().show(ui, |ui| {
        tab_bar::render(session, ui);
        ui.separator();
        render_active_tab(session, status, dialogs_open, ui);
    });
}

fn render_active_tab(
    session: &mut Session,
    status: &mut StatusMessage,
    dialogs_open: bool,
    ui: &mut egui::Ui,
) {
    let Some(pos) = session.active_tab_index() else {
        ui.add_space(28.0);
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new("No open tabs").strong());
            ui.label(
                egui::RichText::new(
                    "Click a table in the left panel or use “+ Query” to open a tab.",
                )
                .weak(),
            );
        });
        return;
    };
    let selected_database = session.selected_database.clone();
    let mut tab = session.tabs.remove(pos);
    let mut reload_browser = false;

    match &mut tab {
        WorkspaceTab::Table(table_tab) => {
            render_table_tab_header(table_tab, dialogs_open, ui);
            match table_tab.view {
                TableTabView::Data => data_tab::render(table_tab, &mut session.db, ui),
                TableTabView::Schema => render_schema_tab(table_tab, ui),
            }
        }
        WorkspaceTab::Query(query_tab) => {
            reload_browser = query_tab::render_query_tab(
                query_tab,
                &mut session.db,
                &selected_database,
                &session.autocomplete,
                ui,
            );
            if let Some(outcome) = query_tab.query.run_status.take() {
                *status = match outcome {
                    Ok(msg) => StatusMessage::success(msg),
                    Err(err) => StatusMessage::error(err),
                };
            }
        }
    }

    session.tabs.insert(pos, tab);
    if reload_browser {
        session.reload_tables();
    }
}

fn render_table_tab_header(tab: &mut TableTab, dialogs_open: bool, ui: &mut egui::Ui) {
    if !dialogs_open && !ui.text_edit_focused() {
        let mut new_view: Option<TableTabView> = None;
        ui.input_mut(|input| {
            if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
                new_view = Some(TableTabView::Schema);
            } else if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
                new_view = Some(TableTabView::Data);
            }
        });
        if let Some(view) = new_view {
            tab.view = view;
        }
    }
    ui.horizontal(|ui| {
        ui.selectable_value(&mut tab.view, TableTabView::Data, "▤ Data");
        ui.selectable_value(&mut tab.view, TableTabView::Schema, "⚙ Schema");
        ui.separator();
        ui.label(
            egui::RichText::new(format!("{}.{}", tab.database, tab.table))
                .weak()
                .small(),
        );
        if tab.kind == "view" {
            ui.label(egui::RichText::new("(view)").weak().small());
        }
    });
    ui.separator();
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
                "Open tables and queries in tabs, browse rows and columns, edit rows inline \
                 and run SQL queries.",
            )
            .weak(),
        );
    });
}

fn render_schema_tab(tab: &TableTab, ui: &mut egui::Ui) {
    ui.label(egui::RichText::new(format!("Schema for “{}”", tab.table)).strong());
    ui.add_space(6.0);
    ui.label(egui::RichText::new("COLUMNS").small().weak());
    ui.add_space(2.0);
    if tab.schema_columns.is_empty() {
        ui.label(egui::RichText::new("No column information available.").weak());
    } else {
        egui::ScrollArea::horizontal()
            .id_salt(("schema_columns_scroll", tab.id))
            .show(ui, |ui| {
                egui::Grid::new(("schema_columns_grid", tab.id))
                    .striped(true)
                    .spacing([18.0, 5.0])
                    .show(ui, |ui| {
                        for header in ["#", "Name", "Type", "Nullable", "Default", "Key", "Extra"] {
                            ui.label(egui::RichText::new(header).strong());
                        }
                        ui.end_row();
                        for (idx, col) in tab.schema_columns.iter().enumerate() {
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
    match &tab.schema_sql {
        Some(sql) => {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                egui::ScrollArea::horizontal()
                    .id_salt(("schema_sql_scroll", tab.id))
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
