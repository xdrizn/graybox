//! Painting (G18.8): Paint's Vector side, the pencil made good. The chip beside the Pixel / Vector
//! switch sets the line's colour (the same one the brushes paint with), size and opacity, and
//! whether a stroke that ends where it began closes; the pencil is given them with `paint.pencil`.
//! While a stroke is drawn the canvas shows it as it will be: the fitted line, as wide along its
//! way as the pen pressed ([`preview`]), so nothing changes as the pen is lifted.

use std::sync::{Arc, Mutex};

use egui::{Color32, CornerRadius, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2};
use figcraft_color::Color;
use figcraft_engine::cmd::paint_layer::{inside, pencil};
use figcraft_paint::fit::{self, Fitter};
use serde_json::{Value, json};

use super::{INK_DARK, INK_LIGHT};
use crate::FigApp;
use crate::colorpicker::PickerTarget;
use crate::game::pixel::colors::PAINT;
use crate::theme::Tokens;

/// The widest line the chip sets (the command takes more).
pub(crate) const MAX_SIZE: f32 = 200.0;
pub(crate) const COLOUR: &str = "Line colour";
pub(crate) const CLOSE: &str = "Close shapes";
pub(crate) const TAPER: &str = "Taper ends";

/// What the pencil draws with, beside the colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Set {
    /// The line's width on the page; with a pen, its width at full pressure.
    pub(crate) size: f32,
    pub(crate) opacity: f32,
    /// A stroke that ends where it began becomes a closed shape.
    pub(crate) close: bool,
    /// A line drawn without a pen's pressure thins out towards its ends.
    pub(crate) taper: bool,
}

impl Default for Set {
    fn default() -> Self {
        // (the width the Pencil always had)
        Set { size: figcraft_engine::tools::PENCIL_STROKE.1 as f32, opacity: 1.0, close: true, taper: false }
    }
}

impl Set {
    /// As the preferences keep it.
    pub(crate) fn kept(&self) -> Value {
        json!({"size": self.size, "opacity": self.opacity, "close": self.close, "taper": self.taper})
    }

    /// What the preferences hold, where it makes sense.
    pub(crate) fn take(&mut self, v: &Value) {
        if let Some(size) = v.get("size").and_then(Value::as_f64).filter(|s| s.is_finite()) {
            self.size = (size as f32).clamp(1.0, MAX_SIZE);
        }
        if let Some(opacity) = v.get("opacity").and_then(Value::as_f64).filter(|o| o.is_finite()) {
            self.opacity = (opacity as f32).clamp(0.01, 1.0);
        }
        if let Some(close) = v.get("close").and_then(Value::as_bool) {
            self.close = close;
        }
        if let Some(taper) = v.get("taper").and_then(Value::as_bool) {
            self.taper = taper;
        }
    }
}

/// The colour chosen for the line; none while the brushes still have their first ink (the pencil
/// then draws black, or white over something dark).
fn chosen(app: &FigApp) -> Option<[u8; 3]> {
    (![INK_DARK, INK_LIGHT].contains(&app.paint.color)).then_some(app.paint.color)
}

/// Keeps the chip and the pencil saying the same: a line a command set since the chip last gave
/// its own (`paint.pencil`) is taken by the chip, and what the chip says is given to the pencil
/// when it does not have it yet.
pub(super) fn sync(app: &mut FigApp) {
    let has = pencil::settings(&app.session).cloned();
    if let Some(has) = has.as_ref().filter(|h| app.paint.vector_given.as_ref() != Some(*h)) {
        app.paint.vector = Set { size: has.size as f32, opacity: (has.opacity as f32).clamp(0.0, 1.0), close: has.close, taper: has.taper };
        match has.color.map(Color::to_rgba8) {
            Some([r, g, b, _]) => app.paint.color = [r, g, b],
            None if chosen(app).is_some() => app.paint.color = INK_DARK,
            None => {}
        }
        app.paint.vector_given = Some(has.clone());
    }
    let set = app.paint.vector;
    let color = chosen(app).map(|[r, g, b]| Color::from_rgba8(r, g, b, 255));
    let want = pencil::Pencil { size: f64::from(set.size), color, opacity: f64::from(set.opacity), close: set.close, taper: set.taper };
    let same = has.as_ref().is_some_and(|h| {
        let hex = |c: Option<Color>| c.map(Color::to_css_hex);
        let line = (h.size - want.size).abs() < 1e-4 && (h.opacity - want.opacity).abs() < 1e-4 && hex(h.color) == hex(want.color);
        line && h.close == want.close && h.taper == want.taper
    });
    if same {
        return;
    }
    let said =
        json!({"size": want.size, "color": want.color.map(Color::to_css_hex), "opacity": want.opacity, "close": want.close, "taper": want.taper});
    app.run("paint.pencil", said);
    app.paint.vector_given = pencil::settings(&app.session).cloned();
}

const CHIP_H: f32 = 30.0;
const SWATCH: f32 = 20.0;
const SIZE_W: f32 = 84.0;
const OPACITY_W: f32 = 100.0;
const CELL: f32 = 24.0;
pub(super) const CHIP_W: f32 = 8.0 + SWATCH + 8.0 + SIZE_W + 2.0 + OPACITY_W + 4.0 + 2.0 * CELL + 2.0 + 6.0;

/// Where the chip is: right of the Pixel / Vector switch at `switch`.
fn chip_rect(switch: Rect) -> Rect {
    Rect::from_min_size(pos2(switch.max.x + 8.0, switch.center().y - CHIP_H / 2.0), vec2(CHIP_W, CHIP_H))
}

/// Where the colour, the size, the opacity and the two switches (taper, close) are in the chip at
/// `r`.
fn cells(r: Rect) -> (Rect, f32, f32, [Rect; 2]) {
    let cy = r.center().y;
    let swatch = Rect::from_min_size(pos2(r.min.x + 8.0, cy - SWATCH / 2.0), vec2(SWATCH, SWATCH));
    let size = swatch.max.x + 8.0;
    let opacity = size + SIZE_W + 2.0;
    let at = |i: f32| Rect::from_min_size(pos2(opacity + OPACITY_W + 4.0 + i * (CELL + 2.0), cy - CELL / 2.0), vec2(CELL, CELL));
    (swatch, size, opacity, [at(0.0), at(1.0)])
}

/// Where the taper's and the closing's buttons are now (tests click them as a person would).
#[cfg(test)]
pub(crate) fn taper_at(switch: Rect) -> Pos2 {
    cells(chip_rect(switch)).3[0].center()
}

#[cfg(test)]
pub(crate) fn close_at(switch: Rect) -> Pos2 {
    cells(chip_rect(switch)).3[1].center()
}

/// One of the chip's two switches at `r`: lit while `on`. The colour to draw its sign in, and
/// whether it was clicked.
fn toggle(ui: &mut Ui, t: &Tokens, r: Rect, name: &str, on: bool, tip: &str) -> (Color32, bool) {
    let resp = super::panel::tip_over(ui.interact(r, ui.scope_id().with(("paint_vector", name)), Sense::click()), tip);
    crate::a11y::toggle(&resp, name, on);
    if on {
        ui.painter().rect_filled(r, CornerRadius::same(5), t.accent);
    } else if resp.hovered() {
        ui.painter().rect_filled(r, CornerRadius::same(5), t.hover);
    }
    (if on { t.accent_on } else { t.icon }, resp.clicked())
}

/// The pencil's chip beside the Pixel / Vector switch at `switch`: the line's colour, size and
/// opacity, and whether shapes close.
pub(super) fn chip(app: &mut FigApp, ui: &mut Ui, switch: Rect) {
    let t = Tokens::get(ui.ctx());
    let r = chip_rect(switch);
    // It takes the press over the canvas, as the pill does (the pencil would draw under it).
    ui.interact(r, ui.scope_id().with("paint_vector_chip"), Sense::CLICK | Sense::DRAG);
    ui.painter().rect_filled(r.expand(2.0).translate(vec2(0.0, 1.0)), CornerRadius::same(11), Color32::from_black_alpha(18));
    ui.painter().rect_filled(r, CornerRadius::same(9), t.panel);
    ui.painter().rect_stroke(r, CornerRadius::same(9), Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
    let (swatch, size_x, opacity_x, [taper, close]) = cells(r);
    let cy = r.center().y;

    // The colour: the brushes' own, in Graybox's picker.
    let auto = chosen(app).is_none();
    let tip = if auto { "Line colour: black, or white over something dark, until one is chosen" } else { "Line colour" };
    let resp = super::panel::tip_over(ui.interact(swatch, ui.scope_id().with("paint_vector_color"), Sense::click()), tip);
    crate::a11y::named_button(&resp, COLOUR);
    match chosen(app) {
        Some([red, green, blue]) => {
            ui.painter().rect_filled(swatch, CornerRadius::same(4), Color32::from_rgb(red, green, blue));
        }
        None => {
            // (no colour yet: half black, half white)
            ui.painter().rect_filled(swatch, CornerRadius::same(4), Color32::WHITE);
            let half = vec![swatch.left_top(), swatch.right_top(), swatch.left_bottom()];
            ui.painter().add(Shape::convex_polygon(half, Color32::BLACK, Stroke::NONE));
        }
    }
    ui.painter().rect_stroke(swatch, CornerRadius::same(4), Stroke::new(1.0, t.border_strong), egui::StrokeKind::Inside);
    app.picker_control(PickerTarget::Pixel { which: PAINT }, &resp);

    // (a number the chip cannot show, set by a command, stays until the field is used)
    let shown = f64::from(app.paint.vector.size).round().clamp(1.0, f64::from(MAX_SIZE));
    let mut size = shown;
    let tip = "How wide the line is; with a pen, at its full pressure";
    super::panel::field(ui, size_x, cy, SIZE_W, &mut size, 1.0..=f64::from(MAX_SIZE), "Size", " px", tip);
    if size != shown {
        app.paint.vector.size = size as f32;
    }
    let shown = (f64::from(app.paint.vector.opacity) * 100.0).round().clamp(1.0, 100.0);
    let mut opacity = shown;
    super::panel::field(ui, opacity_x, cy, OPACITY_W, &mut opacity, 1.0..=100.0, "Opacity", " %", "How much of the line shows");
    if opacity != shown {
        app.paint.vector.opacity = (opacity / 100.0) as f32;
    }

    // Taper: a line thick in the middle and thin at its ends.
    let on = app.paint.vector.taper;
    let (ink, clicked) = toggle(ui, &t, taper, TAPER, on, "A line drawn without a pen's pressure thins out towards its ends");
    let c = taper.center();
    let leaf: Vec<Pos2> = (0..=16)
        .map(|k| {
            let a = std::f32::consts::TAU * k as f32 / 16.0;
            c + vec2(8.0 * a.cos(), 2.6 * a.sin() * a.sin().abs().sqrt())
        })
        .collect();
    ui.painter().add(Shape::convex_polygon(leaf, ink, Stroke::NONE));
    if clicked {
        app.paint.vector.taper = !on;
    }

    // Closing: a ring, whole when on.
    let on = app.paint.vector.close;
    let (ink, clicked) = toggle(ui, &t, close, CLOSE, on, "A stroke that ends where it began becomes a closed shape");
    let c = close.center();
    let turn = if on { std::f32::consts::TAU } else { std::f32::consts::TAU * 0.78 };
    let ring: Vec<Pos2> = (0..=24).map(|k| c + 6.0 * Vec2::angled(-std::f32::consts::FRAC_PI_2 + 0.6 + turn * k as f32 / 24.0)).collect();
    let (first, last) = (ring.first().copied().unwrap_or(c), ring.last().copied().unwrap_or(c));
    ui.painter().add(Shape::line(ring, Stroke::new(1.5, ink)));
    ui.painter().circle_filled(first, 2.0, ink);
    if !on {
        ui.painter().circle_filled(last, 2.0, ink);
    }
    if clicked {
        app.paint.vector.close = !on;
    }
    sync(app);
}

/// The pen's `force` as the pencil is given it: through Paint's pressure curve while the vector
/// pencil is in hand, as a painted stroke's is.
pub(super) fn pressure(app: &FigApp, force: Option<f32>) -> Option<f32> {
    if super::vector_active(app) { force.map(|f| app.paint.pen.curve.at(f)) } else { force }
}

/// The line fitted so far to the stroke in hand: fed the samples as they come.
struct Fitted {
    fitter: Fitter,
    tolerance: f64,
    first: [f64; 2],
    /// How many of the stroke's samples it was fed, and the last of them.
    fed: usize,
    last: [f64; 2],
}

type Kept = Arc<Mutex<Option<Fitted>>>;

/// The pieces fitted to `points` at `zoom`, by the fitter kept from the last frame when these are
/// the same stroke grown.
fn pieces(ctx: &egui::Context, points: &[figcraft_geom::Point], zoom: f64) -> Vec<fit::Piece> {
    let tolerance = pencil::tolerance(zoom);
    let at = |i: usize| points.get(i).map(|p| [p.x, p.y]);
    let Some(first) = at(0) else { return Vec::new() };
    let kept: Kept = ctx.data_mut(|d| d.get_temp_mut_or_default::<Kept>(egui::Id::unique("graybox_paint_pencil_fit")).clone());
    let Ok(mut kept) = kept.lock() else { return Fitter::of(&points.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>(), tolerance) };
    let grown = kept
        .as_ref()
        .is_some_and(|k| k.tolerance == tolerance && k.first == first && k.fed >= 1 && k.fed <= points.len() && at(k.fed - 1) == Some(k.last));
    if !grown {
        *kept = Some(Fitted { fitter: Fitter::new(tolerance), tolerance, first, fed: 0, last: first });
    }
    let Some(k) = kept.as_mut() else { return Vec::new() };
    for p in points.iter().skip(k.fed) {
        k.fitter.push([p.x, p.y]);
        k.last = [p.x, p.y];
    }
    k.fed = points.len();
    k.fitter.pieces()
}

/// Draws the stroke the pencil has in hand as it will be when the pen is lifted: the fitted line
/// in the pencil's colour, as wide along its way as the pen pressed, with a ring round its start
/// when letting go now would close it. `auto` is the colour it has when none was chosen. False
/// when there is no such stroke (the canvas then draws its own preview).
pub(super) fn preview(app: &FigApp, painter: &egui::Painter, zoom: f64, auto: Color) -> bool {
    let Some((points, pressure)) = pencil::drawing(&app.session).filter(|(p, _)| p.len() >= 2) else { return false };
    let set = pencil::settings(&app.session);
    let weight = set.map_or(figcraft_engine::tools::PENCIL_STROKE.1, |s| s.size);
    let color = crate::theme::doc_c32(painter.ctx(), set.and_then(|s| s.color).unwrap_or(auto));
    let color = color.gamma_multiply(set.map_or(1.0, |s| (s.opacity as f32).clamp(0.0, 1.0)));
    let pieces = pieces(painter.ctx(), points, zoom);
    if pieces.is_empty() {
        return false;
    }
    let flat = fit::flatten(&pieces, 2.0 / zoom.max(1e-6));
    let on_screen = |p: [f64; 2]| app.to_screen(p[0], p[1]);
    let wide = (weight * zoom) as f32;
    // Drawn inside a layer, it shows only where it will once it is a layer (G18.10).
    let through = match through(app, painter.ctx()) {
        Shows::All => None,
        Shows::Nothing => return true,
        Shows::Through(through) => Some(through),
    };
    match pencil::profile(points, pressure, false, set) {
        Some(profile) => {
            let line: Vec<(Pos2, f32)> = flat.iter().map(|(p, t)| (on_screen(*p), (wide * profile.scale_at(*t) as f32 / 2.0).max(0.35))).collect();
            ribbon(painter, &line, color, through.as_ref());
        }
        None if through.is_some() => {
            let line: Vec<(Pos2, f32)> = flat.iter().map(|(p, _)| (on_screen(*p), wide.max(1.0) / 2.0)).collect();
            ribbon(painter, &line, color, through.as_ref());
        }
        None => {
            let mut line: Vec<Pos2> = flat.iter().map(|(p, _)| on_screen(*p)).collect();
            // (one straight piece is two points; a path of three is what the canvas's own preview
            // always was, and what its tests look for)
            if let [a, b] = *line.as_slice() {
                line.insert(1, a + (b - a) * 0.5);
            }
            painter.add(Shape::line(line, Stroke::new(wide.max(1.0), color)));
        }
    }
    if set.is_none_or(|s| s.close)
        && pencil::closes(points, zoom, weight)
        && let Some(first) = points.first()
    {
        let accent = Tokens::get(painter.ctx()).accent;
        painter.circle_stroke(app.to_screen(first.x, first.y), (wide / 2.0 + 4.0).max(6.0), Stroke::new(1.5, accent));
    }
    true
}

/// A line of changing width: `line` is its points on screen, each with half its width there. Its
/// ends are round, its edges soft over a pixel. With `through`, only where that lets it show.
fn ribbon(painter: &egui::Painter, line: &[(Pos2, f32)], color: Color32, through: Option<&Through>) {
    let (Some(first), Some(last)) = (line.first().copied(), line.last().copied()) else { return };
    let along = |a: Pos2, b: Pos2| {
        let d = b - a;
        (d.length() > 1e-4).then(|| d / d.length())
    };
    // The way the line goes at each of its points: from the one before to the one after.
    let mut ways: Vec<Vec2> = Vec::with_capacity(line.len());
    for i in 0..line.len() {
        let (before, after) = (line.get(i.saturating_sub(1)), line.get(i + 1).or(line.get(i)));
        let way = match (before, after) {
            (Some(a), Some(b)) => along(a.0, b.0),
            _ => None,
        };
        ways.push(way.or(ways.last().copied()).unwrap_or(Vec2::X));
    }
    // Its cross-sections: a round end, the line, a round end.
    let cap = [90.0f32, 72.0, 54.0, 36.0, 18.0].map(f32::to_radians);
    let mut sections: Vec<(Pos2, Vec2, f32)> = Vec::with_capacity(line.len() + 10);
    let start = ways.first().copied().unwrap_or(Vec2::X);
    for a in cap {
        sections.push((first.0 - start * first.1 * a.sin(), start, first.1 * a.cos()));
    }
    for (p, way) in line.iter().zip(&ways) {
        sections.push((p.0, *way, p.1));
    }
    let end = ways.last().copied().unwrap_or(Vec2::X);
    for a in cap.iter().rev() {
        sections.push((last.0 + end * last.1 * a.sin(), end, last.1 * a.cos()));
    }
    let soft = 1.0 / painter.ctx().pixels_per_point().max(0.1);
    let mut mesh = egui::Mesh::default();
    for (k, (c, way, half)) in sections.iter().enumerate() {
        let side = way.rot90();
        let half = if half.is_finite() { half.max(0.0) } else { 0.0 };
        // (thinner than its soft edge: as wide as that, and fainter)
        let ink = color.gamma_multiply((half / (soft / 2.0)).clamp(0.0, 1.0));
        let (inner, outer) = ((half - soft / 2.0).max(0.0), half + soft / 2.0);
        mesh.colored_vertex(*c - side * outer, Color32::TRANSPARENT);
        mesh.colored_vertex(*c - side * inner, ink);
        mesh.colored_vertex(*c + side * inner, ink);
        mesh.colored_vertex(*c + side * outer, Color32::TRANSPARENT);
        if let Some(before) = k.checked_sub(1) {
            let (a, b) = (before as u32 * 4, k as u32 * 4);
            for band in 0..3 {
                mesh.add_triangle(a + band, a + band + 1, b + band);
                mesh.add_triangle(a + band + 1, b + band + 1, b + band);
            }
        }
    }
    // A corner pinches a line drawn this way: rounded off, as the layer's own corners are (not
    // where the line is seen through: it would show twice there).
    let mut corners: Vec<(Pos2, f32)> = Vec::new();
    if color.a() == 255 {
        for w in line.windows(3) {
            if let [a, b, c] = w
                && let (Some(u), Some(v)) = (along(a.0, b.0), along(b.0, c.0))
                && u.dot(v) < 0.8
            {
                corners.push((b.0, b.1));
            }
        }
    }
    let Some(through) = through else {
        painter.add(Shape::mesh(mesh));
        for (at, half) in corners {
            painter.circle_filled(at, half, color);
        }
        return;
    };
    for (at, half) in corners {
        disc(&mut mesh, at, half, color, soft);
    }
    through.apply(&mut mesh);
    painter.with_clip_rect(painter.clip_rect().intersect(through.rect)).add(Shape::mesh(mesh));
}

/// A filled circle added to `mesh`, its edge soft over `soft`.
fn disc(mesh: &mut egui::Mesh, at: Pos2, half: f32, color: Color32, soft: f32) {
    const STEPS: u32 = 20;
    let base = mesh.vertices.len() as u32;
    let (inner, outer) = ((half - soft / 2.0).max(0.0), half + soft / 2.0);
    mesh.colored_vertex(at, color);
    for k in 0..STEPS {
        let way = Vec2::angled(std::f32::consts::TAU * k as f32 / STEPS as f32);
        mesh.colored_vertex(at + way * inner, color);
        mesh.colored_vertex(at + way * outer, Color32::TRANSPARENT);
    }
    for k in 0..STEPS {
        let (a, b) = (base + 1 + 2 * k, base + 1 + 2 * ((k + 1) % STEPS));
        mesh.add_triangle(base, a, b);
        mesh.add_triangle(a, a + 1, b);
        mesh.add_triangle(a + 1, b + 1, b);
    }
}

/// What the layer a line is drawn inside lets show of the screen: a picture of how much, over
/// `rect`.
#[derive(Clone)]
struct Through {
    texture: egui::TextureHandle,
    rect: Rect,
}

impl Through {
    /// Makes `mesh` show only where the layer does: each of its points takes the picture's
    /// alpha there.
    fn apply(&self, mesh: &mut egui::Mesh) {
        let (w, h) = (self.rect.width().max(1e-3), self.rect.height().max(1e-3));
        mesh.texture_id = self.texture.id();
        for v in &mut mesh.vertices {
            v.uv = pos2((v.pos.x - self.rect.min.x) / w, (v.pos.y - self.rect.min.y) / h);
        }
    }
}

/// What a stroke drawn now shows of itself.
enum Shows {
    All,
    /// The layer it is drawn inside is nowhere on the canvas.
    Nothing,
    Through(Through),
}

/// The picture kept from the last frame, and what it was made of.
type KeptThrough = Arc<Mutex<Option<(Vec<u64>, Through)>>>;

/// The longest side of that picture, in pixels (larger on screen: it is stretched).
const THROUGH_SIDE: f32 = 2048.0;

/// What the layer the pencil draws inside lets show of the canvas, for the stroke in hand. The
/// picture is made once a stroke (the document and the view stay as they are while one is drawn).
fn through(app: &FigApp, ctx: &egui::Context) -> Shows {
    let Some(target) = inside::target(&app.session) else { return Shows::All };
    let Ok(ds) = app.session.ds() else { return Shows::All };
    let doc = &ds.doc;
    let Some((by, shape)) = inside::shows_through(doc, target) else { return Shows::All };
    let (Some(n), Some(bounds)) = (doc.node(by), doc.world_bounds(by)) else { return Shows::All };
    // Where it is on screen, with what it draws outside its box (a stroke), within the canvas.
    let zoom = ds.view.zoom;
    let more = if shape { 0.0 } else { (n.stroke.weight.clamp(0.0, 1e4) * zoom) as f32 } + 2.0;
    let (a, b) = (app.to_screen(bounds.x0, bounds.y0), app.to_screen(bounds.x1, bounds.y1));
    let rect = Rect::from_two_pos(a, b).expand(more).intersect(app.canvas.rect);
    if !(rect.is_positive() && rect.is_finite()) {
        return Shows::Nothing;
    }
    let ppp = ctx.pixels_per_point().max(0.1);
    let fit = (THROUGH_SIDE / (rect.width().max(rect.height()) * ppp)).min(1.0);
    let (w, h) = (((rect.width() * ppp * fit).ceil() as u32).max(1), ((rect.height() * ppp * fit).ceil() as u32).max(1));
    // The space of the layer's parent to the picture's pixels: to the page, to the screen, to the
    // picture.
    let (ox, oy) = ds.view.page_to_screen(0.0, 0.0);
    let to_screen = figcraft_geom::Affine::new([zoom, 0.0, 0.0, zoom, ox + f64::from(app.canvas.rect.min.x), oy + f64::from(app.canvas.rect.min.y)]);
    let to_picture = figcraft_geom::Affine::scale_non_uniform(f64::from(w) / f64::from(rect.width()), f64::from(h) / f64::from(rect.height()))
        * figcraft_geom::Affine::translate((-f64::from(rect.min.x), -f64::from(rect.min.y)));
    let parent = n.parent.map_or(figcraft_geom::Affine::IDENTITY, |p| doc.world_transform(p));
    let xf = to_picture * to_screen * parent;
    let mut made_of: Vec<u64> = vec![Arc::as_ptr(doc) as usize as u64, by.0, u64::from(shape), u64::from(w), u64::from(h)];
    made_of.extend(xf.as_coeffs().iter().map(|c| c.to_bits()));
    made_of.extend([rect.min.x, rect.min.y, rect.max.x, rect.max.y].iter().map(|c| u64::from(c.to_bits())));
    let kept: KeptThrough = ctx.data_mut(|d| d.get_temp_mut_or_default::<KeptThrough>(egui::Id::unique("graybox_paint_pencil_through")).clone());
    let Ok(mut kept) = kept.lock() else { return Shows::All };
    if let Some((of, through)) = kept.as_ref()
        && *of == made_of
    {
        return Shows::Through(through.clone());
    }
    let Some(cover) = figcraft_render::paint_layer::coverage(doc, by, (w, h), xf, shape) else { return Shows::All };
    // (white, as much as the layer shows: what a mesh drawn with it is multiplied by)
    let rgba: Vec<u8> = cover.iter().flat_map(|a| [*a; 4]).collect();
    let image = egui::ColorImage::from_rgba_premultiplied([w as usize, h as usize], &rgba);
    let texture = ctx.load_texture("graybox-paint-inside", image, egui::TextureOptions::LINEAR);
    let through = Through { texture, rect };
    *kept = Some((made_of, through.clone()));
    Shows::Through(through)
}

/// What the app last took the selection to mean for the pencil ([`aim`]).
pub(crate) type Aimed = Option<Vec<figcraft_doc::NodeId>>;

/// The layer a command named for the pencil to draw inside while the pencil was down, and what was
/// selected as the app first saw it: a selection made since means another layer ([`aim`]).
pub(crate) type Named = Option<(figcraft_doc::NodeId, Vec<figcraft_doc::NodeId>)>;

/// Keeps the layer the pencil draws inside the one the selection means, while Paint's Vector side
/// is on: with one layer selected as the pencil is taken up, or selected later, the lines are
/// drawn inside it ([`inside::suits`]) until another is selected or the pencil is put down. The
/// line the pencil itself just drew and selected is not such a layer.
///
/// A layer `paint.pencil {inside}` named while the pencil was down is the one drawn inside as the
/// pencil is taken up, whatever is selected: the command said so last. It holds, as any layer drawn
/// inside does, until the selection changes ([`Named`]).
pub(super) fn aim(app: &mut FigApp) {
    let target = inside::target(&app.session);
    let selected = app.session.selection();
    if !super::vector_active(app) {
        if app.paint.vector_aimed.take().is_some() && target.is_some() {
            app.run("paint.pencil", json!({"inside": null}));
            app.paint.vector_named = None;
            return;
        }
        // (the layer a command names now, and what is selected as it is first seen)
        match (&app.paint.vector_named, target) {
            (_, None) => app.paint.vector_named = None,
            (Some((layer, _)), Some(named)) if *layer == named => {}
            (_, Some(named)) => app.paint.vector_named = Some((named, selected)),
        }
        return;
    }
    let own = inside::take_own(&mut app.session);
    let named = app.paint.vector_named.take();
    if app.paint.vector_aimed.as_ref() == Some(&selected) {
        return;
    }
    let taken_up = app.paint.vector_aimed.replace(selected.clone()).is_none();
    if taken_up && target.is_some_and(|layer| named.is_none_or(|(seen, then)| seen != layer || then == selected)) {
        return;
    }
    if !taken_up && own.is_some_and(|line| selected == [line]) {
        return;
    }
    let want = match (selected.as_slice(), app.session.doc()) {
        ([one], Ok(doc)) => inside::suits(doc, *one),
        _ => None,
    };
    if want != target {
        app.run("paint.pencil", json!({"inside": want.map(|id| id.0)}));
    }
}

pub(crate) const INSIDE: &str = "Drawing inside";
pub(crate) const STOP_INSIDE: &str = "Stop drawing inside";
const TAG_H: f32 = 26.0;
/// The most room the layer's name takes in the tag.
const TAG_NAME_W: f32 = 150.0;

/// Where the tag is for a label `text_w` wide: over the switch at `switch`, within `canvas`; and
/// its button to stop.
fn tag_cells(switch: Rect, canvas: Rect, text_w: f32) -> (Rect, Rect) {
    let w = 8.0 + 16.0 + 6.0 + text_w + 4.0 + CELL + 3.0;
    let cx = switch.center().x.min(canvas.max.x - 8.0 - w / 2.0).max(canvas.min.x + 8.0 + w / 2.0);
    let r = Rect::from_center_size(pos2(cx, switch.min.y - 6.0 - TAG_H / 2.0), vec2(w, TAG_H));
    (r, Rect::from_center_size(pos2(r.max.x - 3.0 - CELL / 2.0, r.center().y), vec2(CELL - 2.0, CELL - 2.0)))
}

/// What the tag says of a layer called `name`.
fn tag_text(ui: &Ui, name: &str) -> String {
    format!("Inside {}", crate::widgets::elide_font(ui, name, TAG_NAME_W, crate::theme::regular(11.5)))
}

/// Where the tag and its button to stop were last drawn (tests click as a person would).
#[cfg(test)]
pub(crate) fn tag_at(ctx: &egui::Context) -> Option<(Rect, Pos2)> {
    ctx.data(|d| d.get_temp::<(Rect, Pos2)>(egui::Id::unique("graybox_paint_inside_tag")))
}

/// The tag over the Pixel / Vector switch at `switch` while lines are drawn inside a layer: which
/// layer, and a button to stop.
pub(super) fn tag(app: &mut FigApp, ui: &mut Ui, switch: Rect) {
    let Some(target) = inside::target(&app.session) else { return };
    let named = |d: &figcraft_doc::Document| Some((d.node(target)?.name.clone(), inside::shows_through(d, target).is_some()));
    let Some((name, clipped)) = app.session.doc().ok().and_then(named) else { return };
    let t = Tokens::get(ui.ctx());
    let galley = ui.painter().layout_no_wrap(tag_text(ui, &name), crate::theme::regular(11.5), t.text);
    let (r, stop) = tag_cells(switch, app.canvas.rect, galley.size().x);
    let tip = if clipped {
        format!("The lines you draw are made inside \"{name}\" and show only where it does. Select another layer to draw inside that one.")
    } else {
        format!("The lines you draw are made inside \"{name}\", on top of what it holds. Select another layer to draw inside that one.")
    };
    // It takes the press over the canvas, as the chips do (the pencil would draw under it).
    let resp = super::panel::tip_over(ui.interact(r, ui.scope_id().with("paint_vector_inside"), Sense::CLICK | Sense::DRAG), &tip);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{INSIDE} {name}")));
    #[cfg(test)]
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("graybox_paint_inside_tag"), (r, stop.center())));
    ui.painter().rect_filled(r.expand(2.0).translate(vec2(0.0, 1.0)), CornerRadius::same(11), Color32::from_black_alpha(18));
    ui.painter().rect_filled(r, CornerRadius::same(9), t.panel);
    ui.painter().rect_stroke(r, CornerRadius::same(9), Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
    // Its mark: a shape with a stroke drawn in it, cut off at the shape's edge.
    let mark = Rect::from_center_size(pos2(r.min.x + 8.0 + 8.0, r.center().y), vec2(14.0, 14.0));
    ui.painter().rect_stroke(mark, CornerRadius::same(4), Stroke::new(1.3, t.accent), egui::StrokeKind::Inside);
    let wave: Vec<Pos2> = [(-0.1, 0.72), (0.3, 0.3), (0.62, 0.68), (1.1, 0.2)].iter().map(|(x, y)| mark.min + vec2(x * 14.0, y * 14.0)).collect();
    ui.painter().with_clip_rect(mark.shrink(1.3)).add(Shape::line(wave, Stroke::new(1.5, t.accent)));
    ui.painter().galley(pos2(mark.max.x + 6.0, r.center().y - galley.size().y / 2.0), galley, t.text);
    // Stop: the lines go on the page again.
    let resp =
        super::panel::tip_over(ui.interact(stop, ui.scope_id().with("paint_vector_inside_stop"), Sense::click()), "Stop: draw on the page again");
    crate::a11y::named_button(&resp, STOP_INSIDE);
    if resp.hovered() {
        ui.painter().rect_filled(stop, CornerRadius::same(5), t.hover);
    }
    let (c, d) = (stop.center(), 3.5);
    for (a, b) in [(vec2(-d, -d), vec2(d, d)), (vec2(-d, d), vec2(d, -d))] {
        ui.painter().line_segment([c + a, c + b], Stroke::new(1.4, t.icon));
    }
    if resp.clicked() {
        app.run("paint.pencil", json!({"inside": null}));
    }
}
