//! Graybox: a shape turned into a frame with its outline (`frame.shape.from`, G19.2).
//!
//! The layer stays the layer it was (its id, its place among the layers, its transform, its fill,
//! stroke and effects): only its kind changes, to a frame that clips, with the shape's outline for
//! the frame's own. It keeps its box too, so nothing round it moves and a gradient stays where it
//! was. A rectangle needs no outline of ours: a frame is a rectangle, with the same corners. The
//! layers clipped to the shape (the lines drawn inside it, its painting: `paint.clip`) go into the
//! frame, which cuts them as the shape did.

use figcraft_doc::frame_shape::{self, FrameShape};
use figcraft_doc::nine_slice::NineSlice;
use figcraft_doc::paint_tiles::{Clip, clip};
use figcraft_doc::{Constraints, Corners, Document, HConstraint, Node, NodeId, NodeKind, VConstraint, VectorNetwork, WindingRule};
use figcraft_geom::kurbo::PathEl;
use figcraft_paint::layer;
use figcraft_pixel::store;
use serde_json::{Value, json};

use super::{HELPER_OF, apply, inside_instance, rule};
use crate::params::req_targets;
use crate::{Result, Session, bad};

pub(super) const CMD: &str = "frame.shape.from";

/// How far past its box a shape's outline may reach and still keep it: an arc is drawn as curves
/// that are off by a hundredth of a unit.
const HAIR: f64 = 0.05;

/// Why layer `n` can't be turned into a frame; None when it can.
fn refused(doc: &Document, n: &Node) -> Option<String> {
    let name = &n.name;
    let no_area = || Some(format!("\"{name}\" closes no area: a frame needs an outline with an inside (close the path first)"));
    if let Some(what) = other_than_a_shape(doc, n) {
        return Some(format!("\"{name}\" is {what}: only a shape can be turned into a frame"));
    }
    match &n.kind {
        NodeKind::Rectangle | NodeKind::Ellipse { .. } | NodeKind::Polygon { .. } | NodeKind::Star { .. } => {}
        NodeKind::BooleanOp { .. } if draws_nothing(doc, n) => {
            return Some(format!("\"{name}\" draws nothing: a frame needs an outline with an inside"));
        }
        NodeKind::BooleanOp { .. } => {}
        NodeKind::Vector { network } if network.regions.is_empty() => return no_area(),
        NodeKind::Vector { network } => {
            if let Some(what) = only_a_vector_has(n, network) {
                return Some(format!("\"{name}\" has {what}, which a frame can't keep"));
            }
        }
        NodeKind::Line => return no_area(),
        NodeKind::Frame | NodeKind::Component { .. } => {
            return Some(format!("\"{name}\" is already a frame: its outline is edited with Edit shape"));
        }
        NodeKind::Text(_) => {
            return Some(format!(
                "\"{name}\" is a text layer: a rectangle, ellipse, polygon, star, vector or boolean group can be turned into a frame"
            ));
        }
        other => {
            return Some(format!(
                "\"{name}\" ({}) is no shape: a rectangle, ellipse, polygon, star, vector or boolean group can be turned into a frame",
                other.label()
            ));
        }
    }
    if inside_instance(doc, n.id) {
        return Some(format!("\"{name}\" is in an instance: turn the shape in its main component"));
    }
    if doc.ancestors(n.id).into_iter().any(|a| doc.node(a).is_some_and(|a| matches!(a.kind, NodeKind::BooleanOp { .. }))) {
        return Some(format!("\"{name}\" is part of a boolean group: turn the group itself"));
    }
    if !(n.width.is_finite() && n.height.is_finite() && n.width > 0.0 && n.height > 0.0) {
        return no_area();
    }
    if let Some((w, h)) = stretched_from(n).filter(|_| !clipped_to(doc, n.id).is_empty()) {
        return Some(format!(
            "\"{name}\" is 9-sliced and stretched: a frame would stretch what is drawn inside it too (set it back to {w:.0} × {h:.0} first)"
        ));
    }
    None
}

/// What layer `n` is, when it only looks like a shape to the rest of the app: a painting, a
/// sprite, the outline of a frame being edited, an object of a board.
fn other_than_a_shape(doc: &Document, n: &Node) -> Option<&'static str> {
    let data = &n.plugin_data;
    if layer::is_paint(data) {
        Some("a painting")
    } else if store::is_pixel(data) {
        Some("a pixel art layer")
    } else if data.contains_key(HELPER_OF) {
        Some("the outline of a frame whose shape is being edited")
    } else if n.board.is_some() || doc.ancestors(n.id).into_iter().any(|a| doc.node(a).is_some_and(Node::is_board_atom)) {
        Some("part of a board object")
    } else {
        None
    }
}

/// Whether boolean group `n` has no outline (shapes that don't overlap, intersected).
fn draws_nothing(doc: &Document, n: &Node) -> bool {
    figcraft_render::node_outline(doc, n).is_none_or(|(path, _)| path.elements().is_empty())
}

/// What vector `n`, whose network is `net`, draws that no frame can.
fn only_a_vector_has(n: &Node, net: &VectorNetwork) -> Option<&'static str> {
    if net.vertices.len() > frame_shape::MAX_POINTS {
        Some("too many points")
    } else if loose(net) {
        Some("open lines beside its closed area")
    } else if net.regions.iter().any(|r| r.fills.is_some() || r.paint_space.is_some()) {
        Some("areas with a fill of their own")
    } else if n.has_visible_stroke() && net.vertices.iter().any(|v| v.join.is_some_and(|j| j != n.stroke.join)) {
        Some("points whose stroke has a corner of its own")
    } else {
        None
    }
}

/// Whether `net` has lines that close no area (a frame's outline is its closed areas only).
fn loose(net: &VectorNetwork) -> bool {
    let mut used = vec![false; net.segments.len()];
    for segment in net.regions.iter().flat_map(|r| r.loops.iter().flatten()) {
        if let Some(slot) = used.get_mut(*segment) {
            *slot = true;
        }
    }
    used.contains(&false)
}

/// Whether every one of `ids` can be turned into a frame (what the app asks before it offers
/// Turn into frame).
pub fn turns(doc: &Document, ids: &[NodeId]) -> bool {
    !ids.is_empty() && ids.iter().all(|id| doc.node(*id).is_some_and(|n| refused(doc, n).is_none()))
}

/// The layers clipped to layer `id`, bottom to top: those right above it that show only where it
/// does. None for a layer that is itself clipped to another (what is above it shows through that
/// one), nor for a mask (what is above it is masked, not clipped).
fn clipped_to(doc: &Document, id: NodeId) -> Vec<NodeId> {
    let Some(n) = doc.node(id).filter(|n| !layer::is_clipped(&n.plugin_data)) else { return Vec::new() };
    let Some(parent) = n.parent.and_then(|p| doc.node(p)) else { return Vec::new() };
    let above = parent.paint_order().skip_while(|k| *k != id).skip(1).filter_map(|k| doc.node(k));
    // (above a hidden shape they are hidden with it, and stay so in the frame)
    let here = |k: &&Node| layer::is_clipped(&k.plugin_data) && clip(doc, k) != Clip::Whole;
    above.take_while(here).map(|k| k.id).collect()
}

/// The size a 9-sliced layer is drawn at before it is stretched, when that is not the size it has.
fn stretched_from(n: &Node) -> Option<(f64, f64)> {
    let (w, h) = NineSlice::of(n)?.base;
    ((n.width - w).abs() >= 1e-6 || (n.height - h).abs() >= 1e-6).then_some((w, h))
}

/// The outline of shape `n` in its own space, for a frame to draw; None for a rectangle (a frame's
/// own shape).
fn outline(doc: &Document, n: &Node) -> Result<Option<FrameShape>> {
    let (mut width, mut height, mut unclosed) = (n.width, n.height, false);
    let net = match &n.kind {
        NodeKind::Rectangle => return Ok(None),
        NodeKind::Vector { network } => {
            let mut net = network.clone();
            rule::start_as_stroked(&mut net);
            net
        }
        _ => {
            let none = || bad(CMD, format!("\"{}\" draws no outline to give a frame", n.name));
            // (a 9-sliced one is drawn at another size, where its corners have their radius)
            let mut drawn = n.clone();
            if let Some(size) = stretched_from(n) {
                (width, height) = size;
                (drawn.width, drawn.height) = size;
            }
            let (path, rule) = figcraft_render::node_outline(doc, &drawn).ok_or_else(none)?;
            // (an ellipse: `FrameShape::unclosed`)
            unclosed = !path.elements().contains(&PathEl::ClosePath);
            // (a whole ellipse has four points, as when it is edited as a vector)
            let path = crate::ellipse_points::four(&drawn).unwrap_or(path);
            let mut net = VectorNetwork::from_path(&path);
            if rule == figcraft_render::FillRule::EvenOdd {
                for r in &mut net.regions {
                    r.winding = WindingRule::EvenOdd;
                }
            }
            net
        }
    };
    match rule::nonzero(net, n.corners.smoothing) {
        Some(network) if network.vertices.len() <= frame_shape::MAX_POINTS => Ok(Some(FrameShape { width, height, network, unclosed })),
        _ => Err(bad(CMD, format!("\"{}\" has too many points, which a frame can't keep", n.name))),
    }
}

/// Gives frame `id`, a shape until now, its outline for the box it has. One that reaches out of
/// it (a boolean group whose stroke is part of its shape) makes the box its own bounds.
fn give(doc: &mut Document, id: NodeId, shape: FrameShape) -> bool {
    let (width, height) = (shape.width, shape.height);
    let fits = |b: figcraft_geom::Rect| b.x0 >= -HAIR && b.y0 >= -HAIR && b.x1 <= width + HAIR && b.y1 <= height + HAIR;
    // (an outline without a size is not one: `apply` says so)
    let sized = |b: &figcraft_geom::Rect| b.width() >= 1e-6 && b.height() >= 1e-6;
    if !shape.network.bounds().filter(sized).is_some_and(fits) {
        return apply(doc, id, shape.network);
    }
    let Some(n) = doc.node_mut(id) else { return false };
    if !frame_shape::set(n, &shape) {
        return false;
    }
    // (they are drawn in the outline)
    n.corners = Corners { smoothing: n.corners.smoothing, ..Corners::default() };
    true
}

/// Turns shape `id` into a frame.
fn turn(doc: &mut Document, id: NodeId) -> Result<()> {
    let n = doc.get(id)?.clone();
    let shape = outline(doc, &n)?;
    let inside = clipped_to(doc, id);
    // (a boolean group's shapes are its outline now)
    if matches!(n.kind, NodeKind::BooleanOp { .. }) {
        for k in &n.children {
            doc.remove(*k)?;
        }
    }
    let node = doc.get_mut(id)?;
    node.kind = NodeKind::Frame;
    node.children.clear();
    node.clip = true;
    if let Some(shape) = shape
        && !give(doc, id, shape)
    {
        return Err(bad(CMD, format!("\"{}\" closes no area: a frame needs an outline with an inside", n.name)));
    }
    for k in inside {
        doc.reparent(k, id, None)?;
        let line = doc.get_mut(k)?;
        line.plugin_data.remove(layer::CLIP_KEY);
        line.child_layout.absolute = false;
        // (they grow and shrink with the frame, as they did with the shape: G20.1)
        line.constraints = Constraints { horizontal: HConstraint::Scale, vertical: VConstraint::Scale };
        doc.game.anchored.insert(k);
    }
    Ok(())
}

pub(super) fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let mut ids = req_targets(CMD, s, p)?;
    // (a layer named twice is turned once)
    let mut seen = std::collections::BTreeSet::new();
    ids.retain(|id| seen.insert(*id));
    let doc = s.doc()?;
    for id in &ids {
        if let Some(why) = refused(doc, doc.get(*id)?) {
            return Err(bad(CMD, why));
        }
    }
    if s.ds()?.vector_edit.is_some() {
        crate::vectoredit::end(s)?;
    }
    let doc = s.doc_mut()?;
    for id in &ids {
        turn(doc, *id)?;
    }
    Ok(json!({"ids": ids}))
}
