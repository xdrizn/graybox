//! Graybox: lines and straight paths as Figma has them (G21). The Line tool makes a line with two
//! ends; opening it for editing and leaving with nothing edited keeps it a line; its ends drag
//! freely, keep its angle with Shift and move about its centre with Alt; two pen clicks make two
//! points, and a path's end keeps its segment's angle with Shift.

use crate::Session;
use crate::tools::{PointerEvent, PointerKind, ToolId};
use figcraft_doc::{NodeId, NodeKind};
use figcraft_geom::Point;
use serde_json::json;

fn ev(kind: PointerKind, p: (f64, f64), shift: bool, alt: bool) -> PointerEvent {
    let mut e = PointerEvent::at(kind, p.0, p.1, 1.0);
    e.shift = shift;
    e.alt = alt;
    e
}

fn drag(s: &mut Session, from: (f64, f64), to: (f64, f64), shift: bool, alt: bool) {
    s.pointer(&ev(PointerKind::Down, from, false, false)).unwrap();
    let mid = ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
    s.pointer(&ev(PointerKind::Move, mid, shift, alt)).unwrap();
    s.pointer(&ev(PointerKind::Move, to, shift, alt)).unwrap();
    s.pointer(&ev(PointerKind::Up, to, shift, alt)).unwrap();
}

fn click(s: &mut Session, p: (f64, f64)) {
    s.pointer(&ev(PointerKind::Down, p, false, false)).unwrap();
    s.pointer(&ev(PointerKind::Up, p, false, false)).unwrap();
}

/// A line drawn with the Line tool from (100, 100) to (187, 150), selected.
fn drawn() -> (Session, NodeId) {
    let mut s = Session::new();
    s.set_tool(ToolId::Line);
    drag(&mut s, (100.0, 100.0), (187.0, 150.0), false, false);
    let id = *s.selection().first().unwrap();
    (s, id)
}

/// A line's two ends on the page.
fn ends(s: &Session, id: NodeId) -> (Point, Point) {
    let doc = s.doc().unwrap();
    let n = doc.node(id).unwrap();
    assert!(matches!(n.kind, NodeKind::Line), "still a line: {:?}", n.kind);
    let w = doc.world_transform(id);
    (w * Point::ZERO, w * Point::new(n.width, 0.0))
}

fn near(a: Point, b: Point) -> bool {
    (a - b).hypot() < 1e-6
}

fn angle(a: Point, b: Point) -> f64 {
    (b - a).atan2().to_degrees()
}

#[test]
fn the_line_tool_makes_a_line_with_two_ends() {
    let (s, id) = drawn();
    let (a, b) = ends(&s, id);
    assert!(near(a, Point::new(100.0, 100.0)) && near(b, Point::new(187.0, 150.0)), "{a:?} {b:?}");
    assert_eq!(s.doc().unwrap().node(id).unwrap().height, 0.0);
}

#[test]
fn opening_a_line_and_leaving_with_nothing_edited_keeps_it_a_line() {
    let (mut s, id) = drawn();
    let undo = s.undo_depth().0;
    let saved = s.doc().unwrap().clone();
    s.execute("vector.edit.begin", &json!({})).unwrap();
    assert!(matches!(s.doc().unwrap().node(id).unwrap().kind, NodeKind::Vector { .. }), "edited as a vector");
    s.execute("vector.edit.end", &json!({})).unwrap();
    assert_eq!(*s.doc().unwrap(), saved, "the line as it was");
    assert_eq!(s.undo_depth().0, undo, "no empty undo step");
    assert_eq!(s.selection(), vec![id]);
    // Escape leaves the same way.
    s.execute("vector.edit.begin", &json!({})).unwrap();
    s.escape().unwrap();
    assert!(s.ds().unwrap().vector_edit.is_none());
    assert_eq!(*s.doc().unwrap(), saved);
}

#[test]
fn moving_a_point_of_the_line_makes_it_a_vector() {
    let (mut s, id) = drawn();
    let undo = s.undo_depth().0;
    s.execute("vector.edit.begin", &json!({})).unwrap();
    drag(&mut s, (187.0, 150.0), (190.0, 200.0), false, false);
    s.execute("vector.edit.end", &json!({})).unwrap();
    let n = s.doc().unwrap().node(id).unwrap();
    let NodeKind::Vector { network } = &n.kind else { panic!("a vector after its point moved: {:?}", n.kind) };
    assert_eq!((network.vertices.len(), network.segments.len()), (2, 1));
    assert!(s.undo_depth().0 > undo);
    // Undone back to the line.
    while s.undo_depth().0 > undo {
        s.undo().unwrap();
    }
    ends(&s, id);
}

#[test]
fn an_end_dragged_freely_follows_the_pointer() {
    let (mut s, id) = drawn();
    drag(&mut s, (187.0, 150.0), (150.0, 250.0), false, false);
    let (a, b) = ends(&s, id);
    assert!(near(a, Point::new(100.0, 100.0)) && near(b, Point::new(150.0, 250.0)), "{a:?} {b:?}");
}

#[test]
fn shift_keeps_the_line_angle() {
    let (mut s, id) = drawn();
    let before = angle(Point::new(100.0, 100.0), Point::new(187.0, 150.0));
    // Pulled well off the line: the end slides along it instead.
    drag(&mut s, (187.0, 150.0), (300.0, 150.0), true, false);
    let (a, b) = ends(&s, id);
    assert!(near(a, Point::new(100.0, 100.0)), "the other end stays");
    assert!((angle(a, b) - before).abs() < 1e-6, "{} vs {before}", angle(a, b));
    assert!((b - a).hypot() > 150.0, "longer: {}", (b - a).hypot());
    // The start end too.
    drag(&mut s, (100.0, 100.0), (60.0, 120.0), true, false);
    let (a2, b2) = ends(&s, id);
    assert!(near(b2, b), "the end stays");
    assert!((angle(a2, b2) - before).abs() < 1e-6);
}

#[test]
fn alt_moves_both_ends_about_the_centre() {
    let (mut s, id) = drawn();
    let centre = Point::new(143.5, 125.0);
    drag(&mut s, (187.0, 150.0), (200.0, 120.0), false, true);
    let (a, b) = ends(&s, id);
    assert!(near(b, Point::new(200.0, 120.0)), "{b:?}");
    assert!(near(a.midpoint(b), centre), "{:?}", a.midpoint(b));
    // Shift and Alt: about the centre at the same angle.
    let before = angle(a, b);
    drag(&mut s, (200.0, 120.0), (260.0, 60.0), true, true);
    let (a, b) = ends(&s, id);
    assert!(near(a.midpoint(b), centre));
    assert!((angle(a, b) - before).abs() < 1e-6);
}

/// (points, segments) of vector `id`.
fn shape(s: &Session, id: NodeId) -> (usize, usize) {
    match &s.doc().unwrap().node(id).unwrap().kind {
        NodeKind::Vector { network } => (network.vertices.len(), network.segments.len()),
        k => panic!("not a vector: {k:?}"),
    }
}

#[test]
fn two_pen_clicks_make_two_points_straight_or_diagonal() {
    for to in [(200.0, 100.0), (180.0, 160.0), (100.0, 220.0)] {
        let mut s = Session::new();
        s.set_tool(ToolId::Pen);
        click(&mut s, (100.0, 100.0));
        click(&mut s, to);
        for _ in 0..3 {
            s.escape().unwrap();
        }
        assert!(s.ds().unwrap().vector_edit.is_none());
        let id = *s.selection().first().unwrap();
        assert_eq!(shape(&s, id), (2, 1), "to {to:?}");
    }
}

#[test]
fn a_single_pen_click_after_a_path_leaves_no_stray_point() {
    let mut s = Session::new();
    s.set_tool(ToolId::Pen);
    click(&mut s, (110.0, 100.0));
    click(&mut s, (110.0, 127.0));
    s.escape().unwrap();
    let id = s.ds().unwrap().vector_edit.as_ref().unwrap().id;
    let steps = s.ds().unwrap().history.undo.len();
    // Still the pen, in the same layer: one click, then Esc.
    click(&mut s, (100.0, 115.0));
    assert_eq!(shape(&s, id), (3, 1), "the click adds a point");
    s.escape().unwrap();
    assert_eq!(shape(&s, id), (2, 1), "a path of one point is dropped, as in Figma");
    assert_eq!(s.ds().unwrap().history.undo.len(), steps, "and leaves no empty undo step");
    for _ in 0..2 {
        s.escape().unwrap();
    }
    assert!(s.ds().unwrap().vector_edit.is_none());
    let n = s.doc().unwrap().node(id).unwrap().clone();
    assert!(n.width.abs() < 1e-6 && (n.height - 27.0).abs() < 1e-6, "a tight box: {} × {}", n.width, n.height);
    // A path of two points or more stays.
    s.set_tool(ToolId::Pen);
    click(&mut s, (300.0, 100.0));
    click(&mut s, (300.0, 200.0));
    s.escape().unwrap();
    let id = s.ds().unwrap().vector_edit.as_ref().unwrap().id;
    click(&mut s, (350.0, 100.0));
    click(&mut s, (350.0, 200.0));
    s.escape().unwrap();
    assert_eq!(shape(&s, id), (4, 2));
}

#[test]
fn a_path_end_keeps_its_segment_angle_with_shift() {
    let mut s = Session::new();
    s.set_tool(ToolId::Pen);
    click(&mut s, (100.0, 100.0));
    click(&mut s, (200.0, 200.0));
    s.pen_enter().unwrap();
    let id = s.ds().unwrap().vector_edit.as_ref().unwrap().id;
    drag(&mut s, (200.0, 200.0), (300.0, 200.0), true, false);
    let doc = s.doc().unwrap();
    let w = doc.world_transform(id);
    let NodeKind::Vector { network } = &doc.node(id).unwrap().kind else { panic!() };
    let pts: Vec<Point> = network.vertices.iter().map(|v| w * v.point()).collect();
    assert_eq!(pts.len(), 2);
    let a = *pts.iter().find(|p| near(**p, Point::new(100.0, 100.0))).expect("the other end stays");
    let b = *pts.iter().find(|p| !near(**p, a)).unwrap();
    assert!((angle(a, b) - 45.0).abs() < 1e-6, "{}", angle(a, b));
    assert!(near(b, Point::new(250.0, 250.0)), "{b:?}");
    // Alt: about the centre.
    drag(&mut s, (250.0, 250.0), (260.0, 240.0), false, true);
    let doc = s.doc().unwrap();
    let w = doc.world_transform(id);
    let NodeKind::Vector { network } = &doc.node(id).unwrap().kind else { panic!() };
    let pts: Vec<Point> = network.vertices.iter().map(|v| w * v.point()).collect();
    let mid = pts[0].midpoint(pts[1]);
    assert!(near(mid, Point::new(175.0, 175.0)), "{mid:?}");
}
