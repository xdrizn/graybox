//! A paint layer among the document's layers (G18.6): its alpha lock and its clipping mask, each
//! a button in Paint mode's pill and a mark in the Layers panel; and Paint mode entered with a
//! layer of another kind selected, which makes a painting inside that layer.

use std::sync::Arc;

use egui::{Color32, CornerRadius, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};
use figcraft_doc::paint_tiles::{Clip, clip};
use figcraft_doc::{Document, Node, NodeId};
use serde_json::json;

use super::Mode;
use crate::FigApp;
use crate::theme::Tokens;
use crate::toolbar::{GAP, TOOL_CELL};

/// What the two buttons are called.
pub(crate) const LOCK: &str = "Alpha lock";
pub(crate) const CLIP: &str = "Clip to the layer below";

/// Whether `n` is a paint layer itself (an instance shows its main's painting and is an instance).
pub(crate) fn is_painting(n: &Node) -> bool {
    super::paints(n)
}

/// The layer paint layer `id` is clipped to, when it is.
pub(crate) fn clipped_to(doc: &Document, id: NodeId) -> Option<NodeId> {
    match clip(doc, doc.node(id)?) {
        Clip::By(base) => Some(base),
        Clip::Whole | Clip::Hidden => None,
    }
}

/// A point of a mark drawn on a 16 × 16 grid in the middle of `r`.
fn grid(r: Rect) -> impl Fn(f32, f32) -> egui::Pos2 {
    let u = r.width().min(r.height()) / 16.0;
    move |x, y| pos2(r.center().x + (x - 8.0) * u, r.center().y + (y - 8.0) * u)
}

/// The alpha lock's mark: a sheet half painted and half clear (a checker), with a padlock on its
/// corner.
pub(super) fn lock_mark(painter: &egui::Painter, r: Rect, color: Color32) {
    let at = grid(r);
    let sheet = Rect::from_two_pos(at(1.5, 2.0), at(10.5, 11.0));
    painter.rect_stroke(sheet, CornerRadius::same(1), Stroke::new(1.0, color.gamma_multiply(0.75)), egui::StrokeKind::Inside);
    for (x, y) in [(1.5, 2.0), (6.0, 6.5)] {
        painter.rect_filled(Rect::from_two_pos(at(x, y), at(x + 4.5, y + 4.5)), CornerRadius::ZERO, color.gamma_multiply(0.45));
    }
    let body = Rect::from_two_pos(at(8.5, 9.5), at(15.0, 14.5));
    painter.rect_filled(body, CornerRadius::same(1), color);
    let shackle = [(10.0, 9.5), (10.0, 7.9), (10.6, 6.9), (11.75, 6.5), (12.9, 6.9), (13.5, 7.9), (13.5, 9.5)];
    painter.add(Shape::line(shackle.iter().map(|(x, y)| at(*x, *y)).collect(), Stroke::new(1.2, color)));
}

/// The clipping mask's mark: an arrow turning down onto the layer below (a bar).
pub(super) fn clip_mark(painter: &egui::Painter, r: Rect, color: Color32) {
    let at = grid(r);
    let pen = Stroke::new(1.4, color);
    painter.add(Shape::line(vec![at(2.5, 3.0), at(9.0, 3.0), at(9.0, 10.0)], pen));
    painter.add(Shape::line(vec![at(6.2, 7.6), at(9.0, 10.6), at(11.8, 7.6)], pen));
    painter.line_segment([at(2.5, 13.5), at(13.5, 13.5)], Stroke::new(1.8, color));
}

/// Where the two buttons are in the pill: after the pen's button at `pen`.
pub(super) fn cells(pen: Rect) -> [Rect; 2] {
    [1.0, 2.0].map(|i| pen.translate(vec2(i * (TOOL_CELL + GAP), 0.0)))
}

/// One of the two buttons at `r`; true when it was clicked.
fn toggle(ui: &mut Ui, t: &Tokens, r: Rect, name: &str, tip: &str, on: bool, mark: fn(&egui::Painter, Rect, Color32)) -> bool {
    let resp = ui.interact(r, ui.scope_id().with(("paint_layer", name)), Sense::click()).on_hover_text(format!("{name}\n{tip}"));
    crate::a11y::toggle(&resp, name, on);
    let bg = if on {
        t.accent
    } else if resp.hovered() {
        t.hover
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(r, CornerRadius::same(5), bg);
    mark(ui.painter(), Rect::from_center_size(r.center(), vec2(18.0, 18.0)), if on { t.accent_on } else { t.icon });
    resp.clicked()
}

/// The open layer's alpha lock and clipping mask, in the pill after the pen's button at `pen`.
pub(super) fn buttons(app: &mut FigApp, ui: &mut Ui, pen: Rect, id: NodeId, t: &Tokens) {
    pair(app, ui, cells(pen), id, t);
}

/// The selected painting's alpha lock and clipping mask in the Design panel's Painting section,
/// beside Scale: the same two buttons, there without opening the painting.
pub(super) fn in_panel(app: &mut FigApp, ui: &mut Ui, id: NodeId, t: &Tokens) {
    ui.add_space(8.0);
    let cell = vec2(26.0, 26.0);
    let lock = ui.allocate_exact_size(cell, Sense::hover()).0;
    ui.add_space(2.0);
    let clip = ui.allocate_exact_size(cell, Sense::hover()).0;
    pair(app, ui, [lock, clip], id, t);
}

/// Layer `id`'s alpha lock and clipping mask as two buttons, at `lock` and `clip`.
fn pair(app: &mut FigApp, ui: &mut Ui, [lock, clip]: [Rect; 2], id: NodeId, t: &Tokens) {
    let (locked, flagged, base) = app.session.doc().ok().map_or((false, false, None), |doc| {
        let flagged = doc.node(id).is_some_and(|n| figcraft_paint::layer::is_clipped(&n.plugin_data));
        (figcraft_engine::cmd::paint_layer::locked(doc, id), flagged, clipped_to(doc, id).and_then(|b| doc.node(b)).map(|b| b.name.clone()))
    });
    let tip = "Paint only where this layer is painted already: what is clear stays clear";
    if toggle(ui, t, lock, LOCK, tip, locked, lock_mark) {
        app.run("paint.lock", json!({"id": id.0}));
    }
    let tip = match (&base, flagged) {
        (Some(name), _) => format!("This painting shows only where \"{name}\" does"),
        (None, true) => "No layer is below it to show through: it shows whole".to_string(),
        (None, false) => "This painting shows only where the layer under it does".to_string(),
    };
    if toggle(ui, t, clip, CLIP, &tip, flagged, clip_mark) {
        app.run("paint.clip", json!({"id": id.0}));
    }
}

/// The Layers panel: a small arrow before the icon of a layer clipped to the one below it.
pub(crate) fn row_mark(painter: &egui::Painter, doc: &Document, n: &Node, icon: Rect, color: Color32) {
    if n.plugin_data.is_empty() || clipped_to(doc, n.id).is_none() {
        return;
    }
    let r = Rect::from_center_size(pos2(icon.center().x - 15.0, icon.center().y), vec2(12.0, 12.0));
    let at = grid(r);
    let pen = Stroke::new(1.2, color);
    painter.add(Shape::line(vec![at(3.0, 2.5), at(8.5, 2.5), at(8.5, 11.5)], pen));
    painter.add(Shape::line(vec![at(5.0, 8.0), at(8.5, 12.0), at(12.0, 8.0)], pen));
}

/// The painting inside the one selected layer (made now when there is none yet), for Paint mode
/// entered with a layer that is not a painting selected. None when nothing is there to paint
/// inside: no layer or several selected, or a layer that takes none (the reason shows as a toast).
pub(super) fn inside_selected(app: &mut FigApp) -> Option<(NodeId, bool)> {
    let selected = app.session.selection();
    let [id] = selected.as_slice() else { return None };
    // (a line has no inside to paint)
    let thin = app.session.doc().ok().and_then(|d| d.node(*id)).is_none_or(|n| n.width.min(n.height) < 2.0);
    if thin || app.session.active_read_only().is_some() {
        return None;
    }
    // The resolution chosen for new paintings, as far as one this large can have it; with none
    // chosen the engine gives enough for the zoom the page is shown at (G18.11).
    let area = app.session.doc().ok().and_then(|d| d.node(*id)).map(|n| figcraft_geom::transform_rect_bbox(n.transform, n.local_rect()));
    let density = area.filter(|_| app.paint.resolution.fresh.is_some()).map(|a| super::resolution::fresh_for(app, a.width(), a.height()));
    let made = app.run("paint.inside", json!({"density": density}))?;
    let id = figcraft_engine::params::id_of(made.get("id")?)?;
    Some((id, made.get("made").and_then(serde_json::Value::as_bool).unwrap_or(false)))
}

/// Notes that the painting open now was made by entering Paint mode: left without a stroke, it is
/// taken away again.
pub(super) fn born(app: &mut FigApp, id: NodeId) {
    let at = app.session.ds().map(|ds| Arc::as_ptr(&ds.doc) as usize).ok();
    app.paint.born = at.filter(|_| app.paint.mode == Mode::Edit(id)).map(|at| (id, at));
}

/// Takes away the painting Paint mode made as it was entered, when nothing was done since (the
/// document is the one it was made in): the step that made it is undone.
pub(super) fn drop_untouched(app: &mut FigApp) {
    let Some((id, at)) = app.paint.born.take() else { return };
    let same = app.session.ds().is_ok_and(|ds| Arc::as_ptr(&ds.doc) as usize == at);
    if same && super::is_paint_layer(app, id) {
        app.run("edit.undo", json!({}));
    }
}
