//! Animated GIFs play on the canvas (Graybox G25.1). The canvas renders at a time
//! ([`crate::Options::time`], 0 everywhere else: exports, thumbnails and Unity keep the first
//! frame); [`crate::retained::Retained`] redraws only the GIFs whose frame changed between two
//! renders, and the UI asks for a render only when a GIF on screen moves on ([`clock`]).

use figcraft_color::PaintKind;
use figcraft_doc::{Document, NodeId};
use figcraft_geom::Rect;

/// Whether `bytes` are a GIF (by its signature: cheap, nothing decoded).
pub fn is_gif(bytes: &[u8]) -> bool {
    bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")
}

/// Whether layer `id` has a visible GIF fill or stroke of its own.
fn has_gif(doc: &Document, id: NodeId) -> bool {
    doc.node(id).is_some_and(|n| {
        n.fills
            .iter()
            .chain(&n.strokes)
            .any(|p| p.visible && matches!(&p.kind, PaintKind::Image(img) if doc.images.get(&img.image).is_some_and(|d| is_gif(&d.bytes))))
    })
}

/// Every layer in the document with a GIF fill or stroke (for the retained canvas: see
/// [`moved`]). Nothing is walked when the file holds no GIF.
pub(crate) fn layers(doc: &Document) -> Vec<NodeId> {
    if !doc.images.values().any(|d| is_gif(&d.bytes)) {
        return Vec::new();
    }
    doc.nodes().map(|n| n.id).filter(|id| has_gif(doc, *id)).collect()
}

/// The layers of `page` with a GIF fill or stroke that are drawn (no hidden layer above them),
/// with where they paint on the page. Nothing is walked when the file holds no GIF.
pub fn on_page(doc: &Document, page: NodeId) -> Vec<(NodeId, Rect)> {
    let mut out = Vec::new();
    if !doc.images.values().any(|d| is_gif(&d.bytes)) {
        return out;
    }
    let mut stack: Vec<NodeId> = doc.node(page).map(|p| p.children.clone()).unwrap_or_default();
    while let Some(id) = stack.pop() {
        let Some(n) = doc.node(id).filter(|n| n.visible) else { continue };
        if has_gif(doc, id)
            && let Some(r) = crate::paint_bounds(doc, id)
        {
            out.push((id, r));
        }
        stack.extend(n.children.iter().copied());
    }
    out
}

/// Whether layer `id`'s own GIFs show another frame at `new` than at `old` (seconds).
pub(crate) fn moved(doc: &Document, id: NodeId, old: f64, new: f64) -> bool {
    let Some(n) = doc.node(id) else { return false };
    n.fills.iter().chain(&n.strokes).filter(|p| p.visible).any(|p| match &p.kind {
        PaintKind::Image(img) => crate::images::animation(&img.image, doc.images.get(&img.image), &img.filters, doc.color_profile)
            .is_some_and(|a| a.at(old).0 != a.at(new).0),
        _ => false,
    })
}

/// Where the GIFs among `layers` (from [`on_page`]) that meet `visible` (a page rectangle) are
/// `t` seconds in: a number for the frames they show and the seconds until one of them changes.
/// `None` when none of them on screen moves.
pub fn clock(doc: &Document, layers: &[(NodeId, Rect)], visible: Rect, t: f64) -> Option<(u64, f64)> {
    let mut clock: Option<(u64, f64)> = None;
    for (id, r) in layers {
        if !(r.x0 < visible.x1 && visible.x0 < r.x1 && r.y0 < visible.y1 && visible.y0 < r.y1) {
            continue;
        }
        let Some(n) = doc.node(*id) else { continue };
        for p in n.fills.iter().chain(&n.strokes).filter(|p| p.visible) {
            if let PaintKind::Image(img) = &p.kind
                && let Some(a) = crate::images::animation(&img.image, doc.images.get(&img.image), &img.filters, doc.color_profile)
            {
                let (i, next) = a.at(t);
                let (key, soonest) = clock.unwrap_or((id.0, f64::INFINITY));
                clock = Some((key.wrapping_mul(31).wrapping_add(i as u64 + 1), soonest.min(next)));
            }
        }
    }
    clock
}

#[cfg(test)]
#[path = "gif_canvas_tests.rs"]
mod tests;
