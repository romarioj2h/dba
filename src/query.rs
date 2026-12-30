//! State for the ad-hoc SQL query tab.

use crate::autocomplete::AutocompleteState;
use crate::db::QueryResult;

#[derive(Default)]
pub struct QueryState {
    pub sql: String,
    pub result: Option<QueryResult>,
    pub error: Option<String>,
    pub last_sql: Option<String>,
    pub run_status: Option<Result<String, String>>,
    pub autocomplete: AutocompleteState,
}

impl QueryState {
    pub fn clear(&mut self) {
        self.sql.clear();
        self.result = None;
        self.error = None;
        self.last_sql = None;
        self.run_status = None;
        self.autocomplete.close();
    }
}
