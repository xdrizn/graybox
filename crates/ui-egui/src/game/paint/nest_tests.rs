//! Paint layers in the left Layers panel (G20.8): a painting clipped to the layer below it (a
//! shape painted inside) is listed under that layer's row, indented, top first, behind the row's
//! disclosure triangle, as Figma lists a frame's children; a painting inside a frame stays the
//! frame's child. A click on such a row paints on that layer, as the right sidebar's Layers do.

use egui::Key;
use egui::accesskit::Role;
use figcraft_doc::NodeId;
use figcraft_engine::Session;
use serde_json::json;

use super::super::Mode;
use super::{Fake, Ui, frames};

fn id(v: serde_json::Value) -> NodeId {
    NodeId(v["id"].as_u64().unwrap())
}

/// The rows of the left Layers panel as a screen reader gets them, top to bottom: name, indent
/// level, and whether the row is open (None: no triangle).
fn rows(u: &mut Ui) -> Vec<(String, usize, Option<bool>)> {
    u.ctx.enable_accesskit();
    u.frame(vec![]);
    let out = u.frame_output(vec![]);
    let mut rows: Vec<_> = out
        .platform_output
        .accesskit_update
        .unwrap()
        .nodes
        .into_iter()
        .map(|(_, n)| n)
        .filter(|n| n.role() == Role::TreeItem)
        .map(|n| (n.bounds().map_or(0.0, |b| b.y0), (n.label().unwrap_or("").to_string(), n.level().unwrap_or(0), n.is_expanded())))
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows.into_iter().map(|(_, r)| r).collect()
}

fn row(name: &str, level: usize, open: Option<bool>) -> (String, usize, Option<bool>) {
    (name.to_string(), level, open)
}

struct Scene {
    u: Ui,
    card: NodeId,
    badge: NodeId,
    /// The painting inside Card, and the one made above it (both clipped to Card).
    p: NodeId,
    q: NodeId,
    screen: NodeId,
}

/// "Badge" (bottom), "Card" with two paintings riding on it, and a frame "Screen" with a
/// painting inside; nothing selected, every row closed.
fn scene() -> Scene {
    let mut s = Session::new();
    let badge = id(s.execute("shape.ellipse", &json!({"x": 0, "y": 200, "width": 40, "height": 30, "name": "Badge"})).unwrap());
    let card = id(s.execute("shape.rectangle", &json!({"x": 0, "y": 0, "width": 120, "height": 80, "name": "Card"})).unwrap());
    let screen = id(s.execute("node.create", &json!({"type": "frame", "x": 300, "y": 0, "width": 100, "height": 100, "name": "Screen"})).unwrap());
    let p = id(s.execute("paint.inside", &json!({"id": card.0})).unwrap());
    let q = id(s.execute("paint.above", &json!({"id": p.0})).unwrap());
    let in_frame = id(s.execute("paint.inside", &json!({"id": screen.0})).unwrap());
    s.execute("object.rename", &json!({"ids": [p.0], "name": "Lines"})).unwrap();
    s.execute("object.rename", &json!({"ids": [q.0], "name": "Shading"})).unwrap();
    s.execute("object.rename", &json!({"ids": [in_frame.0], "name": "Sketch"})).unwrap();
    s.execute("select.none", &json!({})).unwrap();
    let mut u = Ui::new(s);
    u.app.paint.studio = Box::new(Fake::default());
    u.app.ui.expanded.clear();
    frames(&mut u, 2);
    Scene { u, card, badge, p, q, screen }
}

#[test]
fn paintings_on_a_shape_are_listed_under_it_top_first() {
    let Scene { mut u, card, screen, .. } = scene();
    // Closed: the shape's row has a triangle, its paintings aren't listed.
    assert_eq!(rows(&mut u), vec![row("Screen", 1, Some(false)), row("Card", 1, Some(false)), row("Badge", 1, None)]);
    // Open: under it, one level in, top first; the frame's painting is its child as before.
    u.app.ui.expanded.extend([card, screen]);
    let want = vec![
        row("Screen", 1, Some(true)),
        row("Sketch", 2, None),
        row("Card", 1, Some(true)),
        row("Shading", 2, None),
        row("Lines", 2, None),
        row("Badge", 1, None),
    ];
    assert_eq!(rows(&mut u), want);
    // Hiding the shape keeps them there.
    u.app.run("object.toggleVisible", json!({"ids": [card.0], "visible": false}));
    assert_eq!(rows(&mut u), want);
}

#[test]
fn selecting_a_painting_opens_its_shapes_row_and_left_goes_back_to_the_shape() {
    let Scene { mut u, card, p, .. } = scene();
    u.app.run("select.set", json!({"ids": [p.0]}));
    frames(&mut u, 2);
    assert!(u.app.ui.expanded.contains(&card), "its row is opened to show it");
    assert!(rows(&mut u).contains(&row("Lines", 2, None)));
    assert!(crate::panels::layers::key_nav(&mut u.app, Key::ArrowLeft, false));
    assert_eq!(u.app.session.selection(), vec![card]);
}

#[test]
fn a_click_on_a_painting_row_in_paint_mode_paints_on_it() {
    let Scene { mut u, p, q, .. } = scene();
    u.app.run("paint.mode", json!({"id": q.0}));
    frames(&mut u, 3);
    assert_eq!(u.app.paint.mode, Mode::Edit(q));
    let at = u.row_at(p);
    u.button(at, true);
    u.button(at, false);
    frames(&mut u, 3);
    assert_eq!(u.app.session.selection(), vec![p]);
    assert_eq!(u.app.paint.mode, Mode::Edit(p), "the layer clicked is the one painted on, as in the right sidebar");
}

#[test]
fn a_layer_dropped_above_the_shapes_row_goes_above_its_paintings() {
    let Scene { mut u, card, badge, p, q, .. } = scene();
    u.app.ui.expanded.insert(card);
    frames(&mut u, 2);
    let (top, next) = (u.row_at(card), u.row_at(q));
    let from = u.row_at(badge);
    // the top edge of Card's row
    let to = egui::pos2(top.x, top.y - (next.y - top.y) * 0.4);
    u.drag_to(from, to);
    u.button(to, false);
    frames(&mut u, 2);
    let doc = u.app.session.doc().unwrap();
    let page = u.app.session.ds().unwrap().page;
    let order: Vec<NodeId> = doc.node(page).unwrap().children.iter().copied().filter(|c| [card, p, q, badge].contains(c)).collect();
    assert_eq!(order, vec![card, p, q, badge], "above the paintings, which still ride on Card");
}
