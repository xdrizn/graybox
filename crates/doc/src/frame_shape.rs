//! Graybox: a frame with an outline of its own (G19), so a frame can be any shape a vector can.
//!
//! The outline is a [`VectorNetwork`] kept in the frame's plugin data under [`KEY`], with the size
//! of the box it was drawn for: the frame draws it scaled to the box it has now, so resizing a
//! frame stretches its outline with it. Everything that asks a frame for its outline
//! ([`crate::geometry::shape_path`]) gets this one: the fill, the stroke, the effects, the clip
//! of what the frame holds, the click target, the exports.
//!
//! A frame without the key is exactly the frame it always was (nothing here is read or written).

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use figcraft_geom::BezPath;
use figcraft_geom::kurbo::PathEl;
use serde::{Deserialize, Serialize};

use crate::{Node, NodeKind, VectorNetwork};

/// The plugin-data key a frame's outline is kept under.
pub const KEY: &str = "graybox.frameShape";

/// The most points an outline is read with (a file asking for more draws the plain frame).
pub const MAX_POINTS: usize = 4096;

/// A frame's outline: `network` in the frame's own space, as drawn for a box `width` × `height`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameShape {
    pub width: f64,
    pub height: f64,
    pub network: VectorNetwork,
    /// Each part ends on its start without being closed there, as an ellipse is drawn: its fill is
    /// the same, and its dashes and brush have the two ends an ellipse's have (an ellipse turned
    /// into a frame, G19.2). Gone with the first edit of a point.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unclosed: bool,
}

impl FrameShape {
    /// The shape as kept in plugin data; `None` when it could not be drawn back (see [`valid`]).
    pub fn encode(&self) -> Option<String> {
        if !valid(self) {
            return None;
        }
        serde_json::to_string(self).ok()
    }

    /// The outline for a box `width` × `height`, rounded points drawn in with `smoothing`.
    pub fn path(&self, width: f64, height: f64, smoothing: f64) -> Option<BezPath> {
        let (sx, sy) = (width / self.width, height / self.height);
        if !(sx.is_finite() && sy.is_finite() && sx > 0.0 && sy > 0.0) {
            return None;
        }
        let mut net = self.network.clone();
        if (sx - 1.0).abs() > 1e-12 || (sy - 1.0).abs() > 1e-12 {
            net.scale(sx, sy);
        }
        let mut path = crate::geometry::drawn_network(&net, smoothing).fill_path();
        if self.unclosed {
            path = path.elements().iter().copied().filter(|e| *e != PathEl::ClosePath).collect();
        }
        (!path.elements().is_empty()).then_some(path)
    }
}

/// Whether `shape` can be a frame's outline: a finite box with some size, finite points within
/// [`MAX_POINTS`], and at least one closed area to fill.
pub fn valid(shape: &FrameShape) -> bool {
    let finite = |v: f64| v.is_finite() && v.abs() < 1e9;
    let net = &shape.network;
    finite(shape.width)
        && finite(shape.height)
        && shape.width > 0.0
        && shape.height > 0.0
        && (3..=MAX_POINTS).contains(&net.vertices.len())
        && net.segments.len() <= MAX_POINTS * 4
        && !net.regions.is_empty()
        && net.vertices.iter().all(|v| finite(v.x) && finite(v.y) && v.radius.is_finite() && v.radius >= 0.0)
        && net.segments.iter().all(|s| finite(s.ta.0) && finite(s.ta.1) && finite(s.tb.0) && finite(s.tb.1))
}

/// Whether `n` is a layer that can have an outline of its own: a frame, a component or an instance.
pub fn can_have(n: &Node) -> bool {
    matches!(n.kind, NodeKind::Frame | NodeKind::Component { .. } | NodeKind::Instance { .. })
}

/// Whether `n` is a frame with an outline of its own (so no longer the rectangle of its box).
pub fn has(n: &Node) -> bool {
    !n.plugin_data.is_empty() && can_have(n) && n.plugin_data.contains_key(KEY)
}

/// An outline as it was written, and as it was read (`None`: it could not be drawn).
type Read = (Arc<str>, Option<Arc<FrameShape>>);

thread_local! {
    /// Outlines read lately, by what was written: a frame is asked for its outline many times a
    /// frame of the app (drawn, clipped, hit), and the text of it only changes when it is edited.
    static READ: RefCell<HashMap<u64, Read>> = RefCell::new(HashMap::new());
}

/// How many outlines are kept read at once.
const KEPT: usize = 256;

fn decode(text: &str) -> Option<Arc<FrameShape>> {
    // (far past what MAX_POINTS can write: not worth reading)
    if text.len() > 4 << 20 {
        return None;
    }
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    let key = hasher.finish();
    if let Some(found) = READ.with(|r| r.borrow().get(&key).filter(|(t, _)| &**t == text).map(|(_, s)| s.clone())) {
        return found;
    }
    let shape = serde_json::from_str::<FrameShape>(text).ok().and_then(|mut s| {
        s.network.sanitize();
        valid(&s).then(|| Arc::new(s))
    });
    READ.with(|r| {
        let mut r = r.borrow_mut();
        if r.len() >= KEPT {
            r.clear();
        }
        r.insert(key, (Arc::from(text), shape.clone()));
    });
    shape
}

/// The outline of `n`, when it is a frame with one that can be drawn.
pub fn of(n: &Node) -> Option<Arc<FrameShape>> {
    if !has(n) {
        return None;
    }
    n.plugin_data.get(KEY).and_then(|text| decode(text))
}

/// The outline of `n` in its own space, for the box it has now: what [`crate::geometry::shape_path`]
/// answers for a frame with an outline of its own.
pub fn path(n: &Node) -> Option<BezPath> {
    of(n)?.path(n.width, n.height, n.corners.smoothing)
}

/// Gives `n` the outline `shape`. False (and `n` untouched) when `n` can have none or `shape` can't
/// be drawn.
pub fn set(n: &mut Node, shape: &FrameShape) -> bool {
    if !can_have(n) {
        return false;
    }
    let Some(text) = shape.encode() else { return false };
    n.plugin_data.insert(KEY.into(), text);
    true
}

/// Takes the outline of `n` away: it is the rectangle of its box again. Whether it had one.
pub fn clear(n: &mut Node) -> bool {
    n.plugin_data.remove(KEY).is_some()
}

/// Instance root `to` takes the outline of its main component `from` (or loses its own when the
/// main has none): an instance has its main's shape, drawn for the box the instance has.
pub fn inherit(to: &mut Node, from: &Node) {
    match from.plugin_data.get(KEY).filter(|_| can_have(from)) {
        Some(text) if can_have(to) => {
            if to.plugin_data.get(KEY) != Some(text) {
                to.plugin_data.insert(KEY.into(), text.clone());
            }
        }
        _ => {
            if !to.plugin_data.is_empty() {
                to.plugin_data.remove(KEY);
            }
        }
    }
}
