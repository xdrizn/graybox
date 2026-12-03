//! Graybox painting (G18): the `paint.*` commands. A paint layer is a layer whose plugin data holds
//! a [`figcraft_paint::PaintLayer`]: its size and, tile by tile, which of the document's images hold
//! its pixels. The renderer draws those pixels in the layer's box.
//!
//! Every change is one undo step and stores only the tiles it touched. Strokes are painted by a
//! [`Rasterizer`] the app hands over ([`set_rasterizer`]): the brush engine runs on the GPU, which
//! the engine crate knows nothing of. Without one (the browser, a headless tool) `paint.stroke`
//! says so; `paint.put` and everything else still work.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use base64::Engine as _;
use figcraft_doc::{Document, NodeId, NodeKind};
use figcraft_paint::stroke::{MAX_SAMPLES, MAX_SIZE};
use figcraft_paint::{PaintLayer, Raster, Rasterizer, Sample, Stroke, TileChange, Tool, layer, raster};
use serde_json::{Value, json};

use super::CommandSpec;
use crate::automation::params::{boolean, color_of, get, num, opt_id, req_id};
use crate::{Result, Session, bad, spec};

// (G18.7: the selection and what is done to the selected pixels)
#[path = "paint_select.rs"]
mod select;
pub use select::{selection, selection_key};
// (G18.8: the vector pencil)
#[path = "paint_pencil.rs"]
pub mod pencil;
// (G18.10: the pencil drawing inside a layer)
#[path = "paint_inside.rs"]
pub mod inside;
// (G18.11: a painting's resolution)
#[path = "paint_resolution.rs"]
pub mod resolution;
// (G20.1: a painting and its lines grow and shrink with what they are drawn inside)
#[path = "paint_stretch.rs"]
pub mod stretch;

// (G20.2: exports keep a painting's pixels)
#[path = "paint_export.rs"]
pub mod export;

// (G20.3: the paintings stacked in one place, as layers)
#[path = "paint_stack.rs"]
pub mod stack;

/// The size a paint layer is made with when none is given.
const DEFAULT_SIDE: u32 = 1024;
/// How far outside the layer a point may be given (pixels); further is brought in.
const MAX_COORD: f64 = 1_000_000.0;

static RASTERIZER: Mutex<Option<Box<dyn Rasterizer>>> = Mutex::new(None);

#[cfg(test)]
thread_local! {
    /// A test's own rasterizer (tests run side by side, each on its thread).
    static TEST_RASTERIZER: std::cell::RefCell<Option<Box<dyn Rasterizer>>> = const { std::cell::RefCell::new(None) };
}

/// Hands the engine what paints strokes (None takes it away). The app does this once as it starts.
pub fn set_rasterizer(rasterizer: Option<Box<dyn Rasterizer>>) {
    if let Ok(mut slot) = RASTERIZER.lock() {
        *slot = rasterizer;
    }
}

/// Hands the tests on this thread a rasterizer of their own.
#[cfg(test)]
pub(crate) fn set_test_rasterizer(rasterizer: Option<Box<dyn Rasterizer>>) {
    TEST_RASTERIZER.with(|slot| *slot.borrow_mut() = rasterizer);
}

/// Runs `f` with the rasterizer; None when there is none.
fn with_rasterizer<T>(f: impl FnOnce(&mut dyn Rasterizer) -> T) -> Option<T> {
    #[cfg(test)]
    {
        TEST_RASTERIZER.with(|slot| slot.borrow_mut().as_mut().map(|r| f(r.as_mut())))
    }
    #[cfg(not(test))]
    {
        let mut slot = RASTERIZER.lock().ok()?;
        Some(f(slot.as_mut()?.as_mut()))
    }
}

pub fn specs() -> Vec<CommandSpec> {
    let mut all = own_specs();
    all.extend(select::specs());
    all.extend(pencil::specs());
    all.extend(stack::specs());
    all
}

fn own_specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "paint.create",
            "New paint layer",
            "{x?, y?, width? (pixels, 1–4096, default 1024), height? (default 1024), scale? (page units a pixel takes, default 1: as large on the page as it has pixels), parent?, index? (where among the parent's layers, default on top), name?, select? (default true)}  a paint layer: pixels to paint with brushes → {id}",
            true,
            create
        ),
        spec!(
            "paint.inside",
            "Paint inside the layer",
            "{id? (default the one selected layer), select? (default true), density? (pixels a page unit, 1/64–64; default enough to be sharp at the zoom the page is shown at, at least 2, one of 1, 2, 4 and 8, as far as a painting's 4096 pixels a side allow)}  a painting to paint inside that layer. In a frame, a group or a section: a new painting on top of what it holds, as large as it (a frame clips it as it clips anything else; a group doesn't). For any other layer (a shape, text, a picture, another painting): a new painting right above it, as large as its box and clipped to it (paint.clip), so the layer keeps its look and the paint shows only on it. A painting that is there already is given instead of a new one → {id, made (false: it was there)}",
            true,
            inside
        ),
        spec!(
            "paint.resolution",
            "Painting resolution",
            "{id? (a paint layer; default the selected one), density (pixels a page unit, 1/64–64: 1, 2, 4, 8 or any number)}  how finely the painting is painted. It stays where it is and as large as it is on the page; the paint that is there is made once more on the new pixels (averaged on fewer, a smooth curve on more) and its selection follows. Refused, with the most it can have, when a side would pass 4096 pixels. One undo step → {id, density, width, height (its pixels now), changed}",
            true,
            resolution::resolution
        ),
        spec!(
            "paint.stroke",
            "Paint a brush stroke",
            "{id, points: [[x, y, pressure?, time?], …] (the layer's pixels; pressure 0–1, default 1; time in milliseconds from the stroke's start, default a steady hand's), brush? (its name in the brush library, default Round Pen), color? (default black), size? (the brush's width in pixels, default 12), opacity? (0–1, default 1), tool? (paint|erase|smudge, default paint; smudge drags the paint that is there), erase? (true: the same as tool erase), pen? (the points carry real pen pressure; default: whether any has one), seed? (the same seed paints the same stroke)}  one undo step → {changed, x, y, width, height (the box it changed)}",
            true,
            stroke
        ),
        spec!(
            "paint.fill",
            "Fill with colour",
            "{id, x, y (a pixel of the layer), color? (default black), tolerance? (0–1, default 0.1: how unlike the pixel's colour the filled area may be)}  pours the colour into the area joined to that pixel, soft edges kept soft; one undo step → {changed, x, y, width, height (the box it changed)}",
            true,
            fill
        ),
        spec!(
            "paint.lock",
            "Alpha lock",
            "{id? (a paint layer; default the selected one), on? (default: the other way round)}  locks the layer's transparency: strokes and fills then change the colour of what is painted and leave what is clear clear → {id, on}",
            true,
            lock
        ),
        spec!(
            "paint.clip",
            "Clip to the layer below",
            "{id? (a layer; default the selected painting, or the one layer selected), on? (default: the other way round)}  a clipping mask: the layer (a painting, a line the pencil drew inside a shape, or any other) shows only where the layer below it does, as much as that layer does; that layer is drawn as usual, and several clipped layers stack on it → {id, on}",
            true,
            clip
        ),
        spec!(
            "paint.put",
            "Put pixels on a paint layer",
            "{id, x, y, width, height, pixels (base64 of width × height × 4 bytes: RGBA, not premultiplied, rows top to bottom)} | {id, patches ([{x, y, width, height, pixels}, …]: several boxes at once)}  replaces the pixels of that box, or of each box in turn (the part on the layer); one undo step → {changed}",
            true,
            put
        ),
        spec!(
            "paint.canvas",
            "Painting size",
            "{id, width?, height? (pixels, 1–4096; default as it is), anchor? (tl|t|tr|l|c|r|bl|b|br: where the painting stays, default tl), offset? ([dx, dy]: or how far the painting moves inside, pixels)}  makes the layer bigger or smaller: pixels are added or cut on its sides and the painting isn't stretched; the same as dragging the layer's sides → {width, height}",
            true,
            canvas
        ),
        spec!(
            "paint.scale",
            "Scale painting",
            "{id, scale? (page units a pixel takes, 1/64–64), width? | height? (or the size on the page it should have)}  makes the whole painting bigger or smaller on the page; it keeps every pixel → {scale, width, height (on the page)}",
            true,
            scale
        ),
        spec!(
            "paint.mode",
            "Paint a layer",
            "{id? (a paint layer; default the selected one), on? (default true)}  opens the paint layer to paint on it, on the canvas (off: back to Design)",
            false,
            mode
        ),
        spec!(
            "paint.brush",
            "Set the brush",
            "{tool? (brush|eraser|smudge|fill|eyedropper, or a selection tool: marquee|ellipse|lasso|wand, or move: Paint mode's tool), brush? (its name in the brush library; \"\": the default one), size? (its width on the page, 1–1000: the same at any resolution of the painting), opacity? (0–1) (brush, size and opacity are the tool's own: the brush, the eraser and the smudge each keep theirs), color?, tolerance? (0–1: how unlike the colour clicked the fill's area may be), eraser? (true: the same as tool eraser; false: tool brush)}  what Paint mode paints with next; only what is given changes → what was set",
            false,
            brush
        ),
        spec!(
            "paint.pen",
            "Set the pen's pressure curve",
            "{curve (0.25–4: how hard the pen has to be pressed. 1 is the tablet's own pressure; below 1 a light hand already gives a strong stroke; above 1 it has to be pressed harder)}  the app's pressure curve, for every brush; kept with the person's settings → what was set",
            false,
            pen
        ),
        spec!(
            "paint.steady",
            "Set how strokes are steadied",
            "{mode? (off | smooth | string), amount? (0.01–1: with `smooth`, how far the brush runs behind the pointer), length? (2–200: with `string`, the string's length on screen)}  the brush follows the pointer steadied: smoothed (it catches up when the stroke ends) or pulled on a string (it stays put while the string is slack). For painted strokes and the vector pencil; kept with the person's settings → what was set",
            false,
            steady
        ),
        spec!(
            "paint.brushes",
            "List the brushes",
            "{search? (only the brushes whose name, or whose set's name, holds these words)}  the brush library, set by set: the sets that come with the app, then the imported ones → {count, sets: [{name, brushes: [the names paint.brush and paint.stroke take]}]}",
            false,
            brushes
        ),
        spec!(
            "paint.brush.import",
            "Import brushes…",
            "{path? (a .brush, .brushset or .abr file; default: the app asks for one)}  adds the file's brushes to the library as a set of their own; the app keeps a copy of the file with the person's settings, so they are there at the next start",
            false,
            brush_import
        ),
        spec!(
            "paint.brush.remove",
            "Remove imported brushes",
            "{file (an imported brush file, by the name the app keeps it under)}  takes that file's brushes out of the library and its copy out of the person's settings; the brushes that come with the app stay",
            false,
            brush_remove
        ),
        spec!(
            "paint.get",
            "Read a paint layer",
            "{id, x?, y?, width?, height? (a box to read; default none), png? (true: the box, or the whole layer, as a base64 PNG), selected? (true, with png: only what is selected, by default the box round the selection)}  → {width, height, scale, tiles (how many hold paint), lock? (true: its transparency is locked), clip? (true: it is clipped to the layer below), selection? [x, y, width, height] (the box round what is selected, when something is), used? [x, y, width, height] (the box round what is painted, with png), png?}",
            false,
            get_layer
        ),
    ]
}

/// Whether layer `id` of `doc` is a paint layer.
pub fn is_paint(doc: &Document, id: NodeId) -> bool {
    doc.node(id).is_some_and(|n| layer::is_paint(&n.plugin_data))
}

/// The paint layer `id` holds.
fn layer_of(cmd: &str, doc: &Document, id: NodeId) -> Result<PaintLayer> {
    let n = doc.node(id).ok_or_else(|| bad(cmd, format!("no layer {}", id.0)))?;
    PaintLayer::load(&n.plugin_data).ok_or_else(|| bad(cmd, format!("layer {} isn't a paint layer (make one with paint.create)", id.0)))
}

/// The stored picture a tile key names.
fn image<'a>(doc: &'a Document) -> impl Fn(&str) -> Option<&'a [u8]> {
    |key| doc.images.get(key).map(|i| i.bytes.as_slice())
}

/// Stores `changes` (tiles of `paint`) among `doc`'s images and records them in `paint`.
fn store(cmd: &str, doc: &mut Document, paint: &mut PaintLayer, changes: Vec<TileChange>) -> Result<()> {
    for c in changes {
        let key = match c.png {
            Some(png) => Some(figcraft_format::add_image(doc, png).map_err(|e| bad(cmd, format!("a tile couldn't be stored: {e}")))?.0),
            None => None,
        };
        paint.set_tile(c.column, c.row, key);
    }
    Ok(())
}

/// Lets go of the pictures among `were` that nothing in `doc` shows any more (undo brings back the
/// document that had them).
fn let_go(doc: &mut Document, were: BTreeSet<String>) {
    if were.is_empty() {
        return;
    }
    let shown = figcraft_doc::used_images(doc);
    for key in were {
        if !shown.contains(&key) {
            doc.images.remove(&key);
        }
    }
}

/// `doc` with every painting as one picture filling its layer, for what draws layers without the
/// renderer (SVG, PDF and the other vector exports know image fills, not paint tiles), and every
/// other layer clipped to the one below it (a line drawn inside a shape, G18.10) in a group with
/// that layer as its mask. None when the document has nothing painted and nothing clipped.
pub fn flattened(doc: &Document) -> Option<Document> {
    flattened_for(doc, &[]).map(|(flat, _)| flat)
}

/// [`flattened`] for an export of the layers `ids`, and those layers in it: a clipped layer among
/// them is exported as its group (with its mask).
pub fn flattened_for(doc: &Document, ids: &[NodeId]) -> Option<(Document, Vec<NodeId>)> {
    let painted: Vec<(NodeId, PaintLayer)> =
        doc.nodes().filter_map(|n| PaintLayer::load(&n.plugin_data).filter(|l| !l.is_clear()).map(|l| (n.id, l))).collect();
    let clipped = inside::any(doc);
    if painted.is_empty() && !clipped {
        return None;
    }
    let mut flat = doc.clone();
    for (id, paint) in painted {
        let Some(mut pixels) = paint.pixels(image(doc)) else { continue };
        // a painting clipped to the layer below goes out as what shows of it
        if let Some(cover) = figcraft_render::paint_layer::clip_coverage(doc, id) {
            let Some(shown) = pixels.covered(&cover) else { continue };
            pixels = shown;
        }
        let Some(png) = pixels.to_png() else { continue };
        let Ok((hash, _, _)) = figcraft_format::add_image(&mut flat, png) else { continue };
        let Some(n) = flat.node_mut(id) else { continue };
        n.fills.push(figcraft_color::Paint::image(hash, figcraft_color::ImageScaleMode::Fill));
        // (it is a plain layer with a picture now: flattening it again adds nothing)
        n.plugin_data.remove(layer::KEY);
        n.plugin_data.remove(layer::CLIP_KEY);
        n.plugin_data.remove(layer::LOCK_KEY);
        n.plugin_data.remove(figcraft_paint::select::KEY);
    }
    let ids = if clipped { inside::grouped(doc, &mut flat, ids) } else { ids.to_vec() };
    Some((flat, ids))
}

/// Adds the pictures layer `n`'s painting is kept in to `images` (what a copy takes to another file).
pub(crate) fn copy_tiles(doc: &Document, n: &figcraft_doc::Node, images: &mut std::collections::BTreeMap<String, figcraft_doc::ImageData>) {
    let mut keys = BTreeSet::new();
    figcraft_doc::paint_tiles::tiles(n, &mut keys);
    for key in keys {
        if let Some(d) = doc.images.get(&key) {
            images.insert(key, d.clone());
        }
    }
}

/// Whether layer `id` is an instance or inside one (its painting is its main component's).
fn in_instance(doc: &Document, id: NodeId) -> bool {
    let mut at = doc.node(id);
    while let Some(n) = at {
        if matches!(n.kind, NodeKind::Instance { .. }) {
            return true;
        }
        at = n.parent.and_then(|p| doc.node(p));
    }
    false
}

/// Moves the sides of paint layer `id`'s painting ([`PaintLayer::resized`]) and stores what that
/// changes; the layer's own box is the caller's to set. The painting as it is now.
fn resize(cmd: &str, doc: &mut Document, id: NodeId, paint: &PaintLayer, left: i64, top: i64, width: u32, height: u32) -> Result<PaintLayer> {
    let (mut next, changes) = paint
        .resized(left, top, width, height, image(doc))
        .ok_or_else(|| bad(cmd, format!("a paint layer is 1 to {} pixels wide and high", raster::MAX_SIDE)))?;
    let were: BTreeSet<String> = paint.keys().map(str::to_string).collect();
    store(cmd, doc, &mut next, changes)?;
    next.save(&mut doc.get_mut(id)?.plugin_data);
    let now: BTreeSet<String> = next.keys().map(str::to_string).collect();
    let_go(doc, were.difference(&now).cloned().collect());
    // (its selection stays where it was on the painting)
    select::resized(doc, id, paint, left, top, width, height);
    Ok(next)
}

/// The paintings clipped to each child of `parent`: for a layer, those over it up to the next
/// layer that isn't clipped itself (as [`figcraft_doc::paint_tiles::clip`] has it).
fn clipped_to(doc: &Document, parent: NodeId) -> BTreeMap<NodeId, Vec<NodeId>> {
    let mut out: BTreeMap<NodeId, Vec<NodeId>> = BTreeMap::new();
    let Some(p) = doc.node(parent) else { return out };
    let mut below = None;
    for id in p.paint_order() {
        match doc.node(id) {
            Some(n) if layer::is_clipped(&n.plugin_data) => {
                if let Some(base) = below {
                    out.entry(base).or_default().push(id);
                }
            }
            Some(_) => below = Some(id),
            None => {}
        }
    }
    out
}

/// The layer a press that reached `hit` is for. A painting clipped to a layer that is selected
/// (the painting itself is not) gives that layer: its painting covers it, and the press is meant
/// to drag the layer, which the painting then follows ([`follow`]). Anything else is itself: with
/// its layer not selected, a painting is picked and dragged alone, inside what it is clipped to.
pub(crate) fn base_when_selected(doc: &Document, hit: NodeId, sel: &[NodeId]) -> NodeId {
    if sel.contains(&hit) {
        return hit;
    }
    match doc.node(hit).map(|n| figcraft_doc::paint_tiles::clip(doc, n)) {
        Some(figcraft_doc::paint_tiles::Clip::By(base)) if sel.contains(&base) => base,
        _ => hit,
    }
}

/// A painting made inside a layer that isn't a frame or a group (G18.6) is a layer of its own
/// right over it, clipped to it. When an edit moves or turns that layer, or puts it in another
/// parent, the paintings clipped to it go with it: they stay where they were over the layer
/// (G18.9), and when it is made larger or smaller they are too, the same way (G20.1,
/// [`stretch`]). A painting the same edit moved itself is not followed (both dragged together:
/// each already went); one it resized with its layer is stretched as resized, not cut. Called as an
/// edit is settled, before its layout ([`crate::derived::normalize`]); what it moves is added to
/// `touched`.
pub(crate) fn follow(doc: &mut Document, before: &Document, touched: &mut BTreeSet<NodeId>) {
    // (the clipped paintings of a parent, as they were: found once a parent, and only for one
    // with a child that moved)
    let mut riders: BTreeMap<NodeId, BTreeMap<NodeId, Vec<NodeId>>> = BTreeMap::new();
    let bases: Vec<NodeId> = touched.iter().copied().collect();
    for base in bases {
        let (Some(now), Some(was)) = (doc.node(base), before.node(base)) else { continue };
        let reparented = now.parent != was.parent;
        let carried = now.width == was.width && now.height == was.height;
        if !(reparented || now.transform != was.transform || !carried) || layer::is_clipped(&was.plugin_data) {
            continue;
        }
        let (Some(old_parent), Some(new_parent)) = (was.parent, now.parent) else { continue };
        let Some(mine) = riders.entry(old_parent).or_insert_with(|| clipped_to(before, old_parent)).get(&base).cloned() else { continue };
        let map = if carried { None } else { stretch::change(doc, before, base) };
        let (base_was, base_now) = (was.transform, now.transform);
        let (from, to) = (before.world_transform(base), doc.world_transform(base));
        let stacked = doc.node(new_parent).is_some_and(|p| p.layout.as_ref().is_none_or(|l| !l.reverse_z));
        for (i, id) in mine.into_iter().enumerate() {
            let (Some(n), Some(b)) = (doc.node(id), before.node(id)) else { continue };
            // (with its layer resized, where it goes is the layer's to say, whatever its own
            // constraints did)
            if n.parent != b.parent || (n.transform != b.transform && map.is_none()) {
                continue;
            }
            let (rode, world) = (b.transform, before.world_transform(id));
            if reparented {
                // (it keeps its place on the page; a parent that can't take it leaves it where it is)
                let at = doc.index_in_parent(base).filter(|_| stacked).map(|at| at + 1 + i);
                if doc.reparent(id, new_parent, at).is_err() {
                    continue;
                }
            }
            if !carried {
                if let Some((target, w, h)) = map.and_then(|m| stretch::target(doc, before, id, m)) {
                    stretch::ride(doc, id, target, w, h);
                }
                continue;
            }
            // In the same parent the layer's own change is the painting's (a move is then exact);
            // in another, the change on the page.
            let local = if reparented {
                if from.determinant().abs() < 1e-12 {
                    continue;
                }
                doc.world_transform(new_parent).inverse() * to * from.inverse() * world
            } else {
                if base_was.determinant().abs() < 1e-12 {
                    continue;
                }
                base_now * base_was.inverse() * rode
            };
            if local.as_coeffs().iter().all(|c| c.is_finite())
                && let Some(n) = doc.node_mut(id)
            {
                n.transform = local;
            }
        }
    }
    stretch::scaled_by_frames(doc, before, touched);
    touched.extend(doc.take_dirty());
    // (made on their new pixels now, or when a drag ends)
    stretch::bake_these(doc, touched.iter().copied().collect::<Vec<_>>());
    touched.extend(doc.take_dirty());
}

/// A paint layer whose box was made bigger or smaller gains or loses pixels there: its painting is
/// never stretched, and stays where it is on the page (G18.1). Called after every edit, with the
/// layers it touched ([`crate::derived::normalize`]).
pub(crate) fn settle(doc: &mut Document, before: &Document, touched: &BTreeSet<NodeId>) {
    for &id in touched {
        let Some(n) = doc.node(id).filter(|n| layer::is_paint(&n.plugin_data)) else { continue };
        let Some(paint) = PaintLayer::load(&n.plugin_data) else { continue };
        if in_instance(doc, id) {
            continue;
        }
        let s = paint.scale();
        let pixels = |units: f64| if units.is_finite() { (units / s).round().clamp(1.0, f64::from(raster::MAX_SIDE)) as u32 } else { 1 };
        let (w, h) = (pixels(n.width), pixels(n.height));
        // Where the box's top left was, in the box as it is now: a side that moved while the size
        // changed took or gave pixels there; a layer that only moved keeps all of them.
        let was = before.node(id).filter(|b| b.parent == n.parent && n.transform.determinant().abs() > 1e-12).map(|b| {
            let p = n.transform.inverse() * (b.transform * figcraft_geom::Point::new(0.0, 0.0));
            let moved = |at: f64, grew: bool| if grew && at.is_finite() { -(at / s).round().clamp(-1e7, 1e7) as i64 } else { 0 };
            (moved(p.x, w != paint.width), moved(p.y, h != paint.height))
        });
        let (left, top) = was.unwrap_or((0, 0));
        if (w, h, left, top) == (paint.width, paint.height, 0, 0) {
            continue;
        }
        // (a size it can't take leaves it as it was: the renderer then shows what there is)
        let _ = resize("paint.canvas", doc, id, &paint, left, top, w, h);
    }
    // (G20.5: a painting named by the size it no longer has is named again)
    stack::rename_resized(doc, touched.iter().copied());
}

/// Makes the pixels at `x`, `y` of paint layer `id` those of `patch`: stores the tiles that change
/// and lets go of the pictures no layer shows any more (undo brings back the document that had
/// them). Whether anything changed; when nothing does the document is left untouched, so there is
/// no undo step.
pub fn write(s: &mut Session, id: NodeId, x: i64, y: i64, patch: &Raster) -> Result<bool> {
    let cmd = "paint.put";
    let (mut paint, changes) = {
        let doc = s.doc()?;
        let paint = layer_of(cmd, doc, id)?;
        let changes = paint.changes(x, y, patch, image(doc));
        (paint, changes)
    };
    if changes.is_empty() {
        return Ok(false);
    }
    let doc = s.doc_mut()?;
    let were: BTreeSet<String> = paint.keys().map(str::to_string).collect();
    store(cmd, doc, &mut paint, changes)?;
    paint.save(&mut doc.get_mut(id)?.plugin_data);
    let now: BTreeSet<String> = paint.keys().map(str::to_string).collect();
    let_go(doc, were.difference(&now).cloned().collect());
    Ok(true)
}

fn create(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.create";
    let side = |key: &str| -> Result<u32> {
        match get(p, key) {
            None | Some(Value::Null) => Ok(DEFAULT_SIDE),
            Some(v) => v
                .as_f64()
                .filter(|f| f.is_finite() && *f >= 1.0 && *f <= f64::from(raster::MAX_SIDE))
                .map(|f| f.round() as u32)
                .ok_or_else(|| bad(cmd, format!("`{key}` must be a whole number of pixels from 1 to {}", raster::MAX_SIDE))),
        }
    };
    let (w, h) = (side("width")?, side("height")?);
    let mut paint = PaintLayer::new(w, h).ok_or_else(|| bad(cmd, "that size can't be made"))?;
    if let Some(scale) = scale_of(cmd, p, "scale")? {
        paint.set_scale(scale);
    }
    let (pw, ph) = paint.page_size();
    let parent = opt_id(cmd, p, "parent")?;
    let name = match get(p, "name").and_then(Value::as_str) {
        Some(name) => name.to_string(),
        None => stack::new_name(s.doc()?),
    };
    let mut params = json!({
        "type": "rectangle",
        "x": num(p, "x").filter(|f| f.is_finite()).unwrap_or(0.0).round(),
        "y": num(p, "y").filter(|f| f.is_finite()).unwrap_or(0.0).round(),
        "width": pw,
        "height": ph,
        "name": name,
        "select": boolean(p, "select").unwrap_or(true),
    });
    if let (Some(parent), Some(o)) = (parent, params.as_object_mut()) {
        o.insert("parent".into(), json!(parent.0));
    }
    if let (Some(index), Some(o)) = (get(p, "index").filter(|v| !v.is_null()), params.as_object_mut()) {
        o.insert("index".into(), index.clone());
    }
    let made = super::find_command("node.create").ok_or_else(|| bad(cmd, "can't make layers"))?;
    let r = (made.run)(s, &params)?;
    let id = crate::automation::params::id(&r, "id").ok_or_else(|| bad(cmd, "the layer wasn't made"))?;
    let n = s.doc_mut()?.get_mut(id)?;
    n.fills.clear();
    n.strokes.clear();
    paint.save(&mut n.plugin_data);
    Ok(json!({"id": id.0}))
}

fn inside(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.inside";
    let target = match opt_id(cmd, p, "id")? {
        Some(id) => id,
        None => match s.selection().as_slice() {
            [one] => *one,
            _ => return Err(bad(cmd, "select one layer to paint inside, or give its `id`")),
        },
    };
    let select = boolean(p, "select").unwrap_or(true);
    let asked = resolution::asked(cmd, p)?;
    let zoom = s.ds()?.view.zoom;
    let doc = s.doc()?;
    let n = doc.get(target)?;
    let parent = n.parent.filter(|_| !n.is_page()).ok_or_else(|| bad(cmd, "a page isn't painted inside: paint.create makes a painting on it"))?;
    if in_instance(doc, parent) {
        return Err(bad(cmd, "this layer belongs to a component: paint inside its main component"));
    }
    // A frame, a group or a section holds the painting; any other layer has it right above,
    // clipped to it.
    let holds = n.kind.is_container() && !matches!(n.kind, NodeKind::BooleanOp { .. } | NodeKind::Instance { .. } | NodeKind::ComponentSet { .. });
    let painting = |id: &NodeId| doc.node(*id).is_some_and(|k| layer::is_paint(&k.plugin_data) && !matches!(k.kind, NodeKind::Instance { .. }));
    let there = if holds {
        n.paint_order().next_back().filter(painting)
    } else {
        let above = doc.get(parent)?.paint_order().rev().take_while(|id| *id != target);
        let clipped_to_it =
            |id: &NodeId| doc.node(*id).is_some_and(|k| figcraft_doc::paint_tiles::clip(doc, k) == figcraft_doc::paint_tiles::Clip::By(target));
        above.filter(painting).find(clipped_to_it)
    };
    if let Some(id) = there {
        if select {
            s.set_selection(vec![id]);
        }
        return Ok(json!({"id": id.0, "made": false}));
    }
    // The box it covers, in the space of the layer that will hold it.
    let (holder, area, index) = if holds {
        (target, figcraft_geom::Rect::new(0.0, 0.0, n.width, n.height), None)
    } else {
        (parent, figcraft_geom::transform_rect_bbox(n.transform, n.local_rect()), doc.index_in_parent(target).map(|i| i + 1))
    };
    if !(area.x0.is_finite() && area.y0.is_finite() && area.width().is_finite() && area.height().is_finite()) {
        return Err(bad(cmd, "this layer has no box to paint in"));
    }
    // Enough pixels to be sharp at the zoom it is made at, or as many as asked for (G18.11);
    // fewer than page units only for a layer larger than a painting can be.
    let most = f64::from(raster::MAX_SIDE);
    let density = match asked {
        Some(d) if resolution::sized(area.width(), area.height(), d).is_none() => {
            return Err(resolution::too_many(cmd, area.width(), area.height(), d));
        }
        Some(d) => d,
        None => resolution::fitting(zoom, area.width(), area.height()),
    };
    let scale = (1.0 / density).clamp(layer::MIN_SCALE, layer::MAX_SCALE);
    let pixels = |units: f64| ((units / scale) - 1e-6).ceil().clamp(1.0, most);
    let mut params = json!({"width": pixels(area.width()), "height": pixels(area.height()), "scale": scale, "parent": holder.0, "select": select});
    if let (Some(index), Some(o)) = (index, params.as_object_mut()) {
        o.insert("index".into(), json!(index));
    }
    let made = create(s, &params)?;
    let id = crate::automation::params::id(&made, "id").ok_or_else(|| bad(cmd, "the painting wasn't made"))?;
    let doc = s.doc_mut()?;
    // (an auto layout doesn't flow it: it stays over what it paints)
    let flows = doc.node(holder).is_some_and(|h| h.layout.is_some());
    let made = doc.get_mut(id)?;
    made.transform = figcraft_geom::Affine::translate((area.x0, area.y0));
    made.child_layout.absolute = flows;
    if !holds {
        layer::set_flag(&mut made.plugin_data, layer::CLIP_KEY, true);
    }
    Ok(json!({"id": id.0, "made": true}))
}

/// `key` as page units a pixel takes.
fn scale_of(cmd: &str, p: &Value, key: &str) -> Result<Option<f64>> {
    match get(p, key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_f64()
            .filter(|f| f.is_finite() && (layer::MIN_SCALE..=layer::MAX_SCALE).contains(f))
            .map(Some)
            .ok_or_else(|| bad(cmd, format!("`{key}` must be a number from 1/64 to 64 (page units a pixel takes)"))),
    }
}

/// How far the painting moves inside a layer going from `old` to `new` pixels along one axis, for
/// an anchor's place on it (0: its start stays, 1: its middle, 2: its end).
fn anchored(place: u8, old: u32, new: u32) -> i64 {
    let grown = i64::from(new) - i64::from(old);
    match place {
        0 => 0,
        1 => grown.div_euclid(2),
        _ => grown,
    }
}

fn canvas(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.canvas";
    let id = req_id(cmd, p, "id")?;
    let paint = layer_of(cmd, s.doc()?, id)?;
    if in_instance(s.doc()?, id) {
        return Err(bad(cmd, "this painting belongs to a component: change its size there"));
    }
    let most = f64::from(raster::MAX_SIDE);
    let side = |key: &str, now: u32| -> Result<u32> { Ok(whole(cmd, p, key, 1.0, most)?.map_or(now, |v| v as u32)) };
    let (w, h) = (side("width", paint.width)?, side("height", paint.height)?);
    // how far the painting moves inside the layer, right and down
    let (dx, dy) = match get(p, "offset") {
        None | Some(Value::Null) => {
            let (ax, ay) = match get(p, "anchor").map(|v| v.as_str().unwrap_or("?")) {
                None | Some("tl") => (0, 0),
                Some("t") => (1, 0),
                Some("tr") => (2, 0),
                Some("l") => (0, 1),
                Some("c") => (1, 1),
                Some("r") => (2, 1),
                Some("bl") => (0, 2),
                Some("b") => (1, 2),
                Some("br") => (2, 2),
                Some(_) => return Err(bad(cmd, "`anchor` must be one of tl, t, tr, l, c, r, bl, b, br")),
            };
            (anchored(ax, paint.width, w), anchored(ay, paint.height, h))
        }
        Some(v) => {
            let part = |i: usize| v.get(i).and_then(Value::as_f64).filter(|f| f.is_finite() && f.abs() <= 2.0 * most).map(|f| f.round() as i64);
            part(0)
                .zip(part(1))
                .filter(|_| v.as_array().is_some_and(|a| a.len() == 2))
                .ok_or_else(|| bad(cmd, "`offset` must be [dx, dy] in pixels"))?
        }
    };
    if (w, h, dx, dy) == (paint.width, paint.height, 0, 0) {
        return Ok(json!({"width": w, "height": h}));
    }
    let doc = s.doc_mut()?;
    let next = resize(cmd, doc, id, &paint, -dx, -dy, w, h)?;
    // the box follows, and the painting stays where it is on the page
    let (pw, ph) = next.page_size();
    figcraft_layout::set_size(doc, id, pw, ph);
    let by = (-(dx as f64) * next.scale(), -(dy as f64) * next.scale());
    doc.get_mut(id)?.transform *= figcraft_geom::kurbo::Affine::translate(by);
    Ok(json!({"width": w, "height": h}))
}

fn scale(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.scale";
    let id = req_id(cmd, p, "id")?;
    let mut paint = layer_of(cmd, s.doc()?, id)?;
    if in_instance(s.doc()?, id) {
        return Err(bad(cmd, "this painting belongs to a component: scale it there"));
    }
    let on_page = |key: &str, pixels: u32| -> Result<Option<f64>> {
        match get(p, key) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => v
                .as_f64()
                .filter(|f| f.is_finite() && *f > 0.0)
                .map(|f| Some(f / f64::from(pixels.max(1))))
                .ok_or_else(|| bad(cmd, format!("`{key}` must be a size on the page, above 0"))),
        }
    };
    let to = match scale_of(cmd, p, "scale")? {
        Some(v) => v,
        None => on_page("width", paint.width)?
            .or(on_page("height", paint.height)?)
            .ok_or_else(|| bad(cmd, "give `scale`, or the `width` or `height` the painting should have on the page"))?,
    };
    paint.set_scale(to);
    let (pw, ph) = paint.page_size();
    let doc = s.doc_mut()?;
    paint.save(&mut doc.get_mut(id)?.plugin_data);
    figcraft_layout::set_size(doc, id, pw, ph);
    Ok(json!({"scale": paint.scale(), "width": pw, "height": ph}))
}

fn mode(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.mode";
    if !boolean(p, "on").unwrap_or(true) {
        s.request_ui("paint.mode", json!({"on": false}));
        return Ok(json!({"on": false}));
    }
    let asked = opt_id(cmd, p, "id")?;
    let id = asked.or_else(|| s.selection().first().copied());
    match id.filter(|id| s.doc().is_ok_and(|d| is_paint(d, *id))) {
        Some(id) => s.request_ui("paint.mode", json!({"id": id.0, "on": true})),
        None if asked.is_some() => return Err(bad(cmd, "that layer isn't a paint layer (make one with paint.create)")),
        // no paint layer selected: the app goes on to make a new painting
        None => s.request_ui("paint.mode", json!({"on": true})),
    }
    Ok(json!({"on": true}))
}

/// Paint mode's tools, as `paint.brush` names them.
pub const TOOLS: [&str; 10] = ["brush", "eraser", "smudge", "fill", "eyedropper", "marquee", "ellipse", "lasso", "wand", "move"];

fn brush(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.brush";
    let mut set = serde_json::Map::new();
    // (the tool first: the app sets the brush, size and opacity given with it on that tool)
    match (get(p, "tool"), get(p, "eraser")) {
        (None | Some(Value::Null), None | Some(Value::Null)) => {}
        (Some(Value::String(t)), _) if TOOLS.contains(&t.as_str()) => {
            set.insert("tool".into(), json!(t));
        }
        (Some(v), _) if !v.is_null() => {
            return Err(bad(cmd, "`tool` must be brush, eraser, smudge, fill, eyedropper, marquee, ellipse, lasso, wand or move"));
        }
        (_, Some(Value::Bool(on))) => {
            set.insert("tool".into(), json!(if *on { "eraser" } else { "brush" }));
        }
        _ => return Err(bad(cmd, "`eraser` must be true or false")),
    }
    match get(p, "brush") {
        None | Some(Value::Null) => {}
        Some(Value::String(name)) if name.chars().count() <= 200 => {
            // (with a brush renderer here, the name must be one of its brushes)
            let known = with_rasterizer(|r| r.brushes()).is_none_or(|all| name.is_empty() || all.iter().any(|b| b == name));
            if !known {
                return Err(bad(cmd, format!("there is no brush called \"{name}\"")));
            }
            set.insert("brush".into(), json!(name));
        }
        Some(_) => return Err(bad(cmd, "`brush` must be a brush's name")),
    }
    for (key, least, most) in [("size", 1.0, 1000.0), ("opacity", 0.0, 1.0), ("tolerance", 0.0, 1.0)] {
        match get(p, key) {
            None | Some(Value::Null) => {}
            Some(v) => {
                let n = v.as_f64().filter(|f| f.is_finite() && *f >= least && *f <= most);
                set.insert(key.into(), json!(n.ok_or_else(|| bad(cmd, format!("`{key}` must be a number from {least} to {most}")))?));
            }
        }
    }
    if let Some(v) = get(p, "color").filter(|v| !v.is_null()) {
        let c = color_of(v).ok_or_else(|| bad(cmd, "`color` must be a colour"))?;
        let byte = |v: f32| if v.is_finite() { (v.clamp(0.0, 1.0) * 255.0).round() as u8 } else { 0 };
        set.insert("color".into(), json!([byte(c.r), byte(c.g), byte(c.b)]));
    }
    s.request_ui("paint.brush", Value::Object(set.clone()));
    Ok(Value::Object(set))
}

fn pen(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.pen";
    let curve = get(p, "curve").and_then(Value::as_f64).filter(|c| c.is_finite() && (0.25..=4.0).contains(c));
    let curve = curve.ok_or_else(|| bad(cmd, "`curve` must be a number from 0.25 to 4"))?;
    let set = json!({"curve": curve});
    s.request_ui("paint.pen", set.clone());
    Ok(set)
}

fn steady(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.steady";
    let mut set = serde_json::Map::new();
    match get(p, "mode") {
        None => {}
        Some(Value::String(mode)) if ["off", "smooth", "string"].contains(&mode.as_str()) => {
            set.insert("mode".to_string(), json!(mode));
        }
        Some(_) => return Err(bad(cmd, "`mode` must be off, smooth or string")),
    }
    for (name, least, most) in [("amount", 0.01, 1.0), ("length", 2.0, 200.0)] {
        match get(p, name) {
            None => {}
            Some(v) => {
                let v = v.as_f64().filter(|v| v.is_finite() && (least..=most).contains(v));
                let v = v.ok_or_else(|| bad(cmd, format!("`{name}` must be a number from {least} to {most}")))?;
                set.insert(name.to_string(), json!(v));
            }
        }
    }
    if set.is_empty() {
        return Err(bad(cmd, "give `mode`, `amount` or `length`"));
    }
    let set = Value::Object(set);
    s.request_ui("paint.steady", set.clone());
    Ok(set)
}

/// The file endings `paint.brush.import` takes.
pub const BRUSH_FILES: [&str; 3] = ["brush", "brushset", "abr"];
/// The longest path or file name the brush commands take.
const MAX_BRUSH_PATH: usize = 2048;

fn brushes(_: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.brushes";
    let search = match get(p, "search") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(words)) if words.chars().count() <= 200 => words.trim().to_lowercase(),
        Some(_) => return Err(bad(cmd, "`search` must be a few words")),
    };
    let sets = with_rasterizer(|r| r.brush_sets()).ok_or_else(|| bad(cmd, NO_RENDERER))?;
    let mut count = 0;
    let mut out = Vec::new();
    for (name, brushes) in sets {
        let whole = search.is_empty() || name.to_lowercase().contains(&search);
        let brushes: Vec<String> = brushes.into_iter().filter(|b| whole || b.to_lowercase().contains(&search)).collect();
        if brushes.is_empty() {
            continue;
        }
        count += brushes.len();
        out.push(json!({"name": name, "brushes": brushes}));
    }
    Ok(json!({"count": count, "sets": out}))
}

fn brush_import(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.brush.import";
    let mut asked = serde_json::Map::new();
    match get(p, "path") {
        None | Some(Value::Null) => {}
        Some(Value::String(path)) if !path.is_empty() && path.len() <= MAX_BRUSH_PATH => {
            let known = path.rsplit_once('.').is_some_and(|(_, end)| BRUSH_FILES.iter().any(|e| e.eq_ignore_ascii_case(end)));
            if !known {
                return Err(bad(cmd, "`path` must be a .brush, .brushset or .abr file"));
            }
            asked.insert("path".into(), json!(path));
        }
        Some(_) => return Err(bad(cmd, "`path` must be a brush file's path")),
    }
    s.request_ui("paint.brush.import", Value::Object(asked));
    Ok(json!({"asked": true}))
}

fn brush_remove(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.brush.remove";
    let file = match get(p, "file") {
        // (a file of the app's folder of imported brushes, never a path)
        Some(Value::String(file))
            if !file.is_empty() && file.len() <= MAX_BRUSH_PATH && !file.contains(['/', '\\']) && file != "." && file != ".." =>
        {
            file.clone()
        }
        _ => return Err(bad(cmd, "`file` must be an imported brush file's name (paint.brushes lists the sets)")),
    };
    s.request_ui("paint.brush.remove", json!({"file": file}));
    Ok(json!({"asked": true}))
}

/// How fast the hand is taken to move when the points come without times, in pixels a millisecond:
/// an unhurried stroke, so a brush that thins with speed draws at its usual width.
const STEADY_SPEED: f64 = 0.4;

/// One `[x, y, pressure?, time?]` of `paint.stroke`'s points: the sample, whether it gave a
/// pressure, and its time when it gave one.
fn sample_of(v: &Value) -> Option<(Sample, bool, Option<f64>)> {
    let a = v.as_array()?;
    let coord = |i: usize| a.get(i)?.as_f64().filter(|f| f.is_finite()).map(|f| f.clamp(-MAX_COORD, MAX_COORD) as f32);
    let optional = |i: usize, most: f64| match a.get(i) {
        None | Some(Value::Null) => Some(None),
        Some(v) => v.as_f64().filter(|f| f.is_finite()).map(|f| Some(f.clamp(0.0, most))),
    };
    let (pressure, time) = (optional(2, 1.0)?, optional(3, 86_400_000.0)?);
    let sample = Sample { x: coord(0)?, y: coord(1)?, pressure: pressure.unwrap_or(1.0) as f32, tilt: 0.0, azimuth: 0.0, time_ms: 0.0 };
    Some((sample, pressure.is_some(), time))
}

/// Gives every sample its time: its own where the point gave one later than the sample before,
/// else the time a steady hand would reach it ([`STEADY_SPEED`]).
fn clocked(points: Vec<(Sample, bool, Option<f64>)>) -> Vec<Sample> {
    let mut out: Vec<Sample> = Vec::with_capacity(points.len());
    for (mut sample, _, time) in points {
        sample.time_ms = match out.last() {
            None => time.unwrap_or(0.0),
            Some(last) => {
                let moved = f64::from((sample.x - last.x).hypot(sample.y - last.y));
                let steady = last.time_ms + (moved / STEADY_SPEED).clamp(1.0, 10_000.0);
                time.filter(|t| *t > last.time_ms).unwrap_or(steady)
            }
        };
        out.push(sample);
    }
    out
}

fn stroke(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.stroke";
    let id = req_id(cmd, p, "id")?;
    let paint = layer_of(cmd, s.doc()?, id)?;
    let points = match get(p, "points") {
        Some(Value::Array(a)) if !a.is_empty() => a
            .iter()
            .take(MAX_SAMPLES)
            .map(sample_of)
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| bad(cmd, "`points` must be [[x, y, pressure?, time?], …]"))?,
        _ => return Err(bad(cmd, "`points` must be [[x, y, pressure?, time?], …] with at least one point")),
    };
    let unit = |key: &str, default: f32, least: f32, most: f32| -> Result<f32> {
        match get(p, key) {
            None | Some(Value::Null) => Ok(default),
            Some(v) => v
                .as_f64()
                .filter(|f| f.is_finite() && *f >= f64::from(least) && *f <= f64::from(most))
                .map(|f| f as f32)
                .ok_or_else(|| bad(cmd, format!("`{key}` must be a number from {least} to {most}"))),
        }
    };
    let color = match get(p, "color") {
        None | Some(Value::Null) => [0.0; 3],
        Some(v) => {
            let c = color_of(v).ok_or_else(|| bad(cmd, "`color` must be a colour"))?;
            [c.r, c.g, c.b].map(|v| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 })
        }
    };
    let brush = match get(p, "brush") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(name)) if name.chars().count() <= 200 => name.clone(),
        Some(_) => return Err(bad(cmd, "`brush` must be a brush's name")),
    };
    let seed = match get(p, "seed") {
        None | Some(Value::Null) => 1,
        Some(v) => v
            .as_f64()
            .filter(|f| f.is_finite() && *f >= 0.0)
            .map(|f| f.min(f64::from(u32::MAX)) as u32)
            .ok_or_else(|| bad(cmd, "`seed` must be a whole number"))?,
    };
    let stroke = Stroke {
        brush,
        tool: match get(p, "tool") {
            None | Some(Value::Null) if boolean(p, "erase").unwrap_or(false) => Tool::Erase,
            None | Some(Value::Null) => Tool::Paint,
            Some(Value::String(t)) if t == "paint" => Tool::Paint,
            Some(Value::String(t)) if t == "erase" => Tool::Erase,
            Some(Value::String(t)) if t == "smudge" => Tool::Smudge,
            Some(_) => return Err(bad(cmd, "`tool` must be paint, erase or smudge")),
        },
        color,
        size: unit("size", 12.0, 0.5, MAX_SIZE)?,
        opacity: unit("opacity", 1.0, 0.0, 1.0)?,
        pen: boolean(p, "pen").unwrap_or_else(|| points.iter().any(|(_, pressed, _)| *pressed)),
        lock: locked(s.doc()?, id),
        seed,
        samples: clocked(points),
    };
    let pixels = paint.pixels(image(s.doc()?)).ok_or_else(|| bad(cmd, "the layer's pixels couldn't be read"))?;
    let painted = with_rasterizer(|r| r.stroke(&pixels, &stroke))
        .ok_or_else(|| bad(cmd, "brush strokes are painted on the GPU, by the desktop app: there is no brush renderer here (paint.put stores pixels painted elsewhere)"))?
        .map_err(|why| bad(cmd, why))?;
    // (with a selection, only what is selected changes)
    let Some(patch) = painted.and_then(|patch| select::confined(s.doc().ok()?, id, &pixels, patch)) else { return Ok(json!({"changed": false})) };
    let changed = write(s, id, i64::from(patch.x), i64::from(patch.y), &patch.raster)?;
    Ok(json!({"changed": changed, "x": patch.x, "y": patch.y, "width": patch.raster.width(), "height": patch.raster.height()}))
}

/// Whether paint layer `id` keeps its transparency (its alpha lock is on).
pub fn locked(doc: &Document, id: NodeId) -> bool {
    doc.node(id).is_some_and(|n| layer::is_locked(&n.plugin_data))
}

/// Sets, or turns the other way round, the flag of a paint layer kept under `key`.
fn flag(s: &mut Session, p: &Value, cmd: &str, key: &str) -> Result<Value> {
    // (any layer can be clipped to the one below it; only a painting has transparency to lock)
    let any = key == layer::CLIP_KEY;
    let id = match opt_id(cmd, p, "id")? {
        Some(id) => id,
        None => {
            let doc = s.doc()?;
            let selected = s.selection();
            let chosen = selected.iter().copied().find(|id| is_paint(doc, *id)).or(match selected.as_slice() {
                [one] if any => Some(*one),
                _ => None,
            });
            chosen.ok_or_else(|| bad(cmd, if any { "select a layer, or give its `id`" } else { "select a paint layer, or give its `id`" }))?
        }
    };
    if any {
        if s.doc()?.get(id)?.is_page() {
            return Err(bad(cmd, "a page has no layer below it"));
        }
    } else {
        layer_of(cmd, s.doc()?, id)?;
    }
    let was = s.doc()?.node(id).is_some_and(|n| n.plugin_data.contains_key(key));
    let on = match get(p, "on") {
        None | Some(Value::Null) => !was,
        Some(Value::Bool(on)) => *on,
        Some(_) => return Err(bad(cmd, "`on` must be true or false")),
    };
    if on != was {
        layer::set_flag(&mut s.doc_mut()?.get_mut(id)?.plugin_data, key, on);
    }
    Ok(json!({"id": id.0, "on": on}))
}

fn lock(s: &mut Session, p: &Value) -> Result<Value> {
    flag(s, p, "paint.lock", layer::LOCK_KEY)
}

fn clip(s: &mut Session, p: &Value) -> Result<Value> {
    flag(s, p, "paint.clip", layer::CLIP_KEY)
}

const NO_RENDERER: &str = "it is painted by the desktop app's brush renderer: there is none here (paint.put stores pixels painted elsewhere)";

fn fill(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.fill";
    let id = req_id(cmd, p, "id")?;
    let paint = layer_of(cmd, s.doc()?, id)?;
    let at = |key: &str, side: u32| -> Result<u32> {
        whole(cmd, p, key, 0.0, f64::from(side.saturating_sub(1)))?
            .map(|v| v as u32)
            .ok_or_else(|| bad(cmd, format!("`{key}` is needed: a pixel of the layer")))
    };
    let (x, y) = (at("x", paint.width)?, at("y", paint.height)?);
    let color = match get(p, "color") {
        None | Some(Value::Null) => [0.0; 3],
        Some(v) => {
            let c = color_of(v).ok_or_else(|| bad(cmd, "`color` must be a colour"))?;
            [c.r, c.g, c.b].map(|v| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 })
        }
    };
    let tolerance = match get(p, "tolerance") {
        None | Some(Value::Null) => 0.1,
        Some(v) => v
            .as_f64()
            .filter(|f| f.is_finite() && (0.0..=1.0).contains(f))
            .map(|f| f as f32)
            .ok_or_else(|| bad(cmd, "`tolerance` must be a number from 0 to 1"))?,
    };
    let pixels = paint.pixels(image(s.doc()?)).ok_or_else(|| bad(cmd, "the layer's pixels couldn't be read"))?;
    let lock = locked(s.doc()?, id);
    let filled =
        with_rasterizer(|r| r.fill(&pixels, (x, y), color, tolerance, lock)).ok_or_else(|| bad(cmd, NO_RENDERER))?.map_err(|why| bad(cmd, why))?;
    let Some(patch) = filled.and_then(|patch| select::confined(s.doc().ok()?, id, &pixels, patch)) else { return Ok(json!({"changed": false})) };
    let changed = write(s, id, i64::from(patch.x), i64::from(patch.y), &patch.raster)?;
    Ok(json!({"changed": changed, "x": patch.x, "y": patch.y, "width": patch.raster.width(), "height": patch.raster.height()}))
}

/// A whole number of pixels from `key`, between `least` and `most`.
fn whole(cmd: &str, p: &Value, key: &str, least: f64, most: f64) -> Result<Option<i64>> {
    match get(p, key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_f64()
            .filter(|f| f.is_finite() && *f >= least && *f <= most)
            .map(|f| Some(f.round() as i64))
            .ok_or_else(|| bad(cmd, format!("`{key}` must be a whole number from {least} to {most}"))),
    }
}

/// The most boxes one `paint.put` takes.
const MAX_PATCHES: usize = 4096;

/// One box of `paint.put`'s `patches`: where it goes and its pixels.
fn patch_of(cmd: &str, p: &Value) -> Result<(i64, i64, Raster)> {
    if !p.is_object() {
        return Err(bad(cmd, "each of `patches` must be {x, y, width, height, pixels}"));
    }
    let most = f64::from(raster::MAX_SIDE);
    let need =
        |key: &str, least: f64, most: f64| whole(cmd, p, key, least, most)?.ok_or_else(|| bad(cmd, format!("each of `patches` needs `{key}`")));
    let (x, y) = (need("x", -MAX_COORD, MAX_COORD)?, need("y", -MAX_COORD, MAX_COORD)?);
    let (w, h) = (need("width", 1.0, most)? as u32, need("height", 1.0, most)? as u32);
    let text = get(p, "pixels").and_then(Value::as_str).ok_or_else(|| bad(cmd, "`pixels` must be base64 text"))?;
    let expected = w as usize * h as usize * 4;
    if text.len() > expected.div_ceil(3) * 4 + 4 {
        return Err(bad(cmd, format!("`pixels` must be {expected} bytes (width × height × 4) as base64")));
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(text.trim()).map_err(|_| bad(cmd, "`pixels` must be base64 text"))?;
    let patch =
        Raster::from_rgba(w, h, bytes).ok_or_else(|| bad(cmd, format!("`pixels` must be {expected} bytes (width × height × 4) as base64")))?;
    Ok((x, y, patch))
}

/// Whether command `id` with `params` carries a stroke's pixels (`paint.put`, alone or in a
/// batch): the command log keeps no copy of them (G20.9), as it keeps none of imported files.
pub(crate) fn carries_pixels(id: &str, params: &Value) -> bool {
    match id {
        "paint.put" => get(params, "pixels").is_some() || get(params, "patches").is_some(),
        "command.batch" => params.get("commands").and_then(Value::as_array).is_some_and(|commands| {
            commands.iter().any(|c| c.get("command").and_then(Value::as_str).zip(c.get("params")).is_some_and(|(id, p)| carries_pixels(id, p)))
        }),
        _ => false,
    }
}

fn put(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.put";
    let id = req_id(cmd, p, "id")?;
    layer_of(cmd, s.doc()?, id)?;
    // Several boxes at once (G20.9): the tiles a long stroke touched, not the whole box it spans.
    if let Some(patches) = get(p, "patches") {
        if ["x", "y", "width", "height", "pixels"].iter().any(|k| get(p, k).is_some()) {
            return Err(bad(cmd, "give `patches` or one box (`x`, `y`, `width`, `height`, `pixels`), not both"));
        }
        let patches = patches
            .as_array()
            .filter(|a| !a.is_empty() && a.len() <= MAX_PATCHES)
            .ok_or_else(|| bad(cmd, format!("`patches` must be a list of 1 to {MAX_PATCHES} boxes, each {{x, y, width, height, pixels}}")))?;
        // (all are read before any is put: a bad one leaves the layer as it was)
        let read: Vec<(i64, i64, Raster)> = patches.iter().map(|one| patch_of(cmd, one)).collect::<Result<_>>()?;
        let started = web_time::Instant::now();
        let mut changed = false;
        for (x, y, patch) in &read {
            changed |= write(s, id, *x, *y, patch)?;
        }
        log::info!("paint: {} boxes put on a layer in {:.1} ms", read.len(), started.elapsed().as_secs_f32() * 1000.0);
        return Ok(json!({"changed": changed}));
    }
    let most = f64::from(raster::MAX_SIDE);
    let need = |key: &str, least: f64, most: f64| whole(cmd, p, key, least, most)?.ok_or_else(|| bad(cmd, format!("`{key}` is needed")));
    let (x, y) = (need("x", -MAX_COORD, MAX_COORD)?, need("y", -MAX_COORD, MAX_COORD)?);
    let (w, h) = (need("width", 1.0, most)? as u32, need("height", 1.0, most)? as u32);
    let text = get(p, "pixels").and_then(Value::as_str).ok_or_else(|| bad(cmd, "`pixels` must be base64 text"))?;
    let started = web_time::Instant::now();
    let expected = w as usize * h as usize * 4;
    // (base64 is four letters for three bytes: text of another length can't be those pixels)
    if text.len() > expected.div_ceil(3) * 4 + 4 {
        return Err(bad(cmd, format!("`pixels` must be {expected} bytes (width × height × 4) as base64")));
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(text.trim()).map_err(|_| bad(cmd, "`pixels` must be base64 text"))?;
    let patch =
        Raster::from_rgba(w, h, bytes).ok_or_else(|| bad(cmd, format!("`pixels` must be {expected} bytes (width × height × 4) as base64")))?;
    let decoded = started.elapsed().as_secs_f32() * 1000.0;
    let changed = write(s, id, x, y, &patch)?;
    log::info!("paint: {w}×{h} pixels put on a layer in {:.1} ms (their text read in {decoded:.1})", started.elapsed().as_secs_f32() * 1000.0);
    Ok(json!({"changed": changed}))
}

fn get_layer(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.get";
    let id = req_id(cmd, p, "id")?;
    let doc = s.doc()?;
    let paint = layer_of(cmd, doc, id)?;
    let mut out = json!({"width": paint.width, "height": paint.height, "scale": paint.scale(), "tiles": paint.keys().count()});
    // (said only when on)
    let flags = doc.node(id).map(|n| (layer::is_locked(&n.plugin_data), layer::is_clipped(&n.plugin_data)));
    if let (Some((lock, clip)), Some(o)) = (flags, out.as_object_mut()) {
        if lock {
            o.insert("lock".into(), json!(true));
        }
        if clip {
            o.insert("clip".into(), json!(true));
        }
    }
    let mask = selection(doc, id);
    if let (Some(m), Some(o)) = (&mask, out.as_object_mut()) {
        o.insert("selection".into(), select::said(Some(m)));
    }
    if boolean(p, "png").unwrap_or(false) {
        let most = f64::from(raster::MAX_SIDE);
        let at = |key: &str, default: u32| -> Result<u32> { Ok(whole(cmd, p, key, 0.0, most)?.map_or(default, |v| v as u32)) };
        // (only what is selected: the box round the selection, each pixel as far as it is selected)
        let only = mask.as_ref().filter(|_| boolean(p, "selected").unwrap_or(false));
        let all = only.and_then(|m| m.bounds()).unwrap_or(paint.bounds());
        let rect = figcraft_paint::Rect::new(at("x", all.x)?, at("y", all.y)?, at("width", all.width)?, at("height", all.height)?);
        let mut pixels = paint.read(rect, image(doc)).ok_or_else(|| bad(cmd, "that box is off the layer"))?;
        if let Some(m) = only {
            pixels = pixels.covered(&m.part(rect)).ok_or_else(|| bad(cmd, "that box is off the layer"))?;
        }
        let png = pixels.to_png().ok_or_else(|| bad(cmd, "the picture couldn't be made"))?;
        if let Some(o) = out.as_object_mut() {
            o.insert("png".into(), json!(base64::engine::general_purpose::STANDARD.encode(png)));
            if let Some(u) = pixels.used() {
                o.insert("used".into(), json!([u.x, u.y, u.width, u.height]));
            }
        }
    }
    Ok(out)
}
