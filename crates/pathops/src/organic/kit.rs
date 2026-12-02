//! Graybox (G23): the vector brushes. A few brushes made in code, each one adjustable: Smooth, Ink,
//! Brush pen, Calligraphy, Pencil, Charcoal and Dry brush. Every one is a stretch shape built along
//! the subpath from the brush's settings:
//!
//! - **Organic**: 0 is clean (straight edges, an even width); towards 1 the edges get rough and the
//!   line wanders a little, as a hand-drawn one does.
//! - **Grain**: paper grain, small holes the non-zero fill leaves empty (the dry brush: how dry it
//!   is, so how many gaps open between its bristles).
//! - **Pressure**: how far the width swings, both the pen's pressure (the width profile) and the
//!   brush's own swell.
//! - **Taper** (thin ends) and **Fade**: the ends thin out, or break up into ever finer dots
//!   (a vector shape has one colour, so a fade is a dissolve: at 100% it reads as the stroke
//!   getting lighter, close up as stipple).
//! - **Seed**: another pattern of the same look.
//! - **Closed shapes**: the ends meet where the Seam setting says, or the loop is even all round.
//!
//! The texture is laid out in stroke weights along the length (a longer stroke gets more of it, not
//! a stretched one), and on a loop it wraps, so an even loop has no seam.

use super::{MAX_ASPECT, envelope, rand, taper_of};
use crate::width::Polyline;
use figcraft_doc::Brush;
use figcraft_geom::kurbo::{BezPath, Point};

/// The vector brushes in the Brush menu's order. The other stretch and scatter presets still draw
/// in files that use them but are not offered any more.
pub const MENU: &[&str] = &["taper", "ink", "brushpen", "nib", "pencil", "charcoal", "dry"];

/// The most grain holes or fade dots along one subpath (more area makes them coarser).
const MAX_DOTS: f64 = 6_000.0;
/// The farthest the shapes reach from the path, in weights ([`figcraft_doc::Brush::SHAPE_REACH`]).
const REACH: f64 = figcraft_doc::Brush::SHAPE_REACH;

/// Whether `id` is one of these brushes.
pub fn handles(id: &str) -> bool {
    MENU.contains(&id)
}

/// A brush's character: its width, how its ends point, its own swell, edges and grain.
#[derive(Clone, Copy)]
struct Look {
    /// Half the width, in stroke weights.
    half: f64,
    /// How the taper points: above 1 sharper, below 1 blunter.
    tip: f64,
    /// How far the width swells and thins by itself (at Pressure 1), as a part of it.
    swell: f64,
    /// Stroke weights per swell.
    swell_len: f64,
    /// How far the edges stray at Organic 1, in weights.
    rough: f64,
    /// Stroke weights per bump of the edge.
    rough_len: f64,
    /// Fine jags along the edges at Organic 1 (graphite, charcoal), in weights.
    jag: f64,
    /// How deep the edge's chips bite at Organic 1, in weights.
    bite: f64,
    /// How far the line wanders at Organic 1, in weights.
    wobble: f64,
    /// The brush's own Organic and Grain.
    organic: f64,
    grain: f64,
    /// The grain's grid, in weights, how long its holes are along the stroke, how far a streak of
    /// grain runs (weights) and how much more grain shows towards the edges.
    cell: f64,
    streak: f64,
    tooth_len: f64,
    edge_bias: f64,
}

/// A look with clean edges and no grain, to start each brush from.
const PLAIN: Look = Look {
    half: 0.46,
    tip: 1.0,
    swell: 0.0,
    swell_len: 6.0,
    rough: 0.04,
    rough_len: 1.2,
    jag: 0.0,
    bite: 0.0,
    wobble: 0.05,
    organic: 0.3,
    grain: 0.0,
    cell: 0.09,
    streak: 1.6,
    tooth_len: 1.5,
    edge_bias: 0.6,
};

fn look(id: &str) -> Option<Look> {
    Some(match id {
        // Clean and pointed: the shape Graybox's first brush had, nothing more unless asked.
        "taper" => Look { half: 0.375, rough: 0.05, rough_len: 1.4, organic: 0.0, ..PLAIN },
        // A steady ink line: a blunt start, a long thin tail, a slight swell, nearly clean edges.
        "ink" => Look { tip: 0.7, swell: 0.1, swell_len: 9.0, rough_len: 1.1, ..PLAIN },
        // A brush pen: sharp points and a width that swells and thins like a pressed tip.
        "brushpen" => Look { tip: 1.5, swell: 0.32, swell_len: 5.0, rough: 0.035, rough_len: 1.4, organic: 0.35, ..PLAIN },
        // A flat nib held at an angle: thick across it, thin along it.
        "nib" => Look { half: 0.5, rough: 0.03, rough_len: 0.9, wobble: 0.03, organic: 0.2, ..PLAIN },
        // Graphite: a slightly narrower line, fine jagged edges and the paper's tooth in streaks.
        "pencil" => Look {
            half: 0.42,
            swell: 0.06,
            swell_len: 4.0,
            rough: 0.05,
            rough_len: 0.6,
            jag: 0.035,
            bite: 0.04,
            wobble: 0.04,
            organic: 0.5,
            grain: 0.5,
            cell: 0.11,
            streak: 2.0,
            tooth_len: 1.2,
            edge_bias: 0.8,
            ..PLAIN
        },
        // Charcoal: broken, chipped edges and a coarse grain dragged along the stroke.
        "charcoal" => Look {
            half: 0.45,
            tip: 0.8,
            swell: 0.08,
            swell_len: 4.0,
            rough: 0.08,
            rough_len: 0.7,
            jag: 0.05,
            bite: 0.12,
            wobble: 0.05,
            organic: 0.6,
            grain: 0.55,
            cell: 0.16,
            streak: 2.4,
            tooth_len: 2.2,
            edge_bias: 0.9,
        },
        // Dry brush: bristles (see `dry`).
        "dry" => Look { swell: 0.06, swell_len: 5.0, rough: 0.03, rough_len: 1.0, organic: 0.5, grain: 0.55, ..PLAIN },
        _ => return None,
    })
}

/// The settings `brush` draws with on a subpath (`closed`: a loop).
struct Set {
    organic: f64,
    grain: f64,
    pressure: f64,
    taper: (f64, f64),
    fade: (f64, f64),
    /// The ends show (an open path, or a loop with its ends where they meet).
    ends: bool,
    /// The nib's angle on the page, in radians.
    angle: f64,
}

fn settings(brush: &Brush, look: &Look, closed: bool) -> Set {
    let b = brush.sanitized();
    let ends = !closed || b.loop_ends;
    let fade = (b.fade_start.unwrap_or(0.0), b.fade_end.unwrap_or(0.0));
    let fade = if fade.0 + fade.1 > 1.0 { (fade.0 / (fade.0 + fade.1), fade.1 / (fade.0 + fade.1)) } else { fade };
    Set {
        organic: b.organic.unwrap_or(look.organic),
        grain: b.grain.unwrap_or(look.grain),
        pressure: b.pressure_or_default(),
        taper: if ends { taper_of(&b) } else { (0.0, 0.0) },
        fade: if ends { fade } else { (0.0, 0.0) },
        ends,
        angle: -b.angle.unwrap_or(40.0).to_radians(),
    }
}

/// Smooth value noise along a subpath `a` stroke weights long; on a loop it wraps around.
struct Noise {
    seed: u32,
    a: f64,
    closed: bool,
}

impl Noise {
    /// In 0..1 at `x` (0..1 along), one new value every `len` weights, channel `k`.
    fn at(&self, k: u64, x: f64, len: f64) -> f64 {
        let cells = (self.a / len.max(1e-3)).clamp(1e-3, 1e7);
        let x = if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.0 };
        let (u, period) = if self.closed {
            let p = cells.round().max(1.0);
            (x * p, Some(p as u64))
        } else {
            (x * cells, None)
        };
        let i = u.floor();
        let f = u - i;
        let s = f * f * (3.0 - 2.0 * f);
        let i = i as u64;
        let (i0, i1) = match period {
            Some(p) => (i % p, (i + 1) % p),
            None => (i, i + 1),
        };
        let (v0, v1) = (rand(self.seed, i0, k), rand(self.seed, i1, k));
        v0 + (v1 - v0) * s
    }

    /// [`Noise::at`] over a strip: also smooth across it, one new value every `ylen` weights at
    /// `y` (weights across the stroke).
    fn at2(&self, k: u64, x: f64, len: f64, y: f64, ylen: f64) -> f64 {
        let v = ((y + 1.0) / ylen.max(1e-3)).clamp(0.0, 1e6);
        let j = v.floor();
        let f = v - j;
        let s = f * f * (3.0 - 2.0 * f);
        let j = j as u64;
        let (a, b) = (self.at(k + j * 7_919, x, len), self.at(k + (j + 1) * 7_919, x, len));
        a + (b - a) * s
    }

    /// Three octaves of [`Noise::at`], in 0..1: a coarse wander with finer bumps on it.
    fn fbm(&self, k: u64, x: f64, len: f64) -> f64 {
        0.55 * self.at(k, x, len) + 0.3 * self.at(k + 101, x, len / 2.3) + 0.15 * self.at(k + 211, x, len / 5.3)
    }
}

/// A part of the length, eased: 0 at a faded end, 1 past the fades.
fn fade_at(x: f64, (start, end): (f64, f64)) -> f64 {
    let s = |u: f64| {
        let u = u.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    let a = if start > 1e-9 { s(x / start) } else { 1.0 };
    let b = if end > 1e-9 { s((1.0 - x) / end) } else { 1.0 };
    a * b
}

/// `y` kept within the brush's reach, eased in so a wide swell rounds off instead of going flat.
fn soft(y: f64) -> f64 {
    let k = REACH - 0.09;
    let m = y.abs();
    if m <= k { y } else { y.signum() * (k + 0.09 * ((m - k) / 0.09).tanh()) }
}

/// The shape of brush `id` along `line` drawn `width` wide, in the stretch shapes' unit space.
pub fn unit(id: &str, brush: &Brush, line: &Polyline, width: f64) -> Option<BezPath> {
    let look = look(id)?;
    let w = width.abs().max(1e-9);
    let aspect = line.length() / w;
    let a = if aspect.is_finite() { aspect.clamp(1e-3, MAX_ASPECT) } else { 1.0 };
    let set = settings(brush, &look, line.closed);
    let noise = Noise { seed: brush.seed, a, closed: line.closed };
    let mut p = BezPath::new();
    if id == "dry" {
        dry(&mut p, &look, &set, &noise, a);
        return Some(p);
    }
    // Calligraphy: the direction of the path along x, smoothed over a quarter weight.
    let nib = id == "nib";
    let along = |x: f64| -> f64 {
        let d = (0.25 / a).min(0.05);
        match (line.at((x - d).max(0.0)), line.at((x + d).min(1.0))) {
            (Some((p0, _)), Some((p1, _))) if (p1 - p0).hypot() > 1e-9 => (p1.y - p0.y).atan2(p1.x - p0.x),
            _ => line.at(x).map_or(0.0, |(_, n)| (-n.x).atan2(n.y)),
        }
    };
    // The nib's angle against the path at `x`, and the width it draws there.
    let beta = |x: f64| set.angle - along(x);
    const THIN: f64 = 0.08;
    let o = set.organic;
    let edges = |x: f64| -> (f64, f64) {
        let env = envelope(x, set.taper).powf(look.tip);
        let swell = 1.0 + set.pressure * look.swell * (2.0 * noise.at(1, x, look.swell_len) - 1.0);
        let nib_w = if nib { beta(x).sin().abs().max(THIN) } else { 1.0 };
        let half = look.half * env * swell * nib_w;
        let wob = o * look.wobble * (2.0 * noise.at(4, x, 7.0) - 1.0) * env;
        let rough = o * look.rough;
        // Fine jags and chips: a fast noise, and bites where a slower one peaks.
        let edge = |k: u64| {
            let jag = o * look.jag * (2.0 * noise.at(k + 20, x, 0.12) - 1.0);
            let bite = o * look.bite * ((noise.fbm(k + 40, x, 0.5) - 0.62).max(0.0) / 0.38).powf(1.5);
            (rough * (2.0 * noise.fbm(k, x, look.rough_len) - 1.0) + jag) * env.sqrt() - bite * env
        };
        let (rt, rb) = (edge(2), edge(3));
        let (t, b) = (soft(wob - half - rt), soft(wob + half + rb));
        if t > b { ((t + b) / 2.0, (t + b) / 2.0) } else { (t, b) }
    };
    // Where the body is solid: all but the faded ends, where dots take over; its ends are torn
    // from where the fade is at 80% to where it is at 97%, under the dots.
    const SOLID: f64 = 0.8;
    let (fs, fe) = set.fade;
    let x0 = if fs > 1e-9 { cut(fs, SOLID) } else { 0.0 };
    let x1 = if fe > 1e-9 { 1.0 - cut(fe, SOLID) } else { 1.0 };
    // A nib's ends are cut along the nib.
    let (mut top, mut bottom) = ((x0, x1), (x0, x1));
    if nib && set.ends {
        let ends = |x: f64, d: f64| {
            let b = beta(x);
            let u = -0.5 * b.cos() * b.sin().signum() * envelope(x + d, set.taper).powf(look.tip).max(0.2);
            ((u / a).clamp(-0.15, 0.15), (-u / a).clamp(-0.15, 0.15))
        };
        if fs <= 1e-9 {
            let (t, b) = ends(0.0, 0.0);
            let m = t.min(b);
            top.0 = t - m;
            bottom.0 = b - m;
        }
        if fe <= 1e-9 {
            let (t, b) = ends(1.0, 0.0);
            let m = t.max(b);
            top.1 = 1.0 - (m - t);
            bottom.1 = 1.0 - (m - b);
        }
    }
    let per = if look.jag > 0.0 { 16.0 } else { 8.0 };
    let n = ((a * per).ceil() as usize).clamp(64, 16_384);
    let torn = (if fs > 1e-9 { cut(fs, 0.97) - x0 } else { 0.0 }, if fe > 1e-9 { cut(fe, 0.97) - cut(fe, SOLID) } else { 0.0 });
    if top.1 > top.0 && bottom.1 > bottom.0 {
        band2(&mut p, top, bottom, n, torn, brush.seed, &edges);
    }
    if fs > 1e-9 || fe > 1e-9 {
        fade_dots(&mut p, &set, &noise, a, w, &edges);
    }
    if set.grain > 1e-3 {
        let body = (if fs > 1e-9 { cut(fs, 0.98) } else { 0.0 }, if fe > 1e-9 { 1.0 - cut(fe, 0.98) } else { 1.0 });
        grain(&mut p, &look, &set, &noise, a, w, body, &edges);
    }
    Some(p)
}

/// Where along a fade of length `len` (a part of the whole) the fade reaches `level`.
fn cut(len: f64, level: f64) -> f64 {
    // The eased ramp's inverse, by bisection (it rises steadily).
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    for _ in 0..30 {
        let m = (lo + hi) / 2.0;
        if m * m * (3.0 - 2.0 * m) < level { lo = m } else { hi = m }
    }
    len * hi
}

/// A closed band whose top edge runs over x `top.0..top.1` and bottom edge over `bottom.0..bottom.1`
/// (each in about `n` steps over the whole length), between edges `f(x) = (top, bottom)`. `torn`:
/// how far into the band (in x) a faded start and end are torn, so the solid body ends ragged
/// under the fade's dots instead of on a straight cut.
fn band2(p: &mut BezPath, top: (f64, f64), bottom: (f64, f64), n: usize, torn: (f64, f64), seed: u32, f: &dyn Fn(f64) -> (f64, f64)) {
    const TEARS: usize = 14;
    let steps = |r: (f64, f64)| (((r.1 - r.0) * n as f64).ceil() as usize).clamp(2, n.max(2));
    let tear = |x: f64, dir: f64, k: u64, p: &mut BezPath, down: bool| {
        let (t, b) = f(x);
        for i in 1..TEARS {
            let u = i as f64 / TEARS as f64;
            let u = if down { u } else { 1.0 - u };
            let xi = x + dir * rand(seed, i as u64, k);
            p.line_to((xi, t + (b - t) * u));
        }
    };
    let nt = steps(top);
    for i in 0..=nt {
        let x = top.0 + (top.1 - top.0) * i as f64 / nt as f64;
        let q = (x, f(x).0);
        if i == 0 { p.move_to(q) } else { p.line_to(q) }
    }
    if torn.1 > 0.0 {
        tear(top.1, -torn.1, 91, p, true);
    }
    let nb = steps(bottom);
    for i in (0..=nb).rev() {
        let x = bottom.0 + (bottom.1 - bottom.0) * i as f64 / nb as f64;
        p.line_to((x, f(x).1));
    }
    if torn.0 > 0.0 {
        tear(bottom.0, torn.0, 92, p, false);
    }
    p.close_path();
}

/// A small polygon around `(x, y)`, `rx` along and `ry` across, wound like the bands (`hole`: the
/// other way, so the non-zero fill leaves it empty).
#[allow(clippy::too_many_arguments)]
fn blob(p: &mut BezPath, x: f64, y: f64, rx: f64, ry: f64, sides: usize, turn: f64, hole: bool) {
    for i in 0..sides {
        let k = if hole { sides - i } else { i };
        let t = turn + std::f64::consts::TAU * k as f64 / sides as f64;
        let q = Point::new(x + rx * t.cos(), y + ry * t.sin());
        if i == 0 { p.move_to(q) } else { p.line_to(q) }
    }
    p.close_path();
}

/// The faded ends: dots on a jittered grid about a page unit apart, each as large as the fade is
/// strong there, so they cover the band fully where the fade begins and vanish at the end.
fn fade_dots(p: &mut BezPath, set: &Set, noise: &Noise, a: f64, w: f64, edges: &dyn Fn(f64) -> (f64, f64)) {
    let (fs, fe) = set.fade;
    // The faded lengths in weights, and a cell about a page unit wide (coarser past the cap).
    let faded = (fs + fe) * a;
    let mut cell = (0.9 / w).clamp(0.035, 0.34);
    if faded / (cell * cell) > MAX_DOTS {
        cell = (faded / MAX_DOTS).sqrt();
    }
    let rows = (1.0 / cell).ceil().max(1.0) as u64;
    for (from, to, k) in [(0.0, fs, 0u64), (1.0 - fe, 1.0, 1u64)] {
        if to - from <= 1e-9 {
            continue;
        }
        let cols = (((to - from) * a / cell).ceil() as u64).min(MAX_DOTS as u64);
        for c in 0..cols {
            for r in 0..rows {
                let id = (k << 40) ^ (c << 16) ^ r;
                let x = from + (c as f64 + 0.5 + 0.7 * (rand(noise.seed, id, 60) - 0.5)) * cell / a;
                if !(0.0..=1.0).contains(&x) {
                    continue;
                }
                let f = fade_at(x, set.fade);
                if f >= 0.98 || f <= 0.02 {
                    continue;
                }
                let (top, bottom) = edges(x);
                let y = -0.5 + (r as f64 + 0.5 + 0.7 * (rand(noise.seed, id, 61) - 0.5)) * cell;
                if y < top || y > bottom {
                    continue;
                }
                let r0 = 0.95 * cell * f.powf(0.7) * (0.85 + 0.3 * rand(noise.seed, id, 62));
                let room = (y - top).min(bottom - y) + 0.35 * cell;
                let rad = r0.min(room).min(REACH - y.abs());
                if rad <= 0.0 {
                    continue;
                }
                blob(p, x, y, rad / a, rad, 6, rand(noise.seed, id, 63), false);
            }
        }
    }
}

/// Paper grain: holes on a jittered grid in the solid body `body`, never two in one cell and never
/// touching an edge (a hole outside the band would paint). Each row has its own slow noise, the
/// paper's tooth, so holes gather in streaks along the stroke, more of them towards the edges
/// (where less is pressed), larger where the tooth is deeper.
#[allow(clippy::too_many_arguments)]
fn grain(p: &mut BezPath, look: &Look, set: &Set, noise: &Noise, a: f64, w: f64, body: (f64, f64), edges: &dyn Fn(f64) -> (f64, f64)) {
    // The cell: a part of the weight, but between 0.5 and 8 page units.
    let mut cy = (look.cell * w).clamp(0.5, 8.0) / w;
    let mut cx = cy * look.streak;
    let area = (body.1 - body.0).max(0.0) * a;
    if area / (cx * cy) > MAX_DOTS {
        let k = (area / (cx * cy) / MAX_DOTS).sqrt();
        cy *= k;
        cx *= k;
    }
    let rows = (1.0 / cy).ceil().max(1.0) as u64 + 1;
    let cols = ((area / cx).ceil() as u64).min(MAX_DOTS as u64);
    let g = set.grain;
    for c in 0..cols {
        let xc = body.0 + (c as f64 + 0.5) * cx / a;
        let (tm, bm) = edges(xc.clamp(0.0, 1.0));
        let (mid, half) = ((tm + bm) / 2.0, ((bm - tm) / 2.0).max(1e-9));
        for r in 0..rows {
            let id = (c << 20) ^ r;
            // Each column shifted on its own, so the holes keep to no rows.
            let yc = -0.5 + (r as f64 + rand(noise.seed, c, 76)) * cy;
            let rel = ((yc - mid) / half).abs().min(1.0);
            let tooth = 0.65 * noise.at2(900, xc, look.tooth_len, yc, cy * 1.7) + 0.35 * rand(noise.seed, id, 70);
            let threshold = 1.0 - g * (0.72 + look.edge_bias * rel * rel * 0.4);
            if tooth <= threshold {
                continue;
            }
            let deep = ((tooth - threshold) / (1.0 - threshold).max(0.05)).clamp(0.0, 1.0).sqrt();
            let hy = cy * 0.5 * (0.4 + 0.55 * deep);
            let hx = (hy * look.streak * (0.6 + 0.8 * rand(noise.seed, id, 71))).min(cx * 0.48);
            // Centred in the cell with room to stay inside it.
            let jx = (cx / 2.0 - hx).max(0.0) * (2.0 * rand(noise.seed, id, 72) - 1.0);
            let jy = (cy / 2.0 - hy).max(0.0) * (2.0 * rand(noise.seed, id, 73) - 1.0);
            let x = xc + jx / a;
            let y = yc + jy;
            let (xa, xb) = (x - hx / a, x + hx / a);
            if xa < body.0 || xb > body.1 {
                continue;
            }
            let margin = 0.02;
            let (ta, ba) = edges(xa);
            let (tb, bb) = edges(xb);
            let (tx, bx) = edges(x);
            if y - hy < ta.max(tb).max(tx) + margin || y + hy > ba.min(bb).min(bx) - margin {
                continue;
            }
            speck(p, x, y, hx / a, hy, noise.seed, id);
        }
    }
}

/// An uneven hole around `(x, y)`, `rx` along and `ry` across, wound against the bands.
fn speck(p: &mut BezPath, x: f64, y: f64, rx: f64, ry: f64, seed: u32, id: u64) {
    const SIDES: u64 = 6;
    let turn = rand(seed, id, 74) * std::f64::consts::TAU;
    for i in 0..SIDES {
        let k = SIDES - i;
        let t = turn + std::f64::consts::TAU * k as f64 / SIDES as f64;
        let s = 0.6 + 0.4 * rand(seed, id, 75 + i);
        let q = Point::new(x + rx * s * t.cos(), y + ry * s * t.sin());
        if i == 0 { p.move_to(q) } else { p.line_to(q) }
    }
    p.close_path();
}

/// Dry brush: bristles side by side that run out of paint along the stroke. Each has its own
/// stiffness; where the paper's noise and the paint left are not enough it lifts, so the stroke
/// starts nearly solid, with a few streaks, and breaks into more and longer ones, from the edges in,
/// as it dries. Grain is how dry it gets; a fade dries it out to nothing.
fn dry(p: &mut BezPath, look: &Look, set: &Set, noise: &Noise, a: f64) {
    const BRISTLES: u64 = 18;
    let n = ((a * 6.0).ceil() as usize).clamp(64, 4_096);
    let o = set.organic;
    let dryness = set.grain;
    let spacing = 0.92 / (BRISTLES - 1) as f64;
    for j in 0..BRISTLES {
        let y0 = -0.46 + spacing * j as f64;
        let edge = y0.abs() / 0.46;
        let thick = spacing * (0.48 + 0.2 * rand(noise.seed, j, 80));
        let stiff = 0.25 + 0.45 * rand(noise.seed, j, 81) + 0.3 * edge * edge;
        let len = 2.5 + 3.0 * rand(noise.seed, j, 82);
        let contrast = 0.6 + 0.9 * o;
        // Paint left at `x`, less the bristle's stiffness: it paints where this is above 0.
        let left = |x: f64| {
            let f = fade_at(x, set.fade);
            let load = if set.ends { 1.05 - dryness * 1.0 * x.powf(1.1) } else { 1.05 - dryness * 0.5 };
            let load = load * f - (1.0 - f) * 0.8;
            let nz = 0.6 * noise.at(100 + j, x, len) + 0.4 * noise.at(300 + j / 3, x, 4.0);
            load - stiff + (nz - 0.5) * contrast
        };
        let shape = |x: f64, d: f64, run: (f64, f64)| {
            let env = envelope(x, set.taper).powf(look.tip);
            let swell = 1.0 + set.pressure * look.swell * (2.0 * noise.at(1, x, look.swell_len) - 1.0);
            let y = y0 * env.powf(0.6) * swell + o * 0.012 * (2.0 * noise.at(500 + j, x, 4.0) - 1.0);
            // Fuller where it has paint to spare, thinner where it is about to lift, and each
            // run's ends thin over a third of a weight.
            let ends = ((x - run.0).min(run.1 - x) * a / 0.33).clamp(0.0, 1.0).sqrt();
            let h = thick * (0.55 + d * 2.0).clamp(0.55, 1.45) * env.sqrt() * ends;
            (soft(y - h), soft(y + h))
        };
        // The runs where the bristle paints.
        let mut start: Option<usize> = None;
        for i in 0..=n + 1 {
            let x = i as f64 / n as f64;
            let on = i <= n && left(x) > 0.0;
            match (start, on) {
                (None, true) => start = Some(i),
                (Some(s), false) => {
                    let (xa, xb) = (s as f64 / n as f64, (i - 1) as f64 / n as f64);
                    if (xb - xa) * a >= 0.2 {
                        let run = (xa, xb);
                        let steps = (i - 1 - s).max(2);
                        let f = |x: f64| shape(x, left(x).max(0.0), run);
                        super::band(p, xa, xb, steps, f);
                    }
                    start = None;
                }
                _ => {}
            }
        }
    }
}

/// Brush `id`'s own Organic and Grain, 0..1 (`None`: not one of these brushes).
pub fn own(id: &str) -> Option<(f64, f64)> {
    look(id).map(|l| (l.organic, l.grain))
}

#[cfg(test)]
mod tests;
