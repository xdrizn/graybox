//! Graybox: dragging one end of a line, as Figma does it (G21). The dragged end follows the
//! pointer; with Shift it slides along the line, keeping the line's angle (a 30° line stays at
//! 30°); with Alt the other end moves the opposite way, so the centre stays where it is. Shift and
//! Alt together: the line grows or shrinks about its centre at its angle.

use figcraft_geom::{Affine, Point, Vec2};

/// The line's two ends `(start, end)` on the page after the drag: `frame` is its transform when
/// the drag started (its length `w0` along the x axis), `first` whether the dragged end is the
/// start, `p` the pointer.
pub(crate) fn dragged(frame: Affine, w0: f64, first: bool, p: Point, shift: bool, alt: bool) -> (Point, Point) {
    let (s0, e0) = (frame * Point::ZERO, frame * Point::new(w0, 0.0));
    let (held, grabbed) = if first { (e0, s0) } else { (s0, e0) };
    let centre = s0.midpoint(e0);
    // The pivot: the end that is held, or the centre with Alt.
    let pivot = if alt { centre } else { held };
    let mut end = p;
    if shift && let Some(dir) = direction(frame, grabbed - pivot) {
        end = pivot + dir * (p - pivot).dot(dir);
    }
    let other = if alt { centre + (centre - end) } else { held };
    if !(end.x.is_finite() && end.y.is_finite() && other.x.is_finite() && other.y.is_finite()) {
        return (s0, e0);
    }
    if first { (end, other) } else { (other, end) }
}

/// The unit vector from the pivot to the grabbed end (the line's own x axis when they meet).
fn direction(frame: Affine, v: Vec2) -> Option<Vec2> {
    let len = v.hypot();
    if len.is_finite() && len > 1e-9 {
        return Some(v / len);
    }
    let x = frame * Point::new(1.0, 0.0) - frame * Point::ZERO;
    let lx = x.hypot();
    (lx.is_finite() && lx > 1e-9).then(|| x / lx)
}

/// The end point of a straight path being dragged in vector edit mode.
pub(crate) struct StraightEnd {
    /// The dragged point and the other end of its segment.
    pub v: usize,
    pub h: usize,
    /// Where they are on the page.
    pub grabbed: Point,
    pub held: Point,
    /// The other end has no other segment (the path is this one segment): Alt can move it.
    pub lone: bool,
}

/// `verts` of vector `id` when they are one point at the end of a straight segment (it has no
/// other segment, and the segment no curve).
pub(crate) fn straight_end(doc: &figcraft_doc::Document, id: figcraft_doc::NodeId, verts: &[usize]) -> Option<StraightEnd> {
    let v = *verts.first()?;
    if verts.iter().any(|o| *o != v) {
        return None;
    }
    let figcraft_doc::NodeKind::Vector { network } = &doc.node(id)?.kind else { return None };
    let mut touching = network.segments.iter().filter(|s| s.a == v || s.b == v);
    let s = touching.next()?;
    if touching.next().is_some() || s.a == s.b {
        return None;
    }
    let flat = |t: (f64, f64)| t.0.abs() + t.1.abs() < 1e-9;
    if !(flat(s.ta) && flat(s.tb)) {
        return None;
    }
    let h = if s.a == v { s.b } else { s.a };
    let lone = network.segments.iter().filter(|s| s.a == h || s.b == h).count() == 1;
    let w = doc.world_transform(id);
    let (pv, ph) = (network.vertices.get(v)?, network.vertices.get(h)?);
    Some(StraightEnd { v, h, grabbed: w * pv.point(), held: w * ph.point(), lone })
}

/// The same for a straight vector path's end point in vector edit mode (`held` the other end of
/// its segment, `grabbed` where the dragged point was): where the point goes, and where `held`
/// goes (it moves only with Alt).
pub(crate) fn path_end(held: Point, grabbed: Point, p: Point, shift: bool, alt: bool) -> (Point, Point) {
    let v = grabbed - held;
    let len = v.hypot();
    if !(len.is_finite() && len > 1e-9) {
        return (p, held);
    }
    let frame = Affine::translate(held.to_vec2()) * Affine::rotate(v.atan2());
    let (h, e) = dragged(frame, len, false, p, shift, alt);
    (e, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Point, b: (f64, f64)) -> bool {
        (a.x - b.0).abs() < 1e-6 && (a.y - b.1).abs() < 1e-6
    }

    /// A line from (0, 0), 100 long at 30°.
    fn line() -> Affine {
        Affine::rotate(30f64.to_radians())
    }

    #[test]
    fn a_free_drag_moves_only_the_end() {
        let (a, b) = dragged(line(), 100.0, false, Point::new(50.0, 80.0), false, false);
        assert!(near(a, (0.0, 0.0)) && near(b, (50.0, 80.0)));
    }

    #[test]
    fn shift_keeps_the_angle() {
        let (a, b) = dragged(line(), 100.0, false, Point::new(200.0, 0.0), true, false);
        assert!(near(a, (0.0, 0.0)));
        let ang = (b - a).atan2().to_degrees();
        assert!((ang - 30.0).abs() < 1e-6, "{ang}");
        // The pointer projected onto the line: 200 · cos 30°.
        assert!(((b - a).hypot() - 200.0 * 30f64.to_radians().cos()).abs() < 1e-6);
        // The start dragged with Shift slides along the line too.
        let (a, b) = dragged(line(), 100.0, true, Point::new(-50.0, 0.0), true, false);
        let e = Affine::rotate(30f64.to_radians()) * Point::new(100.0, 0.0);
        assert!(near(b, (e.x, e.y)));
        assert!(((b - a).atan2().to_degrees() - 30.0).abs() < 1e-6);
    }

    #[test]
    fn alt_moves_both_ends_about_the_centre() {
        let c = Affine::rotate(30f64.to_radians()) * Point::new(50.0, 0.0);
        let (a, b) = dragged(line(), 100.0, false, Point::new(c.x + 10.0, c.y + 70.0), false, true);
        assert!(near(b, (c.x + 10.0, c.y + 70.0)));
        assert!(near(a, (c.x - 10.0, c.y - 70.0)));
        // Shift and Alt: at its angle, about its centre.
        let (a, b) = dragged(line(), 100.0, false, Point::new(500.0, 0.0), true, true);
        assert!(near(a.midpoint(b), (c.x, c.y)));
        assert!(((b - a).atan2().to_degrees() - 30.0).abs() < 1e-6);
    }

    #[test]
    fn a_line_of_no_length_and_junk_stay_safe() {
        let (a, b) = dragged(line(), 0.0, false, Point::new(10.0, 10.0), true, false);
        assert!(a.x.is_finite() && b.x.is_finite());
        let (a, b) = dragged(line(), 100.0, false, Point::new(f64::NAN, 1.0), true, true);
        assert!(a.x.is_finite() && b.x.is_finite());
        let (e, h) = path_end(Point::new(1.0, 1.0), Point::new(1.0, 1.0), Point::new(5.0, 5.0), true, true);
        assert!(near(e, (5.0, 5.0)) && near(h, (1.0, 1.0)));
    }

    #[test]
    fn a_path_end_keeps_its_segment_angle() {
        let (e, h) = path_end(Point::new(0.0, 0.0), Point::new(10.0, 10.0), Point::new(30.0, 0.0), true, false);
        assert!(near(h, (0.0, 0.0)) && near(e, (15.0, 15.0)));
        let (e, h) = path_end(Point::new(0.0, 0.0), Point::new(10.0, 0.0), Point::new(20.0, 4.0), false, true);
        assert!(near(e, (20.0, 4.0)) && near(h, (-10.0, -4.0)));
    }
}
