//! Graybox (G23.4): a brush stroke's faded end is real transparency, smooth, with no dots.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use figcraft_color::{Color, Paint};
use figcraft_doc::{Brush, Document, NodeKind, StrokeAlign, VectorNetwork};
use figcraft_geom::kurbo::BezPath;
use figcraft_render::{Options, View, render_view};

fn faded(brush: Brush) -> Document {
    let mut d = Document::new("fade");
    let page = d.first_page().unwrap();
    let mut line = BezPath::new();
    line.move_to((20.0, 50.0));
    line.line_to((380.0, 50.0));
    let network = VectorNetwork::from_path(&line);
    let id = d.create(page, NodeKind::Vector { network }, "S", 0.0, 0.0, 400.0, 100.0).unwrap();
    let n = d.get_mut(id).unwrap();
    n.fills.clear();
    n.strokes = vec![Paint::solid(Color::from_hex("000000").unwrap())];
    n.stroke.weight = 20.0;
    n.stroke.align = StrokeAlign::Center;
    n.stroke.brush = Some(brush);
    d
}

/// The stroke's opacity along its middle, one value per pixel (on a white page).
fn row(d: &Document) -> Vec<f64> {
    let page = d.first_page().unwrap();
    let opts = Options { background: Some(Color::WHITE), ..Default::default() };
    let pix = render_view(d, page, &View { origin: (0.0, 0.0), scale: 1.0, width: 400, height: 100 }, &opts).unwrap();
    (0..400).map(|x| 1.0 - f64::from(pix.pixel(x, 50).unwrap().red()) / 255.0).collect()
}

#[test]
fn a_faded_end_fades_smoothly_into_the_page() {
    for id in ["taper", "ink", "brushpen", "nib", "pencil", "charcoal"] {
        let b = Brush { fade_end: Some(0.5), taper: false, grain: Some(0.0), organic: Some(0.0), ..Brush::new(id) };
        let a = row(&faded(b));
        // Solid before the fade, clear at the end, and no pixel jumps (dots would).
        assert!(a[100] > 0.97, "{id}: {}", a[100]);
        assert!(a[378] < 0.1, "{id}: {}", a[378]);
        for x in 200..378 {
            assert!(a[x + 1] <= a[x] + 0.01 && a[x] - a[x + 1] < 0.04, "{id} at {x}: {} then {}", a[x], a[x + 1]);
        }
        // Halfway down the fade it is about half as dark.
        assert!((a[290] - 0.5).abs() < 0.15, "{id}: {}", a[290]);
    }
}

#[test]
fn without_a_fade_the_stroke_is_as_before() {
    let a = row(&faded(Brush { taper: false, ..Brush::new("ink") }));
    assert!(a[30..370].iter().all(|v| *v > 0.97));
}
