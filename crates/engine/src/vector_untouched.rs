//! Graybox: leaving vector edit mode with nothing edited leaves the layers as they were (G21). A
//! line (or a rectangle, an ellipse…) became a vector the moment Enter or a double-click opened it
//! for editing, and stayed one after Esc: its box then showed four handles and "W × H". Figma keeps
//! a line a line until one of its points is moved.

use figcraft_doc::NodeKind;

use crate::Session;
use crate::vectoredit::{edit, ensure_vector, ops};

/// The label `vectoredit::begin_many` gives the undo step that turned the layers into vectors.
const CONVERTED: &str = "Edit vector";

/// When the last undo step is the conversion edit mode made and the document is still just that
/// conversion, take the step back: the layers are what they were before, and no empty step stays
/// in the history. Call while edit mode is still on.
pub(crate) fn restore(s: &mut Session) {
    let Ok(ds) = s.ds() else { return };
    if s.live_doc(ds.uid) {
        return;
    }
    let Some(ve) = ds.vector_edit.as_ref() else { return };
    let Some(top) = ds.history.undo.last().filter(|t| t.label == CONVERTED) else { return };
    let mut probe = (*top.doc).clone();
    for part in ve.parts() {
        let was_vector = probe.node(part.id).is_none_or(|n| matches!(n.kind, NodeKind::Vector { .. }));
        if !was_vector && ensure_vector(&mut probe, part.id).is_err() {
            return;
        }
    }
    if probe != *ds.doc {
        return;
    }
    let before = top.doc.clone();
    let Ok(ds) = s.ds_mut() else { return };
    ds.doc = before;
    ds.history.undo.pop();
    ds.revision += 1;
}

/// The pen's path ends on a point with no segment (a single click, then Esc): Figma drops that
/// point, Graybox kept it in the layer, a stray point the layer's box could reach (G21). Removes
/// it, taking back its undo step when that step only added it. Call before the anchor is cleared.
pub(crate) fn drop_lone_point(s: &mut Session) {
    let Ok(ds) = s.ds() else { return };
    let Some(ve) = ds.vector_edit.as_ref() else { return };
    let (id, Some(v)) = (ve.id, ve.anchor) else { return };
    let Some(NodeKind::Vector { network }) = ds.doc.node(id).map(|n| &n.kind) else { return };
    if v >= network.vertices.len() || network.segments.iter().any(|g| g.a == v || g.b == v) {
        return;
    }
    // The last point of the layer stays: a layer with nothing left is the pen's own business.
    if network.vertices.len() < 2 {
        return;
    }
    let mut probe = (*ds.doc).clone();
    if edit(&mut probe, id, |net| ops::delete_vertices(net, &[v], false)).is_err() {
        return;
    }
    let undone = !s.live_doc(ds.uid) && ds.history.undo.last().is_some_and(|t| *t.doc == probe);
    let Ok(ds) = s.ds_mut() else { return };
    if undone {
        ds.history.undo.pop();
    }
    ds.doc = std::sync::Arc::new(probe);
    if let Some(ve) = ds.vector_edit.as_mut() {
        ve.vertices.retain(|x| *x != v);
        for x in &mut ve.vertices {
            if *x > v {
                *x -= 1;
            }
        }
    }
    ds.revision += 1;
}
