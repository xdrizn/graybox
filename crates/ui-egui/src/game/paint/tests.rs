//! Paint mode driven with raw input like a person would, on a plain stand-in for the brush renderer
//! (a stroke paints a square of its size at each sample): opening a paint layer, a stroke that
//! shows while it is drawn and is one undo step, undo sent back to the board, strokes drawn before
//! the renderer is ready, the keys, a new painting; the five tools (brush, eraser, smudge, fill,
//! eyedropper), each drawing tool's own size and opacity, the colour, and the Pixel / Vector switch;
//! the brush list (the real library, with stand-in previews): a brush for each tool, the search,
//! the brushes used last, brush files imported and removed, and what the preferences keep; the
//! pen (touches that carry pressure, as a tablet's pen arrives): its pressure in the stroke, the
//! pressure curve, and the readout that says whether pressure is arriving; strokes steadied
//! (smoothed, or pulled on a string), painted ones and the vector pencil's, and the chip that
//! sets how; a layer's alpha lock and its clipping mask, and Paint mode entered with a shape or a
//! frame selected, which paints inside it.

use std::cell::RefCell;
use std::rc::Rc;

use egui::{Event, Key, Modifiers, PointerButton, Pos2};
use figcraft_doc::NodeId;
use figcraft_engine::Session;
use figcraft_paint::{Raster, Rect, Sample, Stroke};
use serde_json::json;

use super::board::{Imported, Preview, ShelfSet};
use super::pen::{self, Heard};
use super::steady::{self, Way};
use super::{Board, Kind, Mode, Progress, Studio, Tool, brushes, layers, panel};
use crate::layers_drag_tests::Ui;

// (G18.11: a painting's resolution)
#[path = "resolution_tests.rs"]
mod resolution;
#[path = "select_tests.rs"]
mod select;
#[path = "stack_tests.rs"]
mod stack;
#[path = "vector_tests.rs"]
mod vector;

// (G20.4: the colour panel pinned while painting)
#[path = "colour_tests.rs"]
mod colour;

// (G20.7: Shift and straight lines)
#[path = "line_tests.rs"]
mod line;

// (G20.9: painting stays light)
#[path = "light_tests.rs"]
mod light;

// (G20.8: paint layers listed under their shape in the left Layers panel)
#[path = "nest_tests.rs"]
mod nest;

/// What the stand-in renderer was asked, for the tests to look at and steer.
#[derive(Default)]
pub(crate) struct State {
    /// How far it says it is (None: ready).
    pub(crate) progress: Option<Progress>,
    pub(crate) woken: bool,
    /// How often it was waited for, and whether it is ready by the end of a wait.
    pub(crate) waited: usize,
    pub(crate) ready_when_waited_for: bool,
    /// The sizes of the boards it made, and the boxes uploaded to them.
    pub(crate) opened: Vec<(u32, u32)>,
    pub(crate) uploads: Vec<Rect>,
    /// The boxes read back from its boards (G20.9).
    pub(crate) reads: Vec<Rect>,
    /// The fills asked of its boards: the pixel and the tolerance.
    pub(crate) fills: Vec<((u32, u32), f32)>,
    /// Whether each stroke begun and each fill asked for came with the layer's alpha lock.
    pub(crate) locks: Vec<bool>,
    /// The brush of each stroke its boards began.
    pub(crate) begun: Vec<String>,
    /// Each stroke its boards began: whether it was a pen's, and its samples' pressures.
    pub(crate) strokes: Vec<(bool, Vec<f32>)>,
    /// Where each stroke its boards began went: its samples, in the layer's pixels.
    pub(crate) paths: Vec<Vec<[f32; 2]>>,
    /// The brush library (the real one, read when first asked for) and how often it changed.
    library: Option<figcraft_paint_gpu::library::Library>,
    version: u64,
    /// How often the library was read whole.
    pub(crate) shelf_reads: usize,
    /// Where it was told to keep imported files.
    pub(crate) kept_in: Option<Option<std::path::PathBuf>>,
    imported: Vec<Imported>,
    /// The previews asked for now, and every key ever asked for.
    wanted: Vec<String>,
    pub(crate) previews_asked: Vec<String>,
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

    fn wait(&mut self, _: std::time::Duration) -> Progress {
        let mut state = self.0.borrow_mut();
        state.waited += 1;
        if state.ready_when_waited_for {
            state.progress = None;
        }
        state.progress.clone().unwrap_or(Progress::Ready)
    }

    fn open(&mut self, pixels: &Raster) -> Result<Box<dyn Board>, String> {
        self.0.borrow_mut().opened.push((pixels.width(), pixels.height()));
        Ok(Box::new(Plain { layer: pixels.clone(), open: None, mask: None, state: self.0.clone() }))
    }

    fn shelf_version(&self) -> u64 {
        self.0.borrow().version
    }

    fn shelf(&self) -> Vec<ShelfSet> {
        let mut state = self.0.borrow_mut();
        state.shelf_reads += 1;
        let library = state.library.get_or_insert_with(figcraft_paint_gpu::library::Library::stock);
        let set = |s: &figcraft_paint_gpu::library::Set| ShelfSet {
            name: s.name.clone(),
            file: s.file.clone(),
            brushes: s.brushes.iter().map(|b| (b.key.clone(), b.name.clone())).collect(),
        };
        library.sets().iter().map(set).collect()
    }

    fn keep_in(&mut self, dir: Option<std::path::PathBuf>) {
        self.0.borrow_mut().kept_in = Some(dir);
    }

    /// Read at once (the app's renderer reads on a thread of its own).
    fn import(&mut self, path: std::path::PathBuf) {
        use figcraft_paint_gpu::library;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let read =
            std::fs::read(&path).map_err(|e| format!("\"{name}\" could not be read ({e})")).and_then(|bytes| library::read_noting(&name, &bytes));
        let mut state = self.0.borrow_mut();
        let outcome = match read {
            Ok((read, plain)) => {
                let sets = read.iter().map(|(set, _)| set.clone()).collect();
                let brushes = state.library.get_or_insert_with(library::Library::stock).add_file(&name, read);
                state.version += 1;
                Imported::Done { file: name, sets, brushes, plain }
            }
            Err(why) => Imported::Refused(why),
        };
        state.imported.push(outcome);
    }

    fn importing(&self) -> bool {
        false
    }

    fn imported(&mut self) -> Vec<Imported> {
        std::mem::take(&mut self.0.borrow_mut().imported)
    }

    fn remove(&mut self, file: &str) -> Result<(), String> {
        let mut state = self.0.borrow_mut();
        if !state.library.as_mut().is_some_and(|l| l.remove_file(file)) {
            return Err(format!("\"{file}\" is not an imported brush file"));
        }
        state.version += 1;
        Ok(())
    }

    fn want_previews(&mut self, keys: Vec<String>, _: &egui::Context) {
        let mut state = self.0.borrow_mut();
        state.previews_asked.extend(keys.iter().cloned());
        state.wanted = keys;
    }

    /// Every preview asked for is there by the next frame: two pixels of ink.
    fn previews(&mut self) -> Vec<(String, Option<Preview>)> {
        let wanted = std::mem::take(&mut self.0.borrow_mut().wanted);
        wanted.into_iter().map(|key| (key, Some(Preview { size: [2, 1], ink: vec![255, 128] }))).collect()
    }
}

/// A layer in plain memory and the stroke open on it (its settings, the layer with it, its reach).
struct Plain {
    layer: Raster,
    open: Option<(Stroke, Raster, Option<Rect>)>,
    /// The layer's selection: a stroke that ends and a fill change only what it selects.
    mask: Option<figcraft_paint::Mask>,
    state: Rc<RefCell<State>>,
}

impl Plain {
    /// Makes the layer `after` inside box `reach`, as far as the selection lets it.
    fn take(&mut self, after: &Raster, reach: Option<Rect>) {
        let Some(reach) = reach.map(|r| r.intersect(self.layer.bounds())).filter(|r| !r.is_empty()) else { return };
        let (Some(was), Some(now)) = (self.layer.crop(reach), after.crop(reach)) else { return };
        let kept = match &self.mask {
            Some(mask) => mask.confine(reach.x, reach.y, &was, &now).unwrap_or(was),
            None => now,
        };
        self.layer.put(i64::from(reach.x), i64::from(reach.y), &kept);
    }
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
        self.state.borrow_mut().begun.push(stroke.brush.clone());
        self.state.borrow_mut().locks.push(stroke.lock);
        self.state.borrow_mut().strokes.push((stroke.pen, Vec::new()));
        self.state.borrow_mut().paths.push(Vec::new());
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
        if let Some((_, pressures)) = self.state.borrow_mut().strokes.last_mut() {
            pressures.extend(samples.iter().map(|s| s.pressure));
        }
        if let Some(path) = self.state.borrow_mut().paths.last_mut() {
            path.extend(samples.iter().map(|s| [s.x, s.y]));
        }
        let mut fresh = None;
        for s in samples {
            let (x, y) = ((s.x - stroke.size / 2.0).floor() as i64, (s.y - stroke.size / 2.0).floor() as i64);
            if stroke.lock {
                // a locked layer: only what is painted takes the ink, and keeps its coverage
                for (dx, dy) in (0..side).flat_map(|dx| (0..side).map(move |dy| (dx, dy))) {
                    let (Ok(px), Ok(py)) = (u32::try_from(x + i64::from(dx)), u32::try_from(y + i64::from(dy))) else { continue };
                    let was = picture.pixel(px, py);
                    if px < picture.width() && py < picture.height() && was[3] > 0 {
                        picture.put(i64::from(px), i64::from(py), &Raster::from_rgba(1, 1, vec![ink[0], ink[1], ink[2], was[3]]).unwrap());
                    }
                }
            } else {
                picture.put(x, y, &dab);
            }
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
        self.take(&picture, reach);
        reach
    }

    fn cancel(&mut self) -> Option<Rect> {
        self.open.take()?.2
    }

    /// The pixels joined to `at` that are exactly its colour take `color`, opaque.
    fn fill(&mut self, at: (u32, u32), color: [f32; 3], tolerance: f32, lock: bool) -> Result<Option<Rect>, String> {
        self.state.borrow_mut().fills.push((at, tolerance));
        self.state.borrow_mut().locks.push(lock);
        if self.open.is_some() {
            return Err("a stroke is being drawn".to_string());
        }
        let (w, h) = (self.layer.width(), self.layer.height());
        let [r, g, b] = color.map(|c| (c * 255.0).round() as u8);
        let from = self.layer.pixel(at.0, at.1);
        // (a locked layer keeps its coverage: a clear area stays clear)
        let alpha = if lock { from[3] } else { 255 };
        let to = Raster::from_rgba(1, 1, vec![r, g, b, alpha]).unwrap();
        if from == [r, g, b, alpha] || alpha == 0 {
            return Ok(None);
        }
        let (mut todo, mut reach) = (vec![at], None);
        let mut filled = self.layer.clone();
        while let Some((x, y)) = todo.pop() {
            if filled.pixel(x, y) != from {
                continue;
            }
            filled.put(i64::from(x), i64::from(y), &to);
            reach = super::union(reach, Rect::new(x, y, 1, 1));
            let near = [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)];
            todo.extend(near.into_iter().filter(|(nx, ny)| *nx < w && *ny < h));
        }
        self.take(&filled, reach);
        Ok(reach)
    }

    fn select(&mut self, mask: Option<&figcraft_paint::Mask>) {
        self.mask = mask.cloned();
    }

    fn read(&self, rect: Rect) -> Result<Raster, String> {
        self.state.borrow_mut().reads.push(rect);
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
    // (the app's own stand-in was woken by the file's paint layer: the brush list starts over)
    u.app.paint.picker = brushes::Picker::default();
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

/// The middle of whatever is called `label` (a button that is on or off, a field), found as a
/// screen reader finds it.
fn toggle(u: &mut Ui, label: &str) -> Pos2 {
    u.ctx.enable_accesskit();
    u.frame(vec![]);
    let out = u.frame_output(vec![]);
    let nodes = out.platform_output.accesskit_update.expect("an AccessKit update").nodes;
    let n = nodes.iter().map(|(_, n)| n).find(|n| n.label() == Some(label)).expect(label);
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
    assert!(matches!(u.app.paint.waiting.first(), Some(super::Waiting { layer, job: super::Job::Stroke(_), .. }) if *layer == id));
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
fn the_renderer_is_started_as_the_apps_second_frame_begins_whatever_the_file_holds() {
    let mut u = Ui::new(Session::new());
    let fake = Fake::default();
    u.app.paint.studio = Box::new(fake.clone());
    u.app.paint.frames = 0;
    u.frame(vec![]);
    assert!(!fake.0.borrow().woken, "not before the first frame is on screen");
    u.frame(vec![]);
    assert!(fake.0.borrow().woken, "the file has no painting, and it is started all the same");
}

#[test]
fn a_renderer_that_cannot_start_says_nothing_until_paint_mode_is_entered() {
    let (mut u, fake, id) = painting(64, 64);
    fake.0.borrow_mut().progress = Some(Progress::Failed("no GPU here".to_string()));
    frames(&mut u, 3);
    assert!(fake.0.borrow().woken);
    assert!(u.app.ui.toast.is_none(), "nothing is said to somebody who isn't painting");
    u.app.run("paint.mode", json!({"id": id.0}));
    frames(&mut u, 2);
    let toast = u.app.ui.toast.as_ref().map(|t| t.0.clone()).unwrap_or_default();
    assert!(toast.contains("no GPU here"), "{toast}");
}

/// A painting with one stroke drawn before the renderer was ready, and Paint mode left.
fn left_with_a_stroke_waiting() -> (Ui, Fake, NodeId, Pos2) {
    let (mut u, fake, id) = painting(64, 64);
    fake.0.borrow_mut().progress = Some(Progress::Starting);
    u.app.run("paint.mode", json!({"id": id.0}));
    frames(&mut u, 3);
    let (a, b) = (at(&u, 10.0, 30.0), at(&u, 50.0, 30.0));
    stroke(&mut u, a, b);
    assert!(super::draw::waiting_elsewhere(&u.app).is_empty(), "on the open painting it is drawn with it");
    key(&mut u, Key::Escape);
    assert_eq!(u.app.paint.mode, Mode::Off);
    assert_eq!(stored(&u, id, 30, 30), [0; 4]);
    (u, fake, id, a)
}

#[test]
fn a_stroke_waiting_for_the_renderer_still_shows_as_its_line_once_paint_mode_is_left() {
    let (mut u, fake, id, a) = left_with_a_stroke_waiting();
    {
        let lines = super::draw::waiting_elsewhere(&u.app);
        assert_eq!(lines.len(), 1, "the painting doesn't look empty");
        let (drawn, xf, _) = lines[0];
        let first = drawn.samples.first().expect("the stroke has samples");
        let on_page = xf * figcraft_geom::Point::new(f64::from(first.x), f64::from(first.y));
        assert!(u.app.to_screen(on_page.x, on_page.y).distance(a) < 1.5, "where it was drawn");
    }
    fake.0.borrow_mut().progress = None;
    frames(&mut u, 2);
    assert!(super::draw::waiting_elsewhere(&u.app).is_empty(), "painted: the line gives way to the stroke");
    assert_eq!(stored(&u, id, 30, 30), INK);
}

#[test]
fn an_export_waits_for_the_strokes_still_to_be_painted_and_has_them() {
    let (mut u, fake, id, _) = left_with_a_stroke_waiting();
    let export = json!({"ids": [id.0], "format": "png"});
    // (the engine alone knows nothing of what waits: the painting as it is stored, empty)
    let without = u.app.session.execute("file.export", &export).unwrap();
    assert_eq!(fake.0.borrow().waited, 0);
    fake.0.borrow_mut().ready_when_waited_for = true;
    let with = u.app.run("file.export", export.clone()).expect("exported");
    assert_eq!(fake.0.borrow().waited, 1, "the renderer was waited for");
    assert!(u.app.paint.waiting.is_empty());
    assert_eq!(stored(&u, id, 30, 30), INK, "the stroke was painted before the export ran");
    assert_ne!(with["data"], without["data"], "and the picture exported has it");
    u.app.run("file.export", export);
    assert_eq!(fake.0.borrow().waited, 1, "with nothing waiting, nothing is waited for");
}

#[test]
fn a_stroke_waiting_in_one_file_is_painted_there_and_never_on_another_files_painting() {
    let (mut u, fake, id, _) = left_with_a_stroke_waiting();
    u.app.session.execute("file.new", &json!({})).unwrap();
    let other = u.app.session.execute("paint.create", &json!({"x": 0, "y": 0, "width": 64, "height": 64})).unwrap()["id"].as_u64().unwrap();
    fake.0.borrow_mut().progress = None;
    frames(&mut u, 2);
    assert_eq!(u.app.paint.waiting.len(), 1, "kept for its own file");
    assert_eq!(stored(&u, NodeId(other), 30, 30), [0; 4], "the other file's painting is as it was");
    u.app.session.execute("doc.switch", &json!({"index": 0})).unwrap();
    frames(&mut u, 2);
    assert_eq!(stored(&u, id, 30, 30), INK, "painted once its file is the one open again");
    assert!(u.app.paint.waiting.is_empty());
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

/// The brush list opened from its button in the pill.
fn open_brushes(u: &mut Ui) {
    let p = panel::brush_button(&u.app);
    click(u, p);
    assert!(u.app.paint.picker.open, "the brush button opens the list");
}

/// The key of the brush at `place` in the set shown.
fn listed(u: &Ui, place: usize) -> String {
    let picker = &u.app.paint.picker;
    picker.shelf[picker.set.expect("a set is shown")].brushes[place].0.clone()
}

fn typed(u: &mut Ui, text: &str) {
    u.frame(vec![Event::Text(text.to_string())]);
    u.frame(vec![]);
}

/// A brush set file of this test's own, in a folder of its own under the system's temporary one.
fn brush_file(test: &str, file: &str, set: &str, names: &[&str]) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("graybox-paint-ui-tests-{}-{test}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(file);
    std::fs::write(&path, figcraft_paint_gpu::library::example_set(set, names)).unwrap();
    path
}

#[test]
fn the_colour_stays_where_it_is_whatever_the_tool() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    let first = button(&mut u, "Colour");
    assert_eq!(first, panel::swatch_button(&u.app));
    for tool in Tool::ALL {
        u.app.paint.tool = tool;
        frames(&mut u, 2);
        assert_eq!(button(&mut u, "Colour"), first, "{tool:?}");
    }
    // and so does Done: the pill is as wide for every tool
    u.app.paint.tool = Tool::Brush;
    frames(&mut u, 2);
    let done = button(&mut u, "Done");
    for tool in [Tool::Fill, Tool::Eyedropper, Tool::Smudge] {
        u.app.paint.tool = tool;
        frames(&mut u, 2);
        assert_eq!(button(&mut u, "Done"), done, "{tool:?}");
    }
}

#[test]
fn the_default_brush_is_the_renderers() {
    assert_eq!(brushes::DEFAULT, figcraft_paint_gpu::DEFAULT_BRUSH);
    assert_eq!(brushes::FILES, figcraft_paint_gpu::library::EXTENSIONS);
    assert_eq!(brushes::FILES, figcraft_engine::cmd::paint_layer::BRUSH_FILES);
}

#[test]
fn the_brush_list_shows_the_library_and_a_click_gives_the_tool_that_brush() {
    let (mut u, fake, id) = painting(64, 64);
    open(&mut u, id);
    assert_eq!(fake.0.borrow().shelf_reads, 0, "the library is not read before it is needed");
    open_brushes(&mut u);
    frames(&mut u, 2);
    // the app's own sets, in the library's order; it opens on the set of the brush in hand
    let names: Vec<String> = u.app.paint.picker.shelf.iter().map(|s| s.name.clone()).collect();
    assert_eq!(names.len(), 21, "{names:?}");
    assert_eq!(names[0], "Sketching");
    let on = u.app.paint.picker.set.expect("a set is shown");
    assert!(u.app.paint.picker.shelf[on].brushes.iter().any(|(key, _)| key == brushes::DEFAULT));
    let said = labels(&mut u);
    for name in [brushes::RECENT, "Sketching", "Inking", brushes::IMPORT] {
        assert!(said.iter().any(|l| l == name), "{name} in {said:?}");
    }
    // another set, by its name in the column
    let inking = names.iter().position(|n| n == "Inking").unwrap();
    let p = panel::brush_set(&u.app, inking + 1);
    click(&mut u, p);
    assert_eq!(u.app.paint.picker.set, Some(inking));
    // a click on a brush: the brush tool has it, and the list stays for another look
    let key = listed(&u, 1);
    let p = panel::brush_row(&u.app, 1);
    click(&mut u, p);
    assert_eq!(u.app.paint.tips[0].brush, key);
    assert!(u.app.paint.picker.open);
    assert_eq!(fake.0.borrow().shelf_reads, 1, "the library is read once, not every frame");
    // only the previews in view were asked for, and each once
    let asked = fake.0.borrow().previews_asked.clone();
    assert!(!asked.is_empty() && asked.len() <= 24, "{} previews asked for", asked.len());
    let distinct: std::collections::HashSet<&String> = asked.iter().collect();
    assert_eq!(distinct.len(), asked.len(), "a preview is asked for once: {asked:?}");
    // Esc closes the list and leaves the painting open
    key_press(&mut u, Key::Escape);
    assert!(!u.app.paint.picker.open);
    assert_eq!(u.app.paint.mode, Mode::Edit(id));
    // the stroke is painted with the brush picked, which now leads the brushes used last
    line(&mut u, (10.0, 10.0), (30.0, 10.0));
    assert_eq!(fake.0.borrow().begun.last(), Some(&key));
    assert_eq!(u.app.paint.picker.recent, vec![key]);
}

/// A key pressed and let go (the list's own Esc: `key` is also a brush's name here).
fn key_press(u: &mut Ui, k: Key) {
    key(u, k);
}

#[test]
fn a_press_outside_the_list_closes_it() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    open_brushes(&mut u);
    frames(&mut u, 2);
    let corner = u.app.canvas.rect.min + egui::vec2(6.0, 6.0);
    press(&mut u, corner, true);
    press(&mut u, corner, false);
    u.frame(vec![]);
    assert!(!u.app.paint.picker.open);
    assert_eq!(u.app.paint.mode, Mode::Edit(id), "the painting stays open");
    // the button opens it and closes it
    open_brushes(&mut u);
    let p = panel::brush_button(&u.app);
    click(&mut u, p);
    assert!(!u.app.paint.picker.open);
    // a tool that paints with no brush has no brush button, and no list
    open_brushes(&mut u);
    u.app.paint.tool = Tool::Fill;
    frames(&mut u, 2);
    assert!(!u.app.paint.picker.open);
    assert!(!labels(&mut u).iter().any(|l| l == brushes::BUTTON));
}

#[test]
fn the_brush_the_eraser_and_the_smudge_each_remember_their_brush() {
    let (mut u, fake, id) = painting(64, 64);
    open(&mut u, id);
    let mut picked = Vec::new();
    for (i, (tool_key, row)) in [(Key::B, 2), (Key::E, 3), (Key::S, 4)].into_iter().enumerate() {
        key(&mut u, tool_key);
        open_brushes(&mut u);
        frames(&mut u, 2);
        let brush = listed(&u, row);
        let p = panel::brush_row(&u.app, row);
        click(&mut u, p);
        assert_eq!(u.app.paint.tips[i].brush, brush);
        picked.push(brush);
        key(&mut u, Key::Escape);
        assert!(!u.app.paint.picker.open);
    }
    assert_eq!(picked.iter().collect::<std::collections::HashSet<_>>().len(), 3);
    // back on each tool, a stroke is painted with that tool's brush
    for (tool_key, brush) in [(Key::B, &picked[0]), (Key::E, &picked[1]), (Key::S, &picked[2])] {
        key(&mut u, tool_key);
        line(&mut u, (10.0, 40.0), (30.0, 40.0));
        assert_eq!(fake.0.borrow().begun.last(), Some(brush));
    }
    // the brushes used last, the latest first
    assert_eq!(u.app.paint.picker.recent, vec![picked[2].clone(), picked[1].clone(), picked[0].clone()]);
    // and Recent lists them: a click there picks one again
    key(&mut u, Key::B);
    open_brushes(&mut u);
    let p = panel::brush_set(&u.app, 0);
    click(&mut u, p);
    assert_eq!(u.app.paint.picker.set, None);
    let p = panel::brush_row(&u.app, 0);
    click(&mut u, p);
    assert_eq!(u.app.paint.tips[0].brush, picked[2]);
}

#[test]
fn the_brushes_used_last_are_eight_at_most_and_none_twice() {
    let mut picker = brushes::Picker::default();
    for name in ["a", "b", "a", "", "c", "d", "e", "f", "g", "h", "i"] {
        picker.used(name);
    }
    assert_eq!(picker.recent, ["i", "h", "g", "f", "e", "d", "c", brushes::DEFAULT]);
}

#[test]
fn the_search_looks_in_every_set_and_its_keys_are_not_the_tools() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    open_brushes(&mut u);
    frames(&mut u, 2);
    // typed with the list open, the letters go to the search: E is not the eraser here
    let e = Event::Key { key: Key::E, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
    u.frame(vec![e, Event::Text("e".to_string())]);
    typed(&mut u, "lem");
    assert_eq!(u.app.paint.picker.search, "elem");
    assert_eq!(u.app.paint.tool, Tool::Brush);
    // every brush whose name or set has the words, whatever its set
    let all: Vec<(String, String, String)> =
        u.app.paint.picker.shelf.iter().flat_map(|s| s.brushes.iter().map(|(key, name)| (key.clone(), name.clone(), s.name.clone()))).collect();
    let expected: Vec<&String> = all
        .iter()
        .filter(|(_, name, set)| name.to_lowercase().contains("elem") || set.to_lowercase().contains("elem"))
        .map(|(key, ..)| key)
        .collect();
    assert!(expected.len() >= 2, "the library has its Elements set");
    assert_ne!(u.app.paint.picker.shelf[0].name, "Elements", "found outside the set that was shown");
    let said = labels(&mut u);
    let first = all.iter().find(|(key, ..)| key == expected[0]).unwrap();
    assert!(said.contains(&first.1), "{} in {said:?}", first.1);
    // Enter takes the first one and closes the list
    key(&mut u, Key::Enter);
    assert_eq!(&u.app.paint.tips[0].brush, expected[0]);
    assert!(!u.app.paint.picker.open);
    assert_eq!(u.app.paint.mode, Mode::Edit(id));
    // words no brush has: the list says so
    open_brushes(&mut u);
    frames(&mut u, 2);
    typed(&mut u, "zzzz");
    assert!(u.app.paint.picker.search.ends_with("zzzz"));
}

#[test]
fn what_each_tool_paints_with_is_kept_in_the_preferences_and_read_at_the_next_start() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    open_brushes(&mut u);
    frames(&mut u, 2);
    let brush = listed(&u, 3);
    let p = panel::brush_row(&u.app, 3);
    click(&mut u, p);
    key(&mut u, Key::Escape);
    u.app.paint.tips[0].size = 37.0;
    u.app.paint.tips[1].opacity = 0.5;
    line(&mut u, (10.0, 10.0), (30.0, 10.0));
    // leaving Paint mode keeps them at once
    key(&mut u, Key::Escape);
    assert_eq!(u.app.paint.mode, Mode::Off);
    let kept = u.app.session.prefs.plugin_settings.get("graybox.paint").expect("kept in the preferences").clone();
    assert_eq!(kept["tips"][0]["brush"], json!(brush));
    assert_eq!(kept["tips"][0]["size"], json!(37.0));
    assert_eq!(kept["tips"][1]["opacity"], json!(0.5));
    assert_eq!(kept["recent"], json!([brush]));
    // the next start: an app with those preferences has them before anything is painted
    let mut s = Session::new();
    s.prefs.plugin_settings.insert("graybox.paint".to_string(), kept);
    let mut next = Ui::new(s);
    next.app.paint.studio = Box::new(Fake::default());
    frames(&mut next, 2);
    assert_eq!(next.app.paint.tips[0].brush, brush);
    assert_eq!(next.app.paint.tips[0].size, 37.0);
    assert_eq!(next.app.paint.tips[1].opacity, 0.5);
    assert_eq!(next.app.paint.picker.recent, vec![brush]);
    // junk in the preferences is passed over
    let mut s = Session::new();
    let junk = json!({"tips": [{"brush": 7, "size": "wide", "opacity": -4}, 3, {"size": 1e12}], "recent": [1, "Round Pen", null]});
    s.prefs.plugin_settings.insert("graybox.paint".to_string(), junk.as_object().unwrap().clone().into_iter().collect());
    let mut odd = Ui::new(s);
    frames(&mut odd, 2);
    assert_eq!(odd.app.paint.tips[0].brush, "");
    assert_eq!(odd.app.paint.tips[0].opacity, 0.01);
    assert_eq!(odd.app.paint.tips[2].size, super::MAX_BRUSH);
    assert_eq!(odd.app.paint.picker.recent, vec!["Round Pen".to_string()]);
}

#[test]
fn a_brush_file_is_imported_as_a_set_of_its_own_and_removed_again() {
    let (mut u, fake, id) = painting(64, 64);
    open(&mut u, id);
    assert_eq!(fake.0.borrow().kept_in, Some(None), "no settings folder here: imports last the run");
    let path = brush_file("import", "My Inks.brushset", "My Inks", &["Fine", "Bold"]);
    u.app.run("paint.brush.import", json!({"path": path.to_string_lossy()}));
    frames(&mut u, 3);
    assert_eq!(u.app.ui.toast.as_ref().map(|t| t.0.as_str()), Some("2 brushes imported as \"My Inks\""));
    // the list goes to the new set, after the app's own
    open_brushes(&mut u);
    frames(&mut u, 2);
    let set = u.app.paint.picker.shelf.last().unwrap().clone();
    assert_eq!((set.name.as_str(), set.file.as_deref()), ("My Inks", Some("My Inks.brushset")));
    assert_eq!(u.app.paint.picker.set, Some(u.app.paint.picker.shelf.len() - 1));
    assert!(labels(&mut u).iter().any(|l| l == "My Inks"));
    // its brushes are picked and painted with like any other
    let p = panel::brush_row(&u.app, 1);
    click(&mut u, p);
    assert_eq!(u.app.paint.tips[0].brush, "My Inks/Bold");
    key(&mut u, Key::Escape);
    line(&mut u, (10.0, 10.0), (30.0, 10.0));
    assert_eq!(fake.0.borrow().begun.last().map(String::as_str), Some("My Inks/Bold"));
    // removed: the set is gone, and the tool that had its brush has the default one again
    u.app.run("paint.brush.remove", json!({"file": "My Inks.brushset"}));
    frames(&mut u, 3);
    assert!(u.app.paint.picker.shelf.iter().all(|s| s.file.is_none()));
    assert_eq!(u.app.paint.tips[0].brush, "");
    line(&mut u, (10.0, 30.0), (30.0, 30.0));
    assert_eq!(fake.0.borrow().begun.last().map(String::as_str), Some(""));
    // a file that is no brush file: said, nothing added
    let notes = path.with_file_name("notes.abr");
    std::fs::write(&notes, b"some notes").unwrap();
    u.app.run("paint.brush.import", json!({"path": notes.to_string_lossy()}));
    frames(&mut u, 3);
    let said = u.app.ui.toast.as_ref().map(|t| t.0.clone()).unwrap_or_default();
    assert!(said.contains("notes.abr") && said.contains("not a brush file"), "{said}");
    assert!(u.app.paint.picker.shelf.iter().all(|s| s.file.is_none()));
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// A whole stroke between two of the layer's pixels.
fn line(u: &mut Ui, a: (f64, f64), b: (f64, f64)) {
    let (a, b) = (at(u, a.0, a.1), at(u, b.0, b.1));
    stroke(u, a, b);
}

/// A touch at `p` as a window brings it: the touch, then the pointer events made of it.
fn touch(phase: &str, p: Pos2, force: Option<f32>) -> Vec<Event> {
    let mut events = Vec::new();
    let mut asked = json!({"touch": [p.x, p.y], "phase": phase});
    if let Some(f) = force {
        asked["force"] = json!(f);
    }
    assert!(pen::control_touch(&asked, &mut events).unwrap());
    events
}

/// A pen's stroke along the layer's row 30: it comes near, lands at `forces[0]`, moves on with
/// the rest (10 pixels each) and leaves.
fn pen_stroke(u: &mut Ui, forces: &[f32]) {
    let points: Vec<Pos2> = (0..forces.len()).map(|i| at(u, 10.0 + 10.0 * i as f64, 30.0)).collect();
    u.frame(touch("move", points[0], None));
    for (i, (f, p)) in forces.iter().zip(&points).enumerate() {
        u.frame(touch(if i == 0 { "start" } else { "move" }, *p, Some(*f)));
    }
    u.frame(touch("end", points[points.len() - 1], None));
    u.frame(vec![]);
}

fn close_to(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4)
}

#[test]
fn a_pens_pressure_reaches_the_stroke_and_a_mouses_stroke_has_none() {
    let (mut u, fake, id) = painting(64, 64);
    open(&mut u, id);
    let before = undo_steps(&u);
    pen_stroke(&mut u, &[0.25, 0.5, 1.0, 0.75]);
    assert_eq!(undo_steps(&u), before + 1, "the pen's stroke is one undo step");
    let (was_pen, pressures) = fake.0.borrow().strokes.last().cloned().unwrap();
    assert!(was_pen, "a stroke that brings pressure is the pen's");
    assert!(close_to(&pressures, &[0.25, 0.5, 1.0, 0.75]), "{pressures:?}");
    assert_ne!(stored(&u, id, 30, 30), [0; 4], "and it is painted");
    // the mouse: the brush at its full width
    let (a, b) = (at(&u, 10.0, 50.0), at(&u, 40.0, 50.0));
    stroke(&mut u, a, b);
    let (was_pen, pressures) = fake.0.borrow().strokes.last().cloned().unwrap();
    assert!(!was_pen);
    assert!(!pressures.is_empty() && pressures.iter().all(|p| *p == 1.0), "{pressures:?}");
}

#[test]
fn the_pressure_curve_bends_the_pens_pressure_for_every_brush() {
    let (mut u, fake, id) = painting(64, 64);
    open(&mut u, id);
    u.app.run("paint.pen", json!({"curve": 2}));
    frames(&mut u, 2);
    assert_eq!(u.app.paint.pen.curve.bend(), 2.0);
    pen_stroke(&mut u, &[0.5, 1.0, 0.1]);
    let (_, pressures) = fake.0.borrow().strokes.last().cloned().unwrap();
    // a firmer hand: a half gives a quarter, all of it all, a tenth a hundredth
    assert!(close_to(&pressures, &[0.25, 1.0, 0.01]), "{pressures:?}");
    for junk in [json!({}), json!({"curve": 0}), json!({"curve": "x"})] {
        u.app.run("paint.pen", junk);
    }
    frames(&mut u, 2);
    assert_eq!(u.app.paint.pen.curve.bend(), 2.0, "junk changes nothing");
}

#[test]
fn the_readout_says_whether_pressure_is_arriving() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    assert_eq!(u.app.paint.pen.says().0, pen::SAYS_WAITING);
    // its button is in the pill and opens it
    assert!(!u.app.paint.pen.open);
    let b = button(&mut u, pen::BUTTON);
    assert_eq!(b, panel::pen_button(&u.app));
    click(&mut u, b);
    assert!(u.app.paint.pen.open);
    // (that click was the mouse's)
    let (says, more, good) = u.app.paint.pen.says();
    assert_eq!((says, good), (pen::SAYS_NONE, Some(false)));
    assert!(more.contains("mouse") && more.contains("Windows Ink"), "{more}");
    // the pen down: its pressure is there, live
    let p = at(&u, 20.0, 30.0);
    let near = touch("move", p, None);
    u.frame(near);
    let down = touch("start", p, Some(0.4));
    u.frame(down);
    assert_eq!(u.app.paint.pen.says().0, pen::SAYS_NOW);
    assert_eq!(u.app.paint.pen.now, Some(0.4));
    let harder = touch("move", at(&u, 30.0, 30.0), Some(0.9));
    u.frame(harder);
    assert_eq!(u.app.paint.pen.now, Some(0.9));
    assert_eq!(u.app.paint.pen.range, Some((0.4, 0.9)));
    // lifted: it says so still, with what the press had
    let lift = touch("end", at(&u, 30.0, 30.0), None);
    u.frame(lift);
    u.frame(vec![]);
    let (says, more, good) = u.app.paint.pen.says();
    assert_eq!((says, good, u.app.paint.pen.now), (pen::SAYS_ARRIVING, Some(true), None));
    assert!(more.contains("40% to 90%"), "{more}");
    assert_eq!(u.app.paint.pen.last, Heard::Pressure);
    assert!(u.app.paint.pen.open, "the readout stays while the canvas is painted on");
    // the mouse again: it says the press had none, and that the pen did work
    let (a, b) = (at(&u, 10.0, 50.0), at(&u, 40.0, 50.0));
    stroke(&mut u, a, b);
    let (says, more, good) = u.app.paint.pen.says();
    assert_eq!((says, good), (pen::SAYS_NONE, None), "no warning: the pen was seen to work");
    assert!(more.contains("the pen works"), "{more}");
    // a finger: a touch with no pressure, painted at the brush's full width
    let finger = touch("start", at(&u, 20.0, 10.0), None);
    u.frame(finger);
    let lift = touch("end", at(&u, 20.0, 10.0), None);
    u.frame(lift);
    u.frame(vec![]);
    assert_eq!(u.app.paint.pen.last, Heard::Touch);
    // Esc closes the readout, and only then the mode
    key_press(&mut u, Key::Escape);
    assert!(!u.app.paint.pen.open);
    assert_eq!(u.app.paint.mode, Mode::Edit(id));
    key_press(&mut u, Key::Escape);
    assert_eq!(u.app.paint.mode, Mode::Off);
}

#[test]
fn the_curve_is_dragged_in_the_readout_and_kept_in_the_preferences() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    let b = panel::pen_button(&u.app);
    click(&mut u, b);
    let graph = panel::pen_graph(&u.app);
    assert!(u.app.canvas.rect.contains_rect(graph), "{graph:?}");
    // dragged to a quarter of the way up: half the pen's pressure gives a quarter
    let low = egui::pos2(graph.center().x, graph.max.y - graph.height() * 0.25);
    u.frame(vec![Event::PointerMoved(graph.center())]);
    press(&mut u, graph.center(), true);
    u.frame(vec![Event::PointerMoved(low)]);
    press(&mut u, low, false);
    u.frame(vec![]);
    assert!((u.app.paint.pen.curve.bend() - 2.0).abs() < 0.05, "{}", u.app.paint.pen.curve.bend());
    assert!(u.app.paint.drawing.is_none(), "a press in the readout paints nothing");
    assert_eq!(undo_steps(&u), 1, "only the painting's making");
    // kept when Paint mode is left (or a moment after it changed), and read at the next start
    key_press(&mut u, Key::Escape);
    key_press(&mut u, Key::Escape);
    assert_eq!(u.app.paint.mode, Mode::Off);
    let kept = u.app.session.prefs.plugin_settings["graybox.paint"]["pressure"].as_f64().unwrap();
    assert!((kept - 2.0).abs() < 0.05, "{kept}");
    let prefs = u.app.session.prefs.clone();
    let (mut again, _, id) = painting(64, 64);
    again.app.session.prefs = prefs;
    open(&mut again, id);
    assert!((again.app.paint.pen.curve.bend() - 2.0).abs() < 0.05);
    // Reset gives the tablet's own pressure back
    let b = panel::pen_button(&again.app);
    click(&mut again, b);
    let reset = button(&mut again, "Reset");
    click(&mut again, reset);
    assert_eq!(again.app.paint.pen.curve.bend(), 1.0);
}

#[test]
fn a_pen_that_lands_without_pressure_is_a_pen_as_soon_as_it_has_some() {
    let (mut u, fake, id) = painting(64, 64);
    open(&mut u, id);
    let (a, b) = (at(&u, 10.0, 30.0), at(&u, 20.0, 30.0));
    let near = touch("move", a, None);
    u.frame(near);
    // (its landing and its next word in one frame, before anything is painted)
    let mut landing = touch("start", a, None);
    landing.extend(touch("move", b, Some(0.3)));
    u.frame(landing);
    let lift = touch("end", b, None);
    u.frame(lift);
    u.frame(vec![]);
    let (was_pen, pressures) = fake.0.borrow().strokes.last().cloned().unwrap();
    assert!(was_pen);
    assert!(close_to(&pressures, &[0.3, 0.3]), "{pressures:?}");
}

#[test]
fn a_touch_the_system_takes_back_ends_the_stroke_where_it_was() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    let before = undo_steps(&u);
    let (a, b) = (at(&u, 10.0, 30.0), at(&u, 30.0, 30.0));
    let near = touch("move", a, None);
    u.frame(near);
    let down = touch("start", a, Some(0.5));
    u.frame(down);
    let on = touch("move", b, Some(0.5));
    u.frame(on);
    assert!(u.app.paint.drawing.is_some());
    let gone = touch("cancel", b, None);
    u.frame(gone);
    u.frame(vec![]);
    assert!(u.app.paint.drawing.is_none());
    assert_eq!(undo_steps(&u), before + 1, "what was drawn is kept, as one step");
    assert_eq!(u.app.paint.pen.now, None);
}

#[test]
fn the_control_channels_touch_is_a_touch_and_the_pointer_events_made_of_it() {
    let mut events = Vec::new();
    assert!(!pen::control_touch(&json!({"move": [1, 2]}), &mut events).unwrap(), "not a touch");
    assert!(events.is_empty());
    assert!(pen::control_touch(&json!({"touch": [10, 20], "phase": "start", "force": 0.5}), &mut events).unwrap());
    let p = egui::pos2(10.0, 20.0);
    assert!(matches!(events[0], Event::Touch { phase: egui::TouchPhase::Start, force: Some(f), pos, .. } if f == 0.5 && pos == p));
    assert_eq!(events[1], Event::PointerMoved(p));
    assert!(matches!(events[2], Event::PointerButton { pressed: true, button: PointerButton::Primary, .. }));
    assert_eq!(events.len(), 3);
    events.clear();
    assert!(pen::control_touch(&json!({"touch": [10, 20], "phase": "end"}), &mut events).unwrap());
    assert!(matches!(events[0], Event::Touch { phase: egui::TouchPhase::End, force: None, .. }));
    assert!(matches!(events[1], Event::PointerButton { pressed: false, .. }));
    assert_eq!(events[2], Event::PointerGone);
    for junk in [json!({"touch": 5}), json!({"touch": [1]}), json!({"touch": [1e300, 1e300]}), json!({"touch": [1, 2], "phase": "hover"})] {
        assert!(pen::control_touch(&junk, &mut Vec::new()).is_err(), "{junk}");
    }
    // a pressure out of range is brought into it; one that is no number is none
    events.clear();
    pen::control_touch(&json!({"touch": [1, 2], "force": 7}), &mut events).unwrap();
    assert!(matches!(events[0], Event::Touch { phase: egui::TouchPhase::Move, force: Some(f), .. } if f == 1.0));
}

/// Screen points a pixel of the painting spans.
fn zoom(u: &Ui) -> f32 {
    at(u, 1.0, 0.0).x - at(u, 0.0, 0.0).x
}

/// Where the stroke being drawn (or the last one) went, in the layer's pixels.
fn path(fake: &Fake) -> Vec<[f32; 2]> {
    fake.0.borrow().paths.last().cloned().unwrap_or_default()
}

#[test]
fn a_pulled_string_keeps_the_brush_a_strings_length_behind_and_the_stroke_ends_there() {
    let (mut u, fake, id) = painting(200, 100);
    open(&mut u, id);
    u.app.run("paint.steady", json!({"mode": "string", "length": 20}));
    frames(&mut u, 2);
    assert_eq!(u.app.paint.steady.set.how(), figcraft_paint::steady::Steady::String(20.0));
    let before = undo_steps(&u);
    let string = f64::from(20.0 / zoom(&u));
    // slack: the pointer wanders inside the string's length and nothing more is painted
    let (a, near) = (at(&u, 20.0, 30.0), at(&u, 20.0 + string * 0.6, 30.0));
    u.frame(vec![Event::PointerMoved(a)]);
    press(&mut u, a, true);
    u.frame(vec![Event::PointerMoved(near)]);
    u.frame(vec![Event::PointerMoved(a)]);
    frames(&mut u, 2);
    assert_eq!(path(&fake), vec![[20.0, 30.0]], "the brush stays where it was set down");
    // pulled 100 pixels to the right: the brush comes a string's length behind
    let b = at(&u, 120.0, 30.0);
    for i in 1..=10 {
        u.frame(vec![Event::PointerMoved(a + (b - a) * (i as f32 / 10.0))]);
    }
    let d = u.app.paint.drawing.as_ref().expect("still drawing");
    assert_eq!(d.pointer, b);
    assert!((d.steady.brush()[0] - (b.x - 20.0)).abs() < 0.01, "{:?}", d.steady.brush());
    // let go: the stroke ends where the brush is, not at the pointer
    press(&mut u, b, false);
    u.frame(vec![]);
    assert_eq!(undo_steps(&u), before + 1);
    let went = path(&fake);
    let last = went.last().copied().unwrap();
    assert!((f64::from(last[0]) - (120.0 - string)).abs() < 0.05 && (last[1] - 30.0).abs() < 0.01, "{last:?}");
    assert!(went.iter().all(|p| f64::from(p[0]) <= 120.0 - string + 0.05), "{went:?}");
    assert!(went.windows(2).all(|w| w[1][0] > w[0][0]), "it only went forward: {went:?}");
}

#[test]
fn a_smoothed_brush_runs_behind_goes_on_while_the_hand_rests_and_reaches_the_pointer_at_the_end() {
    let (mut u, fake, id) = painting(200, 100);
    open(&mut u, id);
    u.app.run("paint.steady", json!({"mode": "smooth", "amount": 1}));
    frames(&mut u, 2);
    let (a, b) = (at(&u, 20.0, 30.0), at(&u, 120.0, 30.0));
    drag_to(&mut u, a, b);
    let behind = path(&fake).last().copied().unwrap();
    assert!(behind[0] > 20.0 && behind[0] < 60.0, "well behind the pointer after a twelfth of a second: {behind:?}");
    // the hand rests: the brush goes on towards it, a little each frame
    let before = path(&fake).len();
    frames(&mut u, 6);
    let went = path(&fake);
    assert!(went.len() >= before + 5, "{} then {}", before, went.len());
    assert!(went.windows(2).all(|w| w[1][0] > w[0][0]), "{went:?}");
    let resting = went.last().copied().unwrap();
    assert!(resting[0] > behind[0] && resting[0] < 120.0, "{resting:?}");
    // let go: it reaches the pointer
    press(&mut u, b, false);
    u.frame(vec![]);
    assert!(u.app.paint.drawing.is_none());
    let last = path(&fake).last().copied().unwrap();
    assert!((last[0] - 120.0).abs() < 0.01 && (last[1] - 30.0).abs() < 0.01, "{last:?}");
    // off: the brush is on the pointer again
    u.app.run("paint.steady", json!({"mode": "off"}));
    frames(&mut u, 2);
    let (a, b) = (at(&u, 20.0, 60.0), at(&u, 120.0, 60.0));
    drag_to(&mut u, a, b);
    let on = path(&fake).last().copied().unwrap();
    assert!((on[0] - 120.0).abs() < 0.01, "{on:?}");
    press(&mut u, b, false);
    u.frame(vec![]);
}

#[test]
fn the_smoothing_chip_sets_the_way_and_its_number_and_they_are_kept() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    assert_eq!(u.app.paint.steady.set, steady::Set::default());
    assert_eq!(u.app.paint.steady.set.way, Way::Off, "off until it is asked for");
    let chip = button(&mut u, steady::BUTTON);
    assert_eq!(chip, panel::steady_chip(&u.app));
    click(&mut u, chip);
    assert!(u.app.paint.steady.open);
    // the string, and its length dragged to the middle of what there is
    let way = panel::steady_way(&u.app, Way::String);
    click(&mut u, way);
    assert_eq!(u.app.paint.steady.set.way, Way::String);
    let (from, to) = (panel::steady_slider(&u.app, 0.2), panel::steady_slider(&u.app, 0.5));
    u.frame(vec![Event::PointerMoved(from)]);
    press(&mut u, from, true);
    u.frame(vec![Event::PointerMoved(to)]);
    press(&mut u, to, false);
    u.frame(vec![]);
    assert_eq!(u.app.paint.steady.set.length, 101.0, "half way from 2 to 200");
    assert!(u.app.paint.drawing.is_none(), "a press in the panel paints nothing");
    assert_eq!(undo_steps(&u), 1, "only the painting's making");
    // smoothing has a number of its own, and the string keeps its
    let way = panel::steady_way(&u.app, Way::Smooth);
    click(&mut u, way);
    let quarter = panel::steady_slider(&u.app, 0.25);
    click(&mut u, quarter);
    assert_eq!(u.app.paint.steady.set.way, Way::Smooth);
    assert!((u.app.paint.steady.set.amount - 0.26).abs() < 0.011, "{}", u.app.paint.steady.set.amount);
    assert_eq!(u.app.paint.steady.set.length, 101.0);
    // the pen's readout and the settings do not show at once
    let pen_button = panel::pen_button(&u.app);
    click(&mut u, pen_button);
    assert!(u.app.paint.pen.open && !u.app.paint.steady.open);
    click(&mut u, chip);
    assert!(!u.app.paint.pen.open && u.app.paint.steady.open);
    // Esc closes the settings, and only then the mode; what was set is kept and read at the next start
    key_press(&mut u, Key::Escape);
    assert!(!u.app.paint.steady.open);
    assert_eq!(u.app.paint.mode, Mode::Edit(id));
    key_press(&mut u, Key::Escape);
    assert_eq!(u.app.paint.mode, Mode::Off);
    let kept = u.app.session.prefs.plugin_settings["graybox.paint"]["steady"].clone();
    assert_eq!((kept["mode"].as_str(), kept["length"].as_f64()), (Some("smooth"), Some(101.0)));
    let prefs = u.app.session.prefs.clone();
    let (mut again, _, id) = painting(64, 64);
    again.app.session.prefs = prefs;
    open(&mut again, id);
    assert_eq!((again.app.paint.steady.set.way, again.app.paint.steady.set.length), (Way::Smooth, 101.0));
    // junk in the preferences is brought into what there is
    let mut set = steady::Set::default();
    set.take(&json!({"mode": "wobbly", "amount": 40, "length": -3}));
    assert_eq!((set.way, set.amount, set.length), (Way::Off, 1.0, 2.0));
    set.take(&json!({"amount": "half", "length": null}));
    assert_eq!((set.amount, set.length), (1.0, 2.0));
}

/// The width on the page of the vector the pencil drew last.
fn drawn_width(u: &Ui) -> f64 {
    let doc = u.app.session.doc().unwrap();
    let drawn = doc.nodes().filter(|n| matches!(n.kind, figcraft_doc::NodeKind::Vector { .. })).last().expect("the pencil drew a vector");
    drawn.width
}

#[test]
fn the_vector_pencil_is_steadied_as_a_painted_stroke_is() {
    use figcraft_engine::ToolId;
    let mut u = Ui::new(Session::new());
    u.app.paint.studio = Box::new(Fake::default());
    frames(&mut u, 2);
    super::vector(&mut u.app);
    frames(&mut u, 2);
    assert_eq!(u.app.session.tool.tool, ToolId::Pencil);
    // the chip is beside the switch over the app's own toolbar
    let chip = button(&mut u, steady::BUTTON);
    assert_eq!(chip, panel::steady_chip(&u.app));
    let c = u.app.canvas.rect.center();
    let (a, b) = (c + egui::vec2(-150.0, -100.0), c + egui::vec2(-50.0, -100.0));
    let page = |u: &Ui, p: Pos2| u.app.to_page(p).x;
    let whole = page(&u, b) - page(&u, a);
    // off: the line goes as far as the pointer
    let draw = |u: &mut Ui| {
        u.frame(vec![Event::PointerMoved(a)]);
        press(u, a, true);
        for i in 1..=10 {
            u.frame(vec![Event::PointerMoved(a + (b - a) * (i as f32 / 10.0))]);
        }
        press(u, b, false);
        u.frame(vec![]);
    };
    draw(&mut u);
    assert!((drawn_width(&u) - whole).abs() < 0.5, "{} of {whole}", drawn_width(&u));
    // on a string of 30: it ends a string's length short, where the brush was
    u.app.run("paint.steady", json!({"mode": "string", "length": 30}));
    frames(&mut u, 2);
    assert_eq!(u.app.session.prefs.plugin_settings["graybox.paint"]["steady"]["mode"].as_str(), Some("string"), "kept at once outside Paint mode");
    u.frame(vec![Event::PointerMoved(a)]);
    press(&mut u, a, true);
    u.frame(vec![Event::PointerMoved(a + (b - a) * 0.5)]);
    let (steadier, pointer) = u.app.paint.steady.pencil.clone().expect("the pencil's stroke is steadied");
    assert_eq!(pointer, a + (b - a) * 0.5);
    assert!((steadier.brush()[0] - (pointer.x - 30.0)).abs() < 0.01);
    u.frame(vec![Event::PointerMoved(b)]);
    press(&mut u, b, false);
    u.frame(vec![]);
    assert!(u.app.paint.steady.pencil.is_none());
    let short = whole * 0.7;
    assert!((drawn_width(&u) - short).abs() < 0.5, "{} of {short}", drawn_width(&u));
    // the settings open over the chip here too, and Esc closes them before it puts the pencil down
    click(&mut u, chip);
    assert!(u.app.paint.steady.open);
    key_press(&mut u, Key::Escape);
    assert!(!u.app.paint.steady.open);
    assert_eq!(u.app.session.tool.tool, ToolId::Pencil);
    // the eraser is not steadied
    u.app.run("tool.set", json!({"tool": "eraser"}));
    frames(&mut u, 2);
    u.frame(vec![Event::PointerMoved(a)]);
    press(&mut u, a, true);
    assert!(u.app.paint.steady.pencil.is_none());
    press(&mut u, a, false);
    u.frame(vec![]);
}

/// An app with the stand-in renderer on the file `s` holds.
fn app_on(s: Session) -> (Ui, Fake) {
    let mut u = Ui::new(s);
    let fake = Fake::default();
    u.app.paint.studio = Box::new(fake.clone());
    u.app.paint.picker = brushes::Picker::default();
    frames(&mut u, 2);
    (u, fake)
}

#[test]
fn alpha_lock_is_a_button_of_the_pill_and_strokes_and_fills_keep_what_is_clear() {
    let (mut u, fake, id) = painting(64, 64);
    red_block(&mut u, id);
    open(&mut u, id);
    u.app.run("paint.brush", json!({"color": "#1b1d29"}));
    let before = undo_steps(&u);
    let lock = button(&mut u, layers::LOCK);
    click(&mut u, lock);
    assert!(super::locked(&u.app, id));
    assert_eq!(undo_steps(&u), before + 1, "locking is one undo step");
    // A stroke across the block and the clear layer on both sides of it.
    let (a, b) = (at(&u, 10.0, 30.0), at(&u, 50.0, 30.0));
    stroke(&mut u, a, b);
    assert_eq!(fake.0.borrow().locks.last(), Some(&true), "the stroke was told of the lock");
    assert_eq!(stored(&u, id, 30, 30), INK, "what was painted takes the ink");
    assert_eq!((stored(&u, id, 10, 30), stored(&u, id, 50, 30)), ([0; 4], [0; 4]), "what was clear stays clear");
    assert_eq!(stored(&u, id, 30, 21), [200, 30, 30, 255]);
    // A fill: a clear area stays clear, a painted one takes the colour.
    let steps = undo_steps(&u);
    u.app.run("paint.brush", json!({"tool": "fill", "color": "#0000ff", "tolerance": 0.0}));
    let clear = at(&u, 5.5, 5.5);
    click(&mut u, clear);
    assert_eq!((stored(&u, id, 5, 5), undo_steps(&u)), ([0; 4], steps));
    let red = at(&u, 30.5, 21.5);
    click(&mut u, red);
    assert_eq!(stored(&u, id, 30, 21), [0, 0, 255, 255]);
    assert_eq!(fake.0.borrow().locks.iter().rev().take(2).collect::<Vec<_>>(), vec![&true, &true]);
    // Off again: the brush paints where it goes.
    let lock = button(&mut u, layers::LOCK);
    click(&mut u, lock);
    assert!(!super::locked(&u.app, id));
    u.app.run("paint.brush", json!({"tool": "brush"}));
    let (a, b) = (at(&u, 5.0, 55.0), at(&u, 20.0, 55.0));
    stroke(&mut u, a, b);
    assert_eq!(fake.0.borrow().locks.last(), Some(&false));
    assert_ne!(stored(&u, id, 10, 55), [0; 4]);
}

#[test]
fn the_design_panels_painting_section_locks_and_clips_the_selected_painting() {
    let mut s = Session::new();
    let below = s.execute("shape.rectangle", &json!({"x": 0, "y": 0, "width": 40, "height": 40})).unwrap()["id"].as_u64().unwrap();
    let id = NodeId(s.execute("paint.create", &json!({"x": 0, "y": 0, "width": 64, "height": 64})).unwrap()["id"].as_u64().unwrap());
    let mut u = Ui::new(s);
    u.app.paint.studio = Box::new(Fake::default());
    u.app.run("select.set", json!({"ids": [id.0]}));
    frames(&mut u, 2);
    assert_eq!(u.app.paint.mode, Mode::Off, "in Design, the painting only selected");
    let before = undo_steps(&u);
    let lock = button(&mut u, layers::LOCK);
    click(&mut u, lock);
    assert!(super::locked(&u.app, id));
    assert_eq!(undo_steps(&u), before + 1, "locking is one undo step");
    let clip = button(&mut u, layers::CLIP);
    click(&mut u, clip);
    assert_eq!(layers::clipped_to(u.app.session.doc().unwrap(), id), Some(NodeId(below)));
    assert_eq!(undo_steps(&u), before + 2);
    assert_eq!(u.app.paint.mode, Mode::Off, "neither opens the painting");
    click(&mut u, lock);
    click(&mut u, clip);
    assert!(!super::locked(&u.app, id));
    assert_eq!(layers::clipped_to(u.app.session.doc().unwrap(), id), None);
}

#[test]
fn the_pill_clips_the_open_painting_to_the_layer_below_it() {
    let mut s = Session::new();
    let below = s.execute("shape.rectangle", &json!({"x": 0, "y": 0, "width": 30, "height": 30})).unwrap()["id"].as_u64().unwrap();
    let id = NodeId(s.execute("paint.create", &json!({"x": 0, "y": 0, "width": 64, "height": 64})).unwrap()["id"].as_u64().unwrap());
    let (mut u, _fake) = app_on(s);
    open(&mut u, id);
    let before = undo_steps(&u);
    let clip = button(&mut u, layers::CLIP);
    assert_eq!(layers::clipped_to(u.app.session.doc().unwrap(), id), None);
    click(&mut u, clip);
    assert_eq!(layers::clipped_to(u.app.session.doc().unwrap(), id), Some(NodeId(below)));
    assert_eq!(undo_steps(&u), before + 1, "clipping is one undo step");
    assert_eq!(u.app.paint.mode, Mode::Edit(id), "the painting stays open");
    click(&mut u, clip);
    assert_eq!(layers::clipped_to(u.app.session.doc().unwrap(), id), None);
    // The Layers panel shows a painting with the brush.
    assert_eq!(crate::layers::node_icon(u.app.session.doc().unwrap(), id), crate::icons::Icon::PaintBrush);
    assert_eq!(crate::layers::node_icon(u.app.session.doc().unwrap(), NodeId(below)), crate::icons::Icon::Rectangle);
}

#[test]
fn paint_mode_entered_with_a_shape_selected_paints_inside_it() {
    let mut s = Session::new();
    let disc = NodeId(s.execute("shape.ellipse", &json!({"x": 0, "y": 0, "width": 80, "height": 60})).unwrap()["id"].as_u64().unwrap());
    let (mut u, fake) = app_on(s);
    assert_eq!(u.app.session.selection(), vec![disc]);
    let layers_before = u.app.session.doc().unwrap().nodes().count();
    let before = undo_steps(&u);
    let paint = button(&mut u, "Paint");
    click(&mut u, paint);
    frames(&mut u, 2);
    let Mode::Edit(id) = u.app.paint.mode else { panic!("a painting is open: {:?}", u.app.paint.mode) };
    {
        let doc = u.app.session.doc().unwrap();
        assert_eq!(layers::clipped_to(doc, id), Some(disc), "it is clipped to the disc");
        assert_eq!(doc.world_bounds(id).unwrap(), doc.world_bounds(disc).unwrap(), "as large as the disc's box");
    }
    // (two pixels a page unit at this zoom: G18.11)
    assert_eq!(fake.0.borrow().opened, vec![(160, 120)]);
    assert_eq!(undo_steps(&u), before + 1);
    // Left as it was made, it is taken away again.
    key(&mut u, Key::Escape);
    assert_eq!(u.app.paint.mode, Mode::Off);
    assert_eq!(u.app.session.doc().unwrap().nodes().count(), layers_before);
    assert_eq!(undo_steps(&u), before);
    assert_eq!(u.app.session.selection(), vec![disc]);
    // Entered again and painted on, it stays.
    let paint = button(&mut u, "Paint");
    click(&mut u, paint);
    frames(&mut u, 2);
    let Mode::Edit(id) = u.app.paint.mode else { panic!("a painting is open: {:?}", u.app.paint.mode) };
    let (a, b) = (at(&u, 10.0, 30.0), at(&u, 70.0, 30.0));
    stroke(&mut u, a, b);
    key(&mut u, Key::Escape);
    assert!(super::is_paint_layer(&u.app, id));
    assert_ne!(stored(&u, id, 80, 60), [0; 4]);
    // The disc selected again: its painting opens, no other is made.
    u.app.run("select.set", json!({"ids": [disc.0]}));
    frames(&mut u, 2);
    let steps = undo_steps(&u);
    let paint = button(&mut u, "Paint");
    click(&mut u, paint);
    frames(&mut u, 2);
    assert_eq!((u.app.paint.mode, undo_steps(&u)), (Mode::Edit(id), steps));
    key(&mut u, Key::Escape);
    assert!(super::is_paint_layer(&u.app, id), "a painting that was there is never taken away");
}

#[test]
fn a_frame_gets_its_painting_inside_and_the_pencil_draws_inside_it_too() {
    let mut s = Session::new();
    let frame =
        NodeId(s.execute("node.create", &json!({"type": "frame", "x": 0, "y": 0, "width": 120, "height": 90})).unwrap()["id"].as_u64().unwrap());
    let (mut u, _fake) = app_on(s);
    let paint = button(&mut u, "Paint");
    click(&mut u, paint);
    frames(&mut u, 2);
    let Mode::Edit(id) = u.app.paint.mode else { panic!("a painting is open: {:?}", u.app.paint.mode) };
    {
        let doc = u.app.session.doc().unwrap();
        assert_eq!(doc.node(id).unwrap().parent, Some(frame));
        assert_eq!(layers::clipped_to(doc, id), None, "the frame clips it, as it clips anything");
    }
    let (a, b) = (at(&u, 10.0, 30.0), at(&u, 70.0, 30.0));
    stroke(&mut u, a, b);
    // The Vector side with the switch: the frame is selected again, and the pencil draws inside
    // it too (G18.10).
    use figcraft_engine::cmd::paint_layer::inside;
    let vector = button(&mut u, panel::KIND_VECTOR);
    click(&mut u, vector);
    frames(&mut u, 2);
    assert_eq!((u.app.session.selection(), inside::target(&u.app.session)), (vec![frame], Some(frame)));
    let (a, b) = (at(&u, 20.0, 60.0), at(&u, 80.0, 70.0));
    stroke(&mut u, a, b);
    let line = u.app.session.doc().unwrap().node(frame).unwrap().children.last().copied().unwrap();
    assert_ne!(line, id, "the line is on top of what the frame holds");
    // And back: the brushes paint inside the frame again, over the line.
    let pixel = button(&mut u, panel::KIND_PIXEL);
    click(&mut u, pixel);
    frames(&mut u, 2);
    let Mode::Edit(over) = u.app.paint.mode else { panic!("a painting is open: {:?}", u.app.paint.mode) };
    assert_eq!(u.app.session.doc().unwrap().node(over).unwrap().parent, Some(frame));
    // With nothing to draw inside, what the pencil drew is selected, and is not painted inside.
    let vector = button(&mut u, panel::KIND_VECTOR);
    click(&mut u, vector);
    u.app.run("select.set", json!({"ids": []}));
    frames(&mut u, 2);
    assert_eq!(inside::target(&u.app.session), None);
    let (a, b) = (at(&u, 200.0, 200.0), at(&u, 260.0, 230.0));
    stroke(&mut u, a, b);
    assert_eq!(u.app.session.selection().len(), 1, "the line it drew");
    let layers_before = u.app.session.doc().unwrap().nodes().count();
    let pixel = button(&mut u, panel::KIND_PIXEL);
    click(&mut u, pixel);
    frames(&mut u, 2);
    assert_eq!(u.app.session.doc().unwrap().nodes().count(), layers_before, "no painting was made");
    assert!(matches!(u.app.paint.mode, Mode::New | Mode::Edit(_)));
}

/// A disc, a painting inside it (clipped to it) and a half clear square in front of both; the
/// painting open.
fn painting_in_a_disc() -> (Ui, Fake, NodeId, NodeId) {
    let mut s = Session::new();
    s.execute("page.setBackground", &json!({"color": "#f5f5f5"})).unwrap();
    let disc = s.execute("shape.ellipse", &json!({"x": 0, "y": 0, "width": 80, "height": 60})).unwrap()["id"].as_u64().unwrap();
    s.execute("node.set", &json!({"id": disc, "props": {"fill": "#30a060"}})).unwrap();
    // (a pixel a page unit: what follows looks at the screen pixel by pixel)
    let id = NodeId(s.execute("paint.inside", &json!({"id": disc, "density": 1})).unwrap()["id"].as_u64().unwrap());
    let front = s.execute("shape.rectangle", &json!({"x": 30, "y": 0, "width": 20, "height": 20})).unwrap()["id"].as_u64().unwrap();
    s.execute("node.set", &json!({"id": front, "props": {"fill": "#2040c0", "opacity": 0.5}})).unwrap();
    s.execute("view.zoom100", &json!({})).unwrap();
    let (mut u, fake) = app_on(s);
    open(&mut u, id);
    u.app.run("paint.brush", json!({"color": "#1b1d29"}));
    frames(&mut u, 3);
    (u, fake, id, NodeId(disc))
}

/// What the screen shows at the open layer's pixel (`x`, `y`) of a layer at the page's corner and
/// at 100%: the picture over the layer's own, the layer's own (given its blend mode and the
/// layers clipped to it, as it is on its way to the screen), the picture under it.
fn placed(u: &mut Ui, id: NodeId, x: u32, y: u32) -> ([u8; 3], figcraft_render::View) {
    let (zoom, layer) = (u.app.session.ds().unwrap().view.zoom, super::layer_of(&u.app, id).unwrap());
    assert_eq!(zoom, 1.0);
    let want = egui::Rect::from_min_max(at(u, 0.0, 0.0), at(u, f64::from(layer.width), f64::from(layer.height)));
    let scale = zoom * f64::from(u.ctx.pixels_per_point());
    let (view, under, over, dress) = super::inplace::pictures(&u.app, &u.ctx, id, scale, None, want).unwrap();
    let mut own = shown(u, x, y);
    if let Some(dress) = dress {
        dress.apply(Rect::new(x, y, 1, 1), &mut own, super::to_page(&u.app, id, &layer).unwrap());
    }
    let i =
        (((f64::from(y) + 0.5 - view.origin.1) * scale) as usize * view.width as usize + ((f64::from(x) + 0.5 - view.origin.0) * scale) as usize) * 4;
    let (cover, own_cover) = (u32::from(over[i + 3]), u32::from(own[3]));
    let seen = [0, 1, 2].map(|c| {
        let below = u32::from(own[c]) + (255 - own_cover) * u32::from(under[i + c]) / 255;
        (u32::from(over[i + c]) + (255 - cover) * below / 255) as u8
    });
    (seen, view)
}

/// The page's pixel at the layer's (`x`, `y`) as the document draws it.
fn drawn(u: &Ui, view: &figcraft_render::View, x: u32, y: u32) -> [u8; 3] {
    let ds = u.app.session.ds().unwrap();
    let opts = figcraft_render::Options { lod: true, magnified_image_pixels: true, ..Default::default() };
    let pix = figcraft_render::render_view(&ds.doc, ds.page, view, &opts).unwrap();
    let i = (((f64::from(y) + 0.5 - view.origin.1) * view.scale) as usize * view.width as usize
        + ((f64::from(x) + 0.5 - view.origin.0) * view.scale) as usize)
        * 4;
    [pix.data()[i], pix.data()[i + 1], pix.data()[i + 2]]
}

#[test]
fn the_open_painting_shows_clipped_and_behind_what_is_in_front_as_the_page_will_show_it() {
    let (mut u, _fake, id, _disc) = painting_in_a_disc();
    // A line across the box: over its corners (outside the disc), the disc, and under the square.
    let (a, b) = (at(&u, 3.0, 10.0), at(&u, 77.0, 10.0));
    stroke(&mut u, a, b);
    assert_eq!((stored(&u, id, 4, 10), stored(&u, id, 47, 10)), (INK, INK), "the line is on the layer, corner to corner");
    let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 3);
    // (in the corner; on the disc; under the square; the bare disc; the square on the disc; the page)
    for (x, y) in [(4, 10), (18, 10), (47, 10), (40, 40), (40, 15), (2, 2)] {
        let (seen, view) = placed(&mut u, id, x, y);
        let page = drawn(&u, &view, x, y);
        assert!(near(seen, page), "at ({x}, {y}) the screen shows {seen:?} and the page {page:?}");
    }
    // What was painted outside the disc does not show; on it, it does.
    let (corner, view) = placed(&mut u, id, 4, 10);
    assert!(near(corner, [0xf5, 0xf5, 0xf5]), "{corner:?}");
    assert!(near(placed(&mut u, id, 18, 10).0, [0x1b, 0x1d, 0x29]));
    assert!(!near(drawn(&u, &view, 47, 10), [0x1b, 0x1d, 0x29]), "the square is in front of the line");
}

/// A grey square and, over half of it, a painting painted red on its left half; the painting
/// open. The page is light.
fn painting_over_a_square() -> (Ui, Fake, NodeId, NodeId) {
    let mut s = Session::new();
    s.execute("page.setBackground", &json!({"color": "#f5f5f5"})).unwrap();
    let square = s.execute("shape.rectangle", &json!({"x": 0, "y": 0, "width": 40, "height": 60})).unwrap()["id"].as_u64().unwrap();
    s.execute("node.set", &json!({"id": square, "props": {"fill": "#808080"}})).unwrap();
    let id = NodeId(s.execute("paint.create", &json!({"x": 0, "y": 0, "width": 80, "height": 60})).unwrap()["id"].as_u64().unwrap());
    use base64::Engine;
    let red = base64::engine::general_purpose::STANDARD.encode([200, 40, 40, 255].repeat(60 * 40));
    s.execute("paint.put", &json!({"id": id.0, "x": 10, "y": 10, "width": 60, "height": 40, "pixels": red})).unwrap();
    s.execute("view.zoom100", &json!({})).unwrap();
    let (mut u, fake) = app_on(s);
    open(&mut u, id);
    frames(&mut u, 3);
    (u, fake, id, NodeId(square))
}

/// Waits until the pictures around the open layer were made at least `times` times.
fn pictures_made(u: &mut Ui, times: u32) {
    for _ in 0..400 {
        if u.app.paint.place.made >= times {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
        frames(u, 1);
    }
    panic!("the pictures around the open layer were made {} times, not {times}", u.app.paint.place.made);
}

#[test]
fn the_open_painting_shows_with_its_own_blend_mode_and_opacity_as_the_page_will_show_it() {
    let (mut u, _fake, id, _square) = painting_over_a_square();
    let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 3);
    // (red over the square; red over the page; the bare square; the bare page)
    let spots = [(20, 30), (60, 30), (5, 5), (75, 55)];
    for (blend, opacity) in [("multiply", 1.0), ("screen", 1.0), ("overlay", 0.6), ("difference", 1.0), ("luminosity", 0.5), ("normal", 0.4)] {
        u.app.session.execute("node.set", &json!({"id": id.0, "props": {"blendMode": blend, "opacity": opacity}})).unwrap();
        frames(&mut u, 2);
        for (x, y) in spots {
            let (seen, view) = placed(&mut u, id, x, y);
            let page = drawn(&u, &view, x, y);
            assert!(near(seen, page), "{blend} at {opacity}, at ({x}, {y}): the screen shows {seen:?} and the page {page:?}");
        }
    }
    // Multiplied, the red over the grey square is darker than the red itself: not Normal.
    u.app.session.execute("node.set", &json!({"id": id.0, "props": {"blendMode": "multiply", "opacity": 1.0}})).unwrap();
    frames(&mut u, 2);
    let over_square = placed(&mut u, id, 20, 30).0;
    assert!(over_square[0] < 120 && over_square[0] > 80, "{over_square:?}");
}

#[test]
fn the_open_paintings_picture_is_brought_up_again_when_what_the_page_gives_it_changes() {
    let (mut u, _fake, id, square) = painting_over_a_square();
    pictures_made(&mut u, 1);
    frames(&mut u, 2);
    assert_eq!(u.app.paint.open.as_ref().unwrap().dressed, 0, "a plain painting's picture is its own pixels");
    u.app.session.execute("node.set", &json!({"id": id.0, "props": {"blendMode": "multiply"}})).unwrap();
    let made = u.app.paint.place.made;
    pictures_made(&mut u, made + 1);
    frames(&mut u, 2);
    let first = u.app.paint.open.as_ref().unwrap().dressed;
    assert_eq!(first, u64::from(u.app.paint.place.made), "given the blend mode from the pictures just made");
    // A stroke changes nothing around the layer: the same pictures dress what it paints.
    let (a, b) = (at(&u, 12.0, 20.0), at(&u, 60.0, 20.0));
    stroke(&mut u, a, b);
    frames(&mut u, 2);
    assert_eq!(u.app.paint.open.as_ref().unwrap().dressed, first);
    // What is behind it changes: new pictures, and the picture is given them.
    u.app.session.execute("node.set", &json!({"id": square.0, "props": {"fill": "#303030"}})).unwrap();
    pictures_made(&mut u, first as u32 + 1);
    frames(&mut u, 2);
    assert!(u.app.paint.open.as_ref().unwrap().dressed > first);
    // Normal again: its own pixels again.
    u.app.session.execute("node.set", &json!({"id": id.0, "props": {"blendMode": "normal"}})).unwrap();
    let made = u.app.paint.place.made;
    pictures_made(&mut u, made + 1);
    frames(&mut u, 2);
    assert_eq!(u.app.paint.open.as_ref().unwrap().dressed, 0);
}

#[test]
fn the_layers_clipped_to_the_open_painting_stay_in_sight_and_follow_its_strokes() {
    let (mut u, _fake, id, _square) = painting_over_a_square();
    // A second painting over it, all green, clipped to it.
    let rider = u.app.session.execute("paint.create", &json!({"x": 0, "y": 0, "width": 80, "height": 60})).unwrap()["id"].as_u64().unwrap();
    use base64::Engine;
    let green = base64::engine::general_purpose::STANDARD.encode([30, 160, 60, 255].repeat(80 * 30));
    u.app.session.execute("paint.put", &json!({"id": rider, "x": 0, "y": 0, "width": 80, "height": 30, "pixels": green})).unwrap();
    u.app.session.execute("paint.clip", &json!({"id": rider, "on": true})).unwrap();
    u.app.session.execute("select.set", &json!({"ids": [id.0]})).unwrap();
    frames(&mut u, 3);
    assert_eq!(u.app.paint.mode, Mode::Edit(id), "the painting below is still the one open");
    let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 3);
    // (green on the red; the red below the green's edge; clear: the square, the page)
    for (x, y) in [(20, 20), (60, 20), (20, 40), (5, 5), (75, 5)] {
        let (seen, view) = placed(&mut u, id, x, y);
        let page = drawn(&u, &view, x, y);
        assert!(near(seen, page), "at ({x}, {y}) the screen shows {seen:?} and the page {page:?}");
    }
    assert!(near(placed(&mut u, id, 20, 20).0, [30, 160, 60]), "the clipped painting shows on the open one");
    assert!(near(placed(&mut u, id, 75, 5).0, [0xf5, 0xf5, 0xf5]), "and not where the open one is clear");
    // Multiplying, the open painting darkens what is behind it; the clipped one over it does not.
    u.app.session.execute("node.set", &json!({"id": id.0, "props": {"blendMode": "multiply"}})).unwrap();
    frames(&mut u, 2);
    for (x, y) in [(20, 20), (60, 20), (20, 40), (60, 40), (5, 5)] {
        let (seen, view) = placed(&mut u, id, x, y);
        let page = drawn(&u, &view, x, y);
        assert!(near(seen, page), "multiplying, at ({x}, {y}) the screen shows {seen:?} and the page {page:?}");
    }
    assert!(near(placed(&mut u, id, 20, 20).0, [30, 160, 60]), "the clipped painting is not multiplied with the square");
    // At half opacity too, alone and multiplying: the clipped one shows half through it.
    for blend in ["multiply", "normal"] {
        u.app.session.execute("node.set", &json!({"id": id.0, "props": {"blendMode": blend, "opacity": 0.5}})).unwrap();
        frames(&mut u, 2);
        for (x, y) in [(20, 20), (60, 20), (20, 40), (60, 40), (5, 5)] {
            let (seen, view) = placed(&mut u, id, x, y);
            let page = drawn(&u, &view, x, y);
            assert!(near(seen, page), "{blend} at half opacity, at ({x}, {y}) the screen shows {seen:?} and the page {page:?}");
        }
    }
    u.app.session.execute("node.set", &json!({"id": id.0, "props": {"blendMode": "normal", "opacity": 1.0}})).unwrap();
    frames(&mut u, 2);
    // A stroke on the open painting, through its clear corner: the clipped one shows there at once.
    u.app.run("paint.brush", json!({"color": "#1b1d29", "size": 6}));
    let (a, b) = (at(&u, 72.0, 5.0), at(&u, 78.0, 5.0));
    stroke(&mut u, a, b);
    assert!(near(placed(&mut u, id, 75, 5).0, [30, 160, 60]), "where it was just painted, the clipped painting shows");
}

#[test]
fn the_pictures_around_the_open_painting_are_not_made_again_for_its_own_strokes() {
    let (mut u, _fake, id, disc) = painting_in_a_disc();
    // (the pictures come once the canvas has let the layer go, which takes it a moment)
    for _ in 0..400 {
        if u.app.paint.place.made > 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
        frames(&mut u, 1);
    }
    let made = u.app.paint.place.made;
    assert!(made >= 1, "made as the layer was opened");
    let (a, b) = (at(&u, 3.0, 10.0), at(&u, 77.0, 10.0));
    stroke(&mut u, a, b);
    let (a, b) = (at(&u, 3.0, 30.0), at(&u, 77.0, 30.0));
    stroke(&mut u, a, b);
    frames(&mut u, 3);
    assert_eq!(u.app.paint.place.made, made, "a stroke changes nothing around the layer");
    // The page changing around it does: the disc's colour, the layer's clip.
    u.app.session.execute("node.set", &json!({"id": disc.0, "props": {"fill": "#a03030"}})).unwrap();
    frames(&mut u, 2);
    assert_eq!((u.app.paint.place.made, u.app.paint.mode), (made + 1, Mode::Edit(id)));
    let clip = button(&mut u, layers::CLIP);
    click(&mut u, clip);
    frames(&mut u, 2);
    assert_eq!(u.app.paint.place.made, made + 2);
    assert_ne!(placed(&mut u, id, 4, 10).0, [0xf5, 0xf5, 0xf5], "unclipped, the line shows in the corner");
    // Left, the pictures are let go.
    key(&mut u, Key::Escape);
    frames(&mut u, 40);
    assert!(!u.app.paint.place.holds());
}

#[test]
fn the_pictures_under_and_over_a_layer_put_it_where_the_page_has_it() {
    // (the page with the layer empty, black, white: one pixel each)
    let seen = |empty: [u8; 3], black: [u8; 3], white: [u8; 3], own: [u8; 4]| {
        let px = |c: [u8; 3]| [c[0], c[1], c[2], 255];
        let (under, over) = super::inplace::compose(&px(empty), &px(black), &px(white)).unwrap();
        [0, 1, 2].map(|c| {
            let below = u32::from(own[c]) + (255 - u32::from(own[3])) * u32::from(under[c]) / 255;
            (u32::from(over[c]) + (255 - u32::from(over[3])) * below / 255) as u8
        })
    };
    let red = [200, 0, 0, 255];
    // Nothing in the way: the layer's colour; nothing painted: what is behind.
    assert_eq!(seen([90, 90, 90], [0, 0, 0], [255, 255, 255], red), [200, 0, 0]);
    assert_eq!(seen([90, 90, 90], [0, 0, 0], [255, 255, 255], [0; 4]), [90, 90, 90]);
    // Clipped away, or behind something solid: the page as it is without it.
    assert_eq!(seen([90, 90, 90], [90, 90, 90], [90, 90, 90], red), [90, 90, 90]);
    // At half opacity over grey 100: half of each.
    let half = seen([100, 100, 100], [50, 50, 50], [178, 178, 178], red);
    assert!(half[0].abs_diff(150) <= 2 && half[1].abs_diff(50) <= 2, "{half:?}");
    // Pictures of different sizes are no pictures.
    assert!(super::inplace::compose(&[0; 8], &[0; 4], &[0; 8]).is_none());
}

#[test]
fn an_import_whose_brushes_only_name_an_image_says_a_plain_tip_stands_in() {
    let (mut u, fake, id) = painting(64, 64);
    open(&mut u, id);
    let done = |brushes, plain| Imported::Done { file: "Inks.brushset".to_string(), sets: vec!["Inks".to_string()], brushes, plain };
    let said = |u: &mut Ui| {
        frames(u, 2);
        u.app.ui.toast.as_ref().map(|t| t.0.clone()).unwrap_or_default()
    };
    fake.0.borrow_mut().imported.push(done(3, 2));
    assert_eq!(said(&mut u), "3 brushes imported as \"Inks\". 2 use an image that came with the other app: a plain tip stands in");
    fake.0.borrow_mut().imported.push(done(1, 1));
    assert_eq!(said(&mut u), "1 brush imported as \"Inks\". It uses an image that came with the other app: a plain tip stands in");
    fake.0.borrow_mut().imported.push(done(3, 0));
    assert_eq!(said(&mut u), "3 brushes imported as \"Inks\"");
}

#[test]
fn j_changes_how_strokes_are_steadied_on_a_painting_and_with_the_vector_pencil() {
    let (mut u, _, id) = painting(64, 64);
    open(&mut u, id);
    assert_eq!(u.app.paint.steady.set.way, Way::Off);
    for way in [Way::Smooth, Way::String, Way::Off, Way::Smooth] {
        key(&mut u, Key::J);
        assert_eq!(u.app.paint.steady.set.way, way);
    }
    // each way keeps its own number
    assert_eq!((u.app.paint.steady.set.amount, u.app.paint.steady.set.length), (0.5, 40.0));
    // with Ctrl held it is not Paint mode's key
    let held = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };
    u.frame(vec![Event::Key { key: Key::J, physical_key: None, pressed: true, repeat: false, modifiers: held }]);
    u.frame(vec![Event::Key { key: Key::J, physical_key: None, pressed: false, repeat: false, modifiers: held }]);
    assert_eq!(u.app.paint.steady.set.way, Way::Smooth);
    // the chip's tip says the key
    assert!(steady::TIP.contains("J changes it"), "{}", steady::TIP);
    // the vector pencil, on the other side of the switch
    key(&mut u, Key::Escape);
    frames(&mut u, 2);
    assert_eq!(u.app.session.prefs.plugin_settings["graybox.paint"]["steady"]["mode"].as_str(), Some("smooth"), "kept as the chip's choice is");
    super::vector(&mut u.app);
    frames(&mut u, 2);
    assert_eq!(u.app.session.tool.tool, figcraft_engine::ToolId::Pencil);
    key(&mut u, Key::J);
    assert_eq!(u.app.paint.steady.set.way, Way::String);
    // and with the Move tool in hand J is not taken
    u.app.run("tool.set", json!({"tool": "move"}));
    frames(&mut u, 2);
    key(&mut u, Key::J);
    assert_eq!(u.app.paint.steady.set.way, Way::String);
}

#[test]
fn a_smoothed_stroke_let_go_in_a_turn_ends_round_the_turn() {
    let (mut u, fake, id) = painting(300, 300);
    open(&mut u, id);
    u.app.run("paint.steady", json!({"mode": "smooth", "amount": 1}));
    frames(&mut u, 2);
    // right for 200, then down for 200, 20 a frame
    let steps = undo_steps(&u);
    let from = at(&u, 40.0, 40.0);
    u.frame(vec![Event::PointerMoved(from)]);
    press(&mut u, from, true);
    for i in 1..=10 {
        u.frame(vec![Event::PointerMoved(at(&u, 40.0 + 20.0 * f64::from(i), 40.0))]);
    }
    for i in 1..=10 {
        u.frame(vec![Event::PointerMoved(at(&u, 240.0, 40.0 + 20.0 * f64::from(i)))]);
    }
    let before = path(&fake);
    let behind = before.last().copied().unwrap();
    assert!(behind[0] < 230.0 && behind[1] < 200.0, "the brush is still in the turn: {behind:?}");
    let end = at(&u, 240.0, 240.0);
    press(&mut u, end, false);
    u.frame(vec![]);
    assert!(u.app.paint.drawing.is_none());
    let whole = path(&fake);
    let ending = &whole[before.len()..];
    assert!(ending.len() >= 6, "it ends in steps: {ending:?}");
    let last = whole.last().copied().unwrap();
    assert!((last[0] - 240.0).abs() < 0.01 && (last[1] - 240.0).abs() < 0.01, "at the pointer: {last:?}");
    // The steps swing out towards the corner the pointer turned at, (240, 40): right of the
    // straight way from where the brush was to where the pointer is.
    let (dx, dy) = (240.0 - behind[0], 240.0 - behind[1]);
    let right_of = |p: [f32; 2]| (dy * (p[0] - behind[0]) - dx * (p[1] - behind[1])) / dx.hypot(dy);
    let most = ending.iter().map(|p| right_of(*p)).fold(0.0, f32::max);
    assert!(most > 5.0, "{most} off the straight way at the most: {ending:?}");
    assert!(ending.iter().all(|p| right_of(*p) > -0.5), "never on the other side: {ending:?}");
    // one stroke, one undo step
    assert_eq!(undo_steps(&u), steps + 1);
}

#[test]
fn the_vector_pencils_smoothed_stroke_ends_round_the_turn_too() {
    let mut u = Ui::new(Session::new());
    u.app.paint.studio = Box::new(Fake::default());
    frames(&mut u, 2);
    super::vector(&mut u.app);
    frames(&mut u, 2);
    let c = u.app.canvas.rect.center();
    let corner = |dx: f32, dy: f32| c + egui::vec2(dx - 100.0, dy - 100.0);
    u.app.run("paint.steady", json!({"mode": "smooth", "amount": 1}));
    frames(&mut u, 2);
    // right for 200, then down for 200, 20 a frame
    u.frame(vec![Event::PointerMoved(corner(0.0, 0.0))]);
    press(&mut u, corner(0.0, 0.0), true);
    for i in 1..=10 {
        u.frame(vec![Event::PointerMoved(corner(20.0 * i as f32, 0.0))]);
    }
    for i in 1..=10 {
        u.frame(vec![Event::PointerMoved(corner(200.0, 20.0 * i as f32))]);
    }
    let behind = u.app.paint.steady.pencil.as_ref().map(|(s, _)| s.brush()).expect("the pencil's stroke is steadied");
    let end = corner(200.0, 200.0);
    assert!(end.x - behind[0] > 10.0 && end.y - behind[1] > 40.0, "the brush is still in the turn: {behind:?}");
    press(&mut u, end, false);
    u.frame(vec![]);
    assert!(u.app.paint.steady.pencil.is_none());
    let zoom = u.app.session.ds().unwrap().view.zoom;
    let doc = u.app.session.doc().unwrap();
    let drawn = doc.nodes().filter(|n| matches!(n.kind, figcraft_doc::NodeKind::Vector { .. })).last().expect("the pencil drew a vector");
    // the stroke reaches the pointer: as wide and as tall as the hand went (200 screen points)
    assert!((drawn.width * zoom - 200.0).abs() < 2.0 && (drawn.height * zoom - 200.0).abs() < 2.0, "{} x {}", drawn.width, drawn.height);
    // And it does not cut straight across from where the brush was to the pointer: the middle of
    // that straight way is off the line drawn (a straight ending passes under 2 points from it,
    // the pencil's own fitting; the ending leans half way to where less smoothing would go).
    let figcraft_doc::NodeKind::Vector { network } = &drawn.kind else { panic!("a vector") };
    let middle = u.app.to_page(Pos2::new((behind[0] + end.x) / 2.0, (behind[1] + end.y) / 2.0));
    let mut nearest = f64::MAX;
    for i in 0..network.segments.len() {
        let cubic = network.cubic(i).unwrap();
        for step in 0..=40 {
            use figcraft_geom::kurbo::ParamCurve;
            let p = drawn.transform * cubic.eval(f64::from(step) / 40.0);
            nearest = nearest.min((p.x - middle.x).hypot(p.y - middle.y));
        }
    }
    assert!(nearest * zoom > 4.0, "the line passes {} screen points from the straight way's middle", nearest * zoom);
}

/// A 1280-point window with both panels open leaves a canvas too narrow for the pill in one row
/// (it ran under the Design panel, and Done, the clipping mask, the alpha lock and the pen could
/// not be reached). There it is two rows, every control on the canvas and working.
#[test]
fn the_pill_is_two_rows_on_a_narrow_canvas() {
    let (mut u, _, id) = painting(64, 64);
    // (a window wide enough: one row, the options beside the tools)
    open(&mut u, id);
    assert_eq!(panel::pen_button(&u.app).y, panel::tool_button(&u.app, Tool::Brush).y);
    key(&mut u, Key::Escape);
    frames(&mut u, 2);
    u.screen = egui::vec2(1280.0, 800.0);
    frames(&mut u, 3);
    open(&mut u, id);
    let canvas = u.app.canvas.rect;
    assert!(canvas.width() < 860.0, "the canvas is narrow: {}", canvas.width());
    let [lock, clip] = panel::layer_buttons(&u.app);
    let places = [
        ("brush tool", panel::tool_button(&u.app, Tool::Brush)),
        ("move tool", panel::tool_button(&u.app, Tool::Move)),
        ("colour", panel::swatch_button(&u.app)),
        ("brush list", panel::brush_button(&u.app)),
        ("pen", panel::pen_button(&u.app)),
        ("alpha lock", lock),
        ("clip", clip),
        ("done", panel::done_at(&u.app)),
        ("smoothing", panel::steady_chip(&u.app)),
        ("vector side", panel::kind_button(&u.app, Kind::Vector)),
    ];
    for (name, p) in places {
        assert!(canvas.shrink(20.0).contains(p), "{name} is on the canvas: {p:?} in {canvas:?}");
    }
    // the options are in a row of their own, over the tools
    assert!(panel::pen_button(&u.app).y < panel::tool_button(&u.app, Tool::Brush).y - 40.0);
    assert!(panel::kind_button(&u.app, Kind::Vector).y < panel::pen_button(&u.app).y - 30.0, "the switch is over both rows");
    // and each is clicked where it is
    let pen = panel::pen_button(&u.app);
    click(&mut u, pen);
    assert!(u.app.paint.pen.open, "the pen's readout opens");
    key(&mut u, Key::Escape);
    click(&mut u, lock);
    assert!(super::locked(&u.app, id), "the alpha lock is switched on");
    let (eraser, done) = (panel::tool_button(&u.app, Tool::Eraser), panel::done_at(&u.app));
    click(&mut u, eraser);
    assert_eq!(u.app.paint.tool, Tool::Eraser);
    click(&mut u, done);
    frames(&mut u, 2);
    assert_eq!(u.app.paint.mode, Mode::Off, "Done leaves");
}

/// The Pixel / Vector switch stays over the pill's middle while the chip at its right has room,
/// and moves left just as far as that chip needs on a canvas too narrow for it.
#[test]
fn the_switch_makes_room_for_the_chip_at_its_right() {
    use crate::layers_drag_tests::Ui;
    let mut u = Ui::new(Session::new());
    u.app.run("tool.set", json!({"tool": "pencil"}));
    frames(&mut u, 3);
    let middle = u.app.canvas.rect.center().x;
    assert!((panel::kind_switch_rect(&u.app).center().x - middle).abs() < 0.5, "over the middle on a wide canvas");
    u.screen = egui::vec2(1150.0, 720.0);
    frames(&mut u, 3);
    let canvas = u.app.canvas.rect;
    let switch = panel::kind_switch_rect(&u.app);
    assert!(switch.center().x < canvas.center().x - 10.0, "it moved left: {switch:?} on {canvas:?}");
    // the pencil's chip, right of it, ends on the canvas, clear of the help button's corner
    assert!(switch.max.x + 8.0 + super::vector::CHIP_W <= canvas.max.x - 40.0);
    // and the smoothing chip, left of it, starts on the canvas
    assert!(panel::steady_chip(&u.app).x - 62.0 >= canvas.min.x + 8.0);
}

/// A scroll of `lines` notches at `p` with `modifiers` held, then two frames for egui's smoothing.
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
    u.frame_with(vec![], modifiers);
    u.frame_with(vec![], modifiers);
}

/// Alt + scroll sizes the brush in Paint mode (G20.6), as in Pixel mode: a notch up is one `]`
/// step bigger, down one smaller, inside the size slider's range; the view neither zooms nor
/// scrolls, and the brush's circle (not the eyedropper) stays shown while Alt is held.
#[test]
fn alt_and_the_scroll_wheel_size_the_paint_brush_without_moving_the_view() {
    let (mut u, _fake, id) = painting(200, 100);
    open(&mut u, id);
    let p = at(&u, 50.0, 50.0);
    u.frame(vec![Event::PointerMoved(p)]);
    let view = |u: &Ui| {
        let v = &u.app.session.ds().unwrap().view;
        (v.zoom, v.cx, v.cy)
    };
    let before = view(&u);
    assert_eq!(u.app.paint.tips[0].size, 12.0);
    wheel(&mut u, p, 1.0, ALT);
    assert_eq!(u.app.paint.tips[0].size, 14.0, "a notch up grows the brush by a step");
    wheel(&mut u, p, 3.0, ALT);
    assert_eq!(u.app.paint.tips[0].size, 20.0);
    wheel(&mut u, p, -2.0, ALT);
    assert_eq!(u.app.paint.tips[0].size, 16.0, "down shrinks it");
    wheel(&mut u, p, -40.0, ALT);
    assert_eq!(u.app.paint.tips[0].size, 1.0, "never below one pixel");
    wheel(&mut u, p, 128.0, ALT);
    wheel(&mut u, p, 128.0, ALT);
    assert_eq!(u.app.paint.tips[0].size, super::MAX_BRUSH, "never above the size slider's largest");
    assert_eq!(view(&u), before, "the view did not zoom or scroll");
    // Alt still held: the brush's circle shows, not the eyedropper
    assert!(u.app.paint.alt_sizing);
    assert!(!u.app.paint.picking, "Alt sizing is not the eyedropper");
    assert_eq!(u.app.paint.tool_now(), Tool::Brush);
    u.frame(vec![]);
    assert!(!u.app.paint.alt_sizing, "letting go of Alt gives the eyedropper back");
    // the eraser has its own size
    u.app.paint.pick(Tool::Eraser);
    wheel(&mut u, p, 1.0, ALT);
    assert_eq!(u.app.paint.tips[1].size, 26.0);
    // without Alt the wheel is the canvas's again
    wheel(&mut u, p, 2.0, Modifiers::NONE);
    assert_eq!(u.app.paint.tips[1].size, 26.0);
    assert_ne!(view(&u), before, "a plain scroll moves the view");
}

/// Paint mode off: Alt + scroll is not the brush's.
#[test]
fn alt_scroll_does_nothing_to_the_paint_brush_outside_paint_mode() {
    let (mut u, _fake, id) = painting(200, 100);
    assert_eq!(u.app.paint.mode, Mode::Off);
    let p = at(&u, 50.0, 50.0);
    wheel(&mut u, p, 3.0, ALT);
    assert_eq!(u.app.paint.tips[0].size, 12.0);
    assert!(!u.app.paint.alt_sizing);
    open(&mut u, id);
    super::leave(&mut u.app);
    u.frame(vec![]);
    wheel(&mut u, p, 3.0, ALT);
    assert_eq!(u.app.paint.tips[0].size, 12.0, "not after leaving it either");
}
