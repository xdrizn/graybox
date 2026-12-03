//! The parts of a paint layer a stroke changed (G20.9), as the tiles the document keeps it in: as
//! the stroke ends only those are read back from the renderer, stored and shown again, not the
//! whole box the stroke spans (a long diagonal spans the whole layer and touches a few tiles).

use std::collections::BTreeSet;

use figcraft_paint::Rect;
use figcraft_paint::layer::TILE;

/// The tiles (column, row on the layer's sheet) the boxes noted so far meet.
#[derive(Default)]
pub(crate) struct Touched {
    tiles: BTreeSet<(i64, i64)>,
}

impl Touched {
    /// Forgets what was noted (a new stroke begins).
    pub(crate) fn clear(&mut self) {
        self.tiles.clear();
    }

    /// Notes that box `r` (the layer's pixels) changed; `origin` is where the layer's top left
    /// pixel is on its sheet ([`figcraft_paint::PaintLayer::origin`]).
    pub(crate) fn note(&mut self, r: Rect, origin: (i32, i32)) {
        if r.is_empty() {
            return;
        }
        let t = i64::from(TILE);
        let (ox, oy) = (i64::from(origin.0), i64::from(origin.1));
        let (c0, c1) = ((i64::from(r.x) + ox).div_euclid(t), (i64::from(r.right()) - 1 + ox).div_euclid(t));
        let (r0, r1) = ((i64::from(r.y) + oy).div_euclid(t), (i64::from(r.bottom()) - 1 + oy).div_euclid(t));
        // (a layer is at most a few dozen tiles a side: this stays small)
        if (c1 - c0 + 1).saturating_mul(r1 - r0 + 1) > 1 << 16 {
            return;
        }
        for row in r0..=r1 {
            for column in c0..=c1 {
                self.tiles.insert((column, row));
            }
        }
    }

    /// The boxes to read back and store inside `within` (the box the stroke changed, as the
    /// renderer says when it ends): along each row of tiles, each run of tiles noted side by side
    /// as one box. `within` whole when nothing was noted.
    pub(crate) fn parts(&self, within: Rect, origin: (i32, i32)) -> Vec<Rect> {
        if within.is_empty() {
            return Vec::new();
        }
        if self.tiles.is_empty() {
            return vec![within];
        }
        let t = i64::from(TILE);
        let (ox, oy) = (i64::from(origin.0), i64::from(origin.1));
        let mut out = Vec::new();
        let mut run: Option<(i64, i64, i64)> = None;
        let close = |run: Option<(i64, i64, i64)>, out: &mut Vec<Rect>| {
            let Some((row, c0, c1)) = run else { return };
            let (x0, x1) = (c0 * t - ox, (c1 + 1) * t - ox);
            let (y0, y1) = (row * t - oy, (row + 1) * t - oy);
            let clamp = |v: i64| u32::try_from(v.max(0)).unwrap_or(u32::MAX);
            let r = Rect::new(clamp(x0), clamp(y0), clamp(x1).saturating_sub(clamp(x0)), clamp(y1).saturating_sub(clamp(y0))).intersect(within);
            if !r.is_empty() {
                out.push(r);
            }
        };
        let mut by_row: Vec<(i64, i64)> = self.tiles.iter().map(|&(c, r)| (r, c)).collect();
        by_row.sort_unstable();
        for (row, column) in by_row {
            run = match run {
                Some((r, c0, c1)) if r == row && c1 + 1 == column => Some((r, c0, column)),
                other => {
                    close(other, &mut out);
                    Some((row, column, column))
                }
            };
        }
        close(run, &mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diagonal_is_stored_as_the_tiles_it_crossed() {
        let mut t = Touched::default();
        // three small boxes along a diagonal of a 1024 × 1024 layer
        for i in 0..3u32 {
            t.note(Rect::new(10 + i * 300, 10 + i * 300, 40, 40), (0, 0));
        }
        let parts = t.parts(Rect::new(10, 10, 640, 640), (0, 0));
        assert_eq!(parts, vec![Rect::new(10, 10, 246, 246), Rect::new(256, 256, 256, 256), Rect::new(512, 512, 138, 138)]);
        let area: u32 = parts.iter().map(|r| r.width * r.height).sum();
        assert!(area < 640 * 640 / 2, "far less than the whole box: {area}");
    }

    #[test]
    fn tiles_side_by_side_are_one_box_and_the_sheet_origin_is_followed() {
        let mut t = Touched::default();
        t.note(Rect::new(100, 20, 300, 10), (0, 0));
        assert_eq!(t.parts(Rect::new(0, 0, 600, 300), (0, 0)), vec![Rect::new(0, 0, 512, 256)]);
        // a layer whose top left pixel is 56, 0 on its sheet: its tiles start at -56
        let mut t = Touched::default();
        t.note(Rect::new(10, 10, 5, 5), (56, 0));
        assert_eq!(t.parts(Rect::new(0, 0, 600, 300), (56, 0)), vec![Rect::new(0, 0, 200, 256)]);
    }

    #[test]
    fn with_nothing_noted_the_whole_box_is_stored() {
        let t = Touched::default();
        assert_eq!(t.parts(Rect::new(3, 4, 50, 60), (0, 0)), vec![Rect::new(3, 4, 50, 60)]);
        assert!(t.parts(Rect::new(3, 4, 0, 60), (0, 0)).is_empty());
        let mut t = Touched::default();
        t.note(Rect::new(0, 0, 0, 10), (0, 0));
        assert_eq!(t.parts(Rect::new(3, 4, 50, 60), (0, 0)), vec![Rect::new(3, 4, 50, 60)]);
    }
}
