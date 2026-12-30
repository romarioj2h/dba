//! Tests for inline row editing SQL generation and drafts.

use super::*;

    fn col(name: &str, key: &str) -> ColumnInfo {
        ColumnInfo {
            name: name.to_string(),
            col_type: "varchar(50)".to_string(),
            nullable: true,
            default_value: None,
            key: key.to_string(),
            extra: String::new(),
        }
    }

    #[test]
    fn drafts_track_dirty_and_revert() {
        let mut draft = CellDraft::from_display("Alice");
        assert!(!draft.is_dirty());
        draft.set_text("Alicia".to_string());
        assert!(draft.is_dirty());
        assert_eq!(draft.text(), "Alicia");
        draft.reset();
        assert!(!draft.is_dirty());
        assert_eq!(draft.text(), "Alice");

        let mut null_draft = CellDraft::from_display("NULL");
        assert!(null_draft.is_null());
        assert_eq!(null_draft.text(), "");
        null_draft.set_text("value".to_string());
        assert!(null_draft.is_dirty());
    }

    #[test]
    fn builds_update_with_original_primary_key() {
        let columns = vec!["id".to_string(), "name".to_string()];
        let original = vec!["7".to_string(), "Alice".to_string()];
        let drafts = vec![
            CellDraft::from_display("7"),
            {
                let mut d = CellDraft::from_display("Alice");
                d.set_text("Alicia".to_string());
                d
            },
        ];
        let (sql, params) = build_update_sql("db", "users", &columns, &[0], &original, &drafts)
            .expect("update");
        assert_eq!(
            sql,
            "UPDATE `db`.`users` SET `name` = ? WHERE `id` <=> ? LIMIT 1"
        );
        assert_eq!(
            params,
            vec![
                Value::Bytes(b"Alicia".to_vec()),
                Value::Bytes(b"7".to_vec())
            ]
        );
    }

    #[test]
    fn builds_insert_skipping_unset_and_generated() {
        let columns = vec!["id".to_string(), "name".to_string(), "full".to_string()];
        let mut generated = col("full", "");
        generated.extra = "STORED GENERATED".to_string();
        let schema = vec![col("id", "PRI"), col("name", ""), generated];
        let new_row = vec![
            CellDraft::unset(),
            {
                let mut d = CellDraft::unset();
                d.set_text("Bob".to_string());
                d
            },
            {
                let mut d = CellDraft::unset();
                d.set_text("ignored".to_string());
                d
            },
        ];
        let (sql, params) =
            build_insert_sql("db", "users", &columns, &schema, &new_row);
        assert_eq!(
            sql,
            "INSERT INTO `db`.`users` (`name`) VALUES (?)"
        );
        assert_eq!(params, vec![Value::Bytes(b"Bob".to_vec())]);

        let all_unset = vec![CellDraft::unset(), CellDraft::unset(), CellDraft::unset()];
        let (sql, params) =
            build_insert_sql("db", "users", &columns, &schema, &all_unset);
        assert_eq!(sql, "INSERT INTO `db`.`users` () VALUES ()");
        assert!(params.is_empty());
    }

    #[test]
    fn editable_requires_base_table_and_primary_key() {
        let schema = vec![col("id", "PRI"), col("name", "")];
        let display = vec!["id".to_string(), "name".to_string()];
        let rows = vec![vec!["1".to_string(), "Alice".to_string()]];
        let mut state = RowEditState::default();
        state.reset_for_rows(&rows, &schema, &display, true);
        assert!(state.editable);
        assert_eq!(state.primary_key, vec![0]);
        state.reset_for_rows(&rows, &schema, &display, false);
        assert!(!state.editable);
        let no_pk = vec![col("name", "")];
        state.reset_for_rows(&rows[..1], &no_pk, &display[1..], true);
        assert!(!state.editable);
    }
