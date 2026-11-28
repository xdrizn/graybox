//! Paint's Vector side driven with raw input (G18.8): the pencil's chip (colour, size, opacity,
//! closing), the stroke shown while it is drawn as it will be when the pen is lifted, the pen's
//! pressure as the line's width, and the layer it leaves.

use egui::epaint::ColorMode;
use egui::{Color32, Shape, TouchDeviceId, TouchId, TouchPhase};
use figcraft_doc::NodeKind;
use figcraft_engine::cmd::paint_layer::pencil;

use super::*;
use crate::game::paint::vector;

/// A design file with the vector pencil in hand over a light page.
fn pencil_in_hand() -> Ui {
    let mut u = Ui::new(Session::new());
    u.app.paint.studio = Box::new(Fake::default());
    u.app.run("page.setBackground", json!({"color": "#FFFFFF"}));
    frames(&mut u, 2);
    super::super::vector(&mut u.app);
    frames(&mut u, 2);
    u
}

/// The last layer made: its points, its segments, and the node.
fn last(u: &Ui) -> (usize, usize, figcraft_doc::Node) {
    let doc = u.app.session.doc().unwrap();
    let n = doc.nodes().filter(|n| matches!(n.kind, NodeKind::Vector { .. })).max_by_key(|n| n.id).expect("a stroke").clone();
    let NodeKind::Vector { network } = &n.kind else { panic!("the stroke is a vector layer") };
    (network.vertices.len(), network.segments.len(), n)
}

fn flat(shapes: &[egui::epaint::ClippedShape]) -> Vec<Shape> {
    fn into(s: &Shape, out: &mut Vec<Shape>) {
        match s {
            Shape::Vec(v) => v.iter().for_each(|s| into(s, out)),
            other => out.push(other.clone()),
        }
    }
    let mut out = Vec::new();
    shapes.iter().for_each(|c| into(&c.shape, &mut out));
    out
}

/// Screen points along a wave across the canvas.
fn wave(u: &Ui, n: usize) -> Vec<Pos2> {
    let c = u.app.canvas.rect.center();
    (0..=n).map(|i| c + egui::vec2(-150.0 + 300.0 * i as f32 / n as f32, 60.0 * (i as f32 / n as f32 * std::f32::consts::TAU).sin())).collect()
}

/// Draws through `points` with the mouse, the button still down.
fn draw_held(u: &mut Ui, points: &[Pos2]) {
    u.frame(vec![Event::PointerMoved(points[0])]);
    press(u, points[0], true);
    for p in &points[1..] {
        u.frame(vec![Event::PointerMoved(*p)]);
    }
}

fn let_go(u: &mut Ui, at: Pos2) {
    press(u, at, false);
    u.frame(vec![]);
}

#[test]
fn the_chip_sets_the_line_and_the_pencil_draws_with_it() {
    let mut u = pencil_in_hand();
    // the pencil is given the chip's line as soon as it is in hand
    let set = pencil::settings(&u.app.session).cloned().expect("the pencil has Paint's line");
    assert_eq!((set.size, set.color, set.opacity, set.close), (2.0, None, 1.0, true));
    // the colour is the brushes' own, set in Graybox's picker
    use crate::colorpicker::PickerTarget;
    use crate::game::pixel::colors::{PAINT, picker_write};
    let swatch = button(&mut u, vector::COLOUR);
    click(&mut u, swatch);
    assert_eq!(u.app.ui.picker, Some(PickerTarget::Pixel { which: PAINT }));
    picker_write(&mut u.app, PAINT, &figcraft_color::Paint::solid(figcraft_color::Color::from_rgba8(200, 30, 30, 255)), false);
    key(&mut u, Key::Escape);
    frames(&mut u, 2);
    assert_eq!(u.app.paint.color, [200, 30, 30]);
    assert_eq!(u.app.session.tool.tool, figcraft_engine::ToolId::Pencil, "Esc closed the picker, the pencil stays in hand");
    u.app.paint.vector.size = 9.0;
    u.app.paint.vector.opacity = 0.5;
    frames(&mut u, 2);
    let set = pencil::settings(&u.app.session).cloned().unwrap();
    assert_eq!((set.size, set.color.map(figcraft_color::Color::to_css_hex), set.opacity), (9.0, Some("#C81E1E".to_string()), 0.5));
    // a wave of 60 samples: a few curves, in that line
    let points = wave(&u, 60);
    draw_held(&mut u, &points);
    let_go(&mut u, points[60]);
    let (vertices, segments, n) = last(&u);
    assert!(vertices <= 7 && segments == vertices - 1, "{vertices} points, {segments} segments");
    assert_eq!(n.stroke.weight, 9.0);
    let paint = n.strokes.first().unwrap();
    assert_eq!((paint.solid_color().map(|c| c.to_rgba8()), paint.opacity), (Some([200, 30, 30, 128]), 0.5));
    assert!(n.stroke.profile().is_none(), "a mouse: as wide all along");
    // a command sets the line too, and the chip then says what the command said
    u.app.run("paint.pencil", json!({"size": 30, "color": "#0050FF", "opacity": 0.25, "close": false}));
    frames(&mut u, 2);
    assert_eq!((u.app.paint.vector, u.app.paint.color), (vector::Set { size: 30.0, opacity: 0.25, close: false, taper: false }, [0, 80, 255]));
    assert_eq!(pencil::settings(&u.app.session).map(|s| s.size), Some(30.0), "and it stays as the command set it");
    u.app.run("paint.pencil", json!({"size": 0.5, "color": null}));
    frames(&mut u, 3);
    assert_eq!(pencil::settings(&u.app.session).map(|s| (s.size, s.color)), Some((0.5, None)), "thinner than the chip can show: kept");
    u.app.run("paint.pencil", json!({"size": 9, "color": "#C81E1E", "opacity": 0.5, "close": true}));
    frames(&mut u, 2);
    // and it is kept for the next time the app starts
    brushes::keep_now(&mut u.app);
    let kept = &u.app.session.prefs.plugin_settings["graybox.paint"]["vector"];
    assert_eq!((kept["size"].as_f64(), kept["opacity"].as_f64(), kept["close"].as_bool()), (Some(9.0), Some(0.5), Some(true)));
    let mut again = vector::Set::default();
    again.take(kept);
    assert_eq!(again, u.app.paint.vector);
    again.take(&json!({"size": "x", "opacity": 1e9, "close": 3}));
    assert_eq!((again.size, again.opacity, again.close), (9.0, 1.0, true), "junk is left out or brought in");
}

#[test]
fn the_stroke_shows_as_it_will_be_and_does_not_change_when_let_go() {
    let mut u = pencil_in_hand();
    let points = wave(&u, 60);
    draw_held(&mut u, &points);
    let shapes = flat(&u.frame_output(vec![]).shapes);
    let black = ColorMode::Solid(Color32::BLACK);
    // what is shown: one open line in the pencil's colour, two wide
    let shown: Vec<Pos2> = shapes
        .iter()
        .find_map(|s| match s {
            Shape::Path(p)
                if !p.closed && p.stroke.color == black && (p.stroke.width - 2.0 * u.app.session.ds().unwrap().view.zoom as f32).abs() < 0.01 =>
            {
                Some(p.points.clone())
            }
            _ => None,
        })
        .expect("the stroke in hand is drawn");
    assert!(shown.len() > 60, "a smooth line: {} points", shown.len());
    let_go(&mut u, points[60]);
    // what was made: every point of it lies on the line that was shown
    let (_, _, n) = last(&u);
    let doc = u.app.session.doc().unwrap();
    let NodeKind::Vector { network } = &n.kind else { panic!("the stroke is a vector layer") };
    let xf = doc.world_transform(n.id);
    for v in &network.vertices {
        let p = xf * figcraft_geom::Point::new(v.x, v.y);
        let p = u.app.to_screen(p.x, p.y);
        let off = shown.iter().map(|q| (*q - p).length()).fold(f32::INFINITY, f32::min);
        assert!(off < 1.5, "a point of the layer is {off} from the line that was shown");
    }
    // and the preview is gone with the stroke
    assert!(pencil::drawing(&u.app.session).is_none());
}

/// A pen's sample: the touch and the pointer move a window makes of it.
fn pen(p: Pos2, phase: TouchPhase, force: f32) -> Vec<Event> {
    let touch = Event::Touch { device_id: TouchDeviceId(1), id: TouchId(1), phase, pos: p, force: Some(force) };
    vec![touch, Event::PointerMoved(p)]
}

#[test]
fn a_pen_draws_as_wide_as_it_presses_and_the_stroke_in_hand_shows_it() {
    let mut u = pencil_in_hand();
    u.app.paint.vector.size = 12.0;
    frames(&mut u, 2);
    let points = wave(&u, 60);
    // light, heavy in the middle, light
    let force = |i: usize| 0.1 + 0.9 * (i as f32 / 60.0 * std::f32::consts::PI).sin();
    let mut first = pen(points[0], TouchPhase::Start, force(0));
    first.push(Event::PointerButton { pos: points[0], button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    u.frame(first);
    for (i, p) in points.iter().enumerate().skip(1) {
        u.frame(pen(*p, TouchPhase::Move, force(i)));
    }
    // in hand it is a filled shape of changing width, not a line as wide all along
    let shapes = flat(&u.frame_output(vec![]).shapes);
    let mesh = shapes
        .iter()
        .find_map(|s| match s {
            Shape::Mesh(m) if m.vertices.len() > 200 && m.vertices.iter().any(|v| v.color == Color32::BLACK) => Some(m.clone()),
            _ => None,
        })
        .expect("the stroke in hand, as wide as the pen pressed");
    // (four points across the line at each place along it: the two in the middle are its ink)
    let wide: Vec<f32> = mesh.vertices.chunks(4).filter_map(|v| Some((v.get(1)?.pos - v.get(2)?.pos).length())).collect();
    let zoom = u.app.session.ds().unwrap().view.zoom as f32;
    let (widest, middle, near_start) = (wide.iter().copied().fold(0.0, f32::max), wide[wide.len() / 2], wide[12]);
    assert!((widest - 12.0 * zoom).abs() < 1.5, "at full pressure the line is its size: {widest} at zoom {zoom}");
    assert!(middle > widest * 0.9 && near_start < widest * 0.35, "thick in the middle ({middle}), thin near the start ({near_start})");
    assert_eq!(wide[0], 0.0, "and its end is round");
    let mut end = pen(points[60], TouchPhase::End, 0.1);
    end.push(Event::PointerButton { pos: points[60], button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    u.frame(end);
    u.frame(vec![]);
    let (vertices, _, n) = last(&u);
    assert!(vertices <= 7);
    assert_eq!(n.stroke.weight, 12.0);
    let profile = n.stroke.profile().expect("the pressure is the layer's width profile");
    assert!(profile.scale_at(0.5) > 0.9 && profile.scale_at(0.02) < 0.35, "{profile:?}");
    // the pen is felt through Paint's pressure curve: a softer one draws the same touch wider
    assert_eq!(vector::pressure(&u.app, Some(0.25)), Some(u.app.paint.pen.curve.at(0.25)));
    u.app.run("tool.set", json!({"tool": "move"}));
    assert_eq!(vector::pressure(&u.app, Some(0.25)), Some(0.25), "other tools get the pen as it is");
}

#[test]
fn a_stroke_that_comes_back_to_its_start_shows_a_ring_and_closes() {
    let mut u = pencil_in_hand();
    let c = u.app.canvas.rect.center();
    let ring: Vec<Pos2> = (0..=60).map(|i| c + 80.0 * egui::Vec2::angled(i as f32 / 60.0 * 6.2)).collect();
    let accent = crate::theme::Tokens::get(&u.ctx).accent;
    let rings = |u: &mut Ui| {
        flat(&u.frame_output(vec![]).shapes)
            .iter()
            .filter(|s| matches!(s, Shape::Circle(c) if c.fill == Color32::TRANSPARENT && c.stroke.color == accent))
            .count()
    };
    draw_held(&mut u, &ring[..40]);
    assert_eq!(rings(&mut u), 0, "far from its start");
    for p in &ring[40..] {
        u.frame(vec![Event::PointerMoved(*p)]);
    }
    assert_eq!(rings(&mut u), 1, "back at its start: letting go closes it");
    let_go(&mut u, ring[60]);
    let (vertices, segments, n) = last(&u);
    assert_eq!(vertices, segments, "a closed shape");
    assert!(n.fills.is_empty());
    // taper, switched on in the chip: a mouse's line thins out towards its ends, shown so in hand
    let switch = panel::kind_switch_rect(&u.app);
    click(&mut u, vector::taper_at(switch));
    assert!(u.app.paint.vector.taper);
    let line = wave(&u, 40);
    draw_held(&mut u, &line);
    let shapes = flat(&u.frame_output(vec![]).shapes);
    assert!(shapes.iter().any(|s| matches!(s, Shape::Mesh(m) if m.vertices.len() > 200)), "in hand it is a shape of changing width");
    let_go(&mut u, line[40]);
    let tapered = last(&u).2;
    let profile = tapered.stroke.profile().expect("a taper");
    assert!(profile.scale_at(0.0) < 0.2 && profile.scale_at(0.5) > 0.9);
    click(&mut u, vector::taper_at(switch));
    assert!(!u.app.paint.vector.taper);
    // switched off in the chip, the same stroke stays open
    click(&mut u, vector::close_at(switch));
    assert!(!u.app.paint.vector.close);
    assert_eq!(pencil::settings(&u.app.session).map(|s| s.close), Some(false));
    draw_held(&mut u, &ring);
    assert_eq!(rings(&mut u), 0);
    let_go(&mut u, ring[60]);
    let (vertices, segments, _) = last(&u);
    assert_eq!(segments, vertices - 1);
}

// --- G18.10: drawing inside a layer ---

use figcraft_doc::paint_tiles::{CLIP_KEY, Clip, clip};
use figcraft_engine::cmd::paint_layer::inside;

/// A design file with a red rectangle 240 × 160 round the middle of the canvas, selected, and the
/// vector pencil taken up; the rectangle.
fn pencil_over_a_rectangle() -> (Ui, NodeId) {
    let mut u = Ui::new(Session::new());
    u.app.paint.studio = Box::new(Fake::default());
    u.app.run("page.setBackground", json!({"color": "#FFFFFF"}));
    frames(&mut u, 2);
    let c = u.app.to_page(u.app.canvas.rect.center());
    let made = u.app.run("shape.rectangle", json!({"x": c.x - 120.0, "y": c.y - 80.0, "width": 240, "height": 160, "props": {"fill": "#ff0000"}}));
    let rect = figcraft_engine::params::id_of(&made.unwrap()["id"]).unwrap();
    assert_eq!(u.app.session.selection(), vec![rect]);
    super::super::vector(&mut u.app);
    frames(&mut u, 2);
    (u, rect)
}

/// A straight stroke from `a` to `b` on screen, the button still down.
fn line_held(u: &mut Ui, a: Pos2, b: Pos2) {
    let points: Vec<Pos2> = (0..=30).map(|i| a + (b - a) * (i as f32 / 30.0)).collect();
    draw_held(u, &points);
}

fn clipped_to(u: &Ui, id: NodeId) -> Clip {
    let doc = u.app.session.doc().unwrap();
    clip(doc, doc.node(id).unwrap())
}

fn tag_shown(u: &mut Ui) -> bool {
    flat(&u.frame_output(vec![]).shapes).iter().any(|s| matches!(s, Shape::Text(t) if t.galley.text().starts_with("Inside ")))
}

#[test]
fn with_a_shape_selected_the_lines_are_drawn_inside_it() {
    let (mut u, rect) = pencil_over_a_rectangle();
    assert_eq!(inside::target(&u.app.session), Some(rect), "the layer selected as the pencil is taken up");
    // the bar says so, over the switch
    let (tag, _) = vector::tag_at(&u.ctx).expect("the tag is drawn");
    let switch = panel::kind_switch_rect(&u.app);
    assert!(tag.max.y <= switch.min.y && u.app.canvas.rect.contains_rect(tag), "{tag:?} over {switch:?}");
    assert!(tag_shown(&mut u), "it names the layer");
    // a stroke from the page at its left, across it, out at its right
    let c = u.app.canvas.rect.center();
    let (a, b) = (c - egui::vec2(200.0, 0.0), c + egui::vec2(200.0, 0.0));
    line_held(&mut u, a, b);
    let shapes = flat(&u.frame_output(vec![]).shapes);
    // in hand it is drawn through a picture of the rectangle, and only over the rectangle
    let through: Vec<&egui::Mesh> = shapes
        .iter()
        .filter_map(|s| match s {
            Shape::Mesh(m) if m.texture_id != egui::TextureId::default() && m.vertices.len() >= 40 => Some(&**m),
            _ => None,
        })
        .collect();
    assert_eq!(through.len(), 1, "the stroke in hand");
    let on = |p: Pos2| through[0].vertices.iter().filter(|v| (v.pos - p).length() < 12.0).map(|v| v.uv).next();
    let (left, right) = (on(a).expect("a point at its start"), on(b).expect("a point at its end"));
    assert!(left.x < -0.2 && right.x > 1.2, "it begins left of the picture of the rectangle and ends right of it: {left:?} {right:?}");
    assert!((left.y - 0.5).abs() < 0.1 && (right.y - 0.5).abs() < 0.1, "through its middle: {left:?} {right:?}");
    let whole = |s: &Shape| match s {
        Shape::Path(p) if !p.closed => {
            p.points.first().is_some_and(|q| (*q - a).length() < 3.0) && p.points.last().is_some_and(|q| (*q - b).length() < 3.0)
        }
        _ => false,
    };
    assert!(!shapes.iter().any(whole), "and not whole as well");
    let_go(&mut u, b);
    let (_, _, line) = last(&u);
    assert!(line.plugin_data.contains_key(CLIP_KEY));
    assert_eq!(clipped_to(&u, line.id), Clip::By(rect));
    assert_eq!(u.app.session.selection(), vec![rect], "the rectangle stays selected");
    frames(&mut u, 2);
    assert_eq!(inside::target(&u.app.session), Some(rect), "and the next line goes inside it too");
    line_held(&mut u, c - egui::vec2(0.0, 150.0), c + egui::vec2(0.0, 150.0));
    let_go(&mut u, c + egui::vec2(0.0, 150.0));
    let second = last(&u).2;
    assert_ne!(second.id, line.id);
    assert_eq!(clipped_to(&u, second.id), Clip::By(rect));
    // the Layers panel marks both as it marks a clipped painting
    let doc = u.app.session.doc().unwrap();
    assert_eq!(super::super::layers::clipped_to(doc, second.id), Some(rect));
}

#[test]
fn the_button_of_the_tag_stops_and_another_selection_starts_again() {
    let (mut u, rect) = pencil_over_a_rectangle();
    let c = u.app.canvas.rect.center();
    let (_, stop) = vector::tag_at(&u.ctx).unwrap();
    click(&mut u, stop);
    frames(&mut u, 2);
    assert_eq!(inside::target(&u.app.session), None, "stopped");
    assert_eq!(u.app.session.selection(), vec![rect], "the selection is as it was");
    assert!(!tag_shown(&mut u), "no tag");
    // a line drawn now is on the page, whole, and selected: it is not taken for a layer to draw in
    let (a, b) = (c - egui::vec2(200.0, 40.0), c + egui::vec2(200.0, 40.0));
    line_held(&mut u, a, b);
    let_go(&mut u, b);
    let free = last(&u).2;
    assert_eq!(clipped_to(&u, free.id), Clip::Whole);
    assert_eq!(u.app.session.selection(), vec![free.id]);
    frames(&mut u, 3);
    assert_eq!(inside::target(&u.app.session), None);
    // the rectangle selected again (the Layers panel): inside it again
    u.app.run("select.set", json!({"ids": [rect.0]}));
    frames(&mut u, 2);
    assert_eq!(inside::target(&u.app.session), Some(rect));
    line_held(&mut u, a, b);
    let_go(&mut u, b);
    let held = last(&u).2;
    assert_eq!(clipped_to(&u, held.id), Clip::By(rect));
    // a line drawn inside it selected: the same rectangle
    u.app.run("select.set", json!({"ids": [held.id.0]}));
    frames(&mut u, 2);
    assert_eq!(inside::target(&u.app.session), Some(rect));
    // nothing selected: on the page again
    u.app.run("select.set", json!({"ids": []}));
    frames(&mut u, 2);
    assert_eq!(inside::target(&u.app.session), None);
    // the pencil put down: nothing is drawn inside any more, whatever is selected
    u.app.run("select.set", json!({"ids": [rect.0]}));
    frames(&mut u, 2);
    assert_eq!(inside::target(&u.app.session), Some(rect));
    u.app.run("tool.set", json!({"tool": "move"}));
    frames(&mut u, 2);
    assert_eq!(inside::target(&u.app.session), None);
}

#[test]
fn a_closed_shape_the_pencil_drew_is_drawn_inside_once_it_is_chosen() {
    let mut u = pencil_in_hand();
    let c = u.app.canvas.rect.center();
    let ring: Vec<Pos2> = (0..=60).map(|i| c + 80.0 * egui::Vec2::angled(i as f32 / 60.0 * 6.2)).collect();
    draw_held(&mut u, &ring);
    let_go(&mut u, ring[60]);
    let blob = last(&u).2;
    assert_eq!(u.app.session.selection(), vec![blob.id]);
    frames(&mut u, 3);
    assert_eq!(inside::target(&u.app.session), None, "the shape the pencil just drew is not drawn inside by itself");
    // the pencil put down and taken up again with the shape still selected: now it is
    u.app.run("tool.set", json!({"tool": "move"}));
    frames(&mut u, 2);
    super::super::vector(&mut u.app);
    frames(&mut u, 2);
    assert_eq!(inside::target(&u.app.session), Some(blob.id));
}

#[test]
fn the_brushes_and_the_pencil_work_inside_the_same_layer() {
    let (mut u, rect) = pencil_over_a_rectangle();
    // Vector to Pixel: a painting inside the rectangle
    super::super::pixel(&mut u.app);
    frames(&mut u, 2);
    let Mode::Edit(painting) = u.app.paint.mode else { panic!("a painting is open: {:?}", u.app.paint.mode) };
    assert_eq!(clipped_to(&u, painting), Clip::By(rect));
    // and back: the rectangle is selected again and drawn inside
    super::super::vector(&mut u.app);
    frames(&mut u, 2);
    assert_eq!(u.app.paint.mode, Mode::Off);
    assert_eq!((u.app.session.selection(), inside::target(&u.app.session)), (vec![rect], Some(rect)));
    // a frame: the painting is among its layers, and so are the lines
    let c = u.app.to_page(u.app.canvas.rect.center());
    let made = u.app.run("node.create", json!({"type": "frame", "x": c.x - 300.0, "y": c.y + 120.0, "width": 200, "height": 100}));
    let frame = figcraft_engine::params::id_of(&made.unwrap()["id"]).unwrap();
    frames(&mut u, 2);
    assert_eq!(inside::target(&u.app.session), Some(frame), "the frame just selected");
    super::super::pixel(&mut u.app);
    frames(&mut u, 2);
    let Mode::Edit(painting) = u.app.paint.mode else { panic!("a painting is open") };
    assert_eq!(u.app.session.doc().unwrap().node(painting).unwrap().parent, Some(frame));
    super::super::vector(&mut u.app);
    frames(&mut u, 2);
    assert_eq!((u.app.session.selection(), inside::target(&u.app.session)), (vec![frame], Some(frame)));
}

/// A design file with a red rectangle round the middle of the canvas and an ellipse under it,
/// made last and so selected; the pencil is not in hand. The rectangle and the ellipse.
fn a_rectangle_and_an_ellipse() -> (Ui, NodeId, NodeId) {
    let mut u = Ui::new(Session::new());
    u.app.paint.studio = Box::new(Fake::default());
    u.app.run("page.setBackground", json!({"color": "#FFFFFF"}));
    frames(&mut u, 2);
    let c = u.app.to_page(u.app.canvas.rect.center());
    let made = u.app.run("shape.rectangle", json!({"x": c.x - 120.0, "y": c.y - 80.0, "width": 240, "height": 160, "props": {"fill": "#ff0000"}}));
    let rect = figcraft_engine::params::id_of(&made.unwrap()["id"]).unwrap();
    let made = u.app.run("shape.ellipse", json!({"x": c.x - 60.0, "y": c.y + 100.0, "width": 120, "height": 80, "props": {"fill": "#0000ff"}}));
    let ellipse = figcraft_engine::params::id_of(&made.unwrap()["id"]).unwrap();
    assert_eq!(u.app.session.selection(), vec![ellipse]);
    frames(&mut u, 2);
    (u, rect, ellipse)
}

#[test]
fn a_layer_the_command_named_is_drawn_inside_though_another_is_selected() {
    for frames_between in [0, 2] {
        let (mut u, rect, ellipse) = a_rectangle_and_an_ellipse();
        let said = u.app.run("paint.pencil", json!({"inside": rect.0})).unwrap();
        assert_eq!(said["inside"], json!(rect.0));
        frames(&mut u, frames_between);
        u.app.run("tool.set", json!({"tool": "pencil"}));
        frames(&mut u, 2);
        assert_eq!(u.app.session.selection(), vec![ellipse]);
        assert_eq!(inside::target(&u.app.session), Some(rect), "what the command said holds ({frames_between} frames between)");
        let c = u.app.canvas.rect.center();
        let (a, b) = (c - egui::vec2(200.0, 0.0), c + egui::vec2(200.0, 0.0));
        line_held(&mut u, a, b);
        let_go(&mut u, b);
        assert_eq!(clipped_to(&u, last(&u).2.id), Clip::By(rect), "the line is in the rectangle, not over the ellipse");
        frames(&mut u, 2);
        assert_eq!(inside::target(&u.app.session), Some(rect), "and the next one too");
        // until another layer is selected
        u.app.run("select.set", json!({"ids": [rect.0]}));
        frames(&mut u, 2);
        u.app.run("select.set", json!({"ids": [ellipse.0]}));
        frames(&mut u, 2);
        assert_eq!(inside::target(&u.app.session), Some(ellipse));
    }
}

#[test]
fn a_selection_made_after_the_command_and_before_the_pencil_is_taken_up_wins() {
    let (mut u, rect, ellipse) = a_rectangle_and_an_ellipse();
    u.app.run("select.set", json!({"ids": []}));
    frames(&mut u, 2);
    u.app.run("paint.pencil", json!({"inside": rect.0}));
    frames(&mut u, 2);
    u.app.run("select.set", json!({"ids": [ellipse.0]}));
    frames(&mut u, 2);
    u.app.run("tool.set", json!({"tool": "pencil"}));
    frames(&mut u, 2);
    assert_eq!(inside::target(&u.app.session), Some(ellipse), "the layer selected since");
}
