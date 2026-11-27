//! Moving, scaling and turning a piece of a painting (G18.7).
//!
//! A piece is lifted off the layer ([`lift`]), carried through a [`Matrix`] and laid back
//! ([`placed`], [`lay`]). Its pixels are made anew once, when it lands: a move by whole pixels, a
//! flip and a quarter turn copy them exactly; anything else takes each new pixel from the four
//! nearest old ones (bilinear), and when the piece shrinks from as many spots inside the new pixel
//! as it takes not to skip any old one. The piece's own edge stays as sharp as it was: a new pixel
//! there shows as much of the piece as lies on it, with no fade added. All of it in premultiplied
//! colour, so a soft edge keeps its colour.

use crate::raster::{Raster, Rect};
use crate::select::Mask;
use crate::stroke::Patch;

/// Where a point of the layer goes: `x' = a·x + c·y + e`, `y' = b·x + d·y + f` (pixels from the
/// layer's top left corner).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

/// The most spots a side of a new pixel is sampled at when a piece shrinks.
const MAX_SPOTS: usize = 8;

impl Matrix {
    pub const IDENTITY: Matrix = Matrix { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };

    /// A matrix from `[a, b, c, d, e, f]`. None for one that is not finite, is out of all
    /// proportion, or flattens the piece to nothing.
    pub fn new(v: [f64; 6]) -> Option<Matrix> {
        let [a, b, c, d, e, f] = v;
        let m = Matrix { a, b, c, d, e, f };
        let sane = v.iter().all(|n| n.is_finite() && n.abs() <= 1e7);
        (sane && (a * d - b * c).abs() >= 1e-6).then_some(m)
    }

    pub fn to_array(&self) -> [f64; 6] {
        [self.a, self.b, self.c, self.d, self.e, self.f]
    }

    pub fn translate(dx: f64, dy: f64) -> Matrix {
        Matrix { e: dx, f: dy, ..Matrix::IDENTITY }
    }

    /// Scales by `sx`, `sy` with the point `cx`, `cy` staying where it is.
    pub fn scale_about(sx: f64, sy: f64, cx: f64, cy: f64) -> Matrix {
        Matrix { a: sx, b: 0.0, c: 0.0, d: sy, e: cx - sx * cx, f: cy - sy * cy }
    }

    /// Turns by `angle` radians (clockwise on screen) round the point `cx`, `cy`.
    pub fn rotate_about(angle: f64, cx: f64, cy: f64) -> Matrix {
        let (s, c) = angle.sin_cos();
        // (whole quarter turns are exact)
        let snap = |v: f64| {
            if v.abs() < 1e-12 {
                0.0
            } else if (v.abs() - 1.0).abs() < 1e-12 {
                v.signum()
            } else {
                v
            }
        };
        let (s, c) = (snap(s), snap(c));
        Matrix { a: c, b: s, c: -s, d: c, e: cx - c * cx + s * cy, f: cy - s * cx - c * cy }
    }

    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        (self.a * x + self.c * y + self.e, self.b * x + self.d * y + self.f)
    }

    /// This one first, then `next`.
    pub fn then(&self, next: &Matrix) -> Matrix {
        Matrix {
            a: next.a * self.a + next.c * self.b,
            b: next.b * self.a + next.d * self.b,
            c: next.a * self.c + next.c * self.d,
            d: next.b * self.c + next.d * self.d,
            e: next.a * self.e + next.c * self.f + next.e,
            f: next.b * self.e + next.d * self.f + next.f,
        }
    }

    pub fn inverse(&self) -> Option<Matrix> {
        let det = self.a * self.d - self.b * self.c;
        if !det.is_finite() || det.abs() < 1e-12 {
            return None;
        }
        let (a, b, c, d) = (self.d / det, -self.b / det, -self.c / det, self.a / det);
        Some(Matrix { a, b, c, d, e: -(a * self.e + c * self.f), f: -(b * self.e + d * self.f) })
    }

    pub fn is_identity(&self) -> bool {
        self.to_array().iter().zip(Matrix::IDENTITY.to_array()).all(|(v, i)| (v - i).abs() < 1e-9)
    }

    /// Whether every pixel lands exactly on a pixel: whole-pixel moves, flips and quarter turns.
    pub fn is_exact(&self) -> bool {
        let unit = |v: f64| v.abs() < 1e-9 || (v.abs() - 1.0).abs() < 1e-9;
        let whole = |v: f64| (v - v.round()).abs() < 1e-6;
        [self.a, self.b, self.c, self.d].into_iter().all(unit) && whole(self.e) && whole(self.f)
    }

    /// How many spots a side of a new pixel is sampled at.
    fn spots(&self) -> usize {
        let least = self.a.hypot(self.b).min(self.c.hypot(self.d));
        if least.is_finite() && least > 0.0 { ((1.0 / least).ceil() as usize).clamp(1, MAX_SPOTS) } else { MAX_SPOTS }
    }
}

/// Pixels to take new ones from: `channels` bytes each (premultiplied colour, or one of a
/// selection), rows top to bottom.
struct Source<'a> {
    data: &'a [u8],
    width: usize,
    height: usize,
    channels: usize,
}

impl Source<'_> {
    /// Adds to `sum` the value at `u`, `v` (pixels from the source's top left, a pixel's middle
    /// at its half), weighed between the four pixels round it. `reach` is how much of the source a
    /// new pixel spans each way: at the source's edge the value counts for as much of that span as
    /// lies on the source, so the edge is as sharp after as before. Nothing outside the source.
    fn add(&self, u: f64, v: f64, reach: (f64, f64), sum: &mut [f32; 4]) {
        let on = |at: f64, span: f64, size: usize| ((at + span / 2.0).min(size as f64) - (at - span / 2.0).max(0.0)) / span;
        let cover = (on(u, reach.0, self.width).clamp(0.0, 1.0) * on(v, reach.1, self.height).clamp(0.0, 1.0)) as f32;
        if cover.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
            return;
        }
        let (fu, fv) = (u - 0.5, v - 0.5);
        let (x0, y0) = (fu.floor(), fv.floor());
        let (tx, ty) = ((fu - x0) as f32, (fv - y0) as f32);
        let (most_x, most_y) = (self.width.saturating_sub(1) as i64, self.height.saturating_sub(1) as i64);
        for (dy, wy) in [(0i64, 1.0 - ty), (1, ty)] {
            for (dx, wx) in [(0i64, 1.0 - tx), (1, tx)] {
                let w = wx * wy * cover;
                if w <= 0.0 {
                    continue;
                }
                // (past the edge the last pixel goes on: its colour is not mixed with nothing)
                let (x, y) = ((x0 as i64 + dx).clamp(0, most_x), (y0 as i64 + dy).clamp(0, most_y));
                let i = (y as usize * self.width + x as usize) * self.channels;
                let Some(p) = self.data.get(i..i + self.channels) else { continue };
                for (s, &c) in sum.iter_mut().zip(p) {
                    *s += w * f32::from(c);
                }
            }
        }
    }

    /// The pixel that holds the point `u`, `v` (none outside the source).
    fn pixel(&self, u: f64, v: f64) -> Option<&[u8]> {
        if !(u >= 0.0 && v >= 0.0 && u < self.width as f64 && v < self.height as f64) {
            return None;
        }
        let i = (v as usize * self.width + u as usize) * self.channels;
        self.data.get(i..i + self.channels)
    }
}

/// Runs `row(y, pixels)` for every row of `out` (each `row_len` bytes), on several threads when
/// there is enough of it to be worth them.
pub(crate) fn rows(out: &mut [u8], row_len: usize, row: impl Fn(usize, &mut [u8]) + Sync) {
    if row_len == 0 {
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
        if threads > 1 && out.len() >= 1 << 18 {
            let per = (out.len() / row_len).div_ceil(threads).max(1);
            std::thread::scope(|s| {
                for (band, part) in out.chunks_mut(per * row_len).enumerate() {
                    let row = &row;
                    s.spawn(move || {
                        for (y, pixels) in part.chunks_mut(row_len).enumerate() {
                            row(band * per + y, pixels);
                        }
                    });
                }
            });
            return;
        }
    }
    for (y, pixels) in out.chunks_mut(row_len).enumerate() {
        row(y, pixels);
    }
}

/// The box of a layer `width` × `height` that a picture `w` × `h` at `at` lands on through `m`.
fn landing(size: (u32, u32), at: (i64, i64), m: &Matrix, width: u32, height: u32) -> Option<Rect> {
    let (x0, y0) = (at.0 as f64, at.1 as f64);
    let (x1, y1) = (x0 + f64::from(size.0), y0 + f64::from(size.1));
    let corners = [m.apply(x0, y0), m.apply(x1, y0), m.apply(x1, y1), m.apply(x0, y1)];
    let (mut lo, mut hi) = ((f64::INFINITY, f64::INFINITY), (f64::NEG_INFINITY, f64::NEG_INFINITY));
    for (x, y) in corners {
        (lo, hi) = ((lo.0.min(x), lo.1.min(y)), (hi.0.max(x), hi.1.max(y)));
    }
    if !(lo.0.is_finite() && lo.1.is_finite() && hi.0.is_finite() && hi.1.is_finite()) {
        return None;
    }
    let side = |lo: f64, hi: f64, most: u32| {
        let (a, b) = ((lo + 1e-6).floor().clamp(0.0, f64::from(most)) as u32, (hi - 1e-6).ceil().clamp(0.0, f64::from(most)) as u32);
        (a, b.saturating_sub(a))
    };
    let ((x, w), (y, h)) = (side(lo.0, hi.0, width), side(lo.1, hi.1, height));
    (w > 0 && h > 0).then(|| Rect::new(x, y, w, h))
}

/// The pixels of the box `out` of the layer, taken from `src` (which lies at `at`) through `m`.
fn resample(src: &Source, at: (i64, i64), m: &Matrix, out: Rect) -> Option<Vec<u8>> {
    let inv = m.inverse()?;
    let ch = src.channels.clamp(1, 4);
    let mut pixels = vec![0u8; (out.width as usize).checked_mul(out.height as usize)?.checked_mul(ch)?];
    let (ax, ay) = (at.0 as f64, at.1 as f64);
    if m.is_exact() {
        rows(&mut pixels, out.width as usize * ch, |y, row| {
            for (x, px) in row.chunks_exact_mut(ch).enumerate() {
                let (u, v) = inv.apply(f64::from(out.x) + x as f64 + 0.5, f64::from(out.y) + y as f64 + 0.5);
                if let Some(p) = src.pixel(u - ax, v - ay) {
                    px.copy_from_slice(p);
                }
            }
        });
        return Some(pixels);
    }
    let n = m.spots();
    let share = 1.0 / (n * n) as f32;
    // how much of the source one spot of a new pixel spans
    let reach = ((inv.a.abs() + inv.c.abs()) / n as f64, (inv.b.abs() + inv.d.abs()) / n as f64);
    rows(&mut pixels, out.width as usize * ch, |y, row| {
        for (x, px) in row.chunks_exact_mut(ch).enumerate() {
            let mut sum = [0f32; 4];
            for sy in 0..n {
                for sx in 0..n {
                    let (ox, oy) = ((sx as f64 + 0.5) / n as f64, (sy as f64 + 0.5) / n as f64);
                    let (u, v) = inv.apply(f64::from(out.x) + x as f64 + ox, f64::from(out.y) + y as f64 + oy);
                    src.add(u - ax, v - ay, reach, &mut sum);
                }
            }
            for (p, s) in px.iter_mut().zip(sum) {
                *p = (s * share).round().clamp(0.0, 255.0) as u8;
            }
        }
    });
    Some(pixels)
}

/// What is selected of `layer`, lifted off it: the piece (the box round what is painted of it, at
/// its place on the layer) and the layer as it is left. With no selection the whole painting is
/// the piece. None when nothing painted is selected, or the selection is of another size.
pub fn lift(layer: &Raster, mask: Option<&Mask>) -> Option<(Patch, Raster)> {
    let Some(mask) = mask else {
        let used = layer.used()?;
        let left = Raster::new(layer.width(), layer.height())?;
        return Some((Patch { x: used.x, y: used.y, raster: layer.crop(used)? }, left));
    };
    if (mask.width(), mask.height()) != (layer.width(), layer.height()) {
        return None;
    }
    let b = mask.bounds()?;
    let cover = mask.part(b);
    let there = layer.crop(b)?;
    let taken = there.covered(&cover)?;
    let used = taken.used()?;
    let rest: Vec<u8> = cover.iter().map(|m| 255 - m).collect();
    let mut left = layer.clone();
    left.put(i64::from(b.x), i64::from(b.y), &there.covered(&rest)?);
    Some((Patch { x: b.x + used.x, y: b.y + used.y, raster: taken.crop(used)? }, left))
}

/// `piece` (which lies at `at` of a layer `width` × `height`) carried through `m`: the box of the
/// layer it lands on and its pixels there. None when it lands off the layer.
pub fn placed(piece: &Raster, at: (i64, i64), m: &Matrix, width: u32, height: u32) -> Option<Patch> {
    let out = landing((piece.width(), piece.height()), at, m, width, height)?;
    let (w, h) = (piece.width() as usize, piece.height() as usize);
    let raster = if m.is_exact() {
        Raster::from_rgba(out.width, out.height, resample(&Source { data: piece.rgba(), width: w, height: h, channels: 4 }, at, m, out)?)?
    } else {
        let pre = piece.premultiplied();
        Raster::from_premultiplied(out.width, out.height, resample(&Source { data: &pre, width: w, height: h, channels: 4 }, at, m, out)?)?
    };
    let used = raster.used()?;
    Some(Patch { x: out.x + used.x, y: out.y + used.y, raster: raster.crop(used)? })
}

/// The selection `mask` carried through `m`, as the pixels under it are by [`placed`].
pub fn moved(mask: &Mask, m: &Matrix) -> Option<Mask> {
    let (width, height) = (mask.width(), mask.height());
    let Some(b) = mask.bounds() else { return Mask::new(width, height) };
    let (w, bw) = (width as usize, b.width as usize);
    let part = mask.part(b);
    let at = (i64::from(b.x), i64::from(b.y));
    let Some(out) = landing((b.width, b.height), at, m, width, height) else { return Mask::new(width, height) };
    let pixels = resample(&Source { data: &part, width: bw, height: b.height as usize, channels: 1 }, at, m, out)?;
    let mut data = vec![0u8; w * height as usize];
    for (y, row) in pixels.chunks_exact(out.width as usize).enumerate() {
        let i = (out.y as usize + y) * w + out.x as usize;
        if let Some(dst) = data.get_mut(i..i + row.len()) {
            dst.copy_from_slice(row);
        }
    }
    Mask::from_data(width, height, data)
}

/// Lays `piece` over `layer`, as a layer above it would show (the part that fits). Whether any
/// pixel changed.
pub fn lay(layer: &mut Raster, piece: &Patch) -> bool {
    let b = Rect::new(piece.x, piece.y, piece.raster.width(), piece.raster.height()).intersect(layer.bounds());
    let (Some(under), Some(top)) =
        (layer.crop(b), piece.raster.crop(Rect::new(b.x.saturating_sub(piece.x), b.y.saturating_sub(piece.y), b.width, b.height)))
    else {
        return false;
    };
    let mut out = under.rgba().to_vec();
    for (o, t) in out.chunks_exact_mut(4).zip(top.rgba().chunks_exact(4)) {
        let (at, ab) = (u32::from(t.get(3).copied().unwrap_or(0)), u32::from(o.get(3).copied().unwrap_or(0)));
        if at == 0 {
            continue;
        }
        if at == 255 || ab == 0 {
            o.copy_from_slice(t);
            continue;
        }
        // (weights out of 255 × 255)
        let (wt, wb) = (at * 255, ab * (255 - at));
        let alpha = wt + wb;
        for (co, ct) in o.iter_mut().zip(t).take(3) {
            *co = ((u32::from(*ct) * wt + u32::from(*co) * wb + alpha / 2) / alpha).min(255) as u8;
        }
        if let Some(a) = o.get_mut(3) {
            *a = ((alpha + 127) / 255).min(255) as u8;
        }
    }
    Raster::from_rgba(b.width, b.height, out).is_some_and(|r| layer.put(i64::from(b.x), i64::from(b.y), &r))
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: [u8; 4] = [255, 0, 0, 255];
    const G: [u8; 4] = [0, 255, 0, 255];
    const B: [u8; 4] = [0, 0, 255, 255];
    const O: [u8; 4] = [0; 4];

    fn picture(w: u32, h: u32, px: &[[u8; 4]]) -> Raster {
        Raster::from_rgba(w, h, px.concat()).unwrap()
    }

    fn at(layer: &Raster, patch: &Patch, x: u32, y: u32) -> [u8; 4] {
        let _ = layer;
        if x < patch.x || y < patch.y {
            return O;
        }
        patch.raster.pixel(x - patch.x, y - patch.y)
    }

    #[test]
    fn a_move_by_whole_pixels_copies_every_pixel() {
        // (a soft, faint pixel too: it must not go through any rounding)
        let piece = picture(2, 2, &[R, G, B, [200, 100, 50, 3]]);
        let p = placed(&piece, (1, 1), &Matrix::translate(3.0, 2.0), 10, 10).unwrap();
        assert_eq!((p.x, p.y), (4, 3));
        assert_eq!(p.raster, piece);
        // partly off the layer: what fits
        let p = placed(&piece, (1, 1), &Matrix::translate(-2.0, 0.0), 10, 10).unwrap();
        assert_eq!((p.x, p.y, p.raster.width()), (0, 1, 1));
        assert_eq!(p.raster.pixel(0, 0), G);
        assert!(placed(&piece, (1, 1), &Matrix::translate(50.0, 0.0), 10, 10).is_none());
    }

    #[test]
    fn flips_and_quarter_turns_copy_every_pixel() {
        // R G B
        // . . G
        let piece = picture(3, 2, &[R, G, B, O, O, G]);
        let layer = Raster::new(10, 10).unwrap();
        // flipped left to right about the piece's middle (x = 3.5)
        let p = placed(&piece, (2, 4), &Matrix::scale_about(-1.0, 1.0, 3.5, 5.0), 10, 10).unwrap();
        assert_eq!((p.x, p.y), (2, 4));
        assert_eq!(p.raster, picture(3, 2, &[B, G, R, G, O, O]));
        // a quarter turn clockwise round 3, 5: the top row becomes the right column
        let p = placed(&piece, (2, 4), &Matrix::rotate_about(std::f64::consts::FRAC_PI_2, 3.0, 5.0), 10, 10).unwrap();
        assert_eq!((p.x, p.y, p.raster.width(), p.raster.height()), (2, 4, 2, 3));
        assert_eq!(p.raster, picture(2, 3, &[O, R, O, G, G, B]));
        assert_eq!(at(&layer, &p, 3, 4), R);
        // four quarter turns are where it started
        let mut m = Matrix::IDENTITY;
        for _ in 0..4 {
            m = m.then(&Matrix::rotate_about(std::f64::consts::FRAC_PI_2, 3.0, 5.0));
        }
        assert!(m.is_identity());
    }

    #[test]
    fn a_piece_made_larger_keeps_flat_colour_flat_and_its_edges_in_place() {
        let piece = picture(2, 2, &[R, R, R, R]);
        // twice the size about its top left corner (4, 4): it covers 4..8
        let p = placed(&piece, (4, 4), &Matrix::scale_about(2.0, 2.0, 4.0, 4.0), 16, 16).unwrap();
        assert_eq!((p.x, p.y, p.raster.width(), p.raster.height()), (4, 4, 4, 4));
        // (up to its edge: a sharp edge stays sharp)
        assert_eq!(p.raster, picture(4, 4, &[R; 16]));
        // moved half a pixel, its edge pixels are half covered and still red
        let p = placed(&piece, (4, 4), &Matrix::translate(0.5, 0.0), 16, 16).unwrap();
        assert_eq!((p.x, p.raster.width()), (4, 3));
        assert_eq!(p.raster.pixel(0, 0), [255, 0, 0, 128]);
        assert_eq!(p.raster.pixel(1, 0), R);
        assert_eq!(p.raster.pixel(2, 1), [255, 0, 0, 128]);
    }

    #[test]
    fn a_piece_made_smaller_mixes_the_pixels_it_covers() {
        // a checker of black and white, 8 × 8: at half the size every pixel is the grey between
        let k = [0, 0, 0, 255];
        let w = [255, 255, 255, 255];
        let px: Vec<[u8; 4]> = (0..64).map(|i| if (i % 8 + i / 8) % 2 == 0 { k } else { w }).collect();
        let piece = picture(8, 8, &px);
        let p = placed(&piece, (0, 0), &Matrix::scale_about(0.5, 0.5, 0.0, 0.0), 16, 16).unwrap();
        assert_eq!((p.raster.width(), p.raster.height()), (4, 4));
        for y in 0..4 {
            for x in 0..4 {
                let [r, g, b, a] = p.raster.pixel(x, y);
                assert!(r.abs_diff(128) <= 2 && g == r && b == r && a == 255, "{x}, {y}: {r} {a}");
            }
        }
        // at a quarter of the size too (no pixel is skipped)
        let p = placed(&piece, (0, 0), &Matrix::scale_about(0.25, 0.25, 0.0, 0.0), 16, 16).unwrap();
        assert!(p.raster.pixel(1, 1)[0].abs_diff(128) <= 2);
    }

    #[test]
    fn a_turn_keeps_the_amount_of_paint_and_soft_edges_keep_their_colour() {
        let piece = picture(20, 20, &[R; 400]);
        let p = placed(&piece, (20, 20), &Matrix::rotate_about(0.5, 30.0, 30.0), 60, 60).unwrap();
        let sum: f64 = p.raster.rgba().chunks_exact(4).map(|c| f64::from(c[3]) / 255.0).sum();
        assert!((sum - 400.0).abs() < 6.0, "the area stays about 400 pixels: {sum}");
        for c in p.raster.rgba().chunks_exact(4).filter(|c| c[3] > 8) {
            assert!(c[0] >= 250 && c[1] == 0 && c[2] == 0, "red stays red at the soft edge: {c:?}");
        }
        assert_eq!(at(&Raster::new(60, 60).unwrap(), &p, 30, 30), R);
    }

    #[test]
    fn lifting_takes_what_is_selected_and_leaves_the_rest() {
        // R G
        // B .
        let layer = picture(2, 2, &[R, G, B, O]);
        let (piece, left) = lift(&layer, None).unwrap();
        assert_eq!((piece.x, piece.y), (0, 0));
        assert_eq!(piece.raster, layer);
        assert!(left.is_clear());
        // the right column selected: only G is painted there
        let mask = Mask::rect(2, 2, (1.0, 0.0), (2.0, 2.0)).unwrap();
        let (piece, left) = lift(&layer, Some(&mask)).unwrap();
        assert_eq!((piece.x, piece.y, piece.raster.width(), piece.raster.height()), (1, 0, 1, 1));
        assert_eq!(piece.raster.pixel(0, 0), G);
        assert_eq!(left, picture(2, 2, &[R, O, B, O]));
        // half selected: half goes, half stays
        let half = Mask::from_data(2, 2, vec![128, 0, 0, 0]).unwrap();
        let (piece, left) = lift(&layer, Some(&half)).unwrap();
        assert_eq!(piece.raster.pixel(0, 0), [255, 0, 0, 128]);
        assert_eq!(left.pixel(0, 0), [255, 0, 0, 127]);
        // nothing painted is selected; a selection of another size
        assert!(lift(&layer, Some(&Mask::from_data(2, 2, vec![0, 0, 0, 255]).unwrap())).is_none());
        assert!(lift(&layer, Some(&Mask::all(3, 3).unwrap())).is_none());
        assert!(lift(&Raster::new(4, 4).unwrap(), None).is_none());
    }

    #[test]
    fn a_piece_lands_over_what_is_there() {
        let mut layer = picture(3, 1, &[R, R, O]);
        let piece = Patch { x: 1, y: 0, raster: picture(2, 1, &[[0, 0, 255, 128], B]) };
        assert!(lay(&mut layer, &piece));
        assert_eq!(layer.pixel(0, 0), R);
        assert_eq!(layer.pixel(1, 0), [127, 0, 128, 255]);
        assert_eq!(layer.pixel(2, 0), B);
        // a faint piece over a faint layer: both show, the sum is fuller
        let mut layer = picture(1, 1, &[[255, 0, 0, 128]]);
        lay(&mut layer, &Patch { x: 0, y: 0, raster: picture(1, 1, &[[0, 0, 255, 128]]) });
        let [r, _, b, a] = layer.pixel(0, 0);
        assert!(a.abs_diff(192) <= 1 && b.abs_diff(170) <= 2 && r.abs_diff(85) <= 2, "{:?}", layer.pixel(0, 0));
        // off the layer: nothing; the same pixels again: no change
        assert!(!lay(&mut layer, &Patch { x: 5, y: 5, raster: picture(1, 1, &[B]) }));
        let mut flat = picture(1, 1, &[B]);
        assert!(!lay(&mut flat, &Patch { x: 0, y: 0, raster: picture(1, 1, &[B]) }));
    }

    #[test]
    fn a_selection_moves_with_its_piece() {
        let mask = Mask::rect(10, 10, (1.0, 1.0), (3.0, 4.0)).unwrap();
        let there = moved(&mask, &Matrix::translate(4.0, 2.0)).unwrap();
        assert_eq!(there, Mask::rect(10, 10, (5.0, 3.0), (7.0, 6.0)).unwrap());
        // twice as large about its corner
        let big = moved(&mask, &Matrix::scale_about(2.0, 2.0, 1.0, 1.0)).unwrap();
        assert_eq!(big.at(2, 2), 255);
        assert_eq!(big.at(3, 5), 255);
        // (its edge is as soft as the edge of the pixels under it)
        assert!(big.at(4, 6) > 100);
        assert_eq!(big.at(6, 6), 0);
        // moved off the picture, and nothing selected
        assert!(moved(&mask, &Matrix::translate(40.0, 0.0)).unwrap().is_empty());
        assert!(moved(&Mask::new(10, 10).unwrap(), &Matrix::translate(1.0, 0.0)).unwrap().is_empty());
    }

    #[test]
    fn matrices_that_make_no_sense_are_refused() {
        assert!(Matrix::new([1.0, 0.0, 0.0, 1.0, 5.0, 5.0]).is_some());
        assert!(Matrix::new([f64::NAN, 0.0, 0.0, 1.0, 0.0, 0.0]).is_none());
        assert!(Matrix::new([0.0, 0.0, 0.0, 0.0, 0.0, 0.0]).is_none());
        assert!(Matrix::new([1.0, 0.0, 0.0, 1.0, 1e9, 0.0]).is_none());
        let m = Matrix::rotate_about(0.3, 7.0, 9.0).then(&Matrix::scale_about(2.0, 0.5, 1.0, 1.0));
        let back = m.then(&m.inverse().unwrap());
        assert!(back.is_identity());
        let (x, y) = Matrix::scale_about(2.0, 3.0, 10.0, 10.0).apply(11.0, 11.0);
        assert_eq!((x, y), (12.0, 13.0));
        assert!(Matrix::translate(3.0, -2.0).is_exact() && Matrix::scale_about(-1.0, 1.0, 2.5, 0.0).is_exact());
        assert!(!Matrix::translate(0.5, 0.0).is_exact() && !Matrix::scale_about(2.0, 2.0, 0.0, 0.0).is_exact());
    }

    #[test]
    fn a_large_piece_is_placed_the_same_on_several_threads() {
        // (large enough to be cut into bands: every row must land in its place)
        let px: Vec<[u8; 4]> = (0..600 * 300).map(|i| [(i % 251) as u8, (i / 600 % 251) as u8, 7, 255]).collect();
        let piece = picture(600, 300, &px);
        let p = placed(&piece, (10, 20), &Matrix::translate(5.0, 7.0), 800, 400).unwrap();
        assert_eq!((p.x, p.y), (15, 27));
        assert_eq!(p.raster, piece);
        let turned = placed(&piece, (0, 0), &Matrix::scale_about(1.0, -1.0, 0.0, 150.0), 800, 400).unwrap();
        assert_eq!(turned.raster.pixel(17, 0), piece.pixel(17, 299));
        assert_eq!(turned.raster.pixel(599, 299), piece.pixel(599, 0));
    }
}
