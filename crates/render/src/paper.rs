//! Graybox (G22): the Paper effect. Soft organic patches over the layer's own pixels: lighter and
//! darker, more and less opaque, and with colour variation, tinted apart. The patches are smooth
//! noise in the layer's own coordinates (see [`crate::organic`]), warped so they wander like stains
//! rather than blobs on a grid: the same in every render, at any zoom and any export scale.

use figcraft_doc::Paper;
use figcraft_geom::Affine;
use tiny_skia::Pixmap;

use crate::organic::{fractal, snap};

/// Octaves of the patches' lightness and opacity: from the patch down to a sixteenth of it, the
/// fine mottling of paper.
const OCTAVES: u32 = 5;

/// How far the warp moves the patches (in patches).
const WARP: f64 = 0.3;

/// Draws `p` over `layer`'s pixels (local units → layer pixels `xf`).
pub fn paper(layer: &mut Pixmap, p: &Paper, xf: Affine) {
    let p = p.sanitized();
    let full = p.opacity_min >= 1.0 && p.contrast <= 0.0 && p.color_variation <= 0.0;
    if full {
        return;
    }
    let inv = xf.inverse();
    let m = inv.as_coeffs();
    if !m.iter().all(|v| v.is_finite()) {
        return;
    }
    let w = layer.width() as usize;
    let sheet = Sheet { p, m };
    let row = (w * 4).max(4);
    let run = |(y, out): (usize, &mut [u8])| sheet.row(y, out);
    // Rows in parallel on the desktop (a large layer is millions of pixels).
    #[cfg(not(target_arch = "wasm32"))]
    {
        use rayon::prelude::*;
        layer.data_mut().par_chunks_mut(row).enumerate().for_each(run);
    }
    #[cfg(target_arch = "wasm32")]
    layer.data_mut().chunks_mut(row).enumerate().for_each(run);
}

/// One Paper effect and how its layer's pixels map to the layer's own units.
struct Sheet {
    p: Paper,
    m: [f64; 6],
}

/// The seeds of the noises one Paper draws from its own seed.
fn seeds(seed: u32) -> [u32; 7] {
    let base = seed.wrapping_mul(0x2545_F491);
    std::array::from_fn(|i| base ^ (0x51A0_0000 + i as u32).wrapping_mul(0x9E37_79B9))
}

impl Sheet {
    fn row(&self, y: usize, out: &mut [u8]) {
        let s = seeds(self.p.seed);
        let [a, b, c, d, e, f] = self.m;
        let py = y as f64 + 0.5;
        for (x, px) in out.chunks_exact_mut(4).enumerate() {
            let al = px.get(3).copied().unwrap_or(0);
            if al == 0 {
                continue;
            }
            let pxx = x as f64 + 0.5;
            let (ux, uy) = (snap(a * pxx + c * py + e) / self.p.scale, snap(b * pxx + d * py + f) / self.p.scale);
            // Warped: the patches wander like stains.
            let wx = fractal(ux * 0.5 + 5.2, uy * 0.5 + 1.3, s[0], 2);
            let wy = fractal(ux * 0.5 + 1.7, uy * 0.5 + 9.2, s[1], 2);
            let (qx, qy) = (ux + WARP * wx, uy + WARP * wy);
            let light = (fractal(qx, qy, s[2], OCTAVES) * 1.6).clamp(-1.0, 1.0);
            let thick = (fractal(qx * 1.3 + 3.1, qy * 1.3 + 7.7, s[3], OCTAVES - 1) * 1.4 + 1.0) / 2.0;
            let thick = thick.clamp(0.0, 1.0);
            let thick = thick * thick * (3.0 - 2.0 * thick);
            let opacity = self.p.opacity_min + (self.p.opacity_max - self.p.opacity_min) * thick;
            let t = self.p.contrast * light;
            let af = f64::from(al);
            let mut rgb = [0.0f64; 3];
            for (k, v) in rgb.iter_mut().enumerate() {
                let ch = f64::from(px.get(k).copied().unwrap_or(0));
                // Premultiplied: lighter towards the alpha (white), darker towards 0.
                let mut ch = if t >= 0.0 { ch + (af - ch) * t } else { ch * (1.0 + t) };
                if self.p.color_variation > 0.0 {
                    let tint = fractal(qx * 0.7 + 11.0 * k as f64, qy * 0.7 - 7.0 * k as f64, s[4 + k], 2);
                    ch *= 1.0 + self.p.color_variation * 0.6 * tint;
                }
                *v = ch.clamp(0.0, af);
            }
            let q = |v: f64| (v * opacity).round().clamp(0.0, 255.0) as u8;
            if let Some(o) = px.get_mut(0..4) {
                o.copy_from_slice(&[q(rgb[0]), q(rgb[1]), q(rgb[2]), q(af)]);
            }
        }
    }
}
