//! Graybox (G22): the Paper effect. Patches lighter and darker, more and less opaque, only where
//! the layer paints, the same at every scale, on lines too, drawn by its seed.

use figcraft_color::{Color, Paint};
use figcraft_doc::{Document, Effect, EffectKind, NodeId, NodeKind, Paper, Texture};

use super::*;

/// A mid-grey 200 × 120 rectangle at (20, 20) and a 4-unit line under it, with `fx`.
fn scene(fx: &[EffectKind]) -> (Document, Vec<NodeId>) {
    let mut d = Document::new("paper");
    let p = d.first_page().unwrap();
    let r = d.create(p, NodeKind::Rectangle, "R", 20.0, 20.0, 200.0, 120.0).unwrap();
    let l = d.create(p, NodeKind::Line, "L", 20.0, 160.0, 200.0, 0.0).unwrap();
    let grey = Paint::solid(Color::from_hex("808080").unwrap());
    d.get_mut(r).unwrap().fills = vec![grey.clone()];
    let n = d.get_mut(l).unwrap();
    n.strokes = vec![grey];
    n.stroke.weight = 4.0;
    for id in [r, l] {
        d.get_mut(id).unwrap().effects = fx.iter().map(|k| Effect { kind: k.clone(), visible: true }).collect();
    }
    (d, vec![r, l])
}

/// The page's (0, 0)–(240, 180) at `scale`.
fn shot(d: &Document, ids: &[NodeId], scale: f64) -> Pixmap {
    let (w, h) = ((240.0 * scale) as u32, (180.0 * scale) as u32);
    let mut pix = Pixmap::new(w, h).unwrap();
    render_nodes_into(d, ids, &View { origin: (0.0, 0.0), scale, width: w, height: h }, &mut pix);
    pix
}

fn px(p: &Pixmap, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * p.width() + x) * 4) as usize;
    [p.data()[i], p.data()[i + 1], p.data()[i + 2], p.data()[i + 3]]
}

/// The rectangle's inside, every other pixel.
fn inside(p: &Pixmap) -> Vec<[u8; 4]> {
    (30..130).step_by(2).flat_map(|y| (30..210).step_by(2).map(move |x| (x, y))).map(|(x, y)| px(p, x, y)).collect()
}

fn paper(f: impl FnOnce(&mut Paper)) -> EffectKind {
    let mut p = Paper::default();
    f(&mut p);
    EffectKind::Paper(p)
}

#[test]
fn patches_are_lighter_darker_and_thinner_within_the_range() {
    let (d, ids) = scene(&[paper(|p| (p.opacity_min, p.opacity_max, p.contrast) = (0.4, 0.9, 0.5))]);
    let px = inside(&shot(&d, &ids, 1.0));
    let alphas: Vec<u8> = px.iter().map(|c| c[3]).collect();
    let (lo, hi) = (*alphas.iter().min().unwrap(), *alphas.iter().max().unwrap());
    assert!(lo >= 100 && hi <= 231, "alpha {lo}..{hi} out of 0.4..0.9");
    assert!(hi - lo > 60, "the opacity varies: {lo}..{hi}");
    // Straight colour: lighter and darker than the grey.
    let light = |c: &[u8; 4]| if c[3] == 0 { 0.0 } else { f64::from(c[0]) / f64::from(c[3]) };
    let (dark, bright) = (px.iter().map(light).fold(1.0, f64::min), px.iter().map(light).fold(0.0, f64::max));
    assert!(dark < 0.45 && bright > 0.55, "lightness {dark}..{bright}");
}

#[test]
fn nothing_past_the_layer_and_nothing_when_flat() {
    let (plain, ids) = scene(&[]);
    let (d, _) = scene(&[paper(|_| {})]);
    let (a, b) = (shot(&plain, &ids, 1.0), shot(&d, &ids, 1.0));
    for y in 0..180 {
        for x in 0..240 {
            if px(&a, x, y)[3] == 0 {
                assert_eq!(px(&b, x, y)[3], 0, "({x}, {y})");
            }
        }
    }
    // No contrast, full opacity, no colour variation: the layer as it was.
    let (d, _) = scene(&[paper(|p| (p.contrast, p.opacity_min, p.opacity_max) = (0.0, 1.0, 1.0))]);
    assert_eq!(shot(&d, &ids, 1.0).data(), a.data());
}

#[test]
fn the_same_at_every_scale() {
    let (d, ids) = scene(&[paper(|p| p.scale = 30.0)]);
    let (one, four) = (shot(&d, &ids, 1.0), shot(&d, &ids, 4.0));
    let mut diff = 0.0;
    let mut n = 0.0;
    for y in 30..130 {
        for x in 30..210 {
            let a = f64::from(px(&one, x, y)[3]);
            let b: f64 =
                (0..4).flat_map(|j| (0..4).map(move |i| (i, j))).map(|(i, j)| f64::from(px(&four, x * 4 + i, y * 4 + j)[3])).sum::<f64>() / 16.0;
            diff += (a - b).abs();
            n += 1.0;
        }
    }
    assert!(diff / n < 6.0, "{}", diff / n);
}

#[test]
fn the_seed_draws_other_patches_and_lines_get_them_too() {
    let (a, ids) = scene(&[paper(|p| p.seed = 1)]);
    let (b, _) = scene(&[paper(|p| p.seed = 2)]);
    let (pa, pb) = (shot(&a, &ids, 1.0), shot(&b, &ids, 1.0));
    let other = inside(&pa).iter().zip(inside(&pb)).filter(|(x, y)| x[3].abs_diff(y[3]) > 20).count();
    assert!(other > 500, "{other}");
    let line: Vec<u8> = (22..218).map(|x| px(&pa, x, 160)[3]).collect();
    let (lo, hi) = (*line.iter().min().unwrap(), *line.iter().max().unwrap());
    assert!(hi - lo > 30, "the line's opacity varies: {lo}..{hi}");
}

#[test]
fn colour_variation_tints_a_grey() {
    let (d, ids) = scene(&[paper(|p| (p.color_variation, p.contrast) = (1.0, 0.0))]);
    let tinted = inside(&shot(&d, &ids, 1.0)).iter().filter(|c| c[0].abs_diff(c[2]) > 12 || c[0].abs_diff(c[1]) > 12).count();
    assert!(tinted > 300, "{tinted}");
}

#[test]
fn paper_and_texture_combine() {
    let (d, ids) = scene(&[EffectKind::Texture(Texture::default()), paper(|_| {})]);
    let p = shot(&d, &ids, 1.0);
    // Torn past the edge, and patchy inside.
    assert!((10..18).flat_map(|y| (30..210).map(move |x| (x, y))).any(|(x, y)| px(&p, x, y)[3] > 0));
    let alphas: Vec<u8> = inside(&p).iter().map(|c| c[3]).collect();
    assert!(alphas.iter().max().unwrap() - alphas.iter().min().unwrap() > 40);
}

#[test]
fn hostile_values_do_not_crash() {
    for p in [
        Paper { scale: f64::NAN, contrast: f64::INFINITY, opacity_min: -3.0, opacity_max: 7.0, color_variation: f64::NAN, seed: u32::MAX },
        Paper { scale: 0.0, ..Paper::default() },
        Paper { scale: 1e300, ..Paper::default() },
    ] {
        let (d, ids) = scene(&[EffectKind::Paper(p)]);
        let _ = shot(&d, &ids, 1.0);
    }
}

/// Writes Paper alone and with Texture at 100% and 800% to `G22_SHOTS`, to look at.
#[test]
fn dump_pictures_when_asked() {
    let Ok(dir) = std::env::var("G22_SHOTS") else { return };
    let save = |p: &Pixmap, name: &str| {
        let mut bg = Pixmap::new(p.width(), p.height()).unwrap();
        bg.fill(tiny_skia::Color::WHITE);
        bg.draw_pixmap(0, 0, p.as_ref(), &tiny_skia::PixmapPaint::default(), tiny_skia::Transform::identity(), None);
        std::fs::write(format!("{dir}/{name}.png"), encode_png(&bg).unwrap()).unwrap();
    };
    for (name, fx) in [
        ("paper", vec![paper(|_| {})]),
        ("paper-colour", vec![paper(|p| (p.color_variation, p.contrast) = (0.6, 0.45))]),
        ("paper-texture", vec![EffectKind::Texture(Texture::default()), paper(|_| {})]),
    ] {
        let (d, ids) = scene(&fx);
        save(&shot(&d, &ids, 1.0), &format!("{name}-100"));
        save(&shot(&d, &ids, 4.0), &format!("{name}-400"));
    }
}

#[test]
fn a_large_layer_is_quick() {
    let mut d = Document::new("big");
    let p = d.first_page().unwrap();
    let r = d.create(p, NodeKind::Rectangle, "R", 0.0, 0.0, 4000.0, 3000.0).unwrap();
    let n = d.get_mut(r).unwrap();
    n.fills = vec![Paint::solid(Color::from_hex("c9a873").unwrap())];
    n.effects = vec![Effect { kind: paper(|q| q.color_variation = 0.5), visible: true }];
    let mut pix = Pixmap::new(4000, 3000).unwrap();
    let t = std::time::Instant::now();
    render_nodes_into(&d, &[r], &View { origin: (0.0, 0.0), scale: 1.0, width: 4000, height: 3000 }, &mut pix);
    let ms = t.elapsed().as_millis();
    println!("paper 4000 x 3000: {ms} ms");
    // A debug build beside the whole suite only guards against one that never ends.
    let limit = if cfg!(debug_assertions) { 30_000 } else { 2_000 };
    assert!(ms < limit, "{ms} ms");
}
