//! Paint mode's pointer and keys. With the brush, the eraser or the smudge a press on the canvas
//! starts a stroke, every pointer position the frame brought is a sample of it, and the release
//! ends it. The stroke is painted on the open layer's board as it grows; with no board yet (the
//! renderer still starting) it is kept and painted later. The fill pours the colour where it is
//! clicked; the eyedropper (or Alt held with any tool) takes the colour the page shows there.

use egui::{Event, Key, Pos2};
use figcraft_doc::NodeId;
use figcraft_paint::Sample;
use figcraft_paint::steady::Steadier;
use serde_json::json;
use web_time::Instant;

use super::pen::From;
use super::{Drawing, Job, MAX_BRUSH, Mode, Tool, enter, float, is_paint_layer, layer_of, leave, select, settle, to_page, union, zoom_of};
use crate::FigApp;

/// A brush circle smaller than this on screen (points across) is shown as a crosshair.
pub(super) const CURSOR_FROM: f32 = 6.0;

/// Paint mode's share of the canvas pointer at `pos`. True when it took the pointer (the canvas's
/// own tools then leave it alone). Off, it only listens for a double-click on a paint layer.
pub(crate) fn input(app: &mut FigApp, ui: &egui::Ui, resp: &egui::Response, pos: Pos2) -> bool {
    settle(app);
    app.paint.cursor = None;
    app.paint.pointer = Some(pos);
    match app.paint.mode {
        Mode::Off => {
            if resp.double_clicked()
                && let [id] = app.session.selection().as_slice()
                && is_paint_layer(app, *id)
                && under(app, *id, pos)
            {
                enter(app, *id);
                return true;
            }
            false
        }
        Mode::New => new_painting(app, ui, resp, pos),
        Mode::Edit(id) => {
            float::settle(app);
            // Alt holds the eyedropper with a tool that paints (not under a stroke being drawn);
            // with a selection tool it takes from the selection.
            let in_hand = app.paint.tool;
            let paints = !in_hand.selects() && !matches!(in_hand, Tool::Eyedropper | Tool::Move);
            // (not while Alt + scroll sizes the brush: its circle stays shown, G20.6)
            app.paint.picking = paints && ui.input(|i| i.modifiers.alt) && app.paint.drawing.is_none() && !app.paint.alt_sizing;
            let tool = app.paint.tool_now();
            let mut pointer = None;
            // (a stroke begun with a tool goes on to its end whatever tool is picked meanwhile)
            if tool.strokes() || app.paint.drawing.is_some() {
                stroke(app, ui, resp.hovered() && tool.strokes(), id);
            }
            let (pressed, down) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down()));
            match tool {
                Tool::Fill if pressed && resp.hovered() => {
                    if let Some(at) = pixel_under(app, id, pos) {
                        super::pour(app, id, at);
                    }
                }
                // (pressed and dragged, it follows the pointer)
                Tool::Eyedropper if down && resp.hovered() && app.paint.drawing.is_none() => super::pick(app, pos),
                t if t.selects() => select::pointer(app, ui, resp.hovered(), id, pos),
                Tool::Move => pointer = Some(float::pointer(app, ui, resp.hovered(), id, pos)),
                _ => {}
            }
            if resp.hovered() {
                // (Size is the brush's width on the page: G18.11)
                let size = super::resolution::brush_in(app, id);
                let across = layer_of(app, id).and_then(|l| to_page(app, id, &l)).map_or(0.0, |xf| zoom_of(app, xf) * size);
                let circle = tool.strokes() && across >= CURSOR_FROM;
                let icon = pointer.unwrap_or(if circle { egui::CursorIcon::None } else { egui::CursorIcon::Crosshair });
                app.paint.cursor = Some(icon);
                ui.ctx().set_cursor_icon(icon);
            }
            true
        }
    }
}

/// The pointer is off the canvas (over a panel, or out of the window): a stroke goes on, and one
/// released there ends.
pub(crate) fn off_canvas(app: &mut FigApp, ui: &egui::Ui) {
    app.paint.dragging_new = app.paint.dragging_new.filter(|_| ui.input(|i| i.pointer.primary_down()));
    if let (Mode::Edit(id), true) = (app.paint.mode, app.paint.drawing.is_some()) {
        stroke(app, ui, false, id);
    }
    select::off_canvas(app, ui);
    float::off_canvas(app, ui);
}

/// The pixel of layer `id` under screen point `pos` (none: off the layer).
fn pixel_under(app: &FigApp, id: NodeId, pos: Pos2) -> Option<(u32, u32)> {
    let layer = layer_of(app, id)?;
    let p = to_page(app, id, &layer)?.inverse() * app.to_page(pos);
    let on = p.x.is_finite() && p.y.is_finite() && p.x >= 0.0 && p.y >= 0.0 && p.x < f64::from(layer.width) && p.y < f64::from(layer.height);
    on.then_some((p.x as u32, p.y as u32))
}

/// Whether screen point `pos` is over layer `id`'s box.
fn under(app: &FigApp, id: NodeId, pos: Pos2) -> bool {
    let Ok(doc) = app.session.doc() else { return false };
    let Some(n) = doc.node(id) else { return false };
    let xf = doc.world_transform(id);
    if xf.determinant().abs() < 1e-12 {
        return false;
    }
    let p = xf.inverse() * app.to_page(pos);
    p.x >= 0.0 && p.y >= 0.0 && p.x <= n.width && p.y <= n.height
}

/// No painting yet: a click makes one of the New painting size there (that many pixels), a drag
/// one of the dragged size, at the resolution new paintings get (G18.11).
fn new_painting(app: &mut FigApp, ui: &egui::Ui, resp: &egui::Response, pos: Pos2) -> bool {
    let (pressed, down) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down()));
    let page = app.to_page(pos);
    if resp.hovered() {
        app.paint.cursor = Some(egui::CursorIcon::Crosshair);
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    }
    if pressed && resp.hovered() {
        app.paint.dragging_new = Some((page, page));
    }
    if let Some((from, _)) = app.paint.dragging_new {
        if down {
            app.paint.dragging_new = Some((from, page));
        } else {
            app.paint.dragging_new = None;
            let (w, h) = ((from.x - page.x).abs().round(), (from.y - page.y).abs().round());
            if w < 4.0 || h < 4.0 {
                // A click (no real drag) makes one of the New painting size, its middle there.
                create_sized(app, page);
            } else {
                // A drag: as large on the page as dragged, with the pixels its resolution gives.
                let density = super::resolution::fresh_for(app, w, h);
                create(app, from.x.min(page.x), from.y.min(page.y), (w * density).round(), (h * density).round(), 1.0 / density);
            }
        }
    }
    resp.hovered() || app.paint.dragging_new.is_some()
}

/// A painting of the New painting size (that many pixels) with its middle at page point `mid`,
/// opened at once: a pixel a page unit, or as many as were chosen for new paintings (it is then
/// that much smaller on the page).
pub(super) fn create_sized(app: &mut FigApp, mid: figcraft_geom::Point) {
    let [w, h] = app.paint.new_size.map(f64::from);
    let scale = app.paint.resolution.fresh.map_or(1.0, |d| 1.0 / d);
    create(app, mid.x - w * scale / 2.0, mid.y - h * scale / 2.0, w, h, scale);
}

/// A new paint layer of `w` × `h` pixels, each `scale` page units, with its top left at page point
/// (`x`, `y`), opened at once.
pub(super) fn create(app: &mut FigApp, x: f64, y: f64, w: f64, h: f64, scale: f64) {
    let most = f64::from(figcraft_paint::raster::MAX_SIDE);
    let scale = if scale.is_finite() { scale.clamp(figcraft_paint::layer::MIN_SCALE, figcraft_paint::layer::MAX_SCALE) } else { 1.0 };
    let (w, h) = (w.clamp(1.0, most), h.clamp(1.0, most));
    let made = app.run("paint.create", json!({"x": x.round(), "y": y.round(), "width": w, "height": h, "scale": scale}));
    // (its size on the page, for the view)
    let (w, h) = (w * scale, h * scale);
    if let Some(id) = made.as_ref().and_then(|r| figcraft_engine::params::id(r, "id")) {
        enter(app, id);
        // A painting larger than the view is shown whole, as a new canvas is in a painting app.
        let zoom = app.session.ds().map(|ds| ds.view.zoom).unwrap_or(1.0);
        let room = app.canvas.rect.size();
        if w * zoom > f64::from(room.x) || h * zoom > f64::from(room.y) {
            app.run("view.zoomSelection", json!({}));
        }
    }
}

/// Layer `id` open: this frame's pointer events grow, start or end the stroke, and what they
/// brought is painted.
fn stroke(app: &mut FigApp, ui: &egui::Ui, hovered: bool, id: NodeId) {
    let Some(xf) = layer_of(app, id).and_then(|l| to_page(app, id, &l)) else { return };
    let inverse = xf.inverse();
    // (each pointer event with where it came from: the mouse, or a pen with its pressure)
    super::pen::listen(app, ui.ctx());
    let events = app.paint.pen.events.clone();
    let (now_ms, down, shift) = ui.input(|i| (i.time * 1000.0, i.pointer.primary_down(), i.modifiers.shift));
    // The events of one frame carry no times of their own: they are laid evenly over it.
    let before = app.paint.drawing.as_ref().map_or(now_ms, |d| d.clock_ms);
    let count = events.len().max(1) as f64;
    for (i, (event, from)) in events.iter().enumerate() {
        let time_ms = before + (now_ms - before).max(0.0) * (i + 1) as f64 / count;
        match event {
            Event::PointerButton { pos, pressed: true, .. } => {
                if hovered
                    && app.paint.drawing.is_none()
                    && let Some(mut stroke) = app.paint.new_stroke()
                {
                    // A press that brings pressure is a pen's: the brush answers to it.
                    // (Size is the brush's width on the page; the stroke's is in the layer's pixels)
                    stroke.size = super::resolution::brush_pixels(stroke.size, layer_of(app, id).map_or(1.0, |l| l.scale()));
                    stroke.pen = matches!(from, From::Touch(Some(_)));
                    stroke.lock = super::locked(app, id);
                    let touch = matches!(from, From::Touch(_));
                    // The brush starts on the pointer and follows it steadied from there.
                    let steady = Steadier::start(app.paint.steady.set.how(), [pos.x, pos.y], time_ms);
                    app.paint.drawing =
                        Some(Drawing { id, stroke, fed: 0, clock_ms: time_ms, touch, steady, pointer: *pos, origin: *pos, axis: None });
                    app.paint.stats = super::Stats::default();
                    sample(app, inverse, *pos, time_ms, *from);
                    if shift {
                        from_last_end(app, id);
                    }
                }
            }
            Event::PointerMoved(pos) => {
                let pos = straight(app, *pos, shift);
                let brush = follow(app, pos, time_ms);
                sample(app, inverse, brush, time_ms, *from);
            }
            Event::PointerButton { pos, pressed: false, .. } => {
                let pos = straight(app, *pos, shift);
                lift(app, inverse, Some(pos), time_ms, *from);
            }
            _ => {}
        }
    }
    // A smoothed brush goes on towards a pointer that rests.
    if let Some(pointer) = app.paint.drawing.as_ref().map(|d| d.pointer) {
        let brush = follow(app, pointer, now_ms);
        sample(app, inverse, brush, now_ms, From::Mouse);
    }
    // A release this mode never saw (it came while the canvas was panned, or off the window).
    if !down {
        lift(app, inverse, None, now_ms, From::Mouse);
    }
    feed(app);
    if let Some(d) = app.paint.drawing.as_mut() {
        // (the next frame's events are laid over the time since this one)
        d.clock_ms = now_ms;
    }
    if app.paint.drawing.is_some() {
        let now = Instant::now();
        if let Some(last) = app.paint.stats.last_frame.replace(now) {
            app.paint.stats.frames.push(now.duration_since(last).as_secs_f32() * 1000.0);
            app.paint.stats.ui.push(app.ui.frame_ms as f32);
        }
        ui.ctx().request_repaint();
    }
}

/// Shift + click (G20.7, as in Photoshop): the stroke just begun in painting `id` starts where the
/// last stroke in it ended, so it paints a straight line from there to the press. With no stroke
/// before in this painting it stays a dab.
fn from_last_end(app: &mut FigApp, id: NodeId) {
    let Some((_, [x, y])) = app.paint.last_end.filter(|(was, _)| *was == id) else { return };
    let Some(d) = app.paint.drawing.as_mut() else { return };
    let Some(first) = d.stroke.samples.first().copied() else { return };
    if (first.x - x).abs() < 1e-3 && (first.y - y).abs() < 1e-3 {
        return;
    }
    let start = Sample { x, y, time_ms: first.time_ms - 16.0, ..first };
    if start.is_finite() {
        d.stroke.samples.insert(0, start);
    }
}

/// Screen point `pos` for the stroke being drawn with Shift held (G20.7, as in Photoshop): kept on
/// the row or the column it was pressed on, whichever way it first went. Without Shift, `pos`.
fn straight(app: &mut FigApp, pos: Pos2, shift: bool) -> Pos2 {
    let Some(d) = app.paint.drawing.as_mut() else { return pos };
    if !shift || !pos.is_finite() {
        d.axis = None;
        return pos;
    }
    let delta = pos - d.origin;
    let across = match d.axis {
        Some(across) => across,
        // (until it has gone a little way, it stays where it was pressed)
        None if delta.length() < 3.0 => return d.origin,
        None => *d.axis.insert(delta.x.abs() >= delta.y.abs()),
    };
    if across { Pos2::new(pos.x, d.origin.y) } else { Pos2::new(d.origin.x, pos.y) }
}

/// The pointer of the stroke being drawn is at screen point `pos`: where its brush is now, as it
/// follows steadied (the pointer itself with no stroke, or nothing to steady).
fn follow(app: &mut FigApp, pos: Pos2, time_ms: f64) -> Pos2 {
    let Some(d) = app.paint.drawing.as_mut() else { return pos };
    if pos.is_finite() {
        d.pointer = pos;
        d.steady.follow([pos.x, pos.y], time_ms);
    }
    let [x, y] = d.steady.brush();
    Pos2::new(x, y)
}

/// The pointer is let go at screen point `pos` (none: where it was last seen): the brush follows
/// it there, a smoothed one then reaches it along the way the pointer went, and the stroke ends.
fn lift(app: &mut FigApp, inverse: figcraft_geom::Affine, pos: Option<Pos2>, time_ms: f64, from: From) {
    let Some(pos) = pos.or_else(|| app.paint.drawing.as_ref().map(|d| d.pointer)) else { return };
    let brush = follow(app, pos, time_ms);
    sample(app, inverse, brush, time_ms, from);
    let end = app.paint.drawing.as_mut().map(|d| d.steady.finish([pos.x, pos.y])).unwrap_or_default();
    for ([x, y], at_ms) in end {
        sample(app, inverse, Pos2::new(x, y), at_ms, from);
    }
    finish(app);
}

/// Screen point `pos` as the next sample of the stroke being drawn, with the pressure of where it
/// came from.
fn sample(app: &mut FigApp, inverse: figcraft_geom::Affine, pos: Pos2, time_ms: f64, from: From) {
    let p = inverse * app.to_page(pos);
    let pen = &app.paint.pen;
    let Some(d) = app.paint.drawing.as_mut() else { return };
    // A touch that landed with no pressure and has some before anything is painted is a pen's
    // after all (a pen can land so lightly that its first word has none).
    if d.touch && !d.stroke.pen && d.fed == 0 && matches!(from, From::Touch(Some(_))) {
        d.stroke.pen = true;
        let first = pen.pressure(true, from, None);
        for s in &mut d.stroke.samples {
            s.pressure = first;
        }
    }
    let before = d.stroke.samples.last().map(|l| l.pressure);
    let pressure = pen.pressure(d.stroke.pen, from, before);
    let next = Sample { x: p.x as f32, y: p.y as f32, pressure, tilt: 0.0, azimuth: 0.0, time_ms };
    // (a pen pressed harder where it stands is a sample too)
    let same = d.stroke.samples.last().is_some_and(|l| l.x == next.x && l.y == next.y && (l.pressure - next.pressure).abs() < 0.01);
    if next.is_finite() && !same && d.stroke.samples.len() < figcraft_paint::stroke::MAX_SAMPLES {
        d.stroke.samples.push(next);
    }
}

/// Paints the samples the board hasn't had yet, when the layer has its board.
fn feed(app: &mut FigApp) {
    let Some(mut d) = app.paint.drawing.take() else { return };
    let started = Instant::now();
    if let Some(open) = app.paint.open.as_mut().filter(|o| o.id == d.id)
        && d.fed < d.stroke.samples.len()
    {
        if d.fed == 0 && !open.board.begin(&d.stroke) {
            app.toast(format!("There is no brush called \"{}\"", d.stroke.brush));
            return;
        }
        if d.fed == 0 {
            open.touched.clear();
        }
        if let Some(fresh) = d.stroke.samples.get(d.fed..)
            && let Some(changed) = open.board.add(fresh)
        {
            open.stale = union(open.stale, changed);
            open.touched.note(changed, open.synced.origin());
        }
        d.fed = d.stroke.samples.len();
        app.paint.stats.work.push(started.elapsed().as_secs_f32() * 1000.0);
    }
    app.paint.drawing = Some(d);
}

/// Ends the stroke being drawn: painted to its end and stored (one undo step), or, with no board
/// yet, kept to be painted once the renderer is ready.
pub(crate) fn finish(app: &mut FigApp) {
    let Some(d) = app.paint.drawing.take() else { return };
    if d.stroke.samples.is_empty() {
        return;
    }
    // (Shift + click paints on from here, G20.7)
    app.paint.last_end = d.stroke.samples.last().map(|s| (d.id, [s.x, s.y]));
    let Some(mut open) = app.paint.open.take_if(|o| o.id == d.id && !o.board.lost()) else {
        super::hold(app, d.id, Job::Stroke(d.stroke));
        return;
    };
    let started = Instant::now();
    if d.fed == 0 && !open.board.begin(&d.stroke) {
        app.toast(format!("There is no brush called \"{}\"", d.stroke.brush));
        app.paint.open = Some(open);
        return;
    }
    if d.fed == 0 {
        open.touched.clear();
    }
    if let Some(rest) = d.stroke.samples.get(d.fed..)
        && !rest.is_empty()
        && let Some(changed) = open.board.add(rest)
    {
        open.stale = union(open.stale, changed);
        open.touched.note(changed, open.synced.origin());
    }
    if let Some(owed) = open.board.settle() {
        open.stale = union(open.stale, owed);
        open.touched.note(owed, open.synced.origin());
    }
    if let Some(rect) = open.board.end() {
        let ended = started.elapsed();
        // (only the tiles it changed are read back and stored: G20.9)
        let parts = open.touched.parts(rect, open.synced.origin());
        open.touched.clear();
        super::commit_parts(app, &mut open, rect, parts);
        report(app, &d, rect, ended.as_secs_f32() * 1000.0, started.elapsed().as_secs_f32() * 1000.0);
    }
    app.paint.open = Some(open);
}

/// Says in the log how the stroke went (what the owner's "does it keep up" is checked against).
fn report(app: &mut FigApp, d: &Drawing, rect: figcraft_paint::Rect, end_ms: f32, stored_ms: f32) {
    let stats = std::mem::take(&mut app.paint.stats);
    let of = |mut v: Vec<f32>| {
        v.sort_by(f32::total_cmp);
        let at = |q: usize| v.get((v.len().saturating_sub(1)) * q / 100).copied().unwrap_or(0.0);
        (at(50), at(95), at(100))
    };
    let (frames, work) = (stats.frames.len(), of(stats.work));
    let frame = of(stats.frames);
    let parts = [of(stats.read), of(stats.dress), of(stats.upload), of(stats.ui)];
    let pixels = of(stats.pixels);
    log::info!(
        "paint: that stroke's frames (median, 95%, longest; ms): the interface built in {:.1}/{:.1}/{:.1}; the changed part read back in {:.2}/{:.2}/{:.2}, given the page in {:.2}/{:.2}/{:.2}, uploaded in {:.2}/{:.2}/{:.2}; {:.0}/{:.0}/{:.0} pixels changed a frame",
        parts[3].0,
        parts[3].1,
        parts[3].2,
        parts[0].0,
        parts[0].1,
        parts[0].2,
        parts[1].0,
        parts[1].1,
        parts[1].2,
        parts[2].0,
        parts[2].1,
        parts[2].2,
        pixels.0,
        pixels.1,
        pixels.2
    );
    log::info!(
        "paint: a stroke of {} samples over {frames} frames: a frame every {:.1} ms (95%: {:.1}, longest {:.1}); painting them took {:.2} ms a frame (95%: {:.2}, longest {:.2}); its end {end_ms:.1} ms, stored with its {}×{} box in {stored_ms:.1} ms (read back {:.1}, written out {:.1}, the document {:.1})",
        d.stroke.samples.len(),
        frame.0,
        frame.1,
        frame.2,
        work.0,
        work.1,
        work.2,
        rect.width,
        rect.height,
        stats.stored[0],
        stats.stored[1],
        stats.stored[2]
    );
}

/// Drops the stroke being drawn: the layer is as it was before it.
fn cancel(app: &mut FigApp) {
    let Some(d) = app.paint.drawing.take() else { return };
    if d.fed > 0
        && let Some(open) = app.paint.open.as_mut().filter(|o| o.id == d.id)
        && let Some(back) = open.board.cancel()
    {
        open.stale = union(open.stale, back);
    }
}

/// Alt + scroll sizes the brush in Paint mode (G20.6), as in Pixel mode (G16.9): a notch up is one
/// step bigger, a notch down one smaller (the steps of `[` and `]`, about a tenth of the size),
/// and a trackpad's small steps add up. Takes the wheel it used: returns the canvas's scroll and
/// zoom for this frame without it. While Alt is held after the first notch the brush's circle
/// stays shown instead of the eyedropper.
pub(crate) fn alt_wheel(app: &mut FigApp, ctx: &egui::Context, pointer: Option<Pos2>, wheel: egui::Vec2, zoom: f32) -> (egui::Vec2, f32) {
    let alt = ctx.input(|i| i.modifiers.alt);
    if !alt {
        app.paint.alt_sizing = false;
        app.paint.wheel_acc = 0.0;
    }
    let over = pointer.is_some_and(|p| app.canvas.rect.contains(p));
    if !matches!(app.paint.mode, Mode::Edit(_)) || !alt || !over || app.paint.tip().is_none() {
        return (wheel, zoom);
    }
    let notches = crate::game::pixel::alt_notches(ctx);
    // (egui spreads a notch over a few frames: the smoothed rest belongs to the same scroll)
    if notches == 0.0 && !app.paint.alt_sizing {
        return (wheel, zoom);
    }
    app.paint.alt_sizing = true;
    app.paint.picking = false;
    app.paint.wheel_acc = (app.paint.wheel_acc + notches).clamp(-128.0, 128.0);
    let steps = app.paint.wheel_acc.trunc();
    app.paint.wheel_acc -= steps;
    if let Some(tip) = app.paint.tip_mut() {
        for _ in 0..(steps.abs() as u32).min(128) {
            tip.size = step_size(tip.size, steps > 0.0);
        }
    }
    (egui::Vec2::ZERO, 1.0)
}

/// The brush one step wider or narrower (`[` and `]`): small brushes by a pixel, large ones by more.
pub(crate) fn step_size(size: f32, up: bool) -> f32 {
    let step = match size {
        s if s < 10.0 => 1.0,
        s if s < 50.0 => 2.0,
        s if s < 100.0 => 5.0,
        s if s < 300.0 => 10.0,
        _ => 25.0,
    };
    (if up { size + step } else { size - step }).round().clamp(1.0, MAX_BRUSH)
}

/// The selection's keys with layer `id` open (G18.7): the tools (M: the rectangle, and again or
/// with Shift the ellipse; Q: freehand; W: automatic; V: move); the arrows move a piece that
/// floats; Esc drops a selection being dragged out, then puts a floating piece back, then lets go
/// of the selection (and only then leaves Paint mode); Enter lands a floating piece; Delete takes
/// away what is selected. True when the key was one of these.
fn selection_key(app: &mut FigApp, id: NodeId, key: Key, held: egui::Modifiers, repeat: bool) -> bool {
    // (held, the arrows go on)
    if app.paint.tool == Tool::Move && float::nudge(app, key, held) {
        return true;
    }
    if repeat {
        return false;
    }
    match key {
        Key::Escape if app.paint.sel.drag.take().is_some() => {}
        Key::Escape if float::undo(app) => {}
        Key::Escape if select::selected(app, id) => select::none(app, id),
        Key::Enter if float::touched(app) => float::land(app),
        Key::M => {
            let ellipse = held.shift || app.paint.tool == Tool::Marquee;
            app.paint.pick(if ellipse { Tool::Ellipse } else { Tool::Marquee });
        }
        Key::Q => app.paint.pick(Tool::Lasso),
        Key::W => app.paint.pick(Tool::Wand),
        Key::V => app.paint.pick(Tool::Move),
        Key::Delete | Key::Backspace => select::clear(app, id),
        _ => return false,
    }
    true
}

/// A key pressed in Paint mode: true when it was Paint mode's (the app's shortcuts leave it alone).
pub(crate) fn key(app: &mut FigApp, ev: &Event) -> bool {
    // The desktop shell sends Cmd/Ctrl+C, X and V as copy, cut and paste events, not keys; a
    // browser sends both (`select::command_key` acts once a frame).
    if matches!(app.paint.mode, Mode::Edit(_)) {
        match ev {
            Event::Copy => return select::command_key(app, Key::C, false),
            Event::Cut => return select::command_key(app, Key::X, false),
            Event::Paste(_) => return select::command_key(app, Key::V, false),
            _ => {}
        }
    }
    let Event::Key { key, pressed: true, repeat, modifiers, .. } = ev else { return false };
    // Esc with the smoothing settings open closes them only (with the vector pencil too).
    if *key == Key::Escape && super::steady::close_if_open(app) {
        return true;
    }
    // And with the resolution settings open, those.
    if *key == Key::Escape && super::resolution::close_if_open(app) {
        return true;
    }
    // J changes how strokes are steadied: off, smoothed, on a string (with the vector pencil too).
    if *key == Key::J && modifiers.is_none() && (app.paint.mode != Mode::Off || super::vector_active(app)) {
        if !*repeat {
            super::steady::next_way(app);
        }
        return true;
    }
    if app.paint.mode == Mode::Off {
        return false;
    }
    // Esc with a colour picker open closes the picker only.
    if *key == Key::Escape && crate::colorpicker::close_if_open(app) {
        return true;
    }
    // And with the brush list open, the list; with the pen's readout, the readout.
    if *key == Key::Escape && (super::brushes::close_if_open(app) || super::pen::close_if_open(app)) {
        return true;
    }
    let editing = matches!(app.paint.mode, Mode::Edit(_));
    if modifiers.command || modifiers.ctrl {
        // Ctrl+Z under a stroke being drawn drops the stroke; undo, redo, save and the zoom keys
        // are the app's own.
        if *key == Key::Z && app.paint.drawing.is_some() {
            cancel(app);
            return true;
        }
        // While strokes still wait for the renderer, undo takes the last of them back and redo
        // brings it back: the app's own undo does not know them yet.
        let redo = (*key == Key::Z && modifiers.shift) || *key == Key::Y;
        let undo = *key == Key::Z && !modifiers.shift;
        if !*repeat && ((undo && super::undo_waiting(app)) || (redo && super::redo_waiting(app))) {
            return true;
        }
        // And a selection being dragged out is dropped; a piece that floats goes back.
        if *key == Key::Z && !modifiers.shift && editing && (app.paint.sel.drag.take().is_some() || float::undo(app)) {
            return true;
        }
        // Select all, deselect, invert, copy, cut and paste work on the painting's pixels.
        return editing && !*repeat && !modifiers.alt && select::command_key(app, *key, modifiers.shift);
    }
    if modifiers.alt {
        return false;
    }
    if let Mode::Edit(id) = app.paint.mode
        && app.paint.drawing.is_none()
        && selection_key(app, id, *key, *modifiers, *repeat)
    {
        return true;
    }
    let sizes = matches!(key, Key::OpenBracket | Key::CloseBracket);
    // 1 to 9 and 0: the opacity of the tool in hand, in tenths (0: all of it).
    let tenths = [Key::Num0, Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
    let opacity = tenths.iter().position(|k| k == key).map(|n| if n == 0 { 1.0 } else { n as f32 / 10.0 });
    // The keys of the design tools (letters, digits, Delete) do nothing while a painting is open.
    let design = editing && (key.name().chars().count() == 1 || matches!(key, Key::Delete | Key::Backspace));
    if *repeat && !sizes {
        return design || matches!(key, Key::Escape | Key::Enter);
    }
    match key {
        Key::Escape if app.paint.drawing.is_some() => cancel(app),
        Key::Escape | Key::Enter => leave(app),
        Key::B if editing => app.paint.pick(Tool::Brush),
        Key::E if editing => app.paint.pick(Tool::Eraser),
        Key::S if editing => app.paint.pick(Tool::Smudge),
        Key::G if editing => app.paint.pick(Tool::Fill),
        Key::I if editing => app.paint.pick(Tool::Eyedropper),
        Key::OpenBracket | Key::CloseBracket => {
            if let Some(tip) = app.paint.tip_mut() {
                tip.size = step_size(tip.size, *key == Key::CloseBracket);
            }
        }
        _ if editing && opacity.is_some() => {
            if let (Some(tip), Some(opacity)) = (app.paint.tip_mut(), opacity) {
                tip.opacity = opacity;
            }
        }
        _ => return design,
    }
    true
}
