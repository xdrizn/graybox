//! Pixel mode's pill (the bottom toolbar while it is on): the tools, the two colours, the options of
//! the tool in hand, the zoom in art pixels and Done. With no sprite yet: the New sprite size.

use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use figcraft_pixel::paint::BrushShape;
use figcraft_pixel::{Rgba, canvas};
use serde_json::json;

use super::{Mode, Tool, art_to_page, decode, leave, step_brush, toggle_shape, zoom_of};
use crate::FigApp;
use crate::colorpicker::PickerTarget;
use crate::icons::Icon;
use crate::theme::Tokens;
use crate::toolbar::{DIVIDER, DONE_W, GAP, PAD, TOOL_CELL, divider, done_button, pill, pretty_shortcut, tool_cell};

/// The brush size field's width (the − n + part).
const SIZE_W: f32 = 64.0;
/// Each of the two brush shape cells joined to it (G16.8: square or round, where the size is set).
const SHAPE_CELL: f32 = 22.0;
/// The zoom label's width.
const ZOOM_W: f32 = 40.0;

/// An option button in the pill.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Opt {
    /// The brush: its size (− n +) and its shape (square or round) joined into one control.
    Size,
    Perfect,
    Shade,
    Filled,
    Contiguous,
    MirrorX,
    MirrorY,
    /// Both mirror buttons in one (a narrow canvas): off, left-right, up-down, both.
    Mirror,
    Tile,
    Grid,
    /// The checkerboard behind the art, so the canvas shows through instead (G16.8).
    Background,
    FlipH,
    FlipV,
    Rotate,
    Outline,
    /// 9-slice on this sprite (G16.9): on while the layer is sliced.
    Slice,
}

impl Opt {
    fn width(self) -> f32 {
        if self == Opt::Size { SIZE_W + 2.0 * SHAPE_CELL } else { TOOL_CELL }
    }
}

/// The options shown for `tool`.
fn options(tool: Tool) -> Vec<Opt> {
    let mut v = Vec::new();
    match tool {
        Tool::Pencil => v.extend([Opt::Size, Opt::Perfect, Opt::Shade]),
        Tool::Eraser | Tool::Line | Tool::Replace => v.push(Opt::Size),
        Tool::Rect | Tool::Ellipse => v.extend([Opt::Size, Opt::Filled]),
        Tool::Bucket | Tool::Wand => v.push(Opt::Contiguous),
        Tool::Eyedropper | Tool::Marquee | Tool::Lasso | Tool::Move => {}
    }
    if tool.selects() {
        // What turns the selection (or the whole layer when nothing is selected).
        v.extend([Opt::FlipH, Opt::FlipV, Opt::Rotate, Opt::Outline]);
    } else if !matches!(tool, Tool::Eyedropper | Tool::Bucket) {
        v.extend([Opt::MirrorX, Opt::MirrorY]);
    }
    v.extend([Opt::Tile, Opt::Grid, Opt::Background, Opt::Slice]);
    v
}

/// The pill's width with options `opts`, and the zoom label or not.
fn pill_width(opts: &[Opt], zoom: bool) -> f32 {
    let tools_w = Tool::SLOTS.len() as f32 * (TOOL_CELL + GAP);
    let opts_w: f32 = opts.iter().map(|o| o.width() + GAP).sum();
    let zoom_w = if zoom { ZOOM_W + GAP } else { 0.0 };
    PAD * 2.0 + tools_w + DIVIDER + GAP + TOOL_CELL + GAP + DIVIDER + GAP + opts_w + TOOL_CELL + GAP + zoom_w + DIVIDER + GAP + DONE_W
}

/// The options and whether the zoom label shows, made to fit `room` (screen points): the zoom
/// label goes first, then the two mirror buttons become one that steps through them, then the
/// 9-slice button.
fn fit(mut opts: Vec<Opt>, room: f32) -> (Vec<Opt>, bool) {
    if pill_width(&opts, true) <= room {
        return (opts, true);
    }
    if pill_width(&opts, false) > room
        && let Some(i) = opts.iter().position(|o| *o == Opt::MirrorX)
    {
        opts.retain(|o| *o != Opt::MirrorY);
        if let Some(o) = opts.get_mut(i) {
            *o = Opt::Mirror;
        }
    }
    // G16.9: last, the 9-slice button goes (the panel's + still turns it on).
    if pill_width(&opts, false) > room {
        opts.retain(|o| *o != Opt::Slice);
    }
    (opts, false)
}

/// Pixel mode's pill, when it is on. True when it drew (the app's own pill is then not shown).
pub(crate) fn toolbar(app: &mut FigApp, ui: &mut Ui) -> bool {
    // Paint mode's pill (G18) shows through the same door.
    if crate::game::paint::toolbar(app, ui) {
        return true;
    }
    super::settle(app);
    match app.pixel.mode {
        Mode::Off => false,
        Mode::New => {
            new_pill(app, ui);
            true
        }
        Mode::Edit(_) => {
            edit_pill(app, ui);
            true
        }
    }
}

fn edit_pill(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let (opts, zoom_shown) = fit(options(app.pixel.tool), app.canvas.rect.width() - 16.0);
    let width = pill_width(&opts, zoom_shown);
    let rect = pill(ui, &mut app.ui.nav, app.canvas.rect, width, &t);
    // The timeline sits over the pill (G16.4) while it is turned on (G16.6).
    let timeline_on = figcraft_engine::cmd::pixel::timeline_shown(&app.session);
    if timeline_on {
        super::timeline::timeline(app, ui, rect);
    } else {
        app.pixel.playing = None;
    }
    let cy = rect.center().y;
    let mut x = rect.min.x + PAD;
    for slot in Tool::SLOTS {
        let r = Rect::from_center_size(pos2(x + TOOL_CELL / 2.0, cy), vec2(TOOL_CELL, TOOL_CELL));
        let active = slot.contains(&app.pixel.tool);
        let shown = if active { app.pixel.tool } else { slot.first().copied().unwrap_or_default() };
        let tip = slot.iter().map(|t| format!("{}  {}", t.label(), pretty_shortcut(t.key()))).collect::<Vec<_>>().join("\n");
        if tool_cell(ui, &t, r, ("pixel_tool", shown.label()), shown.icon(), active, &tip).clicked() {
            // A click on the group in hand takes the next tool of it.
            app.pixel.tool = match slot.iter().position(|t| *t == app.pixel.tool) {
                Some(i) if slot.len() > 1 => slot.get((i + 1) % slot.len()).copied().unwrap_or(shown),
                _ => shown,
            };
        }
        if slot.len() > 1 {
            // A small corner mark: this button holds more tools.
            let c = r.right_bottom() - vec2(5.0, 5.0);
            ui.painter().add(egui::Shape::convex_polygon(
                vec![c + vec2(2.5, -2.5), c + vec2(2.5, 2.5), c + vec2(-2.5, 2.5)],
                t.icon_secondary,
                Stroke::NONE,
            ));
        }
        x += TOOL_CELL + GAP;
    }
    divider(ui, &t, x, cy);
    x += DIVIDER + GAP;
    swatches(app, ui, Rect::from_center_size(pos2(x + TOOL_CELL / 2.0, cy), vec2(TOOL_CELL, TOOL_CELL)), &t);
    x += TOOL_CELL + GAP;
    divider(ui, &t, x, cy);
    x += DIVIDER + GAP;
    for o in opts {
        let r = Rect::from_center_size(pos2(x + o.width() / 2.0, cy), vec2(o.width(), TOOL_CELL));
        option(app, ui, o, r, &t);
        x += o.width() + GAP;
    }
    let r = Rect::from_center_size(pos2(x + TOOL_CELL / 2.0, cy), vec2(TOOL_CELL, TOOL_CELL));
    let tip = format!("Timeline (frames, tags, onion skin)  {}", pretty_shortcut("Alt+T"));
    if tool_cell(ui, &t, r, ("pixel_opt", "timeline"), Icon::Timeline, timeline_on, &tip).clicked() {
        app.run("pixel.timeline", json!({}));
    }
    x += TOOL_CELL + GAP;
    // How big an art pixel is on screen (left out when the canvas is narrow).
    if zoom_shown {
        let zoom = pixel_zoom(app);
        let label = if zoom >= 10.0 { format!("×{zoom:.0}") } else { format!("×{zoom:.1}") };
        let zr = Rect::from_min_size(pos2(x, cy - TOOL_CELL / 2.0), vec2(ZOOM_W, TOOL_CELL));
        ui.interact(zr, ui.scope_id().with("pixel_zoom"), Sense::hover()).on_hover_text("Screen pixels per art pixel");
        ui.painter().text(zr.center(), Align2::CENTER_CENTER, label, crate::theme::regular(11.5), t.text_secondary);
        x += ZOOM_W + GAP;
    }
    if done_button(ui, &t, x, cy, &format!("Done  {}", pretty_shortcut("Esc"))) {
        leave(app);
    }
}

/// Where the brush control's two shape cells sit on screen (square, round), so the tests can click
/// them as a person would. None when the tool in hand has no brush.
#[cfg(test)]
pub(super) fn shape_cells(app: &FigApp) -> Option<[Rect; 2]> {
    let (r, _) = opt_rect(app, Opt::Size)?;
    let left = r.min.x + SIZE_W + 1.0;
    Some([0.0, 1.0].map(|i| Rect::from_min_size(pos2(left + i * SHAPE_CELL, r.min.y), vec2(SHAPE_CELL, TOOL_CELL))))
}

/// The cell of the sprite-background toggle, and whether it is lit (tests, G16.8).
#[cfg(test)]
pub(super) fn background_cell(app: &FigApp) -> Option<(Rect, bool)> {
    opt_rect(app, Opt::Background).map(|(r, _)| (r, app.pixel.background))
}

/// The cell of the 9-slice button, and whether it is lit (tests, G16.9).
#[cfg(test)]
pub(super) fn slice_cell(app: &FigApp) -> Option<(Rect, bool)> {
    let Mode::Edit(id) = app.pixel.mode else { return None };
    let on = app.session.doc().ok()?.node(id).is_some_and(|n| figcraft_doc::nine_slice::NineSlice::of(n).is_some());
    opt_rect(app, Opt::Slice).map(|(r, _)| (r, on))
}

/// Where option `which` sits in the pill as it is laid out now, and its width (tests).
#[cfg(test)]
fn opt_rect(app: &FigApp, which: Opt) -> Option<(Rect, f32)> {
    let (opts, zoom_shown) = fit(options(app.pixel.tool), app.canvas.rect.width() - 16.0);
    let rect = crate::toolbar::pill_rect(app.canvas.rect, pill_width(&opts, zoom_shown));
    let cy = rect.center().y;
    let mut x = rect.min.x + PAD + Tool::SLOTS.len() as f32 * (TOOL_CELL + GAP) + DIVIDER + GAP + TOOL_CELL + GAP + DIVIDER + GAP;
    for o in opts {
        if o == which {
            return Some((Rect::from_min_size(pos2(x, cy - TOOL_CELL / 2.0), vec2(o.width(), TOOL_CELL)), o.width()));
        }
        x += o.width() + GAP;
    }
    None
}

/// Screen pixels per art pixel of the sprite being edited.
fn pixel_zoom(app: &mut FigApp) -> f32 {
    let Mode::Edit(id) = app.pixel.mode else { return 1.0 };
    let Some(d) = decode(app, id) else { return 1.0 };
    art_to_page(app, id, &d.sprite).map_or(1.0, |xf| zoom_of(app, xf))
}

fn c32(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

/// A swatch: the colour over a small checkerboard (so transparency shows).
fn swatch(painter: &egui::Painter, r: Rect, c: Rgba, border: Color32) {
    let half = r.width() / 2.0;
    painter.rect_filled(r, CornerRadius::same(3), Color32::from_gray(0xc8));
    painter.rect_filled(Rect::from_min_size(r.min, vec2(half, half)), CornerRadius::ZERO, Color32::from_gray(0xa0));
    painter.rect_filled(Rect::from_min_size(r.min + vec2(half, half), vec2(half, half)), CornerRadius::ZERO, Color32::from_gray(0xa0));
    painter.rect_filled(r, CornerRadius::same(3), c32(c));
    painter.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.0, border), egui::StrokeKind::Inside);
}

/// The primary and secondary colours (the secondary behind, lower right). A click opens a picker;
/// `X` swaps them.
fn swatches(app: &mut FigApp, ui: &mut Ui, r: Rect, t: &Tokens) {
    let back = Rect::from_min_size(r.min + vec2(12.0, 12.0), vec2(16.0, 16.0));
    let front = Rect::from_min_size(r.min + vec2(4.0, 4.0), vec2(16.0, 16.0));
    let resp2 = ui.interact(back, ui.scope_id().with("pixel_color2"), Sense::click()).on_hover_text("Secondary colour (right button)  ·  X swaps");
    let resp1 = ui.interact(front, ui.scope_id().with("pixel_color1"), Sense::click()).on_hover_text("Primary colour  ·  X swaps");
    swatch(ui.painter(), back, app.pixel.colors[1], t.border_strong);
    swatch(ui.painter(), front, app.pixel.colors[0], t.border_strong);
    // Graybox's own colour picker: custom, the file's colour styles and variables, the sprite's colours.
    app.picker_control(PickerTarget::Pixel { which: 0 }, &resp1);
    app.picker_control(PickerTarget::Pixel { which: 1 }, &resp2);
}

/// The brush control (G16.8): its size (− n +, scroll or drag sideways) and, joined to it in the
/// same field, the two shapes — a square and a round brush, the one in hand lit. The owner looked
/// for the shape where he sets the size, as in Aseprite, so that is where it is.
fn brush_control(app: &mut FigApp, ui: &mut Ui, r: Rect, t: &Tokens) {
    let field = r.shrink2(vec2(0.0, 3.0));
    ui.painter().rect_filled(field, CornerRadius::same(5), t.field);
    let size_r = Rect::from_min_size(r.min, vec2(SIZE_W, r.height()));
    let resp = ui.interact(size_r, ui.scope_id().with("pixel_size"), Sense::click_and_drag()).on_hover_text("Brush size  ·  [ and ]");
    let minus = Rect::from_min_size(size_r.min, vec2(18.0, r.height()));
    let plus = Rect::from_min_size(pos2(size_r.max.x - 18.0, r.min.y), vec2(18.0, r.height()));
    let font = crate::theme::regular(12.0);
    ui.painter().text(minus.center(), Align2::CENTER_CENTER, "−", font.clone(), t.icon_secondary);
    ui.painter().text(plus.center(), Align2::CENTER_CENTER, "+", font.clone(), t.icon_secondary);
    ui.painter().text(size_r.center(), Align2::CENTER_CENTER, format!("{}", app.pixel.brush.size), font, t.text);
    if resp.clicked()
        && let Some(p) = resp.interact_pointer_pos()
    {
        step_brush(&mut app.pixel, p.x > size_r.center().x);
    }
    let scroll = if resp.hovered() { ui.input(|i| i.smooth_scroll_delta.y) } else { 0.0 };
    if scroll != 0.0 {
        step_brush(&mut app.pixel, scroll > 0.0);
    }
    if resp.dragged() {
        let dx = resp.drag_delta().x;
        let acc = ui.data_mut(|d| {
            let a = d.get_temp_mut_or_default::<f32>(egui::Id::unique("pixel_size_drag"));
            *a += dx;
            let steps = (*a / 6.0).trunc();
            *a -= steps * 6.0;
            steps as i32
        });
        for _ in 0..acc.unsigned_abs() {
            step_brush(&mut app.pixel, acc > 0);
        }
    }
    // A hairline between the size and the shapes, so they read as two halves of one control.
    let line = Stroke::new(1.0, t.border);
    ui.painter().line_segment([pos2(size_r.max.x, field.min.y + 4.0), pos2(size_r.max.x, field.max.y - 4.0)], line);
    for (i, shape) in [BrushShape::Square, BrushShape::Circle].into_iter().enumerate() {
        let cell = Rect::from_min_size(pos2(size_r.max.x + 1.0 + i as f32 * SHAPE_CELL, r.min.y), vec2(SHAPE_CELL, r.height()));
        let on = app.pixel.brush.shape == shape;
        let tip = if shape == BrushShape::Square { "Square brush" } else { "Round brush" };
        let resp = ui
            .interact(cell, ui.scope_id().with(("pixel_shape", i)), Sense::click())
            .on_hover_text(format!("Brush shape: {tip}\nThe pencil, eraser, line and shapes draw with it"));
        let lit = cell.shrink2(vec2(2.0, 5.0));
        if on {
            ui.painter().rect_filled(lit, CornerRadius::same(4), crate::theme::canvas_accent(ui.ctx()).gamma_multiply(0.22));
        } else if resp.hovered() {
            ui.painter().rect_filled(lit, CornerRadius::same(4), t.hover);
        }
        let col = if on { t.icon } else { t.icon_secondary };
        let c = cell.center();
        if shape == BrushShape::Circle {
            ui.painter().circle_filled(c, 5.5, col);
        } else {
            ui.painter().rect_filled(Rect::from_center_size(c, vec2(10.0, 10.0)), CornerRadius::ZERO, col);
        }
        if resp.clicked() && !on {
            toggle_shape(&mut app.pixel);
        }
    }
}

/// One option button.
fn option(app: &mut FigApp, ui: &mut Ui, o: Opt, r: Rect, t: &Tokens) {
    let e = &mut app.pixel;
    match o {
        Opt::Size => brush_control(app, ui, r, t),
        Opt::Slice => {
            let Mode::Edit(id) = app.pixel.mode else { return };
            let on = app.session.doc().ok().and_then(|d| d.node(id)).is_some_and(|n| figcraft_doc::nine_slice::NineSlice::of(n).is_some());
            let tip = if on {
                "9-slice is on: drag the tabs outside the board to move the cuts (click to turn it off)"
            } else {
                "9-slice: cut this sprite so its corners stay and its edges and middle repeat when it is resized"
            };
            if tool_cell(ui, t, r, ("pixel_opt", "slice"), Icon::NineSlice, on, tip).clicked() {
                app.run("game.nineSlice.set", json!({"ids": [id.0], "enabled": !on}));
                app.pixel.decoded = None;
            }
        }
        Opt::FlipH | Opt::FlipV | Opt::Rotate | Opt::Outline => {
            let outline = json!({"color": canvas::to_hex(e.colors[0])});
            let (icon, tip, command, params) = match o {
                Opt::FlipH => (Icon::FlipH, "Flip left to right (the selection, or the layer)", "pixel.transform", json!({"op": "flipH"})),
                Opt::FlipV => (Icon::FlipV, "Flip upside down (the selection, or the layer)", "pixel.transform", json!({"op": "flipV"})),
                Opt::Rotate => (Icon::Rotate, "Turn a quarter clockwise (the selection, or the layer)", "pixel.transform", json!({"op": "rotateCW"})),
                _ => (Icon::Outline, "Outline round the art in the first colour", "pixel.outline", outline),
            };
            if tool_cell(ui, t, r, ("pixel_act", tip), icon, false, tip).clicked() {
                super::input::on_cel(app, command, params);
            }
        }
        _ => {
            let (icon, on, tip) = match o {
                Opt::Perfect => (Icon::PixelPerfect, e.pixel_perfect, "Pixel-perfect lines (no L corners)"),
                Opt::Shade => {
                    (Icon::Shade, e.shade, "Shade: each pixel steps to the next colour of the sprite palette (right button: the one before)")
                }
                Opt::Filled => (Icon::Fill, e.filled, "Filled shape"),
                Opt::Contiguous => (Icon::LinkOn, e.contiguous, "Only what touches (off: every pixel of that colour)"),
                Opt::MirrorX => (Icon::FlipH, e.mirror[0], "Mirror left and right (drag the pink handle to move the axis)"),
                Opt::MirrorY => (Icon::FlipV, e.mirror[1], "Mirror up and down (drag the pink handle to move the axis)"),
                Opt::Mirror => (
                    if e.mirror[1] && !e.mirror[0] { Icon::FlipV } else { Icon::FlipH },
                    e.mirror[0] || e.mirror[1],
                    "Mirror: click for left-right, up-down, both, off (drag the pink handle to move the axis)",
                ),
                Opt::Tile => (Icon::Tiles, e.tile, "Tile mode: drawing wraps round the edges"),
                Opt::Background => (
                    Icon::Checkerboard,
                    e.background,
                    "Sprite background: off, the canvas shows through the empty pixels (what is under the sprite can be traced)",
                ),
                _ => (Icon::Grid, e.grid, "Pixel grid"),
            };
            if tool_cell(ui, t, r, ("pixel_opt", tip), icon, on, tip).clicked() {
                match o {
                    Opt::Perfect => e.pixel_perfect = !e.pixel_perfect,
                    Opt::Shade => e.shade = !e.shade,
                    Opt::Filled => e.filled = !e.filled,
                    Opt::Contiguous => e.contiguous = !e.contiguous,
                    Opt::MirrorX => e.mirror[0] = !e.mirror[0],
                    Opt::MirrorY => e.mirror[1] = !e.mirror[1],
                    Opt::Mirror => {
                        e.mirror = match e.mirror {
                            [false, false] => [true, false],
                            [true, false] => [false, true],
                            [false, true] => [true, true],
                            [true, true] => [false, false],
                        }
                    }
                    Opt::Tile => e.tile = !e.tile,
                    Opt::Background => e.background = !e.background,
                    _ => e.grid = !e.grid,
                }
            }
        }
    }
}

/// The pill with no sprite yet: how to make one, and its size.
fn new_pill(app: &mut FigApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let hint = "Drag on the canvas to make a sprite, or";
    let galley = ui.painter().layout_no_wrap(hint.to_string(), crate::theme::regular(12.0), t.text_secondary);
    let fields_w = 3.0 * 52.0 + 2.0 * 14.0 + 18.0;
    let create_w = 64.0;
    let width = PAD * 2.0 + galley.size().x + GAP + create_w + GAP + DIVIDER + GAP + fields_w + GAP + DIVIDER + GAP + DONE_W;
    let rect = pill(ui, &mut app.ui.nav, app.canvas.rect, width, &t);
    let cy = rect.center().y;
    let mut x = rect.min.x + PAD;
    let w = galley.size().x;
    ui.painter().galley(pos2(x, cy - galley.size().y / 2.0), galley, t.text_secondary);
    x += w + GAP;
    let create = Rect::from_min_size(pos2(x, cy - 14.0), vec2(create_w, 28.0));
    let resp =
        ui.interact(create, ui.scope_id().with("pixel_new_create"), Sense::click()).on_hover_text("A sprite of this size in the middle of the view");
    ui.painter().rect_filled(create, CornerRadius::same(6), if resp.hovered() { t.hover } else { t.field });
    ui.painter().text(create.center(), Align2::CENTER_CENTER, "Create", crate::theme::semibold(11.5), t.text);
    if resp.clicked() {
        create_in_view(app);
    }
    x += create_w + GAP;
    divider(ui, &t, x, cy);
    x += DIVIDER + GAP;
    let labels = ["W", "H", "×"];
    let ranges = [(1, 1024), (1, 1024), (1, 64)];
    for i in 0..3 {
        if i > 0 {
            let sep = if i == 2 { "at" } else { "×" };
            ui.painter().text(pos2(x + 7.0, cy), Align2::CENTER_CENTER, sep, crate::theme::regular(11.0), t.text_tertiary);
            x += 14.0;
        }
        let r = Rect::from_min_size(pos2(x, cy - 12.0), vec2(52.0, 24.0));
        let (lo, hi) = ranges[i];
        let v = &mut app.pixel.new_size[i];
        let tip = ["Width (art pixels)", "Height (art pixels)", "Scale (screen pixels per art pixel)"][i];
        ui.put(r, egui::DragValue::new(v).range(lo..=hi).prefix(format!("{} ", labels[i])).speed(0.2)).on_hover_text(tip);
        x += 52.0;
    }
    x += 18.0 + GAP;
    if done_button(ui, &t, x, cy, &format!("Done  {}", pretty_shortcut("Esc"))) {
        leave(app);
    }
}

/// A sprite of the New sprite size in the middle of the view, edited at once.
fn create_in_view(app: &mut FigApp) {
    let [w, h, s] = app.pixel.new_size;
    let c = app.canvas.rect.center();
    let mid = app.to_page(Pos2::new(c.x, c.y));
    let (pw, ph) = (f64::from(w * s), f64::from(h * s));
    let made =
        app.run("pixel.create", json!({"x": (mid.x - pw / 2.0).round(), "y": (mid.y - ph / 2.0).round(), "width": w, "height": h, "scale": s}));
    if let Some(id) = made.as_ref().and_then(|r| figcraft_engine::params::id(r, "id")) {
        super::enter(app, id);
    }
}

#[cfg(test)]
mod fit_tests {
    use super::{Opt, Tool, fit, options, pill_width};

    /// On a 1440-point window with both panels open the canvas is about 900 points wide: every
    /// tool's pill fits. A narrower pill leaves the zoom label out first, then folds the mirror
    /// buttons into one.
    #[test]
    fn the_pill_fits_a_narrow_canvas_without_cutting_off_done() {
        for tool in Tool::SLOTS.iter().flat_map(|s| s.iter().copied()) {
            let (opts, _) = fit(options(tool), 888.0);
            assert!(pill_width(&opts, false) <= 888.0, "{} fits", tool.label());
        }
        let pencil = options(Tool::Pencil);
        let (opts, zoom) = fit(pencil.clone(), pill_width(&pencil, true) - 1.0);
        assert!(!zoom && opts.contains(&Opt::MirrorX) && opts.contains(&Opt::MirrorY), "the zoom label goes first");
        let (opts, zoom) = fit(pencil.clone(), pill_width(&pencil, false) - 1.0);
        assert!(!zoom);
        assert!(opts.contains(&Opt::Mirror) && !opts.contains(&Opt::MirrorX) && !opts.contains(&Opt::MirrorY));
        // A wide canvas keeps everything.
        let (opts, zoom) = fit(pencil, 1600.0);
        assert!(zoom && opts.contains(&Opt::MirrorX) && opts.contains(&Opt::MirrorY));
    }
}
