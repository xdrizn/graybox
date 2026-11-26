//! Graybox painting (G18): a paint layer draws its pixels over its box, after its fills.
//!
//! The pixels are kept in tiles among the document's images ([`figcraft_paint::PaintLayer`]). A
//! tile is decoded once and kept; the whole layer's picture is put together again only when its
//! description changes (a stroke changes a few tiles, the rest are copied).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use figcraft_doc::{Document, Node, NodeKind};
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
