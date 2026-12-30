//! Data tab: paginated rows with double-click inline editing and new-row insertion.

use crate::db::ColumnInfo;
use crate::row_edit::{column_meta, is_editable_column, CellDraft, CellRef};
use crate::session::Session;
use crate::ui::{cells, widgets};
use eframe::egui;

const ACCENT: egui::Color32 = egui::Color32::from_rgb(64, 132, 224);
const AMBER: egui::Color32 = egui::Color32::from_rgb(214, 158, 46);
const OK_COLOR: egui::Color32 = egui::Color32::from_rgb(40, 150, 85);

pub fn render(session: &mut Session, ui: &mut egui::Ui) {
    let Some(table) = session.selected_table.clone() else {
        ui.add_space(24.0);
        ui.label(
            egui::RichText::new("Select a table from the left panel to view its rows.").weak(),
        );
        return;
    };
    let page = session.table_view.page;
    let total_rows = session.table_view.total_rows;
    let page_size = session.table_view.page_size;
    let pages = session.page_count().max(1);
    let mut new_page: Option<usize> = None;
    let mut new_page_size: Option<usize> = None;
    let mut reload = false;

    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new(&table).strong());
        ui.label(egui::RichText::new(format!("{total_rows} row(s)")).weak());
        ui.separator();
        if ui
            .add_enabled(page > 0, egui::Button::new("◀ Prev"))
            .clicked()
        {
            new_page = Some(page.saturating_sub(1));
        }
        ui.label(format!("Page {} / {}", page + 1, pages));
        if ui
            .add_enabled(page + 1 < pages, egui::Button::new("Next ▶"))
            .clicked()
        {
            new_page = Some(page + 1);
        }
        ui.separator();
        ui.label("Rows per page:");
        egui::ComboBox::from_id_salt("page_size_selector")
            .selected_text(page_size.to_string())
            .width(64.0)
            .show_ui(ui, |ui| {
                for size in [10usize, 25, 50, 100, 250] {
                    if ui
                        .selectable_label(page_size == size, size.to_string())
                        .clicked()
                    {
                        new_page_size = Some(size);
                    }
                }
            });
        if ui.button("⟳").on_hover_text("Reload rows").clicked() {
            reload = true;
        }
    });

    if let Some(size) = new_page_size {
        session.set_page_size(size);
    } else if let Some(target) = new_page {
        session.set_page(target);
    } else if reload {
        session.reload_table();
    }

    ui.add_space(4.0);
    if let Some(err) = &session.table_error {
        widgets::error_label(ui, err);
        return;
    }
    if session.table_view.columns.is_empty() {
        ui.label(egui::RichText::new("This table has no columns.").weak());
        return;
    }

    if session.row_edit.editable {
        render_edit_toolbar(session, ui);
        ui.add_space(4.0);
        if let Some(message) = &session.row_edit.message {
            match message {
                Ok(text) => {
                    ui.colored_label(OK_COLOR, format!("✔ {text}"));
                }
                Err(text) => {
                    widgets::error_label(ui, text);
                }
            }
        }
        if render_edit_grid(session, ui) {
            session.row_edit.message = None;
        }
    } else {
        ui.label(
            egui::RichText::new(
                "Read-only: inline editing requires a base table with a primary key.",
            )
            .small()
            .weak(),
        );
        ui.add_space(4.0);
        if session.table_view.rows.is_empty() {
            ui.label(egui::RichText::new("No rows on this page.").weak());
        }
        let result = session.current_page();
        widgets::result_grid(ui, "table_rows_grid", &result.columns, &result.rows);
    }
}

fn render_edit_toolbar(session: &mut Session, ui: &mut egui::Ui) {
    let dirty_cells = session.row_edit.dirty_cell_count();
    let has_new = session.row_edit.new_row.is_some();
    let has_changes = session.row_edit.has_changes();
    let mut add_clicked = false;
    let mut commit_clicked = false;
    let mut discard_clicked = false;

    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(!has_new, egui::Button::new("+ Add Row"))
            .on_hover_text("Prepare a new row at the top of the grid")
            .clicked()
        {
            add_clicked = true;
        }
        if ui
            .add_enabled(
                has_changes,
                egui::Button::new(egui::RichText::new("✔ Commit Changes").strong()),
            )
            .on_hover_text("Save all edited rows and the new row (Ctrl+Enter)")
            .clicked()
        {
            commit_clicked = true;
        }
        if ui
            .add_enabled(has_changes, egui::Button::new("↩ Discard"))
            .on_hover_text("Revert all unsaved changes")
            .clicked()
        {
            discard_clicked = true;
        }
        if dirty_cells > 0 {
            ui.label(
                egui::RichText::new(format!("{dirty_cells} unsaved cell(s)")).color(AMBER),
            );
        }
        if has_new {
            ui.label(egui::RichText::new("New row pending").color(ACCENT));
        }
        ui.label(
            egui::RichText::new("Double-click a cell to edit")
                .small()
                .weak(),
        );
    });

    let commit_shortcut = has_changes
        && ui.input_mut(|input| input.consume_key(egui::Modifiers::CTRL, egui::Key::Enter));
    if add_clicked {
        let column_count = session.table_view.columns.len();
        session.row_edit.new_row = Some(vec![CellDraft::unset(); column_count]);
        session.row_edit.editing = None;
        session.row_edit.edit_focus_pending = false;
        session.row_edit.message = None;
    }
    if discard_clicked {
        session.row_edit.discard();
    }
    if commit_clicked || commit_shortcut {
        session.commit_row_edits();
    }
}

fn render_edit_grid(session: &mut Session, ui: &mut egui::Ui) -> bool {
    let table_name = session.selected_table.clone().unwrap_or_default();
    let columns = session.table_view.columns.clone();
    let metas: Vec<Option<ColumnInfo>> = columns
        .iter()
        .map(|name| column_meta(&session.schema_columns, name).cloned())
        .collect();
    let primary_key = session.row_edit.primary_key.clone();
    let widths = cells::column_widths(&columns, &session.table_view.rows, &session.row_edit);
    let page = session.table_view.page;
    let page_size = session.table_view.page_size;
    let edit = &mut session.row_edit;
    let current_editing = edit.editing;
    let mut next_editing = current_editing;
    let mut next_focus = edit.edit_focus_pending;
    let mut any_changed = false;

    if edit.drafts.is_empty() && edit.new_row.is_none() {
        ui.label(egui::RichText::new("No rows on this page.").weak());
    }

    egui::ScrollArea::both()
        .id_salt("table_edit_grid_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("table_edit_grid")
                .striped(true)
                .spacing([10.0, 4.0])
                .show(ui, |ui| {
                    ui.label(egui::RichText::new("Row").small().weak());
                    for (idx, name) in columns.iter().enumerate() {
                        let mut header = name.clone();
                        if primary_key.contains(&idx) {
                            header.push_str(" (PK)");
                        }
                        ui.label(egui::RichText::new(header).strong());
                    }
                    ui.end_row();

                    if let Some(new_row) = edit.new_row.as_mut() {
                        ui.label(egui::RichText::new("+ New").strong().color(ACCENT));
                        for (col_idx, draft) in new_row.iter_mut().enumerate() {
                            let meta = metas[col_idx].as_ref();
                            if meta.is_some_and(is_editable_column) {
                                let cell_ref = CellRef::New { col: col_idx };
                                let id =
                                    egui::Id::new(("new_data_cell", table_name.as_str(), col_idx));
                                if current_editing == Some(cell_ref) {
                                    let outcome = cells::render_edit(
                                        ui, draft, meta, widths[col_idx], true, id, next_focus,
                                    );
                                    if next_focus {
                                        next_focus = false;
                                    }
                                    any_changed |= outcome.changed;
                                    if outcome.finished && next_editing == Some(cell_ref) {
                                        next_editing = None;
                                    }
                                } else if cells::render_view(
                                    ui, draft, meta, widths[col_idx], true,
                                ) {
                                    next_editing = Some(cell_ref);
                                    next_focus = true;
                                }
                            } else {
                                ui.label(egui::RichText::new("DEFAULT").small().weak());
                            }
                        }
                        ui.end_row();
                    }

                    for (row_idx, row_drafts) in edit.drafts.iter_mut().enumerate() {
                        let dirty_row = row_drafts.iter().any(|d| d.is_dirty());
                        let number = page * page_size + row_idx + 1;
                        let marker = egui::RichText::new(number.to_string());
                        if dirty_row {
                            ui.label(marker.color(AMBER).strong());
                        } else {
                            ui.label(marker.weak());
                        }
                        for (col_idx, draft) in row_drafts.iter_mut().enumerate() {
                            let meta = metas[col_idx].as_ref();
                            if meta.is_some_and(is_editable_column) {
                                let cell_ref = CellRef::Existing {
                                    row: row_idx,
                                    col: col_idx,
                                };
                                let id = egui::Id::new((
                                    "data_cell",
                                    table_name.as_str(),
                                    page,
                                    row_idx,
                                    col_idx,
                                ));
                                if current_editing == Some(cell_ref) {
                                    let outcome = cells::render_edit(
                                        ui, draft, meta, widths[col_idx], false, id, next_focus,
                                    );
                                    if next_focus {
                                        next_focus = false;
                                    }
                                    any_changed |= outcome.changed;
                                    if outcome.finished && next_editing == Some(cell_ref) {
                                        next_editing = None;
                                    }
                                } else if cells::render_view(
                                    ui, draft, meta, widths[col_idx], false,
                                ) {
                                    next_editing = Some(cell_ref);
                                    next_focus = true;
                                }
                            } else {
                                cells::render_read_only(ui, draft);
                            }
                        }
                        ui.end_row();
                    }
                });
        });

    edit.editing = next_editing;
    edit.edit_focus_pending = next_focus;
    any_changed
}
