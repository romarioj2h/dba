//! Extra schema introspection used by query autocomplete.

use crate::db::DbSession;
use crate::db_value::value_to_string;
use mysql::prelude::*;

impl DbSession {
    /// Return `(table, column)` pairs for every column in `database`.
    pub fn list_all_columns(&mut self, database: &str) -> Result<Vec<(String, String)>, String> {
        let sql = "SELECT TABLE_NAME, COLUMN_NAME FROM information_schema.COLUMNS \
                   WHERE TABLE_SCHEMA = ? ORDER BY TABLE_NAME, ORDINAL_POSITION";
        let mut qr = self.conn.exec_iter(sql, (database,)).map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        if let Some(mut rs) = qr.iter() {
            for row in &mut rs {
                let row = row.map_err(|e| e.to_string())?;
                let values = row.unwrap();
                let table = values.first().map(value_to_string).unwrap_or_default();
                let column = values.get(1).map(value_to_string).unwrap_or_default();
                if !table.is_empty() && !column.is_empty() {
                    out.push((table, column));
                }
            }
        }
        Ok(out)
    }
}
