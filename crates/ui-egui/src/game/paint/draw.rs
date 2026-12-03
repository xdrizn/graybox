//! Paint mode on the canvas: the open layer's picture, live (only the part a frame changed is read
//! back and uploaded) and in its place among the other layers ([`super::inplace`]); its edge; the brush under the pointer; strokes still waiting for the
//! renderer, as plain lines with a notice; the box of a painting being dragged out.

use egui::epaint::{Mesh, Vertex};
use egui::{Align2, Color32, ColorImage, CornerRadius, Pos2, Rect, Shape, Stroke, TextureOptions, pos2, vec2};
use figcraft_doc::NodeId;
use figcraft_geom::{Affine, Point};
use figcraft_paint::PaintLayer;
use web_time::Instant;

use super::dress::Dress;
use super::{Job, Mode, Open, Progress, Tool, layer_of, leave, settle, sync, to_page, union, zoom_of};
use crate::FigApp;
use crate::theme::Tokens;

/// Device pixels a pixel of the layer must span before it shows as a hard square, as the canvas
/// draws images.
const PIXELS_SHOWN_FROM: f32 = 2.0;

/// Paint mode's drawing over the canvas. True while the mode is on (the selection's handles are
/// then not drawn).
pub(crate) fn draw(app: &mut FigApp, painter: &egui::Painter) -> bool {
    // (what the owner's "it feels heavy" is checked against: G20.9)
    if matches!(app.paint.mode, Mode::Edit(_)) && app.ui.frame_ms > 20.0 {
        log::info!("paint: a frame in Paint mode took {:.1} ms to build", app.ui.frame_ms);
    }
    settle(app);
    super::select::tick(app, painter.ctx());
    super::float::settle(app);
    app.paint.watch_canvas(app.canvas.preview_latency_ms, app.canvas.refine_latency_ms);
    sync(app);
    lingering(app, painter);
    // The renderer is watched while something waits for it.
    let waits = super::waits(app) || (matches!(app.paint.mode, Mode::Edit(_)) && app.paint.open.is_none());
    if waits {
        painter.ctx().request_repaint_after(std::time::Duration::from_millis(50));
    }
    let on = match app.paint.mode {
        Mode::Off => {
            super::steady::draw_pencil(app, painter);
            false
        }
        Mode::New => {
            draw_new(app, painter);
            true
        }
        Mode::Edit(id) => {
            draw_edit(app, painter, id);
            true
        }
    };
    // A painting with strokes still to be painted never looks empty: they show as their lines.
    let t = Tokens::get(painter.ctx());
    for (stroke, xf, zoom) in waiting_elsewhere(app) {
        waiting_line(app, painter, xf, zoom, stroke, &t);
    }
    let open = match app.paint.mode {
        Mode::Edit(id) => Some(id),
        _ => None,
    };
    let left = app.paint.linger.as_ref().map(|(open, _)| open.id);
    super::inplace::keep_only(app, [open, left]);
    on
}

/// A textured quad: `q` (top left, top right, bottom right, bottom left) showing the whole texture.
pub(super) fn quad(tex: egui::TextureId, q: [Pos2; 4], tint: Color32) -> Shape {
    let mut m = Mesh::with_texture(tex);
    let uvs = [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)];
    for (pos, uv) in q.iter().zip(uvs) {
        m.vertices.push(Vertex { pos: *pos, uv, color: tint });
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    Shape::mesh(m)
}

/// The layer's box on screen (top left, top right, bottom right, bottom left).
fn corners(app: &FigApp, xf: Affine, layer: &PaintLayer) -> [Pos2; 4] {
    let (w, h) = (f64::from(layer.width), f64::from(layer.height));
    [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].map(|(x, y)| {
        let p = xf * Point::new(x, y);
        app.to_screen(p.x, p.y)
    })
}

/// What the layer's own opacity does to its picture.
fn tint(app: &FigApp, id: NodeId) -> Color32 {
    let opacity = app.session.doc().ok().and_then(|d| d.node(id)).map_or(1.0, |n| n.opacity);
    Color32::WHITE.gamma_multiply(if opacity.is_finite() { opacity.clamp(0.0, 1.0) } else { 1.0 })
}

/// The layer just left stays drawn until the canvas's own picture shows it again.
fn lingering(app: &mut FigApp, painter: &egui::Painter) {
    let Some((mut open, since)) = app.paint.linger.take() else { return };
    if app.paint.caught_up(since) || matches!(app.paint.mode, Mode::Edit(id) if id == open.id) {
        return;
    }
    let Some(xf) = to_page(app, open.id, &open.synced) else { return };
    // (a piece that landed as the layer was left: its picture is brought up to it)
    if open.stale.is_some() {
        let dress = super::inplace::dress(app, open.id).filter(|_| open.dressed != 0).map(|(dress, made)| (dress, made, xf));
        let nearest = open.nearest;
        let _ = show(painter.ctx(), &mut open, nearest, dress);
    }
    if let Some(tex) = &open.texture {
        let placed = super::inplace::under_kept(app, painter, open.id);
        painter.add(quad(tex.id(), corners(app, xf, &open.synced), if placed { Color32::WHITE } else { tint(app, open.id) }));
        super::inplace::over(app, painter, open.id);
    }
    app.paint.linger = Some((open, since));
    painter.ctx().request_repaint();
}

/// Brings `open`'s picture up to what its board shows: the whole of it the first time (or when it
/// changes between smooth and hard pixels), else the part that changed.
///
/// With `dress` (what the page gives the layer: its blend mode, the layers clipped to it; the
/// number of its making; the layer's pixels to the page) the picture is given that on its way,
/// and brought up whole again whenever the making changes.
///
/// What showing a changed part took (G20.9): its reading back, dressing and upload in
/// milliseconds, and its pixels.
fn show(ctx: &egui::Context, open: &mut Open, nearest: bool, dress: Option<(&Dress, u64, Affine)>) -> Result<Option<[f32; 4]>, String> {
    if let Some(owed) = open.board.settle() {
        open.stale = union(open.stale, owed);
        open.touched.note(owed, open.synced.origin());
        ctx.request_repaint();
    }
    let options = if nearest { TextureOptions::NEAREST } else { TextureOptions::LINEAR };
    let image = |at: figcraft_paint::Rect, bytes: &[u8]| {
        let size = [at.width as usize, at.height as usize];
        (bytes.len() == size[0] * size[1] * 4).then(|| ColorImage::from_rgba_premultiplied(size, bytes))
    };
    let odd = || "the renderer gave back a picture of another size".to_string();
    let making = dress.map_or(0, |(_, made, _)| made);
    let dressed = |at: figcraft_paint::Rect, mut bytes: Vec<u8>| {
        if let Some((dress, _, to_page)) = dress {
            dress.apply(at, &mut bytes, to_page);
        }
        bytes
    };
    if open.texture.is_none() || open.nearest != nearest || open.dressed != making {
        let whole = open.synced.bounds();
        let most = ctx.input(|i| i.max_texture_side);
        if whole.width as usize > most || whole.height as usize > most {
            return Err(format!("it is larger than this GPU shows ({most} pixels a side)"));
        }
        let started = Instant::now();
        let (at, bytes) = open.board.shown(whole)?;
        let read = started.elapsed().as_secs_f32() * 1000.0;
        let bytes = dressed(at, bytes);
        if dress.is_some() {
            let all = started.elapsed().as_secs_f32() * 1000.0;
            log::info!(
                "paint: the open layer's picture ({}×{}) read in {read:.1} ms and given what the page gives it in {:.1} ms",
                at.width,
                at.height,
                all - read
            );
        }
        let image = image(at, &bytes).filter(|_| at == whole).ok_or_else(odd)?;
        match &mut open.texture {
            Some(t) => t.set(image, options),
            None => open.texture = Some(ctx.load_texture("graybox-paint-layer", image, options)),
        }
        open.nearest = nearest;
        open.dressed = making;
        open.stale = None;
        open.fresh.clear();
        return Ok(None);
    }
    let mut took = None;
    if let Some(stale) = open.stale.take() {
        let started = Instant::now();
        let (at, bytes) = open.board.shown(stale)?;
        let read = started.elapsed().as_secs_f32() * 1000.0;
        let bytes = dressed(at, bytes);
        let dressed_at = started.elapsed().as_secs_f32() * 1000.0;
        if !at.is_empty()
            && let Some(t) = &mut open.texture
        {
            t.set_partial([at.x as usize, at.y as usize], image(at, &bytes).ok_or_else(odd)?, options);
        }
        let all = started.elapsed().as_secs_f32() * 1000.0;
        took = Some([read, dressed_at - read, all - dressed_at, (at.width * at.height) as f32]);
    }
    // (the tiles a stroke just stored: G20.9)
    for part in std::mem::take(&mut open.fresh) {
        let (at, bytes) = open.board.shown(part)?;
        let bytes = dressed(at, bytes);
        if !at.is_empty()
            && let Some(t) = &mut open.texture
        {
            t.set_partial([at.x as usize, at.y as usize], image(at, &bytes).ok_or_else(odd)?, options);
        }
    }
    Ok(took)
}

/// The strokes of the open file that wait for the renderer on a layer that isn't the one being
/// painted (Paint mode was left, or is on another painting), each with where its layer is on the
/// page and the zoom: they show as their plain lines until they are painted.
pub(crate) fn waiting_elsewhere(app: &FigApp) -> Vec<(&figcraft_paint::Stroke, Affine, f32)> {
    let file = super::file_of(app);
    let open = match app.paint.mode {
        Mode::Edit(id) => Some(id),
        _ => None,
    };
    let placed = |w: &super::Waiting| {
        let layer = layer_of(app, w.layer)?;
        let xf = to_page(app, w.layer, &layer)?;
        Some((xf, zoom_of(app, xf)))
    };
    let mut lines = Vec::new();
    for w in app.paint.waiting.iter().filter(|w| w.file == file && Some(w.layer) != open) {
        if let (Job::Stroke(stroke), Some((xf, zoom))) = (&w.job, placed(w)) {
            lines.push((stroke, xf, zoom));
        }
    }
    lines
}

/// The plain line a stroke shows as while it waits for the renderer.
fn waiting_line(app: &FigApp, painter: &egui::Painter, xf: Affine, zoom: f32, stroke: &figcraft_paint::Stroke, t: &Tokens) {
    let points: Vec<Pos2> = stroke
        .samples
        .iter()
        .map(|s| {
            let p = xf * Point::new(f64::from(s.x), f64::from(s.y));
            app.to_screen(p.x, p.y)
        })
        .collect();
    let width = (stroke.size * zoom).max(1.0);
    let color = match stroke.tool {
        figcraft_paint::Tool::Erase | figcraft_paint::Tool::Smudge => t.text_tertiary.gamma_multiply(0.4),
        figcraft_paint::Tool::Paint => {
            let [r, g, b] = stroke.color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
            Color32::from_rgb(r, g, b).gamma_multiply(stroke.opacity.clamp(0.1, 1.0))
        }
    };
    match points.as_slice() {
        [] => {}
        [one] => {
            painter.circle_filled(*one, width / 2.0, color);
        }
        _ => {
            painter.add(Shape::line(points, Stroke::new(width, color)));
        }
    }
}

/// A short line of text in a rounded box at the top of the canvas.
fn notice(app: &FigApp, painter: &egui::Painter, text: &str, t: &Tokens) {
    let galley = painter.layout_no_wrap(text.to_string(), crate::theme::regular(12.0), t.text);
    let size = galley.size() + vec2(24.0, 14.0);
    let r = Rect::from_center_size(pos2(app.canvas.rect.center().x, app.canvas.rect.min.y + 28.0 + size.y / 2.0), size);
    painter.rect_filled(r, CornerRadius::same(8), t.panel);
    painter.rect_stroke(r, CornerRadius::same(8), Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
    painter.galley(r.min + vec2(12.0, 7.0), galley, t.text);
}

fn draw_edit(app: &mut FigApp, painter: &egui::Painter, id: NodeId) {
    let ctx = painter.ctx().clone();
    let t = Tokens::get(&ctx);
    let Some(layer) = layer_of(app, id) else { return };
    let Some(xf) = to_page(app, id, &layer) else { return };
    let zoom = zoom_of(app, xf);
    // Drawn in its place once the canvas's own picture has let the layer go (it would show twice).
    let q = corners(app, xf, &layer);
    let hidden = app.paint.hidden.id == Some(id) && app.paint.hidden.since.is_some_and(|since| app.paint.caught_up(since));
    let nearest = zoom * ctx.pixels_per_point() >= PIXELS_SHOWN_FROM;
    if hidden && app.paint.open.as_ref().is_some_and(|o| o.id == id) {
        super::inplace::ready(app, &ctx, id, &q);
    }
    // The picture, brought up to date.
    if let Some(mut open) = app.paint.open.take_if(|o| o.id == id) {
        let started = Instant::now();
        let dress = super::inplace::dress(app, id).filter(|_| hidden).map(|(dress, made)| (dress, made, xf));
        match show(&ctx, &mut open, nearest, dress) {
            Ok(took) => {
                app.paint.open = Some(open);
                if let Some([read, dress, upload, pixels]) = took.filter(|_| app.paint.drawing.is_some()) {
                    let s = &mut app.paint.stats;
                    s.read.push(read);
                    s.dress.push(dress);
                    s.upload.push(upload);
                    s.pixels.push(pixels);
                }
            }
            // A lost device: the layer is opened again on a new one.
            Err(_) if open.board.lost() => app.paint.studio.wake(),
            Err(why) => {
                leave(app);
                app.toast(format!("This painting can't be shown: {why}"));
                return;
            }
        }
        if app.paint.drawing.is_some()
            && let Some(last) = app.paint.stats.work.last_mut()
        {
            *last += started.elapsed().as_secs_f32() * 1000.0;
        }
    }
    if let Some(tex) = app.paint.open.as_ref().and_then(|o| o.texture.as_ref()).map(egui::TextureHandle::id) {
        // What is behind it in its box, its own picture, then what hides it and what is in front.
        // Where that can't be drawn, its picture is over everything, with the layer's opacity.
        // A piece that floats is drawn over the layer's picture, under what is in front of it.
        let own = tint(app, id);
        if hidden {
            let placed = super::inplace::under(app, painter, id);
            painter.add(quad(tex, q, if placed { Color32::WHITE } else { own }));
            super::float::picture(app, painter, id, xf, nearest, own);
            super::inplace::over(app, painter, id);
        } else {
            super::float::picture(app, painter, id, xf, nearest, own);
            ctx.request_repaint();
        }
    } else {
        // (a pasted picture floats before the layer's own picture is there)
        let own = tint(app, id);
        super::float::picture(app, painter, id, xf, nearest, own);
    }
    painter.add(Shape::closed_line(q.to_vec(), Stroke::new(1.0, t.accent.gamma_multiply(0.7))));
    // The selection's moving outline, and the handles of a piece that floats.
    super::select::draw(app, painter, id, &layer, xf);
    super::float::handles(app, painter, id, xf);
    // What the renderer hasn't painted yet.
    let file = super::file_of(app);
    for w in &app.paint.waiting {
        if let (true, Job::Stroke(stroke)) = (w.layer == id && w.file == file, &w.job) {
            waiting_line(app, painter, xf, zoom, stroke, &t);
        }
    }
    if let Some(d) = app.paint.drawing.as_ref().filter(|d| d.fed == 0) {
        waiting_line(app, painter, xf, zoom, &d.stroke, &t);
    }
    if app.paint.open.is_none() && app.paint.studio.progress() == Progress::Starting {
        notice(app, painter, "Preparing the brushes… you can draw already: the strokes are painted in a moment", &t);
    }
    // The brush under the pointer; or, steadied, where it is, with its string to the pointer.
    let across = zoom * super::resolution::brush_in(app, id);
    let steadied = app.paint.drawing.as_ref().filter(|d| d.steady.how() != figcraft_paint::steady::Steady::Off).map(|d| {
        let [x, y] = d.steady.brush();
        (pos2(x, y), d.pointer, d.steady.how())
    });
    let ring = match steadied {
        Some((brush, ..)) => (across >= super::input::CURSOR_FROM).then_some(brush),
        None => app.paint.pointer.filter(|_| app.paint.cursor == Some(egui::CursorIcon::None)),
    };
    if let Some(p) = ring {
        painter.circle_stroke(p, across / 2.0, Stroke::new(2.0, Color32::from_black_alpha(140)));
        painter.circle_stroke(p, across / 2.0, Stroke::new(1.0, Color32::from_white_alpha(230)));
    }
    if let Some((brush, pointer, how)) = steadied {
        super::steady::string(painter, brush, pointer, how);
    }
    // The eyedropper: a ring of the colour it has, beside the pointer.
    if let (Some(p), Some(egui::CursorIcon::Crosshair), Tool::Eyedropper) = (app.paint.pointer, app.paint.cursor, app.paint.tool_now()) {
        let [r, g, b] = app.paint.color;
        let at = p + vec2(18.0, -18.0);
        painter.circle_filled(at, 9.0, Color32::from_rgb(r, g, b));
        painter.circle_stroke(at, 9.0, Stroke::new(2.0, Color32::from_black_alpha(140)));
        painter.circle_stroke(at, 9.0, Stroke::new(1.0, Color32::from_white_alpha(230)));
    }
}

/// The box of a painting being dragged out, with its size in pixels.
fn draw_new(app: &FigApp, painter: &egui::Painter) {
    let t = Tokens::get(painter.ctx());
    let Some((from, to)) = app.paint.dragging_new else { return };
    let (w, h) = ((from.x - to.x).abs().round(), (from.y - to.y).abs().round());
    if w < 4.0 || h < 4.0 {
        return;
    }
    let (x0, y0) = (from.x.min(to.x).round(), from.y.min(to.y).round());
    let r = Rect::from_two_pos(app.to_screen(x0, y0), app.to_screen(x0 + w, y0 + h));
    painter.rect_filled(r, 0.0, t.accent.gamma_multiply(0.08));
    painter.rect_stroke(r, 0.0, Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
    // (the pixels it will have at the resolution new paintings get: G18.11)
    let density = super::resolution::fresh_for(app, w, h);
    let said = figcraft_engine::cmd::paint_layer::resolution::said(density);
    let label = format!("{:.0} × {:.0} px  ·  {said}", (w * density).round(), (h * density).round());
    painter.text(pos2(r.center().x, r.max.y + 12.0), Align2::CENTER_CENTER, label, crate::theme::semibold(11.0), t.accent);
}
