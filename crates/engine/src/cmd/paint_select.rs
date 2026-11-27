//! Painting (G18.7): a paint layer's selection, and what is done to the selected pixels.
//!
//! The selection is the layer's own: a grey picture among the document's images, named by the
//! layer's plugin data (`figcraft_paint::select::KEY`). Every change to it is a command and one
//! undo step, and it is saved with the file. While a layer has one, `paint.stroke` and `paint.fill`
//! change only what is selected.

use base64::Engine as _;
use figcraft_doc::{Document, NodeId};
use figcraft_paint::place::{self, Matrix};
use figcraft_paint::select::{self, Mask, Op};
use figcraft_paint::{PaintLayer, Patch, Raster, Rect};
use serde_json::{Value, json};

use super::{CommandSpec, MAX_COORD, image, layer_of, let_go, whole, write};
use crate::automation::params::{get, req_id};
use crate::{Result, Session, bad, spec};

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "paint.select",
            "Select part of a painting",
            "{id, kind (rect | ellipse | lasso | color | all | none | invert | feather), op? (replace | add | subtract | intersect, default replace: how a rect, ellipse, lasso or color selection joins the one that is there), from?, to? ([x, y]: two opposite corners of a rect or of an ellipse's box, in the layer's pixels), points? ([[x, y], …]: a lasso's line, at least 3), x?, y? (color: the pixel whose colour is taken), tolerance? (color: 0–1, default 0.1), radius? (feather: 0.5–250 pixels)}  selects part of a paint layer: brushes, the eraser, smudge and fill then change only what is selected, and paint.clear and paint.transform act on it. The selection is the layer's own, saved with the file; a soft edge selects in part → {changed, selection ([x, y, width, height]: the box round it, or null)}",
            true,
            select
        ),
        spec!(
            "paint.clear",
            "Clear what is selected",
            "{id}  clears the selected pixels of a paint layer (a soft edge clears in part); the whole painting when nothing is selected → {changed}",
            true,
            clear
        ),
        spec!(
            "paint.transform",
            "Move, scale or turn what is selected",
            "{id, matrix ([a, b, c, d, e, f]: a point x, y of the layer goes to a·x + c·y + e, b·x + d·y + f)}  lifts the selected pixels of a paint layer (the whole painting when nothing is selected), carries them through the matrix and lays them back over what is there; the selection goes with them. The pixels are made anew once: a move by whole pixels, a flip and a quarter turn keep every pixel as it is, anything else is resampled (bilinear; averaged over the pixels a new one covers when it shrinks) → {changed, selection}",
            true,
            transform
        ),
        spec!(
            "paint.paste",
            "Paste a picture into a painting",
            "{id, png (a PNG file as base64, up to 4096 pixels a side), x?, y? (where its top left corner goes, in the layer's pixels; default 0, 0), matrix? ([a, b, c, d, e, f]: instead of x and y, where each point of the picture goes)}  lays a picture over a paint layer's pixels (the part that fits); the layer's selection is let go → {changed}",
            true,
            paste
        ),
    ]
}

/// The key of the picture layer `id`'s selection is kept in (None when it has none).
pub fn selection_key(doc: &Document, id: NodeId) -> Option<&str> {
    doc.node(id)?.plugin_data.get(select::KEY).map(String::as_str)
}

/// The selection of paint layer `id`: None when it has none (or the one kept doesn't fit it).
pub fn selection(doc: &Document, id: NodeId) -> Option<Mask> {
    let n = doc.node(id)?;
    let paint = PaintLayer::load(&n.plugin_data)?;
    let key = n.plugin_data.get(select::KEY)?;
    Mask::from_png(&doc.images.get(key)?.bytes).filter(|m| (m.width(), m.height()) == (paint.width, paint.height) && !m.is_empty())
}

/// Makes `mask` the selection of layer `id` (none, or one with nothing in it, takes it away) and
/// lets go of the picture the old one was kept in.
fn keep(cmd: &str, doc: &mut Document, id: NodeId, mask: Option<&Mask>) -> Result<()> {
    let was = doc.get_mut(id)?.plugin_data.get(select::KEY).cloned();
    let now = match mask.filter(|m| !m.is_empty()) {
        Some(m) => {
            let png = m.to_png().ok_or_else(|| bad(cmd, "the selection couldn't be stored"))?;
            Some(figcraft_format::add_image(doc, png).map_err(|e| bad(cmd, format!("the selection couldn't be stored: {e}")))?.0)
        }
        None => None,
    };
    let data = &mut doc.get_mut(id)?.plugin_data;
    match &now {
        Some(key) => data.insert(select::KEY.to_string(), key.clone()),
        None => data.remove(select::KEY),
    };
    if was != now {
        let_go(doc, was.into_iter().collect());
    }
    Ok(())
}

/// The selection follows its painting when the painting's sides move ([`super::resize`]): the new
/// top left pixel is `left`, `top` pixels right of and below the old one.
pub(super) fn resized(doc: &mut Document, id: NodeId, was: &PaintLayer, left: i64, top: i64, width: u32, height: u32) {
    let Some(key) = doc.node(id).and_then(|n| n.plugin_data.get(select::KEY)).cloned() else { return };
    let old = doc.images.get(&key).and_then(|i| Mask::from_png(&i.bytes)).filter(|m| (m.width(), m.height()) == (was.width, was.height));
    let next = old.and_then(|m| m.resized(left.saturating_neg(), top.saturating_neg(), width, height));
    // (one that can't be kept is let go)
    if keep("paint.canvas", doc, id, next.as_ref()).is_err() {
        let _ = keep("paint.canvas", doc, id, None);
    }
}

/// Makes `mask` layer `id`'s selection after its painting was made once more on other pixels
/// ([`super::resolution`]); one that can't be kept is let go.
pub(super) fn put(cmd: &str, doc: &mut Document, id: NodeId, mask: Option<&Mask>) {
    if keep(cmd, doc, id, mask).is_err() {
        let _ = keep(cmd, doc, id, None);
    }
}

/// What a tool made of `pixels` (`patch`), kept to layer `id`'s selection. None when nothing of it
/// is left.
pub(super) fn confined(doc: &Document, id: NodeId, pixels: &Raster, patch: Patch) -> Option<Patch> {
    let Some(mask) = selection(doc, id) else { return Some(patch) };
    let before = pixels.crop(Rect::new(patch.x, patch.y, patch.raster.width(), patch.raster.height()))?;
    let raster = mask.confine(patch.x, patch.y, &before, &patch.raster)?;
    (raster != before).then_some(Patch { x: patch.x, y: patch.y, raster })
}

/// What `paint.get` says of a selection: the box round it.
pub(super) fn said(mask: Option<&Mask>) -> Value {
    mask.and_then(Mask::bounds).map_or(Value::Null, |b| json!([b.x, b.y, b.width, b.height]))
}

/// A point `[x, y]`.
fn point(v: &Value) -> Option<(f32, f32)> {
    let a = v.as_array().filter(|a| a.len() >= 2)?;
    let n = |i: usize| a.get(i)?.as_f64().filter(|f| f.is_finite() && f.abs() <= MAX_COORD).map(|f| f as f32);
    Some((n(0)?, n(1)?))
}

fn select(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.select";
    let id = req_id(cmd, p, "id")?;
    let doc = s.doc()?;
    let paint = layer_of(cmd, doc, id)?;
    let current = selection(doc, id);
    let (w, h) = (paint.width, paint.height);
    let kind =
        get(p, "kind").and_then(Value::as_str).ok_or_else(|| bad(cmd, "`kind` must be rect, ellipse, lasso, color, all, none, invert or feather"))?;
    let op = match get(p, "op") {
        None | Some(Value::Null) => Op::Replace,
        Some(v) => v.as_str().and_then(Op::named).ok_or_else(|| bad(cmd, "`op` must be replace, add, subtract or intersect"))?,
    };
    let corner = |key: &str| get(p, key).and_then(point).ok_or_else(|| bad(cmd, format!("`{key}` must be [x, y], in the layer's pixels")));
    let no_room = || bad(cmd, "the selection couldn't be made");
    // a new shape joins what is selected
    let joined = |shape: Mask| -> Option<Mask> {
        match (op, &current) {
            (Op::Replace, _) | (Op::Add, None) => Some(shape),
            (Op::Subtract | Op::Intersect, None) => None,
            (_, Some(now)) => {
                let mut m = now.clone();
                m.combine(&shape, op);
                Some(m)
            }
        }
    };
    let next: Option<Mask> = match kind {
        "none" => None,
        "all" => Some(Mask::all(w, h).ok_or_else(no_room)?),
        "invert" => {
            let mut m = match &current {
                Some(m) => m.clone(),
                None => Mask::new(w, h).ok_or_else(no_room)?,
            };
            m.invert();
            Some(m)
        }
        "feather" => {
            let radius = get(p, "radius")
                .and_then(Value::as_f64)
                .filter(|r| r.is_finite() && (0.5..=f64::from(select::MAX_FEATHER)).contains(r))
                .ok_or_else(|| bad(cmd, format!("`radius` must be a number from 0.5 to {}", select::MAX_FEATHER)))?;
            current.clone().map(|mut m| {
                m.feather(radius as f32);
                m
            })
        }
        "rect" => joined(Mask::rect(w, h, corner("from")?, corner("to")?).ok_or_else(no_room)?),
        "ellipse" => joined(Mask::ellipse(w, h, corner("from")?, corner("to")?).ok_or_else(no_room)?),
        "lasso" => {
            let line = match get(p, "points") {
                Some(Value::Array(a)) if a.len() >= 3 && a.len() <= select::MAX_POINTS => a.iter().map(point).collect::<Option<Vec<_>>>(),
                _ => None,
            }
            .ok_or_else(|| bad(cmd, format!("`points` must be [[x, y], …]: 3 to {} points", select::MAX_POINTS)))?;
            joined(Mask::polygon(w, h, &line).ok_or_else(no_room)?)
        }
        "color" => {
            let at = |key: &str, side: u32| -> Result<u32> {
                whole(cmd, p, key, 0.0, f64::from(side.saturating_sub(1)))?
                    .map(|v| v as u32)
                    .ok_or_else(|| bad(cmd, format!("`{key}` is needed: a pixel of the layer")))
            };
            let (x, y) = (at("x", w)?, at("y", h)?);
            let tolerance = match get(p, "tolerance") {
                None | Some(Value::Null) => 0.1,
                Some(v) => v
                    .as_f64()
                    .filter(|f| f.is_finite() && (0.0..=1.0).contains(f))
                    .map(|f| f as f32)
                    .ok_or_else(|| bad(cmd, "`tolerance` must be a number from 0 to 1"))?,
            };
            let pixels = paint.pixels(image(doc)).ok_or_else(|| bad(cmd, "the layer's pixels couldn't be read"))?;
            joined(Mask::by_colour(&pixels, (x, y), tolerance).ok_or_else(no_room)?)
        }
        _ => return Err(bad(cmd, "`kind` must be rect, ellipse, lasso, color, all, none, invert or feather")),
    };
    let next = next.filter(|m| !m.is_empty());
    if next == current {
        return Ok(json!({"changed": false, "selection": said(current.as_ref())}));
    }
    keep(cmd, s.doc_mut()?, id, next.as_ref())?;
    Ok(json!({"changed": true, "selection": said(next.as_ref())}))
}

fn clear(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.clear";
    let id = req_id(cmd, p, "id")?;
    let doc = s.doc()?;
    let paint = layer_of(cmd, doc, id)?;
    let unreadable = || bad(cmd, "the layer's pixels couldn't be read");
    let (rect, left) = match selection(doc, id) {
        None => (paint.bounds(), Raster::new(paint.width, paint.height).ok_or_else(unreadable)?),
        Some(mask) => {
            let Some(rect) = mask.bounds() else { return Ok(json!({"changed": false})) };
            let rest: Vec<u8> = mask.part(rect).iter().map(|m| 255 - m).collect();
            (rect, paint.read(rect, image(doc)).and_then(|there| there.covered(&rest)).ok_or_else(unreadable)?)
        }
    };
    let changed = write(s, id, i64::from(rect.x), i64::from(rect.y), &left)?;
    Ok(json!({"changed": changed}))
}

/// The matrix `key` holds.
fn matrix_of(cmd: &str, p: &Value, key: &str) -> Result<Option<Matrix>> {
    let wrong = || bad(cmd, format!("`{key}` must be [a, b, c, d, e, f]: six numbers that don't flatten the picture to nothing"));
    match get(p, key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(a)) if a.len() == 6 => {
            let mut v = [0.0; 6];
            for (slot, n) in v.iter_mut().zip(a) {
                *slot = n.as_f64().ok_or_else(wrong)?;
            }
            Matrix::new(v).map(Some).ok_or_else(wrong)
        }
        Some(_) => Err(wrong()),
    }
}

fn transform(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.transform";
    let id = req_id(cmd, p, "id")?;
    let m = matrix_of(cmd, p, "matrix")?.ok_or_else(|| bad(cmd, "`matrix` is needed: [a, b, c, d, e, f]"))?;
    let doc = s.doc()?;
    let paint = layer_of(cmd, doc, id)?;
    let mask = selection(doc, id);
    if m.is_identity() {
        return Ok(json!({"changed": false, "selection": said(mask.as_ref())}));
    }
    let pixels = paint.pixels(image(doc)).ok_or_else(|| bad(cmd, "the layer's pixels couldn't be read"))?;
    // (nothing painted is selected: nothing to carry)
    let Some((piece, mut left)) = place::lift(&pixels, mask.as_ref()) else { return Ok(json!({"changed": false, "selection": said(mask.as_ref())})) };
    let from = mask.as_ref().and_then(Mask::bounds).unwrap_or(Rect::new(piece.x, piece.y, piece.raster.width(), piece.raster.height()));
    let landed = place::placed(&piece.raster, (i64::from(piece.x), i64::from(piece.y)), &m, paint.width, paint.height);
    // only the box the piece left and the one it lands on change
    let mut area = from;
    if let Some(l) = &landed {
        place::lay(&mut left, l);
        let (x, y) = (from.x.min(l.x), from.y.min(l.y));
        let (r, b) = (from.right().max(l.x + l.raster.width()), from.bottom().max(l.y + l.raster.height()));
        area = Rect::new(x, y, r - x, b - y);
    }
    let part = left.crop(area).ok_or_else(|| bad(cmd, "the layer's pixels couldn't be read"))?;
    let moved = mask.as_ref().and_then(|k| place::moved(k, &m));
    let changed = write(s, id, i64::from(area.x), i64::from(area.y), &part)?;
    if mask.is_some() {
        keep(cmd, s.doc_mut()?, id, moved.as_ref())?;
    }
    Ok(json!({"changed": changed || mask.is_some(), "selection": said(moved.as_ref())}))
}

/// The longest base64 text a PNG of the largest picture can be (anything longer is refused unread).
const MAX_PNG_TEXT: usize = 96 * 1024 * 1024;

fn paste(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.paste";
    let id = req_id(cmd, p, "id")?;
    let wrong = || bad(cmd, "`png` must be a PNG file as base64, up to 4096 pixels a side");
    let text = get(p, "png").and_then(Value::as_str).filter(|t| t.len() <= MAX_PNG_TEXT).ok_or_else(wrong)?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(text.trim()).map_err(|_| wrong())?;
    let picture = Raster::from_png(&bytes).ok_or_else(wrong)?;
    let m = match matrix_of(cmd, p, "matrix")? {
        Some(m) => m,
        None => {
            let at = |key: &str| -> Result<f64> { Ok(whole(cmd, p, key, -MAX_COORD, MAX_COORD)?.map_or(0.0, |v| v as f64)) };
            Matrix::translate(at("x")?, at("y")?)
        }
    };
    let doc = s.doc()?;
    let paint = layer_of(cmd, doc, id)?;
    let had = selection_key(doc, id).is_some();
    let landed = place::placed(&picture, (0, 0), &m, paint.width, paint.height);
    let mut changed = false;
    if let Some(l) = landed {
        let rect = Rect::new(l.x, l.y, l.raster.width(), l.raster.height());
        let mut there = paint.read(rect, image(doc)).ok_or_else(|| bad(cmd, "the layer's pixels couldn't be read"))?;
        if place::lay(&mut there, &Patch { x: 0, y: 0, raster: l.raster }) {
            changed = write(s, id, i64::from(rect.x), i64::from(rect.y), &there)?;
        }
    }
    if had {
        keep(cmd, s.doc_mut()?, id, None)?;
    }
    Ok(json!({"changed": changed || had}))
}
