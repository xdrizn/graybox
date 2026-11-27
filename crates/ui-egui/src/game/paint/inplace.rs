//! The open layer drawn in its place (G18.6): clipped as the document clips it and behind what is
//! in front of it, while its picture is still the live one drawn over the canvas.
//!
//! The page inside the layer's box is drawn three times by the document's own renderer: with the
//! layer empty, with it all black and with it all white. With ordinary blending between the layer
//! and the screen, what the screen shows is linear in the layer's colour, so the three pictures say
//! all there is to know: how much of the layer reaches the screen (white less black), what is in
//! front of it or shows instead of it (black), and what shows through it (empty less black). They
//! are kept as two pictures, one drawn under the live picture and one over it; three plain quads
//! then show the page as it will be once the stroke is stored.
//!
//! The pictures are made again when the view or the rest of the document changes, never for the
//! strokes painted on the layer itself.
//!
//! A layer with a blend mode of its own, or with layers clipped to it, needs more than quads: its
//! own picture is then given what the page gives it, pixel by pixel ([`super::dress`]), from what
//! is behind it (the first of the two pictures) and from the clipped layers alone (two more
//! drawings of the page, with them over the layer all black and all white).

use std::sync::Arc;
use std::time::Duration;

use egui::{Color32, ColorImage, Pos2, Rect, TextureHandle, TextureOptions, pos2};
use figcraft_color::{BlendMode, Color, ColorProfile, Paint};
use figcraft_doc::paint_tiles::{Clip, clip};
use figcraft_doc::{Document, NodeId, NodeKind};
use figcraft_paint::PaintLayer;
use figcraft_render::{Options, View};
use web_time::Instant;

use super::dress::Dress;
use crate::FigApp;
use crate::theme::Tokens;

/// How long the view stands still before the pictures are made for it.
const STILL: Duration = Duration::from_millis(120);
/// How far past the canvas's edge the pictures reach (screen points): a short pan needs no new
/// ones.
const MARGIN: f32 = 160.0;
/// The pictures' largest side, in device pixels.
const MOST: usize = 8192;

/// What the pictures were made for, besides the document and the part of the page they show.
#[derive(Clone, PartialEq)]
struct Key {
    file: u64,
    page: NodeId,
    /// Device pixels a page unit (the bits of it).
    scale: u64,
    solo: Option<NodeId>,
    fonts: u64,
}

/// The two pictures of the page around layer `id`.
struct Patches {
    id: NodeId,
    /// The document they show (its address).
    doc: usize,
    key: Key,
    /// The part of the page they cover (left, top, right, bottom).
    area: [f64; 4],
    under: TextureHandle,
    over: TextureHandle,
    /// What the layer's own picture is given before it is drawn, and which making of the
    /// pictures it is from.
    dress: Option<(Dress, u64)>,
}

/// The open layer's place on the page: the pictures drawn under and over its own.
#[derive(Default)]
pub(crate) struct Place {
    patches: Option<Patches>,
    /// The view last seen, and since when.
    seen: Option<([u64; 3], Instant)>,
    /// The layer and the document the pictures could not be made for: not tried again.
    failed: Option<(NodeId, usize)>,
    /// How many times the pictures were made, and how long the last time took (ms).
    pub(crate) made: u32,
    pub(crate) took_ms: f32,
}

impl Place {
    /// Whether pictures are held now.
    #[cfg(test)]
    pub(crate) fn holds(&self) -> bool {
        self.patches.is_some()
    }
}

/// The document being edited (its address): it changes with every change.
pub(super) fn doc_of(app: &FigApp) -> Option<usize> {
    app.session.ds().ok().map(|ds| Arc::as_ptr(&ds.doc) as usize)
}

/// Notes that the document went from `before` to what it is now by a stroke stored on layer `id`:
/// the pictures around that layer show the new document as well.
pub(super) fn kept(app: &mut FigApp, id: NodeId, before: Option<usize>) {
    let now = doc_of(app);
    if let (Some(p), Some(now)) = (&mut app.paint.place.patches, now)
        && p.id == id
        && Some(p.doc) == before
    {
        p.doc = now;
    }
}

/// Lets go of the pictures unless they are around one of `ids`.
pub(super) fn keep_only(app: &mut FigApp, ids: [Option<NodeId>; 2]) {
    if app.paint.place.patches.as_ref().is_some_and(|p| !ids.contains(&Some(p.id))) {
        app.paint.place.patches = None;
    }
}

/// What layer `id`'s own picture is to be given now, and a number that changes when that does
/// (none: its picture is drawn as it is).
pub(super) fn dress(app: &FigApp, id: NodeId) -> Option<(&Dress, u64)> {
    app.paint.place.patches.as_ref().filter(|p| p.id == id)?.dress.as_ref().map(|(dress, made)| (dress, *made))
}

/// Layer `id`'s own blend mode, when it has one that the pictures can show: not Normal, and
/// blending with the page itself. Inside a layer that is drawn apart first (one with a blend
/// mode, an opacity, effects or a mask of its own) it blends with that layer's contents only,
/// which the pictures of the page don't tell: it is then shown as Normal, as before.
fn own_blend(doc: &Document, id: NodeId) -> Option<BlendMode> {
    let n = doc.node(id)?;
    if matches!(n.blend, BlendMode::Normal | BlendMode::PassThrough) {
        return None;
    }
    let mut at = n.parent;
    while let Some(up) = at.and_then(|p| doc.node(p)).filter(|up| !up.is_page()) {
        let plain = up.blend == BlendMode::PassThrough && up.opacity >= 1.0 && up.effects.is_empty() && !up.is_mask;
        if !plain {
            return None;
        }
        at = up.parent;
    }
    Some(n.blend)
}

/// The layers clipped to layer `id`: they show through its picture, which is the live one.
fn riders(doc: &Document, id: NodeId) -> Vec<NodeId> {
    let Some(parent) = doc.node(id).and_then(|n| n.parent).and_then(|p| doc.node(p)) else { return vec![] };
    parent.paint_order().filter(|c| doc.node(*c).is_some_and(|n| matches!(clip(doc, n), Clip::By(base) if base == id))).collect()
}

/// `doc` with layer `id`'s picture empty (`ink` none) or all of one colour, as the pictures of the
/// page around it need it: without its effects, blending as Normal, flat, and without the layers
/// clipped to it unless `clipped`; at full opacity when `whole` (its opacity is then worked into
/// its own picture, see [`super::dress`]).
fn variant(doc: &Document, id: NodeId, ink: Option<Color>, clipped: bool, whole: bool) -> Option<Document> {
    let mut d = doc.clone();
    for rider in riders(doc, id).into_iter().filter(|_| !clipped) {
        if let Some(n) = d.node_mut(rider) {
            n.visible = false;
        }
    }
    let n = d.node_mut(id)?;
    PaintLayer::load(&n.plugin_data)?.cleared().save(&mut n.plugin_data);
    n.plugin_data.remove(figcraft_doc::tilt::KEY);
    n.effects.clear();
    if whole {
        n.opacity = 1.0;
    }
    if n.blend != BlendMode::PassThrough {
        n.blend = BlendMode::Normal;
    }
    if let Some(ink) = ink {
        n.fills.push(Paint::solid(ink));
    }
    Some(d)
}

/// What goes under and over the layer's own picture, from the page drawn with the layer empty
/// (`empty`), all black (`black`) and all white (`white`): opaque RGBA pictures of one size.
/// Drawn under the layer's picture, the first is what shows through it; drawn over it, the second
/// hides what of it does not show and adds what is in front. None when the sizes differ.
pub(crate) fn compose(empty: &[u8], black: &[u8], white: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    if empty.len() != black.len() || empty.len() != white.len() || !empty.len().is_multiple_of(4) {
        return None;
    }
    let (mut under, mut over) = (Vec::with_capacity(empty.len()), Vec::with_capacity(empty.len()));
    let pixels = empty.as_chunks::<4>().0.iter().zip(black.as_chunks::<4>().0).zip(white.as_chunks::<4>().0);
    for ((n, b), w) in pixels {
        // How much of the layer's own colour reaches the screen here (0 to 255).
        let through = (0..3).map(|c| u32::from(w.get(c).copied().unwrap_or(0).saturating_sub(b.get(c).copied().unwrap_or(0)))).sum::<u32>();
        let through = ((through + 1) / 3).min(255);
        let cover = (255 - through) as u8;
        for (n, b) in n.iter().zip(b).take(3) {
            over.push((*b).min(cover));
            let behind = u32::from(n.saturating_sub(*b));
            under.push((behind * 255 + through / 2).checked_div(through).map_or(*n, |v| v.min(255) as u8));
        }
        over.push(cover);
        under.push(255);
    }
    Some((under, over))
}

/// What [`pictures`] gives: the view, the bytes under and over, and the dress.
pub(crate) type Pictures = (View, Vec<u8>, Vec<u8>, Option<Dress>);

/// The two pictures for the part `want` of the screen (screen points), at `scale` device pixels a
/// page unit: the view they show, their premultiplied RGBA bytes, under and over, and what the
/// layer's own picture is to be given when that is more than nothing.
pub(crate) fn pictures(app: &FigApp, ctx: &egui::Context, id: NodeId, scale: f64, solo: Option<NodeId>, want: Rect) -> Option<Pictures> {
    let ds = app.session.ds().ok()?;
    let ppp = ctx.pixels_per_point();
    let most = ctx.input(|i| i.max_texture_side).min(MOST) as f32;
    // From a whole device pixel, as the canvas's own picture is.
    let min = pos2((want.min.x * ppp).floor() / ppp, (want.min.y * ppp).floor() / ppp);
    let side = |to: f32, from: f32| ((to - from) * ppp).ceil().clamp(1.0, most) as u32;
    let origin = app.to_page(min);
    let view = View { origin: (origin.x, origin.y), scale, width: side(want.max.x, min.x), height: side(want.max.y, min.y) };
    // The document the canvas draws (a preview of another mode's included).
    let source = app.paint.hidden.view.as_ref().map_or_else(|| ds.doc.clone(), |(asked, _)| asked.clone());
    let t = Tokens::get(ctx);
    let bg = match source.node(ds.page).map(|n| &n.kind) {
        Some(NodeKind::Page { background, .. }) => crate::theme::doc_c32(ctx, *background),
        _ => t.canvas,
    };
    let opts = Options { solo, lod: true, magnified_image_pixels: true, dots: crate::board_bar::dots(app, bg, &t), ..Default::default() };
    // What the layer's own picture is given: the layers clipped to it, and its blend mode.
    let blend = own_blend(&source, id);
    let given = blend.is_some() || !riders(&source, id).is_empty();
    let shot = |ink: Option<Color>, clipped: bool| figcraft_render::render_view(&variant(&source, id, ink, clipped, given)?, ds.page, &view, &opts);
    let (empty, black, white) = (shot(None, false)?, shot(Some(Color::BLACK), false)?, shot(Some(Color::WHITE), false)?);
    let (mut under, mut over) = compose(empty.data(), black.data(), white.data())?;
    let clipped = if riders(&source, id).is_empty() {
        None
    } else {
        let (black_with, white_with) = (shot(Some(Color::BLACK), true)?, shot(Some(Color::WHITE), true)?);
        super::dress::riders_alone(black.data(), white.data(), black_with.data(), white_with.data())
    };
    let shown = View { width: empty.width(), height: empty.height(), ..view };
    let opacity = source.node(id).map_or(1.0, |n| if n.opacity.is_finite() { n.opacity.clamp(0.0, 1.0) } else { 1.0 });
    let dress = given.then(|| Dress {
        view: shown.clone(),
        blend,
        behind: if blend.is_some() { under.clone() } else { Vec::new() },
        riders: clipped,
        opacity,
    });
    if !source.color_profile.is_srgb() {
        let to_screen = source.color_profile.conversion_to(ColorProfile::Srgb);
        to_screen.apply_pixels(&mut under);
        to_screen.apply_pixels(&mut over);
    }
    Some((shown, under, over, dress))
}

/// What the pictures are made for now, the document's address and the view; none where the layer
/// is drawn over everything as before: the canvas shows outlines, whole pixels or a proof, or the
/// layer or a layer it is in is hidden (it is painted on all the same).
fn wanted(app: &FigApp, ctx: &egui::Context, id: NodeId) -> Option<(Key, usize, [u64; 3])> {
    let ds = app.session.ds().ok()?;
    let v = &ds.view;
    if v.pixel_preview_scale().is_some() || v.outlines || v.outlines_selection || (v.proof_srgb && !ds.doc.color_profile.is_srgb()) {
        return None;
    }
    let mut at = Some(id);
    while let Some(n) = at.and_then(|n| ds.doc.node(n)) {
        if !n.visible {
            return None;
        }
        at = n.parent;
    }
    let scale = v.zoom * f64::from(ctx.pixels_per_point());
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let (x, y) = v.origin();
    let key = Key { file: ds.uid, page: ds.page, scale: scale.to_bits(), solo: ds.focused(), fonts: figcraft_text::layout_generation() };
    Some((key, Arc::as_ptr(&ds.doc) as usize, [x.to_bits(), y.to_bits(), v.zoom.to_bits()]))
}

/// Where the part `area` of the page is on screen.
fn on_screen(app: &FigApp, area: [f64; 4]) -> Rect {
    let [x0, y0, x1, y1] = area;
    Rect::from_min_max(app.to_screen(x0, y0), app.to_screen(x1, y1))
}

/// One of the two pictures around layer `id`, drawn where it belongs; false when there is none.
fn patch(app: &FigApp, painter: &egui::Painter, id: NodeId, over: bool) -> bool {
    let Some(p) = app.paint.place.patches.as_ref().filter(|p| p.id == id) else { return false };
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    painter.image(if over { p.over.id() } else { p.under.id() }, on_screen(app, p.area), uv, Color32::WHITE);
    true
}

/// Makes the pictures around layer `id`, whose box on screen is `q`, when they are not the ones
/// for the page as it is. Before the layer's own picture is brought up to date: that may be
/// given what the pictures say ([`dress`]).
pub(super) fn ready(app: &mut FigApp, ctx: &egui::Context, id: NodeId, q: &[Pos2; 4]) {
    let ctx = ctx.clone();
    let Some((key, doc, view)) = wanted(app, &ctx, id) else {
        app.paint.place.patches = None;
        return;
    };
    let now = Instant::now();
    if app.paint.place.seen.as_ref().is_none_or(|(seen, _)| *seen != view) {
        app.paint.place.seen = Some((view, now));
    }
    let still = app.paint.place.seen.as_ref().is_some_and(|(_, since)| now.duration_since(*since) >= STILL);
    let whole = Rect::from_points(q);
    let shown = whole.intersect(app.canvas.rect);
    if !shown.is_positive() {
        return;
    }
    // (the same page; at the same size and reaching all of the layer that shows)
    let state = app.paint.place.patches.as_ref().filter(|p| p.id == id).map(|p| {
        let page = p.doc == doc && Key { scale: key.scale, ..p.key.clone() } == key;
        let have = on_screen(app, p.area).expand(0.5);
        (page, p.key.scale == key.scale && have.contains_rect(shown))
    });
    let make = match state {
        None => app.paint.place.failed != Some((id, doc)),
        Some((true, true)) => false,
        // Not under a stroke; a view on its way somewhere is waited for.
        Some((page, _)) => app.paint.drawing.is_none() && (still || !page),
    };
    if make {
        let started = Instant::now();
        let want = whole.intersect(app.canvas.rect.expand(MARGIN));
        let count = u64::from(app.paint.place.made) + 1;
        let made = pictures(app, &ctx, id, f64::from_bits(key.scale), key.solo, want).and_then(|(view, under, over, dress)| {
            let size = [view.width as usize, view.height as usize];
            let image = |bytes: &[u8]| (bytes.len() == size[0] * size[1] * 4).then(|| ColorImage::from_rgba_premultiplied(size, bytes));
            let (x, y) = view.origin;
            let area = [x, y, x + f64::from(view.width) / view.scale, y + f64::from(view.height) / view.scale];
            let under = ctx.load_texture("graybox-paint-under", image(&under)?, TextureOptions::LINEAR);
            let over = ctx.load_texture("graybox-paint-over", image(&over)?, TextureOptions::LINEAR);
            Some(Patches { id, doc, key, area, under, over, dress: dress.map(|d| (d, count)) })
        });
        let place = &mut app.paint.place;
        place.made += 1;
        place.took_ms = started.elapsed().as_secs_f32() * 1000.0;
        if let Some(p) = &made {
            let [w, h] = p.under.size();
            log::info!("paint: the page around the open layer drawn in {:.1} ms ({w}×{h})", place.took_ms);
        }
        place.failed = made.is_none().then_some((id, doc));
        place.patches = made;
    } else if state != Some((true, true)) {
        ctx.request_repaint_after(STILL);
    }
}

/// What is behind layer `id`, drawn before the layer's own picture. False when the layer has no
/// such pictures ([`ready`] makes them): its own is then drawn over everything, with its opacity.
pub(super) fn under(app: &FigApp, painter: &egui::Painter, id: NodeId) -> bool {
    patch(app, painter, id, false)
}

/// What is behind layer `id` as it was last drawn, for a layer no longer open.
pub(super) fn under_kept(app: &FigApp, painter: &egui::Painter, id: NodeId) -> bool {
    patch(app, painter, id, false)
}

/// What is in front of layer `id`, and what hides the parts of it that do not show, drawn after
/// the layer's own picture.
pub(super) fn over(app: &FigApp, painter: &egui::Painter, id: NodeId) {
    patch(app, painter, id, true);
}
