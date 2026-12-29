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

    let before = admin_session.selected_database.clone();
    session.switch_database(before.clone());
    assert_eq!(session.selected_database, before);

    let _ = admin_session
        .db
        .run_query(&format!("DROP DATABASE IF EXISTS `{db}`"));
}
