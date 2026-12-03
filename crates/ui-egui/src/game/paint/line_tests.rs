//! Shift and straight lines while painting (G20.7), as in Photoshop: Shift + click paints a
//! straight stroke from where the last stroke ended to the click, with the brush in hand (one undo
//! step; again from there); with no stroke before it is a plain dab; Shift held while dragging
//! keeps the stroke horizontal or vertical.

use egui::{Event, Modifiers, PointerButton};

use super::super::Tool;
use super::{Fake, Ui, at, frames, open, painting, stroke, undo_steps};

const SHIFT: Modifiers = Modifiers { shift: true, ..Modifiers::NONE };

/// A click at page point `x`, `y` with Shift held.
fn shift_click(u: &mut Ui, x: f64, y: f64) {
    let p = at(u, x, y);
    u.frame_with(vec![Event::PointerMoved(p)], SHIFT);
    u.frame_with(vec![Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: true, modifiers: SHIFT }], SHIFT);
    u.frame_with(vec![Event::PointerButton { pos: p, button: PointerButton::Primary, pressed: false, modifiers: SHIFT }], SHIFT);
    u.frame(vec![]);
}

/// A stroke from page point `a` to `b` with Shift held all along.
fn shift_drag(u: &mut Ui, a: (f64, f64), b: (f64, f64)) {
    let (a, b) = (at(u, a.0, a.1), at(u, b.0, b.1));
    u.frame_with(vec![Event::PointerMoved(a)], SHIFT);
    u.frame_with(vec![Event::PointerButton { pos: a, button: PointerButton::Primary, pressed: true, modifiers: SHIFT }], SHIFT);
    for i in 1..=5 {
        u.frame_with(vec![Event::PointerMoved(a + (b - a) * (i as f32 / 5.0))], SHIFT);
    }
    u.frame_with(vec![Event::PointerButton { pos: b, button: PointerButton::Primary, pressed: false, modifiers: SHIFT }], SHIFT);
    u.frame(vec![]);
}

/// The samples of the last stroke the board began, in the layer's pixels.
fn last_path(fake: &Fake) -> Vec<[f32; 2]> {
    fake.0.borrow().paths.last().cloned().unwrap_or_default()
}

fn near(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).abs() < 0.6 && (a[1] - b[1]).abs() < 0.6
}

#[test]
fn shift_click_paints_a_straight_line_from_where_the_last_stroke_ended() {
    let (mut u, fake, id) = painting(200, 100);
    open(&mut u, id);
    let (a, b) = (at(&u, 20.0, 20.0), at(&u, 60.0, 20.0));
    stroke(&mut u, a, b);
    let before = undo_steps(&u);
    shift_click(&mut u, 60.0, 80.0);
    let path = last_path(&fake);
    assert!(near(path[0], [60.0, 20.0]), "it starts where the last stroke ended: {path:?}");
    assert!(near(*path.last().unwrap(), [60.0, 80.0]), "and ends at the click: {path:?}");
    assert!(path.iter().all(|p| (p[0] - 60.0).abs() < 0.6), "straight: {path:?}");
    assert_eq!(undo_steps(&u), before + 1, "one undo step");
    // again: from the click before
    shift_click(&mut u, 120.0, 80.0);
    let path = last_path(&fake);
    assert!(near(path[0], [60.0, 80.0]) && near(*path.last().unwrap(), [120.0, 80.0]), "{path:?}");
    // the eraser and the smudge draw the same straight line, each with its own brush
    for tool in [Tool::Eraser, Tool::Smudge] {
        u.app.paint.pick(tool);
        frames(&mut u, 1);
        let from = *last_path(&fake).last().unwrap();
        shift_click(&mut u, 120.0, 30.0);
        let path = last_path(&fake);
        assert!(near(path[0], from) && near(*path.last().unwrap(), [120.0, 30.0]), "{tool:?}: {path:?}");
        u.app.paint.pick(Tool::Brush);
        shift_click(&mut u, 120.0, 80.0);
    }
}

#[test]
fn shift_click_with_no_stroke_before_is_a_dab() {
    let (mut u, fake, id) = painting(200, 100);
    open(&mut u, id);
    let before = undo_steps(&u);
    shift_click(&mut u, 30.0, 40.0);
    let path = last_path(&fake);
    assert!(!path.is_empty() && path.iter().all(|p| near(*p, [30.0, 40.0])), "a dab where it was clicked: {path:?}");
    assert_eq!(undo_steps(&u), before + 1);
}

#[test]
fn shift_held_while_dragging_keeps_the_stroke_horizontal_or_vertical() {
    let (mut u, fake, id) = painting(200, 100);
    open(&mut u, id);
    // mostly sideways: it stays on its row
    shift_drag(&mut u, (20.0, 20.0), (80.0, 28.0));
    let path = last_path(&fake);
    assert!(path.len() > 2 && path.iter().all(|p| (p[1] - 20.0).abs() < 0.6), "horizontal: {path:?}");
    assert!(near(*path.last().unwrap(), [80.0, 20.0]), "{path:?}");
    // mostly up and down: it stays on its column (the press with Shift paints the line from the
    // last stroke's end to it first)
    shift_drag(&mut u, (150.0, 10.0), (156.0, 90.0));
    let path = last_path(&fake);
    assert!(near(path[0], [80.0, 20.0]), "{path:?}");
    let rest: Vec<_> = path.iter().skip_while(|p| !near(**p, [150.0, 10.0])).collect();
    assert!(rest.len() > 2 && rest.iter().all(|p| (p[0] - 150.0).abs() < 0.6), "vertical: {path:?}");
    // without Shift a stroke goes where the pointer goes
    let (a, b) = (at(&u, 20.0, 50.0), at(&u, 60.0, 70.0));
    stroke(&mut u, a, b);
    assert!(near(*last_path(&fake).last().unwrap(), [60.0, 70.0]));
}

#[test]
fn the_last_point_is_the_paintings_own() {
    let (mut u, fake, id) = painting(200, 100);
    open(&mut u, id);
    let (a, b) = (at(&u, 20.0, 20.0), at(&u, 60.0, 20.0));
    stroke(&mut u, a, b);
    // a new layer above: its first Shift + click is a dab, not a line from the other one
    let q = figcraft_doc::NodeId(u.app.run("paint.above", serde_json::json!({"id": id.0})).unwrap()["id"].as_u64().unwrap());
    super::super::enter(&mut u.app, q);
    frames(&mut u, 3);
    shift_click(&mut u, 100.0, 60.0);
    let path = last_path(&fake);
    assert!(path.iter().all(|p| near(*p, [100.0, 60.0])), "{path:?}");
}
