//! A painting's resolution (G18.11), driven as a person would: the tag over the Pixel / Vector
//! switch and its panel, a painting made inside a shape starting sharp, the brush as wide on the
//! page at any resolution, and what new paintings get.

use egui::Key;
use figcraft_doc::NodeId;
use figcraft_engine::Session;
use serde_json::json;

use super::super::{Mode, resolution};
use super::{Fake, Ui, app_on, at, button, click, frames, key, labels, line, open, painting, red_block, stored, undo_steps};

fn layer(u: &Ui, id: NodeId) -> (u32, u32, f64) {
    let l = super::super::layer_of(&u.app, id).unwrap();
    (l.width, l.height, l.scale())
}

/// The tag, the panel's choices and its number, where they were last drawn.
fn drawn(u: &Ui) -> (egui::Rect, Vec<egui::Rect>, egui::Rect) {
    resolution::drawn(&u.ctx).expect("the tag is drawn")
}

/// Opens the panel by its tag.
fn open_panel(u: &mut Ui) {
    let tag = drawn(u).0.center();
    click(u, tag);
    frames(u, 2);
    assert!(u.app.paint.resolution.open, "the tag opens the panel");
}

/// A session with an 80 × 60 disc at the page's corner, selected, shown at 100 %.
fn disc() -> (Ui, Fake, NodeId) {
    let mut s = Session::new();
    let disc = NodeId(s.execute("shape.ellipse", &json!({"x": 0, "y": 0, "width": 80, "height": 60})).unwrap()["id"].as_u64().unwrap());
    s.execute("view.zoom100", &json!({})).unwrap();
    let (u, fake) = app_on(s);
    (u, fake, disc)
}

#[test]
fn a_painting_made_inside_a_shape_starts_sharp_and_the_brush_is_as_wide_on_the_page() {
    let (mut u, fake, _disc) = disc();
    let paint = button(&mut u, "Paint");
    click(&mut u, paint);
    frames(&mut u, 2);
    let Mode::Edit(id) = u.app.paint.mode else { panic!("a painting is open: {:?}", u.app.paint.mode) };
    // at 100 %: two pixels a page unit
    assert_eq!(layer(&u, id), (160, 120, 0.5));
    assert_eq!(fake.0.borrow().opened, vec![(160, 120)]);
    // A 12 wide brush along the middle: 12 page units wide, which is 24 of this painting's pixels.
    assert_eq!(u.app.paint.tips[0].size, 12.0);
    line(&mut u, (10.0, 30.0), (70.0, 30.0));
    assert_eq!(fake.0.borrow().paths.last().unwrap().first().copied(), Some([20.0, 60.0]), "the stroke is in the painting's pixels");
    assert_ne!(stored(&u, id, 80, 60), [0; 4]);
    assert_ne!(stored(&u, id, 80, 50), [0; 4], "10 pixels off the middle: inside a brush 24 wide");
    assert_ne!(stored(&u, id, 80, 70), [0; 4]);
    assert_eq!(stored(&u, id, 80, 46), [0; 4], "14 pixels off: outside it");
    assert_eq!(stored(&u, id, 80, 74), [0; 4]);
}

#[test]
fn the_tag_over_the_switch_changes_the_open_paintings_resolution() {
    let (mut u, fake, id) = painting(600, 300);
    open(&mut u, id);
    red_block(&mut u, id);
    assert!(labels(&mut u).iter().any(|l| l == "Resolution"), "the tag is there");
    open_panel(&mut u);
    let (_, cells, _) = drawn(&u);
    assert_eq!(cells.len(), 4, "1×, 2×, 4× and 8×");
    // 8 × would be 4800 pixels wide: not offered, and a click on it does nothing
    let steps = undo_steps(&u);
    click(&mut u, cells[3].center());
    frames(&mut u, 2);
    assert_eq!((layer(&u, id), undo_steps(&u)), ((600, 300, 1.0), steps));
    // 2 ×: the same painting on 1200 × 600 pixels, one undo step, a board of the new size
    click(&mut u, cells[1].center());
    frames(&mut u, 3);
    assert_eq!(layer(&u, id), (1200, 600, 0.5));
    assert_eq!(undo_steps(&u), steps + 1);
    assert_eq!(u.app.paint.mode, Mode::Edit(id));
    assert_eq!(fake.0.borrow().opened.last(), Some(&(1200, 600)));
    // the red block is where it was on the page
    assert_eq!(stored(&u, id, 60, 60), [200, 30, 30, 255]);
    assert_eq!(stored(&u, id, 35, 60), [0; 4]);
    let bounds = u.app.session.doc().unwrap().world_bounds(id).unwrap();
    assert_eq!((bounds.width(), bounds.height()), (600.0, 300.0), "as large on the page as it was");
    // Esc closes the panel only; another Esc leaves Paint mode
    assert!(u.app.paint.resolution.open);
    key(&mut u, Key::Escape);
    assert!(!u.app.paint.resolution.open);
    assert_eq!(u.app.paint.mode, Mode::Edit(id));
    // undo brings the old pixels back, and the board follows
    u.app.run("edit.undo", json!({}));
    frames(&mut u, 3);
    assert_eq!(layer(&u, id), (600, 300, 1.0));
    assert_eq!(fake.0.borrow().opened.last(), Some(&(600, 300)));
    assert_eq!(stored(&u, id, 30, 30), [200, 30, 30, 255]);
}

#[test]
fn a_painting_just_made_inside_a_shape_is_made_again_at_the_resolution_chosen() {
    let (mut u, _fake, disc) = disc();
    let layers_before = u.app.session.doc().unwrap().nodes().count();
    let before = undo_steps(&u);
    let paint = button(&mut u, "Paint");
    click(&mut u, paint);
    frames(&mut u, 2);
    let Mode::Edit(first) = u.app.paint.mode else { panic!("a painting is open: {:?}", u.app.paint.mode) };
    assert_eq!(layer(&u, first), (160, 120, 0.5));
    open_panel(&mut u);
    let (_, cells, _) = drawn(&u);
    click(&mut u, cells[2].center());
    frames(&mut u, 3);
    let Mode::Edit(id) = u.app.paint.mode else { panic!("a painting is open: {:?}", u.app.paint.mode) };
    assert_eq!(layer(&u, id), (320, 240, 0.25));
    // still one painting, one step
    assert_eq!(u.app.session.doc().unwrap().nodes().count(), layers_before + 1);
    assert_eq!(undo_steps(&u), before + 1);
    assert_eq!(super::super::layers::clipped_to(u.app.session.doc().unwrap(), id), Some(disc));
    // left without a stroke, it is taken away as the first one would have been
    key(&mut u, Key::Escape);
    key(&mut u, Key::Escape);
    assert_eq!(u.app.paint.mode, Mode::Off);
    assert_eq!(u.app.session.doc().unwrap().nodes().count(), layers_before);
    assert_eq!(undo_steps(&u), before);
}

#[test]
fn the_new_painting_bar_sets_what_new_paintings_get_and_the_preferences_keep_it() {
    let mut s = Session::new();
    s.execute("view.zoom100", &json!({})).unwrap();
    let (mut u, _fake) = app_on(s);
    u.app.run("paint.mode", json!({}));
    frames(&mut u, 2);
    assert_eq!(u.app.paint.mode, Mode::New);
    assert_eq!(u.app.paint.resolution.fresh, None, "Auto until one is chosen");
    open_panel(&mut u);
    let (_, cells, _) = drawn(&u);
    assert_eq!(cells.len(), 5, "Auto, 1×, 2×, 4× and 8×");
    click(&mut u, cells[3].center());
    frames(&mut u, 2);
    assert_eq!(u.app.paint.resolution.fresh, Some(4.0));
    key(&mut u, Key::Escape);
    assert_eq!(u.app.paint.mode, Mode::New, "Esc closed the panel only");
    // A painting dragged out 100 × 50 on the page: 400 × 200 pixels.
    let (a, b) = (at(&u, 300.0, 200.0), at(&u, 400.0, 250.0));
    super::stroke(&mut u, a, b);
    frames(&mut u, 2);
    let Mode::Edit(id) = u.app.paint.mode else { panic!("the painting is open: {:?}", u.app.paint.mode) };
    assert_eq!(layer(&u, id), (400, 200, 0.25));
    let bounds = u.app.session.doc().unwrap().world_bounds(id).unwrap();
    assert_eq!((bounds.x0, bounds.y0, bounds.width(), bounds.height()), (300.0, 200.0, 100.0, 50.0));
    // leaving keeps the choice, and the next start has it
    line(&mut u, (310.0, 210.0), (330.0, 210.0));
    key(&mut u, Key::Escape);
    assert_eq!(u.app.paint.mode, Mode::Off);
    let kept = u.app.session.prefs.plugin_settings.get("graybox.paint").expect("kept in the preferences").clone();
    assert_eq!(kept["resolution"], json!({"new": 4.0}));
    let mut s = Session::new();
    s.prefs.plugin_settings.insert("graybox.paint".to_string(), kept);
    let (next, _) = app_on(s);
    assert_eq!(next.app.paint.resolution.fresh, Some(4.0));
    // junk in the preferences is Auto
    let mut s = Session::new();
    let junk = json!({"resolution": {"new": "sharp"}});
    s.prefs.plugin_settings.insert("graybox.paint".to_string(), junk.as_object().unwrap().clone().into_iter().collect());
    let (odd, _) = app_on(s);
    assert_eq!(odd.app.paint.resolution.fresh, None);
}

#[test]
fn a_painting_made_by_its_size_has_those_pixels_at_the_resolution_chosen() {
    let mut s = Session::new();
    s.execute("view.zoom100", &json!({})).unwrap();
    let (mut u, _fake) = app_on(s);
    u.app.run("paint.mode", json!({}));
    frames(&mut u, 2);
    u.app.paint.new_size = [300, 200];
    // Auto: a pixel a page unit, as a canvas of that size
    super::super::panel::create_in_view(&mut u.app);
    frames(&mut u, 2);
    let Mode::Edit(id) = u.app.paint.mode else { panic!("the painting is open: {:?}", u.app.paint.mode) };
    assert_eq!(layer(&u, id), (300, 200, 1.0));
    key(&mut u, Key::Escape);
    // 2 ×: the same pixels, half as large on the page, its middle in the middle of the view
    u.app.run("select.set", json!({"ids": []}));
    u.app.run("paint.mode", json!({}));
    frames(&mut u, 2);
    assert_eq!(u.app.paint.mode, Mode::New);
    u.app.paint.resolution.fresh = Some(2.0);
    super::super::panel::create_in_view(&mut u.app);
    frames(&mut u, 2);
    let Mode::Edit(id) = u.app.paint.mode else { panic!("the painting is open: {:?}", u.app.paint.mode) };
    assert_eq!(layer(&u, id), (300, 200, 0.5));
    let bounds = u.app.session.doc().unwrap().world_bounds(id).unwrap();
    assert_eq!((bounds.width(), bounds.height()), (150.0, 100.0));
    let mid = u.app.to_page(u.app.canvas.rect.center());
    assert!((bounds.center().x - mid.x).abs() <= 1.0 && (bounds.center().y - mid.y).abs() <= 1.0);
}

#[test]
fn the_design_panel_offers_the_selected_paintings_resolution() {
    let (mut u, _fake, id) = painting(600, 300);
    red_block(&mut u, id);
    frames(&mut u, 2);
    assert_eq!(u.app.paint.mode, Mode::Off);
    let all = labels(&mut u);
    for step in ["Resolution: 1×", "Resolution: 2×", "Resolution: 4×", "Resolution: 8×"] {
        assert!(all.iter().any(|l| l == step), "{step} in {all:?}");
    }
    // 2 ×, by its button in the panel
    let two = super::toggle(&mut u, "Resolution: 2×");
    click(&mut u, two);
    frames(&mut u, 2);
    assert_eq!(layer(&u, id), (1200, 600, 0.5));
    assert_eq!(stored(&u, id, 60, 60), [200, 30, 30, 255]);
}

#[test]
fn the_tag_says_when_a_painting_made_larger_had_its_resolution_lowered() {
    let mut s = Session::new();
    let r = s.execute("shape.rectangle", &json!({"x": 0, "y": 0, "width": 600, "height": 400})).unwrap()["id"].as_u64().unwrap();
    let id = NodeId(s.execute("paint.inside", &json!({"id": r, "density": 4})).unwrap()["id"].as_u64().unwrap());
    s.execute("node.set", &json!({"id": r, "props": {"width": 1500, "height": 1000}})).unwrap();
    let (mut u, _) = app_on(s);
    // (asked of the mode, not drawn: the test GPU shows no painting over 2048 pixels a side)
    u.app.run("paint.mode", json!({"id": id.0}));
    assert_eq!(u.app.paint.mode, Mode::Edit(id));
    let (lead, rest) = resolution::tag_now(&u.app).unwrap();
    assert_eq!(lead, "Resolution 2×");
    assert_eq!(rest, "3000 × 2000 px, lowered from 4× (at most 4096 px a side)");
    // chosen by hand: that is the painting's own
    u.app.run("paint.resolution", json!({"id": id.0, "density": 1}));
    assert_eq!(resolution::tag_now(&u.app).unwrap().1, "1500 × 1000 px");
}
