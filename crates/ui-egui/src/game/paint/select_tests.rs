//! A painting's selection driven with raw input (G18.7), on the plain stand-in for the brush
//! renderer: the four selection tools and how a new selection joins the one there, select all,
//! deselect, invert and feather, painting kept inside the selection, the piece that floats (moved,
//! scaled, turned, landed as one undo step, put back), cut, copy, paste and delete, and pictures
//! that come from, and go to, the system clipboard (a stand-in: no test touches the real one).

use std::sync::Arc;

use figcraft_paint::select::Op;

use super::*;
use crate::game::paint::{float, select};

const SHIFT: Modifiers = Modifiers { shift: true, ..Modifiers::NONE };
const BOTH: Modifiers = Modifiers { shift: true, alt: true, ..Modifiers::NONE };
const CTRL: Modifiers = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };
const RED: [u8; 4] = [200, 30, 30, 255];
const BLUE: [u8; 4] = [20, 40, 220, 255];

fn button_event(pos: Pos2, pressed: bool, held: Modifiers) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: held }
}

/// The pointer pressed at `a` and dragged to `b`, still down, with `held` down all along.
fn drag_held(u: &mut Ui, a: Pos2, b: Pos2, held: Modifiers) {
    u.frame_with(vec![Event::PointerMoved(a)], held);
    u.frame_with(vec![Event::PointerMoved(a), button_event(a, true, held)], held);
    for i in 1..=5 {
        u.frame_with(vec![Event::PointerMoved(a + (b - a) * (i as f32 / 5.0))], held);
    }
}

/// A whole drag from `a` to `b` with `held` down from before the press until after the release.
fn drag_with(u: &mut Ui, a: Pos2, b: Pos2, held: Modifiers) {
    drag_held(u, a, b, held);
    u.frame_with(vec![Event::PointerMoved(b), button_event(b, false, held)], held);
    frames(u, 2);
}

fn drag(u: &mut Ui, a: Pos2, b: Pos2) {
    drag_with(u, a, b, Modifiers::NONE);
}

/// A key pressed and let go with `held` down.
fn chord(u: &mut Ui, k: Key, held: Modifiers) {
    for pressed in [true, false] {
        u.frame_with(vec![Event::Key { key: k, physical_key: None, pressed, repeat: false, modifiers: held }], held);
    }
    u.frame(vec![]);
}

/// A block of `rgba` put in layer `id`.
fn block(u: &mut Ui, id: NodeId, at: [u32; 4], rgba: [u8; 4]) {
    use base64::Engine;
    let [x, y, w, h] = at;
    let pixels = base64::engine::general_purpose::STANDARD.encode(rgba.repeat((w * h) as usize));
    u.app.run("paint.put", json!({"id": id.0, "x": x, "y": y, "width": w, "height": h, "pixels": pixels}));
    frames(u, 2);
}

/// What layer `id` has selected, as the document has it.
fn mask(u: &Ui, id: NodeId) -> Option<figcraft_paint::Mask> {
    figcraft_engine::cmd::paint_layer::selection(u.app.session.doc().unwrap(), id)
}

/// The box round what layer `id` has selected: x, y, width, height.
fn selected(u: &Ui, id: NodeId) -> Option<[u32; 4]> {
    mask(u, id).and_then(|m| m.bounds()).map(|b| [b.x, b.y, b.width, b.height])
}

/// How much of the layer's pixel (`x`, `y`) is selected, 0 to 255 (0 with no selection).
fn cover(u: &Ui, id: NodeId, x: u32, y: u32) -> u8 {
    mask(u, id).map_or(0, |m| m.at(x, y))
}

/// The rectangle from (`x0`, `y0`) to (`x1`, `y1`) selected with the rectangle tool.
fn select_box(u: &mut Ui, x0: f64, y0: f64, x1: f64, y1: f64) {
    u.app.paint.pick(Tool::Marquee);
    let (a, b) = (at(u, x0, y0), at(u, x1, y1));
    drag(u, a, b);
}

/// A 64 × 64 painting open with a red block from 15, 15 to 44, 44.
fn with_block() -> (Ui, Fake, NodeId) {
    let (mut u, fake, id) = painting(64, 64);
    open(&mut u, id);
    block(&mut u, id, [15, 15, 30, 30], RED);
    (u, fake, id)
}

/// What the system clipboard holds in these tests: an encoded picture and/or raw RGBA.
#[derive(Default, Clone)]
struct OnClipboard {
    png: Option<Vec<u8>>,
    raw: Option<(u32, u32, Vec<u8>)>,
}

struct Desktop(Rc<RefCell<OnClipboard>>);

impl crate::Services for Desktop {
    fn clipboard_get_png(&mut self) -> Option<Vec<u8>> {
        self.0.borrow().png.clone()
    }
    fn clipboard_get_image(&mut self) -> Option<(u32, u32, Vec<u8>)> {
        self.0.borrow().raw.clone()
    }
}

/// Gives the app a stand-in system clipboard; the handle changes what it holds.
fn clipboard(u: &mut Ui) -> Rc<RefCell<OnClipboard>> {
    let clip = Rc::new(RefCell::new(OnClipboard::default()));
    u.app.services = Box::new(Desktop(clip.clone()));
    clip
}

/// A `w` × `h` picture of one colour, as PNG bytes.
fn png_of(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba(rgba));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// Cmd/Ctrl+C, X or V as the desktop shell sends it, and the picture the app then put on the
/// system clipboard (none: it put none there).
fn clipboard_event(u: &mut Ui, event: Event) -> Option<(u32, u32, Vec<u8>)> {
    let mut picture = None;
    for events in [vec![event], vec![], vec![]] {
        let out = u.frame_output(events);
        for command in out.platform_output.commands {
            if let egui::OutputCommand::CopyImage(img) = command {
                picture = Some((img.size[0] as u32, img.size[1] as u32, img.as_raw().to_vec()));
            }
        }
    }
    picture
}

fn paste_image(u: &mut Ui) {
    u.frame(vec![Event::PasteImage(Arc::default())]);
    frames(u, 2);
}

#[test]
fn the_keys_and_the_pill_pick_the_selection_tools_and_move() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    for (k, held, tool) in [
        (Key::M, Modifiers::NONE, Tool::Marquee),
        (Key::M, Modifiers::NONE, Tool::Ellipse),
        (Key::M, Modifiers::NONE, Tool::Marquee),
        (Key::M, SHIFT, Tool::Ellipse),
        (Key::Q, Modifiers::NONE, Tool::Lasso),
        (Key::W, Modifiers::NONE, Tool::Wand),
        (Key::V, Modifiers::NONE, Tool::Move),
        (Key::B, Modifiers::NONE, Tool::Brush),
    ] {
        chord(&mut u, k, held);
        assert_eq!(u.app.paint.tool, tool, "{k:?}");
        assert_eq!(u.app.paint.mode, Mode::Edit(id), "{k:?} is Paint mode's, not a design tool's");
    }
    // The four that select share a button: it brings back the one used last, and a click on it
    // while one of them is in hand takes the next.
    let slot = panel::tool_button(&u.app, Tool::Marquee);
    assert_eq!(slot, panel::tool_button(&u.app, Tool::Wand));
    for tool in [Tool::Wand, Tool::Marquee, Tool::Ellipse, Tool::Lasso, Tool::Wand] {
        click(&mut u, slot);
        assert_eq!(u.app.paint.tool, tool);
        assert_eq!(button(&mut u, tool.label()), slot, "the button says which one it is");
    }
    let p = panel::tool_button(&u.app, Tool::Move);
    click(&mut u, p);
    assert_eq!(u.app.paint.tool, Tool::Move);
    assert_eq!(button(&mut u, Tool::Move.label()), p);
    assert_eq!(undo_steps(&u), 1, "picking tools changes nothing");
}

#[test]
fn a_rectangle_dragged_out_is_the_layers_selection_and_one_undo_step() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    let steps = undo_steps(&u);
    select_box(&mut u, 10.0, 10.0, 30.0, 30.0);
    assert_eq!(selected(&u, id), Some([10, 10, 20, 20]));
    assert_eq!(undo_steps(&u), steps + 1);
    // the open board has it too, with its outline: one closed line round the box
    let held = u.app.paint.open.as_ref().unwrap().selection.as_ref().expect("the board has the selection");
    assert_eq!((held.mask.at(15, 15), held.mask.at(35, 15)), (255, 0));
    assert_eq!(held.loops.len(), 1);
    // undo takes the selection back, redo brings it again
    u.app.run("edit.undo", json!({}));
    frames(&mut u, 2);
    assert_eq!(selected(&u, id), None);
    assert!(u.app.paint.open.as_ref().unwrap().selection.is_none());
    u.app.run("edit.redo", json!({}));
    frames(&mut u, 2);
    assert_eq!(selected(&u, id), Some([10, 10, 20, 20]));
    // a click without a drag deselects
    let p = at(&u, 50.0, 50.0);
    click(&mut u, p);
    assert_eq!(selected(&u, id), None);
    assert_eq!(u.app.paint.mode, Mode::Edit(id));
}

#[test]
fn shift_adds_alt_takes_away_and_both_keep_what_the_two_share() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    select_box(&mut u, 10.0, 10.0, 30.0, 30.0);
    let p = |u: &Ui, x: f64, y: f64| at(u, x, y);
    let (a, b) = (p(&u, 20.0, 20.0), p(&u, 40.0, 40.0));
    drag_with(&mut u, a, b, SHIFT);
    assert_eq!(selected(&u, id), Some([10, 10, 30, 30]));
    assert_eq!((cover(&u, id, 35, 35), cover(&u, id, 35, 15), cover(&u, id, 15, 15)), (255, 0, 255));
    let (a, b) = (p(&u, 10.0, 10.0), p(&u, 20.0, 20.0));
    drag_with(&mut u, a, b, ALT);
    assert_eq!((cover(&u, id, 15, 15), cover(&u, id, 25, 25)), (0, 255));
    let (a, b) = (p(&u, 25.0, 25.0), p(&u, 50.0, 50.0));
    drag_with(&mut u, a, b, BOTH);
    assert_eq!(selected(&u, id), Some([25, 25, 15, 15]));
    // a click with Shift held adds nothing and keeps what is selected
    let c = p(&u, 5.0, 5.0);
    u.frame_with(vec![Event::PointerMoved(c)], SHIFT);
    u.frame_with(vec![Event::PointerMoved(c), button_event(c, true, SHIFT)], SHIFT);
    u.frame_with(vec![Event::PointerMoved(c), button_event(c, false, SHIFT)], SHIFT);
    frames(&mut u, 2);
    assert_eq!(selected(&u, id), Some([25, 25, 15, 15]));
    // The pill's own buttons choose the same without a key held.
    let add = panel::op_button(&u.app, Op::Add);
    click(&mut u, add);
    assert_eq!(u.app.paint.sel.op, Op::Add);
    assert_eq!(button(&mut u, "Add to the selection"), add);
    let (a, b) = (p(&u, 5.0, 5.0), p(&u, 12.0, 12.0));
    drag(&mut u, a, b);
    assert_eq!(selected(&u, id), Some([5, 5, 35, 35]));
}

#[test]
fn an_ellipse_a_freehand_line_and_a_colour_select_too() {
    let (mut u, _, id) = with_block();
    // An ellipse fills its box; its corners stay out.
    u.app.paint.pick(Tool::Ellipse);
    let (a, b) = (at(&u, 10.0, 10.0), at(&u, 50.0, 30.0));
    drag(&mut u, a, b);
    assert_eq!(selected(&u, id), Some([10, 10, 40, 20]));
    assert_eq!((cover(&u, id, 30, 20), cover(&u, id, 11, 11)), (255, 0));
    // Shift pressed once the drag is under way keeps it a circle.
    drag_held(&mut u, a, b, Modifiers::NONE);
    u.frame_with(vec![Event::PointerMoved(b)], SHIFT);
    u.frame_with(vec![Event::PointerMoved(b), button_event(b, false, SHIFT)], SHIFT);
    frames(&mut u, 2);
    assert_eq!(selected(&u, id), Some([10, 10, 40, 40]));
    // A freehand line selects what it goes round: here a triangle.
    u.app.paint.pick(Tool::Lasso);
    let corners = [at(&u, 10.0, 10.0), at(&u, 50.0, 10.0), at(&u, 10.0, 50.0)];
    u.frame(vec![Event::PointerMoved(corners[0])]);
    press(&mut u, corners[0], true);
    for pair in [(corners[0], corners[1]), (corners[1], corners[2])] {
        for i in 1..=8 {
            u.frame(vec![Event::PointerMoved(pair.0 + (pair.1 - pair.0) * (i as f32 / 8.0))]);
        }
    }
    press(&mut u, corners[2], false);
    frames(&mut u, 2);
    assert_eq!((cover(&u, id, 15, 15), cover(&u, id, 45, 45)), (255, 0));
    // The automatic selection takes the area of the colour clicked: the red block.
    chord(&mut u, Key::W, Modifiers::NONE);
    let on_red = at(&u, 30.5, 30.5);
    click(&mut u, on_red);
    assert_eq!(selected(&u, id), Some([15, 15, 30, 30]));
    // and a click off the painting deselects
    let off = at(&u, 80.5, 30.5);
    click(&mut u, off);
    assert_eq!(selected(&u, id), None);
}

#[test]
fn select_all_deselect_invert_and_feather_have_their_keys_and_buttons() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    chord(&mut u, Key::A, CTRL);
    assert_eq!(selected(&u, id), Some([0, 0, 64, 64]));
    chord(&mut u, Key::D, CTRL);
    assert_eq!(selected(&u, id), None);
    select_box(&mut u, 10.0, 10.0, 30.0, 30.0);
    chord(&mut u, Key::I, Modifiers { shift: true, ..CTRL });
    assert_eq!((cover(&u, id, 15, 15), cover(&u, id, 40, 40)), (0, 255));
    // The chip beside the switch has them as buttons, each saying its keys.
    for (name, expect) in [(select::NONE, None), (select::ALL, Some([0, 0, 64, 64])), (select::INVERT, None)] {
        let p = button(&mut u, name);
        click(&mut u, p);
        assert_eq!(selected(&u, id), expect, "{name}");
    }
    // Feather softens the edge by the chip's number of pixels.
    select_box(&mut u, 16.0, 16.0, 48.0, 48.0);
    u.app.paint.sel.feather = 4.0;
    let p = button(&mut u, select::FEATHER);
    click(&mut u, p);
    let edge = cover(&u, id, 16, 32);
    assert!(edge > 60 && edge < 200, "half way at the old edge: {edge}");
    assert_eq!(cover(&u, id, 32, 32), 255);
    // Esc lets go of the selection first, and only then leaves Paint mode.
    key(&mut u, Key::Escape);
    assert_eq!((selected(&u, id), u.app.paint.mode), (None, Mode::Edit(id)));
    key(&mut u, Key::Escape);
    assert_eq!(u.app.paint.mode, Mode::Off);
}

#[test]
fn the_brush_the_eraser_and_the_fill_change_only_what_is_selected() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    select_box(&mut u, 10.0, 10.0, 30.0, 30.0);
    chord(&mut u, Key::B, Modifiers::NONE);
    let (a, b) = (at(&u, 5.0, 20.0), at(&u, 50.0, 20.0));
    stroke(&mut u, a, b);
    assert_eq!(stored(&u, id, 20, 20), INK, "inside");
    assert_eq!((stored(&u, id, 40, 20), stored(&u, id, 7, 20)), ([0; 4], [0; 4]), "outside");
    assert_eq!(shown(&mut u, 40, 20), vec![0; 4], "nor on the board");
    // the fill pours as far as the selection goes
    chord(&mut u, Key::G, Modifiers::NONE);
    let p = at(&u, 12.5, 28.5);
    click(&mut u, p);
    assert_eq!(stored(&u, id, 12, 28), INK);
    assert_eq!(stored(&u, id, 50, 50), [0; 4]);
    // the eraser takes away inside it only
    chord(&mut u, Key::D, CTRL);
    chord(&mut u, Key::B, Modifiers::NONE);
    stroke(&mut u, a, b);
    assert_eq!(stored(&u, id, 40, 20), INK, "with nothing selected the brush paints everywhere");
    select_box(&mut u, 35.0, 10.0, 60.0, 30.0);
    chord(&mut u, Key::E, Modifiers::NONE);
    stroke(&mut u, a, b);
    assert_eq!((stored(&u, id, 40, 20), stored(&u, id, 20, 20)), ([0; 4], INK));
    // The selection is the layer's own: left and opened again, the board still keeps inside it.
    u.app.run("paint.mode", json!({"on": false}));
    frames(&mut u, 2);
    open(&mut u, id);
    assert!(u.app.paint.open.as_ref().unwrap().selection.is_some());
}

#[test]
fn while_the_renderer_starts_a_selection_shows_its_outline_and_keeps_waiting_strokes_inside() {
    let (mut u, fake, id) = painting(64, 64);
    fake.0.borrow_mut().progress = Some(Progress::Starting);
    u.app.run("paint.mode", json!({"id": id.0}));
    frames(&mut u, 3);
    assert!(u.app.paint.open.is_none());
    select_box(&mut u, 10.0, 10.0, 30.0, 30.0);
    frames(&mut u, 2);
    assert_eq!(selected(&u, id), Some([10, 10, 20, 20]));
    assert_eq!(select::unopened_lines(&u.app), 1, "the outline is read from the document");
    // a stroke across the painting waits for the renderer, and is painted only inside
    chord(&mut u, Key::B, Modifiers::NONE);
    let (a, b) = (at(&u, 5.0, 20.0), at(&u, 50.0, 20.0));
    stroke(&mut u, a, b);
    assert_eq!(u.app.paint.waiting.len(), 1);
    fake.0.borrow_mut().progress = None;
    frames(&mut u, 3);
    assert_eq!(stored(&u, id, 20, 20), INK, "inside");
    assert_eq!((stored(&u, id, 40, 20), stored(&u, id, 7, 20)), ([0; 4], [0; 4]), "outside");
    assert!(u.app.paint.open.as_ref().unwrap().selection.is_some());
    assert_eq!(select::unopened_lines(&u.app), 0, "the board has the outline now");
}

#[test]
fn the_move_tool_lifts_what_is_selected_and_it_lands_as_one_undo_step() {
    let (mut u, _, id) = with_block();
    select_box(&mut u, 15.0, 15.0, 45.0, 45.0);
    let steps = undo_steps(&u);
    chord(&mut u, Key::V, Modifiers::NONE);
    assert_eq!(float::placed(&u.app), Some(([15, 15, 30, 30], [1.0, 0.0, 0.0, 1.0, 0.0, 0.0])), "lifted at once, where it was");
    assert_eq!(shown(&mut u, 30, 30), vec![0; 4], "the board holds the layer without it");
    assert_eq!(stored(&u, id, 30, 30), RED, "the document has it until it lands");
    assert_eq!(undo_steps(&u), steps, "lifting is not a step");
    // dragged by its middle
    let (a, b) = (at(&u, 30.0, 30.0), at(&u, 40.0, 35.0));
    drag(&mut u, a, b);
    assert_eq!(float::placed(&u.app).unwrap().1, [1.0, 0.0, 0.0, 1.0, 10.0, 5.0]);
    assert_eq!(undo_steps(&u), steps, "nor is carrying it");
    key(&mut u, Key::Enter);
    frames(&mut u, 2);
    assert_eq!(u.app.paint.mode, Mode::Edit(id), "Enter lands the piece, it does not leave");
    assert_eq!(undo_steps(&u), steps + 1, "one undo step");
    assert_eq!((stored(&u, id, 17, 17), stored(&u, id, 50, 45)), ([0; 4], RED));
    assert_eq!(selected(&u, id), Some([25, 20, 30, 30]), "the selection went with it");
    // one undo puts both back
    u.app.run("edit.undo", json!({}));
    frames(&mut u, 2);
    assert_eq!((stored(&u, id, 17, 17), stored(&u, id, 50, 45)), (RED, [0; 4]));
    assert_eq!(selected(&u, id), Some([15, 15, 30, 30]));
}

#[test]
fn esc_and_undo_put_a_floating_piece_back_and_another_tool_or_done_lands_it() {
    let (mut u, _, id) = with_block();
    select_box(&mut u, 15.0, 15.0, 45.0, 45.0);
    let steps = undo_steps(&u);
    chord(&mut u, Key::V, Modifiers::NONE);
    let (a, b) = (at(&u, 30.0, 30.0), at(&u, 40.0, 35.0));
    drag(&mut u, a, b);
    key(&mut u, Key::Escape);
    assert_eq!(float::placed(&u.app).unwrap().1, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], "back where it was");
    assert_eq!((u.app.paint.mode, selected(&u, id)), (Mode::Edit(id), Some([15, 15, 30, 30])));
    drag(&mut u, a, b);
    chord(&mut u, Key::Z, CTRL);
    assert_eq!(float::placed(&u.app).unwrap().1, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    assert_eq!(undo_steps(&u), steps, "nothing was done to the painting");
    // the arrows move it a pixel, ten with Shift
    chord(&mut u, Key::ArrowRight, Modifiers::NONE);
    chord(&mut u, Key::ArrowDown, SHIFT);
    assert_eq!(float::placed(&u.app).unwrap().1, [1.0, 0.0, 0.0, 1.0, 1.0, 10.0]);
    // another tool taken in hand lands it where it is
    chord(&mut u, Key::B, Modifiers::NONE);
    frames(&mut u, 2);
    assert!(u.app.paint.sel.float.is_none());
    assert_eq!(undo_steps(&u), steps + 1);
    assert_eq!((stored(&u, id, 15, 20), stored(&u, id, 45, 54)), ([0; 4], RED));
    assert_eq!(shown(&mut u, 45, 54), vec![RED[0], RED[1], RED[2], 255], "and the board has it");
    // a piece never moved lands as nothing at all
    chord(&mut u, Key::V, Modifiers::NONE);
    chord(&mut u, Key::B, Modifiers::NONE);
    frames(&mut u, 2);
    assert_eq!(undo_steps(&u), steps + 1);
    assert_eq!(shown(&mut u, 30, 40), vec![RED[0], RED[1], RED[2], 255]);
    // Done with a piece carried lands it too
    chord(&mut u, Key::V, Modifiers::NONE);
    chord(&mut u, Key::ArrowLeft, Modifiers::NONE);
    u.app.run("paint.mode", json!({"on": false}));
    frames(&mut u, 2);
    assert_eq!(undo_steps(&u), steps + 2);
    assert_eq!(stored(&u, id, 15, 30), RED);
}

#[test]
fn handles_scale_the_piece_and_the_knob_turns_it() {
    let (mut u, _, id) = painting(96, 96);
    open(&mut u, id);
    block(&mut u, id, [20, 20, 20, 20], RED);
    block(&mut u, id, [20, 20, 6, 6], BLUE);
    let steps = undo_steps(&u);
    // (with nothing selected the whole painting is the piece: the box round what is painted)
    chord(&mut u, Key::V, Modifiers::NONE);
    assert_eq!(float::placed(&u.app).unwrap().0, [20, 20, 20, 20]);
    // The bottom right corner dragged out to twice the size: proportions kept.
    let corner = float::handle_at(&u.app, Some(4)).unwrap();
    assert_eq!(corner, at(&u, 40.0, 40.0));
    let to = at(&u, 60.0, 60.0);
    drag(&mut u, corner, to);
    assert_eq!(float::placed(&u.app).unwrap().1, [2.0, 0.0, 0.0, 2.0, -20.0, -20.0]);
    assert_eq!(stored(&u, id, 50, 50), [0; 4], "nothing is made anew until it lands");
    key(&mut u, Key::Enter);
    frames(&mut u, 2);
    assert_eq!(undo_steps(&u), steps + 1);
    assert_eq!((stored(&u, id, 58, 58), stored(&u, id, 61, 61)), (RED, [0; 4]));
    assert_eq!((stored(&u, id, 30, 30), stored(&u, id, 33, 33)), (BLUE, RED), "the blue corner is twice as large");
    // A side stretches one way only; a corner with Shift each way on its own.
    let side = float::handle_at(&u.app, Some(3)).unwrap();
    let to = at(&u, 80.0, 50.0);
    drag(&mut u, side, to);
    assert_eq!(float::placed(&u.app).unwrap().1, [1.5, 0.0, 0.0, 1.0, -10.0, 0.0]);
    key(&mut u, Key::Escape);
    let corner = float::handle_at(&u.app, Some(4)).unwrap();
    let to = at(&u, 80.0, 60.0);
    drag_with(&mut u, corner, to, SHIFT);
    assert_eq!(float::placed(&u.app).unwrap().1, [1.5, 0.0, 0.0, 1.0, -10.0, 0.0]);
    key(&mut u, Key::Escape);
    // The knob over the top turns it: with Shift in steps of 15°, here a quarter turn.
    let knob = float::handle_at(&u.app, None).unwrap();
    let middle = at(&u, 40.0, 40.0);
    let to = middle + egui::vec2(-(knob - middle).y, (knob - middle).x);
    drag_with(&mut u, knob, to, SHIFT);
    let m = float::placed(&u.app).unwrap().1;
    assert_eq!([m[0], m[1], m[2], m[3]], [0.0, 1.0, -1.0, 0.0], "a quarter turn, exactly: {m:?}");
    key(&mut u, Key::Enter);
    frames(&mut u, 2);
    assert_eq!(undo_steps(&u), steps + 2);
    assert_eq!((stored(&u, id, 55, 25), stored(&u, id, 25, 25)), (BLUE, RED), "the blue corner is at the top right now");
}

#[test]
fn the_pills_buttons_flip_and_turn_the_piece_on_whole_pixels() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    // 21 × 10: odd by even, so a quarter turn about its middle would land on half pixels
    block(&mut u, id, [10, 20, 21, 10], RED);
    block(&mut u, id, [10, 20, 4, 4], BLUE);
    let steps = undo_steps(&u);
    chord(&mut u, Key::V, Modifiers::NONE);
    let p = button(&mut u, select::FLIP_H);
    click(&mut u, p);
    key(&mut u, Key::Enter);
    frames(&mut u, 2);
    assert_eq!((stored(&u, id, 30, 20), stored(&u, id, 10, 20)), (BLUE, RED), "flipped: the blue corner is on the right");
    assert_eq!(undo_steps(&u), steps + 1);
    let p = button(&mut u, select::TURN);
    click(&mut u, p);
    let m = float::placed(&u.app).unwrap().1;
    assert!(m.iter().all(|v| v.fract() == 0.0), "on whole pixels: {m:?}");
    key(&mut u, Key::Enter);
    frames(&mut u, 2);
    let painted =
        crate::game::paint::layer_of(&u.app, id).unwrap().pixels(crate::game::paint::image(u.app.session.doc().unwrap())).unwrap().used().unwrap();
    assert_eq!((painted.width, painted.height), (10, 21), "the same pixels, turned");
    let p = button(&mut u, select::FLIP_V);
    click(&mut u, p);
    assert!(float::touched(&u.app));
}

#[test]
fn copy_cut_paste_and_delete_work_on_what_is_selected() {
    let (mut u, _, id) = with_block();
    select_box(&mut u, 15.0, 15.0, 30.0, 30.0);
    let steps = undo_steps(&u);
    // Copy keeps the pixels here and puts them on the system clipboard as a picture.
    let picture = clipboard_event(&mut u, Event::Copy).expect("a picture went on the system clipboard");
    assert_eq!((picture.0, picture.1), (15, 15));
    assert_eq!(&picture.2[..4], &RED);
    assert_eq!(undo_steps(&u), steps, "copying changes nothing");
    // Delete takes away what is selected: one step.
    key(&mut u, Key::Delete);
    assert_eq!((stored(&u, id, 20, 20), stored(&u, id, 40, 40)), ([0; 4], RED));
    assert_eq!(undo_steps(&u), steps + 1);
    // Paste floats the copy where it was copied, in the Move tool's hand, and lands as one step.
    paste_image(&mut u);
    assert_eq!(u.app.paint.tool, Tool::Move);
    assert_eq!(float::placed(&u.app), Some(([15, 15, 15, 15], [1.0, 0.0, 0.0, 1.0, 0.0, 0.0])));
    assert_eq!(undo_steps(&u), steps + 1, "it has not landed yet");
    let (a, b) = (at(&u, 22.0, 22.0), at(&u, 22.0, 62.0));
    drag(&mut u, a, b);
    key(&mut u, Key::Enter);
    frames(&mut u, 2);
    assert_eq!(undo_steps(&u), steps + 2);
    assert_eq!((stored(&u, id, 20, 60), stored(&u, id, 20, 20)), (RED, [0; 4]));
    assert_eq!(selected(&u, id), None, "a paste lets go of the selection");
    // Cut copies and takes away, in one step; Esc drops a paste that has not landed.
    select_box(&mut u, 30.0, 30.0, 45.0, 45.0);
    let cut = clipboard_event(&mut u, Event::Cut).expect("cut copies too");
    assert_eq!((cut.0, cut.1), (15, 15));
    assert_eq!(stored(&u, id, 40, 40), [0; 4]);
    assert_eq!(undo_steps(&u), steps + 4, "the selection, then the cut");
    paste_image(&mut u);
    assert!(float::touched(&u.app));
    key(&mut u, Key::Escape);
    assert!(u.app.paint.sel.float.as_ref().is_none_or(|f| !f.touched()), "dropped");
    assert_eq!(stored(&u, id, 40, 40), [0; 4]);
    // With nothing selected Delete does nothing: the whole painting is not wiped by one key.
    chord(&mut u, Key::B, Modifiers::NONE);
    chord(&mut u, Key::D, CTRL);
    let before = undo_steps(&u);
    key(&mut u, Key::Delete);
    assert_eq!((undo_steps(&u), stored(&u, id, 20, 60)), (before, RED));
}

#[test]
fn a_picture_from_another_program_floats_in_the_middle_and_one_too_large_is_made_to_fit() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    let clip = clipboard(&mut u);
    clip.borrow_mut().png = Some(png_of(8, 4, BLUE));
    let steps = undo_steps(&u);
    paste_image(&mut u);
    assert_eq!(float::placed(&u.app), Some(([28, 30, 8, 4], [1.0, 0.0, 0.0, 1.0, 0.0, 0.0])), "its own size, in the middle");
    assert_eq!(u.app.session.doc().unwrap().nodes().filter(|n| crate::game::paint::paints(n)).count(), 1, "not a new layer on the page");
    key(&mut u, Key::Enter);
    frames(&mut u, 2);
    assert_eq!((stored(&u, id, 30, 31), stored(&u, id, 30, 35)), (BLUE, [0; 4]));
    assert_eq!(undo_steps(&u), steps + 1);
    // 128 × 64 on a 64 × 64 painting: half the size, the whole of it in sight
    *clip.borrow_mut() = OnClipboard { png: None, raw: Some((128, 64, RED.repeat(128 * 64))) };
    paste_image(&mut u);
    assert_eq!(float::placed(&u.app).unwrap().1, [0.5, 0.0, 0.0, 0.5, 16.0, 16.0]);
    key(&mut u, Key::Enter);
    frames(&mut u, 2);
    assert_eq!((stored(&u, id, 1, 17), stored(&u, id, 62, 46), stored(&u, id, 30, 10)), (RED, RED, [0; 4]));
}

#[test]
fn pixels_copied_in_a_painting_paste_into_another_painting_a_sprite_and_design() {
    let mut s = Session::new();
    let first = s.execute("paint.create", &json!({"x": 0, "y": 0, "width": 64, "height": 64})).unwrap()["id"].as_u64().unwrap();
    let second = s.execute("paint.create", &json!({"x": 100, "y": 0, "width": 64, "height": 64})).unwrap()["id"].as_u64().unwrap();
    let sprite = s.execute("pixel.create", &json!({"x": 0, "y": 100, "width": 32, "height": 32, "scale": 4})).unwrap()["id"].as_u64().unwrap();
    let mut u = Ui::new(s);
    u.app.paint.studio = Box::new(Fake::default());
    let (first, second) = (NodeId(first), NodeId(second));
    u.app.run("paint.mode", json!({"id": first.0}));
    frames(&mut u, 3);
    block(&mut u, first, [15, 15, 30, 30], RED);
    select_box(&mut u, 20.0, 20.0, 30.0, 30.0);
    let clip = clipboard(&mut u);
    let (w, h, rgba) = clipboard_event(&mut u, Event::Copy).expect("a picture went on the system clipboard");
    assert_eq!((w, h), (10, 10));
    // (what the system clipboard gives back: the very picture)
    clip.borrow_mut().raw = Some((w, h, rgba));
    // Another painting: where it was copied, floating first.
    u.app.run("paint.mode", json!({"id": second.0}));
    frames(&mut u, 3);
    paste_image(&mut u);
    assert_eq!(float::placed(&u.app), Some(([20, 20, 10, 10], [1.0, 0.0, 0.0, 1.0, 0.0, 0.0])));
    key(&mut u, Key::Enter);
    frames(&mut u, 2);
    assert_eq!((stored(&u, second, 25, 25), stored(&u, second, 35, 35)), (RED, [0; 4]));
    // A sprite: its own floating paste.
    u.app.run("pixel.mode", json!({"id": sprite}));
    frames(&mut u, 3);
    assert_eq!(u.app.paint.mode, Mode::Off);
    paste_image(&mut u);
    assert!(u.app.pixel.float.is_some(), "it floats over the sprite");
    key(&mut u, Key::Escape);
    u.app.run("pixel.mode", json!({"on": false}));
    frames(&mut u, 3);
    // Design: a picture on the page (with nothing selected: one selected layer would take it as
    // its fill).
    u.app.run("select.none", json!({}));
    frames(&mut u, 2);
    let layers = u.app.session.doc().unwrap().nodes().count();
    paste_image(&mut u);
    assert_eq!(u.app.session.doc().unwrap().nodes().count(), layers + 1, "a new layer with the picture");
}

#[test]
fn with_no_system_clipboard_a_sprite_still_takes_what_a_painting_copied_and_the_other_way() {
    let mut s = Session::new();
    let painting = s.execute("paint.create", &json!({"x": 0, "y": 0, "width": 64, "height": 64})).unwrap()["id"].as_u64().unwrap();
    let sprite = s.execute("pixel.create", &json!({"x": 0, "y": 100, "width": 32, "height": 32, "scale": 4})).unwrap()["id"].as_u64().unwrap();
    let mut u = Ui::new(s);
    u.app.paint.studio = Box::new(Fake::default());
    let painting = NodeId(painting);
    u.app.run("paint.mode", json!({"id": painting.0}));
    frames(&mut u, 3);
    block(&mut u, painting, [15, 15, 30, 30], RED);
    select_box(&mut u, 20.0, 20.0, 30.0, 30.0);
    clipboard_event(&mut u, Event::Copy);
    assert!(crate::game::paint::copied(&u.app).is_some());
    u.app.run("pixel.mode", json!({"id": sprite}));
    frames(&mut u, 3);
    paste_image(&mut u);
    assert!(u.app.pixel.float.is_some(), "the painting's copy floats over the sprite");
    key(&mut u, Key::Enter);
    frames(&mut u, 2);
    // The sprite's own copy is then the one a painting pastes: the pixels copied last win.
    u.frame(vec![Event::Copy]);
    frames(&mut u, 2);
    assert!(crate::game::paint::copied(&u.app).is_none() && crate::game::pixel::copied(&u.app).is_some());
    u.app.run("paint.mode", json!({"id": painting.0}));
    frames(&mut u, 3);
    paste_image(&mut u);
    let placed = float::placed(&u.app).expect("the sprite's copy floats over the painting");
    assert_eq!(placed.1, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
}

/// A save or an export with a piece carried lands it first, as leaving the painting does: what
/// is written has the piece where it is seen. (It landed only when strokes still waited for the
/// renderer; otherwise the file had it where it was lifted.)
#[test]
fn a_save_or_an_export_lands_the_piece_carried() {
    let (mut u, _, id) = with_block();
    select_box(&mut u, 15.0, 15.0, 45.0, 45.0);
    let steps = undo_steps(&u);
    chord(&mut u, Key::V, Modifiers::NONE);
    chord(&mut u, Key::ArrowRight, SHIFT);
    assert!(u.app.paint.sel.float.is_some());
    assert_eq!(stored(&u, id, 17, 30), RED, "the document has it where it was lifted");
    u.app.run("file.export", json!({"ids": [id.0], "format": "png"})).expect("exported");
    assert!(u.app.paint.sel.float.is_none(), "it landed");
    assert_eq!(undo_steps(&u), steps + 1, "as one undo step");
    assert_eq!((stored(&u, id, 17, 30), stored(&u, id, 50, 30)), ([0; 4], RED), "the document has it where it was carried");
    assert_eq!(u.app.paint.mode, Mode::Edit(id), "and the painting stays open");
    // a command that writes nothing leaves a piece in hand
    chord(&mut u, Key::V, Modifiers::NONE);
    chord(&mut u, Key::ArrowDown, Modifiers::NONE);
    u.app.run("view.zoomIn", json!({}));
    assert!(u.app.paint.sel.float.is_some());
}

/// Ctrl+Z while strokes still wait for the renderer (the first seconds after the app starts)
/// takes the last of them back, and Ctrl+Shift+Z brings it back. The app's own undo, which does
/// not know them yet, undid an older step and left the stroke to be painted.
#[test]
fn undo_and_redo_reach_the_strokes_still_waiting_for_the_renderer() {
    let (mut u, fake, id) = painting(64, 64);
    fake.0.borrow_mut().progress = Some(Progress::Starting);
    u.app.run("paint.mode", json!({"id": id.0}));
    frames(&mut u, 3);
    let before = undo_steps(&u);
    let (a, b) = (at(&u, 10.0, 30.0), at(&u, 50.0, 30.0));
    stroke(&mut u, a, b);
    let (c, d) = (at(&u, 30.0, 10.0), at(&u, 30.0, 50.0));
    stroke(&mut u, c, d);
    assert_eq!(u.app.paint.waiting.len(), 2);
    chord(&mut u, Key::Z, CTRL);
    assert_eq!(u.app.paint.waiting.len(), 1, "the last stroke is taken back");
    assert_eq!(undo_steps(&u), before, "and no older step is undone");
    assert!(u.app.session.doc().unwrap().get(id).is_ok(), "the painting is still there");
    chord(&mut u, Key::Z, Modifiers { shift: true, ..CTRL });
    assert_eq!(u.app.paint.waiting.len(), 2, "redo brings it back");
    chord(&mut u, Key::Z, CTRL);
    chord(&mut u, Key::Z, CTRL);
    assert!(u.app.paint.waiting.is_empty());
    chord(&mut u, Key::Z, Modifiers { shift: true, ..CTRL });
    assert_eq!(u.app.paint.waiting.len(), 1, "the first one drawn comes back first");
    // the renderer comes: what waits is painted, what was taken back is not
    fake.0.borrow_mut().progress = None;
    frames(&mut u, 2);
    assert_eq!((stored(&u, id, 12, 30), stored(&u, id, 30, 12)), (INK, [0; 4]));
    assert_eq!(undo_steps(&u), before + 1);
    // and from here on undo is the app's own
    chord(&mut u, Key::Z, CTRL);
    frames(&mut u, 2);
    assert_eq!((stored(&u, id, 12, 30), undo_steps(&u)), ([0; 4], before));
}

/// Undo asked for another way (a menu, the control channel, after the painting was left) waits
/// for the strokes still to be painted, so the step it undoes is the last stroke.
#[test]
fn undo_outside_paint_mode_waits_for_the_strokes_still_to_be_painted() {
    let (mut u, fake, id) = painting(64, 64);
    fake.0.borrow_mut().progress = Some(Progress::Starting);
    u.app.run("paint.mode", json!({"id": id.0}));
    frames(&mut u, 3);
    let before = undo_steps(&u);
    let (a, b) = (at(&u, 10.0, 30.0), at(&u, 50.0, 30.0));
    stroke(&mut u, a, b);
    key(&mut u, Key::Escape);
    assert_eq!((u.app.paint.mode, u.app.paint.waiting.len()), (Mode::Off, 1));
    fake.0.borrow_mut().ready_when_waited_for = true;
    u.app.run("edit.undo", json!({}));
    assert_eq!(fake.0.borrow().waited, 1, "the renderer was waited for");
    assert!(u.app.session.doc().unwrap().get(id).is_ok(), "the painting's making was not undone");
    assert_eq!((stored(&u, id, 30, 30), undo_steps(&u)), ([0; 4], before), "the stroke was painted, then undone");
    u.app.run("edit.redo", json!({}));
    assert_eq!(stored(&u, id, 30, 30), INK);
}
