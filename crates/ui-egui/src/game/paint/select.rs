//! A painting's selection in Paint mode (G18.7): the rectangle, the ellipse, the freehand line and
//! the automatic selection by colour; how a new one joins the one there (Shift adds, Alt takes
//! away, both keep what the two share); select all, deselect, invert and feather; the moving
//! outline; cut, copy, paste and delete. The selection is the layer's own, kept in the document
//! (`paint.select`), so every change of it is one undo step and it is saved with the file. While
//! there is one, the brush, the eraser, the smudge and the fill change only what is selected.
//!
//! A copy is kept here and goes on the system clipboard as a picture; a paste (that copy, or a
//! picture copied in another program) floats over the painting ([`super::float`]) until it lands.

use egui::epaint::{Mesh, Vertex, WHITE_UV};
use egui::{Align2, Color32, CornerRadius, Key, Modifiers, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2};
use figcraft_doc::NodeId;
use figcraft_geom::{Affine, Point};
use figcraft_paint::place::{self, Matrix};
use figcraft_paint::select::{self, Op};
use figcraft_paint::{Mask, PaintLayer, Raster};
use serde_json::{Value, json};
use web_time::Instant;

use super::{Mode, Tool, float, image, inplace, layer_of, to_page, zoom_of};
use crate::FigApp;
use crate::icons::Icon;
use crate::theme::Tokens;
use crate::toolbar::{GAP, TOOL_CELL, pretty_shortcut};

/// How unlike the pixel clicked an automatic selection's area may be until it is set.
const DEFAULT_TOLERANCE: f32 = 0.15;
/// How many pixels the selection's edge is softened by until it is set.
const DEFAULT_FEATHER: f32 = 8.0;
/// A press let go nearer than this to where it began (screen points) is a click.
const CLICK: f32 = 3.0;
/// A dash of the moving outline, in screen points, and how fast it moves (points a second).
const DASH: f32 = 4.0;
const SPEED: f64 = 14.0;
/// The most corners a frame's outline is drawn with.
const MOST_VERTICES: usize = 600_000;
/// The frames an outline is timed over before the log says how long it takes to draw.
const TIMED: usize = 60;

/// The names the selection's buttons go by.
pub(crate) const ALL: &str = "Select all";
pub(crate) const NONE: &str = "Deselect";
pub(crate) const INVERT: &str = "Invert the selection";
pub(crate) const FEATHER: &str = "Feather the selection";
pub(crate) const FLIP_H: &str = "Flip horizontally";
pub(crate) const FLIP_V: &str = "Flip vertically";
pub(crate) const TURN: &str = "Turn a quarter";

/// How a new selection joins the one there, the button's mark, its name and what holds it.
const OPS: [(Op, Icon, &str, &str); 4] = [
    (Op::Replace, Icon::SelectNew, "New selection", "It takes the place of the one there"),
    (Op::Add, Icon::Union, "Add to the selection", "Or hold Shift as the selection starts"),
    (Op::Subtract, Icon::Subtract, "Take from the selection", "Or hold Alt as the selection starts"),
    (Op::Intersect, Icon::Intersect, "Keep what both select", "Or hold Shift and Alt as the selection starts"),
];

/// A selection being dragged out.
pub(crate) struct Drag {
    pub(crate) tool: Tool,
    pub(crate) op: Op,
    /// Where it began and where the pointer is, in the layer's pixels.
    pub(crate) from: (f32, f32),
    pub(crate) to: (f32, f32),
    /// A freehand line's points so far.
    pub(crate) points: Vec<(f32, f32)>,
    /// Where it began on screen, and whether the pointer has left that place since.
    pressed_at: Pos2,
    moved: bool,
    /// Shift was up at some moment since the press: held again, it keeps the shape square.
    shift_free: bool,
}

/// The selection side of Paint mode's state.
pub(crate) struct State {
    /// The selection tool its button in the pill shows: the one used last.
    pub(crate) shown: Tool,
    /// How a new selection joins the one there, as chosen in the pill (the keys held as it starts
    /// say otherwise).
    pub(crate) op: Op,
    /// How unlike the pixel clicked an automatic selection's area may be, 0 to 1.
    pub(crate) tolerance: f32,
    /// How far Feather softens the edge, in page units (as the brush's Size is, G18.11).
    pub(crate) feather: f32,
    pub(crate) drag: Option<Drag>,
    /// What is selected, lifted off the layer and carried, or a picture pasted (see [`float`]).
    pub(crate) float: Option<float::Float>,
    /// Where lifting found nothing to carry: the layer, its document and its selection then.
    pub(crate) nothing: Option<(NodeId, Option<usize>)>,
    /// The pixels copied here last, and where they were on their painting.
    pub(crate) clipboard: Option<(Raster, i64, i64)>,
    /// Which copy of layers the file's own clipboard held when those pixels were copied.
    clip_layers: u64,
    /// A copy waiting to go on the system clipboard (it needs the frame's context).
    pub(crate) to_system: Option<Raster>,
    /// A cut and a paste were done this frame (a browser sends the key and the clipboard event).
    pub(crate) cut: bool,
    pub(crate) pasted: bool,
    /// How long the outline took to draw, frame by frame, until the log has said it (once it has
    /// `TIMED` frames), and the outline they are of.
    outline_ms: Vec<f32>,
    outline_said: usize,
    /// The outline of a layer whose board is not there yet (the renderer still starting): the
    /// layer, its selection's picture and the lines.
    unopened: Option<(NodeId, String, Lines)>,
}

/// An outline: closed lines along the sides of pixels, in the layer's pixels.
type Lines = Vec<Vec<(u32, u32)>>;

impl Default for State {
    fn default() -> Self {
        Self {
            shown: Tool::Marquee,
            op: Op::Replace,
            tolerance: DEFAULT_TOLERANCE,
            feather: DEFAULT_FEATHER,
            drag: None,
            float: None,
            nothing: None,
            clipboard: None,
            clip_layers: 0,
            to_system: None,
            cut: false,
            pasted: false,
            outline_ms: Vec::new(),
            outline_said: 0,
            unopened: None,
        }
    }
}

/// How a selection that starts now joins the one there: Shift adds, Alt takes away, both keep
/// what the two share; with neither, what the pill has chosen.
pub(super) fn op_now(chosen: Op, held: Modifiers) -> Op {
    match (held.shift, held.alt) {
        (true, true) => Op::Intersect,
        (true, false) => Op::Add,
        (false, true) => Op::Subtract,
        (false, false) => chosen,
    }
}

/// Runs `command` on layer `id` (`params` without its id). The pictures drawn round the open layer
/// stay: only the layer itself changed.
pub(super) fn run(app: &mut FigApp, id: NodeId, command: &str, mut params: Value) -> Option<Value> {
    if let Some(o) = params.as_object_mut() {
        o.insert("id".into(), json!(id.0));
    }
    let before = inplace::doc_of(app);
    let out = app.run(command, params);
    inplace::kept(app, id, before);
    out
}

/// Whether layer `id` has a selection.
pub(super) fn selected(app: &FigApp, id: NodeId) -> bool {
    app.session.doc().is_ok_and(|d| figcraft_engine::cmd::paint_layer::selection_key(d, id).is_some())
}

/// Layer `id`'s selection as the document has it (none: nothing is selected).
fn mask_of(app: &FigApp, id: NodeId) -> Option<Mask> {
    if let Some(open) = app.paint.open.as_ref().filter(|o| o.id == id)
        && open.selected.as_deref() == app.session.doc().ok().and_then(|d| figcraft_engine::cmd::paint_layer::selection_key(d, id))
    {
        return open.selection.as_ref().map(|h| h.mask.clone());
    }
    app.session.doc().ok().and_then(|d| figcraft_engine::cmd::paint_layer::selection(d, id))
}

/// Layer `id`'s pixels as they are now: from its board when it is open, else from the document.
fn pixels_now(app: &mut FigApp, id: NodeId, layer: &PaintLayer) -> Option<Raster> {
    super::sync(app);
    if let Some(open) = app.paint.open.as_ref().filter(|o| o.id == id && !o.board.lost())
        && let Ok(pixels) = open.board.read(layer.bounds())
    {
        return Some(pixels);
    }
    let doc = app.session.doc().ok()?;
    layer.pixels(image(doc))
}

/// A selection tool's share of the pointer at screen point `pos` on layer `id`.
pub(super) fn pointer(app: &mut FigApp, ui: &egui::Ui, hovered: bool, id: NodeId, pos: Pos2) {
    let Some(layer) = layer_of(app, id) else { return };
    let Some(xf) = to_page(app, id, &layer) else { return };
    let p = xf.inverse() * app.to_page(pos);
    if !(p.x.is_finite() && p.y.is_finite()) {
        return;
    }
    let at = (p.x as f32, p.y as f32);
    let (pressed, down, held) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.modifiers));
    let tool = app.paint.tool;
    if pressed && hovered && app.paint.sel.drag.is_none() {
        let op = op_now(app.paint.sel.op, held);
        if tool == Tool::Wand {
            wand(app, id, &layer, at, op);
            return;
        }
        app.paint.sel.drag = Some(Drag { tool, op, from: at, to: at, points: vec![at], pressed_at: pos, moved: false, shift_free: !held.shift });
    }
    let Some(mut d) = app.paint.sel.drag.take() else { return };
    if !held.shift {
        d.shift_free = true;
    }
    d.moved |= pos.distance(d.pressed_at) >= CLICK;
    let square = held.shift && d.shift_free && d.tool != Tool::Lasso;
    d.to = if square { squared(d.from, at) } else { at };
    // (a freehand line takes a point a screen point or so apart)
    let step = (1.0 / zoom_of(app, xf).max(1e-3)).clamp(0.25, 64.0);
    if d.tool == Tool::Lasso && d.points.len() < select::MAX_POINTS && d.points.last().is_none_or(|l| (l.0 - at.0).hypot(l.1 - at.1) >= step) {
        d.points.push(at);
    }
    if down {
        app.paint.sel.drag = Some(d);
        ui.ctx().request_repaint();
    } else {
        finish(app, id, d);
    }
}

/// The pointer is off the canvas: a selection being dragged out stays as it is, and ends when the
/// pointer is let go there.
pub(super) fn off_canvas(app: &mut FigApp, ui: &egui::Ui) {
    if ui.input(|i| i.pointer.primary_down()) {
        return;
    }
    if let (Mode::Edit(id), Some(d)) = (app.paint.mode, app.paint.sel.drag.take()) {
        finish(app, id, d);
    }
}

/// `to` moved so that the box from `from` to it is square, as large as the longer side.
fn squared(from: (f32, f32), to: (f32, f32)) -> (f32, f32) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let side = dx.abs().max(dy.abs());
    (from.0 + side.copysign(dx), from.1 + side.copysign(dy))
}

/// The selection dragged out becomes the layer's. A click without a drag deselects (unless it
/// adds to or takes from the selection).
fn finish(app: &mut FigApp, id: NodeId, d: Drag) {
    let op = d.op.name();
    if !d.moved {
        if d.op == Op::Replace && selected(app, id) {
            run(app, id, "paint.select", json!({"kind": "none"}));
        }
        return;
    }
    let p = match d.tool {
        Tool::Marquee => json!({"kind": "rect", "from": [d.from.0, d.from.1], "to": [d.to.0, d.to.1], "op": op}),
        Tool::Ellipse => json!({"kind": "ellipse", "from": [d.from.0, d.from.1], "to": [d.to.0, d.to.1], "op": op}),
        _ => {
            if d.points.len() < 3 {
                return;
            }
            let points: Vec<[f32; 2]> = d.points.iter().map(|p| [p.0, p.1]).collect();
            json!({"kind": "lasso", "points": points, "op": op})
        }
    };
    run(app, id, "paint.select", p);
}

/// The automatic selection: the area joined to the pixel clicked whose colour is like its own. A
/// click off the painting deselects.
fn wand(app: &mut FigApp, id: NodeId, layer: &PaintLayer, at: (f32, f32), op: Op) {
    let on = at.0 >= 0.0 && at.1 >= 0.0 && at.0 < layer.width as f32 && at.1 < layer.height as f32;
    if !on {
        if op == Op::Replace && selected(app, id) {
            run(app, id, "paint.select", json!({"kind": "none"}));
        }
        return;
    }
    // (strokes still to be painted are part of what the colour is read from)
    if super::waits(app) {
        app.toast("The brushes are still being prepared: try again in a moment");
        return;
    }
    let started = Instant::now();
    let tolerance = app.paint.sel.tolerance.clamp(0.0, 1.0);
    run(app, id, "paint.select", json!({"kind": "color", "x": at.0.floor(), "y": at.1.floor(), "tolerance": tolerance, "op": op.name()}));
    log::info!("paint: an automatic selection on a {}×{} layer took {:.1} ms", layer.width, layer.height, started.elapsed().as_secs_f32() * 1000.0);
}

/// Cmd/Ctrl with `key` while a painting is open: select all, deselect, invert, copy, cut and paste
/// work on its pixels. True when it was one of those.
pub(super) fn command_key(app: &mut FigApp, key: Key, shift: bool) -> bool {
    let Mode::Edit(id) = app.paint.mode else { return false };
    match key {
        Key::A if !shift => all(app, id),
        Key::D if !shift => none(app, id),
        Key::I if shift => invert(app, id),
        // Once a frame each (a browser sends the key and the clipboard event).
        Key::X if app.paint.sel.cut => {}
        Key::V if app.paint.sel.pasted => {}
        Key::C if !shift => {
            copy(app, id);
        }
        Key::X if !shift => {
            app.paint.sel.cut = true;
            if copy(app, id) {
                run(app, id, "paint.clear", json!({}));
            }
        }
        Key::V if !shift => {
            if !paste(app, id) {
                return false;
            }
            app.paint.sel.pasted = true;
        }
        _ => return false,
    }
    true
}

/// The clipboard holds only a picture (on the desktop Cmd/Ctrl+V then comes as an image paste and
/// not as a key): while a painting is open it goes into the painting, not onto the page as a new
/// layer.
pub(crate) fn paste_events(app: &mut FigApp, paste: crate::shortcuts::PasteEvents) -> crate::shortcuts::PasteEvents {
    let Mode::Edit(id) = app.paint.mode else { return paste };
    if !paste.image {
        return paste;
    }
    if !app.paint.sel.pasted && self::paste(app, id) {
        app.paint.sel.pasted = true;
    }
    crate::shortcuts::PasteEvents { image: false, ..paste }
}

pub(super) fn all(app: &mut FigApp, id: NodeId) {
    float::land(app);
    run(app, id, "paint.select", json!({"kind": "all"}));
}

pub(super) fn none(app: &mut FigApp, id: NodeId) {
    float::land(app);
    if selected(app, id) {
        run(app, id, "paint.select", json!({"kind": "none"}));
    }
}

pub(super) fn invert(app: &mut FigApp, id: NodeId) {
    float::land(app);
    run(app, id, "paint.select", json!({"kind": "invert"}));
}

fn feather(app: &mut FigApp, id: NodeId) {
    float::land(app);
    // (as far on the page whatever the painting's resolution, as the brush's Size is: G18.11)
    let scale = super::layer_of(app, id).map_or(1.0, |l| l.scale()) as f32;
    let radius = (app.paint.sel.feather / scale).clamp(0.5, select::MAX_FEATHER);
    run(app, id, "paint.select", json!({"kind": "feather", "radius": radius}));
}

/// Takes away what is selected (Delete). With nothing selected nothing happens: the whole painting
/// is not wiped by one key.
pub(super) fn clear(app: &mut FigApp, id: NodeId) {
    if selected(app, id) {
        float::put_back(app);
        run(app, id, "paint.clear", json!({}));
    }
}

/// Copies the selected pixels of layer `id` (all of it when nothing is selected), for Paste here
/// and as a picture on the system clipboard. False when there is nothing painted to copy.
fn copy(app: &mut FigApp, id: NodeId) -> bool {
    float::land(app);
    let Some(layer) = layer_of(app, id) else { return false };
    let Some(pixels) = pixels_now(app, id, &layer) else { return false };
    let mask = mask_of(app, id);
    let Some((piece, _)) = place::lift(&pixels, mask.as_ref()) else { return false };
    app.paint.sel.to_system = Some(piece.raster.clone());
    app.paint.sel.clipboard = Some((piece.raster, i64::from(piece.x), i64::from(piece.y)));
    app.paint.sel.clip_layers = crate::game::pixel::copied_layers(app);
    // (the pixels copied last are what Paste takes, here and in a sprite)
    crate::game::pixel::forget_copy(app);
    true
}

/// The pixels copied in a painting last, as a PNG (none: nothing was, or something else was copied
/// since). A sprite pastes them where no system clipboard carries them over.
pub(crate) fn copied(app: &FigApp) -> Option<(u32, u32, Vec<u8>)> {
    let (piece, ..) = app.paint.sel.clipboard.as_ref()?;
    (app.paint.sel.clip_layers == crate::game::pixel::copied_layers(app)).then(|| (piece.width(), piece.height(), piece.rgba().to_vec()))
}

/// Lets go of the pixels copied here (pixels were copied somewhere else since).
pub(crate) fn forget_copy(app: &mut FigApp) {
    app.paint.sel.clipboard = None;
}

/// Whether `img` (straight RGBA) is `copied` as it came back from the system clipboard, which may
/// round the colours under a partly clear pixel and forget those of a clear one.
fn same_picture(copied: &Raster, width: u32, height: u32, rgba: &[u8]) -> bool {
    (copied.width(), copied.height()) == (width, height)
        && copied.rgba().len() == rgba.len()
        && copied.rgba().chunks_exact(4).zip(rgba.chunks_exact(4)).all(|(p, q)| {
            let (pa, qa) = (p.get(3).copied().unwrap_or(0), q.get(3).copied().unwrap_or(0));
            if pa < 8 && qa < 8 {
                return true;
            }
            let slack = 3 + (255 - pa) / 8;
            pa.abs_diff(qa) <= 2 && p.iter().zip(q).take(3).all(|(a, b)| a.abs_diff(*b) <= slack)
        })
}

/// Pastes into layer `id`: a picture copied in another program (it floats in the middle, made to
/// fit), else the pixels copied here (where they were copied), else those copied in a sprite.
/// False when there is nothing of the kind to paste.
fn paste(app: &mut FigApp, id: NodeId) -> bool {
    let most = figcraft_paint::raster::MAX_SIDE;
    let outside = crate::game::pixel::clipboard_picture(app, most).and_then(|(w, h, rgba)| {
        let ours = app.paint.sel.clipboard.as_ref().is_some_and(|(c, ..)| same_picture(c, w, h, &rgba));
        if ours { None } else { Raster::from_rgba(w, h, rgba) }
    });
    let own = app.paint.sel.clipboard.clone().filter(|_| app.paint.sel.clip_layers == crate::game::pixel::copied_layers(app));
    let (piece, at) = match (outside, own) {
        (Some(picture), _) => (picture, None),
        (None, Some((piece, x, y))) => (piece, Some((x, y))),
        (None, None) => match crate::game::pixel::copied(app).and_then(|(w, h, rgba)| Raster::from_rgba(w, h, rgba)) {
            Some(sprite) => (sprite, None),
            None => return false,
        },
    };
    float::land(app);
    float::bring(app, id, piece, at);
    true
}

/// Run each frame Paint mode is drawn: the once-a-frame marks start over, a copy goes on the system
/// clipboard, and pixels copied here give way to layers copied on the canvas since.
pub(super) fn tick(app: &mut FigApp, ctx: &egui::Context) {
    app.paint.sel.cut = false;
    app.paint.sel.pasted = false;
    if let Some(piece) = app.paint.sel.to_system.take() {
        crate::services::egui_copy_png(ctx, piece.width(), piece.height(), piece.rgba());
    }
    if app.paint.sel.clipboard.is_some() && app.paint.sel.clip_layers != crate::game::pixel::copied_layers(app) {
        app.paint.sel.clipboard = None;
    }
    if !matches!(app.paint.mode, Mode::Edit(_)) {
        app.paint.sel.drag = None;
    }
}

/// How the layer's pixels fall on the screen.
#[derive(Clone, Copy)]
pub(super) struct OnScreen {
    o: (f64, f64),
    ux: (f64, f64),
    uy: (f64, f64),
}

impl OnScreen {
    /// For a layer whose pixels go to the page by `xf`.
    pub(super) fn of(app: &FigApp, xf: Affine) -> Option<OnScreen> {
        let ds = app.session.ds().ok()?;
        let min = app.canvas.rect.min;
        let at = |x: f64, y: f64| {
            let p = xf * Point::new(x, y);
            let (sx, sy) = ds.view.page_to_screen(p.x, p.y);
            (sx + f64::from(min.x), sy + f64::from(min.y))
        };
        let (o, x, y) = (at(0.0, 0.0), at(1.0, 0.0), at(0.0, 1.0));
        Some(OnScreen { o, ux: (x.0 - o.0, x.1 - o.1), uy: (y.0 - o.0, y.1 - o.1) })
    }

    /// The screen point of the layer's point (`x`, `y`).
    pub(super) fn at(&self, x: f64, y: f64) -> Pos2 {
        pos2((self.o.0 + x * self.ux.0 + y * self.uy.0) as f32, (self.o.1 + x * self.ux.1 + y * self.uy.1) as f32)
    }
}

/// The moving outline ("marching ants"): closed lines drawn white with black dashes that move
/// along them, as one mesh. Only what is in sight is drawn, and corners nearer than a screen
/// point to the one before are passed over, so a large selection costs what the screen shows of it.
pub(super) struct Ants {
    mesh: Mesh,
    clip: Rect,
    phase: f32,
}

impl Ants {
    pub(super) fn new(painter: &egui::Painter) -> Ants {
        let time = painter.ctx().input(|i| i.time);
        Ants { mesh: Mesh::default(), clip: painter.clip_rect().expand(2.0), phase: ((time * SPEED) % f64::from(2.0 * DASH)) as f32 }
    }

    /// A closed line through `points` (screen points).
    pub(super) fn closed(&mut self, points: impl Iterator<Item = Pos2>) {
        let (mut first, mut last, mut run) = (None, None::<Pos2>, 0.0);
        for p in points.filter(|p| p.is_finite()) {
            match last {
                None => (first, last) = (Some(p), Some(p)),
                Some(l) if l.distance_sq(p) >= 0.5 => {
                    self.segment(l, p, &mut run);
                    last = Some(p);
                }
                Some(_) => {}
            }
        }
        if let (Some(f), Some(l)) = (first, last)
            && f != l
        {
            self.segment(l, f, &mut run);
        }
    }

    /// The line from `a` to `b`, `run` points along the outline: its part in sight.
    fn segment(&mut self, a: Pos2, b: Pos2, run: &mut f32) {
        let len = a.distance(b);
        let start = *run;
        *run += len;
        if len <= 0.0 || self.mesh.vertices.len() >= MOST_VERTICES {
            return;
        }
        let Some((t0, t1)) = in_sight(a, b, self.clip) else { return };
        let dir = (b - a) / len;
        let n = vec2(-dir.y, dir.x) * 0.5;
        let (s0, s1) = (t0 * len, t1 * len);
        self.quad(a + dir * s0, a + dir * s1, n, Color32::WHITE);
        // the dashes: every other stretch of the line, counted from where the outline starts
        let period = 2.0 * DASH;
        let offset = start + self.phase;
        let mut k = ((s0 + offset) / period).floor();
        loop {
            let d0 = k * period - offset;
            if d0 >= s1 || self.mesh.vertices.len() >= MOST_VERTICES {
                break;
            }
            let (x0, x1) = (d0.max(s0), (d0 + DASH).min(s1));
            if x1 > x0 {
                self.quad(a + dir * x0, a + dir * x1, n, Color32::BLACK);
            }
            k += 1.0;
        }
    }

    fn quad(&mut self, a: Pos2, b: Pos2, n: Vec2, color: Color32) {
        let Ok(i) = u32::try_from(self.mesh.vertices.len()) else { return };
        for pos in [a - n, a + n, b + n, b - n] {
            self.mesh.vertices.push(Vertex { pos, uv: WHITE_UV, color });
        }
        self.mesh.add_triangle(i, i + 1, i + 2);
        self.mesh.add_triangle(i, i + 2, i + 3);
    }

    /// How many corners it was drawn with, and the drawing itself.
    pub(super) fn paint(self, painter: &egui::Painter) -> usize {
        let count = self.mesh.vertices.len();
        if count > 0 {
            painter.add(Shape::mesh(self.mesh));
        }
        count
    }
}

/// The part of the line from `a` to `b` inside `clip`, as two places along it (0 to 1).
fn in_sight(a: Pos2, b: Pos2, clip: Rect) -> Option<(f32, f32)> {
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    let d = b - a;
    for (p, q) in [(-d.x, a.x - clip.min.x), (d.x, clip.max.x - a.x), (-d.y, a.y - clip.min.y), (d.y, clip.max.y - a.y)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
            continue;
        }
        let r = q / p;
        if p < 0.0 {
            t0 = t0.max(r);
        } else {
            t1 = t1.min(r);
        }
        if t0 > t1 {
            return None;
        }
    }
    Some((t0, t1))
}

/// The selection's outline and a selection being dragged out, over layer `id` whose pixels go to
/// the page by `xf`.
pub(super) fn draw(app: &mut FigApp, painter: &egui::Painter, id: NodeId, layer: &PaintLayer, xf: Affine) {
    let Some(on) = OnScreen::of(app, xf) else { return };
    let started = Instant::now();
    let mut ants = Ants::new(painter);
    // What is selected: carried along with a piece lifted off the layer.
    let carried = app.paint.sel.float.as_ref().filter(|f| f.id == id).and_then(float::Float::carries);
    let mut corners = 0;
    let open = app.paint.open.as_ref().filter(|o| o.id == id);
    if open.is_none() {
        unopened(app, id);
    } else {
        app.paint.sel.unopened = None;
    }
    let loops: &[Vec<(u32, u32)>] = match app.paint.open.as_ref().filter(|o| o.id == id) {
        Some(o) => o.selection.as_ref().map_or(&[], |h| &h.loops),
        None => app.paint.sel.unopened.as_ref().map_or(&[], |u| &u.2),
    };
    for line in loops {
        corners += line.len();
        ants.closed(line.iter().map(|(x, y)| {
            let (x, y) = (f64::from(*x), f64::from(*y));
            let (x, y) = carried.map_or((x, y), |m: Matrix| m.apply(x, y));
            on.at(x, y)
        }));
    }
    // The one being dragged out, as it will be.
    if let Some(d) = &app.paint.sel.drag {
        let (w, h) = (layer.width, layer.height);
        match d.tool {
            Tool::Lasso => ants.closed(d.points.iter().map(|p| on.at(f64::from(p.0), f64::from(p.1)))),
            Tool::Ellipse => {
                let (x0, x1) = (f64::from(d.from.0.min(d.to.0)).round(), f64::from(d.from.0.max(d.to.0)).round());
                let (y0, y1) = (f64::from(d.from.1.min(d.to.1)).round(), f64::from(d.from.1.max(d.to.1)).round());
                let (rx, ry) = ((x1 - x0) / 2.0, (y1 - y0) / 2.0);
                if rx > 0.0 && ry > 0.0 {
                    ants.closed((0..96).map(|i| {
                        let a = f64::from(i) / 96.0 * std::f64::consts::TAU;
                        on.at(x0 + rx + rx * a.cos(), y0 + ry + ry * a.sin())
                    }));
                }
            }
            _ => {
                if let Some(b) = select::boxed(w, h, d.from, d.to) {
                    let (x0, y0, x1, y1) = (f64::from(b.x), f64::from(b.y), f64::from(b.right()), f64::from(b.bottom()));
                    ants.closed([(x0, y0), (x1, y0), (x1, y1), (x0, y1)].into_iter().map(|(x, y)| on.at(x, y)));
                }
            }
        }
    }
    let drawn = ants.paint(painter);
    if drawn > 0 {
        painter.ctx().request_repaint_after(std::time::Duration::from_millis(60));
    }
    // How long the outline takes, said once for each selection.
    let sel = &mut app.paint.sel;
    if corners != sel.outline_said {
        sel.outline_ms.clear();
        sel.outline_said = corners;
    }
    if corners > 0 && sel.outline_ms.len() < TIMED {
        sel.outline_ms.push(started.elapsed().as_secs_f32() * 1000.0);
        if sel.outline_ms.len() == TIMED {
            let mut ms = sel.outline_ms.clone();
            ms.sort_by(f32::total_cmp);
            let at = |q: usize| ms.get((ms.len().saturating_sub(1)) * q / 100).copied().unwrap_or(0.0);
            log::info!(
                "paint: the selection's outline ({corners} corners on a {}×{} layer, {} on screen) is drawn in {:.2} ms a frame (95%: {:.2}, longest {:.2})",
                layer.width,
                layer.height,
                drawn / 4,
                at(50),
                at(95),
                at(100)
            );
        }
    }
}

/// Reads the outline of layer `id`'s selection from the document, for the time its board is not
/// there (anew only when that selection's picture is another one).
fn unopened(app: &mut FigApp, id: NodeId) {
    let Ok(doc) = app.session.doc() else { return };
    let key = figcraft_engine::cmd::paint_layer::selection_key(doc, id);
    let same = match &app.paint.sel.unopened {
        Some((of, k, _)) => *of == id && Some(k.as_str()) == key,
        None => key.is_none(),
    };
    if !same {
        let lines = key.and_then(|k| figcraft_engine::cmd::paint_layer::selection(doc, id).map(|m| (id, k.to_string(), m.outline())));
        app.paint.sel.unopened = lines;
    }
}

/// A small button of the selection's own: `icon`, lit while `on`; true when it was clicked.
#[allow(clippy::too_many_arguments)]
fn cell(ui: &mut Ui, t: &Tokens, r: Rect, icon: Icon, on: bool, enabled: bool, name: &str, tip: &str) -> bool {
    let resp = super::panel::tip_over(ui.interact(r, ui.scope_id().with(("paint_select", name)), Sense::click()), tip);
    crate::a11y::toggle(&resp, name, on);
    let bg = if on {
        t.accent
    } else if resp.hovered() && enabled {
        t.hover
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(r, CornerRadius::same(5), bg);
    let color = if on {
        t.accent_on
    } else if enabled {
        t.icon
    } else {
        t.icon.gamma_multiply(0.35)
    };
    crate::icons::paint(ui.painter(), Rect::from_center_size(r.center(), vec2(18.0, 18.0)), icon, color);
    resp.clicked() && enabled
}

/// The room the four ways of joining take in the pill.
const OPS_W: f32 = 4.0 * (TOOL_CELL - 4.0) + 3.0 * 2.0;

/// Where the four ways of joining are in the options' room that starts at `x`.
fn op_cells(x: f32, cy: f32) -> [Rect; 4] {
    let side = TOOL_CELL - 4.0;
    [0.0, 1.0, 2.0, 3.0].map(|i| Rect::from_min_size(pos2(x + i * (side + 2.0), cy - side / 2.0), vec2(side, side)))
}

/// A selection tool's options in the pill, from `x`: how a new selection joins the one there (lit
/// as the keys held say), and the automatic selection's tolerance.
pub(super) fn options(app: &mut FigApp, ui: &mut Ui, x: f32, cy: f32, t: &Tokens) {
    let held = ui.input(|i| i.modifiers);
    let now = app.paint.sel.drag.as_ref().map_or_else(|| op_now(app.paint.sel.op, held), |d| d.op);
    for ((op, icon, name, how), r) in OPS.into_iter().zip(op_cells(x, cy)) {
        if cell(ui, t, r, icon, now == op, true, name, &format!("{name}\n{how}")) {
            app.paint.sel.op = op;
        }
    }
    let x = x + OPS_W + GAP;
    if app.paint.tool == Tool::Wand {
        let mut v = f64::from(app.paint.sel.tolerance * 100.0).round();
        super::panel::field(ui, x, cy, 108.0, &mut v, 0.0..=100.0, "Tolerance", "%", "How unlike the colour clicked the selected area may be");
        app.paint.sel.tolerance = (v / 100.0) as f32;
    } else {
        let hint = match app.paint.tool {
            Tool::Lasso => "Draw round what to select",
            _ => "Drag  ·  Shift: square",
        };
        ui.painter().text(pos2(x, cy), Align2::LEFT_CENTER, hint, crate::theme::regular(11.5), t.text_tertiary);
    }
}

/// Where the three buttons that turn a floating piece are in the options' room that starts at `x`.
fn turn_cells(x: f32, cy: f32) -> [Rect; 3] {
    let side = TOOL_CELL - 4.0;
    [0.0, 1.0, 2.0].map(|i| Rect::from_min_size(pos2(x + i * (side + 2.0), cy - side / 2.0), vec2(side, side)))
}

/// The Move tool's options in the pill, from `x`: flip, turn a quarter, and how it ends.
pub(super) fn move_options(app: &mut FigApp, ui: &mut Ui, x: f32, cy: f32, t: &Tokens) {
    let has = app.paint.sel.float.is_some();
    let buttons = [(Icon::FlipH, FLIP_H, float::Turn::FlipH), (Icon::FlipV, FLIP_V, float::Turn::FlipV), (Icon::Rotate, TURN, float::Turn::Quarter)];
    for ((icon, name, turn), r) in buttons.into_iter().zip(turn_cells(x, cy)) {
        if cell(ui, t, r, icon, false, has, name, name) {
            float::turn(app, turn);
        }
    }
    let x = x + 3.0 * (TOOL_CELL - 2.0) + GAP;
    let hint = if has { "Enter places it  ·  Esc puts it back" } else { "Nothing painted here to move" };
    ui.painter().text(pos2(x, cy), Align2::LEFT_CENTER, hint, crate::theme::regular(11.5), t.text_tertiary);
}

const CHIP_H: f32 = 30.0;
const CHIP_CELL: f32 = 24.0;
const CHIP_FIELD: f32 = 96.0;
pub(super) const CHIP_W: f32 = 6.0 + 3.0 * (CHIP_CELL + 2.0) + 7.0 + CHIP_FIELD + 2.0 + CHIP_CELL + 6.0;

/// Where the chip is: right of the Pixel / Vector switch at `switch`.
fn chip_rect(switch: Rect) -> Rect {
    Rect::from_min_size(pos2(switch.max.x + 8.0, switch.center().y - CHIP_H / 2.0), vec2(CHIP_W, CHIP_H))
}

/// The selection's chip beside the Pixel / Vector switch at `switch`, while a selection tool or
/// the Move tool is in hand or something is selected: select all, deselect, invert, and feather
/// with how far.
pub(super) fn chip(app: &mut FigApp, ui: &mut Ui, switch: Rect, id: NodeId) {
    let has = selected(app, id);
    if !(has || app.paint.tool.selects() || app.paint.tool == Tool::Move) {
        return;
    }
    let t = Tokens::get(ui.ctx());
    let r = chip_rect(switch);
    // It takes the press over the canvas, as the pill does.
    ui.interact(r, ui.scope_id().with("paint_select_chip"), Sense::CLICK | Sense::DRAG);
    ui.painter().rect_filled(r.expand(2.0).translate(vec2(0.0, 1.0)), CornerRadius::same(11), Color32::from_black_alpha(18));
    ui.painter().rect_filled(r, CornerRadius::same(9), t.panel);
    ui.painter().rect_stroke(r, CornerRadius::same(9), Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
    let cy = r.center().y;
    let mut x = r.min.x + 6.0;
    let at = |x: f32| Rect::from_min_size(pos2(x, cy - CHIP_CELL / 2.0), vec2(CHIP_CELL, CHIP_CELL));
    let buttons: [(Icon, &str, &str, bool); 3] =
        [(Icon::SelectAll, ALL, "Cmd+A", true), (Icon::Deselect, NONE, "Cmd+D", has), (Icon::SelectInvert, INVERT, "Shift+Cmd+I", true)];
    for (icon, name, keys, enabled) in buttons {
        if cell(ui, &t, at(x), icon, false, enabled, name, &format!("{name}  {}", pretty_shortcut(keys))) {
            match name {
                ALL => all(app, id),
                NONE => none(app, id),
                _ => invert(app, id),
            }
        }
        x += CHIP_CELL + 2.0;
    }
    ui.painter().line_segment([pos2(x + 2.0, cy - 9.0), pos2(x + 2.0, cy + 9.0)], Stroke::new(1.0, t.border));
    x += 7.0;
    let mut v = f64::from(app.paint.sel.feather).round();
    // (measured on the page, like the brush's Size, so no "px": at 4× a unit is four pixels, G18.11)
    let tip = "How far Feather softens the selection's edge, measured on the page like the brush's Size";
    super::panel::field(ui, x, cy, CHIP_FIELD, &mut v, 1.0..=f64::from(select::MAX_FEATHER), "Feather", "", tip);
    app.paint.sel.feather = v as f32;
    x += CHIP_FIELD + 2.0;
    if cell(ui, &t, at(x), Icon::Feather, false, has, FEATHER, "Feather the selection: its edge fades over this distance on the page") {
        feather(app, id);
    }
}

/// Where a way of joining, the buttons that turn a piece and the chip's buttons are now (tests
/// click them as a person would).
/// How many lines the outline read from the document has (none while the layer has its board).
#[cfg(test)]
pub(super) fn unopened_lines(app: &FigApp) -> usize {
    app.paint.sel.unopened.as_ref().map_or(0, |u| u.2.len())
}

#[cfg(test)]
pub(super) fn op_at(options_x: f32, cy: f32, op: Op) -> Pos2 {
    op_cells(options_x, cy)[OPS.iter().position(|o| o.0 == op).unwrap_or(0)].center()
}
