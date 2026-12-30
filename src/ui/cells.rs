//! Cell widgets for the editable Data grid: view mode and double-click edit mode.

use crate::db::ColumnInfo;
use crate::row_edit::{cell_hint, CellDraft, CellState, RowEditState};
use eframe::egui;

const ACCENT_BG_DARK: egui::Color32 = egui::Color32::from_rgb(24, 48, 88);
const ACCENT_BG_LIGHT: egui::Color32 = egui::Color32::from_rgb(218, 234, 255);
const DIRTY_BG_DARK: egui::Color32 = egui::Color32::from_rgb(74, 58, 22);
const DIRTY_BG_LIGHT: egui::Color32 = egui::Color32::from_rgb(255, 246, 205);

pub struct EditOutcome {
    pub changed: bool,
    pub finished: bool,
}

fn cell_background(ui: &egui::Ui, dirty: bool, pending_new: bool) -> Option<egui::Color32> {
    let dark = ui.visuals().dark_mode;
    if dirty {
        Some(if dark { DIRTY_BG_DARK } else { DIRTY_BG_LIGHT })
    } else if pending_new {
        Some(if dark { ACCENT_BG_DARK } else { ACCENT_BG_LIGHT })
    } else {
        None
    }
}

/// View-mode cell. Returns true when the user double-clicked to edit it.
pub fn render_view(
    ui: &mut egui::Ui,
    draft: &CellDraft,
    meta: Option<&ColumnInfo>,
    width: f32,
    is_new: bool,
) -> bool {
    let (text, is_hint) = view_text(draft, meta, is_new);
    let dirty = draft.is_dirty();
    let pending_new = is_new && draft.state != CellState::Unset;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 22.0), egui::Sense::click());
    let background = if response.hovered() {
        Some(ui.visuals().widgets.hovered.bg_fill)
    } else {
        None
    }
    .or_else(|| cell_background(ui, dirty, pending_new));
    if let Some(fill) = background {
        ui.painter().rect_filled(rect, 3.0, fill);
    }
    let color = if is_hint {
        ui.visuals().weak_text_color()
    } else {
        ui.visuals().text_color()
    };
    let font_id = ui
        .style()
        .text_styles
        .get(&egui::TextStyle::Monospace)
        .cloned()
        .unwrap_or_else(|| egui::FontId::monospace(12.0));
    let painter = ui.painter_at(rect);
    painter.text(
        rect.left_center() + egui::vec2(5.0, 0.0),
        egui::Align2::LEFT_CENTER,
        &text,
        font_id,
        color,
    );
    let response = response.on_hover_text("Double-click to edit");
    response.double_clicked()
}

fn view_text(
    draft: &CellDraft,
    meta: Option<&ColumnInfo>,
    is_new: bool,
) -> (String, bool) {
    match &draft.state {
        CellState::Text(text) if !text.is_empty() => (text.clone(), false),
        CellState::Text(_) => ("''".to_string(), true),
        CellState::Null => ("NULL".to_string(), true),
        CellState::Unset => (cell_hint(meta, &draft.state, is_new), true),
    }
}

/// Edit-mode cell (TextEdit). Handles focus, Enter/blur completion and Escape revert.
pub fn render_edit(
    ui: &mut egui::Ui,
    draft: &mut CellDraft,
    meta: Option<&ColumnInfo>,
    width: f32,
    is_new: bool,
    id: egui::Id,
    request_focus: bool,
) -> EditOutcome {
    let mut text = draft.text().to_string();
    let hint = cell_hint(meta, &draft.state, is_new);
    let dirty = draft.is_dirty();
    let pending_new = is_new && draft.state != CellState::Unset;
    let background = cell_background(ui, dirty, pending_new)
        .unwrap_or_else(|| ui.visuals().extreme_bg_color);
    let response = ui
        .allocate_ui_with_layout(
            egui::vec2(width, 22.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut text)
                        .id(id)
                        .font(egui::TextStyle::Monospace)
                        .desired_width(width)
                        .hint_text(hint)
                        .background_color(background),
                )
            },
        )
        .inner;
    let mut changed = false;
    let mut finished = false;
    if response.changed() {
        draft.set_text(text);
        changed = true;
    }
    if request_focus {
        response.request_focus();
    }
    let mut menu_changed = false;
    response.context_menu(|ui| {
        if is_new && ui.button("Use column default / AUTO_INCREMENT").clicked() {
            draft.state = CellState::Unset;
            menu_changed = true;
            ui.close();
        }
        if meta.is_some_and(|column| column.nullable) && ui.button("Set NULL").clicked() {
            draft.set_null();
            menu_changed = true;
            ui.close();
        }
        if ui.button("Set empty string").clicked() {
            draft.set_text(String::new());
            menu_changed = true;
            ui.close();
        }
        if !is_new && draft.is_dirty() && ui.button("Revert cell").clicked() {
            draft.reset();
            menu_changed = true;
            ui.close();
        }
    });
    changed |= menu_changed;
    let escape = response.has_focus()
        && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    if escape {
        draft.reset();
        changed = true;
        finished = true;
        response.surrender_focus();
    } else if response.lost_focus() {
        finished = true;
    }
    EditOutcome { changed, finished }
}

pub fn render_read_only(ui: &mut egui::Ui, draft: &CellDraft) {
    if draft.is_null() {
        ui.add(egui::Label::new(egui::RichText::new("NULL").italics().weak()).selectable(true));
    } else {
        ui.add(egui::Label::new(egui::RichText::new(draft.text()).monospace()).selectable(true));
    }
}

pub fn column_widths(
    columns: &[String],
    rows: &[Vec<String>],
    edit: &RowEditState,
) -> Vec<f32> {
    columns
        .iter()
        .enumerate()
        .map(|(idx, name)| {
            let mut max_len = name.chars().count().max(6);
            for row in rows {
                if let Some(cell) = row.get(idx) {
                    max_len = max_len.max(cell.chars().count().min(45));
                }
            }
            for row in &edit.drafts {
                if let Some(cell) = row.get(idx) {
                    max_len = max_len.max(cell.text().chars().count().min(45));
                }
            }
            if let Some(new_row) = &edit.new_row {
                if let Some(cell) = new_row.get(idx) {
                    max_len = max_len.max(cell.text().chars().count().min(45));
                }
            }
            ((max_len as f32 * 8.5) + 20.0).clamp(70.0, 270.0)
        })
        .collect()
}
