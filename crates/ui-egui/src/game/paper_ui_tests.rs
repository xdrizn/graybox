//! Graybox (G22): the Paper effect's fields in the Design panel.

use egui::accesskit::Role;
use egui::{Event, Id, Key, Modifiers, PointerButton, pos2};
use figcraft_doc::EffectKind;

use crate::layers_drag_tests::Ui;

fn press(u: &mut Ui, p: egui::Pos2) {
    for pressed in [true, false] {
        u.frame(vec![Event::PointerMoved(p), Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
    }
    u.frame(vec![]);
}

fn field(u: &mut Ui, name: &str) -> Option<egui::Pos2> {
    u.frame(vec![]);
    let out = u.frame_output(vec![]);
    let nodes = out.platform_output.accesskit_update?.nodes;
    let b = nodes.iter().map(|(_, n)| n).find(|n| n.role() == Role::SpinButton && n.label() == Some(name))?.bounds()?;
    Some(pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32))
}

#[test]
fn paper_fields_edit_the_effect() {
    let mut s = figcraft_engine::Session::new();
    let r = s.execute("shape.rectangle", &serde_json::json!({"x": 0, "y": 0, "width": 200, "height": 120})).unwrap();
    let r = figcraft_engine::params::id_of(&r["id"]).unwrap();
    s.execute("effect.add", &serde_json::json!({"ids": [r], "type": "paper"})).unwrap();
    s.set_selection(vec![r]);
    let mut u = Ui::new(s);
    u.ctx.enable_accesskit();
    u.ctx.data_mut(|d| d.insert_temp(Id::unique(("fx_open", 0usize)), true));
    for name in ["Scale", "Contrast", "Opacity", "to", "Colour", "Seed"] {
        assert!(field(&mut u, name).is_some(), "no field {name:?}");
    }
    let p = field(&mut u, "Scale").unwrap();
    press(&mut u, p);
    u.frame(vec![Event::Text("120".into())]);
    u.frame(vec![Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    u.frame(vec![]);
    let n = u.app.session.doc().unwrap().node(r).unwrap();
    let EffectKind::Paper(p) = &n.effects[0].kind else { panic!("{:?}", n.effects) };
    assert_eq!(p.scale, 120.0);
    // The other fields kept their values.
    assert_eq!((p.contrast, p.opacity_min), (figcraft_doc::Paper::default().contrast, figcraft_doc::Paper::default().opacity_min));
}
