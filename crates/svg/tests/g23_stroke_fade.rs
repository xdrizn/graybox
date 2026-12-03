//! Graybox (G23.4): a brush stroke's faded end in SVG: bands of opacity clipped by its outline.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use figcraft_color::{Color, Paint};
use figcraft_doc::{Brush, Document, NodeKind, VectorNetwork};
use figcraft_geom::kurbo::BezPath;
use figcraft_svg::{SvgOptions, export_svg};

fn doc(brush: Brush) -> (Document, figcraft_doc::NodeId) {
    let mut d = Document::new("fade");
    let page = d.first_page().unwrap();
    let mut line = BezPath::new();
    line.move_to((0.0, 10.0));
    line.line_to((200.0, 10.0));
    let id = d.create(page, NodeKind::Vector { network: VectorNetwork::from_path(&line) }, "S", 0.0, 0.0, 200.0, 20.0).unwrap();
    let n = d.get_mut(id).unwrap();
    n.fills.clear();
    n.strokes = vec![Paint::solid(Color::from_hex("336699").unwrap())];
    n.stroke.weight = 10.0;
    n.stroke.brush = Some(brush);
    (d, id)
}

#[test]
fn a_faded_stroke_is_bands_of_opacity_under_its_outline() {
    let (d, id) = doc(Brush { fade_end: Some(0.5), ..Brush::new("ink") });
    let svg = export_svg(&d, &[id], &SvgOptions::default()).unwrap();
    assert!(svg.contains("<clipPath") && svg.contains("clip-path=\"url(#"), "{svg}");
    let paths = svg.matches("<path").count();
    assert!(paths > 10, "{paths}");
    assert!(svg.contains("opacity=\"0."), "{svg}");
}

#[test]
fn an_unfaded_stroke_is_one_path() {
    let (d, id) = doc(Brush::new("ink"));
    let svg = export_svg(&d, &[id], &SvgOptions::default()).unwrap();
    assert!(!svg.contains("<clipPath"));
    assert_eq!(svg.matches("<path").count(), 1, "{svg}");
}
