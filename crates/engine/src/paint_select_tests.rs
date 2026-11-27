//! Painting (G18.7): a paint layer's selection (`paint.select`), the tools kept inside it, and what
//! is done to the selected pixels (`paint.clear`, `paint.transform`, `paint.paste`).

use base64::Engine as _;
use figcraft_doc::NodeId;
use figcraft_paint::{Mask, Raster, Rect};
use serde_json::{Value, json};

use super::{Squares, ex, painting, pixels, put, refused};
use crate::Session;
use crate::cmd::file::{file_bytes, load_bytes};
use crate::cmd::paint_layer::{selection, set_test_rasterizer};

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

fn mask(s: &Session, id: u64) -> Option<Mask> {
    selection(s.doc().unwrap(), NodeId(id))
}

/// The box round what is selected, as `paint.get` says it.
fn said(s: &mut Session, id: u64) -> Value {
    ex(s, "paint.get", json!({"id": id}))["selection"].clone()
}

fn rect(s: &mut Session, id: u64, from: (i32, i32), to: (i32, i32), op: &str) -> Value {
    ex(s, "paint.select", json!({"id": id, "kind": "rect", "from": [from.0, from.1], "to": [to.0, to.1], "op": op}))
}

#[test]
fn a_selection_is_the_layers_own_and_every_change_is_one_undo_step() {
    let (mut s, id) = painting();
    assert_eq!(said(&mut s, id), Value::Null);
    let steps = s.undo_depth().0;
    let r = rect(&mut s, id, (100, 50), (300, 150), "replace");
    assert_eq!(r, json!({"changed": true, "selection": [100, 50, 200, 100]}));
    assert_eq!(said(&mut s, id), json!([100, 50, 200, 100]));
    let m = mask(&s, id).unwrap();
    assert_eq!((m.at(100, 50), m.at(299, 149), m.at(99, 50), m.at(300, 149)), (255, 255, 0, 0));
    assert_eq!(s.doc().unwrap().images.len(), 1, "it is kept as one picture");
    // the same again is no change and no undo step
    assert_eq!(rect(&mut s, id, (100, 50), (300, 150), "replace")["changed"], json!(false));
    assert_eq!(s.undo_depth().0, steps + 1);
    ex(&mut s, "edit.undo", json!({}));
    assert!(mask(&s, id).is_none());
    assert!(s.doc().unwrap().images.is_empty(), "its picture left with it");
    ex(&mut s, "edit.redo", json!({}));
    assert_eq!(said(&mut s, id), json!([100, 50, 200, 100]));
    // letting go of it is a step too, and takes its picture away
    assert_eq!(ex(&mut s, "paint.select", json!({"id": id, "kind": "none"})), json!({"changed": true, "selection": null}));
    assert!(s.doc().unwrap().images.is_empty());
    assert_eq!(ex(&mut s, "paint.select", json!({"id": id, "kind": "none"}))["changed"], json!(false));
    ex(&mut s, "edit.undo", json!({}));
    assert_eq!(said(&mut s, id), json!([100, 50, 200, 100]));
}

#[test]
fn selections_add_take_away_cross_and_turn_inside_out() {
    let (mut s, id) = painting();
    rect(&mut s, id, (100, 100), (200, 200), "replace");
    assert_eq!(rect(&mut s, id, (150, 150), (300, 250), "add")["selection"], json!([100, 100, 200, 150]));
    let m = mask(&s, id).unwrap();
    assert_eq!((m.at(120, 120), m.at(280, 240), m.at(280, 120)), (255, 255, 0));
    assert_eq!(rect(&mut s, id, (100, 100), (200, 200), "subtract")["selection"], json!([150, 150, 150, 100]));
    let m = mask(&s, id).unwrap();
    assert_eq!((m.at(160, 160), m.at(210, 160), m.at(160, 210)), (0, 255, 255));
    assert_eq!(rect(&mut s, id, (0, 0), (250, 300), "intersect")["selection"], json!([150, 150, 100, 100]));
    // taking everything away leaves no selection
    assert_eq!(rect(&mut s, id, (0, 0), (600, 300), "subtract"), json!({"changed": true, "selection": null}));
    // with nothing selected: adding selects, taking away and crossing select nothing
    assert_eq!(rect(&mut s, id, (10, 10), (20, 20), "subtract")["changed"], json!(false));
    assert_eq!(rect(&mut s, id, (10, 10), (20, 20), "intersect")["changed"], json!(false));
    assert_eq!(rect(&mut s, id, (10, 10), (20, 20), "add")["selection"], json!([10, 10, 10, 10]));
    // inside out, everything, and inside out of everything
    assert_eq!(ex(&mut s, "paint.select", json!({"id": id, "kind": "invert"}))["selection"], json!([0, 0, 600, 300]));
    let m = mask(&s, id).unwrap();
    assert_eq!((m.at(15, 15), m.at(5, 5), m.at(599, 299)), (0, 255, 255));
    assert_eq!(ex(&mut s, "paint.select", json!({"id": id, "kind": "all"}))["selection"], json!([0, 0, 600, 300]));
    assert!(mask(&s, id).unwrap().is_all());
    assert_eq!(ex(&mut s, "paint.select", json!({"id": id, "kind": "invert"})), json!({"changed": true, "selection": null}));
    // inside out of nothing is everything
    ex(&mut s, "paint.select", json!({"id": id, "kind": "invert"}));
    assert!(mask(&s, id).unwrap().is_all());
}

#[test]
fn an_ellipse_a_freehand_line_and_a_colour_select_too() {
    let (mut s, id) = painting();
    assert_eq!(
        ex(&mut s, "paint.select", json!({"id": id, "kind": "ellipse", "from": [100, 100], "to": [200, 200]}))["selection"],
        json!([100, 100, 100, 100])
    );
    let m = mask(&s, id).unwrap();
    assert_eq!((m.at(150, 150), m.at(102, 102)), (255, 0));
    assert!(m.data().iter().any(|&v| v > 30 && v < 220), "its edge is smooth");
    let line = json!([[300, 50], [400, 50], [300, 150]]);
    assert_eq!(ex(&mut s, "paint.select", json!({"id": id, "kind": "lasso", "points": line}))["selection"], json!([300, 50, 100, 100]));
    let m = mask(&s, id).unwrap();
    assert_eq!((m.at(310, 60), m.at(390, 140), m.at(150, 150)), (255, 0, 0));
    // by colour: a red block on the clear layer
    put(&mut s, id, (50, 50), (100, 60), RED);
    assert_eq!(ex(&mut s, "paint.select", json!({"id": id, "kind": "color", "x": 60, "y": 60}))["selection"], json!([50, 50, 100, 60]));
    // the clear part round it, added to the block, is everything
    ex(&mut s, "paint.select", json!({"id": id, "kind": "color", "x": 0, "y": 0, "tolerance": 0.2, "op": "add"}));
    assert!(mask(&s, id).unwrap().is_all());
    // feathering softens the edge and keeps the selection in place
    rect(&mut s, id, (100, 100), (200, 200), "replace");
    let r = ex(&mut s, "paint.select", json!({"id": id, "kind": "feather", "radius": 4}));
    assert_eq!(r["changed"], json!(true));
    let m = mask(&s, id).unwrap();
    assert_eq!(m.at(150, 150), 255);
    assert!(m.at(100, 150) > 60 && m.at(100, 150) < 200 && m.at(97, 150) > 0 && m.at(97, 150) < m.at(100, 150));
    // nothing selected: nothing to feather
    ex(&mut s, "paint.select", json!({"id": id, "kind": "none"}));
    assert_eq!(ex(&mut s, "paint.select", json!({"id": id, "kind": "feather", "radius": 4})), json!({"changed": false, "selection": null}));
}

#[test]
fn a_stroke_and_a_fill_change_only_what_is_selected() {
    let (mut s, id) = painting();
    set_test_rasterizer(Some(Box::new(Squares)));
    rect(&mut s, id, (100, 0), (200, 300), "replace");
    // a row of 20 pixel squares from 50 to 250: only those from 100 to 200 are painted
    let points: Vec<[i32; 2]> = (0..=10).map(|i| [50 + i * 20, 100]).collect();
    let r = ex(&mut s, "paint.stroke", json!({"id": id, "points": points, "color": "#ff0000", "size": 20}));
    assert_eq!(r["changed"], json!(true));
    let px = pixels(&mut s, id);
    assert_eq!(px.used(), Some(Rect::new(100, 90, 100, 20)));
    assert_eq!(px.pixel(150, 100), RED);
    // the eraser too: outside the selection the paint stays
    ex(&mut s, "paint.select", json!({"id": id, "kind": "invert"}));
    ex(&mut s, "paint.stroke", json!({"id": id, "points": [[150, 100]], "erase": true, "size": 40}));
    assert_eq!(pixels(&mut s, id).used(), Some(Rect::new(100, 90, 100, 20)), "nothing of it was selected");
    ex(&mut s, "paint.select", json!({"id": id, "kind": "invert"}));
    ex(&mut s, "paint.stroke", json!({"id": id, "points": [[100, 100]], "erase": true, "size": 20}));
    assert_eq!(pixels(&mut s, id).used(), Some(Rect::new(110, 90, 90, 20)));
    // a stroke wholly outside changes nothing and is no undo step
    let steps = s.undo_depth().0;
    assert_eq!(ex(&mut s, "paint.stroke", json!({"id": id, "points": [[400, 200]], "color": "#00ff00", "size": 20})), json!({"changed": false}));
    assert_eq!(s.undo_depth().0, steps);
    // the stand-in's fill takes the whole row: of it, what is selected
    ex(&mut s, "paint.fill", json!({"id": id, "x": 300, "y": 250, "color": "#0000ff", "tolerance": 1.0}));
    let px = pixels(&mut s, id);
    assert_eq!((px.pixel(100, 250), px.pixel(199, 250), px.pixel(99, 250), px.pixel(200, 250)), (BLUE, BLUE, [0; 4], [0; 4]));
    // a soft edge takes paint in part
    ex(&mut s, "paint.select", json!({"id": id, "kind": "none"}));
    ex(&mut s, "paint.put", json!({"id": id, "x": 0, "y": 0, "width": 600, "height": 300, "pixels": super::solid(600, 300, [0; 4])}));
    rect(&mut s, id, (300, 0), (600, 300), "replace");
    ex(&mut s, "paint.select", json!({"id": id, "kind": "feather", "radius": 6}));
    ex(&mut s, "paint.stroke", json!({"id": id, "points": [[300, 150]], "color": "#ff0000", "size": 40}));
    let px = pixels(&mut s, id);
    assert_eq!(px.pixel(315, 150), RED);
    assert_eq!(px.pixel(285, 150), [0; 4]);
    let edge = px.pixel(300, 150);
    assert!(edge[0] == 255 && edge[3] > 60 && edge[3] < 200, "half way in at the edge: {edge:?}");
    set_test_rasterizer(None);
}

#[test]
fn clear_takes_away_what_is_selected() {
    let (mut s, id) = painting();
    put(&mut s, id, (100, 100), (100, 100), RED);
    rect(&mut s, id, (150, 0), (600, 300), "replace");
    let steps = s.undo_depth().0;
    assert_eq!(ex(&mut s, "paint.clear", json!({"id": id})), json!({"changed": true}));
    assert_eq!(pixels(&mut s, id).used(), Some(Rect::new(100, 100, 50, 100)));
    assert_eq!(said(&mut s, id), json!([150, 0, 450, 300]), "the selection stays");
    assert_eq!(ex(&mut s, "paint.clear", json!({"id": id})), json!({"changed": false}));
    assert_eq!(s.undo_depth().0, steps + 1);
    ex(&mut s, "edit.undo", json!({}));
    assert_eq!(pixels(&mut s, id).used(), Some(Rect::new(100, 100, 100, 100)));
    // with nothing selected the whole painting goes
    ex(&mut s, "paint.select", json!({"id": id, "kind": "none"}));
    assert_eq!(ex(&mut s, "paint.clear", json!({"id": id})), json!({"changed": true}));
    assert!(pixels(&mut s, id).is_clear());
}

#[test]
fn what_is_selected_moves_with_its_selection_in_one_undo_step() {
    let (mut s, id) = painting();
    put(&mut s, id, (100, 100), (100, 100), RED);
    put(&mut s, id, (300, 100), (50, 50), BLUE);
    rect(&mut s, id, (100, 100), (150, 200), "replace");
    let steps = s.undo_depth().0;
    // the left half of the red block, 250 to the right and 20 down: over part of the blue one
    let r = ex(&mut s, "paint.transform", json!({"id": id, "matrix": [1, 0, 0, 1, 250, 20]}));
    assert_eq!(r, json!({"changed": true, "selection": [350, 120, 50, 100]}));
    let px = pixels(&mut s, id);
    assert_eq!(px.pixel(120, 150), [0; 4], "where it was is clear");
    assert_eq!(px.pixel(170, 150), RED, "what was not selected stays");
    assert_eq!(px.pixel(360, 130), RED, "it lies over the blue");
    assert_eq!(px.pixel(320, 130), BLUE);
    assert_eq!(px.pixel(399, 219), RED);
    assert_eq!(s.undo_depth().0, steps + 1);
    ex(&mut s, "edit.undo", json!({}));
    let px = pixels(&mut s, id);
    assert_eq!((px.pixel(120, 150), px.pixel(360, 130)), (RED, [0; 4]));
    assert_eq!(said(&mut s, id), json!([100, 100, 50, 100]));
    // a matrix that moves nothing is no change
    assert_eq!(ex(&mut s, "paint.transform", json!({"id": id, "matrix": [1, 0, 0, 1, 0, 0]}))["changed"], json!(false));
    assert_eq!(s.undo_depth().0, steps);
    // twice as large about its top left corner
    let r = ex(&mut s, "paint.transform", json!({"id": id, "matrix": [2, 0, 0, 2, -100, -100]}));
    assert_eq!(r["selection"], json!([100, 100, 100, 200]));
    let px = pixels(&mut s, id);
    assert_eq!(px.pixel(190, 290), RED);
    assert_eq!(px.pixel(160, 250), RED);
    // moved off the layer it is gone, and so is the selection
    let r = ex(&mut s, "paint.transform", json!({"id": id, "matrix": [1, 0, 0, 1, 5000, 0]}));
    assert_eq!(r, json!({"changed": true, "selection": null}));
    assert_eq!(pixels(&mut s, id).pixel(190, 290), [0; 4]);
}

#[test]
fn with_nothing_selected_the_whole_painting_is_carried() {
    let (mut s, id) = painting();
    put(&mut s, id, (100, 100), (40, 20), RED);
    // a quarter turn clockwise round 120, 110 (the block's middle): 20 wide, 40 high
    let r = ex(&mut s, "paint.transform", json!({"id": id, "matrix": [0, 1, -1, 0, 230, -10]}));
    assert_eq!(r, json!({"changed": true, "selection": null}));
    assert_eq!(pixels(&mut s, id).used(), Some(Rect::new(110, 90, 20, 40)));
    // a clear painting has nothing to carry
    ex(&mut s, "paint.clear", json!({"id": id}));
    assert_eq!(ex(&mut s, "paint.transform", json!({"id": id, "matrix": [1, 0, 0, 1, 5, 5]}))["changed"], json!(false));
}

#[test]
fn a_pasted_picture_lies_over_the_painting_and_lets_go_of_the_selection() {
    let (mut s, id) = painting();
    put(&mut s, id, (100, 100), (100, 100), RED);
    rect(&mut s, id, (0, 0), (50, 50), "replace");
    let picture = Raster::from_rgba(2, 1, [BLUE, [0, 0, 255, 128]].concat()).unwrap().to_png().unwrap();
    let png = base64::engine::general_purpose::STANDARD.encode(&picture);
    let steps = s.undo_depth().0;
    assert_eq!(ex(&mut s, "paint.paste", json!({"id": id, "png": png, "x": 150, "y": 150})), json!({"changed": true}));
    let px = pixels(&mut s, id);
    assert_eq!(px.pixel(150, 150), BLUE);
    assert_eq!(px.pixel(151, 150), [127, 0, 128, 255], "a see-through pixel lets the red show");
    assert_eq!(px.pixel(152, 150), RED);
    assert_eq!(said(&mut s, id), Value::Null);
    assert_eq!(s.undo_depth().0, steps + 1);
    ex(&mut s, "edit.undo", json!({}));
    assert_eq!(pixels(&mut s, id).pixel(150, 150), RED);
    assert_eq!(said(&mut s, id), json!([0, 0, 50, 50]));
    // through a matrix: ten times as large at 300, 10
    ex(&mut s, "paint.paste", json!({"id": id, "png": png, "matrix": [10, 0, 0, 10, 300, 10]}));
    let px = pixels(&mut s, id);
    assert_eq!(px.pixel(304, 14), BLUE);
    assert_eq!(px.used().map(|u| (u.x, u.y)), Some((100, 10)));
    // off the layer: nothing lands
    ex(&mut s, "paint.select", json!({"id": id, "kind": "none"}));
    assert_eq!(ex(&mut s, "paint.paste", json!({"id": id, "png": png, "x": 5000, "y": 0})), json!({"changed": false}));
}

#[test]
fn a_selection_is_saved_copied_and_follows_its_painting() {
    let (mut s, id) = painting();
    put(&mut s, id, (100, 100), (50, 50), RED);
    rect(&mut s, id, (100, 100), (200, 200), "replace");
    // it counts among the pictures the document uses
    let key = s.doc().unwrap().node(NodeId(id)).unwrap().plugin_data.get(figcraft_paint::select::KEY).cloned().unwrap();
    assert!(figcraft_doc::used_images(s.doc().unwrap()).contains(&key));
    let bytes = file_bytes(s.ds().unwrap()).unwrap();
    let (doc, _) = load_bytes(&bytes, "x.figcraft").unwrap();
    let mut t = Session::with_document(doc);
    assert_eq!(said(&mut t, id), json!([100, 100, 100, 100]));
    // only what is selected, as a picture
    let r = ex(&mut s, "paint.get", json!({"id": id, "png": true, "selected": true}));
    let png = base64::engine::general_purpose::STANDARD.decode(r["png"].as_str().unwrap()).unwrap();
    let part = Raster::from_png(&png).unwrap();
    assert_eq!((part.width(), part.height(), part.pixel(10, 10), part.pixel(60, 60)), (100, 100, RED, [0; 4]));
    // the painting grows 100 pixels on every side: the selection stays on the same pixels
    ex(&mut s, "paint.canvas", json!({"id": id, "width": 800, "height": 500, "anchor": "c"}));
    assert_eq!(said(&mut s, id), json!([200, 200, 100, 100]));
    assert_eq!(pixels(&mut s, id).used(), Some(Rect::new(200, 200, 50, 50)));
    // cut down to a size it lies outside of: no selection
    ex(&mut s, "paint.canvas", json!({"id": id, "width": 150, "height": 150}));
    assert_eq!(said(&mut s, id), Value::Null);
    ex(&mut s, "edit.undo", json!({}));
    assert_eq!(said(&mut s, id), json!([200, 200, 100, 100]));
}

#[test]
fn junk_is_refused_with_a_reason_and_changes_nothing() {
    let (mut s, id) = painting();
    put(&mut s, id, (100, 100), (50, 50), RED);
    let shape = ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 0, "width": 10, "height": 10}))["id"].as_u64().unwrap();
    for command in ["paint.select", "paint.clear", "paint.transform", "paint.paste"] {
        let p = json!({"id": shape, "kind": "all", "matrix": [1, 0, 0, 1, 1, 1], "png": "AAAA"});
        assert!(s.execute(command, &p).is_err(), "{command} on a layer that is no painting");
    }
    assert!(refused(&mut s, "paint.select", json!({"id": id})).contains("`kind`"));
    let before = s.undo_depth().0;
    for bad in [
        json!({"id": id, "kind": "circle"}),
        json!({"id": id, "kind": 7}),
        json!({"id": id, "kind": "rect"}),
        json!({"id": id, "kind": "rect", "from": [1, 1], "to": "x"}),
        json!({"id": id, "kind": "rect", "from": [1, 1], "to": [1e308, 5]}),
        json!({"id": id, "kind": "rect", "from": [1, 1], "to": [9, 9], "op": "xor"}),
        json!({"id": id, "kind": "rect", "from": [1, 1], "to": [9, 9], "op": 3}),
        json!({"id": id, "kind": "ellipse", "from": [1]}),
        json!({"id": id, "kind": "lasso"}),
        json!({"id": id, "kind": "lasso", "points": [[1, 1], [2, 2]]}),
        json!({"id": id, "kind": "lasso", "points": [[1, 1], [2, "x"], [3, 3]]}),
        json!({"id": id, "kind": "color"}),
        json!({"id": id, "kind": "color", "x": 600, "y": 0}),
        json!({"id": id, "kind": "color", "x": 5, "y": 5, "tolerance": 2}),
        json!({"id": id, "kind": "feather"}),
        json!({"id": id, "kind": "feather", "radius": 0}),
        json!({"id": id, "kind": "feather", "radius": 1e308}),
    ] {
        assert!(s.execute("paint.select", &bad).is_err(), "{bad}");
    }
    for bad in [
        json!({"id": id}),
        json!({"id": id, "matrix": [1, 0, 0, 1]}),
        json!({"id": id, "matrix": [1, 0, 0, "x", 0, 0]}),
        json!({"id": id, "matrix": [0, 0, 0, 0, 0, 0]}),
        json!({"id": id, "matrix": [1e308, 0, 0, 1, 0, 0]}),
        json!({"id": id, "matrix": "turn"}),
    ] {
        assert!(s.execute("paint.transform", &bad).is_err(), "{bad}");
    }
    for bad in [
        json!({"id": id}),
        json!({"id": id, "png": 5}),
        json!({"id": id, "png": "!!!"}),
        json!({"id": id, "png": "AAAA"}),
        json!({"id": id, "png": "AAAA", "matrix": [1]}),
    ] {
        assert!(s.execute("paint.paste", &bad).is_err(), "{bad}");
    }
    assert_eq!(s.undo_depth().0, before);
    assert_eq!(pixels(&mut s, id).used(), Some(Rect::new(100, 100, 50, 50)));
    // a lasso far outside and a box off the layer select nothing, without complaint
    let far = json!({"id": id, "kind": "lasso", "points": [[-900000, -900000], [-800000, -900000], [-800000, -800000]]});
    assert_eq!(ex(&mut s, "paint.select", far), json!({"changed": false, "selection": null}));
    assert_eq!(ex(&mut s, "paint.select", json!({"id": id, "kind": "rect", "from": [700, 0], "to": [900, 50]}))["changed"], json!(false));
    // a selection kept for another size of painting reads as none
    rect(&mut s, id, (0, 0), (50, 50), "replace");
    let other = Mask::all(7, 7).unwrap().to_png().unwrap();
    let key = figcraft_format::add_image(s.doc_mut().unwrap(), other).unwrap().0;
    s.doc_mut().unwrap().get_mut(NodeId(id)).unwrap().plugin_data.insert(figcraft_paint::select::KEY.into(), key);
    assert_eq!(said(&mut s, id), Value::Null);
    s.doc_mut().unwrap().get_mut(NodeId(id)).unwrap().plugin_data.insert(figcraft_paint::select::KEY.into(), "no such picture".into());
    assert_eq!(said(&mut s, id), Value::Null);
    assert_eq!(ex(&mut s, "paint.clear", json!({"id": id})), json!({"changed": true}));
}
