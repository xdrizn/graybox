//! Graybox painting (G18.11): a painting's resolution, the pixels it has for a page unit.

use figcraft_doc::NodeId;
use serde_json::json;

use super::{ex, layer, page_shot, painting, pixels, put, refused};
use crate::Session;
use crate::cmd::paint_layer::resolution::{STEPS, fitting, most, sized};

const RED: [u8; 4] = [255, 0, 0, 255];
const CLEAR: [u8; 4] = [0; 4];

fn page_box(s: &Session, id: u64) -> figcraft_geom::Rect {
    s.doc().unwrap().world_bounds(NodeId(id)).unwrap()
}

#[test]
fn more_pixels_for_the_same_painting_in_the_same_place() {
    // 600 × 300 at 40, 50, a red block 100 × 50 at 200, 100
    let (mut s, id) = painting();
    put(&mut s, id, (200, 100), (100, 50), RED);
    let before = page_box(&s, id);
    let undo = undo_len(&s);
    let said = ex(&mut s, "paint.resolution", json!({"id": id, "density": 2}));
    assert_eq!(said, json!({"id": id, "density": 2.0, "width": 1200, "height": 600, "changed": true}));
    assert_eq!(undo_len(&s), undo + 1, "one undo step");
    let l = layer(&s, id);
    assert_eq!((l.width, l.height, l.scale()), (1200, 600, 0.5));
    assert_eq!(page_box(&s, id), before, "as large on the page, in the same place");
    // the block is where it was on the page: twice as many pixels in
    let now = pixels(&mut s, id);
    assert_eq!(now.used(), Some(figcraft_paint::Rect::new(399, 199, 202, 102)), "the block, and the soft pixel round it");
    assert_eq!(now.pixel(402, 202), RED);
    assert_eq!(now.pixel(597, 297), RED);
    assert_eq!(now.pixel(500, 250), RED);
    assert_eq!(now.pixel(397, 250), CLEAR);
    assert_eq!(now.pixel(603, 250), CLEAR);
    // the renderer shows it in the same place
    let after = page_shot(&s, 700, 400);
    assert!(s.undo().unwrap());
    let l = layer(&s, id);
    assert_eq!((l.width, l.height, l.scale()), (600, 300, 1.0));
    assert_eq!(pixels(&mut s, id).used(), Some(figcraft_paint::Rect::new(200, 100, 100, 50)));
    let was = page_shot(&s, 700, 400);
    for (x, y) in [(290, 175), (241, 151), (338, 198), (236, 175), (344, 175), (100, 100)] {
        assert_eq!(after(x, y), was(x, y), "{x}, {y}");
    }
}

#[test]
fn fewer_pixels_average_what_they_cover_and_the_painting_stays() {
    let (mut s, id) = painting();
    put(&mut s, id, (200, 100), (100, 50), RED);
    let before = page_box(&s, id);
    assert_eq!(ex(&mut s, "paint.resolution", json!({"id": id, "density": 0.5}))["width"], json!(300));
    let l = layer(&s, id);
    assert_eq!((l.width, l.height, l.scale()), (300, 150, 2.0));
    assert_eq!(page_box(&s, id), before);
    let now = pixels(&mut s, id);
    assert_eq!(now.used(), Some(figcraft_paint::Rect::new(100, 50, 50, 25)), "whole pixels stay sharp");
    assert_eq!(now.pixel(120, 60), RED);
    // and back up: the block is where it was
    ex(&mut s, "paint.resolution", json!({"id": id, "density": 1}));
    let now = pixels(&mut s, id);
    assert_eq!((layer(&s, id).width, now.pixel(250, 125), now.pixel(190, 125)), (600, RED, CLEAR));
}

#[test]
fn the_same_resolution_is_no_step_and_a_clear_painting_changes_too() {
    let (mut s, id) = painting();
    let undo = undo_len(&s);
    assert_eq!(ex(&mut s, "paint.resolution", json!({"id": id, "density": 1}))["changed"], json!(false));
    assert_eq!(undo_len(&s), undo, "nothing to undo");
    // the selected painting, when no id is given
    ex(&mut s, "select.set", json!({"ids": [id]}));
    assert_eq!(
        ex(&mut s, "paint.resolution", json!({"density": 4})),
        json!({"id": id, "density": 4.0, "width": 2400, "height": 1200, "changed": true})
    );
    assert_eq!(layer(&s, id).tiles().len(), 0);
    // a typed value that is no step
    assert_eq!(ex(&mut s, "paint.resolution", json!({"id": id, "density": 1.5}))["width"], json!(900));
    assert_eq!(layer(&s, id).scale(), 1.0 / 1.5);
}

#[test]
fn a_resolution_past_what_a_painting_can_be_is_refused_with_the_most_it_can_have() {
    let (mut s, id) = painting();
    put(&mut s, id, (0, 0), (10, 10), RED);
    let before = s.doc().unwrap().clone();
    // 600 wide: 8 × is 4800 pixels
    let why = refused(&mut s, "paint.resolution", json!({"id": id, "density": 8}));
    assert!(why.contains("4800 × 2400") && why.contains("4096") && why.contains("4×"), "{why}");
    for junk in [
        json!({"id": id}),
        json!({"id": id, "density": 0}),
        json!({"id": id, "density": -2}),
        json!({"id": id, "density": "2"}),
        json!({"id": id, "density": 1e308}),
        json!({"id": id, "density": 0.001}),
        json!({"id": 999_999, "density": 2}),
        json!({"density": [2]}),
    ] {
        assert!(s.execute("paint.resolution", &junk).is_err(), "{junk}");
    }
    // no painting selected and no id
    ex(&mut s, "select.set", json!({"ids": []}));
    assert!(refused(&mut s, "paint.resolution", json!({"density": 2})).contains("select a painting"));
    // a layer that is no painting
    let r = ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 0, "width": 10, "height": 10}))["id"].as_u64().unwrap();
    assert!(refused(&mut s, "paint.resolution", json!({"id": r, "density": 2})).contains("isn't a paint layer"));
    ex(&mut s, "edit.delete", json!({"ids": [r]}));
    assert_eq!(s.doc().unwrap().node(NodeId(id)), before.node(NodeId(id)), "a refusal changes nothing");
}

#[test]
fn the_selection_and_the_marks_of_a_painting_follow_its_resolution() {
    let (mut s, id) = painting();
    put(&mut s, id, (0, 0), (600, 300), RED);
    ex(&mut s, "paint.lock", json!({"id": id, "on": true}));
    ex(&mut s, "paint.select", json!({"id": id, "kind": "rect", "from": [100, 50], "to": [300, 150]}));
    ex(&mut s, "paint.resolution", json!({"id": id, "density": 2}));
    let got = ex(&mut s, "paint.get", json!({"id": id}));
    // (the box round it, with the soft pixel its edge has now)
    assert_eq!(got["selection"], json!([199, 99, 402, 202]), "{got}");
    assert_eq!(got["lock"], json!(true));
    // (no picture is left behind: the old tiles and the old selection are let go)
    let doc = s.doc().unwrap();
    let used = figcraft_doc::used_images(doc);
    assert!(doc.images.keys().all(|k| used.contains(k)), "{:?}", doc.images.keys().collect::<Vec<_>>());
}

#[test]
fn a_resized_painting_keeps_its_resolution() {
    let (mut s, id) = painting();
    ex(&mut s, "paint.resolution", json!({"id": id, "density": 2}));
    put(&mut s, id, (0, 0), (20, 20), RED);
    // the box made wider: pixels are added at 2 a page unit, the paint is not stretched
    ex(&mut s, "node.set", json!({"id": id, "props": {"width": 700}}));
    let l = layer(&s, id);
    assert_eq!((l.width, l.height, l.scale()), (1400, 600, 0.5));
    assert_eq!(pixels(&mut s, id).used(), Some(figcraft_paint::Rect::new(0, 0, 20, 20)));
    // and it survives saving and opening
    let bytes = crate::cmd::file::file_bytes(s.ds().unwrap()).unwrap();
    let (again, _) = crate::cmd::file::load_bytes(&bytes, "x.figcraft").unwrap();
    let l = figcraft_paint::PaintLayer::load(&again.node(NodeId(id)).unwrap().plugin_data).unwrap();
    assert_eq!((l.width, l.height, l.scale()), (1400, 600, 0.5));
}

#[test]
fn a_new_painting_gets_enough_pixels_for_the_zoom_and_never_fewer_than_two_a_unit() {
    // at 100 % and below: 2 ×, sharp when exported at 2 ×
    assert_eq!(fitting(1.0, 120.0, 40.0), 2.0);
    assert_eq!(fitting(0.25, 120.0, 40.0), 2.0);
    // zoomed in: the first step that is enough
    assert_eq!(fitting(2.0, 120.0, 40.0), 2.0);
    assert_eq!(fitting(3.0, 120.0, 40.0), 4.0);
    assert_eq!(fitting(8.0, 120.0, 40.0), 8.0);
    assert_eq!(fitting(64.0, 120.0, 40.0), 8.0, "never past 8 × by itself");
    // capped by what a painting can be: 4096 pixels a side
    assert_eq!(fitting(8.0, 600.0, 300.0), 4.0);
    assert_eq!(fitting(8.0, 1920.0, 1080.0), 2.0);
    assert_eq!(fitting(1.0, 2048.0, 100.0), 2.0);
    assert_eq!(fitting(1.0, 2049.0, 100.0), 1.0);
    assert_eq!(fitting(1.0, 4096.0, 4096.0), 1.0);
    // larger than a painting can be at 1 ×: as many pixels as it can have
    assert_eq!(fitting(1.0, 8192.0, 2048.0), 0.5);
    // junk is a sane answer
    for (z, w, h) in [(f64::NAN, 10.0, 10.0), (-1.0, 10.0, 10.0), (1.0, f64::NAN, -5.0), (f64::INFINITY, 0.0, 0.0), (1.0, 1e308, 1e308)] {
        let d = fitting(z, w, h);
        assert!(d.is_finite() && d > 0.0, "{z} {w} {h}: {d}");
    }
    // what is offered, and the most a painting that large can have
    assert_eq!(STEPS, [1.0, 2.0, 4.0, 8.0]);
    assert_eq!(most(600.0, 300.0), 4.0);
    assert_eq!(most(120.0, 40.0), 8.0);
    assert_eq!(most(3000.0, 10.0), 1.0);
    assert_eq!(sized(120.0, 40.0, 4.0), Some((480, 160)));
    assert_eq!(sized(600.0, 300.0, 8.0), None);
    assert_eq!(sized(0.01, 0.01, 1.0), Some((1, 1)));
}

#[test]
fn a_painting_made_inside_a_layer_starts_sharp() {
    let mut s = Session::new();
    // a button: 120 × 40 page units
    let button = ex(&mut s, "shape.rectangle", json!({"x": 100, "y": 100, "width": 120, "height": 40}))["id"].as_u64().unwrap();
    // at 100 %: 2 pixels a page unit
    let made = ex(&mut s, "paint.inside", json!({"id": button, "select": false}));
    let p = made["id"].as_u64().unwrap();
    assert_eq!((layer(&s, p).width, layer(&s, p).height, layer(&s, p).scale()), (240, 80, 0.5));
    assert_eq!(page_box(&s, p), figcraft_geom::Rect::new(100.0, 100.0, 220.0, 140.0));
    assert!(s.undo().unwrap());
    // zoomed in to 800 %: 8
    ex(&mut s, "view.set", json!({"zoom": 8}));
    let p = ex(&mut s, "paint.inside", json!({"id": button, "select": false}))["id"].as_u64().unwrap();
    assert_eq!((layer(&s, p).width, layer(&s, p).height, layer(&s, p).scale()), (960, 320, 0.125));
    assert_eq!(page_box(&s, p), figcraft_geom::Rect::new(100.0, 100.0, 220.0, 140.0));
    assert!(s.undo().unwrap());
    // or the one asked for
    let p = ex(&mut s, "paint.inside", json!({"id": button, "select": false, "density": 1}))["id"].as_u64().unwrap();
    assert_eq!((layer(&s, p).width, layer(&s, p).height, layer(&s, p).scale()), (120, 40, 1.0));
    assert!(s.undo().unwrap());
    // one that asks for more than a painting can be is refused, with the most it can have
    let why = refused(&mut s, "paint.inside", json!({"id": button, "density": 64}));
    assert!(why.contains("7680 × 2560") && why.contains("8×"), "{why}");
    for junk in [json!({"id": button, "density": "x"}), json!({"id": button, "density": -1}), json!({"id": button, "density": 1e308})] {
        assert!(s.execute("paint.inside", &junk).is_err(), "{junk}");
    }
    // the painting that is there is given as it is, whatever is asked
    let p = ex(&mut s, "paint.inside", json!({"id": button, "density": 4}))["id"].as_u64().unwrap();
    let again = ex(&mut s, "paint.inside", json!({"id": button, "density": 1}));
    assert_eq!(again, json!({"id": p, "made": false}));
}

fn undo_len(s: &Session) -> usize {
    s.ds().unwrap().history.undo.len()
}

/// What Unity gets of a painting: a sprite (a painting has no fill of its own, and went out with
/// none), with every pixel it has when it is finer than the export; the layout keeps page units.
#[test]
fn a_painting_goes_to_unity_as_a_sprite_with_every_pixel_it_has() {
    let dir = std::env::temp_dir().join(format!("graybox-unity-paint-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut s = Session::new();
    let screen = ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 200, "height": 100, "name": "Screen"}))["id"].as_u64().unwrap();
    let sharp =
        ex(&mut s, "paint.create", json!({"x": 10, "y": 10, "width": 400, "height": 128, "scale": 0.25, "parent": screen}))["id"].as_u64().unwrap();
    let plain = ex(&mut s, "paint.create", json!({"x": 10, "y": 60, "width": 100, "height": 32, "parent": screen}))["id"].as_u64().unwrap();
    // one pixel wide lines, a pixel apart: only a sprite as fine as the painting keeps them apart
    put(&mut s, sharp, (0, 0), (1, 128), RED);
    put(&mut s, sharp, (2, 0), (1, 128), RED);
    put(&mut s, plain, (0, 0), (10, 32), RED);
    let out = ex(&mut s, "game.unity.export", json!({"frame": screen, "dir": dir.to_string_lossy()}));
    let folder = std::path::PathBuf::from(out["screens"][0]["folder"].as_str().unwrap());
    let layout: serde_json::Value = serde_json::from_slice(&std::fs::read(folder.join("layout.json")).unwrap()).unwrap();
    let kids = layout["root"]["children"].as_array().unwrap();
    let of = |id: u64| kids.iter().find(|k| k["id"] == json!(id)).unwrap().clone();
    let picture = |id: u64| {
        let file = folder.join(of(id)["sprite"].as_str().expect("a painting has a sprite"));
        figcraft_render::images::decode(&std::fs::read(file).unwrap()).unwrap()
    };
    assert_eq!((of(sharp)["width"].clone(), of(sharp)["height"].clone()), (json!(100.0), json!(32.0)), "its box, in page units");
    let fine = picture(sharp);
    assert_eq!((fine.width(), fine.height()), (400, 128), "four pixels a page unit, as it was painted");
    let at = |p: &figcraft_render::Pixmap, x: u32, y: u32| p.pixel(x, y).map(|c| [c.red(), c.green(), c.blue(), c.alpha()]).unwrap();
    assert_eq!((at(&fine, 0, 60), at(&fine, 1, 60), at(&fine, 2, 60), at(&fine, 3, 60)), (RED, CLEAR, RED, CLEAR));
    let coarse = picture(plain);
    assert_eq!((coarse.width(), coarse.height()), (100, 32), "one that is no finer than the export goes as before");
    assert_eq!((at(&coarse, 5, 16), at(&coarse, 20, 16)), (RED, CLEAR));
    let _ = std::fs::remove_dir_all(&dir);
}
