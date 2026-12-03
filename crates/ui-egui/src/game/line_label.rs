//! Graybox (G21.5): a selected line's size label lies along the line, under its middle, as Figma
//! draws it, kept readable (never upside down).

use egui::epaint::TextShape;
use egui::{Color32, Pos2, Rect, Shape, Vec2, vec2};

/// Gap between the line and the label, in screen points.
const GAP: f32 = 9.0;

/// The label's angle (radians) and the unit vectors along it and across it, pointing down the
/// screen; None for a line too short on screen to have a direction.
pub(crate) fn frame(a: Pos2, b: Pos2) -> Option<(f32, Vec2, Vec2)> {
    let d = b - a;
    let len = d.length();
    if !len.is_finite() || len < 1e-3 {
        return None;
    }
    let mut u = d / len;
    // Readable: the text runs left to right (straight up and down reads bottom to top).
    if u.x < 0.0 || (u.x == 0.0 && u.y > 0.0) {
        u = -u;
    }
    let mut n = vec2(-u.y, u.x);
    if n.y < 0.0 || (n.y == 0.0 && n.x < 0.0) {
        n = -n;
    }
    Some((u.y.atan2(u.x), u, n))
}

/// The four corners of a `size` box centred on `c`, turned to `u` / `n`.
pub(crate) fn corners(c: Pos2, size: Vec2, u: Vec2, n: Vec2) -> [Pos2; 4] {
    let (hu, hn) = (u * size.x / 2.0, n * size.y / 2.0);
    [c - hu - hn, c + hu - hn, c + hu + hn, c - hu + hn]
}

/// Draws `text` in a pill along the line from `a` to `b` (screen points); returns the screen box
/// it covers, or None when the line has no direction on screen (the caller draws the usual label).
pub(crate) fn draw(painter: &egui::Painter, a: Pos2, b: Pos2, text: String, fill: Color32) -> Option<Rect> {
    let (angle, u, n) = frame(a, b)?;
    let galley = painter.layout_no_wrap(text, crate::theme::semibold(11.0), Color32::WHITE);
    let size = galley.size() + vec2(8.0, 4.0);
    let mid = a + (b - a) / 2.0;
    let c = mid + n * (GAP + size.y / 2.0);
    let q = corners(c, size, u, n);
    painter.add(Shape::convex_polygon(q.to_vec(), fill, egui::Stroke::NONE));
    let g = galley.size();
    let at = c - u * g.x / 2.0 - n * g.y / 2.0;
    painter.add(TextShape::new(at, galley, Color32::WHITE).with_angle(angle));
    Some(Rect::from_points(&q))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    fn near(a: Vec2, b: Vec2) -> bool {
        (a - b).length() < 1e-5
    }

    #[test]
    fn the_label_reads_left_to_right_under_the_line() {
        // (from, to, along, across)
        let rows = [
            (pos2(0.0, 0.0), pos2(10.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0)),
            (pos2(10.0, 0.0), pos2(0.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0)),
            (pos2(0.0, 10.0), pos2(10.0, 0.0), vec2(1.0, -1.0).normalized(), vec2(1.0, 1.0).normalized()),
            (pos2(0.0, 0.0), pos2(0.0, 10.0), vec2(0.0, -1.0), vec2(1.0, 0.0)),
        ];
        for (a, b, u0, n0) in rows {
            let (_, u, n) = frame(a, b).unwrap();
            assert!(near(u, u0) && near(n, n0), "{a:?} → {b:?}: {u:?} {n:?}");
        }
        assert!(frame(pos2(1.0, 1.0), pos2(1.0, 1.0)).is_none(), "no direction, no turned label");
        assert!(frame(pos2(f32::NAN, 0.0), pos2(1.0, 1.0)).is_none());
    }

    #[test]
    fn the_pill_is_turned_with_the_line() {
        let (_, u, n) = frame(pos2(0.0, 10.0), pos2(10.0, 0.0)).unwrap();
        let q = corners(pos2(0.0, 0.0), vec2(20.0, 10.0), u, n);
        assert!(((q[1] - q[0]).length() - 20.0).abs() < 1e-4 && ((q[3] - q[0]).length() - 10.0).abs() < 1e-4);
        assert!(near((q[1] - q[0]).normalized(), u));
    }
}
