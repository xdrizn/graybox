//! Paint mode's Resolution (G18.11): how finely a painting is painted, its pixels for each page
//! unit. A tag over the Pixel / Vector switch says it ("Resolution 2×  240 × 80 px") and opens a
//! small panel: 1×, 2×, 4×, 8× and a number of one's own. With a painting open it changes that
//! painting, which stays where it is and as large as it is (`paint.resolution`); with none yet it
//! is what the paintings to come get (Auto: enough for the zoom they are made at). The Design
//! panel's Painting section has the same choice for the selected painting.
//!
//! The brush's Size is its width on the page, not in the painting's pixels ([`brush_pixels`]): a
//! brush is as wide on the page whatever the resolution of what it paints.

use std::sync::Arc;

use egui::{Align2, Color32, CornerRadius, Id, Rect, Sense, Stroke, Ui, pos2, vec2};
use figcraft_doc::NodeId;
use figcraft_engine::cmd::paint_layer::resolution::{STEPS, fitting, most, of, said, sized};
use figcraft_paint::PaintLayer;
use serde_json::{Value, json};

use super::{Mode, layer_of};
use crate::FigApp;
use crate::theme::Tokens;

/// What the tag and the Design panel's row go by.
pub(crate) const BUTTON: &str = "Resolution";
const TAG_H: f32 = 26.0;
const WIDTH: f32 = 324.0;
const PAD: f32 = 12.0;
const CHIP_H: f32 = 26.0;
const FIELD_W: f32 = 62.0;
/// The resolutions a number of one's own may be for the paintings to come.
const LEAST: f64 = 0.25;
const MOST: f64 = 16.0;

const TIP: &str =
    "How finely this painting is painted: its pixels for each page unit. More stays sharp when you zoom in, play at a larger size or export at 2×.";
const TIP_NEW: &str = "How finely new paintings are painted: their pixels for each page unit.";

#[derive(Default)]
pub(crate) struct State {
    /// The resolution a new painting gets, dragged on the page or made inside a layer. None: Auto,
    /// enough for the zoom it is made at ([`fitting`]).
    pub(crate) fresh: Option<f64>,
    pub(crate) open: bool,
    /// The number being dragged or typed in the panel, until it is let go.
    typed: Option<f64>,
    took_esc: bool,
}

impl State {
    /// What the preferences keep: the resolution of the paintings to come.
    pub(crate) fn kept(&self) -> Value {
        json!({"new": self.fresh})
    }

    /// Takes what the preferences hold.
    pub(crate) fn take(&mut self, v: &Value) {
        self.fresh = v.get("new").and_then(Value::as_f64).filter(|d| d.is_finite() && (LEAST..=MOST).contains(d));
    }
}

/// The brush's width in the pixels of a painting whose pixel takes `scale` page units, for a Size
/// of `size`: Size is the brush's width on the page (what it spans at 100 %), so a brush is as
/// wide on the page at any resolution.
pub(crate) fn brush_pixels(size: f32, scale: f64) -> f32 {
    let px = if scale.is_finite() && scale > 0.0 { f64::from(size) / scale } else { f64::from(size) };
    (px as f32).clamp(1.0, figcraft_paint::stroke::MAX_SIZE)
}

/// The width in layer `id`'s pixels of the brush in hand (nothing with a tool that has no brush).
pub(crate) fn brush_in(app: &FigApp, id: NodeId) -> f32 {
    let scale = layer_of(app, id).map_or(1.0, |l| l.scale());
    app.paint.tip().map_or(0.0, |t| brush_pixels(t.size, scale))
}

/// The resolution a new painting `width` × `height` page units gets now: the one chosen, as far
/// as a painting that large can have it; with Auto, enough for the zoom the page is shown at.
pub(crate) fn fresh_for(app: &FigApp, width: f64, height: f64) -> f64 {
    let zoom = app.session.ds().map(|ds| ds.view.zoom).unwrap_or(1.0);
    match app.paint.resolution.fresh {
        Some(d) if sized(width, height, d).is_some() => d,
        Some(d) => d.min(most(width, height)),
        None => fitting(zoom, width, height),
    }
}

/// Makes painting `id` have `density` pixels a page unit. The painting Paint mode made as it was
/// entered, still as it was made, is made again at that resolution: the same one undo step, and
/// left without a stroke it is still taken away.
pub(crate) fn set(app: &mut FigApp, id: NodeId, density: f64) {
    let untouched = app.paint.born.is_some_and(|(born, at)| born == id && app.session.ds().is_ok_and(|ds| Arc::as_ptr(&ds.doc) as usize == at));
    let holder = app.paint.inside_of.filter(|(painting, _)| *painting == id).map(|(_, of)| of);
    let fits = app.session.doc().ok().and_then(|d| d.node(id)).is_some_and(|n| sized(n.width, n.height, density).is_some());
    let (true, true, Some(holder)) = (untouched, fits, holder) else {
        app.run("paint.resolution", json!({"id": id.0, "density": density}));
        return;
    };
    // (closing takes the untouched painting away: the step that made it is undone)
    super::close(app);
    let made = app.run("paint.inside", json!({"id": holder.0, "density": density}));
    match made.as_ref().and_then(|m| Some((figcraft_engine::params::id_of(m.get("id")?)?, m.get("made").and_then(Value::as_bool).unwrap_or(false)))) {
        Some((new, made)) => {
            super::enter(app, new);
            if app.paint.mode == Mode::Edit(new) {
                if made {
                    super::layers::born(app, new);
                }
                app.paint.inside_of = Some((new, holder));
            }
        }
        None => {
            app.run("select.set", json!({"ids": [holder.0]}));
            super::enter_new(app);
        }
    }
}

/// What the tag and its panel are about now.
#[derive(Clone, Copy)]
enum About {
    /// The open painting: its pixels a page unit, its pixels, its box on the page, and the
    /// resolution it had before it was made too large for it (G20.1).
    Open { id: NodeId, density: f64, pixels: (u32, u32), page: (f64, f64), lowered_from: Option<f64> },
    /// The paintings to come: the resolution chosen for them (none: Auto), and what Auto gives now.
    Fresh { chosen: Option<f64>, auto: f64 },
}

fn about(app: &FigApp) -> Option<About> {
    match app.paint.mode {
        Mode::Edit(id) => {
            let paint = layer_of(app, id)?;
            let n = app.session.doc().ok()?.node(id)?;
            let density = of(&paint);
            let wanted = figcraft_engine::cmd::paint_layer::stretch::wanted(n, &paint);
            let lowered_from = (wanted > density * (1.0 + 1e-9)).then_some(wanted);
            Some(About::Open { id, density, pixels: (paint.width, paint.height), page: (n.width, n.height), lowered_from })
        }
        Mode::New => {
            let zoom = app.session.ds().map(|ds| ds.view.zoom).unwrap_or(1.0);
            Some(About::Fresh { chosen: app.paint.resolution.fresh, auto: fitting(zoom, 1.0, 1.0) })
        }
        Mode::Off => None,
    }
}

/// One of the choices: what it says, the resolution it gives (none: Auto), whether it is the one
/// in use, and why it is not offered (when it isn't).
struct Choice {
    label: String,
    density: Option<f64>,
    on: bool,
    tip: String,
    refused: bool,
}

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1.0)
}

/// The steps a painting `page` large on the page is offered, `density` the one it has.
fn steps_of(page: (f64, f64), density: f64) -> Vec<Choice> {
    STEPS
        .iter()
        .map(|&d| {
            let size = sized(page.0, page.1, d);
            let tip = match size {
                Some((w, h)) => format!("{w} × {h} px"),
                None => format!(
                    "Not for this painting: it would be {:.0} × {:.0} px, and a painting is at most {} px a side",
                    page.0 * d,
                    page.1 * d,
                    figcraft_paint::raster::MAX_SIDE
                ),
            };
            Choice { label: said(d), density: Some(d), on: same(d, density), tip, refused: size.is_none() }
        })
        .collect()
}

fn choices(about: About) -> Vec<Choice> {
    match about {
        About::Open { density, page, .. } => steps_of(page, density),
        About::Fresh { chosen, auto } => {
            let auto_tip = format!("Enough pixels for the zoom you paint at, never under 2× ({} now)", said(auto));
            let first = Choice { label: "Auto".into(), density: None, on: chosen.is_none(), tip: auto_tip, refused: false };
            let step = |&d: &f64| Choice {
                label: said(d),
                density: Some(d),
                on: chosen.is_some_and(|c| same(c, d)),
                tip: format!("{d:.0} pixels for each page unit"),
                refused: false,
            };
            std::iter::once(first).chain(STEPS.iter().map(step)).collect()
        }
    }
}

/// The row of `choices` in `row`; the one clicked.
fn chips(ui: &mut Ui, t: &Tokens, row: Rect, choices: &[Choice], scope: &str) -> Option<Option<f64>> {
    let painter = ui.painter().clone();
    painter.rect_filled(row, CornerRadius::same(6), t.field);
    let w = row.width() / choices.len().max(1) as f32;
    let mut picked = None;
    for (i, c) in choices.iter().enumerate() {
        let r = Rect::from_min_size(pos2(row.min.x + i as f32 * w, row.min.y), vec2(w, row.height()));
        let resp = ui.interact(r, ui.scope_id().with((scope, i)), Sense::click()).on_hover_text(&c.tip);
        crate::a11y::toggle(&resp, &format!("{BUTTON}: {}", c.label), c.on);
        if c.on {
            painter.rect_filled(r.shrink(2.0), CornerRadius::same(4), t.panel);
            painter.rect_stroke(r.shrink(2.0), CornerRadius::same(4), Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
        } else if resp.hovered() && !c.refused {
            painter.rect_filled(r.shrink(2.0), CornerRadius::same(4), t.hover);
        }
        let (font, color) = match (c.on, c.refused) {
            (true, _) => (crate::theme::semibold(11.5), t.text),
            (false, true) => (crate::theme::regular(11.5), t.text_tertiary.gamma_multiply(0.6)),
            (false, false) => (crate::theme::regular(11.5), t.text_secondary),
        };
        painter.text(r.center(), Align2::CENTER_CENTER, &c.label, font, color);
        if resp.clicked() && !c.refused && !c.on {
            picked = Some(c.density);
        }
    }
    picked
}

/// Acts on a choice made for `about`.
fn choose(app: &mut FigApp, about: About, density: Option<f64>) {
    match (about, density) {
        (About::Open { id, .. }, Some(d)) => set(app, id, d),
        (About::Open { .. }, None) => {}
        (About::Fresh { .. }, d) => app.paint.resolution.fresh = d,
    }
}

/// The tag's mark, drawn here: a square of four pixels, one of them cut into four finer ones.
fn mark(painter: &egui::Painter, r: Rect, color: Color32) {
    let pen = Stroke::new(1.2, color);
    painter.rect_stroke(r, CornerRadius::same(2), pen, egui::StrokeKind::Inside);
    let c = r.center();
    painter.line_segment([pos2(c.x, r.min.y), pos2(c.x, r.max.y)], pen);
    painter.line_segment([pos2(r.min.x, c.y), pos2(r.max.x, c.y)], pen);
    let fine = Stroke::new(1.0, color.gamma_multiply(0.7));
    let q = pos2((c.x + r.max.x) / 2.0, (c.y + r.max.y) / 2.0);
    painter.line_segment([pos2(q.x, c.y), pos2(q.x, r.max.y)], fine);
    painter.line_segment([pos2(c.x, q.y), pos2(r.max.x, q.y)], fine);
}

/// What the tag says: its name with the resolution, then what that comes to.
fn tag_text(about: About) -> (String, String) {
    match about {
        About::Open { density, pixels, lowered_from: Some(was), .. } => (
            format!("{BUTTON} {}", said(density)),
            format!("{} × {} px, lowered from {} (at most {} px a side)", pixels.0, pixels.1, said(was), figcraft_paint::raster::MAX_SIDE),
        ),
        About::Open { density, pixels, .. } => (format!("{BUTTON} {}", said(density)), format!("{} × {} px", pixels.0, pixels.1)),
        About::Fresh { chosen: Some(d), .. } => (format!("{BUTTON} {}", said(d)), "new paintings".into()),
        About::Fresh { chosen: None, auto } => (format!("{BUTTON} Auto"), format!("{} at this zoom", said(auto))),
    }
}

/// What the tag says now (tests read it).
#[cfg(test)]
pub(crate) fn tag_now(app: &FigApp) -> Option<(String, String)> {
    about(app).map(tag_text)
}

/// Where the tag is for texts `lead_w` and `rest_w` wide: over the switch at `switch`, within
/// `canvas`.
fn tag_cell(switch: Rect, canvas: Rect, lead_w: f32, rest_w: f32) -> Rect {
    let w = 8.0 + 14.0 + 6.0 + lead_w + 8.0 + rest_w + 10.0;
    let cx = switch.center().x.min(canvas.max.x - 8.0 - w / 2.0).max(canvas.min.x + 8.0 + w / 2.0);
    Rect::from_center_size(pos2(cx, switch.min.y - 6.0 - TAG_H / 2.0), vec2(w, TAG_H))
}

/// Where the tag, the panel's choices and its number were last drawn (tests click as a person
/// would).
#[cfg(test)]
pub(crate) fn drawn(ctx: &egui::Context) -> Option<(Rect, Vec<Rect>, Rect)> {
    ctx.data(|d| d.get_temp::<(Rect, Vec<Rect>, Rect)>(Id::unique("graybox_paint_resolution_drawn")))
}

/// Closes the panel if it is open, for Esc; whether it was (or has just closed for this Esc).
pub(crate) fn close_if_open(app: &mut FigApp) -> bool {
    let took = std::mem::take(&mut app.paint.resolution.took_esc);
    std::mem::take(&mut app.paint.resolution.open) || took
}

/// The tag over the Pixel / Vector switch at `switch`, and its panel when it is open.
pub(super) fn tag(app: &mut FigApp, ui: &mut Ui, switch: Rect) {
    app.paint.resolution.took_esc = false;
    let Some(about) = about(app) else {
        app.paint.resolution.open = false;
        return;
    };
    let t = Tokens::get(ui.ctx());
    let (lead, rest) = tag_text(about);
    let lead = ui.painter().layout_no_wrap(lead, crate::theme::regular(11.5), t.text);
    let rest = ui.painter().layout_no_wrap(rest, crate::theme::regular(11.5), t.text_secondary);
    let r = tag_cell(switch, app.canvas.rect, lead.size().x, rest.size().x);
    let tip = if matches!(about, About::Open { .. }) { TIP } else { TIP_NEW };
    // It takes the press over the canvas, as the chips do (a stroke would start under it).
    let resp = super::panel::tip_over(ui.interact(r, ui.scope_id().with("paint_resolution_tag"), Sense::CLICK | Sense::DRAG), tip);
    crate::a11y::menu_button(&resp, BUTTON, app.paint.resolution.open);
    let painter = ui.painter().clone();
    painter.rect_filled(r.expand(2.0).translate(vec2(0.0, 1.0)), CornerRadius::same(11), Color32::from_black_alpha(18));
    painter.rect_filled(r, CornerRadius::same(9), t.panel);
    painter.rect_stroke(r, CornerRadius::same(9), Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
    if app.paint.resolution.open || resp.hovered() {
        painter.rect_filled(r.shrink(3.0), CornerRadius::same(6), t.hover);
    }
    mark(&painter, Rect::from_center_size(pos2(r.min.x + 8.0 + 7.0, r.center().y), vec2(12.0, 12.0)), t.icon);
    let x = r.min.x + 8.0 + 14.0 + 6.0;
    let (lead_w, lead_h, rest_h) = (lead.size().x, lead.size().y, rest.size().y);
    painter.galley(pos2(x, r.center().y - lead_h / 2.0), lead, t.text);
    painter.galley(pos2(x + lead_w + 8.0, r.center().y - rest_h / 2.0), rest, t.text_secondary);
    if resp.clicked() {
        app.paint.resolution.open = !app.paint.resolution.open;
        app.paint.resolution.typed = None;
        app.paint.picker.open = false;
        app.paint.pen.open = false;
        app.paint.steady.open = false;
    }
    // (the brush list, the pen's readout and the smoothing settings open over the same place)
    if app.paint.picker.open || app.paint.pen.open || app.paint.steady.open {
        app.paint.resolution.open = false;
    }
    show(app, ui, r, about, &t);
}

/// The panel, when it is open: the choices, a number of one's own and what they come to.
fn show(app: &mut FigApp, ui: &mut Ui, tag: Rect, about: About, t: &Tokens) {
    if !app.paint.resolution.open {
        #[cfg(test)]
        ui.ctx().data_mut(|d| d.insert_temp(Id::unique("graybox_paint_resolution_drawn"), (tag, Vec::<Rect>::new(), Rect::NOTHING)));
        return;
    }
    let ctx = ui.ctx().clone();
    let all = choices(about);
    let refused: Vec<&str> = all.iter().filter(|c| c.refused).map(|c| c.label.as_str()).collect();
    let (now, note) = match about {
        About::Open { pixels, .. } => {
            let mut note = "The painting stays where it is and as large as it is; its paint is drawn once more on the new pixels. \
                            The brush stays as wide on the page."
                .to_string();
            if !refused.is_empty() {
                note.push_str(&format!(
                    "\n{} would pass {} px a side for a painting this large.",
                    refused.join(" and "),
                    figcraft_paint::raster::MAX_SIDE
                ));
            }
            (format!("{} × {} px", pixels.0, pixels.1), note)
        }
        About::Fresh { chosen, auto } => {
            let [w, h] = app.paint.new_size;
            let now = match chosen {
                None => format!("Auto: {} at this zoom", said(auto)),
                Some(d) => format!("{} pixels for each page unit", crate::widgets::fmt_num(d)),
            };
            let by_size = match chosen {
                None => format!("Create or a click makes {w} × {h} px, a pixel a page unit."),
                Some(d) => format!("Create or a click makes {w} × {h} px: {:.0} × {:.0} on the page.", f64::from(w) / d, f64::from(h) / d),
            };
            (now, format!("For a painting dragged on the page or made inside a layer. {by_size}"))
        }
    };
    let width = WIDTH.min(app.canvas.rect.width() - 16.0).max(220.0);
    let note = ui.painter().layout(note, crate::theme::regular(11.5), t.text_secondary, width - 2.0 * PAD);
    let height = PAD + 18.0 + 10.0 + CHIP_H + 10.0 + 16.0 + 6.0 + note.size().y + PAD;
    let left = (tag.center().x - width / 2.0).min(app.canvas.rect.max.x - 8.0 - width).max(app.canvas.rect.min.x + 8.0);
    let rect = Rect::from_min_size(pos2(left, tag.min.y - 8.0 - height), vec2(width, height));
    let inner = rect.shrink(PAD);
    let row = Rect::from_min_size(pos2(inner.min.x, inner.min.y + 28.0), vec2(inner.width() - FIELD_W - 8.0, CHIP_H));
    let field = Rect::from_min_size(pos2(row.max.x + 8.0, row.min.y + 1.0), vec2(FIELD_W, CHIP_H - 2.0));
    #[cfg(test)]
    {
        let w = row.width() / all.len().max(1) as f32;
        let cells = (0..all.len()).map(|i| Rect::from_min_size(pos2(row.min.x + i as f32 * w, row.min.y), vec2(w, row.height()))).collect::<Vec<_>>();
        ctx.data_mut(|d| d.insert_temp(Id::unique("graybox_paint_resolution_drawn"), (tag, cells, field)));
    }
    let mut picked = None;
    let mut close = false;
    let mut typed = app.paint.resolution.typed;
    let mut let_go = None;
    egui::Area::new(Id::unique("paint_resolution_panel")).order(egui::Order::Foreground).fixed_pos(rect.min).show(&ctx, |ui| {
        let frame = egui::Frame::NONE
            .fill(t.panel)
            .stroke(Stroke::new(1.0, t.border))
            .corner_radius(CornerRadius::same(10))
            .shadow(egui::epaint::Shadow { offset: [0, 2], blur: 12, spread: 0, color: t.shadow });
        frame.show(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(rect.size(), Sense::hover());
            // It takes the press over the canvas (a stroke would start under it).
            ui.interact(rect, ui.scope_id().with("paint_resolution_bg"), Sense::CLICK | Sense::DRAG);
            let painter = ui.painter().clone();
            painter.text(pos2(inner.min.x, inner.min.y + 9.0), Align2::LEFT_CENTER, BUTTON, crate::theme::semibold(12.5), t.text);
            let x = Rect::from_center_size(pos2(inner.max.x - 8.0, inner.min.y + 9.0), vec2(18.0, 18.0));
            let shut = ui.interact(x, ui.scope_id().with("paint_resolution_close"), Sense::click()).on_hover_text("Close");
            crate::a11y::named_button(&shut, "Close the resolution settings");
            if shut.hovered() {
                painter.rect_filled(x, CornerRadius::same(4), t.hover);
            }
            crate::icons::paint(&painter, x.shrink(4.0), crate::icons::Icon::Close, t.icon_secondary);
            close = shut.clicked();
            picked = chips(ui, t, row, &all, "paint_resolution_step");
            // A number of one's own: it is taken when the drag ends or the typing does.
            let (shown, least, most_of) = match about {
                About::Open { density, page, .. } => {
                    let across = page.0.max(page.1).max(1e-6);
                    let top = (f64::from(figcraft_paint::raster::MAX_SIDE) / across * 100.0).floor() / 100.0;
                    let top = top.clamp(1.0 / figcraft_paint::layer::MAX_SCALE, 1.0 / figcraft_paint::layer::MIN_SCALE);
                    (density, LEAST.min(top), top)
                }
                About::Fresh { chosen, auto } => (chosen.unwrap_or(auto), LEAST, MOST),
            };
            let mut v = typed.unwrap_or(shown);
            let drag = egui::DragValue::new(&mut v).range(least..=most_of).speed(0.02).max_decimals(2).suffix("×");
            let resp = ui.put(field, drag).on_hover_text("Any number of pixels for each page unit: drag, or click and type");
            crate::a11y::slider(&resp, "Resolution, pixels for each page unit", Some(v), least, most_of);
            if resp.changed() {
                typed = Some(v);
            }
            if typed.is_some() && !resp.dragged() && !resp.has_focus() {
                let_go = typed.take();
            }
            let top = row.max.y + 10.0;
            painter.text(pos2(inner.min.x, top + 8.0), Align2::LEFT_CENTER, &now, crate::theme::regular(11.5), t.text);
            painter.galley(pos2(inner.min.x, top + 16.0 + 6.0), note.clone(), t.text_secondary);
        });
    });
    app.paint.resolution.typed = typed;
    if let Some(d) = picked {
        app.paint.resolution.typed = None;
        choose(app, about, d);
    } else if let Some(d) = let_go {
        let is = match about {
            About::Open { density, .. } => Some(density),
            About::Fresh { chosen, .. } => chosen,
        };
        if is.is_none_or(|is| !same(is, d)) {
            choose(app, about, Some(d));
        }
    }
    // (the keys reach Paint mode after the pill is drawn, unless a field has the keyboard)
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    app.paint.resolution.took_esc = esc;
    if esc || close {
        app.paint.resolution.open = false;
        app.paint.resolution.typed = None;
    }
}

/// The Design panel's Painting section: the selected painting's resolution as a number, the steps
/// and the pixels it comes to.
pub(super) fn in_panel(app: &mut FigApp, ui: &mut Ui, id: NodeId, paint: &PaintLayer, page: (f64, f64), col: f32, t: &Tokens) {
    let density = of(paint);
    let all = steps_of(page, density);
    let mut picked = None;
    // (the word over the row, as the panel's other pairs have it: beside the number it was cut short)
    crate::widgets::sublabels(ui, BUTTON, None);
    crate::right::row(ui, 32.0, |ui| {
        let shown = Some((density * 100.0).round() / 100.0);
        let edit = crate::widgets::number_field(
            ui,
            Id::unique(("graybox_paint_resolution", id.0)),
            crate::widgets::Lead::Named(BUTTON),
            shown,
            "×",
            col,
            0.5,
        )
        .map(|e| match e {
            crate::widgets::FieldEdit::Set(v) => (v, true),
            crate::widgets::FieldEdit::Scrub(v, done) => (v, done),
        });
        // (a scrub is taken when it ends: the paint is drawn anew once, not at every step)
        if let Some((v, true)) = edit
            && v.is_finite()
            && v > 0.0
            && !same(v, density)
        {
            picked = Some(Some(v));
        }
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width().max(60.0), crate::widgets::FIELD_H), Sense::hover());
        if let Some(step) = chips(ui, t, row, &all, "paint_resolution_panel_step") {
            picked = Some(step);
        }
    });
    if let Some(Some(d)) = picked {
        set(app, id, d);
    }
}

/// Under the Export section's rows (G20.2): when the selection exports a painting at a smaller
/// scale than it is painted at, the scale that keeps every one of its pixels.
pub(crate) fn export_hint(ui: &mut Ui, doc: &figcraft_doc::Document, sel: &[NodeId], list: &[figcraft_doc::ExportSetting]) {
    let Some(d) = figcraft_engine::cmd::paint_layer::export::finest(doc, sel) else { return };
    let d = d.min(8.0);
    let smaller = list.iter().any(|e| e.format.is_raster() && matches!(e.size, figcraft_doc::ExportSize::Scale { value } if value + 1e-6 < d));
    if d <= 1.0 + 1e-9 || !smaller {
        return;
    }
    let t = Tokens::get(ui.ctx());
    let n = said(d);
    crate::widgets::note(ui, &format!("Painted at {n}: export at {}x to keep every pixel", n.trim_end_matches('×')), t.text_secondary);
}
