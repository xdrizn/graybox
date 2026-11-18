//! Pixel mode's pointer (G16.9). While a sprite is edited the pointer is the tool's, never whatever
//! the canvas last showed (a text I-beam, a resize arrow). Over the board the system pointer is
//! hidden and the editor draws its own: the footprint of the brush (outlined in [`super::draw`]), a
//! two-tone crosshair when that footprint is too small to see, and a 16 px glyph of the tool off to
//! the lower right of the hot spot. Over nothing but the page it is the plain arrow (the eyedropper
//! keeps its glyph: it picks anywhere). The glyphs are the editor's own code-drawn icons: no
//! cursor images, so they look the same on desktop and in the browser.

use egui::{Color32, CursorIcon, Modifiers, Painter, Pos2, Shape, Stroke, vec2};
use figcraft_pixel::Rgba;

use super::Tool;
use crate::FigApp;
use crate::icons;

/// What the footprint's tool glyph says about the selection: Shift adds to it, Alt takes away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Badge {
    Add,
    Subtract,
}

/// The pointer the editor draws this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Glyph {
    pub(crate) tool: Tool,
    /// The pointer on screen: the glyph's hot spot.
    pub(crate) at: Pos2,
    /// The colour the eyedropper would take.
    pub(crate) sample: Option<Rgba>,
    pub(crate) badge: Option<Badge>,
    /// Whether the pointer is over the board (off it only the eyedropper still draws).
    pub(crate) on_board: bool,
}

/// Dark lines over a light edge: readable on any page and artwork.
const INK: Color32 = Color32::from_rgb(0x1E, 0x1E, 0x1E);
const EDGE: Color32 = Color32::WHITE;
/// Footprints smaller than this many screen points get a crosshair, so the pointer never vanishes.
const SMALL: f32 = 8.0;

/// The pointer over the board at `at`, with `tool` in hand (Alt may have turned it into the
/// eyedropper): the tool's own, drawn by the editor. `sample` is what the eyedropper would take.
pub(crate) fn over_board(app: &mut FigApp, ctx: &egui::Context, tool: Tool, at: Pos2, sample: Option<Rgba>, mods: Modifiers) {
    if tool == Tool::Move {
        app.pixel.glyph = None;
        super::set_cursor(app, ctx, CursorIcon::Move);
        return;
    }
    let badge = match (tool, mods.shift, mods.alt) {
        (Tool::Marquee | Tool::Lasso | Tool::Wand, true, false) => Some(Badge::Add),
        (Tool::Marquee | Tool::Lasso | Tool::Wand, false, true) => Some(Badge::Subtract),
        _ => None,
    };
    app.pixel.glyph = Some(Glyph { tool, at, sample, badge, on_board: true });
    super::set_cursor(app, ctx, CursorIcon::None);
}

/// The pointer over the page, off the board: the arrow, except the eyedropper, which still picks.
pub(crate) fn off_board(app: &mut FigApp, ctx: &egui::Context, tool: Tool, at: Pos2) {
    if tool == Tool::Eyedropper {
        app.pixel.glyph = Some(Glyph { tool, at, sample: None, badge: None, on_board: false });
        super::set_cursor(app, ctx, CursorIcon::None);
    } else {
        app.pixel.glyph = None;
        super::set_cursor(app, ctx, CursorIcon::Default);
    }
}

/// Draws the pointer asked for this frame; `zoom` is how many screen points an art pixel spans.
pub(crate) fn draw(app: &FigApp, painter: &Painter, zoom: f32) {
    let Some(g) = app.pixel.glyph else { return };
    // How many screen points the brush's footprint spans (one art pixel for the tools without a brush).
    let footprint = if matches!(g.tool, Tool::Pencil | Tool::Eraser | Tool::Replace) { app.pixel.brush.size as f32 * zoom } else { zoom };
    // Over the canvas but not over the editor's own board, or over a panel, nothing is drawn.
    if !painter.clip_rect().contains(g.at) {
        return;
    }
    let ctx = painter.ctx();
    let top = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("graybox_pixel_cursor")));
    let brush_tool = matches!(g.tool, Tool::Pencil | Tool::Eraser | Tool::Replace);
    // The tools that point at a spot get a crosshair whatever the zoom; the brush tools only when
    // their footprint is too small to see.
    if g.on_board && (!brush_tool || footprint < SMALL) {
        crosshair(&top, g.at);
    }
    let corner = g.at + vec2(9.0, 9.0);
    if g.tool == Tool::Eyedropper
        && let Some(c) = g.sample
    {
        ring(&top, corner + vec2(8.0, 8.0), c);
    }
    icon(&top, corner, g.tool.icon());
    if let Some(b) = g.badge {
        badge(&top, corner + vec2(18.0, 4.0), b);
    }
}

/// A line through `pts` with the light edge under it.
fn line(painter: &Painter, pts: &[Pos2]) {
    painter.add(Shape::line(pts.to_vec(), Stroke::new(3.5, EDGE)));
    painter.add(Shape::line(pts.to_vec(), Stroke::new(1.5, INK)));
}

/// Four arms round the hot spot, open at the middle so the pixel it points at stays visible.
fn crosshair(painter: &Painter, at: Pos2) {
    for (a, b) in
        [(vec2(-8.0, 0.0), vec2(-2.5, 0.0)), (vec2(2.5, 0.0), vec2(8.0, 0.0)), (vec2(0.0, -8.0), vec2(0.0, -2.5)), (vec2(0.0, 2.5), vec2(0.0, 8.0))]
    {
        line(painter, &[at + a, at + b]);
    }
}

/// `icon` in a 16 px box at `min`, with the light edge around it.
fn icon(painter: &Painter, min: Pos2, icon: icons::Icon) {
    let r = egui::Rect::from_min_size(min, vec2(16.0, 16.0));
    for d in [vec2(-1.0, 0.0), vec2(1.0, 0.0), vec2(0.0, -1.0), vec2(0.0, 1.0)] {
        icons::paint(painter, r.translate(d), icon, EDGE);
    }
    icons::paint(painter, r, icon, INK);
}

/// A ring in the colour the eyedropper would take.
fn ring(painter: &Painter, c: Pos2, color: Rgba) {
    painter.circle_stroke(c, 11.0, Stroke::new(6.0, EDGE));
    painter.circle_stroke(c, 11.0, Stroke::new(4.5, INK));
    painter.circle_stroke(c, 11.0, Stroke::new(3.0, Color32::from_rgb(color[0], color[1], color[2])));
}

/// A + or − beside the glyph.
fn badge(painter: &Painter, c: Pos2, b: Badge) {
    line(painter, &[c - vec2(3.5, 0.0), c + vec2(3.5, 0.0)]);
    if b == Badge::Add {
        line(painter, &[c - vec2(0.0, 3.5), c + vec2(0.0, 3.5)]);
    }
}
