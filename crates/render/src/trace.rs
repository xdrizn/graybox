//! Graybox (G22): the outline of a layer's pixels as closed paths (marching squares), for
//! Flatten effects → vector. Where the alpha crosses half, between pixel centres, read between
//! them, so a soft edge gives a smooth line, not the pixels' steps.

use std::collections::HashMap;

use tiny_skia::Pixmap;

/// One closed outline, in pixels (the image's top-left at 0, 0).
pub type Contour = Vec<(f64, f64)>;

/// A pixel edge: from (x, y) across to (x + 1, y), or down to (x, y + 1) when the flag is set.
type Edge = (i64, i64, bool);

/// The outlines where `pix`'s alpha crosses `threshold` (0–255), closed, holes included (fill them
/// even-odd). Pieces whose area is under `min_area` square pixels are left out. `None` past
/// `max_points` points: an outline too detailed to edit.
pub fn alpha_contours(pix: &Pixmap, threshold: f64, min_area: f64, max_points: usize) -> Option<Vec<Contour>> {
    let (w, h) = (pix.width() as i64, pix.height() as i64);
    let data = pix.data();
    // Alpha at pixel (x, y), clear past the image's sides so every outline closes.
    let alpha = |x: i64, y: i64| -> f64 {
        if x < 0 || y < 0 || x >= w || y >= h {
            return 0.0;
        }
        data.get(((y * w + x) * 4 + 3) as usize).map_or(0.0, |a| f64::from(*a))
    };
    let inside = |x: i64, y: i64| alpha(x, y) >= threshold;
    // Where the outline crosses the edge between two pixel centres, by its key.
    let mut points: HashMap<u64, (f64, f64)> = HashMap::new();
    // Each crossing joins two pieces of outline: the edges at either end of each piece.
    let mut links: HashMap<u64, [u64; 2]> = HashMap::new();
    let add_link = |a: u64, b: u64, links: &mut HashMap<u64, [u64; 2]>| {
        for (from, to) in [(a, b), (b, a)] {
            let e = links.entry(from).or_insert([u64::MAX; 2]);
            if e[0] == u64::MAX {
                e[0] = to;
            } else {
                e[1] = to;
            }
        }
    };
    // Edge keys: across from (x, y) to (x + 1, y) is 2k, down from (x, y) to (x, y + 1) 2k + 1.
    let key = |x: i64, y: i64, down: bool| (((y + 2) as u64) * ((w + 4) as u64) + (x + 2) as u64) * 2 + u64::from(down);
    let cross = |x0: i64, y0: i64, down: bool, points: &mut HashMap<u64, (f64, f64)>| -> u64 {
        let k = key(x0, y0, down);
        points.entry(k).or_insert_with(|| {
            let (x1, y1) = if down { (x0, y0 + 1) } else { (x0 + 1, y0) };
            let (a, b) = (alpha(x0, y0), alpha(x1, y1));
            let t = if (b - a).abs() > 1e-9 { ((threshold - a) / (b - a)).clamp(0.0, 1.0) } else { 0.5 };
            (x0 as f64 + 0.5 + (x1 - x0) as f64 * t, y0 as f64 + 0.5 + (y1 - y0) as f64 * t)
        });
        k
    };
    for y in -1..h {
        for x in -1..w {
            let (tl, tr, br, bl) = (inside(x, y), inside(x + 1, y), inside(x + 1, y + 1), inside(x, y + 1));
            let case = u8::from(tl) | u8::from(tr) << 1 | u8::from(br) << 2 | u8::from(bl) << 3;
            if case == 0 || case == 15 {
                continue;
            }
            let top = || (x, y, false);
            let right = || (x + 1, y, true);
            let bottom = || (x, y + 1, false);
            let left = || (x, y, true);
            let centre_in = || (alpha(x, y) + alpha(x + 1, y) + alpha(x + 1, y + 1) + alpha(x, y + 1)) / 4.0 >= threshold;
            let pairs: Vec<(Edge, Edge)> = match case {
                1 | 14 => vec![(left(), top())],
                2 | 13 => vec![(top(), right())],
                3 | 12 => vec![(left(), right())],
                4 | 11 => vec![(right(), bottom())],
                6 | 9 => vec![(top(), bottom())],
                7 | 8 => vec![(left(), bottom())],
                // Saddles: two corners in, two out, across; the centre says which pair joins.
                5 if centre_in() => vec![(left(), bottom()), (top(), right())],
                5 => vec![(left(), top()), (right(), bottom())],
                10 if centre_in() => vec![(left(), top()), (right(), bottom())],
                _ => vec![(left(), bottom()), (top(), right())],
            };
            for ((ax, ay, ad), (bx, by, bd)) in pairs {
                let a = cross(ax, ay, ad, &mut points);
                let b = cross(bx, by, bd, &mut points);
                add_link(a, b, &mut links);
            }
        }
    }
    // Walk each loop of crossings.
    let mut seen: HashMap<u64, bool> = HashMap::with_capacity(links.len());
    let mut keys: Vec<u64> = links.keys().copied().collect();
    keys.sort_unstable();
    let mut out = Vec::new();
    let mut total = 0usize;
    for start in keys {
        if seen.contains_key(&start) {
            continue;
        }
        let mut contour = Vec::new();
        let (mut prev, mut at) = (u64::MAX, start);
        loop {
            seen.insert(at, true);
            if let Some(p) = points.get(&at) {
                contour.push(*p);
            }
            let Some(next) = links.get(&at).map(|l| if l[0] != prev { l[0] } else { l[1] }) else { break };
            if next == u64::MAX || next == start || seen.contains_key(&next) {
                break;
            }
            (prev, at) = (at, next);
        }
        if contour.len() >= 3 && area(&contour).abs() >= min_area {
            total += contour.len();
            if total > max_points {
                return None;
            }
            out.push(contour);
        }
    }
    Some(out)
}

/// The signed area of a closed polygon.
fn area(c: &[(f64, f64)]) -> f64 {
    let n = c.len();
    let mut s = 0.0;
    for i in 0..n {
        let (a, b) = (c.get(i).copied().unwrap_or_default(), c.get((i + 1) % n).copied().unwrap_or_default());
        s += a.0 * b.1 - b.0 * a.1;
    }
    s / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `w` × `h` image, opaque where `on` says.
    fn image(w: u32, h: u32, on: impl Fn(f64, f64) -> bool) -> Pixmap {
        let mut p = Pixmap::new(w, h).unwrap();
        for (i, px) in p.data_mut().chunks_exact_mut(4).enumerate() {
            let (x, y) = ((i as u32 % w) as f64 + 0.5, (i as u32 / w) as f64 + 0.5);
            if on(x, y) {
                px.copy_from_slice(&[0, 0, 0, 255]);
            }
        }
        p
    }

    #[test]
    fn a_disc_is_one_closed_round_outline() {
        let p = image(64, 64, |x, y| (x - 32.0).powi(2) + (y - 32.0).powi(2) < 20.0 * 20.0);
        let c = alpha_contours(&p, 127.5, 1.0, 10_000).unwrap();
        assert_eq!(c.len(), 1);
        let a = area(&c[0]).abs();
        let disc = std::f64::consts::PI * 400.0;
        assert!((a - disc).abs() / disc < 0.03, "{a} vs {disc}");
    }

    #[test]
    fn a_ring_has_a_hole_specks_are_left_out_and_too_many_points_is_none() {
        let p = image(64, 64, |x, y| {
            let d = (x - 32.0).powi(2) + (y - 32.0).powi(2);
            (100.0..400.0).contains(&d) || (x < 2.0 && y < 2.0)
        });
        let c = alpha_contours(&p, 127.5, 0.0, 10_000).unwrap();
        assert_eq!(c.len(), 3, "outside, hole and the speck");
        assert_eq!(alpha_contours(&p, 127.5, 10.0, 10_000).unwrap().len(), 2, "the speck left out");
        assert!(alpha_contours(&p, 127.5, 0.0, 20).is_none());
        // An empty image and one fully covered close fine.
        assert!(alpha_contours(&image(8, 8, |_, _| false), 127.5, 0.0, 100).unwrap().is_empty());
        assert_eq!(alpha_contours(&image(8, 8, |_, _| true), 127.5, 0.0, 100).unwrap().len(), 1);
    }
}
