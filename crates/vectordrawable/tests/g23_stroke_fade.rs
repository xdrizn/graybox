//! Graybox (G23.4): a brush stroke's faded end in an Android Vector Drawable: bands of alpha in a
//! group clipped by its outline.

use figcraft_color::{Color, Paint};
use figcraft_doc::{Brush, Document, NodeKind, VectorNetwork};
use figcraft_geom::kurbo::BezPath;
use figcraft_vectordrawable::{VdOptions, try_export};

#[test]
fn a_faded_stroke_is_bands_of_alpha_in_a_clipped_group() {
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
    n.stroke.brush = Some(Brush { fade_start: Some(0.4), ..Brush::new("pencil") });
    let xml = try_export(&d, &[id], &VdOptions::default()).unwrap().xml;
    roxmltree::Document::parse(&xml).unwrap();
    assert!(xml.contains("<clip-path"), "{xml}");
    assert!(xml.matches("<path").count() > 10, "{xml}");
}
