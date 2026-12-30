//! Tests for SQL autocomplete helpers.

use super::*;

    fn catalog() -> AutocompleteCatalog {
        AutocompleteCatalog::new(
            vec!["users".to_string(), "orders".to_string()],
            vec![
                ("users".to_string(), "id".to_string()),
                ("users".to_string(), "username".to_string()),
                ("orders".to_string(), "id".to_string()),
                ("orders".to_string(), "total".to_string()),
            ],
        )
    }

    #[test]
    fn suggests_only_tables_and_columns() {
        let c = catalog();
        let names: Vec<String> = c
            .suggestions("us", None)
            .into_iter()
            .map(|i| i.text)
            .collect();
        assert_eq!(names, vec!["users", "username"]);

        let names: Vec<String> = c
            .suggestions("o", None)
            .into_iter()
            .map(|i| i.text)
            .collect();
        assert_eq!(names, vec!["orders"]);
        assert!(c.suggestions("sel", None).is_empty());
        assert!(c.suggestions("users", None).is_empty());
    }

    #[test]
    fn dot_context_filters_columns_to_table() {
        let c = catalog();
        let (ctx, start, prefix) = token_context("SELECT users.us FROM users", 15);
        assert_eq!(ctx.as_deref(), Some("users"));
        assert_eq!(start, 13);
        assert_eq!(prefix, "us");
        let names: Vec<String> = c
            .suggestions(&prefix, ctx.as_deref())
            .into_iter()
            .map(|i| i.text)
            .collect();
        assert_eq!(names, vec!["username"]);

        let names: Vec<String> = c
            .suggestions("", Some("orders"))
            .into_iter()
            .map(|i| i.text)
            .collect();
        assert_eq!(names, vec!["id", "total"]);
    }

    #[test]
    fn state_dismiss_and_selection() {
        let c = catalog();
        let mut state = AutocompleteState::default();
        state.update(&c, "SELECT us", 9);
        assert!(state.open);
        assert_eq!(state.items.len(), 2);
        state.move_selection(1);
        assert_eq!(state.selected_item().unwrap().text, "username");
        state.move_selection(1);
        assert_eq!(state.selected_item().unwrap().text, "users");
        state.dismiss();
        state.update(&c, "SELECT us", 9);
        assert!(!state.open);
        state.update(&c, "SELECT use", 10);
        assert!(state.open);
    }

    #[test]
    fn ignores_strings_and_comments() {
        assert!(!is_inside_literal_or_comment("SELECT us", 9));
        assert!(is_inside_literal_or_comment("SELECT 'us", 10));
        assert!(is_inside_literal_or_comment("SELECT * -- us", 14));
        assert!(!is_inside_literal_or_comment("SELECT 'x' us", 12));
    }

    #[test]
    fn replaces_char_ranges_with_unicode() {
        let (text, cursor) = replace_char_range("SELECT üs FROM t", 7, 9, "username");
        assert_eq!(text, "SELECT username FROM t");
        assert_eq!(cursor, 15);
    }

    #[test]
    fn keeps_schema_column_order_and_recovers_after_dismiss_changes() {
        let c = AutocompleteCatalog::new(
            vec!["customers".to_string()],
            vec![
                ("customers".to_string(), "id".to_string()),
                ("customers".to_string(), "name".to_string()),
                ("customers".to_string(), "email".to_string()),
            ],
        );
        let names: Vec<String> = c
            .suggestions("", Some("customers"))
            .into_iter()
            .map(|i| i.text)
            .collect();
        assert_eq!(names, vec!["id", "name", "email"]);

        let mut state = AutocompleteState::default();
        state.update(&c, "SELECT na", 9);
        assert!(state.open);
        state.dismiss();
        state.update(&c, "SELECT nam", 10);
        assert!(state.open);
        state.update(&c, "SELECT na", 9);
        assert!(state.open);
    }
