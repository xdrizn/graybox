//! The emoji picker shared by the Pages list and the Documents tree: a double-click on a row's icon
//! opens it, the picked emoji replaces the icon. A search field on top finds emoji by English or
//! Portuguese words; under it the groups of [`super::emoji_catalog`]. Emoji are drawn in colour with
//! the system's emoji font ([`super::color_emoji`]); where there is none, with the app's own fonts,
//! and only the ones those can draw are offered: never a box.

use egui::{Align2, CornerRadius, Id, Rect, Response, Sense, Ui, vec2};

use super::{color_emoji, emoji_catalog};
use crate::a11y;
use crate::i18n::tr;
use crate::theme::{Tokens, regular, semibold};

/// Emoji per line of the grid.
const COLS: usize = 9;
/// One cell of the grid.
const CELL: f32 = 30.0;
/// The size emoji are drawn at in the lists.
pub(crate) const SIZE: f32 = 15.0;
/// The size emoji are drawn at in the grid.
const GRID_SIZE: f32 = 21.0;

/// Whether `glyph` shows, in colour or with the app's fonts (else it would be a box).
pub(crate) fn can_draw(ctx: &egui::Context, glyph: &str) -> bool {
    color_emoji::can_show(ctx, glyph, SIZE)
}

/// One line of cells; returns the pick.
fn cells(ui: &mut Ui, line: &[&str], current: &str) -> Option<String> {
    let t = Tokens::get(ui.ctx());
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        for e in line {
            let (r, resp) = ui.allocate_exact_size(vec2(CELL, CELL), Sense::click());
            a11y::button(&resp, e);
            if !ui.is_rect_visible(r) {
                continue;
            }
            if resp.hovered() {
                ui.painter().rect_filled(r.shrink(1.0), CornerRadius::same(5), t.menu_hover);
            } else if *e == current {
                ui.painter().rect_filled(r.shrink(1.0), CornerRadius::same(5), t.selected_row);
            }
            let ink = if resp.hovered() { t.menu_text } else { t.text };
            color_emoji::paint(ui.painter(), r.center(), e, GRID_SIZE, ink);
            if resp.clicked() {
                picked = Some((*e).to_string());
            }
        }
    });
    picked
}

/// A heading over a group of the grid.
fn heading(ui: &mut Ui, text: &str) {
    let t = Tokens::get(ui.ctx());
    ui.add_space(4.0);
    let (r, _) = ui.allocate_exact_size(vec2(CELL * COLS as f32, 18.0), Sense::hover());
    ui.painter().text(r.left_center() + vec2(4.0, 0.0), Align2::LEFT_CENTER, text, semibold(11.0), t.text_secondary);
}

/// The grid of emoji: the matches of `query`, or every group when it is empty; then a "Remove the
/// icon" row when there is an icon. Returns the pick (empty text: remove).
pub(crate) fn grid(ui: &mut Ui, current: &str, query: &str) -> Option<String> {
    let ctx = ui.ctx().clone();
    let shows = |e: &&str| can_draw(&ctx, e);
    let mut picked = None;
    if query.trim().is_empty() {
        for (group, entries) in emoji_catalog::GROUPS {
            let shown: Vec<&str> = entries.iter().map(|(e, _, _)| *e).filter(shows).collect();
            if shown.is_empty() {
                continue;
            }
            heading(ui, tr(group));
            for line in shown.chunks(COLS) {
                picked = cells(ui, line, current).or(picked);
            }
        }
    } else {
        let found: Vec<&str> = emoji_catalog::search(query).into_iter().filter(shows).collect();
        if found.is_empty() {
            let t = Tokens::get(ui.ctx());
            let (r, _) = ui.allocate_exact_size(vec2(CELL * COLS as f32, 40.0), Sense::hover());
            ui.painter().text(r.center(), Align2::CENTER_CENTER, tr("No emoji found"), regular(12.0), t.text_secondary);
        }
        ui.add_space(4.0);
        for line in found.chunks(COLS) {
            picked = cells(ui, line, current).or(picked);
        }
    }
    if !current.is_empty() {
        ui.add_space(4.0);
        if crate::right::menu_item(ui, tr("Remove the icon"), "") {
            picked = Some(String::new());
        }
    }
    picked
}

/// The room of a row's icon that reacts to the pointer.
pub(crate) fn hot_rect(centre: egui::Pos2) -> Rect {
    Rect::from_center_size(centre, vec2(22.0, 22.0))
}

/// The icon of a row as a place to open the picker: lit while the pointer is on it (unless a drag is
/// going on), with a tip. Returns its hover response (the row keeps the clicks and drags).
pub(crate) fn hot_icon(ui: &Ui, id: Id, centre: egui::Pos2, quiet: bool) -> Response {
    let r = hot_rect(centre);
    let resp = ui.interact(r, id, Sense::hover());
    if !quiet && resp.hovered() {
        let t = Tokens::get(ui.ctx());
        // A step above the row's own hover, so the icon reads as a button of its own.
        ui.painter().rect_filled(r, CornerRadius::same(5), t.pressed);
    }
    if quiet { resp } else { resp.on_hover_text(tr("Double-click to change the icon")) }
}

/// Whether this frame's double-click on a row landed on its icon.
pub(crate) fn double_clicked_icon(ui: &Ui, row: &Response, centre: egui::Pos2) -> bool {
    row.double_clicked() && ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| hot_rect(centre).contains(p))
}

/// Open the picker `id` on the next frame (from a row's menu, "Change the icon…").
pub(crate) fn request(ctx: &egui::Context, id: Id) {
    ctx.data_mut(|d| d.insert_temp(id.with("request"), true));
}

/// The picker as a popup under the icon `anchor`; `open` (or a [`request`]) opens it this frame.
/// Returns the pick.
pub(crate) fn popup(ui: &Ui, anchor: &Response, id: Id, open: bool, current: &str) -> Option<String> {
    let asked = ui.ctx().data_mut(|d| d.remove_temp::<bool>(id.with("request"))).unwrap_or(false);
    let open = open || asked;
    let query_id = id.with("query");
    if open {
        // A fresh search each time it opens, the field ready to type in.
        ui.ctx().data_mut(|d| d.insert_temp(query_id, String::new()));
        ui.ctx().data_mut(|d| d.insert_temp(id.with("focus"), true));
    }
    let mut picked = None;
    egui::Popup::menu(anchor)
        .id(id)
        .width(CELL * COLS as f32)
        .style(crate::right::menu_style)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .open_memory(open.then_some(egui::SetOpenCommand::Bool(true)))
        .show(|ui| {
            let mut query: String = ui.ctx().data_mut(|d| d.get_temp(query_id)).unwrap_or_default();
            let field = ui.add(egui::TextEdit::singleline(&mut query).id(query_id).hint_text(tr("Search emoji")).desired_width(CELL * COLS as f32));
            if ui.ctx().data_mut(|d| d.remove_temp::<bool>(id.with("focus"))).unwrap_or(false) {
                field.request_focus();
            }
            ui.ctx().data_mut(|d| d.insert_temp(query_id, query.clone()));
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                picked = grid(ui, current, &query);
            });
            // Enter picks the first match.
            if picked.is_none() && !query.trim().is_empty() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                picked = emoji_catalog::search(&query).into_iter().find(|e| can_draw(ui.ctx(), e)).map(str::to_string);
            }
            if picked.is_some() {
                ui.close();
            }
        });
    picked
}
