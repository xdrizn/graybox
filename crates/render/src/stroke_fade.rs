//! Graybox (G23.4): a brush stroke whose ends fade is painted through its outline as a clip, in
//! bands of opacity along it ([`figcraft_pathops::organic::fade`]). The canvas, Play, PNG and the
//! Unity sprites paint them here ([`fill`]); the SVG, PDF and Android exports draw the same bands
//! ([`bands`], [`paints`]) clipped by the same outline.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};

use figcraft_color::Paint;
use figcraft_doc::{Node, NodeKind};
use figcraft_geom::{Affine, BezPath};
use tiny_skia::{FillRule, Mask, Pixmap};

use crate::draw::Ctx;

/// The most faded strokes kept; past it the cache starts over.
const CACHE: usize = 512;

/// A faded stroke's bands with their opacities, bottom first (layer coordinates, non-zero).
pub type Bands = Arc<Vec<(BezPath, f32)>>;

fn cache() -> &'static Mutex<HashMap<u64, Bands>> {
    static C: OnceLock<Mutex<HashMap<u64, Bands>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// `paints` at `opacity` times their own.
pub fn paints(paints: &[Paint], opacity: f32) -> Vec<Paint> {
    paints.iter().map(|p| Paint { opacity: p.opacity * opacity, ..p.clone() }).collect()
}

/// Paints `n`'s stroke, whose area is `area` (from its geometry `(path, closed)`): its paints over
/// the area, or a faded brush's bands under it.
pub(crate) fn fill(pix: &mut Pixmap, area: &tiny_skia::Path, n: &Node, (path, closed): (&BezPath, bool), xf: Affine, rule: FillRule, ctx: &Ctx) {
    let mask = bands(n, path, closed).and_then(|b| {
        let mut m = Mask::new(pix.width(), pix.height())?;
        m.fill_path(area, rule, true, crate::draw::ts_transform(xf));
        Some((b, m))
    });
    let Some((bands, mask)) = mask else {
        crate::draw::fill_paints(pix, area, &n.strokes, n, xf, rule, ctx);
        return;
    };
    for (band, o) in bands.iter() {
        if let Some(bp) = crate::draw::ts_path(band) {
            crate::draw::fill_masked(pix, &bp, &paints(&n.strokes, *o), n, xf, FillRule::Winding, ctx, &mask);
        }
    }
}

/// A faded brush stroke's bands along `path` (cached), `None` without a fade: the stroke is then
/// its area filled as usual.
pub fn bands(n: &Node, path: &BezPath, closed: bool) -> Option<Bands> {
    let props = &n.stroke;
    let b = props.brush.as_ref()?;
    if props.sides.is_some() || (b.fade_start.unwrap_or(0.0) <= 1e-9 && b.fade_end.unwrap_or(0.0) <= 1e-9) {
        return None;
    }
    let net = match &n.kind {
        NodeKind::Vector { network } => Some(network),
        _ => None,
    };
    let mut h = std::collections::hash_map::DefaultHasher::new();
    crate::draw::hash_path(path, &mut h);
    // Everything about the stroke, and the points' own caps and joins.
    format!("{props:?}").hash(&mut h);
    closed.hash(&mut h);
    n.corners.smoothing.to_bits().hash(&mut h);
    if let Some(net) = net {
        format!("{:?}", net.vertices.iter().map(|v| (v.cap, v.join)).collect::<Vec<_>>()).hash(&mut h);
    }
    let key = h.finish();
    let lock = || cache().lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(b) = lock().get(&key) {
        return Some(b.clone());
    }
    let drawn = net.map(|network| figcraft_doc::geometry::drawn_network(network, n.corners.smoothing));
    let bands = figcraft_pathops::organic::fade::stroke_bands(path, props, closed, drawn.as_deref())?;
    let bands: Bands = Arc::new(bands.into_iter().map(|(p, o)| (p, o as f32)).collect());
    let mut c = lock();
    if c.len() >= CACHE {
        c.clear();
    }
    c.insert(key, bands.clone());
    Some(bands)
}
