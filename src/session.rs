//! State of an open MySQL connection: selected database, tables and paginated rows.

use crate::db::{ColumnInfo, DbSession, QueryResult, TableInfo};
use crate::model::Connection;
use crate::row_edit::{build_insert_sql, build_update_sql, RowEditState};

#[derive(Default)]
pub struct TableView {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub total_rows: usize,
    pub page: usize,
    pub page_size: usize,
}

pub struct Session {
    pub connection_id: String,
    pub connection_name: String,
    pub endpoint: String,
    pub db: DbSession,
    pub selected_database: String,
    pub tables: Vec<TableInfo>,
    /// Table currently opened in the Data/Schema tabs.
    pub selected_table: Option<String>,
    /// Table highlighted in the table list (moved with arrow keys; opened with Enter).
    pub highlighted_table: Option<String>,
    pub table_view: TableView,
    pub table_error: Option<String>,
    pub schema_columns: Vec<ColumnInfo>,
    pub schema_sql: Option<String>,
    pub table_filter: String,
    pub row_edit: RowEditState,
}

impl Session {
    pub fn open(conn: &Connection) -> Result<Self, String> {
        let mut db = DbSession::open(&conn.draft())?;
        let preferred = conn.database.trim();
        let selected_database = if !preferred.is_empty() && db.databases.iter().any(|d| d == preferred) {
            preferred.to_string()
        } else {
            db.databases
                .first()
                .cloned()
                .unwrap_or_else(|| preferred.to_string())
        };
        // Make unqualified queries target the database shown in the toolbar.
        db.use_database(&selected_database)?;
        let mut session = Self {
            connection_id: conn.id.clone(),
            connection_name: conn.name.clone(),
            endpoint: conn.endpoint(),
            db,
            selected_database,
            tables: Vec::new(),
            selected_table: None,
            highlighted_table: None,
            table_view: TableView {
                page_size: 50,
                ..Default::default()
            },
            table_error: None,
            schema_columns: Vec::new(),
            schema_sql: None,
            table_filter: String::new(),
            row_edit: RowEditState::default(),
        };
        session.reload_tables();
        if let Some(first) = session.tables.first() {
            let name = first.name.clone();
            session.select_table(name);
        }
        Ok(session)
    }

    pub fn reload_tables(&mut self) {
        let mut database_changed = false;
        if let Ok(dbs) = self.db.refresh_databases() {
            if !dbs.iter().any(|d| d == &self.selected_database) {
                self.selected_database = dbs.first().cloned().unwrap_or_default();
                self.selected_table = None;
                self.highlighted_table = None;
                self.clear_table();
                database_changed = true;
            }
        }
        if self.selected_database.is_empty() {
            self.tables.clear();
            self.highlighted_table = None;
            return;
        }
        if database_changed {
            // The previously selected database was dropped; follow the fallback.
            if let Err(e) = self.db.use_database(&self.selected_database) {
                self.table_error = Some(e);
            }
        }
        match self.db.list_tables(&self.selected_database) {
            Ok(tables) => {
                self.tables = tables;
                self.table_error = None;
                let still_exists = self
                    .selected_table
                    .as_ref()
                    .is_some_and(|sel| self.tables.iter().any(|t| &t.name == sel));
                if still_exists {
                    self.reload_table();
                } else {
                    self.selected_table = None;
                    self.clear_table();
                }
                let highlighted_exists = self.highlighted_table.as_ref().is_some_and(|h| {
                    self.tables.iter().any(|t| &t.name == h)
                });
                if !highlighted_exists {
                    self.highlighted_table = self
                        .selected_table
                        .clone()
                        .or_else(|| self.tables.first().map(|t| t.name.clone()));
                }
            }
            Err(e) => {
                self.tables.clear();
                self.highlighted_table = None;
                self.table_error = Some(e);
            }
        }
    }

    pub fn switch_database(&mut self, database: String) {
        if self.selected_database == database {
            return;
        }
        self.selected_database = database;
        self.selected_table = None;
        self.highlighted_table = None;
        self.clear_table();
        let use_result = self.db.use_database(&self.selected_database);
        self.reload_tables();
        if let Some(first) = self.tables.first() {
            let name = first.name.clone();
            self.select_table(name);
        }
        if let Err(e) = use_result {
            self.table_error = Some(e);
        }
    }

    /// Run user SQL against the selected database and refresh the browser.
    pub fn run_query(&mut self, sql: &str) -> Result<QueryResult, String> {
        // Unqualified table names resolve against the selected database.
        if !self.selected_database.is_empty() {
            self.db.use_database(&self.selected_database)?;
        }
        let result = self.db.run_query(sql)?;
        self.reload_tables();
        Ok(result)
    }

    fn clear_table(&mut self) {
        let page_size = self.table_view.page_size;
        self.table_view = TableView {
            page_size,
            ..Default::default()
        };
        self.schema_columns.clear();
        self.schema_sql = None;
        self.row_edit = RowEditState::default();
    }

    /// Open a table: load its rows and schema (used by mouse click and Enter).
    pub fn select_table(&mut self, name: String) {
        self.highlighted_table = Some(name.clone());
        self.selected_table = Some(name);
        self.table_view.page = 0;
        self.row_edit.message = None;
        self.reload_table();
    }

    /// Move the table-list highlight without loading any rows.
    pub fn highlight_table(&mut self, name: String) {
        self.highlighted_table = Some(name);
    }

    pub fn reload_table(&mut self) {
        let Some(table) = self.selected_table.clone() else {
            return;
        };
        let database = self.selected_database.clone();
        self.table_error = None;
        match self.db.list_columns(&database, &table) {
            Ok(cols) => self.schema_columns = cols,
            Err(e) => self.table_error = Some(e),
        }
        self.schema_sql = match self.db.table_schema(&database, &table) {
            Ok(sql) => sql,
            Err(e) => {
                self.table_error = Some(e);
                None
            }
        };
        match self.db.count_rows(&database, &table) {
            Ok(total) => {
                self.table_view.total_rows = total;
                let pages = self.page_count().max(1);
                if self.table_view.page >= pages {
                    self.table_view.page = pages - 1;
                }
                let limit = self.table_view.page_size.max(1);
                let offset = self.table_view.page * limit;
                match self.db.fetch_rows(&database, &table, limit, offset) {
                    Ok(result) => {
                        self.table_view.columns = result.columns;
                        self.table_view.rows = result.rows;
                    }
                    Err(e) => {
                        self.table_view.columns.clear();
                        self.table_view.rows.clear();
                        self.table_error = Some(e);
                    }
                }
            }
            Err(e) => {
                self.table_view.total_rows = 0;
                self.table_view.columns.clear();
                self.table_view.rows.clear();
                self.table_error = Some(e);
            }
        }
        self.rebuild_row_edit();
    }

    fn rebuild_row_edit(&mut self) {
        let is_base_table = self
            .selected_table
            .as_ref()
            .and_then(|sel| self.tables.iter().find(|t| &t.name == sel))
            .is_some_and(|t| t.kind != "view");
        self.row_edit.reset_for_rows(
            &self.table_view.rows,
            &self.schema_columns,
            &self.table_view.columns,
            is_base_table,
        );
    }

    /// Commit pending cell edits and an optional new row in one transaction.
    /// Returns true on success and stores a status/error message in `row_edit.message`.
    pub fn commit_row_edits(&mut self) -> bool {
        match self.try_commit_row_edits() {
            Ok(message) => {
                self.row_edit.message = Some(Ok(message));
                true
            }
            Err(error) => {
                self.row_edit.message = Some(Err(error));
                false
            }
        }
    }

    fn try_commit_row_edits(&mut self) -> Result<String, String> {
        let Some(table) = self.selected_table.clone() else {
            return Err("No table selected.".to_string());
        };
        if !self.row_edit.editable {
            return Err("This table is read-only (editing requires a primary key).".to_string());
        }
        let database = self.selected_database.clone();
        let columns = self.table_view.columns.clone();
        let primary_key = self.row_edit.primary_key.clone();
        let mut updates = Vec::new();
        for (row_idx, drafts) in self.row_edit.drafts.iter().enumerate() {
            let Some(original) = self.table_view.rows.get(row_idx) else {
                continue;
            };
            if let Some(statement) =
                build_update_sql(&database, &table, &columns, &primary_key, original, drafts)
            {
                updates.push(statement);
            }
        }
        let insert = self.row_edit.new_row.as_ref().map(|new_row| {
            build_insert_sql(&database, &table, &columns, &self.schema_columns, new_row)
        });
        if updates.is_empty() && insert.is_none() {
            return Err("No changes to commit.".to_string());
        }
        let updated_count = updates.len();
        let has_insert = insert.is_some();

        self.db.begin()?;
        for (sql, params) in updates {
            if let Err(e) = self.db.exec_params(&sql, params) {
                self.db.rollback();
                return Err(format!("Update failed: {e}"));
            }
        }
        if let Some((sql, params)) = insert {
            if let Err(e) = self.db.exec_params(&sql, params) {
                self.db.rollback();
                return Err(format!("Insert failed: {e}"));
            }
        }
        if let Err(e) = self.db.commit() {
            self.db.rollback();
            return Err(format!("Commit failed: {e}"));
        }
        if has_insert {
            // Jump to the last page so the newly inserted row is visible.
            self.table_view.page = usize::MAX;
        }
        self.reload_table();
        Ok(if has_insert {
            format!("Saved: {updated_count} row(s) updated, new row inserted.")
        } else {
            format!("Saved: {updated_count} row(s) updated.")
        })
    }

    /// Number of pages for the current table (may be 0 when the table is empty).
    pub fn page_count(&self) -> usize {
        let size = self.table_view.page_size.max(1);
        self.table_view.total_rows.div_ceil(size)
    }

    pub fn set_page(&mut self, page: usize) {
        let pages = self.page_count().max(1);
        self.table_view.page = page.min(pages - 1);
        self.reload_table();
    }

    pub fn set_page_size(&mut self, size: usize) {
        self.table_view.page_size = size.max(1);
        self.table_view.page = 0;
        self.reload_table();
    }

    /// Snapshot of the current page, used by the UI grid.
    pub fn current_page(&self) -> QueryResult {
        QueryResult {
            columns: self.table_view.columns.clone(),
            rows: self.table_view.rows.clone(),
            truncated: false,
            affected: None,
            message: String::new(),
        }
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
