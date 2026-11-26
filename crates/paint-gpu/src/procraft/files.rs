//! Brush files of other painting apps turned into brushes of ProCraft's engine: a brush file's
//! own (`.brush`, `.brushset`: [`brush_from`]) and a Photoshop preset's (`.abr`: [`abr_brush`]). A
//! brush's shape and grain images go with it; an image a file only names (one that came with the
//! app that made it) is stood in for by the nearest of ProCraft's own, drawn in code.
//
// Copied from ProCraft (https://github.com/artcraft-android/procraft), `crates/core/src/brush_files.rs`, at commit
// cab1062d358e5628650ea581151c2f0e0e858a1c.
// Copyright (c) 2026 ArtCraft Team and the ProCraft contributors. MIT OR Apache-2.0.
// Unchanged but for this header, the `use` lines, what Graybox does not call being left out,
// `abr_brush` made visible to the crate and two `allow(dead_code)` (said where they are).
// Graybox depends on `procraft-engine` and `procraft-gpu` as they are; these functions live in
// `procraft-core`, whose other dependencies (UniFFI, wasmi, cosmic-text) Graybox does not want, so
// they are carried here. Keep them as they are: a ProCraft update copies them again.

use procraft_engine::brush::{Author, Brush, FULL_GRAIN_MOST, FullGrain, GrainFile, MaterialSource, ShapeFile, Source, StockImage, StockImages};
use procraft_engine::brushfile::{self, BrushFile, Pick, StandIn, Texture};
use procraft_engine::curve::Curve;
use procraft_engine::stroke::LEAST_ROUNDNESS;
use procraft_engine::textures::{self, TEXTURE_SIZE, grain, shape};

use super::stand_ins::{drawn_grain, drawn_shape};

/// How far (in its own diameters) a dual brush's tip may be thrown before it is sprayed: our
/// jitter throws a stamp a little over two.
const ABR_SPRAYED_FROM: f32 = 2.0;

/// The spacing a Photoshop tip has that doesn't say (its own default), a share of its diameter.
const ABR_DEFAULT_SPACING: f32 = 0.25;

/// The share of full under which a preview's stroke is faint (see [`preview_look`]): measured,
/// a brush on a dark speckled grain draws its preview at 0.26 on average, those on lighter grains
/// at 0.40 and up (soft brushes with no grain at all at 0.65).
const FAINT_PREVIEW: f32 = 0.35;

/// How even a preview's middle is, its mean over its 95th percentile, at and above which the
/// grain is taken as about white: the stock brushes' previews this even are mostly on grains of
/// 0.84-0.91 (ink and cloud textures), those less even on 0.06-0.84.
const EVEN_PREVIEW: f32 = 0.95;

/// The share of full at and above which a preview is wholly opaque (drawn as a flat stamp), which
/// says nothing of its grain.
const OPAQUE_PREVIEW: f32 = 0.99;

/// The most a brush file's picture may decode to (8192 × 8192 in colour), bytes.
const MOST_PNG_BYTES: usize = 256 << 20;

/// A Photoshop preset's most size (as brush files keep it) for each pixel of its tip: 3.28% of
/// the scale a pixel, as 35 presets of a real file come in elsewhere (8 px reading 26%, 442 px
/// 1448%).
const ABR_SIZE_PER_PIXEL: f32 = 0.03277;

/// How much closer a Photoshop preset's stamps come than its spacing says, in pixels of its tip.
const ABR_SPACING_LESS_PX: f32 = 0.5;

/// A brush from a brush file: the studio's controls on a fresh brush, its images found or stood in
/// for.
/// A Photoshop tip fitted into a shape's square, centred on black: each pixel the average of the
/// tip's pixels it covers, or (drawn up) between the four nearest, so a small tip made large is
/// smooth, as other apps draw it, not in blocks.
fn fitted(t: &procraft_engine::abr::AbrTip) -> Vec<u8> {
    fitted_at(t, TEXTURE_SIZE)
}

/// `t` fitted into a square `n` pixels a side, as [`fitted`] fits it.
pub(crate) fn fitted_at(t: &procraft_engine::abr::AbrTip, n: usize) -> Vec<u8> {
    let (w, h) = (t.width as usize, t.height as usize);
    let mut out = vec![0u8; n * n];
    if w == 0 || h == 0 {
        return out;
    }
    let scale = n as f32 / w.max(h) as f32;
    let (tw, th) =
        (((w as f32 * scale).round() as usize).clamp(1, n), ((h as f32 * scale).round() as usize).clamp(1, n));
    let (ox, oy) = ((n - tw) / 2, (n - th) / 2);
    if scale > 1.0 {
        // drawn up: each pixel between the tip's four nearest (its edge carried on past it)
        let get = |x: usize, y: usize| f32::from(t.pixels.get(y.min(h - 1) * w + x.min(w - 1)).copied().unwrap_or(0));
        let place = |i: usize| {
            let u = ((i as f32 + 0.5) / scale - 0.5).max(0.0);
            (u.floor() as usize, u.fract())
        };
        for y in 0..th {
            let (y0, fy) = place(y);
            for x in 0..tw {
                let (x0, fx) = place(x);
                let top = get(x0, y0) * (1.0 - fx) + get(x0 + 1, y0) * fx;
                let bottom = get(x0, y0 + 1) * (1.0 - fx) + get(x0 + 1, y0 + 1) * fx;
                if let Some(v) = out.get_mut((oy + y) * n + ox + x) {
                    *v = (top * (1.0 - fy) + bottom * fy).round() as u8;
                }
            }
        }
        return out;
    }
    let span = |i: usize, most: usize| {
        let from = ((i as f32 / scale) as usize).min(most - 1);
        (from, (((i + 1) as f32 / scale).ceil() as usize).clamp(from + 1, most))
    };
    for y in 0..th {
        let (y0, y1) = span(y, h);
        for x in 0..tw {
            let (x0, x1) = span(x, w);
            let mut sum = 0u32;
            for sy in y0..y1 {
                let row = t.pixels.get(sy * w + x0..sy * w + x1).unwrap_or_default();
                sum += row.iter().map(|&v| u32::from(v)).sum::<u32>();
            }
            let count = ((y1 - y0) * (x1 - x0)).max(1) as u32;
            if let Some(v) = out.get_mut((oy + y) * n + ox + x) {
                *v = (sum / count) as u8;
            }
        }
    }
    out
}

/// A sprayed tip's picture: one particle of `share` of its width in its middle, the tip's picture
/// (or, round, a disc of the tip's hardness) made that small, flattened by its roundness (top to
/// bottom if `flattened.1`, else side to side) and turned by its `angle`. Each pixel is the mean
/// of 16 places in it, so a particle a few pixels across keeps its ink.
fn spray_tip(
    particle: Option<&procraft_engine::abr::AbrTip>,
    hardness: f32,
    flattened: (f32, bool),
    angle: f32,
    share: f32,
) -> procraft_engine::abr::AbrTip {
    const PLACES: usize = 4;
    let n = TEXTURE_SIZE;
    let side = (n as f32 * share.clamp(0.0, 1.0)).max(1.0);
    let middle = n as f32 / 2.0;
    let roundness = flattened.0.clamp(0.01, 1.0);
    let (wide, tall) = if flattened.1 { (1.0, roundness) } else { (roundness, 1.0) };
    let fitted = particle.map(fitted);
    // the particle at (x, y), each -0.5 to 0.5 across it: the picture between its pixels, or the disc
    let soft = (0.5 * (1.0 - hardness.clamp(0.0, 1.0))).max(0.75 / side);
    let at = |x: f32, y: f32| -> f32 {
        if x.abs() > 0.5 || y.abs() > 0.5 {
            return 0.0;
        }
        match &fitted {
            Some(pixels) => {
                let (u, v) = ((x + 0.5) * n as f32 - 0.5, (y + 0.5) * n as f32 - 0.5);
                let (x0, y0) = (u.floor(), v.floor());
                let (fx, fy) = (u - x0, v - y0);
                let get = |i: f32, j: f32| {
                    if i < 0.0 || j < 0.0 || i >= n as f32 || j >= n as f32 {
                        0.0
                    } else {
                        f32::from(pixels.get(j as usize * n + i as usize).copied().unwrap_or(0)) / 255.0
                    }
                };
                let top = get(x0, y0) * (1.0 - fx) + get(x0 + 1.0, y0) * fx;
                let bottom = get(x0, y0 + 1.0) * (1.0 - fx) + get(x0 + 1.0, y0 + 1.0) * fx;
                top * (1.0 - fy) + bottom * fy
            }
            None => ((0.5 - x.hypot(y)) / soft + 0.5).clamp(0.0, 1.0),
        }
    };
    let (cos, sin) = (angle.cos(), angle.sin());
    let pixels = (0..n * n)
        .map(|i| {
            let (px, py) = ((i % n) as f32 - middle, (i / n) as f32 - middle);
            // nothing past the particle's reach
            if px.hypot(py) > side * 0.75 + 2.0 {
                return 0;
            }
            let mut sum = 0.0;
            for k in 0..PLACES * PLACES {
                let (dx, dy) =
                    (((k % PLACES) as f32 + 0.5) / PLACES as f32, ((k / PLACES) as f32 + 0.5) / PLACES as f32);
                let (x, y) = (px + dx, py + dy);
                // back through the turn, then the flattening, into the particle's own square
                let (lx, ly) = (x * cos + y * sin, -x * sin + y * cos);
                sum += at(lx / (side * wide), ly / (side * tall));
            }
            (sum / (PLACES * PLACES) as f32 * 255.0).round() as u8
        })
        .collect();
    procraft_engine::abr::AbrTip { name: String::new(), spacing: None, width: n as u32, height: n as u32, pixels }
}

/// Our jitter's control that throws a stamp of `b` at most `amount` of its diameters away: our
/// jitter throws a stamp up to its control to the power 2.2 times the scale, of half its diagonal
/// (for a round stamp a little over 0.7 of its diameter).
fn jitter_control(b: &Brush, amount: f32) -> f32 {
    use procraft_engine::stroke::JITTER_FILE_SCALE;
    let reach = 0.5 * (1.0 + b.shape.roundness * b.shape.roundness).sqrt();
    (amount / reach / JITTER_FILE_SCALE).powf(1.0 / 2.2).clamp(0.0, 1.0)
}

/// Gives `b` another app's texture as its grain, paper the stroke paints through: the first of
/// `pngs` that lets paint through anywhere (one may be blank), dark letting it through if
/// `inverted`, showing `depth` strongly, tiled at the picture's own size times `scale`. Nothing if
/// none of them will do.
fn paper(b: &mut Brush, pngs: &[Vec<u8>], inverted: bool, depth: f32, scale: f32) {
    let found = pngs.iter().find_map(|png| {
        let source = gray_texture(png, inverted).filter(|s| s.pixels.iter().any(|&v| v > 0))?;
        Some((source, decode_picture(png)?.0))
    });
    if let Some((source, width)) = found {
        b.grain.image = None;
        b.grain.source = Some(source);
        b.grain.depth = depth.clamp(0.0, 1.0);
        b.set_setting("grain_scale", width as f32 * scale / procraft_engine::studio::MAX_GRAIN_SCALE);
    }
}

/// A brush of a Photoshop preset: its tip as [`abr_shape`] makes it, untapered and without
/// StreamLine, glazed uniformly at its tool's flow and opacity; its size from its tip's pixels;
/// its shape dynamics, scattering, texture (as its grain), transfer and colour dynamics, and its
/// dual brush (as a dual brush's second).
pub(crate) fn abr_brush(a: &procraft_engine::abr::AbrBrush) -> Brush {
    use procraft_engine::abr::{ANGLE_BY_DIRECTION, BY_PRESSURE};
    let mut b = abr_shape(a);
    let d = a.dynamics;
    if d.tip && d.angle_control == ANGLE_BY_DIRECTION {
        b.shape.follow = 1.0;
    }
    let flow = d.tool_flow.unwrap_or(1.0);
    // as a preset comes in elsewhere: no taper, no StreamLine, glazed uniformly at its tool's flow
    for (key, value) in [
        ("pen_taper_size", 0.0),
        ("pen_taper_opacity", 0.0),
        ("touch_taper_size", 0.0),
        ("touch_taper_opacity", 0.0),
        ("streamline", 0.0),
        ("rendering_mode", 1.0),
        ("flow", flow),
    ] {
        b.set_setting(key, value);
    }
    if let Some(opacity) = d.tool_opacity {
        b.max_opacity = opacity;
        b.min_opacity = b.min_opacity.min(opacity);
    }
    if let Some(mode) = a.blend.as_deref().and_then(tool_blend) {
        b.set_setting("blend_mode", mode as f32);
    }
    if let Some(t) = &a.texture {
        abr_paper(&mut b, t);
    }
    // (its noise has the grain only where its texture hasn't it)
    if a.noise && b.grain.source.is_none() {
        abr_noise(&mut b);
    }
    // its most size from its tip's pixels, the least 1%
    if let Some(px) = abr_pixels(a) {
        procraft_engine::brushfile::set_sizes(&mut b, px * ABR_SIZE_PER_PIXEL, Some(0.01));
    }
    // the shape dynamics: pressure or tilt (controls 2, 3) on the size, half of what it lets go
    // of; tilt to the full; its size jitter
    let sized = d.tip && matches!(d.size_control, 2 | 3);
    b.set_setting("pressure_size", if sized { (1.0 - d.min_diameter) / 2.0 } else { 0.0 });
    b.set_setting("tilt_size", if d.tip && d.size_control == 3 { 1.0 } else { 0.0 });
    b.set_setting("jitter_size", if d.tip { d.size_jitter } else { 0.0 });
    if d.tip {
        // each stamp turned at random as far as its angle jitter (a share of a whole turn, as ours
        // is of half a turn either way), flattened at random or by pressure down to its least
        // roundness, and mirrored at random
        b.shape.scatter = d.angle_jitter.clamp(0.0, 1.0);
        let flattened = d.roundness_jitter.min(1.0 - d.min_roundness).max(0.0);
        if flattened > 0.0 {
            b.set_setting("roundness_jitter_y", flattened);
        }
        if d.roundness_control == BY_PRESSURE {
            b.set_setting("pressure_roundness", 1.0 - d.min_roundness);
        }
        for (key, on) in [("flip_x", d.flip_x), ("flip_y", d.flip_y)] {
            if on {
                b.set_setting(key, 1.0);
            }
        }
    }
    // the paint dynamics, pressure's (control 2): the opacity down to its least, the flow from the
    // tool's down to its least; the jitter of either as the opacity's. The stylus page's opacity
    // is kept as "pressure_flow", its flow as "pressure_opacity".
    let pressed = |control: i32| d.paint && control == BY_PRESSURE;
    b.set_setting("pressure_flow", if pressed(d.opacity_control) { 1.0 - d.opacity_min } else { 0.0 });
    b.set_setting("pressure_opacity", if pressed(d.flow_control) { flow * (1.0 - d.flow_min) } else { 0.0 });
    b.set_setting("jitter_opacity", if d.paint { d.flow_jitter.max(d.opacity_jitter) } else { 0.0 });
    if let Some(s) = &a.scatter {
        abr_scatter(&mut b, s, s.amount / 2.0, 1);
    }
    // its colour changed at random, each stamp or each stroke: the brightness either way
    if let Some(c) = &a.color {
        let keys = if c.per_tip {
            ["stamp_hue", "stamp_saturation", "stamp_lightness", "stamp_darkness", "stamp_secondary"]
        } else {
            ["stroke_hue", "stroke_saturation", "stroke_lightness", "stroke_darkness", "stroke_secondary"]
        };
        let half = c.brightness / 2.0;
        for (key, amount) in keys.into_iter().zip([c.hue, c.saturation, half, half, c.background]) {
            if amount > 0.0 {
                b.set_setting(key, amount);
            }
        }
    }
    if let Some(dual) = &a.dual {
        abr_dual(&mut b, a, dual);
    }
    b
}

/// A brush of a Photoshop preset's tip (or a dual brush's): its sampled tip, mirrored as it says,
/// or round with its hardness; its roundness, spacing and angle.
fn abr_shape(a: &procraft_engine::abr::AbrBrush) -> Brush {
    let mut b = match &a.tip {
        Some(t) if a.flipped.0 || a.flipped.1 => tip_brush(&mirrored(t, a.flipped)),
        Some(t) => tip_brush(t),
        None => {
            let mut b = Brush { name: a.name.clone(), ..Brush::round_pen() };
            if let Some(h) = a.hardness {
                b.hardness = h;
            }
            b
        }
    };
    // no thinner than the app's least (its stamps are drawn no thinner), so that it is the
    // same read back from our own file
    if let Some(r) = a.roundness {
        b.shape.roundness = r.clamp(LEAST_ROUNDNESS, 1.0);
    }
    if let Some(spacing) = a.spacing {
        // half a pixel less, as a share of the tip's diameter: a small tip's stamps come closer,
        // and a spacing of under half a pixel is none
        let less = a.diameter.filter(|d| *d > 0.0).map_or(0.0, |d| ABR_SPACING_LESS_PX / d);
        b.spacing = Brush::spacing_within_reach((spacing - less).max(0.0));
    }
    // Photoshop turns the other way (its 129 degrees are -129 here)
    b.shape.rotation = -a.angle;
    b
}

/// A Photoshop tip mirrored side to side (`flipped.0`) and top to bottom (`flipped.1`).
fn mirrored(t: &procraft_engine::abr::AbrTip, (across, down): (bool, bool)) -> procraft_engine::abr::AbrTip {
    let (w, h) = (t.width as usize, t.height as usize);
    let pixels = (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            let (x, y) = (if across { w - 1 - x } else { x }, if down { h - 1 - y } else { y });
            t.pixels.get(y * w + x).copied().unwrap_or(0)
        })
        .collect();
    procraft_engine::abr::AbrTip { pixels, ..t.clone() }
}

/// A Photoshop preset's size in its own pixels: a computed tip's diameter, a sampled one's no
/// taller than its picture.
fn abr_pixels(a: &procraft_engine::abr::AbrBrush) -> Option<f32> {
    match (&a.tip, a.diameter) {
        (None, d) => d,
        (Some(t), d) => Some(d.map_or(t.height as f32, |d| d.min(t.height as f32))),
    }
}

/// Gives `b` a Photoshop preset's scattering: each stamp thrown across the stroke (and along it,
/// on both axes) as far as `reach` of its diameters either way (a preset's own tip half its
/// amount), as far as the pressure lets it if the pressure controls it; as many stamps a step as
/// its count (times `per_step`), fewer at random by its count jitter, and fewer with less pressure
/// if the pressure controls the count.
fn abr_scatter(b: &mut Brush, s: &procraft_engine::abr::AbrScatter, reach: f32, per_step: u32) {
    use procraft_engine::abr::BY_PRESSURE;
    use procraft_engine::brush::PressureCurve;
    use procraft_engine::geom::Vec2;
    let rising = || Some(Curve::new(&[Vec2::new(0.0, 0.0), Vec2::new(1.0, 1.0)]));
    let control = jitter_control(b, reach);
    for (on, key, by) in [
        (true, "jitter_lateral", PressureCurve::LateralJitter),
        (s.both_axes, "jitter_linear", PressureCurve::LinearJitter),
    ] {
        if on && control > 0.0 {
            b.set_setting(key, control);
            if s.control == BY_PRESSURE {
                b.pressure_curves.set(by, rising());
            }
        }
    }
    b.shape.count = s.count.saturating_mul(per_step).clamp(1, procraft_engine::studio::MAX_COUNT);
    if b.shape.count > 1 {
        if s.count_jitter > 0.0 {
            b.set_setting("count_jitter", s.count_jitter);
        }
        if s.count_control == BY_PRESSURE {
            b.pressure_curves.set(PressureCurve::Count, rising());
        }
    }
}

/// Gives `b` a Photoshop preset's texture as its grain, fixed to the canvas: the pattern (light
/// letting paint through, dark if it is inverted) tiled at its own size times its scale, made
/// lighter (before it is inverted) and of more contrast as it says, combined with each stamp as
/// it is laid if the preset textures each tip, else with the stroke as a whole, by the nearest of
/// the modes to the preset's. Textured stamp by stamp, the heights come in as our heights, as deep
/// as their depth raises a stamp (see [`KritaHeight`]: Photoshop's own are the forms that one
/// names after it), and the depth varies from its least by the pressure (or the pen's lean) as the
/// preset says, and at random by its depth jitter. Over the stroke as a whole the depth is how
/// much of the texture shows (none at 0%, the pattern's dark taking all the paint at 100%), so a
/// height is multiplied: as a height a shallow one would leave no paint at all.
fn abr_paper(b: &mut Brush, t: &procraft_engine::abr::AbrTexture) {
    use procraft_engine::abr::{BY_PRESSURE, BY_TILT};
    use procraft_engine::brush::PressureCurve;
    use procraft_engine::document::BlendMode;
    use procraft_engine::geom::Vec2;
    let png = sized_gray_png(t.width, t.height, &t.pixels);
    let depth = t.depth.unwrap_or(1.0);
    paper(b, &[png], t.invert, depth, t.scale.unwrap_or(1.0));
    if b.grain.source.is_none() {
        return;
    }
    let heights = matches!(t.blend.as_deref(), Some("Hght" | "linearHeight"));
    let height = match t.blend.as_deref() {
        Some("Hght") if t.each_tip => Some(KritaHeight::PhotoshopHeight { linear: false }),
        Some("linearHeight") if t.each_tip => Some(KritaHeight::PhotoshopHeight { linear: true }),
        _ => None,
    };
    let mode = match height {
        Some(h) => h.mode(),
        None if heights => BlendMode::Multiply.id(),
        None => t.blend.as_deref().and_then(texture_blend).unwrap_or(BlendMode::Multiply.id()),
    };
    let deep = |strength: f32| match height {
        Some(h) => (h.raise(strength) / 12.0).clamp(0.0, 1.0),
        None => strength.clamp(0.0, 1.0),
    };
    b.grain.depth = deep(depth);
    // the pattern is made lighter before it is inverted: ours is lightened after, so an inverted
    // one is darkened as far
    let lighter = (t.brightness as f32 / 255.0).clamp(-1.0, 1.0) * if t.invert { -1.0 } else { 1.0 };
    for (key, value) in [
        ("grain_behavior", 1.0),
        ("grain_blend", mode as f32),
        ("grain_brightness", lighter),
        ("grain_contrast", (t.contrast as f32 / 100.0).clamp(-1.0, 1.0)),
    ] {
        b.set_setting(key, value);
    }
    if !t.each_tip {
        return;
    }
    b.set_setting("grain_each_stamp", 1.0);
    let least = deep(t.min_depth.unwrap_or(0.0).min(depth));
    match t.depth_control {
        BY_PRESSURE => {
            b.set_setting("grain_depth_min", least);
            b.pressure_curves
                .set(PressureCurve::GrainDepth, Some(Curve::new(&[Vec2::new(0.0, 0.0), Vec2::new(1.0, 1.0)])));
        }
        BY_TILT => {
            b.set_setting("grain_depth_min", least);
            b.set_setting("grain_depth_tilt", 1.0);
        }
        _ => {}
    }
    if t.depth_jitter > 0.0 {
        b.set_setting("grain_depth_jitter", t.depth_jitter);
    }
}

/// Gives `b` a Photoshop preset's noise, which speckles a tip's soft parts: a grain of white noise
/// fixed to the canvas, a pixel a texel, going on each stamp as a height raising a stamp twice
/// over, so a stamp's full parts stay whole and a half covered pixel is covered or not at random.
fn abr_noise(b: &mut Brush) {
    use procraft_engine::brush::GRAIN_HEIGHT;
    let mut seed = 0x2545_F491_4F6C_DD1D_u64;
    let pixels = (0..TEXTURE_SIZE * TEXTURE_SIZE)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 56) as u8
        })
        .collect();
    b.grain.image = None;
    b.grain.source = Source::new(pixels);
    b.grain.depth = 2.0 / 12.0;
    for (key, value) in [
        ("grain_behavior", 1.0),
        ("grain_each_stamp", 1.0),
        ("grain_blend", GRAIN_HEIGHT as f32),
        ("grain_scale", TEXTURE_SIZE as f32 / procraft_engine::studio::MAX_GRAIN_SCALE),
        ("grain_filtering", 0.0),
    ] {
        b.set_setting(key, value);
    }
}

/// Gives `b` a Photoshop preset's dual brush as its second: the second tip's own shape, spacing
/// and random mirroring (its "Flip") at its size for each of the first's, its stroke combined with
/// the first's by the nearest of the dual modes to the preset's. Its scatter goes by the first
/// tip's size: a dual brush's tip a fraction of the first's (grit across a dry brush, say) is
/// thrown across all of the first's stroke. Thrown farther than our jitter throws a stamp of its
/// own size, it is sprayed (see [`abr_spray`]).
fn abr_dual(b: &mut Brush, a: &procraft_engine::abr::AbrBrush, dual: &procraft_engine::abr::AbrBrush) {
    let main_px = abr_pixels(a).filter(|p| *p > 0.0).unwrap_or(1.0);
    let dual_px = abr_pixels(dual).filter(|p| *p > 0.0).unwrap_or(main_px);
    // how far its stamps are thrown either way, pixels; sprayed, no farther than a stamp (of a
    // picture) as big as a brush may be holds (the first's most size is its own pixels)
    let thrown = dual.scatter.map_or(0.0, |s| s.amount / 2.0 * main_px);
    let most = procraft_engine::studio::MOST_SIZE * procraft_engine::brushfile::PIXELS_PER_SIZE;
    let widest = main_px * most / b.max_size.max(1e-3);
    let sprayed = (2.0 * thrown + dual_px).min(widest);
    let plain = procraft_engine::abr::AbrBrush { scatter: None, ..dual.clone() };
    let (mut second, stamp_px, per_step, thrown) = if (sprayed - dual_px) / 2.0 <= ABR_SPRAYED_FROM * dual_px {
        (abr_brush(&plain), dual_px, 1, thrown)
    } else {
        let (second, per_step) = abr_spray(&plain, dual_px, sprayed);
        (second, sprayed, per_step, (sprayed - dual_px) / 2.0)
    };
    if let Some(s) = &dual.scatter {
        abr_scatter(&mut second, s, thrown / stamp_px, per_step);
    }
    if dual.dynamics.flip_x {
        second.set_setting("flip_x", 1.0);
    }
    let ratio = stamp_px / main_px;
    second.max_size = (b.max_size * ratio).clamp(0.5, (second.most_size() * second.size_unit()).max(0.5));
    second.min_size = (b.min_size * ratio).min(second.max_size);
    b.secondary = Some(Box::new(second));
    let mode = a.dual_mode.as_deref().and_then(texture_blend).unwrap_or_else(|| {
        log::warn!("Photoshop preset \"{}\": dual brush mode {:?} combines as multiply", a.name, a.dual_mode);
        procraft_engine::document::BlendMode::Multiply.id()
    });
    b.set_setting("dual_blend", mode as f32);
}

/// A Photoshop dual brush's tip, `dual_px` pixels across, as a spray `stamp_px` across: a stamp as
/// wide as the reach the tip is thrown across holding it in its middle (see [`spray_tip`]), laying
/// as many of the tip along the stroke as its own spacing does. A stamp so large keeps a roomy
/// spacing (see [`procraft_engine::studio::ROOMY_SPACING`]): where the tip's own steps are closer,
/// more of it are laid at each step. With how many stamps a step lays for each one the tip does.
fn abr_spray(dual: &procraft_engine::abr::AbrBrush, dual_px: f32, stamp_px: f32) -> (Brush, u32) {
    use procraft_engine::abr::{AbrBrush, AbrTip};
    let particle = dual.tip.as_ref().map(|t| mirrored(t, dual.flipped));
    let tip = spray_tip(particle.as_ref(), dual.hardness.unwrap_or(1.0), (1.0, false), 0.0, dual_px / stamp_px);
    let sprayed = AbrBrush {
        tip: Some(AbrTip { name: dual.name.clone(), ..tip }),
        flipped: (false, false),
        hardness: None,
        spacing: None,
        diameter: Some(stamp_px),
        ..dual.clone()
    };
    let mut b = abr_brush(&sprayed);
    // the tip's own steps (half a pixel less, as its spacing comes in), and the stamp's
    let step = (dual.spacing.unwrap_or(ABR_DEFAULT_SPACING) * dual_px - ABR_SPACING_LESS_PX).max(0.1);
    let spacing = (step / stamp_px).max(procraft_engine::studio::ROOMY_SPACING);
    b.spacing = Brush::spacing_within_reach(spacing);
    let per_step = (b.spacing * stamp_px / step).round().clamp(1.0, procraft_engine::studio::MAX_COUNT as f32);
    (b, per_step as u32)
}

/// The grain blend mode of a Photoshop texture's or dual brush's mode (its four-letter name), if
/// we have it.
fn texture_blend(name: &str) -> Option<u32> {
    use procraft_engine::document::BlendMode;
    Some(match name {
        "Mltp" => BlendMode::Multiply.id(),
        "Sbtr" => BlendMode::Subtract.id(),
        "Drkn" => BlendMode::Darken.id(),
        "Ovrl" => BlendMode::Overlay.id(),
        "CDdg" => BlendMode::ColorDodge.id(),
        "CBrn" => BlendMode::ColorBurn.id(),
        "linearBurn" => BlendMode::LinearBurn.id(),
        "hardMix" => BlendMode::HardMix.id(),
        "Hght" => procraft_engine::brush::GRAIN_HEIGHT,
        "linearHeight" => procraft_engine::brush::GRAIN_LINEAR_HEIGHT,
        _ => return None,
    })
}

/// The blend mode of a Photoshop tool's mode (its four-letter name), for those we have but Normal.
fn tool_blend(name: &str) -> Option<u32> {
    use procraft_engine::document::BlendMode;
    Some(match name {
        "Mltp" => BlendMode::Multiply.id(),
        "Drkn" => BlendMode::Darken.id(),
        "Lghn" => BlendMode::Lighten.id(),
        "Scrn" => BlendMode::Screen.id(),
        "Ovrl" => BlendMode::Overlay.id(),
        "CBrn" => BlendMode::ColorBurn.id(),
        "CDdg" => BlendMode::ColorDodge.id(),
        _ => return None,
    })
}

/// A tip larger than a `Source` holds, fitted into a square as [`fitted`] fits it, as large as the
/// tip goes (a power of two no larger than its longer side, up to [`FULL_GRAIN_MOST`]): drawn large,
/// a stamp then shows the tip's own detail rather than the small square's blown up. None for a
/// tip no larger than a `Source`.
fn full_tip(t: &procraft_engine::abr::AbrTip) -> Option<FullGrain> {
    let longest = t.width.max(t.height) as usize;
    let side = (1usize << longest.max(1).ilog2()).min(FULL_GRAIN_MOST);
    (side > TEXTURE_SIZE).then(|| FullGrain::new(side as u32, fitted_at(t, side))).flatten()
}

/// `b`'s shape as the sampled tip `t`: the small square, and the tip at its own size beside it.
fn give_tip(b: &mut Brush, t: &procraft_engine::abr::AbrTip) {
    b.shape.image = None;
    b.shape.source = Source::new(fitted(t));
    b.shape_file = b.shape.source.as_ref().zip(full_tip(t)).map(|(source, full)| ShapeFile { source: source.id, full });
}

/// A brush of a sampled tip: its shape, with its spacing.
fn tip_brush(t: &procraft_engine::abr::AbrTip) -> Brush {
    let mut b = Brush { name: t.name.clone(), ..Brush::round_pen() };
    give_tip(&mut b, t);
    if let Some(spacing) = t.spacing {
        b.spacing = Brush::spacing_within_reach(spacing);
    }
    b
}

/// A Krita texturing mode (not soft) that takes paint away as a height does, as one of our two
/// heights, which take a stamp's coverage raised by twelve times the depth, less the grain. At a
/// full stamp Krita's mode lays its raise at the strength less the grain it takes from the mask:
///
/// - subtract: the stamp less the mask and less what the strength falls short of 1;
/// - linear burn: the mask and the stamp times the strength, less 1 (the grain the mask's
///   inverse: the same at every coverage);
/// - height (and linear height, which multiplies as well): the stamp over what the strength
///   (times 0.99) falls short of 1, less that and less the mask;
/// - their Photoshop forms: the stamp times ten times the strength, less the mask;
/// - hard mix softer: three times the stamp times the strength, less twice the mask's inverse.
///   That takes more away than a grain holds: ours lays half of it (the mask's inverse less the
///   stamp times one and a half times the strength), so it lays nothing just where Krita's does
///   and as much more for more strength, and its stamps build up to as much.
///
/// So the depth at a strength is the raise over 12. Where the strength takes off what it falls
/// short of (subtract, height), that is taken off a full stamp: a stamp's soft edge keeps a little
/// more than Krita's at a weak strength.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)] // (Graybox reads no Krita file: only the Photoshop forms are made)
enum KritaHeight {
    Subtract,
    LinearBurn,
    Height { linear: bool },
    PhotoshopHeight { linear: bool },
    HardMixSofter,
}

pub(crate) fn brush_from(file: &BrushFile) -> Brush {
    // only the curves the file has (a control without one doesn't follow the pressure)
    let mut b = Brush { name: file.name.clone(), pressure_curves: Default::default(), ..Brush::round_pen() };
    let (image, source, hardness) = shape_for(&file.shape);
    b.shape.image = image;
    b.shape_file = shape_file_for(&file.shape, source.as_ref());
    b.shape.source = source;
    if let Some(h) = hardness {
        b.hardness = h;
    }
    for (key, value) in &file.settings {
        b.set_setting(key, *value);
    }
    // (a file from before a control was kept is read with the value such a brush had then, so
    // every control is set here, none left as our own pen has it)
    brushfile::set_sizes(&mut b, file.max_size, file.min_size);
    b.shape.rotation = file.shape_angle;
    for (points, curve) in [(&file.size_curve, &mut b.size_curve), (&file.opacity_curve, &mut b.opacity_curve)] {
        if let Some(points) = points {
            *curve = Curve::new(points);
        }
    }
    if let Some(points) = &file.pressure_curve {
        b.pressure_curve = Curve::new(points);
    }
    for (kind, points) in &file.pressure_curves {
        b.pressure_curves.set(*kind, Some(Curve::new(points)));
    }
    b.notches = file.notches.clone();
    b.sliders = file.sliders;
    // (a second's grain goes on stamp by stamp, by the grain's own tile, but from the file's
    // image at its own size, as the first's does)
    b.secondary = file.secondary.as_deref().map(|second| Box::new(brush_from(second)));
    let (image, source) = grain_for(&file.grain, file.thumbnail.as_deref());
    b.grain.image = image;
    b.grain_file = grain_file_for(&file.grain, source.as_ref());
    b.grain.source = source;
    for (texture, material) in [(&file.metallic, &mut b.metallic), (&file.roughness, &mut b.roughness)] {
        let (image, source) = material_for(texture);
        *material = MaterialSource { image, source };
    }
    // the stock images it names, to name again when it is written out
    let stock = |t: &Texture| match t {
        Texture::Stock { name, inverted } => Some(StockImage { name: name.clone(), inverted: *inverted }),
        _ => None,
    };
    b.stock = StockImages {
        shape: stock(&file.shape),
        grain: stock(&file.grain),
        metallic: stock(&file.metallic),
        roughness: stock(&file.roughness),
    };
    // its own preview, if it can be shown
    b.thumbnail = file.thumbnail.as_deref().filter(|t| thumbnail_pixels(t).is_some()).map(Into::into);
    // drawn by a plugin's brush engine, if one was
    b.engine = file.engine.as_ref().map(|(engine, data)| procraft_engine::brush::OutsideBrush {
        engine: engine.clone(),
        data: data.as_slice().into(),
    });
    // who made it, if the file says
    let png = |bytes: &Option<Vec<u8>>| bytes.as_deref().filter(|p| decode_png(p).is_some()).map(Into::into);
    let (picture, signature) = (png(&file.author_picture), png(&file.signature));
    let name = file.author.trim();
    if !name.is_empty() || picture.is_some() || signature.is_some() {
        b.author = Some(Author { name: name.chars().take(256).collect(), picture, signature });
    }
    b
}

/// A preview image (PNG) as premultiplied RGBA8, with its width and height; none if it can't be
/// read.
pub(crate) fn thumbnail_pixels(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let (w, h, channels, buf) = decode_picture(bytes)?;
    let mut rgba = Vec::with_capacity(w * h * 4);
    for px in buf.chunks_exact(channels.max(1)).take(w * h) {
        let get = |k: usize| px.get(k).copied().unwrap_or(0);
        let (rgb, alpha) = match channels {
            1 => ([get(0); 3], 255),
            2 => ([get(0); 3], get(1)),
            3 => ([get(0), get(1), get(2)], 255),
            _ => ([get(0), get(1), get(2)], get(3)),
        };
        let times = |v: u8| ((u16::from(v) * u16::from(alpha) + 127) / 255) as u8;
        rgba.extend([times(rgb[0]), times(rgb[1]), times(rgb[2]), alpha]);
    }
    (rgba.len() == w * h * 4).then_some((w as u32, h as u32, rgba))
}

/// An image's pixels at 8 bits a sample: width, height, samples a pixel and the samples. A brush
/// file's images are PNG or JPEG, whatever they are named.
pub(crate) fn decode_picture(bytes: &[u8]) -> Option<(usize, usize, usize, Vec<u8>)> {
    decode_png(bytes).or_else(|| decode_jpeg(bytes))
}

fn decode_jpeg(bytes: &[u8]) -> Option<(usize, usize, usize, Vec<u8>)> {
    let reader = || image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Jpeg);
    // a small file can claim a picture of gigabytes
    let (w, h) = reader().into_dimensions().ok()?;
    let (w, h) = (w as usize, h as usize);
    if w == 0 || h == 0 || w.checked_mul(h)?.checked_mul(3)? > MOST_PNG_BYTES {
        return None;
    }
    Some((w, h, 3, reader().decode().ok()?.into_rgb8().into_raw()))
}

/// A PNG's pixels, as [`decode_picture`] gives them.
fn decode_png(bytes: &[u8]) -> Option<(usize, usize, usize, Vec<u8>)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    // a small file can claim a picture of gigabytes
    let mut buf = vec![0; reader.output_buffer_size().filter(|n| *n <= MOST_PNG_BYTES)?];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    (w > 0 && h > 0).then_some((w, h, info.color_type.samples(), buf))
}

/// The shape for a file's: its image, or our nearest, or the round tip at a hardness.
pub(crate) fn shape_for(t: &Texture) -> (Option<u32>, Option<Source>, Option<f32>) {
    match t {
        Texture::None => (None, None, None),
        Texture::Image { bytes, inverted } => match gray_texture(bytes, *inverted) {
            Some(s) => (None, Some(s), None),
            None => {
                log::warn!("a brush file's shape can't be read: drawing with a stand-in");
                (Some(shape::GRAINY_DISC), None, None)
            }
        },
        Texture::Stock { name, inverted } => drawn_shape(&shape_stand_in(name, *inverted)),
        Texture::Drawn(s) => drawn_shape(s),
    }
}

/// Our stand-in for the stock shape a brush file names `name`, chosen by what its name says: a tip
/// printed in dots (where it was measured) as ours dotted on the same lattice.
pub(crate) fn shape_stand_in(name: &str, inverted: bool) -> StandIn {
    let key = textures::stock_key(name);
    let measured = textures::stock_shape_rows_of(key, inverted).is_some()
        && textures::stock_shape_cols_of(key, inverted).is_some()
        && textures::stock_shape_tones_of(key, inverted).is_some();
    let pick = match halftone_lattice(name) {
        Some(lattice) if measured => Pick::Halftone(lattice),
        _ => stock_stand_in(name),
    };
    StandIn { pick, key, inverted }
}

/// The lattice a stock tip printed in dots has its dots on, as [`textures::halftone_shape`] takes it
/// (each set of rows as its cycles across and down the image), as measured; none for any other.
fn halftone_lattice(name: &str) -> Option<[(f32, f32); 2]> {
    let n = name.to_lowercase();
    // its dots about 47 to the side, on rows turned 17 degrees and their crossing ones 109
    n.contains("phoenix_secondary_shape").then_some([(-45.30, -13.85), (14.75, -42.60)])
}

/// Our stand-in for the stock shape `name`: our nearest shape, or the round tip at a hardness, or
/// a small soft dot, or (blank) the whole square.
fn stock_stand_in(name: &str) -> Pick {
    let n = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| names(&n, w));
    // the round tip's words as whole words of the name ("shard" is no hard tip, nor "penguin" a pen;
    // a pen's glow is soft)
    let words: Vec<&str> = n.split(|c: char| !c.is_alphanumeric()).collect();
    let says = |these: &[&str]| these.iter().any(|w| words.contains(w));
    if has(&["blank"]) {
        Pick::Blank
    } else if has(&["dots"]) {
        // dots scattered over the stamp, whatever outline they fill
        Pick::Ours(Some(stock_shape(&n)))
    } else if has(&["oval"]) {
        // a flat oval, not the round tip (as wide as its tones say, where they were measured)
        Pick::Ours(Some(shape::SLIM_OVAL))
    } else if says(&["point"]) {
        // a small soft dot in the middle of the square, not a square of grain
        Pick::Point
    } else if has(&["medium-hard", "medium hard", "mediumhard"]) {
        Pick::Round(0.75)
    } else if says(&["hard", "pen", "solid", "round"]) && !has(&["soft", "ink", "rect", "glow"]) {
        Pick::Round(0.95)
    } else if has(&["medium"]) {
        Pick::Round(0.5)
    } else if has(&["ultra-soft", "ultra soft", "ultrasoft"]) {
        Pick::Ours(Some(shape::ULTRA_SOFT_ROUND))
    } else if has(&["soft", "air", "blur", "glow"]) {
        Pick::Ours(Some(shape::SOFT_ROUND))
    } else {
        Pick::Ours(Some(stock_shape(&n)))
    }
}

/// Whether the name `n` (lower case) says `word`: a word as the start of one of the name's words, or
/// (five letters or more) as the end of one, so that "blotch" says blot and "wildgrass" grass but
/// "fairy" doesn't say air nor "minke" ink; a phrase anywhere in it.
fn names(n: &str, word: &str) -> bool {
    if !word.chars().all(|c| c.is_ascii_alphabetic()) {
        return n.contains(word);
    }
    n.split(|c: char| !c.is_alphanumeric()).any(|t| t.starts_with(word) || (word.len() >= 5 && t.ends_with(word)))
}

/// Our shape nearest a stock shape's name.
fn stock_shape(n: &str) -> u32 {
    // a tip named for a brush of its own ("Name_Shape", "Name_Secondary_Shape": a bird, a plant, a
    // place) says nothing of what it is: the grainy square, taking its measured outline
    let base = n.rsplit('/').next().unwrap_or(n);
    let stem = base.rsplit_once('.').map_or(base, |(s, _)| s);
    if stem.ends_with("_shape") && stem.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
        return shape::STOCK_GRAINY_SQUARE;
    }
    let table: &[(&[&str], u32)] = &[
        // drawn things of their own
        (&["scribble"], shape::SCRIBBLE),
        // pictures drawn to as they are: splashes of water, a fine line across, hairs
        (&["water-flicks"], shape::FLICKS),
        (&["preset-spike"], shape::SPINDLE),
        (&["artery-stubble"], shape::STUBBLE),
        (&["lightning", "bolt"], shape::BOLT),
        // a daisy's long narrow petals; any other flower's rounder ones
        (&["artery-flower"], shape::DAISY),
        (&["flower", "petal", "blossom"], shape::FLOWER),
        (&["diamond", "crystal"], shape::DIAMOND),
        (&["reticle"], shape::RING),
        (&["spike"], shape::STOCK_LINE),
        (&["tendril", "tentacle"], shape::STOCK_HOOK),
        (&["pebble", "rocks", "limestone"], shape::STONE),
        (&["square-dots", "square dots", "squaredots"], shape::STOCK_SQUARE_DOTS),
        (&["dots"], shape::STOCK_DOTS),
        (&["brick"], shape::BLOCK),
        (&["spray", "mist", "aero", "speckle"], shape::SPRAY),
        // a blob with paint running down from it
        (&["drip"], shape::DRIP),
        (&["splat", "flick", "spatter"], shape::SPLATTER),
        (&["bristle", "fan", "hair", "fur"], shape::BRISTLES),
        // a flat brush's whole stroke, its bristles' streaks in it
        (&["flat-brush", "flat brush", "flatbrush"], shape::STOCK_FLAT_STROKE),
        (&["flat", "chisel", "square brush"], shape::FLAT),
        (&["dry", "streak", "scrape"], shape::DRY),
        (&["chalk", "pastel", "crayon", "charcoal", "conte", "graphite", "pencil"], shape::STOCK_PASTEL),
        (&["stamp", "dash", "impress"], shape::STOCK_DAB),
        (&["dab", "paint", "acrylic", "oil", "gouache", "chunk", "rough"], shape::STOCK_CHUNK),
        // a dried drop, its edge darker; a thick smear; a dab full of holes
        (&["bleed"], shape::STOCK_BLEED),
        (&["mess"], shape::STOCK_MESS),
        (&["sponge"], shape::SPONGE),
        (&["blot", "blob", "water", "wash", "stain", "ink"], shape::STOCK_BLOT),
        (&["leaf", "foliage", "tree"], shape::LEAF),
        (&["grass", "reed"], shape::GRASS),
        (&["cloud", "fog", "smoke"], shape::CLOUD),
        // one curved calligraphic stroke
        (&["wind", "hook"], shape::STOCK_HOOK),
        (&["wisp"], shape::WISP),
        (&["star", "sparkle", "glint", "flare", "twinkle"], shape::SPARKLE),
        (&["ring", "bokeh", "circle", "bubble"], shape::RING),
        (&["square", "pixel", "block", "box", "rect"], shape::SQUARE),
        (&["hatch", "line", "stripe"], shape::HATCH),
        (&["noise", "grain", "grit", "sand", "texture"], shape::STOCK_GRAINY_DISC),
    ];
    // one we have no word for: grain filling the square, taking its outline from how its ink lies
    table.iter().find(|(words, _)| words.iter().any(|w| names(n, w))).map_or(shape::STOCK_GRAINY_SQUARE, |(_, s)| *s)
}

/// What a brush's own preview (PNG) says of a stock grain we don't have.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PreviewLook {
    /// The stroke drawn faintly: its pixels on average under [`FAINT_PREVIEW`] of the way to
    /// full, as a stroke worn through by a dark grain is.
    Faint,
    /// The stroke's middle even, its pixels on average within [`EVEN_PREVIEW`] of its fullest
    /// (the preview not wholly opaque): the grain about white.
    Even,
    Plain,
}

fn preview_look(png: &[u8]) -> Option<PreviewLook> {
    let (w, h, rgba) = thumbnail_pixels(png)?;
    let (w, h) = (w as usize, h as usize);
    let (pixels, _) = rgba.as_chunks::<4>();
    let alpha: Vec<f32> = pixels.iter().map(|&[_, _, _, a]| f32::from(a) / 255.0).collect();
    let inked: Vec<f32> = alpha.iter().copied().filter(|&a| a > 13.0 / 255.0).collect();
    if inked.len() < 100 {
        return None;
    }
    let mean = inked.iter().sum::<f32>() / inked.len() as f32;
    if mean < FAINT_PREVIEW {
        return Some(PreviewLook::Faint);
    }
    if mean >= OPAQUE_PREVIEW {
        return Some(PreviewLook::Plain);
    }
    // the stroke's middle: pixels with ink at every pixel up to 3 steps away
    let inked_at = |x: isize, y: isize| {
        x >= 0
            && y >= 0
            && (x as usize) < w
            && (y as usize) < h
            && alpha.get(y as usize * w + x as usize).is_some_and(|&a| a > 0.05)
    };
    let mut middle = Vec::new();
    for y in 0..h as isize {
        for x in 0..w as isize {
            let all = (-3..=3isize).all(|dy| {
                let reach = 3 - dy.abs();
                (-reach..=reach).all(|dx| inked_at(x + dx, y + dy))
            });
            if all && let Some(&a) = alpha.get(y as usize * w + x as usize) {
                middle.push(a);
            }
        }
    }
    if middle.len() < 200 {
        return Some(PreviewLook::Plain);
    }
    middle.sort_by(f32::total_cmp);
    let fullest = middle.get(middle.len() * 95 / 100).copied().unwrap_or(1.0).max(1e-3);
    let even = middle.iter().sum::<f32>() / middle.len() as f32 / fullest >= EVEN_PREVIEW;
    Some(if even { PreviewLook::Even } else { PreviewLook::Plain })
}

/// The grain for a file's: its image, or our nearest, or none. A stock grain whose name says nothing
/// we know stands in as a dark speckle if the brush's own preview (`preview`, a PNG) draws faintly,
/// as none if its middle draws evenly, else as a light mottle, as most stock grains are.
pub(crate) fn grain_for(t: &Texture, preview: Option<&[u8]>) -> (Option<u32>, Option<Source>) {
    match t {
        Texture::None => (None, None),
        Texture::Image { bytes, inverted } => match gray_texture(bytes, *inverted) {
            Some(s) => (None, Some(s)),
            None => (Some(grain::PAPER), None),
        },
        Texture::Stock { name, inverted } => drawn_grain(&grain_stand_in(name, *inverted, preview)),
        Texture::Drawn(s) => drawn_grain(s),
    }
}

/// Our stand-in for the stock grain a brush file names `name`, chosen by what its name says (none
/// for a blank one); one whose name says nothing we know by the brush's own preview (`preview`, a
/// PNG): a dark speckle if it draws faintly, none if its middle draws evenly, else a light mottle.
pub(crate) fn grain_stand_in(name: &str, inverted: bool, preview: Option<&[u8]>) -> StandIn {
    let n = name.to_lowercase();
    let unknown = || match preview.and_then(preview_look) {
        Some(PreviewLook::Faint) => Some(grain::SPECKLED),
        // about white: as good as none
        Some(PreviewLook::Even) => None,
        _ => Some(grain::MOTTLED),
    };
    let image = if n.contains("blank") { None } else { named_grain(&n).map_or_else(unknown, Some) };
    StandIn { pick: Pick::Ours(image), key: textures::stock_key(name), inverted }
}

/// The source a file's metalness or roughness is painted through: its image, or our nearest grain
/// to a stock image it names, or none (the amount all over) for one it can't show or names in
/// words we don't know.
pub(crate) fn material_for(t: &Texture) -> (Option<u32>, Option<Source>) {
    match t {
        Texture::None => (None, None),
        Texture::Image { bytes, inverted } => (None, gray_texture(bytes, *inverted)),
        Texture::Stock { name, .. } => (material_stand_in(name), None),
        Texture::Drawn(s) => (if let Pick::Ours(image) = s.pick { image } else { None }, None),
    }
}

/// Our grain standing in for the stock image a brush file paints its metalness or roughness
/// through, if its name says what it is (none for a blank one).
pub(crate) fn material_stand_in(name: &str) -> Option<u32> {
    let n = name.to_lowercase();
    if n.contains("blank") { None } else { named_grain(&n) }
}

/// Our grain nearest to a stock image named `n` (lower case), if its name says what it is.
fn named_grain(n: &str) -> Option<u32> {
    let table: &[(&[&str], u32)] = &[
        // patterns named for the brushes that draw them (one of them has "stone" in its name):
        // ours drawn to the same proportions
        (&["homestead_grain"], grain::GRAPH_PAPER),
        (&["ironstone_grain"], grain::DOT_GRID),
        (&["snow_daisy_grain"], grain::DOTTED_STAR),
        (&["brush-preset-diagonal"], grain::DIAGONAL_STRIPES),
        (&["tessellated"], grain::LABYRINTH),
        (&["brush-preset-grid"], grain::FINE_GRID),
        (&["dof-dots-light"], grain::SOFT_DOTS),
        (&["recycled"], grain::RECYCLED),
        (&["brush-preset-cubes"], grain::CUBES),
        (&["brush-preset-floral"], grain::SCROLLS),
        (&["leopard"], grain::SPOTS),
        // a round tip read as a grain: a disc a tile
        (&["brush-preset-hard"], grain::DISC),
        // a canvas painted over with oil, its weave hidden: smooth streaks and blotches, stood in
        // as the noise of the stock image's own octaves
        (&["oil-canvas"], grain::WASH),
        // a canvas painted on: rough, its weave showing through patches of paint
        (&["canvas"], grain::ROUGH_CANVAS),
        (&["weave", "burlap", "cloth", "fabric"], grain::WEAVE),
        (&["linen"], grain::LINEN),
        (&["denim", "twill"], grain::TWILL),
        (&["wood"], grain::WOOD),
        // a wall's rough, pitted face (no joints between bricks, which would cut a stroke into
        // pieces along them)
        (&["concrete", "stone", "rock", "wall", "asphalt", "brick"], grain::CONCRETE),
        (&["halftone", "dot"], grain::HALFTONE),
        (&["hatch"], grain::HATCHING),
        (&["crumple", "crease", "fold"], grain::CRUMPLED),
        (&["stipple"], grain::STIPPLE),
        // water lit from above: light refracted into a web of bright lines on the dark
        (&["refract", "caustic"], grain::CAUSTICS),
        // a sea's face: long bright ripples running across, as our wood's rings do (not its foam)
        (&["artery-ocean", "ripple"], grain::WOOD),
        (&["wash", "water", "wet"], grain::WASH),
        // ink dried in patches, most of it bare
        (&["dry"], grain::DRY_PATCHES),
        // light, flecked with fine spray
        (&["spray"], grain::SPRAYED),
        (&["marble"], grain::MARBLE),
        (&["cell", "organic"], grain::CELLS),
        (&["scale"], grain::SCALES),
        (&["hex", "honeycomb"], grain::HEXAGONS),
        (&["leather", "skin"], grain::LEATHER),
        (&["bark"], grain::BARK),
        (&["rust"], grain::RUST),
        (&["scratch"], grain::SCRATCHES),
        // a sheet of paper: a worn, light one, or crumpled
        (&["dirty-paper", "dirty paper", "worn-paper", "worn paper"], grain::WORN),
        // cardboard as it is pressed in (turned over, its ridges dark): as fine and as dark as
        // the sheet
        (&["paper", "cardboard"], grain::SHEET),
        (&["grunge", "dirt", "dust", "dirty"], grain::GRUNGE),
        (&["fibre", "fiber", "hair", "straw"], grain::FIBRE),
        (&["sand", "grit"], grain::SAND),
        (&["noise", "static"], grain::FINE_NOISE),
        (&["charcoal", "willow", "chalk", "pastel", "rough", "coarse", "corse"], grain::CHARCOAL),
    ];
    table.iter().find(|(words, _)| words.iter().any(|w| n.contains(w))).map(|(_, g)| *g)
}

/// An image (PNG) as a shape or grain: grey (its alpha taken in), [`TEXTURE_SIZE`] square, white
/// for paint; none if it can't be read.
fn gray_texture(bytes: &[u8], inverted: bool) -> Option<Source> {
    let (w, h, channels, buf) = decode_picture(bytes)?;
    Source::new(gray_square((w, h, channels), &buf, inverted, TEXTURE_SIZE))
}

/// What the image of a brush file's grain gives it beyond `source`: its width, and the image at up
/// to [`FULL_GRAIN_MOST`] a side if it has more than `source` holds.
fn grain_file_for(t: &Texture, source: Option<&Source>) -> Option<GrainFile> {
    let (Texture::Image { bytes, inverted }, Some(source)) = (t, source) else { return None };
    let (w, h, channels, buf) = decode_picture(bytes)?;
    Some(GrainFile { source: source.id, width: w as u32, full: full_image((w, h, channels), &buf, *inverted) })
}

/// What the image of a brush file's shape gives it beyond `source`, if it has more than that holds.
fn shape_file_for(t: &Texture, source: Option<&Source>) -> Option<ShapeFile> {
    let (Texture::Image { bytes, inverted }, Some(source)) = (t, source) else { return None };
    let (w, h, channels, buf) = decode_picture(bytes)?;
    Some(ShapeFile { source: source.id, full: full_image((w, h, channels), &buf, *inverted)? })
}

/// The side of the square an image `longest` pixels across is kept in: as much of it as is kept of
/// any, and never less than a `Source` holds.
pub(crate) fn image_side(longest: usize) -> usize {
    longest.next_power_of_two().clamp(TEXTURE_SIZE, FULL_GRAIN_MOST)
}

/// A decoded image (as [`gray_square`] takes it) at up to [`FULL_GRAIN_MOST`] a side, if it has more
/// than a `Source` holds.
fn full_image(size: (usize, usize, usize), buf: &[u8], inverted: bool) -> Option<FullGrain> {
    let longest = size.0.max(size.1);
    (longest > TEXTURE_SIZE)
        .then(|| image_side(longest))
        .and_then(|side| FullGrain::new(side as u32, gray_square(size, buf, inverted, side)))
}

/// A decoded image (`buf`, `w` x `h`, of `channels`) as grey, `n` square, white for paint.
pub(crate) fn gray_square((w, h, channels): (usize, usize, usize), buf: &[u8], inverted: bool, n: usize) -> Vec<u8> {
    let value = |x: usize, y: usize| -> f32 {
        let at = (y * w + x) * channels;
        let px = buf.get(at..at + channels).unwrap_or(&[]);
        let get = |k: usize| f32::from(px.get(k).copied().unwrap_or(0));
        let (lum, alpha) = match channels {
            1 => (get(0), 255.0),
            2 => (get(0), get(1)),
            3 => (0.299 * get(0) + 0.587 * get(1) + 0.114 * get(2), 255.0),
            _ => (0.299 * get(0) + 0.587 * get(1) + 0.114 * get(2), get(3)),
        };
        lum * alpha / 255.0
    };
    // a smaller image is blown up smoothly, between its pixels' centres
    let between = |fx: f32, fy: f32| -> f32 {
        let (fx, fy) = (fx.clamp(0.0, (w - 1) as f32), fy.clamp(0.0, (h - 1) as f32));
        let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (u, v) = (fx - x0 as f32, fy - y0 as f32);
        let top = value(x0, y0) * (1.0 - u) + value(x1, y0) * u;
        let bottom = value(x0, y1) * (1.0 - u) + value(x1, y1) * u;
        top * (1.0 - v) + bottom * v
    };
    let mut pixels = Vec::with_capacity(n * n);
    for ty in 0..n {
        let (y0, y1) = (ty * h / n, ((ty + 1) * h / n).max(ty * h / n + 1).min(h));
        for tx in 0..n {
            let v = if w < n || h < n {
                let at = |t: usize, size: usize| (t as f32 + 0.5) * size as f32 / n as f32 - 0.5;
                between(at(tx, w), at(ty, h))
            } else {
                // each texture pixel the average of the image's pixels it covers
                let (x0, x1) = (tx * w / n, ((tx + 1) * w / n).max(tx * w / n + 1).min(w));
                let mut sum = 0.0;
                for y in y0..y1 {
                    for x in x0..x1 {
                        sum += value(x, y);
                    }
                }
                sum / ((y1 - y0) * (x1 - x0)).max(1) as f32
            };
            let v = if inverted { 255.0 - v } else { v };
            pixels.push(v.round().clamp(0.0, 255.0) as u8);
        }
    }
    pixels
}

/// A grey PNG of `pixels`, `width` x `height`.
pub(crate) fn sized_gray_png(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    if let Ok(mut writer) = encoder.write_header() {
        let _ = writer.write_image_data(pixels);
        let _ = writer.finish();
    }
    out
}
#[allow(dead_code)] // (Graybox reads no Krita file: only the Photoshop forms are made)
impl KritaHeight {
    /// The height Krita's mode `mode` comes in as; none for a mode that doesn't take paint away as
    /// a height.
    fn of(mode: u32) -> Option<KritaHeight> {
        Some(match mode {
            1 => KritaHeight::Subtract,
            9 => KritaHeight::LinearBurn,
            11 => KritaHeight::HardMixSofter,
            12 | 13 => KritaHeight::Height { linear: mode == 13 },
            14 | 15 => KritaHeight::PhotoshopHeight { linear: mode == 15 },
            _ => return None,
        })
    }

    /// Our grain mode it is drawn by.
    fn mode(self) -> u32 {
        use procraft_engine::brush::{GRAIN_HEIGHT, GRAIN_LINEAR_HEIGHT};
        match self {
            KritaHeight::Height { linear: true } | KritaHeight::PhotoshopHeight { linear: true } => GRAIN_LINEAR_HEIGHT,
            _ => GRAIN_HEIGHT,
        }
    }

    /// The grain a mask value `m` (0 to 1) becomes.
    fn grain(self, m: f32) -> f32 {
        match self {
            KritaHeight::LinearBurn | KritaHeight::HardMixSofter => 1.0 - m,
            _ => m,
        }
    }

    /// How far a full stamp is raised at a strength (0 to 1).
    fn raise(self, strength: f32) -> f32 {
        let s = strength.clamp(0.0, 1.0);
        match self {
            KritaHeight::Subtract | KritaHeight::LinearBurn => s,
            KritaHeight::Height { .. } => {
                let short = 1.0 - 0.99 * s;
                1.0 / short - short
            }
            KritaHeight::PhotoshopHeight { .. } => 10.0 * s,
            KritaHeight::HardMixSofter => 1.5 * s,
        }
    }
}
