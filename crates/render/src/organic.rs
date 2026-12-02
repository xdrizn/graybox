//! Graybox (G22): smooth noise for organic effects, and the Texture effect drawn with it.
//!
//! The noise is gradient noise in the layer's own coordinates: continuous, so it is a smooth
//! curve at any zoom and any export scale, never a grid of squares. Several octaves (each half the
//! size and half the strength of the one before) make it rough the way torn paper or dry ink is.
//! Values are hashed from the lattice point and a seed, so the same layer draws the same texture
//! in every render (canvas, Play, exports), however the view is cut or panned.

use figcraft_doc::Texture;
use figcraft_geom::Affine;
use tiny_skia::Pixmap;

/// A well-mixed 64-bit hash of a lattice point.
pub(crate) fn hash(ix: i64, iy: i64, seed: u32) -> u64 {
    let mut h = (ix as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (iy as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ u64::from(seed).wrapping_mul(0x1656_67B1_9E37_79F9);
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    h = h.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    h ^ (h >> 33)
}

/// √½, the diagonal gradients' parts.
const H: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// Sixteen unit gradients, evenly round the circle (no bias to the axes, so no grid shows).
const GRADS: [(f64, f64); 16] = [
    (1.0, 0.0),
    (0.923_879_532_5, 0.382_683_432_4),
    (H, H),
    (0.382_683_432_4, 0.923_879_532_5),
    (0.0, 1.0),
    (-0.382_683_432_4, 0.923_879_532_5),
    (-H, H),
    (-0.923_879_532_5, 0.382_683_432_4),
    (-1.0, 0.0),
    (-0.923_879_532_5, -0.382_683_432_4),
    (-H, -H),
    (-0.382_683_432_4, -0.923_879_532_5),
    (0.0, -1.0),
    (0.382_683_432_4, -0.923_879_532_5),
    (H, -H),
    (0.923_879_532_5, -0.382_683_432_4),
];

/// Lattice coordinates past this are folded back (the noise repeats every 2²⁴ cells: far past any
/// layer), so a huge coordinate never loses the fraction that makes the noise smooth.
const WRAP: f64 = 16_777_216.0;

/// Gradient noise at (x, y) in lattice units: smooth, about -1..1, 0 on every lattice point.
pub(crate) fn gradient(x: f64, y: f64, seed: u32) -> f64 {
    if !(x.is_finite() && y.is_finite()) {
        return 0.0;
    }
    let (x, y) = (x.rem_euclid(WRAP), y.rem_euclid(WRAP));
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let (ix, iy) = (x0 as i64, y0 as i64);
    let wrap = |i: i64| if i >= WRAP as i64 { 0 } else { i };
    let corner = |cx: i64, cy: i64, dx: f64, dy: f64| {
        let g = GRADS.get((hash(wrap(cx), wrap(cy), seed) & 15) as usize).copied().unwrap_or((1.0, 0.0));
        g.0 * dx + g.1 * dy
    };
    let fade = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (u, v) = (fade(fx), fade(fy));
    let a = corner(ix, iy, fx, fy);
    let b = corner(ix + 1, iy, fx - 1.0, fy);
    let c = corner(ix, iy + 1, fx, fy - 1.0);
    let d = corner(ix + 1, iy + 1, fx - 1.0, fy - 1.0);
    let top = a + (b - a) * u;
    let bottom = c + (d - c) * u;
    // 2D gradient noise stays within ±√½: scaled to about ±1.
    (top + (bottom - top) * v) * std::f64::consts::SQRT_2
}

/// `octaves` of [`gradient`] noise, each twice as fine and half as strong as the one before,
/// about -1..1.
pub(crate) fn fractal(x: f64, y: f64, seed: u32, octaves: u32) -> f64 {
    let (mut sum, mut amp, mut freq, mut total) = (0.0, 1.0, 1.0, 0.0);
    for o in 0..octaves.max(1) {
        sum += amp * gradient(x * freq, y * freq, seed.wrapping_add(o.wrapping_mul(0x9E37_79B9)));
        total += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    if total > 0.0 { sum / total } else { 0.0 }
}

/// Local positions are rounded to 1 / `STEPS` of a unit before the noise reads them: a view whose
/// origin is a whole number of pixels off (a patch, a band, a pan) reaches the same page point
/// with another rounding error, and must draw the same pixel.
const STEPS: f64 = 1_048_576.0;

pub(crate) fn snap(v: f64) -> f64 {
    (v * STEPS).round() / STEPS
}

/// How many octaves the texture's edge has: its size, then half, a quarter and an eighth of it.
const TEXTURE_OCTAVES: u32 = 4;

/// The texture's displacement is this many times the raw noise, then capped at the radius: most
/// of the edge moves a good part of the radius, and nothing moves further than it.
const TEXTURE_GAIN: f64 = 2.0;

/// Tiles of this many pixels a side: a tile whose pixels, and those within the radius around
/// it, are all the same (a flat fill's inside, the clear page round it) can't change.
const TILE: usize = 32;

/// The Texture effect: each pixel of `layer` (local units → layer pixels `xf`, `scale` pixels a
/// document unit) shows the layer's colour a little way off, moved by smooth noise of the
/// texture's size, at most its radius. Edges come out torn and organic, with specks past them;
/// the inside of a flat fill stays flat. Clipped to the shape, nothing goes past the layer's own
/// pixels.
pub fn texture(layer: &mut Pixmap, t: &Texture, xf: Affine, scale: f64, seed: u32) {
    let r = t.radius.abs() * scale;
    if !(r.is_finite() && r >= 0.25) {
        return;
    }
    let r = r.min(2048.0);
    let (sx, sy) = t.grain();
    // A lattice cell of the size: the edge's largest bumps are about the size apart.
    let (lx, ly) = (sx, sy);
    let inv = xf.inverse();
    let m = inv.as_coeffs();
    if !m.iter().all(|v| v.is_finite()) {
        return;
    }
    let (w, h) = (layer.width() as usize, layer.height() as usize);
    let src = layer.data().to_vec();
    let reach = r.ceil() as usize + 1;
    let field = Field { src: &src, w, h, m, cell: (lx, ly), r, seed, clip: t.clip_to_shape, reach };
    let band = TILE * w * 4;
    let dst = layer.data_mut();
    let run = |(ty, out): (usize, &mut [u8])| field.band(ty, out);
    // Bands of tiles in parallel on the desktop (a large layer is millions of pixels).
    #[cfg(not(target_arch = "wasm32"))]
    {
        use rayon::prelude::*;
        dst.par_chunks_mut(band.max(4)).enumerate().for_each(run);
    }
    #[cfg(target_arch = "wasm32")]
    dst.chunks_mut(band.max(4)).enumerate().for_each(run);
}

/// What one texture reads: the layer's pixels before, and how its pixels map to the noise.
struct Field<'a> {
    src: &'a [u8],
    w: usize,
    h: usize,
    /// Layer pixels → local units.
    m: [f64; 6],
    /// The lattice cell, local units across and down.
    cell: (f64, f64),
    /// The radius, pixels.
    r: f64,
    seed: u32,
    clip: bool,
    /// Whole pixels a result can come from, around it.
    reach: usize,
}

impl Field<'_> {
    fn px(&self, x: usize, y: usize) -> [u8; 4] {
        let i = (y * self.w + x) * 4;
        self.src.get(i..i + 4).and_then(|s| <[u8; 4]>::try_from(s).ok()).unwrap_or([0; 4])
    }

    /// Whether every pixel within the radius of tile (x0..x1, y0..y1) is the same, so the tile
    /// stays as it is.
    fn flat(&self, x0: usize, x1: usize, y0: usize, y1: usize) -> bool {
        let (ax, bx) = (x0.saturating_sub(self.reach), (x1 + self.reach).min(self.w));
        let (ay, by) = (y0.saturating_sub(self.reach), (y1 + self.reach).min(self.h));
        // A tile near the layer's side reads past it (clear), unless it's clear itself.
        let edge = x0 < self.reach || y0 < self.reach || x1 + self.reach > self.w || y1 + self.reach > self.h;
        let first = self.px(ax, ay);
        if edge && first != [0; 4] {
            return false;
        }
        (ay..by).all(|y| self.src.get((y * self.w + ax) * 4..(y * self.w + bx) * 4).is_some_and(|row| row.chunks_exact(4).all(|p| p == first)))
    }

    /// Rows `ty * TILE ..` of the result into `out`.
    fn band(&self, ty: usize, out: &mut [u8]) {
        let y0 = ty * TILE;
        let rows = out.len() / (self.w * 4).max(1);
        let y1 = (y0 + rows).min(self.h);
        let mut x0 = 0;
        while x0 < self.w {
            let x1 = (x0 + TILE).min(self.w);
            if !self.flat(x0, x1, y0, y1) {
                for y in y0..y1 {
                    for x in x0..x1 {
                        let p = self.at(x, y);
                        let i = ((y - y0) * self.w + x) * 4;
                        if let Some(d) = out.get_mut(i..i + 4) {
                            d.copy_from_slice(&p);
                        }
                    }
                }
            }
            x0 = x1;
        }
    }

    /// The textured pixel at (x, y).
    fn at(&self, x: usize, y: usize) -> [u8; 4] {
        let (px, py) = (x as f64 + 0.5, y as f64 + 0.5);
        let [a, b, c, d, e, f] = self.m;
        let (ux, uy) = (snap(a * px + c * py + e), snap(b * px + d * py + f));
        let (nx, ny) = (ux / self.cell.0, uy / self.cell.1);
        let mut dx = fractal(nx, ny, self.seed, TEXTURE_OCTAVES) * TEXTURE_GAIN;
        let mut dy = fractal(nx + 31.7, ny - 17.3, self.seed ^ 0x5EED_7E57, TEXTURE_OCTAVES) * TEXTURE_GAIN;
        let len = (dx * dx + dy * dy).sqrt();
        if len > 1.0 {
            dx /= len;
            dy /= len;
        }
        let mut p = self.bilinear(px + dx * self.r - 0.5, py + dy * self.r - 0.5);
        if self.clip {
            let keep = u32::from(self.px(x, y)[3]);
            p = p.map(|c| ((u32::from(c) * keep + 127) / 255) as u8);
        }
        p
    }

    /// The layer's colour at pixel position (x, y) (pixel centres on whole numbers), blended
    /// from the four pixels round it; clear past the layer's sides.
    fn bilinear(&self, x: f64, y: f64) -> [u8; 4] {
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (ix, iy) = (x0 as i64, y0 as i64);
        let get = |cx: i64, cy: i64| -> [f64; 4] {
            if cx < 0 || cy < 0 || cx >= self.w as i64 || cy >= self.h as i64 {
                return [0.0; 4];
            }
            self.px(cx as usize, cy as usize).map(f64::from)
        };
        let (p00, p10, p01, p11) = (get(ix, iy), get(ix + 1, iy), get(ix, iy + 1), get(ix + 1, iy + 1));
        let mut out = [0u8; 4];
        for (k, o) in out.iter_mut().enumerate() {
            let top = p00[k] + (p10[k] - p00[k]) * fx;
            let bottom = p01[k] + (p11[k] - p01[k]) * fx;
            *o = (top + (bottom - top) * fy).round().clamp(0.0, 255.0) as u8;
        }
        // Premultiplied: a colour never above its alpha.
        let a = out[3];
        for c in out.iter_mut().take(3) {
            *c = (*c).min(a);
        }
        out
    }
}
