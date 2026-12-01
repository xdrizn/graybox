//! Graybox: what the Design panel adds under Corner radius.
//!
//! The Corner style picker: a dropdown whose rows each show a small drawing of the corner (drawn
//! here from lines, original art) and its name; picking one sets `cornerStyle` on the selected
//! rectangles and frames. It is always there, also at radius 0: the style chosen is kept and
//! draws once a radius is set, and a line under the picker says so.
//!
//! The frame shape buttons (G19): Edit shape opens the point editor on a frame's outline (as
//! Enter does, see [`enter`]), Reset shape makes the frame the rectangle of its box again.

use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};
use figcraft_doc::{CornerStyle, Document, NodeId, frame_shape};
use serde_json::json;

use crate::FigApp;
use crate::right::{common, menu_popup};
use crate::theme::{Tokens, regular};
use crate::widgets::{self, DropLead};

/// Under the picker when a style other than Round is chosen and no selected corner has a radius.
pub(crate) const FLAT_HINT: &str = "Shows once Corner radius is above 0";
/// In the picker's place for a frame with a shape of its own.
pub(crate) const OWN_HINT: &str = "This frame has a shape of its own: each point has its corner, in Edit shape";
const EDIT_TIP: &str = "Edit this frame's outline point by point, as a shape's: what the frame holds is cut by it (Enter)";

/// The Corner style rows for `sel` (every layer has a radius per corner), `col` a panel column
/// wide, and the frame shape buttons.
pub(crate) fn section(app: &mut FigApp, ui: &mut Ui, doc: &Document, sel: &[NodeId], col: f32) {
    let t = Tokens::get(ui.ctx());
    let nodes = || sel.iter().filter_map(|id| doc.node(*id));
    // The one frame selected, when its shape can be edited.
    let edit = match sel {
        [id] => Some(*id).filter(|id| figcraft_engine::cmd::frame_shape::takes_shape(doc, *id)),
        _ => None,
    };
    let shaped: Vec<NodeId> = sel.iter().copied().filter(|id| doc.node(*id).is_some_and(frame_shape::has)).collect();
    // A frame with a shape of its own has its corners in the outline: no style to pick.
    if !shaped.is_empty() {
        widgets::sublabels(ui, "Frame shape", None);
        widgets::note(ui, OWN_HINT, t.text_secondary);
        crate::right::row(ui, 32.0, |ui| {
            if let Some(id) = edit {
                edit_button(app, ui, id);
            }
            if widgets::button(ui, "Reset shape", false, true).on_hover_text("Make the frame the rectangle of its box again").clicked() {
                app.run("frame.shape.reset", json!({"ids": shaped}));
            }
        });
        return;
    }
    picker(app, ui, doc, sel, col, edit);
    // A style that draws nothing yet says why (Round at radius 0 is the plain corner: nothing to say).
    let flat = nodes().all(|n| n.corners.radii.iter().all(|r| *r <= 0.0));
    if flat && nodes().any(|n| !n.corners.style.is_round()) {
        widgets::note(ui, FLAT_HINT, t.text_secondary);
    }
}

/// Edit shape, for frame `id`.
fn edit_button(app: &mut FigApp, ui: &mut Ui, id: NodeId) {
    if widgets::button(ui, "Edit shape", false, true).on_hover_text(EDIT_TIP).clicked() {
        app.run("frame.shape.edit", json!({"id": id}));
    }
}

/// Enter on the one selected layer `id`: a frame's shape is edited point by point, as a shape's
/// is. False for a layer that takes no shape (Enter goes on to what it did).
pub(crate) fn enter(app: &mut FigApp, id: NodeId) -> bool {
    if !app.session.doc().is_ok_and(|doc| figcraft_engine::cmd::frame_shape::takes_shape(doc, id)) {
        return false;
    }
    app.run("frame.shape.edit", json!({"id": id}));
    true
}

/// The right-click menu's item that turns the selected shapes into frames (G19.2): its label and
/// its command.
pub(crate) const TURN: (&str, &str) = ("Turn into frame", "frame.shape.from");

/// Whether the right-click menu offers [`TURN`]: every selected layer is a shape that can be a
/// frame (a rectangle, an ellipse, a polygon, a star, a closed vector, a boolean group).
pub(crate) fn turns(app: &FigApp) -> bool {
    app.session.doc().is_ok_and(|doc| figcraft_engine::cmd::frame_shape::turns(doc, &app.session.selection()))
}

/// The picker, a panel wide; for the one frame `edit` it is a column wide with Edit shape beside it.
fn picker(app: &mut FigApp, ui: &mut Ui, doc: &Document, sel: &[NodeId], col: f32, edit: Option<NodeId>) {
    let ids = sel.to_vec();
    let style = common(doc, sel, |n| n.corners.style);
    widgets::sublabels(ui, "Corner style", edit.map(|_| "Frame shape"));
    let width = if edit.is_some() { col } else { col * 2.0 + 8.0 };
    crate::right::row(ui, 32.0, |ui| {
        let label = style.map_or("Mixed", CornerStyle::label);
        // A transparent dot keeps the room for the drawing painted over it.
        let resp = widgets::dropdown_lead(ui, label, width, Some(DropLead::Dot(Color32::TRANSPARENT))).on_hover_text(
            "How the corner radius is drawn: round, cut straight, scooped or notched. At radius 0 the style is kept and shows once a radius is set",
        );
        if let Some(s) = style {
            let t = Tokens::get(ui.ctx());
            let at = Rect::from_center_size(pos2(resp.rect.min.x + 13.0, resp.rect.center().y), vec2(14.0, 14.0));
            paint_icon(ui.painter(), at, s, t.icon_secondary);
        }
        menu_popup(&resp).width((col * 2.0 + 8.0).max(140.0)).show(|ui| {
            for s in CornerStyle::ALL {
                if style_row(ui, s, style == Some(s)).clicked() {
                    app.set_props(&ids, json!({"cornerStyle": s.id()}));
                    ui.close();
                }
            }
        });
        if let Some(id) = edit {
            edit_button(app, ui, id);
        }
    });
}

/// Whether corner smoothing does anything for `sel`: it shapes round corners only (polygons and
/// stars have no style).
pub(crate) fn smoothing_applies(doc: &Document, sel: &[NodeId]) -> bool {
    sel.iter().filter_map(|id| doc.node(*id)).any(|n| n.corners.style.is_round() || !n.kind.has_independent_corners())
}

/// A menu row: a check mark when `on`, the corner's drawing and its name.
fn style_row(ui: &mut Ui, style: CornerStyle, on: bool) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let label = style.label();
    let text = ui.painter().layout_no_wrap(label.to_owned(), regular(11.5), Color32::PLACEHOLDER);
    let w = ui.available_width().max(8.0 + 14.0 + 20.0 + text.size().x + 8.0);
    let (r, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
    crate::a11y::menu_item(&resp, label, "", Some(on));
    crate::a11y::own_focus(&resp);
    let hovered = resp.hovered() || resp.has_focus();
    if hovered {
        ui.painter().rect_filled(r, CornerRadius::same(5), t.menu_hover);
    }
    let col = if hovered { t.menu_text } else { t.text };
    if on {
        let check = ui.painter().layout_no_wrap("✓".to_owned(), regular(11.5), col);
        ui.painter().galley(pos2(r.min.x + 8.0, r.center().y - check.size().y / 2.0), check, col);
    }
    paint_icon(ui.painter(), Rect::from_center_size(pos2(r.min.x + 29.0, r.center().y), vec2(14.0, 14.0)), style, col);
    ui.painter().galley(pos2(r.min.x + 42.0, r.center().y - text.size().y / 2.0), text, col);
    resp
}

/// The top-left corner of a shape in `style`, drawn as one line in `rect`: up the left side,
/// round the corner, along the top.
pub(crate) fn paint_icon(painter: &Painter, rect: Rect, style: CornerStyle, color: Color32) {
    let side = rect.width().min(rect.height());
    let o = rect.min + vec2(1.0, 1.0);
    let len = side - 2.0;
    let r = len * 0.7;
    let at = |x: f32, y: f32| -> Pos2 { o + vec2(x, y) };
    let mut pts = vec![at(0.0, len), at(0.0, r)];
    let quarter = std::f32::consts::FRAC_PI_2;
    match style {
        CornerStyle::Round => {
            pts.extend((1..8).map(|i| {
                let a = std::f32::consts::PI + quarter * i as f32 / 8.0;
                at(r + r * a.cos(), r + r * a.sin())
            }));
            pts.push(at(r, 0.0));
        }
        CornerStyle::Chamfer => pts.push(at(r, 0.0)),
        CornerStyle::Scoop => {
            pts.extend((1..8).map(|i| {
                let a = quarter - quarter * i as f32 / 8.0;
                at(r * a.cos(), r * a.sin())
            }));
            pts.push(at(r, 0.0));
        }
        CornerStyle::Notch => pts.extend([at(r, r), at(r, 0.0)]),
        CornerStyle::VNotch => {
            pts.pop();
            pts.extend([at(0.0, r / 2.0), at(r, r), at(r / 2.0, 0.0)]);
        }
    }
    pts.push(at(len, 0.0));
    painter.add(Shape::line(pts, Stroke::new(1.3, color)));
}

#[cfg(test)]
#[path = "corner_style_ui_tests.rs"]
mod tests;
