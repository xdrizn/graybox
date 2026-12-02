//! Graybox (G22): the organic Texture effect. Smooth at every zoom (no squares), the same edge at
//! every scale, on fills and on lines, clipped or not, and quick on a large layer.

use figcraft_color::{Color, Paint};
use figcraft_doc::{Document, Effect, EffectKind, NodeId, NodeKind, Texture};

use super::*;

/// A page with a dark rectangle, an ellipse and a 3-unit line, each with `fx`.
fn scene(fx: &[EffectKind]) -> (Document, Vec<NodeId>) {
    let mut d = Document::new("organic");
    let p = d.first_page().unwrap();
    let dark = Paint::solid(Color::from_hex("202020").unwrap());
    let r = d.create(p, NodeKind::Rectangle, "R", 10.0, 10.0, 60.0, 40.0).unwrap();
    let e = d.create(p, NodeKind::Ellipse { start: 0.0, sweep: std::f64::consts::TAU, inner: 0.0 }, "E", 76.0, 14.0, 34.0, 34.0).unwrap();
    let l = d.create(p, NodeKind::Line, "L", 10.0, 70.0, 100.0, 0.0).unwrap();
    for id in [r, e] {
        let n = d.get_mut(id).unwrap();
        n.fills = vec![dark.clone()];
    }
    let n = d.get_mut(l).unwrap();
    n.strokes = vec![dark];
    n.stroke.weight = 3.0;
    for id in [r, e, l] {
        d.get_mut(id).unwrap().effects = fx.iter().map(|k| Effect { kind: k.clone(), visible: true }).collect();
    }
    (d, vec![r, e, l])
}

fn texture(size: f64, radius: f64, clip: bool) -> EffectKind {
    EffectKind::Texture(Texture { size, size_y: None, radius, clip_to_shape: clip })
}

/// The page's (0, 0)–(120, 90) at `scale`.
fn shot(d: &Document, ids: &[NodeId], scale: f64) -> Pixmap {
    let (w, h) = ((120.0 * scale) as u32, (90.0 * scale) as u32);
    let mut pix = Pixmap::new(w, h).unwrap();
    render_nodes_into(d, ids, &View { origin: (0.0, 0.0), scale, width: w, height: h }, &mut pix);
    pix
}

fn alpha(p: &Pixmap, x: u32, y: u32) -> u8 {
    p.data()[((y * p.width() + x) * 4 + 3) as usize]
}

/// Mean alpha of the `k` × `k` block of `p` at block (bx, by).
fn block(p: &Pixmap, k: u32, bx: u32, by: u32) -> f64 {
    let mut sum = 0.0;
    for y in by * k..(by + 1) * k {
        for x in bx * k..(bx + 1) * k {
            sum += f64::from(alpha(p, x, y));
        }
    }
    sum / f64::from(k * k)
}

/// Zoomed in 8×, the torn edge is a curve: row after row its place moves, it never runs straight
/// down for long. Upstream's square cells moved whole blocks of pixels, so the edge was straight
/// sides of squares (a cell of size 4 was 64 pixels at 8×).
#[test]
fn zoomed_in_the_edge_is_a_curve_not_squares() {
    for size in [0.5, 2.0, 4.0, 8.0] {
        let (d, ids) = scene(&[texture(size, 4.0, false)]);
        let p = shot(&d, &ids, 8.0);
        // The rectangle's left edge (page x 10 ± 4 → pixels 48..112), rows through its middle.
        let edge = |y: u32| (40..160).find(|&x| alpha(&p, x, y) > 127);
        let (mut run, mut longest, mut moved) = (0, 0, 0);
        let mut last = None;
        for y in 120..360 {
            let x = edge(y);
            if x.is_some() && x == last {
                run += 1;
                longest = longest.max(run);
            } else {
                run = 0;
                moved += 1;
            }
            last = x;
        }
        assert!(longest < 24, "size {size}: the edge runs straight for {longest} pixels");
        assert!(moved > 60, "size {size}: the edge moved {moved} times in 240 rows");
    }
}

/// The edge is the same at every scale: drawn at 8× and averaged back down, it is the 1× edge.
#[test]
fn the_edge_is_the_same_at_every_scale() {
    let (d, ids) = scene(&[texture(4.0, 4.0, false)]);
    let one = shot(&d, &ids, 1.0);
    let eight = shot(&d, &ids, 8.0);
    let (mut diff, mut n) = (0.0, 0.0);
    for by in 0..90 {
        for bx in 0..120 {
            let a = f64::from(alpha(&one, bx, by));
            let b = block(&eight, 8, bx, by);
            if a > 0.0 || b > 0.0 {
                diff += (a - b).abs();
                n += 1.0;
            }
        }
    }
    let mean = diff / n;
    assert!(mean < 20.0, "mean alpha difference {mean}");
}

/// Lines get the texture too: a 3-unit line comes out wobbly and broken in places, and its
/// texture reaches past it.
#[test]
fn a_line_is_textured() {
    let (plain, ids) = scene(&[]);
    let (d, _) = scene(&[texture(4.0, 4.0, false)]);
    let (a, b) = (shot(&plain, &ids, 4.0), shot(&d, &ids, 4.0));
    // The line's band: y 66..74 units.
    let changed = (264..296).flat_map(|y| (60..420).map(move |x| (x, y))).filter(|&(x, y)| alpha(&a, x, y).abs_diff(alpha(&b, x, y)) > 64).count();
    assert!(changed > 500, "{changed}");
    let past = (240..262).flat_map(|y| (60..420).map(move |x| (x, y))).filter(|&(x, y)| alpha(&b, x, y) > 0).count();
    assert!(past > 0, "nothing past the line");
}

/// Clipped to the shape, the texture only eats into the layer: nothing past its own pixels.
#[test]
fn clipped_the_texture_stays_inside() {
    let (plain, ids) = scene(&[]);
    let (d, _) = scene(&[texture(4.0, 6.0, true)]);
    let (a, b) = (shot(&plain, &ids, 2.0), shot(&d, &ids, 2.0));
    let mut ate = 0;
    for y in 0..180 {
        for x in 0..240 {
            assert!(alpha(&b, x, y) <= alpha(&a, x, y), "({x}, {y}) past the shape");
            if u16::from(alpha(&b, x, y)) + 64 < u16::from(alpha(&a, x, y)) {
                ate += 1;
            }
        }
    }
    assert!(ate > 100, "{ate}");
}

/// A large layer (4000 × 3000 pixels) textures quickly: tiles that can't change are skipped.
#[test]
fn a_large_layer_is_quick() {
    let mut d = Document::new("big");
    let p = d.first_page().unwrap();
    let r = d.create(p, NodeKind::Rectangle, "R", 0.0, 0.0, 4000.0, 3000.0).unwrap();
    let n = d.get_mut(r).unwrap();
    n.fills = vec![Paint::solid(Color::BLACK)];
    n.effects = vec![Effect { kind: texture(4.0, 8.0, false), visible: true }];
    let mut pix = Pixmap::new(4100, 3100).unwrap();
    let t = std::time::Instant::now();
    render_nodes_into(&d, &[r], &View { origin: (-50.0, -50.0), scale: 1.0, width: 4100, height: 3100 }, &mut pix);
    let ms = t.elapsed().as_millis();
    println!("texture 4000 x 3000: {ms} ms");
    // A debug build beside the whole test suite takes seconds (6.6 s seen): here it only guards
    // against a texture that never ends. A release build must be quick.
    let limit = if cfg!(debug_assertions) { 30_000 } else { 2_000 };
    assert!(ms < limit, "{ms} ms");
}

/// Writes the scene at 100% and 800% (plain and textured) to `G22_SHOTS`, to look at.
#[test]
fn dump_pictures_when_asked() {
    let Ok(dir) = std::env::var("G22_SHOTS") else { return };
    let save = |p: &Pixmap, name: &str| {
        // Over white, as the canvas shows it.
        let mut bg = Pixmap::new(p.width(), p.height()).unwrap();
        bg.fill(tiny_skia::Color::WHITE);
        bg.draw_pixmap(0, 0, p.as_ref(), &tiny_skia::PixmapPaint::default(), tiny_skia::Transform::identity(), None);
        std::fs::write(format!("{dir}/{name}.png"), encode_png(&bg).unwrap()).unwrap();
    };
    for (name, fx) in [
        ("plain", vec![]),
        ("texture-4-4", vec![texture(4.0, 4.0, false)]),
        ("texture-0.5-4", vec![texture(0.5, 4.0, false)]),
        ("texture-2-8-clip", vec![texture(2.0, 8.0, true)]),
        ("texture-8-6", vec![texture(8.0, 6.0, false)]),
    ] {
        let (d, ids) = scene(&fx);
        save(&shot(&d, &ids, 1.0), &format!("{name}-100"));
        save(&shot(&d, &ids, 8.0), &format!("{name}-800"));
    }
}
