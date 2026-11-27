//! Steadying a stroke in Paint, for painted strokes and for the vector pencil alike: the brush
//! follows the pointer smoothed, or pulled on a string (`figcraft_paint::steady`, where the
//! following itself is). Here: what is set (a chip beside the Pixel / Vector switch, with a small
//! panel over it), the vector pencil's pointer passed through it, and the string drawn on screen
//! from the brush to the pointer.

use egui::{Align2, Color32, CornerRadius, Id, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use figcraft_engine::tools::{PointerKind, ToolId};
use figcraft_paint::steady::{MAX_STRING, MIN_STRING, Steadier, Steady};

use crate::FigApp;
use crate::theme::Tokens;

/// The chip's name, and the names of what its panel holds.
pub(crate) const BUTTON: &str = "Smoothing";
pub(crate) const AMOUNT: &str = "Smoothing amount";
pub(crate) const LENGTH: &str = "String length";

/// What the chip says when the pointer rests on it.
pub(crate) const TIP: &str = "Steadies the line: smoothed, or pulled on a string\nJ changes it: off, smooth, string";

pub(super) const CHIP_W: f32 = 124.0;
const CHIP_H: f32 = 30.0;
const WIDTH: f32 = 264.0;
const HEIGHT: f32 = 158.0;
const PAD: f32 = 12.0;
/// The least smoothing there is to set (none at all is Off).
const MIN_AMOUNT: f32 = 0.01;

/// How strokes are steadied.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Way {
    #[default]
    Off,
    /// The brush runs after the pointer and reaches it when the stroke ends.
    Smooth,
    /// The brush is pulled on a string.
    String,
}

impl Way {
    pub(crate) const ALL: [Way; 3] = [Way::Off, Way::Smooth, Way::String];

    /// Its name in the `paint.steady` command and in the preferences.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Way::Off => "off",
            Way::Smooth => "smooth",
            Way::String => "string",
        }
    }

    pub(crate) fn named(name: &str) -> Option<Way> {
        Way::ALL.into_iter().find(|w| w.name() == name)
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Way::Off => "Off",
            Way::Smooth => "Smooth",
            Way::String => "String",
        }
    }

    /// What it does, in the panel.
    fn says(self) -> &'static str {
        match self {
            Way::Off => "The brush is on the pointer.",
            Way::Smooth => "The brush runs after the pointer, so a shaky hand draws a calm line. It catches up when you let go.",
            Way::String => "The brush is pulled on a string and stays put while the string is slack: turn on the spot for a sharp corner.",
        }
    }
}

/// What is set: the way, and each way's own number (kept when another way is chosen).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Set {
    pub(crate) way: Way,
    /// How much smoothing, 0 to 1.
    pub(crate) amount: f32,
    /// The string's length, in screen points.
    pub(crate) length: f32,
}

impl Default for Set {
    fn default() -> Self {
        Set { way: Way::Off, amount: 0.5, length: 40.0 }
    }
}

impl Set {
    /// How the next stroke is steadied.
    pub(crate) fn how(&self) -> Steady {
        match self.way {
            Way::Off => Steady::Off,
            Way::Smooth => Steady::Smooth(self.amount),
            Way::String => Steady::String(self.length),
        }
        .sane()
    }

    /// What the chip says.
    pub(crate) fn says(&self) -> String {
        match self.way {
            Way::Off => "Smoothing: off".to_string(),
            Way::Smooth => format!("Smooth {:.0}%", self.amount * 100.0),
            Way::String => format!("String {:.0} px", self.length),
        }
    }

    /// What the preferences hold of it.
    pub(crate) fn kept(&self) -> serde_json::Value {
        serde_json::json!({"mode": self.way.name(), "amount": self.amount, "length": self.length})
    }

    /// Takes what `data` gives of it (`mode`, `amount`, `length`), each brought into what there is.
    pub(crate) fn take(&mut self, data: &serde_json::Value) {
        use serde_json::Value;
        if let Some(way) = data.get("mode").and_then(Value::as_str).and_then(Way::named) {
            self.way = way;
        }
        let number = |name: &str| data.get(name).and_then(Value::as_f64).filter(|v| v.is_finite()).map(|v| v as f32);
        if let Some(amount) = number("amount") {
            self.amount = amount.clamp(MIN_AMOUNT, 1.0);
        }
        if let Some(length) = number("length") {
            self.length = length.clamp(MIN_STRING, MAX_STRING);
        }
    }
}

/// Steadying's state in Paint: what is set, its panel, and the vector pencil's stroke.
#[derive(Default)]
pub(crate) struct Steadying {
    pub(crate) set: Set,
    /// The panel is open.
    pub(crate) open: bool,
    /// The panel took this frame's Esc and closed.
    took_esc: bool,
    /// The vector pencil's stroke being steadied, and where the pointer is.
    pub(crate) pencil: Option<(Steadier, Pos2)>,
    /// The frame's time, in milliseconds.
    clock_ms: f64,
}

/// Notes the frame's time (the canvas's pointer events carry none).
pub(crate) fn clock(app: &mut FigApp, ctx: &egui::Context) {
    app.paint.steady.clock_ms = ctx.input(|i| i.time * 1000.0);
}

/// The `paint.steady` request a command made.
pub(crate) fn request(app: &mut FigApp, data: &serde_json::Value) {
    app.paint.steady.set.take(data);
}

/// The next way of the three, for the J key: chosen as the panel's buttons choose it (each way
/// keeps its own number).
pub(crate) fn next_way(app: &mut FigApp) {
    let now = Way::ALL.iter().position(|w| *w == app.paint.steady.set.way).unwrap_or(0);
    if let Some(next) = Way::ALL.get((now + 1) % Way::ALL.len()) {
        app.run("paint.steady", serde_json::json!({"mode": next.name()}));
    }
}

/// Closes the panel if it is open, for Esc; whether it was (or has just closed for this Esc).
pub(crate) fn close_if_open(app: &mut FigApp) -> bool {
    let took = std::mem::take(&mut app.paint.steady.took_esc);
    std::mem::take(&mut app.paint.steady.open) || took
}

/// The vector pencil's pointer, steadied: event `kind` at screen point `pos` goes to the pencil at
/// the point this gives (the same point with nothing to steady).
pub(crate) fn pencil(app: &mut FigApp, kind: PointerKind, pos: Pos2) -> Pos2 {
    let time_ms = app.paint.steady.clock_ms;
    let point = |b: [f32; 2]| pos2(b[0], b[1]);
    match kind {
        PointerKind::Down => {
            let how = app.paint.steady.set.how();
            let on = how != Steady::Off && app.session.tool.tool == ToolId::Pencil && super::vector_active(app) && pos.is_finite();
            app.paint.steady.pencil = on.then(|| (Steadier::start(how, [pos.x, pos.y], time_ms), pos));
            pos
        }
        PointerKind::Move => match app.paint.steady.pencil.as_mut() {
            Some((steadier, pointer)) => {
                *pointer = pos;
                steadier.follow([pos.x, pos.y], time_ms);
                point(steadier.brush())
            }
            None => pos,
        },
        PointerKind::Up => match app.paint.steady.pencil.take() {
            Some((mut steadier, _)) => {
                steadier.follow([pos.x, pos.y], time_ms);
                steadier.finish([pos.x, pos.y]);
                point(steadier.brush())
            }
            None => pos,
        },
        // (a stroke whose release never came is over)
        PointerKind::Hover | PointerKind::DoubleClick => {
            app.paint.steady.pencil = None;
            pos
        }
    }
}

/// The vector pencil's pointer is let go at screen point `pos` (event `kind` is the release) with
/// a smoothed stroke: the points the pencil still passes on its way there, the pointer's own left
/// out (the release itself goes there). Nothing for any other event or stroke.
pub(crate) fn pencil_end(app: &mut FigApp, kind: PointerKind, pos: Pos2) -> Vec<Pos2> {
    let smoothed = app.paint.steady.pencil.as_ref().is_some_and(|(s, _)| matches!(s.how(), Steady::Smooth(_)));
    if kind != PointerKind::Up || !smoothed || !pos.is_finite() {
        return Vec::new();
    }
    let time_ms = app.paint.steady.clock_ms;
    let Some((mut steadier, _)) = app.paint.steady.pencil.take() else { return Vec::new() };
    steadier.follow([pos.x, pos.y], time_ms);
    let mut way: Vec<Pos2> = steadier.finish([pos.x, pos.y]).into_iter().map(|(b, _)| pos2(b[0], b[1])).collect();
    way.pop();
    way
}

/// The string on screen: from the brush at `brush` to the pointer at `pointer`. A string that is
/// slack hangs; a smoothed brush's is the straight way it still has to go.
pub(crate) fn string(painter: &egui::Painter, brush: Pos2, pointer: Pos2, how: Steady) {
    if !brush.is_finite() || !pointer.is_finite() {
        return;
    }
    let far = brush.distance(pointer);
    let (dark, light) = (Stroke::new(3.0, Color32::from_black_alpha(110)), Stroke::new(1.25, Color32::from_white_alpha(235)));
    let slack = match how {
        Steady::String(length) if far < length * 0.98 => Some(length),
        _ => None,
    };
    if far >= 1.0 {
        for stroke in [dark, light] {
            match slack {
                // (it hangs as low as a string of its length would between its two ends)
                Some(length) => {
                    let sag = (length * length - far * far).max(0.0).sqrt() * 0.75;
                    let low = pos2((brush.x + pointer.x) / 2.0, (brush.y + pointer.y) / 2.0 + sag);
                    let curve = egui::epaint::QuadraticBezierShape::from_points_stroke([brush, low, pointer], false, Color32::TRANSPARENT, stroke);
                    painter.add(curve);
                }
                None => {
                    painter.line_segment([brush, pointer], stroke);
                }
            }
        }
    }
    // The hand's end of it, and the brush's.
    painter.circle_filled(pointer, 3.0, Color32::from_black_alpha(110));
    painter.circle_filled(pointer, 2.0, Color32::from_white_alpha(235));
    painter.circle_filled(brush, 2.5, Color32::from_black_alpha(110));
    painter.circle_filled(brush, 1.5, Color32::from_white_alpha(235));
}

/// The vector pencil's string, while its stroke is steadied.
pub(crate) fn draw_pencil(app: &mut FigApp, painter: &egui::Painter) {
    clock(app, painter.ctx());
    if !app.canvas.dragging || app.session.tool.tool != ToolId::Pencil {
        app.paint.steady.pencil = None;
    }
    let Some((steadier, pointer)) = app.paint.steady.pencil.as_ref() else { return };
    let b = steadier.brush();
    string(painter, pos2(b[0], b[1]), *pointer, steadier.how());
    // (a smoothed brush goes on towards a pointer that rests)
    if steadier.behind([pointer.x, pointer.y]) {
        painter.ctx().request_repaint();
    }
}

/// The chip's mark, drawn here: a shaky line, and under it the calm one it becomes.
fn mark(painter: &egui::Painter, r: Rect, color: Color32) {
    let u = r.width().min(r.height()) / 16.0;
    let at = |x: f32, y: f32| pos2(r.center().x + (x - 8.0) * u, r.center().y + (y - 8.0) * u);
    let shaky = [(1.5, 6.0), (3.5, 3.0), (5.5, 6.5), (7.5, 2.5), (9.5, 6.5), (11.5, 3.0), (14.5, 5.5)];
    painter.add(egui::Shape::line(shaky.iter().map(|(x, y)| at(*x, *y)).collect(), Stroke::new(1.2, color.gamma_multiply(0.55))));
    painter.line_segment([at(1.5, 11.5), at(14.5, 11.5)], Stroke::new(1.6, color));
}

/// Where the chip is over a pill at `pill`: left of the Pixel / Vector switch at `switch`.
fn chip_cell(switch: Rect) -> Rect {
    Rect::from_min_size(pos2(switch.min.x - 8.0 - CHIP_W, switch.center().y - CHIP_H / 2.0), vec2(CHIP_W, CHIP_H))
}

/// Where the panel is: over the chip.
fn place(canvas: Rect, chip: Rect) -> Rect {
    let size = vec2(WIDTH.min(canvas.width() - 16.0).max(200.0), HEIGHT);
    let left = chip.min.x.min(canvas.max.x - 8.0 - size.x).max(canvas.min.x + 8.0);
    Rect::from_min_size(pos2(left, chip.min.y - 8.0 - size.y), size)
}

/// Where the three ways are in the panel at `rect`, and its slider's track.
fn ways_in(rect: Rect) -> [Rect; 3] {
    let inner = rect.shrink(PAD);
    let w = inner.width() / 3.0;
    [0.0, 1.0, 2.0].map(|i| Rect::from_min_size(pos2(inner.min.x + i * w, inner.min.y + 26.0), vec2(w, 26.0)))
}

fn track_in(rect: Rect) -> Rect {
    let inner = rect.shrink(PAD);
    Rect::from_min_size(pos2(inner.min.x + 52.0, inner.min.y + 62.0), vec2(inner.width() - 52.0 - 50.0, 22.0))
}

/// Where the chip, a way's button and a point `t` (0 to 1) along the slider are now, over the
/// switch at `switch` (tests click them as a person would).
#[cfg(test)]
pub(crate) fn chip_at(switch: Rect) -> Pos2 {
    chip_cell(switch).center()
}

#[cfg(test)]
pub(crate) fn way_at(app: &FigApp, switch: Rect, way: Way) -> Pos2 {
    let ways = ways_in(place(app.canvas.rect, chip_cell(switch)));
    ways[Way::ALL.iter().position(|w| *w == way).unwrap_or(0)].center()
}

#[cfg(test)]
pub(crate) fn slider_at(app: &FigApp, switch: Rect, t: f32) -> Pos2 {
    let track = track_in(place(app.canvas.rect, chip_cell(switch)));
    pos2(track.min.x + track.width() * t, track.center().y)
}

/// The chip beside the Pixel / Vector switch at `switch`, and its panel when it is open.
pub(crate) fn chip(app: &mut FigApp, ui: &mut Ui, switch: Rect) {
    let ctx = ui.ctx().clone();
    clock(app, &ctx);
    app.paint.steady.took_esc = false;
    let t = Tokens::get(&ctx);
    let r = chip_cell(switch);
    let set = app.paint.steady.set;
    let resp = super::panel::tip_over(ui.interact(r, ui.scope_id().with("paint_steady_chip"), Sense::click()), TIP);
    crate::a11y::menu_button(&resp, BUTTON, app.paint.steady.open);
    ui.painter().rect_filled(r.expand(2.0).translate(vec2(0.0, 1.0)), CornerRadius::same(11), Color32::from_black_alpha(18));
    ui.painter().rect_filled(r, CornerRadius::same(9), t.panel);
    ui.painter().rect_stroke(r, CornerRadius::same(9), Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
    if app.paint.steady.open || resp.hovered() {
        ui.painter().rect_filled(r.shrink(3.0), CornerRadius::same(6), t.hover);
    }
    let on = set.way != Way::Off;
    let (font, color) = if on { (crate::theme::semibold(11.5), t.text) } else { (crate::theme::regular(11.5), t.text_secondary) };
    mark(ui.painter(), Rect::from_center_size(pos2(r.min.x + 17.0, r.center().y), vec2(16.0, 16.0)), color);
    ui.painter().text(pos2(r.min.x + 30.0, r.center().y), Align2::LEFT_CENTER, set.says(), font, color);
    if resp.clicked() {
        app.paint.steady.open = !app.paint.steady.open;
        app.paint.picker.open = false;
        app.paint.pen.open = false;
    }
    // (the brush list opens over the same place: it has it)
    if app.paint.picker.open {
        app.paint.steady.open = false;
    }
    show(app, ui, r, &t);
}

/// The panel, when it is open: the three ways, the number of the one chosen and what it does. It
/// stays open while the canvas is drawn on, so a setting can be tried at once.
fn show(app: &mut FigApp, ui: &mut Ui, chip: Rect, t: &Tokens) {
    // (the brush list and the pen's readout open over the same place)
    if !app.paint.steady.open || app.paint.picker.open || app.paint.pen.open {
        return;
    }
    let ctx = ui.ctx().clone();
    let rect = place(app.canvas.rect, chip);
    // (where a press lands is told from the panel's own place, as the tests find it)
    let (cells, track) = (ways_in(rect), track_in(rect));
    let mut set = app.paint.steady.set;
    let mut close = false;
    egui::Area::new(Id::unique("paint_steady_panel")).order(egui::Order::Foreground).fixed_pos(rect.min).show(&ctx, |ui| {
        let frame = egui::Frame::NONE
            .fill(t.panel)
            .stroke(Stroke::new(1.0, t.border))
            .corner_radius(CornerRadius::same(10))
            .shadow(egui::epaint::Shadow { offset: [0, 2], blur: 12, spread: 0, color: t.shadow });
        frame.show(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(rect.size(), Sense::hover());
            // It takes the press over the canvas (a stroke would start under it).
            ui.interact(rect, ui.scope_id().with("paint_steady_bg"), Sense::CLICK | Sense::DRAG);
            let inner = rect.shrink(PAD);
            let painter = ui.painter().clone();
            painter.text(pos2(inner.min.x, inner.min.y + 9.0), Align2::LEFT_CENTER, BUTTON, crate::theme::semibold(12.5), t.text);
            let x = Rect::from_center_size(pos2(inner.max.x - 8.0, inner.min.y + 9.0), vec2(18.0, 18.0));
            let shut = ui.interact(x, ui.scope_id().with("paint_steady_close"), Sense::click()).on_hover_text("Close");
            crate::a11y::named_button(&shut, "Close the smoothing settings");
            if shut.hovered() {
                painter.rect_filled(x, CornerRadius::same(4), t.hover);
            }
            crate::icons::paint(&painter, x.shrink(4.0), crate::icons::Icon::Close, t.icon_secondary);
            close = shut.clicked();

            // The three ways.
            let all = cells[0].union(cells[2]);
            painter.rect_filled(all, CornerRadius::same(6), t.field);
            for (way, r) in Way::ALL.into_iter().zip(cells) {
                let lit = set.way == way;
                let resp = ui.interact(r, ui.scope_id().with(("paint_steady_way", way.name())), Sense::click());
                crate::a11y::toggle(&resp, &format!("{BUTTON}: {}", way.label()), lit);
                if lit {
                    painter.rect_filled(r.shrink(2.0), CornerRadius::same(4), t.panel);
                } else if resp.hovered() {
                    painter.rect_filled(r, CornerRadius::same(6), t.hover);
                }
                let (font, color) = if lit { (crate::theme::semibold(11.5), t.text) } else { (crate::theme::regular(11.5), t.text_secondary) };
                painter.text(r.center(), Align2::CENTER_CENTER, way.label(), font, color);
                if resp.clicked() {
                    set.way = way;
                }
            }

            // The number of the way chosen: how much smoothing, or how long the string.
            let numbered = match set.way {
                Way::Off => None,
                Way::Smooth => Some(("Amount", AMOUNT, set.amount, MIN_AMOUNT, 1.0, format!("{:.0}%", set.amount * 100.0))),
                Way::String => Some(("Length", LENGTH, set.length, MIN_STRING, MAX_STRING, format!("{:.0} px", set.length))),
            };
            if let Some((label, name, value, least, most, shown)) = numbered {
                let cy = track.center().y;
                painter.text(pos2(inner.min.x, cy), Align2::LEFT_CENTER, label, crate::theme::regular(11.5), t.text_secondary);
                painter.text(pos2(inner.max.x, cy), Align2::RIGHT_CENTER, shown, crate::theme::regular(11.5), t.text);
                let resp = ui.interact(track, ui.scope_id().with("paint_steady_slider"), Sense::click_and_drag());
                crate::a11y::slider(&resp, name, Some(f64::from(value)), f64::from(least), f64::from(most));
                let line = Rect::from_center_size(track.center(), vec2(track.width(), 4.0));
                painter.rect_filled(line, CornerRadius::same(2), t.field);
                let part = ((value - least) / (most - least)).clamp(0.0, 1.0);
                let knob = pos2(track.min.x + track.width() * part, cy);
                painter.rect_filled(Rect::from_min_max(line.min, pos2(knob.x, line.max.y)), CornerRadius::same(2), t.text_secondary);
                painter.circle_filled(knob, 6.0, t.panel);
                painter.circle_stroke(knob, 6.0, Stroke::new(1.5, t.text));
                if (resp.dragged() || resp.clicked())
                    && let Some(p) = resp.interact_pointer_pos()
                {
                    let to = least + ((p.x - track.min.x) / track.width()).clamp(0.0, 1.0) * (most - least);
                    match set.way {
                        // (whole percents, whole points)
                        Way::Smooth => set.amount = ((to * 100.0).round() / 100.0).clamp(MIN_AMOUNT, 1.0),
                        Way::String => set.length = to.round().clamp(MIN_STRING, MAX_STRING),
                        Way::Off => {}
                    }
                }
            }
            let top = if set.way == Way::Off { track.min.y } else { track.max.y + 8.0 };
            let note = painter.layout(set.way.says().to_string(), crate::theme::regular(11.5), t.text_secondary, inner.width());
            painter.galley(pos2(inner.min.x, top), note, t.text_secondary);
        });
    });
    app.paint.steady.set = set;
    // (the keys reach Paint mode after the pill is drawn, unless a field has the keyboard)
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    app.paint.steady.took_esc = esc;
    if esc || close {
        app.paint.steady.open = false;
    }
}
