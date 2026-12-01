//! Graybox: a shape turned into a frame with its outline (`frame.shape.from`, G19.2).

use figcraft_doc::frame_shape;
use figcraft_doc::paint_tiles::CLIP_KEY;
use figcraft_doc::{NodeId, NodeKind};
use figcraft_geom::{Point, Shape};
use serde_json::{Value, json};

use super::{BLUE, RED, WHITE, ex, id, node, page_box, points, refused, shot, undo_len};
use crate::Session;

const CMD: &str = "frame.shape.from";

fn white_page() -> Session {
    let mut s = Session::new();
    ex(&mut s, "page.setBackground", json!({"color": "#ffffff"}));
    s
}

fn children(s: &Session, parent: u64) -> Vec<u64> {
    node(s, parent).children.iter().map(|c| c.0).collect()
}

/// The page as a picture 400 × 400, a pixel every 8.
fn picture(s: &Session) -> Vec<[u8; 4]> {
    let at = shot(s, 400, 400);
    (0..50).flat_map(|y| (0..50).map(move |x| (x * 8 + 4, y * 8 + 4))).map(|(x, y)| at(x, y)).collect()
}

/// How many of the pixels of two pictures are not the same (an edge may move by a hair).
fn differ(a: &[[u8; 4]], b: &[[u8; 4]]) -> usize {
    let far = |p: &[u8; 4], q: &[u8; 4]| p.iter().zip(q).any(|(a, b)| a.abs_diff(*b) > 24);
    a.iter().zip(b).filter(|(p, q)| far(p, q)).count()
}

#[test]
fn an_ellipse_turned_into_a_frame_looks_the_same_and_clips_what_is_put_inside() {
    let mut s = white_page();
    let e = id(&ex(&mut s, "shape.ellipse", json!({"x": 100, "y": 100, "width": 200, "height": 100, "props": {"fill": "#ff0000"}})));
    let before = picture(&s);
    let undo = undo_len(&s);
    assert_eq!(ex(&mut s, CMD, json!({"ids": [e]})), json!({"ids": [e]}));
    assert_eq!(undo_len(&s), undo + 1, "one undo step");
    let n = node(&s, e);
    assert!(matches!(n.kind, NodeKind::Frame), "the same layer, a frame now: {:?}", n.kind);
    assert!(frame_shape::has(&n) && n.clip);
    assert_eq!(page_box(&s, e), [100.0, 100.0, 200.0, 100.0]);
    assert_eq!(differ(&before, &picture(&s)), 0, "it looks as it did");
    assert_eq!(s.selection(), vec![NodeId(e)]);
    // what is put inside is cut by the ellipse
    ex(&mut s, "shape.rectangle", json!({"parent": e, "x": 0, "y": 0, "width": 200, "height": 100, "props": {"fill": "#0000ff"}}));
    let now = shot(&s, 400, 400);
    assert_eq!((now(200, 150), now(104, 104), now(296, 196)), (BLUE, WHITE, WHITE));
    // without ids: the selection
    assert!(s.undo().unwrap());
    assert!(s.undo().unwrap());
    assert!(matches!(node(&s, e).kind, NodeKind::Ellipse { .. }), "undone: the ellipse it was");
    assert!(node(&s, e).plugin_data.is_empty());
    ex(&mut s, "select.set", json!({"ids": [e]}));
    assert_eq!(ex(&mut s, CMD, json!({})), json!({"ids": [e]}));
}

#[test]
fn a_rectangle_becomes_a_plain_frame_that_keeps_its_corners() {
    let mut s = white_page();
    let r = id(&ex(
        &mut s,
        "shape.rectangle",
        json!({"x": 100, "y": 100, "width": 200, "height": 100, "props": {"fill": "#ff0000", "cornerRadius": 30}}),
    ));
    let before = picture(&s);
    ex(&mut s, CMD, json!({"ids": [r]}));
    let n = node(&s, r);
    assert!(matches!(n.kind, NodeKind::Frame) && n.clip);
    assert!(!frame_shape::has(&n), "a rectangle is what a frame is: nothing of ours is written");
    assert_eq!(n.corners.radii, [30.0; 4], "Corner radius goes on working");
    assert_eq!(differ(&before, &picture(&s)), 0);
    ex(&mut s, "shape.rectangle", json!({"parent": r, "x": 0, "y": 0, "width": 200, "height": 100, "props": {"fill": "#0000ff"}}));
    let now = shot(&s, 400, 400);
    assert_eq!((now(200, 150), now(103, 103)), (BLUE, WHITE), "cut by the round corner");
}

#[test]
fn a_star_a_polygon_and_a_turned_ellipse_look_the_same_as_frames() {
    let mut s = white_page();
    let star = id(&ex(&mut s, "shape.star", json!({"x": 20, "y": 20, "width": 160, "height": 160, "props": {"fill": "#ff0000", "pointCount": 5}})));
    let tri = id(&ex(
        &mut s,
        "shape.polygon",
        json!({"x": 220, "y": 20, "width": 160, "height": 140, "props": {"fill": "#0000ff", "pointCount": 3, "stroke": "#000000", "strokeWeight": 6}}),
    ));
    let e = id(&ex(&mut s, "shape.ellipse", json!({"x": 120, "y": 240, "width": 200, "height": 80, "props": {"fill": "#00aa00"}})));
    ex(&mut s, "node.set", json!({"id": e, "props": {"rotation": 30}}));
    let turned = node(&s, e).transform.as_coeffs();
    let before = picture(&s);
    let said = ex(&mut s, CMD, json!({"ids": [star, tri, e]}));
    assert_eq!(said, json!({"ids": [star, tri, e]}));
    for i in [star, tri, e] {
        let n = node(&s, i);
        assert!(matches!(n.kind, NodeKind::Frame) && frame_shape::has(&n) && n.clip, "{i}");
    }
    // (the edge of a shape and of the same outline as a frame may differ by a hair)
    assert!(differ(&before, &picture(&s)) <= 6, "{} pixels differ", differ(&before, &picture(&s)));
    let now = node(&s, e).transform.as_coeffs();
    assert!(turned.iter().zip(now).take(4).all(|(a, b)| (a - b).abs() < 1e-9), "still turned 30 degrees: {now:?}");
    let b = page_box(&s, star);
    assert!(b[0] >= 19.9 && b[1] >= 19.9 && b[2] <= 160.1 && b[3] <= 160.1 && b[2] > 140.0, "the star's box is the box round its points: {b:?}");
}

/// A red ellipse 200 × 100 at (100, 100) with a blue line 20 wide drawn across and past it,
/// clipped to it, a second one (green, upright) over that, and a black square on top that is not
/// clipped: the ellipse, the two lines, the square.
fn drawn_inside() -> (Session, u64, u64, u64, u64) {
    let mut s = white_page();
    let e = id(&ex(&mut s, "shape.ellipse", json!({"x": 100, "y": 100, "width": 200, "height": 100, "props": {"fill": "#ff0000"}})));
    let line = |s: &mut Session, path: &str, color: &str| {
        let props = json!({"fills": [], "stroke": color, "strokeWeight": 20, "pluginData": {CLIP_KEY: "1"}});
        id(&ex(s, "node.create", json!({"type": "vector", "path": path, "closed": false, "props": props, "select": false})))
    };
    let across = line(&mut s, "M 40 150 L 360 150", "#0000ff");
    let upright = line(&mut s, "M 200 40 L 200 260", "#00ff00");
    let square =
        id(&ex(&mut s, "shape.rectangle", json!({"x": 20, "y": 20, "width": 30, "height": 30, "props": {"fill": "#000000"}, "select": false})));
    (s, e, across, upright, square)
}

#[test]
fn the_lines_drawn_inside_a_shape_go_into_the_frame_and_still_show_only_on_it() {
    let (mut s, e, across, upright, square) = drawn_inside();
    let was = shot(&s, 400, 400);
    assert_eq!((was(130, 150), was(60, 150), was(200, 120), was(200, 60)), (BLUE, WHITE, GREEN, WHITE), "clipped to the ellipse");
    let before = picture(&s);
    let boxes = [page_box(&s, across), page_box(&s, upright)];
    let page = s.page().unwrap().0;
    ex(&mut s, CMD, json!({"ids": [e]}));
    assert_eq!(children(&s, e), vec![across, upright], "in the frame, in their order");
    assert_eq!(children(&s, page), vec![e, square], "what was not clipped stays where it was");
    for l in [across, upright] {
        assert!(!node(&s, l).plugin_data.contains_key(CLIP_KEY), "the frame cuts them now");
    }
    assert_eq!([page_box(&s, across), page_box(&s, upright)], boxes, "where they were on the page");
    // (a shape cuts its lines where it paints, a frame where its outline is: a hair apart at the edge)
    assert!(differ(&before, &picture(&s)) <= 3, "the same picture: {} pixels differ", differ(&before, &picture(&s)));
    let now = shot(&s, 400, 400);
    assert_eq!((now(130, 150), now(60, 150), now(200, 120), now(200, 60)), (BLUE, WHITE, GREEN, WHITE), "still only on the ellipse");
    // one step back gives the ellipse and its clipped lines
    assert!(s.undo().unwrap());
    assert_eq!(children(&s, page), vec![e, across, upright, square]);
    assert!(node(&s, across).plugin_data.contains_key(CLIP_KEY));
}

#[test]
fn a_shape_with_a_hole_or_several_parts_keeps_them() {
    let mut s = white_page();
    let ring = "M 0 0 H 200 V 200 H 0 Z M 50 50 V 150 H 150 V 50 Z";
    let v = id(&ex(&mut s, "node.create", json!({"type": "vector", "x": 20, "y": 20, "path": ring, "props": {"fill": "#ff0000"}})));
    let two = "M 0 0 H 60 V 100 H 0 Z M 100 0 H 160 V 100 H 100 Z";
    let w = id(&ex(&mut s, "node.create", json!({"type": "vector", "x": 230, "y": 20, "path": two, "props": {"fill": "#0000ff"}})));
    let before = picture(&s);
    let at = shot(&s, 400, 400);
    assert_eq!((at(30, 30), at(120, 120), at(240, 60), at(310, 60), at(350, 60)), (RED, WHITE, BLUE, WHITE, BLUE), "a ring, and two bars");
    ex(&mut s, CMD, json!({"ids": [v, w]}));
    assert!(frame_shape::has(&node(&s, v)) && frame_shape::has(&node(&s, w)));
    assert_eq!(differ(&before, &picture(&s)), 0);
    // what goes in is cut by the hole and by the gap too
    ex(&mut s, "shape.rectangle", json!({"parent": v, "x": 0, "y": 0, "width": 200, "height": 200, "props": {"fill": "#00ff00"}}));
    ex(&mut s, "shape.rectangle", json!({"parent": w, "x": 0, "y": 0, "width": 160, "height": 100, "props": {"fill": "#00ff00"}}));
    let now = shot(&s, 400, 400);
    assert_eq!((now(30, 30), now(120, 120), now(240, 60), now(310, 60), now(350, 60)), (GREEN, WHITE, GREEN, WHITE, GREEN));
}

#[test]
fn a_ring_and_a_slice_of_an_ellipse_keep_their_outline() {
    let mut s = white_page();
    let ring =
        id(&ex(&mut s, "shape.ellipse", json!({"x": 20, "y": 20, "width": 200, "height": 200, "props": {"fill": "#ff0000", "arcInner": 0.5}})));
    let slice =
        id(&ex(&mut s, "shape.ellipse", json!({"x": 230, "y": 20, "width": 160, "height": 160, "props": {"fill": "#0000ff", "arcSweep": 90}})));
    let at = shot(&s, 400, 400);
    assert_eq!((at(120, 120), at(40, 120), at(350, 140), at(270, 60)), (WHITE, RED, BLUE, WHITE), "a ring, and a quarter");
    let before = picture(&s);
    ex(&mut s, CMD, json!({"ids": [ring, slice]}));
    assert!(frame_shape::has(&node(&s, ring)) && frame_shape::has(&node(&s, slice)));
    // (an arc is drawn a hair past its box: no reason to change the box)
    assert_eq!([page_box(&s, ring), page_box(&s, slice)], [[20.0, 20.0, 200.0, 200.0], [230.0, 20.0, 160.0, 160.0]]);
    assert!(differ(&before, &picture(&s)) <= 6, "{} pixels differ", differ(&before, &picture(&s)));
    let now = shot(&s, 400, 400);
    assert_eq!((now(120, 120), now(40, 120), now(350, 140), now(270, 60)), (WHITE, RED, BLUE, WHITE));
}

#[test]
fn a_boolean_group_becomes_a_frame_with_the_outline_it_drew() {
    let mut s = white_page();
    let a = id(&ex(&mut s, "shape.rectangle", json!({"x": 50, "y": 50, "width": 150, "height": 100, "props": {"fill": "#ff0000"}})));
    let b = id(&ex(&mut s, "shape.ellipse", json!({"x": 150, "y": 100, "width": 150, "height": 150, "props": {"fill": "#ff0000"}})));
    let u = id(&ex(&mut s, "bool.union", json!({"ids": [a, b]})));
    let before = picture(&s);
    let at = shot(&s, 400, 400);
    assert_eq!((at(60, 60), at(290, 175), at(60, 200)), (RED, RED, WHITE));
    assert_eq!(ex(&mut s, CMD, json!({"ids": [u]})), json!({"ids": [u]}));
    let n = node(&s, u);
    assert!(matches!(n.kind, NodeKind::Frame) && frame_shape::has(&n));
    assert!(n.children.is_empty(), "the shapes it was made of are its outline now");
    assert!(differ(&before, &picture(&s)) <= 4, "{} pixels differ", differ(&before, &picture(&s)));
    assert!(s.undo().unwrap());
    assert_eq!(children(&s, u), vec![a, b], "undone: the group and its two shapes");
}

#[test]
fn in_an_auto_layout_the_place_and_the_order_are_kept() {
    let mut s = white_page();
    let f = id(&ex(&mut s, "frame.create", json!({"x": 20, "y": 20, "width": 360, "height": 120})));
    let make = |s: &mut Session, command: &str| {
        id(&ex(s, command, json!({"parent": f, "x": 0, "y": 0, "width": 80, "height": 80, "props": {"fill": "#ff0000"}})))
    };
    let (a, e, b) = (make(&mut s, "shape.rectangle"), make(&mut s, "shape.ellipse"), make(&mut s, "shape.rectangle"));
    ex(&mut s, "layout.add", json!({"ids": [f], "direction": "horizontal"}));
    ex(&mut s, "node.set", json!({"id": f, "props": {"itemSpacing": 20}}));
    let boxes = [page_box(&s, a), page_box(&s, e), page_box(&s, b)];
    assert!(boxes[0][0] < boxes[1][0] && boxes[1][0] < boxes[2][0], "in a row: {boxes:?}");
    ex(&mut s, CMD, json!({"ids": [e]}));
    assert_eq!(children(&s, f), vec![a, e, b], "the same place among the layers");
    assert_eq!([page_box(&s, a), page_box(&s, e), page_box(&s, b)], boxes, "and on the page");
    assert!(frame_shape::has(&node(&s, e)));
}

#[test]
fn what_can_not_be_turned_is_refused_with_its_reason() {
    let mut s = white_page();
    let open = id(&ex(
        &mut s,
        "node.create",
        json!({"type": "vector", "path": "M 10 10 L 100 40 L 30 90", "closed": false, "props": {"stroke": "#000000"}}),
    ));
    let line = id(&ex(&mut s, "node.create", json!({"type": "line", "x": 10, "y": 300, "width": 100})));
    let text = id(&ex(&mut s, "node.create", json!({"type": "text", "x": 10, "y": 200, "text": "Play"})));
    let frame = id(&ex(&mut s, "frame.create", json!({"x": 200, "y": 200, "width": 100, "height": 100})));
    let undo = undo_len(&s);
    let why = |s: &mut Session, p: Value| refused(s, CMD, p);
    assert!(why(&mut s, json!({"ids": [open]})).contains("closes no area"), "{}", why(&mut s, json!({"ids": [open]})));
    assert!(why(&mut s, json!({"ids": [line]})).contains("closes no area"));
    // a closed area with a loose line beside it: the line would be lost
    let both = id(&ex(
        &mut s,
        "node.create",
        json!({"type": "vector", "x": 300, "y": 300, "path": "M 0 0 H 50 V 50 H 0 Z M 60 0 L 90 50", "props": {"stroke": "#000000"}}),
    ));
    assert!(why(&mut s, json!({"ids": [both]})).contains("open lines"), "{}", why(&mut s, json!({"ids": [both]})));
    assert!(why(&mut s, json!({"ids": [text]})).contains("text"), "{}", why(&mut s, json!({"ids": [text]})));
    assert!(why(&mut s, json!({"ids": [frame]})).contains("already a frame"), "{}", why(&mut s, json!({"ids": [frame]})));
    ex(&mut s, "select.set", json!({"ids": []}));
    assert!(why(&mut s, json!({})).contains("nothing is selected"), "{}", why(&mut s, json!({})));
    // one that can't be turned stops all: nothing is half done
    let e = id(&ex(&mut s, "shape.ellipse", json!({"x": 300, "y": 20, "width": 60, "height": 60})));
    let undo = undo.max(undo_len(&s));
    assert!(why(&mut s, json!({"ids": [e, open]})).contains("closes no area"));
    assert!(matches!(node(&s, e).kind, NodeKind::Ellipse { .. }));
    assert_eq!(undo_len(&s), undo);
    // a shape of an instance belongs to its main component
    let c = id(&ex(&mut s, "frame.create", json!({"x": 20, "y": 320, "width": 60, "height": 60})));
    let inner = id(&ex(&mut s, "shape.ellipse", json!({"parent": c, "x": 0, "y": 0, "width": 60, "height": 60})));
    ex(&mut s, "component.create", json!({"ids": [c]}));
    let i = id(&ex(&mut s, "instance.place", json!({"component": c, "x": 200, "y": 350})));
    let copy = node(&s, i).children[0].0;
    assert!(why(&mut s, json!({"ids": [copy]})).contains("main component"), "{}", why(&mut s, json!({"ids": [copy]})));
    // junk is refused, not panicked on
    for junk in [json!({"ids": "x"}), json!({"ids": [u64::MAX]}), json!({"ids": [-1, 1e308, null]}), json!({"ids": {"a": 1}}), json!(7)] {
        assert!(s.execute(CMD, &junk).is_err(), "{junk}");
    }
    // the main component's shape can be turned, and the instance follows
    assert_eq!(ex(&mut s, CMD, json!({"ids": [inner, inner]})), json!({"ids": [inner]}), "named twice, turned once");
    assert!(frame_shape::has(&node(&s, inner)));
}

const GREEN: [u8; 4] = [0, 255, 0, 255];

/// The page as a picture 400 × 400, a pixel every 2 (compared with [`differ`]).
fn finely(s: &Session) -> Vec<[u8; 4]> {
    let at = shot(s, 400, 400);
    (0..200).flat_map(|y| (0..200).map(move |x| (x * 2, y * 2))).map(|(x, y)| at(x, y)).collect()
}

#[test]
fn a_hole_is_kept_whichever_way_it_runs() {
    let mut s = white_page();
    // three squares, one in the other, all drawn the same way round: only the even-odd rule makes
    // a ring of them, with an island in its hole
    let rings = "M 0 0 H 300 V 300 H 0 Z M 50 50 H 250 V 250 H 50 Z M 100 100 H 200 V 200 H 100 Z";
    let v = id(&ex(&mut s, "node.create", json!({"type": "vector", "x": 20, "y": 20, "path": rings, "props": {"fill": "#ff0000"}})));
    ex(&mut s, "vector.fillRule", json!({"ids": [v], "rule": "evenOdd"}));
    let at = shot(&s, 400, 400);
    assert_eq!((at(30, 30), at(90, 90), at(170, 170)), (RED, WHITE, RED));
    let before = finely(&s);
    ex(&mut s, CMD, json!({"ids": [v]}));
    assert_eq!(differ(&before, &finely(&s)), 0, "the same ring and island");
    assert_eq!(frame_shape::of(&node(&s, v)).unwrap().network.vertices.len(), 12, "its own points, not a traced outline");
    ex(&mut s, "shape.rectangle", json!({"parent": v, "x": 0, "y": 0, "width": 300, "height": 300, "props": {"fill": "#00ff00"}}));
    let now = shot(&s, 400, 400);
    assert_eq!((now(30, 30), now(90, 90), now(170, 170)), (GREEN, WHITE, GREEN), "what it holds is cut by the hole");
    ex(&mut s, "select.none", json!({}));
    for kind in [crate::PointerKind::Down, crate::PointerKind::Up] {
        s.pointer(&crate::PointerEvent::at(kind, 90.0, 90.0, 1.0)).unwrap();
    }
    assert!(s.selection().is_empty(), "a click in the hole is a click on the page");
}

#[test]
fn an_outline_that_crosses_itself_keeps_the_gap_in_its_middle() {
    let mut s = white_page();
    let pentagram = "M 150 0 L 242 285 L 0 109 L 300 109 L 58 285 Z";
    let v = id(&ex(&mut s, "node.create", json!({"type": "vector", "x": 20, "y": 20, "path": pentagram, "props": {"fill": "#ff0000"}})));
    ex(&mut s, "vector.fillRule", json!({"ids": [v], "rule": "evenOdd"}));
    let at = shot(&s, 400, 400);
    assert_eq!((at(170, 60), at(170, 170)), (RED, WHITE), "the five points, and nothing in the middle");
    let before = finely(&s);
    ex(&mut s, CMD, json!({"ids": [v]}));
    assert!(differ(&before, &finely(&s)) <= 4, "{} pixels differ", differ(&before, &finely(&s)));
    ex(&mut s, "shape.rectangle", json!({"parent": v, "x": 0, "y": 0, "width": 300, "height": 300, "props": {"fill": "#00ff00"}}));
    let now = shot(&s, 400, 400);
    assert_eq!((now(170, 60), now(170, 170)), (GREEN, WHITE));
}

#[test]
fn subtract_and_exclude_groups_keep_their_holes() {
    for op in ["bool.subtract", "bool.exclude"] {
        let mut s = white_page();
        let a = id(&ex(&mut s, "shape.rectangle", json!({"x": 20, "y": 20, "width": 300, "height": 300, "props": {"fill": "#ff0000"}})));
        let b = id(&ex(&mut s, "shape.ellipse", json!({"x": 90, "y": 90, "width": 160, "height": 160, "props": {"fill": "#ff0000"}})));
        let u = id(&ex(&mut s, op, json!({"ids": [a, b]})));
        let at = shot(&s, 400, 400);
        assert_eq!((at(30, 30), at(170, 170)), (RED, WHITE), "{op}: a hole");
        let before = finely(&s);
        ex(&mut s, CMD, json!({"ids": [u]}));
        assert!(differ(&before, &finely(&s)) <= 4, "{op}: {} pixels differ", differ(&before, &finely(&s)));
        ex(&mut s, "shape.rectangle", json!({"parent": u, "x": 0, "y": 0, "width": 300, "height": 300, "props": {"fill": "#00ff00"}}));
        let now = shot(&s, 400, 400);
        assert_eq!((now(30, 30), now(170, 170)), (GREEN, WHITE), "{op}: it cuts what goes in");
    }
}

#[test]
fn a_star_keeps_its_box_so_nothing_round_it_moves() {
    let mut s = white_page();
    let f = id(&ex(&mut s, "frame.create", json!({"x": 20, "y": 20, "width": 360, "height": 140})));
    let make = |s: &mut Session, command: &str, props: Value| {
        let params = json!({"parent": f, "x": 0, "y": 0, "width": 100, "height": 100, "props": props});
        id(&ex(s, command, params))
    };
    // a gradient is painted over the box: a box that shrank would shift its colours
    let gradient = json!({"fills": [{"type": "linearGradient", "stops": ["#ff0000", "#0000ff"], "from": [0, 0.5], "to": [1, 0.5]}]});
    let a = make(&mut s, "shape.star", gradient.clone());
    let b = make(&mut s, "shape.polygon", gradient);
    let c = make(&mut s, "shape.rectangle", json!({"fill": "#ff0000"}));
    ex(&mut s, "layout.add", json!({"ids": [f], "direction": "horizontal"}));
    ex(&mut s, "node.set", json!({"id": f, "props": {"itemSpacing": 10, "sizingV": "fixed"}}));
    ex(&mut s, "node.set", json!({"id": f, "props": {"height": 180}}));
    // (the polygon fills the height the row has)
    ex(&mut s, "node.set", json!({"id": b, "props": {"sizingV": "fill"}}));
    let boxes = |s: &Session| [f, a, b, c].map(|i| page_box(s, i));
    let (was, before) = (boxes(&s), finely(&s));
    assert!(was[2][3] > 110.0, "the polygon fills: {was:?}");
    ex(&mut s, CMD, json!({"ids": [a, b]}));
    assert_eq!(children(&s, f), vec![a, b, c]);
    assert_eq!(boxes(&s), was, "every box is where it was");
    assert!(frame_shape::has(&node(&s, a)) && frame_shape::has(&node(&s, b)));
    assert!(differ(&before, &finely(&s)) <= 4, "{} pixels differ", differ(&before, &finely(&s)));
    // the polygon still fills, its outline with it
    ex(&mut s, "node.set", json!({"id": f, "props": {"height": 140}}));
    assert!((page_box(&s, b)[3] - (was[2][3] - 40.0)).abs() < 1e-6, "{:?}", page_box(&s, b));
}

#[test]
fn the_points_of_a_star_are_edited_where_they_are_drawn() {
    let mut s = white_page();
    let star = id(&ex(&mut s, "shape.star", json!({"x": 50, "y": 50, "width": 200, "height": 200, "props": {"fill": "#ff0000"}})));
    ex(&mut s, "node.set", json!({"id": star, "props": {"rotation": 20}}));
    ex(&mut s, CMD, json!({"ids": [star]}));
    let (was, before) = (node(&s, star), finely(&s));
    let drawn = |s: &Session| {
        let world = s.doc().unwrap().world_transform(NodeId(star));
        (world * figcraft_doc::geometry::shape_path(&node(s, star)).unwrap()).bounding_box()
    };
    let outline = drawn(&s);
    let h = ex(&mut s, "frame.shape.edit", json!({"id": star}))["helper"].as_u64().unwrap();
    let over = |s: &Session| {
        let world = s.doc().unwrap().world_transform(NodeId(h));
        let points: Vec<Point> = points(s, h).iter().map(|v| world * Point::new(v.x, v.y)).collect();
        figcraft_geom::points_bounds(points).unwrap()
    };
    let near = |a: figcraft_geom::Rect, b: figcraft_geom::Rect| {
        [(a.x0, b.x0), (a.y0, b.y0), (a.x1, b.x1), (a.y1, b.y1)].iter().all(|(a, b)| (a - b).abs() < 1e-6)
    };
    assert!(near(over(&s), outline), "the points are over the outline: {:?} {outline:?}", over(&s));
    // something else is edited meanwhile: the points stay there
    ex(&mut s, "node.set", json!({"id": star, "props": {"opacity": 0.5}}));
    assert!(near(over(&s), outline), "still over it: {:?} {outline:?}", over(&s));
    ex(&mut s, "node.set", json!({"id": star, "props": {"opacity": 1}}));
    ex(&mut s, "vector.edit.end", json!({}));
    assert_eq!(node(&s, star), was, "looking at the points changes nothing");
    // a point edited by next to nothing: the rest of the outline stays where it was
    ex(&mut s, "frame.shape.edit", json!({"id": star}));
    ex(&mut s, "vector.edit.moveVertices", json!({"vertices": [0], "dx": 0.001, "dy": 0}));
    ex(&mut s, "vector.edit.end", json!({}));
    assert_eq!(differ(&before, &finely(&s)), 0);
    assert!((drawn(&s).x0 - outline.x0).abs() < 0.01 && (drawn(&s).y1 - outline.y1).abs() < 0.01, "{:?} {outline:?}", drawn(&s));
}

/// A white page with one shape made by `make`, turned: how many pixels of the picture changed
/// by more than a hair at an edge (None when it was refused).
fn changed_by_turning(make: impl Fn(&mut Session) -> u64) -> Option<usize> {
    let mut s = white_page();
    let v = make(&mut s);
    let before = finely(&s);
    assert!(before.iter().any(|p| *p != WHITE), "something is drawn");
    s.execute(CMD, &json!({"ids": [v]})).ok()?;
    let far = |p: &[u8; 4], q: &[u8; 4]| p.iter().zip(q).any(|(a, b)| a.abs_diff(*b) > 80);
    Some(before.iter().zip(&finely(&s)).filter(|(p, q)| far(p, q)).count())
}

#[test]
fn strokes_and_effects_look_as_they_did() {
    let shapes = [
        ("shape.ellipse", json!({})),
        ("shape.ellipse", json!({"arcInner": 0.5})),
        ("shape.ellipse", json!({"arcSweep": 250})),
        ("shape.star", json!({})),
        ("shape.rectangle", json!({})),
        ("node.create", json!({"type": "vector", "path": "M 0 60 C 60 -40 160 40 240 0 L 200 220 L 40 240 Z"})),
    ];
    let shadow = json!({"type": "dropShadow", "color": "#000000", "offset": [12, 12], "radius": 8});
    let inner = json!({"type": "innerShadow", "color": "#000000", "offset": [12, 12], "radius": 8});
    let looks = [
        json!({"fill": "#ff0000", "stroke": "#0000ff", "strokeWeight": 14, "strokeAlign": "center"}),
        json!({"fill": "#ff0000", "stroke": "#0000ff", "strokeWeight": 14, "strokeAlign": "inside"}),
        json!({"fill": "#ff0000", "stroke": "#0000ff", "strokeWeight": 14, "strokeAlign": "outside"}),
        json!({"fill": "#ff0000", "stroke": "#0000ff", "strokeWeight": 10, "strokeAlign": "center", "dashes": [40, 23]}),
        json!({"fill": "#ff0000", "stroke": "#0000ff", "strokeWeight": 24, "strokeAlign": "center", "widthProfile": "wedge"}),
        json!({"fill": "#ff0000", "stroke": "#0000ff", "strokeWeight": 24, "strokeAlign": "center", "brush": {"preset": "taper"}}),
        json!({"fills": [], "stroke": "#0000ff", "strokeWeight": 10, "strokeJoin": "round"}),
        json!({"fill": "#ff0000", "effects": [shadow.clone()]}),
        json!({"fill": "#ff0000", "effects": [inner]}),
        json!({"fills": [], "stroke": "#0000ff", "strokeWeight": 10, "effects": [shadow]}),
        json!({"fill": "#ff0000", "opacity": 0.5, "effects": [{"type": "layerBlur", "radius": 10}]}),
    ];
    let mut wrong = Vec::new();
    for (command, base) in &shapes {
        for look in &looks {
            let changed = changed_by_turning(|s| {
                let mut p = base.clone();
                let o = p.as_object_mut().unwrap();
                let mut props = look.clone();
                for arc in ["arcInner", "arcSweep"] {
                    if let Some(v) = o.remove(arc) {
                        props.as_object_mut().unwrap().insert(arc.into(), v);
                    }
                }
                for (k, v) in [("x", json!(60)), ("y", json!(60)), ("width", json!(240)), ("height", json!(240)), ("props", props)] {
                    o.insert(k.into(), v);
                }
                id(&ex(s, command, p))
            });
            if changed.is_none_or(|n| n > 0) {
                wrong.push(format!("{command} {base} {look}: {changed:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn dashes_start_where_they_did() {
    // how the loop of an area is listed (what is left of edits to it) says nothing of its stroke
    let listed: [fn(&mut Vec<usize>); 4] = [
        |_| {},
        |l| l.rotate_left(2),
        |l| l.reverse(),
        |l| {
            l.reverse();
            l.rotate_left(1);
        },
    ];
    for rule in ["nonZero", "evenOdd"] {
        for (i, list) in listed.iter().enumerate() {
            let changed = changed_by_turning(|s| {
                let props = json!({"fill": "#ff0000", "stroke": "#0000ff", "strokeWeight": 12, "strokeAlign": "center", "dashes": [47, 31]});
                let path = "M 0 0 H 250 L 200 180 L 30 240 Z";
                let v = id(&ex(s, "node.create", json!({"type": "vector", "x": 60, "y": 60, "path": path, "props": props})));
                ex(s, "vector.fillRule", json!({"ids": [v], "rule": rule}));
                let n = s.doc_mut().unwrap().get_mut(NodeId(v)).unwrap();
                let NodeKind::Vector { network } = &mut n.kind else { panic!("a vector") };
                list(&mut network.regions[0].loops[0]);
                v
            });
            assert!(changed.is_some_and(|n| n <= 12), "{rule} {i}: {changed:?}");
        }
    }
}

/// Two areas side by side that share a side, as the vector editor makes them.
fn side_by_side(s: &mut Session, props: Value) -> u64 {
    let v = id(&ex(s, "node.create", json!({"type": "vector", "x": 60, "y": 60, "path": "M 0 0 H 200 V 100 H 0 Z", "props": props})));
    let n = s.doc_mut().unwrap().get_mut(NodeId(v)).unwrap();
    let NodeKind::Vector { network } = &mut n.kind else { panic!("a vector") };
    let corners = [(0.0, 0.0), (100.0, 0.0), (200.0, 0.0), (200.0, 100.0), (100.0, 100.0), (0.0, 100.0)];
    network.vertices = corners.iter().map(|(x, y)| figcraft_doc::Vertex::new(*x, *y)).collect();
    let sides = [(0, 1), (1, 4), (4, 5), (5, 0), (1, 2), (2, 3), (3, 4)];
    network.segments = sides.iter().map(|(a, b)| figcraft_doc::Segment::line(*a, *b)).collect();
    let region = |l: &[usize]| figcraft_doc::Region { loops: vec![l.to_vec()], ..Default::default() };
    network.regions = vec![region(&[0, 1, 2, 3]), region(&[4, 5, 6, 1])];
    v
}

#[test]
fn areas_that_share_a_side_look_as_they_did() {
    for rule in ["nonZero", "evenOdd"] {
        for props in [
            json!({"fill": "#ff0000"}),
            json!({"fill": "#ff0000", "stroke": "#0000ff", "strokeWeight": 10, "strokeAlign": "center"}),
            json!({"fill": "#ff0000", "stroke": "#0000ff", "strokeWeight": 10, "strokeAlign": "inside"}),
            json!({"fill": "#ff0000", "stroke": "#0000ff", "strokeWeight": 10, "strokeAlign": "outside"}),
        ] {
            let changed = changed_by_turning(|s| {
                let v = side_by_side(s, props.clone());
                ex(s, "vector.fillRule", json!({"ids": [v], "rule": rule}));
                v
            });
            assert!(changed.is_some_and(|n| n <= 12), "{rule} {props}: {changed:?}");
        }
    }
}

#[test]
fn what_only_a_vector_draws_is_refused() {
    let mut s = white_page();
    let v = side_by_side(&mut s, json!({"fill": "#ff0000", "stroke": "#0000ff", "strokeWeight": 4}));
    let set = |s: &mut Session, f: &dyn Fn(&mut figcraft_doc::VectorNetwork)| {
        let n = s.doc_mut().unwrap().get_mut(NodeId(v)).unwrap();
        let NodeKind::Vector { network } = &mut n.kind else { panic!("a vector") };
        f(network);
    };
    set(&mut s, &|net| net.regions[0].fills = Some(Vec::new()));
    assert!(refused(&mut s, CMD, json!({"ids": [v]})).contains("a fill of their own"));
    set(&mut s, &|net| {
        net.regions[0].fills = None;
        net.vertices[0].join = Some(figcraft_doc::StrokeJoin::Round);
    });
    assert!(refused(&mut s, CMD, json!({"ids": [v]})).contains("a corner of its own"));
    assert!(!crate::cmd::frame_shape::turns(s.doc().unwrap(), &[NodeId(v)]), "and the app doesn't offer it");
    let many = id(&ex(&mut s, "node.create", json!({"type": "vector", "path": "M 0 0 H 20 V 20 H 0 Z", "props": {"fill": "#ff0000"}})));
    for rule in ["nonZero", "evenOdd"] {
        let n = s.doc_mut().unwrap().get_mut(NodeId(many)).unwrap();
        let NodeKind::Vector { network } = &mut n.kind else { panic!("a vector") };
        let round: Vec<Point> =
            (0..5000).map(|i| Point::new(100.0 + 90.0 * (f64::from(i) / 795.8).cos(), 100.0 + 90.0 * (f64::from(i) / 795.8).sin())).collect();
        *network = figcraft_doc::VectorNetwork::from_points(&round, true);
        ex(&mut s, "vector.fillRule", json!({"ids": [many], "rule": rule}));
        assert!(refused(&mut s, CMD, json!({"ids": [many]})).contains("too many points"));
    }
    // without a stroke it draws nothing of its own
    ex(&mut s, "node.set", json!({"id": v, "props": {"strokes": []}}));
    assert!(crate::cmd::frame_shape::turns(s.doc().unwrap(), &[NodeId(v)]));
    ex(&mut s, CMD, json!({"ids": [v]}));
}

#[test]
fn layers_that_only_look_like_shapes_are_refused() {
    let mut s = white_page();
    let why = |s: &mut Session, v: u64| {
        assert!(!crate::cmd::frame_shape::turns(s.doc().unwrap(), &[NodeId(v)]), "not offered");
        refused(s, CMD, json!({"ids": [v]}))
    };
    let painting = id(&ex(&mut s, "paint.create", json!({"x": 10, "y": 10, "width": 64, "height": 64})));
    let said = why(&mut s, painting);
    assert!(said.contains("is a painting"), "{said}");
    let sprite = id(&ex(&mut s, "pixel.create", json!({"x": 100, "y": 10, "width": 16, "height": 16})));
    let said = why(&mut s, sprite);
    assert!(said.contains("pixel art"), "{said}");
    // the points of a frame being edited
    let f = id(&ex(&mut s, "frame.create", json!({"x": 200, "y": 200, "width": 100, "height": 100})));
    let h = ex(&mut s, "frame.shape.edit", json!({"id": f}))["helper"].as_u64().unwrap();
    let said = why(&mut s, h);
    assert!(said.contains("being edited"), "{said}");
    ex(&mut s, "vector.edit.end", json!({}));
    // a shape in a group in a boolean group
    let make = |s: &mut Session, x: i32| id(&ex(s, "shape.ellipse", json!({"x": x, "y": 300, "width": 40, "height": 40})));
    let (a, b, c) = (make(&mut s, 10), make(&mut s, 30), make(&mut s, 50));
    let g = ex(&mut s, "object.group", json!({"ids": [a, b]}));
    let g = g["id"].as_u64().or_else(|| g["ids"][0].as_u64()).unwrap();
    ex(&mut s, "bool.union", json!({"ids": [g, c]}));
    let said = why(&mut s, a);
    assert!(said.contains("part of a boolean group"), "{said}");
    // a boolean group that draws nothing
    let (d, e) = (make(&mut s, 100), make(&mut s, 300));
    let nothing = id(&ex(&mut s, "bool.intersect", json!({"ids": [d, e]})));
    let said = why(&mut s, nothing);
    assert!(said.contains("draws nothing"), "{said}");
    assert_eq!(children(&s, nothing), vec![d, e], "its shapes are still there");
}

#[test]
fn what_holds_layers_and_a_board_objects_parts_are_refused() {
    let mut s = white_page();
    let why = |s: &mut Session, v: u64| {
        assert!(!crate::cmd::frame_shape::turns(s.doc().unwrap(), &[NodeId(v)]), "not offered");
        refused(s, CMD, json!({"ids": [v]}))
    };
    let e = id(&ex(&mut s, "shape.ellipse", json!({"x": 10, "y": 10, "width": 40, "height": 40})));
    let group = ex(&mut s, "object.group", json!({"ids": [e]}));
    let group = group["id"].as_u64().or_else(|| group["ids"][0].as_u64()).unwrap();
    let section = id(&ex(&mut s, "node.create", json!({"type": "section", "x": 100, "y": 10, "width": 40, "height": 40})));
    let c = id(&ex(&mut s, "frame.create", json!({"x": 200, "y": 10, "width": 40, "height": 40})));
    ex(&mut s, "component.create", json!({"ids": [c]}));
    let instance = id(&ex(&mut s, "instance.place", json!({"component": c, "x": 300, "y": 30})));
    for v in [group, section, instance] {
        let said = why(&mut s, v);
        assert!(said.contains("is no shape"), "{said}");
    }
    let said = why(&mut s, c);
    assert!(said.contains("already a frame"), "{said}");
    // in a group, a shape can be turned
    ex(&mut s, CMD, json!({"ids": [e]}));
    assert!(frame_shape::has(&node(&s, e)) && children(&s, group) == vec![e]);
    // a board's shape with text holds the vector it draws
    ex(&mut s, "file.newBoard", json!({}));
    let shape = id(&ex(&mut s, "board.shape", json!({"shape": "diamond", "x": 10, "y": 100, "width": 100, "height": 60})));
    let drawn: Vec<u64> = children(&s, shape).into_iter().filter(|k| matches!(node(&s, *k).kind, NodeKind::Vector { .. })).collect();
    assert_eq!(drawn.len(), 1, "its outline");
    let said = why(&mut s, drawn[0]);
    assert!(said.contains("board object"), "{said}");
}

#[test]
fn a_mask_still_masks_and_a_hidden_shape_still_hides_its_lines() {
    let (mut s, e, across, upright, square) = drawn_inside();
    ex(&mut s, "node.set", json!({"id": e, "props": {"isMask": true}}));
    let before = finely(&s);
    let page = s.page().unwrap().0;
    ex(&mut s, CMD, json!({"ids": [e]}));
    assert_eq!(children(&s, page), vec![e, across, upright, square], "above a mask, the lines are masked, not clipped");
    assert!(node(&s, e).is_mask && frame_shape::has(&node(&s, e)));
    assert!(differ(&before, &finely(&s)) <= 12, "{} pixels differ", differ(&before, &finely(&s)));

    let (mut s, e, across, upright, _) = drawn_inside();
    ex(&mut s, "node.set", json!({"id": e, "props": {"visible": false}}));
    let before = finely(&s);
    ex(&mut s, CMD, json!({"ids": [e]}));
    assert_eq!(children(&s, e), vec![across, upright]);
    assert_eq!(differ(&before, &finely(&s)), 0, "still hidden with it");
}

#[test]
fn a_shape_clipped_to_another_is_still_clipped_to_it() {
    let (mut s, e, across, upright, _) = drawn_inside();
    // a closed shape clipped to the ellipse, half of it outside
    let star = id(&ex(
        &mut s,
        "shape.star",
        json!({"x": 220, "y": 90, "width": 140, "height": 140, "props": {"fill": "#00ff00", "pluginData": {CLIP_KEY: "1"}}}),
    ));
    let page = s.page().unwrap().0;
    s.doc_mut().unwrap().reparent(NodeId(star), NodeId(page), Some(2)).unwrap();
    let order = children(&s, page);
    assert_eq!(order[..4], [e, across, star, upright], "{order:?}");
    let before = finely(&s);
    ex(&mut s, CMD, json!({"ids": [star]}));
    assert_eq!(children(&s, page), order, "nothing goes into it: the line above it shows through the ellipse");
    assert!(node(&s, star).plugin_data.contains_key(CLIP_KEY));
    assert!(differ(&before, &finely(&s)) <= 12, "{} pixels differ", differ(&before, &finely(&s)));
}

#[test]
fn an_instance_follows_when_the_shape_in_its_main_component_is_turned() {
    let mut s = white_page();
    let c = id(&ex(&mut s, "frame.create", json!({"x": 20, "y": 20, "width": 160, "height": 160, "props": {"fills": []}})));
    let star = id(&ex(&mut s, "shape.star", json!({"parent": c, "x": 10, "y": 10, "width": 140, "height": 140, "props": {"fill": "#ff0000"}})));
    ex(&mut s, "component.create", json!({"ids": [c]}));
    let i = id(&ex(&mut s, "instance.place", json!({"component": c, "x": 290, "y": 100})));
    let before = finely(&s);
    ex(&mut s, CMD, json!({"ids": [star]}));
    let copy = node(&s, i).children[0].0;
    assert!(matches!(node(&s, copy).kind, NodeKind::Frame) && frame_shape::has(&node(&s, copy)), "{:?}", node(&s, copy).kind);
    assert!(differ(&before, &finely(&s)) <= 12, "{} pixels differ", differ(&before, &finely(&s)));
    // what is put in the main's star is in the instance's too, cut by it
    ex(&mut s, "shape.rectangle", json!({"parent": star, "x": 0, "y": 0, "width": 140, "height": 140, "props": {"fill": "#0000ff"}}));
    let b = page_box(&s, copy);
    let now = shot(&s, 400, 400);
    let (x, y) = (b[0] as u32, b[1] as u32);
    assert_eq!((now(x + 70, y + 70), now(x + 4, y + 4)), (BLUE, WHITE), "{b:?}");
}

#[test]
fn what_is_drawn_inside_a_stretched_nine_slice_stops_it() {
    let (mut s, shape, ..) = drawn_inside();
    let (w, h) = (node(&s, shape).width, node(&s, shape).height);
    ex(&mut s, "game.nineSlice.set", json!({"ids": [shape], "enabled": true}));
    ex(&mut s, "node.set", json!({"id": shape, "props": {"width": w * 1.5}}));
    let said = refused(&mut s, CMD, json!({"ids": [shape]}));
    assert!(said.contains("9-sliced") && said.contains(&format!("{w:.0} × {h:.0}")), "{said}");
    assert!(!crate::cmd::frame_shape::turns(s.doc().unwrap(), &[NodeId(shape)]), "not offered");
    ex(&mut s, "node.set", json!({"id": shape, "props": {"width": w}}));
    ex(&mut s, CMD, json!({"ids": [shape]}));
    assert!(!children(&s, shape).is_empty(), "the lines went in");
}

#[test]
fn a_nine_sliced_shape_looks_as_it_did() {
    let shapes = [
        ("shape.ellipse", json!({})),
        ("shape.ellipse", json!({"arcInner": 0.5})),
        ("shape.star", json!({})),
        ("shape.polygon", json!({"cornerRadius": 20})),
        ("shape.rectangle", json!({"cornerRadius": 30})),
    ];
    let mut wrong = Vec::new();
    for (command, more) in &shapes {
        let changed = changed_by_turning(|s| {
            let mut props = more.clone();
            for (k, v) in [("fill", json!("#ff0000")), ("stroke", json!("#0000ff")), ("strokeWeight", json!(8))] {
                props[k] = v;
            }
            let n = id(&ex(s, command, json!({"x": 40, "y": 40, "width": 120, "height": 120, "props": props})));
            ex(s, "game.nineSlice.set", json!({"ids": [n], "enabled": true}));
            ex(s, "node.set", json!({"id": n, "props": {"width": 300, "height": 200}}));
            n
        });
        if changed.is_none_or(|n| n > 0) {
            wrong.push(format!("{command} {more}: {changed:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_stretched_nine_sliced_vector_is_the_frame_it_would_be_if_turned_first() {
    let drawn = |steps: [usize; 2]| {
        let mut s = white_page();
        let props = json!({"fill": "#ff0000", "stroke": "#0000ff", "strokeWeight": 8});
        let v = id(&ex(&mut s, "node.create", json!({"type": "vector", "x": 40, "y": 40, "path": "M 0 0 H 120 L 90 120 H 0 Z", "props": props})));
        ex(&mut s, "game.nineSlice.set", json!({"ids": [v], "enabled": true}));
        let turn_then_stretch = [(CMD, json!({"ids": [v]})), ("node.set", json!({"id": v, "props": {"width": 300, "height": 200}}))];
        for (command, p) in steps.map(|i| turn_then_stretch[i].clone()) {
            ex(&mut s, command, p);
        }
        ex(&mut s, "select.none", json!({}));
        finely(&s)
    };
    let (first, last) = (drawn([0, 1]), drawn([1, 0]));
    assert_eq!(differ(&first, &last), 0);
    assert!(first.iter().filter(|p| p[0] > 200 && p[1] < 60).count() > 1000, "it is drawn");
}
