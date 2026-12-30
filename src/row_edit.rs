//! Inline row editing state and SQL generation for the Data tab.

use crate::db::ColumnInfo;
use mysql::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CellState {
    /// New-row cell left untouched: omit the column on INSERT (use default/auto increment).
    Unset,
    Null,
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellDraft {
    pub state: CellState,
    pub original: CellState,
}

impl CellDraft {
    pub fn from_display(display: &str) -> Self {
        let state = if display == "NULL" {
            CellState::Null
        } else {
            CellState::Text(display.to_string())
        };
        Self {
            original: state.clone(),
            state,
        }
    }

    pub fn unset() -> Self {
        Self {
            state: CellState::Unset,
            original: CellState::Unset,
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.state != self.original
    }

    pub fn is_null(&self) -> bool {
        self.state == CellState::Null
    }

    pub fn text(&self) -> &str {
        match &self.state {
            CellState::Text(text) => text,
            CellState::Null | CellState::Unset => "",
        }
    }

    pub fn set_text(&mut self, text: String) {
        self.state = CellState::Text(text);
    }

    pub fn set_null(&mut self) {
        self.state = CellState::Null;
    }

    pub fn reset(&mut self) {
        self.state = self.original.clone();
    }
}

/// Identifies the single cell currently in edit mode (opened by double-click).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellRef {
    Existing { row: usize, col: usize },
    New { col: usize },
}

#[derive(Default)]
pub struct RowEditState {
    /// Drafts mirroring `table_view.rows` for the current page.
    pub drafts: Vec<Vec<CellDraft>>,
    /// Pending new row, aligned with the displayed columns.
    pub new_row: Option<Vec<CellDraft>>,
    /// Indices (into the displayed columns) of the table's primary key columns.
    pub primary_key: Vec<usize>,
    /// True when the opened table is a base table with a usable primary key.
    pub editable: bool,
    pub message: Option<Result<String, String>>,
    /// Cell currently being edited, if any.
    pub editing: Option<CellRef>,
    /// Focus the editor once on the next frame.
    pub edit_focus_pending: bool,
}

impl RowEditState {
    pub fn reset_for_rows(
        &mut self,
        rows: &[Vec<String>],
        schema_columns: &[ColumnInfo],
        display_columns: &[String],
        is_base_table: bool,
    ) {
        self.drafts = rows
            .iter()
            .map(|row| row.iter().map(|cell| CellDraft::from_display(cell)).collect())
            .collect();
        self.new_row = None;
        self.editing = None;
        self.edit_focus_pending = false;
        self.primary_key = primary_key_positions(schema_columns, display_columns);
        let pk_columns: Vec<&ColumnInfo> = schema_columns
            .iter()
            .filter(|c| c.key.eq_ignore_ascii_case("PRI"))
            .collect();
        let all_pk_displayed = !pk_columns.is_empty()
            && pk_columns
                .iter()
                .all(|c| display_columns.iter().any(|name| name == &c.name))
            && self.primary_key.len() == pk_columns.len();
        let all_pk_editable = pk_columns.iter().all(|c| is_editable_column(c));
        self.editable =
            is_base_table && all_pk_displayed && all_pk_editable && !display_columns.is_empty();
    }

    pub fn dirty_cell_count(&self) -> usize {
        self.drafts
            .iter()
            .flatten()
            .filter(|draft| draft.is_dirty())
            .count()
    }

    pub fn has_changes(&self) -> bool {
        self.new_row.is_some() || self.drafts.iter().flatten().any(|d| d.is_dirty())
    }

    pub fn discard(&mut self) {
        for draft in self.drafts.iter_mut().flatten() {
            draft.reset();
        }
        self.new_row = None;
        self.editing = None;
        self.edit_focus_pending = false;
        self.message = None;
    }
}

pub fn primary_key_positions(
    schema_columns: &[ColumnInfo],
    display_columns: &[String],
) -> Vec<usize> {
    schema_columns
        .iter()
        .filter(|c| c.key.eq_ignore_ascii_case("PRI"))
        .filter_map(|c| display_columns.iter().position(|name| name == &c.name))
        .collect()
}

pub fn column_meta<'a>(schema_columns: &'a [ColumnInfo], name: &str) -> Option<&'a ColumnInfo> {
    schema_columns.iter().find(|c| c.name == name)
}

pub fn is_generated(column: &ColumnInfo) -> bool {
    column.extra.to_ascii_uppercase().contains("GENERATED")
}

/// Columns whose value cannot be round-tripped through a plain text field.
pub fn is_editable_column(column: &ColumnInfo) -> bool {
    if is_generated(column) {
        return false;
    }
    let kind = column.col_type.to_ascii_lowercase();
    !(kind.contains("blob")
        || kind.contains("binary")
        || kind.contains("bit")
        || kind.contains("geometry"))
}

/// Placeholder shown in an empty editable cell.
pub fn cell_hint(
    meta: Option<&ColumnInfo>,
    state: &CellState,
    is_new: bool,
) -> String {
    match state {
        CellState::Text(_) => String::new(),
        CellState::Null => "NULL".to_string(),
        CellState::Unset => {
            if !is_new {
                return "NULL".to_string();
            }
            let Some(column) = meta else {
                return String::new();
            };
            if column
                .extra
                .to_ascii_lowercase()
                .contains("auto_increment")
            {
                "AUTO".to_string()
            } else if let Some(default) = &column.default_value {
                if default.is_empty() {
                    "DEFAULT".to_string()
                } else {
                    format!("default {default}")
                }
            } else if column.nullable {
                "NULL (default)".to_string()
            } else {
                "required".to_string()
            }
        }
    }
}

fn quote_ident(ident: &str) -> String {
    format!("`{}`", ident.replace('`', "``"))
}

fn qualified(database: &str, table: &str) -> String {
    format!("{}.{}", quote_ident(database), quote_ident(table))
}

fn cell_value(state: &CellState) -> Value {
    match state {
        CellState::Null | CellState::Unset => Value::NULL,
        CellState::Text(text) => Value::Bytes(text.clone().into_bytes()),
    }
}

fn original_value(display: &str) -> Value {
    if display == "NULL" {
        Value::NULL
    } else {
        Value::Bytes(display.as_bytes().to_vec())
    }
}

/// Build an UPDATE for one modified row, using the original primary key in WHERE.
#[allow(clippy::type_complexity)]
pub fn build_update_sql(
    database: &str,
    table: &str,
    display_columns: &[String],
    primary_key: &[usize],
    original_row: &[String],
    drafts: &[CellDraft],
) -> Option<(String, Vec<Value>)> {
    let mut set_clauses = Vec::new();
    let mut params = Vec::new();
    for (idx, draft) in drafts.iter().enumerate() {
        if !draft.is_dirty() {
            continue;
        }
        let column = display_columns.get(idx)?;
        set_clauses.push(format!("{} = ?", quote_ident(column)));
        params.push(cell_value(&draft.state));
    }
    if set_clauses.is_empty() {
        return None;
    }
    let mut where_clauses = Vec::new();
    for &idx in primary_key {
        let column = display_columns.get(idx)?;
        let original = original_row.get(idx)?;
        where_clauses.push(format!("{} <=> ?", quote_ident(column)));
        params.push(original_value(original));
    }
    if where_clauses.is_empty() {
        return None;
    }
    let sql = format!(
        "UPDATE {} SET {} WHERE {} LIMIT 1",
        qualified(database, table),
        set_clauses.join(", "),
        where_clauses.join(" AND ")
    );
    Some((sql, params))
}

/// Build an INSERT for a pending new row. Untouched columns are omitted so the
/// database applies defaults and AUTO_INCREMENT values.
pub fn build_insert_sql(
    database: &str,
    table: &str,
    display_columns: &[String],
    schema_columns: &[ColumnInfo],
    new_row: &[CellDraft],
) -> (String, Vec<Value>) {
    let mut names = Vec::new();
    let mut placeholders = Vec::new();
    let mut params = Vec::new();
    for (idx, draft) in new_row.iter().enumerate() {
        let Some(column) = display_columns.get(idx) else {
            continue;
        };
        let Some(meta) = column_meta(schema_columns, column) else {
            continue;
        };
        if !is_editable_column(meta) {
            continue;
        }
        match &draft.state {
            CellState::Unset => continue,
            state => {
                names.push(quote_ident(column));
                placeholders.push("?");
                params.push(cell_value(state));
            }
        }
    }
    let sql = if names.is_empty() {
        format!("INSERT INTO {} () VALUES ()", qualified(database, table))
    } else {
        format!(
            "INSERT INTO {} ({}) VALUES ({})",
            qualified(database, table),
            names.join(", "),
            placeholders.join(", ")
        )
    };
    (sql, params)
}

#[cfg(test)]
#[path = "row_edit_tests.rs"]
mod tests;
