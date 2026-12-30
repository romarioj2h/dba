//! State of an open MySQL connection: database browser and workspace tabs.

use crate::autocomplete::AutocompleteCatalog;
use crate::db::{DbSession, TableInfo};
use crate::model::Connection;
use crate::query::QueryState;
use crate::tabs::{QueryTab, TableTab, WorkspaceTab};

pub struct Session {
    pub connection_id: String,
    pub connection_name: String,
    pub endpoint: String,
    pub db: DbSession,
    pub selected_database: String,
    pub tables: Vec<TableInfo>,
    /// Table and column names available to the query editor autocomplete.
    pub autocomplete: AutocompleteCatalog,
    /// Table highlighted in the table list (moved with arrow keys; opened with Enter).
    pub highlighted_table: Option<String>,
    pub table_error: Option<String>,
    pub table_filter: String,
    pub tabs: Vec<WorkspaceTab>,
    pub active_tab: Option<usize>,
    next_tab_id: usize,
    next_query_number: usize,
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
            autocomplete: AutocompleteCatalog::default(),
            highlighted_table: None,
            table_error: None,
            table_filter: String::new(),
            tabs: Vec::new(),
            active_tab: None,
            next_tab_id: 1,
            next_query_number: 1,
        };
        session.reload_tables();
        if let Some(first) = session.tables.first().map(|t| t.name.clone()) {
            session.open_table_tab(first);
        }
        Ok(session)
    }

    pub fn reload_tables(&mut self) {
        let mut database_changed = false;
        if let Ok(dbs) = self.db.refresh_databases() {
            if !dbs.iter().any(|d| d == &self.selected_database) {
                self.selected_database = dbs.first().cloned().unwrap_or_default();
                self.highlighted_table = None;
                database_changed = true;
            }
        }
        if self.selected_database.is_empty() {
            self.tables.clear();
            self.autocomplete = AutocompleteCatalog::default();
            self.highlighted_table = None;
            self.table_error = None;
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
                let mut columns = self
                    .db
                    .list_all_columns(&self.selected_database)
                    .unwrap_or_default();
                let base_tables: std::collections::HashSet<String> = tables
                    .iter()
                    .filter(|t| t.kind != "view")
                    .map(|t| t.name.to_ascii_lowercase())
                    .collect();
                // Stable partition: base tables first so their columns win duplicate names.
                columns.sort_by_key(|(table, _)| {
                    !base_tables.contains(&table.to_ascii_lowercase())
                });
                let table_names = tables.iter().map(|t| t.name.clone()).collect();
                self.autocomplete = AutocompleteCatalog::new(table_names, columns);
                self.tables = tables;
                self.table_error = None;
                let highlighted_exists = self
                    .highlighted_table
                    .as_ref()
                    .is_some_and(|h| self.tables.iter().any(|t| &t.name == h));
                if !highlighted_exists {
                    self.highlighted_table = self.tables.first().map(|t| t.name.clone());
                }
            }
            Err(e) => {
                self.tables.clear();
                self.autocomplete = AutocompleteCatalog::default();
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
        self.highlighted_table = None;
        let _ = self.db.use_database(&self.selected_database);
        self.reload_tables();
    }

    /// Run user SQL against the selected database and refresh the browser.
    #[cfg(test)]
    pub fn run_query(&mut self, sql: &str) -> Result<crate::db::QueryResult, String> {
        // Unqualified table names resolve against the selected database.
        if !self.selected_database.is_empty() {
            self.db.use_database(&self.selected_database)?;
        }
        let result = self.db.run_query(sql)?;
        self.reload_tables();
        Ok(result)
    }

    /// Move the table-list highlight without loading any rows.
    pub fn highlight_table(&mut self, name: String) {
        self.highlighted_table = Some(name);
    }

    pub fn is_table_open(&self, table: &str) -> bool {
        self.tabs.iter().any(|tab| {
            matches!(tab, WorkspaceTab::Table(t)
                if t.database == self.selected_database && t.table == table)
        })
    }

    /// Open (or activate) a table tab for the currently selected database.
    pub fn open_table_tab(&mut self, name: String) {
        self.highlighted_table = Some(name.clone());
        if let Some(existing) = self.tabs.iter().find(|tab| {
            matches!(tab, WorkspaceTab::Table(t)
                if t.database == self.selected_database && t.table == name)
        }) {
            self.active_tab = Some(existing.id());
            return;
        }
        let kind = self
            .tables
            .iter()
            .find(|t| t.name == name)
            .map(|t| t.kind.clone())
            .unwrap_or_else(|| "table".to_string());
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let tab = TableTab::open(
            id,
            &mut self.db,
            self.selected_database.clone(),
            name,
            kind,
        );
        self.tabs.push(WorkspaceTab::Table(tab));
        self.active_tab = Some(id);
        self.stop_inactive_cell_editing();
    }

    /// Create and activate a new SQL query tab.
    pub fn open_query_tab(&mut self) -> usize {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        let number = self.next_query_number;
        self.next_query_number += 1;
        self.tabs.push(WorkspaceTab::Query(QueryTab {
            id,
            title: format!("Query {number}"),
            query: QueryState::default(),
        }));
        self.active_tab = Some(id);
        self.stop_inactive_cell_editing();
        id
    }

    pub fn activate_tab(&mut self, id: usize) {
        if self.tabs.iter().any(|tab| tab.id() == id) {
            self.active_tab = Some(id);
            self.stop_inactive_cell_editing();
        }
    }

    fn stop_inactive_cell_editing(&mut self) {
        let active = self.active_tab;
        for tab in &mut self.tabs {
            if matches!(tab, WorkspaceTab::Table(t) if Some(t.id) != active) {
                if let WorkspaceTab::Table(t) = tab {
                    t.row_edit.editing = None;
                    t.row_edit.edit_focus_pending = false;
                }
            }
        }
    }

    pub fn close_tab(&mut self, id: usize) {
        let Some(pos) = self.tabs.iter().position(|tab| tab.id() == id) else {
            return;
        };
        self.tabs.remove(pos);
        if self.active_tab == Some(id) {
            if self.tabs.is_empty() {
                self.active_tab = None;
            } else {
                let next = pos.min(self.tabs.len() - 1);
                self.active_tab = Some(self.tabs[next].id());
            }
        }
    }

    pub fn active_tab_index(&self) -> Option<usize> {
        let id = self.active_tab?;
        self.tabs.iter().position(|tab| tab.id() == id)
    }

    #[cfg(test)]
    pub fn active_table_tab(&self) -> Option<&TableTab> {
        match self.tabs.get(self.active_tab_index()?) {
            Some(WorkspaceTab::Table(tab)) => Some(tab),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
