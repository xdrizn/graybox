//! The Corner style picker at radius 0 and the frame shape buttons (G19), driven headless through
//! the Design panel and the keyboard.

use egui::{Event, Key, Modifiers, Pos2};
use figcraft_doc::{NodeId, NodeKind, frame_shape};
use figcraft_engine::Session;
use figcraft_engine::cmd::frame_shape as shape_cmd;
use serde_json::{Value, json};

use super::{FLAT_HINT, OWN_HINT};
use crate::layers_drag_tests::Ui;

fn id_of(v: &Value) -> NodeId {
    NodeId(v["id"].as_u64().unwrap())
}

/// A frame 200 × 120 holding a rectangle, the frame selected.
fn framed() -> (Ui, NodeId, NodeId) {
    let mut s = Session::new();
    let frame = id_of(&s.execute("frame.create", &json!({"x": 100, "y": 100, "width": 200, "height": 120})).unwrap());
    let inner = id_of(&s.execute("shape.rectangle", &json!({"parent": frame, "x": 20, "y": 20, "width": 60, "height": 40})).unwrap());
    s.execute("select.set", &json!({"ids": [frame]})).unwrap();
    (Ui::new(s), frame, inner)
}

/// Everything the panels say (labels and texts), as a screen reader finds it.
fn said(u: &mut Ui) -> Vec<String> {
    u.ctx.enable_accesskit();
    u.frame(vec![]);
    let out = u.frame_output(vec![]);
    let nodes = out.platform_output.accesskit_update.expect("an AccessKit update").nodes;
    nodes.iter().flat_map(|(_, n)| [n.label().map(str::to_owned), n.value().map(str::to_owned)]).flatten().collect()
}

/// The middle of the button called `label`.
fn button(u: &mut Ui, label: &str) -> Pos2 {
    u.ctx.enable_accesskit();
    u.frame(vec![]);
    let out = u.frame_output(vec![]);
    let nodes = out.platform_output.accesskit_update.expect("an AccessKit update").nodes;
    let n = nodes.iter().map(|(_, n)| n).find(|n| n.role() == egui::accesskit::Role::Button && n.label() == Some(label)).expect(label);
    let b = n.bounds().expect("bounds");
    egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)
}

fn click(u: &mut Ui, p: Pos2) {
    u.frame(vec![Event::PointerMoved(p)]);
    u.button(p, true);
    u.button(p, false);
    u.frame(vec![]);
}

fn key(u: &mut Ui, k: Key) {
    u.frame(vec![Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    u.frame(vec![Event::Key { key: k, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE }]);
}

fn has_shape(u: &Ui, id: NodeId) -> bool {
    frame_shape::has(u.app.session.doc().unwrap().node(id).unwrap())
}

fn helpers(u: &Ui) -> usize {
    let doc = u.app.session.doc().unwrap();
    let on_page = doc.node(u.app.session.page().unwrap()).map(|p| p.children.clone()).unwrap_or_default();
    on_page.into_iter().filter(|id| doc.node(*id).is_some_and(|n| n.plugin_data.contains_key(shape_cmd::HELPER_OF))).count()
}

#[test]
fn the_corner_style_picker_is_there_at_radius_0_and_says_when_the_style_shows() {
    let mut s = Session::new();
    let r = id_of(&s.execute("shape.rectangle", &json!({"x": 0, "y": 0, "width": 200, "height": 120})).unwrap());
    s.execute("select.set", &json!({"ids": [r]})).unwrap();
    let mut u = Ui::new(s);
    let all = said(&mut u);
    assert!(all.iter().any(|l| l == "Round"), "the picker, on Round, in {all:?}");
    assert!(!all.iter().any(|l| l == FLAT_HINT), "Round at radius 0 is the plain corner: nothing to say, {all:?}");
    // a style chosen at radius 0 is kept, and draws once there is a radius
    u.app.run("node.set", json!({"ids": [r], "props": {"cornerStyle": "chamfer"}}));
    let all = said(&mut u);
    assert!(all.iter().any(|l| l == "Chamfer"), "the style chosen in {all:?}");
    assert!(all.iter().any(|l| l == FLAT_HINT), "a style that draws nothing yet says why: {all:?}");
    u.app.run("node.set", json!({"ids": [r], "props": {"cornerRadius": 20}}));
    let all = said(&mut u);
    assert!(all.iter().any(|l| l == "Chamfer") && !all.iter().any(|l| l == FLAT_HINT), "with a radius the hint is gone: {all:?}");
    // a rectangle is no frame: no shape buttons
    assert!(!all.iter().any(|l| l == "Edit shape"));
}

#[test]
fn enter_on_a_frame_edits_its_shape_and_enter_again_leaves() {
    let (mut u, frame, _) = framed();
    key(&mut u, Key::Enter);
    let (edited, helper) = shape_cmd::editing(&u.app.session).expect("the frame's shape is being edited");
    assert_eq!(edited, frame);
    assert_eq!(u.app.session.selection(), vec![helper]);
    assert!(!has_shape(&u, frame), "nothing changed yet: the frame is still its rectangle");
    key(&mut u, Key::Enter);
    assert!(shape_cmd::editing(&u.app.session).is_none());
    assert_eq!(helpers(&u), 0, "the helper went with the editor");
    assert_eq!(u.app.session.selection(), vec![frame]);
    assert!(!has_shape(&u, frame));
}

#[test]
fn the_design_panel_edits_and_resets_a_frames_shape() {
    let (mut u, frame, _) = framed();
    let all = said(&mut u);
    assert!(all.iter().any(|l| l == "Edit shape") && !all.iter().any(|l| l == "Reset shape"), "{all:?}");
    let edit = button(&mut u, "Edit shape");
    click(&mut u, edit);
    assert_eq!(shape_cmd::editing(&u.app.session).map(|(f, _)| f), Some(frame));
    key(&mut u, Key::Escape);
    assert!(shape_cmd::editing(&u.app.session).is_none());
    // a frame with a shape of its own: the picker gives way to a line that says so, and Reset shape
    u.app.run("frame.shape.set", json!({"id": frame, "points": [[100, 0], [200, 120], [0, 120]]}));
    u.app.run("select.set", json!({"ids": [frame]}));
    assert!(has_shape(&u, frame));
    let all = said(&mut u);
    assert!(all.iter().any(|l| l == OWN_HINT) && !all.iter().any(|l| l == "Round"), "{all:?}");
    let undo = u.app.session.undo_depth().0;
    let reset = button(&mut u, "Reset shape");
    click(&mut u, reset);
    assert!(!has_shape(&u, frame));
    assert_eq!(u.app.session.undo_depth().0, undo + 1);
    let all = said(&mut u);
    assert!(all.iter().any(|l| l == "Round") && !all.iter().any(|l| l == "Reset shape"), "{all:?}");
}

#[test]
fn enter_on_an_instance_does_what_it_did() {
    let (mut u, frame, inner) = framed();
    let main = id_of(&u.app.run("component.create", json!({"ids": [frame]})).unwrap());
    let inst = id_of(&u.app.run("instance.place", json!({"component": main, "x": 400, "y": 100})).unwrap());
    assert!(matches!(u.app.session.doc().unwrap().node(inst).unwrap().kind, NodeKind::Instance { .. }));
    u.app.run("select.set", json!({"ids": [inst]}));
    u.frame(vec![]);
    let all = said(&mut u);
    assert!(!all.iter().any(|l| l == "Edit shape"), "an instance's shape is its main's: {all:?}");
    key(&mut u, Key::Enter);
    assert!(shape_cmd::editing(&u.app.session).is_none());
    assert_eq!(helpers(&u), 0);
    let sel = u.app.session.selection();
    assert!(sel != vec![inst] && sel != vec![inner], "Enter went into the instance: {sel:?}");
}

/// Enter that ends typing in a field of the Design panel is the field's: with a frame selected it
/// must not open the shape editor.
#[test]
fn enter_that_commits_a_field_does_not_edit_the_frames_shape() {
    let (mut u, frame, _) = framed();
    // the Width field, found as a screen reader finds it
    u.ctx.enable_accesskit();
    u.frame(vec![]);
    let out = u.frame_output(vec![]);
    let nodes = out.platform_output.accesskit_update.expect("an AccessKit update").nodes;
    let b = nodes.iter().map(|(_, n)| n).find(|n| n.label() == Some("Width")).and_then(|n| n.bounds()).expect("the Width field");
    let p = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
    u.button(p, true);
    u.button(p, false);
    u.frame(vec![]);
    assert!(u.ctx.memory(|m| m.focused()).is_some(), "the field has the keyboard");
    u.frame(vec![Event::Text("300".into())]);
    let enter = |pressed| Event::Key { key: Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    u.frame(vec![enter(true), enter(false)]);
    u.frame(vec![]);
    u.frame(vec![]);
    assert_eq!(u.app.session.doc().unwrap().node(frame).unwrap().width, 300.0, "the field took the number");
    assert!(shape_cmd::editing(&u.app.session).is_none(), "and Enter went no further");
    assert_eq!(u.app.session.selection(), vec![frame]);
    // Enter again, with no field to end: now it is the frame's
    key(&mut u, Key::Enter);
    assert_eq!(shape_cmd::editing(&u.app.session).map(|(f, _)| f), Some(frame));
}

/// The right-click menu on the selected layer `id`, as it is drawn.
fn menu(u: &mut Ui, id: NodeId) -> Vec<egui::Shape> {
    u.app.run("select.set", json!({"ids": [id.0]}));
    u.frame(vec![]);
    u.app.ui.context_menu = Some((Pos2::new(700.0, 300.0), vec![id]));
    u.frame(vec![]);
    crate::live_tests::flat(&u.frame_output(vec![]).shapes)
}

#[test]
fn the_right_click_menu_turns_a_shape_into_a_frame() {
    use crate::live_tests::{has_text, text_center};
    let mut s = Session::new();
    let star = id_of(&s.execute("shape.star", &json!({"x": 100, "y": 100, "width": 120, "height": 120})).unwrap());
    let text = id_of(&s.execute("node.create", &json!({"type": "text", "x": 300, "y": 100, "text": "Play"})).unwrap());
    let frame = id_of(&s.execute("frame.create", &json!({"x": 300, "y": 300, "width": 100, "height": 80})).unwrap());
    let mut u = Ui::new(s);
    u.frame(vec![]);
    // not for what is no shape
    for other in [text, frame] {
        let shapes = menu(&mut u, other);
        assert!(has_text(&shapes, "Frame selection") && !has_text(&shapes, super::TURN.0), "{other:?}");
        u.app.ui.context_menu = None;
        u.frame(vec![]);
    }
    // for a star, right under Frame selection
    let shapes = menu(&mut u, star);
    let y = |s: &str| text_center(&shapes, s).y;
    assert!(y("Frame selection") < y(super::TURN.0) && y(super::TURN.0) < y("Wrap in new section"));
    let at = text_center(&shapes, super::TURN.0);
    u.button(at, true);
    u.button(at, false);
    u.frame(vec![]);
    let doc = u.app.session.doc().unwrap();
    let n = doc.node(star).unwrap();
    assert!(matches!(n.kind, NodeKind::Frame) && frame_shape::has(n) && n.clip, "the star is a frame with its outline");
    assert!(u.app.ui.context_menu.is_none(), "the menu closes");
    assert_eq!(u.app.session.selection(), vec![star]);
    // a frame now: the item is gone, and Edit shape works on it
    let shapes = menu(&mut u, star);
    assert!(!has_text(&shapes, super::TURN.0));
}
