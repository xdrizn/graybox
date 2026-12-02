//! Layers while painting (G20.3): at the top of the Design panel in Paint mode, the paintings
//! stacked in the same place as the open one (`paint.stack`), as Photoshop's and Procreate's
//! Layers panel shows them. The owner: "a button to create a layer, show or hide a layer, delete
//! it, change its opacity, and everything else."
//!
//! A row per painting, top first: its eye, a thumbnail, its name (double-click renames it), its
//! alpha lock and clipping marks and its opacity. A click opens it; a drag puts it elsewhere in the
//! stack. Under the rows, for the open one: opacity and blend mode, alpha lock and clip to the
//! layer below, duplicate, merge down and delete. + makes a new painting above it and opens it.
//! Each is a command (`paint.above`, `paint.merge`, `node.set`, `node.reorder`, `edit.duplicate`,
//! `edit.delete`, `paint.lock`, `paint.clip`), one undo step.

use std::hash::{Hash, Hasher};

use egui::{Align2, Color32, CornerRadius, Id, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui, pos2, vec2};
use figcraft_doc::{Document, NodeId};
use figcraft_engine::cmd::paint_layer::stack::stack;
use serde_json::json;

use super::Mode;
use crate::FigApp;
use crate::icons::Icon;
use crate::theme::Tokens;
use crate::widgets::{self, Lead};

/// A row's height and its thumbnail's side.
const ROW_H: f32 = 36.0;
const THUMB: f32 = 28.0;

/// The painting the Layers section is for: the one open in Paint mode.
fn open(app: &FigApp) -> Option<NodeId> {
    match app.paint.mode {
        Mode::Edit(id) => Some(id),
        Mode::Off | Mode::New => None,
    }
}

/// Draws the Layers section in Paint mode. True when it drew.
pub(crate) fn section(app: &mut FigApp, ui: &mut Ui, doc: &Document) -> bool {
    let Some(id) = open(app) else { return false };
    let ids: Vec<NodeId> = stack(doc, id).into_iter().rev().collect();
    if ids.is_empty() {
        return false;
    }
    let t = Tokens::get(ui.ctx());
    if widgets::section_header(ui, "Layers", &[(Icon::Plus, "New layer above (a painting here, over this one)")], false).is_some() {
        new_layer(app, id);
    }
    crate::game::pixel::panel::padded(ui, |ui| rows(app, ui, doc, &ids, id, &t));
    settings(app, ui, doc, id, ids.len(), &t);
    true
}

/// + : a clear painting above `id`, opened at once.
fn new_layer(app: &mut FigApp, id: NodeId) {
    if let Some(new) = app.run("paint.above", json!({"id": id.0})).and_then(|r| r["id"].as_u64()) {
        super::enter(app, NodeId(new));
    }
}

/// The rows, top first.
fn rows(app: &mut FigApp, ui: &mut Ui, doc: &Document, ids: &[NodeId], current: NodeId, t: &Tokens) {
    let renaming_id = Id::unique("graybox_paint_stack_renaming");
    let mut renaming: Option<NodeId> = ui.data(|d| d.get_temp(renaming_id));
    for &i in ids {
        let Some(n) = doc.node(i) else { continue };
        let w = ui.available_width();
        let (r, resp) = ui.allocate_exact_size(vec2(w, ROW_H), Sense::click_and_drag());
        let on = i == current;
        if on {
            ui.painter().rect_filled(r, CornerRadius::same(4), t.accent.gamma_multiply(0.18));
        } else if resp.hovered() {
            ui.painter().rect_filled(r, CornerRadius::same(4), t.hover);
        }
        // the eye
        let eye = Rect::from_center_size(pos2(r.left() + 13.0, r.center().y), vec2(20.0, 20.0));
        crate::a11y::named_button(&resp, &n.name);
        let eye_resp = ui.interact(eye, ui.scope_id().with(("graybox_paint_stack_eye", i.0)), Sense::click()).on_hover_text(if n.visible {
            "Hide"
        } else {
            "Show"
        });
        crate::a11y::named_button(&eye_resp, &format!("{} {}", if n.visible { "Hide" } else { "Show" }, n.name));
        crate::icons::paint(
            ui.painter(),
            eye.shrink(2.0),
            if n.visible { Icon::Eye } else { Icon::EyeOff },
            if n.visible { t.icon } else { t.icon_secondary },
        );
        // the thumbnail, over a checkerboard
        let thumb = Rect::from_center_size(pos2(eye.right() + 6.0 + THUMB / 2.0, r.center().y), vec2(THUMB, THUMB));
        thumbnail(ui, doc, n, thumb, t);
        // the opacity, the marks and the name
        let mut right = r.right() - 6.0;
        let pct = (f64::from(n.opacity) * 100.0).round();
        if pct < 100.0 {
            let g = ui.painter().text(
                pos2(right, r.center().y),
                Align2::RIGHT_CENTER,
                format!("{pct:.0}%"),
                crate::theme::regular(11.0),
                t.text_secondary,
            );
            right = g.left() - 4.0;
        }
        let mark_color = t.icon_secondary;
        if figcraft_engine::cmd::paint_layer::locked(doc, i) {
            let m = Rect::from_center_size(pos2(right - 8.0, r.center().y), vec2(14.0, 14.0));
            super::layers::lock_mark(ui.painter(), m, mark_color);
            right = m.left() - 2.0;
        }
        if figcraft_paint::layer::is_clipped(&n.plugin_data) {
            let m = Rect::from_center_size(pos2(right - 8.0, r.center().y), vec2(14.0, 14.0));
            super::layers::clip_mark(ui.painter(), m, mark_color);
            right = m.left() - 2.0;
        }
        let name_rect = Rect::from_min_max(pos2(thumb.right() + 8.0, r.center().y - 9.0), pos2(right.max(thumb.right() + 40.0), r.center().y + 9.0));
        let font = crate::theme::regular(11.5);
        if renaming == Some(i) {
            let field = Id::unique(("graybox_paint_stack_name", i.0));
            let start = ui.data_mut(|d| d.remove_temp::<bool>(field.with("start"))).unwrap_or(false);
            let (name, going) = widgets::rename_field(ui, field, &n.name, name_rect, font, start);
            if let Some(name) = name {
                app.run("node.set", json!({"ids": [i.0], "props": {"name": name}}));
            }
            if !going {
                renaming = None;
            }
        } else {
            let color = if n.visible { t.text } else { t.text_secondary };
            crate::bidi::paint_name(ui.painter(), name_rect.left_center(), &n.name, font, color, name_rect.width());
        }
        // what was done with the row
        if eye_resp.clicked() {
            app.run("node.set", json!({"ids": [i.0], "props": {"visible": !n.visible}}));
        } else if resp.double_clicked() && name_rect.contains(resp.interact_pointer_pos().unwrap_or(r.center())) {
            renaming = Some(i);
            ui.data_mut(|d| d.insert_temp(Id::unique(("graybox_paint_stack_name", i.0)).with("start"), true));
        } else if resp.clicked() && !on {
            super::enter(app, i);
        }
        drag_and_drop(app, ui, doc, &resp, i, r, t);
    }
    ui.data_mut(|d| {
        if let Some(i) = renaming {
            d.insert_temp(renaming_id, i);
        } else {
            d.remove::<NodeId>(renaming_id);
        }
    });
}

/// A row dragged onto another goes above it (dropped on its top half) or below it.
fn drag_and_drop(app: &mut FigApp, ui: &mut Ui, doc: &Document, resp: &egui::Response, i: NodeId, r: Rect, t: &Tokens) {
    resp.dnd_set_drag_payload(i);
    let Some(dragged) = egui::DragAndDrop::payload::<NodeId>(ui.ctx()).map(|p| *p) else { return };
    if dragged == i {
        return;
    }
    let Some(at) = ui.ctx().pointer_hover_pos().filter(|p| r.contains(*p)) else { return };
    let above = at.y < r.center().y;
    let y = if above { r.top() } else { r.bottom() };
    ui.painter().line_segment([pos2(r.left(), y), pos2(r.right(), y)], Stroke::new(2.0, t.accent));
    if let Some(dropped) = resp.dnd_release_payload::<NodeId>()
        && let Some(index) = drop_index(doc, *dropped, i, above)
    {
        app.run("node.reorder", json!({"id": dropped.0, "index": index}));
    }
}

/// Where among its parent's layers `dragged` goes, dropped `above` (or below) `target`.
fn drop_index(doc: &Document, dragged: NodeId, target: NodeId, above: bool) -> Option<usize> {
    let parent = doc.node(doc.node(target)?.parent?)?;
    let rest: Vec<NodeId> = parent.children.iter().copied().filter(|c| *c != dragged).collect();
    let at = rest.iter().position(|c| *c == target)?;
    // (a layout that draws its first layer on top lists them the other way)
    let first_on_top = parent.layout.as_ref().is_some_and(|l| l.reverse_z);
    Some(if above != first_on_top { at + 1 } else { at })
}

/// The open painting's settings, under the rows.
fn settings(app: &mut FigApp, ui: &mut Ui, doc: &Document, id: NodeId, count: usize, t: &Tokens) {
    let Some(n) = doc.node(id) else { return };
    let col = widgets::col_width(ui.available_width());
    let ids = [id];
    crate::right::row(ui, 32.0, |ui| {
        let op = Some((f64::from(n.opacity) * 100.0).round());
        let e = widgets::number_field_mixed(
            ui,
            Id::unique(("graybox_paint_stack_opacity", id.0)),
            Lead::Icon(Icon::Opacity, "Layer opacity"),
            op,
            "%",
            col,
            1.0,
        );
        app.field_of(&ids, "opacity", e, |n| (f64::from(n.opacity) * 100.0).round(), |v| json!((v / 100.0).clamp(0.0, 1.0)));
        let resp = widgets::dropdown(ui, n.blend.label(), col, Some(Icon::Blend)).on_hover_text("Blend mode");
        crate::right::menu_popup(&resp).show(|ui| {
            let ctx = ui.ctx().clone();
            let picked = crate::right::blend_menu(ui, false, |b| {
                app.preview_text(&ctx, "node.set", json!({"ids": [id.0], "props": {"blend": b.label()}}));
            });
            if let Some(b) = picked {
                app.run("node.set", json!({"ids": [id.0], "props": {"blend": b.label()}}));
            }
        });
    });
    crate::game::pixel::panel::padded(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let text_button = crate::game::pixel::panel::text_button;
            if text_button(ui, "Duplicate", "A copy of this layer above it", t, true) {
                let copy = app.run("edit.duplicate", json!({"ids": [id.0], "dx": 0, "dy": 0}));
                if let Some(c) = copy.as_ref().and_then(|r| r["ids"].get(0)).and_then(serde_json::Value::as_u64) {
                    super::enter(app, NodeId(c));
                }
            }
            if text_button(ui, "Merge down", "Merge this layer into the one below it", t, below(doc, id).is_some())
                && let Some(lower) = app.run("paint.merge", json!({"id": id.0})).and_then(|r| r["id"].as_u64())
            {
                super::enter(app, NodeId(lower));
            }
            if text_button(ui, "Delete", "Delete this layer and paint the one below it", t, count > 1) {
                let next = below(doc, id).or_else(|| above(doc, id));
                if app.run("edit.delete", json!({"ids": [id.0]})).is_some()
                    && let Some(next) = next
                {
                    super::enter(app, next);
                }
            }
        });
    });
}

/// The painting right below `id` in its stack, and right above it.
fn below(doc: &Document, id: NodeId) -> Option<NodeId> {
    let s = stack(doc, id);
    let at = s.iter().position(|i| *i == id)?;
    s.get(at.checked_sub(1)?).copied()
}

fn above(doc: &Document, id: NodeId) -> Option<NodeId> {
    let s = stack(doc, id);
    let at = s.iter().position(|i| *i == id)?;
    s.get(at + 1).copied()
}

/// Painting `n`'s thumbnail in `r`, over a checkerboard (kept while its pixels are unchanged).
fn thumbnail(ui: &mut Ui, doc: &Document, n: &figcraft_doc::Node, r: Rect, t: &Tokens) {
    let tex = texture(ui, doc, n);
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(3), Color32::from_gray(235));
    let cell = r.width() / 4.0;
    for (cx, cy) in (0..4).flat_map(|x| (0..4).map(move |y| (x, y))).filter(|(x, y)| (x + y) % 2 == 1) {
        p.rect_filled(
            Rect::from_min_size(r.min + vec2(cx as f32 * cell, cy as f32 * cell), vec2(cell, cell)),
            CornerRadius::ZERO,
            Color32::from_gray(200),
        );
    }
    if let Some(tex) = tex {
        let [w, h] = tex.size().map(|v| v as f32);
        let k = (r.width() / w).min(r.height() / h);
        let shown = Rect::from_center_size(r.center(), vec2(w * k, h * k));
        p.image(tex.id(), shown, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }
    p.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.0, t.border), StrokeKind::Inside);
}

/// The thumbnail texture of painting `n`: made again when its pixels change.
fn texture(ui: &mut Ui, doc: &Document, n: &figcraft_doc::Node) -> Option<TextureHandle> {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    n.plugin_data.get(figcraft_paint::layer::KEY).hash(&mut h);
    let stamp = h.finish();
    let key = Id::unique(("graybox_paint_stack_thumb", n.id.0));
    if let Some((s, tex)) = ui.data(|d| d.get_temp::<(u64, TextureHandle)>(key))
        && s == stamp
    {
        return Some(tex);
    }
    let (_, pm) = figcraft_render::paint_layer::picture(doc, n)?;
    let side = (THUMB * ui.ctx().pixels_per_point()).ceil().max(1.0) as usize;
    let img = shrink(pm.data(), (pm.width() as usize, pm.height() as usize), side)?;
    let tex = ui.ctx().load_texture(format!("graybox-paint-thumb-{}", n.id.0), img, egui::TextureOptions::LINEAR);
    ui.data_mut(|d| d.insert_temp(key, (stamp, tex.clone())));
    Some(tex)
}

/// Premultiplied RGBA `data` of `size` made at most `side` pixels a side, each new pixel the
/// average of a few of the old ones it covers.
fn shrink(data: &[u8], (w, h): (usize, usize), side: usize) -> Option<egui::ColorImage> {
    if w == 0 || h == 0 || data.len() < w * h * 4 {
        return None;
    }
    let k = (side as f64 / w.max(h) as f64).min(1.0);
    let (tw, th) = (((w as f64 * k).round() as usize).max(1), ((h as f64 * k).round() as usize).max(1));
    const TAPS: usize = 3;
    let mut out = Vec::with_capacity(tw * th * 4);
    for y in 0..th {
        for x in 0..tw {
            let mut sum = [0u32; 4];
            for (sx, sy) in (0..TAPS).flat_map(|a| (0..TAPS).map(move |b| (a, b))) {
                let px = (((x * TAPS + sx) as f64 + 0.5) / (tw * TAPS) as f64 * w as f64) as usize;
                let py = (((y * TAPS + sy) as f64 + 0.5) / (th * TAPS) as f64 * h as f64) as usize;
                let o = (py.min(h - 1) * w + px.min(w - 1)) * 4;
                for (c, s) in sum.iter_mut().enumerate() {
                    *s += u32::from(data.get(o + c).copied().unwrap_or(0));
                }
            }
            out.extend(sum.map(|s| (s / (TAPS * TAPS) as u32) as u8));
        }
    }
    Some(egui::ColorImage::from_rgba_premultiplied([tw, th], &out))
}
