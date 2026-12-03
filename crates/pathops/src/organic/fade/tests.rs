//! Graybox (G23.4): faded brush strokes as bands of opacity under their outline.

use figcraft_doc::{Brush, StrokeAlign, StrokeCap, StrokeProps};
use figcraft_geom::kurbo::{BezPath, Circle, Point, Shape};

use super::{MAX_STEPS, alpha_at, opacities, stroke_bands};
use crate::organic::kit::MENU;

fn line(len: f64) -> BezPath {
    let mut p = BezPath::new();
    p.move_to((0.0, 0.0));
    p.line_to((len, 0.0));
    p
}

fn props(weight: f64, b: &Brush) -> StrokeProps {
    StrokeProps { weight, align: StrokeAlign::Center, brush: Some(b.clone()), ..Default::default() }
}

/// How opaque the stroke paints point `p`: the bands over it stacked, inside its outline.
fn alpha(outline: &BezPath, bands: &[(BezPath, f64)], p: Point) -> f64 {
    if outline.winding(p) == 0 {
        return 0.0;
    }
    1.0 - bands.iter().filter(|(l, _)| l.winding(p) != 0).fold(1.0, |clear, (_, o)| clear * (1.0 - o))
}

#[test]
fn only_a_faded_vector_brush_paints_in_bands() {
    let plain = Brush::new("ink");
    assert!(stroke_bands(&line(200.0), &props(10.0, &plain), false, None).is_none());
    // An older brush keeps drawing as it did, whatever the file says.
    let old = Brush { fade_end: Some(0.5), ..Brush::new("ribbon") };
    assert!(stroke_bands(&line(200.0), &props(10.0, &old), false, None).is_none());
    // An even loop has no ends to fade.
    let even = Brush { fade_end: Some(0.5), loop_ends: false, ..Brush::new("ink") };
    let circle = Circle::new((0.0, 0.0), 50.0).to_path(0.05);
    assert!(stroke_bands(&circle, &props(10.0, &even), true, None).is_none());
    let faded = Brush { fade_end: Some(0.5), ..Brush::new("ink") };
    let bands = stroke_bands(&line(200.0), &props(10.0, &faded), false, None).unwrap();
    assert!(bands.len() >= 3 && bands.len() <= MAX_STEPS, "{}", bands.len());
    assert_eq!(bands.last().map(|(_, o)| *o), Some(1.0));
}

#[test]
fn opacities_stack_up_to_even_steps() {
    for n in [3, 10, MAX_STEPS] {
        let mut clear = 1.0;
        for (k, o) in opacities(n).enumerate() {
            clear *= 1.0 - o;
            assert!((1.0 - clear - (k + 1) as f64 / n as f64).abs() < 1e-9);
        }
    }
}

#[test]
fn a_faded_stroke_goes_from_clear_to_solid_smoothly() {
    for id in MENU {
        let b = Brush { fade_start: Some(0.2), fade_end: Some(0.4), taper: false, organic: Some(0.0), grain: Some(0.0), ..Brush::new(*id) };
        let len = 400.0;
        let p = props(20.0, &b);
        let outline = crate::stroke_outline(&line(len), &p, false);
        let bands = stroke_bands(&line(len), &p, false, None).unwrap();
        let n = bands.len() as f64;
        // Along the middle of the stroke the opacity follows the fade, within a step.
        let mut last = 0.0;
        for i in 1..100 {
            let x = i as f64 / 100.0;
            let want = alpha_at(x, (0.2, 0.4));
            let got = alpha(&outline, &bands, Point::new(x * len, 0.0));
            if *id != "dry" {
                assert!((got - want).abs() <= 1.0 / n + 0.02, "{id} at {x}: {got} want {want}");
            }
            if x > 0.6 && got > 0.0 && last > 0.0 {
                // Fading out: never up again (the dry brush's gaps are 0).
                assert!(got <= last + 1e-9, "{id} at {x}: {got} after {last}");
            }
            last = got;
        }
        assert!(alpha(&outline, &bands, Point::new(0.5 * len, 0.0)) > 0.999 || *id == "dry", "{id}");
    }
}

#[test]
fn the_bands_cover_the_whole_outline() {
    for id in MENU {
        let b = Brush { fade_start: Some(0.3), fade_end: Some(0.3), organic: Some(1.0), ..Brush::new(*id) };
        for align in [StrokeAlign::Center, StrokeAlign::Inside, StrokeAlign::Outside] {
            let p = StrokeProps { align, ..props(14.0, &b) };
            for (path, closed) in [(line(300.0), false), (Circle::new((0.0, 0.0), 60.0).to_path(0.05), true)] {
                let outline = crate::stroke_outline(&path, &p, closed);
                let bands = stroke_bands(&path, &p, closed, None).unwrap();
                let bb = outline.bounding_box().inflate(2.0, 2.0);
                let (mut missing, mut painted) = (0, 0);
                for i in 0..80 {
                    for j in 0..40 {
                        let q = Point::new(bb.x0 + bb.width() * (i as f64 + 0.5) / 80.0, bb.y0 + bb.height() * (j as f64 + 0.5) / 40.0);
                        if outline.winding(q) == 0 {
                            continue;
                        }
                        painted += 1;
                        // Left out only at the very tips, under half a step of opacity.
                        let tip = !closed && alpha_at(q.x / 300.0, (0.3, 0.3)) < 0.5 / bands.len() as f64;
                        missing += usize::from(!tip && !bands.iter().any(|(l, _)| l.winding(q) != 0));
                    }
                }
                // A loop's tips (where its ends meet) are not told apart here: a little leeway.
                let leeway = if closed { 33 } else { 200 };
                assert!(missing * leeway < painted, "{id} {align:?} closed {closed}: {missing} missing of {painted}");
            }
        }
    }
}

#[test]
fn an_arrowhead_shows_at_an_end_that_does_not_fade() {
    let b = Brush { fade_start: Some(0.3), ..Brush::new("ink") };
    let p = StrokeProps { cap_start: StrokeCap::LineArrow, cap_end: StrokeCap::LineArrow, ..props(6.0, &b) };
    let bands = stroke_bands(&line(200.0), &p, false, None).unwrap();
    let top = &bands.last().unwrap().0;
    let head = crate::arrowhead(&line(200.0), StrokeCap::LineArrow, 6.0, true).unwrap();
    assert!(top.bounding_box().x1 >= head.bounding_box().x1 - 1e-6);
}

#[test]
fn bands_are_cheap_whatever_the_brush() {
    // A band is a few points per step, not a copy of the brush's grainy outline.
    for id in MENU {
        let b = Brush { grain: Some(1.0), fade_start: Some(0.5), fade_end: Some(0.5), ..Brush::new(*id) };
        let p = props(14.0, &b);
        let whole = crate::stroke_outline(&line(2000.0), &p, false).elements().len();
        let bands: usize = stroke_bands(&line(2000.0), &p, false, None).unwrap().iter().map(|(l, _)| l.elements().len()).sum();
        assert!(bands < whole.max(4_000), "{id}: {bands} band points, {whole} in the outline");
    }
}

#[test]
fn junk_fades_draw_safely() {
    for id in MENU {
        for (s, e) in [(f64::NAN, 0.5), (9.0, 9.0), (f64::INFINITY, f64::NEG_INFINITY), (1e-300, 1.0)] {
            let b = Brush { fade_start: Some(s), fade_end: Some(e), ..Brush::new(*id) };
            for path in [line(0.001), line(1e5), Circle::new((0.0, 0.0), 0.01).to_path(0.05)] {
                if let Some(bands) = stroke_bands(&path, &props(5.0, &b), false, None) {
                    assert!(bands.len() <= MAX_STEPS);
                    assert!(bands.iter().all(|(_, o)| o.is_finite() && *o > 0.0 && *o <= 1.0));
                }
            }
            let _ = stroke_bands(&line(100.0), &props(1e-9, &b), false, None);
            let _ = stroke_bands(&line(100.0), &props(f64::NAN, &b), false, None);
        }
    }
}
