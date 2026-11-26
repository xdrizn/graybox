//! Paint mode driven with raw input like a person would, on a plain stand-in for the brush renderer
//! (a stroke paints a square of its size at each sample): opening a paint layer, a stroke that
//! shows while it is drawn and is one undo step, undo sent back to the board, strokes drawn before
//! the renderer is ready, the keys, a new painting; the five tools (brush, eraser, smudge, fill,
//! eyedropper), each drawing tool's own size and opacity, the colour, and the Pixel / Vector switch.

use std::cell::RefCell;
use std::rc::Rc;

use egui::{Event, Key, Modifiers, PointerButton, Pos2};
use figcraft_doc::NodeId;
use figcraft_engine::Session;
use figcraft_paint::{Raster, Rect, Sample, Stroke};
use serde_json::json;

use super::{Board, Kind, Mode, Progress, Studio, Tool};
use crate::layers_drag_tests::Ui;

/// What the stand-in renderer was asked, for the tests to look at and steer.
#[derive(Default)]
pub(crate) struct State {
    /// How far it says it is (None: ready).
    pub(crate) progress: Option<Progress>,
    pub(crate) woken: bool,
    /// The sizes of the boards it made, and the boxes uploaded to them.
    pub(crate) opened: Vec<(u32, u32)>,
    pub(crate) uploads: Vec<Rect>,
    /// The fills asked of its boards: the pixel and the tolerance.
    pub(crate) fills: Vec<((u32, u32), f32)>,
}

/// The stand-in renderer.
#[derive(Clone, Default)]
pub(crate) struct Fake(pub(crate) Rc<RefCell<State>>);

impl Studio for Fake {
    fn wake(&mut self) {
        self.0.borrow_mut().woken = true;
    }

    fn woken(&self) -> bool {
        self.0.borrow().woken
    }

    fn progress(&mut self) -> Progress {
        self.0.borrow().progress.clone().unwrap_or(Progress::Ready)
    }

    fn open(&mut self, pixels: &Raster) -> Result<Box<dyn Board>, String> {
        self.0.borrow_mut().opened.push((pixels.width(), pixels.height()));
        Ok(Box::new(Plain { layer: pixels.clone(), open: None, state: self.0.clone() }))
    }
}

/// A layer in plain memory and the stroke open on it (its settings, the layer with it, its reach).
struct Plain {
    layer: Raster,
    open: Option<(Stroke, Raster, Option<Rect>)>,
    state: Rc<RefCell<State>>,
}

impl Board for Plain {
    fn lost(&self) -> bool {
        false
    }

    fn upload(&mut self, at: Rect, pixels: &Raster) -> Result<(), String> {
        self.state.borrow_mut().uploads.push(at);
        self.layer.put(i64::from(at.x), i64::from(at.y), pixels);
        Ok(())
    }

    fn begin(&mut self, stroke: &Stroke) -> bool {
        if stroke.brush == "no such brush" {
            return false;
        }
        self.open = Some((stroke.clone(), self.layer.clone(), None));
        true
    }

    fn add(&mut self, samples: &[Sample]) -> Option<Rect> {
        let (stroke, picture, reach) = self.open.as_mut()?;
        let side = stroke.size.round().max(1.0) as u32;
        let ink = match stroke.tool {
            figcraft_paint::Tool::Erase => [0; 4],
            // (told apart from paint by its colour: the stand-in drags nothing)
            figcraft_paint::Tool::Smudge => [SMUDGED[0], SMUDGED[1], SMUDGED[2], (stroke.opacity * 255.0).round() as u8],
            figcraft_paint::Tool::Paint => {
                let [r, g, b] = stroke.color.map(|c| (c * 255.0).round() as u8);
                [r, g, b, (stroke.opacity * 255.0).round() as u8]
            }
        };
        let dab = Raster::from_rgba(side, side, ink.repeat((side * side) as usize)).unwrap();
        let mut fresh = None;
        for s in samples {
            let (x, y) = ((s.x - stroke.size / 2.0).floor() as i64, (s.y - stroke.size / 2.0).floor() as i64);
            picture.put(x, y, &dab);
            let (x0, y0) = (x.clamp(0, i64::from(picture.width())) as u32, y.clamp(0, i64::from(picture.height())) as u32);
            let (x1, y1) = (
                (x + i64::from(side)).clamp(0, i64::from(picture.width())) as u32,
                (y + i64::from(side)).clamp(0, i64::from(picture.height())) as u32,
            );
            fresh = super::union(fresh, Rect::new(x0, y0, x1 - x0, y1 - y0));
        }
        if let Some(f) = fresh {
            *reach = super::union(*reach, f);
        }
        fresh
    }

    fn settle(&mut self) -> Option<Rect> {
        None
    }

    fn end(&mut self) -> Option<Rect> {
        let (_, picture, reach) = self.open.take()?;
        self.layer = picture;
        reach
    }

    fn cancel(&mut self) -> Option<Rect> {
        self.open.take()?.2
    }

    /// The pixels joined to `at` that are exactly its colour take `color`, opaque.
    fn fill(&mut self, at: (u32, u32), color: [f32; 3], tolerance: f32) -> Result<Option<Rect>, String> {
        self.state.borrow_mut().fills.push((at, tolerance));
        if self.open.is_some() {
            return Err("a stroke is being drawn".to_string());
        }
        let (w, h) = (self.layer.width(), self.layer.height());
        let [r, g, b] = color.map(|c| (c * 255.0).round() as u8);
        let (from, to) = (self.layer.pixel(at.0, at.1), Raster::from_rgba(1, 1, vec![r, g, b, 255]).unwrap());
        if from == [r, g, b, 255] {
            return Ok(None);
        }
        let (mut todo, mut reach) = (vec![at], None);
        while let Some((x, y)) = todo.pop() {
            if self.layer.pixel(x, y) != from {
                continue;
            }
            self.layer.put(i64::from(x), i64::from(y), &to);
            reach = super::union(reach, Rect::new(x, y, 1, 1));
            let near = [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)];
            todo.extend(near.into_iter().filter(|(nx, ny)| *nx < w && *ny < h));
        }
        Ok(reach)
    }

    fn read(&self, rect: Rect) -> Result<Raster, String> {
        self.layer.crop(rect).ok_or_else(|| "off the layer".to_string())
    }

    fn shown(&mut self, rect: Rect) -> Result<(Rect, Vec<u8>), String> {
        let rect = rect.intersect(self.layer.bounds());
        let picture = self.open.as_ref().map_or(&self.layer, |o| &o.1);
        Ok((rect, picture.crop(rect).map(|p| p.premultiplied()).unwrap_or_default()))
    }
}

const INK: [u8; 4] = [0x1b, 0x1d, 0x29, 255];
/// What the stand-in's smudge leaves.
const SMUDGED: [u8; 3] = [9, 9, 9];
const ALT: Modifiers = Modifiers { alt: true, ..Modifiers::NONE };

/// A `w` × `h` paint layer at the page's origin (a pixel a page unit), selected; the stand-in
/// renderer the app paints on.
fn painting(w: u32, h: u32) -> (Ui, Fake, NodeId) {
    let mut s = Session::new();
    let id = s.execute("paint.create", &json!({"x": 0, "y": 0, "width": w, "height": h})).unwrap()["id"].as_u64().unwrap();
    let mut u = Ui::new(s);
    let fake = Fake::default();
    u.app.paint.studio = Box::new(fake.clone());
    (u, fake, NodeId(id))
}

fn frames(u: &mut Ui, n: usize) {
    for _ in 0..n {
        u.frame(vec![]);
    }
}

/// Paint mode on for layer `id`, as the Paint button turns it on.
fn open(u: &mut Ui, id: NodeId) {
    u.app.run("paint.mode", json!({"id": id.0}));
    frames(u, 3);
    assert_eq!(u.app.paint.mode, Mode::Edit(id));
}

/// The screen point of the layer's pixel (`x`, `y`).
fn at(u: &Ui, x: f64, y: f64) -> Pos2 {
    u.app.to_screen(x, y)
}

fn press(u: &mut Ui, p: Pos2, pressed: bool) {
    u.frame(vec![Event::PointerMoved(p), Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
}

/// The pointer pressed at `a` and moved to `b`, still down.
fn drag_to(u: &mut Ui, a: Pos2, b: Pos2) {
    u.frame(vec![Event::PointerMoved(a)]);
    press(u, a, true);
    for i in 1..=5 {
        u.frame(vec![Event::PointerMoved(a + (b - a) * (i as f32 / 5.0))]);
    }
}

/// A whole stroke from `a` to `b`.
fn stroke(u: &mut Ui, a: Pos2, b: Pos2) {
    drag_to(u, a, b);
    press(u, b, false);
    u.frame(vec![]);
}

fn key(u: &mut Ui, k: Key) {
    u.frame(vec![Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
    u.frame(vec![Event::Key { key: k, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE }]);
}

/// The layer's pixel (`x`, `y`) as the document has it.
fn stored(u: &Ui, id: NodeId, x: u32, y: u32) -> [u8; 4] {
    let doc = u.app.session.doc().unwrap();
    super::layer_of(&u.app, id).unwrap().read(Rect::new(x, y, 1, 1), super::image(doc)).unwrap().pixel(0, 0)
}

/// The layer's pixel (`x`, `y`) as the open board shows it.
fn shown(u: &mut Ui, x: u32, y: u32) -> Vec<u8> {
    u.app.paint.open.as_mut().expect("the layer has its board").board.shown(Rect::new(x, y, 1, 1)).unwrap().1
}

fn undo_steps(u: &Ui) -> usize {
    u.app.session.undo_labels(1000).len()
}

/// A click (press and release, a frame each) at `p`.
fn click(u: &mut Ui, p: Pos2) {
    u.frame(vec![Event::PointerMoved(p)]);
    press(u, p, true);
    press(u, p, false);
    u.frame(vec![]);
}

/// The middle of the toolbar button called `label`, found as a screen reader finds it.
fn button(u: &mut Ui, label: &str) -> Pos2 {
    u.ctx.enable_accesskit();
    u.frame(vec![]);
    let out = u.frame_output(vec![]);
    let nodes = out.platform_output.accesskit_update.expect("an AccessKit update").nodes;
    let n = nodes.iter().map(|(_, n)| n).find(|n| n.role() == egui::accesskit::Role::Button && n.label() == Some(label)).expect(label);
    let b = n.bounds().expect("bounds");
    egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)
}

/// A red block from 20, 20 to 39, 39 put in layer `id`.
fn red_block(u: &mut Ui, id: NodeId) {
    use base64::Engine;
    let pixels = base64::engine::general_purpose::STANDARD.encode([200, 30, 30, 255].repeat(400));
    u.app.run("paint.put", json!({"id": id.0, "x": 20, "y": 20, "width": 20, "height": 20, "pixels": pixels}));
    frames(u, 2);
}

#[test]
fn a_double_click_on_a_paint_layer_opens_it_and_esc_leaves() {
    let (mut u, fake, id) = painting(64, 64);
    let p = at(&u, 32.0, 32.0);
    u.frame(vec![Event::PointerMoved(p)]);
    for pressed in [true, false, true, false] {
        press(&mut u, p, pressed);
    }
    frames(&mut u, 2);
    assert_eq!(u.app.paint.mode, Mode::Edit(id));
    assert!(fake.0.borrow().woken, "the renderer was asked for");
    assert_eq!(fake.0.borrow().opened, vec![(64, 64)]);
    assert_eq!(undo_steps(&u), 1, "opening it painted nothing (only the layer's creation is there)");
    key(&mut u, Key::Escape);
    assert_eq!(u.app.paint.mode, Mode::Off);
    assert_eq!(u.app.session.selection(), vec![id], "the layer stays selected");
}

#[test]
fn a_stroke_shows_while_it_is_drawn_and_is_one_undo_step() {
    let (mut u, fake, id) = painting(64, 64);
    open(&mut u, id);
    let before = undo_steps(&u);
    let (a, b) = (at(&u, 10.0, 20.0), at(&u, 50.0, 20.0));
    drag_to(&mut u, a, b);
    // Still down: the stroke is on screen, the document doesn't have it yet.
    assert_eq!(shown(&mut u, 30, 20), INK.to_vec());
    assert_eq!(stored(&u, id, 30, 20), [0; 4]);
    assert!(u.app.paint.open.as_ref().unwrap().texture.is_some(), "its picture is drawn over the canvas");
    assert_eq!(undo_steps(&u), before);
    press(&mut u, b, false);
    u.frame(vec![]);
    for x in [10, 30, 50] {
        assert_eq!(stored(&u, id, x, 20), INK, "pixel {x}");
    }
    assert_eq!(stored(&u, id, 30, 40), [0; 4]);
    assert_eq!(undo_steps(&u), before + 1, "one stroke, one undo step");
    assert!(fake.0.borrow().uploads.is_empty(), "the board already had what was stored: nothing was sent back");
    assert_eq!(u.app.paint.mode, Mode::Edit(id));
}

#[test]
fn undo_and_redo_reach_the_open_board() {
    let (mut u, fake, id) = painting(64, 64);
    open(&mut u, id);
    let (a, b) = (at(&u, 10.0, 20.0), at(&u, 50.0, 20.0));
    stroke(&mut u, a, b);
    u.app.run("edit.undo", json!({}));
    frames(&mut u, 2);
    assert_eq!(u.app.paint.mode, Mode::Edit(id), "undo keeps the painting open");
    assert_eq!(stored(&u, id, 30, 20), [0; 4]);
    assert_eq!(shown(&mut u, 30, 20), vec![0; 4], "the board lost the stroke too");
    assert!(!fake.0.borrow().uploads.is_empty());
    assert_eq!(fake.0.borrow().opened.len(), 1, "the same board, not a new one");
    u.app.run("edit.redo", json!({}));
    frames(&mut u, 2);
    assert_eq!(shown(&mut u, 30, 20), INK.to_vec());
    // The next stroke goes over what is there.
    let (c, d) = (at(&u, 30.0, 40.0), at(&u, 30.0, 50.0));
    stroke(&mut u, c, d);
    assert_eq!(stored(&u, id, 30, 20), INK);
    assert_eq!(stored(&u, id, 30, 45), INK);
}

#[test]
fn strokes_drawn_before_the_renderer_is_ready_are_kept_and_painted_in_order() {
    let (mut u, fake, id) = painting(64, 64);
    fake.0.borrow_mut().progress = Some(Progress::Starting);
    u.app.run("paint.mode", json!({"id": id.0}));
    frames(&mut u, 3);
    assert_eq!(u.app.paint.mode, Mode::Edit(id));
    assert!(u.app.paint.open.is_none());
    let before = undo_steps(&u);
    // Two strokes that cross: the second, lighter one must end up on top.
    let (a, b) = (at(&u, 10.0, 30.0), at(&u, 50.0, 30.0));
    stroke(&mut u, a, b);
    u.app.paint.color = [200, 40, 40];
    assert!(matches!(u.app.paint.waiting.first(), Some((layer, super::Job::Stroke(_))) if *layer == id));
    let (c, d) = (at(&u, 30.0, 10.0), at(&u, 30.0, 50.0));
    stroke(&mut u, c, d);
    assert_eq!(u.app.paint.waiting.len(), 2);
    assert_eq!(stored(&u, id, 30, 30), [0; 4]);
    assert_eq!(undo_steps(&u), before);
    // A third one is under the pointer when the renderer comes.
    u.app.paint.color = [40, 200, 40];
    let (e, f) = (at(&u, 10.0, 55.0), at(&u, 50.0, 55.0));
    drag_to(&mut u, e, f);
    fake.0.borrow_mut().progress = None;
    frames(&mut u, 2);
    assert!(u.app.paint.waiting.is_empty());
    assert_eq!(stored(&u, id, 12, 30), INK);
    assert_eq!(stored(&u, id, 30, 30), [200, 40, 40, 255], "the later stroke is on top");
    assert_eq!(undo_steps(&u), before + 2, "each its own undo step");
    assert_eq!(shown(&mut u, 12, 55), vec![40, 200, 40, 255], "the stroke under the pointer is painted from its first sample");
    press(&mut u, f, false);
    u.frame(vec![]);
    assert_eq!(stored(&u, id, 48, 55), [40, 200, 40, 255]);
    assert_eq!(undo_steps(&u), before + 3);
}

#[test]
fn strokes_still_waiting_when_the_mode_is_left_are_painted_later() {
    let (mut u, fake, id) = painting(64, 64);
    fake.0.borrow_mut().progress = Some(Progress::Starting);
    u.app.run("paint.mode", json!({"id": id.0}));
    frames(&mut u, 3);
    let (a, b) = (at(&u, 10.0, 30.0), at(&u, 50.0, 30.0));
    stroke(&mut u, a, b);
    key(&mut u, Key::Escape);
    assert_eq!(u.app.paint.mode, Mode::Off);
    assert_eq!(stored(&u, id, 30, 30), [0; 4]);
    fake.0.borrow_mut().progress = None;
    frames(&mut u, 2);
    assert_eq!(stored(&u, id, 30, 30), INK, "no stroke is lost");
    assert_eq!(u.app.paint.mode, Mode::Off);
}

#[test]
fn a_renderer_that_cannot_start_says_so_and_ends_the_mode() {
    let (mut u, fake, id) = painting(64, 64);
    fake.0.borrow_mut().progress = Some(Progress::Failed("no GPU here".to_string()));
    u.app.run("paint.mode", json!({"id": id.0}));
    frames(&mut u, 2);
    assert_eq!(u.app.paint.mode, Mode::Off);
    let toast = u.app.ui.toast.as_ref().map(|t| t.0.clone()).unwrap_or_default();
    assert!(toast.contains("no GPU here"), "{toast}");
}

#[test]
fn esc_under_a_stroke_drops_the_stroke_only() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    let before = undo_steps(&u);
    let (a, b) = (at(&u, 10.0, 20.0), at(&u, 50.0, 20.0));
    drag_to(&mut u, a, b);
    assert_eq!(shown(&mut u, 30, 20), INK.to_vec());
    key(&mut u, Key::Escape);
    assert_eq!(u.app.paint.mode, Mode::Edit(id), "still painting");
    assert_eq!(shown(&mut u, 30, 20), vec![0; 4]);
    press(&mut u, b, false);
    u.frame(vec![]);
    assert_eq!(stored(&u, id, 30, 20), [0; 4]);
    assert_eq!(undo_steps(&u), before);
}

#[test]
fn keys_pick_brush_and_eraser_and_size_it_and_leave_the_design_tools_alone() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    let tool = u.app.session.tool.tool;
    key(&mut u, Key::E);
    assert_eq!(u.app.paint.tool, Tool::Eraser);
    key(&mut u, Key::B);
    assert_eq!(u.app.paint.tool, Tool::Brush);
    let size = u.app.paint.tip().unwrap().size;
    key(&mut u, Key::CloseBracket);
    assert!(u.app.paint.tip().unwrap().size > size);
    key(&mut u, Key::OpenBracket);
    assert_eq!(u.app.paint.tip().unwrap().size, size);
    // R is the rectangle tool, Delete deletes the layer: not while a painting is open.
    key(&mut u, Key::R);
    key(&mut u, Key::Delete);
    assert_eq!(u.app.session.tool.tool, tool);
    assert_eq!(u.app.paint.mode, Mode::Edit(id));
    assert!(super::is_paint_layer(&u.app, id));
    // The eraser takes paint away.
    let (a, b) = (at(&u, 10.0, 20.0), at(&u, 50.0, 20.0));
    stroke(&mut u, a, b);
    assert_eq!(stored(&u, id, 30, 20), INK);
    key(&mut u, Key::E);
    stroke(&mut u, a, b);
    assert_eq!(stored(&u, id, 30, 20), [0; 4]);
}

#[test]
fn a_click_with_no_painting_yet_makes_one_of_the_chosen_size_and_opens_it() {
    let mut u = Ui::new(Session::new());
    let fake = Fake::default();
    u.app.paint.studio = Box::new(fake.clone());
    u.app.run("paint.mode", json!({}));
    frames(&mut u, 2);
    assert_eq!(u.app.paint.mode, Mode::New);
    u.app.paint.new_size = [300, 200];
    let p = u.app.canvas.rect.center();
    u.frame(vec![Event::PointerMoved(p)]);
    press(&mut u, p, true);
    press(&mut u, p, false);
    frames(&mut u, 2);
    let [id] = u.app.session.selection()[..] else { panic!("one layer is selected") };
    assert_eq!(u.app.paint.mode, Mode::Edit(id));
    let layer = super::layer_of(&u.app, id).unwrap();
    assert_eq!((layer.width, layer.height), (300, 200));
    assert_eq!(fake.0.borrow().opened, vec![(300, 200)]);
    // Its middle is where the click was.
    let corner = u.app.session.doc().unwrap().world_transform(id) * figcraft_geom::Point::new(0.0, 0.0);
    let mid = u.app.to_page(p);
    assert!((corner.x + 150.0 - mid.x).abs() <= 1.0 && (corner.y + 100.0 - mid.y).abs() <= 1.0);
}

#[test]
fn a_layer_resized_while_open_gets_a_board_of_the_new_size() {
    let (mut u, fake, id) = painting(64, 64);
    open(&mut u, id);
    let (a, b) = (at(&u, 10.0, 20.0), at(&u, 50.0, 20.0));
    stroke(&mut u, a, b);
    u.app.run("node.set", json!({"id": id.0, "props": {"width": 100.0}}));
    frames(&mut u, 2);
    assert_eq!(u.app.paint.mode, Mode::Edit(id));
    assert_eq!(fake.0.borrow().opened, vec![(64, 64), (100, 64)]);
    assert_eq!(shown(&mut u, 30, 20), INK.to_vec(), "what was painted is on the new board");
    assert_eq!(shown(&mut u, 90, 20), vec![0; 4]);
}

#[test]
fn the_canvas_picture_leaves_the_open_layer_out_while_it_is_drawn_live() {
    let (mut u, _, id) = painting(64, 64);
    let doc = u.app.session.ds().unwrap().doc.clone();
    assert!(std::sync::Arc::ptr_eq(&super::view(&mut u.app.paint, doc.clone()), &doc), "nothing is open: the document as it is");
    open(&mut u, id);
    let (a, b) = (at(&u, 10.0, 20.0), at(&u, 50.0, 20.0));
    stroke(&mut u, a, b);
    let doc = u.app.session.ds().unwrap().doc.clone();
    let shown = super::view(&mut u.app.paint, doc.clone());
    let clear = figcraft_paint::PaintLayer::load(&shown.node(id).unwrap().plugin_data).unwrap();
    assert!(clear.is_clear() && (clear.width, clear.height) == (64, 64));
    assert!(!super::layer_of(&u.app, id).unwrap().is_clear(), "the document itself keeps its paint");
    assert!(std::sync::Arc::ptr_eq(&super::view(&mut u.app.paint, doc.clone()), &shown), "the same picture while nothing changes");
    key(&mut u, Key::Escape);
    assert!(std::sync::Arc::ptr_eq(&super::view(&mut u.app.paint, doc.clone()), &doc));
}

#[test]
fn another_mode_or_selection_ends_paint_mode() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    u.app.run("select.none", json!({}));
    frames(&mut u, 2);
    assert_eq!(u.app.paint.mode, Mode::Off);
    open(&mut u, id);
    let sprite = u.app.run("pixel.create", json!({"x": 200, "y": 0, "width": 8, "height": 8, "scale": 4})).unwrap()["id"].as_u64().unwrap();
    u.app.run("pixel.mode", json!({"id": sprite}));
    frames(&mut u, 2);
    assert_eq!(u.app.paint.mode, Mode::Off);
    assert_eq!(u.app.pixel.mode, crate::game::pixel::Mode::Edit(NodeId(sprite)));
    // And back: Paint mode ends Pixel mode.
    u.app.run("paint.mode", json!({"id": id.0}));
    frames(&mut u, 2);
    assert_eq!(u.app.paint.mode, Mode::Edit(id));
    assert_eq!(u.app.pixel.mode, crate::game::pixel::Mode::Off);
}

#[test]
fn the_brush_command_sets_what_the_next_stroke_is_painted_with() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    u.app.run("paint.brush", json!({"size": 4, "color": "#c81e1e", "opacity": 0.5}));
    let tip = u.app.paint.tip().unwrap().clone();
    assert_eq!((tip.size, u.app.paint.color, tip.opacity), (4.0, [200, 30, 30], 0.5));
    let (a, b) = (at(&u, 10.0, 20.0), at(&u, 50.0, 20.0));
    stroke(&mut u, a, b);
    assert_eq!(stored(&u, id, 34, 20), [200, 30, 30, 128]);
    assert_eq!(stored(&u, id, 34, 26), [0; 4], "a 4 pixel brush does not reach that far");
    // A tool named with a size: the tool is in hand and the size is its own.
    u.app.run("paint.brush", json!({"eraser": true, "size": 30}));
    assert_eq!(u.app.paint.tool, Tool::Eraser);
    assert_eq!(u.app.paint.tip().unwrap().size, 30.0);
    u.app.run("paint.brush", json!({"tool": "brush"}));
    assert_eq!(u.app.paint.tip().unwrap().size, 4.0, "the brush kept its own");
    u.app.run("paint.brush", json!({"tool": "fill", "tolerance": 0.3}));
    assert_eq!((u.app.paint.tool, u.app.paint.tolerance), (Tool::Fill, 0.3));
}

#[test]
fn the_keys_and_the_pill_pick_the_five_tools() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    for (k, tool) in [(Key::E, Tool::Eraser), (Key::S, Tool::Smudge), (Key::G, Tool::Fill), (Key::I, Tool::Eyedropper), (Key::B, Tool::Brush)] {
        key(&mut u, k);
        assert_eq!(u.app.paint.tool, tool);
        assert_eq!(u.app.paint.mode, Mode::Edit(id), "{k:?} is Paint mode's, not a design tool's");
    }
    for tool in [Tool::Smudge, Tool::Fill, Tool::Eyedropper, Tool::Eraser, Tool::Brush] {
        let p = super::panel::tool_button(&u.app, tool);
        click(&mut u, p);
        assert_eq!(u.app.paint.tool, tool, "{}", tool.label());
        // (the pill is as wide as the tool's options: its buttons are found again)
        assert_eq!(button(&mut u, tool.label()), super::panel::tool_button(&u.app, tool));
    }
    assert_eq!(undo_steps(&u), 1, "picking tools paints nothing");
}

#[test]
fn the_brush_the_eraser_and_the_smudge_each_keep_their_own_size_and_opacity() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    let tip = |u: &Ui| u.app.paint.tip().map(|t| (t.size, t.opacity));
    assert_eq!(tip(&u), Some((12.0, 1.0)));
    key(&mut u, Key::CloseBracket);
    key(&mut u, Key::Num4);
    assert_eq!(tip(&u), Some((14.0, 0.4)));
    key(&mut u, Key::E);
    assert_eq!(tip(&u), Some((24.0, 1.0)), "the eraser has its own");
    key(&mut u, Key::OpenBracket);
    key(&mut u, Key::S);
    key(&mut u, Key::Num7);
    assert_eq!(tip(&u), Some((24.0, 0.7)));
    key(&mut u, Key::E);
    assert_eq!(tip(&u), Some((22.0, 1.0)));
    key(&mut u, Key::B);
    assert_eq!(tip(&u), Some((14.0, 0.4)));
    key(&mut u, Key::Num0);
    assert_eq!(tip(&u), Some((14.0, 1.0)), "0 is all of it");
    // The fill and the eyedropper draw no stroke: the keys leave the others' settings alone.
    key(&mut u, Key::G);
    key(&mut u, Key::CloseBracket);
    key(&mut u, Key::Num2);
    assert_eq!(tip(&u), None);
    key(&mut u, Key::B);
    assert_eq!(tip(&u), Some((14.0, 1.0)));
}

#[test]
fn the_smudge_reaches_the_renderer_as_a_smudge_with_its_own_size() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    key(&mut u, Key::S);
    key(&mut u, Key::Num5);
    let before = undo_steps(&u);
    let (a, b) = (at(&u, 10.0, 30.0), at(&u, 50.0, 30.0));
    stroke(&mut u, a, b);
    assert_eq!(stored(&u, id, 30, 30), [SMUDGED[0], SMUDGED[1], SMUDGED[2], 128]);
    assert_eq!(stored(&u, id, 30, 40), [SMUDGED[0], SMUDGED[1], SMUDGED[2], 128], "24 pixels wide, as the smudge is");
    assert_eq!(stored(&u, id, 30, 50), [0; 4]);
    assert_eq!(undo_steps(&u), before + 1);
}

#[test]
fn a_fill_pours_the_colour_where_it_is_clicked_and_is_one_undo_step() {
    let (mut u, fake, id) = painting(64, 64);
    open(&mut u, id);
    // A line from side to side: the layer is two areas.
    u.app.run("paint.brush", json!({"size": 16}));
    let (a, b) = (at(&u, -4.0, 30.0), at(&u, 70.0, 30.0));
    stroke(&mut u, a, b);
    assert_eq!(stored(&u, id, 2, 30), INK);
    let before = undo_steps(&u);
    u.app.run("paint.brush", json!({"tool": "fill", "color": "#c81e1e", "tolerance": 0.25}));
    let p = at(&u, 20.5, 10.5);
    click(&mut u, p);
    assert_eq!(fake.0.borrow().fills, vec![((20, 10), 0.25)]);
    assert_eq!(stored(&u, id, 5, 5), [200, 30, 30, 255]);
    assert_eq!(stored(&u, id, 60, 20), [200, 30, 30, 255]);
    assert_eq!(stored(&u, id, 20, 30), INK, "the line stays");
    assert_eq!(stored(&u, id, 20, 50), [0; 4], "the area past the line stays clear");
    assert_eq!(undo_steps(&u), before + 1, "one fill, one undo step");
    assert!(fake.0.borrow().uploads.is_empty(), "the board already had what was stored");
    // The same colour again changes nothing; a click off the layer asks for no fill.
    click(&mut u, p);
    let off = at(&u, 80.0, 10.0);
    click(&mut u, off);
    assert_eq!(undo_steps(&u), before + 1);
    assert_eq!(fake.0.borrow().fills.len(), 2);
    assert_eq!(u.app.paint.mode, Mode::Edit(id));
    // Undo takes the fill away, on the board too.
    u.app.run("edit.undo", json!({}));
    frames(&mut u, 2);
    assert_eq!(stored(&u, id, 5, 5), [0; 4]);
    assert_eq!(shown(&mut u, 5, 5), vec![0; 4]);
    assert_eq!(shown(&mut u, 20, 30), INK.to_vec());
}

#[test]
fn a_fill_asked_for_before_the_renderer_is_ready_waits_its_turn() {
    let (mut u, fake, id) = painting(64, 64);
    fake.0.borrow_mut().progress = Some(Progress::Starting);
    u.app.run("paint.mode", json!({"id": id.0}));
    frames(&mut u, 3);
    u.app.run("paint.brush", json!({"size": 16}));
    let before = undo_steps(&u);
    // The line that bounds the fill is drawn first, the fill clicked after it.
    let (a, b) = (at(&u, -4.0, 30.0), at(&u, 70.0, 30.0));
    stroke(&mut u, a, b);
    u.app.run("paint.brush", json!({"tool": "fill", "color": "#c81e1e"}));
    let p = at(&u, 20.5, 10.5);
    click(&mut u, p);
    assert_eq!(u.app.paint.waiting.len(), 2);
    assert_eq!(undo_steps(&u), before);
    fake.0.borrow_mut().progress = None;
    frames(&mut u, 2);
    assert!(u.app.paint.waiting.is_empty());
    assert_eq!(stored(&u, id, 20, 10), [200, 30, 30, 255]);
    assert_eq!(stored(&u, id, 20, 30), INK);
    assert_eq!(stored(&u, id, 20, 50), [0; 4], "the fill came after the line that bounds it");
    assert_eq!(undo_steps(&u), before + 2);
}

#[test]
fn the_eyedropper_takes_the_colour_the_page_shows_and_alt_holds_it_with_any_tool() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    red_block(&mut u, id);
    let before = undo_steps(&u);
    let ink = u.app.paint.color;
    key(&mut u, Key::I);
    let on_red = at(&u, 30.0, 30.0);
    click(&mut u, on_red);
    assert_eq!(u.app.paint.color, [200, 30, 30]);
    assert_eq!(u.app.paint.tool, Tool::Eyedropper, "it stays in hand");
    // Alt with the brush: the colour is taken, nothing is painted, and the brush is still in hand.
    u.app.paint.color = ink;
    key(&mut u, Key::B);
    u.frame_with(vec![Event::PointerMoved(on_red)], ALT);
    assert!(u.app.paint.picking);
    for pressed in [true, false] {
        let button = Event::PointerButton { pos: on_red, button: PointerButton::Primary, pressed, modifiers: ALT };
        u.frame_with(vec![Event::PointerMoved(on_red), button], ALT);
    }
    assert_eq!(u.app.paint.color, [200, 30, 30]);
    assert!(u.app.paint.drawing.is_none());
    u.frame(vec![Event::PointerMoved(on_red)]);
    assert!(!u.app.paint.picking);
    assert_eq!(u.app.paint.tool, Tool::Brush);
    assert_eq!(undo_steps(&u), before, "taking a colour is no change to the file");
    // And it paints in the colour taken.
    let (a, b) = (at(&u, 10.0, 55.0), at(&u, 50.0, 55.0));
    stroke(&mut u, a, b);
    assert_eq!(stored(&u, id, 30, 55), [200, 30, 30, 255]);
}

#[test]
fn the_colour_is_set_in_graybox_own_picker() {
    use crate::colorpicker::PickerTarget;
    use crate::game::pixel::colors::{PAINT, picker_paint, picker_write};
    let (mut u, _, id) = painting(64, 64);
    assert!(picker_paint(&u.app, PAINT).is_none(), "no Paint colour to pick outside Paint mode");
    open(&mut u, id);
    let p = button(&mut u, "Colour");
    click(&mut u, p);
    assert_eq!(u.app.ui.picker, Some(PickerTarget::Pixel { which: PAINT }));
    let shown = picker_paint(&u.app, PAINT).and_then(|p| p.solid_color()).map(|c| c.to_rgba8());
    let [r, g, b] = u.app.paint.color;
    assert_eq!(shown, Some([r, g, b, 255]), "the picker opens on the colour in hand");
    let red = figcraft_color::Paint::solid(figcraft_color::Color::from_rgba8(200, 30, 30, 255));
    picker_write(&mut u.app, PAINT, &red, false);
    assert_eq!(u.app.paint.color, [200, 30, 30]);
    // Esc closes the picker and leaves the painting open.
    key(&mut u, Key::Escape);
    assert_eq!(u.app.ui.picker, None);
    assert_eq!(u.app.paint.mode, Mode::Edit(id));
}

#[test]
fn the_mode_switchers_paint_goes_to_the_brushes_and_its_switch_to_the_vector_pencil_and_back() {
    use figcraft_engine::ToolId;
    let mut u = Ui::new(Session::new());
    let fake = Fake::default();
    u.app.paint.studio = Box::new(fake.clone());
    frames(&mut u, 2);
    let paint = button(&mut u, "Paint");
    click(&mut u, paint);
    assert_eq!(u.app.paint.mode, Mode::New, "Paint is brushes on a painting first");
    // The switch over the pill: Vector is the pencil, in the app's own toolbar.
    let vector = button(&mut u, super::panel::KIND_VECTOR);
    assert_eq!(vector, super::panel::kind_button(&u.app, Kind::Vector));
    click(&mut u, vector);
    assert_eq!((u.app.paint.mode, u.app.session.tool.tool, u.app.paint.kind), (Mode::Off, ToolId::Pencil, Kind::Vector));
    // Design and back to Paint: it is the pencil again, as it was last.
    let design = button(&mut u, "Design");
    click(&mut u, design);
    assert_eq!(u.app.session.tool.tool, ToolId::Move);
    let paint = button(&mut u, "Paint");
    click(&mut u, paint);
    assert_eq!((u.app.paint.mode, u.app.session.tool.tool), (Mode::Off, ToolId::Pencil));
    // The switch is over the app's toolbar while the pencil is in hand: Pixel goes to the brushes.
    let pixel = button(&mut u, super::panel::KIND_PIXEL);
    assert_eq!(pixel, super::panel::kind_button(&u.app, Kind::Pixel));
    let layers = u.app.session.doc().unwrap().nodes().count();
    click(&mut u, pixel);
    assert_eq!((u.app.paint.mode, u.app.session.tool.tool, u.app.paint.kind), (Mode::New, ToolId::Move, Kind::Pixel));
    assert_eq!(u.app.session.doc().unwrap().nodes().count(), layers, "the click on the switch drew nothing under it");
    // With a painting selected, Paint opens it.
    key(&mut u, Key::Escape);
    let id = u.app.run("paint.create", json!({"x": 0, "y": 0, "width": 64, "height": 64})).unwrap()["id"].as_u64().unwrap();
    frames(&mut u, 2);
    let paint = button(&mut u, "Paint");
    click(&mut u, paint);
    assert_eq!(u.app.paint.mode, Mode::Edit(NodeId(id)));
}

#[test]
fn the_switch_shows_only_with_paint_mode_or_the_vector_pencil() {
    let mut u = Ui::new(Session::new());
    u.app.paint.studio = Box::new(Fake::default());
    u.ctx.enable_accesskit();
    let shown = |u: &mut Ui| {
        u.frame(vec![]);
        let out = u.frame_output(vec![]);
        let nodes = out.platform_output.accesskit_update.expect("an AccessKit update").nodes;
        nodes.iter().any(|(_, n)| n.label() == Some(super::panel::KIND_VECTOR))
    };
    assert!(!shown(&mut u), "not with the Move tool");
    u.app.run("tool.set", json!({"tool": "pencil"}));
    assert!(shown(&mut u));
    u.app.run("tool.set", json!({"tool": "eraser"}));
    assert!(shown(&mut u));
    u.app.run("tool.set", json!({"tool": "rectangle"}));
    assert!(!shown(&mut u));
    u.app.run("paint.mode", json!({}));
    assert!(shown(&mut u), "over Paint mode's own pill");
}

#[test]
fn the_first_ink_is_the_one_that_shows_on_the_page_behind_the_painting() {
    let (mut u, _, id) = painting(64, 64);
    u.app.run("page.setBackground", json!({"color": "#101014"}));
    open(&mut u, id);
    assert_eq!(u.app.paint.color, [0xf2, 0xf2, 0xf2], "light ink on a dark page");
    super::leave(&mut u.app);
    u.app.run("page.setBackground", json!({"color": "#f5f5f5"}));
    open(&mut u, id);
    assert_eq!(u.app.paint.color, [0x1b, 0x1d, 0x29], "dark ink on a light page");
    // A colour that was chosen is nobody's to change.
    u.app.run("paint.brush", json!({"color": "#c81e1e"}));
    super::leave(&mut u.app);
    u.app.run("page.setBackground", json!({"color": "#101014"}));
    open(&mut u, id);
    assert_eq!(u.app.paint.color, [200, 30, 30]);
}

/// The browser build: a painting shows as it is and can't be painted on.
#[test]
fn where_there_is_no_brush_renderer_a_painting_is_shown_and_left_as_it_is() {
    let (mut u, _, id) = painting(64, 64);
    u.app.run("paint.put", json!({"id": id.0, "x": 0, "y": 0, "width": 1, "height": 1, "pixels": "yB4e/w=="}));
    u.app.paint.studio = Box::new(super::board::Unavailable);
    let before = undo_steps(&u);
    frames(&mut u, 2);
    // The double-click that opens a painting in the desktop app says why it does not here.
    let p = at(&u, 30.0, 30.0);
    u.app.run("select.set", json!({"ids": [id.0]}));
    frames(&mut u, 2);
    u.frame(vec![Event::PointerMoved(p)]);
    for pressed in [true, false, true, false] {
        press(&mut u, p, pressed);
    }
    frames(&mut u, 3);
    assert_eq!(u.app.paint.mode, Mode::Off);
    let toast = u.app.ui.toast.as_ref().map(|t| t.0.clone()).unwrap_or_default();
    assert!(toast.contains("desktop app only"), "{toast}");
    // Nothing waits to be painted, and the picture is the one the file has.
    assert!(u.app.paint.waiting.is_empty() && u.app.paint.drawing.is_none());
    assert_eq!(stored(&u, id, 0, 0), [200, 30, 30, 255]);
    assert_eq!(stored(&u, id, 30, 20), [0; 4]);
    assert_eq!(undo_steps(&u), before);
}

/// What the Design panel names: every label a screen reader finds there.
fn labels(u: &mut Ui) -> Vec<String> {
    u.ctx.enable_accesskit();
    u.frame(vec![]);
    let out = u.frame_output(vec![]);
    let nodes = out.platform_output.accesskit_update.expect("an AccessKit update").nodes;
    nodes.iter().filter_map(|(_, n)| n.label().map(str::to_owned)).collect()
}

#[test]
fn the_design_panel_calls_a_paint_layer_a_painting_and_offers_no_corner_radius() {
    let (mut u, _, id) = painting(64, 64);
    let rect = u.app.run("shape.rectangle", json!({"x": 100, "y": 0, "width": 40, "height": 40})).unwrap()["id"].as_u64().unwrap();
    let other = u.app.run("paint.create", json!({"x": 200, "y": 0, "width": 32, "height": 32})).unwrap()["id"].as_u64().unwrap();
    let doc = u.app.session.doc().unwrap();
    let label = |sel: &[NodeId]| super::kind_label(doc, sel, "Mixed");
    assert_eq!(label(&[id]).as_deref(), Some("Painting"));
    assert_eq!(label(&[id, NodeId(other)]).as_deref(), Some("Paintings"));
    assert_eq!(label(&[NodeId(rect)]), None, "a rectangle is named as the panel names it");
    assert_eq!(label(&[id, NodeId(rect)]).as_deref(), Some("Mixed"), "not \"Rectangles\"");
    assert_eq!(label(&[]), None);
    // The panel: a rectangle has a corner radius to set, a painting has not.
    let radius = |u: &mut Ui| labels(u).iter().any(|l| l.contains("Corner radius"));
    u.app.run("select.set", json!({"ids": [rect]}));
    frames(&mut u, 2);
    assert!(radius(&mut u), "a rectangle rounds its corners");
    u.app.run("select.set", json!({"ids": [id.0]}));
    frames(&mut u, 2);
    assert!(!radius(&mut u), "a painting does not");
    u.app.run("select.set", json!({"ids": [id.0, rect]}));
    frames(&mut u, 2);
    assert!(!radius(&mut u), "nor a painting among other layers");
}
