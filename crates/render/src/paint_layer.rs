//! Graybox painting (G18): a paint layer draws its pixels over its box, after its fills. A layer
//! clipped to the one below it (a clipping mask, G18.6) draws through that layer's alpha.
//!
//! The pixels are kept in tiles among the document's images ([`figcraft_paint::PaintLayer`]). A
//! tile is decoded once and kept; the whole layer's picture is put together again only when its
//! description changes (a stroke changes a few tiles, the rest are copied).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use figcraft_doc::paint_tiles::Clip;
use figcraft_doc::{Document, Node, NodeId, NodeKind};
use figcraft_geom::Affine;
use figcraft_paint::{PaintLayer, Raster, layer};
use tiny_skia::{FillRule, FilterQuality, IntSize, Pattern, Pixmap, SpreadMode, Transform};

use crate::draw::{Ctx, ts_transform};

/// Whole layers' pictures kept between renders, at most this many bytes.
const MAX_PICTURE_BYTES: usize = 256 << 20;
/// Decoded tiles kept between renders, at most this many bytes.
const MAX_TILE_BYTES: usize = 192 << 20;
/// From this many device pixels per painted pixel the pixels show as squares (as images do).
const PIXELS_SHOWN_FROM: f64 = 2.0;

#[derive(Default)]
struct Cache {
    pictures: HashMap<u64, Arc<Pixmap>>,
    picture_bytes: usize,
    tiles: HashMap<String, Arc<Raster>>,
    tile_bytes: usize,
}

fn cache() -> &'static Mutex<Cache> {
    static C: OnceLock<Mutex<Cache>> = OnceLock::new();
    C.get_or_init(Mutex::default)
}

/// The layer whose painting `n` shows: `n` itself when it is a paint layer, or for an instance its
/// main component's (so every instance follows the main's pixels).
pub fn source<'a>(doc: &'a Document, n: &'a Node) -> Option<&'a Node> {
    if let NodeKind::Instance { component, .. } = n.kind
        && let Some(main) = doc.node(component)
        && layer::is_paint(&main.plugin_data)
    {
        return Some(main);
    }
    layer::is_paint(&n.plugin_data).then_some(n)
}

/// The tile stored under `key`, decoded (kept for the next time).
fn tile(doc: &Document, key: &str) -> Option<Arc<Raster>> {
    if let Ok(c) = cache().lock()
        && let Some(t) = c.tiles.get(key)
    {
        return Some(t.clone());
    }
    let decoded = Arc::new(Raster::from_png(&doc.images.get(key)?.bytes)?);
    if let Ok(mut c) = cache().lock() {
        let bytes = decoded.rgba().len();
        if c.tile_bytes + bytes > MAX_TILE_BYTES {
            c.tiles.clear();
            c.tile_bytes = 0;
        }
        c.tile_bytes += bytes;
        c.tiles.insert(key.to_string(), decoded.clone());
    }
    Some(decoded)
}

/// The whole picture of the paint layer `src` holds, premultiplied for drawing (kept while its
/// description is unchanged). None for a layer with nothing painted.
pub fn picture(doc: &Document, src: &Node) -> Option<(PaintLayer, Arc<Pixmap>)> {
    use std::hash::{Hash, Hasher};
    let paint = PaintLayer::load(&src.plugin_data)?;
    if paint.is_clear() {
        return None;
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    src.plugin_data.get(layer::KEY).hash(&mut h);
    let key = h.finish();
    if let Ok(c) = cache().lock()
        && let Some(p) = c.pictures.get(&key)
    {
        return Some((paint, p.clone()));
    }
    let pixels = paint.compose(paint.bounds(), |k| tile(doc, k))?;
    let pm = Arc::new(Pixmap::from_vec(pixels.premultiplied(), IntSize::from_wh(paint.width, paint.height)?)?);
    if let Ok(mut c) = cache().lock() {
        let bytes = pm.data().len();
        if c.picture_bytes + bytes > MAX_PICTURE_BYTES {
            c.pictures.clear();
            c.picture_bytes = 0;
        }
        c.picture_bytes += bytes;
        c.pictures.insert(key, pm.clone());
    }
    Some((paint, pm))
}

/// A small picture of the paint layer `src` (G20.9), at most `side` pixels a side, each pixel the
/// average of 3 × 3 of the layer's: premultiplied RGBA rows with their width and height. Read from
/// the tiles (decoded once and kept), never the whole picture put together: cheap enough for every
/// stroke. None for a layer with nothing painted.
pub fn thumbnail(doc: &Document, src: &Node, side: u32) -> Option<(usize, usize, Vec<u8>)> {
    PaintLayer::load(&src.plugin_data)?.sampled(side, 3, |k| tile(doc, k))
}

thread_local! {
    /// The clipped layers being drawn through the layer below them now, on this thread.
    static CLIPPING: std::cell::RefCell<Vec<NodeId>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A clipped layer on [`CLIPPING`] for as long as this lives.
struct Clipping(NodeId);

impl Clipping {
    fn enter(id: NodeId) -> Clipping {
        CLIPPING.with(|c| c.borrow_mut().push(id));
        Clipping(id)
    }
}

impl Drop for Clipping {
    fn drop(&mut self) {
        CLIPPING.with(|c| {
            let mut c = c.borrow_mut();
            if let Some(at) = c.iter().rposition(|id| *id == self.0) {
                c.remove(at);
            }
        });
    }
}

/// Draws layer `n` through the layer below it when it is clipped to it ([`figcraft_doc::paint_tiles::clip`]):
/// it shows only where that layer does, as much as that layer does. True when that was done (or
/// the layer below is hidden, and so is `n`); false for any other layer, drawn as usual.
pub(crate) fn clipped(ctx: &Ctx, pix: &mut Pixmap, n: &Node, parent_xf: Affine, depth: usize) -> bool {
    if n.plugin_data.is_empty() || ctx.outline_mode || ctx.outlined.contains(&n.id) {
        return false;
    }
    let by = match figcraft_doc::paint_tiles::clip(ctx.doc, n) {
        Clip::Whole => return false,
        Clip::Hidden => return true,
        Clip::By(id) => id,
    };
    // (the layer itself, drawn as the masked content)
    if CLIPPING.with(|c| c.borrow().contains(&n.id)) {
        return false;
    }
    let _held = Clipping::enter(n.id);
    crate::draw::draw_masked(ctx, pix, by, &[n.id], parent_xf, depth);
    true
}

/// How much of each pixel of paint layer `id` the layer below lets show, when it is clipped to
/// it: that layer's alpha in the painting's own pixels, rows top to bottom. None for a layer that
/// isn't clipped to anything.
pub fn clip_coverage(doc: &Document, id: NodeId) -> Option<Vec<u8>> {
    let n = doc.node(id)?;
    let paint = PaintLayer::load(&n.plugin_data)?;
    let by = match figcraft_doc::paint_tiles::clip(doc, n) {
        Clip::Whole => return None,
        Clip::Hidden => return Some(vec![0; paint.width as usize * paint.height as usize]),
        Clip::By(by) => doc.node(by)?,
    };
    // the parent's space to the painting's pixels
    let to_pixels = n.transform * Affine::scale(paint.scale());
    if to_pixels.determinant().abs() <= 1e-12 {
        return None;
    }
    alpha_of(doc, by, (paint.width, paint.height), to_pixels.inverse())
}

/// How much of each pixel of a `size` picture layer `by` lets a layer clipped to it show: its
/// alpha there, rows top to bottom. `xf` takes the space of `by`'s parent to the picture's pixels.
/// With `shape`, what a frame that clips what it holds lets show instead: its own outline, filled
/// whole. For a line drawn inside a layer, shown as it will be while it is still being drawn
/// (G18.10).
pub fn coverage(doc: &Document, by: NodeId, size: (u32, u32), xf: Affine, shape: bool) -> Option<Vec<u8>> {
    let by = doc.node(by)?;
    if !shape {
        return alpha_of(doc, by, size, xf);
    }
    let mut outline = by.clone();
    outline.children.clear();
    outline.mask_type = figcraft_doc::MaskType::Vector;
    alpha_of(doc, &outline, size, xf)
}

/// The alpha of layer `by` drawn alone into a `size` picture, `xf` taking its parent's space to
/// the picture's pixels.
fn alpha_of(doc: &Document, by: &Node, size: (u32, u32), xf: Affine) -> Option<Vec<u8>> {
    if !xf.as_coeffs().iter().all(|c| c.is_finite()) {
        return None;
    }
    let bounds = crate::draw::Bounds::default();
    let ctx = Ctx {
        doc,
        scale: xf.determinant().abs().sqrt(),
        outline_mode: false,
        outline: crate::Outline::default(),
        outlined: &[],
        skip: &[],
        lod: false,
        preview: false,
        magnified_image_pixels: false,
        under: None,
        time: 0.0,
        bounds: &bounds,
    };
    let mask = crate::draw::mask_pixels(&ctx, by, size, xf, crate::draw::layer_depth())?;
    Some(mask.pixels().iter().map(|p| p.alpha()).collect())
}

/// How an export (no level of detail) draws picture `pm` of painting `src`, `s` page units a pixel,
/// through `xf` (G20.2): shown smaller than its pixels, from a copy averaged down to the pixels it
/// covers (drawing every fourth pixel instead made fine paint shimmer and jag); shown at its own
/// pixels, square on the grid, pixel for pixel; shown larger, smoothed as pictures are. The picture,
/// its filter and the page units a pixel of it takes each way.
fn exported(src: &Node, pm: Arc<Pixmap>, s: f64, xf: Affine) -> (Arc<Pixmap>, FilterQuality, (f64, f64)) {
    let [a, b, c, d, e, f] = xf.as_coeffs();
    // device pixels a painted pixel takes along each of its sides
    let (kx, ky) = (a.hypot(b) * s, c.hypot(d) * s);
    if !(kx.is_finite() && ky.is_finite()) || kx <= 0.0 || ky <= 0.0 {
        return (pm, FilterQuality::Bilinear, (s, s));
    }
    if kx < 1.0 - 1e-6 || ky < 1.0 - 1e-6 {
        let (w, h) = (pm.width(), pm.height());
        let side = |n: u32, k: f64| ((f64::from(n) * k.min(1.0)) - 1e-6).ceil().clamp(1.0, f64::from(n)) as u32;
        let (sw, sh) = (side(w, kx), side(h, ky));
        let ratio = (f64::from(w) / f64::from(sw), f64::from(h) / f64::from(sh));
        if let Some(small) = shrunk(src, &pm, (sw, sh), ratio) {
            return (small, FilterQuality::Bilinear, (s * ratio.0, s * ratio.1));
        }
        return (pm, FilterQuality::Bilinear, (s, s));
    }
    let whole = |v: f64| (v - v.round()).abs() < 1e-4;
    let on_grid = (kx - 1.0).abs() < 1e-6 && (ky - 1.0).abs() < 1e-6 && b.abs() < 1e-9 && c.abs() < 1e-9 && whole(e) && whole(f);
    let quality = if on_grid {
        FilterQuality::Nearest
    } else if kx > 1.0 + 1e-6 || ky > 1.0 + 1e-6 {
        FilterQuality::Bicubic
    } else {
        FilterQuality::Bilinear
    };
    (pm, quality, (s, s))
}

/// Picture `pm` of painting `src` averaged down to `size` pixels, each taking `ratio` of its own
/// (kept with the pictures while the painting is unchanged).
fn shrunk(src: &Node, pm: &Pixmap, size: (u32, u32), ratio: (f64, f64)) -> Option<Arc<Pixmap>> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    src.plugin_data.get(layer::KEY).hash(&mut h);
    size.hash(&mut h);
    let key = h.finish();
    if let Ok(c) = cache().lock()
        && let Some(p) = c.pictures.get(&key)
    {
        return Some(p.clone());
    }
    let picture = Raster::from_premultiplied(pm.width(), pm.height(), pm.data().to_vec())?;
    let small = figcraft_paint::resample::stretched(&picture, ratio, size.0, size.1)?;
    let out = Arc::new(Pixmap::from_vec(small.premultiplied(), IntSize::from_wh(size.0, size.1)?)?);
    if let Ok(mut c) = cache().lock() {
        let bytes = out.data().len();
        if c.picture_bytes + bytes > MAX_PICTURE_BYTES {
            c.pictures.clear();
            c.picture_bytes = 0;
        }
        c.picture_bytes += bytes;
        c.pictures.insert(key, out.clone());
    }
    Some(out)
}

/// Draws paint layer `n` inside `path`: its fills as usual, then its painting from its top left at
/// its own scale. The painting is never stretched: a box of another size than the painting's (an
/// instance made bigger, say) shows more or less of it. False (and nothing drawn) for any other
/// layer.
pub(crate) fn fill(ctx: &Ctx, pix: &mut Pixmap, path: &tiny_skia::Path, n: &Node, xf: Affine, rule: FillRule) -> bool {
    let Some(src) = source(ctx.doc, n) else { return false };
    crate::draw::fill_paints(pix, path, &n.fills, n, xf, rule, ctx);
    let Some((paint, pm)) = picture(ctx.doc, src) else { return true };
    let s = paint.scale();
    let shown_at = xf.determinant().abs().sqrt() * s;
    let (pm, quality, (sx, sy)) = if ctx.lod {
        let quality = if ctx.magnified_image_pixels && shown_at >= PIXELS_SHOWN_FROM { FilterQuality::Nearest } else { FilterQuality::Bilinear };
        (pm, quality, (s, s))
    } else {
        exported(src, pm, s, xf)
    };
    let pattern = Pattern::new((*pm).as_ref(), SpreadMode::Pad, quality, 1.0, Transform::from_scale(sx as f32, sy as f32));
    let ink = tiny_skia::Paint { shader: pattern, anti_alias: true, ..Default::default() };
    let (pw, ph) = paint.page_size();
    if n.width <= pw + 1e-6 && n.height <= ph + 1e-6 {
        pix.fill_path(path, &ink, rule, ts_transform(xf), None);
    } else if let Some(part) = tiny_skia::Rect::from_xywh(0.0, 0.0, pw.min(n.width) as f32, ph.min(n.height) as f32) {
        // a box larger than the painting: only where the painting is (its edge isn't smeared on)
        pix.fill_rect(part, &ink, ts_transform(xf), None);
    }
    true
}

/// Painting `upper` merged down into painting `lower` (G20.3), on `lower`'s pixels: `upper` drawn
/// over it as it shows (its opacity and blend mode, through `lower`'s alpha when clipped to it).
/// The two share a parent. None when either is no painting or `upper` can't be placed on `lower`.
pub fn merged(doc: &Document, upper: NodeId, lower: NodeId) -> Option<Raster> {
    let (up, low) = (doc.node(upper)?, doc.node(lower)?);
    let (low_paint, up_paint) = (PaintLayer::load(&low.plugin_data)?, PaintLayer::load(&up.plugin_data)?);
    let base = low_paint.compose(low_paint.bounds(), |k| tile(doc, k))?;
    let mut out = Pixmap::from_vec(base.premultiplied(), IntSize::from_wh(low_paint.width, low_paint.height)?)?;
    let Some((_, pm)) = picture(doc, up) else { return Raster::from_premultiplied(out.width(), out.height(), out.data().to_vec()) };
    // clipped to `lower`: only as much as it shows
    let pm = match figcraft_doc::paint_tiles::clip(doc, up) {
        Clip::By(by) if by == lower => {
            let cover = clip_coverage(doc, upper)?;
            let mut masked = (*pm).clone();
            for (px, c) in masked.data_mut().as_chunks_mut::<4>().0.iter_mut().zip(cover) {
                for v in px.iter_mut() {
                    *v = ((u32::from(*v) * u32::from(c) + 127) / 255) as u8;
                }
            }
            Arc::new(masked)
        }
        _ => pm,
    };
    // `upper`'s pixels → its box → the parent → `lower`'s box → `lower`'s pixels
    let to_lower = low.transform.inverse() * up.transform * Affine::scale(up_paint.scale());
    let xf = Affine::scale(1.0 / low_paint.scale()) * to_lower;
    if low.transform.determinant().abs() <= 1e-12 || !xf.as_coeffs().iter().all(|c| c.is_finite()) {
        return None;
    }
    let [a, b, c, d, e, f] = xf.as_coeffs();
    let aligned = (a - 1.0).abs() < 1e-9
        && (d - 1.0).abs() < 1e-9
        && b.abs() < 1e-9
        && c.abs() < 1e-9
        && (e - e.round()).abs() < 1e-6
        && (f - f.round()).abs() < 1e-6;
    let paint = tiny_skia::PixmapPaint {
        opacity: up.opacity.clamp(0.0, 1.0),
        blend_mode: crate::paint::ts_blend(up.blend),
        quality: if aligned { FilterQuality::Nearest } else { FilterQuality::Bicubic },
    };
    out.draw_pixmap(0, 0, (*pm).as_ref(), &paint, ts_transform(xf), None);
    Raster::from_premultiplied(out.width(), out.height(), out.data().to_vec())
}
