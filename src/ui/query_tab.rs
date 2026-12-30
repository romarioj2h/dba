//! Query editor and results pane for an individual query tab.

use crate::autocomplete::{replace_char_range, AutocompleteCatalog};
use crate::db::DbSession;
use crate::query::QueryState;
use crate::tabs::QueryTab;
use crate::ui::widgets;
use eframe::egui;

/// Render a query tab. Returns true when the query ran successfully and the
/// sidebar table list should be refreshed.
pub fn render_query_tab(
    tab: &mut QueryTab,
    db: &mut DbSession,
    database: &str,
    catalog: &AutocompleteCatalog,
    ui: &mut egui::Ui,
) -> bool {
    let tab_id = tab.id;
    let query = &mut tab.query;
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("SQL QUERY · {database}"))
                .small()
                .weak(),
        );
        ui.label(
            egui::RichText::new("Ctrl+Enter to run")
                .small()
                .weak(),
        );
    });
    render_editor(query, tab_id, catalog, ui);
    let shortcut = ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Enter));
    let mut run = shortcut;
    let mut executed = false;
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if ui
            .add(egui::Button::new(egui::RichText::new("▶ Run Query").strong()))
            .clicked()
        {
            run = true;
        }
        if ui.button("Clear").clicked() {
            query.clear();
        }
        if ui.button("Format").clicked() {
            query.sql = format_sql(&query.sql);
        }
    });
    if run {
        executed = run_query(query, db, database);
    }
    ui.separator();

    if let Some(err) = &query.error {
        widgets::error_label(ui, err);
        return executed;
    }
    let Some(result) = query.result.as_ref() else {
        ui.add_space(16.0);
        ui.label(
            egui::RichText::new(
                "Run a query to see results here. Statements such as INSERT, UPDATE, \
                 DELETE, CREATE or DROP are also supported.",
            )
            .weak(),
        );
        return executed;
    };
    widgets::result_banner(ui, result);
    ui.add_space(4.0);
    if !result.columns.is_empty() {
        let grid_id = format!("query_result_grid_{tab_id}");
        widgets::result_grid(ui, &grid_id, &result.columns, &result.rows);
    }
    executed
}

fn render_editor(
    query: &mut QueryState,
    tab_id: usize,
    catalog: &AutocompleteCatalog,
    ui: &mut egui::Ui,
) {
    let editor_id = ui.make_persistent_id(("sql_editor", tab_id));
    let mut accepted = false;
    // Escape clears keyboard focus in egui before widget code runs, so handle it
    // explicitly and restore editor focus afterwards.
    let escape_dismissed = query.autocomplete.open
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    if escape_dismissed {
        query.autocomplete.dismiss();
    }
    if query.autocomplete.open && ui.memory(|m| m.has_focus(editor_id)) {
        let (down, up, accept) = ui.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::Tab),
            )
        });
        if down {
            query.autocomplete.move_selection(1);
        }
        if up {
            query.autocomplete.move_selection(-1);
        }
        if accept {
            if let Some(item) = query.autocomplete.selected_item().map(|i| i.text.clone()) {
                apply_completion(query, &item, ui.ctx(), editor_id);
                accepted = true;
            }
        }
    }
    let output = egui::TextEdit::multiline(&mut query.sql)
        .id(editor_id)
        .code_editor()
        .desired_rows(8)
        .desired_width(f32::INFINITY)
        .hint_text("SELECT * FROM table_name LIMIT 100;")
        .show(ui);
    if escape_dismissed {
        ui.memory_mut(|m| m.request_focus(editor_id));
    }

    if !accepted {
        let popup_rect = popup_rect(ui.ctx(), tab_id);
        let pointer_interacting_with_popup = query.autocomplete.open
            && ui.input(|input| {
                let active = input.pointer.any_down()
                    || input.pointer.any_pressed()
                    || input.pointer.any_click();
                active
                    && input
                        .pointer
                        .hover_pos()
                        .is_some_and(|p| popup_rect.is_some_and(|r| r.contains(p)))
            });
        if ui.memory(|m| m.has_focus(editor_id)) {
            if let Some(range) = output.cursor_range.filter(|r| r.is_empty()) {
                query.autocomplete.update(
                    catalog,
                    &query.sql,
                    usize::from(range.primary.index),
                );
            } else {
                query.autocomplete.open = false;
            }
        } else if !pointer_interacting_with_popup {
            query.autocomplete.open = false;
        }
    }

    if query.autocomplete.open {
        render_popup(query, tab_id, editor_id, &output, ui);
    }
}

fn popup_rect_id(tab_id: usize) -> egui::Id {
    egui::Id::new(("sql_autocomplete_rect", tab_id))
}

fn popup_rect(ctx: &egui::Context, tab_id: usize) -> Option<egui::Rect> {
    ctx.data(|d| d.get_temp::<egui::Rect>(popup_rect_id(tab_id)))
}

fn render_popup(
    query: &mut QueryState,
    tab_id: usize,
    editor_id: egui::Id,
    output: &egui::text_edit::TextEditOutput,
    ui: &mut egui::Ui,
) {
    let cursor = output
        .cursor_range
        .map(|r| r.primary)
        .unwrap_or_default();
    let rect = output.galley.pos_from_cursor(cursor);
    let screen = ui.ctx().content_rect();
    let row_height = ui.text_style_height(&egui::TextStyle::Button)
        + ui.spacing().button_padding.y * 2.0
        + 2.0;
    // Show at least 10 suggestions at once (12 rows of room), rounded to avoid
    // sub-pixel popup height oscillation.
    let list_height = (row_height * 12.0).max(220.0).ceil();
    let estimated_popup_height = list_height + 16.0;
    let mut pos = output.galley_pos + rect.left_bottom().to_vec2() + egui::vec2(0.0, 2.0);
    pos.x = pos.x.clamp(screen.left() + 4.0, (screen.right() - 280.0).max(screen.left() + 4.0));
    if pos.y + estimated_popup_height > screen.bottom() {
        pos.y = (output.galley_pos.y - estimated_popup_height).max(screen.top() + 4.0);
    }
    let mut clicked: Option<String> = None;
    let popup_response = egui::Area::new(egui::Id::new(("sql_autocomplete", tab_id)))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_min_width(220.0);
                ui.set_max_width(300.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                egui::ScrollArea::vertical()
                    .id_salt(("sql_autocomplete_scroll", tab_id))
                    .max_height(list_height)
                    .min_scrolled_height(list_height)
                    .show(ui, |ui| {
                        for (idx, item) in query.autocomplete.items.iter().enumerate() {
                            let selected = idx == query.autocomplete.selected;
                            let label = format!("{} · {}", item.text, item.detail);
                            let resp = ui.selectable_label(
                                selected,
                                egui::RichText::new(label).monospace(),
                            );
                            if selected && query.autocomplete.scroll_to_selected {
                                resp.scroll_to_me(Some(egui::Align::Center));
                            }
                            if resp.clicked() {
                                clicked = Some(item.text.clone());
                            }
                        }
                    });
            });
        });
    query.autocomplete.scroll_to_selected = false;
    ui.ctx().data_mut(|d| {
        d.insert_temp(popup_rect_id(tab_id), popup_response.response.rect);
    });
    if let Some(text) = clicked {
        apply_completion(query, &text, ui.ctx(), editor_id);
        // Keep keyboard input in the editor after clicking a suggestion.
        ui.memory_mut(|m| m.request_focus(editor_id));
    }
}

fn apply_completion(
    query: &mut QueryState,
    replacement: &str,
    ctx: &egui::Context,
    editor_id: egui::Id,
) {
    let (new_sql, cursor) = replace_char_range(
        &query.sql,
        query.autocomplete.token_start,
        query.autocomplete.token_end,
        replacement,
    );
    query.sql = new_sql;
    if let Some(mut state) = egui::text_edit::TextEditState::load(ctx, editor_id) {
        state.cursor.set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(cursor),
        )));
        state.store(ctx, editor_id);
    }
    query.autocomplete.close();
}

fn run_query(query: &mut QueryState, db: &mut DbSession, database: &str) -> bool {
    query.error = None;
    query.result = None;
    query.run_status = None;
    let sql = query.sql.trim().to_string();
    if sql.is_empty() {
        let msg = "SQL query is empty.".to_string();
        query.error = Some(msg.clone());
        query.run_status = Some(Err(msg));
        return false;
    }
    if !database.is_empty() {
        if let Err(e) = db.use_database(database) {
            query.error = Some(e.clone());
            query.run_status = Some(Err(e));
            return false;
        }
    }
    match db.run_query(&sql) {
        Ok(result) => {
            query.run_status = Some(Ok(result.message.clone()));
            query.result = Some(result);
            query.last_sql = Some(sql);
            true
        }
        Err(e) => {
            query.error = Some(e.clone());
            query.run_status = Some(Err(e));
            false
        }
    }
}

/// Lightweight keyword upper-casing for common SQL keywords (keeps whitespace).
fn format_sql(sql: &str) -> String {
    const KEYWORDS: &[&str] = &[
        "select", "from", "where", "and", "or", "order", "by", "group", "having", "limit",
        "offset", "insert", "into", "values", "update", "set", "delete", "create", "table",
        "view", "index", "join", "left", "right", "inner", "outer", "on", "as", "distinct",
        "drop", "alter", "add", "not", "null", "primary", "key", "default", "asc", "desc",
        "union", "all", "pragma",
    ];
    let mut out = String::with_capacity(sql.len());
    let mut token = String::new();
    let flush = |token: &mut String, out: &mut String| {
        if token.is_empty() {
            return;
        }
        let lower = token.to_ascii_lowercase();
        if KEYWORDS.contains(&lower.as_str()) {
            out.push_str(&lower.to_ascii_uppercase());
        } else {
            out.push_str(token);
        }
        token.clear();
    };
    let mut quote: Option<char> = None;
    for ch in sql.chars() {
        if let Some(q) = quote {
            out.push(ch);
            if ch == q {
                quote = None;
            }
            continue;
        }
        if ch == '\'' || ch == '"' {
            flush(&mut token, &mut out);
            quote = Some(ch);
            out.push(ch);
        } else if ch.is_alphanumeric() || ch == '_' {
            token.push(ch);
        } else {
            flush(&mut token, &mut out);
            out.push(ch);
        }
    }
    flush(&mut token, &mut out);
    out
}
