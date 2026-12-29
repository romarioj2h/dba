//! Tests for the MySQL backend. Integration tests run only when
//! `DBA_TEST_MYSQL=1` is set and a MySQL/MariaDB server is reachable.

use super::*;
use crate::db_value::value_to_string;
use crate::model::ConnectionDraft;
use std::time::{SystemTime, UNIX_EPOCH};

fn test_draft(database: &str) -> Option<ConnectionDraft> {
    if std::env::var("DBA_TEST_MYSQL").as_deref() != Ok("1") {
        return None;
    }
    Some(ConnectionDraft {
        name: "test".to_string(),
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

fn unique_db(tag: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    format!("dba_test_{tag}_{}", nanos % 1_000_000_000)
}

#[test]
fn formats_mysql_values() {
    assert_eq!(value_to_string(&Value::NULL), "NULL");
    assert_eq!(value_to_string(&Value::Int(-5)), "-5");
    assert_eq!(value_to_string(&Value::UInt(42)), "42");
    assert_eq!(value_to_string(&Value::Bytes(b"hello".to_vec())), "hello");
    assert_eq!(
        value_to_string(&Value::Bytes(vec![0xff, 0x00, 0x01])),
        "<BLOB 3 bytes>"
    );
    assert_eq!(
        value_to_string(&Value::Date(2026, 12, 29, 0, 0, 0, 0)),
        "2026-12-29"
    );
    assert_eq!(
        value_to_string(&Value::Date(2026, 12, 29, 18, 5, 9, 0)),
        "2026-12-29 18:05:09"
    );
    assert_eq!(
        value_to_string(&Value::Time(false, 1, 2, 3, 4, 0)),
        "26:03:04"
    );
    assert_eq!(
        value_to_string(&Value::Time(true, 0, 1, 2, 3, 500)),
        "-01:02:03.000500"
    );
}

#[test]
fn test_connection_success_and_failure() {
    let Some(draft) = test_draft("") else {
        eprintln!("skipping MySQL integration test (set DBA_TEST_MYSQL=1)");
        return;
    };
    let msg = test_connection(&draft).unwrap();
    assert!(msg.contains("Connection successful"), "message: {msg}");
    let mut bad = draft.clone();
    bad.password = "definitely-the-wrong-password".to_string();
    assert!(test_connection(&bad).is_err());
    let mut bad_host = draft.clone();
    bad_host.port = 1;
    assert!(test_connection(&bad_host).is_err());
}

#[test]
fn browse_tables_columns_schema_pagination_and_queries() {
    let Some(admin_draft) = test_draft("") else {
        eprintln!("skipping MySQL integration test (set DBA_TEST_MYSQL=1)");
        return;
    };
    let db = unique_db("browse");
    let mut admin = DbSession::open(&admin_draft).unwrap();
    admin
        .run_query(&format!("DROP DATABASE IF EXISTS `{db}`"))
        .unwrap();
    admin
        .run_query(&format!("CREATE DATABASE `{db}`"))
        .unwrap();

    let mut draft = admin_draft.clone();
    draft.database = db.clone();
    let mut session = DbSession::open(&draft).unwrap();
    assert!(session.databases.contains(&db));

    session
        .run_query(
            "CREATE TABLE people (id INT PRIMARY KEY AUTO_INCREMENT, \
             name VARCHAR(100) NOT NULL, age INT DEFAULT 0, \
             email VARCHAR(150) UNIQUE)",
        )
        .unwrap();
    session
        .run_query(
            "INSERT INTO people (name, age, email) VALUES \
             ('Ann', 30, 'ann@example.com'), ('Bob', 25, 'bob@example.com'), \
             ('Cid', 41, 'cid@example.com'), ('Dee', 19, 'dee@example.com'), \
             ('Eve', 52, 'eve@example.com')",
        )
        .unwrap();
    session
        .run_query("CREATE VIEW adults AS SELECT * FROM people WHERE age >= 18")
        .unwrap();

    let tables = session.list_tables(&db).unwrap();
    assert_eq!(tables.len(), 2);
    assert_eq!(tables[0].name, "people");
    assert_eq!(tables[0].kind, "table");
    assert_eq!(tables[1].name, "adults");
    assert_eq!(tables[1].kind, "view");

    let cols = session.list_columns(&db, "people").unwrap();
    assert_eq!(cols.len(), 4);
    assert_eq!(cols[0].name, "id");
    assert!(cols[0].key.contains("PRI"));
    assert!(cols[0].extra.contains("auto_increment"));
    assert_eq!(cols[1].name, "name");
    assert!(!cols[1].nullable);
    assert_eq!(cols[2].default_value.as_deref(), Some("0"));
    assert_eq!(cols[3].key, "UNI");

    let schema = session.table_schema(&db, "people").unwrap().unwrap();
    assert!(schema.contains("CREATE TABLE `people`"));
    let view_schema = session.table_schema(&db, "adults").unwrap().unwrap();
    assert!(view_schema.contains("VIEW"));

    assert_eq!(session.count_rows(&db, "people").unwrap(), 5);
    let page = session.fetch_rows(&db, "people", 2, 2).unwrap();
    assert_eq!(page.columns, vec!["id", "name", "age", "email"]);
    assert_eq!(page.rows.len(), 2);
    assert_eq!(page.rows[0][1], "Cid");
    assert_eq!(page.rows[1][1], "Dee");

    let result = session
        .run_query("SELECT name FROM people ORDER BY id")
        .unwrap();
    assert_eq!(result.rows.len(), 5);
    assert_eq!(result.rows[0][0], "Ann");

    // Unqualified queries work once a default database is selected.
    session.use_database(&db).unwrap();
    let unqualified = session.run_query("SELECT COUNT(*) FROM people").unwrap();
    assert_eq!(unqualified.rows[0][0], "5");

    let inserted = session
        .run_query("INSERT INTO people (name, age) VALUES ('Fay', 60)")
        .unwrap();
    assert_eq!(inserted.affected, Some(1));
    assert!(session.run_query("SELECT * FROM missing_table").is_err());

    // Multiple statements: the last row-producing result set is returned.
    let multi = session
        .run_query("UPDATE people SET age = age + 1 WHERE name = 'Fay'; SELECT COUNT(*) FROM people")
        .unwrap();
    assert_eq!(multi.rows[0][0], "6");
    assert!(multi.message.contains("1 row(s) affected"), "{}", multi.message);

    let big = session
        .run_query(
            "SELECT a.COLUMN_NAME FROM information_schema.COLUMNS a \
             CROSS JOIN information_schema.COLUMNS b LIMIT 1500",
        )
        .unwrap();
    assert_eq!(big.rows.len(), MAX_QUERY_ROWS);
    assert!(big.truncated);

    session
        .run_query(&format!("DROP DATABASE `{db}`"))
        .unwrap();
    assert!(!session.databases.contains(&db));
    // Cleanup in case an assertion above failed early.
    let _ = admin.run_query(&format!("DROP DATABASE IF EXISTS `{db}`"));
}
