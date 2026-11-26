//! Painting (G18): the `paint.*` commands: a paint layer, pixels put on it tile by tile, one undo
//! step per change, saving and loading, what the renderer draws, and a stroke through a rasterizer.
//!
//! The brush engine itself needs a GPU and is tested in `figcraft-paint-gpu`; here a stroke is
//! painted by a stand-in that lays a square at each point, so the results are the same everywhere.

use base64::Engine as _;
use figcraft_doc::NodeId;
use figcraft_paint::{PaintLayer, Patch, Raster, Rasterizer, Rect, Stroke, Tool};
use serde_json::{Value, json};

use crate::Session;
use crate::cmd::file::{file_bytes, load_bytes};
use crate::cmd::paint_layer::set_test_rasterizer;

fn ex(s: &mut Session, command: &str, params: Value) -> Value {
    s.execute(command, &params).unwrap()
}

fn refused(s: &mut Session, command: &str, params: Value) -> String {
    s.execute(command, &params).unwrap_err().to_string()
}

/// A session with a 600×300 paint layer at 40, 50; its id.
fn painting() -> (Session, u64) {
    let mut s = Session::new();
    let id = ex(&mut s, "paint.create", json!({"x": 40, "y": 50, "width": 600, "height": 300}))["id"].as_u64().unwrap();
    (s, id)
}

fn layer(s: &Session, id: u64) -> PaintLayer {
    PaintLayer::load(&s.doc().unwrap().node(NodeId(id)).unwrap().plugin_data).unwrap()
}

/// The layer's pixels, read through `paint.get`.
fn pixels(s: &mut Session, id: u64) -> Raster {
    let r = ex(s, "paint.get", json!({"id": id, "png": true}));
    let png = base64::engine::general_purpose::STANDARD.decode(r["png"].as_str().unwrap()).unwrap();
    Raster::from_png(&png).unwrap()
}

/// `w` × `h` pixels of one colour, as `paint.put` takes them.
fn solid(w: u32, h: u32, px: [u8; 4]) -> String {
    base64::engine::general_purpose::STANDARD.encode(px.repeat((w * h) as usize))
}

fn put(s: &mut Session, id: u64, at: (i64, i64), size: (u32, u32), px: [u8; 4]) -> Value {
    ex(s, "paint.put", json!({"id": id, "x": at.0, "y": at.1, "width": size.0, "height": size.1, "pixels": solid(size.0, size.1, px)}))
}

/// Paints a square of the brush's size at every point: enough to follow a stroke through the engine.
struct Squares;

impl Rasterizer for Squares {
    fn stroke(&mut self, layer: &Raster, stroke: &Stroke) -> Result<Option<Patch>, String> {
        if stroke.brush == "Missing" {
            return Err("there is no brush called \"Missing\"".into());
        }
        let mut out = layer.clone();
        let side = stroke.size.round().max(1.0) as u32;
        let px = match stroke.tool {
            Tool::Paint => {
                [(stroke.color[0] * 255.0) as u8, (stroke.color[1] * 255.0) as u8, (stroke.color[2] * 255.0) as u8, (stroke.opacity * 255.0) as u8]
            }
            Tool::Erase => [0; 4],
        };
        let dab = Raster::from_rgba(side, side, px.repeat((side * side) as usize)).ok_or("too wide")?;
        let mut changed = false;
        for s in &stroke.samples {
            changed |= out.put(s.x as i64 - i64::from(side / 2), s.y as i64 - i64::from(side / 2), &dab);
        }
        Ok(changed.then_some(Patch { x: 0, y: 0, raster: out }))
    }

    fn brushes(&self) -> Vec<String> {
        vec!["Squares".into()]
    }
}

#[test]
fn a_new_paint_layer_is_a_clear_layer_of_its_size() {
    let (mut s, id) = painting();
    let doc = s.doc().unwrap();
    let n = doc.node(NodeId(id)).unwrap();
    assert_eq!((n.width, n.height), (600.0, 300.0));
    assert_eq!(n.name, "Painting 600×300");
    assert!(n.fills.is_empty() && n.strokes.is_empty());
    assert!(crate::cmd::paint_layer::is_paint(doc, NodeId(id)));
    assert!(doc.images.is_empty(), "a clear layer stores no picture");
    assert_eq!(s.selection(), vec![NodeId(id)]);
    assert_eq!(ex(&mut s, "paint.get", json!({"id": id})), json!({"width": 600, "height": 300, "tiles": 0}));
    assert!(pixels(&mut s, id).is_clear());
}

#[test]
fn sizes_no_layer_can_have_are_refused() {
    let mut s = Session::new();
    for bad in [json!({"width": 0}), json!({"width": 4097}), json!({"height": "big"}), json!({"width": 1e308})] {
        assert!(refused(&mut s, "paint.create", bad).contains("whole number of pixels"));
    }
    let id = ex(&mut s, "paint.create", json!({}))["id"].as_u64().unwrap();
    assert_eq!((layer(&s, id).width, layer(&s, id).height), (1024, 1024));
}

#[test]
fn put_stores_only_the_tiles_it_touches_and_is_one_undo_step() {
    let (mut s, id) = painting();
    assert_eq!(put(&mut s, id, (250, 250), (20, 20), [200, 30, 30, 255]), json!({"changed": true}));
    // across the corner where four tiles meet (the layer is 300 tall: the lower two are 44 rows)
    assert_eq!(layer(&s, id).keys().count(), 4);
    assert_eq!(s.doc().unwrap().images.len(), 4);
    let px = pixels(&mut s, id);
    assert_eq!(px.used(), Some(Rect::new(250, 250, 20, 20)));
    assert_eq!(px.pixel(260, 260), [200, 30, 30, 255]);
    // the same pixels again are no change and no undo step
    assert_eq!(put(&mut s, id, (250, 250), (20, 20), [200, 30, 30, 255]), json!({"changed": false}));
    ex(&mut s, "edit.undo", json!({}));
    assert!(pixels(&mut s, id).is_clear());
    assert!(s.doc().unwrap().images.is_empty());
    ex(&mut s, "edit.redo", json!({}));
    assert_eq!(pixels(&mut s, id).pixel(260, 260), [200, 30, 30, 255]);
}

#[test]
fn a_second_put_rewrites_one_tile_and_lets_go_of_the_picture_it_replaced() {
    let (mut s, id) = painting();
    put(&mut s, id, (10, 10), (20, 20), [0, 0, 255, 255]);
    put(&mut s, id, (300, 10), (20, 20), [0, 255, 0, 255]);
    let before: Vec<String> = s.doc().unwrap().images.keys().cloned().collect();
    assert_eq!(before.len(), 2);
    put(&mut s, id, (15, 15), (5, 5), [255, 0, 0, 255]);
    let after: Vec<String> = s.doc().unwrap().images.keys().cloned().collect();
    assert_eq!(after.len(), 2, "the tile's old picture left the document");
    assert_eq!(after.iter().filter(|k| before.contains(k)).count(), 1, "the other tile is the same picture");
    // clearing the tile's pixels removes its picture too
    ex(&mut s, "paint.put", json!({"id": id, "x": 0, "y": 0, "width": 256, "height": 256, "pixels": solid(256, 256, [0; 4])}));
    assert_eq!(s.doc().unwrap().images.len(), 1);
    assert_eq!(pixels(&mut s, id).used(), Some(Rect::new(300, 10, 20, 20)));
}

#[test]
fn a_duplicate_shares_its_tiles_and_keeps_them_when_the_original_changes() {
    let (mut s, id) = painting();
    put(&mut s, id, (10, 10), (20, 20), [0, 0, 255, 255]);
    let copy = ex(&mut s, "edit.duplicate", json!({}));
    let copy = copy["ids"].as_array().and_then(|a| a.first()).and_then(Value::as_u64).unwrap_or_else(|| s.selection()[0].0);
    assert_ne!(copy, id);
    assert_eq!(s.doc().unwrap().images.len(), 1, "one picture, two layers");
    put(&mut s, id, (10, 10), (20, 20), [255, 0, 0, 255]);
    assert_eq!(s.doc().unwrap().images.len(), 2, "the copy still shows the first picture");
    assert_eq!(pixels(&mut s, copy).pixel(15, 15), [0, 0, 255, 255]);
    assert_eq!(pixels(&mut s, id).pixel(15, 15), [255, 0, 0, 255]);
}

#[test]
fn a_painting_survives_saving_and_opening() {
    let (mut s, id) = painting();
    put(&mut s, id, (250, 250), (20, 20), [200, 30, 30, 128]);
    let bytes = file_bytes(s.ds().unwrap()).unwrap();
    let (doc, _) = load_bytes(&bytes, "x.figcraft").unwrap();
    let mut t = Session::with_document(doc);
    let px = pixels(&mut t, id);
    assert_eq!(px.used(), Some(Rect::new(250, 250, 20, 20)));
    assert_eq!(px.pixel(255, 255), [200, 30, 30, 128]);
}

#[test]
fn the_renderer_draws_the_painting_in_the_layers_box() {
    let (mut s, id) = painting();
    put(&mut s, id, (0, 0), (300, 300), [10, 200, 30, 255]);
    let doc = s.doc().unwrap();
    // the layer sits at 40, 50: its left half is painted, its right half is clear
    let shot = figcraft_render::render_area(doc, &[NodeId(id)], figcraft_geom::Rect::new(40.0, 50.0, 640.0, 350.0), 1.0).unwrap();
    let at = |x: u32, y: u32| shot.pixel(x, y).map(|p| [p.red(), p.green(), p.blue(), p.alpha()]).unwrap();
    assert_eq!(at(150, 150), [10, 200, 30, 255]);
    assert_eq!(at(298, 10), [10, 200, 30, 255]);
    assert_eq!(at(450, 150)[3], 0);
    // stretched with its box when the layer is made twice as wide
    ex(&mut s, "node.set", json!({"id": id, "props": {"width": 1200.0}}));
    let doc = s.doc().unwrap();
    let wide = figcraft_render::render_area(doc, &[NodeId(id)], figcraft_geom::Rect::new(40.0, 50.0, 1240.0, 350.0), 1.0).unwrap();
    assert_eq!(wide.pixel(500, 150).map(|p| p.alpha()), Some(255));
    assert_eq!(wide.pixel(700, 150).map(|p| p.alpha()), Some(0));
}

#[test]
fn a_stroke_goes_through_the_rasterizer_and_is_one_undo_step() {
    let (mut s, id) = painting();
    set_test_rasterizer(Some(Box::new(Squares)));
    let r = ex(&mut s, "paint.stroke", json!({"id": id, "points": [[100, 100], [300, 100, 0.5]], "color": "#ff0000", "size": 10}));
    assert_eq!(r["changed"], json!(true));
    let px = pixels(&mut s, id);
    assert_eq!(px.pixel(100, 100), [255, 0, 0, 255]);
    assert_eq!(px.pixel(300, 100), [255, 0, 0, 255]);
    assert_eq!(px.pixel(200, 100), [0; 4]);
    ex(&mut s, "paint.stroke", json!({"id": id, "points": [[100, 100]], "erase": true, "size": 4}));
    assert_eq!(pixels(&mut s, id).pixel(100, 100), [0; 4]);
    ex(&mut s, "edit.undo", json!({}));
    assert_eq!(pixels(&mut s, id).pixel(100, 100), [255, 0, 0, 255]);
    ex(&mut s, "edit.undo", json!({}));
    assert!(pixels(&mut s, id).is_clear());
    // a stroke that changes nothing says so
    assert_eq!(ex(&mut s, "paint.stroke", json!({"id": id, "points": [[100, 100]], "erase": true})), json!({"changed": false}));
    // the rasterizer's own refusal reaches whoever asked
    assert!(refused(&mut s, "paint.stroke", json!({"id": id, "points": [[1, 1]], "brush": "Missing"})).contains("no brush called"));
    set_test_rasterizer(None);
}

/// Paints nothing and keeps the stroke it was asked for.
struct Keeps(std::sync::Arc<std::sync::Mutex<Option<Stroke>>>);

impl Rasterizer for Keeps {
    fn stroke(&mut self, _: &Raster, stroke: &Stroke) -> Result<Option<Patch>, String> {
        *self.0.lock().unwrap() = Some(stroke.clone());
        Ok(None)
    }

    fn brushes(&self) -> Vec<String> {
        Vec::new()
    }
}

#[test]
fn a_stroke_reaches_the_rasterizer_as_it_was_asked_for() {
    let (mut s, id) = painting();
    let seen = std::sync::Arc::new(std::sync::Mutex::new(None));
    set_test_rasterizer(Some(Box::new(Keeps(seen.clone()))));
    let asked = |s: &mut Session, params: Value| {
        ex(s, "paint.stroke", params);
        seen.lock().unwrap().take().unwrap()
    };
    // no times, no pressure: a mouse's stroke at full pressure, timed as a steady hand's (far
    // points take longer, so a brush that thins with speed isn't thinned by sparse points)
    let plain = asked(&mut s, json!({"id": id, "points": [[0, 0], [40, 0], [40, 400]]}));
    assert!(!plain.pen);
    assert_eq!((plain.brush.as_str(), plain.tool, plain.color, plain.size, plain.opacity, plain.seed), ("", Tool::Paint, [0.0; 3], 12.0, 1.0, 1));
    assert_eq!(plain.samples.iter().map(|p| p.pressure).collect::<Vec<_>>(), [1.0, 1.0, 1.0]);
    assert_eq!(plain.samples.iter().map(|p| p.time_ms).collect::<Vec<_>>(), [0.0, 100.0, 1100.0]);
    // pressures make it a pen's; given times are kept where they go forwards
    let pen = asked(
        &mut s,
        json!({"id": id, "points": [[0, 0, 0.25, 5], [4, 0, 2, 9], [8, 0, null, 3]], "brush": "Soft", "color": "#ff8000", "size": 30, "opacity": 0.5, "erase": true, "seed": 9}),
    );
    assert!(pen.pen);
    assert_eq!((pen.brush.as_str(), pen.tool, pen.size, pen.opacity, pen.seed), ("Soft", Tool::Erase, 30.0, 0.5, 9));
    assert_eq!(pen.samples.iter().map(|p| p.pressure).collect::<Vec<_>>(), [0.25, 1.0, 1.0]);
    assert_eq!(pen.samples.iter().map(|p| p.time_ms).collect::<Vec<_>>(), [5.0, 9.0, 19.0]);
    assert!((pen.color[0] - 1.0).abs() < 0.01 && (pen.color[1] - 0.5).abs() < 0.01 && pen.color[2] < 0.01);
    // `pen` says so whatever the points carry
    assert!(asked(&mut s, json!({"id": id, "points": [[0, 0]], "pen": true})).pen);
    set_test_rasterizer(None);
}

#[test]
fn without_a_rasterizer_a_stroke_says_what_is_missing() {
    let (mut s, id) = painting();
    set_test_rasterizer(None);
    let why = refused(&mut s, "paint.stroke", json!({"id": id, "points": [[1, 1]]}));
    assert!(why.contains("GPU") && why.contains("paint.put"), "{why}");
}

#[test]
fn junk_is_refused_with_a_reason_and_changes_nothing() {
    let (mut s, id) = painting();
    set_test_rasterizer(Some(Box::new(Squares)));
    let rect = ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 0, "width": 10, "height": 10}))["id"].as_u64().unwrap();
    assert!(
        refused(&mut s, "paint.put", json!({"id": rect, "x": 0, "y": 0, "width": 1, "height": 1, "pixels": solid(1, 1, [1; 4])}))
            .contains("isn't a paint layer")
    );
    assert!(refused(&mut s, "paint.stroke", json!({"id": 999_999, "points": [[1, 1]]})).contains("no layer"));
    for bad in [
        json!({"id": id}),
        json!({"id": id, "x": 0, "y": 0, "width": 2, "height": 2, "pixels": solid(1, 1, [1; 4])}),
        json!({"id": id, "x": 0, "y": 0, "width": 2, "height": 2, "pixels": "!!!"}),
        json!({"id": id, "x": 0, "y": 0, "width": 1e308, "height": 2, "pixels": ""}),
        json!({"id": id, "x": "a", "y": 0, "width": 2, "height": 2, "pixels": solid(2, 2, [1; 4])}),
        json!({"id": id, "x": 0, "y": 0, "width": 2, "height": 2, "pixels": "A".repeat(5_000_000)}),
    ] {
        assert!(s.execute("paint.put", &bad).is_err(), "{bad}");
    }
    for bad in [
        json!({"id": id}),
        json!({"id": id, "points": []}),
        json!({"id": id, "points": [[1]]}),
        json!({"id": id, "points": [[1, "x"]]}),
        json!({"id": id, "points": [[1, 1, "hard"]]}),
        json!({"id": id, "points": [[1, 1]], "size": 0}),
        json!({"id": id, "points": [[1, 1]], "size": 1e308}),
        json!({"id": id, "points": [[1, 1]], "opacity": 2}),
        json!({"id": id, "points": [[1, 1]], "color": 7}),
        json!({"id": id, "points": [[1, 1]], "brush": 7}),
        json!({"id": id, "points": [[1, 1]], "seed": -1}),
    ] {
        assert!(s.execute("paint.stroke", &bad).is_err(), "{bad}");
    }
    assert!(pixels(&mut s, id).is_clear());
    // far-off points are brought in, not refused
    assert_eq!(ex(&mut s, "paint.stroke", json!({"id": id, "points": [[1e300, -1e300]]})), json!({"changed": false}));
    set_test_rasterizer(None);
}

#[test]
fn a_layer_whose_tiles_went_missing_reads_as_clear_and_can_be_painted_again() {
    let (mut s, id) = painting();
    put(&mut s, id, (10, 10), (20, 20), [0, 0, 255, 255]);
    s.doc_mut().unwrap().images.clear();
    assert!(pixels(&mut s, id).is_clear());
    put(&mut s, id, (12, 12), (2, 2), [255, 0, 0, 255]);
    assert_eq!(pixels(&mut s, id).used(), Some(Rect::new(12, 12, 2, 2)));
}
