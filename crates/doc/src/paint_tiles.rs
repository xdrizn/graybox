//! Graybox painting (G18): the images a paint layer keeps its pixels in.
//!
//! A paint layer's description (`figcraft-paint`, a layer above this crate) is JSON in the layer's
//! plugin data: among other things, which of the document's images hold its tiles. Those images are
//! in use though no fill shows them, so whatever asks which images a layer needs (a copy to another
//! file, a published library, a collaborator removing an image) must count them.

use std::collections::{BTreeMap, BTreeSet};

use crate::Node;

/// The plugin data key of a paint layer's description (as `figcraft_paint::layer::KEY`).
pub const KEY: &str = "graybox.paint";

#[derive(serde::Deserialize)]
struct Tiles {
    #[serde(default)]
    tiles: BTreeMap<String, String>,
}

/// Adds the image keys of `n`'s paint tiles to `out` (nothing for a layer that isn't a paint layer).
pub fn tiles(n: &Node, out: &mut BTreeSet<String>) {
    let Some(json) = n.plugin_data.get(KEY) else { return };
    if let Ok(t) = serde_json::from_str::<Tiles>(json) {
        out.extend(t.tiles.into_values());
    }
}
