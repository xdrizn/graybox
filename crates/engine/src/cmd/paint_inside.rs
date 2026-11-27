//! Painting (G18.10): the vector pencil drawing inside a layer, as a brush paints inside one
//! (`paint.inside`, P3). With a layer set (`paint.pencil {inside}`) the lines the Pencil draws are
//! made inside it: in a frame, a group or a section, on top of what it holds; for any other layer
//! (a shape, text, a picture), right above it and clipped to it, so they show only where it does.
//!
//! A line clipped this way is an ordinary vector layer with the same mark a clipped painting has
//! ([`figcraft_paint::layer::CLIP_KEY`], `paint.clip`): the renderer draws it through the layer
//! below, a click on its hidden part goes past it, and it moves with that layer. What draws layers
//! without the renderer (SVG, PDF) knows masks, not that mark: [`grouped`] gives it each such line
//! in a group with a copy of its layer as the mask.

use std::collections::BTreeSet;

use figcraft_doc::paint_tiles::{Clip, clip};
use figcraft_doc::{Document, Node, NodeId, NodeKind};
use figcraft_geom::{Affine, Rect};
use figcraft_paint::layer;
use serde_json::Value;

use crate::automation::params::id_of;
use crate::{Result, Session, bad};

/// The plugin data key of a group [`grouped`] made: clipped layers and the mask they show through.
const GROUP_KEY: &str = "graybox.paint.clipgroup";

/// What the Pencil draws inside (`paint.pencil {inside}`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inside {
    /// The layer, and the file it is in.
    target: Option<(u64, NodeId)>,
    /// The line the Pencil made last outside any layer, which it selected: until the app asks
    /// ([`take_own`]).
    drew: Option<NodeId>,
}

/// Whether what is made inside `n` goes among its layers (a frame, a group, a section), not over
/// it.
pub(super) fn holds(n: &Node) -> bool {
    n.kind.is_container() && !matches!(n.kind, NodeKind::BooleanOp { .. } | NodeKind::Instance { .. } | NodeKind::ComponentSet { .. })
}

/// Why no line can be drawn inside layer `id`; None when one can.
pub fn refused(doc: &Document, id: NodeId) -> Option<&'static str> {
    let Some(n) = doc.node(id) else { return Some("there is no such layer to draw inside") };
    let Some(parent) = n.parent.filter(|_| !n.is_page()) else { return Some("a page isn't drawn inside: lines go on it as they are") };
    let part_of_one = if holds(n) { super::in_instance(doc, id) } else { super::in_instance(doc, parent) };
    part_of_one.then_some("this layer belongs to a component: draw inside its main component")
}

/// The layer the Pencil draws inside now: the one set, while this is its file and it still takes
/// lines.
pub fn target(s: &Session) -> Option<NodeId> {
    let (file, id) = s.tool.graybox_inside.target?;
    let ds = s.ds().ok()?;
    (ds.uid == file && refused(&ds.doc, id).is_none()).then_some(id)
}

/// Sets the layer the Pencil draws inside from `v`: a layer's id, or null for none.
pub(super) fn set(s: &mut Session, cmd: &str, v: &Value) -> Result<()> {
    let target = match v {
        Value::Null => None,
        v => {
            let id = id_of(v).ok_or_else(|| bad(cmd, "`inside` must be a layer's id, or null"))?;
            if let Some(why) = refused(s.doc()?, id) {
                return Err(bad(cmd, why));
            }
            Some((s.ds()?.uid, id))
        }
    };
    s.tool.graybox_inside = Inside { target, drew: None };
    Ok(())
}

/// The line the Pencil made and selected since this was last asked (a line drawn outside any
/// layer): the app does not take that selection for a layer to draw inside.
pub fn take_own(s: &mut Session) -> Option<NodeId> {
    s.tool.graybox_inside.drew.take()
}

/// Notes the line the Pencil just made and selected.
pub(super) fn made(s: &mut Session, line: Option<NodeId>) {
    s.tool.graybox_inside.drew = line;
}

/// The layer lines are drawn inside when layer `id` alone is selected and the pencil is taken up:
/// itself; for a layer clipped to another (a line drawn inside it before, its painting), that
/// other. None for what has no inside to draw in: a page, a line, a hidden layer, a layer of a
/// component's instance; and for a painting on its own, which is painted.
pub fn suits(doc: &Document, id: NodeId) -> Option<NodeId> {
    let n = doc.node(id)?;
    let id = match clip(doc, n) {
        Clip::By(base) => base,
        Clip::Hidden => return None,
        Clip::Whole => id,
    };
    let n = doc.node(id)?;
    if refused(doc, id).is_some() || !n.visible {
        return None;
    }
    if holds(n) {
        return Some(id);
    }
    let thin = n.width.min(n.height) < 2.0;
    let open = !figcraft_doc::geometry::is_closed(n) && !n.fills.iter().any(|p| p.visible);
    (!thin && !open && !layer::is_paint(&n.plugin_data)).then_some(id)
}

/// Where a line drawn inside a layer is made.
pub(super) struct Home {
    pub parent: NodeId,
    /// Its place among the parent's layers (None: on top).
    pub index: Option<usize>,
    /// Clipped to the layer below it.
    pub clip: bool,
    /// The parent is an auto layout, which must not flow it.
    pub absolute: bool,
}

/// Where a line drawn inside `target` is made: on top of what a frame, a group or a section holds;
/// for any other layer, in that layer's parent, over it and everything clipped to it already.
pub(super) fn home(doc: &Document, target: NodeId) -> Option<Home> {
    if refused(doc, target).is_some() {
        return None;
    }
    let n = doc.node(target)?;
    let first_on_top = |p: &Node| p.layout.as_ref().is_some_and(|l| l.reverse_z);
    if holds(n) {
        return Some(Home { parent: target, index: first_on_top(n).then_some(0), clip: false, absolute: n.layout.is_some() });
    }
    let parent = doc.node(n.parent?)?;
    let mut above = parent.paint_order().skip_while(|id| *id != target).skip(1);
    let mut top = target;
    while let Some(id) = above.next().filter(|id| doc.node(*id).is_some_and(|k| layer::is_clipped(&k.plugin_data))) {
        top = id;
    }
    let index = doc.index_in_parent(top).map(|i| if first_on_top(parent) { i } else { i + 1 });
    Some(Home { parent: parent.id, index, clip: true, absolute: parent.layout.is_some() })
}

/// The page area an export of layer `id` takes when it is clipped to the layer below it: what it
/// paints, within what that layer paints (a picture of a shape and the lines drawn inside it is as
/// large as the shape). `None` for a layer that is not clipped, or of which nothing shows: those
/// keep the room they always had.
pub fn shown_bounds(doc: &Document, id: NodeId) -> Option<Rect> {
    let Clip::By(base) = clip(doc, doc.node(id)?) else { return None };
    let shown = figcraft_render::export_bounds(doc, id)?.intersect(figcraft_render::export_bounds(doc, base)?);
    (shown.width() > 0.0 && shown.height() > 0.0).then_some(shown)
}

/// What a line drawn inside `target` shows through, for the canvas to show the stroke in hand as
/// it will be: the layer it is clipped to, by as much as that layer shows (false); or the frame
/// that holds it and clips what it holds, by its outline (true). None when all of it shows (a
/// group, a frame that clips nothing).
pub fn shows_through(doc: &Document, target: NodeId) -> Option<(NodeId, bool)> {
    let home = home(doc, target)?;
    let n = doc.node(target)?;
    if !home.clip {
        return n.clip.then_some((target, true));
    }
    match clip(doc, n) {
        Clip::By(base) => Some((base, false)),
        Clip::Whole if !layer::is_clipped(&n.plugin_data) => Some((target, false)),
        Clip::Whole | Clip::Hidden => None,
    }
}

/// The clipped layers of `doc` that are not paintings (a painting's pixels are cut instead), each
/// run of them one above the other with the layer they show through; and those that show nothing,
/// their layer being hidden. Of a run with layers among `named`, only those: the rest of it is not
/// what is asked for.
fn runs(doc: &Document, named: &[NodeId]) -> (Vec<(NodeId, Vec<NodeId>)>, Vec<NodeId>) {
    let (mut runs, mut hidden): (Vec<(NodeId, Vec<NodeId>)>, Vec<NodeId>) = (Vec::new(), Vec::new());
    let named: BTreeSet<NodeId> = named.iter().copied().collect();
    for parent in doc.nodes().filter(|p| p.children.len() > 1) {
        let mut open: Option<(NodeId, Vec<NodeId>)> = None;
        for id in parent.paint_order() {
            let Some(n) = doc.node(id) else { continue };
            let by = if layer::is_clipped(&n.plugin_data) && !layer::is_paint(&n.plugin_data) { clip(doc, n) } else { Clip::Whole };
            match by {
                Clip::By(base) => {
                    if let Some((_, run)) = open.as_mut().filter(|(b, _)| *b == base) {
                        run.push(id);
                    } else {
                        runs.extend(open.replace((base, vec![id])));
                    }
                }
                Clip::Hidden => hidden.push(id),
                Clip::Whole => runs.extend(open.take()),
            }
        }
        runs.extend(open);
    }
    for (_, run) in &mut runs {
        if run.iter().any(|id| named.contains(id)) {
            run.retain(|id| named.contains(id));
        }
    }
    (runs, hidden)
}

/// Whether [`grouped`] has anything to do in `doc`.
pub(super) fn any(doc: &Document) -> bool {
    doc.nodes().any(|n| layer::is_clipped(&n.plugin_data) && !layer::is_paint(&n.plugin_data))
}

/// Makes of `flat` (a copy of `doc` for an export) a document that says with masks what `doc` says
/// with clipped layers: each run of them goes into a group of its own, over a copy of the layer
/// they show through as the group's mask; those of a hidden layer are hidden. `ids` (the layers
/// exported) with each of those layers given as its group.
pub(super) fn grouped(doc: &Document, flat: &mut Document, ids: &[NodeId]) -> Vec<NodeId> {
    let (runs, hidden) = runs(doc, ids);
    for id in hidden {
        if let Some(n) = flat.node_mut(id) {
            n.visible = false;
        }
    }
    for (base, run) in runs {
        let _ = group(flat, base, &run);
    }
    let mut seen = BTreeSet::new();
    let as_group = |id: &NodeId| {
        let parent = flat.node(*id).and_then(|n| n.parent).filter(|p| flat.node(*p).is_some_and(|g| g.plugin_data.contains_key(GROUP_KEY)));
        parent.unwrap_or(*id)
    };
    ids.iter().map(as_group).filter(|id| seen.insert(*id)).collect()
}

/// Puts the layers of `run` (bottom to top, all in one parent) in a new group where the lowest of
/// them is, over a copy of `base` as the group's mask. None, with `flat` as it was but for an empty
/// group taken away again, when it can't be done.
fn group(flat: &mut Document, base: NodeId, run: &[NodeId]) -> Option<()> {
    let parent = flat.node(*run.first()?)?.parent?;
    let at = run.iter().filter_map(|id| flat.index_in_parent(*id)).min()?;
    let gid = flat.alloc_id();
    let mut g = Node::new(gid, NodeKind::Group, "Clip", 0.0, 0.0);
    g.plugin_data.insert(GROUP_KEY.to_string(), "1".to_string());
    flat.insert(g, parent, Some(at)).ok()?;
    let Ok(mask) = flat.duplicate_into(base, gid, None) else {
        let _ = flat.remove(gid);
        return None;
    };
    if let Some(m) = flat.node_mut(mask) {
        m.is_mask = true;
        m.mask_type = figcraft_doc::MaskType::Alpha;
        m.locked = false;
    }
    for id in run {
        if flat.reparent(*id, gid, None).is_ok()
            && let Some(n) = flat.node_mut(*id)
        {
            n.plugin_data.remove(layer::CLIP_KEY);
        }
    }
    // The group's box is the one round what it holds, as a group's is.
    let kids = flat.node(gid)?.children.clone();
    let boxes = kids.iter().filter_map(|k| flat.node(*k)).map(|k| figcraft_geom::transform_rect_bbox(k.transform, k.local_rect()));
    let round = boxes.filter(|b| [b.x0, b.y0, b.x1, b.y1].iter().all(|v| v.is_finite())).reduce(|a: Rect, b| a.union(b))?;
    for k in kids {
        if let Some(n) = flat.node_mut(k) {
            n.transform = Affine::translate((-round.x0, -round.y0)) * n.transform;
        }
    }
    let g = flat.node_mut(gid)?;
    g.transform = Affine::translate((round.x0, round.y0));
    (g.width, g.height) = (round.width(), round.height());
    Some(())
}
