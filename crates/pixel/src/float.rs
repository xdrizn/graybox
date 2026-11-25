//! The box of a floating paste (G16.10): where a pasted picture sits on the board and how dragging a
//! handle resizes it. Pure maths on whole art pixels, so the editor's drag and the tests agree.
//!
//! A handle is `(hx, hy)` with each of `-1` (the left or top side moves), `0` (that axis stays) and
//! `1` (the right or bottom side moves): `(1, 1)` is the bottom right corner, `(0, -1)` the top side.
//! The side opposite the handle stays where it is. Sizes snap to whole art pixels, never go under one
//! pixel or over [`MAX_SIDE`], and with the proportions locked they follow the picture's own.

use crate::Canvas;

/// The longest side a pasted picture may have (a sprite holds no more).
pub const MAX_SIDE: u32 = Canvas::MAX_SIDE;

/// The farthest a box may be moved from the board's corner, so the maths stays far from overflow.
const FAR: i64 = 1_000_000;

/// A box in art pixels: top left and size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub x: i64,
    pub y: i64,
    pub w: u32,
    pub h: u32,
}

impl Placed {
    /// The box at `x`, `y` with a size kept within one pixel and [`MAX_SIDE`].
    pub fn new(x: i64, y: i64, w: u32, h: u32) -> Self {
        Self { x: x.clamp(-FAR, FAR), y: y.clamp(-FAR, FAR), w: w.clamp(1, MAX_SIDE), h: h.clamp(1, MAX_SIDE) }
    }

    /// Whether art point `(x, y)` (fractional) is inside the box.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x as f64 && y >= self.y as f64 && x <= (self.x + i64::from(self.w)) as f64 && y <= (self.y + i64::from(self.h)) as f64
    }
}

/// The box moved by a drag of `dx`, `dy` art pixels (rounded to whole pixels).
pub fn moved(start: Placed, dx: f64, dy: f64) -> Placed {
    Placed::new(start.x.saturating_add(whole(dx)), start.y.saturating_add(whole(dy)), start.w, start.h)
}

/// The box after dragging `handle` by `dx`, `dy` art pixels from the box it had when the drag began.
/// `lock` is the picture's own size when the proportions are kept (Shift): the new size follows its
/// ratio, led by the side the pointer moved furthest.
pub fn resize(start: Placed, handle: (i8, i8), dx: f64, dy: f64, lock: Option<(u32, u32)>) -> Placed {
    let (hx, hy) = (handle.0.signum(), handle.1.signum());
    let (left, top) = (start.x, start.y);
    let (right, bottom) = (left + i64::from(start.w), top + i64::from(start.h));
    let max = i64::from(MAX_SIDE);
    // Each side that moves lands on a whole pixel, keeps at least one pixel and at most MAX_SIDE.
    let (l, r) = match hx {
        -1 => ((left.saturating_add(whole(dx))).clamp(right - max, right - 1), right),
        1 => (left, (right.saturating_add(whole(dx))).clamp(left + 1, left + max)),
        _ => (left, right),
    };
    let (t, b) = match hy {
        -1 => ((top.saturating_add(whole(dy))).clamp(bottom - max, bottom - 1), bottom),
        1 => (top, (bottom.saturating_add(whole(dy))).clamp(top + 1, top + max)),
        _ => (top, bottom),
    };
    let (mut w, mut h) = ((r - l) as u32, (b - t) as u32);
    if let Some((nw, nh)) = lock {
        let (nw, nh) = (f64::from(nw.max(1)), f64::from(nh.max(1)));
        let s = match (hx != 0, hy != 0) {
            (true, true) => (f64::from(w) / nw).max(f64::from(h) / nh),
            (true, false) => f64::from(w) / nw,
            _ => f64::from(h) / nh,
        };
        // Neither side under a pixel nor over the most a sprite holds.
        let s = s.clamp(1.0 / nw.min(nh), f64::from(MAX_SIDE) / nw.max(nh));
        w = (nw * s).round().clamp(1.0, f64::from(MAX_SIDE)) as u32;
        h = (nh * s).round().clamp(1.0, f64::from(MAX_SIDE)) as u32;
    }
    // The side opposite the handle stays; an axis the handle doesn't touch stays centred.
    let x = match hx {
        -1 => right - i64::from(w),
        1 => left,
        _ => left + (i64::from(start.w) - i64::from(w)).div_euclid(2),
    };
    let y = match hy {
        -1 => bottom - i64::from(h),
        1 => top,
        _ => top + (i64::from(start.h) - i64::from(h)).div_euclid(2),
    };
    Placed::new(x, y, w, h)
}

/// Where a picture of `native` size starts when pasted onto a board of `board` size: its own size
/// when it fits, else shrunk (proportions kept, never under a pixel) to the biggest that fits, and
/// centred on the board either way. The picture itself is not touched: this is only its first box.
pub fn start_on_board(board: (u32, u32), native: (u32, u32)) -> Placed {
    let (bw, bh) = (board.0.max(1), board.1.max(1));
    let (nw, nh) = (native.0.max(1), native.1.max(1));
    let (w, h) = if nw <= bw && nh <= bh {
        (nw, nh)
    } else {
        // Whole numbers throughout, so 1000 × 2000 on 32 × 32 is exactly 16 × 32.
        let (bw, bh, nw, nh) = (u64::from(bw), u64::from(bh), u64::from(nw), u64::from(nh));
        let (w, h) = if bw * nh <= bh * nw { (bw, (nh * bw + nw / 2) / nw) } else { ((nw * bh + nh / 2) / nh, bh) };
        (w.clamp(1, bw) as u32, h.clamp(1, bh) as u32)
    };
    Placed::new((i64::from(bw) - i64::from(w)).div_euclid(2), (i64::from(bh) - i64::from(h)).div_euclid(2), w, h)
}

/// `v` rounded to a whole number of pixels (0 for NaN, capped far out).
fn whole(v: f64) -> i64 {
    if v.is_finite() { v.round().clamp(-(FAR as f64), FAR as f64) as i64 } else { 0 }
}

impl Canvas {
    /// This picture drawn again `width` × `height`, each new pixel taking the nearest one of the
    /// source (so a pixel stays a flat square and nothing is blended), or None for a size of zero or
    /// over [`Self::MAX_SIDE`]. Always taken from the original, never from an earlier resize.
    pub fn scaled_nearest(&self, width: u32, height: u32) -> Option<Self> {
        let mut out = Self::new(width, height)?;
        let (sw, sh) = (u64::from(self.width()), u64::from(self.height()));
        for y in 0..u64::from(height) {
            // The centre of the new pixel, mapped back into the source.
            let sy = ((2 * y + 1) * sh / (2 * u64::from(height))).min(sh - 1);
            for x in 0..u64::from(width) {
                let sx = ((2 * x + 1) * sw / (2 * u64::from(width))).min(sw - 1);
                if let Some(c) = self.get(sx as i64, sy as i64) {
                    out.set(x as i64, y as i64, c);
                }
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const B: Placed = Placed { x: 10, y: 20, w: 8, h: 4 };

    #[test]
    fn a_picture_that_fits_the_board_starts_at_its_own_size_in_the_middle() {
        assert_eq!(start_on_board((32, 16), (8, 4)), Placed { x: 12, y: 6, w: 8, h: 4 });
        assert_eq!(start_on_board((32, 16), (32, 16)), Placed { x: 0, y: 0, w: 32, h: 16 });
    }

    #[test]
    fn a_big_picture_starts_as_big_as_fits_the_board_with_its_proportions_kept() {
        // 2000 × 1000 on 32 × 32: the width leads, 32 × 16.
        assert_eq!(start_on_board((32, 32), (2000, 1000)), Placed { x: 0, y: 8, w: 32, h: 16 });
        // 1000 × 2000: the height leads.
        assert_eq!(start_on_board((32, 32), (1000, 2000)), Placed { x: 8, y: 0, w: 16, h: 32 });
        // Wide on a tall board, and never under a pixel.
        assert_eq!(start_on_board((4, 64), (1024, 2)), Placed { x: 0, y: 31, w: 4, h: 1 });
        // A picture brought down to 1024 wide keeps its ratio to the pixel: 3000 × 2000 → 1024 × 683.
        assert_eq!(start_on_board((24, 16), (1024, 683)), Placed { x: 0, y: 0, w: 24, h: 16 });
    }

    #[test]
    fn dragging_the_bottom_right_corner_grows_the_box_and_keeps_the_top_left() {
        assert_eq!(resize(B, (1, 1), 4.0, 2.0, None), Placed { x: 10, y: 20, w: 12, h: 6 });
    }

    #[test]
    fn dragging_the_top_left_corner_keeps_the_bottom_right_fixed() {
        let r = resize(B, (-1, -1), -3.0, -2.0, None);
        assert_eq!(r, Placed { x: 7, y: 18, w: 11, h: 6 });
        assert_eq!((r.x + i64::from(r.w), r.y + i64::from(r.h)), (18, 24));
    }

    #[test]
    fn the_size_snaps_to_whole_art_pixels() {
        assert_eq!(resize(B, (1, 0), 2.4, 9.0, None).w, 10);
        assert_eq!(resize(B, (1, 0), 2.6, 9.0, None).w, 11);
        // An edge handle leaves the other axis alone.
        assert_eq!(resize(B, (1, 0), 2.6, 9.0, None).h, 4);
    }

    #[test]
    fn a_box_never_goes_under_one_pixel_or_over_the_most_a_sprite_holds() {
        assert_eq!(resize(B, (1, 1), -100.0, -100.0, None), Placed { x: 10, y: 20, w: 1, h: 1 });
        let big = resize(B, (1, 1), 5000.0, 5000.0, None);
        assert_eq!((big.w, big.h), (MAX_SIDE, MAX_SIDE));
        let left = resize(B, (-1, 0), -5000.0, 0.0, None);
        assert_eq!(left.w, MAX_SIDE);
        assert_eq!(left.x + i64::from(left.w), 18, "the right side stays");
    }

    #[test]
    fn holding_the_proportions_follows_the_pictures_own_ratio() {
        // A 8 × 4 picture: twice as wide as it is tall.
        let r = resize(B, (1, 1), 8.0, 0.0, Some((8, 4)));
        assert_eq!((r.w, r.h), (16, 8));
        // The side dragged furthest leads: the height asks for 12 (a factor of 3).
        let r = resize(B, (1, 1), 0.0, 8.0, Some((8, 4)));
        assert_eq!((r.w, r.h), (24, 12));
        // Free, the same drag stretches only the height.
        assert_eq!(resize(B, (1, 1), 0.0, 8.0, None).w, 8);
    }

    #[test]
    fn proportions_follow_the_original_not_a_box_already_stretched() {
        let stretched = Placed { x: 0, y: 0, w: 20, h: 4 };
        let r = resize(stretched, (1, 1), 0.0, 0.0, Some((8, 4)));
        assert_eq!((r.w, r.h), (20, 10), "Shift restores the picture's own shape");
    }

    #[test]
    fn an_edge_handle_with_the_proportions_held_scales_the_other_axis_about_its_middle() {
        let r = resize(B, (1, 0), 8.0, 0.0, Some((8, 4)));
        assert_eq!((r.w, r.h), (16, 8));
        assert_eq!(r.y, 20 + (4 - 8) / 2, "the top moved up by half of what the height grew");
        let top = resize(B, (0, -1), 0.0, -4.0, Some((8, 4)));
        assert_eq!((top.w, top.h), (16, 8));
        assert_eq!(top.y + i64::from(top.h), 24, "the bottom stays");
    }

    #[test]
    fn locked_proportions_stay_inside_the_limits() {
        let r = resize(B, (1, 1), 9000.0, 0.0, Some((8, 4)));
        assert_eq!((r.w, r.h), (MAX_SIDE, MAX_SIDE / 2));
        let r = resize(B, (1, 1), -9000.0, -9000.0, Some((8, 4)));
        assert_eq!((r.w, r.h), (2, 1), "the short side keeps one pixel");
    }

    #[test]
    fn moving_snaps_to_whole_pixels_and_ignores_junk() {
        assert_eq!(moved(B, 2.6, -1.4), Placed { x: 13, y: 19, w: 8, h: 4 });
        assert_eq!(moved(B, f64::NAN, f64::INFINITY), B);
        assert_eq!(resize(B, (1, 1), f64::NAN, f64::NAN, None), B);
    }

    #[test]
    fn scaling_up_and_down_again_from_the_original_loses_nothing() {
        let mut c = Canvas::new(3, 2).unwrap();
        let px = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [9, 9, 9, 255], [1, 2, 3, 255], [4, 5, 6, 255]];
        for (i, p) in px.iter().enumerate() {
            c.set((i % 3) as i64, (i / 3) as i64, *p);
        }
        // Any size, then back to the original size: the same picture, taken from the source.
        for (w, h) in [(1, 1), (2, 5), (30, 20), (7, 3), (1024, 1024)] {
            let scaled = c.scaled_nearest(w, h).unwrap();
            assert_eq!((scaled.width(), scaled.height()), (w, h));
            assert_eq!(c.scaled_nearest(3, 2).unwrap(), c, "{w}x{h} then back");
        }
        // Resampling the already-scaled copy is what would degrade it: this is not allowed to equal it.
        let blocky = c.scaled_nearest(1, 1).unwrap().scaled_nearest(3, 2).unwrap();
        assert_ne!(blocky, c);
    }

    #[test]
    fn scaling_up_makes_flat_squares_of_the_nearest_pixel() {
        let mut c = Canvas::new(2, 1).unwrap();
        c.set(0, 0, [255, 0, 0, 255]);
        c.set(1, 0, [0, 0, 255, 255]);
        let s = c.scaled_nearest(4, 2).unwrap();
        let row: Vec<_> = (0..4).map(|x| s.get(x, 1).unwrap()).collect();
        assert_eq!(row, [[255, 0, 0, 255], [255, 0, 0, 255], [0, 0, 255, 255], [0, 0, 255, 255]]);
        assert!(c.scaled_nearest(0, 3).is_none() && c.scaled_nearest(3, 2000).is_none());
    }
}
