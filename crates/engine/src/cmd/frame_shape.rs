//! Graybox: a frame with an outline of its own (G19): the commands, and the way its points are
//! edited with the vector editor a shape has.
//!
//! The outline is kept on the frame ([`figcraft_doc::frame_shape`]). The vector editor edits
//! vector layers, and a frame is none (it holds layers), so while a frame's shape is edited a
//! **helper** stands in for it: a vector layer on the page, drawn over the frame, with the
//! outline for network and nothing to paint. Every edit of the helper is settled into the frame
//! in the same undo step ([`settle`]): the frame takes the outline, its box becomes the outline's
//! bounds, and what it holds stays where it is on the page. The helper is taken away when the
//! editor is left ([`ended`]), and whenever one is found that nothing edits ([`orphaned`]: after
//! an undo that brings it back, in a file saved while it was there), without an undo step of its
//! own, as the editor does with a layer left without points.

use std::collections::BTreeSet;

use figcraft_doc::frame_shape::{self, FrameShape};
use figcraft_doc::{Corners, Document, Node, NodeId, NodeKind, Sizing, VectorNetwork};
use figcraft_geom::{Affine, Point};
use serde_json::{Value, json};

use crate::cmd::CommandSpec;
use crate::doc_state::DocState;
use crate::params::{f64_of, get, id as id_param, targets};
use crate::{Result, Session, bad, spec};

mod rule;
mod turn;
pub use turn::turns;

/// On the helper: the frame whose shape it edits (the frame's id, in decimal).
pub const HELPER_OF: &str = "graybox.frameShapeOf";
/// On a page: the helper on it (its id, in decimal). One frame's shape is edited at a time.
pub const EDITING: &str = "graybox.frameShapeEdit";

/// The most points `frame.shape.set` takes.
const MAX_SET_POINTS: usize = 1024;

pub fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "frame.shape.edit",
            "Edit frame shape",
            "{id? (default: the selected frame)}  edit a frame's outline point by point, as a shape's: add points, curves, corners. What the frame holds is clipped by it. No undo step of its own: each edit of a point is one → {id, helper}",
            false,
            edit
        ),
        spec!(
            "frame.shape.set",
            "Set frame shape",
            "{id? (default: the selected frame), points: [[x, y, radius?], …] (3 to 1024, in the frame's own units from its top left, joined by straight sides)}  the frame's box becomes the outline's → {id, width, height}",
            true,
            set
        ),
        spec!(
            "frame.shape.reset",
            "Reset frame shape",
            "{ids? (default: the selection)}  a frame is the rectangle of its box again → {ids}",
            true,
            reset
        ),
        spec!(
            turn::CMD,
            "Turn into frame",
            "{ids? (default: the selection)}  a rectangle, ellipse, polygon, star, closed vector or boolean group becomes a frame with its outline, fill, stroke and effects, in the same place, that clips what is put inside (the same layer: its id stays). The layers clipped to it (lines drawn inside it, its painting) go into the frame. Refused, with the reason, for what has no closed outline (a line, an open path), what only a vector draws (areas with fills of their own, loose lines), text, paintings, pixel art, and a shape of an instance or of a boolean group → {ids}",
            true,
            turn::run
        ),
    ]
}

fn id_of(text: Option<&String>) -> Option<NodeId> {
    text.and_then(|t| t.parse::<u64>().ok()).map(NodeId)
}

/// The helper on `page` and the frame it edits, while both are there.
fn session_on(doc: &Document, page: NodeId) -> Option<(NodeId, NodeId)> {
    let helper = id_of(doc.node(page)?.plugin_data.get(EDITING))?;
    let frame = id_of(doc.node(helper)?.plugin_data.get(HELPER_OF))?;
    doc.node(frame).filter(|f| frame_shape::can_have(f))?;
    Some((helper, frame))
}

/// The frame helper `n` edits, when it is a helper.
fn helped(n: &Node) -> Option<NodeId> {
    if n.plugin_data.is_empty() || !matches!(n.kind, NodeKind::Vector { .. }) {
        return None;
    }
    id_of(n.plugin_data.get(HELPER_OF))
}

fn inside_instance(doc: &Document, id: NodeId) -> bool {
    doc.ancestors(id).into_iter().chain([id]).any(|a| doc.node(a).is_some_and(|n| matches!(n.kind, NodeKind::Instance { .. })))
}

/// Whether layer `id` can be given a shape of its own: a frame or a component that is in no
/// instance (what the app asks before it offers Edit shape).
pub fn takes_shape(doc: &Document, id: NodeId) -> bool {
    doc.node(id).is_some_and(frame_shape::can_have) && !inside_instance(doc, id)
}

/// The one frame a command is about: `id`, or the only selected layer.
fn target(cmd: &str, s: &Session, p: &Value) -> Result<NodeId> {
    let ids = match id_param(p, "id") {
        Some(id) => vec![id],
        None if matches!(get(p, "id"), None | Some(Value::Null)) => s.selection(),
        None => return Err(bad(cmd, "`id` is not a layer")),
    };
    let [id] = ids.as_slice() else { return Err(bad(cmd, "Select one frame")) };
    let doc = s.doc()?;
    let n = doc.get(*id)?;
    if !frame_shape::can_have(n) {
        return Err(bad(
            cmd,
            format!("\"{}\" is no frame: a shape is edited as a vector, a frame, a component or an instance has a frame's shape", n.name),
        ));
    }
    if inside_instance(doc, *id) {
        return Err(bad(cmd, format!("\"{}\" is in an instance: change the shape in its main component", n.name)));
    }
    Ok(*id)
}

/// `net` moved through `m` (points, handles and corner radii).
fn moved(net: &VectorNetwork, m: Affine) -> VectorNetwork {
    let [a, b, c, d, _, _] = m.as_coeffs();
    let scale = (a * d - b * c).abs().sqrt();
    let turn = |t: (f64, f64)| (a * t.0 + c * t.1, b * t.0 + d * t.1);
    let mut out = net.clone();
    for v in &mut out.vertices {
        let p = m * Point::new(v.x, v.y);
        (v.x, v.y) = (p.x, p.y);
        v.radius *= scale;
    }
    for s in &mut out.segments {
        (s.ta, s.tb) = (turn(s.ta), turn(s.tb));
    }
    out
}

/// The outline of frame `n` as a network in its own space, for the box it has now: the one it
/// was given, or its rectangle (round or styled corners drawn in).
fn network_of(n: &Node) -> Option<VectorNetwork> {
    if let Some(shape) = frame_shape::of(n) {
        let (sx, sy) = (n.width / shape.width, n.height / shape.height);
        if !(sx.is_finite() && sy.is_finite() && sx > 0.0 && sy > 0.0) {
            return None;
        }
        let mut net = shape.network.clone();
        net.scale(sx, sy);
        return Some(net);
    }
    let path = figcraft_doc::geometry::shape_path(n)?;
    Some(VectorNetwork::from_path(&path))
}

/// Whether a drag-select that starts at page point `pt` starts inside frame `id`: inside its
/// outline, for a frame with a shape of its own (the corner of its box the outline leaves out is
/// the page, as a click there is).
pub(crate) fn holds(doc: &Document, id: NodeId, pt: Point) -> bool {
    let Some(path) = doc.node(id).and_then(frame_shape::path) else { return true };
    use figcraft_geom::Shape;
    path.winding(doc.world_transform(id).inverse() * pt) != 0
}

/// Makes `net` (in the frame's own space) the outline of frame `id`. The frame's box becomes the
/// outline's bounds and what the frame holds stays where it is on the page (an auto layout frame
/// arranges it again by the new box). False, and nothing changed, for an outline that can't be
/// drawn (no closed area, no size, a point that is no number).
fn apply(doc: &mut Document, id: NodeId, mut net: VectorNetwork) -> bool {
    let Some(b) = net.bounds().filter(|b| [b.x0, b.y0, b.x1, b.y1].iter().all(|v| v.is_finite())) else { return false };
    if b.width() < 1e-6 || b.height() < 1e-6 {
        return false;
    }
    net.translate(-b.x0, -b.y0);
    // (the outline is a shape, not a look: the frame's own paints fill it)
    for r in &mut net.regions {
        r.fills = None;
        r.paint_space = None;
    }
    let shape = FrameShape { width: b.width(), height: b.height(), network: net, unclosed: false };
    if !frame_shape::valid(&shape) {
        return false;
    }
    let Some(n) = doc.node(id) else { return false };
    let shifted = b.x0.abs() > 1e-9 || b.y0.abs() > 1e-9;
    let kids: Vec<NodeId> = if shifted && n.layout.is_none() { n.children.clone() } else { Vec::new() };
    let Some(n) = doc.node_mut(id) else { return false };
    if !frame_shape::set(n, &shape) {
        return false;
    }
    // The corners are drawn in the outline now (each point has a radius of its own).
    n.corners = Corners { smoothing: n.corners.smoothing, ..Corners::default() };
    if shifted {
        n.transform *= Affine::translate((b.x0, b.y0));
    }
    (n.width, n.height) = (b.width(), b.height());
    // A frame that hugs what it holds can't take a shape's size: the outline gives the size now.
    if n.layout.is_some() {
        for side in [&mut n.child_layout.sizing_h, &mut n.child_layout.sizing_v] {
            if *side == Sizing::Hug {
                *side = Sizing::Fixed;
            }
        }
    }
    let back = Affine::translate((-b.x0, -b.y0));
    for k in kids {
        if let Some(c) = doc.node_mut(k) {
            c.transform = back * c.transform;
        }
    }
    true
}

fn edit(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "frame.shape.edit";
    let frame = target(cmd, s, p)?;
    // (one at a time: an edit under way is finished first, another frame's or a vector's)
    if s.ds()?.vector_edit.is_some() {
        crate::vectoredit::end(s)?;
    }
    orphaned(s.ds_mut()?);
    let doc = s.doc_mut()?;
    let n = doc.get(frame)?;
    let page = doc.page_of(frame).ok_or_else(|| bad(cmd, "the frame is on no page"))?;
    let net = network_of(n).filter(|net| !net.regions.is_empty()).ok_or_else(|| bad(cmd, "this frame has no outline to edit"))?;
    let name = format!("Shape of {}", n.name);
    let (w, h) = (n.width, n.height);
    let world = doc.world_transform(frame);
    let helper = doc.create(page, NodeKind::Vector { network: net }, &name, 0.0, 0.0, w, h)?;
    let page_world = doc.world_transform(page);
    let node = doc.get_mut(helper)?;
    node.transform = page_world.inverse() * world;
    node.fills.clear();
    node.strokes.clear();
    node.plugin_data.insert(HELPER_OF.into(), frame.0.to_string());
    crate::vectoredit::refit(doc, helper)?;
    doc.get_mut(page)?.plugin_data.insert(EDITING.into(), helper.0.to_string());
    crate::vectoredit::begin(s, helper)?;
    Ok(json!({"id": frame, "helper": helper}))
}

fn set(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "frame.shape.set";
    let frame = target(cmd, s, p)?;
    let Some(Value::Array(list)) = get(p, "points") else { return Err(bad(cmd, "`points` must be a list of [x, y] points")) };
    if !(3..=MAX_SET_POINTS).contains(&list.len()) {
        return Err(bad(cmd, format!("an outline takes 3 to {MAX_SET_POINTS} points")));
    }
    let mut points = Vec::with_capacity(list.len());
    let mut radii = Vec::with_capacity(list.len());
    for v in list {
        let number = |i: usize| v.as_array().and_then(|a| a.get(i)).and_then(f64_of).filter(|n| n.is_finite() && n.abs() < 1e7);
        let (Some(x), Some(y)) = (number(0), number(1)) else { return Err(bad(cmd, "each point is [x, y] or [x, y, radius], in numbers")) };
        points.push(Point::new(x, y));
        radii.push(number(2).unwrap_or(0.0).clamp(0.0, 1e6));
    }
    let mut net = VectorNetwork::from_points(&points, true);
    // (`from_points` keeps the points in order; a point that is twice in the list is one vertex)
    if net.vertices.len() == radii.len() {
        for (v, r) in net.vertices.iter_mut().zip(radii) {
            v.radius = r;
        }
    }
    if s.ds()?.vector_edit.is_some() {
        crate::vectoredit::end(s)?;
    }
    orphaned(s.ds_mut()?);
    let doc = s.doc_mut()?;
    if !apply(doc, frame, net) {
        return Err(bad(cmd, "these points close no area: give at least three that are not on one line"));
    }
    let n = doc.get(frame)?;
    Ok(json!({"id": frame, "width": n.width, "height": n.height}))
}

fn reset(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "frame.shape.reset";
    let ids = targets(s, p);
    if ids.is_empty() {
        return Err(bad(cmd, "Select a frame"));
    }
    if s.ds()?.vector_edit.is_some() && session_on(s.doc()?, s.page()?).is_some() {
        crate::vectoredit::end(s)?;
    }
    orphaned(s.ds_mut()?);
    let doc = s.doc_mut()?;
    let mut done = Vec::new();
    for id in ids {
        if doc.node(id).is_some_and(frame_shape::has) && !inside_instance(doc, id) && frame_shape::clear(doc.get_mut(id)?) {
            done.push(id);
        }
    }
    Ok(json!({"ids": done}))
}

/// The helpers an edit touched hand their outline to their frames: the frame takes the outline,
/// its box the outline's bounds. Called as an edit is settled, before its layout
/// ([`crate::derived::normalize`]); what it changes is added to `touched`.
pub(crate) fn settle(doc: &mut Document, before: &Document, touched: &mut BTreeSet<NodeId>) {
    let helpers: Vec<(NodeId, NodeId)> = touched.iter().filter_map(|id| doc.node(*id).and_then(helped).map(|f| (*id, f))).collect();
    for (helper, frame) in helpers {
        let (Some(h), Some(was)) = (doc.node(helper), before.node(helper)) else { continue };
        // (a helper just made, or one an edit only went past, says nothing new)
        if h.kind == was.kind && h.transform == was.transform && h.parent == was.parent {
            continue;
        }
        let NodeKind::Vector { network } = &h.kind else { continue };
        if !doc.node(frame).is_some_and(frame_shape::can_have) || inside_instance(doc, frame) {
            continue;
        }
        let to_frame = doc.world_transform(frame).inverse() * doc.world_transform(helper);
        if !to_frame.as_coeffs().iter().all(|c| c.is_finite()) {
            continue;
        }
        let net = moved(network, to_frame);
        // (a helper never paints: the frame draws the outline)
        if (!h.fills.is_empty() || !h.strokes.is_empty())
            && let Some(h) = doc.node_mut(helper)
        {
            h.fills.clear();
            h.strokes.clear();
        }
        if apply(doc, frame, net) {
            touched.insert(frame);
        }
    }
    touched.extend(doc.dirty().iter().copied());
}

/// The helper of a frame whose shape is being edited stays drawn over the frame, wherever the
/// edit's layout put the frame. Called at the end of [`crate::derived::normalize`].
pub(crate) fn follow(doc: &mut Document) {
    let pages = doc.pages.clone();
    for page in pages {
        // (no page has a helper, nearly always: one look in the page's own data)
        if doc.node(page).is_none_or(|p| p.plugin_data.is_empty() || !p.plugin_data.contains_key(EDITING)) {
            continue;
        }
        let Some((helper, frame)) = session_on(doc, page) else { continue };
        let (Some(h), Some(f)) = (doc.node(helper), doc.node(frame)) else { continue };
        if !(h.width > 1e-9 && h.height > 1e-9) {
            continue;
        }
        // (the outline may take only a part of the frame's box: a star turned into a frame)
        let Some(b) = network_of(f).and_then(|net| net.bounds()).filter(|b| b.width() > 1e-9 && b.height() > 1e-9) else { continue };
        let over =
            doc.world_transform(frame) * Affine::translate((b.x0, b.y0)) * Affine::scale_non_uniform(b.width() / h.width, b.height() / h.height);
        let parent = h.parent.map_or(Affine::IDENTITY, |p| doc.world_transform(p));
        let want = parent.inverse() * over;
        let (now, want_c) = (h.transform.as_coeffs(), want.as_coeffs());
        if !want_c.iter().all(|c| c.is_finite()) || now.iter().zip(want_c).all(|(a, b)| (a - b).abs() < 1e-9) {
            continue;
        }
        if let Some(h) = doc.node_mut(helper) {
            h.transform = want;
        }
    }
}

/// Takes the helper on the page shown away (and the page's note of it), selecting its frame in
/// its place. No undo step: the outline is in the frame already, by the steps of the edits.
fn strip(ds: &mut DocState) {
    let page = ds.page;
    let Some(note) = ds.doc.node(page).and_then(|p| p.plugin_data.get(EDITING)).cloned() else { return };
    let helper = id_of(Some(&note));
    let frame = helper.and_then(|h| ds.doc.node(h)).and_then(helped);
    let doc = ds.doc_mut();
    if let Some(p) = doc.node_mut(page) {
        p.plugin_data.remove(EDITING);
    }
    if let Some(h) = helper.filter(|h| doc.node(*h).is_some_and(|n| helped(n).is_some())) {
        let _ = doc.remove(h);
        for id in &mut ds.selection {
            if *id == h
                && let Some(f) = frame
            {
                *id = f;
            }
        }
    }
}

/// The vector editor is being left: a frame's helper goes with it.
pub(crate) fn ended(s: &mut Session) {
    if let Ok(ds) = s.ds_mut() {
        strip(ds);
    }
}

/// A helper nothing edits is taken away: one an undo brought back, or one in a file saved while a
/// frame's shape was being edited. Called as the selection is tidied after every command.
pub(crate) fn orphaned(ds: &mut DocState) {
    let page = ds.page;
    if ds.doc.node(page).is_none_or(|p| p.plugin_data.is_empty() || !p.plugin_data.contains_key(EDITING)) {
        return;
    }
    let helper = session_on(&ds.doc, page).map(|(h, _)| h);
    let edited = ds.vector_edit.as_ref().is_some_and(|ve| helper.is_some_and(|h| ve.parts().iter().any(|p| p.id == h)));
    if !edited {
        strip(ds);
    }
}

/// The frame whose shape is being edited on the page shown, and its helper (what the app's panel
/// and canvas ask).
pub fn editing(s: &Session) -> Option<(NodeId, NodeId)> {
    let ds = s.ds().ok()?;
    let (helper, frame) = session_on(&ds.doc, ds.page)?;
    ds.vector_edit.as_ref().filter(|ve| ve.parts().iter().any(|p| p.id == helper))?;
    Some((frame, helper))
}

#[cfg(test)]
#[path = "../frame_shape_tests.rs"]
mod tests;
