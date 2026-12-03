//! Graybox painting (G20.3): the paintings stacked in one place are its layers, as in Photoshop's
//! and Procreate's Layers panel. The owner: "a button to create a layer, show or hide a layer,
//! delete it, change its opacity, and everything else."
//!
//! A painting's stack is the paintings right above and below it in its parent that cover the same
//! box (the lines the pencil drew inside a shape, between them, don't break it): what Paint inside
//! made in a shape, a frame or on the page, and the layers made over it with [`above`]. Each is an
//! ordinary layer of the document (shown, hidden, renamed, reordered, deleted, its opacity and
//! blend mode set as any other); `paint.above` adds one and `paint.merge` merges one down.

use std::collections::BTreeSet;

use figcraft_doc::{Document, NodeId, NodeKind};
use figcraft_geom::Rect;
use figcraft_paint::{PaintLayer, layer};
use serde_json::{Value, json};

use super::{create, image, layer_of, let_go, store};
use crate::automation::params::{boolean, opt_id};
use crate::cmd::CommandSpec;
use crate::{Result, Session, bad, spec};

/// How far apart two boxes' sides may be (page units) and still be the same place.
const SAME: f64 = 0.5;
/// The most layers a stack lists.
const MOST: usize = 256;

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        spec!(
            "paint.stack",
            "Paintings stacked here",
            "{id? (a painting; default the selected one)}  the paintings stacked in the same place as it: right above and below it in its parent, covering the same box (lines drawn inside a shape between them don't break it), top first → {ids}",
            false,
            stack_cmd
        ),
        spec!(
            "paint.above",
            "New paint layer",
            "{id? (a painting; default the selected one), select? (default true)}  a clear painting right above it: the same box, place, resolution and clipping, a new layer of its stack (paint.stack) → {id}",
            true,
            above
        ),
        spec!(
            "paint.merge",
            "Merge down",
            "{id? (a painting; default the selected one)}  merges the painting into the one right below it in its stack, as it shows there (its opacity and blend mode, as much as shows through when clipped to it); it is then gone and the one below is selected. One undo step → {id (the one it merged into)}",
            true,
            merge
        ),
        // (G20.4: the colour panel pinned while painting)
        spec!(
            "paint.color.pin",
            "Pin the colour panel",
            "{on? (default: the other way round)}  docks the paint colour panel (the colour square, hue, fields, styles and recent colours) at the top of the Design panel while painting, or gives it back to the pill's colour button; kept with the person's settings → what was asked",
            false,
            pin
        ),
    ]
}

/// `paint.color.pin`: the app pins or lets go of the colour panel (G20.4).
fn pin(s: &mut Session, p: &Value) -> Result<Value> {
    let asked = match p.get("on") {
        None | Some(Value::Null) => json!({}),
        Some(v) => json!({"on": crate::automation::params::bool_of(v).ok_or_else(|| bad("paint.color.pin", "`on` must be true or false"))?}),
    };
    s.request_ui("paint.color.pin", asked.clone());
    Ok(asked)
}

/// Whether layer `n` is a painting of its own (an instance shows its main's).
fn painting(n: &figcraft_doc::Node) -> bool {
    layer::is_paint(&n.plugin_data) && !matches!(n.kind, NodeKind::Instance { .. })
}

fn near(a: Rect, b: Rect) -> bool {
    [a.x0 - b.x0, a.y0 - b.y0, a.x1 - b.x1, a.y1 - b.y1].iter().all(|d| d.abs() <= SAME)
}

/// The paintings stacked with painting `id`, bottom first (`id` among them). Empty when `id` is
/// no painting.
pub fn stack(doc: &Document, id: NodeId) -> Vec<NodeId> {
    let Some(n) = doc.node(id).filter(|n| painting(n)) else { return Vec::new() };
    let Some(parent) = n.parent.and_then(|p| doc.node(p)) else { return vec![id] };
    let Some(place) = doc.world_bounds(id) else { return vec![id] };
    let order: Vec<NodeId> = parent.paint_order().collect();
    let Some(at) = order.iter().position(|i| *i == id) else { return vec![id] };
    // Some(true): one of the stack; Some(false): passed over; None: the stack ends there.
    let joins = |i: &NodeId| -> Option<bool> {
        let k = doc.node(*i)?;
        if painting(k) {
            return doc.world_bounds(*i).filter(|b| near(*b, place)).map(|_| true);
        }
        (layer::is_clipped(&k.plugin_data)).then_some(false)
    };
    let mut below: Vec<NodeId> = Vec::new();
    for i in order.iter().take(at).rev() {
        match joins(i) {
            Some(true) => below.push(*i),
            Some(false) => {}
            None => break,
        }
    }
    below.reverse();
    let mut out = below;
    out.push(id);
    for i in order.iter().skip(at + 1) {
        match joins(i) {
            Some(true) => out.push(*i),
            Some(false) => {}
            None => break,
        }
        if out.len() >= MOST {
            break;
        }
    }
    out
}

/// The painting `p` names (`id`), or the one selected.
fn which(cmd: &str, s: &Session, p: &Value) -> Result<NodeId> {
    let id = match opt_id(cmd, p, "id")? {
        Some(id) => id,
        None => match s.selection().as_slice() {
            [one] => *one,
            _ => return Err(bad(cmd, "select one painting, or give its `id`")),
        },
    };
    let n = s.doc()?.get(id)?;
    if !painting(n) {
        return Err(bad(cmd, format!("layer {} isn't a painting", id.0)));
    }
    Ok(id)
}

fn stack_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    let id = which("paint.stack", s, p)?;
    let ids: Vec<u64> = stack(s.doc()?, id).iter().rev().map(|i| i.0).collect();
    Ok(json!({"ids": ids}))
}

/// A name for a new painting: "Painting N", the first N no painting of the file has (G20.5; as
/// Procreate names a new layer "Layer N").
pub(super) fn new_name(doc: &Document) -> String {
    let names: BTreeSet<&str> = doc.nodes().filter(|n| layer::is_paint(&n.plugin_data)).map(|n| n.name.as_str()).collect();
    (1..=names.len() + 1).map(|k| format!("Painting {k}")).find(|n| !names.contains(n.as_str())).unwrap_or_else(|| "Painting".into())
}

/// The pixel size a painting's name of old says: "Painting 400×360", the name it was given before
/// G20.5.
fn sized_name(name: &str) -> Option<(u32, u32)> {
    let (w, h) = name.strip_prefix("Painting ")?.split_once('×')?;
    let number = |t: &str| (!t.is_empty() && t.len() <= 9 && t.bytes().all(|b| b.is_ascii_digit())).then(|| t.parse().ok()).flatten();
    Some((number(w)?, number(h)?))
}

/// G20.5: a painting still named by the size it was made at ("Painting 400×360") that is no longer
/// that size is named again "Painting N", in the edit that resized it (its undo step). A name the
/// person gave, or one that still says the size, is kept.
pub(super) fn rename_resized(doc: &mut Document, ids: impl IntoIterator<Item = NodeId>) {
    for id in ids {
        let Some(n) = doc.node(id).filter(|n| painting(n)) else { continue };
        let (Some(said), Some(paint)) = (sized_name(&n.name), PaintLayer::load(&n.plugin_data)) else { continue };
        if said == (paint.width, paint.height) || super::in_instance(doc, id) {
            continue;
        }
        let name = new_name(doc);
        if let Some(n) = doc.node_mut(id) {
            n.name = name;
        }
    }
}

fn above(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.above";
    let id = which(cmd, s, p)?;
    let select = boolean(p, "select").unwrap_or(true);
    let doc = s.doc()?;
    let n = doc.get(id)?;
    let paint = layer_of(cmd, doc, id)?;
    let parent = n.parent.ok_or_else(|| bad(cmd, "this painting has no parent"))?;
    if super::in_instance(doc, parent) {
        return Err(bad(cmd, "this painting belongs to a component: paint its main component"));
    }
    let index = doc.index_in_parent(id).ok_or_else(|| bad(cmd, "this painting isn't in its parent"))? + 1;
    let name = new_name(doc);
    let (transform, width, height) = (n.transform, n.width, n.height);
    let (constraints, absolute, clipped) = (n.constraints, n.child_layout.absolute, layer::is_clipped(&n.plugin_data));
    let anchored = doc.game.anchored.contains(&id);
    let params = json!({"width": paint.width, "height": paint.height, "scale": paint.scale(), "parent": parent.0, "index": index, "name": name, "select": select});
    let made = create(s, &params)?;
    let new = crate::automation::params::id(&made, "id").ok_or_else(|| bad(cmd, "the painting wasn't made"))?;
    let doc = s.doc_mut()?;
    if anchored {
        doc.game.anchored.insert(new);
    }
    let m = doc.get_mut(new)?;
    (m.transform, m.width, m.height) = (transform, width, height);
    m.constraints = constraints;
    m.child_layout.absolute = absolute;
    layer::set_flag(&mut m.plugin_data, layer::CLIP_KEY, clipped);
    Ok(json!({"id": new.0}))
}

fn merge(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.merge";
    let id = which(cmd, s, p)?;
    let doc = s.doc()?;
    let st = stack(doc, id);
    let at = st.iter().position(|i| *i == id).unwrap_or(0);
    let Some(lower) = at.checked_sub(1).and_then(|k| st.get(k)).copied() else {
        return Err(bad(cmd, "there is no painting below this one to merge it into"));
    };
    let (up, low) = (doc.get(id)?, doc.get(lower)?);
    if !up.visible || !low.visible {
        return Err(bad(cmd, "a hidden layer isn't merged: show it first"));
    }
    if super::in_instance(doc, lower) {
        return Err(bad(cmd, "this painting belongs to a component: paint its main component"));
    }
    let mut next = layer_of(cmd, doc, lower)?;
    let pixels = figcraft_render::paint_layer::merged(doc, id, lower).ok_or_else(|| bad(cmd, "these two paintings can't be merged"))?;
    let changes = next.changes(0, 0, &pixels, image(doc));
    let were: BTreeSet<String> = next.keys().chain(PaintLayer::load(&up.plugin_data).iter().flat_map(|u| u.keys())).map(str::to_string).collect();
    let doc = s.doc_mut()?;
    store(cmd, doc, &mut next, changes)?;
    next.save(&mut doc.get_mut(lower)?.plugin_data);
    doc.remove(id)?;
    let now: BTreeSet<String> = next.keys().map(str::to_string).collect();
    let_go(doc, were.difference(&now).cloned().collect());
    s.set_selection(vec![lower]);
    Ok(json!({"id": lower.0}))
}
