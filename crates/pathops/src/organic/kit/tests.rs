//! Graybox (G23): the vector brushes and their settings.

use figcraft_doc::{Brush, StrokeAlign, StrokeProps, WidthProfile};
use figcraft_geom::kurbo::{BezPath, Circle, PathEl, Point, Shape};

use super::MENU;
use crate::brush::{BrushKind, outline, preset};

fn line(len: f64) -> BezPath {
    let mut p = BezPath::new();
    p.move_to((0.0, 0.0));
    p.line_to((len, 0.0));
    p
}

fn vertical(len: f64) -> BezPath {
    let mut p = BezPath::new();
    p.move_to((0.0, 0.0));
    p.line_to((0.0, len));
    p
}

fn props(weight: f64, b: &Brush) -> StrokeProps {
    StrokeProps { weight, align: StrokeAlign::Center, brush: Some(b.clone()), ..Default::default() }
}

fn draw(path: &BezPath, weight: f64, b: &Brush) -> BezPath {
    outline(path, weight, &props(weight, b), b).unwrap()
}

/// The painted width across a horizontal stroke at `x` (sampled every 0.1).
fn width_at(out: &BezPath, x: f64, reach: f64) -> f64 {
    let n = (reach * 20.0) as i32;
    (-n..=n).filter(|j| out.winding(Point::new(x, f64::from(*j) * 0.1)) != 0).count() as f64 * 0.1
}

/// How much of a box is painted (sampled on a grid).
fn coverage(out: &BezPath, x0: f64, x1: f64, y0: f64, y1: f64) -> f64 {
    let (mut on, mut all) = (0, 0);
    for i in 0..60 {
        for j in 0..30 {
            let p = Point::new(x0 + (x1 - x0) * (f64::from(i) + 0.5) / 60.0, y0 + (y1 - y0) * (f64::from(j) + 0.5) / 30.0);
            all += 1;
            if out.winding(p) != 0 {
                on += 1;
            }
        }
    }
    f64::from(on) / f64::from(all)
}

fn subpaths(p: &BezPath) -> usize {
    p.elements().iter().filter(|e| matches!(e, PathEl::MoveTo(_))).count()
}

#[test]
fn the_menu_is_a_few_stretch_brushes_that_draw_the_same_each_time() {
    assert!((6..=10).contains(&MENU.len()), "{MENU:?}");
    for id in MENU {
        let p = preset(id).unwrap_or_else(|| panic!("{id}"));
        assert_eq!(p.kind, BrushKind::Stretch, "{id}");
        let b = Brush::new(*id);
        let a = draw(&line(300.0), 12.0, &b);
        assert_eq!(a, draw(&line(300.0), 12.0, &b), "{id}: repeatable");
        assert!(coverage(&a, 100.0, 200.0, -2.0, 2.0) > 0.6, "{id}: paints the middle");
    }
    // The older ones are not offered, but still draw.
    for id in ["ribbon", "bristle", "chalk", "marker", "dots", "stars", "confetti", "leaves"] {
        assert!(!MENU.contains(&id));
        let b = Brush::new(id);
        assert!(!draw(&line(300.0), 12.0, &b).elements().is_empty(), "{id}");
    }
}

#[test]
fn organic_goes_from_clean_and_straight_to_rough() {
    let spread = |organic: f64| {
        let b = Brush { organic: Some(organic), pressure: Some(0.0), taper: false, ..Brush::new("ink") };
        let out = draw(&line(400.0), 20.0, &b);
        let w: Vec<f64> = (1..40).map(|k| width_at(&out, f64::from(k) * 10.0, 12.0)).collect();
        let (lo, hi) = w.iter().fold((f64::MAX, 0.0f64), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
        hi - lo
    };
    assert!(spread(0.0) < 0.25, "clean: an even width ({})", spread(0.0));
    assert!(spread(1.0) > 1.0, "rough: uneven ({})", spread(1.0));
}

#[test]
fn grain_opens_holes_inside_the_stroke_only() {
    let plain = Brush { grain: Some(0.0), ..Brush::new("pencil") };
    let grainy = Brush { grain: Some(1.0), ..Brush::new("pencil") };
    let (a, b) = (draw(&line(300.0), 16.0, &plain), draw(&line(300.0), 16.0, &grainy));
    assert_eq!(subpaths(&a), 1);
    assert!(subpaths(&b) > 50, "{}", subpaths(&b));
    assert!(coverage(&b, 50.0, 250.0, -5.0, 5.0) < coverage(&a, 50.0, 250.0, -5.0, 5.0) - 0.05);
    // Nothing painted away from the band.
    assert_eq!(coverage(&b, 0.0, 300.0, 9.0, 20.0), 0.0);
    // A new seed, a new grain.
    assert_ne!(b, draw(&line(300.0), 16.0, &Brush { seed: 3, ..grainy }));
}

#[test]
fn a_faded_end_covers_less_and_less() {
    let b = Brush { fade_end: Some(0.5), taper: false, ..Brush::new("ink") };
    let out = draw(&line(400.0), 20.0, &b);
    let c = |x: f64| coverage(&out, x - 10.0, x + 10.0, -6.0, 6.0);
    let (body, early, late) = (c(100.0), c(240.0), c(370.0));
    assert!(body > 0.97, "{body}");
    assert!(body > early && early > late && late < 0.4, "{body} {early} {late}");
    // Off: as before.
    let plain = Brush { taper: false, ..Brush::new("ink") };
    assert!(coverage(&draw(&line(400.0), 20.0, &plain), 360.0, 380.0, -6.0, 6.0) > 0.97);
}

#[test]
fn the_dry_brush_breaks_up_more_towards_its_end() {
    let b = Brush { taper: false, ..Brush::new("dry") };
    let out = draw(&line(600.0), 30.0, &b);
    let (start, end) = (coverage(&out, 20.0, 120.0, -12.0, 12.0), coverage(&out, 480.0, 580.0, -12.0, 12.0));
    assert!(start > 0.75 && end < start - 0.1, "{start} {end}");
    // Drier: more gaps.
    let drier = Brush { grain: Some(1.0), ..b };
    assert!(coverage(&draw(&line(600.0), 30.0, &drier), 480.0, 580.0, -12.0, 12.0) < end);
}

#[test]
fn pressure_scales_the_width_profiles_swing() {
    let eye = WidthProfile::new([(0.0, 0.2), (0.5, 1.0), (1.0, 0.2)]);
    let at = |pressure: f64, x: f64| {
        let b = Brush { pressure: Some(pressure), organic: Some(0.0), taper: false, ..Brush::new("taper") };
        let p = StrokeProps { width_profile: Some(eye.clone()), ..props(20.0, &b) };
        width_at(&outline(&line(400.0), 20.0, &p, &b).unwrap(), x, 12.0)
    };
    // As drawn: the eye profile thins the ends (the brush keeps it).
    assert!(at(1.0, 30.0) < at(1.0, 200.0) * 0.6);
    // None: an even width.
    assert!((at(0.0, 30.0) - at(0.0, 200.0)).abs() < 0.3);
    // More: thinner still towards the ends.
    assert!(at(1.5, 60.0) < at(1.0, 60.0));
}

#[test]
fn a_loop_can_be_even_or_have_its_ends_where_chosen() {
    let circle = Circle::new((0.0, 0.0), 100.0).to_path(0.05);
    // Even: painted all round, the same width where the path starts as elsewhere.
    let even = Brush { loop_ends: false, organic: Some(0.0), ..Brush::new("ink") };
    let out = draw(&circle, 12.0, &even);
    for k in 0..36 {
        let t = f64::from(k) * std::f64::consts::TAU / 36.0;
        let p = Point::new(100.0 * t.cos(), 100.0 * t.sin());
        assert_ne!(out.winding(p), 0, "{k}: covered");
        let q = Point::new(104.0 * t.cos(), 104.0 * t.sin());
        assert_ne!(out.winding(q), 0, "{k}: full width");
    }
    // With its ends at a quarter of the way round (the circle starts on the right and turns
    // towards +y): thin there, full width opposite.
    let ends = Brush { seam: Some(0.25), taper_start: Some(0.1), taper_end: Some(0.1), ..Brush::new("taper") };
    let out = draw(&circle, 12.0, &ends);
    assert_eq!(out.winding(Point::new(0.0, 103.0)), 0, "thin where the ends meet");
    assert_ne!(out.winding(Point::new(0.0, -103.0)), 0, "full width across from them");
}

#[test]
fn a_nib_is_thick_across_its_angle_and_thin_along_it() {
    let b = Brush { angle: Some(0.0), organic: Some(0.0), ..Brush::new("nib") };
    let across = draw(&vertical(300.0), 20.0, &b).bounding_box().width();
    let along = draw(&line(300.0), 20.0, &b).bounding_box().height();
    assert!(across > 18.0 && along < 4.0, "{across} {along}");
}

#[test]
fn long_and_closed_strokes_stay_bounded_and_whole() {
    // A long thin pencil line: grain is capped, the outline stays a reasonable size.
    let b = Brush { grain: Some(1.0), fade_start: Some(0.5), fade_end: Some(0.5), ..Brush::new("pencil") };
    let out = draw(&line(20_000.0), 3.0, &b);
    assert!(out.elements().len() < 400_000, "{}", out.elements().len());
    for id in MENU {
        let b = Brush { organic: Some(1.0), grain: Some(1.0), pressure: Some(2.0), fade_start: Some(0.3), ..Brush::new(*id) };
        let p = props(10.0, &b);
        let reach = p.max_weight() / 2.0;
        for path in [line(200.0), Circle::new((0.0, 0.0), 40.0).to_path(0.05)] {
            let o = outline(&path, 10.0, &p, &b).unwrap();
            let bb = o.bounding_box();
            let pb = path.bounding_box();
            assert!(bb.y0 >= pb.y0 - reach && bb.y1 <= pb.y1 + reach && bb.x0 >= pb.x0 - reach && bb.x1 <= pb.x1 + reach, "{id}: {bb:?} {reach}");
            assert!(o.elements().iter().all(|e| e.end_point().is_none_or(|q| q.x.is_finite() && q.y.is_finite())), "{id}");
        }
    }
}

#[test]
fn junk_settings_draw_safely() {
    for id in MENU {
        let b = Brush {
            organic: Some(f64::NAN),
            grain: Some(f64::INFINITY),
            pressure: Some(-5.0),
            fade_start: Some(9.0),
            fade_end: Some(f64::NEG_INFINITY),
            seam: Some(f64::NAN),
            angle: Some(1e300),
            taper_start: Some(f64::NAN),
            ..Brush::new(*id)
        };
        for path in [line(0.001), line(1e5), Circle::new((0.0, 0.0), 0.01).to_path(0.05)] {
            let _ = outline(&path, 5.0, &props(5.0, &b), &b);
        }
        let _ = outline(&line(100.0), 1e-9, &props(1e-9, &b), &b);
    }
}

#[test]
fn short_fat_strokes_stay_inside_their_box() {
    // The brush menu's previews: a short line as tall as the row.
    for id in MENU {
        let b = Brush::new(*id);
        for (len, weight) in [(56.0, 10.0), (30.0, 14.0), (14.0, 14.0)] {
            let p = props(weight, &b);
            let reach = p.max_weight() / 2.0;
            let bb = outline(&line(len), weight, &p, &b).unwrap().bounding_box();
            assert!(bb.x0 >= -reach && bb.x1 <= len + reach && bb.y0 >= -reach && bb.y1 <= reach, "{id} {len}x{weight}: {bb:?}");
        }
    }
}
