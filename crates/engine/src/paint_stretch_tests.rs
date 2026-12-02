//! Graybox painting (G20.1): a painting and the lines drawn inside a layer grow and shrink with it,
//! at their resolution.

use figcraft_doc::{HConstraint, NodeId, VConstraint};
use figcraft_geom::Rect;
use figcraft_paint::layer::CLIP_KEY;
use serde_json::{Value, json};

use super::{ex, layer, page_shot, pixels, put};
use crate::Session;
use crate::cmd::paint_layer::stretch::{WANTED_KEY, fitted};
use crate::tools::{PointerEvent, PointerKind};

const RED: [u8; 4] = [255, 0, 0, 255];
const CLEAR: [u8; 4] = [0; 4];

fn id(v: &Value) -> u64 {
    v["id"].as_u64().unwrap()
}

fn undo_len(s: &Session) -> usize {
    s.ds().unwrap().history.undo.len()
}

fn page_box(s: &Session, id: u64) -> Rect {
    s.doc().unwrap().world_bounds(NodeId(id)).unwrap()
}

fn near(a: Rect, b: [f64; 4]) -> bool {
    [a.x0 - b[0], a.y0 - b[1], a.x1 - b[2], a.y1 - b[3]].iter().all(|d| d.abs() < 1e-6)
}

/// A blue triangle 100 × 80 at 100, 100 with a painting inside it at 2 pixels a unit, a red block
/// on its top left quarter (100 × 80 of its 200 × 160 pixels); the triangle's and the painting's
/// ids.
fn triangle_with_a_painting() -> (Session, u64, u64) {
    let mut s = Session::new();
    let t = id(&ex(&mut s, "shape.polygon", json!({"x": 100, "y": 100, "width": 100, "height": 80, "props": {"fill": "#0000ff"}})));
    let p = id(&ex(&mut s, "paint.inside", json!({"id": t, "density": 2})));
    put(&mut s, p, (0, 0), (100, 80), RED);
    (s, t, p)
}

/// The resolution of painting `p`, its pixels, and its box on the page.
fn state(s: &Session, p: u64) -> (f64, (u32, u32), Rect) {
    let l = layer(s, p);
    (1.0 / l.scale(), (l.width, l.height), page_box(s, p))
}

fn wanted(s: &Session, p: u64) -> Option<String> {
    s.doc().unwrap().node(NodeId(p)).unwrap().plugin_data.get(WANTED_KEY).cloned()
}

fn drag(s: &mut Session, from: (f64, f64), to: (f64, f64)) {
    for (kind, at) in [(PointerKind::Down, from), (PointerKind::Move, ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0)), (PointerKind::Move, to)] {
        s.pointer(&PointerEvent::at(kind, at.0, at.1, 1.0)).unwrap();
    }
    s.pointer(&PointerEvent::at(PointerKind::Up, to.0, to.1, 1.0)).unwrap();
}

#[test]
fn the_size_fields_make_the_painting_as_large_at_its_resolution() {
    let (mut s, t, p) = triangle_with_a_painting();
    let undo = undo_len(&s);
    ex(&mut s, "node.set", json!({"id": t, "props": {"width": 200, "height": 160}}));
    assert_eq!(undo_len(&s), undo + 1, "one undo step");
    let (density, size, at) = state(&s, p);
    assert_eq!((density, size), (2.0, (400, 320)), "twice as large, as many pixels a unit");
    assert!(near(at, [100.0, 100.0, 300.0, 260.0]), "{at:?}");
    assert!(near(page_box(&s, t), [100.0, 100.0, 300.0, 260.0]));
    // the block covers the top left quarter still: on twice the pixels each way
    let now = pixels(&mut s, p);
    assert_eq!((now.pixel(10, 10), now.pixel(190, 150), now.pixel(210, 170), now.pixel(390, 310)), (RED, RED, CLEAR, CLEAR));
    let shot = page_shot(&s, 400, 300);
    assert_eq!(shot(195, 150)[0], 255, "on the page");
    // undo: as it was
    assert!(s.undo().unwrap());
    assert_eq!(state(&s, p).1, (200, 160));
    assert!(near(page_box(&s, p), [100.0, 100.0, 200.0, 180.0]));
}

#[test]
fn a_drag_of_the_handles_stretches_it_while_dragged_and_makes_it_after() {
    let (mut s, t, p) = triangle_with_a_painting();
    ex(&mut s, "select.set", json!({"ids": [t]}));
    let undo = undo_len(&s);
    // the bottom right handle, from 200, 180 to 300, 280 (half way first)
    s.pointer(&PointerEvent::at(PointerKind::Down, 200.0, 180.0, 1.0)).unwrap();
    s.pointer(&PointerEvent::at(PointerKind::Move, 250.0, 230.0, 1.0)).unwrap();
    s.pointer(&PointerEvent::at(PointerKind::Move, 300.0, 280.0, 1.0)).unwrap();
    // while dragged: the same pixels, drawn over the new box
    let (density, size, at) = state(&s, p);
    assert_eq!((density, size), (2.0, (200, 160)));
    assert!(near(at, [100.0, 100.0, 300.0, 280.0]), "{at:?}");
    s.pointer(&PointerEvent::at(PointerKind::Up, 300.0, 280.0, 1.0)).unwrap();
    let (density, size, at) = state(&s, p);
    assert_eq!((density, size), (2.0, (400, 360)));
    assert!(near(at, [100.0, 100.0, 300.0, 280.0]), "{at:?}");
    let n = s.doc().unwrap().node(NodeId(p)).unwrap().clone();
    assert_eq!(n.transform.as_coeffs()[..4], [1.0, 0.0, 0.0, 1.0], "no stretch left in it");
    assert_eq!(undo_len(&s), undo + 1, "one undo step");
    let now = pixels(&mut s, p);
    assert_eq!((now.pixel(190, 170), now.pixel(210, 190)), (RED, CLEAR));
    assert!(s.undo().unwrap());
    assert_eq!(state(&s, p).1, (200, 160));
}

#[test]
fn the_scale_tool_and_several_layers_resized_together_take_it_too() {
    // the Scale tool on the triangle
    let (mut s, t, p) = triangle_with_a_painting();
    ex(&mut s, "select.set", json!({"ids": [t]}));
    ex(&mut s, "tool.scale", json!({}));
    drag(&mut s, (200.0, 180.0), (300.0, 260.0));
    let (density, size, at) = state(&s, p);
    assert_eq!((density, size), (2.0, (400, 320)));
    assert!(near(at, [100.0, 100.0, 300.0, 260.0]), "{at:?}");
    // the triangle and its painting selected together, made smaller: stretched, not cut
    let (mut s, t, p) = triangle_with_a_painting();
    ex(&mut s, "select.set", json!({"ids": [t, p]}));
    drag(&mut s, (200.0, 180.0), (150.0, 140.0));
    let (density, size, at) = state(&s, p);
    assert_eq!((density, size), (2.0, (100, 80)), "half the pixels each way");
    assert!(near(at, [100.0, 100.0, 150.0, 140.0]), "{at:?}");
    assert!(near(page_box(&s, t), [100.0, 100.0, 150.0, 140.0]));
    let now = pixels(&mut s, p);
    assert_eq!((now.pixel(20, 20), now.pixel(80, 70)), (RED, CLEAR), "the block is a quarter still");
}

#[test]
fn a_painting_resized_alone_still_gains_or_loses_pixels_at_its_side() {
    let (mut s, _, p) = triangle_with_a_painting();
    ex(&mut s, "node.set", json!({"id": p, "props": {"width": 150}}));
    let (density, size, _) = state(&s, p);
    assert_eq!((density, size), (2.0, (300, 160)));
    let now = pixels(&mut s, p);
    assert_eq!((now.pixel(90, 70), now.pixel(110, 70)), (RED, CLEAR), "not stretched");
}

#[test]
fn a_frame_s_constraints_scale_the_shape_and_its_painting() {
    let mut s = Session::new();
    let f = id(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 400, "height": 300})));
    let t = id(&ex(&mut s, "shape.polygon", json!({"parent": f, "x": 100, "y": 100, "width": 100, "height": 80})));
    ex(&mut s, "node.set", json!({"id": t, "props": {"constraints": {"horizontal": "scale", "vertical": "scale"}}}));
    let p = id(&ex(&mut s, "paint.inside", json!({"id": t, "density": 2})));
    put(&mut s, p, (0, 0), (100, 80), RED);
    ex(&mut s, "node.set", json!({"id": f, "props": {"width": 800, "height": 600}}));
    assert!(near(page_box(&s, t), [200.0, 200.0, 400.0, 360.0]), "{:?}", page_box(&s, t));
    let (density, size, at) = state(&s, p);
    assert_eq!((density, size), (2.0, (400, 320)));
    assert!(near(at, [200.0, 200.0, 400.0, 360.0]), "{at:?}");
}

#[test]
fn a_painting_too_large_for_its_resolution_steps_down_and_gets_it_back() {
    let mut s = Session::new();
    let t = id(&ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 0, "width": 600, "height": 400})));
    let p = id(&ex(&mut s, "paint.inside", json!({"id": t, "density": 4})));
    assert_eq!(state(&s, p).1, (2400, 1600));
    // at 4 a unit 1500 × 1000 is 6000 pixels across: 2 a unit is the most of the steps
    ex(&mut s, "node.set", json!({"id": t, "props": {"width": 1500, "height": 1000}}));
    let (density, size, at) = state(&s, p);
    assert_eq!((density, size), (2.0, (3000, 2000)));
    assert!(near(at, [0.0, 0.0, 1500.0, 1000.0]));
    assert_eq!(wanted(&s, p).as_deref(), Some("4"));
    // smaller again: its own resolution back
    ex(&mut s, "node.set", json!({"id": t, "props": {"width": 600, "height": 400}}));
    assert_eq!(state(&s, p).0, 4.0);
    assert_eq!(wanted(&s, p), None);
    // past every step: as many as fit
    assert_eq!(fitted(10_000.0, 100.0, 1.0), 0.4096 * (1.0 - 1e-9));
    assert_eq!(fitted(100.0, 100.0, 3.0), 3.0);
    assert_eq!(fitted(1500.0, 100.0, 3.0), 2.0);
}

#[test]
fn a_line_drawn_inside_grows_with_its_shape_stroke_and_all() {
    let mut s = Session::new();
    let t = id(&ex(&mut s, "shape.rectangle", json!({"x": 100, "y": 100, "width": 100, "height": 100})));
    let props = json!({"fills": [], "stroke": "#ff0000", "strokeWeight": 4, "pluginData": {CLIP_KEY: "1"}});
    let line = id(&ex(&mut s, "node.create", json!({"type": "vector", "path": "M 110 110 L 190 190", "closed": false, "props": props})));
    ex(&mut s, "node.set", json!({"id": t, "props": {"width": 200, "height": 200}}));
    assert!(near(page_box(&s, line), [120.0, 120.0, 280.0, 280.0]), "{:?}", page_box(&s, line));
    let n = s.doc().unwrap().node(NodeId(line)).unwrap().clone();
    assert!((n.stroke.weight - 8.0).abs() < 1e-9, "{}", n.stroke.weight);
    assert_eq!(n.transform.as_coeffs()[..4], [1.0, 0.0, 0.0, 1.0]);
}

#[test]
fn a_shape_turned_into_a_frame_scales_what_was_drawn_inside_it() {
    let (mut s, t, p) = triangle_with_a_painting();
    ex(&mut s, "frame.shape.from", json!({"ids": [t]}));
    let c = &s.doc().unwrap().node(NodeId(p)).unwrap().constraints;
    assert_eq!((c.horizontal, c.vertical), (HConstraint::Scale, VConstraint::Scale));
    ex(&mut s, "node.set", json!({"id": t, "props": {"width": 200, "height": 160}}));
    let (density, size, at) = state(&s, p);
    assert_eq!((density, size), (2.0, (400, 320)));
    assert!(near(at, [100.0, 100.0, 300.0, 260.0]), "{at:?}");
}
