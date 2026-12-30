//! Formatting of MySQL values for display.

use mysql::prelude::*;
use mysql::{Conn, Value};

/// Run a query that returns a single value in its first row/column.
pub fn scalar_value(conn: &mut Conn, sql: &str) -> Result<Option<Value>, String> {
    let mut qr = conn.query_iter(sql).map_err(|e| e.to_string())?;
    if let Some(mut rs) = qr.iter() {
        for row in &mut rs {
            let row = row.map_err(|e| e.to_string())?;
            return Ok(row.unwrap().into_iter().next());
        }
    }
    Ok(None)
}

/// Format a MySQL value for display in the grid.
pub fn value_to_string(value: &Value) -> String {
    match value {
        Value::NULL => "NULL".to_string(),
        Value::Bytes(bytes) => match std::str::from_utf8(bytes) {
            Ok(text) => text.to_string(),
            Err(_) => format!("<BLOB {} bytes>", bytes.len()),
        },
        Value::Int(i) => i.to_string(),
        Value::UInt(u) => u.to_string(),
        Value::Float(f) => f.to_string(),
        Value::Double(d) => d.to_string(),
        Value::Date(y, m, d, h, mi, s, us) => {
            let (y, m, d, h, mi, s, us) = (*y, *m, *d, *h, *mi, *s, *us);
            if y == 0 && m == 0 && d == 0 && h == 0 && mi == 0 && s == 0 {
                "0000-00-00 00:00:00".to_string()
            } else if h == 0 && mi == 0 && s == 0 && us == 0 {
                format!("{y:04}-{m:02}-{d:02}")
            } else if us > 0 {
                format!("{y:04}-{m:02}-{d:02} {h:02}:{mi:02}:{s:02}.{us:06}")
            } else {
                format!("{y:04}-{m:02}-{d:02} {h:02}:{mi:02}:{s:02}")
            }
        }
        Value::Time(negative, days, hours, minutes, seconds, micros) => {
            let (negative, days, hours, minutes, seconds, micros) =
                (*negative, *days, *hours, *minutes, *seconds, *micros);
            let total_hours = days * 24 + u32::from(hours);
            let sign = if negative { "-" } else { "" };
            if micros > 0 {
                format!(
                    "{sign}{total_hours:02}:{minutes:02}:{seconds:02}.{micros:06}"
                )
            } else {
                format!("{sign}{total_hours:02}:{minutes:02}:{seconds:02}")
            }
        }
    }
}
