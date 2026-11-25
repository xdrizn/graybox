//! Pixel mode driven with raw input like a person would: entering it, drawing with the pencil (one
//! undo step), the secondary colour, the bucket, the eyedropper, the tool keys and leaving.

use egui::{Event, Key, Modifiers, PointerButton, Pos2};
use figcraft_engine::Session;
use figcraft_pixel::store;
use serde_json::json;

use super::{Mode, Tool};
use crate::layers_drag_tests::Ui;

/// A 16×16 sprite at scale 8, edited in Pixel mode; its id.
fn editing() -> (Ui, u64) {
    let mut s = Session::new();
    let id = s.execute("pixel.create", &json!({"x": 0, "y": 0, "width": 16, "height": 16, "scale": 8})).unwrap()["id"].as_u64().unwrap();
    let mut u = Ui::new(s);
    for _ in 0..3 {
        u.frame(vec![]);
    }
    u.app.run("pixel.mode", json!({"id": id}));
    for _ in 0..2 {
        u.frame(vec![]);
    }
    (u, id)
}

/// The screen point in the middle of art pixel (`x`, `y`).
fn at(u: &Ui, x: f64, y: f64) -> Pos2 {
    u.app.to_screen(x * 8.0 + 4.0, y * 8.0 + 4.0)
}

/// The screen point in the middle of art pixel (`x`, `y`) of the sprite open on the board, whatever
/// its scale and wherever its layer sits.
fn at_board(u: &Ui, id: u64, x: f64, y: f64) -> Pos2 {
    let node = u.app.session.doc().unwrap().node(figcraft_doc::NodeId(id)).unwrap().clone();
    let sprite = store::load(&node.plugin_data).unwrap();
    let xf = super::art_to_page(&u.app, figcraft_doc::NodeId(id), &sprite).unwrap();
    super::art_to_screen(&u.app, xf, x + 0.5, y + 0.5)
}

fn pixel(u: &mut Ui, id: u64, x: i64, y: i64) -> Option<String> {
    let r = u.app.session.execute("pixel.pick", &json!({"id": id, "x": x, "y": y})).unwrap();
    r["color"].as_str().map(str::to_string)
}

fn press(u: &mut Ui, p: Pos2, button: PointerButton, pressed: bool) {
    u.frame(vec![Event::PointerMoved(p), Event::PointerButton { pos: p, button, pressed, modifiers: Modifiers::NONE }]);
}

fn key(u: &mut Ui, k: Key, shift: bool) {
    let modifiers = if shift { Modifiers::SHIFT } else { Modifiers::NONE };
    u.frame(vec![Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers }]);
    u.frame(vec![Event::Key { key: k, physical_key: None, pressed: false, repeat: false, modifiers }]);
}

fn undo_labels(u: &Ui) -> Vec<String> {
    u.app.session.undo_labels(1000)
}

#[test]
fn a_drag_with_the_pencil_draws_one_undo_step() {
    let (mut u, id) = editing();
    assert_eq!(u.app.pixel.mode, Mode::Edit(figcraft_doc::NodeId(id)));
    let before = undo_labels(&u).len();
    let (a, b) = (at(&u, 1.0, 1.0), at(&u, 6.0, 1.0));
    u.frame(vec![Event::PointerMoved(a)]);
    press(&mut u, a, PointerButton::Primary, true);
    for i in 1..=5 {
        u.frame(vec![Event::PointerMoved(a + (b - a) * (i as f32 / 5.0))]);
    }
    press(&mut u, b, PointerButton::Primary, false);
    u.frame(vec![]);
    for x in 1..=6 {
        assert_eq!(pixel(&mut u, id, x, 1).as_deref(), Some("#1b1d29"), "pixel {x}");
    }
    assert_eq!(pixel(&mut u, id, 7, 1), None);
    assert_eq!(undo_labels(&u).len(), before + 1, "one stroke, one undo step");
}

#[test]
fn the_right_button_draws_the_secondary_colour_and_the_bucket_fills() {
    let (mut u, id) = editing();
    let p = at(&u, 3.0, 3.0);
    u.frame(vec![Event::PointerMoved(p)]);
    press(&mut u, p, PointerButton::Secondary, true);
    press(&mut u, p, PointerButton::Secondary, false);
    u.frame(vec![]);
    assert_eq!(pixel(&mut u, id, 3, 3).as_deref(), Some("#f3f1ea"));
    key(&mut u, Key::G, false);
    assert_eq!(u.app.pixel.tool, Tool::Bucket);
    let q = at(&u, 10.0, 10.0);
    u.frame(vec![Event::PointerMoved(q)]);
    press(&mut u, q, PointerButton::Primary, true);
    press(&mut u, q, PointerButton::Primary, false);
    u.frame(vec![]);
    assert_eq!(pixel(&mut u, id, 0, 0).as_deref(), Some("#1b1d29"));
    assert_eq!(pixel(&mut u, id, 3, 3).as_deref(), Some("#f3f1ea"), "the other colour is a wall");
}

#[test]
fn keys_pick_tools_swap_colours_and_size_the_brush() {
    let (mut u, _) = editing();
    for (k, shift, tool) in [
        (Key::E, false, Tool::Eraser),
        (Key::L, false, Tool::Line),
        (Key::U, false, Tool::Rect),
        (Key::U, true, Tool::Ellipse),
        (Key::I, false, Tool::Eyedropper),
        (Key::B, false, Tool::Pencil),
    ] {
        key(&mut u, k, shift);
        assert_eq!(u.app.pixel.tool, tool);
    }
    let colors = u.app.pixel.colors;
    key(&mut u, Key::X, false);
    assert_eq!(u.app.pixel.colors, [colors[1], colors[0]]);
    key(&mut u, Key::CloseBracket, false);
    key(&mut u, Key::CloseBracket, false);
    assert_eq!(u.app.pixel.brush.size, 3);
    key(&mut u, Key::OpenBracket, false);
    assert_eq!(u.app.pixel.brush.size, 2);
    key(&mut u, Key::Escape, false);
    assert_eq!(u.app.pixel.mode, Mode::Off, "Esc leaves Pixel mode");
}

#[test]
fn the_eyedropper_picks_and_a_shape_drag_draws_a_rectangle() {
    let (mut u, id) = editing();
    u.app.session.execute("pixel.stroke", &json!({"id": id, "points": [[5, 5]], "color": "#00ff00"})).unwrap();
    u.frame(vec![]);
    key(&mut u, Key::I, false);
    let p = at(&u, 5.0, 5.0);
    u.frame(vec![Event::PointerMoved(p)]);
    press(&mut u, p, PointerButton::Primary, true);
    press(&mut u, p, PointerButton::Primary, false);
    assert_eq!(u.app.pixel.colors[0], [0, 255, 0, 255]);
    key(&mut u, Key::U, false);
    let (a, b) = (at(&u, 8.0, 8.0), at(&u, 12.0, 10.0));
    u.frame(vec![Event::PointerMoved(a)]);
    press(&mut u, a, PointerButton::Primary, true);
    u.frame(vec![Event::PointerMoved(b)]);
    press(&mut u, b, PointerButton::Primary, false);
    u.frame(vec![]);
    assert_eq!(pixel(&mut u, id, 8, 8).as_deref(), Some("#00ff00"));
    assert_eq!(pixel(&mut u, id, 12, 10).as_deref(), Some("#00ff00"));
    assert_eq!(pixel(&mut u, id, 10, 9), None, "an outline, not filled");
}

#[test]
fn the_mode_switcher_without_a_pixel_layer_makes_a_new_sprite_by_dragging() {
    let mut u = Ui::new(Session::new());
    for _ in 0..3 {
        u.frame(vec![]);
    }
    super::enter_from_switcher(&mut u.app);
    u.frame(vec![]);
    assert_eq!(u.app.pixel.mode, Mode::New);
    // 64×32 page units at scale 4: a 16×8 sprite.
    let (a, b) = (u.app.to_screen(0.0, 0.0), u.app.to_screen(64.0, 32.0));
    u.frame(vec![Event::PointerMoved(a)]);
    press(&mut u, a, PointerButton::Primary, true);
    for i in 1..=4 {
        u.frame(vec![Event::PointerMoved(a + (b - a) * (i as f32 / 4.0))]);
    }
    press(&mut u, b, PointerButton::Primary, false);
    u.frame(vec![]);
    let Mode::Edit(id) = u.app.pixel.mode else { panic!("editing the new sprite") };
    let doc = u.app.session.doc().unwrap();
    let s = store::load(&doc.node(id).unwrap().plugin_data).unwrap();
    assert_eq!((s.width, s.height, s.scale), (16, 8, 4));
}

#[test]
fn deleting_the_sprite_leaves_pixel_mode() {
    let (mut u, id) = editing();
    u.app.run("edit.delete", json!({"ids": [id]}));
    u.frame(vec![]);
    assert_eq!(u.app.pixel.mode, Mode::Off);
}

#[test]
fn a_stroke_released_off_the_canvas_still_draws() {
    let (mut u, id) = editing();
    let before = undo_labels(&u).len();
    let a = at(&u, 2.0, 4.0);
    u.frame(vec![Event::PointerMoved(a)]);
    press(&mut u, a, PointerButton::Primary, true);
    u.frame(vec![Event::PointerMoved(at(&u, 5.0, 4.0))]);
    // Out over the right panel, and let go there.
    let out = Pos2::new(u.app.canvas.rect.right() + 30.0, a.y);
    u.frame(vec![Event::PointerMoved(out)]);
    press(&mut u, out, PointerButton::Primary, false);
    u.frame(vec![]);
    assert!(u.app.pixel.gesture.is_none(), "the stroke ended");
    for x in 2..=5 {
        assert_eq!(pixel(&mut u, id, x, 4).as_deref(), Some("#1b1d29"), "pixel {x}");
    }
    assert_eq!(undo_labels(&u).len(), before + 1);
}

#[test]
fn a_press_that_closes_the_colour_picker_does_not_draw() {
    let (mut u, id) = editing();
    // The pill's primary swatch opens Graybox's own colour picker.
    u.app.open_picker(crate::colorpicker::PickerTarget::Pixel { which: 0 }, None);
    u.frame(vec![]);
    let p = at(&u, 4.0, 4.0);
    u.frame(vec![Event::PointerMoved(p)]);
    press(&mut u, p, PointerButton::Primary, true);
    press(&mut u, p, PointerButton::Primary, false);
    u.frame(vec![]);
    assert!(u.app.ui.picker.is_none(), "the picker closed");
    assert_eq!(pixel(&mut u, id, 4, 4), None, "and nothing was drawn");
    // The next press draws.
    press(&mut u, p, PointerButton::Primary, true);
    press(&mut u, p, PointerButton::Primary, false);
    u.frame(vec![]);
    assert_eq!(pixel(&mut u, id, 4, 4).as_deref(), Some("#1b1d29"));
}

#[test]
fn holding_x_swaps_the_colours_once() {
    let (mut u, _) = editing();
    let colors = u.app.pixel.colors;
    let ev = |repeat| Event::Key { key: Key::X, physical_key: None, pressed: true, repeat, modifiers: Modifiers::NONE };
    u.frame(vec![ev(false)]);
    u.frame(vec![ev(true)]);
    u.frame(vec![ev(true)]);
    u.frame(vec![Event::Key { key: Key::X, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE }]);
    assert_eq!(u.app.pixel.colors, [colors[1], colors[0]]);
}

#[test]
fn selecting_another_layer_moves_or_leaves_pixel_mode() {
    let (mut u, id) = editing();
    let other = u.app.session.execute("pixel.create", &json!({"x": 300, "y": 0, "width": 8, "height": 8})).unwrap()["id"].as_u64().unwrap();
    u.frame(vec![]);
    assert_eq!(u.app.pixel.mode, Mode::Edit(figcraft_doc::NodeId(other)), "another sprite selected: it is edited");
    u.app.session.execute("shape.rectangle", &json!({"x": 0, "y": 300, "width": 10, "height": 10})).unwrap();
    assert_ne!(other, id);
    u.frame(vec![]);
    assert_eq!(u.app.pixel.mode, Mode::Off, "a layer that isn't a sprite: Pixel mode ends");
}

// G16.2: selection, moving pixels, copy and paste.

/// A drag from art pixel `a` to `b` with the left button.
fn drag(u: &mut Ui, a: (f64, f64), b: (f64, f64)) {
    let (p, q) = (at(u, a.0, a.1), at(u, b.0, b.1));
    u.frame(vec![Event::PointerMoved(p)]);
    press(u, p, PointerButton::Primary, true);
    for i in 1..=4 {
        u.frame(vec![Event::PointerMoved(p + (q - p) * (i as f32 / 4.0))]);
    }
    press(u, q, PointerButton::Primary, false);
    u.frame(vec![]);
}

fn selected(u: &mut Ui, id: u64) -> Option<figcraft_pixel::Mask> {
    let doc = u.app.session.doc().unwrap();
    let n = doc.node(figcraft_doc::NodeId(id)).unwrap();
    let sprite = store::load(&n.plugin_data).unwrap();
    store::selection(&n.plugin_data, &sprite)
}

#[test]
fn the_selection_keys_pick_their_tools() {
    let (mut u, _) = editing();
    for (k, tool) in [(Key::M, Tool::Marquee), (Key::Q, Tool::Lasso), (Key::W, Tool::Wand), (Key::V, Tool::Move), (Key::R, Tool::Replace)] {
        key(&mut u, k, false);
        assert_eq!(u.app.pixel.tool, tool);
    }
}

#[test]
fn a_marquee_drag_selects_and_strokes_stay_inside_until_esc() {
    let (mut u, id) = editing();
    key(&mut u, Key::M, false);
    drag(&mut u, (2.0, 0.0), (4.0, 15.0));
    assert_eq!(selected(&mut u, id).map(|m| m.count()), Some(3 * 16));
    key(&mut u, Key::B, false);
    drag(&mut u, (0.0, 1.0), (8.0, 1.0));
    for x in 0..=8 {
        assert_eq!(pixel(&mut u, id, x, 1).is_some(), (2..=4).contains(&x), "pixel {x}");
    }
    key(&mut u, Key::Escape, false);
    assert!(selected(&mut u, id).is_none(), "the first Esc lets go of the selection");
    assert!(matches!(u.app.pixel.mode, Mode::Edit(_)), "and stays in Pixel mode");
    key(&mut u, Key::Escape, false);
    assert_eq!(u.app.pixel.mode, Mode::Off);
}

#[test]
fn the_move_tool_drags_the_selected_pixels_in_one_undo_step() {
    let (mut u, id) = editing();
    u.app.session.execute("pixel.stroke", &json!({"id": id, "points": [[1, 1], [2, 1]], "color": "#ff0000"})).unwrap();
    u.app.session.execute("pixel.select", &json!({"id": id, "kind": "rect", "from": [1, 1], "to": [2, 1]})).unwrap();
    u.frame(vec![]);
    let before = undo_labels(&u).len();
    key(&mut u, Key::V, false);
    drag(&mut u, (1.0, 1.0), (5.0, 3.0));
    assert_eq!(pixel(&mut u, id, 1, 1), None);
    assert_eq!(pixel(&mut u, id, 5, 3).as_deref(), Some("#ff0000"));
    assert_eq!(pixel(&mut u, id, 6, 3).as_deref(), Some("#ff0000"));
    assert_eq!(undo_labels(&u).len(), before + 1);
    key(&mut u, Key::ArrowRight, false);
    assert_eq!(pixel(&mut u, id, 7, 3).as_deref(), Some("#ff0000"), "an arrow nudges them a pixel");
}

#[test]
fn copy_and_paste_events_copy_and_paste_pixels_once() {
    let (mut u, id) = editing();
    u.app.session.execute("pixel.stroke", &json!({"id": id, "points": [[0, 0]], "color": "#00ff00"})).unwrap();
    u.app.session.execute("pixel.select", &json!({"id": id, "kind": "rect", "from": [0, 0], "to": [0, 0]})).unwrap();
    u.frame(vec![]);
    u.frame(vec![Event::Copy]);
    assert!(u.app.pixel.clipboard.is_some());
    // Pasting over itself changes nothing and so is no step: take the pixel away first.
    u.app.session.execute("pixel.clear", &json!({"id": id})).unwrap();
    let before = undo_labels(&u).len();
    let v = Event::Key { key: Key::V, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND };
    u.frame(vec![v, Event::Paste(String::new())]);
    assert!(super::floating::active(&u.app), "the paste floats first");
    key(&mut u, Key::Enter, false);
    assert_eq!(undo_labels(&u).len(), before + 1, "the key and the browser's paste event paste once");
    assert_eq!(u.app.pixel.tool, Tool::Move, "the paste is ready to move");
    u.frame(vec![Event::Cut]);
    assert_eq!(pixel(&mut u, id, 0, 0), None, "cut clears the pasted copy's pixels");
    assert!(u.app.session.doc().unwrap().node(figcraft_doc::NodeId(id)).is_some(), "and not the layer");
}

#[test]
fn delete_clears_only_the_selected_pixels() {
    let (mut u, id) = editing();
    u.app.session.execute("pixel.stroke", &json!({"id": id, "points": [[0, 0], [3, 0]]})).unwrap();
    u.app.session.execute("pixel.select", &json!({"id": id, "kind": "rect", "from": [0, 0], "to": [1, 0]})).unwrap();
    u.frame(vec![]);
    key(&mut u, Key::Delete, false);
    assert_eq!((pixel(&mut u, id, 1, 0), pixel(&mut u, id, 2, 0).is_some()), (None, true));
}

#[test]
fn an_image_paste_after_copying_pixels_pastes_them_into_the_sprite_not_onto_the_page() {
    let (mut u, id) = editing();
    u.app.session.execute("pixel.stroke", &json!({"id": id, "points": [[4, 4]], "color": "#00ff00"})).unwrap();
    u.frame(vec![]);
    u.frame(vec![Event::Copy]);
    let layers = u.app.session.doc().unwrap().nodes().count();
    let before = undo_labels(&u).len();
    u.frame(vec![Event::PasteImage(std::sync::Arc::default())]);
    assert_eq!(u.app.session.doc().unwrap().nodes().count(), layers, "no new image layer");
    key(&mut u, Key::Enter, false);
    assert_eq!(undo_labels(&u).len(), before + 1, "one paste into the sprite");
    assert!(selected(&mut u, id).is_some(), "the pasted pixels are selected");
}

fn pixel_in(u: &mut Ui, id: u64, frame: usize, x: i64, y: i64) -> Option<String> {
    let r = u.app.session.execute("pixel.pick", &json!({"id": id, "x": x, "y": y, "frame": frame})).unwrap();
    r["color"].as_str().map(str::to_string)
}

fn click(u: &mut Ui, p: Pos2) {
    u.frame(vec![Event::PointerMoved(p)]);
    press(u, p, PointerButton::Primary, true);
    press(u, p, PointerButton::Primary, false);
    u.frame(vec![]);
}

#[test]
fn the_period_and_comma_keys_step_through_frames_and_the_pencil_draws_on_the_frame_shown() {
    let (mut u, id) = editing();
    u.app.run("pixel.frame.add", json!({"id": id}));
    u.frame(vec![]);
    key(&mut u, Key::Period, false);
    assert_eq!(u.app.pixel.frame, 1);
    let p = at(&u, 2.0, 2.0);
    click(&mut u, p);
    assert_eq!(pixel_in(&mut u, id, 1, 2, 2).as_deref(), Some("#1b1d29"), "drawn in frame 2");
    assert_eq!(pixel_in(&mut u, id, 0, 2, 2), None, "frame 1 untouched");
    key(&mut u, Key::Period, false);
    assert_eq!(u.app.pixel.frame, 0, "past the last frame it wraps round");
    key(&mut u, Key::Comma, false);
    assert_eq!(u.app.pixel.frame, 1);
    // With the onion skin on, the frame before shows faintly (its picture is made once).
    u.app.pixel.onion = true;
    u.frame(vec![]);
    u.frame(vec![]);
    assert_eq!(u.app.pixel.onion_tex.len(), 1, "frame 1 is the only neighbour of frame 2");
}

#[test]
fn play_runs_the_frames_of_the_current_tag_and_any_click_in_the_timeline_stops_it() {
    let (mut u, id) = editing();
    u.app.run("pixel.timeline", json!({"on": true}));
    for _ in 0..3 {
        u.app.run("pixel.frame.add", json!({"id": id}));
    }
    u.app.run("pixel.tag.add", json!({"id": id, "from": 2, "to": 3, "name": "blink"}));
    u.app.pixel.frame = 3;
    super::timeline::toggle_play(&mut u.app);
    assert_eq!(u.app.pixel.playing.as_ref().map(|p| p.seq.clone()), Some(vec![2, 3]), "the tag the frame is in");
    u.frame(vec![]);
    assert!(u.app.pixel.playing.as_ref().is_some_and(|p| p.since.is_some()), "the clock starts on the first frame drawn");
    assert!((2..=3).contains(&u.app.pixel.frame));
    key(&mut u, Key::Period, false);
    assert!(u.app.pixel.playing.is_none(), "stepping stops playing");
    u.app.pixel.frame = 0;
    super::timeline::toggle_play(&mut u.app);
    assert_eq!(u.app.pixel.playing.as_ref().map(|p| p.seq.len()), Some(4), "outside a tag: every frame");
    super::timeline::toggle_play(&mut u.app);
    assert!(u.app.pixel.playing.is_none());
}

#[test]
fn shade_mode_steps_along_the_palette_with_either_button() {
    let (mut u, id) = editing();
    u.app.session.execute("pixel.palette.set", &json!({"id": id, "colors": ["#1e143c", "#5a3c8c", "#c8aaf0"]})).unwrap();
    let rows = vec!["mmmm"; 2];
    u.app.session.execute("pixel.paint", &json!({"id": id, "palette": {"m": "#5a3c8c"}, "rows": rows})).unwrap();
    u.app.pixel.shade = true;
    drag(&mut u, (0.0, 0.0), (3.0, 0.0));
    let p = at(&u, 0.0, 1.0);
    u.frame(vec![Event::PointerMoved(p)]);
    press(&mut u, p, PointerButton::Secondary, true);
    press(&mut u, p, PointerButton::Secondary, false);
    u.frame(vec![]);
    assert_eq!(pixel(&mut u, id, 3, 0).as_deref(), Some("#c8aaf0"), "the main button: the next colour");
    assert_eq!(pixel(&mut u, id, 0, 1).as_deref(), Some("#1e143c"), "the other button: the one before");
    assert_eq!(pixel(&mut u, id, 1, 1).as_deref(), Some("#5a3c8c"));
    assert_eq!(pixel(&mut u, id, 5, 5), None, "shading never paints empty pixels");
    // Shade is the pencil's: the eraser still erases.
    key(&mut u, Key::E, false);
    drag(&mut u, (1.0, 1.0), (1.0, 1.0));
    assert_eq!(pixel(&mut u, id, 1, 1), None);
}

/// The timeline starts hidden (a still sprite takes no room); Alt+T or the pill's button shows it,
/// and hiding it stops the editor's playback (Prototype and Play are not the editor's).
#[test]
fn the_timeline_is_hidden_until_alt_t_shows_it() {
    let (mut u, id) = editing();
    assert!(!figcraft_engine::cmd::pixel::timeline_shown(&u.app.session));
    u.frame(vec![Event::Key { key: Key::T, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::ALT }]);
    u.frame(vec![Event::Key { key: Key::T, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::ALT }]);
    assert!(figcraft_engine::cmd::pixel::timeline_shown(&u.app.session));
    assert_eq!(u.app.pixel.tool, Tool::Pencil, "Alt+T is not a tool key");
    u.app.run("pixel.frame.add", json!({"id": id}));
    super::timeline::toggle_play(&mut u.app);
    u.frame(vec![]);
    assert!(u.app.pixel.playing.is_some());
    u.app.run("pixel.timeline", json!({}));
    u.frame(vec![]);
    assert!(u.app.pixel.playing.is_none(), "hidden: the editor stops playing and shows the current frame");
}

#[test]
fn the_actions_palette_finds_the_timeline_toggle() {
    let rows: Vec<String> = crate::menus::command_sections("timeline").iter().flat_map(|(_, rows)| rows.iter().map(|r| r.key.clone())).collect();
    assert!(rows.contains(&"command:pixel.timeline".to_string()), "{rows:?}");
}

/// The picker's opacity slider sets the opacity under the pointer (G16.9: the colour's alpha was
/// multiplied by the paint's opacity a second time, so 50% under the pointer gave 25% and the knob
/// jumped back). The picker writes a solid paint with alpha 1 and the slider's value as its opacity.
#[test]
fn the_opacity_slider_sets_the_value_under_the_pointer() {
    let (mut u, id) = editing();
    for (pct, byte) in [(0, 0u8), (25, 64), (50, 128), (75, 191), (100, 255)] {
        for which in [0, super::colors::SWAP] {
            if which == super::colors::SWAP {
                super::colors::open_swap(&mut u.app, [0x1b, 0x1d, 0x29, 255], vec![figcraft_doc::NodeId(id)]);
            }
            let mut paint = figcraft_color::Paint::solid(figcraft_color::Color::from_rgba8(0x1b, 0x1d, 0x29, 255));
            paint.opacity = pct as f32 / 100.0;
            super::colors::picker_write(&mut u.app, which, &paint, false);
            let shown = super::colors::picker_paint(&u.app, which).and_then(|p| p.solid_color()).map(|c| c.to_rgba8());
            assert_eq!(shown, Some([0x1b, 0x1d, 0x29, byte]), "{pct}% on colour {which}: the knob shows what was set");
            if which == 0 {
                assert_eq!(u.app.pixel.colors[0][3], byte);
            }
        }
    }
}

/// A colour style named `name` with colour `hex`; its link (`style:<id>`).
fn style(u: &mut Ui, name: &str, hex: &str) -> String {
    let r = u.app.session.execute("style.create", &json!({"type": "paint", "name": name, "value": hex})).unwrap();
    format!("style:{}", r["id"].as_str().unwrap())
}

#[test]
fn the_standard_picker_edits_the_pixel_colours_and_a_style_painted_with_is_remembered() {
    let (mut u, id) = editing();
    // The picker shows the primary colour and writes back to it (a colour set by hand has no link).
    u.app.pixel.links[0] = Some("style:gone".into());
    let paint = super::colors::picker_paint(&u.app, 0).unwrap();
    assert_eq!(paint.solid_color().unwrap().to_rgba8(), [0x1b, 0x1d, 0x29, 255]);
    let red = figcraft_color::Paint::solid(figcraft_color::Color::from_rgba8(0xff, 0, 0, 255));
    super::colors::picker_write(&mut u.app, 0, &red, false);
    assert_eq!(u.app.pixel.colors[0], [0xff, 0, 0, 255]);
    assert_eq!(u.app.pixel.links[0], None, "set by hand");
    // Painted from a colour style, the sprite remembers where the colour came from.
    let link = style(&mut u, "Dusk/Ember", "#e0522f");
    u.app.pixel.colors[0] = [0xe0, 0x52, 0x2f, 255];
    u.app.pixel.links[0] = Some(link.clone());
    let p = at(&u, 3.0, 3.0);
    u.frame(vec![Event::PointerMoved(p)]);
    press(&mut u, p, PointerButton::Primary, true);
    press(&mut u, p, PointerButton::Primary, false);
    u.frame(vec![]);
    assert_eq!(pixel(&mut u, id, 3, 3).as_deref(), Some("#e0522f"));
    let doc = u.app.session.doc().unwrap();
    let sprite = store::load(&doc.get(figcraft_doc::NodeId(id)).unwrap().plugin_data).unwrap();
    assert_eq!(sprite.links.get("#e0522f"), Some(&link));
    // X swaps the links with the colours.
    key(&mut u, Key::X, false);
    assert_eq!(u.app.pixel.links[1], Some(link));
    assert_eq!(u.app.pixel.links[0], None);
}

#[test]
fn shade_steps_along_the_style_folder_of_the_primary_colour() {
    let (mut u, id) = editing();
    let dark = style(&mut u, "Ramp/1", "#202040");
    style(&mut u, "Ramp/3", "#a0a0e0");
    style(&mut u, "Ramp/2", "#6060a0");
    style(&mut u, "Other/x", "#ffffff");
    u.app.pixel.colors[0] = [0x20, 0x20, 0x40, 255];
    u.app.pixel.links[0] = Some(dark);
    let ramp = super::colors::shade_ramp(&u.app).unwrap();
    assert_eq!(ramp, vec!["#202040", "#6060a0", "#a0a0e0"], "the folder, dark to light");
    // A pixel of the middle colour steps up the folder's ramp, not the sprite's colours.
    u.app.session.execute("pixel.stroke", &json!({"id": id, "points": [[2, 2]], "color": "#6060a0"})).unwrap();
    u.app.pixel.shade = true;
    let p = at(&u, 2.0, 2.0);
    u.frame(vec![Event::PointerMoved(p)]);
    press(&mut u, p, PointerButton::Primary, true);
    press(&mut u, p, PointerButton::Primary, false);
    u.frame(vec![]);
    assert_eq!(pixel(&mut u, id, 2, 2).as_deref(), Some("#a0a0e0"));
}

#[test]
fn a_tool_colour_taken_from_a_style_follows_it_when_it_changes() {
    let (mut u, _) = editing();
    let link = style(&mut u, "Dusk/Ember", "#e0522f");
    u.app.pixel.colors[0] = [0xe0, 0x52, 0x2f, 255];
    u.app.pixel.links[0] = Some(link.clone());
    let sid = link.trim_start_matches("style:").to_string();
    u.app.session.execute("style.update", &json!({"style": sid, "value": "#3366ff"})).unwrap();
    u.frame(vec![]);
    assert_eq!(u.app.pixel.colors[0], [0x33, 0x66, 0xff, 255]);
    u.app.session.execute("style.delete", &json!({"style": sid})).unwrap();
    u.frame(vec![]);
    assert_eq!(u.app.pixel.links[0], None, "a deleted style is forgotten");
    assert_eq!(u.app.pixel.colors[0], [0x33, 0x66, 0xff, 255], "the colour stays");
}

/// Drags from `a` to `b` (screen points) with the primary button, in small steps; the cursor egui
/// was asked for while over `a` (before the press) and while dragging.
fn drag_screen(u: &mut Ui, a: Pos2, b: Pos2) -> (egui::CursorIcon, egui::CursorIcon) {
    let mut over = u.frame_output(vec![Event::PointerMoved(a)]);
    let hover = over.platform_output.cursor_icon;
    over.textures_delta.clear();
    press(u, a, PointerButton::Primary, true);
    let mut during = egui::CursorIcon::Default;
    for i in 1..=4 {
        let mut out = u.frame_output(vec![Event::PointerMoved(a + (b - a) * (i as f32 / 4.0))]);
        during = out.platform_output.cursor_icon;
        out.textures_delta.clear();
    }
    press(u, b, PointerButton::Primary, false);
    u.frame(vec![]);
    (hover, during)
}

#[test]
fn a_mirror_axis_handle_is_easy_to_grab_and_shows_a_resize_cursor() {
    let (mut u, id) = editing();
    u.app.pixel.mirror = [true, false];
    u.frame(vec![]);
    assert_eq!(u.app.pixel.axis[0], 16, "it starts in the middle (8 art pixels, doubled)");
    // The handle sits 14 points above the board's top edge on the axis: a press 10 points off its
    // centre still takes it.
    let knob = u.app.to_screen(64.0, 0.0) + egui::vec2(10.0, -14.0);
    let to = u.app.to_screen(80.0, 0.0) + egui::vec2(0.0, -14.0);
    let (hover, during) = drag_screen(&mut u, knob, to);
    assert_eq!(u.app.pixel.axis[0], 20, "moved 2 art pixels right (doubled)");
    assert_eq!(hover, egui::CursorIcon::ResizeHorizontal);
    assert_eq!(during, egui::CursorIcon::ResizeHorizontal);
    assert_eq!(pixel(&mut u, id, 8, 0), None, "dragging the axis draws nothing");
}

#[test]
fn where_both_mirror_axes_cross_a_drag_moves_both() {
    let (mut u, id) = editing();
    u.app.pixel.mirror = [true, true];
    u.frame(vec![]);
    let cross = u.app.to_screen(64.0, 64.0);
    let to = u.app.to_screen(48.0, 72.0);
    let (hover, _) = drag_screen(&mut u, cross, to);
    assert_eq!(u.app.pixel.axis, [12, 18], "2 art pixels left and 1 down (doubled)");
    assert_eq!(hover, egui::CursorIcon::Move);
    // Away from the crossing, the pencil still draws next to the axes.
    let p = at(&u, 3.0, 3.0);
    press(&mut u, p, PointerButton::Primary, true);
    press(&mut u, p, PointerButton::Primary, false);
    u.frame(vec![]);
    assert!(pixel(&mut u, id, 3, 3).is_some());
}

/// The texts painted in the next frame.
fn painted_texts(u: &mut Ui) -> Vec<String> {
    fn walk(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(t) => out.push(t.galley.text().to_string()),
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut frame = u.frame_output(vec![]);
    let mut out = Vec::new();
    for c in &frame.shapes {
        walk(&c.shape, &mut out);
    }
    frame.textures_delta.clear();
    out
}

#[test]
fn dragging_a_boards_side_in_pixel_mode_adds_art_pixels_and_the_art_stays() {
    let (mut u, id) = editing();
    u.app.session.execute("pixel.stroke", &json!({"id": id, "points": [[0, 0]], "color": "#ff0000"})).unwrap();
    u.frame(vec![]);
    let node = |u: &Ui| {
        let doc = u.app.session.doc().unwrap();
        let n = doc.node(figcraft_doc::NodeId(id)).unwrap();
        let t = doc.world_transform(n.id).as_coeffs();
        (t[4], t[5], n.width, n.height)
    };
    assert_eq!(node(&u), (0.0, 0.0, 8.0, 8.0), "the layer hugs its one pixel");
    let before = undo_labels(&u).len();
    // Just outside the board's right side (16 art pixels at scale 8), dragged 4 art pixels out.
    let from = u.app.to_screen(128.0, 64.0) + egui::vec2(4.0, 0.0);
    let to = u.app.to_screen(160.0, 64.0) + egui::vec2(4.0, 0.0);
    let (hover, _) = drag_screen(&mut u, from, to);
    assert_eq!(hover, egui::CursorIcon::ResizeHorizontal);
    let sprite: figcraft_pixel::Sprite = store::load(&u.app.session.doc().unwrap().node(figcraft_doc::NodeId(id)).unwrap().plugin_data).unwrap();
    assert_eq!((sprite.width, sprite.height), (20, 16));
    assert_eq!(node(&u), (0.0, 0.0, 8.0, 8.0), "the art and the layer stay where they were");
    assert_eq!(pixel(&mut u, id, 0, 0).as_deref(), Some("#ff0000"));
    assert_eq!(undo_labels(&u).len(), before + 1, "one undo step");
}

/// The middle of the open sprite's title, from the name label it registered (G16.8).
fn title_point(u: &Ui, id: u64) -> Option<Pos2> {
    let (_, quad) = u.app.session.tool.labels.iter().find(|(i, _)| i.0 == id)?;
    let screen: Vec<Pos2> = quad.iter().map(|p| u.app.to_screen(p.x, p.y)).collect();
    Some(egui::Rect::from_points(&screen).center())
}

/// The open sprite is titled above the board's top-left corner, like a frame: the title is a name
/// label, so pressing it selects the layer and dragging it moves the whole sprite (G16.8).
#[test]
fn the_open_sprites_title_selects_and_drags_the_layer() {
    let (mut u, id) = editing();
    u.app.session.execute("object.rename", &json!({"ids": [id], "name": "Coin"})).unwrap();
    u.frame(vec![]);
    let node = |u: &Ui| {
        let doc = u.app.session.doc().unwrap();
        let t = doc.world_transform(figcraft_doc::NodeId(id)).as_coeffs();
        (t[4], t[5])
    };
    assert_eq!(node(&u), (0.0, 0.0));
    let texts = painted_texts(&mut u);
    assert!(texts.iter().any(|t| t == "Coin"), "the sprite's name is drawn above the board: {texts:?}");
    let p = title_point(&u, id).expect("the open sprite has a name label");
    // It sits above the board's top edge, over its left part.
    let tl = u.app.to_screen(0.0, 0.0);
    assert!(p.y < tl.y, "the title is above the board: {p:?} vs {tl:?}");
    // A click on it leaves the layer selected and the sprite open.
    press(&mut u, p, PointerButton::Primary, true);
    press(&mut u, p, PointerButton::Primary, false);
    u.frame(vec![]);
    assert_eq!(u.app.session.selection(), vec![figcraft_doc::NodeId(id)]);
    assert_eq!(u.app.pixel.mode, Mode::Edit(figcraft_doc::NodeId(id)));
    assert_eq!(node(&u), (0.0, 0.0), "a click moves nothing");
    // A drag on it moves the whole sprite, and nothing is drawn on it.
    let p = title_point(&u, id).expect("the label is still there");
    drag_screen(&mut u, p, p + egui::vec2(40.0, 24.0));
    assert_eq!(node(&u), (40.0, 24.0), "the title dragged the layer");
    assert_eq!(u.app.pixel.mode, Mode::Edit(figcraft_doc::NodeId(id)), "the sprite stays open");
    assert_eq!(pixel(&mut u, id, 0, 0), None, "no pixel was painted");
}

#[test]
fn the_boards_size_in_art_pixels_shows_in_pixel_mode_only() {
    let (mut u, id) = editing();
    u.app.session.execute("select.set", &json!({"ids": [id]})).unwrap();
    u.frame(vec![]);
    let texts = painted_texts(&mut u);
    assert!(texts.iter().any(|t| t == "art px"), "W and H in art pixels while editing: {texts:?}");
    key(&mut u, Key::Escape, false);
    u.frame(vec![]);
    assert_eq!(u.app.pixel.mode, Mode::Off);
    let texts = painted_texts(&mut u);
    assert!(!texts.iter().any(|t| t == "art px"), "a layer's W and H in Design");
    assert!(texts.iter().any(|t| t.starts_with("Board: 16 × 16 art pixels")), "{texts:?}");
}

/// Opening a sprite, drawing on it and leaving keeps the edit: the art is there when it is opened
/// again, and nothing was moved (G16.8, the owner's "my edit went back to what it was").
#[test]
fn an_edit_survives_leaving_with_esc_and_opening_the_sprite_again() {
    let (mut u, id) = editing();
    // Art drawn earlier, then the sprite closed.
    u.app.session.execute("pixel.stroke", &json!({"id": id, "points": [[4, 4], [7, 4]], "color": "#00ff00"})).unwrap();
    u.frame(vec![]);
    key(&mut u, Key::Escape, false);
    u.frame(vec![]);
    assert_eq!(u.app.pixel.mode, Mode::Off);
    let placed = |u: &Ui| {
        let doc = u.app.session.doc().unwrap();
        let n = doc.node(figcraft_doc::NodeId(id)).unwrap();
        let t = doc.world_transform(n.id).as_coeffs();
        (t[4], t[5], n.width, n.height)
    };
    let before = placed(&u);
    // Opened again by double-clicking it, as the owner does.
    let on_art = u.app.to_screen(before.0 + 4.0, before.1 + 4.0);
    u.app.session.execute("select.set", &json!({"ids": [id]})).unwrap();
    u.frame(vec![]);
    for _ in 0..2 {
        press(&mut u, on_art, PointerButton::Primary, true);
        press(&mut u, on_art, PointerButton::Primary, false);
    }
    u.frame(vec![]);
    assert_eq!(u.app.pixel.mode, Mode::Edit(figcraft_doc::NodeId(id)), "it opens again");
    assert_eq!(pixel(&mut u, id, 4, 4).as_deref(), Some("#00ff00"), "the art drawn before is still there");
    // Draw more, leave with Esc, open it again: the new art is there too.
    let p = at_board(&u, id, 10.0, 10.0);
    u.frame(vec![Event::PointerMoved(p)]);
    press(&mut u, p, PointerButton::Primary, true);
    press(&mut u, p, PointerButton::Primary, false);
    u.frame(vec![]);
    assert_eq!(pixel(&mut u, id, 10, 10).as_deref(), Some("#1b1d29"));
    key(&mut u, Key::Escape, false);
    u.frame(vec![]);
    assert_eq!(pixel(&mut u, id, 10, 10).as_deref(), Some("#1b1d29"), "leaving keeps the edit");
    assert_eq!(pixel(&mut u, id, 4, 4).as_deref(), Some("#00ff00"));
    super::enter(&mut u.app, figcraft_doc::NodeId(id));
    u.frame(vec![]);
    assert_eq!(pixel(&mut u, id, 10, 10).as_deref(), Some("#1b1d29"), "and it is there when the sprite is opened again");
}

/// Undo after an edit takes back that edit and nothing else: the art before it comes back whole
/// and the layer is where it was (G16.8).
#[test]
fn undo_after_an_edit_takes_back_only_that_edit() {
    let (mut u, id) = editing();
    u.app.session.execute("pixel.stroke", &json!({"id": id, "points": [[4, 4], [7, 4]], "color": "#00ff00"})).unwrap();
    u.frame(vec![]);
    let placed = |u: &Ui| {
        let doc = u.app.session.doc().unwrap();
        let n = doc.node(figcraft_doc::NodeId(id)).unwrap();
        let t = doc.world_transform(n.id).as_coeffs();
        (t[4], t[5], n.width, n.height)
    };
    let before = placed(&u);
    let steps = undo_labels(&u).len();
    let p = at_board(&u, id, 10.0, 10.0);
    u.frame(vec![Event::PointerMoved(p)]);
    press(&mut u, p, PointerButton::Primary, true);
    press(&mut u, p, PointerButton::Primary, false);
    u.frame(vec![]);
    assert_eq!(undo_labels(&u).len(), steps + 1, "one stroke, one undo step");
    u.app.run("edit.undo", json!({}));
    u.frame(vec![]);
    assert_eq!(pixel(&mut u, id, 10, 10), None, "the stroke is gone");
    assert_eq!(pixel(&mut u, id, 4, 4).as_deref(), Some("#00ff00"), "the art before it is back");
    assert_eq!(pixel(&mut u, id, 7, 4).as_deref(), Some("#00ff00"));
    assert_eq!(placed(&u), before, "the layer is where it was");
    assert_eq!(undo_labels(&u).len(), steps, "one undo was enough");
}

/// A sprite inside an auto layout stays in it, in its place, across opening it, drawing and
/// leaving: it shows its whole board, so nothing jumps (G16.8).
#[test]
fn a_sprite_in_an_auto_layout_keeps_its_place_across_opening_drawing_and_leaving() {
    let mut s = Session::new();
    let row = s.execute("frame.create", &json!({"x": 0, "y": 0, "width": 400, "height": 200})).unwrap()["id"].as_u64().unwrap();
    s.execute("node.set", &json!({"ids": [row], "props": {"layout": "horizontal", "padding": [10, 10, 10, 10], "gap": 8}})).unwrap();
    let id = s.execute("pixel.create", &json!({"parent": row, "width": 16, "height": 16, "scale": 8})).unwrap()["id"].as_u64().unwrap();
    s.execute("pixel.shape", &json!({"id": id, "kind": "rect", "from": [4, 4], "to": [11, 11], "filled": true, "color": "#ff0000"})).unwrap();
    let mut u = Ui::new(s);
    for _ in 0..3 {
        u.frame(vec![]);
    }
    let placed = |u: &Ui| {
        let doc = u.app.session.doc().unwrap();
        let n = doc.node(figcraft_doc::NodeId(id)).unwrap();
        let t = doc.world_transform(n.id).as_coeffs();
        (t[4], t[5], n.width, n.height, n.parent.map(|p| p.0))
    };
    let before = placed(&u);
    assert_eq!(before, (10.0, 10.0, 128.0, 128.0, Some(row)), "its slot in the row is its whole board");
    u.app.run("pixel.mode", json!({"id": id}));
    u.frame(vec![]);
    u.frame(vec![]);
    assert_eq!(placed(&u), before, "opening it moves nothing");
    // Draw further up and left than the art already there: that used to shift everything.
    let p = at_board(&u, id, 0.0, 0.0);
    u.frame(vec![Event::PointerMoved(p)]);
    press(&mut u, p, PointerButton::Primary, true);
    press(&mut u, p, PointerButton::Primary, false);
    u.frame(vec![]);
    assert_eq!(pixel(&mut u, id, 0, 0).as_deref(), Some("#1b1d29"));
    assert_eq!(placed(&u), before, "drawing moves nothing");
    key(&mut u, Key::Escape, false);
    u.frame(vec![]);
    assert_eq!(placed(&u), before, "leaving moves nothing, and it is still in the auto layout");
    assert_eq!(pixel(&mut u, id, 4, 4).as_deref(), Some("#ff0000"), "the art it had is untouched");
}

/// The brush shape sits where the brush size is set, as in Aseprite (G16.8): two cells joined to
/// the size field, square and round, the one in hand lit. The size keys still work.
#[test]
fn the_brush_shape_sits_with_the_brush_size_and_can_be_picked() {
    use figcraft_pixel::paint::BrushShape;
    let (mut u, _) = editing();
    assert_eq!(u.app.pixel.tool, Tool::Pencil);
    assert_eq!(u.app.pixel.brush.shape, BrushShape::Square, "it starts square");
    let cells = super::pill::shape_cells(&u.app).expect("the pencil has a brush control");
    let [square, round] = cells;
    assert!(round.min.x > square.min.x && (round.min.x - square.max.x).abs() < 1.0, "the two cells sit side by side: {cells:?}");
    // Picking the round brush.
    let p = round.center();
    press(&mut u, p, PointerButton::Primary, true);
    press(&mut u, p, PointerButton::Primary, false);
    u.frame(vec![]);
    assert_eq!(u.app.pixel.brush.shape, BrushShape::Circle);
    // Clicking the one in hand again leaves it alone.
    press(&mut u, p, PointerButton::Primary, true);
    press(&mut u, p, PointerButton::Primary, false);
    u.frame(vec![]);
    assert_eq!(u.app.pixel.brush.shape, BrushShape::Circle);
    // And back to the square.
    let p = square.center();
    press(&mut u, p, PointerButton::Primary, true);
    press(&mut u, p, PointerButton::Primary, false);
    u.frame(vec![]);
    assert_eq!(u.app.pixel.brush.shape, BrushShape::Square);
    // The size keys still size the brush, and the shape is kept.
    key(&mut u, Key::CloseBracket, false);
    key(&mut u, Key::CloseBracket, false);
    assert_eq!((u.app.pixel.brush.size, u.app.pixel.brush.shape), (3, BrushShape::Square));
    // The eyedropper has no brush, so no shape cells.
    key(&mut u, Key::I, false);
    u.frame(vec![]);
    assert!(super::pill::shape_cells(&u.app).is_none());
}

/// The sprite's background can be turned off next to the grid (G16.8): the checkerboard goes, so
/// the canvas shows through the empty pixels. The art itself is not touched.
#[test]
fn the_sprite_background_can_be_turned_off_in_the_pill() {
    let (mut u, id) = editing();
    u.app.run("pixel.stroke", json!({"id": id, "points": [[3, 3]], "color": "#ff0000"}));
    u.frame(vec![]);
    let before = store::load(&u.app.session.doc().unwrap().node(figcraft_doc::NodeId(id)).unwrap().plugin_data);
    let (cell, on) = super::pill::background_cell(&u.app).expect("the background toggle is in the pill");
    assert!(on, "the background is on to start with");
    let p = cell.center();
    press(&mut u, p, PointerButton::Primary, true);
    press(&mut u, p, PointerButton::Primary, false);
    u.frame(vec![]);
    assert_eq!(super::pill::background_cell(&u.app).map(|(_, on)| on), Some(false), "clicking it turns the background off");
    // Only how the board is shown: the sprite and its pixels are the same.
    let after = store::load(&u.app.session.doc().unwrap().node(figcraft_doc::NodeId(id)).unwrap().plugin_data);
    assert_eq!(format!("{before:?}"), format!("{after:?}"), "the sprite itself is untouched");
    assert_eq!(pixel(&mut u, id, 3, 3).as_deref(), Some("#ff0000"));
    // Drawing goes on working with it off, and clicking again brings it back.
    let q = at_board(&u, id, 5.0, 5.0);
    press(&mut u, q, PointerButton::Primary, true);
    press(&mut u, q, PointerButton::Primary, false);
    u.frame(vec![]);
    assert!(pixel(&mut u, id, 5, 5).is_some(), "the pencil still paints");
    press(&mut u, p, PointerButton::Primary, true);
    press(&mut u, p, PointerButton::Primary, false);
    u.frame(vec![]);
    assert_eq!(super::pill::background_cell(&u.app).map(|(_, on)| on), Some(true));
}

/// A vector copied on the canvas and pasted while a sprite is open comes in as pixels (G16.8), at
/// its own size in art pixels, ready to be edited pixel by pixel. Pixels copied afterwards win
/// again.
#[test]
fn a_copied_vector_pastes_into_the_sprite_as_pixels() {
    let (mut u, id) = editing();
    // A 32 × 32 green square on the page, copied. The sprite is 16 × 16 at scale 8.
    let rect = u.app.session.execute("shape.rectangle", &json!({"x": 400, "y": 0, "width": 32, "height": 32})).unwrap()["id"].as_u64().unwrap();
    u.app.session.execute("node.set", &json!({"ids": [rect], "props": {"fill": "#00ff00"}})).unwrap();
    u.app.session.execute("edit.copy", &json!({"ids": [rect]})).unwrap();
    // Making the rectangle selected it, which left Pixel mode: the sprite is opened again.
    u.app.run("pixel.mode", json!({"id": id}));
    for _ in 0..2 {
        u.frame(vec![]);
    }
    assert_eq!(u.app.pixel.mode, Mode::Edit(figcraft_doc::NodeId(id)));
    assert!(u.app.pixel.clipboard.is_none(), "copying layers is what Paste takes now");
    let before = undo_labels(&u).len();
    let v = Event::Key { key: Key::V, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND };
    u.frame(vec![v]);
    assert!(super::floating::active(&u.app), "it floats until it lands");
    key(&mut u, Key::Enter, false);
    assert_eq!(undo_labels(&u).len(), before + 1, "one undo step");
    assert_eq!(pixel(&mut u, id, 0, 0).as_deref(), Some("#00ff00"), "32 page units at scale 8: 4 art pixels");
    assert_eq!(pixel(&mut u, id, 3, 3).as_deref(), Some("#00ff00"));
    assert_eq!(pixel(&mut u, id, 4, 4), None);
    assert_eq!(u.app.pixel.tool, Tool::Move, "the paste is ready to move");
    assert!(u.app.session.doc().unwrap().node(figcraft_doc::NodeId(rect)).is_some(), "the vector itself stays on the page");
    // Pixels copied after that are what Paste takes again.
    u.app.pixel.tool = Tool::Pencil;
    u.app.session.execute("pixel.select", &json!({"id": id, "kind": "rect", "from": [0, 0], "to": [0, 0]})).unwrap();
    u.frame(vec![]);
    u.frame(vec![Event::Copy]);
    assert!(u.app.pixel.clipboard.is_some());
    // And copying the same vector once more wins again (it counts as a new copy).
    u.app.session.execute("edit.copy", &json!({"ids": [rect]})).unwrap();
    u.frame(vec![]);
    assert!(u.app.pixel.clipboard.is_none(), "the newest copy is what Paste takes");
}

/// The eyedropper picks from anywhere on the canvas (G16.8), not only inside the board: off the
/// board it takes the colour the page shows there, and on an empty art pixel it takes what is drawn
/// under the sprite.
#[test]
fn the_eyedropper_picks_colours_from_the_whole_canvas() {
    let (mut u, id) = editing();
    // A blue square away from the sprite, and a green one under it.
    let away = u.app.session.execute("shape.rectangle", &json!({"x": 400, "y": 40, "width": 60, "height": 60})).unwrap()["id"].as_u64().unwrap();
    u.app.session.execute("node.set", &json!({"ids": [away], "props": {"fill": "#0000ff"}})).unwrap();
    let under = u.app.session.execute("shape.rectangle", &json!({"x": 0, "y": 0, "width": 128, "height": 128})).unwrap()["id"].as_u64().unwrap();
    u.app.session.execute("node.set", &json!({"ids": [under], "props": {"fill": "#00ff00"}})).unwrap();
    u.app.session.execute("arrange.back", &json!({"ids": [under]})).unwrap();
    u.app.run("pixel.mode", json!({"id": id}));
    for _ in 0..2 {
        u.frame(vec![]);
    }
    key(&mut u, Key::I, false);
    assert_eq!(u.app.pixel.tool, Tool::Eyedropper);
    // Off the board: the blue square.
    let p = u.app.to_screen(430.0, 70.0);
    press(&mut u, p, PointerButton::Primary, true);
    press(&mut u, p, PointerButton::Primary, false);
    u.frame(vec![]);
    assert_eq!(u.app.pixel.colors[0], [0x00, 0x00, 0xff, 255], "a layer away from the sprite");
    // On the board, over an art pixel nothing is painted on: the green square under it.
    let q = at_board(&u, id, 8.0, 8.0);
    press(&mut u, q, PointerButton::Primary, true);
    press(&mut u, q, PointerButton::Primary, false);
    u.frame(vec![]);
    assert_eq!(u.app.pixel.colors[0], [0x00, 0xff, 0x00, 255], "what is under the sprite");
    // A painted art pixel still gives its own colour.
    u.app.session.execute("pixel.stroke", &json!({"id": id, "points": [[2, 2]], "color": "#ff00ff"})).unwrap();
    u.frame(vec![]);
    let r = at_board(&u, id, 2.0, 2.0);
    press(&mut u, r, PointerButton::Primary, true);
    press(&mut u, r, PointerButton::Primary, false);
    u.frame(vec![]);
    assert_eq!(u.app.pixel.colors[0], [0xff, 0x00, 0xff, 255], "the sprite's own pixel");
}

/// The colour picker's own eyedropper works over a sprite too (G16.8): Pixel mode lets that press
/// through to the canvas tools, which sample the page wherever it is clicked.
#[test]
fn the_pickers_eyedropper_samples_the_canvas_while_a_sprite_is_open() {
    let (mut u, id) = editing();
    let away = u.app.session.execute("shape.rectangle", &json!({"x": 400, "y": 40, "width": 60, "height": 60})).unwrap()["id"].as_u64().unwrap();
    u.app.session.execute("node.set", &json!({"ids": [away], "props": {"fill": "#0000ff"}})).unwrap();
    u.app.run("pixel.mode", json!({"id": id}));
    for _ in 0..2 {
        u.frame(vec![]);
    }
    // The picker open on the first drawing colour, its eyedropper armed.
    u.app.ui.picker = Some(crate::colorpicker::PickerTarget::Pixel { which: 0 });
    u.app.run("edit.pickColor", json!({"apply": false}));
    u.frame(vec![]);
    assert!(u.app.session.tool.pick_only, "the picker armed the eyedropper");
    let p = u.app.to_screen(430.0, 70.0);
    press(&mut u, p, PointerButton::Primary, true);
    press(&mut u, p, PointerButton::Primary, false);
    for _ in 0..2 {
        u.frame(vec![]);
    }
    assert_eq!(u.app.pixel.colors[0], [0x00, 0x00, 0xff, 255], "the sample became the drawing colour");
    assert_eq!(u.app.pixel.mode, Mode::Edit(figcraft_doc::NodeId(id)), "and the sprite is still open");
}

/// G16.8: while a sprite is edited the Fill section is the two drawing colours (not "image"), and
/// the colours of the art are "Selected colors", between Fill and Stroke. Closed, the layer's own
/// Fill is back.
#[test]
fn the_fill_section_shows_the_drawing_colours_while_a_sprite_is_edited() {
    let (mut u, id) = editing();
    u.app.session.execute("pixel.stroke", &json!({"id": id, "points": [[1, 1]], "color": "#ff0000"})).unwrap();
    u.app.session.execute("select.set", &json!({"ids": [id]})).unwrap();
    u.frame(vec![]);
    let texts = painted_texts(&mut u);
    let at = |needle: &str| texts.iter().position(|t| t == needle);
    assert!(at("Fill").is_some(), "the Fill section is there: {texts:?}");
    assert!(!texts.iter().any(|t| t == "Image"), "not the image fill of the layer: {texts:?}");
    let first = crate::game::pixel::colors::fill_swatches(&u.app).expect("the two colours are drawn");
    assert_eq!(first.len(), 2, "the primary and the secondary");
    // The hex of the primary colour is written beside its swatch.
    let hex = figcraft_pixel::canvas::to_hex(u.app.pixel.colors[0]).to_uppercase();
    assert!(texts.contains(&hex), "the primary colour is named: {hex} in {texts:?}");
    // Selected colors sits between Fill and Stroke.
    let (fill, selected, stroke) = (at("Fill"), at("Selected colors"), at("Stroke"));
    assert!(selected.is_some(), "the art's colours are listed: {texts:?}");
    assert!(fill < selected && selected < stroke, "Fill {fill:?}, Selected colors {selected:?}, Stroke {stroke:?}");
    // A click on the primary swatch opens the standard picker on it (styles and variables there).
    press(&mut u, first[0].center(), PointerButton::Primary, true);
    press(&mut u, first[0].center(), PointerButton::Primary, false);
    u.frame(vec![]);
    assert_eq!(u.app.ui.picker, Some(crate::colorpicker::PickerTarget::Pixel { which: 0 }));
    // Leaving brings the layer's own Fill back.
    crate::colorpicker::close(&mut u.app);
    key(&mut u, Key::Escape, false);
    u.frame(vec![]);
    assert_eq!(u.app.pixel.mode, Mode::Off);
    let texts = painted_texts(&mut u);
    assert!(crate::game::pixel::colors::fill_swatches(&u.app).is_none());
    assert!(texts.iter().any(|t| t == "Image"), "the image fill again: {texts:?}");
}

/// A sprite that is not open yet: one 16×16 pixel layer selected, Pixel mode off, and the screen
/// point on its art where a double-click opens it.
fn closed() -> (Ui, u64, Pos2) {
    let mut s = Session::new();
    let id = s.execute("pixel.create", &json!({"x": 0, "y": 0, "width": 16, "height": 16, "scale": 8})).unwrap()["id"].as_u64().unwrap();
    s.execute("pixel.stroke", &json!({"id": id, "points": [[4, 4], [7, 4]], "color": "#00ff00"})).unwrap();
    s.execute("select.set", &json!({"ids": [id]})).unwrap();
    let mut u = Ui::new(s);
    for _ in 0..3 {
        u.frame(vec![]);
    }
    // The layer hugs its art (a row of four pixels at 4,4), so aim at the art itself.
    let on_art = u.app.to_screen(36.0, 36.0);
    (u, id, on_art)
}

/// Double-clicks `p` the way a person does: two presses and two releases, each in its own frame.
fn double_click(u: &mut Ui, p: Pos2) {
    for _ in 0..2 {
        press(u, p, PointerButton::Primary, true);
        press(u, p, PointerButton::Primary, false);
    }
    u.frame(vec![]);
}

/// A point over a panel (the right-hand Design panel), off the canvas.
fn over_a_panel(u: &Ui) -> Pos2 {
    let r = u.app.canvas.rect;
    Pos2::new(r.max.x + 40.0, r.center().y)
}

/// Opening a sprite with a double-click must not leave the canvas's own press (the Move tool's
/// drag the second click started) open: it would swallow the strokes' undo steps, revert the art
/// when the pointer later crossed into a panel, and drag the layer to wherever the pointer was
/// pressed (G16.9, the owner's "volta como se desse Ctrl+Z" and "a arte vai para onde está a cor").
#[test]
fn opening_a_sprite_by_double_click_leaves_no_canvas_drag_open() {
    let (mut u, id, on_art) = closed();
    double_click(&mut u, on_art);
    assert_eq!(u.app.pixel.mode, Mode::Edit(figcraft_doc::NodeId(id)), "it opens");
    assert!(u.app.session.ds().unwrap().interaction.is_none(), "no gesture is left open in the document");
    assert!(!u.app.canvas.dragging, "the canvas is not waiting for a release");
}

/// One pencil click on art pixel (`x`, `y`) of the open sprite.
fn dot(u: &mut Ui, id: u64, x: f64, y: f64) {
    let p = at_board(u, id, x, y);
    u.frame(vec![Event::PointerMoved(p)]);
    press(u, p, PointerButton::Primary, true);
    press(u, p, PointerButton::Primary, false);
    u.frame(vec![]);
}

/// The layer's place and size on the page.
fn placed_of(u: &Ui, id: u64) -> (f64, f64, f64, f64) {
    let doc = u.app.session.doc().unwrap();
    let n = doc.node(figcraft_doc::NodeId(id)).unwrap();
    let t = doc.world_transform(n.id).as_coeffs();
    (t[4], t[5], n.width, n.height)
}

/// Ctrl+Z after opening by double-click takes back the stroke, one step each (G16.9). The stale
/// canvas drag recorded no step, so undo walked out into the canvas edits made before.
#[test]
fn strokes_made_after_a_double_click_open_are_each_one_undo_step() {
    let (mut u, id, on_art) = closed();
    double_click(&mut u, on_art);
    let steps = undo_labels(&u).len();
    dot(&mut u, id, 10.0, 10.0);
    dot(&mut u, id, 12.0, 10.0);
    assert_eq!(undo_labels(&u).len(), steps + 2, "two strokes, two undo steps");
    u.app.run("edit.undo", json!({}));
    u.frame(vec![]);
    assert_eq!(pixel(&mut u, id, 12, 10), None, "the last stroke is gone");
    assert_eq!(pixel(&mut u, id, 10, 10).as_deref(), Some("#1b1d29"), "the one before stays");
    assert_eq!(pixel(&mut u, id, 4, 4).as_deref(), Some("#00ff00"), "and the art from before opening");
}

/// The art must not vanish when the pointer later crosses into a panel (G16.9, "volta como se eu
/// desse Ctrl+Z"): the stale drag's release, sent there, used to cancel it and restore the snapshot.
#[test]
fn moving_the_pointer_into_a_panel_after_a_double_click_open_keeps_the_art() {
    let (mut u, id, on_art) = closed();
    double_click(&mut u, on_art);
    dot(&mut u, id, 10.0, 10.0);
    let panel = over_a_panel(&u);
    u.frame(vec![Event::PointerMoved(panel)]);
    u.frame(vec![Event::PointerMoved(panel + egui::vec2(0.0, 30.0))]);
    u.frame(vec![]);
    assert_eq!(pixel(&mut u, id, 10, 10).as_deref(), Some("#1b1d29"), "the stroke is still there");
    assert_eq!(u.app.pixel.mode, Mode::Edit(figcraft_doc::NodeId(id)));
}

/// A press on something floating over the canvas (the colour picker, the pill) must not drag the
/// layer after a double-click open (G16.9, "a arte vai para onde está a cor").
#[test]
fn pressing_on_the_picker_after_a_double_click_open_does_not_move_the_sprite() {
    let (mut u, id, on_art) = closed();
    double_click(&mut u, on_art);
    dot(&mut u, id, 10.0, 10.0);
    let before = placed_of(&u, id);
    u.app.open_picker(crate::colorpicker::PickerTarget::Pixel { which: 0 }, None);
    for _ in 0..3 {
        u.frame(vec![]);
    }
    // A point on the canvas that something floating covers.
    let r = u.app.canvas.rect;
    let mut found = None;
    let mut y = r.min.y + 4.0;
    while y < r.max.y && found.is_none() {
        let mut x = r.min.x + 4.0;
        while x < r.max.x && found.is_none() {
            let p = Pos2::new(x, y);
            if u.ctx.layer_id_at(p).is_some_and(|l| l.order != egui::Order::Background) {
                found = Some(p);
            }
            x += 12.0;
        }
        y += 12.0;
    }
    let p = found.expect("the picker floats over the canvas");
    u.frame(vec![Event::PointerMoved(p)]);
    press(&mut u, p, PointerButton::Primary, true);
    u.frame(vec![Event::PointerMoved(p + egui::vec2(20.0, 20.0))]);
    u.frame(vec![Event::PointerMoved(p + egui::vec2(40.0, 30.0))]);
    press(&mut u, p + egui::vec2(40.0, 30.0), PointerButton::Primary, false);
    u.frame(vec![]);
    assert_eq!(placed_of(&u, id), before, "the layer did not move");
    assert_eq!(pixel(&mut u, id, 10, 10).as_deref(), Some("#1b1d29"), "the stroke is still there");
}

/// Whatever left a gesture of the canvas tools open, a stroke still records its own undo step.
#[test]
fn a_stroke_closes_a_gesture_left_open_and_records_its_own_step() {
    let (mut u, id) = editing();
    let steps = undo_labels(&u).len();
    u.app.session.begin_interaction("Move").unwrap();
    dot(&mut u, id, 5.0, 5.0);
    assert!(u.app.session.ds().unwrap().interaction.is_none());
    assert_eq!(undo_labels(&u).len(), steps + 1, "the stroke is one undo step");
    assert_eq!(pixel(&mut u, id, 5, 5).as_deref(), Some("#1b1d29"));
}

/// Ctrl+Z (or Cmd+Z) as a key press, with the modifier held.
fn undo_key(u: &mut Ui) {
    let m = Modifiers { command: true, ctrl: true, ..Modifiers::NONE };
    u.frame(vec![Event::Key { key: Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: m }]);
    u.frame(vec![Event::Key { key: Key::Z, physical_key: None, pressed: false, repeat: false, modifiers: m }]);
}

/// A sprite with canvas edits made before it is opened: a rectangle moved and another made.
fn with_canvas_edits() -> (Ui, u64, Pos2, u64) {
    let (mut u, id, on_art) = closed();
    let r = u.app.session.execute("shape.rectangle", &json!({"x": 400, "y": 40, "width": 60, "height": 60})).unwrap()["id"].as_u64().unwrap();
    u.app.session.execute("select.set", &json!({"ids": [id]})).unwrap();
    u.frame(vec![]);
    (u, id, on_art, r)
}

/// Ctrl+Z in a sprite takes back the strokes and stops at the door (G16.9, the owner's "Ctrl+Z
/// walks out into what I did on the canvas"): at the floor it does nothing, tells why, and never
/// leaves Pixel mode or undoes canvas edits made before the sprite was opened.
#[test]
fn undo_in_a_sprite_stops_at_the_strokes_and_never_walks_out_into_canvas_edits() {
    let (mut u, id, on_art, rect) = with_canvas_edits();
    double_click(&mut u, on_art);
    let at_entry = undo_labels(&u).len();
    dot(&mut u, id, 10.0, 10.0);
    dot(&mut u, id, 12.0, 10.0);
    undo_key(&mut u);
    assert_eq!(pixel(&mut u, id, 12, 10), None, "the last stroke is gone");
    assert_eq!(pixel(&mut u, id, 10, 10).as_deref(), Some("#1b1d29"));
    undo_key(&mut u);
    assert_eq!(pixel(&mut u, id, 10, 10), None, "and the one before");
    assert_eq!(undo_labels(&u).len(), at_entry);
    // At the door: nothing more is undone, the sprite stays open, and he is told.
    let canvas_art = pixel(&mut u, id, 4, 4);
    undo_key(&mut u);
    undo_key(&mut u);
    assert_eq!(undo_labels(&u).len(), at_entry, "no canvas step was undone");
    assert_eq!(u.app.pixel.mode, Mode::Edit(figcraft_doc::NodeId(id)), "still in Pixel mode");
    assert!(u.app.session.doc().unwrap().node(figcraft_doc::NodeId(rect)).is_some(), "the rectangle made before is still there");
    assert_eq!(pixel(&mut u, id, 4, 4), canvas_art, "the art from before is untouched");
    assert!(u.app.ui.toast.as_ref().is_some_and(|(t, _)| t.contains("Nothing more to undo in this sprite")), "he is told why");
}

/// Esc, look, open it again with nothing else done: Ctrl+Z still takes the strokes back.
#[test]
fn undo_still_works_after_leaving_and_reopening_the_same_sprite() {
    let (mut u, id, on_art, _) = with_canvas_edits();
    double_click(&mut u, on_art);
    dot(&mut u, id, 10.0, 10.0);
    key(&mut u, Key::Escape, false);
    u.frame(vec![]);
    assert_eq!(u.app.pixel.mode, Mode::Off);
    super::enter(&mut u.app, figcraft_doc::NodeId(id));
    u.frame(vec![]);
    undo_key(&mut u);
    assert_eq!(pixel(&mut u, id, 10, 10), None, "the stroke made before leaving is taken back");
}

/// Leaving takes nothing away: the same document, the same undo steps.
#[test]
fn leaving_pixel_mode_changes_nothing_in_the_document() {
    let (mut u, id) = editing();
    dot(&mut u, id, 3.0, 3.0);
    let (doc, depth) = (u.app.session.ds().unwrap().doc.clone(), u.app.session.undo_depth());
    key(&mut u, Key::Escape, false);
    u.frame(vec![]);
    assert_eq!(u.app.pixel.mode, Mode::Off);
    assert!(std::sync::Arc::ptr_eq(&doc, &u.app.session.ds().unwrap().doc), "the very same document");
    assert_eq!(u.app.session.undo_depth(), depth);
}

/// The owner's two reports end to end (G16.9): open the sprite by double-click, draw, change the
/// colour in the picker, press Esc and move the mouse on. The art stays, the layer stays put, and
/// Ctrl+Z takes back only the stroke.
#[test]
fn double_click_draw_pick_a_colour_press_esc_and_move_on_keeps_the_art_in_place() {
    let (mut u, id, on_art) = closed();
    double_click(&mut u, on_art);
    assert!(u.app.session.ds().unwrap().interaction.is_none() && !u.app.canvas.dragging);
    let steps = undo_labels(&u).len();
    dot(&mut u, id, 10.0, 10.0);
    let placed = placed_of(&u, id);
    // The colour picker opens and the pointer works inside it.
    u.app.open_picker(crate::colorpicker::PickerTarget::Pixel { which: 0 }, None);
    for _ in 0..3 {
        u.frame(vec![]);
    }
    let inside = u.app.canvas.rect.center();
    u.frame(vec![Event::PointerMoved(inside)]);
    press(&mut u, inside, PointerButton::Primary, true);
    u.frame(vec![Event::PointerMoved(inside + egui::vec2(25.0, 15.0))]);
    press(&mut u, inside + egui::vec2(25.0, 15.0), PointerButton::Primary, false);
    // Esc closes the picker, then the pointer goes on to a panel.
    key(&mut u, Key::Escape, false);
    let panel = over_a_panel(&u);
    u.frame(vec![Event::PointerMoved(panel)]);
    u.frame(vec![Event::PointerMoved(panel + egui::vec2(0.0, 40.0))]);
    u.frame(vec![]);
    assert_eq!(pixel(&mut u, id, 10, 10).as_deref(), Some("#1b1d29"), "the stroke is still there");
    assert_eq!(placed_of(&u, id), placed, "the layer did not move");
    assert_eq!(undo_labels(&u).len(), steps + 1);
    // Esc left Pixel mode (nothing else was open): opening the sprite again keeps its floor.
    assert_eq!(u.app.pixel.mode, Mode::Off);
    super::enter(&mut u.app, figcraft_doc::NodeId(id));
    u.frame(vec![]);
    undo_key(&mut u);
    assert_eq!(pixel(&mut u, id, 10, 10), None, "Ctrl+Z took back the stroke");
    assert_eq!(pixel(&mut u, id, 4, 4).as_deref(), Some("#00ff00"), "and only that");
}

/// One wheel notch (a line) at `p`, with `modifiers` held.
fn wheel(u: &mut Ui, p: Pos2, lines: f32, modifiers: Modifiers) {
    u.frame_with(
        vec![
            Event::PointerMoved(p),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: egui::vec2(0.0, lines),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers,
            },
        ],
        modifiers,
    );
}

/// Alt + scroll sizes the brush (G16.9): one notch up is one size bigger, down one smaller, the
/// view neither zooms nor scrolls, and the brush footprint (not the eyedropper's) stays shown
/// while Alt is held.
#[test]
fn alt_and_the_scroll_wheel_size_the_brush_without_moving_the_view() {
    let (mut u, _) = editing();
    let p = at(&u, 8.0, 8.0);
    u.frame(vec![Event::PointerMoved(p)]);
    let view = |u: &Ui| {
        let v = &u.app.session.ds().unwrap().view;
        (v.zoom, v.cx, v.cy)
    };
    let before = view(&u);
    assert_eq!(u.app.pixel.brush.size, 1);
    let alt = Modifiers { alt: true, ..Modifiers::NONE };
    wheel(&mut u, p, 1.0, alt);
    assert_eq!(u.app.pixel.brush.size, 2, "a notch up grows the brush");
    wheel(&mut u, p, 3.0, alt);
    assert_eq!(u.app.pixel.brush.size, 5);
    wheel(&mut u, p, -2.0, alt);
    assert_eq!(u.app.pixel.brush.size, 3, "down shrinks it");
    wheel(&mut u, p, -9.0, alt);
    assert_eq!(u.app.pixel.brush.size, 1, "never below one");
    wheel(&mut u, p, 100.0, alt);
    assert_eq!(u.app.pixel.brush.size, figcraft_pixel::Brush::MAX_SIZE, "never above the largest brush");
    for _ in 0..4 {
        u.frame_with(vec![], alt);
    }
    assert_eq!(view(&u), before, "the view did not zoom or scroll");
    // Alt still held: the footprint of the brush shows, not the eyedropper's.
    assert!(u.app.pixel.alt_sizing);
    u.frame(vec![]);
    assert!(!u.app.pixel.alt_sizing, "letting go of Alt gives the eyedropper preview back");
    // Without Alt the wheel is the canvas's own again.
    wheel(&mut u, p, 1.0, Modifiers::NONE);
    assert_eq!(u.app.pixel.brush.size, figcraft_pixel::Brush::MAX_SIZE, "no Alt, no brush change");
}

/// Pixel mode off: Alt + scroll is not ours.
#[test]
fn alt_scroll_does_nothing_to_the_brush_outside_pixel_mode() {
    let (mut u, id) = editing();
    u.app.run("pixel.mode", json!({"id": id, "on": false}));
    u.frame(vec![]);
    assert_eq!(u.app.pixel.mode, Mode::Off);
    let p = at(&u, 8.0, 8.0);
    wheel(&mut u, p, 3.0, Modifiers { alt: true, ..Modifiers::NONE });
    assert_eq!(u.app.pixel.brush.size, 1);
}

/// The pointer egui was asked for this frame with the pointer at `p`.
fn cursor_at(u: &mut Ui, p: Pos2) -> egui::CursorIcon {
    let mut out = u.frame_output(vec![Event::PointerMoved(p)]);
    let icon = out.platform_output.cursor_icon;
    out.textures_delta.clear();
    icon
}

/// In Pixel mode the pointer is never whatever the canvas last showed (G16.9: it kept a text I-beam
/// or a resize arrow). Over the board every tool gets egui's plain crosshair (a system cursor, so it
/// is the same in the browser); off the board it is the normal arrow, except the eyedropper, which
/// picks anywhere on the page.
#[test]
fn the_pointer_in_pixel_mode_is_a_plain_crosshair_not_whatever_the_canvas_showed_last() {
    let (mut u, _) = editing();
    // The canvas's tools last said "text": a stale cursor the editor must not show.
    u.app.session.tool.overlay.cursor = figcraft_engine::tools::Cursor::Text;
    let on_board = at(&u, 8.0, 8.0);
    let off = u.app.to_screen(300.0, 300.0);
    for tool in
        [Tool::Pencil, Tool::Eraser, Tool::Bucket, Tool::Eyedropper, Tool::Replace, Tool::Line, Tool::Marquee, Tool::Lasso, Tool::Wand, Tool::Move]
    {
        u.app.pixel.tool = tool;
        assert_eq!(cursor_at(&mut u, on_board), egui::CursorIcon::Crosshair, "{tool:?} over the board");
        let expected = if tool == Tool::Eyedropper { egui::CursorIcon::Crosshair } else { egui::CursorIcon::Default };
        assert_eq!(cursor_at(&mut u, off), expected, "{tool:?} off the board");
    }
}

/// A new sprite is dragged out with a crosshair.
#[test]
fn dragging_out_a_new_sprite_shows_a_crosshair() {
    let mut u = Ui::new(Session::new());
    for _ in 0..3 {
        u.frame(vec![]);
    }
    super::enter_from_switcher(&mut u.app);
    u.frame(vec![]);
    assert_eq!(u.app.pixel.mode, Mode::New);
    let p = u.app.to_screen(100.0, 100.0);
    assert_eq!(cursor_at(&mut u, p), egui::CursorIcon::Crosshair);
}

/// The colours of art pixel (`x`, `y`) as the engine reports them.
fn art(u: &mut Ui, id: u64, x: i64, y: i64) -> Option<String> {
    pixel(u, id, x, y).map(|c| c.to_lowercase())
}

fn paint_of(hex: &str) -> figcraft_color::Paint {
    let c = figcraft_color::Color::from_hex(hex).unwrap();
    figcraft_color::Paint::solid(c)
}

/// A sprite with green pixels and one red one, selected, and the swap of green open in the picker.
fn swapping_green() -> (Ui, u64) {
    let (mut u, id, _) = closed();
    u.app.session.execute("pixel.stroke", &json!({"id": id, "points": [[12, 12]], "color": "#ff0000"})).unwrap();
    u.frame(vec![]);
    super::colors::open_swap(&mut u.app, [0x00, 0xff, 0x00, 255], vec![figcraft_doc::NodeId(id)]);
    u.frame(vec![]);
    (u, id)
}

/// G16.9: a colour change in "Selected colors" shows in the art while the picker is dragged, and
/// the whole drag is one undo step. There is no Replace button.
#[test]
fn swapping_a_colour_shows_in_the_art_at_once_and_is_one_undo_step() {
    let (mut u, id) = swapping_green();
    let steps = undo_labels(&u).len();
    super::colors::picker_write(&mut u.app, super::colors::SWAP, &paint_of("#0000ff"), true);
    assert_eq!(art(&mut u, id, 4, 4).as_deref(), Some("#0000ff"), "the art follows the drag");
    super::colors::picker_write(&mut u.app, super::colors::SWAP, &paint_of("#ffff00"), true);
    assert_eq!(art(&mut u, id, 4, 4).as_deref(), Some("#ffff00"));
    assert_eq!(undo_labels(&u).len(), steps, "nothing is recorded while dragging");
    super::colors::picker_write(&mut u.app, super::colors::SWAP, &paint_of("#ff00ff"), false);
    u.frame(vec![]);
    assert_eq!(art(&mut u, id, 7, 4).as_deref(), Some("#ff00ff"));
    assert_eq!(undo_labels(&u).len(), steps + 1, "the drag is one undo step");
    assert!(u.app.session.ds().unwrap().interaction.is_none(), "no gesture is left open");
    assert!(!painted_texts(&mut u).iter().any(|t| t == "Replace"), "no Replace button");
    u.app.session.undo().unwrap();
    assert_eq!(art(&mut u, id, 4, 4).as_deref(), Some("#00ff00"), "undo brings the green back");
}

/// Dragging through a colour the art already has never merges the two (G16.9): every tick starts
/// from the colour the art had when the drag began.
#[test]
fn dragging_a_swap_through_a_colour_the_art_has_does_not_merge_them() {
    let (mut u, id) = swapping_green();
    super::colors::picker_write(&mut u.app, super::colors::SWAP, &paint_of("#ff0000"), true);
    super::colors::picker_write(&mut u.app, super::colors::SWAP, &paint_of("#0000ff"), false);
    u.frame(vec![]);
    assert_eq!(art(&mut u, id, 12, 12).as_deref(), Some("#ff0000"), "the red pixel stayed red");
    assert_eq!(art(&mut u, id, 4, 4).as_deref(), Some("#0000ff"));
}

/// A typed hex or a swatch (one write, not a drag) is one step, and a second change on the same
/// open swap continues from the first.
#[test]
fn a_typed_colour_is_one_step_and_the_swap_stays_open_for_the_next() {
    let (mut u, id) = swapping_green();
    let steps = undo_labels(&u).len();
    super::colors::picker_write(&mut u.app, super::colors::SWAP, &paint_of("#0000ff"), false);
    u.frame(vec![]);
    super::colors::picker_write(&mut u.app, super::colors::SWAP, &paint_of("#ffff00"), false);
    u.frame(vec![]);
    assert_eq!(art(&mut u, id, 5, 4).as_deref(), Some("#ffff00"));
    assert_eq!(undo_labels(&u).len(), steps + 2, "one step per typed colour");
    u.app.session.undo().unwrap();
    assert_eq!(art(&mut u, id, 5, 4).as_deref(), Some("#0000ff"));
}

/// A drag whose last write never came (the picker closed under it) still ends as a choice.
#[test]
fn a_drag_cut_short_by_the_picker_closing_keeps_its_colour_as_one_step() {
    let (mut u, id) = swapping_green();
    let steps = undo_labels(&u).len();
    super::colors::picker_write(&mut u.app, super::colors::SWAP, &paint_of("#0000ff"), true);
    crate::colorpicker::close(&mut u.app);
    u.frame(vec![]);
    u.frame(vec![]);
    assert_eq!(art(&mut u, id, 4, 4).as_deref(), Some("#0000ff"));
    assert!(u.app.session.ds().unwrap().interaction.is_none());
    assert_eq!(undo_labels(&u).len(), steps + 1);
}

/// The middle of the Design panel's numeric field `name`, as last painted.
fn field_at(u: &mut Ui, name: &str) -> Pos2 {
    u.ctx.enable_accesskit();
    u.frame(vec![]);
    let out = u.frame_output(vec![]);
    let nodes = out.platform_output.accesskit_update.expect("an AccessKit update").nodes;
    let n = nodes
        .iter()
        .map(|(_, n)| n)
        .filter(|n| n.role() == egui::accesskit::Role::SpinButton && n.label() == Some(name))
        .min_by(|a, b| a.bounds().map_or(f64::INFINITY, |r| r.y0).total_cmp(&b.bounds().map_or(f64::INFINITY, |r| r.y0)))
        .unwrap_or_else(|| panic!("no field {name:?}"));
    let b = n.bounds().expect("bounds");
    Pos2::new(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)
}

/// G16.9: in a Design panel number, the first Esc applies what was typed and leaves the field;
/// only the second one leaves Pixel mode.
#[test]
fn escape_in_a_number_field_applies_it_and_only_the_second_leaves_pixel_mode() {
    let (mut u, id) = editing();
    let p = field_at(&mut u, "X");
    press(&mut u, p, PointerButton::Primary, true);
    press(&mut u, p, PointerButton::Primary, false);
    u.frame(vec![Event::Text("123".into())]);
    key(&mut u, Key::Escape, false);
    u.frame(vec![]);
    assert_eq!(placed_of(&u, id).0, 123.0, "the first Esc applied the number");
    assert_eq!(u.app.pixel.mode, Mode::Edit(figcraft_doc::NodeId(id)), "and stayed in Pixel mode");
    key(&mut u, Key::Escape, false);
    u.frame(vec![]);
    assert_eq!(u.app.pixel.mode, Mode::Off, "the second one leaves");
}

fn nine_slice_of(u: &Ui, id: u64) -> Option<figcraft_doc::nine_slice::NineSlice> {
    figcraft_doc::nine_slice::NineSlice::of(u.app.session.doc().unwrap().node(figcraft_doc::NodeId(id)).unwrap())
}

fn click_at(u: &mut Ui, p: Pos2) {
    u.frame(vec![Event::PointerMoved(p)]);
    press(u, p, PointerButton::Primary, true);
    press(u, p, PointerButton::Primary, false);
    u.frame(vec![]);
}

/// G16.9: the pill's 9-slice button turns 9-slice on for the sprite being edited (the board then is
/// the source tile: its box is the art it hugged), and off again.
#[test]
fn the_pill_button_turns_9_slice_on_and_off_for_the_sprite() {
    let (mut u, id, _) = closed();
    // A wide window: on a narrow canvas the pill leaves this button out (the panel's + still works).
    u.screen = egui::vec2(1920.0, 900.0);
    for _ in 0..2 {
        u.frame(vec![]);
    }
    let on_art = u.app.to_screen(36.0, 36.0);
    double_click(&mut u, on_art);
    assert_eq!(u.app.pixel.mode, Mode::Edit(figcraft_doc::NodeId(id)));
    let (cell, on) = super::pill::slice_cell(&u.app).expect("the 9-slice button is in the pill");
    assert!(!on);
    click_at(&mut u, cell.center());
    assert!(nine_slice_of(&u, id).is_some(), "the click sliced the sprite");
    let (_, on) = super::pill::slice_cell(&u.app).unwrap();
    assert!(on, "and the button is lit");
    assert_eq!(u.app.pixel.mode, Mode::Edit(figcraft_doc::NodeId(id)), "still editing");
    let (cell, _) = super::pill::slice_cell(&u.app).unwrap();
    click_at(&mut u, cell.center());
    assert!(nine_slice_of(&u, id).is_none(), "a second click turns it off");
}

/// G16.9: in Pixel mode the cuts are moved by tabs outside the board; a drag is one undo step, the
/// cut lands on a whole art pixel and drawing on the board is untouched.
#[test]
fn a_cuts_tab_outside_the_board_moves_it_in_whole_art_pixels_as_one_undo_step() {
    let (mut u, id, on_art) = closed();
    double_click(&mut u, on_art);
    u.app.run("game.nineSlice.set", json!({"ids": [id], "insets": [8, 8, 8, 8]}));
    u.frame(vec![]);
    let s = nine_slice_of(&u, id).unwrap();
    let k = 8.0;
    // The 16×16 sprite hugged its 4-pixel row: the board is now 4 × 1 art pixels at scale 8.
    assert_eq!(s.base, (32.0, 8.0), "the board is the source tile");
    // Make it roomy to have something to move: 12 × 12 art pixels.
    u.app.run("pixel.canvas", json!({"id": id, "width": 12, "height": 12}));
    u.app.run("game.nineSlice.set", json!({"ids": [id], "insets": [3.0 * k, 3.0 * k, 3.0 * k, 3.0 * k]}));
    u.frame(vec![]);
    let doc_sprite = store::load(&u.app.session.doc().unwrap().node(figcraft_doc::NodeId(id)).unwrap().plugin_data).unwrap();
    let node = figcraft_doc::NodeId(id);
    let steps = undo_labels(&u).len();
    // The left cut's tab hangs under the board; drag it two art pixels right.
    let tab = super::slice::tab_center(&u.app, node, &doc_sprite, 3).expect("the left cut has a tab");
    let to = Pos2::new(tab.x + 2.0 * art_px(&u, id), tab.y);
    u.frame(vec![Event::PointerMoved(tab)]);
    press(&mut u, tab, PointerButton::Primary, true);
    for i in 1..=4 {
        u.frame(vec![Event::PointerMoved(tab + (to - tab) * (i as f32 / 4.0))]);
    }
    assert_eq!(nine_slice_of(&u, id).unwrap().insets[3], 3.0 * k, "nothing changes while dragging");
    press(&mut u, to, PointerButton::Primary, false);
    u.frame(vec![]);
    assert_eq!(nine_slice_of(&u, id).unwrap().insets, [3.0 * k, 3.0 * k, 3.0 * k, 5.0 * k], "the left cut moved two art pixels, the others stayed");
    assert_eq!(undo_labels(&u).len(), steps + 1, "one undo step");
    assert_eq!(u.app.pixel.mode, Mode::Edit(node), "still editing, nothing drawn");
}

/// Screen points an art pixel spans on the open board.
fn art_px(u: &Ui, id: u64) -> f32 {
    let (a, b) = (at_board(u, id, 0.0, 0.0), at_board(u, id, 1.0, 0.0));
    b.x - a.x
}

/// G16.9: the Design panel keeps one 9-slice section: the cuts, how the parts regrow (Repeat or
/// Stretch) and, with auto layout, the padding, next to each other.
#[test]
fn the_9_slice_section_holds_the_repeat_or_stretch_choice() {
    let (mut u, id, _) = closed();
    u.app.run("game.nineSlice.set", json!({"ids": [id], "enabled": true}));
    u.app.run("select.set", json!({"ids": [id]}));
    for _ in 0..2 {
        u.frame(vec![]);
    }
    let texts = painted_texts(&mut u);
    assert!(texts.iter().any(|t| t == "9-slice"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Repeat") && texts.iter().any(|t| t == "Stretch"), "Repeat and Stretch are in it: {texts:?}");
    assert!(!texts.iter().any(|t| t == "9-slice edges and middle"), "and not in the Pixel art section any more");
}

/// G16.9: an auto-layout frame cannot be sliced itself, but its 9-slice section is there to say
/// how it gets one, and offers the way in when a sprite sits inside it.
#[test]
fn an_auto_layout_frame_shows_how_to_get_a_9_slice() {
    let mut s = Session::new();
    let f = s.execute("frame.create", &json!({"x": 0, "y": 0, "width": 200, "height": 100})).unwrap()["id"].as_u64().unwrap();
    s.execute("node.set", &json!({"ids": [f], "props": {"layout": "horizontal", "padding": [8, 8, 8, 8]}})).unwrap();
    s.execute("select.set", &json!({"ids": [f]})).unwrap();
    let mut u = Ui::new(s);
    u.screen = egui::vec2(1440.0, 1800.0);
    for _ in 0..2 {
        u.frame(vec![]);
    }
    let texts = painted_texts(&mut u);
    assert!(texts.iter().any(|t| t == "9-slice"), "the section is there, not missing: {texts:?}");
    assert!(texts.iter().any(|t| t.contains("Draw a sprite inside it")), "{texts:?}");
    assert!(!texts.iter().any(|t| t == "Use pixel art as background"));
    // With a sprite inside, the action is offered and moves it onto the frame.
    let sprite = u.app.session.execute("pixel.create", &json!({"parent": f, "width": 8, "height": 8, "scale": 4})).unwrap()["id"].as_u64().unwrap();
    u.app.session.execute("select.set", &json!({"ids": [f]})).unwrap();
    for _ in 0..2 {
        u.frame(vec![]);
    }
    let texts = painted_texts(&mut u);
    assert!(texts.iter().any(|t| t == "Use pixel art as background"), "{texts:?}");
    u.app.run("game.image.toBackground", json!({"ids": [sprite]}));
    assert!(
        figcraft_pixel::store::is_pixel(&u.app.session.doc().unwrap().node(figcraft_doc::NodeId(f)).unwrap().plugin_data),
        "the frame took the sprite"
    );
}

// G16.10: a paste floats over the sprite and can be resized before it lands.

/// A 6 × 6 block (the left half red, the right half blue) copied, cleared and pasted back with Ctrl+V:
/// floating, not yet landed. With the number of undo steps before the paste.
fn floating_block() -> (Ui, u64, usize) {
    let (mut u, id) = editing();
    for y in 0..6 {
        for x in 0..6 {
            let color = if x < 3 { "#ff0000" } else { "#0000ff" };
            u.app.session.execute("pixel.stroke", &json!({"id": id, "points": [[x, y]], "color": color})).unwrap();
        }
    }
    u.app.session.execute("pixel.select", &json!({"id": id, "kind": "rect", "from": [0, 0], "to": [5, 5]})).unwrap();
    u.frame(vec![]);
    u.frame(vec![Event::Copy]);
    u.app.session.execute("pixel.clear", &json!({"id": id})).unwrap();
    u.frame(vec![]);
    let before = undo_labels(&u).len();
    let v = Event::Key { key: Key::V, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND };
    u.frame(vec![v]);
    (u, id, before)
}

/// The art pixels `0..w` × `0..h` as letters: `r` red, `b` blue, `g` green, `.` empty, `?` any other.
fn grid(u: &mut Ui, id: u64, w: i64, h: i64) -> Vec<String> {
    (0..h)
        .map(|y| {
            (0..w)
                .map(|x| match pixel(u, id, x, y).as_deref() {
                    None => '.',
                    Some("#ff0000") => 'r',
                    Some("#0000ff") => 'b',
                    Some("#00ff00") => 'g',
                    Some(_) => '?',
                })
                .collect()
        })
        .collect()
}

fn handle(u: &Ui, id: u64, h: (i8, i8)) -> Pos2 {
    let node = u.app.session.doc().unwrap().node(figcraft_doc::NodeId(id)).unwrap().clone();
    let sprite = store::load(&node.plugin_data).unwrap();
    super::floating::handle_point(&u.app, figcraft_doc::NodeId(id), &sprite, h).unwrap()
}

/// Presses at `a`, drags to `b` in steps and lets go, with Shift held when asked (held a frame early).
fn drag_by(u: &mut Ui, a: Pos2, b: Pos2, shift: bool) {
    let m = if shift { Modifiers::SHIFT } else { Modifiers::NONE };
    u.frame_with(vec![Event::PointerMoved(a)], m);
    u.frame_with(vec![Event::PointerMoved(a), Event::PointerButton { pos: a, button: PointerButton::Primary, pressed: true, modifiers: m }], m);
    for i in 1..=4 {
        u.frame_with(vec![Event::PointerMoved(a + (b - a) * (i as f32 / 4.0))], m);
    }
    u.frame_with(vec![Event::PointerButton { pos: b, button: PointerButton::Primary, pressed: false, modifiers: m }], m);
    u.frame_with(vec![], m);
}

/// Presses `k` with `m` held, in its own frames.
fn key_with(u: &mut Ui, k: Key, m: Modifiers) {
    u.frame_with(vec![Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: m }], m);
    u.frame_with(vec![Event::Key { key: k, physical_key: None, pressed: false, repeat: false, modifiers: m }], m);
}

fn placed(u: &Ui) -> Option<(i64, i64, u32, u32)> {
    super::floating::placed(&u.app).map(|p| (p.x, p.y, p.w, p.h))
}

const BLOCK: [&str; 6] = ["rrrbbb"; 6];

#[test]
fn a_paste_floats_over_the_sprite_and_lands_with_enter_in_one_undo_step() {
    let (mut u, id, before) = floating_block();
    assert_eq!(placed(&u), Some((0, 0, 6, 6)), "a box the size of the picture, where it was copied from");
    assert_eq!(u.app.pixel.tool, Tool::Move);
    assert_eq!(grid(&mut u, id, 6, 6), BLOCK, "it shows on the sprite while it floats");
    assert_eq!(undo_labels(&u).len(), before, "nothing is a step yet");
    key(&mut u, Key::Enter, false);
    assert!(!super::floating::active(&u.app), "Enter lands it");
    assert_eq!(u.app.pixel.mode, Mode::Edit(figcraft_doc::NodeId(id)), "and does not leave Pixel mode");
    assert_eq!(undo_labels(&u).len(), before + 1, "one undo step");
    assert_eq!(grid(&mut u, id, 6, 6), BLOCK);
    assert!(selected(&mut u, id).is_some(), "the landed pixels are selected, as before");
    key_with(&mut u, Key::Z, Modifiers::COMMAND);
    assert_eq!(grid(&mut u, id, 6, 6), ["......"; 6], "that one step takes it all back");
}

#[test]
fn dragging_a_corner_resizes_from_the_original_in_whole_art_pixels() {
    let (mut u, id, before) = floating_block();
    let px = art_px(&u, id);
    let corner = handle(&u, id, (1, 1));
    // Two pixels out and a bit: it snaps to whole art pixels (8 × 8).
    drag_by(&mut u, corner, corner + egui::vec2(2.2 * px, 1.8 * px), false);
    assert_eq!(placed(&u), Some((0, 0, 8, 8)));
    let g = grid(&mut u, id, 10, 10);
    assert_eq!(g[0], "rrrrbbbb..", "every source pixel is a flat block: nearest pixel, nothing blended");
    assert_eq!(g[7], "rrrrbbbb..");
    assert_eq!(g[8], "..........");
    assert_eq!(undo_labels(&u).len(), before, "resizing is still not a step");
    // Down to 2 × 2 and back up: always from the original, so nothing is lost.
    let corner = handle(&u, id, (1, 1));
    drag_by(&mut u, corner, corner - egui::vec2(6.0 * px, 6.0 * px), false);
    assert_eq!(placed(&u), Some((0, 0, 2, 2)));
    let corner = handle(&u, id, (1, 1));
    drag_by(&mut u, corner, corner + egui::vec2(4.0 * px, 4.0 * px), false);
    assert_eq!(placed(&u), Some((0, 0, 6, 6)));
    let back = grid(&mut u, id, 7, 7);
    assert_eq!(back.iter().map(|r| r[..6].to_string()).take(6).collect::<Vec<_>>(), BLOCK, "down and back up is exactly the original");
    assert_eq!(back[6], ".......", "and the smaller sizes left nothing behind");
    key(&mut u, Key::Enter, false);
    assert_eq!(undo_labels(&u).len(), before + 1, "however long it was resized, landing is one step");
}

#[test]
fn dragging_inside_moves_and_the_top_left_handle_keeps_the_opposite_corner_in_place() {
    let (mut u, id, _) = floating_block();
    let px = art_px(&u, id);
    let inside = at_board(&u, id, 3.0, 3.0);
    drag_by(&mut u, inside, inside + egui::vec2(3.0 * px, 3.0 * px), false);
    assert_eq!(placed(&u), Some((3, 3, 6, 6)), "dragging inside moves it in whole pixels");
    let top_left = handle(&u, id, (-1, -1));
    drag_by(&mut u, top_left, top_left - egui::vec2(2.0 * px, 2.0 * px), false);
    assert_eq!(placed(&u), Some((1, 1, 8, 8)), "the bottom right stays at 9, 9");
}

#[test]
fn shift_keeps_the_proportions() {
    let (mut u, id, _) = floating_block();
    let px = art_px(&u, id);
    // The right side alone stretches the width.
    let side = handle(&u, id, (1, 0));
    drag_by(&mut u, side, side + egui::vec2(2.0 * px, 0.0), false);
    assert_eq!(placed(&u), Some((0, 0, 8, 6)));
    // With Shift the height follows (the picture is 6 × 6, so it is square again).
    let side = handle(&u, id, (1, 0));
    drag_by(&mut u, side, side + egui::vec2(2.0 * px, 0.0), true);
    let p = placed(&u).unwrap();
    assert_eq!((p.2, p.3), (10, 10), "Shift restores the picture's own proportions: {p:?}");
}

#[test]
fn escape_delete_and_ctrl_z_take_the_paste_back_and_leave_the_art_as_it_was() {
    for how in 0..3 {
        let (mut u, id, before) = floating_block();
        let px = art_px(&u, id);
        let corner = handle(&u, id, (1, 1));
        drag_by(&mut u, corner, corner + egui::vec2(3.0 * px, 3.0 * px), false);
        assert_eq!(placed(&u), Some((0, 0, 9, 9)));
        match how {
            0 => key(&mut u, Key::Escape, false),
            1 => key(&mut u, Key::Delete, false),
            _ => key_with(&mut u, Key::Z, Modifiers::COMMAND),
        }
        assert!(!super::floating::active(&u.app), "{how}: cancelled");
        assert_eq!(grid(&mut u, id, 10, 10), vec![".........."; 10], "{how}: the art is as it was before the paste");
        assert_eq!(undo_labels(&u).len(), before, "{how}: no step was left behind");
        assert_eq!(u.app.pixel.mode, Mode::Edit(figcraft_doc::NodeId(id)), "{how}: still in Pixel mode");
    }
}

#[test]
fn a_click_outside_the_box_another_tool_or_another_command_lands_the_paste() {
    // A click outside: it lands, and is not also a stroke.
    let (mut u, id, before) = floating_block();
    let outside = at_board(&u, id, 12.0, 12.0);
    press(&mut u, outside, PointerButton::Primary, true);
    press(&mut u, outside, PointerButton::Primary, false);
    assert!(!super::floating::active(&u.app));
    assert_eq!(undo_labels(&u).len(), before + 1, "one step: the paste, not a stroke as well");
    assert_eq!(pixel(&mut u, id, 12, 12), None);
    assert_eq!(grid(&mut u, id, 6, 6), BLOCK);
    // Another tool.
    let (mut u, id, before) = floating_block();
    u.app.pixel.tool = Tool::Pencil;
    u.frame(vec![]);
    assert!(!super::floating::active(&u.app), "picking a tool lands it");
    assert_eq!(undo_labels(&u).len(), before + 1);
    assert_eq!(grid(&mut u, id, 6, 6), BLOCK);
    // Another command on the sprite: select all.
    let (mut u, _, before) = floating_block();
    key_with(&mut u, Key::A, Modifiers::COMMAND);
    assert!(!super::floating::active(&u.app));
    assert_eq!(undo_labels(&u).len(), before + 1, "the paste lands as its own step");
    // Leaving Pixel mode lands it too.
    let (mut u, id, before) = floating_block();
    super::leave(&mut u.app);
    assert_eq!(undo_labels(&u).len(), before + 1);
    assert_eq!(grid(&mut u, id, 6, 6), BLOCK);
}

#[test]
fn the_arrows_move_the_floating_paste_a_pixel_and_shift_ten() {
    let (mut u, id, _) = floating_block();
    key(&mut u, Key::ArrowRight, false);
    key(&mut u, Key::ArrowDown, false);
    assert_eq!(placed(&u), Some((1, 1, 6, 6)));
    key_with(&mut u, Key::ArrowLeft, Modifiers::SHIFT);
    assert_eq!(placed(&u), Some((-9, 1, 6, 6)), "it may hang over the edge; the overhang is cut when it lands");
    key(&mut u, Key::Escape, false);
    assert_eq!(grid(&mut u, id, 3, 3), vec!["..."; 3]);
}

#[test]
fn a_pasted_vector_is_drawn_again_at_each_size_so_it_stays_crisp() {
    let (mut u, id) = editing();
    // A 48 × 48 red circle on the page (6 art pixels at scale 8), copied.
    let round = u.app.session.execute("shape.ellipse", &json!({"x": 400, "y": 0, "width": 48, "height": 48})).unwrap()["id"].as_u64().unwrap();
    u.app.session.execute("node.set", &json!({"ids": [round], "props": {"fill": "#ff0000"}})).unwrap();
    u.app.session.execute("edit.copy", &json!({"ids": [round]})).unwrap();
    u.app.run("pixel.mode", json!({"id": id}));
    for _ in 0..2 {
        u.frame(vec![]);
    }
    let before = undo_labels(&u).len();
    let v = Event::Key { key: Key::V, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::COMMAND };
    u.frame(vec![v]);
    assert_eq!(placed(&u), Some((0, 0, 6, 6)), "its own size in art pixels");
    let painted = |u: &mut Ui| -> Vec<String> {
        let rows = u.app.session.execute("pixel.get", &json!({"id": id, "pixels": true, "frame": 0})).unwrap()["pictures"][0]["rows"].clone();
        rows.as_array()
            .unwrap()
            .iter()
            .flat_map(|r| r.as_array().unwrap())
            .filter_map(|c| c.as_str())
            .filter(|c| *c != ".")
            .map(str::to_string)
            .collect()
    };
    let small = painted(&mut u).len();
    let px = art_px(&u, id);
    for grow in [4.0, 2.0] {
        let corner = handle(&u, id, (1, 1));
        drag_by(&mut u, corner, corner + egui::vec2(grow * px, grow * px), false);
        let p = painted(&mut u);
        assert!(p.len() > small, "bigger, there is more of the circle: {} then {}", small, p.len());
        assert!(p.iter().all(|c| c == "#ff0000"), "drawn again from the vector: one flat colour, no soft edge");
    }
    // Back to the first size: the very same pixels, drawn from the vector, not scaled back down.
    let corner = handle(&u, id, (1, 1));
    drag_by(&mut u, corner, corner - egui::vec2(6.0 * px, 6.0 * px), false);
    assert_eq!(placed(&u), Some((0, 0, 6, 6)));
    assert_eq!(painted(&mut u).len(), small);
    key(&mut u, Key::Enter, false);
    assert_eq!(undo_labels(&u).len(), before + 1);
}

// A picture copied in another program pastes into the open sprite as the floating paste (G16.10).

/// What the system clipboard holds in these tests: an encoded picture and/or raw RGBA.
#[derive(Default, Clone)]
struct Held {
    png: Option<Vec<u8>>,
    raw: Option<(u32, u32, Vec<u8>)>,
}

struct Desktop(std::rc::Rc<std::cell::RefCell<Held>>);

impl crate::Services for Desktop {
    fn clipboard_get_png(&mut self) -> Option<Vec<u8>> {
        self.0.borrow().png.clone()
    }
    fn clipboard_get_image(&mut self) -> Option<(u32, u32, Vec<u8>)> {
        self.0.borrow().raw.clone()
    }
}

/// The sprite editor with `held` on the system clipboard; the handle changes what it holds.
fn editing_with_clipboard(held: Held) -> (Ui, u64, std::rc::Rc<std::cell::RefCell<Held>>) {
    let (mut u, id) = editing();
    let clip = std::rc::Rc::new(std::cell::RefCell::new(held));
    u.app.services = Box::new(Desktop(clip.clone()));
    (u, id, clip)
}

/// A `w` × `h` picture of one colour with the top left pixel clear, as PNG bytes.
fn png_of(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
    let mut img = image::RgbaImage::from_pixel(w, h, image::Rgba(rgba));
    img.put_pixel(0, 0, image::Rgba([0, 0, 0, 0]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn paste_image(u: &mut Ui) {
    u.frame(vec![Event::PasteImage(std::sync::Arc::default())]);
}

fn layer_count(u: &Ui) -> usize {
    u.app.session.doc().unwrap().nodes().count()
}

#[test]
fn a_picture_from_another_program_floats_in_the_middle_of_the_sprite_and_lands_in_one_undo_step() {
    // 4 × 2, red, the top left pixel clear (a PNG with alpha), on a 16 × 16 board.
    let (mut u, id, _) = editing_with_clipboard(Held { png: Some(png_of(4, 2, [255, 0, 0, 255])), raw: None });
    let (layers, before) = (layer_count(&u), undo_labels(&u).len());
    paste_image(&mut u);
    assert!(super::floating::active(&u.app), "it floats first");
    assert_eq!(layer_count(&u), layers, "not a new layer on the page");
    assert_eq!(super::floating::placed(&u.app).map(|p| (p.x, p.y, p.w, p.h)), Some((6, 7, 4, 2)), "its own size, centred");
    assert_eq!(pixel(&mut u, id, 6, 7), None, "the clear pixel stays clear");
    assert_eq!(pixel(&mut u, id, 7, 7).as_deref(), Some("#ff0000"));
    key(&mut u, Key::Enter, false);
    assert!(!super::floating::active(&u.app));
    assert_eq!(undo_labels(&u).len(), before + 1, "one undo step");
    assert_eq!(pixel(&mut u, id, 9, 8).as_deref(), Some("#ff0000"));
    assert_eq!(layer_count(&u), layers);
}

#[test]
fn raw_clipboard_pixels_work_where_the_platform_has_no_png() {
    let (mut u, id, _) = editing_with_clipboard(Held { png: None, raw: Some((2, 1, vec![0, 255, 0, 255, 0, 255, 0, 255])) });
    paste_image(&mut u);
    assert_eq!(super::floating::placed(&u.app).map(|p| (p.w, p.h)), Some((2, 1)));
    key(&mut u, Key::Enter, false);
    assert_eq!(pixel(&mut u, id, 7, 7).as_deref(), Some("#00ff00"));
}

#[test]
fn a_big_picture_starts_to_fit_the_board_and_resizes_from_the_original() {
    // 64 × 32 on the 16 × 16 board starts 16 × 8, in the middle.
    let (mut u, id, _) = editing_with_clipboard(Held { png: Some(png_of(64, 32, [0, 0, 255, 255])), raw: None });
    paste_image(&mut u);
    assert_eq!(super::floating::placed(&u.app).map(|p| (p.x, p.y, p.w, p.h)), Some((0, 4, 16, 8)));
    // Drag the bottom right handle 8 pixels down and right: bigger again, now from the 64 × 32
    // original, so the clear corner pixel is still just one pixel.
    let node = u.app.session.doc().unwrap().node(figcraft_doc::NodeId(id)).unwrap().clone();
    let sprite = store::load(&node.plugin_data).unwrap();
    let from = super::floating::handle_point(&u.app, figcraft_doc::NodeId(id), &sprite, (1, 1)).unwrap();
    let to = at_board(&u, id, 23.5, 19.5);
    u.frame(vec![Event::PointerMoved(from)]);
    press(&mut u, from, PointerButton::Primary, true);
    u.frame(vec![Event::PointerMoved(from + (to - from) * 0.5)]);
    u.frame(vec![Event::PointerMoved(to)]);
    press(&mut u, to, PointerButton::Primary, false);
    let placed = super::floating::placed(&u.app).unwrap();
    assert!(placed.w > 16 && placed.h > 8, "it grew: {placed:?}");
    key(&mut u, Key::Enter, false);
    assert_eq!(pixel(&mut u, id, 8, 6).as_deref(), Some("#0000ff"));
}

#[test]
fn a_picture_over_a_thousand_pixels_wide_still_pastes_and_fits() {
    let (mut u, _, _) = editing_with_clipboard(Held { png: Some(png_of(2000, 1000, [10, 20, 30, 255])), raw: None });
    paste_image(&mut u);
    assert_eq!(super::floating::placed(&u.app).map(|p| (p.x, p.y, p.w, p.h)), Some((0, 4, 16, 8)));
    key(&mut u, Key::Enter, false);
    assert!(!super::floating::active(&u.app));
}

#[test]
fn an_empty_or_unreadable_clipboard_pastes_nothing_and_does_not_crash() {
    for held in [
        Held::default(),
        Held { png: Some(b"not a picture".to_vec()), raw: None },
        Held { png: None, raw: Some((3, 3, vec![1, 2, 3])) },
        Held { png: None, raw: Some((0, 0, vec![])) },
    ] {
        let (mut u, _, _) = editing_with_clipboard(held);
        let (layers, before) = (layer_count(&u), undo_labels(&u).len());
        paste_image(&mut u);
        u.frame(vec![]);
        assert!(!super::floating::active(&u.app));
        assert_eq!((layer_count(&u), undo_labels(&u).len()), (layers, before), "nothing changed");
        assert!(matches!(u.app.pixel.mode, Mode::Edit(_)), "still editing");
    }
}

#[test]
fn a_picture_from_another_program_wins_over_pixels_copied_earlier_in_the_editor() {
    let (mut u, id, clip) = editing_with_clipboard(Held::default());
    u.app.session.execute("pixel.stroke", &json!({"id": id, "points": [[1, 1]], "color": "#00ff00"})).unwrap();
    u.frame(vec![]);
    u.frame(vec![Event::Copy]);
    assert!(u.app.pixel.clipboard.is_some());
    // Something else is copied afterwards, in another program.
    *clip.borrow_mut() = Held { png: Some(png_of(3, 3, [255, 0, 0, 255])), raw: None };
    paste_image(&mut u);
    assert_eq!(super::floating::placed(&u.app).map(|p| (p.w, p.h)), Some((3, 3)), "the newer picture, not the 1 × 1 copy");
    key(&mut u, Key::Enter, false);
    assert_eq!(pixel(&mut u, id, 8, 7).as_deref(), Some("#ff0000"));
}

#[test]
fn the_editors_own_copy_on_the_system_clipboard_pastes_where_it_was_copied_from() {
    let (mut u, id, clip) = editing_with_clipboard(Held::default());
    u.app.session.execute("pixel.stroke", &json!({"id": id, "points": [[3, 5]], "color": "#00ff00"})).unwrap();
    u.app.session.execute("pixel.select", &json!({"id": id, "kind": "rect", "from": [3, 5], "to": [3, 5]})).unwrap();
    u.frame(vec![]);
    u.frame(vec![Event::Copy]);
    // What the editor put on the system clipboard comes back as the platform gives it.
    let (piece, _, _) = u.app.pixel.clipboard.clone().unwrap();
    *clip.borrow_mut() = Held { png: None, raw: Some((piece.width(), piece.height(), piece.to_bytes())) };
    u.app.session.execute("pixel.clear", &json!({"id": id})).unwrap();
    paste_image(&mut u);
    assert_eq!(super::floating::placed(&u.app).map(|p| (p.x, p.y, p.w, p.h)), Some((3, 5, 1, 1)), "its own place, not the middle");
    key(&mut u, Key::Enter, false);
    assert_eq!(pixel(&mut u, id, 3, 5).as_deref(), Some("#00ff00"));
}
