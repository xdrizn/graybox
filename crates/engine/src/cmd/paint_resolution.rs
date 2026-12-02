//! Graybox painting (G18.11): a painting's resolution, how many pixels it has for a page unit.
//!
//! A painting is as large on the page as its box; its resolution says how finely that is painted
//! (2: two pixels a page unit, sharp when the page is shown or exported at twice its size). It is
//! the other way round of [`PaintLayer::scale`], which is what the file keeps. Changing it
//! (`paint.resolution`) leaves the painting where it is and as large as it is, and makes the paint
//! that is there once more, on the new pixels ([`figcraft_paint::resample`]).

use std::collections::BTreeSet;

use figcraft_doc::NodeId;
use figcraft_paint::{PaintLayer, layer, raster, resample};
use serde_json::{Value, json};

use super::{image, in_instance, layer_of, let_go, select, store};
use crate::automation::params::{get, opt_id};
use crate::{Result, Session, bad};

/// The resolutions offered: pixels a page unit.
pub const STEPS: [f64; 4] = [1.0, 2.0, 4.0, 8.0];

/// The pixels a page unit has in `paint`.
pub fn of(paint: &PaintLayer) -> f64 {
    1.0 / paint.scale()
}

/// A resolution as it is said: `2×`, `1.5×`, `0.25×`.
pub fn said(density: f64) -> String {
    let rounded = (density * 100.0).round() / 100.0;
    if (rounded - rounded.round()).abs() < 1e-9 { format!("{rounded:.0}×") } else { format!("{rounded}×") }
}

/// The pixels a painting `width` × `height` page units has at `density`, as a paint layer's box
/// gives them ([`super::settle`]). None when no painting can have that many.
pub fn sized(width: f64, height: f64, density: f64) -> Option<(u32, u32)> {
    if !(density.is_finite() && density > 0.0) {
        return None;
    }
    let scale = 1.0 / density;
    let side = |units: f64| {
        let px = (units / scale).round();
        (px.is_finite() && px <= f64::from(raster::MAX_SIDE)).then(|| px.max(1.0) as u32)
    };
    Some((side(width)?, side(height)?))
}

/// The largest of the [`STEPS`] a painting `width` × `height` page units can have; the most it can
/// have at all for one too large for any of them.
pub fn most(width: f64, height: f64) -> f64 {
    let fits = |d: &&f64| sized(width, height, **d).is_some();
    match STEPS.iter().rev().find(fits) {
        Some(step) => *step,
        None => {
            let across = width.max(height);
            let d = if across.is_finite() && across > 0.0 { f64::from(raster::MAX_SIDE) / across } else { 1.0 };
            d.clamp(1.0 / layer::MAX_SCALE, 1.0)
        }
    }
}

/// The resolution a new painting `width` × `height` page units gets by itself, made while the page
/// is shown at `zoom`: enough pixels to be sharp at that zoom, never fewer than two a page unit (so
/// it is sharp exported at twice its size too), one of the [`STEPS`], and no more than a painting
/// can have. One larger than a painting can be at a pixel a unit gets as many as it can.
pub fn fitting(zoom: f64, width: f64, height: f64) -> f64 {
    let top = most(width, height);
    let want = if zoom.is_finite() { zoom.max(2.0) } else { 2.0 };
    let enough = STEPS.iter().copied().find(|d| *d >= want - 1e-9).unwrap_or(8.0);
    enough.min(top)
}

/// `density` of `p`, when it is given: pixels a page unit.
pub(super) fn asked(cmd: &str, p: &Value) -> Result<Option<f64>> {
    match get(p, "density") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_f64()
            .filter(|f| f.is_finite() && (1.0 / layer::MAX_SCALE..=1.0 / layer::MIN_SCALE).contains(f))
            .map(Some)
            .ok_or_else(|| bad(cmd, "`density` must be a number from 1/64 to 64 (pixels a page unit: 2 is sharp at twice the size)")),
    }
}

/// Why a painting `width` × `height` page units can't have `density`.
pub(super) fn too_many(cmd: &str, width: f64, height: f64, density: f64) -> crate::EngineError {
    let px = |units: f64| (units * density).round();
    bad(
        cmd,
        format!(
            "at {} this painting would be {} × {} pixels: a painting is at most {} pixels a side ({} is the most this one can have)",
            said(density),
            px(width),
            px(height),
            raster::MAX_SIDE,
            said(most(width, height))
        ),
    )
}

/// What a painting's resolution is, for a reply.
fn reply(id: NodeId, paint: &PaintLayer, changed: bool) -> Value {
    json!({"id": id.0, "density": of(paint), "width": paint.width, "height": paint.height, "changed": changed})
}

pub(super) fn resolution(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.resolution";
    let id = match opt_id(cmd, p, "id")? {
        Some(id) => id,
        None => match s.selection().as_slice() {
            [one] if s.doc().is_ok_and(|d| super::is_paint(d, *one)) => *one,
            _ => return Err(bad(cmd, "select a painting, or give its `id`")),
        },
    };
    let doc = s.doc()?;
    let paint = layer_of(cmd, doc, id)?;
    if in_instance(doc, id) {
        return Err(bad(cmd, "this painting belongs to a component: change its resolution there"));
    }
    let density = asked(cmd, p)?.ok_or_else(|| bad(cmd, "give `density`: the pixels a page unit should have (1, 2, 4, 8 or any number)"))?;
    let (was, scale) = (paint.scale(), 1.0 / density);
    if (scale - was).abs() <= 1e-9 * was {
        return Ok(reply(id, &paint, false));
    }
    let n = doc.get(id)?;
    let (w, h) = sized(n.width, n.height, density).ok_or_else(|| too_many(cmd, n.width, n.height, density))?;
    let mut next = PaintLayer::new(w, h).ok_or_else(|| too_many(cmd, n.width, n.height, density))?;
    next.set_scale(scale);
    // The paint that is there, once more on the new pixels (a clear painting has none to make).
    let ratio = scale / was;
    let changes = if paint.is_clear() {
        Vec::new()
    } else {
        let old = paint.pixels(image(doc)).ok_or_else(|| bad(cmd, "the painting couldn't be read"))?;
        let new = resample::raster(&old, ratio, w, h).ok_or_else(|| bad(cmd, "the painting couldn't be made at that resolution"))?;
        next.changes(0, 0, &new, |_| None)
    };
    let mask = select::selection(doc, id).and_then(|m| resample::mask(&m, ratio, w, h));
    let doc = s.doc_mut()?;
    let were: BTreeSet<String> = paint.keys().map(str::to_string).collect();
    store(cmd, doc, &mut next, changes)?;
    next.save(&mut doc.get_mut(id)?.plugin_data);
    let now: BTreeSet<String> = next.keys().map(str::to_string).collect();
    let_go(doc, were.difference(&now).cloned().collect());
    // (its selection follows the pixels it was on)
    select::put(cmd, doc, id, mask.as_ref());
    // (chosen now: what it had before it was made too large is forgotten, G20.1)
    doc.get_mut(id)?.plugin_data.remove(super::stretch::WANTED_KEY);
    Ok(reply(id, &next, true))
}
