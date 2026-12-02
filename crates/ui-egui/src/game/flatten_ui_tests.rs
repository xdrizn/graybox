//! Graybox (G22): Flatten effects in the right click and under the Design panel's Effects.

use egui::{Event, Modifiers, PointerButton, Pos2};
use figcraft_doc::NodeKind;
use figcraft_engine::Session;
use serde_json::json;

use crate::layers_drag_tests::Ui;
use crate::live_tests::{flat, has_text, text_center};
use crate::present_tests::id;

fn press(u: &mut Ui, p: Pos2) {
    for pressed in [true, false] {
        u.frame(vec![Event::PointerMoved(p), Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
    }
    u.frame(vec![]);
}

/// A rectangle with a Texture, selected, and one without.
fn session() -> (Session, figcraft_doc::NodeId, figcraft_doc::NodeId) {
    let mut s = Session::new();
    let r = id(&s.execute("shape.rectangle", &json!({"x": 0, "y": 0, "width": 200, "height": 120})).unwrap());
    let plain = id(&s.execute("shape.rectangle", &json!({"x": 300, "y": 0, "width": 50, "height": 50})).unwrap());
    s.execute("effect.add", &json!({"ids": [r], "type": "texture"})).unwrap();
    s.set_selection(vec![r]);
    (s, r, plain)
}

#[test]
fn the_right_click_offers_flatten_effects_only_with_effects() {
    let (s, r, plain) = session();
    let mut u = Ui::new(s);
    u.frame(vec![]);
    u.app.ui.context_menu = Some((Pos2::new(700.0, 300.0), vec![r]));
    u.frame(vec![]);
    let shapes = flat(&u.frame_output(vec![]).shapes);
    let y = |s: &str| text_center(&shapes, s).y;
    assert!(y("Outline stroke") < y("Flatten effects") && y("Flatten effects") < y("Flatten effects to vector"));
    // Its painting replaces the rectangle.
    press(&mut u, text_center(&shapes, "Flatten effects to vector"));
    let sel = u.app.session.selection();
    let doc = u.app.session.doc().unwrap();
    assert!(doc.node(r).is_none(), "the rectangle was replaced");
    assert!(matches!(sel.first().and_then(|i| doc.node(*i)).map(|n| &n.kind), Some(NodeKind::Vector { .. })), "{sel:?}");
    // A layer without effects isn't offered it.
    u.app.ui.context_menu = None;
    u.frame(vec![]);
    u.app.session.set_selection(vec![plain]);
    u.app.ui.context_menu = Some((Pos2::new(700.0, 300.0), vec![plain]));
    u.frame(vec![]);
    let shapes = flat(&u.frame_output(vec![]).shapes);
    assert!(has_text(&shapes, "Outline stroke") && !has_text(&shapes, "Flatten effects"));
}

#[test]
fn the_design_panel_flattens_to_a_picture_at_the_quality_chosen() {
    let (s, r, _) = session();
    let mut u = Ui::new(s);
    u.frame(vec![]);
    let shapes = flat(&u.frame_output(vec![]).shapes);
    press(&mut u, text_center(&shapes, "Flatten effects…"));
    let shapes = flat(&u.frame_output(vec![]).shapes);
    for item in ["Painting", "Picture", "Vector", "1×", "2×", "4×", "8×", "Flatten"] {
        assert!(has_text(&shapes, item), "no {item:?}");
    }
    press(&mut u, text_center(&shapes, "Picture"));
    let shapes = flat(&u.frame_output(vec![]).shapes);
    press(&mut u, text_center(&shapes, "2×"));
    // The button sits below the fold: scroll the Design panel down.
    let wheel = Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        source: egui::MouseWheelSource::Unknown,
        delta: egui::vec2(0.0, -300.0),
        phase: egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
    };
    for _ in 0..3 {
        u.frame(vec![Event::PointerMoved(Pos2::new(1300.0, 600.0)), wheel.clone()]);
    }
    u.frame(vec![]);
    let shapes = flat(&u.frame_output(vec![]).shapes);
    let go = text_center(&shapes, "Flatten");
    assert!(go.y < 780.0, "Flatten at {go:?}");
    press(&mut u, go);
    let doc = u.app.session.doc().unwrap();
    assert!(doc.node(r).is_none(), "the rectangle was replaced");
    let sel = u.app.session.selection();
    let n = sel.first().and_then(|i| doc.node(*i)).unwrap();
    assert!(matches!(n.fills.first().map(|f| &f.kind), Some(figcraft_color::PaintKind::Image(_))), "a picture: {:?}", n.fills);
    // 2 pixels a unit: the picture is the rectangle's size plus the texture's reach, at 2×.
    let figcraft_color::PaintKind::Image(img) = &n.fills[0].kind else { panic!("{:?}", n.fills) };
    let w = doc.images[&img.image].width;
    assert!((f64::from(w) / n.width - 2.0).abs() < 0.05, "{w} px for {}", n.width);
}
