//! Paint mode's pill (the bottom toolbar while it is on): the tools, the colour, the options of
//! the tool in hand (its brush, size and opacity), the pen's button and Done, each in a place of
//! its own whatever the tool, so the pill never changes its width and the colour never moves; over
//! it the Pixel / Vector switch, which also sits over the app's own pill while the vector pencil
//! is in hand. And the Painting section of the Design panel for
//! one selected paint layer: Paint, its size in pixels and how large it is on the page.

use egui::{Align2, Color32, CornerRadius, Id, Rect, Sense, Stroke, Ui, pos2, vec2};
use figcraft_doc::{Document, NodeId};
use figcraft_paint::PaintLayer;
use serde_json::json;

use super::{Kind, MAX_BRUSH, Mode, Tool, enter, leave, settle};
use crate::FigApp;
use crate::colorpicker::PickerTarget;
use crate::game::pixel::colors::PAINT;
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
/// The layer's size in the pill ("2048 × 2048 px"), left out on a narrow canvas.
const LABEL_W: f32 = 96.0;
/// A cell of the Pixel / Vector switch, and the names its two sides go by.
const KIND_CELL: f32 = 58.0;
const KIND_H: f32 = 24.0;
pub(crate) const KIND_PIXEL: &str = "Pixel painting";
pub(crate) const KIND_VECTOR: &str = "Vector drawing";

/// A number the pill shows for the tool in hand.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Size,
    Opacity,
    Tolerance,
}

impl Field {
    fn width(self) -> f32 {
        match self {
            Field::Size => FIELD_W,
            Field::Opacity => 100.0,
            Field::Tolerance => 108.0,
        }
    }
}

/// The numbers shown for `tool`.
fn fields(tool: Tool) -> &'static [Field] {
    match tool {
        Tool::Brush | Tool::Eraser | Tool::Smudge => &[Field::Size, Field::Opacity],
        Tool::Fill => &[Field::Tolerance],
        // (the selection tools and the Move tool have options of their own)
        Tool::Eyedropper | Tool::Marquee | Tool::Ellipse | Tool::Lasso | Tool::Wand | Tool::Move => &[],
    }
}

/// The room the options of the tool in hand have, whatever the tool: a drawing tool's brush, size
/// and opacity fill it; the fill's tolerance and the eyedropper's hint start at its left.
const OPTIONS_W: f32 = super::brushes::BUTTON_W + GAP + FIELD_W + GAP + 100.0;

/// The pill's width, with the layer's size or not. The same for every tool.
fn edit_width(label: bool) -> f32 {
    // (the size has a divider of its own before it)
    let label_w = if label { DIVIDER + GAP + LABEL_W + GAP } else { 0.0 };
    PAD * 2.0
        + Tool::SLOTS.len() as f32 * (TOOL_CELL + GAP)
        + DIVIDER
        + GAP
        + TOOL_CELL
        + GAP
        + DIVIDER
        + GAP
        + OPTIONS_W
        + GAP
        // (the pen, the alpha lock, the clipping mask)
        + 3.0 * (TOOL_CELL + GAP)
        + label_w
        + DIVIDER
        + GAP
        + DONE_W
}

/// The pill's width on a canvas `room` wide, and whether the layer's size shows in it.
fn edit_fit(room: f32) -> (f32, bool) {
    let label = edit_width(true) <= room;
    (edit_width(label), label)
}

/// The gap between the pill's two rows on a narrow canvas.
const ROW_GAP: f32 = 6.0;

/// The pill's rows. On a canvas wide enough it is one row. On a narrow one (a window under some
/// 1400 points wide with both panels open) the options of the tool in hand, the pen, the alpha
/// lock and the clipping mask go in a row of their own over the tools, the colour and Done, so
/// nothing runs under the panels beside the canvas.
#[derive(Clone, Copy)]
struct Rows {
    /// The tools, the colour and Done.
    tools: Rect,
    /// The options of the tool in hand and what follows them: `tools` itself when it is one row.
    options: Rect,
    two: bool,
}

/// How wide each of the two rows is.
fn tools_width() -> f32 {
    PAD * 2.0 + Tool::SLOTS.len() as f32 * (TOOL_CELL + GAP) + DIVIDER + GAP + TOOL_CELL + GAP + DIVIDER + GAP + DONE_W
}

fn options_width() -> f32 {
    PAD * 2.0 + OPTIONS_W + GAP + 3.0 * (TOOL_CELL + GAP) - GAP
}

/// The pill's rows on `canvas`, and whether the layer's size shows in it.
fn edit_rows(canvas: Rect) -> (Rows, bool) {
    let room = canvas.width() - 16.0;
    let (width, label) = edit_fit(room);
    if width <= room {
        let rect = crate::toolbar::pill_rect(canvas, width);
        return (Rows { tools: rect, options: rect, two: false }, label);
    }
    let tools = crate::toolbar::pill_rect(canvas, tools_width());
    let size = vec2(options_width().min(room.max(0.0)), tools.height());
    let options = Rect::from_center_size(pos2(tools.center().x, tools.min.y - ROW_GAP - size.y / 2.0), size);
    (Rows { tools, options, two: true }, false)
}

/// Where the colour is in the pill: after the tools, whatever the tool in hand.
fn swatch_cell(rows: Rows) -> Rect {
    let x = rows.tools.min.x + PAD + Tool::SLOTS.len() as f32 * (TOOL_CELL + GAP) + DIVIDER + GAP;
    Rect::from_center_size(pos2(x + TOOL_CELL / 2.0, rows.tools.center().y), vec2(TOOL_CELL, TOOL_CELL))
}

/// Where the brush button is in the pill: where the options of the tool in hand start.
fn brush_cell(rows: Rows) -> Rect {
    let x = if rows.two { rows.options.min.x + PAD } else { swatch_cell(rows).max.x + GAP + DIVIDER + GAP };
    Rect::from_min_size(pos2(x, rows.options.center().y - 12.0), vec2(super::brushes::BUTTON_W, 24.0))
}

/// Where the pen's button is in the pill: after the options' room.
fn pen_cell(rows: Rows) -> Rect {
    let x = brush_cell(rows).min.x + OPTIONS_W + GAP;
    Rect::from_center_size(pos2(x + TOOL_CELL / 2.0, rows.options.center().y), vec2(TOOL_CELL, TOOL_CELL))
}

/// Where Done's divider is (the button comes right after it), with the layer's size shown before
/// it or not.
fn done_x(rows: Rows, label: bool) -> f32 {
    if rows.two {
        return swatch_cell(rows).max.x + GAP;
    }
    let x = pen_cell(rows).min.x + 3.0 * (TOOL_CELL + GAP);
    if label { x + DIVIDER + GAP + LABEL_W + GAP } else { x }
}

/// Where the pen's button and the graph of its pressure curve are now.
#[cfg(test)]
pub(super) fn pen_button(app: &FigApp) -> egui::Pos2 {
    pen_cell(edit_rows(app.canvas.rect).0).center()
}

#[cfg(test)]
pub(super) fn pen_graph(app: &FigApp) -> Rect {
    super::pen::graph_at(app, edit_rows(app.canvas.rect).0.options)
}

/// Where the alpha lock, the clipping mask and Done are now.
#[cfg(test)]
pub(super) fn layer_buttons(app: &FigApp) -> [egui::Pos2; 2] {
    super::layers::cells(pen_cell(edit_rows(app.canvas.rect).0)).map(|r| r.center())
}

#[cfg(test)]
pub(super) fn done_at(app: &FigApp) -> egui::Pos2 {
    let (rows, label) = edit_rows(app.canvas.rect);
    pos2(done_x(rows, label) + DIVIDER + GAP + DONE_W / 2.0, rows.tools.center().y)
}

/// Where `tool`'s button is in the pill as it is laid out now (tests click it as a person would).
#[cfg(test)]
pub(super) fn tool_button(app: &FigApp, tool: Tool) -> egui::Pos2 {
    let rect = edit_rows(app.canvas.rect).0.tools;
    let i = tool.slot() as f32;
    pos2(rect.min.x + PAD + i * (TOOL_CELL + GAP) + TOOL_CELL / 2.0, rect.center().y)
}

/// Where a way of joining selections is in the pill now.
#[cfg(test)]
pub(super) fn op_button(app: &FigApp, op: figcraft_paint::select::Op) -> egui::Pos2 {
    let rows = edit_rows(app.canvas.rect).0;
    super::select::op_at(brush_cell(rows).min.x, rows.options.center().y, op)
}

/// Where the colour, the brush button, a set of the brush list (0: Recent) and a row of it are
/// now (tests click them as a person would).
#[cfg(test)]
pub(super) fn swatch_button(app: &FigApp) -> egui::Pos2 {
    swatch_cell(edit_rows(app.canvas.rect).0).center()
}

#[cfg(test)]
pub(super) fn brush_button(app: &FigApp) -> egui::Pos2 {
    brush_cell(edit_rows(app.canvas.rect).0).center()
}

#[cfg(test)]
pub(super) fn brush_set(app: &FigApp, place: usize) -> egui::Pos2 {
    let rows = edit_rows(app.canvas.rect).0;
    super::brushes::set_at(app, rows.options, brush_cell(rows), place)
}

#[cfg(test)]
pub(super) fn brush_row(app: &FigApp, place: usize) -> egui::Pos2 {
    let rows = edit_rows(app.canvas.rect).0;
    super::brushes::row_at(app, rows.options, brush_cell(rows), place)
}

/// The room kept at the canvas's right end for the app's help button, which sits there.
const HELP_ROOM: f32 = 40.0;

/// Where the two sides of the Pixel / Vector switch are over a pill at `pill` (Pixel, Vector): over
/// its middle. On a `canvas` too narrow for the chip at the switch's right (`right` wide), the
/// switch moves left as far as that chip needs, and no further than the smoothing chip at its
/// left allows.
fn kind_cells(pill: Rect, canvas: Rect, right: f32) -> (Rect, [Rect; 2]) {
    let size = vec2(2.0 * KIND_CELL + 6.0, KIND_H + 6.0);
    let most = canvas.max.x - 8.0 - right - 8.0 - size.x / 2.0;
    let least = canvas.min.x + 8.0 + super::steady::CHIP_W + 8.0 + size.x / 2.0;
    let rect = Rect::from_center_size(pos2(pill.center().x.min(most).max(least), pill.min.y - 8.0 - size.y / 2.0), size);
    let seg = rect.shrink(3.0);
    (rect, [0.0, 1.0].map(|i| Rect::from_min_size(pos2(seg.min.x + i * KIND_CELL, seg.min.y), vec2(KIND_CELL, KIND_H))))
}

/// The switch over the pill at `pill`, with room for the chip the mode shows at its right: the
/// selection's while a painting is open, the pencil's on the Vector side.
fn switch_cells(app: &FigApp, pill: Rect) -> (Rect, [Rect; 2]) {
    let right = match app.paint.mode {
        Mode::Off => super::vector::CHIP_W + HELP_ROOM,
        Mode::New => 0.0,
        Mode::Edit(_) => super::select::CHIP_W,
    };
    kind_cells(pill, app.canvas.rect, right)
}

/// The pill the switch sits over now: Paint mode's own, or the app's with the vector pencil.
#[cfg(test)]
fn switch_now(app: &FigApp) -> (Rect, [Rect; 2]) {
    let pill = match app.paint.mode {
        Mode::Off => crate::toolbar::pill_rect(app.canvas.rect, crate::toolbar::bar_width(app)),
        Mode::New => crate::toolbar::pill_rect(app.canvas.rect, new_fit(app.canvas.rect.width() - 16.0).0),
        Mode::Edit(_) => edit_rows(app.canvas.rect).0.options,
    };
    switch_cells(app, pill)
}

/// The switch's own box now.
#[cfg(test)]
pub(super) fn kind_switch_rect(app: &FigApp) -> Rect {
    switch_now(app).0
}

#[cfg(test)]
pub(super) fn kind_button(app: &FigApp, kind: Kind) -> egui::Pos2 {
    switch_now(app).1[usize::from(kind == Kind::Vector)].center()
}

/// Where the smoothing chip, a way's button in its panel and a point along its slider are now.
#[cfg(test)]
pub(super) fn steady_chip(app: &FigApp) -> egui::Pos2 {
    super::steady::chip_at(switch_now(app).0)
}

#[cfg(test)]
pub(super) fn steady_way(app: &FigApp, way: super::steady::Way) -> egui::Pos2 {
    super::steady::way_at(app, switch_now(app).0, way)
}

#[cfg(test)]
pub(super) fn steady_slider(app: &FigApp, t: f32) -> egui::Pos2 {
    super::steady::slider_at(app, switch_now(app).0, t)
}

/// The Pixel / Vector switch over the pill at `pill`: paint with brushes on a paint layer, or draw
/// vector strokes with the pencil.
fn kind_switch(app: &mut FigApp, ui: &mut Ui, pill: Rect) {
    let t = Tokens::get(ui.ctx());
    let on = if super::active(app) { Kind::Pixel } else { Kind::Vector };
    let (rect, cells) = switch_cells(app, pill);
    // It takes the press over the canvas, as the pill does (the pencil would draw under it).
    ui.interact(rect, ui.scope_id().with("paint_kind"), Sense::CLICK | Sense::DRAG);
    ui.painter().rect_filled(rect.expand(2.0).translate(vec2(0.0, 1.0)), CornerRadius::same(11), Color32::from_black_alpha(18));
    ui.painter().rect_filled(rect, CornerRadius::same(9), t.panel);
    ui.painter().rect_stroke(rect, CornerRadius::same(9), Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
    ui.painter().rect_filled(rect.shrink(3.0), CornerRadius::same(6), t.field);
    let sides = [
        (Kind::Pixel, "Pixel", KIND_PIXEL, "Paint with brushes on a paint layer"),
        (Kind::Vector, "Vector", KIND_VECTOR, "Draw vector strokes with the pencil"),
    ];
    for ((kind, label, name, tip), r) in sides.into_iter().zip(cells) {
        let lit = kind == on;
        let resp = tip_over(ui.interact(r, ui.scope_id().with(("paint_kind", label)), Sense::click()), tip);
        crate::a11y::toggle(&resp, name, lit);
        if lit {
            ui.painter().rect_filled(r.shrink(2.0), CornerRadius::same(4), t.panel);
        } else if resp.hovered() {
            ui.painter().rect_filled(r, CornerRadius::same(6), t.hover);
        }
        let (font, color) = if lit { (crate::theme::semibold(11.5), t.text) } else { (crate::theme::regular(11.5), t.text_secondary) };
        ui.painter().text(r.center(), Align2::CENTER_CENTER, label, font, color);
        if resp.clicked() && !lit {
            match kind {
                Kind::Pixel => super::pixel(app),
                Kind::Vector => super::vector(app),
            }
        }
    }
}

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
        buttons.push((Icon::PaintBrush, "Paint (double-click)"));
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
        super::layers::in_panel(app, ui, *id, &t);
    });
    // How finely it is painted: 1×, 2×, 4×, 8× or a number of one's own (G18.11).
    super::resolution::in_panel(app, ui, *id, &paint, (n.width, n.height), col, &t);
    widgets::note(ui, &format!("{} × {} pixels", paint.width, paint.height), t.text_secondary);
    widgets::note(
        ui,
        "Resizing the layer adds or crops canvas. Scale makes the whole painting larger or smaller and keeps every pixel. \
         Resolution keeps its size and paints it on more pixels, or fewer.",
        t.text_tertiary,
    );
    true
}

/// Paint mode's pill, when it is on. True when it drew (the app's own pill is then not shown).
pub(crate) fn toolbar(app: &mut FigApp, ui: &mut Ui) -> bool {
    settle(app);
    if app.paint.mode != Mode::Off || super::vector_active(app) {
        super::brushes::keep(app, ui.ctx());
    }
    let pill = match app.paint.mode {
        Mode::Off => {
            // Paint's Vector side: the app's own pill with the pencil in hand, the switch over it
            // (not under the Actions palette, which opens there).
            if super::vector_active(app) && app.ui.palette.is_none() {
                let bar = crate::toolbar::pill_rect(app.canvas.rect, crate::toolbar::bar_width(app));
                kind_switch(app, ui, bar);
                if super::vector_active(app) {
                    super::steady::chip(app, ui, switch_cells(app, bar).0);
                }
                // (the switch may have been clicked: only while the pencil is still in hand)
                if super::vector_active(app) {
                    super::vector::chip(app, ui, switch_cells(app, bar).0);
                    // (and the layer the lines are drawn inside, over the switch)
                    super::vector::tag(app, ui, switch_cells(app, bar).0);
                }
            }
            return false;
        }
        Mode::New => new_pill(app, ui),
        Mode::Edit(id) => edit_pill(app, ui, id),
    };
    kind_switch(app, ui, pill);
    // How strokes are steadied, beside the switch: the same place on both of its sides.
    if let Mode::Edit(id) = app.paint.mode {
        super::steady::chip(app, ui, switch_cells(app, pill).0);
        // And the selection's own buttons, on its other side.
        super::select::chip(app, ui, switch_cells(app, pill).0, id);
    }
    // Over the switch: the painting's resolution, or the one new paintings get (G18.11).
    if app.paint.mode != Mode::Off {
        super::resolution::tag(app, ui, switch_cells(app, pill).0);
    }
    true
}

/// A number in the pill, dragged or typed.
#[allow(clippy::too_many_arguments)]
pub(super) fn field(
    ui: &mut Ui,
    x: f32,
    cy: f32,
    w: f32,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    prefix: &str,
    suffix: &str,
    tip: &str,
) {
    let r = Rect::from_min_size(pos2(x, cy - 12.0), vec2(w, 24.0));
    tip_over(ui.put(r, egui::DragValue::new(value).range(range).prefix(format!("{prefix} ")).suffix(suffix).speed(0.5).max_decimals(0)), tip);
}

/// A tooltip that opens over its control. The chips sit right over the pill, and egui's own place
/// for a tip, under the control, covers the buttons the pointer is about to reach.
pub(super) fn tip_over(resp: egui::Response, tip: &str) -> egui::Response {
    let mut over = egui::Tooltip::for_enabled(&resp);
    over.popup = over.popup.align(egui::RectAlign::TOP_START);
    over.show(|ui| {
        ui.set_max_width(ui.spacing().tooltip_width);
        ui.label(tip);
    });
    resp
}

/// The colour painted and filled with: a click opens Graybox's colour picker.
fn swatch(app: &mut FigApp, ui: &mut Ui, r: Rect, t: &Tokens) {
    let at = Rect::from_center_size(r.center(), vec2(20.0, 20.0));
    let resp = ui.interact(at, ui.scope_id().with("paint_color"), Sense::click()).on_hover_text("Colour  ·  hold Alt to take one from the canvas");
    crate::a11y::named_button(&resp, "Colour");
    let [red, green, blue] = app.paint.color;
    ui.painter().rect_filled(at, CornerRadius::same(4), Color32::from_rgb(red, green, blue));
    ui.painter().rect_stroke(at, CornerRadius::same(4), Stroke::new(1.0, t.border_strong), egui::StrokeKind::Inside);
    app.picker_control(PickerTarget::Pixel { which: PAINT }, &resp);
}

fn edit_pill(app: &mut FigApp, ui: &mut Ui, id: NodeId) -> Rect {
    let t = Tokens::get(ui.ctx());
    let (rows, label) = edit_rows(app.canvas.rect);
    let rect = pill(ui, &mut app.ui.nav, app.canvas.rect, rows.tools.width(), &t);
    if rows.two {
        upper_row(ui, &mut app.ui.nav, rows.options, &t);
    }
    let cy = rect.center().y;
    let mut x = rect.min.x + PAD;
    for (i, slot) in Tool::SLOTS.iter().enumerate() {
        let r = Rect::from_center_size(pos2(x + TOOL_CELL / 2.0, cy), vec2(TOOL_CELL, TOOL_CELL));
        // The button shows the tool in hand; the selection tools' one, else, the one used last.
        let in_hand = slot.contains(&app.paint.tool);
        let several = slot.len() > 1;
        let tool = match (in_hand, several) {
            (true, _) => app.paint.tool,
            (false, true) => app.paint.sel.shown,
            (false, false) => slot.first().copied().unwrap_or_default(),
        };
        let more = match tool {
            Tool::Smudge => "\nDrags the paint that is there",
            Tool::Fill => "\nPours the colour into the area clicked: inside the selection, when there is one",
            Tool::Eyedropper => "\nTakes the colour under the pointer (Alt, with a tool that paints)",
            Tool::Marquee | Tool::Ellipse | Tool::Lasso | Tool::Wand => {
                "\nThe brush, the eraser, the smudge and the fill then change only what is selected\nShift adds, Alt takes away, both keep what the two share\nClick again for the next: rectangle M, ellipse Shift+M, freehand Q, automatic W"
            }
            Tool::Move => "\nMoves, scales and turns what is selected (the whole painting with nothing selected)\nEnter places it, Esc puts it back",
            Tool::Brush | Tool::Eraser => "",
        };
        let tip = format!("{}  {}{more}", tool.label(), pretty_shortcut(tool.key()));
        if tool_cell(ui, &t, r, ("paint_tool", i), tool.icon(), in_hand, &tip).clicked() {
            // (a click on the selection tools' button while one is in hand takes the next)
            let at = slot.iter().position(|s| *s == tool).unwrap_or(0);
            let next = if in_hand && several { slot.get((at + 1) % slot.len()).copied().unwrap_or(tool) } else { tool };
            app.paint.pick(next);
        }
        if several {
            // (the small corner that says more tools are behind this button)
            let c = r.right_bottom() - vec2(5.0, 5.0);
            let corner = vec![c + vec2(2.5, -2.5), c + vec2(2.5, 2.5), c + vec2(-2.5, 2.5)];
            ui.painter().add(egui::Shape::convex_polygon(corner, if in_hand { t.accent_on } else { t.icon_secondary }, Stroke::NONE));
        }
        x += TOOL_CELL + GAP;
    }
    divider(ui, &t, x, cy);
    swatch(app, ui, swatch_cell(rows), &t);
    // The options' room is the same for every tool: what comes after it never moves either.
    let button = brush_cell(rows);
    if !rows.two {
        divider(ui, &t, button.min.x - GAP - DIVIDER, cy);
    }
    // (from here on, the options' row: this one, or the one over it on a narrow canvas)
    let cy = rows.options.center().y;
    let mut x = button.min.x;
    if app.paint.tool.strokes() {
        super::brushes::button(app, ui, button, &t);
        x += super::brushes::BUTTON_W + GAP;
    } else {
        app.paint.picker.open = false;
    }
    if app.paint.tool == Tool::Eyedropper {
        let hint = "Click the page to take its colour";
        ui.painter().text(pos2(x, cy), Align2::LEFT_CENTER, hint, crate::theme::regular(11.5), t.text_tertiary);
    }
    if app.paint.tool.selects() {
        super::select::options(app, ui, x, cy, &t);
    } else if app.paint.tool == Tool::Move {
        super::select::move_options(app, ui, x, cy, &t);
    }
    let shown = fields(app.paint.tool);
    for f in shown {
        match f {
            Field::Size => {
                let mut v = app.paint.tip().map_or(1.0, |tip| f64::from(tip.size));
                field(
                    ui,
                    x,
                    cy,
                    f.width(),
                    &mut v,
                    1.0..=f64::from(MAX_BRUSH),
                    "Size",
                    "",
                    "Its width on the page, whatever the painting's resolution  ·  [ and ]",
                );
                if let Some(tip) = app.paint.tip_mut() {
                    tip.size = v as f32;
                }
            }
            Field::Opacity => {
                let mut v = app.paint.tip().map_or(100.0, |tip| f64::from(tip.opacity * 100.0).round());
                let (name, tip) = match app.paint.tool {
                    Tool::Smudge => ("Strength", "How strongly it drags the paint  ·  1 to 9, 0 for all of it"),
                    _ => ("Opacity", "How much of the stroke shows  ·  1 to 9, 0 for all of it"),
                };
                field(ui, x, cy, f.width(), &mut v, 1.0..=100.0, name, "%", tip);
                if let Some(tip) = app.paint.tip_mut() {
                    tip.opacity = (v / 100.0) as f32;
                }
            }
            Field::Tolerance => {
                let mut v = f64::from(app.paint.tolerance * 100.0).round();
                field(ui, x, cy, f.width(), &mut v, 0.0..=100.0, "Tolerance", "%", "How unlike the colour clicked the filled area may be");
                app.paint.tolerance = (v / 100.0) as f32;
            }
        }
        x += f.width() + GAP;
    }
    let pen = pen_cell(rows);
    super::pen::button(app, ui, pen, &t);
    super::layers::buttons(app, ui, pen, id, &t);
    let cy = rows.tools.center().y;
    if label {
        let x = pen.min.x + 3.0 * (TOOL_CELL + GAP);
        divider(ui, &t, x, cy);
        let size = super::layer_of(app, id).map(|l| format!("{} × {} px", l.width, l.height)).unwrap_or_default();
        ui.painter().text(pos2(x + DIVIDER + GAP, cy), Align2::LEFT_CENTER, size, crate::theme::regular(11.5), t.text_secondary);
    }
    if done_button(ui, &t, done_x(rows, label), cy, &format!("Done  {}", pretty_shortcut("Esc"))) {
        leave(app);
    }
    // (the chips, the brush list and the pen's readout sit over the upper row)
    super::brushes::show(app, ui, rows.options, button);
    super::pen::show(app, ui, rows.options);
    rows.options
}

/// The pill's upper row on a narrow canvas: drawn as the pill is, and taking the press and the
/// drag over the canvas as it does.
fn upper_row(ui: &Ui, nav: &mut crate::a11y::Nav, rect: Rect, t: &Tokens) {
    ui.interact(rect, ui.scope_id().with("paint_pill_options"), Sense::CLICK | Sense::DRAG);
    crate::a11y::area(nav, crate::a11y::Region::Toolbar, rect);
    let painter = ui.painter();
    for (i, a) in [(6.0, 10u8), (3.0, 16), (1.0, 24)] {
        painter.rect_filled(rect.expand(i).translate(vec2(0.0, i * 0.5)), CornerRadius::same((13.0 + i) as u8), Color32::from_black_alpha(a));
    }
    painter.rect_filled(rect, CornerRadius::same(13), t.panel);
    painter.rect_stroke(rect, CornerRadius::same(13), Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
}

/// The width of the pill with no painting yet, with its hint (one line of fixed text) or not.
fn new_width(hint: bool) -> f32 {
    let hint_w = if hint { NEW_HINT_W + GAP } else { 0.0 };
    let presets_w = PRESETS.len() as f32 * (PRESET_W + 4.0) - 4.0;
    let fields_w = 2.0 * FIELD_W + 14.0;
    PAD * 2.0 + hint_w + NEW_CREATE_W + GAP + DIVIDER + GAP + presets_w + GAP + DIVIDER + GAP + fields_w + GAP + DIVIDER + GAP + DONE_W
}

/// That pill's width on a canvas `room` wide, and whether its hint shows: on a narrow canvas it
/// is left out, and the Create button's tip says it.
fn new_fit(room: f32) -> (f32, bool) {
    let hint = new_width(true) <= room;
    (new_width(hint), hint)
}

/// The room the New pill's hint takes, and its Create button.
const NEW_HINT_W: f32 = 262.0;
const NEW_CREATE_W: f32 = 64.0;

/// The pill with no painting yet: how to make one, the sizes offered and the size itself.
fn new_pill(app: &mut FigApp, ui: &mut Ui) -> Rect {
    let t = Tokens::get(ui.ctx());
    let hint = "Click or drag on the canvas for a painting, or";
    let create_w = NEW_CREATE_W;
    let (width, hinted) = new_fit(app.canvas.rect.width() - 16.0);
    let rect = pill(ui, &mut app.ui.nav, app.canvas.rect, width, &t);
    let cy = rect.center().y;
    let mut x = rect.min.x + PAD;
    if hinted {
        ui.painter().text(pos2(x, cy), Align2::LEFT_CENTER, hint, crate::theme::regular(12.0), t.text_secondary);
        x += NEW_HINT_W + GAP;
    }
    const CREATE: &str = "A painting of this size in the middle of the view";
    const CREATE_OR: &str = "A painting of this size in the middle of the view\nOr click or drag on the canvas for one";
    let tip = if hinted { CREATE } else { CREATE_OR };
    let create = Rect::from_min_size(pos2(x, cy - 14.0), vec2(create_w, 28.0));
    let resp = ui.interact(create, ui.scope_id().with("paint_new_create"), Sense::click()).on_hover_text(tip);
    ui.painter().rect_filled(create, CornerRadius::same(6), if resp.hovered() { t.hover } else { t.field });
    ui.painter().text(create.center(), Align2::CENTER_CENTER, "Create", crate::theme::semibold(11.5), t.text);
    if resp.clicked() {
        create_in_view(app);
        return rect;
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
        field(ui, x, cy, FIELD_W, &mut v, 1.0..=most, prefix, "", tip);
        app.paint.new_size[i] = v.round().clamp(1.0, most) as u32;
        x += FIELD_W;
    }
    x += GAP;
    if done_button(ui, &t, x, cy, &format!("Done  {}", pretty_shortcut("Esc"))) {
        leave(app);
    }
    rect
}

/// A painting of the New painting size in the middle of the view, opened at once.
pub(crate) fn create_in_view(app: &mut FigApp) {
    let c = app.canvas.rect.center();
    let mid = app.to_page(c);
    super::input::create_sized(app, mid);
}
