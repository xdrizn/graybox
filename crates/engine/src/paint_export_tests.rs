//! Graybox painting (G20.2): a painting exports with all its pixels, smooth at a smaller scale; what
//! holds it exports with it; the first export setting and Copy as PNG keep its resolution.

use base64::Engine as _;
use figcraft_doc::{ExportSize, NodeId};
use serde_json::{Value, json};

use super::ex;
use crate::Session;

const RED: [u8; 4] = [255, 0, 0, 255];
const BLACK: [u8; 4] = [0, 0, 0, 255];

fn id(v: &Value) -> u64 {
    v["id"].as_u64().unwrap()
}

/// `w` × `h` pixels in 1-pixel checks, red and black: the finest detail a painting can hold.
fn checks(w: u32, h: u32) -> String {
    let mut b = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            b.extend_from_slice(if (x + y).is_multiple_of(2) { &RED } else { &BLACK });
        }
    }
    base64::engine::general_purpose::STANDARD.encode(b)
}

fn export(s: &mut Session, p: Value) -> image::RgbaImage {
    let r = ex(s, "file.export", p);
    let png = base64::engine::general_purpose::STANDARD.decode(r["data"].as_str().unwrap()).unwrap();
    image::load_from_memory(&png).unwrap().to_rgba8()
}

/// A 100 × 80 rectangle at 13, 7 with a painting inside at 4 pixels a unit, every pixel a check;
/// the rectangle's and the painting's ids.
fn checked(s: &mut Session) -> (u64, u64) {
    let r = id(&ex(s, "shape.rectangle", json!({"x": 13, "y": 7, "width": 100, "height": 80, "props": {"fill": "#0000ff"}})));
    let p = id(&ex(s, "paint.inside", json!({"id": r, "density": 4})));
    ex(s, "paint.put", json!({"id": p, "x": 0, "y": 0, "width": 400, "height": 320, "pixels": checks(400, 320)}));
    (r, p)
}

/// How many pixels of `img` are the painting's checks, pixel for pixel, from `at`.
fn exact(img: &image::RgbaImage, at: (u32, u32)) -> usize {
    img.enumerate_pixels()
        .filter(|(x, y, c)| x >= &at.0 && y >= &at.1 && c.0 == if (x - at.0 + y - at.1).is_multiple_of(2) { RED } else { BLACK })
        .count()
}

#[test]
fn a_painting_exported_at_its_resolution_keeps_every_pixel() {
    let mut s = Session::new();
    let (r, p) = checked(&mut s);
    let img = export(&mut s, json!({"ids": [p], "format": "png", "scale": 4}));
    assert_eq!((img.width(), img.height()), (400, 320));
    assert_eq!(exact(&img, (0, 0)), 400 * 320, "pixel for pixel");
    // the shape alone (it exports with what is drawn inside it), the shape and its painting, and a
    // frame holding them: the same
    for ids in [vec![r], vec![r, p]] {
        let img = export(&mut s, json!({"ids": ids, "format": "png", "scale": 4}));
        assert_eq!(exact(&img, (0, 0)), 400 * 320, "{ids:?}");
    }
    let f = id(&ex(&mut s, "frame.create", json!({"x": 0, "y": 0, "width": 200, "height": 100})));
    ex(&mut s, "node.reparent", json!({"ids": [r, p], "parent": f}));
    let img = export(&mut s, json!({"ids": [f], "format": "png", "scale": 4}));
    assert_eq!((img.width(), img.height()), (800, 400));
    assert_eq!(exact(&img, (52, 28)), 400 * 320, "the frame holds the painting, every pixel");
}

#[test]
fn a_painting_exported_smaller_is_averaged_not_jagged() {
    let mut s = Session::new();
    let (_, p) = checked(&mut s);
    // a red column of pixels in every four, the rest black: every pixel of a smaller export takes
    // a quarter red (one painted pixel in four taken, between two of them, gave none or half)
    let mut b = Vec::with_capacity(400 * 320 * 4);
    for _ in 0..320 {
        for x in 0..400u32 {
            b.extend_from_slice(if x.is_multiple_of(4) { &RED } else { &BLACK });
        }
    }
    let pixels = base64::engine::general_purpose::STANDARD.encode(b);
    ex(&mut s, "paint.put", json!({"id": p, "x": 0, "y": 0, "width": 400, "height": 320, "pixels": pixels}));
    for scale in [1.0, 0.5] {
        let img = export(&mut s, json!({"ids": [p], "format": "png", "scale": scale}));
        let inner = img.enumerate_pixels().filter(|(x, y, _)| *x > 1 && *y > 1 && *x + 2 < img.width() && *y + 2 < img.height());
        for (x, y, c) in inner {
            assert!((i32::from(c.0[0]) - 64).abs() <= 12 && c.0[1] == 0 && c.0[3] == 255, "at {scale}x, {x}, {y}: {:?}", c.0);
        }
    }
}

#[test]
fn the_first_export_setting_and_copy_as_png_keep_the_paintings_resolution() {
    let mut s = Session::new();
    let (r, p) = checked(&mut s);
    let plain = id(&ex(&mut s, "shape.rectangle", json!({"x": 300, "y": 0, "width": 10, "height": 10})));
    ex(&mut s, "export.add", json!({"ids": [p, r, plain]}));
    let size = |s: &Session, i: u64| s.doc().unwrap().node(NodeId(i)).unwrap().exports.first().unwrap().size;
    assert_eq!(size(&s, p), ExportSize::Scale { value: 4.0 }, "the painting: at its resolution");
    assert_eq!(size(&s, r), ExportSize::Scale { value: 4.0 }, "what it is drawn inside: the same");
    assert_eq!(size(&s, plain), ExportSize::Scale { value: 1.0 }, "anything else: 1x");
    // a second row steps up from there
    ex(&mut s, "export.add", json!({"ids": [p]}));
    assert_eq!(s.doc().unwrap().node(NodeId(p)).unwrap().exports.get(1).unwrap().size, ExportSize::Scale { value: 5.0 });
    let png = crate::cmd::file::copy_png(s.doc().unwrap(), &[NodeId(p)]).unwrap();
    assert_eq!((png.width(), png.height()), (400, 320), "Copy as PNG: every pixel");
    let png = crate::cmd::file::copy_png(s.doc().unwrap(), &[NodeId(plain)]).unwrap();
    assert_eq!((png.width(), png.height()), (20, 20), "anything else: 2x as before");
}
