//! Query editor and results pane for an individual query tab.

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
    ui.add(
        egui::TextEdit::multiline(&mut query.sql)
            .id_salt(("sql_editor", tab_id))
            .code_editor()
            .desired_rows(8)
            .desired_width(f32::INFINITY)
            .hint_text("SELECT * FROM table_name LIMIT 100;"),
    );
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
