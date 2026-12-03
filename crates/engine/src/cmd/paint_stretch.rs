//! Graybox painting (G20.1): a painting and the pencil lines drawn inside a layer grow and shrink
//! with it. The owner: "I drew inside a triangle and it came out very small; I could make either
//! the painting or the triangle bigger, never both."
//!
//! When a layer is made larger or smaller, whatever the way (its handles, the Scale tool, the W/H
//! fields, a frame's constraints, several layers resized together), what is clipped to it (the
//! paintings and lines right above it, [`layer::CLIP_KEY`]) is made larger or smaller the same
//! way, and so is a painting in a frame that its constraints scale with the frame. A painting
//! keeps its resolution (pixels a page unit): made larger it gets more pixels, its paint drawn once
//! more on them ([`resample::stretched`]); where that would pass a painting's 4096 pixels a side,
//! its resolution steps down to what fits, and [`WANTED_KEY`] remembers the one it had, to get it
//! back when it is made smaller again.
//!
//! A painting is not made again at every move of a drag: while one goes on ([`previewing`]) it is
//! only drawn stretched (its transform takes the stretch, its pixels stay), and it is made on its
//! new pixels once, when the drag ends ([`bake`]). A painting resized alone still gains or loses
//! pixels at its sides, never stretched (G18.1).

use std::cell::Cell;
use std::collections::BTreeSet;

use figcraft_doc::{Document, NodeId};
use figcraft_geom::{Affine, Vec2};
use figcraft_paint::{PaintLayer, layer, raster, resample};

use super::resolution::{STEPS, sized};
use super::{image, in_instance, let_go, select, store};

/// The plugin data key of the resolution a painting had before it was made too large for it: what
/// it gets back when it is made smaller again (pixels a page unit).
pub const WANTED_KEY: &str = "graybox.paint.wanted";

/// How far from 1 a side's stretch may be and still count as none.
const NONE: f64 = 1e-6;

thread_local! {
    static PREVIEWING: Cell<bool> = const { Cell::new(false) };
}

/// Runs `f` (the settling of a drag's preview) with paintings only drawn stretched: they are made
/// on their pixels when the drag ends ([`bake`]).
pub fn previewing<R>(f: impl FnOnce() -> R) -> R {
    let was = PREVIEWING.with(|p| p.replace(true));
    let out = f();
    PREVIEWING.with(|p| p.set(was));
    out
}

fn is_previewing() -> bool {
    PREVIEWING.with(Cell::get)
}

/// The resolution painting `n`'s owner chose for it (what it has, or had before it was made too
/// large for it).
pub fn wanted(n: &figcraft_doc::Node, paint: &PaintLayer) -> f64 {
    let had = n.plugin_data.get(WANTED_KEY).and_then(|v| v.parse::<f64>().ok()).filter(|d| d.is_finite() && *d > 0.0);
    had.unwrap_or(1.0 / paint.scale())
}

/// The resolution a painting `width` × `height` page units gets when it wants `want`: that, or the
/// largest of the usual steps under it that fits in 4096 pixels a side, or as many as fit.
pub fn fitted(width: f64, height: f64, want: f64) -> f64 {
    if sized(width, height, want).is_some() {
        return want;
    }
    if let Some(step) = STEPS.iter().rev().copied().find(|d| *d < want && sized(width, height, *d).is_some()) {
        return step;
    }
    let across = width.max(height);
    let most = if across.is_finite() && across > 0.0 { f64::from(raster::MAX_SIDE) / across } else { 1.0 };
    // (a hair under, so the rounding of its pixels stays within the cap)
    (most * (1.0 - 1e-9)).clamp(1.0 / layer::MAX_SCALE, 1.0 / layer::MIN_SCALE)
}

/// A rider (`id`, a painting or a line on `base`, or a painting a frame's constraints scaled) as
/// the page will show it: `target` is where its box's corner and sides go on the page (a box
/// `width` × `height` of the rider as it was, in its own units, mapped there).
pub(super) fn ride(doc: &mut Document, id: NodeId, target: Affine, width: f64, height: f64) {
    let Some(n) = doc.node(id) else { return };
    let parent = n.parent.map_or(Affine::IDENTITY, |p| doc.world_transform(p));
    if parent.determinant().abs() < 1e-12 || !(width > 1e-9 && height > 1e-9) {
        return;
    }
    let local = parent.inverse() * target;
    if !local.as_coeffs().iter().all(|c| c.is_finite()) {
        return;
    }
    if layer::is_paint(&n.plugin_data) {
        // (drawn stretched until it is baked: its pixels and box stay)
        if let Some(n) = doc.node_mut(id) {
            n.transform = local;
            n.width = width;
            n.height = height;
        }
        return;
    }
    let Some((rigid, w, h)) = split(local, width, height) else { return };
    let (kx, ky) = (w / width, h / height);
    if let Some(n) = doc.node_mut(id) {
        n.transform = rigid;
        // (a line drawn inside grows as a picture does: its stroke too)
        let k = (kx * ky).abs().sqrt();
        if k.is_finite() && k > 0.0 && (k - 1.0).abs() > NONE {
            n.stroke.weight *= k;
            for d in &mut n.stroke.dashes {
                *d *= k;
            }
        }
    }
    figcraft_layout::set_size(doc, id, w, h);
}

/// `local` (a box `width` × `height` in its parent, stretched) as a transform that only turns,
/// mirrors and moves, and the size the box takes. None for one with no size.
fn split(local: Affine, width: f64, height: f64) -> Option<(Affine, f64, f64)> {
    let [a, b, c, d, e, f] = local.as_coeffs();
    let (across, down) = (Vec2::new(a, b), Vec2::new(c, d));
    let (sx, sy) = (across.hypot(), down.hypot());
    if !(sx > 1e-12 && sy > 1e-12 && sx.is_finite() && sy.is_finite()) {
        return None;
    }
    let u = across / sx;
    // (a box sheared by a turned one keeps the side it had, at a right angle)
    let turn = if a * d - b * c < 0.0 { -1.0 } else { 1.0 };
    let v = Vec2::new(-u.y, u.x) * turn;
    let along = down.dot(v).abs();
    if along.is_nan() || along <= 1e-12 {
        return None;
    }
    Some((Affine::new([u.x, u.y, v.x, v.y, e, f]), width * sx, height * along))
}

/// Whether `t` stretches what it places.
fn stretches(t: Affine) -> bool {
    let [a, b, c, d, ..] = t.as_coeffs();
    (Vec2::new(a, b).hypot() - 1.0).abs() > NONE || (Vec2::new(c, d).hypot() - 1.0).abs() > NONE
}

/// Makes every painting among `ids` that is drawn stretched a painting on its own pixels: as large
/// as it is drawn, at its resolution (or what fits), its paint drawn once more on them. One that
/// can't be made so stays drawn stretched.
pub(super) fn bake_these(doc: &mut Document, ids: impl IntoIterator<Item = NodeId>) {
    if is_previewing() {
        return;
    }
    for id in ids {
        let Some(n) = doc.node(id) else { continue };
        if !layer::is_paint(&n.plugin_data) || !stretches(n.transform) || in_instance(doc, id) {
            continue;
        }
        if bake_one(doc, id).is_some() {
            // (G20.5: named by the size it had, it is named again)
            super::stack::rename_resized(doc, [id]);
        }
    }
}

/// [`bake_these`] for every painting in `doc` (as a drag ends). A document with none drawn
/// stretched is left as it is (not copied).
pub fn bake(doc: &mut std::sync::Arc<Document>) {
    let ids: Vec<NodeId> = doc.nodes().filter(|n| layer::is_paint(&n.plugin_data) && stretches(n.transform)).map(|n| n.id).collect();
    if !ids.is_empty() {
        bake_these(std::sync::Arc::make_mut(doc), ids);
    }
}

fn bake_one(doc: &mut Document, id: NodeId) -> Option<()> {
    let cmd = "paint.stretch";
    let n = doc.node(id)?;
    let paint = PaintLayer::load(&n.plugin_data)?;
    let (rigid, width, height) = split(n.transform, n.width, n.height)?;
    let want = wanted(n, &paint);
    let density = fitted(width, height, want);
    let (w, h) = sized(width, height, density)?;
    let scale = 1.0 / density;
    let mut next = PaintLayer::new(w, h)?;
    next.set_scale(scale);
    // (each new pixel takes this many of the old ones, each way: the picture fills the new box)
    let ratio = (f64::from(paint.width) / f64::from(w), f64::from(paint.height) / f64::from(h));
    let changes = if paint.is_clear() {
        Vec::new()
    } else {
        let old = paint.pixels(image(doc))?;
        let new = resample::stretched(&old, ratio, w, h)?;
        next.changes(0, 0, &new, |_| None)
    };
    let mask = select::selection(doc, id).and_then(|m| resample::stretched_mask(&m, ratio, w, h));
    let were: BTreeSet<String> = paint.keys().map(str::to_string).collect();
    store(cmd, doc, &mut next, changes).ok()?;
    let node = doc.node_mut(id)?;
    next.save(&mut node.plugin_data);
    node.transform = rigid;
    // (the box its pixels make, as `settle` counts them)
    node.width = f64::from(w) * scale;
    node.height = f64::from(h) * scale;
    if density < want * (1.0 - 1e-9) {
        node.plugin_data.insert(WANTED_KEY.into(), want.to_string());
    } else {
        node.plugin_data.remove(WANTED_KEY);
    }
    let now: BTreeSet<String> = next.keys().map(str::to_string).collect();
    let_go(doc, were.difference(&now).cloned().collect());
    select::put(cmd, doc, id, mask.as_ref());
    Some(())
}

/// The change on the page of layer `base` from `before` to `doc`, sides and all: what maps a point
/// of its box as it was to the same point of its box as it is. None when it has no size either
/// time.
pub(super) fn change(doc: &Document, before: &Document, base: NodeId) -> Option<Affine> {
    let (now, was) = (doc.node(base)?, before.node(base)?);
    if !(was.width > 1e-9 && was.height > 1e-9 && now.width.is_finite() && now.height.is_finite()) {
        return None;
    }
    let from = before.world_transform(base);
    if from.determinant().abs() < 1e-12 {
        return None;
    }
    let to = doc.world_transform(base) * Affine::scale_non_uniform(now.width / was.width, now.height / was.height);
    let map = to * from.inverse();
    map.as_coeffs().iter().all(|c| c.is_finite()).then_some(map)
}

/// Where painting or line `id` goes when what holds it changed by `map` on the page: its box as it
/// was, mapped. When the same edit resized it too (several layers resized together, a frame's
/// constraints), where that put it. None for a line that edit resized: it is as that edit made it.
pub(super) fn target(doc: &Document, before: &Document, id: NodeId, map: Affine) -> Option<(Affine, f64, f64)> {
    let (now, was) = (doc.node(id)?, before.node(id)?);
    let (w, h) = (was.width, was.height);
    let resized_too = (now.width - w).abs() > 1e-9 || (now.height - h).abs() > 1e-9;
    if resized_too && !layer::is_paint(&now.plugin_data) {
        return None;
    }
    let t = if resized_too {
        doc.world_transform(id) * Affine::scale_non_uniform(now.width / w.max(1e-12), now.height / h.max(1e-12))
    } else {
        map * before.world_transform(id)
    };
    Some((t, w, h))
}

/// The paintings in a frame its constraints scaled (the frame and the painting both resized by
/// this edit, the painting not by hand alone): they are stretched as the frame was, not cut.
pub(super) fn scaled_by_frames(doc: &mut Document, before: &Document, touched: &BTreeSet<NodeId>) {
    for &id in touched {
        let (Some(now), Some(was)) = (doc.node(id), before.node(id)) else { continue };
        if !layer::is_paint(&now.plugin_data) || layer::is_clipped(&now.plugin_data) || now.parent != was.parent {
            continue;
        }
        let resized = (now.width - was.width).abs() > 1e-9 || (now.height - was.height).abs() > 1e-9;
        let Some(parent) = now.parent else { continue };
        let frame_resized = match (doc.node(parent), before.node(parent)) {
            (Some(p), Some(b)) => p.kind.is_frame_like() && ((p.width - b.width).abs() > 1e-9 || (p.height - b.height).abs() > 1e-9),
            _ => false,
        };
        if !(resized && frame_resized) || !(was.width > 1e-9 && was.height > 1e-9) {
            continue;
        }
        let target = doc.world_transform(id) * Affine::scale_non_uniform(now.width / was.width, now.height / was.height);
        ride(doc, id, target, was.width, was.height);
    }
}
