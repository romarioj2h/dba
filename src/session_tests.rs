//! Session tests; the integration test needs `DBA_TEST_MYSQL=1`.

use super::*;
use crate::db::DbSession;
use crate::tabs::{TableTab, WorkspaceTab};
use std::time::{SystemTime, UNIX_EPOCH};

fn connection_for(database: &str) -> Option<Connection> {
    if std::env::var("DBA_TEST_MYSQL").as_deref() != Ok("1") {
        return None;
    }
    Some(Connection {
        id: "c1".to_string(),
        name: "Test".to_string(),
        host: std::env::var("DBA_TEST_MYSQL_HOST").unwrap_or_else(|_| "127.0.0.1".to_string()),
        port: std::env::var("DBA_TEST_MYSQL_PORT")
            .ok()
            .and_then(|p| p.parse().ok())
            .unwrap_or(3306),
        user: std::env::var("DBA_TEST_MYSQL_USER").unwrap_or_else(|_| "root".to_string()),
        password: std::env::var("DBA_TEST_MYSQL_PASSWORD").unwrap_or_default(),
        database: database.to_string(),
    })
}

fn active_table_parts(session: &mut Session) -> (&mut DbSession, &mut TableTab) {
    let id = session.active_tab.expect("active tab");
    let pos = session.tabs.iter().position(|tab| tab.id() == id).unwrap();
    let Session { db, tabs, .. } = session;
    match &mut tabs[pos] {
        WorkspaceTab::Table(tab) => (db, tab),
        _ => panic!("expected a table tab"),
    }
}

#[test]
fn session_paginates_and_manages_multiple_tabs() {
    let Some(admin) = connection_for("") else {
        eprintln!("skipping MySQL integration test (set DBA_TEST_MYSQL=1)");
        return;
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let db = format!("dba_test_sess_{}", nanos % 1_000_000_000);
    let mut admin_session = Session::open(&admin).unwrap();
    admin_session
        .db
        .run_query(&format!("CREATE DATABASE `{db}`"))
        .unwrap();

    let mut conn = admin;
    conn.database = db.clone();
    let mut session = Session::open(&conn).unwrap();
    assert_eq!(session.selected_database, db);
    assert!(session.tables.is_empty());
    assert!(session.tabs.is_empty());

    session
        .db
        .run_query(
            "CREATE TABLE items (id INT PRIMARY KEY AUTO_INCREMENT, label VARCHAR(50)); \
             INSERT INTO items (label) VALUES ('a'),('b'),('c'),('d'),('e'), \
             ('f'),('g'),('h'),('i'),('j'),('k'),('l')",
        )
        .unwrap();
    session.reload_tables();
    assert_eq!(session.tables.len(), 1);
    let name = session.tables[0].name.clone();
    session.open_table_tab(name.clone());
    assert_eq!(session.tabs.len(), 1);
    let (db_conn, tab) = active_table_parts(&mut session);
    assert_eq!(tab.table_view.total_rows, 12);
    assert_eq!(tab.table_view.rows.len(), 12);
    tab.set_page_size(db_conn, 5);
    assert_eq!(tab.page_count(), 3);
    assert_eq!(tab.table_view.rows.len(), 5);
    assert_eq!(tab.table_view.rows[0][1], "a");
    tab.set_page(db_conn, 2);
    assert_eq!(tab.table_view.rows.len(), 2);
    assert_eq!(tab.table_view.rows[1][1], "l");
    assert_eq!(tab.schema_columns.len(), 2);
    assert!(tab.schema_sql.as_deref().unwrap().contains("items"));

    // Unqualified queries resolve against the selected database.
    let count = session.run_query("SELECT COUNT(*) FROM items").unwrap();
    assert_eq!(count.rows[0][0], "12");

    // Highlighting does not open a tab; opening a second table creates a second tab.
    session
        .db
        .run_query(
            "CREATE TABLE other (id INT PRIMARY KEY, note VARCHAR(20)); \
             INSERT INTO other VALUES (1, 'x')",
        )
        .unwrap();
    session.reload_tables();
    let rows_before = session.active_table_tab().unwrap().table_view.rows.clone();
    session.highlight_table("other".to_string());
    assert_eq!(session.highlighted_table.as_deref(), Some("other"));
    assert_eq!(session.active_table_tab().unwrap().table.as_str(), "items");
    assert_eq!(session.active_table_tab().unwrap().table_view.rows, rows_before);
    session.open_table_tab("other".to_string());
    assert_eq!(session.tabs.len(), 2);
    assert_eq!(session.active_table_tab().unwrap().table.as_str(), "other");
    assert_eq!(session.active_table_tab().unwrap().table_view.columns, vec!["id", "note"]);
    assert_eq!(session.active_table_tab().unwrap().table_view.rows[0][1], "x");

    // Reopening items activates the existing tab and keeps its page state.
    session.open_table_tab("items".to_string());
    assert_eq!(session.tabs.len(), 2);
    assert_eq!(session.active_table_tab().unwrap().table_view.page, 2);
    session.open_table_tab("other".to_string());

    // Inline edit commits an UPDATE, then a new row commits an INSERT.
    {
        let (db_conn, tab) = active_table_parts(&mut session);
        tab.row_edit.drafts[0][1].set_text("y".to_string());
        assert!(tab.commit_row_edits(db_conn));
        assert_eq!(tab.table_view.rows[0][1], "y");
        assert!(matches!(&tab.row_edit.message, Some(Ok(m)) if m.contains("1 row(s) updated")));
    }
    {
        let (db_conn, tab) = active_table_parts(&mut session);
        let mut new_row = vec![crate::row_edit::CellDraft::unset(); tab.table_view.columns.len()];
        new_row[0].set_text("2".to_string());
        new_row[1].set_text("z".to_string());
        tab.row_edit.new_row = Some(new_row);
        assert!(tab.commit_row_edits(db_conn));
        assert_eq!(tab.table_view.rows.len(), 2);
        assert!(tab.table_view.rows.iter().any(|r| r[1] == "z"));
    }

    // Multiple query tabs have independent SQL buffers and tab lifecycle.
    let q1 = session.open_query_tab();
    let q2 = session.open_query_tab();
    assert_ne!(q1, q2);
    if let WorkspaceTab::Query(q) = session.tabs.iter_mut().find(|t| t.id() == q1).unwrap() {
        q.query.sql = "SELECT 1".to_string();
        assert_eq!(q.title, "Query 1");
    }
    if let WorkspaceTab::Query(q) = session.tabs.iter_mut().find(|t| t.id() == q2).unwrap() {
        q.query.sql = "SELECT 2".to_string();
        assert_eq!(q.title, "Query 2");
    }
    session.activate_tab(q1);
    if let WorkspaceTab::Query(q) = &session.tabs[session.active_tab_index().unwrap()] {
        assert_eq!(q.query.sql, "SELECT 1");
    } else {
        panic!("expected query tab");
    }
    session.close_tab(q1);
    assert_eq!(session.active_tab, Some(q2));
    session.close_tab(q2);
    assert_eq!(session.active_tab, Some(session.tabs.last().unwrap().id()));
    assert!(session.active_table_tab().is_some());

    let db2 = format!("{db}_2");
    admin_session
        .db
        .run_query(&format!("DROP DATABASE IF EXISTS `{db2}`"))
        .unwrap();
    admin_session
        .db
        .run_query(&format!("CREATE DATABASE `{db2}`"))
        .unwrap();
    admin_session
        .db
        .run_query(&format!(
            "CREATE TABLE `{db2}`.marker (id INT PRIMARY KEY); \
             INSERT INTO `{db2}`.marker VALUES (7)"
        ))
        .unwrap();
    let tabs_before = session.tabs.len();
    session.switch_database(db2.clone());
    assert_eq!(session.selected_database, db2);
    assert_eq!(session.tabs.len(), tabs_before); // existing tabs stay open
    let marker = session.run_query("SELECT id FROM marker").unwrap();
    assert_eq!(marker.rows[0][0], "7");
    let tables: Vec<String> = session.tables.iter().map(|t| t.name.clone()).collect();
    assert_eq!(tables, vec!["marker".to_string()]);
    session.open_table_tab("marker".to_string());
    let tab = session.active_table_tab().unwrap();
    assert_eq!(tab.database, db2);
    assert_eq!(tab.table_view.rows[0][0], "7");

    let _ = admin_session
        .db
        .run_query(&format!("DROP DATABASE IF EXISTS `{db2}`"));
    let _ = admin_session
        .db
        .run_query(&format!("DROP DATABASE IF EXISTS `{db}`"));
}
