//! The pen in Paint mode. A tablet's pen reaches the window as touches that carry its pressure
//! (on Windows through Windows Ink), each followed at once by the pointer events made of it; a
//! mouse brings pointer events alone. Here each pointer event of a frame is given where it came
//! from, so a stroke's samples carry the pen's pressure (through the app's pressure curve), and a
//! small readout in the pill says plainly whether any pressure is arriving.

use egui::{Align2, Color32, CornerRadius, Event, Id, PointerButton, Rect, Sense, Stroke, TouchPhase, Ui, pos2, vec2};
use figcraft_paint::pen::Curve;

use crate::FigApp;
use crate::theme::Tokens;

/// The readout's name (its button in the pill).
pub(crate) const BUTTON: &str = "Pen pressure";
/// What the readout says at its top, by what it last heard.
pub(crate) const SAYS_NOW: &str = "Receiving pressure";
pub(crate) const SAYS_ARRIVING: &str = "Pressure is arriving";
pub(crate) const SAYS_NONE: &str = "The last press had no pressure";
pub(crate) const SAYS_WAITING: &str = "Waiting for the pen";
const RESET: &str = "Reset";

const WIDTH: f32 = 292.0;
const HEIGHT: f32 = 272.0;
const PAD: f32 = 12.0;
/// The side of the curve's graph.
const GRAPH: f32 = 112.0;

/// Where a pointer event came from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum From {
    Mouse,
    /// A touch (a pen, or a finger), with the pressure it gave as the tablet said it (none: it
    /// gave none).
    Touch(Option<f32>),
}

/// What the last press came in as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Heard {
    #[default]
    Nothing,
    Mouse,
    /// A touch that gave no pressure.
    Touch,
    Pressure,
}

/// The pen's state in Paint mode: the pressure curve, and what has been heard of the pen.
#[derive(Default)]
pub(crate) struct Pen {
    /// How hard the pen has to be pressed, for every brush.
    pub(crate) curve: Curve,
    /// The readout is open.
    pub(crate) open: bool,
    /// The frame last listened to, and its pointer and primary button events in their order, each
    /// with where it came from.
    frame: Option<u64>,
    pub(crate) events: Vec<(Event, From)>,
    /// The touch just heard, whose pressure the pointer events right after it carry.
    speaking: Option<Option<f32>>,
    /// The touch that is down.
    down: Option<egui::TouchId>,
    /// The pressure now (as the tablet says it), while a pen that gives one is down.
    pub(crate) now: Option<f32>,
    /// What the last press came in as, and the least and the most pressure it has had.
    pub(crate) last: Heard,
    pub(crate) range: Option<(f32, f32)>,
    /// Pressure has arrived since the app started.
    pub(crate) received: bool,
    /// The readout took this frame's Esc and closed.
    took_esc: bool,
}

impl Pen {
    fn from(&self) -> From {
        self.speaking.map_or(From::Mouse, From::Touch)
    }

    /// One event of the frame, in its turn.
    fn hear(&mut self, e: &Event) {
        match e {
            Event::Touch { id, phase, pos, force, .. } => {
                log::debug!("paint: a touch ({phase:?}) with pressure {force:?}");
                let force = force.filter(|f| f.is_finite() && *f > 0.0).map(|f| f.clamp(0.0, 1.0));
                self.speaking = Some(force);
                match phase {
                    TouchPhase::Start => {
                        self.down = Some(*id);
                        self.range = None;
                    }
                    TouchPhase::Move => {}
                    TouchPhase::End | TouchPhase::Cancel => {
                        if self.down == Some(*id) {
                            self.down = None;
                            self.now = None;
                            // Taken back by the system, a touch brings no release: the stroke
                            // ends where it was.
                            if *phase == TouchPhase::Cancel {
                                let up = Event::PointerButton {
                                    pos: *pos,
                                    button: PointerButton::Primary,
                                    pressed: false,
                                    modifiers: egui::Modifiers::NONE,
                                };
                                self.events.push((up, From::Touch(force)));
                            }
                        }
                        return;
                    }
                }
                if let Some(f) = force {
                    self.received = true;
                    if self.down == Some(*id) {
                        self.now = Some(f);
                        self.range = Some(self.range.map_or((f, f), |(least, most)| (least.min(f), most.max(f))));
                    }
                }
            }
            Event::PointerMoved(_) => self.events.push((e.clone(), self.from())),
            Event::PointerButton { button: PointerButton::Primary, pressed, .. } => {
                let from = self.from();
                if *pressed {
                    self.last = match from {
                        From::Mouse => Heard::Mouse,
                        From::Touch(None) => Heard::Touch,
                        From::Touch(Some(_)) => Heard::Pressure,
                    };
                    if from == From::Mouse {
                        self.range = None;
                    }
                }
                self.events.push((e.clone(), from));
            }
            // (anything else comes between a touch and nothing of its own)
            _ => self.speaking = None,
        }
    }

    /// The pressure a sample of a stroke gets: `pen` says the stroke is a pen's (it began with
    /// pressure), `from` where the sample came from, `before` the stroke's last pressure.
    pub(crate) fn pressure(&self, pen: bool, from: From, before: Option<f32>) -> f32 {
        match (pen, from) {
            (false, _) => 1.0,
            (true, From::Touch(Some(force))) => self.curve.at(force),
            // (a pen that says nothing is leaving the tablet: as it last was, and the brush ends
            // the stroke in its own way)
            (true, From::Touch(None) | From::Mouse) => before.unwrap_or(1.0),
        }
    }

    /// What the readout says at its top, the lines under it, and whether that is good news (none:
    /// neither: nothing heard yet, or the mouse after the pen was seen to work).
    pub(crate) fn says(&self) -> (&'static str, String, Option<bool>) {
        let ink = "If it was your pen: in Wacom Tablet Properties, turn on “Use Windows Ink”, then press again.";
        let span = self.range.map(|(least, most)| format!(" This press: {} to {}.", percent(least), percent(most))).unwrap_or_default();
        match (self.now, self.last) {
            (Some(_), _) => (SAYS_NOW, format!("Your pen's pressure reaches the brush.{span}"), Some(true)),
            (None, Heard::Pressure) => (SAYS_ARRIVING, format!("Your pen's pressure reaches the brush.{span}"), Some(true)),
            (None, Heard::Mouse) if self.received => {
                (SAYS_NONE, "It came in as a mouse. Pressure did arrive before, so the pen works: press with it to see it here.".to_string(), None)
            }
            (None, Heard::Mouse) => (SAYS_NONE, format!("It came in as a mouse. {ink}"), Some(false)),
            (None, Heard::Touch) => {
                (SAYS_NONE, format!("It came in as a touch that gives none (a finger, or a pen without pressure). {ink}"), Some(false))
            }
            (None, Heard::Nothing) => {
                (SAYS_WAITING, "Press the pen anywhere in this window. This says whether Graybox gets its pressure.".to_string(), None)
            }
        }
    }
}

fn percent(v: f32) -> String {
    format!("{:.0}%", (v * 100.0).clamp(0.0, 100.0))
}

/// Hears this frame's events, once a frame (whoever asks first: the canvas or the pill).
pub(crate) fn listen(app: &mut FigApp, ctx: &egui::Context) {
    let frame = ctx.cumulative_frame_nr();
    let pen = &mut app.paint.pen;
    if pen.frame == Some(frame) {
        return;
    }
    pen.frame = Some(frame);
    pen.events.clear();
    pen.speaking = None;
    pen.took_esc = false;
    ctx.input(|i| {
        for e in &i.events {
            pen.hear(e);
        }
    });
}

/// Closes the readout if it is open, for Esc; whether it was (or has just closed for this Esc).
pub(crate) fn close_if_open(app: &mut FigApp) -> bool {
    let took = std::mem::take(&mut app.paint.pen.took_esc);
    std::mem::take(&mut app.paint.pen.open) || took
}

/// The `paint.pen` request a command made.
pub(crate) fn request(app: &mut FigApp, data: &serde_json::Value) {
    if let Some(bend) = data.get("curve").and_then(serde_json::Value::as_f64) {
        app.paint.pen.curve = Curve::new(bend as f32);
    }
}

/// The readout's colour for good news, bad news and none yet.
fn light(t: &Tokens, good: Option<bool>) -> Color32 {
    match good {
        Some(true) => t.success,
        Some(false) => t.warning,
        None => t.text_tertiary,
    }
}

/// The pen's mark, drawn here: a pen leaning over a line that grows wider as it is pressed.
fn mark(painter: &egui::Painter, r: Rect, color: Color32) {
    let u = r.width().min(r.height()) / 16.0;
    let at = |x: f32, y: f32| pos2(r.center().x + (x - 8.0) * u, r.center().y + (y - 8.0) * u);
    let fill = |points: &[(f32, f32)]| {
        painter.add(egui::Shape::convex_polygon(points.iter().map(|(x, y)| at(*x, *y)).collect(), color, Stroke::NONE));
    };
    // the barrel, its tip, and the line under it
    fill(&[(10.6, 1.4), (13.6, 4.4), (7.6, 10.4), (4.6, 7.4)]);
    fill(&[(4.0, 8.2), (6.8, 11.0), (2.6, 12.4)]);
    fill(&[(4.4, 14.2), (13.8, 12.6), (13.8, 15.2)]);
}

/// The pen's button in the pill: its mark, and a light that says whether pressure is arriving.
/// A click opens the readout.
pub(crate) fn button(app: &mut FigApp, ui: &mut Ui, r: Rect, t: &Tokens) {
    listen(app, ui.ctx());
    let (says, _, _) = app.paint.pen.says();
    // (its light is lit once pressure has arrived: a mouse alone never makes it a warning)
    let good = app.paint.pen.received.then_some(true);
    let resp = ui.interact(r, ui.scope_id().with("paint_pen_button"), Sense::click()).on_hover_text(format!("{BUTTON}  ·  {says}"));
    crate::a11y::menu_button(&resp, BUTTON, app.paint.pen.open);
    if app.paint.pen.open || resp.hovered() {
        ui.painter().rect_filled(r.shrink(2.0), CornerRadius::same(6), t.hover);
    }
    mark(ui.painter(), Rect::from_center_size(r.center(), vec2(16.0, 16.0)), t.icon);
    let dot = pos2(r.max.x - 7.0, r.min.y + 7.0);
    ui.painter().circle_filled(dot, 4.0, t.panel);
    ui.painter().circle_filled(dot, 2.8, light(t, good));
    if resp.clicked() {
        app.paint.pen.open = !app.paint.pen.open;
        app.paint.picker.open = false;
        app.paint.steady.open = false;
    }
}

/// Where the readout is over the pill at `pill`: its right side on the pill's, clear of the
/// Pixel / Vector switch over the pill's middle.
fn place(canvas: Rect, pill: Rect) -> Rect {
    let size = vec2(WIDTH.min(canvas.width() - 16.0).max(200.0), HEIGHT);
    let left = (pill.max.x - size.x).min(canvas.max.x - 8.0 - size.x).max(canvas.min.x + 8.0);
    Rect::from_min_size(pos2(left, pill.min.y - 8.0 - size.y), size)
}

/// Where the curve's graph is in the readout at `rect`.
fn graph_in(rect: Rect) -> Rect {
    Rect::from_min_size(pos2(rect.min.x + PAD, rect.max.y - PAD - GRAPH), vec2(GRAPH, GRAPH))
}

/// Where the curve's graph is now (tests drag in it as a person would).
#[cfg(test)]
pub(crate) fn graph_at(app: &FigApp, pill: Rect) -> Rect {
    graph_in(place(app.canvas.rect, pill))
}

/// The readout, when it is open: over the pill at `pill`. It stays open while the canvas is
/// painted on, so the pressure can be watched as a stroke is drawn.
pub(crate) fn show(app: &mut FigApp, ui: &mut Ui, pill: Rect) {
    // (the brush list opens over the same place)
    if !app.paint.pen.open || app.paint.picker.open {
        return;
    }
    let ctx = ui.ctx().clone();
    listen(app, &ctx);
    let t = Tokens::get(&ctx);
    let rect = place(app.canvas.rect, pill);
    let graph = graph_in(rect);
    let (says, more, good) = app.paint.pen.says();
    let (now, range, curve) = (app.paint.pen.now, app.paint.pen.range, app.paint.pen.curve);
    let mut set = None;
    let mut close = false;
    egui::Area::new(Id::unique("paint_pen_readout")).order(egui::Order::Foreground).fixed_pos(rect.min).show(&ctx, |ui| {
        let frame = egui::Frame::NONE
            .fill(t.panel)
            .stroke(Stroke::new(1.0, t.border))
            .corner_radius(CornerRadius::same(10))
            .shadow(egui::epaint::Shadow { offset: [0, 2], blur: 12, spread: 0, color: t.shadow });
        frame.show(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(rect.size(), Sense::hover());
            // It takes the press over the canvas (a stroke would start under it): the pen pressed
            // here is read all the same.
            let whole = ui.interact(rect, ui.scope_id().with("paint_pen_readout_bg"), Sense::CLICK | Sense::DRAG);
            crate::a11y::status(&whole, says, &more);
            let inner = rect.shrink(PAD);
            let painter = ui.painter().clone();

            // What is arriving, said plainly, with the pressure now.
            let top = inner.min.y + 9.0;
            painter.circle_filled(pos2(inner.min.x + 5.0, top), 5.0, light(&t, good));
            painter.text(pos2(inner.min.x + 18.0, top), Align2::LEFT_CENTER, says, crate::theme::semibold(12.5), t.text);
            if let Some(p) = now {
                painter.text(pos2(inner.max.x - 22.0, top), Align2::RIGHT_CENTER, percent(p), crate::theme::semibold(12.5), t.text);
            }
            let x = Rect::from_center_size(pos2(inner.max.x - 8.0, top), vec2(18.0, 18.0));
            let shut = ui.interact(x, ui.scope_id().with("paint_pen_close"), Sense::click()).on_hover_text("Close");
            crate::a11y::named_button(&shut, "Close the pen readout");
            if shut.hovered() {
                painter.rect_filled(x, CornerRadius::same(4), t.hover);
            }
            crate::icons::paint(&painter, x.shrink(4.0), crate::icons::Icon::Close, t.icon_secondary);
            close = shut.clicked();
            let lines = painter.layout(more, crate::theme::regular(11.5), t.text_secondary, inner.width());
            painter.galley(pos2(inner.min.x, inner.min.y + 46.0), lines, t.text_secondary);

            // The pressure now, as a bar: the tablet's own, and between its marks what this
            // press has had.
            let bar = Rect::from_min_size(pos2(inner.min.x, inner.min.y + 28.0), vec2(inner.width(), 8.0));
            painter.rect_filled(bar, CornerRadius::same(4), t.field);
            if let Some(p) = now {
                let filled = Rect::from_min_size(bar.min, vec2((bar.width() * p).max(8.0), bar.height()));
                painter.rect_filled(filled, CornerRadius::same(4), t.success);
            }
            if let Some((least, most)) = range {
                for v in [least, most] {
                    let at = bar.min.x + bar.width() * v;
                    painter.line_segment([pos2(at, bar.min.y - 3.0), pos2(at, bar.max.y + 3.0)], Stroke::new(1.5, t.text_secondary));
                }
            }

            // The pressure curve: across, the tablet's pressure; up, what the brush is given.
            let head = pos2(inner.min.x, graph.min.y - 14.0);
            painter.text(head, Align2::LEFT_CENTER, "Pressure curve", crate::theme::semibold(11.5), t.text);
            painter.rect_filled(graph, CornerRadius::same(6), t.field);
            let point = |x: f32, y: f32| pos2(graph.min.x + x * graph.width(), graph.max.y - y * graph.height());
            painter.line_segment([point(0.0, 0.0), point(1.0, 1.0)], Stroke::new(1.0, t.border));
            // (more of its points near no pressure, where a soft curve rises fastest)
            let steps = 48;
            let line: Vec<egui::Pos2> = (0..=steps).map(|i| (i as f32 / steps as f32).powi(2)).map(|x| point(x, curve.at(x))).collect();
            painter.add(egui::Shape::line(line, Stroke::new(1.5, t.text)));
            let resp = ui.interact(graph, ui.scope_id().with("paint_pen_curve"), Sense::click_and_drag()).on_hover_text("Drag up or down");
            crate::a11y::named_button(&resp, "Pressure curve");
            if resp.double_clicked() {
                set = Some(Curve::LINEAR);
            } else if (resp.dragged() || resp.clicked())
                && let Some(p) = resp.interact_pointer_pos()
            {
                let out = ((graph.max.y - p.y) / graph.height()).clamp(0.0, 1.0);
                set = Some(Curve::through_half(out));
            }
            let handle = point(0.5, curve.at_half());
            painter.circle_filled(handle, 5.0, t.panel);
            painter.circle_stroke(handle, 5.0, Stroke::new(1.5, t.text));
            if let Some(p) = now {
                painter.circle_filled(point(p, curve.at(p)), 3.5, t.success);
            }

            // What the curve does, beside it, and the way back.
            let side = Rect::from_min_max(pos2(graph.max.x + PAD, graph.min.y), pos2(inner.max.x, graph.max.y));
            let feel = if curve.is_linear() {
                "As the tablet gives it."
            } else if curve.bend() < 1.0 {
                "Softer: a light hand already paints strongly."
            } else {
                "Firmer: press harder for the same line."
            };
            let how = format!("{feel}\n\nDrag the dot up or down.");
            let notes = painter.layout(how, crate::theme::regular(11.5), t.text_secondary, side.width());
            painter.galley(side.min, notes, t.text_secondary);
            if !curve.is_linear() {
                let r = Rect::from_min_size(pos2(side.min.x, side.max.y - 24.0), vec2(56.0, 24.0));
                let back = ui.interact(r, ui.scope_id().with("paint_pen_reset"), Sense::click()).on_hover_text("The tablet's own pressure");
                crate::a11y::named_button(&back, RESET);
                painter.rect_filled(r, CornerRadius::same(5), if back.hovered() { t.hover } else { t.field });
                painter.text(r.center(), Align2::CENTER_CENTER, RESET, crate::theme::regular(11.5), t.text);
                if back.clicked() {
                    set = Some(Curve::LINEAR);
                }
            }
        });
    });
    if let Some(curve) = set {
        app.paint.pen.curve = curve;
    }
    // (the keys reach Paint mode after the pill is drawn, unless a field has the keyboard)
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    app.paint.pen.took_esc = esc;
    if esc || close {
        app.paint.pen.open = false;
    }
    // (the pressure now is drawn each frame while the pen is down)
    if now.is_some() {
        ctx.request_repaint();
    }
}

/// A pen or finger touch asked for through the control channel's `ui.input`:
/// `{touch: [x, y], phase: start | move | end | cancel, force?: 0–1}`. It becomes the touch and
/// the pointer events a window makes of it (as a tablet's pen arrives), in that order. Whether `e`
/// was one.
pub(crate) fn control_touch(e: &serde_json::Value, events: &mut Vec<Event>) -> Result<bool, String> {
    let Some(at) = e.get("touch") else { return Ok(false) };
    let number = |i: usize| at.as_array().and_then(|a| a.get(i)).and_then(serde_json::Value::as_f64).map(|v| v as f32);
    let pos = number(0).zip(number(1)).map(|(x, y)| pos2(x, y)).filter(|p| p.is_finite()).ok_or("`touch` must be [x, y]")?;
    let phase = match e.get("phase").and_then(serde_json::Value::as_str) {
        Some("start") => TouchPhase::Start,
        Some("move") | None => TouchPhase::Move,
        Some("end") => TouchPhase::End,
        Some("cancel") => TouchPhase::Cancel,
        Some(other) => return Err(format!("unknown touch phase `{other}` (start, move, end or cancel)")),
    };
    let force = e.get("force").and_then(serde_json::Value::as_f64).filter(|f| f.is_finite()).map(|f| f.clamp(0.0, 1.0) as f32);
    events.push(Event::Touch { device_id: egui::TouchDeviceId(0), id: egui::TouchId(1), phase, pos, force });
    let button = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    match phase {
        TouchPhase::Start => events.extend([Event::PointerMoved(pos), button(true)]),
        TouchPhase::Move => events.push(Event::PointerMoved(pos)),
        TouchPhase::End => events.extend([button(false), Event::PointerGone]),
        TouchPhase::Cancel => events.push(Event::PointerGone),
    }
    Ok(true)
}
