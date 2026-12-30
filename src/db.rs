//! MySQL backend operations used by the GUI.

use crate::db_value::{scalar_value, value_to_string};
use crate::model::ConnectionDraft;
use mysql::prelude::*;
use mysql::{Conn, Opts, OptsBuilder, SslOpts, Value};
use std::time::Duration;

pub const MAX_QUERY_ROWS: usize = 1000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableInfo {
    pub name: String,
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnInfo {
    pub name: String,
    pub col_type: String,
    pub nullable: bool,
    pub default_value: Option<String>,
    pub key: String,
    pub extra: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueryResult {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub truncated: bool,
    pub affected: Option<usize>,
    pub message: String,
}

pub struct DbSession {
    pub(crate) conn: Conn,
    pub databases: Vec<String>,
}

fn err(e: mysql::Error) -> String { e.to_string() }

fn quote_ident(ident: &str) -> String {
    format!("`{}`", ident.replace('`', "``"))
}

fn qualified(database: &str, table: &str) -> String {
    format!("{}.{}", quote_ident(database), quote_ident(table))
}

fn build_opts(draft: &ConnectionDraft, tls: bool) -> Opts {
    let ssl = if tls {
        Some(
            SslOpts::default()
                .with_danger_accept_invalid_certs(true)
                .with_danger_skip_domain_validation(true),
        )
    } else {
        None
    };
    let database = draft.database.trim();
    OptsBuilder::default()
        .ip_or_hostname(Some(draft.host.trim().to_string()))
        .tcp_port(draft.port)
        .user(Some(draft.user.trim().to_string()))
        .pass(if draft.password.is_empty() {
            None
        } else {
            Some(draft.password.clone())
        })
        .db_name(if database.is_empty() {
            None
        } else {
            Some(database.to_string())
        })
        .prefer_socket(false)
        .tcp_connect_timeout(Some(Duration::from_secs(8)))
        .ssl_opts(ssl)
        .into()
}

/// Connect using TLS when the server supports it, falling back to a plain connection.
fn connect(draft: &ConnectionDraft) -> Result<Conn, String> {
    match Conn::new(build_opts(draft, true)) {
        Ok(conn) => Ok(conn),
        Err(_) => Conn::new(build_opts(draft, false)).map_err(|e| {
            format!(
                "Could not connect to {}@{}:{}: {e}",
                draft.user.trim(),
                draft.host.trim(),
                draft.port
            )
        }),
    }
}

/// Try to open a MySQL connection and run a simple query to verify it.
pub fn test_connection(draft: &ConnectionDraft) -> Result<String, String> {
    let mut conn = connect(draft)?;
    let version = scalar_value(&mut conn, "SELECT VERSION()")?;
    let current_user = scalar_value(&mut conn, "SELECT CURRENT_USER()")?;
    let version = version
        .as_ref()
        .map(value_to_string)
        .unwrap_or_else(|| "MySQL".to_string());
    let current_user = current_user
        .as_ref()
        .map(value_to_string)
        .unwrap_or_else(|| draft.user.trim().to_string());
    Ok(format!(
        "Connection successful ({version}; connected as {current_user})."
    ))
}

impl DbSession {
    pub fn open(draft: &ConnectionDraft) -> Result<Self, String> {
        let conn = connect(draft)?;
        let mut session = Self {
            conn,
            databases: Vec::new(),
        };
        session.databases = session.fetch_databases()?;
        Ok(session)
    }

    pub fn refresh_databases(&mut self) -> Result<Vec<String>, String> {
        let dbs = self.fetch_databases()?;
        self.databases = dbs.clone();
        Ok(dbs)
    }


    /// Select the default database used by unqualified table names in queries.
    pub fn use_database(&mut self, database: &str) -> Result<(), String> {
        if database.is_empty() {
            return Ok(());
        }
        let sql = format!("USE {}", quote_ident(database));
        self.conn
            .query_drop(sql)
            .map_err(|e| format!("Could not select database `{database}`: {e}"))
    }

    /// Execute a parameterised statement and return the number of affected rows.
    pub fn exec_params(&mut self, sql: &str, params: Vec<Value>) -> Result<u64, String> {
        self.conn.exec_drop(sql, params).map_err(err)?;
        Ok(self.conn.affected_rows())
    }

    pub fn begin(&mut self) -> Result<(), String> {
        self.conn.query_drop("START TRANSACTION").map_err(err)
    }
    pub fn commit(&mut self) -> Result<(), String> {
        self.conn.query_drop("COMMIT").map_err(err)
    }
    pub fn rollback(&mut self) {
        let _ = self.conn.query_drop("ROLLBACK");
    }

    fn fetch_databases(&mut self) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        let mut qr = self.conn.query_iter("SHOW DATABASES").map_err(err)?;
        if let Some(mut rs) = qr.iter() {
            for row in &mut rs {
                let row = row.map_err(err)?;
                if let Some(value) = row.as_ref(0) {
                    out.push(value_to_string(value));
                }
            }
        }
        Ok(out)
    }

    pub fn list_tables(&mut self, database: &str) -> Result<Vec<TableInfo>, String> {
        let sql = "SELECT TABLE_NAME, TABLE_TYPE FROM information_schema.TABLES \
                   WHERE TABLE_SCHEMA = ? \
                   ORDER BY CASE TABLE_TYPE WHEN 'BASE TABLE' THEN 0 ELSE 1 END, TABLE_NAME";
        let mut qr = self.conn.exec_iter(sql, (database,)).map_err(err)?;
        let mut out = Vec::new();
        if let Some(mut rs) = qr.iter() {
            for row in &mut rs {
                let row = row.map_err(err)?;
                let values = row.unwrap();
                let name = values.first().map(value_to_string).unwrap_or_default();
                let type_name = values.get(1).map(value_to_string).unwrap_or_default();
                let kind = if type_name.eq_ignore_ascii_case("VIEW") {
                    "view"
                } else {
                    "table"
                };
                out.push(TableInfo {
                    name,
                    kind: kind.to_string(),
                });
            }
        }
        Ok(out)
    }

    pub fn list_columns(
        &mut self,
        database: &str,
        table: &str,
    ) -> Result<Vec<ColumnInfo>, String> {
        let sql = "SELECT COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE, COLUMN_DEFAULT, \
                   COLUMN_KEY, EXTRA FROM information_schema.COLUMNS \
                   WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? ORDER BY ORDINAL_POSITION";
        let mut qr = self
            .conn
            .exec_iter(sql, (database, table))
            .map_err(err)?;
        let mut out = Vec::new();
        if let Some(mut rs) = qr.iter() {
            for row in &mut rs {
                let row = row.map_err(err)?;
                let values = row.unwrap();
                let text = |idx: usize| {
                    values
                        .get(idx)
                        .map(value_to_string)
                        .unwrap_or_default()
                };
                let default_value = match values.get(3) {
                    None | Some(Value::NULL) => None,
                    Some(v) => Some(value_to_string(v)),
                };
                out.push(ColumnInfo {
                    name: text(0),
                    col_type: text(1),
                    nullable: text(2).eq_ignore_ascii_case("YES"),
                    default_value,
                    key: text(4),
                    extra: text(5),
                });
            }
        }
        Ok(out)
    }

    pub fn table_schema(
        &mut self,
        database: &str,
        table: &str,
    ) -> Result<Option<String>, String> {
        let sql = format!("SHOW CREATE TABLE {}", qualified(database, table));
        let mut qr = self.conn.query_iter(&sql).map_err(err)?;
        let mut schema = None;
        if let Some(mut rs) = qr.iter() {
            for row in &mut rs {
                let row = row.map_err(err)?;
                if let Some(value) = row.as_ref(1) {
                    schema = Some(value_to_string(value));
                }
                break;
            }
        }
        Ok(schema)
    }

    pub fn count_rows(&mut self, database: &str, table: &str) -> Result<usize, String> {
        let sql = format!("SELECT COUNT(*) FROM {}", qualified(database, table));
        let value = scalar_value(&mut self.conn, &sql)?;
        Ok(match value {
            Some(Value::UInt(v)) => v as usize,
            Some(Value::Int(v)) => v.max(0) as usize,
            Some(Value::Bytes(bytes)) => String::from_utf8_lossy(&bytes)
                .parse::<usize>()
                .unwrap_or(0),
            Some(other) => value_to_string(&other).parse::<usize>().unwrap_or(0),
            None => 0,
        })
    }

    pub fn fetch_rows(
        &mut self,
        database: &str,
        table: &str,
        limit: usize,
        offset: usize,
    ) -> Result<QueryResult, String> {
        let sql = format!(
            "SELECT * FROM {} LIMIT ? OFFSET ?",
            qualified(database, table)
        );
        let mut qr = self
            .conn
            .exec_iter(&sql, (limit as u64, offset as u64))
            .map_err(err)?;
        let columns: Vec<String> = qr
            .columns()
            .as_ref()
            .iter()
            .map(|c| c.name_str().into_owned())
            .collect();
        let mut rows = Vec::new();
        if let Some(mut rs) = qr.iter() {
            for row in &mut rs {
                let row = row.map_err(err)?;
                rows.push(row.unwrap().iter().map(value_to_string).collect());
            }
        }
        let message = format!("{} row(s) returned.", rows.len());
        Ok(QueryResult {
            columns,
            rows,
            truncated: false,
            affected: None,
            message,
        })
    }

    /// Execute user supplied SQL. Statements returning columns produce a result
    /// set (capped at [`MAX_QUERY_ROWS`]); other statements report affected rows.
    /// Multiple statements separated by `;` are supported; the last row-producing
    /// result set is returned.
    pub fn run_query(&mut self, sql: &str) -> Result<QueryResult, String> {
        let trimmed = sql.trim();
        if trimmed.is_empty() {
            return Err("SQL query is empty.".to_string());
        }
        let mut qr = self
            .conn
            .query_iter(trimmed)
            .map_err(|e| format!("SQL error: {e}"))?;
        let mut last_rows: Option<QueryResult> = None;
        let mut affected_total: u64 = 0;

        loop {
            let columns: Vec<String> = qr
                .columns()
                .as_ref()
                .iter()
                .map(|c| c.name_str().into_owned())
                .collect();
            let affected = qr.affected_rows();
            let Some(mut rs) = qr.iter() else {
                break;
            };
            if columns.is_empty() {
                for row in &mut rs {
                    row.map_err(|e| format!("SQL error: {e}"))?;
                }
                affected_total += affected;
            } else {
                let mut rows = Vec::new();
                let mut truncated = false;
                for row in &mut rs {
                    let row = row.map_err(|e| format!("SQL error: {e}"))?;
                    if rows.len() >= MAX_QUERY_ROWS {
                        truncated = true;
                        continue;
                    }
                    rows.push(row.unwrap().iter().map(value_to_string).collect());
                }
                let message = if truncated {
                    format!(
                        "{} row(s) returned (limited to first {MAX_QUERY_ROWS}).",
                        rows.len()
                    )
                } else {
                    format!("{} row(s) returned.", rows.len())
                };
                last_rows = Some(QueryResult {
                    columns,
                    rows,
                    truncated,
                    affected: None,
                    message,
                });
            }
            drop(rs);
        }
        drop(qr);
        // CREATE DATABASE / DROP DATABASE changes the database list.
        let _ = self.refresh_databases();

        match last_rows {
            Some(mut result) => {
                if affected_total > 0 {
                    result.message = format!("{} {affected_total} row(s) affected.", result.message);
                }
                Ok(result)
            }
            None => Ok(QueryResult {
                columns: Vec::new(),
                rows: Vec::new(),
                truncated: false,
                affected: Some(affected_total as usize),
                message: format!(
                    "Query executed successfully. {affected_total} row(s) affected."
                ),
            }),
        }
    }
}

#[cfg(test)]
#[path = "db_tests.rs"]
mod tests;
