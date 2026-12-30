//! Wrapping workspace tab strip (flows onto multiple rows when needed).

use crate::session::Session;
use eframe::egui;

pub fn render(session: &mut Session, ui: &mut egui::Ui) {
    let mut activate: Option<usize> = None;
    let mut close: Option<usize> = None;
    let mut new_query = false;

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
        for tab in &session.tabs {
            let active = session.active_tab == Some(tab.id());
            let title = if tab.has_unsaved_changes() {
                format!("{} *", tab.title())
            } else {
                tab.title().to_string()
            };
            let tooltip = tab.tooltip();
            let (switch_click, close_click) = tab_chip(ui, &title, &tooltip, active);
            if switch_click {
                activate = Some(tab.id());
            }
            if close_click {
                close = Some(tab.id());
            }
        }
        if ui
            .button("+ Query")
            .on_hover_text("Open a new SQL query tab")
            .clicked()
        {
            new_query = true;
        }
    });

    if let Some(id) = activate {
        session.activate_tab(id);
    }
    if let Some(id) = close {
        session.close_tab(id);
    }
    if new_query {
        session.open_query_tab();
    }
}

/// A single tab chip: title on the left, close button on the right.
/// Returns `(switch_clicked, close_clicked)`.
fn tab_chip(
    ui: &mut egui::Ui,
    title: &str,
    tooltip: &str,
    active: bool,
) -> (bool, bool) {
    let font_id = ui
        .style()
        .text_styles
        .get(&egui::TextStyle::Button)
        .cloned()
        .unwrap_or_else(|| egui::FontId::proportional(13.0));
    let visuals = ui.visuals().clone();
    let text_color = if active {
        visuals.selection.stroke.color
    } else {
        visuals.text_color()
    };
    let galley = ui
        .painter()
        .layout_no_wrap(title.to_string(), font_id.clone(), text_color);
    let pad_x = 8.0;
    let gap = 4.0;
    let close_width = 20.0;
    let width = (pad_x + galley.size().x + gap + close_width + pad_x).max(48.0);
    let height = 24.0;
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    let close_rect = egui::Rect::from_center_size(
        egui::pos2(rect.right() - pad_x - close_width * 0.5, rect.center().y),
        egui::vec2(close_width, close_width),
    );
    let close_hovered = response.hovered() && ui.rect_contains_pointer(close_rect);
    let fill = if active {
        visuals.selection.bg_fill
    } else if response.hovered() && !close_hovered {
        visuals.widgets.hovered.weak_bg_fill
    } else {
        visuals.widgets.inactive.weak_bg_fill.gamma_multiply(0.6)
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 5.0, fill);
    let text_pos = egui::pos2(rect.left() + pad_x, rect.center().y - galley.size().y * 0.5);
    painter.galley(text_pos, galley, text_color);
    if close_hovered {
        painter.rect_filled(close_rect, 4.0, visuals.widgets.hovered.bg_fill);
    }
    let close_color = if close_hovered {
        visuals.strong_text_color()
    } else if active {
        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 190)
    } else {
        visuals.weak_text_color()
    };
    painter.text(
        close_rect.center(),
        egui::Align2::CENTER_CENTER,
        "×",
        font_id,
        close_color,
    );

    let mut switch_click = false;
    // Middle mouse button closes the tab, like in a browser.
    let mut close_click = response.middle_clicked();
    if response.clicked() {
        let pos = response
            .interact_pointer_pos()
            .or_else(|| ui.input(|i| i.pointer.latest_pos()));
        if pos.is_some_and(|p| close_rect.contains(p)) {
            close_click = true;
        } else {
            switch_click = true;
        }
    }
    let tooltip_text = if close_hovered {
        "Close tab".to_string()
    } else {
        format!("{tooltip}\nClick to switch · × or middle-click to close")
    };
    let _ = response.on_hover_text(tooltip_text);
    (switch_click, close_click)
}
