//! Painting (G18.10): the vector pencil drawing inside a layer. With a layer set
//! (`paint.pencil {inside}`) the lines drawn are made inside it: in a frame, a group or a section,
//! among what it holds; for any other layer, right above it and clipped to it, as a painting made
//! inside it is. They stay ordinary vector layers.

use figcraft_doc::paint_tiles::{CLIP_KEY, Clip, clip};
use figcraft_doc::{NodeId, NodeKind};
use serde_json::{Value, json};

use super::{ex, page_shot, refused};
use crate::cmd::file::{file_bytes, load_bytes};
use crate::cmd::paint_layer::inside;
use crate::{PointerEvent, PointerKind, Session};

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];

fn id_of(v: &Value) -> u64 {
    v["id"].as_u64().unwrap()
}

/// Draws a straight stroke with the Pencil through `points` and gives the layer it made.
fn stroke(s: &mut Session, points: &[(f64, f64)]) -> u64 {
    s.execute("tool.set", &json!({"tool": "pencil"})).unwrap();
    let before: Vec<u64> = s.doc().unwrap().nodes().map(|n| n.id.0).collect();
    let ev = |kind, (x, y): (f64, f64)| PointerEvent::at(kind, x, y, 1.0);
    let mut all = vec![points[0]];
    for w in points.windows(2) {
        for k in 1..=20 {
            let t = f64::from(k) / 20.0;
            all.push((w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t));
        }
    }
    s.pointer(&ev(PointerKind::Down, all[0])).unwrap();
    for p in &all[1..] {
        s.pointer(&ev(PointerKind::Move, *p)).unwrap();
    }
    s.pointer(&ev(PointerKind::Up, *all.last().unwrap())).unwrap();
    s.doc().unwrap().nodes().map(|n| n.id.0).find(|id| !before.contains(id)).expect("the stroke made a layer")
}

fn children(s: &Session, parent: NodeId) -> Vec<u64> {
    s.doc().unwrap().node(parent).unwrap().children.iter().map(|c| c.0).collect()
}

fn clipped_to(s: &Session, id: u64) -> Clip {
    let doc = s.doc().unwrap();
    clip(doc, doc.node(NodeId(id)).unwrap())
}

/// A session with a red 200 × 100 rectangle at 100, 100 and a pencil 20 wide that draws blue.
fn with_a_rectangle() -> (Session, u64) {
    let mut s = Session::new();
    let rect = id_of(&ex(&mut s, "shape.rectangle", json!({"x": 100, "y": 100, "width": 200, "height": 100, "props": {"fill": "#ff0000"}})));
    ex(&mut s, "paint.pencil", json!({"size": 20, "color": "#0000ff"}));
    (s, rect)
}

#[test]
fn a_line_drawn_inside_a_shape_is_right_above_it_and_shows_only_on_it() {
    let (mut s, rect) = with_a_rectangle();
    let page = s.page().unwrap();
    assert_eq!(ex(&mut s, "paint.pencil", json!({}))["inside"], Value::Null);
    assert_eq!(ex(&mut s, "paint.pencil", json!({"inside": rect}))["inside"], json!(rect));
    assert_eq!(inside::target(&s), Some(NodeId(rect)));
    ex(&mut s, "select.set", json!({"ids": [rect]}));
    let depth = s.undo_depth().0;
    // from the page at its left, across it, out at its right
    let line = stroke(&mut s, &[(40.0, 150.0), (360.0, 150.0)]);
    assert_eq!(s.undo_depth().0, depth + 1, "one undo step");
    assert_eq!(children(&s, page), vec![rect, line], "right above the rectangle");
    assert_eq!(clipped_to(&s, line), Clip::By(NodeId(rect)));
    assert_eq!(s.selection(), vec![NodeId(rect)], "the rectangle stays selected: the next line goes inside it too");
    {
        let n = s.doc().unwrap().node(NodeId(line)).unwrap();
        assert!(matches!(n.kind, NodeKind::Vector { .. }), "an ordinary vector layer");
        assert_eq!((n.stroke.weight, n.strokes.len(), n.fills.len()), (20.0, 1, 0));
    }
    let at = page_shot(&s, 400, 300);
    let paper = at(390, 290);
    assert_eq!((at(60, 150), at(340, 150)), (paper, paper), "nothing of it beside the rectangle");
    assert_eq!((at(120, 150), at(280, 150)), (BLUE, BLUE), "on the rectangle it shows");
    assert_eq!(at(200, 110), RED, "the rectangle is drawn as usual");
    // a second line stacks on the first; a painting made inside is clipped to the same rectangle
    ex(&mut s, "paint.pencil", json!({"color": "#00ff00"}));
    let second = stroke(&mut s, &[(200.0, 60.0), (200.0, 240.0)]);
    assert_eq!(children(&s, page), vec![rect, line, second]);
    assert_eq!(clipped_to(&s, second), Clip::By(NodeId(rect)));
    let at = page_shot(&s, 400, 300);
    assert_eq!((at(200, 150), at(200, 80), at(200, 220), at(120, 150)), (GREEN, paper, paper, BLUE));
    let painting = id_of(&ex(&mut s, "paint.inside", json!({"id": rect, "select": false})));
    let third = stroke(&mut s, &[(110.0, 110.0), (150.0, 110.0)]);
    assert_eq!(children(&s, page), vec![rect, painting, line, second, third], "over everything clipped to it");
    // it is taken back like any other step, and the layer it was in is still the target
    assert!(s.undo().unwrap());
    assert_eq!(children(&s, page), vec![rect, painting, line, second]);
    assert_eq!(inside::target(&s), Some(NodeId(rect)));
    // edited as any vector layer is
    ex(&mut s, "node.set", json!({"id": line, "props": {"strokeWeight": 60}}));
    let at = page_shot(&s, 400, 300);
    assert_eq!((at(120, 125), at(60, 125)), (BLUE, paper), "wider, and still only on the rectangle");
}

#[test]
fn nothing_set_or_the_layer_gone_and_the_pencil_draws_as_it_always_did() {
    let (mut s, rect) = with_a_rectangle();
    let page = s.page().unwrap();
    let free = stroke(&mut s, &[(40.0, 150.0), (360.0, 150.0)]);
    assert_eq!((clipped_to(&s, free), s.selection()), (Clip::Whole, vec![NodeId(free)]), "on the page, whole, and selected");
    assert_eq!(inside::take_own(&mut s), Some(NodeId(free)), "the pencil says which line it selected, once");
    assert_eq!(inside::take_own(&mut s), None);
    ex(&mut s, "paint.pencil", json!({"inside": rect}));
    let held = stroke(&mut s, &[(40.0, 120.0), (360.0, 120.0)]);
    assert_eq!(clipped_to(&s, held), Clip::By(NodeId(rect)));
    assert_eq!(inside::take_own(&mut s), None, "a line drawn inside a layer is not selected");
    // set back to nothing
    assert_eq!(ex(&mut s, "paint.pencil", json!({"inside": null}))["inside"], Value::Null);
    let again = stroke(&mut s, &[(40.0, 180.0), (360.0, 180.0)]);
    assert_eq!(clipped_to(&s, again), Clip::Whole);
    // the layer deleted: there is nothing to draw inside any more
    ex(&mut s, "paint.pencil", json!({"inside": rect}));
    ex(&mut s, "edit.delete", json!({"ids": [rect]}));
    assert_eq!(inside::target(&s), None);
    assert_eq!(ex(&mut s, "paint.pencil", json!({}))["inside"], Value::Null);
    let after = stroke(&mut s, &[(40.0, 200.0), (360.0, 200.0)]);
    assert_eq!(s.doc().unwrap().node(NodeId(after)).unwrap().parent, Some(page));
    // what can't be drawn inside is refused, and what was set stays
    let other = id_of(&ex(&mut s, "shape.ellipse", json!({"x": 10, "y": 10, "width": 50, "height": 50})));
    ex(&mut s, "paint.pencil", json!({"inside": other}));
    for junk in [json!({"inside": "x"}), json!({"inside": 987654}), json!({"inside": page.0}), json!({"inside": -3}), json!({"inside": [other]})] {
        assert!(refused(&mut s, "paint.pencil", junk.clone()).contains("paint.pencil"), "{junk}");
    }
    assert_eq!(inside::target(&s), Some(NodeId(other)));
    assert!(crate::cmd::paint_layer::pencil::settings(&s).is_some());
}

#[test]
fn setting_the_layer_alone_leaves_the_pencil_s_line_as_it_was() {
    let mut s = Session::new();
    let rect = id_of(&ex(&mut s, "shape.rectangle", json!({"x": 100, "y": 100, "width": 200, "height": 100})));
    ex(&mut s, "paint.pencil", json!({"inside": rect}));
    assert!(crate::cmd::paint_layer::pencil::settings(&s).is_none(), "Paint's own line is set only when one is given");
    assert_eq!(inside::target(&s), Some(NodeId(rect)));
}

#[test]
fn a_frame_or_a_group_holds_the_lines_drawn_inside_it() {
    let mut s = Session::new();
    ex(&mut s, "paint.pencil", json!({"size": 10, "color": "#0000ff"}));
    let frame = id_of(&ex(&mut s, "node.create", json!({"type": "frame", "x": 300, "y": 200, "width": 200, "height": 150})));
    let held = id_of(&ex(&mut s, "shape.rectangle", json!({"parent": frame, "x": 10, "y": 10, "width": 30, "height": 30})));
    ex(&mut s, "paint.pencil", json!({"inside": frame}));
    // (it begins on the page beside the frame: it is the frame's all the same)
    let line = stroke(&mut s, &[(250.0, 260.0), (550.0, 260.0)]);
    assert_eq!(children(&s, NodeId(frame)), vec![held, line], "on top of what the frame holds");
    assert_eq!(clipped_to(&s, line), Clip::Whole, "the frame clips it as it clips anything else");
    let at_page = |s: &Session, id: u64| {
        let b = s.doc().unwrap().world_bounds(NodeId(id)).unwrap();
        (b.x0.round(), b.y0.round(), b.x1.round(), b.y1.round())
    };
    assert_eq!(at_page(&s, line), (250.0, 260.0, 550.0, 260.0), "where it was drawn");
    let at = page_shot(&s, 600, 400);
    let paper = at(590, 390);
    assert_eq!((at(280, 260), at(520, 260)), (paper, paper), "the frame shows what is inside it");
    assert_eq!(at(400, 260), BLUE);
    // a group: among its layers, and nothing is cut off
    let a = id_of(&ex(&mut s, "shape.rectangle", json!({"x": 40, "y": 40, "width": 60, "height": 60})));
    let b = id_of(&ex(&mut s, "shape.rectangle", json!({"x": 140, "y": 40, "width": 60, "height": 60})));
    ex(&mut s, "select.set", json!({"ids": [a, b]}));
    let group = id_of(&ex(&mut s, "object.group", json!({})));
    ex(&mut s, "paint.pencil", json!({"inside": group}));
    let line = stroke(&mut s, &[(20.0, 70.0), (230.0, 70.0)]);
    assert_eq!(children(&s, NodeId(group)), vec![a, b, line]);
    assert_eq!(clipped_to(&s, line), Clip::Whole);
    assert_eq!(at_page(&s, line), (20.0, 70.0, 230.0, 70.0));
    // a shape inside a frame: the line is the frame's too, right over the shape
    ex(&mut s, "paint.pencil", json!({"inside": held}));
    let line = stroke(&mut s, &[(305.0, 225.0), (345.0, 225.0)]);
    let kids = children(&s, NodeId(frame));
    assert_eq!(&kids[..2], &[held, line]);
    assert_eq!(clipped_to(&s, line), Clip::By(NodeId(held)));
    assert_eq!(at_page(&s, line), (305.0, 225.0, 345.0, 225.0));
}

#[test]
fn an_auto_layout_does_not_flow_a_line_drawn_inside() {
    let mut s = Session::new();
    ex(&mut s, "paint.pencil", json!({"size": 4}));
    let frame = id_of(&ex(&mut s, "node.create", json!({"type": "frame", "x": 100, "y": 100, "width": 300, "height": 100})));
    let a = id_of(&ex(&mut s, "shape.rectangle", json!({"parent": frame, "x": 0, "y": 0, "width": 80, "height": 80})));
    let b = id_of(&ex(&mut s, "shape.rectangle", json!({"parent": frame, "x": 0, "y": 0, "width": 80, "height": 80})));
    ex(&mut s, "node.set", json!({"id": frame, "props": {"layoutMode": "horizontal", "itemSpacing": 10}}));
    let place = |s: &Session, id: u64| {
        let b = s.doc().unwrap().world_bounds(NodeId(id)).unwrap();
        (b.x0.round(), b.y0.round())
    };
    let (was_a, was_b) = (place(&s, a), place(&s, b));
    ex(&mut s, "paint.pencil", json!({"inside": a}));
    let line = stroke(&mut s, &[(was_a.0 + 10.0, was_a.1 + 40.0), (was_a.0 + 70.0, was_a.1 + 40.0)]);
    assert_eq!((place(&s, a), place(&s, b)), (was_a, was_b), "the layers the layout flows stay where they were");
    assert_eq!(place(&s, line), (was_a.0 + 10.0, was_a.1 + 40.0));
    assert_eq!(children(&s, NodeId(frame)), vec![a, line, b]);
    assert_eq!(clipped_to(&s, line), Clip::By(NodeId(a)));
    assert!(s.doc().unwrap().node(NodeId(line)).unwrap().child_layout.absolute);
}

#[test]
fn the_lines_go_with_the_shape_and_are_kept_with_the_file() {
    let (mut s, rect) = with_a_rectangle();
    ex(&mut s, "paint.pencil", json!({"inside": rect}));
    let line = stroke(&mut s, &[(40.0, 150.0), (360.0, 150.0)]);
    ex(&mut s, "node.set", json!({"id": rect, "props": {"x": 150, "y": 130}}));
    let b = s.doc().unwrap().world_bounds(NodeId(line)).unwrap();
    assert_eq!((b.x0.round(), b.y0.round()), (90.0, 180.0), "moved as far as the rectangle was");
    let at = page_shot(&s, 500, 300);
    let paper = at(490, 290);
    assert_eq!((at(170, 180), at(330, 180), at(120, 180), at(370, 180)), (BLUE, BLUE, paper, paper));
    // saved and opened again: the same layers, the same picture
    let bytes = file_bytes(s.ds().unwrap()).unwrap();
    let (doc, _) = load_bytes(&bytes, "x.figcraft").unwrap();
    let again = Session::with_document(doc);
    assert_eq!(clipped_to(&again, line), Clip::By(NodeId(rect)));
    let at = page_shot(&again, 500, 300);
    assert_eq!((at(170, 180), at(120, 180)), (BLUE, paper));
    // released from the rectangle, it shows whole; clipped again, only on it
    assert_eq!(ex(&mut s, "paint.clip", json!({"id": line})), json!({"id": line, "on": false}));
    assert_eq!(page_shot(&s, 500, 300)(120, 180), BLUE);
    ex(&mut s, "select.set", json!({"ids": [line]}));
    assert_eq!(ex(&mut s, "paint.clip", json!({})), json!({"id": line, "on": true}));
    assert!(s.doc().unwrap().node(NodeId(line)).unwrap().plugin_data.contains_key(CLIP_KEY));
    assert_eq!(page_shot(&s, 500, 300)(120, 180), paper);
}

/// What the app asks as the selection changes: the layer lines are drawn inside with `id` alone
/// selected.
#[test]
fn which_layer_a_selection_means() {
    let (mut s, rect) = with_a_rectangle();
    let page = s.page().unwrap();
    let suits = |s: &Session, id: u64| inside::suits(s.doc().unwrap(), NodeId(id)).map(|id| id.0);
    assert_eq!(suits(&s, rect), Some(rect));
    assert_eq!(suits(&s, page.0), None, "a page is drawn on");
    let text = id_of(&ex(&mut s, "node.create", json!({"type": "text", "x": 10, "y": 10, "text": "Play"})));
    assert_eq!(suits(&s, text), Some(text));
    let frame = id_of(&ex(&mut s, "node.create", json!({"type": "frame", "x": 300, "y": 200, "width": 200, "height": 150})));
    assert_eq!(suits(&s, frame), Some(frame));
    // an open line has no inside; a closed shape drawn with the pencil has
    let open = stroke(&mut s, &[(400.0, 20.0), (500.0, 60.0)]);
    assert_eq!(suits(&s, open), None);
    let thin = id_of(&ex(&mut s, "node.create", json!({"type": "line", "x": 10, "y": 300, "width": 100})));
    assert_eq!(suits(&s, thin), None);
    // a line or a painting clipped to a layer means that layer
    ex(&mut s, "paint.pencil", json!({"inside": rect}));
    let line = stroke(&mut s, &[(40.0, 150.0), (360.0, 150.0)]);
    assert_eq!(suits(&s, line), Some(rect));
    let painting = id_of(&ex(&mut s, "paint.inside", json!({"id": rect, "select": false})));
    assert_eq!(suits(&s, painting), Some(rect));
    // a painting on its own is painted, not drawn inside
    let free = id_of(&ex(&mut s, "paint.create", json!({"x": 600, "y": 10, "width": 64, "height": 64, "select": false})));
    assert_eq!(suits(&s, free), None);
    // a hidden layer shows nothing
    ex(&mut s, "node.set", json!({"id": rect, "props": {"visible": false}}));
    assert_eq!((suits(&s, rect), suits(&s, line)), (None, None));
    assert_eq!(suits(&s, 987_654), None);
}

#[test]
fn an_export_that_draws_no_pixels_masks_the_lines_with_their_shape() {
    let (mut s, rect) = with_a_rectangle();
    let page = s.page().unwrap();
    ex(&mut s, "paint.pencil", json!({"inside": rect}));
    let line = stroke(&mut s, &[(40.0, 150.0), (360.0, 150.0)]);
    ex(&mut s, "paint.pencil", json!({"color": "#00ff00"}));
    let second = stroke(&mut s, &[(200.0, 60.0), (200.0, 240.0)]);
    let doc = s.doc().unwrap();
    let ids = [NodeId(rect), NodeId(line), NodeId(second)];
    let (flat, flat_ids) = crate::cmd::paint_layer::flattened_for(doc, &ids).expect("there is something to mask");
    // the rectangle, then one group: a copy of the rectangle as a mask and the two lines
    let kids = flat.node(page).unwrap().children.clone();
    assert_eq!((kids.len(), kids[0]), (2, NodeId(rect)));
    let group = flat.node(kids[1]).unwrap();
    assert!(matches!(group.kind, NodeKind::Group));
    assert_eq!(&group.children[1..], &[NodeId(line), NodeId(second)]);
    let mask = flat.node(group.children[0]).unwrap();
    assert!(mask.is_mask && matches!(mask.kind, NodeKind::Rectangle));
    assert_eq!(flat_ids, vec![NodeId(rect), group.id], "the lines are exported as their group");
    assert!(!flat.node(NodeId(line)).unwrap().plugin_data.contains_key(CLIP_KEY));
    // drawn by the renderer, the masked copy is the same picture
    let shot = |doc: &figcraft_doc::Document| {
        let view = figcraft_render::View { origin: (0.0, 0.0), scale: 1.0, width: 400, height: 300 };
        figcraft_render::render_view(doc, page, &view, &figcraft_render::Options::default()).unwrap()
    };
    let (a, b) = (shot(doc), shot(&flat));
    let differ = a.pixels().iter().zip(b.pixels()).filter(|(a, b)| a != b).count();
    assert_eq!(differ, 0, "{differ} pixels differ");
    // SVG and PDF: written with a mask
    let svg = crate::cmd::file::export_bytes(doc, &ids, figcraft_doc::ExportFormat::Svg, 1.0).unwrap();
    let svg = String::from_utf8(svg).unwrap();
    assert!(svg.contains("<mask"), "{svg}");
    assert!(crate::cmd::file::export_bytes(doc, &ids, figcraft_doc::ExportFormat::Pdf, 1.0).is_ok());
    // only one of the lines exported: it alone, masked
    let (flat, flat_ids) = crate::cmd::paint_layer::flattened_for(doc, &[NodeId(second)]).unwrap();
    let group = flat.node(flat_ids[0]).unwrap();
    assert_eq!((flat_ids.len(), group.children.len(), group.children[1]), (1, 2, NodeId(second)));
    assert!(flat.node(NodeId(line)).unwrap().plugin_data.contains_key(CLIP_KEY), "the other line is left as it is");
    // a document with nothing painted and nothing clipped is exported as it is
    let plain = Session::new();
    assert!(crate::cmd::paint_layer::flattened(plain.doc().unwrap()).is_none());
}

/// A picture of a shape with the lines drawn inside it is as large as the shape: the hidden ends
/// of the lines take no room (SVG and PDF already say so through the mask).
#[test]
fn an_export_takes_the_room_of_what_shows() {
    let (mut s, rect) = with_a_rectangle();
    ex(&mut s, "paint.pencil", json!({"inside": rect}));
    let line = stroke(&mut s, &[(40.0, 150.0), (360.0, 150.0)]);
    let doc = s.doc().unwrap();
    let setting = figcraft_doc::ExportSetting::default();
    let area = |ids: &[u64]| {
        let ids: Vec<NodeId> = ids.iter().map(|i| NodeId(*i)).collect();
        let r = crate::cmd::file::export_area(doc, &ids, &setting).unwrap();
        (r.x0, r.y0, r.x1, r.y1)
    };
    assert_eq!(area(&[rect, line]), (100.0, 100.0, 300.0, 200.0), "the rectangle's own room");
    // the line alone (40 to 360 across): no room outside the rectangle (a stroke's room has a margin
    // for its joins, so its height is not the line's width)
    let (x0, y0, x1, y1) = area(&[line]);
    assert_eq!((x0, x1), (100.0, 300.0));
    assert!(y0 >= 100.0 && y1 <= 200.0 && y0 <= 140.0 && y1 >= 160.0, "{y0} to {y1}");
    assert_eq!(inside::shown_bounds(doc, NodeId(rect)), None, "a layer that is not clipped is asked nothing");
    let png = crate::cmd::file::export_bytes(doc, &[NodeId(rect), NodeId(line)], figcraft_doc::ExportFormat::Png, 1.0).unwrap();
    // (the size is in the PNG's header: width and height, big-endian, after the 16 bytes before them)
    assert_eq!((&png[16..20], &png[20..24]), (&200u32.to_be_bytes()[..], &100u32.to_be_bytes()[..]));
    // "Include bounding box" still means the layers' boxes
    let boxes = figcraft_doc::ExportSetting { include_bounding_box: true, ..Default::default() };
    let r = crate::cmd::file::export_area(doc, &[NodeId(line)], &boxes).unwrap();
    assert_eq!((r.x0, r.x1), (40.0, 360.0));
    // a line that shows nowhere keeps its own room (an empty picture, not an error)
    ex(&mut s, "node.set", json!({"id": line, "props": {"x": 1000}}));
    let doc = s.doc().unwrap();
    let r = crate::cmd::file::export_area(doc, &[NodeId(line)], &setting).unwrap();
    assert!(r.x0 > 300.0 && r.width() > 300.0, "off the rectangle, as long as it is: {r:?}");
}

#[test]
fn a_hidden_shape_hides_its_lines_in_every_export() {
    let (mut s, rect) = with_a_rectangle();
    ex(&mut s, "paint.pencil", json!({"inside": rect}));
    let line = stroke(&mut s, &[(40.0, 150.0), (360.0, 150.0)]);
    ex(&mut s, "node.set", json!({"id": rect, "props": {"visible": false}}));
    let doc = s.doc().unwrap();
    let flat = crate::cmd::paint_layer::flattened(doc).unwrap();
    assert!(!flat.node(NodeId(line)).unwrap().visible);
}

/// What Unity's export draws of a layer is the layer by itself: a line drawn inside a shape goes
/// out as what shows of it.
#[test]
fn a_sprite_of_a_line_drawn_inside_is_what_shows_of_it() {
    let (mut s, rect) = with_a_rectangle();
    ex(&mut s, "paint.pencil", json!({"inside": rect}));
    let line = stroke(&mut s, &[(40.0, 150.0), (360.0, 150.0)]);
    let doc = s.doc().unwrap();
    let area = figcraft_geom::Rect::new(0.0, 100.0, 400.0, 200.0);
    let pix = figcraft_render::render_area(doc, &[NodeId(line)], area, 1.0).unwrap();
    let at = |x: u32, y: u32| pix.pixel(x, y).map(|p| [p.red(), p.green(), p.blue(), p.alpha()]).unwrap();
    assert_eq!((at(60, 50), at(340, 50)), ([0, 0, 0, 0], [0, 0, 0, 0]), "clear beside the rectangle");
    assert_eq!(at(200, 50), BLUE);
    assert_eq!(at(200, 20), [0, 0, 0, 0], "the rectangle itself is not in it");
}

/// What the canvas shows a stroke in hand through: the layer's alpha, or a clipping frame's shape.
#[test]
fn the_part_of_the_screen_a_layer_lets_show() {
    let (mut s, rect) = with_a_rectangle();
    let frame = id_of(&ex(&mut s, "node.create", json!({"type": "frame", "x": 10, "y": 10, "width": 40, "height": 40, "props": {"fills": []}})));
    let doc = s.doc().unwrap();
    // the page at half size: a 200 × 150 picture of its first 400 × 300
    let half = figcraft_geom::Affine::scale(0.5);
    let cover = figcraft_render::paint_layer::coverage(doc, NodeId(rect), (200, 150), half, false).unwrap();
    let at = |cover: &[u8], x: usize, y: usize| cover[y * 200 + x];
    assert_eq!(cover.len(), 200 * 150);
    assert_eq!((at(&cover, 100, 75), at(&cover, 40, 75), at(&cover, 100, 40), at(&cover, 160, 75)), (255, 0, 0, 0));
    // a frame with nothing in it draws nothing, and still clips to its box
    let alpha = figcraft_render::paint_layer::coverage(doc, NodeId(frame), (200, 150), half, false).unwrap();
    let shape = figcraft_render::paint_layer::coverage(doc, NodeId(frame), (200, 150), half, true).unwrap();
    assert_eq!((at(&alpha, 15, 15), at(&shape, 15, 15), at(&shape, 40, 15)), (0, 255, 0));
    assert!(figcraft_render::paint_layer::coverage(doc, NodeId(987_654), (200, 150), half, false).is_none());
    assert!(figcraft_render::paint_layer::coverage(doc, NodeId(rect), (200, 150), figcraft_geom::Affine::scale(f64::NAN), false).is_none());
}
