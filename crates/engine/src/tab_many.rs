//! Graybox (G21.5): Tab and Shift+Tab with several layers selected, as Figma does them (watched in
//! the owner's scratch file): Tab keeps only the selected layer highest in the Layers panel,
//! Shift+Tab the lowest, whichever order they were selected in.

use figcraft_doc::{Document, NodeId};

/// The layers under `root` in Layers panel order: each layer above what it holds, the frontmost
/// (last) child first.
fn panel_order(doc: &Document, root: NodeId) -> Vec<NodeId> {
    let mut out = Vec::new();
    let mut stack: Vec<NodeId> = doc.node(root).map(|n| n.children.clone()).unwrap_or_default();
    // Popping takes the last child first, which is the top of the panel.
    while let Some(id) = stack.pop() {
        out.push(id);
        if let Some(n) = doc.node(id) {
            stack.extend(n.children.iter().copied());
        }
    }
    out
}

/// With several layers selected, the one Tab (`dir` > 0) or Shift+Tab keeps; None otherwise.
pub(crate) fn pick(doc: &Document, page: NodeId, sel: &[NodeId], dir: i64) -> Option<NodeId> {
    if sel.len() < 2 {
        return None;
    }
    let order = panel_order(doc, page);
    let mut listed = order.iter().filter(|id| sel.contains(id));
    if dir > 0 { listed.next() } else { listed.next_back() }.copied()
}

#[cfg(test)]
mod tests {
    use crate::Session;
    use serde_json::json;

    fn id(v: &serde_json::Value) -> figcraft_doc::NodeId {
        figcraft_doc::NodeId(v["id"].as_u64().unwrap())
    }

    #[test]
    fn tab_keeps_the_highest_selected_layer_and_shift_tab_the_lowest() {
        let mut s = Session::new();
        let rect = |s: &mut Session, x: i64| id(&s.execute("shape.rectangle", &json!({"x": x, "y": 0, "width": 10, "height": 10})).unwrap());
        let (a, b, c, _d) = (rect(&mut s, 0), rect(&mut s, 20), rect(&mut s, 40), rect(&mut s, 60));
        // Panel, top to bottom: _d, c, b, a. Selected in either order, Tab keeps c, Shift+Tab a.
        for sel in [vec![a, b, c], vec![c, a, b]] {
            s.execute("select.set", &json!({"ids": sel})).unwrap();
            s.execute("select.next", &json!({})).unwrap();
            assert_eq!(s.selection(), vec![c], "Tab from {sel:?}");
            s.execute("select.set", &json!({"ids": sel})).unwrap();
            s.execute("select.previous", &json!({})).unwrap();
            assert_eq!(s.selection(), vec![a], "Shift+Tab from {sel:?}");
        }
        // One layer: the next one down the panel, as before.
        s.execute("select.set", &json!({"ids": [c]})).unwrap();
        s.execute("select.next", &json!({})).unwrap();
        assert_eq!(s.selection(), vec![b]);
    }

    #[test]
    fn nested_layers_come_below_their_parent() {
        let mut s = Session::new();
        let f = id(&s.execute("frame.create", &json!({"x": 0, "y": 0, "width": 100, "height": 100})).unwrap());
        let inner = id(&s.execute("shape.rectangle", &json!({"x": 10, "y": 10, "width": 10, "height": 10, "parent": f})).unwrap());
        let top = id(&s.execute("shape.rectangle", &json!({"x": 200, "y": 0, "width": 10, "height": 10})).unwrap());
        // Panel: top, f, inner.
        s.execute("select.set", &json!({"ids": [inner, top]})).unwrap();
        s.execute("select.next", &json!({})).unwrap();
        assert_eq!(s.selection(), vec![top]);
        s.execute("select.set", &json!({"ids": [top, inner]})).unwrap();
        s.execute("select.previous", &json!({})).unwrap();
        assert_eq!(s.selection(), vec![inner]);
    }
}
