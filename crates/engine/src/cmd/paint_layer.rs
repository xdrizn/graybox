//! Graybox painting (G18): the `paint.*` commands. A paint layer is a layer whose plugin data holds
//! a [`figcraft_paint::PaintLayer`]: its size and, tile by tile, which of the document's images hold
//! its pixels. The renderer draws those pixels in the layer's box.
//!
//! Every change is one undo step and stores only the tiles it touched. Strokes are painted by a
//! [`Rasterizer`] the app hands over ([`set_rasterizer`]): the brush engine runs on the GPU, which
//! the engine crate knows nothing of. Without one (the browser, a headless tool) `paint.stroke`
//! says so; `paint.put` and everything else still work.

use std::collections::BTreeSet;
use std::sync::Mutex;

use base64::Engine as _;
use figcraft_doc::{Document, NodeId};
use figcraft_paint::stroke::{MAX_SAMPLES, MAX_SIZE};
use figcraft_paint::{PaintLayer, Raster, Rasterizer, Sample, Stroke, Tool, layer, raster};
use serde_json::{Value, json};

use super::CommandSpec;
use crate::automation::params::{boolean, color_of, get, num, opt_id, req_id};
use crate::{Result, Session, bad, spec};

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
    vec![
        spec!(
            "paint.create",
            "New paint layer",
            "{x?, y?, width? (pixels, default 1024), height? (default 1024), parent?, name?, select? (default true)}  a paint layer: pixels to paint with brushes → {id}",
            true,
            create
        ),
        spec!(
            "paint.stroke",
            "Paint a brush stroke",
            "{id, points: [[x, y, pressure?, time?], …] (the layer's pixels; pressure 0–1, default 1; time in milliseconds from the stroke's start, default a steady hand's), brush? (its name in the brush library, default Round Pen), color? (default black), size? (the brush's width in pixels, default 12), opacity? (0–1, default 1), erase?, pen? (the points carry real pen pressure; default: whether any has one), seed? (the same seed paints the same stroke)}  one undo step → {changed, x, y, width, height (the box it changed)}",
            true,
            stroke
        ),
        spec!(
            "paint.put",
            "Put pixels on a paint layer",
            "{id, x, y, width, height, pixels (base64 of width × height × 4 bytes: RGBA, not premultiplied, rows top to bottom)}  replaces the pixels of that box (the part on the layer); one undo step → {changed}",
            true,
            put
        ),
        spec!(
            "paint.get",
            "Read a paint layer",
            "{id, x?, y?, width?, height? (a box to read; default none), png? (true: the box, or the whole layer, as a base64 PNG)}  → {width, height, tiles (how many hold paint), used? [x, y, width, height] (the box round what is painted, with png), png?}",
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

/// Every image key a paint layer of `doc` uses.
fn keys_in_use(doc: &Document) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for n in doc.nodes() {
        if let Some(l) = PaintLayer::load(&n.plugin_data) {
            out.extend(l.keys().map(str::to_string));
        }
    }
    out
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
    let mut dropped = Vec::new();
    for c in changes {
        let key = match c.png {
            Some(png) => Some(figcraft_format::add_image(doc, png).map_err(|e| bad(cmd, format!("a tile couldn't be stored: {e}")))?.0),
            None => None,
        };
        dropped.extend(paint.set_tile(c.column, c.row, key));
    }
    paint.save(&mut doc.get_mut(id)?.plugin_data);
    if !dropped.is_empty() {
        let (painted, shown) = (keys_in_use(doc), figcraft_doc::used_images(doc));
        for key in dropped {
            if !painted.contains(&key) && !shown.contains(&key) {
                doc.images.remove(&key);
            }
        }
    }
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
    let paint = PaintLayer::new(w, h).ok_or_else(|| bad(cmd, "that size can't be made"))?;
    let parent = opt_id(cmd, p, "parent")?;
    let name = get(p, "name").and_then(Value::as_str).map_or_else(|| format!("Painting {w}×{h}"), str::to_string);
    let mut params = json!({
        "type": "rectangle",
        "x": num(p, "x").filter(|f| f.is_finite()).unwrap_or(0.0).round(),
        "y": num(p, "y").filter(|f| f.is_finite()).unwrap_or(0.0).round(),
        "width": f64::from(w),
        "height": f64::from(h),
        "name": name,
        "select": boolean(p, "select").unwrap_or(true),
    });
    if let (Some(parent), Some(o)) = (parent, params.as_object_mut()) {
        o.insert("parent".into(), json!(parent.0));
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
        tool: if boolean(p, "erase").unwrap_or(false) { Tool::Erase } else { Tool::Paint },
        color,
        size: unit("size", 12.0, 0.5, MAX_SIZE)?,
        opacity: unit("opacity", 1.0, 0.0, 1.0)?,
        pen: boolean(p, "pen").unwrap_or_else(|| points.iter().any(|(_, pressed, _)| *pressed)),
        seed,
        samples: clocked(points),
    };
    let pixels = paint.pixels(image(s.doc()?)).ok_or_else(|| bad(cmd, "the layer's pixels couldn't be read"))?;
    let painted = with_rasterizer(|r| r.stroke(&pixels, &stroke))
        .ok_or_else(|| bad(cmd, "brush strokes are painted on the GPU, by the desktop app: there is no brush renderer here (paint.put stores pixels painted elsewhere)"))?
        .map_err(|why| bad(cmd, why))?;
    let Some(patch) = painted else { return Ok(json!({"changed": false})) };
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

fn put(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.put";
    let id = req_id(cmd, p, "id")?;
    layer_of(cmd, s.doc()?, id)?;
    let most = f64::from(raster::MAX_SIDE);
    let need = |key: &str, least: f64, most: f64| whole(cmd, p, key, least, most)?.ok_or_else(|| bad(cmd, format!("`{key}` is needed")));
    let (x, y) = (need("x", -MAX_COORD, MAX_COORD)?, need("y", -MAX_COORD, MAX_COORD)?);
    let (w, h) = (need("width", 1.0, most)? as u32, need("height", 1.0, most)? as u32);
    let text = get(p, "pixels").and_then(Value::as_str).ok_or_else(|| bad(cmd, "`pixels` must be base64 text"))?;
    let expected = w as usize * h as usize * 4;
    // (base64 is four letters for three bytes: text of another length can't be those pixels)
    if text.len() > expected.div_ceil(3) * 4 + 4 {
        return Err(bad(cmd, format!("`pixels` must be {expected} bytes (width × height × 4) as base64")));
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(text.trim()).map_err(|_| bad(cmd, "`pixels` must be base64 text"))?;
    let patch =
        Raster::from_rgba(w, h, bytes).ok_or_else(|| bad(cmd, format!("`pixels` must be {expected} bytes (width × height × 4) as base64")))?;
    let changed = write(s, id, x, y, &patch)?;
    Ok(json!({"changed": changed}))
}

fn get_layer(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.get";
    let id = req_id(cmd, p, "id")?;
    let doc = s.doc()?;
    let paint = layer_of(cmd, doc, id)?;
    let mut out = json!({"width": paint.width, "height": paint.height, "tiles": paint.keys().count()});
    if boolean(p, "png").unwrap_or(false) {
        let most = f64::from(raster::MAX_SIDE);
        let at = |key: &str, default: u32| -> Result<u32> { Ok(whole(cmd, p, key, 0.0, most)?.map_or(default, |v| v as u32)) };
        let rect = figcraft_paint::Rect::new(at("x", 0)?, at("y", 0)?, at("width", paint.width)?, at("height", paint.height)?);
        let pixels = paint.read(rect, image(doc)).ok_or_else(|| bad(cmd, "that box is off the layer"))?;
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
