//! Connection sidebar and connection dialogs.

use crate::app::{draft_from_form, DbaApp};
use crate::db;
use crate::ui::widgets;
use eframe::egui;

const OK_COLOR: egui::Color32 = egui::Color32::from_rgb(40, 150, 85);
const ERR_COLOR: egui::Color32 = egui::Color32::from_rgb(210, 65, 65);

pub fn render(app: &mut DbaApp, ui: &mut egui::Ui) {
    ui.add_space(8.0);
    if ui
        .add(
            egui::Button::new(egui::RichText::new("+ New Connection").strong())
                .min_size(egui::vec2(ui.available_width(), 30.0)),
        )
        .clicked()
    {
        app.open_new_form();
    }
    ui.add_space(8.0);
    ui.label(egui::RichText::new("SAVED CONNECTIONS").small().weak());
    ui.add_space(4.0);

    let reserved = 170.0;
    let list_height = (ui.available_height() - reserved).max(80.0);
    let ids: Vec<String> = app
        .store
        .connections
        .iter()
        .map(|c| c.id.clone())
        .collect();

    // Up/Down navigate the connection list while disconnected; once connected,
    // arrow keys drive the table list and workspace tabs.
    let dialogs_open = app.form.is_some() || app.pending_delete.is_some();
    let nav_enabled = !dialogs_open && app.session.is_none();
    let current_idx = app
        .selected_connection
        .as_ref()
        .and_then(|sel| ids.iter().position(|id| id == sel));
    let mut scroll_selected = false;
    if let Some(nav) = widgets::consume_list_nav(ui, nav_enabled) {
        if let Some(idx) = widgets::moved_index(current_idx, nav, ids.len()) {
            let new_id = ids[idx].clone();
            if app.selected_connection.as_deref() != Some(new_id.as_str()) {
                app.selected_connection = Some(new_id);
                app.connection_test = None;
            }
            scroll_selected = true;
        }
    }
    let open_selected = nav_enabled
        && !ui.text_edit_focused()
        && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter));

    egui::ScrollArea::vertical()
        .id_salt("connections_list")
        .max_height(list_height)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            if ids.is_empty() {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(
                        "No connections yet.\nClick “+ New Connection” to add a MySQL server.",
                    )
                    .weak(),
                );
            }
            for id in &ids {
                let Some(conn) = app.store.get(id).cloned() else {
                    continue;
                };
                let selected = app.selected_connection.as_deref() == Some(id.as_str());
                let connected = app
                    .session
                    .as_ref()
                    .is_some_and(|s| s.connection_id == *id);
                let marker = if connected { "●" } else { "○" };
                let label = format!("{marker} {}", conn.name);
                let response = ui.selectable_label(selected, label);
                if selected && scroll_selected {
                    response.scroll_to_me(Some(egui::Align::Center));
                }
                if response.clicked() {
                    app.selected_connection = Some(id.clone());
                    app.connection_test = None;
                }
                if response.double_clicked() {
                    app.connect(id);
                }
                let target = if conn.database.trim().is_empty() {
                    conn.endpoint()
                } else {
                    format!("{} / {}", conn.endpoint(), conn.database.trim())
                };
                ui.indent(("conn_target", id), |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(target).small().weak()).truncate());
                });
                if let Some((tested_id, outcome)) = &app.connection_test {
                    if tested_id == id {
                        match outcome {
                            Ok(msg) => {
                                ui.colored_label(OK_COLOR, format!("✔ {msg}"));
                            }
                            Err(err) => {
                                ui.colored_label(ERR_COLOR, format!("✖ {err}"));
                            }
                        }
                    }
                }
                ui.add_space(4.0);
            }
        });

    if open_selected {
        if let Some(id) = app.selected_connection.clone() {
            let already_connected = app
                .session
                .as_ref()
                .is_some_and(|s| s.connection_id == id);
            if !already_connected {
                app.connect(&id);
            }
        }
    }

    ui.separator();
    if let Some(id) = app.selected_connection.clone() {
        if app.store.get(&id).is_some() {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Open").clicked() {
                    app.connect(&id);
                }
                if ui.button("Edit").clicked() {
                    app.open_edit_form(&id);
                }
                if ui.button("Test").clicked() {
                    app.test_selected(&id);
                }
                if ui.button("Delete").on_hover_text("Remove from saved connections").clicked() {
                    app.pending_delete = Some(id.clone());
                }
            });
        }
    }
    if let Some(session) = &app.session {
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(format!("Connected: {}", session.connection_name)).strong(),
        );
        if ui.button("Disconnect").clicked() {
            app.disconnect();
        }
    }
}

pub fn render_connection_form(app: &mut DbaApp, ctx: &egui::Context) {
    if app.form.is_none() {
        return;
    }
    let is_edit = app.form.as_ref().is_some_and(|f| f.id.is_some());
    let title = if is_edit {
        "Edit Connection"
    } else {
        "New Connection"
    };
    let mut submit = false;
    let mut cancel = false;
    let mut test_now = false;

    egui::Modal::new(egui::Id::new("connection_form_modal")).show(ctx, |ui| {
        ui.set_max_width(500.0);
        ui.heading(title);
        ui.separator();
        let Some(form) = app.form.as_mut() else {
            return;
        };
        egui::Grid::new("connection_form_grid")
            .num_columns(2)
            .spacing([10.0, 8.0])
            .show(ui, |ui| {
                ui.label("Name");
                ui.add(
                    egui::TextEdit::singleline(&mut form.name)
                        .hint_text("e.g. Local development server")
                        .desired_width(330.0),
                );
                ui.end_row();
                ui.label("Host");
                ui.add(
                    egui::TextEdit::singleline(&mut form.host)
                        .hint_text("127.0.0.1 or db.example.com")
                        .desired_width(330.0),
                );
                ui.end_row();
                ui.label("Port");
                ui.add(
                    egui::TextEdit::singleline(&mut form.port)
                        .hint_text("3306")
                        .desired_width(100.0),
                );
                ui.end_row();
                ui.label("User");
                ui.add(
                    egui::TextEdit::singleline(&mut form.user)
                        .hint_text("root")
                        .desired_width(330.0),
                );
                ui.end_row();
                ui.label("Password");
                ui.add(
                    egui::TextEdit::singleline(&mut form.password)
                        .password(true)
                        .desired_width(330.0),
                );
                ui.end_row();
                ui.label("Database");
                ui.add(
                    egui::TextEdit::singleline(&mut form.database)
                        .hint_text("optional default database")
                        .desired_width(330.0),
                );
                ui.end_row();
            });
        ui.label(
            egui::RichText::new("The database is optional; you can pick any database after connecting.")
                .small()
                .weak(),
        );
        if let Some(err) = &form.error {
            ui.add_space(4.0);
            ui.colored_label(ERR_COLOR, format!("✖ {err}"));
        }
        if let Some(outcome) = &form.test_result {
            ui.add_space(4.0);
            match outcome {
                Ok(msg) => {
                    ui.colored_label(OK_COLOR, format!("✔ {msg}"));
                }
                Err(err) => {
                    ui.colored_label(ERR_COLOR, format!("✖ {err}"));
                }
            }
        }
        ui.add_space(8.0);
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Test Connection").clicked() {
                test_now = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let save_label = if is_edit { "Save Changes" } else { "Add Connection" };
                if ui.button(save_label).clicked() {
                    submit = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });
    });

    if test_now {
        if let Some(form) = app.form.as_mut() {
            form.error = None;
            form.test_result = Some(match draft_from_form(form) {
                Ok(draft) => db::test_connection(&draft),
                Err(e) => Err(e),
            });
        }
    }
    if submit {
        app.submit_form();
    } else if cancel {
        app.form = None;
    }
}

pub fn render_delete_confirm(app: &mut DbaApp, ctx: &egui::Context) {
    let Some(id) = app.pending_delete.clone() else {
        return;
    };
    let Some(conn) = app.store.get(&id).cloned() else {
        app.pending_delete = None;
        return;
    };
    let mut confirm = false;
    let mut cancel = false;
    egui::Modal::new(egui::Id::new("delete_connection_modal")).show(ctx, |ui| {
        ui.set_max_width(360.0);
        ui.heading("Delete Connection");
        ui.separator();
        ui.label(format!("Delete connection “{}”?", conn.name));
        ui.label(
            egui::RichText::new("The database file itself is not deleted.")
                .small()
                .weak(),
        );
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() {
                cancel = true;
            }
            if ui
                .button(egui::RichText::new("Delete").color(ERR_COLOR))
                .clicked()
            {
                confirm = true;
            }
        });
    });
    if confirm {
        app.delete_connection(&id);
        app.pending_delete = None;
    } else if cancel {
        app.pending_delete = None;
    }
}
