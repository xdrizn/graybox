//! A floating piece in Paint mode (G18.7): what is selected, lifted off the layer to be moved,
//! scaled and turned with handles, or a picture pasted that has not landed yet.
//!
//! With the Move tool in hand the selected pixels (the whole painting when nothing is selected)
//! are lifted at once: the board holds the layer without them and the piece is drawn over it as
//! one picture, carried by a matrix. Nothing is made anew while it is carried: the screen scales
//! and turns the same picture. It lands (Enter, another tool, leaving Paint mode, a save) with one
//! `paint.transform`, or one `paint.paste` for a pasted picture: one undo step, its pixels made
//! anew once ([`figcraft_paint::place`]). Esc or Ctrl+Z puts it back where it was.

use egui::{Color32, ColorImage, CursorIcon, Key, Modifiers, Pos2, Rect, Shape, Stroke, TextureOptions, vec2};
use figcraft_doc::NodeId;
use figcraft_geom::Affine;
use figcraft_paint::place::{self, Matrix};
use figcraft_paint::{Raster, Rect as Area};
use serde_json::json;
use web_time::Instant;

use super::select::{OnScreen, run};
use super::{Mode, Tool, inplace, layer_of, to_page, union};
use crate::FigApp;
use crate::theme::Tokens;

/// How near the pointer must be to a handle to take it (screen points), and how far over the
/// piece's top side the knob that turns it sits.
const REACH: f32 = 9.0;
const KNOB: f32 = 26.0;
/// Where the eight handles are on the piece's box, as shares of its width and height: the four
/// corners and the four sides, clockwise from the top left.
const HANDLES: [(f64, f64); 8] = [(0.0, 0.0), (0.5, 0.0), (1.0, 0.0), (1.0, 0.5), (1.0, 1.0), (0.5, 1.0), (0.0, 1.0), (0.0, 0.5)];

/// Where a floating piece came from.
enum Kind {
    /// Lifted off the layer: `was` is what box `hole` of the layer held before.
    Lifted { hole: Area, was: Raster, selected: bool },
    /// Pasted: it was never on the layer.
    Brought,
}

/// What of the piece the pointer has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum What {
    Move,
    /// One of [`HANDLES`].
    Scale(usize),
    Turn,
}

/// A quick turn from the pill.
#[derive(Clone, Copy)]
pub(crate) enum Turn {
    FlipH,
    FlipV,
    Quarter,
}

struct Grab {
    what: What,
    /// Where the pointer took it, in the layer's pixels, and the matrix it had then.
    from: (f64, f64),
    start: Matrix,
}

/// A piece floating over layer `id`.
pub(crate) struct Float {
    pub(crate) id: NodeId,
    /// The document it floats over: when that changes under it, it is put back.
    doc: Option<usize>,
    kind: Kind,
    /// Its pixels, and where their top left was on the layer before it was carried.
    piece: Raster,
    at: (i64, i64),
    /// Where it is carried: the layer's pixels to the layer's pixels.
    pub(crate) matrix: Matrix,
    texture: Option<egui::TextureHandle>,
    nearest: bool,
    grab: Option<Grab>,
    /// The time between frames while the pointer carries it, for the log.
    frames: Vec<f32>,
    last_frame: Option<Instant>,
}

impl Float {
    /// The matrix the selection's outline is carried by: a piece lifted from a selection takes
    /// the outline along.
    pub(super) fn carries(&self) -> Option<Matrix> {
        matches!(self.kind, Kind::Lifted { selected: true, .. }).then_some(self.matrix)
    }

    /// Whether anything was done to it: a pasted picture always (it is not on the layer yet).
    pub(crate) fn touched(&self) -> bool {
        matches!(self.kind, Kind::Brought) || !self.matrix.is_identity()
    }

    /// The piece's box before it is carried, in the layer's pixels.
    fn sides(&self) -> (f64, f64, f64, f64) {
        let (x, y) = (self.at.0 as f64, self.at.1 as f64);
        (x, y, x + f64::from(self.piece.width()), y + f64::from(self.piece.height()))
    }

    /// The point of the box at shares `u`, `v` of its width and height, before it is carried.
    fn local(&self, u: f64, v: f64) -> (f64, f64) {
        let (x0, y0, x1, y1) = self.sides();
        (x0 + (x1 - x0) * u, y0 + (y1 - y0) * v)
    }

    /// The same point where the piece is now, in the layer's pixels.
    fn carried(&self, u: f64, v: f64) -> (f64, f64) {
        let (x, y) = self.local(u, v);
        self.matrix.apply(x, y)
    }

    /// Where the knob that turns it is on screen.
    fn knob(&self, on: &OnScreen) -> Pos2 {
        let at = |u, v| {
            let (x, y) = self.carried(u, v);
            on.at(x, y)
        };
        let (top, middle) = (at(0.5, 0.0), at(0.5, 0.5));
        let up = top - middle;
        let up = if up.length() > 0.01 { up.normalized() } else { vec2(0.0, -1.0) };
        top + up * KNOB
    }

    /// What of it is under screen point `pos`: the knob, a handle, else the piece itself (a drag
    /// anywhere else moves it too).
    fn hit(&self, on: &OnScreen, pos: Pos2) -> What {
        if self.knob(on).distance(pos) <= REACH {
            return What::Turn;
        }
        let near = HANDLES.iter().enumerate().find(|(_, (u, v))| {
            let (x, y) = self.carried(*u, *v);
            on.at(x, y).distance(pos) <= REACH
        });
        near.map_or(What::Move, |(i, _)| What::Scale(i))
    }

    /// The matrix it has with the pointer at `p` (the layer's pixels) since it took `grab`. A
    /// corner keeps the piece's proportions and a turn goes freely; with `free` (Shift) a corner
    /// stretches each way on its own and a turn goes in steps of 15°.
    fn dragged(&self, grab: &Grab, p: (f64, f64), free: bool) -> Matrix {
        let next = match grab.what {
            What::Move => grab.start.then(&Matrix::translate((p.0 - grab.from.0).round(), (p.1 - grab.from.1).round())),
            What::Scale(i) => {
                let Some((u, v)) = HANDLES.get(i).copied() else { return self.matrix };
                let Some(back) = grab.start.inverse() else { return self.matrix };
                let (q, h, a) = (back.apply(p.0, p.1), self.local(u, v), self.local(1.0 - u, 1.0 - v));
                let (w, hgt) = (f64::from(self.piece.width()), f64::from(self.piece.height()));
                // (never thinner than a pixel, never flat)
                let fit = |s: f64, side: f64| if s.abs() * side < 1.0 { (1.0 / side).copysign(if s == 0.0 { 1.0 } else { s }) } else { s };
                let along = |q: f64, h: f64, a: f64| if (h - a).abs() < 1e-9 { 1.0 } else { (q - a) / (h - a) };
                let (mut sx, mut sy) = (along(q.0, h.0, a.0), along(q.1, h.1, a.1));
                let corner = u != 0.5 && v != 0.5;
                if corner && !free {
                    // as far as the pointer went along the box's diagonal
                    let (dx, dy) = (h.0 - a.0, h.1 - a.1);
                    let s = ((q.0 - a.0) * dx + (q.1 - a.1) * dy) / (dx * dx + dy * dy).max(1e-9);
                    (sx, sy) = (s, s);
                }
                if u == 0.5 {
                    sx = 1.0;
                }
                if v == 0.5 {
                    sy = 1.0;
                }
                Matrix::scale_about(fit(sx, w), fit(sy, hgt), a.0, a.1).then(&grab.start)
            }
            What::Turn => {
                let (cx, cy) = self.local(0.5, 0.5);
                let c = grab.start.apply(cx, cy);
                let angle = |q: (f64, f64)| (q.1 - c.1).atan2(q.0 - c.0);
                let mut by = angle(p) - angle(grab.from);
                if free {
                    let step = std::f64::consts::PI / 12.0;
                    let was = grab.start.b.atan2(grab.start.a);
                    by = ((was + by) / step).round() * step - was;
                }
                grab.start.then(&Matrix::rotate_about(by, c.0, c.1))
            }
        };
        // (one the document would refuse is not taken)
        Matrix::new(next.to_array()).unwrap_or(self.matrix)
    }
}

fn doc_now(app: &FigApp) -> Option<usize> {
    inplace::doc_of(app)
}

/// Whether a piece floats that something was done to (Enter lands it, Esc puts it back).
pub(crate) fn touched(app: &FigApp) -> bool {
    app.paint.sel.float.as_ref().is_some_and(Float::touched)
}

/// What box `hole` of the open layer held goes back on its board.
fn restore(app: &mut FigApp, id: NodeId, hole: Area, was: &Raster) {
    if let Some(open) = app.paint.open.as_mut().filter(|o| o.id == id) {
        let _ = open.board.upload(hole, was);
        open.stale = union(open.stale, hole);
    }
}

/// Lifts what is selected of layer `id` off its board, to be carried. False when the board is not
/// ready or nothing painted is selected.
fn lift(app: &mut FigApp, id: NodeId) -> bool {
    let Some(layer) = layer_of(app, id) else { return false };
    let Some(open) = app.paint.open.as_mut().filter(|o| o.id == id && !o.board.lost()) else { return false };
    let started = Instant::now();
    let Ok(pixels) = open.board.read(layer.bounds()) else { return false };
    let mask = open.selection.as_ref().map(|h| &h.mask);
    let Some((piece, left)) = place::lift(&pixels, mask) else { return false };
    // (the box the selection takes pixels from: with a soft edge it is wider than the piece)
    let hole = mask.and_then(|m| m.bounds()).unwrap_or(Area::new(piece.x, piece.y, piece.raster.width(), piece.raster.height()));
    let (Some(was), Some(without)) = (pixels.crop(hole), left.crop(hole)) else { return false };
    if open.board.upload(hole, &without).is_err() {
        return false;
    }
    open.stale = union(open.stale, hole);
    let selected = mask.is_some();
    log::info!(
        "paint: a piece of {}×{} lifted off a {}×{} layer in {:.1} ms",
        piece.raster.width(),
        piece.raster.height(),
        layer.width,
        layer.height,
        started.elapsed().as_secs_f32() * 1000.0
    );
    app.paint.sel.float = Some(Float {
        id,
        doc: doc_now(app),
        kind: Kind::Lifted { hole, was, selected },
        at: (i64::from(piece.x), i64::from(piece.y)),
        piece: piece.raster,
        matrix: Matrix::IDENTITY,
        texture: None,
        nearest: false,
        grab: None,
        frames: Vec::new(),
        last_frame: None,
    });
    true
}

/// A picture pasted into layer `id` floats: at `at` (its top left, where it was copied), or with
/// none in the middle of the painting, made smaller when it does not fit. The Move tool takes it.
pub(super) fn bring(app: &mut FigApp, id: NodeId, piece: Raster, at: Option<(i64, i64)>) {
    let Some(layer) = layer_of(app, id) else { return };
    let (w, h) = (f64::from(piece.width()), f64::from(piece.height()));
    let (lw, lh) = (f64::from(layer.width), f64::from(layer.height));
    let (place, matrix) = match at {
        Some(at) => (at, Matrix::IDENTITY),
        None => {
            let at = (((lw - w) / 2.0).round() as i64, ((lh - h) / 2.0).round() as i64);
            let fit = (lw / w).min(lh / h);
            let matrix = if fit < 1.0 { Matrix::scale_about(fit, fit, lw / 2.0, lh / 2.0) } else { Matrix::IDENTITY };
            (at, matrix)
        }
    };
    app.paint.sel.float = Some(Float {
        id,
        doc: doc_now(app),
        kind: Kind::Brought,
        piece,
        at: place,
        matrix,
        texture: None,
        nearest: false,
        grab: None,
        frames: Vec::new(),
        last_frame: None,
    });
    app.paint.pick(Tool::Move);
}

/// The floating piece lands where it is: one undo step (none when it was lifted and never moved).
pub(crate) fn land(app: &mut FigApp) {
    let Some(f) = app.paint.sel.float.take() else { return };
    let started = Instant::now();
    let (w, h) = (f.piece.width(), f.piece.height());
    let done = match f.kind {
        Kind::Lifted { hole, was, .. } => {
            restore(app, f.id, hole, &was);
            if f.matrix.is_identity() {
                return;
            }
            run(app, f.id, "paint.transform", json!({"matrix": f.matrix.to_array()})).is_some()
        }
        Kind::Brought => {
            use base64::Engine;
            let Some(png) = f.piece.to_png() else {
                app.toast("The pasted picture couldn't be kept");
                return;
            };
            let matrix = Matrix::translate(f.at.0 as f64, f.at.1 as f64).then(&f.matrix);
            let png = base64::engine::general_purpose::STANDARD.encode(png);
            run(app, f.id, "paint.paste", json!({"png": png, "matrix": matrix.to_array()})).is_some()
        }
    };
    if done {
        log::info!("paint: a floating piece of {w}×{h} landed in {:.1} ms", started.elapsed().as_secs_f32() * 1000.0);
    }
}

/// The floating piece is put back: a lifted one where it was (it stays in hand while the Move tool
/// is), a pasted one is dropped.
pub(crate) fn put_back(app: &mut FigApp) {
    let Some(f) = app.paint.sel.float.take() else { return };
    if let Kind::Lifted { hole, was, .. } = &f.kind {
        restore(app, f.id, *hole, was);
    }
}

/// Esc or Ctrl+Z with a piece something was done to: it goes back to where it was lifted (and
/// stays in hand), a pasted one is dropped. False when no such piece floats.
pub(super) fn undo(app: &mut FigApp) -> bool {
    let Some(f) = app.paint.sel.float.as_mut().filter(|f| f.touched()) else { return false };
    if matches!(f.kind, Kind::Brought) {
        app.paint.sel.float = None;
    } else {
        f.matrix = Matrix::IDENTITY;
        f.grab = None;
    }
    true
}

/// The arrows move the piece a pixel (`step` pixels with Shift). False when none floats.
pub(super) fn nudge(app: &mut FigApp, key: Key, held: Modifiers) -> bool {
    let step = if held.shift { 10.0 } else { 1.0 };
    let (dx, dy) = match key {
        Key::ArrowLeft => (-step, 0.0),
        Key::ArrowRight => (step, 0.0),
        Key::ArrowUp => (0.0, -step),
        Key::ArrowDown => (0.0, step),
        _ => return false,
    };
    let Some(f) = app.paint.sel.float.as_mut() else { return false };
    f.matrix = Matrix::new(f.matrix.then(&Matrix::translate(dx, dy)).to_array()).unwrap_or(f.matrix);
    true
}

/// A quick turn from the pill: a flip, or a quarter turn, about the piece's middle. They copy the
/// pixels as they are: the piece stays on whole pixels.
pub(super) fn turn(app: &mut FigApp, turn: Turn) {
    let Some(f) = app.paint.sel.float.as_mut() else { return };
    let (cx, cy) = f.carried(0.5, 0.5);
    let step = match turn {
        Turn::FlipH => Matrix::scale_about(-1.0, 1.0, cx, cy),
        Turn::FlipV => Matrix::scale_about(1.0, -1.0, cx, cy),
        Turn::Quarter => Matrix::rotate_about(std::f64::consts::FRAC_PI_2, cx, cy),
    };
    let mut next = f.matrix.then(&step);
    // (a box of odd by even pixels turns about half a pixel: it is put back on whole ones)
    let corners = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(u, v)| {
        let (x, y) = f.local(u, v);
        next.apply(x, y)
    });
    let low = |pick: fn(&(f64, f64)) -> f64| corners.iter().map(pick).fold(f64::INFINITY, f64::min);
    let (x, y) = (low(|c| c.0), low(|c| c.1));
    if x.is_finite() && y.is_finite() {
        next = next.then(&Matrix::translate(x.round() - x, y.round() - y));
    }
    f.matrix = Matrix::new(next.to_array()).unwrap_or(f.matrix);
}

/// Run each frame before Paint mode's pointer and drawing: a piece lands when its tool is no
/// longer in hand or its layer no longer open, is put back when the document changed under it,
/// and with the Move tool in hand what is selected is lifted.
pub(super) fn settle(app: &mut FigApp) {
    let open = match app.paint.mode {
        Mode::Edit(id) => Some(id),
        _ => None,
    };
    if let Some(f) = &app.paint.sel.float {
        if f.doc != doc_now(app) {
            put_back(app);
        } else if Some(f.id) != open || app.paint.tool != Tool::Move {
            land(app);
        }
    }
    let Some(id) = open else { return };
    let ready = app.paint.tool == Tool::Move && app.paint.sel.float.is_none() && app.paint.drawing.is_none() && !super::waits(app);
    if !ready || app.paint.sel.nothing == Some((id, doc_now(app))) {
        return;
    }
    // (the board is up to what the document has before anything is lifted off it)
    super::sync(app);
    if app.paint.open.as_ref().is_none_or(|o| o.id != id || o.board.lost()) {
        return;
    }
    if !lift(app, id) {
        app.paint.sel.nothing = Some((id, doc_now(app)));
    }
}

/// The Move tool's share of the pointer at screen point `pos` on layer `id`; the pointer to show.
pub(super) fn pointer(app: &mut FigApp, ui: &egui::Ui, hovered: bool, id: NodeId, pos: Pos2) -> CursorIcon {
    let Some(xf) = layer_of(app, id).and_then(|l| to_page(app, id, &l)) else { return CursorIcon::Default };
    let Some(on) = OnScreen::of(app, xf) else { return CursorIcon::Default };
    let p = xf.inverse() * app.to_page(pos);
    let (pressed, down, held) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.modifiers));
    let Some(mut f) = app.paint.sel.float.take_if(|f| f.id == id) else { return CursorIcon::Default };
    let over = f.hit(&on, pos);
    if pressed && hovered && f.grab.is_none() && p.x.is_finite() && p.y.is_finite() {
        f.grab = Some(Grab { what: over, from: (p.x, p.y), start: f.matrix });
        f.frames.clear();
        f.last_frame = None;
    }
    let mut cursor = match f.grab.as_ref().map_or(over, |g| g.what) {
        What::Move => CursorIcon::Move,
        What::Turn => CursorIcon::Grab,
        What::Scale(i) => match i % 4 {
            0 => CursorIcon::ResizeNwSe,
            1 => CursorIcon::ResizeVertical,
            2 => CursorIcon::ResizeNeSw,
            _ => CursorIcon::ResizeHorizontal,
        },
    };
    if let Some(g) = f.grab.take() {
        if down {
            if p.x.is_finite() && p.y.is_finite() {
                f.matrix = f.dragged(&g, (p.x, p.y), held.shift);
            }
            if g.what == What::Turn {
                cursor = CursorIcon::Grabbing;
            }
            f.grab = Some(g);
            let now = Instant::now();
            if let Some(last) = f.last_frame.replace(now) {
                f.frames.push(now.duration_since(last).as_secs_f32() * 1000.0);
            }
            ui.ctx().request_repaint();
        } else {
            said(&mut f);
        }
    }
    app.paint.sel.float = Some(f);
    cursor
}

/// The pointer is off the canvas: a piece it carries stays where it is, and is let go when the
/// pointer is.
pub(super) fn off_canvas(app: &mut FigApp, ui: &egui::Ui) {
    if !ui.input(|i| i.pointer.primary_down())
        && let Some(f) = app.paint.sel.float.as_mut()
        && f.grab.take().is_some()
    {
        said(f);
    }
}

/// Says in the log how the piece followed the pointer (what "does it keep up" is checked against).
fn said(f: &mut Float) {
    let mut ms = std::mem::take(&mut f.frames);
    f.last_frame = None;
    if ms.len() < 2 {
        return;
    }
    ms.sort_by(f32::total_cmp);
    let at = |q: usize| ms.get((ms.len().saturating_sub(1)) * q / 100).copied().unwrap_or(0.0);
    log::info!(
        "paint: a floating piece of {}×{} carried over {} frames: a frame every {:.1} ms (95%: {:.1}, longest {:.1})",
        f.piece.width(),
        f.piece.height(),
        ms.len(),
        at(50),
        at(95),
        at(100)
    );
}

/// Where a handle (`None`: the knob that turns it) and the piece's middle are on screen now
/// (tests take them as a person would).
#[cfg(test)]
pub(super) fn handle_at(app: &FigApp, handle: Option<usize>) -> Option<Pos2> {
    let f = app.paint.sel.float.as_ref()?;
    let xf = layer_of(app, f.id).and_then(|l| to_page(app, f.id, &l))?;
    let on = OnScreen::of(app, xf)?;
    Some(match handle {
        None => f.knob(&on),
        Some(i) => {
            let (u, v) = HANDLES.get(i).copied()?;
            let (x, y) = f.carried(u, v);
            on.at(x, y)
        }
    })
}

/// The four corners of the piece where it is carried, on screen (top left first, clockwise).
fn corners(f: &Float, on: &OnScreen) -> [Pos2; 4] {
    [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(u, v)| {
        let (x, y) = f.carried(u, v);
        on.at(x, y)
    })
}

/// The floating piece's picture over layer `id`, where it is carried. `tint` is what the layer's
/// own opacity does to its picture.
pub(super) fn picture(app: &mut FigApp, painter: &egui::Painter, id: NodeId, xf: Affine, nearest: bool, tint: Color32) {
    let Some(on) = OnScreen::of(app, xf) else { return };
    let ctx = painter.ctx().clone();
    let most = ctx.input(|i| i.max_texture_side);
    let Some(f) = app.paint.sel.float.as_mut().filter(|f| f.id == id) else { return };
    if f.texture.is_none() || f.nearest != nearest {
        let size = [f.piece.width() as usize, f.piece.height() as usize];
        if size[0] <= most && size[1] <= most {
            let image = ColorImage::from_rgba_premultiplied(size, &f.piece.premultiplied());
            let options = if nearest { TextureOptions::NEAREST } else { TextureOptions::LINEAR };
            match &mut f.texture {
                Some(tex) => tex.set(image, options),
                None => f.texture = Some(ctx.load_texture("graybox-paint-float", image, options)),
            }
            f.nearest = nearest;
        }
    }
    if let Some(tex) = &f.texture {
        painter.add(super::draw::quad(tex.id(), corners(f, &on), tint));
    }
}

/// The floating piece's box, its handles and the knob that turns it.
pub(super) fn handles(app: &FigApp, painter: &egui::Painter, id: NodeId, xf: Affine) {
    let Some(on) = OnScreen::of(app, xf) else { return };
    let ctx = painter.ctx();
    let t = Tokens::get(ctx);
    let Some(f) = app.paint.sel.float.as_ref().filter(|f| f.id == id) else { return };
    let corner = |u: f64, v: f64| {
        let (x, y) = f.carried(u, v);
        on.at(x, y)
    };
    let q = corners(f, &on);
    let accent = crate::theme::canvas_accent(ctx);
    painter.add(Shape::closed_line(q.to_vec(), Stroke::new(1.0, accent)));
    let knob = f.knob(&on);
    painter.line_segment([corner(0.5, 0.0), knob], Stroke::new(1.0, accent));
    painter.circle_filled(knob, 5.0, t.panel);
    painter.circle_stroke(knob, 5.0, Stroke::new(1.5, accent));
    for (u, v) in HANDLES {
        let r = Rect::from_center_size(corner(u, v), vec2(8.0, 8.0));
        painter.rect_filled(r, 1.0, Color32::WHITE);
        painter.rect_stroke(r, 1.0, Stroke::new(1.5, accent), egui::StrokeKind::Inside);
    }
}

/// What the floating piece is and where, for tests: its box before it is carried and its matrix.
#[cfg(test)]
pub(super) fn placed(app: &FigApp) -> Option<([i64; 4], [f64; 6])> {
    let f = app.paint.sel.float.as_ref()?;
    Some(([f.at.0, f.at.1, i64::from(f.piece.width()), i64::from(f.piece.height())], f.matrix.to_array()))
}
