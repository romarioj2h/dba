//! Autocomplete data and helpers for SQL table and column names.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompletionKind {
    Table,
    Column,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletionItem {
    pub text: String,
    pub kind: CompletionKind,
    pub detail: String,
}

#[derive(Clone, Debug, Default)]
pub struct ColumnEntry {
    pub table: String,
    pub name: String,
}

/// Tables and columns available for completion in the selected database.
#[derive(Clone, Debug, Default)]
pub struct AutocompleteCatalog {
    tables: Vec<String>,
    columns: Vec<ColumnEntry>,
}

impl AutocompleteCatalog {
    pub fn new(tables: Vec<String>, columns: Vec<(String, String)>) -> Self {
        let mut table_names: Vec<String> = tables;
        table_names.sort_by_key(|name| name.to_ascii_lowercase());
        table_names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));

        // Preserve the caller's order (schema ordinal order) so columns appear in
        // table order and base-table columns are preferred over duplicate view columns.
        let mut column_entries: Vec<ColumnEntry> = columns
            .into_iter()
            .map(|(table, name)| ColumnEntry { table, name })
            .collect();
        column_entries.dedup_by(|a, b| {
            a.table.eq_ignore_ascii_case(&b.table) && a.name.eq_ignore_ascii_case(&b.name)
        });

        Self {
            tables: table_names,
            columns: column_entries,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.tables.is_empty() && self.columns.is_empty()
    }

    /// Suggestions matching `prefix`. When `table_context` is given (the text
    /// before a dot), only columns belonging to that table are returned.
    pub fn suggestions(
        &self,
        prefix: &str,
        table_context: Option<&str>,
    ) -> Vec<CompletionItem> {
        let lower = prefix.to_ascii_lowercase();
        let matches = |name: &str| {
            let candidate = name.to_ascii_lowercase();
            candidate.starts_with(&lower) && candidate != lower
        };

        if let Some(table) = table_context {
            let known = self.tables.iter().any(|t| t.eq_ignore_ascii_case(table));
            if !known {
                return Vec::new();
            }
            let mut seen: Vec<String> = Vec::new();
            let mut items = Vec::new();
            for column in &self.columns {
                if !column.table.eq_ignore_ascii_case(table) || !matches(&column.name) {
                    continue;
                }
                let key = column.name.to_ascii_lowercase();
                if seen.contains(&key) {
                    continue;
                }
                seen.push(key);
                items.push(CompletionItem {
                    text: column.name.clone(),
                    kind: CompletionKind::Column,
                    detail: column.table.clone(),
                });
            }
            return items;
        }

        if prefix.is_empty() {
            return Vec::new();
        }

        let mut items = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        for table in &self.tables {
            if !matches(table) {
                continue;
            }
            let key = table.to_ascii_lowercase();
            seen.push(key);
            items.push(CompletionItem {
                text: table.clone(),
                kind: CompletionKind::Table,
                detail: "table".to_string(),
            });
        }
        for column in &self.columns {
            if !matches(&column.name) {
                continue;
            }
            let key = column.name.to_ascii_lowercase();
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            items.push(CompletionItem {
                text: column.name.clone(),
                kind: CompletionKind::Column,
                detail: column.table.clone(),
            });
        }
        items
    }
}

#[derive(Clone, Debug, Default)]
pub struct AutocompleteState {
    pub open: bool,
    pub items: Vec<CompletionItem>,
    pub selected: usize,
    pub token_start: usize,
    pub token_end: usize,
    key: Option<(usize, String)>,
    dismissed: Option<(usize, String)>,
    /// Request a one-shot scroll of the selected item into view (avoids
    /// restarting the scroll animation every frame, which caused flicker).
    pub scroll_to_selected: bool,
}

impl AutocompleteState {
    pub fn update(&mut self, catalog: &AutocompleteCatalog, sql: &str, cursor: usize) {
        if catalog.is_empty() || is_inside_literal_or_comment(sql, cursor) {
            self.open = false;
            return;
        }
        let (context, start, prefix) = token_context(sql, cursor);
        if prefix.is_empty() && context.is_none() {
            self.open = false;
            return;
        }
        let was_open = self.open;
        let key = (start, prefix.clone());
        if self.dismissed.as_ref() == Some(&key) {
            self.open = false;
            return;
        }
        if self.dismissed.is_some() {
            // The token changed after Escape; allow suggestions again.
            self.dismissed = None;
        }
        let items = catalog.suggestions(&prefix, context.as_deref());
        if items.is_empty() {
            self.open = false;
            self.key = None;
            return;
        }
        if self.key.as_ref() != Some(&key) {
            self.selected = 0;
            self.scroll_to_selected = true;
        }
        if !was_open {
            self.scroll_to_selected = true;
        }
        self.key = Some(key);
        self.token_start = start;
        self.token_end = cursor;
        self.items = items;
        self.selected = self.selected.min(self.items.len() - 1);
        self.open = true;
    }

    pub fn move_selection(&mut self, delta: isize) {
        if self.items.is_empty() {
            return;
        }
        let len = self.items.len() as isize;
        let next = (self.selected as isize + delta).rem_euclid(len);
        self.selected = next as usize;
        self.scroll_to_selected = true;
    }

    pub fn selected_item(&self) -> Option<&CompletionItem> {
        self.items.get(self.selected)
    }

    pub fn dismiss(&mut self) {
        self.open = false;
        self.scroll_to_selected = false;
        if let Some(key) = self.key.clone() {
            self.dismissed = Some(key);
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.items.clear();
        self.selected = 0;
        self.key = None;
        self.dismissed = None;
        self.scroll_to_selected = false;
    }
}

fn is_ident_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_' || ch == '$'
}

/// Return `(table context from text before a dot, token start char index, prefix)`.
pub fn token_context(sql: &str, cursor: usize) -> (Option<String>, usize, String) {
    let chars: Vec<char> = sql.chars().collect();
    let end = cursor.min(chars.len());
    let mut start = end;
    while start > 0 && is_ident_char(chars[start - 1]) {
        start -= 1;
    }
    let prefix: String = chars[start..end].iter().collect();
    let mut context = None;
    if start > 0 && chars[start - 1] == '.' {
        let dot = start - 1;
        let mut table_start = dot;
        while table_start > 0 && is_ident_char(chars[table_start - 1]) {
            table_start -= 1;
        }
        if table_start < dot {
            context = Some(chars[table_start..dot].iter().collect());
        }
    }
    (context, start, prefix)
}

/// Best-effort check that the cursor is inside a quoted string, quoted
/// identifier or comment, where identifier completion should stay hidden.
pub fn is_inside_literal_or_comment(sql: &str, cursor: usize) -> bool {
    let limit = cursor.min(sql.chars().count());
    let chars: Vec<char> = sql.chars().take(limit).collect();
    let mut i = 0;
    let mut quote: Option<char> = None;
    let mut line_comment = false;
    let mut block_comment = false;
    while i < chars.len() {
        let ch = chars[i];
        if line_comment {
            if ch == '\n' {
                line_comment = false;
            }
            i += 1;
            continue;
        }
        if block_comment {
            if ch == '*' && chars.get(i + 1) == Some(&'/') {
                block_comment = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if let Some(q) = quote {
            if ch == '\\' {
                i += 2;
                continue;
            }
            if ch == q {
                if chars.get(i + 1) == Some(&q) {
                    i += 2;
                    continue;
                }
                quote = None;
            }
            i += 1;
            continue;
        }
        if ch == '\'' || ch == '"' || ch == '`' {
            quote = Some(ch);
        } else if ch == '-' && chars.get(i + 1) == Some(&'-') {
            line_comment = true;
            i += 2;
            continue;
        } else if ch == '#' {
            line_comment = true;
        } else if ch == '/' && chars.get(i + 1) == Some(&'*') {
            block_comment = true;
            i += 2;
            continue;
        }
        i += 1;
    }
    quote.is_some() || line_comment || block_comment
}

/// Replace a character range and return the new text and the cursor char index.
pub fn replace_char_range(
    text: &str,
    start: usize,
    end: usize,
    replacement: &str,
) -> (String, usize) {
    let start_byte = byte_index(text, start);
    let end_byte = byte_index(text, end.max(start));
    let mut out = String::with_capacity(text.len() + replacement.len());
    out.push_str(&text[..start_byte]);
    out.push_str(replacement);
    out.push_str(&text[end_byte..]);
    (out, start + replacement.chars().count())
}

fn byte_index(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map(|(idx, _)| idx)
        .unwrap_or(text.len())
}

#[cfg(test)]
#[path = "autocomplete_tests.rs"]
mod tests;
