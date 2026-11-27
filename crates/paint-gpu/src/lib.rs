//! Graybox painting (G18): brush strokes painted on the GPU.
//!
//! The brushes, the stroke's geometry and the renderer are ProCraft's (`procraft-engine`,
//! `procraft-gpu`; MIT OR Apache-2.0), used as they are. This crate is the small part between them
//! and a Graybox paint layer:
//!
//! - [`Device`] is the GPU device strokes are painted with. It is **a device of its own**, not
//!   the window's: ProCraft's renderer makes its device itself (its limits, its lost-device and
//!   error handling, its pipeline cache), and a fault in it can't take the window down. Making it
//!   takes seconds (the renderer's shaders are compiled), so it is made on a thread of its own,
//!   ahead of the first stroke ([`Device::start`]); nothing is made before that.
//! - [`Surface`] is one paint layer on that device: its pixels are uploaded once, strokes are
//!   painted over them as the pen moves, what a frame's samples changed is read back to be shown
//!   ([`Surface::shown`]), and the box a whole stroke changed is read back to be stored in the
//!   document ([`Surface::read`]).
//! - [`Painter`] is a [`figcraft_paint::Rasterizer`], which is how the engine's `paint.stroke`
//!   command paints.
//!
//! Desktop only: in the browser build the crate is empty (paint layers show there, read-only).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![cfg(not(target_arch = "wasm32"))]

pub mod fill;
pub mod library;
pub mod preview;
mod procraft;

use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError, mpsc};

use figcraft_paint::{Mask, Patch, Raster, Rasterizer, Rect, Sample, Stroke, Tool};
use procraft_engine::brush::Brush;
use procraft_engine::document::{Document, LayerId};
use procraft_engine::geom::{IRect, Vec2};
use procraft_engine::input::Pointer;
use procraft_engine::stroke::{InputSettings, Stamp, StrokeBuilder};
use procraft_gpu::{Canvas, Gpu, StrokeStyle, StrokeTool, wgpu};

/// The brush a stroke is painted with when it names none.
pub const DEFAULT_BRUSH: &str = "Round Pen";

/// The brushes that come with the app, in library order: ProCraft's own sets.
pub fn brushes() -> Vec<Brush> {
    library::Library::stock().sets().iter().flat_map(|set| set.brushes.iter().map(|e| (*e.brush).clone())).collect()
}

/// Where the brush renderer's device is in its making.
#[derive(Clone)]
pub enum Progress {
    /// Nobody asked for it yet.
    Cold,
    /// Being made (seconds).
    Starting,
    Ready(Gpu),
    /// It couldn't be made (why).
    Failed(String),
}

/// The GPU device strokes are painted with, made on a thread of its own. A clone is the same device.
#[derive(Clone, Default)]
pub struct Device {
    state: Arc<(Mutex<State>, Condvar)>,
}

#[derive(Default)]
enum State {
    #[default]
    Cold,
    Starting,
    Ready(Gpu),
    Failed(String),
}

/// Makes the device and everything the first stroke would otherwise wait for: the renderer's
/// pipelines, the brushes' shapes and grains, and one small stroke painted and read back.
fn make() -> Result<Gpu, String> {
    let started = std::time::Instant::now();
    // Direct3D 12 first on Windows, as the window's own (a Vulkan driver that faults takes the whole
    // app with it), then what ProCraft tries next.
    let first = if cfg!(windows) { Gpu::backends().iter().position(|b| b.contains(wgpu::Backends::DX12)).unwrap_or(0) } else { 0 };
    let (gpu, backend) = Gpu::for_canvases_from(first, |_| {}).map_err(|e| format!("painting needs a GPU, and none could be started ({e})"))?;
    let made = started.elapsed().as_millis();
    gpu.checked(|| {
        gpu.prepare_canvases();
        let brush = brushes().into_iter().find(|b| b.name == DEFAULT_BRUSH)?;
        let mut surface = Surface::new(&gpu, &Raster::new(64, 64)?).ok()?;
        let stroke = Stroke {
            brush: String::new(),
            tool: Tool::Paint,
            color: [0.0; 3],
            size: 8.0,
            opacity: 1.0,
            pen: false,
            lock: false,
            seed: 1,
            samples: Vec::new(),
        };
        let mut live = surface.begin(&brush, &stroke);
        let at = |x: f32, time_ms: f64| Sample { x, y: 32.0, pressure: 1.0, tilt: 0.0, azimuth: 0.0, time_ms };
        surface.add(&mut live, &[at(16.0, 0.0), at(48.0, 40.0)]);
        let _ = surface.shown(Rect::new(0, 0, 64, 64));
        surface.end(live).and_then(|rect| surface.read(rect).ok())
    })
    .map_err(|e| format!("the brush renderer couldn't be prepared ({e})"))?;
    log::info!(
        "paint: the brush renderer is ready on {} (its device and pipelines in {made} ms, all of it in {} ms)",
        Gpu::backend_name(backend),
        started.elapsed().as_millis()
    );
    Ok(gpu)
}

impl Device {
    /// A device nobody has asked for yet.
    pub fn new() -> Device {
        Device::default()
    }

    /// The one the app paints with (the editor and the `paint.stroke` command share it).
    pub fn shared() -> &'static Device {
        static SHARED: OnceLock<Device> = OnceLock::new();
        SHARED.get_or_init(Device::new)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts making the device, if nobody has (or the one made was lost). Returns at once.
    pub fn start(&self) {
        {
            let mut state = self.lock();
            match &*state {
                State::Starting => return,
                State::Ready(gpu) if !gpu.is_lost() => return,
                _ => *state = State::Starting,
            }
        }
        let shared = self.state.clone();
        let done = move |made: Result<Gpu, String>| {
            *shared.0.lock().unwrap_or_else(PoisonError::into_inner) = match made {
                Ok(gpu) => State::Ready(gpu),
                Err(why) => {
                    log::warn!("paint: {why}");
                    State::Failed(why)
                }
            };
            shared.1.notify_all();
        };
        let work = {
            let done = done.clone();
            move || done(std::panic::catch_unwind(make).unwrap_or_else(|_| Err("the brush renderer stopped while starting".to_string())))
        };
        if let Err(e) = std::thread::Builder::new().name("paint-device".into()).spawn(work) {
            done(Err(format!("the brush renderer's thread couldn't be started ({e})")));
        }
    }

    /// Where it is, without waiting.
    pub fn progress(&self) -> Progress {
        match &*self.lock() {
            State::Cold => Progress::Cold,
            State::Starting => Progress::Starting,
            State::Ready(gpu) if gpu.is_lost() => Progress::Failed("the GPU device was lost".to_string()),
            State::Ready(gpu) => Progress::Ready(gpu.clone()),
            State::Failed(why) => Progress::Failed(why.clone()),
        }
    }

    /// The device, started now if it wasn't and waited for (seconds, the first time).
    pub fn wait(&self) -> Result<Gpu, String> {
        self.start();
        let mut state = self.lock();
        loop {
            match &*state {
                State::Ready(gpu) => return Ok(gpu.clone()),
                State::Failed(why) => return Err(why.clone()),
                State::Cold | State::Starting => state = self.state.1.wait(state).unwrap_or_else(PoisonError::into_inner),
            }
        }
    }
}

/// What paints the strokes of `paint.stroke`: the device, with the shared brush library
/// ([`library::shared`]).
#[derive(Default)]
pub struct Painter {
    device: Device,
}

impl Painter {
    /// A painter with a device of its own, nothing made yet: the device and the brushes come with
    /// the first stroke.
    pub fn new() -> Painter {
        Painter::default()
    }

    /// A painter on `device`.
    pub fn on(device: Device) -> Painter {
        Painter { device }
    }

    /// The device, made now if it wasn't (waits for it).
    pub fn gpu(&mut self) -> Result<Gpu, String> {
        self.device.wait()
    }

    /// The brush a stroke names `key` (the default one for an empty name): one that comes with
    /// the app, or an imported one.
    pub fn brush(&mut self, key: &str) -> Option<Arc<Brush>> {
        let key = if key.is_empty() { DEFAULT_BRUSH } else { key };
        library::shared().with(|l| l.find(key))
    }

    /// `layer` on the GPU, ready to be painted.
    pub fn open(&mut self, layer: &Raster) -> Result<Surface, String> {
        Surface::new(&self.gpu()?, layer)
    }
}

impl Rasterizer for Painter {
    fn stroke(&mut self, layer: &Raster, stroke: &Stroke) -> Result<Option<Patch>, String> {
        let brush = self.brush(&stroke.brush).ok_or_else(|| format!("there is no brush called \"{}\"", stroke.brush))?;
        let mut surface = self.open(layer)?;
        let mut live = surface.begin(&brush, stroke);
        surface.add(&mut live, &stroke.samples);
        let Some(rect) = surface.end(live) else { return Ok(None) };
        let raster = surface.read(rect)?;
        Ok(Some(Patch { x: rect.x, y: rect.y, raster }))
    }

    fn fill(&mut self, layer: &Raster, at: (u32, u32), color: [f32; 3], tolerance: f32, lock: bool) -> Result<Option<Patch>, String> {
        Ok(fill::pour(layer, at, color, tolerance, lock))
    }

    fn brushes(&self) -> Vec<String> {
        library::shared().with(library::Library::keys)
    }

    fn brush_sets(&self) -> Vec<(String, Vec<String>)> {
        library::shared().with(|l| l.sets().iter().map(|s| (s.name.clone(), s.brushes.iter().map(|e| e.key.clone()).collect())).collect())
    }
}

/// A stroke being painted on a [`Surface`].
pub struct Live {
    builder: StrokeBuilder,
    /// The time given to the next sample that comes without one.
    clock: f64,
    /// Everything the stroke has reached so far.
    reached: Option<IRect>,
    /// Where its tip was drawn last (the stretch from what is laid for good on to the pointer,
    /// drawn again each frame): shown again when the tip moves on.
    tip: Option<IRect>,
}

/// One paint layer on the GPU.
pub struct Surface {
    gpu: Gpu,
    canvas: Canvas,
    doc: Document,
    layer: LayerId,
    width: u32,
    height: u32,
    /// What is still to be drawn of a stroke's last samples (the renderer spreads heavy work over
    /// frames): shown again by the next [`Surface::settle`].
    owed: Option<IRect>,
    /// The buffer pixels to show come back through, kept from frame to frame.
    back: Option<wgpu::Buffer>,
    /// The layer's selection: strokes and fills keep inside it (none: the whole layer takes them).
    mask: Option<Mask>,
}

fn irect(r: Rect) -> IRect {
    let i = |v: u32| i32::try_from(v).unwrap_or(i32::MAX);
    IRect::new(i(r.x), i(r.y), i(r.right()), i(r.bottom()))
}

/// The box round `stamps` (a dab reaches a little past its radius when it is turned).
fn reach(stamps: &[Stamp]) -> Option<IRect> {
    let mut out: Option<IRect> = None;
    for s in stamps {
        let r = if s.radius.is_finite() { s.radius.abs() * 1.5 + 3.0 } else { continue };
        if !(s.center.x.is_finite() && s.center.y.is_finite()) {
            continue;
        }
        let lim = |v: f32| v.clamp(-1e7, 1e7) as i32;
        let b = IRect::new(lim((s.center.x - r).floor()), lim((s.center.y - r).floor()), lim((s.center.x + r).ceil()), lim((s.center.y + r).ceil()));
        out = Some(out.map_or(b, |o| o.union(b)));
    }
    out
}

impl Surface {
    /// `pixels` on `gpu`, ready to be painted.
    pub fn new(gpu: &Gpu, pixels: &Raster) -> Result<Surface, String> {
        let (width, height) = (pixels.width(), pixels.height());
        let mut doc = Document::new(width, height);
        // (only the layer is ever read or shown; the paper under it is ProCraft's own)
        doc.background_visible = false;
        let layer = doc.current();
        let mut canvas = Canvas::new(gpu, &doc).map_err(|e| format!("the GPU couldn't make a {width}×{height} painting ({e})"))?;
        let mut surface_pixels = Ok(());
        if let Some(used) = pixels.used()
            && let Some(part) = pixels.crop(used)
        {
            surface_pixels = canvas.upload_layer_part(gpu, layer, irect(used), &part.premultiplied());
        }
        surface_pixels.map_err(|e| format!("the GPU didn't take the layer's pixels ({e})"))?;
        canvas.render(gpu, &mut doc, None);
        Ok(Surface { gpu: gpu.clone(), canvas, doc, layer, width, height, owed: None, back: None, mask: None })
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Whether its device was lost (it paints nothing more: a new surface on a new device is needed).
    pub fn is_lost(&self) -> bool {
        self.gpu.is_lost()
    }

    fn on_layer(&self, r: IRect) -> Option<Rect> {
        let r = r.intersect(IRect::from_size(self.width, self.height));
        let u = |v: i32| u32::try_from(v).unwrap_or(0);
        (!r.is_empty()).then(|| Rect::new(u(r.x0), u(r.y0), r.width(), r.height()))
    }

    /// Makes the pixels at `at` those of `pixels` (the document changed under the surface: an
    /// undo, a redo, another stroke stored by someone else).
    /// Pours `color` into the area joined to the pixel at `at` ([`fill::pour`]): the box it
    /// changed, none when it changed nothing. With `lock` the layer's transparency stays as it is.
    /// Not under an open stroke.
    pub fn fill(&mut self, at: (u32, u32), color: [f32; 3], tolerance: f32, lock: bool) -> Result<Option<Rect>, String> {
        let layer = self.read(Rect::new(0, 0, self.width, self.height))?;
        let Some(mut patch) = fill::pour(&layer, at, color, tolerance, lock) else { return Ok(None) };
        let rect = Rect::new(patch.x, patch.y, patch.raster.width(), patch.raster.height());
        // (with a selection, only what is selected takes the colour)
        if let Some(mask) = &self.mask {
            let Some(before) = layer.crop(rect) else { return Ok(None) };
            let Some(kept) = mask.confine(rect.x, rect.y, &before, &patch.raster) else { return Ok(None) };
            if kept == before {
                return Ok(None);
            }
            patch.raster = kept;
        }
        self.upload(rect, &patch.raster)?;
        Ok(Some(rect))
    }

    /// Sets the layer's selection (none: all of it): strokes begun and fills poured from now on
    /// keep inside it. One of another size than the layer selects everything.
    pub fn select(&mut self, mask: Option<&Mask>) {
        let mask = mask.filter(|m| (m.width(), m.height()) == (self.width, self.height));
        self.canvas.set_selection(&self.gpu, mask.map(Mask::data));
        self.mask = mask.cloned();
    }

    pub fn upload(&mut self, at: Rect, pixels: &Raster) -> Result<(), String> {
        let at = at.intersect(Rect::new(0, 0, self.width, self.height));
        if at.is_empty() || pixels.width() != at.width || pixels.height() != at.height {
            return Ok(());
        }
        self.canvas
            .upload_layer_part(&self.gpu, self.layer, irect(at), &pixels.premultiplied())
            .map_err(|e| format!("the GPU didn't take the layer's pixels ({e})"))?;
        self.canvas.render(&self.gpu, &mut self.doc, None);
        Ok(())
    }

    /// Starts a stroke with `brush`, as `stroke` says (its samples are added with [`Surface::add`]).
    pub fn begin(&mut self, brush: &Brush, stroke: &Stroke) -> Live {
        let tool = match stroke.tool {
            Tool::Paint => StrokeTool::Paint,
            Tool::Erase => StrokeTool::Erase,
            Tool::Smudge => StrokeTool::Smudge,
        };
        let unit = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 1.0 };
        let mut style = StrokeStyle::for_brush(brush, tool, stroke.color.map(unit), brush.opacity(unit(stroke.opacity)), stroke.lock);
        self.canvas.use_sources(&self.gpu, &mut style, brush);
        let size = if stroke.size.is_finite() { stroke.size.clamp(0.5, figcraft_paint::stroke::MAX_SIZE) } else { 1.0 };
        let pointer = if stroke.pen { Pointer::Stylus } else { Pointer::Mouse };
        // the pen is taken as one that doesn't say how it leans, until a tablet tells us it does
        let input = InputSettings { tilt_known: false, ..InputSettings::default() };
        let mut builder = StrokeBuilder::with_seed(brush.clone(), size, pointer, stroke.seed).with_input(input);
        self.canvas.begin_stroke(self.layer, style);
        self.canvas.brush_across(size);
        // (as ProCraft's own app starts a stroke: paint laid in place, and a stroke whose start
        // taper doesn't show in its tip, hold their first stamps until those no longer change, so
        // the end lays again only what it changes)
        if style.paints_in_place() && !self.canvas.shows_tip() && !self.canvas.is_pencil() {
            builder.hold_start();
        }
        if self.canvas.shows_tip() && !builder.shows_tip() {
            builder.hold_start();
        }
        self.canvas.may_lay_again(builder.end_may_change_laid());
        self.owed = None;
        Live { builder, clock: 0.0, reached: None, tip: None }
    }

    /// Whether the open stroke is a smudge whose end taper reaches back over what it lays as it
    /// goes (its last stamps wait until the taper no longer reaches them).
    fn smudge_holds_end(&self, builder: &StrokeBuilder) -> bool {
        self.canvas.stroke_tool() == Some(StrokeTool::Smudge) && !self.canvas.is_pencil() && builder.end_reaches_back()
    }

    /// Lays what `samples` add to the open stroke and draws its tip: the stretch from what is laid
    /// for good on to the pointer itself, as it would be were the stroke to end here. The brush's
    /// smoothing settles a stroke some way behind the pen; without the tip that is where the
    /// stroke would stop on screen. The box these stamps reach, the tip's included.
    fn lay(&mut self, live: &mut Live, samples: &[procraft_engine::input::Sample]) -> Option<IRect> {
        let builder = &mut live.builder;
        let mut fresh: Option<IRect> = None;
        let mut reached = |stamps: &[Stamp]| {
            if let Some(r) = reach(stamps) {
                fresh = Some(fresh.map_or(r, |f: IRect| f.union(r)));
            }
        };
        let tip;
        if self.smudge_holds_end(builder) {
            // a smudge moves the paint under it as it goes: it shows no tip
            let laid = builder.add_short_of_end(samples);
            reached(&laid);
            self.canvas.add_stamps(&laid);
            tip = Vec::new();
        } else if self.canvas.shows_tip() && builder.shows_tip() {
            let kept = builder.add_kept(samples);
            reached(&kept);
            self.canvas.add_stamps(&kept);
            tip = builder.tip_now();
            self.canvas.set_tip(&tip);
        } else {
            let added = builder.add(samples);
            if builder.take_turned() {
                // its first stamps turned to the way it goes: the few laid so far, laid again
                let placed = builder.placed_stamps();
                reached(&placed);
                self.canvas.replace_stamps(&placed);
            } else {
                reached(&added);
                self.canvas.add_stamps(&added);
            }
            let mut ahead = builder.held_back();
            ahead.extend(builder.preview_to_input(&[]));
            if self.canvas.shows_tip() {
                self.canvas.set_tip(&ahead);
            } else if self.canvas.shows_in_place_tip() {
                self.canvas.set_in_place_tip(&ahead, &[]);
            } else {
                ahead = builder.preview(&[]);
                self.canvas.set_prediction(&ahead);
            }
            tip = ahead;
        }
        // the tip is drawn anew each time: where it was is shown again too
        let was = std::mem::replace(&mut live.tip, reach(&tip));
        for part in [was, live.tip].into_iter().flatten() {
            fresh = Some(fresh.map_or(part, |f| f.union(part)));
        }
        fresh
    }

    /// Paints on along `samples` and draws what there is. The box of the layer to show again
    /// ([`Surface::shown`]): where these samples painted, with anything an earlier frame still owed.
    pub fn add(&mut self, live: &mut Live, samples: &[Sample]) -> Option<Rect> {
        let samples: Vec<procraft_engine::input::Sample> = samples
            .iter()
            .filter(|s| s.is_finite())
            .map(|s| {
                // time must go forwards for the brush's speed to mean anything
                live.clock = if s.time_ms > live.clock { s.time_ms } else { live.clock + 1.0 };
                procraft_engine::input::Sample {
                    pos: Vec2::new(s.x, s.y),
                    pressure: s.pressure.clamp(0.0, 1.0),
                    tilt: s.tilt,
                    azimuth: s.azimuth,
                    roll: 0.0,
                    time_ms: live.clock,
                }
            })
            .collect();
        if samples.is_empty() {
            return self.settle();
        }
        let fresh = self.lay(live, &samples);
        if let Some(fresh) = fresh {
            live.reached = Some(live.reached.map_or(fresh, |r| r.union(fresh)));
            self.owed = Some(self.owed.map_or(fresh, |o| o.union(fresh)));
        }
        self.settle()
    }

    /// Draws on what the renderer still owes of the open stroke (it lays heavy work over several
    /// frames). The box to show again, None when the picture on screen is already the latest.
    pub fn settle(&mut self) -> Option<Rect> {
        let owed = self.owed?;
        self.canvas.render(&self.gpu, &mut self.doc, None);
        if !self.canvas.wants_render() {
            self.owed = None;
        }
        self.on_layer(owed)
    }

    /// Whether [`Surface::settle`] has more to draw (ask for another frame).
    pub fn unsettled(&self) -> bool {
        self.owed.is_some()
    }

    /// Ends the stroke. The box of pixels it changed, None when it changed none.
    pub fn end(&mut self, mut live: Live) -> Option<Rect> {
        // (as ProCraft's own app ends a stroke) a smudge has laid its stamps for good as they
        // came: only the rest is laid, tapered
        if self.canvas.stroke_tool() == Some(StrokeTool::Smudge) || self.canvas.is_pencil() {
            let drawn = match live.builder.laid_short_of_end() {
                Some(laid) => laid,
                None => {
                    live.builder.hold_laid();
                    live.builder.stamp_count()
                }
            };
            self.canvas.add_stamps(&live.builder.finish_from(drawn));
        } else {
            // a painted or erased stroke is drawn in its final form (a taper, a smoothed tail):
            // where nothing laid changes only the rest is laid, else the whole of it again
            let changed = self.canvas.laid_count().and_then(|n| Some((n, live.builder.finish_changed(n)?)));
            match changed {
                Some((n, (from, rest))) if from == n => self.canvas.end_with(&rest),
                Some((_, (from, rest))) if self.canvas.replace_stamps_after(from, &rest) => {}
                _ => {
                    let all = live.builder.finish();
                    self.canvas.replace_stamps(&all);
                }
            }
        }
        self.canvas.end_stroke();
        self.canvas.render_finished(&self.gpu, &mut self.doc);
        // the document's history is the one that counts: the renderer keeps none of its own
        self.canvas.forget_history();
        self.owed = None;
        let (reached, _) = self.canvas.last_stroke()?;
        // (the end may have pulled the stroke in from where its live samples and its tip reached)
        let reached = [live.reached, live.tip].into_iter().flatten().fold(reached, |all, r| all.union(r));
        self.on_layer(reached)
    }

    /// Drops the open stroke: the layer is as it was before it. The box to show again.
    pub fn cancel(&mut self, live: Live) -> Option<Rect> {
        self.canvas.cancel_stroke();
        self.canvas.render_finished(&self.gpu, &mut self.doc);
        self.owed = None;
        let reached = [live.reached, live.tip].into_iter().flatten().reduce(|all, r| all.union(r));
        self.on_layer(reached?)
    }

    /// The layer's pixels inside `rect`, as they are now (while a stroke is open: without it).
    pub fn read(&self, rect: Rect) -> Result<Raster, String> {
        let rect = rect.intersect(Rect::new(0, 0, self.width, self.height));
        let pixels = self
            .canvas
            .read_layer_part(&self.gpu, self.layer, irect(rect))
            .map_err(|e| format!("the painting couldn't be read back from the GPU ({e})"))?;
        Raster::from_premultiplied(rect.width, rect.height, pixels).ok_or_else(|| "the GPU gave back a picture of the wrong size".to_string())
    }

    /// What there is to see inside `rect`: the layer with the stroke being painted on it, as
    /// premultiplied RGBA8 rows (what a screen texture takes), with the box they are of (`rect`
    /// cut to the layer).
    pub fn shown(&mut self, rect: Rect) -> Result<(Rect, Vec<u8>), String> {
        let rect = rect.intersect(Rect::new(0, 0, self.width, self.height));
        if rect.is_empty() {
            return Ok((rect, Vec::new()));
        }
        if self.gpu.is_lost() {
            return Err("the GPU device was lost".to_string());
        }
        let failed = |e: &dyn std::fmt::Display| format!("the painting couldn't be read back from the GPU ({e})");
        let row = rect.width as usize * 4;
        let align = u64::from(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let padded = (u64::from(rect.width) * 4).div_ceil(align) * align;
        let size = padded * u64::from(rect.height);
        let buffer = match self.back.take().filter(|b| b.size() >= size) {
            Some(b) => b,
            None => self.gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("graybox paint shown"),
                // (room to spare: the next frame's box is rarely the same size)
                size: size.max(1 << 20).next_power_of_two(),
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        };
        let mut encoder = self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("graybox paint shown") });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: self.canvas.composite_texture(),
                mip_level: 0,
                origin: wgpu::Origin3d { x: rect.x, y: rect.y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: u32::try_from(padded).ok(), rows_per_image: Some(rect.height) },
            },
            wgpu::Extent3d { width: rect.width, height: rect.height, depth_or_array_layers: 1 },
        );
        self.gpu.queue.submit([encoder.finish()]);
        let (tx, rx) = mpsc::channel();
        buffer.slice(..size).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        procraft_gpu::poll(&self.gpu.device, wgpu::PollType::wait_indefinitely()).map_err(|e| failed(&e))?;
        rx.recv().map_err(|e| failed(&e))?.map_err(|e| failed(&e))?;
        let mut out = Vec::with_capacity(row * rect.height as usize);
        {
            let view = buffer.slice(..size).get_mapped_range().map_err(|e| failed(&e))?;
            for line in view.chunks(usize::try_from(padded).unwrap_or(usize::MAX).max(1)) {
                out.extend_from_slice(line.get(..row).unwrap_or(line));
            }
        }
        buffer.unmap();
        self.back = Some(buffer);
        Ok((rect, out))
    }
}
