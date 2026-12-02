//! Graybox (G22): Flatten effects. A layer's effects applied and the result made a layer of its
//! own, in the same place among the layers, one undo step:
//! - a **painting** (the default) or a **picture** (a rectangle with an image fill), drawn with
//!   every effect at a chosen quality (pixels a page unit, 1× to 8× or any number), so brushes can
//!   go on over it;
//! - a **vector**: the layer's outline torn by its Texture effects, traced into editable paths and
//!   filled with its own paints (its strokes another vector beside it). The other effects
//!   (shadows, blur, noise, Paper…) stay on as effects, so the look is kept.
//!
//! Backdrop effects (background blur, glass, CRT) read what lies under the layer, so they can't be
//! drawn into it: they stay on the new layer. Everything is drawn in the layer's own coordinates,
//! so a turned layer stays turned.

use figcraft_color::{BlendMode, Color, Paint};
use figcraft_doc::{Document, EffectKind, Node, NodeId, NodeKind, RegionPaintSpace, VectorNetwork, WindingRule};
use figcraft_geom::kurbo::Shape as _;
use figcraft_geom::{Affine, BezPath, Rect};
use figcraft_paint::{PaintLayer, Raster, layer};
use serde_json::{Value, json};

use super::CommandSpec;
use crate::params::{get, id_of, req_targets, string};
use crate::{EngineError, Result, Session, bad, spec};

pub(crate) const CMD: &str = "effect.flatten";
pub(crate) const CMD_VECTOR: &str = "effect.flattenToVector";

/// Pixels a page unit when no quality is given: sharp at 400% zoom.
pub const DEFAULT_QUALITY: f64 = 4.0;
/// The finest and coarsest quality asked for (as a painting's resolution).
const MOST: f64 = 64.0;
const LEAST: f64 = 1.0 / 64.0;
/// A picture's longest side (a painting's is `figcraft_paint::raster::MAX_SIDE`).
const PICTURE_SIDE: f64 = 8192.0;
/// An outline with more points than this is too detailed to edit: flatten to a painting instead.
const MAX_POINTS: usize = 200_000;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "effect.flatten",
            "Flatten effects",
            "{ids?, to? (painting | picture | vector; default painting), quality? (pixels a page unit, 1/64–64; default 4: 1, 2, 4 and 8 are the usual ones; for a vector, how finely its outline is traced)}  the layers' effects applied and each layer made a painting, a picture or a vector with that look, in its place; backdrop effects (background blur, glass, CRT) stay on as effects, and so do the others on a vector, which takes only the Texture into its outline. A side over 4096 pixels (8192 for a picture) lowers the quality to fit. One undo step → {ids, quality (the lowest used)}",
            true,
            |s, p| flatten(s, p, To::Painting)
        ),
        spec!(
            "effect.flattenToVector",
            "Flatten effects to vector",
            "{ids?, quality? (pixels a page unit the outline is traced at, default 4)}  the same as effect.flatten {to: vector}: each layer's outline torn by its Texture effects becomes editable paths filled with its paints (its strokes a second vector, the two in a group); its other effects stay on → {ids, quality}",
            true,
            |s, p| flatten(s, p, To::Vector)
        ),
    ]
}

/// What a layer is flattened into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    Painting,
    Picture,
    Vector,
}

impl To {
    fn named(cmd: &str, name: &str) -> Result<To> {
        match name.to_ascii_lowercase().as_str() {
            "painting" | "paint" => Ok(To::Painting),
            "picture" | "image" => Ok(To::Picture),
            "vector" | "path" => Ok(To::Vector),
            _ => Err(bad(cmd, format!("`to` must be painting, picture or vector, not \"{name}\""))),
        }
    }
}

/// Whether effect `k` reads what lies under the layer (it can't be drawn into it).
fn backdrop(k: &EffectKind) -> bool {
    matches!(k, EffectKind::BackgroundBlur(_) | EffectKind::Glass(_) | EffectKind::Crt(_))
}

/// Whether layer `id` has effects Flatten effects would apply (what the app asks before it offers
/// it).
pub fn has_effects(doc: &Document, id: NodeId) -> bool {
    doc.node(id).is_some_and(|n| n.effects.iter().any(|e| e.visible && !backdrop(&e.kind)))
}

/// Why layer `id` can't be flattened `to`; None when it can.
pub fn refused(doc: &Document, id: NodeId, to: To) -> Option<String> {
    let Some(n) = doc.node(id) else { return Some(format!("there is no layer {}", id.0)) };
    let name = &n.name;
    if n.parent.is_none() || matches!(n.kind, NodeKind::Page { .. }) {
        return Some(format!("\"{name}\" is a page: only a layer can be flattened"));
    }
    if !has_effects(doc, id) {
        return Some(format!("\"{name}\" has no effects to flatten (backdrop effects stay as they are)"));
    }
    if doc.ancestors(id).into_iter().any(|a| doc.node(a).is_some_and(|p| matches!(p.kind, NodeKind::Instance { .. }))) {
        return Some(format!("\"{name}\" is inside an instance: flatten it in its main component"));
    }
    if figcraft_doc::tilt::local(n).is_some() {
        return Some(format!("\"{name}\" is turned in 3D: set its X and Y rotation to 0 first"));
    }
    if to == To::Vector {
        if !n.children.is_empty() || matches!(n.kind, NodeKind::Group | NodeKind::BooleanOp { .. } | NodeKind::Instance { .. }) {
            return Some(format!("\"{name}\" holds layers: a vector has one outline. Flatten it to a painting or a picture"));
        }
        if layer::is_paint(&n.plugin_data) || figcraft_pixel::store::is_pixel(&n.plugin_data) {
            return Some(format!("\"{name}\" is a painting or pixel art: flatten it to a painting or a picture"));
        }
        if matches!(&n.kind, NodeKind::Vector { network } if network.regions.iter().any(|r| r.fills.is_some())) {
            return Some(format!("\"{name}\" has areas with colours of their own: flatten it to a painting or a picture"));
        }
        if pieces(n).is_empty() {
            return Some(format!("\"{name}\" has no visible fill or stroke to outline"));
        }
    }
    None
}

fn flatten(s: &mut Session, p: &Value, default: To) -> Result<Value> {
    let cmd = if default == To::Vector { CMD_VECTOR } else { CMD };
    let ids = req_targets(cmd, s, p)?;
    let to = match string(p, "to") {
        Some(name) if default != To::Vector => To::named(cmd, &name)?,
        _ => default,
    };
    let quality = match get(p, "quality") {
        None | Some(Value::Null) => DEFAULT_QUALITY,
        Some(v) => v
            .as_f64()
            .filter(|q| q.is_finite() && *q > 0.0)
            .map(|q| q.clamp(LEAST, MOST))
            .ok_or_else(|| bad(cmd, "`quality` must be a number of pixels a page unit above 0 (1, 2, 4, 8…)"))?,
    };
    // Every layer is checked before any changes.
    let doc = s.doc()?;
    if let Some(why) = ids.iter().find_map(|i| refused(doc, *i, to)) {
        return Err(bad(cmd, why));
    }
    // A layer inside another one selected goes with it.
    let ids: Vec<NodeId> = ids.iter().copied().filter(|i| !doc.ancestors(*i).iter().any(|a| ids.contains(a))).collect();
    let mut out = Vec::new();
    let mut used = quality;
    for i in ids {
        let (id, q) = match to {
            To::Vector => to_vector(s, cmd, i, quality)?,
            _ => to_pixels(s, cmd, i, to, quality)?,
        };
        out.push(id);
        used = used.min(q);
    }
    s.set_selection(out.clone());
    Ok(json!({"ids": out.iter().map(|i| i.0).collect::<Vec<_>>(), "quality": used}))
}

/// A copy of `doc` where layer `id` is drawn alone in its own coordinates, fully opaque, with only
/// the effects `keep` lets through, and `look` applied to it; and the box it paints there.
fn alone(doc: &Document, id: NodeId, keep: impl Fn(&EffectKind) -> bool, look: impl FnOnce(&mut Node)) -> Option<(Document, Rect)> {
    let parent = doc.node(id)?.parent?;
    let into_page = doc.world_transform(parent).inverse();
    let mut tmp = doc.clone();
    let n = tmp.node_mut(id)?;
    n.transform = into_page;
    n.opacity = 1.0;
    n.blend = BlendMode::Normal;
    n.is_mask = false;
    n.visible = true;
    n.effects.retain(|e| e.visible && keep(&e.kind));
    look(n);
    let b = tmp.world_render_bounds(id)?;
    (b.width().is_finite() && b.height().is_finite() && b.width() > 0.0 && b.height() > 0.0).then_some((tmp, b))
}

/// `quality`, lowered so `b` at it is at most `side` pixels a side.
fn fitted(quality: f64, b: Rect, side: f64) -> f64 {
    quality.min(side / b.width().max(1e-9)).min(side / b.height().max(1e-9)).max(LEAST)
}

/// What the new layer keeps of `n`, the layer it stands in for: where and how it is drawn and what
/// it does.
fn keep(n: &Node, new: &mut Node) {
    (new.opacity, new.blend, new.visible, new.locked) = (n.opacity, n.blend, n.visible, n.locked);
    (new.constraints, new.child_layout) = (n.constraints, n.child_layout.clone());
    (new.is_mask, new.mask_type) = (n.is_mask, n.mask_type);
    new.interactions = n.interactions.clone();
    new.exports = n.exports.clone();
    if layer::is_clipped(&n.plugin_data) {
        layer::set_flag(&mut new.plugin_data, layer::CLIP_KEY, true);
    }
}

/// Puts `new` where layer `id` is, and takes `id` away.
fn replace(s: &mut Session, cmd: &str, id: NodeId, new: Node) -> Result<NodeId> {
    let doc = s.doc_mut()?;
    let parent = doc.get(id)?.parent.ok_or_else(|| bad(cmd, "a page"))?;
    let idx = doc.index_in_parent(id);
    let nid = new.id;
    doc.insert(new, parent, idx.map(|x| x + 1))?;
    doc.remove(id)?;
    Ok(nid)
}

/// Layer `id` made a painting or a picture of its look, at `quality` (or less, to fit).
fn to_pixels(s: &mut Session, cmd: &str, id: NodeId, to: To, quality: f64) -> Result<(NodeId, f64)> {
    let doc = s.doc()?;
    let n = doc.get(id)?.clone();
    let (tmp, b) = alone(doc, id, |k| !backdrop(k), |_| {}).ok_or_else(|| bad(cmd, format!("\"{}\" draws nothing", n.name)))?;
    let side = if to == To::Painting { f64::from(figcraft_paint::raster::MAX_SIDE) } else { PICTURE_SIDE };
    let k = fitted(quality, b, side);
    let pix = figcraft_render::render_area(&tmp, &[id], b, k).ok_or_else(|| bad(cmd, format!("\"{}\" is too large to draw", n.name)))?;
    let (pw, ph) = (pix.width(), pix.height());
    let place = n.transform * Affine::translate((b.x0, b.y0));
    let backdrops: Vec<_> = n.effects.iter().filter(|e| backdrop(&e.kind)).cloned().collect();
    if to == To::Picture {
        let png = figcraft_render::encode_png(&pix).map_err(EngineError::Other)?;
        let docm = s.doc_mut()?;
        let (hash, _, _) = figcraft_format::add_image(docm, png).map_err(|e| EngineError::Other(e.to_string()))?;
        let rid = docm.alloc_id();
        let mut r = Node::new(rid, NodeKind::Rectangle, n.name.clone(), f64::from(pw) / k, f64::from(ph) / k);
        r.transform = place;
        r.fills = vec![Paint::image(hash, figcraft_color::ImageScaleMode::Fill)];
        r.strokes.clear();
        r.effects = backdrops;
        keep(&n, &mut r);
        return Ok((replace(s, cmd, id, r)?, k));
    }
    let mut paint = PaintLayer::new(pw, ph).ok_or_else(|| bad(cmd, format!("\"{}\" is too large for a painting", n.name)))?;
    paint.set_scale(1.0 / k);
    let (sw, sh) = paint.page_size();
    let rid = s.doc_mut()?.alloc_id();
    let mut r = Node::new(rid, NodeKind::Rectangle, n.name.clone(), sw, sh);
    r.transform = place;
    r.fills.clear();
    r.strokes.clear();
    r.effects = backdrops;
    paint.save(&mut r.plugin_data);
    keep(&n, &mut r);
    let rid = replace(s, cmd, id, r)?;
    let raster = Raster::from_premultiplied(pw, ph, pix.data().to_vec()).ok_or_else(|| bad(cmd, "the painting couldn't be made"))?;
    super::paint_layer::write(s, rid, 0, 0, &raster)?;
    Ok((rid, k))
}

/// What of layer `n` is outlined, each a vector of its own: its fill and its stroke, with their
/// paints (and colour style).
fn pieces(n: &Node) -> Vec<(bool, Vec<Paint>)> {
    let mut out = Vec::new();
    if !matches!(n.kind, NodeKind::Line) && n.fills.iter().any(|f| f.visible) {
        out.push((false, n.fills.clone()));
    }
    let weight = n.stroke.weight.is_finite() && n.stroke.weight > 0.0 || n.stroke.sides.is_some_and(|w| w.iter().any(|v| *v > 0.0));
    if weight && n.strokes.iter().any(|f| f.visible) {
        out.push((true, n.strokes.clone()));
    }
    out
}

/// Layer `id`'s outline, torn by its Texture effects, as one vector per piece (fill, stroke).
fn to_vector(s: &mut Session, cmd: &str, id: NodeId, quality: f64) -> Result<(NodeId, f64)> {
    let doc = s.doc()?;
    let n = doc.get(id)?.clone();
    let mut vectors = Vec::new();
    let mut used = quality;
    for (stroke, paints) in pieces(&n) {
        let solid = vec![Paint::solid(Color::BLACK)];
        let doc = s.doc()?;
        let Some((tmp, b)) = alone(
            doc,
            id,
            |k| matches!(k, EffectKind::Texture(_)),
            |t| {
                // Only the piece's shape matters: drawn opaque, so a see-through paint still counts.
                (t.fills, t.strokes) = if stroke { (Vec::new(), solid.clone()) } else { (solid.clone(), Vec::new()) };
                if let NodeKind::Text(text) = &mut t.kind {
                    text.style.fills = None;
                    for run in &mut text.runs {
                        run.style.fills = None;
                    }
                }
            },
        ) else {
            continue;
        };
        let k = fitted(quality, b, f64::from(figcraft_paint::raster::MAX_SIDE));
        used = used.min(k);
        let Some(pix) = figcraft_render::render_area(&tmp, &[id], b, k) else { continue };
        // Pieces smaller than a third of a unit across are dust, left out.
        let min_area = (k / 3.0).powi(2);
        let contours = figcraft_render::trace::alpha_contours(&pix, 127.5, min_area, MAX_POINTS)
            .ok_or_else(|| bad(cmd, format!("\"{}\" is too detailed to outline: flatten it to a painting", n.name)))?;
        let mut path = BezPath::new();
        for c in &contours {
            let mut pts = c.iter().map(|(x, y)| (b.x0 + x / k, b.y0 + y / k));
            let Some(first) = pts.next() else { continue };
            path.move_to(first);
            for p in pts {
                path.line_to(p);
            }
            path.close_path();
        }
        // Smooth curves within a fraction of a pixel of the trace.
        let path = figcraft_geom::simplify_path(&path, (0.6 / k).max(0.02));
        let bb = path.bounding_box();
        if path.elements().is_empty() || !(bb.width() > 0.0 && bb.height() > 0.0) {
            continue;
        }
        let mut local = path.clone();
        local.apply_affine(Affine::translate((-bb.x0, -bb.y0)));
        let mut net = VectorNetwork::from_path(&local);
        for r in &mut net.regions {
            r.winding = WindingRule::EvenOdd;
            // The paints stay where they were on the layer's box.
            r.paint_space = Some(RegionPaintSpace { width: n.width, height: n.height, transform: Affine::translate((-bb.x0, -bb.y0)) });
        }
        let vid = s.doc_mut()?.alloc_id();
        let label = if stroke { "Stroke" } else { "Fill" };
        let mut v = Node::new(vid, NodeKind::Vector { network: net }, label, bb.width(), bb.height());
        v.transform = n.transform * Affine::translate((bb.x0, bb.y0));
        v.fills = paints;
        v.strokes.clear();
        v.styles.fill = if stroke { n.styles.stroke.clone() } else { n.styles.fill.clone() };
        vectors.push(v);
    }
    if vectors.is_empty() {
        return Err(bad(cmd, format!("nothing of \"{}\" is left to outline", n.name)));
    }
    let others: Vec<_> = n.effects.iter().filter(|e| !matches!(e.kind, EffectKind::Texture(_))).cloned().collect();
    if vectors.len() == 1
        && let Some(mut v) = vectors.pop()
    {
        v.name = n.name.clone();
        v.effects = others;
        v.styles.effect = n.styles.effect.clone();
        keep(&n, &mut v);
        return Ok((replace(s, cmd, id, v)?, used));
    }
    // A fill and a stroke: two vectors in a group that stands in for the layer.
    let doc = s.doc_mut()?;
    let parent = doc.get(id)?.parent.ok_or_else(|| bad(cmd, "a page"))?;
    let idx = doc.index_in_parent(id);
    let mut made = Vec::new();
    for (j, v) in vectors.into_iter().enumerate() {
        made.push(v.id);
        doc.insert(v, parent, idx.map(|x| x + 1 + j))?;
    }
    doc.remove(id)?;
    let group = super::find_command("object.group").ok_or_else(|| bad(cmd, "can't group"))?;
    let r = (group.run)(s, &json!({"ids": made.iter().map(|i| i.0).collect::<Vec<_>>(), "name": n.name}))?;
    let gid = id_of(&r["id"]).ok_or_else(|| bad(cmd, "the group wasn't made"))?;
    let g = s.doc_mut()?.get_mut(gid)?;
    g.effects = others;
    g.styles.effect = n.styles.effect.clone();
    keep(&n, g);
    if g.blend == BlendMode::Normal {
        g.blend = BlendMode::PassThrough;
    }
    Ok((gid, used))
}
