//! Graybox (G21.6): the layer right-click menu as Figma has it on Windows (watched in the owner's
//! scratch file): no Bring forward / Send backward (the shortcuts stay), no Delete; Ungroup only
//! for a group or a frame, Remove all auto layout only with auto layout, Detach instance only for
//! an instance; Convert to section / frame above Group selection; Rename after them.

use figcraft_doc::{Document, NodeId, NodeKind};

use crate::i18n::tr;

/// Ids Figma's menu doesn't list.
const LEFT_OUT: [&str; 3] = ["arrange.forward", "arrange.backward", "edit.delete"];

/// Reorders and trims the menu's `entries` (label, command id; "-" is a separator) for the layers
/// `ids` it was opened on.
pub(crate) fn adjust<'a>(doc: Option<&Document>, ids: &[NodeId], entries: &mut Vec<(&'a str, &'a str)>) {
    if ids.is_empty() || !entries.iter().any(|e| e.1 == "object.group") {
        return;
    }
    let kinds: Vec<&NodeKind> = ids.iter().filter_map(|i| doc.and_then(|d| d.node(*i))).map(|n| &n.kind).collect();
    let any = |f: &dyn Fn(&NodeKind) -> bool| kinds.iter().any(|k| f(k));
    let ungroups = any(&|k| matches!(k, NodeKind::Group | NodeKind::Frame));
    let instance = any(&|k| matches!(k, NodeKind::Instance { .. }));
    let auto = ids.iter().filter_map(|i| doc.and_then(|d| d.node(*i))).any(|n| n.layout.is_some());
    entries.retain(|(_, id)| {
        !(LEFT_OUT.contains(id)
            || (*id == "object.ungroup" && !ungroups)
            || (*id == "component.detach" && !instance)
            || (*id == "layout.removeAll" && !auto))
    });
    // Convert to section / frame leads the grouping block.
    if let Some(at) = entries.iter().position(|e| matches!(e.1, "object.convertToSection" | "object.convertToFrame")) {
        let entry = entries.remove(at);
        if let Some(group) = entries.iter().position(|e| e.1 == "object.group") {
            entries.insert(group, entry);
        }
    }
    // Rename after Group / Frame selection and Ungroup, before Flatten.
    if !entries.iter().any(|e| e.1 == "object.rename")
        && let Some(at) = entries.iter().position(|e| e.1 == "vector.flatten")
    {
        entries.insert(at, (tr("Rename"), "object.rename"));
    }
    tidy(entries);
}

/// No separator first, last or twice in a row.
fn tidy(entries: &mut Vec<(&str, &str)>) {
    let mut out: Vec<(&str, &str)> = Vec::with_capacity(entries.len());
    for e in entries.drain(..) {
        let sep = e.0 == "-";
        if sep && out.last().is_none_or(|l| l.0 == "-") {
            continue;
        }
        out.push(e);
    }
    while out.last().is_some_and(|l| l.0 == "-") {
        out.pop();
    }
    *entries = out;
}

#[cfg(test)]
mod tests {
    use super::*;
    use figcraft_engine::Session;
    use serde_json::json;

    fn menu() -> Vec<(&'static str, &'static str)> {
        vec![
            ("Copy", "edit.copy"),
            ("-", ""),
            ("Bring to front", "arrange.front"),
            ("Bring forward", "arrange.forward"),
            ("Send backward", "arrange.backward"),
            ("Send to back", "arrange.back"),
            ("-", ""),
            ("Group selection", "object.group"),
            ("Frame selection", "object.frameSelection"),
            ("Wrap in new section", "object.wrapInSection"),
            ("Convert to section", "object.convertToSection"),
            ("Ungroup", "object.ungroup"),
            ("Flatten", "vector.flatten"),
            ("-", ""),
            ("Add auto layout", "layout.add"),
            ("Remove all auto layout", "layout.removeAll"),
            ("Create component", "component.create"),
            ("Detach instance", "component.detach"),
            ("-", ""),
            ("Delete", "edit.delete"),
        ]
    }

    fn ids(e: &[(&str, &str)]) -> Vec<String> {
        e.iter().map(|x| if x.0 == "-" { "-".to_string() } else { x.1.to_string() }).collect()
    }

    #[test]
    fn a_rectangle_gets_figmas_list() {
        let mut s = Session::new();
        let r =
            figcraft_doc::NodeId(s.execute("shape.rectangle", &json!({"x": 0, "y": 0, "width": 10, "height": 10})).unwrap()["id"].as_u64().unwrap());
        let mut e = menu();
        adjust(s.doc().ok(), &[r], &mut e);
        assert_eq!(
            ids(&e),
            [
                "edit.copy",
                "-",
                "arrange.front",
                "arrange.back",
                "-",
                "object.convertToSection",
                "object.group",
                "object.frameSelection",
                "object.wrapInSection",
                "object.rename",
                "vector.flatten",
                "-",
                "layout.add",
                "component.create"
            ]
        );
    }

    #[test]
    fn a_frame_with_auto_layout_keeps_ungroup_and_remove_auto_layout() {
        let mut s = Session::new();
        let f =
            figcraft_doc::NodeId(s.execute("frame.create", &json!({"x": 0, "y": 0, "width": 100, "height": 100})).unwrap()["id"].as_u64().unwrap());
        s.execute("select.set", &json!({"ids": [f]})).unwrap();
        s.execute("layout.add", &json!({})).unwrap();
        let mut e = menu();
        adjust(s.doc().ok(), &[f], &mut e);
        let got = ids(&e);
        assert!(got.contains(&"object.ungroup".into()) && got.contains(&"layout.removeAll".into()), "{got:?}");
        assert!(!got.contains(&"component.detach".into()) && !got.contains(&"edit.delete".into()));
    }

    #[test]
    fn the_empty_canvas_menu_is_left_alone() {
        let mut e = vec![("Paste here", "edit.paste"), ("-", ""), ("Select all", "select.all")];
        adjust(None, &[], &mut e);
        assert_eq!(e.len(), 3);
    }
}
