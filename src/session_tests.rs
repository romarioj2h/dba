//! Session tests; the integration test needs `DBA_TEST_MYSQL=1`.

use super::*;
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

#[test]
fn session_paginates_rows_and_tracks_database_switch() {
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
    session.select_table(name);
    assert_eq!(session.table_view.total_rows, 12);
    assert_eq!(session.table_view.rows.len(), 12);
    session.set_page_size(5);
    assert_eq!(session.page_count(), 3);
    assert_eq!(session.table_view.rows.len(), 5);
    assert_eq!(session.table_view.rows[0][1], "a");
    session.set_page(2);
    assert_eq!(session.table_view.rows.len(), 2);
    assert_eq!(session.table_view.rows[1][1], "l");
    assert_eq!(session.schema_columns.len(), 2);
    assert!(session.schema_sql.as_deref().unwrap().contains("items"));

    // Unqualified queries resolve against the selected database.
    let count = session.run_query("SELECT COUNT(*) FROM items").unwrap();
    assert_eq!(count.rows[0][0], "12");

    // Moving the highlight must not load rows; only select_table opens a table.
    session
        .db
        .run_query(
            "CREATE TABLE other (id INT PRIMARY KEY, note VARCHAR(20)); \
             INSERT INTO other VALUES (1, 'x')",
        )
        .unwrap();
    session.reload_tables();
    assert_eq!(session.selected_table.as_deref(), Some("items"));
    let rows_before = session.table_view.rows.clone();
    session.highlight_table("other".to_string());
    assert_eq!(session.highlighted_table.as_deref(), Some("other"));
    assert_eq!(session.selected_table.as_deref(), Some("items"));
    assert_eq!(session.table_view.rows, rows_before);
    session.select_table(session.highlighted_table.clone().unwrap());
    assert_eq!(session.selected_table.as_deref(), Some("other"));
    assert_eq!(session.table_view.columns, vec!["id", "note"]);
    assert_eq!(session.table_view.rows[0][1], "x");

    // Inline edit commits an UPDATE, then a new row commits an INSERT.
    session.row_edit.drafts[0][1].set_text("y".to_string());
    assert!(session.commit_row_edits());
    assert_eq!(session.table_view.rows[0][1], "y");
    assert!(matches!(&session.row_edit.message, Some(Ok(m)) if m.contains("1 row(s) updated")));

    let mut new_row = vec![crate::row_edit::CellDraft::unset(); session.table_view.columns.len()];
    new_row[0].set_text("2".to_string());
    new_row[1].set_text("z".to_string());
    session.row_edit.new_row = Some(new_row);
    assert!(session.commit_row_edits());
    assert_eq!(session.table_view.rows.len(), 2);
    assert!(session.table_view.rows.iter().any(|r| r[1] == "z"));
    assert!(matches!(&session.row_edit.message, Some(Ok(m)) if m.contains("new row inserted")));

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
    session.switch_database(db2.clone());
    assert_eq!(session.selected_database, db2);
    let marker = session.run_query("SELECT id FROM marker").unwrap();
    assert_eq!(marker.rows[0][0], "7");
    let tables: Vec<String> = session.tables.iter().map(|t| t.name.clone()).collect();
    assert_eq!(tables, vec!["marker".to_string()]);

    let _ = admin_session
        .db
        .run_query(&format!("DROP DATABASE IF EXISTS `{db2}`"));
    let _ = admin_session
        .db
        .run_query(&format!("DROP DATABASE IF EXISTS `{db}`"));
}
