//! Graybox painting (G20.3): the paintings stacked in one place as layers: `paint.stack`,
//! `paint.above` (a new layer) and `paint.merge` (merge down).

use figcraft_doc::NodeId;
use figcraft_paint::layer::{CLIP_KEY, is_clipped};
use serde_json::{Value, json};

use super::{ex, layer, pixels, put, refused};
use crate::Session;

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const CLEAR: [u8; 4] = [0; 4];

fn id(v: &Value) -> u64 {
    v["id"].as_u64().unwrap()
}

fn stack(s: &mut Session, p: u64) -> Vec<u64> {
    ex(s, "paint.stack", json!({"id": p}))["ids"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap()).collect()
}

fn undo_len(s: &Session) -> usize {
    s.ds().unwrap().history.undo.len()
}

/// A 100 × 80 triangle with a painting inside at 2 pixels a unit; the triangle's and the
/// painting's ids.
fn triangle() -> (Session, u64, u64) {
    let mut s = Session::new();
    let t = id(&ex(&mut s, "shape.polygon", json!({"x": 100, "y": 100, "width": 100, "height": 80})));
    let p = id(&ex(&mut s, "paint.inside", json!({"id": t, "density": 2})));
    (s, t, p)
}

#[test]
fn a_new_layer_is_a_clear_painting_of_the_same_place_above_and_one_undo_step() {
    let (mut s, t, p) = triangle();
    assert_eq!(stack(&mut s, p), vec![p]);
    let undo = undo_len(&s);
    let q = id(&ex(&mut s, "paint.above", json!({"id": p})));
    assert_eq!(undo_len(&s), undo + 1);
    assert_eq!(stack(&mut s, p), vec![q, p], "top first");
    assert_eq!(stack(&mut s, q), vec![q, p]);
    let doc = s.doc().unwrap();
    let (a, b) = (doc.node(NodeId(p)).unwrap(), doc.node(NodeId(q)).unwrap());
    assert_eq!((b.transform, b.width, b.height, b.parent), (a.transform, a.width, a.height, a.parent));
    assert!(is_clipped(&b.plugin_data), "clipped to the triangle as the one below");
    assert_eq!(doc.index_in_parent(NodeId(q)), doc.index_in_parent(NodeId(p)).map(|i| i + 1));
    assert_eq!(s.selection(), vec![NodeId(q)]);
    let (la, lb) = (layer(&s, p), layer(&s, q));
    assert_eq!((lb.width, lb.height, lb.scale()), (la.width, la.height, la.scale()));
    assert!(lb.is_clear());
    assert_eq!(s.doc().unwrap().node(NodeId(q)).unwrap().name, "Painting 2");
    // the triangle is no painting: it is not in the stack
    assert!(!stack(&mut s, q).contains(&t));
    assert!(s.undo().unwrap());
    assert_eq!(stack(&mut s, p), vec![p]);
}

#[test]
fn a_line_drawn_inside_between_does_not_break_the_stack_and_another_place_is_not_in_it() {
    let (mut s, _, p) = triangle();
    let props = json!({"fills": [], "stroke": "#ff0000", "strokeWeight": 4, "pluginData": {CLIP_KEY: "1"}});
    ex(&mut s, "node.create", json!({"type": "vector", "path": "M 110 110 L 190 170", "closed": false, "props": props}));
    let q = id(&ex(&mut s, "paint.above", json!({"id": p})));
    // (made right above the painting: under the line; put it over the line)
    let parent = s.doc().unwrap().node(NodeId(q)).unwrap().parent.unwrap();
    let top = s.doc().unwrap().node(parent).unwrap().children.len() - 1;
    ex(&mut s, "node.reorder", json!({"id": q, "index": top}));
    assert_eq!(stack(&mut s, p), vec![q, p]);
    let elsewhere = id(&ex(&mut s, "paint.create", json!({"x": 400, "y": 400, "width": 50, "height": 50})));
    assert_eq!(stack(&mut s, elsewhere), vec![elsewhere]);
    assert_eq!(stack(&mut s, q), vec![q, p]);
}

#[test]
fn merge_down_paints_a_layer_into_the_one_below_as_it_shows() {
    let (mut s, _, p) = triangle();
    put(&mut s, p, (0, 0), (100, 160), RED);
    let q = id(&ex(&mut s, "paint.above", json!({"id": p})));
    put(&mut s, q, (100, 0), (100, 160), BLUE);
    ex(&mut s, "node.set", json!({"ids": [q], "props": {"opacity": 0.5}}));
    let undo = undo_len(&s);
    let r = ex(&mut s, "paint.merge", json!({"id": q}));
    assert_eq!(id(&r), p);
    assert_eq!(undo_len(&s), undo + 1, "one undo step");
    assert!(s.doc().unwrap().node(NodeId(q)).is_none(), "the upper one is gone");
    assert_eq!(s.selection(), vec![NodeId(p)]);
    let now = pixels(&mut s, p);
    assert_eq!(now.pixel(10, 10), RED);
    let half = now.pixel(150, 10);
    assert_eq!((half[2], (i32::from(half[3]) - 128).abs() <= 2), (255, true), "{half:?}: blue at its opacity");
    assert!(s.undo().unwrap());
    assert!(s.doc().unwrap().node(NodeId(q)).is_some());
    assert_eq!(pixels(&mut s, p).pixel(150, 10), CLEAR);
}

#[test]
fn merge_down_is_refused_with_nothing_below_or_a_hidden_layer() {
    let (mut s, _, p) = triangle();
    assert!(refused(&mut s, "paint.merge", json!({"id": p})).contains("no painting below"));
    let q = id(&ex(&mut s, "paint.above", json!({"id": p})));
    ex(&mut s, "node.set", json!({"ids": [p], "props": {"visible": false}}));
    assert!(refused(&mut s, "paint.merge", json!({"id": q})).contains("hidden"));
    assert!(s.execute("paint.above", &json!({"id": 99_999})).is_err());
}

#[test]
fn pinning_the_colour_panel_asks_the_app_and_junk_is_refused() {
    let mut s = Session::new();
    assert_eq!(ex(&mut s, "paint.color.pin", json!({"on": true})), json!({"on": true}));
    assert_eq!(s.ui_requests.iter().rfind(|r| r.kind == "paint.color.pin").map(|r| r.data.clone()), Some(json!({"on": true})));
    assert_eq!(ex(&mut s, "paint.color.pin", json!({})), json!({}), "no `on`: the other way round");
    assert!(refused(&mut s, "paint.color.pin", json!({"on": "sideways"})).contains("true or false"));
}

fn name(s: &Session, p: u64) -> String {
    s.doc().unwrap().node(NodeId(p)).unwrap().name.clone()
}

#[test]
fn a_painting_is_named_without_its_size_and_an_old_size_name_goes_when_it_is_resized() {
    // new paintings: "Painting N", not their size
    let (mut s, t, p) = triangle();
    assert_eq!(name(&s, p), "Painting 1");
    let other = id(&ex(&mut s, "paint.create", json!({"x": 400, "y": 0, "width": 50, "height": 50})));
    assert_eq!(name(&s, other), "Painting 2");
    // a painting of an older file, still named by the size it was made at (200 × 160 pixels)
    ex(&mut s, "object.rename", json!({"ids": [p], "name": "Painting 200×160"}));
    ex(&mut s, "node.set", json!({"id": t, "props": {"x": 120}}));
    assert_eq!(name(&s, p), "Painting 200×160", "moved, not resized: the name is right still");
    let undo = undo_len(&s);
    ex(&mut s, "node.set", json!({"id": t, "props": {"width": 200, "height": 160}}));
    assert_eq!(name(&s, p), "Painting 1", "its shape grew: the size in its name is gone");
    assert_eq!(undo_len(&s), undo + 1, "in the same undo step");
    ex(&mut s, "edit.undo", json!({}));
    assert_eq!(name(&s, p), "Painting 200×160", "undo brings both back");
    // a painting resized alone (more canvas), named by its size: named again
    ex(&mut s, "object.rename", json!({"ids": [other], "name": "Painting 50×50"}));
    ex(&mut s, "node.set", json!({"id": other, "props": {"width": 80}}));
    assert_eq!(name(&s, other), "Painting 1", "the first number free (the other is \"Painting 200×160\" again)");
    // a name the person gave stays
    ex(&mut s, "object.rename", json!({"ids": [p], "name": "Sky"}));
    ex(&mut s, "node.set", json!({"id": t, "props": {"width": 300, "height": 240}}));
    assert_eq!(name(&s, p), "Sky");
}
