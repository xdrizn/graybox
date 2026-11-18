//! Graybox: corner styles. The corner size (`cornerRadius`, one value per corner) draws one of
//! several well-known corner shapes, so a panel can be cut like a sci-fi HUD or a ticket and still
//! grow and shrink its corners from the same field:
//!
//! - **Round**: upstream's circular corner (with corner smoothing).
//! - **Chamfer**: a straight diagonal cut (CSS `corner-shape: bevel`).
//! - **Scoop**: a concave quarter circle around the corner point, like a ticket (CSS `scoop`).
//! - **Notch**: a square step cut into the corner (CSS `notch`).
//! - **V-notch**: a V-shaped cut pointing into the layer: it opens half the size along each
//!   edge and reaches the full size, corner to tip, along the diagonal.
//!
//! Each corner fits in the size × size square at its corner, which is clamped like round corners
//! are (at most half the shorter side), so every style takes the same room. Corner smoothing only
//! shapes round corners.

use figcraft_geom::kurbo::{Affine, Arc, BezPath, PathEl, Point, Shape, Vec2};
use serde::{Deserialize, Serialize};

use crate::StrokeAlign;

/// How a layer's corners are shaped (see the module docs).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum CornerStyle {
    #[default]
    Round,
    Chamfer,
    Scoop,
    Notch,
    VNotch,
}

impl CornerStyle {
    pub const ALL: [CornerStyle; 5] = [CornerStyle::Round, CornerStyle::Chamfer, CornerStyle::Scoop, CornerStyle::Notch, CornerStyle::VNotch];

    /// The id used by `node.set` (`cornerStyle`) and in files.
    pub fn id(self) -> &'static str {
        match self {
            CornerStyle::Round => "round",
            CornerStyle::Chamfer => "chamfer",
            CornerStyle::Scoop => "scoop",
            CornerStyle::Notch => "notch",
            CornerStyle::VNotch => "vNotch",
        }
    }

    /// The name the Design panel shows.
    pub fn label(self) -> &'static str {
        match self {
            CornerStyle::Round => "Round",
            CornerStyle::Chamfer => "Chamfer",
            CornerStyle::Scoop => "Scoop",
            CornerStyle::Notch => "Notch",
            CornerStyle::VNotch => "V-notch",
        }
    }

    /// The style named `s`: its id or a common name for it (bevel, inverse round, inset…), any
    /// case, spaces, dashes and underscores ignored.
    pub fn parse(s: &str) -> Option<CornerStyle> {
        let key: String = s.chars().filter(|c| !matches!(c, ' ' | '-' | '_')).flat_map(char::to_lowercase).collect();
        Some(match key.as_str() {
            "round" | "rounded" | "radius" => CornerStyle::Round,
            "chamfer" | "chamfered" | "bevel" | "beveled" | "bevelled" | "cut" | "diagonal" => CornerStyle::Chamfer,
            "scoop" | "scooped" | "inverseround" | "invertedround" | "concave" | "ticket" => CornerStyle::Scoop,
            "notch" | "notched" | "inset" | "step" | "squarenotch" => CornerStyle::Notch,
            "vnotch" | "v" | "invertedchamfer" | "inversechamfer" => CornerStyle::VNotch,
            _ => return None,
        })
    }

    pub fn is_round(&self) -> bool {
        *self == CornerStyle::Round
    }
}

/// The outline of a `w` × `h` box with corner sizes `radii` (`[tl, tr, br, bl]`) in `style`;
/// round corners are upstream's [`figcraft_geom::rounded_rect`] with `smoothing`.
pub fn outline(w: f64, h: f64, radii: [f64; 4], smoothing: f64, style: CornerStyle) -> BezPath {
    if style.is_round() { figcraft_geom::rounded_rect(w, h, radii, smoothing) } else { offset_outline(w, h, radii, style, [0.0; 4]) }
}

/// The outline of a `w` × `h` box with corners in `style` (not smoothed), moved inward by `inset`
/// on each side (`[top, right, bottom, left]`, negative moves it outward), in the box's own
/// coordinates. Straight cuts stay parallel to themselves (mitred, like a stroke's outer edge);
/// a scoop keeps its centre on the box corner; a cut that the offset closes up becomes a square
/// corner. Round corners keep their radius minus the inset (a CSS-like inner edge).
pub fn offset_outline(w: f64, h: f64, radii: [f64; 4], style: CornerStyle, inset: [f64; 4]) -> BezPath {
    let finite = |v: f64| if v.is_finite() { v } else { 0.0 };
    let (w, h) = (finite(w).max(0.0), finite(h).max(0.0));
    let mut path = BezPath::new();
    if w <= 0.0 && h <= 0.0 {
        return path;
    }
    let max_r = w.min(h) / 2.0;
    let radii = radii.map(|r| finite(r).clamp(0.0, max_r));
    let [t, r, b, l] = inset.map(finite);
    if style == CornerStyle::Chamfer {
        return chamfer_outline(w, h, radii, [t, r, b, l]);
    }
    if style == CornerStyle::Notch {
        return notch_outline(w, h, radii, [t, r, b, l]);
    }
    // Each corner: its size, the insets of its vertical and horizontal sides, where it sits, and
    // whether the outline (clockwise) reaches it along its vertical side (then its local corner,
    // drawn from the horizontal side to the vertical one, is walked backwards).
    let corners = [
        (radii[0], l, t, Affine::IDENTITY, true),
        (radii[1], r, t, Affine::new([-1.0, 0.0, 0.0, 1.0, w, 0.0]), false),
        (radii[2], r, b, Affine::new([-1.0, 0.0, 0.0, -1.0, w, h]), true),
        (radii[3], l, b, Affine::new([1.0, 0.0, 0.0, -1.0, 0.0, h]), false),
    ];
    let pieces = corners.map(|(size, a, bb, at, backwards)| {
        let piece = at * corner(style, size, a, bb);
        if backwards { piece.reverse_subpaths() } else { piece }
    });
    if pieces_overlap(&pieces)
        && let Some(trimmed) = trimmed_outline(&pieces)
    {
        return trimmed;
    }
    for piece in &pieces {
        for el in piece.elements() {
            match *el {
                PathEl::MoveTo(p) if path.elements().is_empty() => path.move_to(p),
                PathEl::MoveTo(p) => path.line_to(p),
                other => path.push(other),
            }
        }
    }
    path.close_path();
    path
}

/// Where a corner piece starts and ends.
fn piece_ends(piece: &BezPath) -> Option<(Point, Point)> {
    let start = match piece.elements().first()? {
        PathEl::MoveTo(p) => *p,
        _ => return None,
    };
    let end = match piece.elements().last()? {
        PathEl::MoveTo(p) | PathEl::LineTo(p) | PathEl::QuadTo(_, p) | PathEl::CurveTo(_, _, p) => *p,
        PathEl::ClosePath => start,
    };
    Some((start, end))
}

/// The direction the clockwise outline walks along the side after each corner (top, right, bottom,
/// left), which is where the next corner must start.
const SIDE_DIRS: [Vec2; 4] = [Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0), Vec2::new(-1.0, 0.0), Vec2::new(0.0, -1.0)];

/// Whether the corner after side `i` (counting from the one before it) may overlap the next: it
/// ends past where the next starts (walking the side would run backwards), or their boxes overlap
/// (a V-shaped cut can reach over the side's end).
fn may_overlap(pieces: &[BezPath; 4], i: usize) -> bool {
    let j = (i + 1) % 4;
    if let (Some((_, end)), Some((start, _))) = (piece_ends(&pieces[i]), piece_ends(&pieces[j]))
        && (start - end).dot(SIDE_DIRS[i]) < -1e-9
    {
        return true;
    }
    let (a, b) = (pieces[i].bounding_box(), pieces[j].bounding_box());
    let (w, h) = (a.x1.min(b.x1) - a.x0.max(b.x0), a.y1.min(b.y1) - a.y0.max(b.y0));
    w > 1e-9 && h > 1e-9
}

/// Whether some corner may overlap its neighbour: two cuts that reach each other (a box squashed
/// below its corner size, or a stroke moved in far) would fold the outline over itself.
fn pieces_overlap(pieces: &[BezPath; 4]) -> bool {
    (0..4).any(|i| may_overlap(pieces, i))
}

/// The outline of overlapping corner `pieces`, as a polygon: where two neighbouring cuts cross, each
/// is cut off at the crossing, so the cuts meet in one point and the side between them is gone.
/// `None` if no cuts cross after all.
fn trimmed_outline(pieces: &[BezPath; 4]) -> Option<BezPath> {
    let mut lines: Vec<Vec<Point>> = pieces
        .iter()
        .map(|piece| {
            let mut pts: Vec<Point> = Vec::new();
            figcraft_geom::kurbo::flatten(piece.elements().iter().copied(), 0.005, |el| match el {
                PathEl::MoveTo(p) | PathEl::LineTo(p) => pts.push(p),
                _ => {}
            });
            pts
        })
        .collect();
    let mut trimmed = false;
    for i in 0..4 {
        let j = (i + 1) % 4;
        let (Some(&end), Some(&start)) = (lines[i].last(), lines[j].first()) else { continue };
        if !may_overlap(pieces, i) {
            continue;
        }
        // The outermost crossing, so the whole overlap goes: the first cut's earliest one, with the
        // second cut's latest. Cuts that only meet at the side's two ends (a side of no length)
        // are not overlapping.
        let near = |p: Point, q: Point| (p.x - q.x).abs() < 1e-9 && (p.y - q.y).abs() < 1e-9;
        let found = (0..lines[i].len().saturating_sub(1)).find_map(|a| {
            (0..lines[j].len().saturating_sub(1)).rev().find_map(|b| {
                let x = segment_cross(lines[i][a], lines[i][a + 1], lines[j][b], lines[j][b + 1])?;
                (!(near(x, end) && near(x, start))).then_some((a, b, x))
            })
        });
        if let Some((a, b, x)) = found {
            lines[i].truncate(a + 1);
            lines[i].push(x);
            lines[j].drain(..=b);
            lines[j].insert(0, x);
            trimmed = true;
        }
    }
    if !trimmed {
        return None;
    }
    let mut path = BezPath::new();
    let mut last: Option<Point> = None;
    for p in lines.into_iter().flatten() {
        if last.is_some_and(|q| (q.x - p.x).abs() < 1e-9 && (q.y - p.y).abs() < 1e-9) {
            continue;
        }
        if last.is_none() {
            path.move_to(p);
        } else {
            path.line_to(p);
        }
        last = Some(p);
    }
    path.close_path();
    Some(path)
}

/// Where segment `a`–`b` meets `c`–`d` (ends included), unless they are parallel.
fn segment_cross(a: Point, b: Point, c: Point, d: Point) -> Option<Point> {
    let (r, s) = (b - a, d - c);
    let den = r.cross(s);
    if den.abs() < 1e-12 {
        return None;
    }
    let t = (c - a).cross(s) / den;
    let u = (c - a).cross(r) / den;
    let eps = 1e-9;
    ((-eps..=1.0 + eps).contains(&t) && (-eps..=1.0 + eps).contains(&u)).then(|| a + r * t.clamp(0.0, 1.0))
}

/// The notched box (corner sizes already clamped) moved in by `[top, right, bottom, left]`: the
/// box's moved sides with a square cut out of each corner, row by row. Every row of such a shape is
/// one span (the squares sit in the corners), so notches that reach each other, or the far side,
/// simply leave a narrower shape, or none.
fn notch_outline(w: f64, h: f64, radii: [f64; 4], inset: [f64; 4]) -> BezPath {
    let [t, r, b, l] = inset;
    let (top, bottom, left, right) = (t, h - b, l, w - r);
    if right - left <= 0.0 || bottom - top <= 0.0 {
        return BezPath::new();
    }
    // Per corner (tl, tr, br, bl), where its square ends: across (x) and down or up (y).
    let (tl, tr, br, bl) =
        ((radii[0] + l, radii[0] + t), (w - radii[1] - r, radii[1] + t), (w - radii[2] - r, h - radii[2] - b), (radii[3] + l, h - radii[3] - b));
    let mut ys = vec![top, bottom];
    for (size, y) in [(radii[0], tl.1), (radii[1], tr.1), (radii[2], br.1), (radii[3], bl.1)] {
        if size > 0.0 && y > top && y < bottom {
            ys.push(y);
        }
    }
    ys.sort_by(f64::total_cmp);
    ys.dedup();
    // The span of each row: (top y, bottom y, left x, right x), for rows that have one.
    let mut rows: Vec<(f64, f64, f64, f64)> = Vec::new();
    for pair in ys.windows(2) {
        let (y0, y1) = (pair[0], pair[1]);
        let mid = (y0 + y1) / 2.0;
        let mut x0 = left;
        let mut x1 = right;
        if radii[0] > 0.0 && mid < tl.1 {
            x0 = x0.max(tl.0);
        }
        if radii[3] > 0.0 && mid > bl.1 {
            x0 = x0.max(bl.0);
        }
        if radii[1] > 0.0 && mid < tr.1 {
            x1 = x1.min(tr.0);
        }
        if radii[2] > 0.0 && mid > br.1 {
            x1 = x1.min(br.0);
        }
        if x1 - x0 > 1e-9 {
            rows.push((y0, y1, x0, x1));
        }
    }
    // Rows that follow each other make one piece: down its right side, up its left.
    let mut path = BezPath::new();
    let mut i = 0;
    while i < rows.len() {
        let mut j = i + 1;
        while j < rows.len() && (rows[j].0 - rows[j - 1].1).abs() < 1e-9 {
            j += 1;
        }
        let run = &rows[i..j];
        let mut pts: Vec<Point> = Vec::new();
        for &(y0, y1, _, x1) in run {
            pts.extend([Point::new(x1, y0), Point::new(x1, y1)]);
        }
        for &(y0, y1, x0, _) in run.iter().rev() {
            pts.extend([Point::new(x0, y1), Point::new(x0, y0)]);
        }
        pts.dedup_by(|p, q| (p.x - q.x).abs() < 1e-9 && (p.y - q.y).abs() < 1e-9);
        if pts.len() > 1 && pts.first() == pts.last() {
            pts.pop();
        }
        for (k, p) in pts.into_iter().enumerate() {
            if k == 0 {
                path.move_to(p);
            } else {
                path.line_to(p);
            }
        }
        path.close_path();
        i = j;
    }
    path
}

/// The chamfered box (corner sizes already clamped) moved in by `[top, right, bottom, left]`, as a
/// convex polygon: the box's moved sides cut by each corner's moved diagonal. Cutting the box (not
/// walking its edges) keeps the result sound when the cuts meet or cross: a box squashed so that
/// two cuts reach each other comes to a sharp tip, and one moved in past its own size is empty.
fn chamfer_outline(w: f64, h: f64, radii: [f64; 4], inset: [f64; 4]) -> BezPath {
    let [t, r, b, l] = inset;
    let mut poly = vec![Point::new(l, t), Point::new(w - r, t), Point::new(w - r, h - b), Point::new(l, h - b)];
    if w - r - l <= 0.0 || h - b - t <= 0.0 {
        return BezPath::new();
    }
    // Per corner (tl, tr, br, bl): the sides' insets, and the diagonal as `nx * x + ny * y >= k`
    // (the cut x' + y' = c in the corner's own frame, moved inward by the mean of the insets).
    let cuts = [
        (radii[0], l, t, [1.0, 1.0], 0.0),
        (radii[1], r, t, [-1.0, 1.0], -w),
        (radii[2], r, b, [-1.0, -1.0], -w - h),
        (radii[3], l, b, [1.0, -1.0], -h),
    ];
    for (size, a, bb, n, shift) in cuts {
        if size <= 0.0 {
            continue;
        }
        let c = size + (a + bb) / 2.0 * std::f64::consts::SQRT_2;
        let f = |p: Point| n[0] * p.x + n[1] * p.y - (c + shift);
        let mut next = Vec::with_capacity(poly.len() + 1);
        for (i, &p) in poly.iter().enumerate() {
            let q = poly[(i + 1) % poly.len()];
            let (fp, fq) = (f(p), f(q));
            if fp >= 0.0 {
                next.push(p);
            }
            if (fp >= 0.0) != (fq >= 0.0) {
                next.push(p + (q - p) * (fp / (fp - fq)));
            }
        }
        poly = next;
        if poly.len() < 3 {
            return BezPath::new();
        }
    }
    poly.dedup_by(|p, q| (p.x - q.x).abs() < 1e-9 && (p.y - q.y).abs() < 1e-9);
    if poly.len() > 1 && poly.first() == poly.last() {
        poly.pop();
    }
    let mut path = BezPath::new();
    for (i, p) in poly.into_iter().enumerate() {
        if i == 0 {
            path.move_to(p);
        } else {
            path.line_to(p);
        }
    }
    path.close_path();
    path
}

/// One corner in its own frame: the corner point at the origin, its horizontal side along +x
/// (moved to `y = b`), its vertical side along +y (moved to `x = a`), the layer towards +x +y. The
/// path starts on the horizontal side and ends on the vertical one.
fn corner(style: CornerStyle, r: f64, a: f64, b: f64) -> BezPath {
    let mut p = BezPath::new();
    let square = |p: &mut BezPath| p.move_to((a, b));
    if r <= 0.0 {
        square(&mut p);
        return p;
    }
    // Diagonal cuts move by the mean of the two sides' insets.
    let d = (a + b) / 2.0;
    match style {
        CornerStyle::Round => {
            // Radius less the inset, centred where the sides' inset lines meet it.
            let (rx, ry) = ((r - a).max(0.0), (r - b).max(0.0));
            if rx <= 0.0 || ry <= 0.0 {
                square(&mut p);
            } else {
                let c = Point::new(r, r);
                let arc = Arc::new(c, (rx, ry), -std::f64::consts::FRAC_PI_2, -std::f64::consts::FRAC_PI_2, 0.0);
                p.move_to((r, b));
                arc.to_cubic_beziers(0.1, |p1, p2, p3| p.curve_to(p1, p2, p3));
                p.line_to((a, r));
            }
        }
        CornerStyle::Chamfer => {
            // The cut x + y = r moved inward by d along its normal.
            let c = r + d * std::f64::consts::SQRT_2;
            if c <= a + b {
                square(&mut p);
            } else {
                p.move_to((c - b, b));
                p.line_to((a, c - a));
            }
        }
        CornerStyle::Scoop => {
            let rho = r + d;
            if rho <= 0.0 || a * a + b * b >= rho * rho {
                square(&mut p);
            } else {
                let x1 = (rho * rho - b * b).sqrt();
                let y2 = (rho * rho - a * a).sqrt();
                let (start, end) = (b.atan2(x1), y2.atan2(a));
                let arc = Arc::new(Point::ORIGIN, (rho, rho), start, end - start, 0.0);
                p.move_to((x1, b));
                arc.to_cubic_beziers(0.1, |p1, p2, p3| p.curve_to(p1, p2, p3));
                p.line_to((a, y2));
            }
        }
        CornerStyle::Notch => {
            p.move_to((r + a, b));
            p.line_to((r + a, r + b));
            p.line_to((a, r + b));
        }
        CornerStyle::VNotch => {
            // Mouth at r/2 on each side, tip at (r, r); each side of the V moved inward by d.
            let s5 = 5.0_f64.sqrt();
            let (u1, n1) = (Vec2::new(1.0, 2.0) / s5, Vec2::new(2.0, -1.0) / s5);
            let (u2, n2) = (Vec2::new(2.0, 1.0) / s5, Vec2::new(-1.0, 2.0) / s5);
            let p1 = Point::new(r / 2.0, 0.0) + n1 * d;
            let p2 = Point::new(0.0, r / 2.0) + n2 * d;
            let first = p1 + u1 * ((b - p1.y) / u1.y);
            let last = p2 + u2 * ((a - p2.x) / u2.x);
            match meet(p1, u1, p2, u2) {
                Some(tip) if first.x > a && last.y > b && tip.x > first.x && tip.y > last.y => {
                    p.move_to(first);
                    p.line_to(tip);
                    p.line_to(last);
                }
                _ => square(&mut p),
            }
        }
    }
    p
}

/// Where the lines through `p` along `u` and through `q` along `v` cross.
fn meet(p: Point, u: Vec2, q: Point, v: Vec2) -> Option<Point> {
    let den = u.cross(v);
    if den.abs() < 1e-12 {
        return None;
    }
    let t = (q - p).cross(v) / den;
    Some(p + u * t)
}

/// Per-side strokes (weights `[top, right, bottom, left]`) of a box with styled corners: the
/// ring between the outline grown by each side's outer share of its weight and the one shrunk by
/// its inner share, the inner edge running against the outer one (a ring under non-zero too).
pub fn side_strokes(w: f64, h: f64, radii: [f64; 4], style: CornerStyle, sides: [f64; 4], align: StrokeAlign) -> BezPath {
    let sides = sides.map(|s| if s.is_finite() { s.max(0.0) } else { 0.0 });
    if sides.iter().sum::<f64>() <= 0.0 {
        return BezPath::new();
    }
    let out = match align {
        StrokeAlign::Inside => 0.0,
        StrokeAlign::Center => 0.5,
        StrokeAlign::Outside => 1.0,
    };
    let mut ring = offset_outline(w, h, radii, style, sides.map(|s| -s * out));
    let inner = sides.map(|s| s * (1.0 - out));
    let [t, r, b, l] = inner;
    if w - l - r > 0.0 && h - t - b > 0.0 {
        ring.extend(offset_outline(w, h, radii, style, inner).reverse_subpaths().elements().iter().copied());
    }
    ring
}
