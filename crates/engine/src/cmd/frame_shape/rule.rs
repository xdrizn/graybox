//! Graybox: a vector's outline made one a frame draws the same (G19.2).
//!
//! A vector can be filled by the even-odd rule (a hole is a hole whichever way its points run: how
//! the vector editor makes one). A frame is always filled, clipped and clicked by the non-zero
//! rule, where a hole has to run the other way round than what it is cut from. So the loops of an
//! even-odd outline are turned round where they have to be, which keeps its points as they are;
//! one that crosses itself, which no turning round can settle, is traced along what it fills.

use figcraft_doc::{VectorNetwork, WindingRule};
use figcraft_geom::kurbo::ParamCurve;
use figcraft_geom::{BezPath, Point, Shape};

/// Past this many loops an outline is traced instead of its loops being looked at one by one.
const MAX_LOOPS: usize = 256;
/// How many places along a loop are looked at to tell what it lies in.
const LOOKS: usize = 4;

/// Lists the loops of `net` from the point a vector's stroke starts them at, where a frame's stroke
/// starts too: dashes, a width profile and a brush go on starting there. A loop that is the only
/// one, or that the even-odd rule fills, is also listed the way the stroke runs (no other loop's
/// fill hangs on it, or [`nonzero`] settles it next). The loops of points where several lines meet
/// are left alone, and those of one or two lines, which have one way to be listed.
pub(super) fn start_as_stroked(net: &mut VectorNetwork) {
    let mut lines = vec![0usize; net.vertices.len()];
    for v in net.segments.iter().flat_map(|s| [s.a, s.b]) {
        if let Some(n) = lines.get_mut(v) {
            *n += 1;
        }
    }
    let alone = net.regions.iter().map(|r| r.loops.len()).sum::<usize>() == 1;
    let free = alone || net.regions.iter().any(|r| r.winding == WindingRule::EvenOdd);
    let segments = &net.segments;
    for l in net.regions.iter_mut().flat_map(|r| &mut r.loops) {
        let ends: Option<Vec<[usize; 2]>> = l.iter().map(|i| segments.get(*i).map(|s| [s.a, s.b])).collect();
        let Some(ends) = ends.filter(|e| e.len() >= 3) else { continue };
        if ends.iter().flatten().any(|v| lines.get(*v) != Some(&2)) {
            continue;
        }
        // (a stroke starts at the first of the loop's points, along the first of its two lines)
        let Some(first) = ends.iter().flatten().copied().min() else { continue };
        let at: Vec<usize> = (0..ends.len()).filter(|i| ends.get(*i).is_some_and(|e| e.contains(&first))).collect();
        let Some(start) = at.iter().copied().min_by_key(|i| l.get(*i)) else { continue };
        let n = l.len();
        l.rotate_left(start);
        // Listed this way round, the line after the first one leaves from its other end; when it
        // leaves from the point the stroke starts at, the loop runs the other way.
        let other = at.iter().copied().find(|i| *i != start).map(|i| (i + n - start) % n);
        if other == Some(1) {
            if free {
                // (the first line stays the first one)
                l.reverse();
                l.rotate_right(1);
            } else {
                // the same way round as before, from the same point
                l.rotate_left(1);
            }
        }
    }
}

/// `net` as an outline that fills the same area by the non-zero rule, rounded points drawn with
/// `smoothing`. The network as it is when that is its rule already; None for one too complex to
/// work that out for.
pub(super) fn nonzero(mut net: VectorNetwork, smoothing: f64) -> Option<VectorNetwork> {
    if net.regions.iter().all(|r| r.winding == WindingRule::NonZero) {
        return Some(net);
    }
    let drawn = |net: &VectorNetwork| figcraft_doc::geometry::drawn_network(net, smoothing).fill_path();
    let was = figcraft_pathops::simplify_with_rule(&drawn(&net), true);
    for r in &mut net.regions {
        r.winding = WindingRule::NonZero;
    }
    let settled = turn_round(&mut net);
    let was = was.ok()?;
    // The non-zero rule never fills less than the even-odd one: the same area is the same shape.
    let same = settled
        && figcraft_pathops::simplify_with_rule(&drawn(&net), false).is_ok_and(|now| {
            let (a, b) = (was.area().abs(), now.area().abs());
            (a - b).abs() <= a.max(b) * 1e-4
        });
    Some(if same { net } else { VectorNetwork::from_path(&was) })
}

/// A loop of an outline: its region, its place there, its path, and the sign of its area (which
/// way round it runs).
struct Loop {
    region: usize,
    index: usize,
    path: BezPath,
    sign: f64,
    /// The loops it lies in.
    inside: Vec<usize>,
}

/// Turns the loops of `net` round so that each one that lies in others runs the other way than the
/// one right round it; those in no other stay as they are. False when that could not be done.
fn turn_round(net: &mut VectorNetwork) -> bool {
    let places = net.regions.iter().enumerate().flat_map(|(r, region)| (0..region.loops.len()).map(move |l| (r, l)));
    let places: Vec<(usize, usize)> = places.take(MAX_LOOPS + 1).collect();
    if places.len() > MAX_LOOPS {
        return false;
    }
    let path_of = |net: &VectorNetwork, region: usize, index: usize| {
        net.regions.get(region).and_then(|r| r.loops.get(index)).map(|l| net.loop_path(l)).unwrap_or_default()
    };
    let mut loops: Vec<Loop> = places
        .into_iter()
        .map(|(region, index)| {
            let path = path_of(net, region, index);
            Loop { region, index, sign: path.area().signum(), path, inside: Vec::new() }
        })
        .collect();
    let inside: Vec<Vec<usize>> = (0..loops.len()).map(|i| lies_in(&loops, i)).collect();
    for (l, inside) in loops.iter_mut().zip(inside) {
        l.inside = inside;
    }
    // (from the outside in: a loop is turned by the way the one round it runs by then)
    let mut order: Vec<usize> = (0..loops.len()).collect();
    order.sort_by_key(|i| loops.get(*i).map_or(0, |l| l.inside.len()));
    for i in order {
        let Some(l) = loops.get(i) else { continue };
        let depth = l.inside.len();
        let round = l.inside.iter().filter_map(|j| loops.get(*j)).find(|o| o.inside.len() + 1 == depth);
        let (region, index, sign) = (l.region, l.index, l.sign);
        if depth == 0 || round.is_some_and(|o| o.sign != sign) {
            continue;
        }
        if round.is_none() {
            return false;
        }
        reverse(net, region, index);
        let turned = path_of(net, region, index).area().signum();
        if turned == sign {
            return false;
        }
        if let Some(l) = loops.get_mut(i) {
            l.sign = turned;
        }
    }
    true
}

/// The loops of `loops` that loop `i` lies in, looked up just inside it at a few places (a loop
/// that only touches it there is left out by the others).
fn lies_in(loops: &[Loop], i: usize) -> Vec<usize> {
    let Some(l) = loops.get(i) else { return Vec::new() };
    let b = l.path.bounding_box();
    let hair = (b.width() + b.height()) * 1e-5;
    let segments: Vec<_> = l.path.segments().collect();
    let step = (segments.len() / LOOKS).max(1);
    let mut found: Option<Vec<usize>> = None;
    for s in segments.iter().step_by(step).take(LOOKS + 1) {
        let (mid, next) = (s.eval(0.5), s.eval(0.501));
        let along = next - mid;
        if along.hypot() < 1e-12 {
            continue;
        }
        let aside = figcraft_geom::Vec2::new(-along.y, along.x) * (hair / along.hypot());
        let Some(p) = [mid + aside, mid - aside].into_iter().find(|p| l.path.winding(*p) != 0) else { continue };
        let here: Vec<usize> = loops.iter().enumerate().filter(|(j, o)| *j != i && holds(&o.path, p)).map(|(j, _)| j).collect();
        if found.as_ref().is_none_or(|f| here.len() < f.len()) {
            found = Some(here);
        }
    }
    found.unwrap_or_default()
}

fn holds(path: &BezPath, p: Point) -> bool {
    path.winding(p) != 0
}

/// Turns a loop of `net` round (as `vector.reverseLoop` does): its segments are listed the other
/// way, and one of a loop of one or two, which run by how they are kept, is kept the other way.
fn reverse(net: &mut VectorNetwork, region: usize, index: usize) {
    let Some(l) = net.regions.get_mut(region).and_then(|r| r.loops.get_mut(index)) else { return };
    l.reverse();
    let kept = if l.len() <= 2 { l.first().copied() } else { None };
    if let Some(s) = kept.and_then(|i| net.segments.get_mut(i)) {
        std::mem::swap(&mut s.a, &mut s.b);
        std::mem::swap(&mut s.ta, &mut s.tb);
    }
}
