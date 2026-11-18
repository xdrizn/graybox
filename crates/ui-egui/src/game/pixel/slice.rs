//! 9-slice cuts in Pixel mode (G16.9). The board is the source tile: the cuts are four lines on the
//! board, each a whole number of art pixels from its own edge. They are drawn over the art, the
//! parts that repeat or stretch lightly tinted, and are moved by tabs just outside the board (right
//! of its right side for the horizontal cuts, under its bottom for the vertical ones), so drawing
//! on the board is never taken over by a guide. A drag shows where the cut will land; letting go
//! is one undo step. Turning 9-slice on and off is the pill's button.

use egui::{Color32, CursorIcon, Pos2, Rect, Shape, Stroke, vec2};
use figcraft_doc::NodeId;
use figcraft_doc::nine_slice::NineSlice;
use figcraft_pixel::Sprite;
use serde_json::json;

use super::{Gesture, art_to_page, art_to_screen};
use crate::FigApp;

/// How far outside the board's edge a tab starts (screen points): past the board's own side handle.
const GAP: f32 = 14.0;
/// A tab's length along its edge and its depth away from it.
const LONG: f32 = 18.0;
const DEEP: f32 = 10.0;

/// The cuts as art pixels from their edges: top, right, bottom, left. None: not 9-sliced.
fn cuts(app: &FigApp, id: NodeId, sprite: &Sprite) -> Option<[f64; 4]> {
    let n = app.session.doc().ok()?.node(id)?;
    let s = NineSlice::of(n)?;
    let k = f64::from(sprite.scale.max(1));
    Some(s.insets.map(|v| if v.is_finite() { v / k } else { 0.0 }))
}

/// Where cut `side` (0 top, 1 right, 2 bottom, 3 left) lies in art pixels of the board, as the two
/// ends of its line.
fn line(side: usize, [t, r, b, l]: [f64; 4], (w, h): (f64, f64)) -> [(f64, f64); 2] {
    match side {
        0 => [(0.0, t), (w, t)],
        1 => [(w - r, 0.0), (w - r, h)],
        2 => [(0.0, h - b), (w, h - b)],
        _ => [(l, 0.0), (l, h)],
    }
}

/// The tab that moves cut `side`.
fn tab(app: &FigApp, xf: figcraft_geom::Affine, side: usize, cuts: [f64; 4], size: (f64, f64)) -> Rect {
    let [from, _] = line(side, cuts, size);
    let (w, h) = size;
    if side % 2 == 1 {
        // A vertical cut: its tab hangs under the bottom side.
        let at = art_to_screen(app, xf, from.0, h);
        Rect::from_center_size(at + vec2(0.0, GAP + DEEP / 2.0), vec2(LONG, DEEP))
    } else {
        let at = art_to_screen(app, xf, w, from.1);
        Rect::from_center_size(at + vec2(GAP + DEEP / 2.0, 0.0), vec2(DEEP, LONG))
    }
}

fn cursor(side: usize) -> CursorIcon {
    if side.is_multiple_of(2) { CursorIcon::ResizeVertical } else { CursorIcon::ResizeHorizontal }
}

/// The cuts (page units, top, right, bottom, left) a drag of cut `side` to screen point `to` gives:
/// the cut lands on a whole art pixel, within the board and clear of the opposite cut.
fn dragged(app: &FigApp, id: NodeId, sprite: &Sprite, side: usize, to: Pos2) -> Option<[f64; 4]> {
    let xf = art_to_page(app, id, sprite)?;
    if xf.determinant().abs() < 1e-12 {
        return None;
    }
    let p = xf.inverse() * app.to_page(to);
    if !(p.x.is_finite() && p.y.is_finite()) {
        return None;
    }
    let mut a = cuts(app, id, sprite)?;
    let (w, h) = (f64::from(sprite.width), f64::from(sprite.height));
    let [t, r, b, l] = a;
    match side {
        0 => a[0] = p.y.round().clamp(0.0, h - b),
        1 => a[1] = (w - p.x).round().clamp(0.0, w - l),
        2 => a[2] = (h - p.y).round().clamp(0.0, h - t),
        _ => a[3] = p.x.round().clamp(0.0, w - r),
    }
    let k = f64::from(sprite.scale.max(1));
    Some(a.map(|v| v * k))
}

/// A press, drag or release on a cut's tab. True when it took the pointer.
pub(super) fn pointer(
    app: &mut FigApp,
    ui: &egui::Ui,
    resp: &egui::Response,
    pos: Pos2,
    id: NodeId,
    sprite: &Sprite,
    pressed: bool,
    down: bool,
) -> bool {
    let Some(a) = cuts(app, id, sprite) else {
        if matches!(app.pixel.gesture, Some(Gesture::Cut { .. })) {
            app.pixel.gesture = None;
        }
        return false;
    };
    if let Some(Gesture::Cut { side, .. }) = app.pixel.gesture.clone() {
        super::set_cursor(app, ui.ctx(), cursor(side));
        if down {
            app.pixel.gesture = Some(Gesture::Cut { side, to: pos });
            return true;
        }
        app.pixel.gesture = None;
        if let Some(insets) = dragged(app, id, sprite, side, pos) {
            app.run("game.nineSlice.set", json!({"ids": [id.0], "insets": insets}));
        }
        return true;
    }
    if app.pixel.gesture.is_some() || !resp.hovered() {
        return false;
    }
    let Some(xf) = art_to_page(app, id, sprite) else { return false };
    let size = (f64::from(sprite.width), f64::from(sprite.height));
    let Some(side) = (0..4).find(|s| tab(app, xf, *s, a, size).expand(2.0).contains(pos)) else { return false };
    super::set_cursor(app, ui.ctx(), cursor(side));
    if pressed {
        app.pixel.gesture = Some(Gesture::Cut { side, to: pos });
    }
    true
}

/// The four corners of the board's box `[x0, y0, x1, y1]` (art pixels) on screen.
fn quad(app: &FigApp, xf: figcraft_geom::Affine, [x0, y0, x1, y1]: [f64; 4]) -> Vec<Pos2> {
    vec![art_to_screen(app, xf, x0, y0), art_to_screen(app, xf, x1, y0), art_to_screen(app, xf, x1, y1), art_to_screen(app, xf, x0, y1)]
}

/// The cuts over the board: the tinted parts that repeat or stretch, the dashed lines and the tabs.
/// While a tab is dragged the line shows where the cut will land.
pub(super) fn draw(app: &FigApp, painter: &egui::Painter, id: NodeId, sprite: &Sprite) {
    let Some(mut a) = cuts(app, id, sprite) else { return };
    let Some(xf) = art_to_page(app, id, sprite) else { return };
    let k = f64::from(sprite.scale.max(1));
    let moving = match &app.pixel.gesture {
        Some(Gesture::Cut { side, to }) => dragged(app, id, sprite, *side, *to).map(|v| (*side, v.map(|x| x / k))),
        _ => None,
    };
    if let Some((_, v)) = moving {
        a = v;
    }
    let size = (f64::from(sprite.width), f64::from(sprite.height));
    let [t, r, b, l] = a;
    let (w, h) = size;
    let accent = crate::theme::canvas_accent(painter.ctx());
    // The edges and the middle repeat or stretch; the four corners never change.
    let tint = accent.gamma_multiply(0.16);
    for piece in [[l, 0.0, w - r, t], [l, h - b, w - r, h], [0.0, t, l, h - b], [w - r, t, w, h - b], [l, t, w - r, h - b]] {
        if piece[2] > piece[0] && piece[3] > piece[1] {
            painter.add(Shape::convex_polygon(quad(app, xf, piece), tint, Stroke::NONE));
        }
    }
    for side in 0..4 {
        let [p, q] = line(side, a, size);
        let hot = moving.is_some_and(|(s, _)| s == side);
        let pts = [art_to_screen(app, xf, p.0, p.1), art_to_screen(app, xf, q.0, q.1)];
        painter.add(Shape::dashed_line(&pts, Stroke::new(if hot { 2.0 } else { 1.0 }, accent), 5.0, 3.0));
        let r = tab(app, xf, side, a, size);
        painter.rect_filled(r, egui::CornerRadius::same(3), if hot { accent } else { accent.gamma_multiply(0.75) });
        // A short bar across the tab, pointing the way it moves.
        let c = r.center();
        let (dx, dy) = if side.is_multiple_of(2) { (0.0, 3.0) } else { (3.0, 0.0) };
        painter.line_segment([c - vec2(dx, dy), c + vec2(dx, dy)], Stroke::new(1.5, Color32::WHITE));
    }
    if let Some((side, v)) = moving {
        // What the dragged cut is, in art pixels, beside its tab.
        let n = v.get(side).copied().unwrap_or(0.0).round() as i64;
        let r = tab(app, xf, side, a, size);
        let galley = painter.layout_no_wrap(n.to_string(), crate::theme::regular(11.0), Color32::WHITE);
        let at = if side.is_multiple_of(2) {
            r.right_center() + vec2(6.0, -galley.size().y / 2.0)
        } else {
            r.center_bottom() + vec2(-galley.size().x / 2.0, 4.0)
        };
        let bg = Rect::from_min_size(at - vec2(4.0, 2.0), galley.size() + vec2(8.0, 4.0));
        painter.rect_filled(bg, egui::CornerRadius::same(4), accent);
        painter.galley(at, galley, Color32::WHITE);
    }
}

/// The screen point of the middle of tab `side` of the sprite open on `id` (tests).
#[cfg(test)]
pub(super) fn tab_center(app: &FigApp, id: NodeId, sprite: &Sprite, side: usize) -> Option<Pos2> {
    let a = cuts(app, id, sprite)?;
    let xf = art_to_page(app, id, sprite)?;
    Some(tab(app, xf, side, a, (f64::from(sprite.width), f64::from(sprite.height))).center())
}
