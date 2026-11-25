//! A pasted picture floats over the sprite before it lands (G16.10), as in Aseprite: it shows a box
//! with eight handles; dragging a handle resizes it (Shift keeps its proportions), dragging inside
//! moves it, and the size snaps to whole art pixels with a small label while it changes.
//!
//! The paste is one engine gesture held open: every change cancels it and pastes again from the
//! source (the original PNG or the copied layers), so what shows is always drawn from the original,
//! never from pixels already scaled, and going down and back up loses nothing. Enter, a click
//! outside the box, another tool or another command stamps it (one undo step); Esc, Delete or
//! Ctrl+Z take it back and leave the art as it was.

use egui::{Color32, CursorIcon, Key, Modifiers, Pos2, Rect, Shape, Stroke, vec2};
use figcraft_doc::NodeId;
use figcraft_pixel::Sprite;
use figcraft_pixel::float::{Placed, moved, resize};
use serde_json::{Value, json};

use super::{Gesture, Mode, Tool, art_to_page, art_to_screen};
use crate::FigApp;

/// Screen points from a handle's centre that still grab it.
const GRAB: f32 = 9.0;
/// A handle's side on screen.
const HANDLE: f32 = 8.0;

/// What the floating picture is made from.
#[derive(Clone, Debug)]
pub(crate) enum Source {
    /// The copied pixels, the original PNG (base64): resized nearest pixel from it each time.
    Png(String),
    /// The layers copied on the canvas: drawn again from the vector at each size.
    Layers,
}

/// The paste on its way to the sprite.
#[derive(Clone, Debug)]
pub(crate) struct Floating {
    source: Source,
    /// The picture's own size: what Shift keeps the proportions of, and where a resize started.
    native: (u32, u32),
    /// Where it sits now and how big it is.
    at: Placed,
    /// The layer id and frame it floats over.
    cel: (u32, usize),
    /// The tool it was pasted with: picking another one stamps it.
    tool: Tool,
}

/// Whether a paste is floating.
pub(crate) fn active(app: &FigApp) -> bool {
    app.pixel.float.is_some()
}

/// Starts floating `source` over the cel being edited, at `x`, `y`. False when it could not (an
/// older gesture is still open, or the picture can't be pasted): nothing has changed then.
pub(super) fn start(app: &mut FigApp, source: Source, x: i64, y: i64) -> bool {
    commit(app);
    let Mode::Edit(id) = app.pixel.mode else { return false };
    let Some(d) = super::decode(app, id) else { return false };
    if app.session.begin_interaction("Paste").is_err() {
        return false;
    }
    let mut f = Floating { source, native: (1, 1), at: Placed::new(x, y, 1, 1), cel: (d.layer, d.frame), tool: Tool::Move };
    let Some(v) = app.run("pixel.paste", params(id, &f, None)) else {
        let _ = app.session.cancel_interaction();
        return false;
    };
    let side = |k: &str| v.get(k).and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).unwrap_or(1);
    f.native = (side("width"), side("height"));
    f.at = Placed::new(x, y, f.native.0, f.native.1);
    app.pixel.float = Some(f);
    true
}

/// Starts floating a picture that comes from outside the app (it has no place of its own): in the
/// middle of the board, at its own size or, when it is bigger than the board, the biggest size that
/// fits with its proportions kept. The PNG stays the source of every later size. False when it could
/// not start (nothing has changed then).
pub(super) fn start_outside(app: &mut FigApp, png: String) -> bool {
    if !start(app, Source::Png(png), 0, 0) {
        return false;
    }
    let (Mode::Edit(id), Some(f)) = (app.pixel.mode, app.pixel.float.clone()) else { return true };
    if let Some(d) = super::decode(app, id) {
        let at = figcraft_pixel::float::start_on_board((d.sprite.width, d.sprite.height), f.native);
        set(app, at);
    }
    // `set` drops the float when the picture can't go there: the art is as it was then.
    active(app)
}

/// The `pixel.paste` params for `f`, at `at` and its size when given (else the picture's own).
fn params(id: NodeId, f: &Floating, sized: Option<Placed>) -> Value {
    let at = sized.unwrap_or(f.at);
    let mut p = json!({"id": id.0, "layer": f.cel.0, "frame": f.cel.1, "x": at.x, "y": at.y});
    if let Some(o) = p.as_object_mut() {
        match &f.source {
            Source::Png(png) => o.insert("png".into(), json!(png)),
            Source::Layers => o.insert("clipboard".into(), json!(true)),
        };
        if sized.is_some() {
            o.insert("width".into(), json!(at.w));
            o.insert("height".into(), json!(at.h));
        }
    }
    p
}

/// Puts the floating picture at `at` (a new place or size): the last paste is taken back and made
/// again from the source. Nothing happens when it is where it was.
fn set(app: &mut FigApp, at: Placed) {
    let (Mode::Edit(id), Some(f)) = (app.pixel.mode, app.pixel.float.clone()) else { return };
    if f.at == at {
        return;
    }
    let _ = app.session.cancel_interaction();
    let ok = app.session.begin_interaction("Paste").is_ok() && app.run("pixel.paste", params(id, &f, Some(at))).is_some();
    if ok {
        if let Some(f) = app.pixel.float.as_mut() {
            f.at = at;
        }
    } else {
        // It can't go there: the art goes back as it was and the float is dropped.
        let _ = app.session.cancel_interaction();
        app.pixel.float = None;
        app.pixel.gesture = None;
    }
}

/// Stamps the floating picture onto the cel: one undo step. Nothing floating: nothing happens.
pub(crate) fn commit(app: &mut FigApp) {
    if app.pixel.float.take().is_some() {
        let _ = app.session.commit_interaction();
    }
    if matches!(app.pixel.gesture, Some(Gesture::Float { .. })) {
        app.pixel.gesture = None;
    }
}

/// Takes the floating picture back: the art is as it was before the paste.
pub(crate) fn cancel(app: &mut FigApp) {
    if app.pixel.float.take().is_some() {
        let _ = app.session.cancel_interaction();
    }
    if matches!(app.pixel.gesture, Some(Gesture::Float { .. })) {
        app.pixel.gesture = None;
    }
}

/// A key while a picture floats: Enter stamps, Esc, Delete and Ctrl+Z cancel, the arrows move it
/// (Shift: ten pixels). True when the key was used.
pub(super) fn key(app: &mut FigApp, key: Key, mods: Modifiers) -> bool {
    let Some(f) = app.pixel.float.clone() else { return false };
    let cmd = mods.command || mods.ctrl;
    match key {
        Key::Enter => commit(app),
        Key::Escape | Key::Delete | Key::Backspace if !cmd => cancel(app),
        Key::Z if cmd && !mods.shift && !mods.alt => cancel(app),
        Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown if !cmd => {
            let step = if mods.shift { 10 } else { 1 };
            let (dx, dy) = match key {
                Key::ArrowLeft => (-step, 0),
                Key::ArrowRight => (step, 0),
                Key::ArrowUp => (0, -step),
                _ => (0, step),
            };
            set(app, Placed::new(f.at.x + dx, f.at.y + dy, f.at.w, f.at.h));
        }
        _ => return false,
    }
    true
}

/// What stamps a floating picture each frame: another tool, another layer or frame, or the colour
/// picker opening.
pub(super) fn settle(app: &mut FigApp) {
    let Some((tool, floats_on)) = app.pixel.float.as_ref().map(|f| (f.tool, f.cel)) else { return };
    let Mode::Edit(id) = app.pixel.mode else {
        commit(app);
        return;
    };
    let cel = super::decode(app, id).map(|d| (d.layer, d.frame));
    if app.pixel.tool != tool || cel != Some(floats_on) || app.ui.picker.is_some() {
        commit(app);
    }
}

/// The eight handles `(hx, hy)` of `at` on screen: the corners first, then the sides.
fn handles(app: &FigApp, xf: figcraft_geom::Affine, at: Placed) -> [((i8, i8), Pos2); 8] {
    let (x0, y0) = (at.x as f64, at.y as f64);
    let (x1, y1) = (x0 + f64::from(at.w), y0 + f64::from(at.h));
    let (xm, ym) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let p = |x: f64, y: f64| art_to_screen(app, xf, x, y);
    [
        ((-1, -1), p(x0, y0)),
        ((1, -1), p(x1, y0)),
        ((1, 1), p(x1, y1)),
        ((-1, 1), p(x0, y1)),
        ((0, -1), p(xm, y0)),
        ((1, 0), p(x1, ym)),
        ((0, 1), p(xm, y1)),
        ((-1, 0), p(x0, ym)),
    ]
}

fn cursor(handle: Option<(i8, i8)>) -> CursorIcon {
    match handle {
        None => CursorIcon::Move,
        Some((0, _)) => CursorIcon::ResizeVertical,
        Some((_, 0)) => CursorIcon::ResizeHorizontal,
        Some((x, y)) if x == y => CursorIcon::ResizeNwSe,
        Some(_) => CursorIcon::ResizeNeSw,
    }
}

/// The art point (fractional) under screen point `pos`.
fn art_point(app: &FigApp, xf: figcraft_geom::Affine, pos: Pos2) -> Option<(f64, f64)> {
    if xf.determinant().abs() < 1e-12 {
        return None;
    }
    let p = xf.inverse() * app.to_page(pos);
    (p.x.is_finite() && p.y.is_finite()).then_some((p.x, p.y))
}

/// A press, drag or release with a picture floating. True when it took the pointer: on a handle or
/// inside the box, while it is dragged, or on a press outside, which stamps the picture.
pub(super) fn pointer(
    app: &mut FigApp,
    ui: &egui::Ui,
    resp: &egui::Response,
    pos: Pos2,
    id: NodeId,
    sprite: &Sprite,
    pressed: bool,
    down: bool,
) -> bool {
    let Some(f) = app.pixel.float.clone() else { return false };
    let Some(xf) = art_to_page(app, id, sprite) else { return false };
    let Some(now) = art_point(app, xf, pos) else { return false };
    let mods = ui.input(|i| i.modifiers);
    if let Some(Gesture::Float { handle, start, from }) = app.pixel.gesture.clone() {
        super::set_cursor(app, ui.ctx(), cursor(handle));
        if !down {
            app.pixel.gesture = None;
            return true;
        }
        let (dx, dy) = (now.0 - from.0, now.1 - from.1);
        let at = match handle {
            None => moved(start, dx, dy),
            Some(h) => resize(start, h, dx, dy, mods.shift.then_some(f.native)),
        };
        set(app, at);
        return true;
    }
    if app.pixel.gesture.is_some() || !resp.hovered() {
        return false;
    }
    let grabbed = handles(app, xf, f.at).iter().find(|(_, p)| p.distance(pos) <= GRAB).map(|(h, _)| *h);
    let inside = f.at.contains(now.0, now.1);
    if grabbed.is_none() && !inside {
        // A click outside the box lands the picture; it is not also a stroke or a selection.
        if pressed {
            commit(app);
            return true;
        }
        return false;
    }
    super::set_cursor(app, ui.ctx(), cursor(grabbed));
    if pressed {
        app.pixel.gesture = Some(Gesture::Float { handle: grabbed, start: f.at, from: now });
    }
    true
}

/// The box, its handles and, while it changes, its size in art pixels.
pub(super) fn draw(app: &FigApp, painter: &egui::Painter, id: NodeId, sprite: &Sprite) {
    let Some(f) = &app.pixel.float else { return };
    let Some(xf) = art_to_page(app, id, sprite) else { return };
    let accent = crate::theme::canvas_accent(painter.ctx());
    let (x0, y0) = (f.at.x as f64, f.at.y as f64);
    let (x1, y1) = (x0 + f64::from(f.at.w), y0 + f64::from(f.at.h));
    let q: Vec<Pos2> = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)].iter().map(|(x, y)| art_to_screen(app, xf, *x, *y)).collect();
    painter.add(Shape::closed_line(q.clone(), Stroke::new(3.0, Color32::from_black_alpha(90))));
    painter.add(Shape::dashed_line(&[q[0], q[1], q[2], q[3], q[0]], Stroke::new(1.5, accent), 5.0, 3.0));
    for (_, p) in handles(app, xf, f.at) {
        let r = Rect::from_center_size(p, vec2(HANDLE, HANDLE));
        painter.rect_filled(r, egui::CornerRadius::same(1), Color32::WHITE);
        painter.rect_stroke(r, egui::CornerRadius::same(1), Stroke::new(1.5, accent), egui::StrokeKind::Inside);
    }
    if matches!(app.pixel.gesture, Some(Gesture::Float { .. })) {
        let below = q.iter().map(|p| p.y).fold(f32::MIN, f32::max);
        let mid = (q[0].x + q[1].x) / 2.0;
        let galley = painter.layout_no_wrap(format!("{} × {} px", f.at.w, f.at.h), crate::theme::semibold(11.0), Color32::WHITE);
        let at = Pos2::new(mid - galley.size().x / 2.0, below + 12.0);
        painter.rect_filled(Rect::from_min_size(at - vec2(5.0, 2.0), galley.size() + vec2(10.0, 4.0)), egui::CornerRadius::same(4), accent);
        painter.galley(at, galley, Color32::WHITE);
    }
}

/// The box a floating picture is in (tests).
#[cfg(test)]
pub(super) fn placed(app: &FigApp) -> Option<Placed> {
    app.pixel.float.as_ref().map(|f| f.at)
}

/// The screen point of handle `handle` of the floating picture (tests).
#[cfg(test)]
pub(super) fn handle_point(app: &FigApp, id: NodeId, sprite: &Sprite, handle: (i8, i8)) -> Option<Pos2> {
    let f = app.pixel.float.as_ref()?;
    let xf = art_to_page(app, id, sprite)?;
    handles(app, xf, f.at).iter().find(|(h, _)| *h == handle).map(|(_, p)| *p)
}
