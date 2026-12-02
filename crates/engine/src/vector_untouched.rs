//! Graybox: leaving vector edit mode with nothing edited leaves the layers as they were (G21). A
//! line (or a rectangle, an ellipse…) became a vector the moment Enter or a double-click opened it
//! for editing, and stayed one after Esc: its box then showed four handles and "W × H". Figma keeps
//! a line a line until one of its points is moved.

use figcraft_doc::NodeKind;

use crate::Session;
use crate::vectoredit::ensure_vector;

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
