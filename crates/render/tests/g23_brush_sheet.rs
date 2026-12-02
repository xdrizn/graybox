//! Graybox (G23): a sheet of every vector brush on a straight line, an S curve and a circle, to
//! look at. `G23_SHEET=<folder> cargo test -p figcraft-render --test g23_brush_sheet -- --ignored`
//! writes `brushes-100.png` and `brushes-400-<row>.png` (one row at 400%) there.

use figcraft_color::{Color, Paint};
use figcraft_doc::{Brush, Document, NodeKind, StrokeAlign, VectorNetwork, WidthProfile};
use figcraft_geom::kurbo::{BezPath, Circle, Shape};
use figcraft_render::{Options, View, encode_png, render_view};

const CELL_W: f64 = 300.0;
const CELL_H: f64 = 150.0;

fn rows() -> Vec<(&'static str, Brush, Option<WidthProfile>)> {
    let b = Brush::new;
    vec![
        ("smooth", b("taper"), None),
        ("ink", b("ink"), None),
        ("brushpen", b("brushpen"), None),
        ("nib", b("nib"), None),
        ("pencil", b("pencil"), None),
        ("charcoal", b("charcoal"), None),
        ("dry", b("dry"), None),
        ("ink-clean", Brush { organic: Some(0.0), ..b("ink") }, None),
        ("ink-rough", Brush { organic: Some(1.0), ..b("ink") }, None),
        ("ink-fade", Brush { fade_start: Some(0.2), fade_end: Some(0.4), ..b("ink") }, None),
        ("brushpen-eye", b("brushpen"), Some(WidthProfile::new([(0.0, 0.1), (0.5, 1.0), (1.0, 0.1)]))),
        ("pencil-grain", Brush { grain: Some(1.0), ..b("pencil") }, None),
        ("charcoal-loop", Brush { loop_ends: false, ..b("charcoal") }, None),
        ("dry-fade", Brush { fade_end: Some(0.4), ..b("dry") }, None),
    ]
}

fn shapes() -> Vec<BezPath> {
    let mut line = BezPath::new();
    line.move_to((30.0, 75.0));
    line.line_to((270.0, 75.0));
    let mut s = BezPath::new();
    s.move_to((30.0, 110.0));
    s.curve_to((110.0, 160.0), (60.0, 0.0), (150.0, 60.0));
    s.curve_to((230.0, 120.0), (210.0, 10.0), (270.0, 30.0));
    let circle = Circle::new((150.0, 75.0), 55.0).to_path(0.05);
    vec![line, s, circle]
}

#[test]
#[ignore = "writes a picture to look at"]
fn brush_sheet() {
    let Ok(dir) = std::env::var("G23_SHEET") else { return };
    let mut d = Document::new("brushes");
    let page = d.first_page().unwrap();
    let rows = rows();
    for (r, (_, brush, profile)) in rows.iter().enumerate() {
        for (c, path) in shapes().into_iter().enumerate() {
            let network = VectorNetwork::from_path(&path);
            let (x, y) = (c as f64 * CELL_W, r as f64 * CELL_H);
            let id = d.create(page, NodeKind::Vector { network }, "S", x, y, CELL_W, CELL_H).unwrap();
            let n = d.get_mut(id).unwrap();
            n.fills.clear();
            n.strokes = vec![Paint::solid(Color::from_hex("1A1A1A").unwrap())];
            n.stroke.weight = 14.0;
            n.stroke.align = StrokeAlign::Center;
            n.stroke.brush = Some(brush.clone());
            n.stroke.width_profile = profile.clone();
        }
    }
    let opts = Options { background: Some(Color::WHITE), ..Default::default() };
    let (w, h) = ((3.0 * CELL_W) as u32, (rows.len() as f64 * CELL_H) as u32);
    let t = std::time::Instant::now();
    let pix = render_view(&d, page, &View { origin: (0.0, 0.0), scale: 1.0, width: w, height: h }, &opts).unwrap();
    eprintln!("rendered {} rows in {:?}", rows.len(), t.elapsed());
    std::fs::write(format!("{dir}/brushes-100.png"), encode_png(&pix).unwrap()).unwrap();
    for (r, (name, ..)) in rows.iter().enumerate() {
        // 400%: the line's start and the S curve's first bend.
        let view = View { origin: (0.0, r as f64 * CELL_H + 20.0), scale: 4.0, width: 1600, height: 440 };
        let pix = render_view(&d, page, &view, &opts).unwrap();
        std::fs::write(format!("{dir}/brushes-400-{r:02}-{name}.png"), encode_png(&pix).unwrap()).unwrap();
    }
}
