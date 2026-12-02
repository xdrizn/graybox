//! Graybox painting (G20.2): exports keep a painting's pixels. The owner: "the export is coming out
//! at very low resolution."
//!
//! An export draws a layer at its export scale: a 100 × 80 triangle at 1× is 100 × 80 pixels,
//! however finely what is painted inside it is painted. So the first export setting a layer gets
//! (Export's +) is at the resolution of the finest painting it exports, every pixel kept (a
//! painting at 4× exports at 4×); Copy as PNG copies at least at it; and the renderer draws a
//! painting shown smaller than its pixels from a copy averaged down
//! (`figcraft_render::paint_layer`), so a smaller export is smooth, not jagged.

use figcraft_doc::paint_tiles::{Clip, clip};
use figcraft_doc::{Document, ExportSetting, ExportSize, NodeId, NodeKind};
use figcraft_paint::{PaintLayer, layer};

/// The most pixels a painting's resolution asks for a unit (its finest step).
const MOST: f64 = 8.0;

/// The finest resolution (pixels a page unit) among the paintings exporting `ids` draws: those
/// layers, what they hold, and what is drawn inside them (clipped to them). None without one.
pub fn finest(doc: &Document, ids: &[NodeId]) -> Option<f64> {
    let mut best: Option<f64> = None;
    let mut seen = 0usize;
    for &id in ids {
        let riders = riders(doc, id);
        for i in doc.subtree(id).into_iter().chain(riders) {
            seen += 1;
            if seen > 100_000 {
                return best;
            }
            let Some(n) = doc.node(i) else { continue };
            if matches!(n.kind, NodeKind::Instance { .. }) || !n.visible {
                continue;
            }
            let Some(paint) = PaintLayer::load(&n.plugin_data) else { continue };
            let density = 1.0 / paint.scale();
            if density.is_finite() && best.is_none_or(|b| density > b) {
                best = Some(density);
            }
        }
    }
    best
}

/// The layers drawn inside layer `id`: clipped to it, right above it.
pub fn riders(doc: &Document, id: NodeId) -> Vec<NodeId> {
    let Some(parent) = doc.node(id).and_then(|n| n.parent).and_then(|p| doc.node(p)) else { return Vec::new() };
    parent
        .paint_order()
        .skip_while(|i| *i != id)
        .skip(1)
        .take_while(|i| doc.node(*i).is_some_and(|n| layer::is_clipped(&n.plugin_data)))
        .filter(|i| doc.node(*i).is_some_and(|n| clip(doc, n) == Clip::By(id)))
        .collect()
}

/// `ids` (what an export draws) with what is drawn inside each of them added: a shape exports with
/// its painting, as the canvas shows it.
pub fn with_riders(doc: &Document, ids: &mut Vec<NodeId>) {
    let riders: Vec<NodeId> = ids.iter().flat_map(|i| riders(doc, *i)).collect();
    ids.extend(riders);
}

/// The first export setting layer `id` gets: at the resolution of the finest painting it exports
/// (at most 8×), when that is finer than 1×. None: the usual 1×.
pub fn first_setting(doc: &Document, id: NodeId) -> Option<ExportSetting> {
    let d = finest(doc, &[id])?.min(MOST);
    (d > 1.0 + 1e-9).then(|| ExportSetting { size: ExportSize::Scale { value: (d * 100.0).round() / 100.0 }, ..Default::default() })
}

/// The scale Copy as PNG copies `ids` at: 2×, or the resolution of the finest painting among them
/// (at most 8×), above 2× only as far as `area_side` (its longest side on the page) allows.
pub fn copy_scale(doc: &Document, ids: &[NodeId], area_side: f64) -> f64 {
    let want = finest(doc, ids).map_or(2.0, |d| d.clamp(2.0, MOST));
    if area_side.is_finite() && area_side > 0.0 { want.min(ExportSize::MAX_PIXELS / area_side).max(2.0) } else { 2.0 }
}
