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
    let quality = if ctx.magnified_image_pixels && shown_at >= PIXELS_SHOWN_FROM { FilterQuality::Nearest } else { FilterQuality::Bilinear };
    let pattern = Pattern::new((*pm).as_ref(), SpreadMode::Pad, quality, 1.0, Transform::from_scale(s as f32, s as f32));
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
