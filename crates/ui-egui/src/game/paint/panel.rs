//! Paint mode's pill (the bottom toolbar while it is on) and the Painting section of the Design
//! panel for one selected paint layer: Paint, its size in pixels and how large it is on the page.

use egui::{Align2, CornerRadius, Id, Rect, Sense, Ui, pos2, vec2};
use figcraft_doc::{Document, NodeId};
use figcraft_paint::PaintLayer;
use serde_json::json;

use super::{MAX_BRUSH, Mode, enter, leave, settle};
use crate::FigApp;
use crate::icons::Icon;
use crate::theme::Tokens;
use crate::toolbar::{DIVIDER, DONE_W, GAP, PAD, TOOL_CELL, divider, done_button, pill, pretty_shortcut, tool_cell};
use crate::widgets::{self, Lead};

/// The sizes a new painting is offered at: what the button says, its tip, width and height.
pub(crate) const PRESETS: [(&str, &str, u32, u32); 4] = [
    ("1024", "Square, 1024 × 1024 pixels", 1024, 1024),
    ("2048", "Square, 2048 × 2048 pixels", 2048, 2048),
    ("1080p", "A screen, 1920 × 1080 pixels", 1920, 1080),
    ("4K", "A large screen, 3840 × 2160 pixels", 3840, 2160),
];
const PRESET_W: f32 = 46.0;
const FIELD_W: f32 = 64.0;

/// Draws the Painting section when exactly one paint layer is selected. Returns whether it drew.
pub(crate) fn section(app: &mut FigApp, ui: &mut Ui, doc: &Document, sel: &[NodeId]) -> bool {
    let [id] = sel else { return false };
    let Some(n) = doc.node(*id) else { return false };
    let t = Tokens::get(ui.ctx());
    // An instance shows its main component's painting: it is painted there.
    if matches!(n.kind, figcraft_doc::NodeKind::Instance { .. }) {
        if figcraft_render::paint_layer::source(doc, n).is_some_and(|m| m.id != *id) {
            widgets::section_header(ui, "Painting", &[], false);
            widgets::note(ui, "From its main component: paint the main to change it", t.text_secondary);
            return true;
        }
        return false;
    }
    let Some(paint) = PaintLayer::load(&n.plugin_data) else { return false };
    let editing = app.paint.mode == Mode::Edit(*id);
    let closed = app.paint.panel_closed;
    let fold = if closed { (Icon::ChevronRight, "Show the Painting settings") } else { (Icon::Chevron, "Hide the Painting settings") };
    let mut buttons = vec![fold];
    if !editing {
        buttons.push((Icon::Pencil, "Paint (double-click)"));
    }
    match widgets::section_header_resp(ui, "Painting", &buttons, false) {
        (Some(0), _) => app.paint.panel_closed = !closed,
        (Some(_), _) => enter(app, *id),
        (None, resp) if resp.clicked() => app.paint.panel_closed = !closed,
        _ => {}
    }
    if closed {
        return true;
    }
    let col = widgets::col_width(ui.available_width());
    crate::right::row(ui, 32.0, |ui| {
        let shown = Some(paint.scale() * 100.0);
        let edit = widgets::number_field(ui, Id::unique(("graybox_paint_scale", id.0)), Lead::Text("Scale"), shown, "%", col, 1.0);
        if let Some(widgets::FieldEdit::Set(v) | widgets::FieldEdit::Scrub(v, true)) = edit {
            app.run("paint.scale", json!({"id": id.0, "scale": v / 100.0}));
        }
    });
    widgets::note(ui, &format!("{} × {} pixels", paint.width, paint.height), t.text_secondary);
    widgets::note(
        ui,
        "Resizing the layer adds or crops canvas. Scale makes the whole painting larger or smaller and keeps every pixel.",
        t.text_tertiary,
    );
    true
}

/// Paint mode's pill, when it is on. True when it drew (the app's own pill is then not shown).
pub(crate) fn toolbar(app: &mut FigApp, ui: &mut Ui) -> bool {
    settle(app);
    match app.paint.mode {
        Mode::Off => false,
        Mode::New => {
            new_pill(app, ui);
            true
        }
        Mode::Edit(id) => {
            edit_pill(app, ui, id);
            true
        }
    }
}

/// A number in the pill, dragged or typed.
fn field(ui: &mut Ui, x: f32, cy: f32, value: &mut f64, range: std::ops::RangeInclusive<f64>, prefix: &str, tip: &str) {
    let r = Rect::from_min_size(pos2(x, cy - 12.0), vec2(FIELD_W, 24.0));
    ui.put(r, egui::DragValue::new(value).range(range).prefix(format!("{prefix} ")).speed(0.5).max_decimals(0)).on_hover_text(tip);
}

fn edit_pill(app: &mut FigApp, ui: &mut Ui, id: NodeId) {
    let t = Tokens::get(ui.ctx());
    let size = super::layer_of(app, id).map(|l| format!("{} × {} px", l.width, l.height)).unwrap_or_default();
    let galley = ui.painter().layout_no_wrap(size, crate::theme::regular(11.5), t.text_secondary);
    let width =
        PAD * 2.0 + 2.0 * TOOL_CELL + GAP * 2.0 + DIVIDER + GAP + FIELD_W + GAP + DIVIDER + GAP + galley.size().x + GAP + DIVIDER + GAP + DONE_W;
    let rect = pill(ui, &mut app.ui.nav, app.canvas.rect, width, &t);
    let cy = rect.center().y;
    let mut x = rect.min.x + PAD;
    for (eraser, icon, label, key) in [(false, Icon::Pencil, "Brush", "B"), (true, Icon::Eraser, "Eraser", "E")] {
        let r = Rect::from_center_size(pos2(x + TOOL_CELL / 2.0, cy), vec2(TOOL_CELL, TOOL_CELL));
        let tip = format!("{label}  {}", pretty_shortcut(key));
        if tool_cell(ui, &t, r, ("paint_tool", label), icon, app.paint.eraser == eraser, &tip).clicked() {
            app.paint.eraser = eraser;
        }
        x += TOOL_CELL + GAP;
    }
    divider(ui, &t, x, cy);
    x += DIVIDER + GAP;
    let mut brush = f64::from(app.paint.size);
    field(ui, x, cy, &mut brush, 1.0..=f64::from(MAX_BRUSH), "Size", "Brush size, in the painting's pixels  ·  [ and ]");
    app.paint.size = brush as f32;
    x += FIELD_W + GAP;
    divider(ui, &t, x, cy);
    x += DIVIDER + GAP;
    let w = galley.size().x;
    ui.painter().galley(pos2(x, cy - galley.size().y / 2.0), galley, t.text_secondary);
    x += w + GAP;
    if done_button(ui, &t, x, cy, &format!("Done  {}", pretty_shortcut("Esc"))) {
        leave(app);
    }
}

/// The pill with no painting yet: how to make one, the sizes offered and the size itself.
fn new_pill(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let hint = "Click or drag on the canvas for a painting, or";
    let galley = ui.painter().layout_no_wrap(hint.to_string(), crate::theme::regular(12.0), t.text_secondary);
    let create_w = 64.0;
    let presets_w = PRESETS.len() as f32 * (PRESET_W + 4.0) - 4.0;
    let fields_w = 2.0 * FIELD_W + 14.0;
    let width = PAD * 2.0
        + galley.size().x
        + GAP
        + create_w
        + GAP
        + DIVIDER
        + GAP
        + presets_w
        + GAP
        + DIVIDER
        + GAP
        + fields_w
        + GAP
        + DIVIDER
        + GAP
        + DONE_W;
    let rect = pill(ui, &mut app.ui.nav, app.canvas.rect, width, &t);
    let cy = rect.center().y;
    let mut x = rect.min.x + PAD;
    let w = galley.size().x;
    ui.painter().galley(pos2(x, cy - galley.size().y / 2.0), galley, t.text_secondary);
    x += w + GAP;
    let create = Rect::from_min_size(pos2(x, cy - 14.0), vec2(create_w, 28.0));
    let resp = ui
        .interact(create, ui.scope_id().with("paint_new_create"), Sense::click())
        .on_hover_text("A painting of this size in the middle of the view");
    ui.painter().rect_filled(create, CornerRadius::same(6), if resp.hovered() { t.hover } else { t.field });
    ui.painter().text(create.center(), Align2::CENTER_CENTER, "Create", crate::theme::semibold(11.5), t.text);
    if resp.clicked() {
        create_in_view(app);
        return;
    }
    x += create_w + GAP;
    divider(ui, &t, x, cy);
    x += DIVIDER + GAP;
    for (label, tip, pw, ph) in PRESETS {
        let r = Rect::from_min_size(pos2(x, cy - 12.0), vec2(PRESET_W, 24.0));
        let resp = ui.interact(r, ui.scope_id().with(("paint_preset", label)), Sense::click()).on_hover_text(tip);
        let on = app.paint.new_size == [pw, ph];
        let fill = if on {
            crate::theme::canvas_accent(ui.ctx()).gamma_multiply(0.22)
        } else if resp.hovered() {
            t.hover
        } else {
            t.field
        };
        ui.painter().rect_filled(r, CornerRadius::same(5), fill);
        ui.painter().text(r.center(), Align2::CENTER_CENTER, label, crate::theme::regular(11.5), t.text);
        if resp.clicked() {
            app.paint.new_size = [pw, ph];
        }
        x += PRESET_W + 4.0;
    }
    x += GAP - 4.0;
    divider(ui, &t, x, cy);
    x += DIVIDER + GAP;
    let most = f64::from(figcraft_paint::raster::MAX_SIDE);
    for (i, (prefix, tip)) in [("W", "Width, in pixels"), ("H", "Height, in pixels")].into_iter().enumerate() {
        if i > 0 {
            ui.painter().text(pos2(x + 7.0, cy), Align2::CENTER_CENTER, "×", crate::theme::regular(11.0), t.text_tertiary);
            x += 14.0;
        }
        let mut v = f64::from(app.paint.new_size[i]);
        field(ui, x, cy, &mut v, 1.0..=most, prefix, tip);
        app.paint.new_size[i] = v.round().clamp(1.0, most) as u32;
        x += FIELD_W;
    }
    x += GAP;
    if done_button(ui, &t, x, cy, &format!("Done  {}", pretty_shortcut("Esc"))) {
        leave(app);
    }
}

/// A painting of the New painting size in the middle of the view, opened at once.
pub(crate) fn create_in_view(app: &mut FigApp) {
    let [w, h] = app.paint.new_size.map(f64::from);
    let c = app.canvas.rect.center();
    let mid = app.to_page(c);
    super::input::create(app, mid.x - w / 2.0, mid.y - h / 2.0, w, h);
}
