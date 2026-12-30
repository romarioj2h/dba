//! Workspace tabs: multiple independent table views and SQL query editors per session.

use crate::db::{ColumnInfo, DbSession, QueryResult};
use crate::query::QueryState;
use crate::row_edit::{build_insert_sql, build_update_sql, RowEditState};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TableTabView {
    Data,
    Schema,
}

#[derive(Default)]
pub struct TableView {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub total_rows: usize,
    pub page: usize,
    pub page_size: usize,
}

pub struct TableTab {
    pub id: usize,
    pub database: String,
    pub table: String,
    pub kind: String,
    pub view: TableTabView,
    pub table_view: TableView,
    pub table_error: Option<String>,
    pub schema_columns: Vec<ColumnInfo>,
    pub schema_sql: Option<String>,
    pub row_edit: RowEditState,
}

impl TableTab {
    pub fn open(
        id: usize,
        db: &mut DbSession,
        database: String,
        table: String,
        kind: String,
    ) -> Self {
        let mut tab = Self {
            id,
            database,
            table,
            kind,
            view: TableTabView::Data,
            table_view: TableView {
                page_size: 50,
                ..Default::default()
            },
            table_error: None,
            schema_columns: Vec::new(),
            schema_sql: None,
            row_edit: RowEditState::default(),
        };
        tab.reload(db);
        tab
    }

    pub fn reload(&mut self, db: &mut DbSession) {
        let database = self.database.clone();
        let table = self.table.clone();
        self.table_error = None;
        match db.list_columns(&database, &table) {
            Ok(cols) => self.schema_columns = cols,
            Err(e) => self.table_error = Some(e),
        }
        self.schema_sql = match db.table_schema(&database, &table) {
            Ok(sql) => sql,
            Err(e) => {
                self.table_error = Some(e);
                None
            }
        };
        match db.count_rows(&database, &table) {
            Ok(total) => {
                self.table_view.total_rows = total;
                let pages = self.page_count().max(1);
                if self.table_view.page >= pages {
                    self.table_view.page = pages - 1;
                }
                let limit = self.table_view.page_size.max(1);
                let offset = self.table_view.page * limit;
                match db.fetch_rows(&database, &table, limit, offset) {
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
        self.row_edit.reset_for_rows(
            &self.table_view.rows,
            &self.schema_columns,
            &self.table_view.columns,
            self.kind != "view",
        );
    }

    pub fn commit_row_edits(&mut self, db: &mut DbSession) -> bool {
        match self.try_commit_row_edits(db) {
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

    fn try_commit_row_edits(&mut self, db: &mut DbSession) -> Result<String, String> {
        if !self.row_edit.editable {
            return Err("This table is read-only (editing requires a primary key).".to_string());
        }
        let columns = self.table_view.columns.clone();
        let primary_key = self.row_edit.primary_key.clone();
        let mut updates = Vec::new();
        for (row_idx, drafts) in self.row_edit.drafts.iter().enumerate() {
            let Some(original) = self.table_view.rows.get(row_idx) else {
                continue;
            };
            if let Some(statement) = build_update_sql(
                &self.database,
                &self.table,
                &columns,
                &primary_key,
                original,
                drafts,
            ) {
                updates.push(statement);
            }
        }
        let insert = self.row_edit.new_row.as_ref().map(|new_row| {
            build_insert_sql(
                &self.database,
                &self.table,
                &columns,
                &self.schema_columns,
                new_row,
            )
        });
        if updates.is_empty() && insert.is_none() {
            return Err("No changes to commit.".to_string());
        }
        let updated_count = updates.len();
        let has_insert = insert.is_some();

        db.begin()?;
        for (sql, params) in updates {
            if let Err(e) = db.exec_params(&sql, params) {
                db.rollback();
                return Err(format!("Update failed: {e}"));
            }
        }
        if let Some((sql, params)) = insert {
            if let Err(e) = db.exec_params(&sql, params) {
                db.rollback();
                return Err(format!("Insert failed: {e}"));
            }
        }
        if let Err(e) = db.commit() {
            db.rollback();
            return Err(format!("Commit failed: {e}"));
        }
        if has_insert {
            // Jump to the last page so the newly inserted row is visible.
            self.table_view.page = usize::MAX;
        }
        self.reload(db);
        Ok(if has_insert {
            format!("Saved: {updated_count} row(s) updated, new row inserted.")
        } else {
            format!("Saved: {updated_count} row(s) updated.")
        })
    }

    pub fn page_count(&self) -> usize {
        let size = self.table_view.page_size.max(1);
        self.table_view.total_rows.div_ceil(size)
    }

    pub fn set_page(&mut self, db: &mut DbSession, page: usize) {
        let pages = self.page_count().max(1);
        self.table_view.page = page.min(pages - 1);
        self.reload(db);
    }

    pub fn set_page_size(&mut self, db: &mut DbSession, size: usize) {
        self.table_view.page_size = size.max(1);
        self.table_view.page = 0;
        self.reload(db);
    }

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

pub struct QueryTab {
    pub id: usize,
    pub title: String,
    pub query: QueryState,
}

pub enum WorkspaceTab {
    Table(TableTab),
    Query(QueryTab),
}

impl WorkspaceTab {
    pub fn id(&self) -> usize {
        match self {
            WorkspaceTab::Table(tab) => tab.id,
            WorkspaceTab::Query(tab) => tab.id,
        }
    }

    pub fn title(&self) -> &str {
        match self {
            WorkspaceTab::Table(tab) => &tab.table,
            WorkspaceTab::Query(tab) => &tab.title,
        }
    }

    pub fn tooltip(&self) -> String {
        match self {
            WorkspaceTab::Table(tab) => {
                format!("{}.{} ({})", tab.database, tab.table, tab.kind)
            }
            WorkspaceTab::Query(_) => "SQL query".to_string(),
        }
    }

    pub fn has_unsaved_changes(&self) -> bool {
        match self {
            WorkspaceTab::Table(tab) => tab.row_edit.has_changes(),
            WorkspaceTab::Query(_) => false,
        }
    }
}
