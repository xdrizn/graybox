//! Graybox (G22): Flatten effects (`effect.flatten`, `effect.flattenToVector`): the look kept,
//! made a painting, a picture or a vector, in one undo step.

use figcraft_doc::{EffectKind, NodeId, NodeKind, WindingRule};
use serde_json::{Value, json};

use crate::Session;

fn ex(s: &mut Session, command: &str, params: Value) -> Value {
    s.execute(command, &params).unwrap()
}

fn refused(s: &mut Session, command: &str, params: Value) -> String {
    s.execute(command, &params).unwrap_err().to_string()
}

fn id(v: &Value) -> u64 {
    v["id"].as_u64().unwrap()
}

fn node(s: &Session, id: u64) -> figcraft_doc::Node {
    s.doc().unwrap().node(NodeId(id)).unwrap().clone()
}

fn page_children(s: &Session) -> Vec<u64> {
    let doc = s.doc().unwrap();
    doc.node(s.page().unwrap()).unwrap().children.iter().map(|c| c.0).collect()
}

/// The page's (0, 0)–(400, 300) at `scale`, as RGBA bytes.
fn picture(s: &Session, scale: f64) -> Vec<u8> {
    let doc = s.doc().unwrap();
    let (w, h) = ((400.0 * scale) as u32, (300.0 * scale) as u32);
    let view = figcraft_render::View { origin: (0.0, 0.0), scale, width: w, height: h };
    figcraft_render::render_view(doc, s.page().unwrap(), &view, &figcraft_render::Options::default()).unwrap().data().to_vec()
}

/// The share of pixels of two pictures that differ by more than a few levels in any channel.
fn differ(a: &[u8], b: &[u8]) -> f64 {
    let far = a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(p, q)| p.iter().zip(q.iter()).any(|(x, y)| x.abs_diff(*y) > 40)).count();
    far as f64 / (a.len() / 4) as f64
}

/// A white page with a dark 160 × 100 rectangle at (100, 80) with a Texture (size 4, radius 6)
/// and the `more` effects.
fn textured(more: &[Value]) -> (Session, u64) {
    let mut s = Session::new();
    ex(&mut s, "page.setBackground", json!({"color": "#ffffff"}));
    let r = id(&ex(&mut s, "shape.rectangle", json!({"x": 100, "y": 80, "width": 160, "height": 100, "props": {"fill": "#203040"}})));
    ex(&mut s, "effect.add", json!({"ids": [r], "effect": {"type": "texture", "size": 4, "radius": 6}}));
    for e in more {
        ex(&mut s, "effect.add", json!({"ids": [r], "effect": e}));
    }
    (s, r)
}

#[test]
fn a_textured_rectangle_becomes_a_painting_that_looks_the_same() {
    let (mut s, r) = textured(&[]);
    let before = picture(&s, 1.0);
    let undo = s.undo_depth().0;
    let out = ex(&mut s, "effect.flatten", json!({"ids": [r]}));
    assert_eq!(s.undo_depth().0, undo + 1, "one undo step");
    assert_eq!(out["quality"], json!(4.0));
    let p = out["ids"][0].as_u64().unwrap();
    assert_ne!(p, r);
    assert_eq!(page_children(&s), vec![p], "in its place, the rectangle gone");
    let n = node(&s, p);
    assert!(figcraft_paint::layer::is_paint(&n.plugin_data), "a painting");
    assert!(n.effects.is_empty(), "its effects are in its paint");
    assert_eq!(n.name, "Rectangle");
    let paint = figcraft_paint::PaintLayer::load(&n.plugin_data).unwrap();
    assert!((paint.scale() - 0.25).abs() < 1e-9, "4 pixels a unit");
    let after = picture(&s, 1.0);
    assert!(differ(&before, &after) < 0.01, "{}", differ(&before, &after));
    // The torn edge is in it, past the rectangle's box.
    let b = s.doc().unwrap().world_bounds(NodeId(p)).unwrap();
    assert!(b.x0 < 100.0 && b.y0 < 80.0 && b.x1 > 260.0 && b.y1 > 180.0, "{b:?}");
    assert_eq!(s.selection(), vec![NodeId(p)]);
    assert!(s.undo().unwrap());
    assert_eq!(page_children(&s), vec![r], "undone: the rectangle is back");
    assert_eq!(node(&s, r).effects.len(), 1);
}

#[test]
fn a_picture_keeps_the_look_and_the_backdrop_effects_stay() {
    let (mut s, r) = textured(&[json!({"type": "dropShadow", "radius": 6, "offset": [4, 4]}), json!({"type": "backgroundBlur", "radius": 4})]);
    let before = picture(&s, 1.0);
    let out = ex(&mut s, "effect.flatten", json!({"ids": [r], "to": "picture", "quality": 2}));
    let p = out["ids"][0].as_u64().unwrap();
    let n = node(&s, p);
    assert!(matches!(n.kind, NodeKind::Rectangle));
    assert!(matches!(n.fills.first().map(|f| &f.kind), Some(figcraft_color::PaintKind::Image(_))), "{:?}", n.fills);
    assert_eq!(n.effects.len(), 1, "the background blur stays");
    assert!(matches!(n.effects[0].kind, EffectKind::BackgroundBlur(_)));
    assert!(differ(&before, &picture(&s, 1.0)) < 0.01);
}

#[test]
fn to_vector_the_texture_becomes_the_outline_and_other_effects_stay() {
    let (mut s, r) = textured(&[json!({"type": "dropShadow", "radius": 4, "offset": [3, 3]})]);
    let before = picture(&s, 2.0);
    let out = ex(&mut s, "effect.flattenToVector", json!({"ids": [r]}));
    let v = out["ids"][0].as_u64().unwrap();
    let n = node(&s, v);
    let NodeKind::Vector { network } = &n.kind else { panic!("{:?}", n.kind) };
    assert!(network.regions.iter().all(|r| r.winding == WindingRule::EvenOdd));
    assert!(network.vertices.len() > 40, "a torn outline: {}", network.vertices.len());
    assert!(network.segments.iter().any(|g| g.ta != (0.0, 0.0) || g.tb != (0.0, 0.0)), "smooth curves, not only straight lines");
    assert_eq!(n.effects.len(), 1, "the shadow stays, the texture went into the outline");
    assert!(matches!(n.effects[0].kind, EffectKind::DropShadow(_)));
    assert_eq!(n.fills, node_fills("#203040"));
    assert_eq!(n.name, "Rectangle");
    let after = picture(&s, 2.0);
    assert!(differ(&before, &after) < 0.02, "{}", differ(&before, &after));
    // Through the same command.
    assert!(s.undo().unwrap());
    let out = ex(&mut s, "effect.flatten", json!({"ids": [r], "to": "vector"}));
    assert!(matches!(node(&s, out["ids"][0].as_u64().unwrap()).kind, NodeKind::Vector { .. }));
}

fn node_fills(hex: &str) -> Vec<figcraft_color::Paint> {
    vec![figcraft_color::Paint::solid(figcraft_color::Color::from_hex(hex).unwrap())]
}

#[test]
fn a_fill_and_a_stroke_become_two_vectors_in_a_group_and_a_line_one() {
    let (mut s, r) = textured(&[]);
    ex(&mut s, "node.set", json!({"ids": [r], "props": {"stroke": "#ff0000", "strokeWeight": 4}}));
    let before = picture(&s, 2.0);
    let out = ex(&mut s, "effect.flattenToVector", json!({"ids": [r]}));
    let g = node(&s, out["ids"][0].as_u64().unwrap());
    assert!(matches!(g.kind, NodeKind::Group), "{:?}", g.kind);
    assert_eq!(g.name, "Rectangle");
    let kids: Vec<_> = g.children.iter().map(|c| node(&s, c.0)).collect();
    assert_eq!(kids.iter().map(|k| k.name.as_str()).collect::<Vec<_>>(), vec!["Fill", "Stroke"]);
    assert!(kids.iter().all(|k| matches!(k.kind, NodeKind::Vector { .. }) && k.strokes.is_empty()));
    assert_eq!(kids[1].fills, node_fills("#ff0000"), "the stroke's paint fills its outline");
    assert!(differ(&before, &picture(&s, 2.0)) < 0.03, "{}", differ(&before, &picture(&s, 2.0)));
    // A line: its stroke, one vector.
    let mut s = Session::new();
    let l = id(&ex(&mut s, "shape.line", json!({"x": 50, "y": 100, "width": 200})));
    ex(&mut s, "node.set", json!({"ids": [l], "props": {"strokeWeight": 3}}));
    ex(&mut s, "effect.add", json!({"ids": [l], "effect": {"type": "texture", "size": 4, "radius": 4}}));
    let out = ex(&mut s, "effect.flattenToVector", json!({"ids": [l]}));
    let v = node(&s, out["ids"][0].as_u64().unwrap());
    assert!(matches!(v.kind, NodeKind::Vector { .. }));
    assert!(!v.fills.is_empty() && v.strokes.is_empty());
}

#[test]
fn a_turned_layer_stays_turned_and_looks_the_same() {
    let (mut s, r) = textured(&[]);
    ex(&mut s, "node.set", json!({"ids": [r], "props": {"rotation": 30}}));
    let before = picture(&s, 1.0);
    let out = ex(&mut s, "effect.flatten", json!({"ids": [r], "quality": 2}));
    let p = node(&s, out["ids"][0].as_u64().unwrap());
    let c = p.transform.as_coeffs();
    assert!((c[1].atan2(c[0]).to_degrees().abs() - 30.0).abs() < 0.01, "turned as it was: {c:?}");
    assert!(differ(&before, &picture(&s, 1.0)) < 0.02);
}

#[test]
fn a_large_layer_lowers_the_quality_to_fit_a_painting() {
    let mut s = Session::new();
    let r = id(&ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 0, "width": 3000, "height": 100})));
    ex(&mut s, "effect.add", json!({"ids": [r], "effect": {"type": "texture"}}));
    let out = ex(&mut s, "effect.flatten", json!({"ids": [r], "quality": 8}));
    let q = out["quality"].as_f64().unwrap();
    assert!(q < 1.4 && q > 1.3, "{q}");
}

#[test]
fn refusals_say_why_and_change_nothing() {
    let mut s = Session::new();
    let plain = id(&ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 0, "width": 50, "height": 50})));
    assert!(refused(&mut s, "effect.flatten", json!({"ids": [plain]})).contains("no effects"));
    let f = id(&ex(&mut s, "frame.create", json!({"x": 100, "y": 0, "width": 80, "height": 80})));
    ex(&mut s, "shape.rectangle", json!({"parent": f, "x": 0, "y": 0, "width": 20, "height": 20}));
    ex(&mut s, "effect.add", json!({"ids": [f], "type": "texture"}));
    let undo = s.undo_depth().0;
    assert!(refused(&mut s, "effect.flattenToVector", json!({"ids": [f]})).contains("holds layers"));
    // Both are checked first: the frame refused, the other isn't flattened either.
    ex(&mut s, "effect.add", json!({"ids": [plain], "type": "texture"}));
    let undo2 = s.undo_depth().0;
    assert!(refused(&mut s, "effect.flatten", json!({"ids": [plain, f], "to": "vector"})).contains("holds layers"));
    assert_eq!(s.undo_depth().0, undo2);
    assert!(undo2 > undo);
    assert!(refused(&mut s, "effect.flatten", json!({"ids": [plain], "to": "sculpture"})).contains("`to`"));
    assert!(refused(&mut s, "effect.flatten", json!({"ids": [plain], "quality": "high"})).contains("`quality`"));
    assert!(refused(&mut s, "effect.flatten", json!({"ids": [plain], "quality": -2})).contains("`quality`"));
    // A frame with layers becomes one painting.
    let out = ex(&mut s, "effect.flatten", json!({"ids": [f]}));
    assert!(figcraft_paint::layer::is_paint(&node(&s, out["ids"][0].as_u64().unwrap()).plugin_data));
}

#[test]
fn junk_on_a_textured_layer_never_panics() {
    let junk = [
        json!({"to": [1], "quality": 1e308}),
        json!({"to": "vector", "quality": 1e-308}),
        json!({"to": "picture", "quality": 64}),
        json!({"to": null, "quality": null}),
        json!({"quality": {"x": 1}}),
        json!({"ids": [], "to": "painting"}),
    ];
    for p in junk {
        for cmd in ["effect.flatten", "effect.flattenToVector"] {
            let (mut s, r) = textured(&[json!({"type": "paper"}), json!({"type": "glass"})]);
            let mut p = p.clone();
            if p.get("ids").is_none() {
                p["ids"] = json!([r]);
            }
            let _ = s.execute(cmd, &p);
        }
    }
    // A layer with nothing drawn (a zero-sized rectangle) is refused or flattened, never a panic.
    let mut s = Session::new();
    let r = id(&ex(&mut s, "shape.rectangle", json!({"x": 0, "y": 0, "width": 0.001, "height": 0.001})));
    ex(&mut s, "effect.add", json!({"ids": [r], "type": "texture"}));
    let _ = s.execute("effect.flatten", &json!({"ids": [r]}));
    let _ = s.execute("effect.flattenToVector", &json!({"ids": [r]}));
}

/// Writes a textured rectangle and line before and after Flatten to vector at 100% and 800% to
/// `G22_SHOTS`, to look at.
#[test]
fn dump_pictures_when_asked() {
    let Ok(dir) = std::env::var("G22_SHOTS") else { return };
    let (mut s, r) = textured(&[]);
    ex(&mut s, "node.set", json!({"ids": [r], "props": {"stroke": "#c04020", "strokeWeight": 3}}));
    let save = |s: &Session, name: &str| {
        for scale in [1.0, 8.0] {
            let doc = s.doc().unwrap();
            let (w, h) = ((60.0 * scale) as u32, (40.0 * scale) as u32);
            let view = figcraft_render::View { origin: (85.0, 65.0), scale, width: w, height: h };
            let p = figcraft_render::render_view(doc, s.page().unwrap(), &view, &figcraft_render::Options::default()).unwrap();
            p.save_png(format!("{dir}/flatten-{name}-{}.png", scale * 100.0)).unwrap();
        }
    };
    save(&s, "before");
    ex(&mut s, "effect.flattenToVector", json!({"ids": [r]}));
    save(&s, "vector");
    s.undo().unwrap();
    ex(&mut s, "effect.flatten", json!({"ids": [r], "quality": 2}));
    save(&s, "painting-2x");
}
