//! Graybox painting (G18): the images a paint layer keeps its pixels in.
//!
//! A paint layer's description (`figcraft-paint`, a layer above this crate) is JSON in the layer's
//! plugin data: among other things, which of the document's images hold its tiles. Those images are
//! in use though no fill shows them, so whatever asks which images a layer needs (a copy to another
//! file, a published library, a collaborator removing an image) must count them.

use std::collections::{BTreeMap, BTreeSet};

use crate::{Document, Node, NodeId};

/// The plugin data key of a paint layer's description (as `figcraft_paint::layer::KEY`).
pub const KEY: &str = "graybox.paint";
/// The plugin data key of a clipping mask (as `figcraft_paint::layer::CLIP_KEY`): a layer with it
/// shows only where the layer below it does.
pub const CLIP_KEY: &str = "graybox.paint.clip";

/// The plugin data key of a paint layer's selection (as `figcraft_paint::select::KEY`): the key of
/// the grey picture it is kept in (G18.7).
pub const SELECT_KEY: &str = "graybox.paint.selection";

/// What a layer clipped to the one below it (G18.6) shows through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clip {
    /// It isn't clipped, or nothing is below it: it shows whole.
    Whole,
    /// The layer below it is hidden: so is it.
    Hidden,
    /// It shows where this layer does. That layer is drawn as usual.
    By(NodeId),
}

/// What layer `n` shows through: the nearest layer below it in its parent that is not itself a
/// clipped one (clipped layers stack on the one layer below them all).
pub fn clip(doc: &Document, n: &Node) -> Clip {
    if !n.plugin_data.contains_key(CLIP_KEY) {
        return Clip::Whole;
    }
    let Some(parent) = n.parent.and_then(|p| doc.node(p)) else { return Clip::Whole };
    let mut below = None;
    for id in parent.paint_order() {
        if id == n.id {
            break;
        }
        if let Some(k) = doc.node(id).filter(|k| !k.plugin_data.contains_key(CLIP_KEY)) {
            below = Some(k);
        }
    }
    match below {
        // (a mask already clips what follows it)
        None => Clip::Whole,
        Some(b) if b.is_mask => Clip::Whole,
        Some(b) if !b.visible => Clip::Hidden,
        Some(b) => Clip::By(b.id),
    }
}

/// Whether nothing of layer `c` shows at `pt` (page coordinates) because it is clipped to the
/// layer below it and that layer draws nothing there (or is hidden): a click there is not for
/// `c`. The layer below counts by its shape, as a mask does: a painting or a picture with clear
/// parts counts all over its box.
pub fn clipped_out(doc: &Document, c: NodeId, pt: figcraft_geom::Point) -> bool {
    let Some(n) = doc.node(c).filter(|n| n.plugin_data.contains_key(CLIP_KEY)) else { return false };
    match clip(doc, n) {
        Clip::Whole => false,
        Clip::Hidden => true,
        Clip::By(base) => doc.node(base).is_some_and(|b| !crate::geometry::covers(doc, base, b, pt, 0)),
    }
}

#[derive(serde::Deserialize)]
struct Tiles {
    #[serde(default)]
    tiles: BTreeMap<String, String>,
}

/// Adds the image keys of `n`'s paint tiles, and of its selection, to `out` (nothing for a layer
/// that isn't a paint layer).
pub fn tiles(n: &Node, out: &mut BTreeSet<String>) {
    let Some(json) = n.plugin_data.get(KEY) else { return };
    if let Some(key) = n.plugin_data.get(SELECT_KEY) {
        out.insert(key.clone());
    }
    if let Ok(t) = serde_json::from_str::<Tiles>(json) {
        out.extend(t.tiles.into_values());
    }
}
