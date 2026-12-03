//! Graybox (G23.4): a brush's Fade as real transparency. A vector stroke is one shape filled with
//! its paints, so a faded stroke is painted through its own outline as a clip: under it go bands
//! across the stroke, each covering a stretch of its length and filled at an opacity of its own.
//! Where they overlap they add up, so the stroke goes from clear at a faded end to solid past the
//! fade in small, even steps (about a page unit apart, at most [`MAX_STEPS`]), with no seams:
//! every step's edge is the anti-aliased edge of one more band over the ones under it. The bands
//! are simple shapes (a few points per step), so a long, grainy stroke costs one outline and a
//! few bands, not one outline per step. The canvas, Play, PNG, SVG, PDF and the Unity sprites all
//! draw the same bands.

use super::kit;
use crate::brush::{BrushKind, MAX_STRETCH_STEPS, STRETCH_STEPS, preset, stretch};
use crate::width::polylines;
use figcraft_doc::{Brush, StrokeAlign, StrokeProps, VectorNetwork};
use figcraft_geom::kurbo::BezPath;

/// The most opacity steps a fade is painted in.
pub const MAX_STEPS: usize = 64;
/// About how far apart the steps are along the stroke, in page units.
const STEP_LEN: f64 = 1.0;
/// How far across the bands reach, in the shape's unit space: past the farthest a brush's shape
/// reaches ([`figcraft_doc::Brush::SHAPE_REACH`]), so the outline alone draws the stroke's edges.
const BAND_REACH: f64 = figcraft_doc::Brush::SHAPE_REACH + 0.1;

/// How opaque a stroke fading over `(start, end)` (parts of its length) is at `x` (0..1 along):
/// 0 at a faded end, 1 past the fades, eased.
pub fn alpha_at(x: f64, (start, end): (f64, f64)) -> f64 {
    let s = |u: f64| {
        let u = u.clamp(0.0, 1.0);
        u * u * (3.0 - 2.0 * u)
    };
    let a = if start > 1e-9 { s(x / start) } else { 1.0 };
    let b = if end > 1e-9 { s((1.0 - x) / end) } else { 1.0 };
    a * b
}

/// The bands a faded brush stroke is painted in, bottom first, each with its opacity (0..1, to
/// multiply the paints' own): each is filled clipped by the stroke's whole outline
/// ([`crate::stroke_outline_of`]). `None`: nothing fades, fill that outline as usual.
pub fn stroke_bands(path: &BezPath, props: &StrokeProps, closed_shape: bool, net: Option<&VectorNetwork>) -> Option<Vec<(BezPath, f64)>> {
    let brush = props.brush.as_ref()?;
    let b = brush.sanitized();
    if !kit::handles(&b.preset) || (b.fade_start.unwrap_or(0.0) <= 1e-9 && b.fade_end.unwrap_or(0.0) <= 1e-9) {
        return None;
    }
    if !(props.weight.is_finite() && props.weight > 0.0) || net.and_then(|n| crate::points::Styled::new(n, props)).is_some() {
        return None;
    }
    let w = props.weight.min(crate::MAX_STROKE_WIDTH);
    // Inside and Outside draw it twice as wide and clip half away: so do the bands.
    let align = if closed_shape { props.align } else { StrokeAlign::Center };
    let width = if align == StrokeAlign::Center { w } else { w * 2.0 };
    let mut bands = brush_bands(path, width, props, &b)?;
    if !closed_shape {
        // Arrowheads, solid, at ends that do not fade (a faded end has none to show).
        let (fs, fe) = kit::fades(&b, false);
        for (at_end, cap, fade) in [(false, props.cap_start, fs), (true, props.cap_end, fe)] {
            if fade <= 1e-9
                && cap.is_arrow()
                && let Some(head) = crate::arrowhead(path, cap, w, at_end)
                && let Some((top, _)) = bands.last_mut()
            {
                top.extend(head.elements().iter().copied());
            }
        }
    }
    bands.retain(|(p, _)| !p.elements().is_empty());
    (!bands.is_empty()).then_some(bands)
}

/// The bands of a faded stretch brush drawn `width` wide along `path`.
fn brush_bands(path: &BezPath, width: f64, props: &StrokeProps, brush: &Brush) -> Option<Vec<(BezPath, f64)>> {
    let p = preset(&brush.preset)?;
    if p.kind != BrushKind::Stretch {
        return None;
    }
    let lines = polylines(path)?;
    // One count of steps for every subpath, from the longest fade.
    let faded = lines.iter().map(|l| {
        let (s, e) = kit::fades(brush, l.closed);
        s.max(e) * l.length()
    });
    let faded = faded.fold(0.0f64, f64::max);
    if !(faded.is_finite() && faded > 1e-9) {
        return None;
    }
    let n = (faded / STEP_LEN).ceil().clamp(3.0, MAX_STEPS as f64) as usize;
    let profile = props.profile().map(|pr| pr.sanitized());
    let scale = |t: f64| width * profile.as_ref().map_or(1.0, |pr| super::pressed(brush, pr.scale_at(t)));
    // A quarter of the shape's steps: a band only has to hold the stroke, with room to spare.
    let steps = (MAX_STRETCH_STEPS / lines.len().max(1)).clamp(8, STRETCH_STEPS) / 4;
    let mut out = vec![BezPath::new(); n];
    for line in &lines {
        // Laid out as the shape is (a loop's ends where its seam is).
        let line = super::seam(line, brush);
        // One stroke weight along, as a part of the length.
        let weight = (width.abs() / line.length().max(1e-9)).min(0.5);
        for (band, spans) in out.iter_mut().zip(spans(kit::fades(brush, line.closed), n, weight)) {
            for (lo, hi) in spans {
                let mut rect = BezPath::new();
                rect.move_to((lo, -BAND_REACH));
                rect.line_to((hi, -BAND_REACH));
                rect.line_to((hi, BAND_REACH));
                rect.line_to((lo, BAND_REACH));
                rect.close_path();
                stretch(band, &rect, &line, steps, &scale);
            }
        }
    }
    Some(out.into_iter().zip(opacities(n)).collect())
}

/// Each band's opacity, bottom first: over the ones under it, band `k` (1-based) of `n` brings the
/// stroke to `k / n` opaque; the top one is solid.
pub fn opacities(n: usize) -> impl Iterator<Item = f64> {
    (1..=n).map(move |k| 1.0 / (n + 1 - k) as f64)
}

/// The stretches of a subpath's length (0..1) each of `n` bands covers for fades `fade`: band `k`
/// where the stroke is at least about `k / n` opaque. Below the solid top band, a band stops a
/// stroke `weight` into the solid part (where the top band hides it).
fn spans((fs, fe): (f64, f64), n: usize, weight: f64) -> Vec<Vec<(f64, f64)>> {
    let at = |k: usize| {
        let level = (k as f64 - 0.5) / n as f64;
        (if fs > 1e-9 { kit::cut(fs, level) } else { 0.0 }, if fe > 1e-9 { 1.0 - kit::cut(fe, level) } else { 1.0 })
    };
    let (sl, sr) = at(n);
    let solid = sr - sl > 2.0 * weight;
    (1..=n)
        .map(|k| {
            let (l, r) = at(k);
            if r <= l {
                Vec::new()
            } else if k == n || !solid {
                vec![(l, r)]
            } else {
                let mut v = Vec::new();
                if fs > 1e-9 {
                    v.push((l, (sl + weight).min(r)));
                }
                if fe > 1e-9 {
                    v.push(((sr - weight).max(l), r));
                }
                v
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
