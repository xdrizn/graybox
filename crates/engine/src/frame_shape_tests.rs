//! Graybox: a frame with an outline of its own (G19), through its commands.

use figcraft_doc::frame_shape;
use figcraft_doc::{NodeId, NodeKind};
use figcraft_geom::{Point, Shape};
use serde_json::{Value, json};

use super::{EDITING, HELPER_OF};
use crate::Session;

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

fn ex(s: &mut Session, command: &str, params: Value) -> Value {
    s.execute(command, &params).unwrap()
}

fn refused(s: &mut Session, command: &str, params: Value) -> String {
    s.execute(command, &params).unwrap_err().to_string()
}

fn id(v: &Value) -> u64 {
    v["id"].as_u64().unwrap()
}

/// A white page with a red 200 × 100 frame at (100, 100) that clips, holding a blue 200 × 100
/// rectangle at its bottom half's height (0, 50): the frame, the rectangle.
fn framed() -> (Session, u64, u64) {
    let mut s = Session::new();
    ex(&mut s, "page.setBackground", json!({"color": "#ffffff"}));
    let f = id(&ex(&mut s, "frame.create", json!({"x": 100, "y": 100, "width": 200, "height": 100, "props": {"fill": "#ff0000", "clip": true}})));
    let r = id(&ex(&mut s, "shape.rectangle", json!({"parent": f, "x": 0, "y": 50, "width": 200, "height": 100, "props": {"fill": "#0000ff"}})));
    (s, f, r)
}

/// A triangle over the frame's box: its top corners and the middle of its bottom side.
fn triangle() -> Value {
    json!([[0, 0], [200, 0], [100, 100]])
}

fn shot(s: &Session, w: u32, h: u32) -> impl Fn(u32, u32) -> [u8; 4] + use<> {
    let doc = s.doc().unwrap();
    let view = figcraft_render::View { origin: (0.0, 0.0), scale: 1.0, width: w, height: h };
    let shot = figcraft_render::render_view(doc, s.page().unwrap(), &view, &figcraft_render::Options::default()).unwrap();
    move |x, y| shot.pixel(x, y).map(|p| [p.red(), p.green(), p.blue(), p.alpha()]).unwrap()
}

fn node(s: &Session, id: u64) -> figcraft_doc::Node {
    s.doc().unwrap().node(NodeId(id)).unwrap().clone()
}

/// The points of a vector layer (none for any other layer).
fn points(s: &Session, id: u64) -> Vec<figcraft_doc::Vertex> {
    match node(s, id).kind {
        NodeKind::Vector { network } => network.vertices,
        _ => Vec::new(),
    }
}

fn page_box(s: &Session, id: u64) -> [f64; 4] {
    let b = s.doc().unwrap().world_bounds(NodeId(id)).unwrap();
    [b.x0, b.y0, b.width(), b.height()]
}

fn undo_len(s: &Session) -> usize {
    s.undo_depth().0
}

/// The helper on the page, if there is one.
fn helper(s: &Session) -> Option<u64> {
    let doc = s.doc().unwrap();
    let page = doc.node(s.page().unwrap()).unwrap();
    let noted = page.plugin_data.get(EDITING).map(|t| t.parse::<u64>().unwrap());
    let there: Vec<u64> =
        page.children.iter().filter(|c| doc.node(**c).is_some_and(|n| n.plugin_data.contains_key(HELPER_OF))).map(|c| c.0).collect();
    assert!(there.len() <= 1, "one helper at most");
    assert_eq!(noted, there.first().copied(), "the page's note and the helper go together");
    noted
}

const WHITE: [u8; 4] = [255, 255, 255, 255];

#[test]
fn a_frame_given_an_outline_fills_and_clips_by_it() {
    let (mut s, f, r) = framed();
    let before = shot(&s, 400, 300);
    assert_eq!((before(110, 110), before(110, 190), before(290, 190)), (RED, BLUE, BLUE), "a plain frame: its whole box");
    let undo = undo_len(&s);
    let said = ex(&mut s, "frame.shape.set", json!({"id": f, "points": triangle()}));
    assert_eq!(said, json!({"id": f, "width": 200.0, "height": 100.0}));
    assert_eq!(undo_len(&s), undo + 1, "one undo step");
    assert!(frame_shape::has(&node(&s, f)));
    let now = shot(&s, 400, 300);
    assert_eq!(now(200, 120), RED, "the frame's fill, inside the triangle");
    assert_eq!(now(200, 180), BLUE, "what it holds, inside the triangle");
    assert_eq!((now(110, 190), now(290, 190)), (WHITE, WHITE), "what it holds is cut by the outline");
    assert_eq!((now(105, 140), now(295, 140)), (WHITE, WHITE), "and so is its own fill");
    assert_eq!(page_box(&s, r), [100.0, 150.0, 200.0, 100.0], "the rectangle is where it was");
    assert!(s.undo().unwrap());
    assert!(node(&s, f).plugin_data.is_empty(), "undone, it is the frame it was");
    let back = shot(&s, 400, 300);
    assert_eq!((back(110, 190), back(105, 140)), (BLUE, RED));
}

#[test]
fn the_frames_box_becomes_the_outlines_and_what_it_holds_stays_on_the_page() {
    let (mut s, f, r) = framed();
    // a diamond that reaches 40 to the left of the box and 20 above it
    let said = ex(&mut s, "frame.shape.set", json!({"id": f, "points": [[-40, 50], [100, -20], [200, 50], [100, 100]]}));
    assert_eq!((said["width"].clone(), said["height"].clone()), (json!(240.0), json!(120.0)));
    assert_eq!(page_box(&s, f), [60.0, 80.0, 240.0, 120.0]);
    assert_eq!(page_box(&s, r), [100.0, 150.0, 200.0, 100.0], "not moved on the page");
    let n = node(&s, r);
    assert_eq!((n.transform.as_coeffs()[4], n.transform.as_coeffs()[5]), (40.0, 70.0), "so further in, in the frame");
    let now = shot(&s, 400, 300);
    assert_eq!(now(70, 148), RED, "the diamond's left point");
    assert_eq!(now(200, 90), RED, "its top");
    assert_eq!(now(70, 100), WHITE);
    // resized, the outline stretches with the box
    ex(&mut s, "node.set", json!({"id": f, "props": {"width": 120, "height": 240}}));
    let n = node(&s, f);
    let path = figcraft_doc::geometry::shape_path(&n).unwrap();
    assert!(path.winding(Point::new(60.0, 100.0)) != 0 && path.winding(Point::new(5.0, 5.0)) == 0);
    assert!(
        path.winding(Point::new(2.0, 140.0)) != 0 && path.winding(Point::new(2.0, 100.0)) == 0,
        "the left point is still as far down the left side"
    );
}

#[test]
fn rounded_points_and_an_auto_layout_frame() {
    let (mut s, f, r) = framed();
    ex(&mut s, "node.set", json!({"id": f, "props": {"layout": "horizontal"}}));
    ex(&mut s, "node.set", json!({"id": f, "props": {"width": 200, "height": 100}}));
    let laid = page_box(&s, r);
    ex(&mut s, "frame.shape.set", json!({"id": f, "points": [[0, 0, 20], [200, 0, 20], [200, 100, 20], [0, 100, 20]]}));
    assert_eq!(page_box(&s, r), laid, "auto layout arranges by the box, the outline only clips");
    let n = node(&s, f);
    let path = figcraft_doc::geometry::shape_path(&n).unwrap();
    assert!(path.winding(Point::new(2.0, 2.0)) == 0 && path.winding(Point::new(20.0, 20.0)) != 0, "round corners, a radius a point");
    assert_eq!(n.corners.radii, [0.0; 4]);
}

#[test]
fn editing_a_frames_shape_goes_through_a_helper_the_vector_editor_edits() {
    let (mut s, f, r) = framed();
    let undo = undo_len(&s);
    let said = ex(&mut s, "frame.shape.edit", json!({"id": f}));
    let h = said["helper"].as_u64().unwrap();
    assert_eq!(said["id"], json!(f));
    assert_eq!(helper(&s), Some(h));
    assert_eq!(undo_len(&s), undo, "opening the editor is no step");
    let ve = crate::vectoredit::editing(&s).unwrap();
    assert_eq!(ve.id, NodeId(h), "the vector editor is on the helper");
    assert_eq!(super::editing(&s), Some((NodeId(f), NodeId(h))));
    let hn = node(&s, h);
    assert!(matches!(&hn.kind, NodeKind::Vector { network } if network.vertices.len() == 4), "the frame's rectangle, four points");
    assert!(hn.fills.is_empty() && hn.strokes.is_empty(), "it paints nothing");
    assert_eq!(page_box(&s, h), [100.0, 100.0, 200.0, 100.0], "right over the frame");
    assert!(!frame_shape::has(&node(&s, f)), "nothing changed yet");
    // the bottom left corner (the rectangle's fourth point) goes to the middle of the bottom side
    let corner = points(&s, h).iter().position(|v| v.x == 0.0 && v.y == 100.0).unwrap();
    ex(&mut s, "vector.edit.moveVertices", json!({"vertices": [corner], "dx": 100, "dy": 0}));
    assert_eq!(undo_len(&s), undo + 1, "the edit is one step, the frame's outline in it");
    assert!(frame_shape::has(&node(&s, f)));
    let now = shot(&s, 400, 300);
    assert_eq!(now(110, 190), WHITE, "the corner is cut off, and what the frame holds with it");
    assert_eq!((now(290, 190), now(200, 120)), (BLUE, RED));
    // leaving the editor takes the helper away and selects the frame
    ex(&mut s, "vector.edit.end", json!({}));
    assert_eq!(helper(&s), None);
    assert!(s.doc().unwrap().node(NodeId(h)).is_none());
    assert_eq!(s.selection(), vec![NodeId(f)]);
    assert_eq!(undo_len(&s), undo + 1, "leaving is no step");
    assert_eq!(shot(&s, 400, 300)(110, 190), WHITE);
    assert_eq!(page_box(&s, r), [100.0, 150.0, 200.0, 100.0]);
}

#[test]
fn undo_and_redo_after_leaving_the_editor_leave_no_helper_behind() {
    let (mut s, f, _) = framed();
    let undo = undo_len(&s);
    let h = ex(&mut s, "frame.shape.edit", json!({"id": f}))["helper"].as_u64().unwrap();
    let corner = points(&s, h).iter().position(|v| v.x == 0.0 && v.y == 100.0).unwrap();
    ex(&mut s, "vector.edit.moveVertices", json!({"vertices": [corner], "dx": 100, "dy": 0}));
    ex(&mut s, "vector.edit.end", json!({}));
    // the edit goes back, and no helper is left behind
    assert!(s.undo().unwrap());
    assert_eq!(helper(&s), None, "the helper an undo brings back is taken away");
    assert!(crate::vectoredit::editing(&s).is_err());
    assert!(!frame_shape::has(&node(&s, f)));
    assert_eq!(shot(&s, 400, 300)(110, 190), BLUE);
    assert!(s.redo().unwrap());
    assert_eq!(helper(&s), None);
    assert!(frame_shape::has(&node(&s, f)));
    assert_eq!(shot(&s, 400, 300)(110, 190), WHITE);
    assert!(s.undo().unwrap());
    assert_eq!(helper(&s), None);
    assert!(node(&s, f).plugin_data.is_empty(), "undone: the frame it was");
    assert_eq!(undo_len(&s), undo);
}

#[test]
fn a_point_dragged_past_the_box_grows_the_box_and_the_helper_stays_over_the_frame() {
    let (mut s, f, r) = framed();
    let h = ex(&mut s, "frame.shape.edit", json!({"id": f}))["helper"].as_u64().unwrap();
    let corner = points(&s, h).iter().position(|v| v.x == 0.0 && v.y == 0.0).unwrap();
    ex(&mut s, "vector.edit.moveVertices", json!({"vertices": [corner], "dx": -50, "dy": -30}));
    assert_eq!(page_box(&s, f), [50.0, 70.0, 250.0, 130.0]);
    assert_eq!(page_box(&s, h), [50.0, 70.0, 250.0, 130.0], "the helper and the frame cover the same box");
    assert_eq!(page_box(&s, r), [100.0, 150.0, 200.0, 100.0]);
    assert_eq!(shot(&s, 400, 300)(60, 80), RED, "the frame is drawn out to the new point");
    // again, from the new box
    ex(&mut s, "vector.edit.moveVertices", json!({"vertices": [corner], "dx": 20, "dy": 0}));
    assert_eq!(page_box(&s, f), [70.0, 70.0, 230.0, 130.0]);
    assert_eq!(page_box(&s, r), [100.0, 150.0, 200.0, 100.0]);
    // undone while editing: still editing, the frame as it was one step ago
    assert!(s.undo().unwrap());
    assert_eq!(helper(&s), Some(h));
    assert_eq!(crate::vectoredit::editing(&s).unwrap().id, NodeId(h));
    assert_eq!(page_box(&s, f), [50.0, 70.0, 250.0, 130.0]);
}

#[test]
fn entering_and_leaving_without_an_edit_leaves_the_frame_as_it_was() {
    let (mut s, f, _) = framed();
    let was = node(&s, f);
    // (the selected frame, when none is named)
    ex(&mut s, "select.set", json!({"ids": [f]}));
    let undo = undo_len(&s);
    ex(&mut s, "frame.shape.edit", json!({}));
    ex(&mut s, "vector.edit.end", json!({}));
    assert_eq!(node(&s, f), was);
    assert_eq!(helper(&s), None);
    assert_eq!(undo_len(&s), undo, "no step to undo for nothing");
    // an undo while the editor is open and nothing was edited: the step before goes, the editor with it
    ex(&mut s, "frame.shape.edit", json!({}));
    assert!(s.undo().unwrap());
    assert_eq!(helper(&s), None);
    assert!(super::editing(&s).is_none());
    assert!(s.redo().unwrap());
    assert_eq!(node(&s, f), was);
    assert_eq!(helper(&s), None);
    // a second frame's shape asked for while the first is edited: the first is finished
    let g = id(&ex(&mut s, "frame.create", json!({"x": 400, "y": 100, "width": 50, "height": 50})));
    let h1 = ex(&mut s, "frame.shape.edit", json!({"id": f}))["helper"].as_u64().unwrap();
    let h2 = ex(&mut s, "frame.shape.edit", json!({"id": g}))["helper"].as_u64().unwrap();
    assert!(s.doc().unwrap().node(NodeId(h1)).is_none() || h1 == h2);
    assert_eq!(helper(&s), Some(h2));
    assert_eq!(super::editing(&s).map(|(frame, _)| frame), Some(NodeId(g)));
}

#[test]
fn an_edited_shape_is_edited_again_from_its_points() {
    let (mut s, f, _) = framed();
    ex(&mut s, "frame.shape.set", json!({"id": f, "points": triangle()}));
    ex(&mut s, "node.set", json!({"id": f, "props": {"width": 400}}));
    let h = ex(&mut s, "frame.shape.edit", json!({"id": f}))["helper"].as_u64().unwrap();
    let points = points(&s, h);
    assert_eq!(points.len(), 3, "its three points, not a traced path");
    assert!(points.iter().any(|v| v.x == 200.0 && v.y == 100.0), "stretched with the frame");
    assert_eq!(page_box(&s, h), [100.0, 100.0, 400.0, 100.0]);
}

#[test]
fn reset_gives_the_rectangle_back() {
    let (mut s, f, r) = framed();
    ex(&mut s, "frame.shape.set", json!({"id": f, "points": triangle()}));
    assert_eq!(ex(&mut s, "frame.shape.reset", json!({"ids": [f, r]})), json!({"ids": [f]}));
    assert!(node(&s, f).plugin_data.is_empty());
    assert_eq!(shot(&s, 400, 300)(110, 190), BLUE);
    assert_eq!(ex(&mut s, "frame.shape.reset", json!({"ids": [f]})), json!({"ids": []}), "nothing to reset");
}

#[test]
fn what_is_no_frame_and_junk_are_refused_with_a_reason() {
    let (mut s, f, r) = framed();
    let was = s.doc().unwrap().clone();
    assert!(refused(&mut s, "frame.shape.edit", json!({"id": r})).contains("is no frame"));
    assert!(refused(&mut s, "frame.shape.set", json!({"id": r, "points": triangle()})).contains("is no frame"));
    assert!(
        refused(&mut s, "frame.shape.edit", json!({"id": 99999})).contains("99999")
            || refused(&mut s, "frame.shape.edit", json!({"id": 99999})).len() > 3
    );
    assert!(refused(&mut s, "frame.shape.edit", json!({"id": "x"})).contains("not a layer"));
    for points in
        [json!(null), json!("x"), json!([]), json!([[0, 0], [1, 1]]), json!([[0, 0], [1, "a"], [2, 2]]), json!([[0, 0], [1e308, 5], [2, 2]])]
    {
        assert!(!refused(&mut s, "frame.shape.set", json!({"id": f, "points": points})).is_empty());
    }
    // three points on one line close no area
    assert!(refused(&mut s, "frame.shape.set", json!({"id": f, "points": [[0, 0], [50, 0], [100, 0]]})).contains("close no area"));
    ex(&mut s, "select.none", json!({}));
    assert!(refused(&mut s, "frame.shape.edit", json!({})).contains("Select one frame"));
    assert!(refused(&mut s, "frame.shape.reset", json!({})).contains("Select a frame"));
    assert_eq!(*s.doc().unwrap(), was, "nothing changed");
    // an instance's shape is its main component's
    ex(&mut s, "component.create", json!({"ids": [f]}));
    let inst = id(&ex(&mut s, "instance.place", json!({"component": f, "x": 600, "y": 400})));
    assert!(refused(&mut s, "frame.shape.edit", json!({"id": inst})).contains("main component"));
}

#[test]
fn the_outline_is_kept_in_the_file_and_by_a_duplicate() {
    let (mut s, f, _) = framed();
    ex(&mut s, "frame.shape.set", json!({"id": f, "points": triangle()}));
    let copy = ex(&mut s, "edit.duplicate", json!({"ids": [f]}));
    let copy = copy["ids"][0].as_u64().unwrap();
    assert_eq!(node(&s, copy).plugin_data.get(frame_shape::KEY), node(&s, f).plugin_data.get(frame_shape::KEY));
    // saved while its shape is being edited: the helper is in the file, and goes at the first edit
    ex(&mut s, "frame.shape.edit", json!({"id": f}));
    let bytes = crate::cmd::file::file_bytes(s.ds().unwrap()).unwrap();
    let (doc, _) = crate::cmd::file::load_bytes(&bytes, "x.figcraft").unwrap();
    let mut t = Session::with_document(doc);
    assert!(frame_shape::has(&node(&t, f)));
    ex(&mut t, "shape.rectangle", json!({"x": 0, "y": 0, "width": 10, "height": 10}));
    assert_eq!(helper(&t), None);
    assert_eq!(shot(&t, 400, 300)(110, 190), WHITE, "drawn as it was saved");
}

#[test]
fn a_click_a_stroke_and_the_exports_follow_the_outline() {
    use crate::{PointerEvent, PointerKind};
    let (mut s, f, r) = framed();
    ex(&mut s, "frame.shape.set", json!({"id": f, "points": triangle()}));
    ex(&mut s, "select.none", json!({}));
    // inside the box, outside the triangle: a click on nothing
    for kind in [PointerKind::Down, PointerKind::Up] {
        s.pointer(&PointerEvent::at(kind, 110.0, 190.0, 1.0)).unwrap();
    }
    assert!(s.selection().is_empty(), "the corner of the box is no part of the frame");
    // nor does a press there that moves a hair (a drag-select) reach the layer inside by its box
    for (kind, x) in [(PointerKind::Down, 110.0), (PointerKind::Move, 110.5), (PointerKind::Up, 110.5)] {
        s.pointer(&PointerEvent::at(kind, x, 190.0, 1.0)).unwrap();
    }
    assert!(s.selection().is_empty(), "a drag-select from the cut corner starts on the page");
    // while one that starts inside the outline selects what it touches inside, as in any frame
    for (kind, x) in [(PointerKind::Down, 150.0), (PointerKind::Move, 152.0), (PointerKind::Up, 152.0)] {
        s.pointer(&PointerEvent::at(kind, x, 102.0, 1.0)).unwrap();
    }
    ex(&mut s, "select.none", json!({}));
    for kind in [PointerKind::Down, PointerKind::Up] {
        s.pointer(&PointerEvent::at(kind, 200.0, 110.0, 1.0)).unwrap();
    }
    assert_eq!(s.selection(), vec![NodeId(f)]);
    // a stroke runs along the slanted sides
    ex(&mut s, "node.set", json!({"ids": [f], "props": {"stroke": "#00ff00", "strokeWeight": 6, "strokeAlign": "inside"}}));
    let px = shot(&s, 400, 300);
    // (the left side goes from (100, 100) to (200, 200): (152, 150) is 2 inside it)
    assert_eq!(px(152, 150), [0, 255, 0, 255], "the stroke, inside the slanted side");
    assert_eq!(px(140, 150), WHITE, "nothing outside it");
    assert_eq!(px(104, 196), WHITE, "and none along the box");
    // SVG: clipped by a path, not by the box
    let doc = s.doc().unwrap();
    let svg = figcraft_svg::export_svg(doc, &[NodeId(f)], &figcraft_svg::SvgOptions::default()).unwrap();
    let clip = svg.split("<clipPath").nth(1).and_then(|c| c.split("</clipPath>").next()).unwrap_or_else(|| panic!("a clip in {svg}"));
    assert!(clip.contains("<path") && !clip.contains("<rect"), "the clip is the outline: {clip}");
    // PDF: written
    assert!(figcraft_pdf::export_nodes_pdf(doc, &[NodeId(f)]).unwrap().starts_with(b"%PDF"));
    // Unity: the frame's sprite is the triangle; what it holds follows as a layer of its own
    let dir = std::env::temp_dir().join(format!("graybox-frame-shape-unity-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let out = ex(&mut s, "game.unity.export", json!({"frame": f, "dir": dir.to_string_lossy()}));
    let folder = std::path::PathBuf::from(out["screens"][0]["folder"].as_str().unwrap());
    let layout: Value = serde_json::from_slice(&std::fs::read(folder.join("layout.json")).unwrap()).unwrap();
    let png = std::fs::read(folder.join(layout["root"]["sprite"].as_str().unwrap())).unwrap();
    let pix = figcraft_render::images::decode(&png).unwrap();
    let alpha = |x: usize, y: usize| pix.data()[(y * pix.width() as usize + x) * 4 + 3];
    assert_eq!((alpha(100, 30), alpha(10, 90)), (255, 0), "the sprite has the outline's shape");
    assert!(layout["root"]["children"].as_array().unwrap().iter().any(|k| k["id"] == json!(r)), "the layer inside is exported");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_component_with_a_shape_gives_it_to_its_instances() {
    let (mut s, f, _) = framed();
    ex(&mut s, "frame.shape.set", json!({"id": f, "points": triangle()}));
    ex(&mut s, "component.create", json!({"ids": [f]}));
    assert!(frame_shape::has(&node(&s, f)), "the component kept it");
    let inst = id(&ex(&mut s, "instance.place", json!({"component": f, "x": 200, "y": 350})));
    assert_eq!(page_box(&s, inst), [100.0, 300.0, 200.0, 100.0], "(placed by its middle)");
    assert!(frame_shape::has(&node(&s, inst)), "the instance is born with it");
    let px = shot(&s, 400, 420);
    assert_eq!((px(200, 310), px(110, 390)), (RED, WHITE), "and draws it");
    // the main's shape changed: the instance follows
    ex(&mut s, "frame.shape.set", json!({"id": f, "points": [[0, 0], [200, 0], [200, 100]]}));
    let px = shot(&s, 400, 420);
    assert_eq!((px(290, 390), px(110, 390)), (BLUE, WHITE), "the instance took the new outline");
    ex(&mut s, "frame.shape.reset", json!({"ids": [f]}));
    assert!(!frame_shape::has(&node(&s, inst)), "and the rectangle, when the main is reset");
}

#[test]
fn copy_and_paste_keep_the_outline() {
    let (mut s, f, _) = framed();
    ex(&mut s, "frame.shape.set", json!({"id": f, "points": triangle()}));
    ex(&mut s, "edit.copy", json!({"ids": [f]}));
    let pasted = ex(&mut s, "edit.paste", json!({"x": 100, "y": 300}));
    let copy = pasted["ids"][0].as_u64().unwrap();
    assert_ne!(copy, f);
    assert_eq!(node(&s, copy).plugin_data.get(frame_shape::KEY), node(&s, f).plugin_data.get(frame_shape::KEY));
    let px = shot(&s, 400, 420);
    assert_eq!((px(200, 310), px(110, 390)), (RED, WHITE), "the copy draws the triangle");
}

#[test]
fn a_shaped_frame_has_no_corner_radius_handles() {
    let (mut s, f, _) = framed();
    assert!(!crate::shape_handles::handles(s.doc().unwrap(), &[NodeId(f)], 1.0).is_empty(), "a plain frame has them");
    ex(&mut s, "frame.shape.set", json!({"id": f, "points": triangle()}));
    assert!(crate::shape_handles::handles(s.doc().unwrap(), &[NodeId(f)], 1.0).is_empty(), "each point has its corner: none for the box");
}

/// A shape turned into a frame (`frame.shape.from`, G19.2).
#[path = "frame_from_tests.rs"]
mod from;
