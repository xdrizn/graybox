//! A painting at another resolution (G18.11): the same picture on more pixels, or on fewer.
//!
//! The picture stays where it is: a new pixel takes `ratio` of the old ones each way, from the
//! same top left. With fewer pixels each new one is the average of the old ones it covers (so
//! nothing shimmers and a flat colour stays flat); with more, the old ones are joined by a smooth
//! curve (Catmull-Rom), which keeps a soft edge soft and a sharp one in its place. Colour is
//! worked premultiplied, so a soft edge keeps its colour.
//!
//! A painting made larger or smaller with what it is drawn inside (G20.1) is the same picture on
//! another number of pixels each way: its two sides may take different ratios ([`stretched`]).

use crate::{Mask, Raster, raster::MAX_SIDE};

/// The least and the most of the old pixels a new one may take.
const MIN_RATIO: f64 = 1.0 / 4096.0;
const MAX_RATIO: f64 = 4096.0;

/// For every new pixel along one side: the first old pixel it is made from and how much of each
/// of the `taps` after it. Old pixels past the side count as the last one when more pixels are
/// made (an edge stays as opaque as it was), and for nothing when fewer are.
struct Side {
    /// Whether it gets more pixels than it had (they are joined by a curve), not fewer.
    grows: bool,
    taps: usize,
    first: Vec<i64>,
    weights: Vec<f32>,
    /// The old side's last pixel.
    last: i64,
}

impl Side {
    fn new(old: u32, new: u32, ratio: f64) -> Side {
        let grows = ratio <= 1.0;
        let taps = if grows { 4 } else { (ratio.ceil() as usize).saturating_add(1) };
        let mut first = Vec::with_capacity(new as usize);
        let mut weights = Vec::with_capacity(new as usize * taps);
        let end = f64::from(old);
        for i in 0..new {
            // what the new pixel spans of the old side
            let (a, b) = (f64::from(i) * ratio, f64::from(i + 1) * ratio);
            if grows {
                // how much of it lies on the old picture (a new pixel past its end is clear)
                let on = ((b.min(end) - a.min(end)) / ratio).clamp(0.0, 1.0) as f32;
                let c = (a + b) / 2.0 - 0.5;
                let (base, t) = (c.floor(), (c - c.floor()) as f32);
                first.push(base as i64 - 1);
                let (t2, t3) = (t * t, t * t * t);
                let w = [-0.5 * t3 + t2 - 0.5 * t, 1.5 * t3 - 2.5 * t2 + 1.0, -1.5 * t3 + 2.0 * t2 + 0.5 * t, 0.5 * t3 - 0.5 * t2];
                weights.extend(w.iter().map(|w| w * on));
            } else {
                let start = a.floor();
                first.push(start as i64);
                for k in 0..taps {
                    let p = start + k as f64;
                    let over = (b.min(p + 1.0).min(end) - a.max(p)).max(0.0);
                    weights.push((over / ratio) as f32);
                }
            }
        }
        Side { grows, taps, first, weights, last: i64::from(old) - 1 }
    }

    /// The old pixels new pixel `i` is made from, with how much of each. Nothing for a pixel the
    /// side doesn't have.
    fn of(&self, i: usize) -> impl Iterator<Item = (usize, f32)> + '_ {
        let grows = self.grows;
        let first = self.first.get(i).copied().unwrap_or(0);
        let weights = self.weights.get(i * self.taps..(i + 1) * self.taps).unwrap_or(&[]);
        let last = self.last;
        weights.iter().enumerate().filter_map(move |(k, &w)| {
            let at = first + k as i64;
            if w == 0.0 || (!grows && !(0..=last).contains(&at)) {
                return None;
            }
            Some((at.clamp(0, last.max(0)) as usize, w))
        })
    }
}

/// `data` (`channels` bytes a pixel, `old.0` × `old.1`, rows top to bottom) as `new.0` × `new.1`
/// pixels, each taking `ratio.0` of the old ones across and `ratio.1` down.
fn scaled(data: &[u8], old: (u32, u32), channels: usize, new: (u32, u32), ratio: (f64, f64)) -> Option<Vec<u8>> {
    let ch = channels.clamp(1, 4);
    let (ow, oh) = (old.0 as usize, old.1 as usize);
    if ow == 0 || oh == 0 || new.0 == 0 || new.1 == 0 || new.0 > MAX_SIDE || new.1 > MAX_SIDE || data.len() != ow.checked_mul(oh)?.checked_mul(ch)? {
        return None;
    }
    if ![ratio.0, ratio.1].iter().all(|r| r.is_finite() && (MIN_RATIO..=MAX_RATIO).contains(r)) {
        return None;
    }
    let (across, down) = (Side::new(old.0, new.0, ratio.0), Side::new(old.1, new.1, ratio.1));
    let row_len = new.0 as usize * ch;
    let mut out = vec![0u8; row_len.checked_mul(new.1 as usize)?];
    crate::place::rows(&mut out, row_len, |y, row| {
        // (the old rows this one is made from, each first brought to the new width)
        let mut sums = vec![0f32; row_len];
        for (sy, wy) in down.of(y) {
            let Some(line) = data.get(sy * ow * ch..(sy + 1) * ow * ch) else { continue };
            for (x, sum) in sums.chunks_exact_mut(ch).enumerate() {
                let mut along = [0f32; 4];
                for (sx, wx) in across.of(x) {
                    let Some(px) = line.get(sx * ch..(sx + 1) * ch) else { continue };
                    for (s, &c) in along.iter_mut().zip(px) {
                        *s += wx * f32::from(c);
                    }
                }
                // (a row is a row of pixels before it is mixed with the next: where the curve dips
                // under nothing on both sides, two dips would otherwise make a speck)
                for (s, a) in sum.iter_mut().zip(along) {
                    *s += wy * a.clamp(0.0, 255.0);
                }
            }
        }
        for (p, s) in row.iter_mut().zip(sums) {
            *p = s.round().clamp(0.0, 255.0) as u8;
        }
    });
    Some(out)
}

/// `picture` as `width` × `height` pixels, each taking `ratio` of the old ones a side (0.5: twice
/// the pixels a side; 2: half of them). The picture stays where it is from the top left: what the
/// new size has past the old picture's end is clear, and what it lacks is cut off. None for a size
/// no painting can have.
pub fn raster(picture: &Raster, ratio: f64, width: u32, height: u32) -> Option<Raster> {
    stretched(picture, (ratio, ratio), width, height)
}

/// `picture` as `width` × `height` pixels, each taking `ratio.0` of the old ones across and
/// `ratio.1` down, as [`raster`] does with one ratio.
pub fn stretched(picture: &Raster, ratio: (f64, f64), width: u32, height: u32) -> Option<Raster> {
    if ratio == (1.0, 1.0) && (width, height) == (picture.width(), picture.height()) {
        return Some(picture.clone());
    }
    let mut pixels = scaled(&picture.premultiplied(), (picture.width(), picture.height()), 4, (width, height), ratio)?;
    // (the curve may overshoot: a colour is never more than its pixel has of alpha)
    for px in pixels.chunks_exact_mut(4) {
        let a = px.get(3).copied().unwrap_or(0);
        for c in px.iter_mut().take(3) {
            *c = (*c).min(a);
        }
    }
    Raster::from_premultiplied(width, height, pixels)
}

/// The selection `mask` as `width` × `height` pixels, as [`raster`] brings the pixels under it.
pub fn mask(mask: &Mask, ratio: f64, width: u32, height: u32) -> Option<Mask> {
    stretched_mask(mask, (ratio, ratio), width, height)
}

/// The selection `mask` as `width` × `height` pixels, as [`stretched`] brings the pixels under it.
pub fn stretched_mask(mask: &Mask, ratio: (f64, f64), width: u32, height: u32) -> Option<Mask> {
    if ratio == (1.0, 1.0) && (width, height) == (mask.width(), mask.height()) {
        return Some(mask.clone());
    }
    Mask::from_data(width, height, scaled(mask.data(), (mask.width(), mask.height()), 1, (width, height), ratio)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: u32, height: u32, at: impl Fn(u32, u32) -> [u8; 4]) -> Raster {
        let mut rgba = Vec::new();
        for y in 0..height {
            for x in 0..width {
                rgba.extend(at(x, y));
            }
        }
        Raster::from_rgba(width, height, rgba).unwrap()
    }

    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];
    const CLEAR: [u8; 4] = [0; 4];

    #[test]
    fn each_side_takes_its_own_ratio() {
        // a 4 × 4 picture, red on the left half, blue on the right, on twice the pixels across and
        // half of them down
        let halves = picture(4, 4, |x, _| if x < 2 { RED } else { BLUE });
        let out = stretched(&halves, (0.5, 2.0), 8, 2).unwrap();
        assert_eq!((out.width(), out.height()), (8, 2));
        for y in 0..2 {
            assert_eq!(out.pixel(1, y), RED);
            assert_eq!(out.pixel(6, y), BLUE);
        }
        assert_eq!(stretched(&halves, (1.0, 1.0), 4, 4).unwrap(), halves);
        assert!(stretched(&halves, (f64::NAN, 1.0), 4, 4).is_none());
        assert!(stretched(&halves, (1.0, 0.0), 4, 4).is_none());
    }

    #[test]
    fn a_flat_colour_stays_flat_on_more_pixels_and_on_fewer() {
        let flat = picture(6, 6, |_, _| [40, 120, 200, 255]);
        for (ratio, w, h) in [(0.5, 12, 12), (0.25, 24, 24), (2.0, 3, 3), (1.0 / 3.0, 18, 18), (1.5, 4, 4)] {
            let out = raster(&flat, ratio, w, h).unwrap();
            assert_eq!((out.width(), out.height()), (w, h));
            for y in 0..h {
                for x in 0..w {
                    assert_eq!(out.pixel(x, y), [40, 120, 200, 255], "ratio {ratio} at {x}, {y}");
                }
            }
        }
    }

    #[test]
    fn the_same_resolution_is_the_same_picture() {
        let p = picture(5, 3, |x, y| [x as u8 * 40, y as u8 * 60, 9, 200 + x as u8]);
        assert_eq!(raster(&p, 1.0, 5, 3).unwrap(), p);
    }

    #[test]
    fn a_sharp_edge_stays_in_its_place_on_twice_the_pixels() {
        // clear | red, the edge two pixels in: on twice the pixels it is four pixels in
        let p = picture(4, 2, |x, _| if x < 2 { CLEAR } else { RED });
        let out = raster(&p, 0.5, 8, 4).unwrap();
        for y in 0..4 {
            for x in 0..3 {
                assert_eq!(out.pixel(x, y), CLEAR, "{x}, {y}");
            }
            for x in 5..8 {
                assert_eq!(out.pixel(x, y), RED, "{x}, {y}");
            }
            // the two pixels at the edge share it evenly, and are red, not a darker red
            let (l, r) = (out.pixel(3, y), out.pixel(4, y));
            assert!((i32::from(l[3]) + i32::from(r[3]) - 255).abs() <= 2, "{l:?} {r:?}");
            assert!(l[3] < 128 && r[3] > 127, "{l:?} {r:?}");
            assert_eq!((l[0], l[1], l[2]), (255, 0, 0));
            assert_eq!((r[0], r[1], r[2]), (255, 0, 0));
        }
    }

    #[test]
    fn half_the_pixels_are_the_average_of_what_they_cover() {
        let checker = picture(8, 8, |x, y| if (x + y) % 2 == 0 { RED } else { BLUE });
        let out = raster(&checker, 2.0, 4, 4).unwrap();
        for y in 0..4 {
            for x in 0..4 {
                assert_eq!(out.pixel(x, y), [128, 0, 128, 255], "{x}, {y}");
            }
        }
        // red and nothing: half as opaque, and still red
        let holes = picture(8, 8, |x, y| if (x + y) % 2 == 0 { RED } else { CLEAR });
        let out = raster(&holes, 2.0, 4, 4).unwrap();
        assert_eq!(out.pixel(1, 2), [255, 0, 0, 128]);
        // a block of whole pixels stays sharp: 4 × 4 red in a corner is 1 × 1 red at a quarter
        let block = picture(8, 8, |x, y| if x < 4 && y < 4 { RED } else { CLEAR });
        let out = raster(&block, 4.0, 2, 2).unwrap();
        assert_eq!([out.pixel(0, 0), out.pixel(1, 0), out.pixel(0, 1), out.pixel(1, 1)], [RED, CLEAR, CLEAR, CLEAR]);
    }

    #[test]
    fn what_is_clear_stays_clear() {
        let clear = Raster::new(7, 5).unwrap();
        assert!(raster(&clear, 0.25, 28, 20).unwrap().is_clear());
        assert!(raster(&clear, 3.0, 3, 2).unwrap().is_clear());
    }

    #[test]
    fn pixels_past_the_old_picture_are_clear_and_its_own_edge_stays_opaque() {
        let flat = picture(3, 3, |_, _| RED);
        // room for 4 old pixels a side, of which the picture has 3
        let out = raster(&flat, 0.5, 8, 8).unwrap();
        assert_eq!(out.pixel(5, 5), RED);
        assert_eq!(out.pixel(0, 0), RED);
        assert_eq!(out.pixel(6, 2), CLEAR);
        assert_eq!(out.pixel(2, 7), CLEAR);
        // and fewer pixels than the picture needs cut it off
        let out = raster(&flat, 0.5, 4, 4).unwrap();
        assert_eq!((out.width(), out.pixel(3, 3)), (4, RED));
    }

    #[test]
    fn a_selection_follows_its_pixels() {
        let m = Mask::rect(4, 4, (2.0, 0.0), (4.0, 4.0)).unwrap();
        let up = mask(&m, 0.5, 8, 8).unwrap();
        assert_eq!((up.at(1, 3), up.at(6, 3)), (0, 255));
        let down = mask(&m, 2.0, 2, 2).unwrap();
        assert_eq!((down.at(0, 0), down.at(1, 1)), (0, 255));
    }

    #[test]
    fn sizes_no_painting_can_have_are_refused() {
        let p = picture(4, 4, |_, _| RED);
        assert!(raster(&p, 0.5, 0, 8).is_none());
        assert!(raster(&p, 0.5, 8, MAX_SIDE + 1).is_none());
        assert!(raster(&p, f64::NAN, 8, 8).is_none());
        assert!(raster(&p, 0.0, 8, 8).is_none());
        assert!(raster(&p, -2.0, 8, 8).is_none());
    }
}
