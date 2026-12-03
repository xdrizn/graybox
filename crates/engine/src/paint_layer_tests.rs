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

// (G18.7: the selection)
#[path = "paint_select_tests.rs"]
mod select;

// (G18.8: the vector pencil)
#[path = "paint_pencil_tests.rs"]
mod pencil;

// (G18.10: the pencil drawing inside a layer)
#[path = "paint_inside_tests.rs"]
mod inside;

// (G18.11: a painting's resolution)
#[path = "paint_resolution_tests.rs"]
mod resolution;

// (G20.1: a painting grows and shrinks with what it is drawn inside)
#[path = "paint_stretch_tests.rs"]
mod stretch;

// (G20.2: exports keep a painting's pixels)
#[path = "paint_export_tests.rs"]
mod export;

// (G20.3: the paintings stacked in one place, as layers)
#[path = "paint_stack_tests.rs"]
mod stack;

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
            // (told apart from paint by its colour: the stand-in drags nothing)
            Tool::Smudge => [1, 2, 3, 255],
        };
        let dab = Raster::from_rgba(side, side, px.repeat((side * side) as usize)).ok_or("too wide")?;
        let mut changed = false;
        for s in &stroke.samples {
            let (x, y) = (s.x as i64 - i64::from(side / 2), s.y as i64 - i64::from(side / 2));
            if !stroke.lock {
                changed |= out.put(x, y, &dab);
                continue;
            }
            // a locked layer: only what is painted takes the colour, and keeps its coverage
            for (dx, dy) in (0..side).flat_map(|dx| (0..side).map(move |dy| (dx, dy))) {
                let (Ok(px_x), Ok(px_y)) = (u32::try_from(x + i64::from(dx)), u32::try_from(y + i64::from(dy))) else { continue };
                let was = layer.pixel(px_x, px_y);
                if px_x < layer.width() && px_y < layer.height() && was[3] > 0 {
                    let one = Raster::from_rgba(1, 1, vec![px[0], px[1], px[2], was[3]]).ok_or("a pixel")?;
                    changed |= out.put(i64::from(px_x), i64::from(px_y), &one);
                }
            }
        }
        Ok(changed.then_some(Patch { x: 0, y: 0, raster: out }))
    }

    /// Fills the whole row of the point: enough to follow a fill through the engine.
    fn fill(&mut self, layer: &Raster, at: (u32, u32), color: [f32; 3], tolerance: f32, lock: bool) -> Result<Option<Patch>, String> {
        // (a locked layer is told apart by the green it gets)
        let green = if lock { 77 } else { (color[1] * 255.0) as u8 };
        let px = [(color[0] * 255.0) as u8, green, (color[2] * 255.0) as u8, (tolerance * 255.0).round() as u8];
        let raster = Raster::from_rgba(layer.width(), 1, px.repeat(layer.width() as usize)).ok_or("too wide")?;
        Ok((layer.crop(Rect::new(0, at.1, layer.width(), 1)).as_ref() != Some(&raster)).then_some(Patch { x: 0, y: at.1, raster }))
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
    assert_eq!(n.name, "Painting 1", "named without its size (G20.5)");
    assert!(n.fills.is_empty() && n.strokes.is_empty());
    assert!(crate::cmd::paint_layer::is_paint(doc, NodeId(id)));
    assert!(doc.images.is_empty(), "a clear layer stores no picture");
    assert_eq!(s.selection(), vec![NodeId(id)]);
    assert_eq!(ex(&mut s, "paint.get", json!({"id": id})), json!({"width": 600, "height": 300, "scale": 1.0, "tiles": 0}));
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
fn one_put_of_several_patches_is_one_undo_step() {
    // G20.9: a long stroke is stored as the tiles it touched, not the whole box it spans.
    let (mut s, id) = painting();
    let patch = |x: i64, y: i64, px: [u8; 4]| json!({"x": x, "y": y, "width": 20, "height": 10, "pixels": solid(20, 10, px)});
    let r = ex(&mut s, "paint.put", json!({"id": id, "patches": [patch(10, 10, [200, 30, 30, 255]), patch(400, 250, [30, 30, 200, 255])]}));
    assert_eq!(r, json!({"changed": true}));
    let px = pixels(&mut s, id);
    assert_eq!(px.pixel(15, 15), [200, 30, 30, 255]);
    assert_eq!(px.pixel(405, 255), [30, 30, 200, 255]);
    assert_eq!(px.pixel(200, 100), [0, 0, 0, 0], "nothing between them");
    ex(&mut s, "edit.undo", json!({}));
    assert!(pixels(&mut s, id).is_clear(), "one undo step takes both back");
    // patches and a single box don't mix; a bad patch refuses the whole put
    assert!(refused(&mut s, "paint.put", json!({"id": id, "patches": [patch(0, 0, [1, 2, 3, 255])], "x": 0})).contains("patches"));
    let bad = json!({"x": 0, "y": 0, "width": 20, "height": 10, "pixels": "!!"});
    refused(&mut s, "paint.put", json!({"id": id, "patches": [patch(0, 0, [1, 2, 3, 255]), bad]}));
    assert!(pixels(&mut s, id).is_clear(), "nothing of it kept");
    refused(&mut s, "paint.put", json!({"id": id, "patches": []}));
    refused(&mut s, "paint.put", json!({"id": id, "patches": "no"}));
}

#[test]
fn a_put_keeps_no_copy_of_its_pixels_in_the_command_log() {
    // G20.9: every stroke ends in a put of its pixels; the log of commands kept them all (as
    // text, a third bigger), so a long painting session kept growing.
    let (mut s, id) = painting();
    let text = solid(64, 32, [10, 200, 30, 255]);
    put(&mut s, id, (0, 0), (64, 32), [10, 200, 30, 255]);
    let held = |s: &Session| {
        s.journal.iter().any(|(_, p)| p.to_string().contains(&text)) || s.last_command.as_ref().is_some_and(|(_, p)| p.to_string().contains(&text))
    };
    assert!(!held(&s), "the log keeps no copy of the pixels");
    // in a batch too
    let one = json!({"command": "paint.put", "params": {"id": id, "x": 8, "y": 8, "width": 64, "height": 32, "pixels": text}});
    ex(&mut s, "command.batch", json!({"commands": [one]}));
    assert!(!held(&s));
    // and the put is still an undo step of its own
    ex(&mut s, "edit.undo", json!({}));
    ex(&mut s, "edit.undo", json!({}));
    assert!(layer(&s, id).is_clear());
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
    // made twice as wide, the layer has more room: the painting is not stretched
    ex(&mut s, "node.set", json!({"id": id, "props": {"width": 1200.0}}));
    assert_eq!((layer(&s, id).width, layer(&s, id).height), (1200, 300));
    let doc = s.doc().unwrap();
    let wide = figcraft_render::render_area(doc, &[NodeId(id)], figcraft_geom::Rect::new(40.0, 50.0, 1240.0, 350.0), 1.0).unwrap();
    assert_eq!(wide.pixel(298, 150).map(|p| p.alpha()), Some(255));
    assert_eq!(wide.pixel(302, 150).map(|p| p.alpha()), Some(0));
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
    // the tool by its name (`erase` is the older way to say one of them)
    for (name, tool) in [("paint", Tool::Paint), ("erase", Tool::Erase), ("smudge", Tool::Smudge)] {
        assert_eq!(asked(&mut s, json!({"id": id, "points": [[0, 0]], "tool": name})).tool, tool);
    }
    assert_eq!(asked(&mut s, json!({"id": id, "points": [[0, 0]], "tool": "smudge", "erase": true})).tool, Tool::Smudge);
    for junk in [json!("blur"), json!(2), json!(["smudge"])] {
        assert!(refused(&mut s, "paint.stroke", json!({"id": id, "points": [[0, 0]], "tool": junk})).contains("paint, erase or smudge"));
    }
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

/// The box round what is painted on layer `id`, in the layer's pixels.
fn used(s: &mut Session, id: u64) -> Option<Rect> {
    pixels(s, id).used()
}

/// Where layer `id`'s top left is on the page, and its size.
fn page_box(s: &Session, id: u64) -> (f64, f64, f64, f64) {
    let doc = s.doc().unwrap();
    let n = doc.node(NodeId(id)).unwrap();
    let at = doc.world_transform(NodeId(id)) * figcraft_geom::Point::new(0.0, 0.0);
    (at.x, at.y, n.width, n.height)
}

#[test]
fn a_layer_resized_by_its_box_gains_or_loses_pixels_and_the_painting_stays_on_the_page() {
    let (mut s, id) = painting();
    // a square at 100..150 of the layer: on the page at 140..190, 150..200
    put(&mut s, id, (100, 100), (50, 50), [200, 30, 30, 255]);
    // its left side dragged 60 to the left, its top 20 up (the box moves and grows at once)
    ex(&mut s, "node.set", json!({"id": id, "props": {"x": -20.0, "y": 30.0, "width": 660.0, "height": 320.0}}));
    assert_eq!((layer(&s, id).width, layer(&s, id).height), (660, 320));
    assert_eq!(used(&mut s, id), Some(Rect::new(160, 120, 50, 50)), "the same place on the page");
    // its right side dragged in to 200 wide: the square (at 160..210) is cut at 200
    ex(&mut s, "node.set", json!({"id": id, "props": {"width": 200.0}}));
    assert_eq!(used(&mut s, id), Some(Rect::new(160, 120, 40, 50)));
    // made wide again: what was cut is gone, and nothing was stretched
    ex(&mut s, "node.set", json!({"id": id, "props": {"width": 660.0}}));
    assert_eq!(used(&mut s, id), Some(Rect::new(160, 120, 40, 50)));
    // undo by undo it all comes back
    s.undo().unwrap();
    s.undo().unwrap();
    assert_eq!(used(&mut s, id), Some(Rect::new(160, 120, 50, 50)));
    s.undo().unwrap();
    assert_eq!((layer(&s, id).width, layer(&s, id).height), (600, 300));
    assert_eq!(used(&mut s, id), Some(Rect::new(100, 100, 50, 50)));
}

#[test]
fn a_layer_that_only_moves_keeps_every_pixel() {
    let (mut s, id) = painting();
    put(&mut s, id, (0, 0), (600, 300), [1, 2, 3, 255]);
    let before = layer(&s, id);
    ex(&mut s, "node.set", json!({"id": id, "props": {"x": 333.0, "y": -77.5}}));
    assert_eq!(layer(&s, id), before);
    assert_eq!(used(&mut s, id), Some(Rect::new(0, 0, 600, 300)));
}

#[test]
fn canvas_makes_the_layer_bigger_or_smaller_about_an_anchor() {
    let (mut s, id) = painting();
    put(&mut s, id, (100, 100), (50, 50), [200, 30, 30, 255]);
    // 100 more pixels each way, the painting kept in the middle
    assert_eq!(ex(&mut s, "paint.canvas", json!({"id": id, "width": 800, "height": 500, "anchor": "c"})), json!({"width": 800, "height": 500}));
    assert_eq!(used(&mut s, id), Some(Rect::new(200, 200, 50, 50)));
    assert_eq!(page_box(&s, id), (-60.0, -50.0, 800.0, 500.0), "the box grew round the painting, which stayed on the page");
    // cut back from the right and the bottom
    ex(&mut s, "paint.canvas", json!({"id": id, "width": 230, "height": 230}));
    assert_eq!(used(&mut s, id), Some(Rect::new(200, 200, 30, 30)));
    assert_eq!(page_box(&s, id), (-60.0, -50.0, 230.0, 230.0));
    // an offset moves the painting inside
    ex(&mut s, "paint.canvas", json!({"id": id, "offset": [-200, -200]}));
    assert_eq!(used(&mut s, id), Some(Rect::new(0, 0, 30, 30)));
    assert_eq!(s.undo_depth().0, 5, "create, put and three resizes: one step each");
    for junk in
        [json!({"id": id, "width": 0}), json!({"id": id, "width": 5000}), json!({"id": id, "anchor": "middle"}), json!({"id": id, "offset": [1]})]
    {
        assert!(s.execute("paint.canvas", &junk).is_err(), "{junk}");
    }
}

#[test]
fn scale_makes_the_painting_bigger_on_the_page_and_keeps_every_pixel() {
    let (mut s, id) = painting();
    put(&mut s, id, (100, 100), (50, 50), [200, 30, 30, 255]);
    let tiles = layer(&s, id).tiles().clone();
    assert_eq!(ex(&mut s, "paint.scale", json!({"id": id, "scale": 0.5})), json!({"scale": 0.5, "width": 300.0, "height": 150.0}));
    assert_eq!(page_box(&s, id), (40.0, 50.0, 300.0, 150.0));
    assert_eq!((layer(&s, id).width, layer(&s, id).height), (600, 300), "the pixels are all there");
    assert_eq!(layer(&s, id).tiles(), &tiles);
    // the renderer draws it half as large: the square is at 50..75 of the layer's box
    let doc = s.doc().unwrap();
    let shot = figcraft_render::render_area(doc, &[NodeId(id)], figcraft_geom::Rect::new(40.0, 50.0, 340.0, 200.0), 1.0).unwrap();
    assert_eq!(shot.pixel(60, 60).map(|p| p.alpha()), Some(255));
    assert_eq!(shot.pixel(80, 60).map(|p| p.alpha()), Some(0));
    assert_eq!(shot.pixel(110, 110).map(|p| p.alpha()), Some(0));
    // by the size it should have on the page
    assert_eq!(ex(&mut s, "paint.scale", json!({"id": id, "width": 1200}))["scale"], json!(2.0));
    // at that scale, a box made wider by 100 gains 50 pixels
    ex(&mut s, "node.set", json!({"id": id, "props": {"width": 1300.0}}));
    assert_eq!(layer(&s, id).width, 650);
    for junk in [json!({"id": id}), json!({"id": id, "scale": 0}), json!({"id": id, "scale": 1e9}), json!({"id": id, "width": -4})] {
        assert!(s.execute("paint.scale", &junk).is_err(), "{junk}");
    }
}

#[test]
fn a_painting_copied_to_another_file_takes_its_pixels_along() {
    let (mut s, id) = painting();
    put(&mut s, id, (100, 100), (50, 50), [200, 30, 30, 255]);
    let want = pixels(&mut s, id);
    ex(&mut s, "select.set", json!({"ids": [id]}));
    ex(&mut s, "edit.copy", json!({}));
    ex(&mut s, "file.new", json!({}));
    assert!(s.doc().unwrap().images.is_empty());
    ex(&mut s, "edit.paste", json!({}));
    let pasted = s.selection()[0].0;
    assert_eq!(pixels(&mut s, pasted), want);
}

#[test]
fn the_documents_used_images_count_a_paintings_tiles() {
    let (mut s, id) = painting();
    put(&mut s, id, (250, 250), (20, 20), [200, 30, 30, 255]);
    let doc = s.doc().unwrap();
    let used = figcraft_doc::used_images(doc);
    assert_eq!(used.len(), 4);
    assert!(layer(&s, id).keys().all(|k| used.contains(k)));
}

#[test]
fn mode_asks_the_app_and_refuses_what_is_no_painting() {
    let (mut s, id) = painting();
    assert_eq!(ex(&mut s, "paint.mode", json!({"id": id})), json!({"on": true}));
    assert_eq!(ex(&mut s, "paint.mode", json!({"on": false})), json!({"on": false}));
    let other = ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 0, "width": 10, "height": 10}))["id"].as_u64().unwrap();
    assert!(refused(&mut s, "paint.mode", json!({"id": other})).contains("isn't a paint layer"));
    // with no painting selected it asks for a new one
    ex(&mut s, "select.set", json!({"ids": [other]}));
    assert_eq!(ex(&mut s, "paint.mode", json!({})), json!({"on": true}));
}

#[test]
fn a_fill_goes_through_the_rasterizer_and_is_one_undo_step() {
    let (mut s, id) = painting();
    // no renderer here: said so, nothing changed
    set_test_rasterizer(None);
    assert!(refused(&mut s, "paint.fill", json!({"id": id, "x": 5, "y": 7})).contains("brush renderer"));
    set_test_rasterizer(Some(Box::new(Squares)));
    put(&mut s, id, (0, 0), (2, 2), [9, 9, 9, 255]);
    let done = ex(&mut s, "paint.fill", json!({"id": id, "x": 5, "y": 7, "color": "#c81e1e", "tolerance": 0.2}));
    assert_eq!(done, json!({"changed": true, "x": 0, "y": 7, "width": 600, "height": 1}));
    // (the stand-in fills the point's row, the tolerance as its alpha)
    assert_eq!(pixels(&mut s, id).used(), Some(Rect::new(0, 0, 600, 8)));
    assert_eq!(pixels(&mut s, id).pixel(599, 7), [200, 30, 30, 51]);
    // the same fill again changes nothing and is no undo step: one undo takes the fill away,
    // and what was painted before it stays
    assert_eq!(ex(&mut s, "paint.fill", json!({"id": id, "x": 5, "y": 7, "color": "#c81e1e", "tolerance": 0.2})), json!({"changed": false}));
    ex(&mut s, "edit.undo", json!({}));
    assert_eq!(pixels(&mut s, id).used(), Some(Rect::new(0, 0, 2, 2)));
    // black and a tolerance of a tenth when none are given
    ex(&mut s, "paint.fill", json!({"id": id, "x": 0, "y": 40}));
    assert_eq!(pixels(&mut s, id).pixel(300, 40), [0, 0, 0, 26]);
    set_test_rasterizer(None);
}

#[test]
fn a_fill_off_the_layer_or_with_junk_is_refused() {
    let (mut s, id) = painting();
    set_test_rasterizer(Some(Box::new(Squares)));
    for junk in [
        json!({"id": id}),
        json!({"id": id, "x": 5}),
        json!({"id": id, "x": 600, "y": 0}),
        json!({"id": id, "x": 0, "y": 300}),
        json!({"id": id, "x": -1, "y": 0}),
        json!({"id": id, "x": 1e308, "y": 0}),
        json!({"id": id, "x": "left", "y": 0}),
        json!({"id": id, "x": 0, "y": 0, "color": 12}),
        json!({"id": id, "x": 0, "y": 0, "tolerance": 2}),
        json!({"id": id, "x": 0, "y": 0, "tolerance": "some"}),
        json!({"id": 999_999, "x": 0, "y": 0}),
    ] {
        assert!(!refused(&mut s, "paint.fill", junk.clone()).is_empty(), "{junk}");
    }
    assert!(pixels(&mut s, id).is_clear());
    set_test_rasterizer(None);
}

#[test]
fn brush_hands_the_app_the_settings_it_was_given_and_refuses_junk() {
    let mut s = Session::new();
    s.ui_requests.clear();
    let set = ex(&mut s, "paint.brush", json!({"brush": "Soft Pencil", "size": 60, "opacity": 0.5, "color": "#c81e1e", "eraser": true}));
    assert_eq!(set, json!({"tool": "eraser", "brush": "Soft Pencil", "size": 60.0, "opacity": 0.5, "color": [200, 30, 30]}));
    let asked = s.ui_requests.iter().find(|r| r.kind == "paint.brush").expect("the app is asked");
    assert_eq!(asked.data, set);
    // only what is given is set
    assert_eq!(ex(&mut s, "paint.brush", json!({"size": 8})), json!({"size": 8.0}));
    for junk in [json!({"size": 0}), json!({"size": 1e9}), json!({"opacity": 2}), json!({"color": 12}), json!({"brush": 7}), json!({"size": "big"})] {
        assert!(!refused(&mut s, "paint.brush", junk.clone()).is_empty(), "{junk}");
    }
    // the tool by its name; `eraser` is the older way to say two of them
    for tool in ["brush", "eraser", "smudge", "fill", "eyedropper", "marquee", "ellipse", "lasso", "wand", "move"] {
        assert_eq!(ex(&mut s, "paint.brush", json!({"tool": tool})), json!({"tool": tool}));
    }
    assert_eq!(ex(&mut s, "paint.brush", json!({"eraser": false})), json!({"tool": "brush"}));
    assert_eq!(ex(&mut s, "paint.brush", json!({"tool": "fill", "tolerance": 0.25})), json!({"tool": "fill", "tolerance": 0.25}));
    for junk in [json!({"tool": "airbrush"}), json!({"tool": 3}), json!({"eraser": "yes"}), json!({"tolerance": 1.5}), json!({"tolerance": "wide"})] {
        assert!(!refused(&mut s, "paint.brush", junk.clone()).is_empty(), "{junk}");
    }
    // with a brush renderer the name must be one of its brushes
    set_test_rasterizer(Some(Box::new(Squares)));
    assert!(refused(&mut s, "paint.brush", json!({"brush": "No Such Brush"})).contains("no brush called"));
    assert_eq!(ex(&mut s, "paint.brush", json!({"brush": ""})), json!({"brush": ""}));
    set_test_rasterizer(None);
}

#[test]
fn svg_and_pdf_exports_carry_the_painting_as_a_picture() {
    let (mut s, id) = painting();
    put(&mut s, id, (100, 100), (50, 50), [200, 30, 30, 255]);
    let doc = s.doc().unwrap();
    let svg = crate::cmd::file::export_bytes(doc, &[NodeId(id)], figcraft_doc::ExportFormat::Svg, 1.0).unwrap();
    let svg = String::from_utf8(svg).unwrap();
    assert!(svg.contains("<image") && svg.contains("data:image/png;base64,"), "{}", &svg[..svg.len().min(300)]);
    let pdf = crate::cmd::file::export_bytes(doc, &[NodeId(id)], figcraft_doc::ExportFormat::Pdf, 1.0).unwrap();
    let clear = {
        let mut blank = Session::new();
        let other = ex(&mut blank, "paint.create", json!({"x": 40, "y": 50, "width": 600, "height": 300}))["id"].as_u64().unwrap();
        crate::cmd::file::export_bytes(blank.doc().unwrap(), &[NodeId(other)], figcraft_doc::ExportFormat::Pdf, 1.0).unwrap()
    };
    assert!(pdf.len() > clear.len() + 100, "the PDF holds the picture ({} bytes against {} for a clear layer)", pdf.len(), clear.len());
    // the document itself is as it was: no fill was added to the layer
    assert!(s.doc().unwrap().node(NodeId(id)).unwrap().fills.is_empty());
    assert_eq!(s.doc().unwrap().images.len(), 1);
}

/// A live session carries a painting: the other side gets the stroke's tiles with the layer's
/// description, and loses them again when the stroke is undone (they are let go only once nothing
/// shows them, so the session never refuses the change).
#[test]
fn a_stroke_and_its_undo_travel_through_a_live_session() {
    use figcraft_collab::{Mode, Replica, diff};
    let (mut s, id) = painting();
    let blank = s.doc().unwrap().clone();
    let mut there = Replica::new(blank.clone());
    put(&mut s, id, (100, 100), (300, 200), [200, 30, 30, 255]);
    let painted = s.doc().unwrap().clone();
    let sent = diff(&Replica::new(blank.clone()), &painted).unwrap();
    there.apply(&sent.changes, Mode::Strict).unwrap();
    assert_eq!(there.document().images.len(), painted.images.len());
    assert!(painted.images.len() >= 2, "the stroke crossed tiles");
    let theirs = PaintLayer::load(&there.document().node(NodeId(id)).unwrap().plugin_data).unwrap();
    let image = |key: &str| there.document().images.get(key).map(|i| i.bytes.as_slice());
    assert_eq!(theirs.read(figcraft_paint::Rect::new(250, 200, 1, 1), image).unwrap().pixel(0, 0), [200, 30, 30, 255]);
    ex(&mut s, "edit.undo", json!({}));
    let back = diff(&Replica::new(painted), s.doc().unwrap()).unwrap();
    there.apply(&back.changes, Mode::Strict).unwrap();
    assert!(there.document().images.is_empty(), "the tiles left with the stroke");
    assert_eq!(there.document(), &blank);
}

/// A painting is not a rounded rectangle: the canvas offers it no corner radius handles (G18.2).
#[test]
fn a_paint_layer_has_no_corner_radius_handles() {
    let (mut s, id) = painting();
    let rect = ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 400, "width": 200, "height": 100}))["id"].as_u64().unwrap();
    let doc = s.doc().unwrap();
    assert_eq!(crate::shape_handles::handles(doc, &[NodeId(rect)], 1.0).len(), 4, "a rectangle has one a corner");
    assert!(crate::shape_handles::handles(doc, &[NodeId(id)], 1.0).is_empty());
}

/// A renderer with a library of two sets, one of them imported.
struct Shelved;

impl Rasterizer for Shelved {
    fn stroke(&mut self, _: &Raster, _: &Stroke) -> Result<Option<Patch>, String> {
        Ok(None)
    }

    fn brushes(&self) -> Vec<String> {
        vec!["Round Pen".into(), "Soft Pencil".into(), "My Inks/Fine".into()]
    }

    fn brush_sets(&self) -> Vec<(String, Vec<String>)> {
        vec![("Sketching".into(), vec!["Round Pen".into(), "Soft Pencil".into()]), ("My Inks".into(), vec!["My Inks/Fine".into()])]
    }
}

#[test]
fn brushes_lists_the_library_set_by_set() {
    let mut s = Session::new();
    // no renderer here (a browser, the command line): it says so
    set_test_rasterizer(None);
    assert!(refused(&mut s, "paint.brushes", json!({})).contains("brush renderer"));
    set_test_rasterizer(Some(Box::new(Shelved)));
    let listed = ex(&mut s, "paint.brushes", json!({}));
    assert_eq!(
        listed,
        json!({"count": 3, "sets": [
            {"name": "Sketching", "brushes": ["Round Pen", "Soft Pencil"]},
            {"name": "My Inks", "brushes": ["My Inks/Fine"]},
        ]})
    );
    // a brush of an imported set is one `paint.brush` takes, by the name the list gives it
    assert_eq!(ex(&mut s, "paint.brush", json!({"brush": "My Inks/Fine"})), json!({"brush": "My Inks/Fine"}));
    // only the sets whose name or brushes hold the words asked for
    let found = ex(&mut s, "paint.brushes", json!({"search": "soft"}));
    assert_eq!(found, json!({"count": 1, "sets": [{"name": "Sketching", "brushes": ["Soft Pencil"]}]}));
    assert!(!refused(&mut s, "paint.brushes", json!({"search": 7})).is_empty());
    set_test_rasterizer(None);
}

#[test]
fn how_strokes_are_steadied_is_asked_of_the_app() {
    let mut s = Session::new();
    s.ui_requests.clear();
    let asked = json!({"mode": "string", "length": 60});
    assert_eq!(ex(&mut s, "paint.steady", asked), json!({"mode": "string", "length": 60.0}));
    assert_eq!(s.ui_requests.iter().find(|r| r.kind == "paint.steady").map(|r| r.data.clone()), Some(json!({"mode": "string", "length": 60.0})));
    // one of them alone is enough
    assert_eq!(ex(&mut s, "paint.steady", json!({"amount": 0.25})), json!({"amount": 0.25}));
    assert_eq!(ex(&mut s, "paint.steady", json!({"mode": "off"})), json!({"mode": "off"}));
    // (a null is a thing not given, as in every command)
    assert_eq!(ex(&mut s, "paint.steady", json!({"mode": "smooth", "amount": null})), json!({"mode": "smooth"}));
    let junk = [
        json!({}),
        json!({"mode": "wobbly"}),
        json!({"mode": 3}),
        json!({"amount": 0}),
        json!({"amount": 2}),
        json!({"amount": "half"}),
        json!({"length": 1}),
        json!({"length": 900}),
        json!({"amount": null}),
    ];
    for junk in junk {
        assert!(!refused(&mut s, "paint.steady", junk.clone()).is_empty(), "{junk}");
    }
}

#[test]
fn the_pens_pressure_curve_is_asked_of_the_app() {
    let mut s = Session::new();
    s.ui_requests.clear();
    assert_eq!(ex(&mut s, "paint.pen", json!({"curve": 2})), json!({"curve": 2.0}));
    assert_eq!(s.ui_requests.iter().find(|r| r.kind == "paint.pen").map(|r| r.data.clone()), Some(json!({"curve": 2.0})));
    for junk in [json!({}), json!({"curve": "soft"}), json!({"curve": 0.1}), json!({"curve": 9}), json!({"curve": null})] {
        assert!(!refused(&mut s, "paint.pen", junk.clone()).is_empty(), "{junk}");
    }
}

#[test]
fn importing_and_removing_brushes_is_asked_of_the_app() {
    let mut s = Session::new();
    s.ui_requests.clear();
    // a file by its path: the app reads it (and keeps a copy with the person's settings)
    assert_eq!(ex(&mut s, "paint.brush.import", json!({"path": "C:/brushes/Inks.brushset"})), json!({"asked": true}));
    let asked = s.ui_requests.iter().find(|r| r.kind == "paint.brush.import").expect("the app is asked");
    assert_eq!(asked.data, json!({"path": "C:/brushes/Inks.brushset"}));
    // no path: the app asks for the file
    s.ui_requests.clear();
    ex(&mut s, "paint.brush.import", json!({}));
    assert_eq!(s.ui_requests.iter().find(|r| r.kind == "paint.brush.import").map(|r| r.data.clone()), Some(json!({})));
    for junk in [json!({"path": 7}), json!({"path": ""}), json!({"path": "notes.txt"}), json!({"path": "x".repeat(5000) + ".abr"})] {
        assert!(!refused(&mut s, "paint.brush.import", junk.clone()).is_empty(), "{junk}");
    }
    // an imported file is taken out by the name it is kept under
    s.ui_requests.clear();
    assert_eq!(ex(&mut s, "paint.brush.remove", json!({"file": "Inks.brushset"})), json!({"asked": true}));
    assert_eq!(s.ui_requests.iter().find(|r| r.kind == "paint.brush.remove").map(|r| r.data.clone()), Some(json!({"file": "Inks.brushset"})));
    for junk in [json!({}), json!({"file": 3}), json!({"file": ""}), json!({"file": "../Inks.brushset"}), json!({"file": r"a\b.abr"})] {
        assert!(!refused(&mut s, "paint.brush.remove", junk.clone()).is_empty(), "{junk}");
    }
}

#[test]
fn alpha_lock_is_the_layers_own_and_strokes_and_fills_follow_it() {
    let (mut s, id) = painting();
    set_test_rasterizer(Some(Box::new(Squares)));
    put(&mut s, id, (10, 10), (20, 20), [0, 200, 0, 255]);
    assert_eq!(ex(&mut s, "paint.get", json!({"id": id})).get("lock"), None, "off until it is asked for");
    // with no `on` it goes the other way round; the selected paint layer when no id is given
    assert_eq!(ex(&mut s, "paint.lock", json!({})), json!({"id": id, "on": true}));
    assert_eq!(ex(&mut s, "paint.get", json!({"id": id}))["lock"], json!(true));
    assert_eq!(ex(&mut s, "paint.lock", json!({"id": id, "on": true})), json!({"id": id, "on": true}));
    // a stroke across the painted square and the clear layer beside it
    ex(&mut s, "paint.stroke", json!({"id": id, "points": [[5, 20], [25, 20], [45, 20]], "color": "#ff0000", "size": 4}));
    let now = pixels(&mut s, id);
    assert_eq!(now.pixel(25, 20), [255, 0, 0, 255], "what was painted takes the colour");
    assert_eq!(now.pixel(5, 20), [0; 4], "what was clear stays clear");
    assert_eq!(now.pixel(45, 20), [0; 4]);
    assert_eq!(now.pixel(25, 12), [0, 200, 0, 255]);
    // a fill is told of it too
    ex(&mut s, "paint.fill", json!({"id": id, "x": 3, "y": 100, "color": "#0000ff", "tolerance": 1}));
    assert_eq!(pixels(&mut s, id).pixel(3, 100), [0, 77, 255, 255]);
    // it is saved with the file, copied with the layer, and one undo step
    let bytes = file_bytes(s.ds().unwrap()).unwrap();
    let (loaded, _) = load_bytes(&bytes, "x.figcraft").unwrap();
    assert!(crate::cmd::paint_layer::locked(&loaded, NodeId(id)));
    assert_eq!(ex(&mut s, "paint.lock", json!({"id": id})), json!({"id": id, "on": false}));
    assert!(!crate::cmd::paint_layer::locked(s.doc().unwrap(), NodeId(id)));
    assert!(s.undo().unwrap());
    assert!(crate::cmd::paint_layer::locked(s.doc().unwrap(), NodeId(id)));
    // off again: the stroke paints where it goes
    ex(&mut s, "paint.lock", json!({"id": id, "on": false}));
    ex(&mut s, "paint.stroke", json!({"id": id, "points": [[45, 20]], "color": "#ff0000", "size": 4}));
    assert_eq!(pixels(&mut s, id).pixel(45, 20), [255, 0, 0, 255]);
    // junk, and layers that are not paintings
    assert!(refused(&mut s, "paint.lock", json!({"id": id, "on": "yes"})).contains("true or false"));
    let rect = ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 0, "width": 10, "height": 10}))["id"].as_u64().unwrap();
    assert!(refused(&mut s, "paint.lock", json!({"id": rect})).contains("isn't a paint layer"));
    assert!(refused(&mut s, "paint.lock", json!({})).contains("select a paint layer"));
    set_test_rasterizer(None);
}

/// The page as the renderer draws it, from 0, 0, a pixel a unit; a pixel of it.
fn page_shot(s: &Session, w: u32, h: u32) -> impl Fn(u32, u32) -> [u8; 4] + use<> {
    let doc = s.doc().unwrap();
    let view = figcraft_render::View { origin: (0.0, 0.0), scale: 1.0, width: w, height: h };
    let shot = figcraft_render::render_view(doc, s.page().unwrap(), &view, &figcraft_render::Options::default()).unwrap();
    move |x, y| shot.pixel(x, y).map(|p| [p.red(), p.green(), p.blue(), p.alpha()]).unwrap()
}

#[test]
fn a_click_on_the_hidden_part_of_a_clipped_painting_reaches_what_is_behind_it() {
    use figcraft_geom::Point;
    let mut s = Session::new();
    let page = s.page().unwrap();
    let shape = |s: &mut Session, kind: &str, at: [i64; 4], fill: &str| {
        let [x, y, width, height] = at;
        NodeId(ex(s, kind, json!({"x": x, "y": y, "width": width, "height": height, "props": {"fill": fill}}))["id"].as_u64().unwrap())
    };
    // A square behind everything, a disc over it, and a painting painted all over, over both.
    let behind = shape(&mut s, "shape.rectangle", [50, 50, 30, 30], "#00ff00");
    let disc = shape(&mut s, "shape.ellipse", [100, 100, 100, 100], "#0000ff");
    let raw = ex(&mut s, "paint.create", json!({"x": 50, "y": 50, "width": 200, "height": 200}))["id"].as_u64().unwrap();
    put(&mut s, raw, (0, 0), (200, 200), [255, 0, 0, 255]);
    let id = NodeId(raw);
    let hit = |s: &Session, x: f64, y: f64| s.doc().unwrap().hit_test(page, Point::new(x, y), 0.0, None);
    let listed = |s: &Session, x: f64, y: f64| -> Vec<NodeId> {
        figcraft_doc::geometry::layers_at(s.doc().unwrap(), page, Point::new(x, y), 0.0, None).into_iter().map(|(id, _)| id).collect()
    };
    assert_eq!((hit(&s, 60.0, 60.0), hit(&s, 150.0, 150.0)), (Some(id), Some(id)), "unclipped, it takes the click all over its box");
    ex(&mut s, "paint.clip", json!({"id": raw}));
    assert_eq!(hit(&s, 150.0, 150.0), Some(id), "on the disc it shows, and is clicked");
    assert_eq!(hit(&s, 60.0, 60.0), Some(behind), "off the disc nothing of it shows: the click reaches the square behind");
    assert_eq!(hit(&s, 102.0, 102.0), None, "the disc's box is not its outline");
    assert_eq!(hit(&s, 230.0, 230.0), None);
    // "Select layer" lists what is under the pointer by the same rule.
    assert_eq!(listed(&s, 60.0, 60.0), vec![behind]);
    assert_eq!(listed(&s, 150.0, 150.0), vec![id, disc]);
    // The disc hidden: so is the painting clipped to it, all of it.
    ex(&mut s, "node.set", json!({"id": disc.0, "props": {"visible": false}}));
    assert_eq!((hit(&s, 150.0, 150.0), hit(&s, 60.0, 60.0)), (None, Some(behind)));
    // The disc locked still shows the painting, which is still clicked on it.
    ex(&mut s, "node.set", json!({"id": disc.0, "props": {"visible": true, "locked": true}}));
    assert_eq!((hit(&s, 150.0, 150.0), hit(&s, 60.0, 60.0)), (Some(id), Some(behind)));
    // Unclipped again, it is clicked all over.
    ex(&mut s, "paint.clip", json!({"id": raw, "on": false}));
    assert_eq!(hit(&s, 60.0, 60.0), Some(id));
}

#[test]
fn a_painting_clipped_to_the_layer_below_shows_only_where_that_layer_does() {
    let mut s = Session::new();
    let disc =
        ex(&mut s, "shape.ellipse", json!({"x": 100, "y": 100, "width": 100, "height": 100, "props": {"fill": "#0000ff"}}))["id"].as_u64().unwrap();
    let id = ex(&mut s, "paint.create", json!({"x": 50, "y": 50, "width": 200, "height": 200}))["id"].as_u64().unwrap();
    put(&mut s, id, (0, 0), (200, 100), [255, 0, 0, 255]);
    // unclipped: its painted upper half covers the disc's and the page beside it
    let at = page_shot(&s, 300, 300);
    assert_eq!((at(60, 60), at(150, 120), at(150, 180)), ([255, 0, 0, 255], [255, 0, 0, 255], [0, 0, 255, 255]));
    assert_eq!(ex(&mut s, "paint.clip", json!({"id": id})), json!({"id": id, "on": true}));
    assert_eq!(ex(&mut s, "paint.get", json!({"id": id}))["clip"], json!(true));
    let at = page_shot(&s, 300, 300);
    // (the page's own colour, where nothing is drawn)
    let page = at(295, 295);
    assert_ne!(page, [255, 0, 0, 255]);
    assert_eq!(at(60, 60), page, "nothing of it outside the disc");
    assert_eq!(at(150, 120), [255, 0, 0, 255], "on the disc it shows");
    assert_eq!(at(150, 180), [0, 0, 255, 255], "the disc itself is drawn as usual");
    assert_eq!(at(102, 102), page, "the disc's box is not its outline");
    // a second clipped painting stacks on the same disc
    let top = ex(&mut s, "paint.create", json!({"x": 50, "y": 50, "width": 200, "height": 200}))["id"].as_u64().unwrap();
    put(&mut s, top, (0, 110), (200, 90), [0, 255, 0, 255]);
    ex(&mut s, "paint.clip", json!({"id": top, "on": true}));
    let at = page_shot(&s, 300, 300);
    assert_eq!((at(150, 120), at(150, 180), at(60, 180)), ([255, 0, 0, 255], [0, 255, 0, 255], page));
    // the disc moved: its paintings go with it and show the same part of themselves (G18.9)
    ex(&mut s, "node.set", json!({"id": disc, "props": {"x": 60.0}}));
    let at = page_shot(&s, 300, 300);
    assert_eq!((at(30, 120), at(110, 120), at(110, 180)), (page, [255, 0, 0, 255], [0, 255, 0, 255]));
    // a painting moved under its disc: more of one side shows, less of the other
    for moved in [id, top] {
        ex(&mut s, "node.set", json!({"id": moved, "props": {"x": 50.0}}));
    }
    let at = page_shot(&s, 300, 300);
    assert_eq!((at(70, 120), at(190, 120)), ([255, 0, 0, 255], page));
    // the vector exports carry what shows of it
    let flat = crate::cmd::paint_layer::flattened(s.doc().unwrap()).unwrap();
    let n = flat.node(NodeId(id)).unwrap();
    let key = n.fills.iter().find_map(|f| match &f.kind {
        figcraft_color::PaintKind::Image(i) => Some(i.image.clone()),
        _ => None,
    });
    let picture = Raster::from_png(&flat.images.get(&key.unwrap()).unwrap().bytes).unwrap();
    assert_eq!((picture.pixel(20, 70), picture.pixel(140, 70)[3]), ([255, 0, 0, 255], 0));
    assert!(!figcraft_paint::layer::is_clipped(&n.plugin_data) && !figcraft_paint::layer::is_paint(&n.plugin_data));
    // the disc hidden: so are the paintings clipped to it
    ex(&mut s, "node.set", json!({"id": disc, "props": {"visible": false}}));
    let at = page_shot(&s, 300, 300);
    assert_eq!((at(70, 120), at(100, 180)), (page, page));
    ex(&mut s, "node.set", json!({"id": disc, "props": {"visible": true}}));
    // off again, in one undo step each way
    assert_eq!(ex(&mut s, "paint.clip", json!({"id": id})), json!({"id": id, "on": false}));
    assert_eq!(page_shot(&s, 300, 300)(240, 60), [255, 0, 0, 255]);
    assert!(s.undo().unwrap());
    assert_eq!(page_shot(&s, 300, 300)(240, 60), page);
    // a clipped painting with nothing below it shows whole
    let mut alone = Session::new();
    let only = ex(&mut alone, "paint.create", json!({"x": 0, "y": 0, "width": 50, "height": 50}))["id"].as_u64().unwrap();
    put(&mut alone, only, (0, 0), (50, 50), [9, 9, 9, 255]);
    ex(&mut alone, "paint.clip", json!({"id": only, "on": true}));
    assert_eq!(page_shot(&alone, 60, 60)(25, 25), [9, 9, 9, 255]);
    assert!(figcraft_render::paint_layer::clip_coverage(alone.doc().unwrap(), NodeId(only)).is_none());
}

#[test]
fn a_painting_is_made_inside_the_layer_asked_for() {
    use figcraft_doc::paint_tiles::{Clip, clip};
    let rect = |x0: f64, y0: f64, x1: f64, y1: f64| figcraft_geom::Rect::new(x0, y0, x1, y1);
    let mut s = Session::new();
    // a frame: on top of what it holds, as large as the frame, clipped by the frame as anything is
    let frame = ex(&mut s, "node.create", json!({"type": "frame", "x": 100, "y": 50, "width": 300, "height": 200}))["id"].as_u64().unwrap();
    let held = ex(&mut s, "shape.rectangle", json!({"parent": frame, "x": 10, "y": 10, "width": 20, "height": 20}))["id"].as_u64().unwrap();
    ex(&mut s, "select.set", json!({"ids": [frame]}));
    // (a pixel a page unit here: the resolution a new one gets by itself is G18.11's)
    let made = ex(&mut s, "paint.inside", json!({"density": 1}));
    assert_eq!(made["made"], json!(true));
    let p = made["id"].as_u64().unwrap();
    {
        let doc = s.doc().unwrap();
        assert_eq!(doc.node(NodeId(frame)).unwrap().children, vec![NodeId(held), NodeId(p)]);
        assert_eq!(doc.world_bounds(NodeId(p)).unwrap(), rect(100.0, 50.0, 400.0, 250.0));
        assert_eq!((layer(&s, p).width, layer(&s, p).height), (300, 200));
        assert!(!figcraft_paint::layer::is_clipped(&doc.node(NodeId(p)).unwrap().plugin_data), "the frame clips it");
        assert_eq!(s.selection(), vec![NodeId(p)]);
    }
    // asked again, the painting that is there is given
    assert_eq!(ex(&mut s, "paint.inside", json!({"id": frame})), json!({"id": p, "made": false}));
    // one undo step
    assert!(s.undo().unwrap());
    assert_eq!(s.doc().unwrap().node(NodeId(frame)).unwrap().children, vec![NodeId(held)]);
    // a shape: right above it, as large as its box, clipped to it; the shape is as it was
    let disc =
        ex(&mut s, "shape.ellipse", json!({"x": 500, "y": 60, "width": 120, "height": 80, "props": {"fill": "#0000ff"}}))["id"].as_u64().unwrap();
    let over = ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 400, "width": 10, "height": 10}))["id"].as_u64().unwrap();
    let before = s.doc().unwrap().node(NodeId(disc)).unwrap().clone();
    let made = ex(&mut s, "paint.inside", json!({"id": disc, "density": 1}));
    let q = made["id"].as_u64().unwrap();
    {
        let doc = s.doc().unwrap();
        let page = doc.node(s.page().unwrap()).unwrap();
        let at = |id: u64| page.children.iter().position(|c| *c == NodeId(id)).unwrap();
        assert_eq!((at(q), at(over)), (at(disc) + 1, at(disc) + 2), "right above the disc, under what was above it");
        assert_eq!(doc.world_bounds(NodeId(q)).unwrap(), rect(500.0, 60.0, 620.0, 140.0));
        assert_eq!(clip(doc, doc.node(NodeId(q)).unwrap()), Clip::By(NodeId(disc)));
        assert_eq!(doc.node(NodeId(disc)).unwrap(), &before, "the shape keeps its look");
    }
    assert_eq!(ex(&mut s, "paint.inside", json!({"id": disc})), json!({"id": q, "made": false}));
    // painted all over, it shows on the disc only
    put(&mut s, q, (0, 0), (120, 80), [255, 0, 0, 255]);
    let at = page_shot(&s, 700, 200);
    assert_eq!(at(560, 100), [255, 0, 0, 255]);
    assert_eq!(at(502, 62), at(690, 190), "the page shows in the box's corner");
    // a painting: another one above it, clipped to what is painted
    let made = ex(&mut s, "paint.inside", json!({"id": q}));
    let r = made["id"].as_u64().unwrap();
    assert_ne!(r, q);
    assert_eq!(clip(s.doc().unwrap(), s.doc().unwrap().node(NodeId(r)).unwrap()), Clip::By(NodeId(disc)), "it stacks on the same disc");
}

#[test]
fn a_group_a_large_layer_and_an_auto_layout_take_a_painting_inside_too() {
    use figcraft_doc::paint_tiles::{Clip, clip};
    let rect = |x0: f64, y0: f64, x1: f64, y1: f64| figcraft_geom::Rect::new(x0, y0, x1, y1);
    let mut s = Session::new();
    // a group: on top of what it holds, not clipped (a group never masks)
    let a = ex(&mut s, "shape.rectangle", json!({"x": 800, "y": 300, "width": 40, "height": 40}))["id"].as_u64().unwrap();
    let b = ex(&mut s, "shape.rectangle", json!({"x": 900, "y": 360, "width": 40, "height": 40}))["id"].as_u64().unwrap();
    let group = ex(&mut s, "object.group", json!({"ids": [a, b]}))["id"].as_u64().unwrap();
    let g = ex(&mut s, "paint.inside", json!({"id": group}))["id"].as_u64().unwrap();
    {
        let doc = s.doc().unwrap();
        assert_eq!(doc.node(NodeId(group)).unwrap().children.last(), Some(&NodeId(g)));
        assert_eq!(doc.world_bounds(NodeId(g)).unwrap(), rect(800.0, 300.0, 940.0, 400.0));
        assert_eq!(clip(doc, doc.node(NodeId(g)).unwrap()), Clip::Whole);
    }
    // a layer larger than a painting can be: fewer pixels, each taking more of the page
    let wide = ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 1000, "width": 8192, "height": 2048}))["id"].as_u64().unwrap();
    let w = ex(&mut s, "paint.inside", json!({"id": wide}))["id"].as_u64().unwrap();
    assert_eq!((layer(&s, w).width, layer(&s, w).height, layer(&s, w).scale()), (4096, 1024, 2.0));
    assert_eq!(s.doc().unwrap().world_bounds(NodeId(w)).unwrap(), rect(0.0, 1000.0, 8192.0, 3048.0));
    // an auto layout doesn't flow it
    let stack = ex(&mut s, "node.create", json!({"type": "frame", "x": 0, "y": 4000, "width": 200, "height": 100}))["id"].as_u64().unwrap();
    ex(&mut s, "shape.rectangle", json!({"parent": stack, "x": 0, "y": 0, "width": 50, "height": 50}));
    ex(&mut s, "node.set", json!({"id": stack, "props": {"layoutMode": "horizontal"}}));
    let flowed = ex(&mut s, "paint.inside", json!({"id": stack}))["id"].as_u64().unwrap();
    {
        let doc = s.doc().unwrap();
        let (holder, made) = (doc.node(NodeId(stack)).unwrap(), doc.node(NodeId(flowed)).unwrap());
        assert!(holder.layout.is_some() && made.child_layout.absolute);
        assert_eq!(doc.world_bounds(NodeId(flowed)).unwrap().origin(), doc.world_bounds(NodeId(stack)).unwrap().origin());
    }
    // refused: a page, nothing or several selected, junk
    let page = s.page().unwrap().0;
    assert!(refused(&mut s, "paint.inside", json!({"id": page})).contains("a page isn't painted inside"));
    ex(&mut s, "select.set", json!({"ids": [a, b]}));
    assert!(refused(&mut s, "paint.inside", json!({})).contains("select one layer"));
    assert!(s.execute("paint.inside", &json!({"id": 999_999})).is_err());
}

/// A painting made inside a shape is a layer of its own over it, clipped to it. It goes with the
/// shape when the shape is moved (by a command or dragged), turned, or put in a frame; a shape
/// made larger only shows more of it; and both dragged together each go once. (It stayed behind:
/// the shape moved away and its painting was left clipped to nothing.)
#[test]
fn a_painting_inside_a_shape_goes_with_it() {
    let mut s = Session::new();
    let disc = ex(&mut s, "shape.ellipse", json!({"x": 100, "y": 100, "width": 80, "height": 60}))["id"].as_u64().unwrap();
    let other = ex(&mut s, "shape.rectangle", json!({"x": 600, "y": 100, "width": 40, "height": 40}))["id"].as_u64().unwrap();
    let p = ex(&mut s, "paint.inside", json!({"id": disc, "select": false}))["id"].as_u64().unwrap();
    let at = |s: &Session, id: u64| {
        let b = s.doc().unwrap().world_bounds(NodeId(id)).unwrap();
        (b.x0.round(), b.y0.round(), b.width().round(), b.height().round())
    };
    assert_eq!(at(&s, p), (100.0, 100.0, 80.0, 60.0));
    // moved by a command: one undo step for both
    ex(&mut s, "node.set", json!({"id": disc, "props": {"x": 300, "y": 150}}));
    assert_eq!((at(&s, disc), at(&s, p)), ((300.0, 150.0, 80.0, 60.0), (300.0, 150.0, 80.0, 60.0)));
    assert!(s.undo().unwrap());
    assert_eq!((at(&s, disc), at(&s, p)), ((100.0, 100.0, 80.0, 60.0), (100.0, 100.0, 80.0, 60.0)));
    // dragged on the canvas, with the shape selected (the press lands on the painting over it and
    // is the shape's): it follows while the drag goes on, and where it ends
    ex(&mut s, "select.set", json!({"ids": [disc]}));
    use crate::{PointerEvent, PointerKind};
    let ev = |kind, x: f64, y: f64| PointerEvent::at(kind, x, y, 1.0);
    s.pointer(&ev(PointerKind::Down, 140.0, 130.0)).unwrap();
    s.pointer(&ev(PointerKind::Move, 170.0, 150.0)).unwrap();
    assert_eq!(at(&s, p), at(&s, disc), "while it is dragged");
    s.pointer(&ev(PointerKind::Move, 190.0, 170.0)).unwrap();
    s.pointer(&ev(PointerKind::Up, 190.0, 170.0)).unwrap();
    assert_eq!((at(&s, disc), at(&s, p)), ((150.0, 140.0, 80.0, 60.0), (150.0, 140.0, 80.0, 60.0)));
    // the layer beside it is where it was, and the painting is still right over the shape
    assert_eq!(at(&s, other), (600.0, 100.0, 40.0, 40.0));
    {
        use figcraft_doc::paint_tiles::{Clip, clip};
        let doc = s.doc().unwrap();
        assert_eq!(clip(doc, doc.node(NodeId(p)).unwrap()), Clip::By(NodeId(disc)));
    }
    // turned: the painting turns about the same point
    ex(&mut s, "transform.rotate", json!({"ids": [disc], "degrees": 90}));
    {
        let doc = s.doc().unwrap();
        let (a, b) = (doc.node(NodeId(disc)).unwrap().transform.as_coeffs(), doc.node(NodeId(p)).unwrap().transform.as_coeffs());
        assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6), "{a:?} {b:?}");
        assert!(a[1].abs() > 0.9, "the shape is turned: {a:?}");
    }
    assert!(s.undo().unwrap());
    // made larger: the painting grows with it (G20.1; it stayed as it was until then)
    ex(&mut s, "node.set", json!({"id": disc, "props": {"x": 130, "y": 140, "width": 200, "height": 100}}));
    assert_eq!((at(&s, disc), at(&s, p)), ((130.0, 140.0, 200.0, 100.0), (130.0, 140.0, 200.0, 100.0)));
    assert!(s.undo().unwrap());
    // both selected and moved: each goes once
    ex(&mut s, "node.set", json!({"ids": [disc, p], "props": {"x": 400, "y": 300}}));
    assert_eq!((at(&s, disc), at(&s, p)), ((400.0, 300.0, 80.0, 60.0), (400.0, 300.0, 80.0, 60.0)));
    // put in a frame: the painting goes in with it, right over it, where it was on the page
    let frame = ex(&mut s, "node.create", json!({"type": "frame", "x": 350, "y": 250, "width": 400, "height": 300}))["id"].as_u64().unwrap();
    let held = ex(&mut s, "shape.rectangle", json!({"parent": frame, "x": 10, "y": 10, "width": 20, "height": 20}))["id"].as_u64().unwrap();
    ex(&mut s, "node.reparent", json!({"ids": [disc], "parent": frame}));
    {
        use figcraft_doc::paint_tiles::{Clip, clip};
        let doc = s.doc().unwrap();
        assert_eq!(doc.node(NodeId(frame)).unwrap().children, vec![NodeId(held), NodeId(disc), NodeId(p)]);
        assert_eq!(clip(doc, doc.node(NodeId(p)).unwrap()), Clip::By(NodeId(disc)));
    }
    assert_eq!((at(&s, disc), at(&s, p)), ((400.0, 300.0, 80.0, 60.0), (400.0, 300.0, 80.0, 60.0)));
    // and moved inside the frame, it still follows
    ex(&mut s, "node.set", json!({"id": disc, "props": {"x": 100, "y": 20}}));
    assert_eq!((at(&s, disc), at(&s, p)), ((450.0, 270.0, 80.0, 60.0), (450.0, 270.0, 80.0, 60.0)));
    // with the shape not selected, a press on the painting picks the painting, and it is dragged
    // alone inside the shape
    ex(&mut s, "select.none", json!({}));
    s.pointer(&ev(PointerKind::Down, 480.0, 300.0)).unwrap();
    s.pointer(&ev(PointerKind::Move, 490.0, 310.0)).unwrap();
    s.pointer(&ev(PointerKind::Up, 490.0, 310.0)).unwrap();
    assert_eq!(s.selection(), vec![NodeId(p)]);
    assert_eq!((at(&s, disc), at(&s, p)), ((450.0, 270.0, 80.0, 60.0), (460.0, 280.0, 80.0, 60.0)));
    assert!(s.undo().unwrap());
    // grouped: the painting goes into the group with it, right over it, where it was
    let lone = ex(&mut s, "shape.rectangle", json!({"x": 900, "y": 500, "width": 50, "height": 40}))["id"].as_u64().unwrap();
    let q = ex(&mut s, "paint.inside", json!({"id": lone, "select": false}))["id"].as_u64().unwrap();
    let group = ex(&mut s, "object.group", json!({"ids": [lone]}))["id"].as_u64().unwrap();
    assert_eq!(s.doc().unwrap().node(NodeId(group)).unwrap().children, vec![NodeId(lone), NodeId(q)]);
    assert_eq!((at(&s, lone), at(&s, q), at(&s, group)), ((900.0, 500.0, 50.0, 40.0), (900.0, 500.0, 50.0, 40.0), (900.0, 500.0, 50.0, 40.0)));
    // a layer with nothing clipped to it moves as ever, and nothing else does
    let steps = s.undo_labels(100).len();
    ex(&mut s, "node.set", json!({"id": other, "props": {"x": 610}}));
    assert_eq!((at(&s, other), at(&s, p), s.undo_labels(100).len()), ((610.0, 100.0, 40.0, 40.0), (450.0, 270.0, 80.0, 60.0), steps + 1));
}
