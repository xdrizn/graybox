//! Painting (G18.8): the vector pencil made good. A stroke drawn by hand becomes a few curves with
//! its corners kept, as wide as the pen pressed, in the size, colour and opacity `paint.pencil`
//! sets; what it leaves is an ordinary vector layer.

use figcraft_color::Color;
use figcraft_doc::{Node, NodeKind};
use figcraft_geom::Point;
use serde_json::{Value, json};

use super::{ex, refused};
use crate::cmd::file::{file_bytes, load_bytes};
use crate::cmd::paint_layer::pencil::{closes, tolerance, widths};
use crate::{PointerEvent, PointerKind, Session};

type Sample = (f64, f64, Option<f32>);

/// Draws a stroke with the Pencil at `zoom` and gives the layer it made.
fn draw(s: &mut Session, zoom: f64, samples: &[Sample]) -> Option<u64> {
    s.execute("tool.set", &json!({"tool": "pencil"})).unwrap();
    s.ds_mut().unwrap().view.zoom = zoom;
    let before: Vec<u64> = s.doc().unwrap().nodes().map(|n| n.id.0).collect();
    let ev = |kind, (x, y, pressure): Sample| PointerEvent { pressure, ..PointerEvent::at(kind, x, y, zoom) };
    s.pointer(&ev(PointerKind::Down, samples[0])).unwrap();
    for p in &samples[1..] {
        s.pointer(&ev(PointerKind::Move, *p)).unwrap();
    }
    s.pointer(&ev(PointerKind::Up, *samples.last().unwrap())).unwrap();
    s.doc().unwrap().nodes().map(|n| n.id.0).find(|id| !before.contains(id))
}

fn node(s: &Session, id: u64) -> &Node {
    s.doc().unwrap().node(figcraft_doc::NodeId(id)).unwrap()
}

/// How many points and segments a layer's path has, and how many of the segments are curves.
fn counts(s: &Session, id: u64) -> (usize, usize, usize) {
    let NodeKind::Vector { network } = &node(s, id).kind else { panic!("not a vector") };
    let d = network.stroke_path().to_svg();
    (network.vertices.len(), network.segments.len(), d.matches('C').count())
}

/// The points of a layer's path, on the page.
fn points(s: &Session, id: u64) -> Vec<Point> {
    let doc = s.doc().unwrap();
    let NodeKind::Vector { network } = &node(s, id).kind else { panic!("not a vector") };
    let xf = doc.world_transform(figcraft_doc::NodeId(id));
    network.vertices.iter().map(|v| xf * Point::new(v.x, v.y)).collect()
}

/// Samples along `f` (t from 0 to 1) about `step` apart, each off by up to `shake` (the same
/// each run).
fn along(f: impl Fn(f64) -> (f64, f64), step: f64, shake: f64) -> Vec<Sample> {
    let mut seed = 99u64;
    let mut next = move || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (((seed >> 33) as f64) / f64::from(1u32 << 31) - 0.5) * 2.0 * shake
    };
    let mut out = vec![(f(0.0).0, f(0.0).1, None)];
    let mut last = f(0.0);
    for i in 1..=4000 {
        let p = f(f64::from(i) / 4000.0);
        if (p.0 - last.0).hypot(p.1 - last.1) >= step || i == 4000 {
            last = p;
            out.push((p.0 + next(), p.1 + next(), None));
        }
    }
    out
}

fn wave(t: f64) -> (f64, f64) {
    (40.0 + 240.0 * t, 110.0 + 60.0 * (t * std::f64::consts::TAU).sin())
}

fn polyline(corners: &[(f64, f64)], step: f64) -> Vec<Sample> {
    let mut out = vec![(corners[0].0, corners[0].1, None)];
    for w in corners.windows(2) {
        let n = ((w[1].0 - w[0].0).hypot(w[1].1 - w[0].1) / step).round().max(1.0) as usize;
        for k in 1..=n {
            let t = k as f64 / n as f64;
            out.push((w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t, None));
        }
    }
    out
}

#[test]
fn a_curve_drawn_by_hand_becomes_a_few_curves() {
    let mut s = Session::new();
    // slowly, with a hand that shakes: 170 samples
    let slow = along(wave, 2.0, 0.5);
    assert!(slow.len() > 150);
    let id = draw(&mut s, 1.0, &slow).unwrap();
    let (points, segments, curves) = counts(&s, id);
    assert!(points <= 7 && segments == points - 1 && curves == segments, "{points} points, {segments} segments, {curves} curves");
    // fast: 14 samples, and still round
    let fast = along(|t| (wave(t).0, wave(t).1 + 200.0), 28.0, 0.0);
    assert!(fast.len() < 20);
    let id = draw(&mut s, 1.0, &fast).unwrap();
    let (points, segments, curves) = counts(&s, id);
    assert!(points <= 7 && curves == segments, "{points} points, {curves} of {segments} curved");
    // each stroke is one undo step, and an ordinary vector layer the Design panel edits
    assert_eq!(s.undo_depth().0, 2);
    let n = node(&s, id);
    assert_eq!((n.name.as_str(), n.fills.len(), n.strokes.len()), ("Vector", 0, 1));
    ex(&mut s, "node.set", json!({"id": id, "props": {"strokeWeight": 9, "fills": ["#FF0000"]}}));
    assert_eq!(node(&s, id).stroke.weight, 9.0);
}

#[test]
fn corners_stay_where_they_were_drawn_and_a_shaky_line_is_one_line() {
    let mut s = Session::new();
    let corners = [(40.0, 170.0), (90.0, 50.0), (140.0, 170.0), (190.0, 50.0), (240.0, 170.0), (280.0, 90.0)];
    let id = draw(&mut s, 1.0, &polyline(&corners, 4.0)).unwrap();
    assert_eq!(counts(&s, id), (6, 5, 0), "a zigzag: its six points, joined by straight lines");
    for (got, want) in points(&s, id).iter().zip(&corners) {
        assert!((*got - Point::new(want.0, want.1)).hypot() < 1e-6, "{got:?} for {want:?}");
    }
    let line = along(|t| (40.0 + 240.0 * t, 300.0 + 30.0 * t), 2.0, 0.7);
    let id = draw(&mut s, 1.0, &line).unwrap();
    assert_eq!(counts(&s, id), (2, 1, 0), "a straight line drawn with a shaky hand");
}

#[test]
fn the_line_follows_the_hand_as_closely_on_screen_at_every_zoom() {
    assert_eq!((tolerance(1.0), tolerance(4.0), tolerance(0.5)), (1.5, 0.375, 3.0));
    assert!(tolerance(f64::NAN).is_finite() && tolerance(0.0).is_finite() && tolerance(-3.0).is_finite());
    // a wobble one unit high: a shake at 100%, four pixels of drawing at 400%
    let wobble = |t: f64| (40.0 + 60.0 * t, 80.0 + 0.5 * (t * std::f64::consts::TAU * 10.0).sin());
    let mut s = Session::new();
    let far = draw(&mut s, 1.0, &along(wobble, 0.6, 0.0)).unwrap();
    assert_eq!(counts(&s, far), (2, 1, 0));
    let near = draw(&mut s, 4.0, &along(wobble, 0.15, 0.0)).unwrap();
    assert!(counts(&s, near).0 >= 10, "{:?}", counts(&s, near));
}

#[test]
fn the_pencil_takes_its_size_colour_and_opacity_from_paint_pencil() {
    let mut s = Session::new();
    assert_eq!(
        ex(&mut s, "paint.pencil", json!({})),
        json!({"size": 2.0, "color": null, "opacity": 1.0, "close": true, "taper": false, "inside": null})
    );
    assert!(crate::cmd::paint_layer::pencil::settings(&s).is_none(), "asking sets nothing");
    let said = ex(&mut s, "paint.pencil", json!({"size": 12, "color": "#3366CC", "opacity": 0.5}));
    assert_eq!(said, json!({"size": 12.0, "color": "#3366CC", "opacity": 0.5, "close": true, "taper": false, "inside": null}));
    let id = draw(&mut s, 1.0, &along(wave, 3.0, 0.0)).unwrap();
    let n = node(&s, id);
    assert_eq!(n.stroke.weight, 12.0);
    let paint = n.strokes.first().unwrap();
    assert_eq!(paint.solid_color().map(Color::to_css_hex), Some("#3366CC80".to_string()), "the colour, half seen through");
    assert_eq!(paint.opacity, 0.5, "as the paint's own opacity, which the Design panel shows");
    assert!(n.stroke.profile().is_none(), "a mouse: as wide all along");
    // one thing at a time; no colour: black again, or white over something dark
    assert_eq!(ex(&mut s, "paint.pencil", json!({"color": null}))["size"], json!(12.0));
    let id = draw(&mut s, 1.0, &along(|t| (wave(t).0, wave(t).1 + 200.0), 3.0, 0.0)).unwrap();
    assert_eq!(node(&s, id).strokes.first().and_then(|p| p.solid_color()).map(Color::to_css_hex), Some("#00000080".to_string()));
    assert_eq!(ex(&mut s, "paint.pencil", json!({}))["opacity"], json!(0.5));
    for junk in [
        json!({"size": 0}),
        json!({"size": 1e9}),
        json!({"size": "big"}),
        json!({"color": 7}),
        json!({"opacity": 2}),
        json!({"close": "yes"}),
        json!({"taper": 1}),
    ] {
        assert!(refused(&mut s, "paint.pencil", junk.clone()).contains("paint.pencil"), "{junk}");
    }
    assert_eq!(ex(&mut s, "paint.pencil", json!({}))["size"], json!(12.0), "a refused call changes nothing");
}

#[test]
fn a_pen_s_pressure_shapes_the_width_along_the_line() {
    let mut s = Session::new();
    ex(&mut s, "paint.pencil", json!({"size": 10}));
    // light, heavy in the middle, light
    let pressed: Vec<Sample> = along(wave, 3.0, 0.0)
        .into_iter()
        .enumerate()
        .map(|(i, (x, y, _))| (x, y, Some((0.1 + 0.9 * (i as f32 / 113.0 * std::f32::consts::PI).sin()).clamp(0.0, 1.0))))
        .collect();
    let id = draw(&mut s, 1.0, &pressed).unwrap();
    let n = node(&s, id);
    assert_eq!(n.stroke.weight, 10.0, "the size is the width at full pressure");
    let profile = n.stroke.profile().expect("the pressure is kept as the layer's width profile");
    assert!(profile.points.len() <= 24, "{} points", profile.points.len());
    assert!((profile.scale_at(0.0) - 0.1).abs() < 0.03 && profile.scale_at(0.5) > 0.95 && profile.scale_at(0.5) <= 1.0, "{profile:?}");
    assert!((profile.scale_at(0.25) - 0.74).abs() < 0.08, "{}", profile.scale_at(0.25));
    assert!(counts(&s, id).0 <= 7, "and the line is still a few curves");
    // it is saved with the file and drawn by every export
    let bytes = file_bytes(s.ds().unwrap()).unwrap();
    let (doc, _) = load_bytes(&bytes, "x.figcraft").unwrap();
    let again = Session::with_document(doc);
    assert_eq!(node(&again, id).stroke.profile(), Some(profile));
    let doc = s.doc().unwrap();
    let ids = [figcraft_doc::NodeId(id)];
    let svg = figcraft_svg::export_svg(doc, &ids, &figcraft_svg::SvgOptions::default()).unwrap();
    assert!(svg.contains("<path") && !svg.contains("stroke-width=\"10\""), "the outline of the stroke, not a line 10 wide: {svg}");
    assert!(figcraft_pdf::export_nodes_pdf(doc, &ids).is_ok());
}

#[test]
fn a_line_drawn_with_a_mouse_can_thin_out_towards_its_ends() {
    let mut s = Session::new();
    ex(&mut s, "paint.pencil", json!({"size": 10, "taper": true}));
    let id = draw(&mut s, 1.0, &along(wave, 3.0, 0.0)).unwrap();
    let profile = node(&s, id).stroke.profile().expect("a taper");
    assert!(profile.scale_at(0.0) < 0.2 && profile.scale_at(1.0) < 0.2 && profile.scale_at(0.5) > 0.9, "{profile:?}");
    // a pen's pressure says how wide instead
    let pressed: Vec<Sample> = along(|t| (wave(t).0, wave(t).1 + 200.0), 3.0, 0.0).into_iter().map(|(x, y, _)| (x, y, Some(0.5))).collect();
    let id = draw(&mut s, 1.0, &pressed).unwrap();
    assert_eq!(node(&s, id).stroke.profile().map(|p| (p.scale_at(0.0), p.scale_at(0.5))), Some((0.5, 0.5)));
    // a closed shape has no ends to thin out
    let circle = |t: f64| (200.0 + 70.0 * (t * 6.2).cos(), 500.0 + 70.0 * (t * 6.2).sin());
    let id = draw(&mut s, 1.0, &along(circle, 3.0, 0.0)).unwrap();
    assert!(node(&s, id).stroke.profile().is_none());
}

#[test]
fn pressure_becomes_few_width_points() {
    let line: Vec<Point> = (0..=200).map(|i| Point::new(f64::from(i), 0.0)).collect();
    assert!(widths(&line, &[None; 201], false, true).is_none(), "a mouse");
    // a steady hand: two points
    assert_eq!(widths(&line, &[Some(0.6); 201], false, true), Some(vec![[0.0, 0.6], [1.0, 0.6]]));
    // light to hard: a straight ramp, two points; the lightest touch still draws
    let ramp: Vec<Option<f32>> = (0..=200).map(|i| Some(i as f32 / 200.0)).collect();
    let got = widths(&line, &ramp, false, true).unwrap();
    assert!(got.len() <= 4 && got[0] == [0.0, 0.08] && got.last() == Some(&[1.0, 1.0]), "{got:?}");
    // as the Pencil always was when the panel chose nothing: its width at medium pressure
    let got = widths(&line, &ramp, false, false).unwrap();
    assert_eq!((got[0], *got.last().unwrap()), ([0.0, 0.1], [1.0, 2.0]));
    // a nervous pen: never more than the profile holds, and every value in order
    let nervous: Vec<Option<f32>> = (0..=200).map(|i| Some(if i % 2 == 0 { 0.2 } else { 0.9 })).collect();
    let got = widths(&line, &nervous, false, true).unwrap();
    assert!(got.len() <= 64 && got.windows(2).all(|w| w[1][0] > w[0][0]), "{}", got.len());
    // a pen that says nothing for a while keeps its last pressure
    let mut gaps = ramp.clone();
    gaps[100] = None;
    gaps[0] = Some(f32::NAN);
    assert!(widths(&line, &gaps, false, true).unwrap().iter().all(|p| p[1].is_finite()));
    // a closed stroke comes back to the width it began with
    let got = widths(&line, &ramp, true, true).unwrap();
    assert_eq!(got.last(), Some(&[1.0, 0.08]));
    assert!(widths(&[Point::ZERO, Point::ZERO], &[Some(0.5), Some(0.5)], false, true).is_none(), "no length");
    assert!(widths(&[], &[], false, true).is_none());
}

#[test]
fn a_stroke_that_ends_where_it_began_is_a_closed_shape() {
    let circle = |t: f64| (200.0 + 70.0 * (t * 6.2 - 1.5).cos(), 200.0 + 70.0 * (t * 6.2 - 1.5).sin());
    let mut s = Session::new();
    let id = draw(&mut s, 1.0, &along(circle, 3.0, 0.3)).unwrap();
    let (points, segments, curves) = counts(&s, id);
    assert!(points == segments && points <= 8 && curves == segments, "closed: as many segments as points ({points}, {segments})");
    assert!(node(&s, id).fills.is_empty(), "closed, and still only a line: a fill is the Design panel's to give");
    // a square closes with its corner
    let square = polyline(&[(20.0, 20.0), (180.0, 20.0), (180.0, 150.0), (20.0, 150.0), (20.0, 24.0)], 4.0);
    let id = draw(&mut s, 1.0, &square).unwrap();
    assert_eq!(counts(&s, id), (4, 4, 0));
    // not when it ends away from its start, nor a short tick, nor when it is switched off
    let open = along(|t| circle(t * 0.8), 3.0, 0.0);
    let id = draw(&mut s, 1.0, &open).unwrap();
    assert_eq!(counts(&s, id).1, counts(&s, id).0 - 1);
    let tick = polyline(&[(400.0, 40.0), (406.0, 48.0), (401.0, 42.0)], 1.0);
    let id = draw(&mut s, 1.0, &tick).unwrap();
    assert_eq!(counts(&s, id).1, counts(&s, id).0 - 1);
    ex(&mut s, "paint.pencil", json!({"close": false}));
    let id = draw(&mut s, 1.0, &along(circle, 3.0, 0.3)).unwrap();
    assert_eq!(counts(&s, id).1, counts(&s, id).0 - 1);
    // how near is near: eight pixels on screen, or the line's own width when that is more
    let ring = |gap: f64| -> Vec<Point> {
        (0..=60)
            .map(|i| {
                let a = f64::from(i) / 60.0 * (std::f64::consts::TAU - gap / 100.0);
                Point::new(100.0 * a.cos(), 100.0 * a.sin())
            })
            .collect()
    };
    assert!(closes(&ring(6.0), 1.0, 2.0) && !closes(&ring(12.0), 1.0, 2.0));
    assert!(closes(&ring(12.0), 0.5, 2.0), "zoomed out, eight pixels are sixteen units");
    assert!(closes(&ring(12.0), 1.0, 20.0), "a wide line's ends touch sooner");
    assert!(!closes(&[], 1.0, 2.0) && !closes(&ring(6.0), f64::NAN, f64::NAN) || closes(&ring(6.0), f64::NAN, f64::NAN));
}

#[test]
fn it_draws_inside_a_frame_and_keeps_the_brush_chosen() {
    let mut s = Session::new();
    let frame = ex(&mut s, "node.create", json!({"type": "frame", "x": 300, "y": 300, "width": 300, "height": 300, "props": {"rotation": 30}}))["id"]
        .as_u64()
        .unwrap();
    ex(&mut s, "tool.pencilBrush", json!({"preset": "taper"}));
    let corners = [(340.0, 420.0), (420.0, 380.0), (460.0, 470.0)];
    let id = draw(&mut s, 1.0, &polyline(&corners, 4.0)).unwrap();
    assert_eq!(node(&s, id).parent.map(|p| p.0), Some(frame));
    for (got, want) in points(&s, id).iter().zip(&corners) {
        assert!((*got - Point::new(want.0, want.1)).hypot() < 1e-6, "{got:?} for {want:?}");
    }
    assert_eq!(node(&s, id).stroke.brush.as_ref().map(|b| b.preset.as_str()), Some("taper"));
}

#[test]
fn junk_strokes_make_nothing_or_a_line_and_never_fail() {
    let mut s = Session::new();
    assert_eq!(draw(&mut s, 1.0, &[(5.0, 5.0, None)]), None, "a click");
    let junk: Vec<Sample> = vec![(0.0, 0.0, Some(f32::NAN)), (f64::NAN, 3.0, Some(9.0)), (1e300, -1e300, Some(-4.0)), (50.0, 0.0, None)];
    let made = draw(&mut s, 1.0, &junk);
    if let Some(id) = made {
        assert!(points(&s, id).iter().all(|p| p.x.is_finite() && p.y.is_finite()));
    }
    for zoom in [1e-9, 1e9] {
        draw(&mut s, zoom, &along(wave, 3.0, 0.2));
    }
    let answer: Value = ex(&mut s, "paint.pencil", json!({}));
    assert_eq!(answer["size"], json!(2.0));
}
