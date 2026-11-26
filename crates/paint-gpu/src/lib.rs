//! Graybox painting (G18): brush strokes painted on the GPU.
//!
//! The brushes, the stroke's geometry and the renderer are ProCraft's (`procraft-engine`,
//! `procraft-gpu`; MIT OR Apache-2.0), used as they are. This crate is the small part between them
//! and a Graybox paint layer:
//!
//! - [`Painter`] owns the GPU device strokes are painted with. It is **a device of its own**, not
//!   the window's: ProCraft's renderer makes its device itself (its limits, its lost-device and
//!   error handling, its pipeline cache), and a fault in it can't take the window down. Nothing is
//!   made until the first stroke.
//! - [`Surface`] is one paint layer on that device: its pixels are uploaded once, strokes are
//!   painted over them as the pen moves, and the box a stroke changed is read back to be stored in
//!   the document.
//! - [`Painter`] is also a [`figcraft_paint::Rasterizer`], which is how the engine's `paint.stroke`
//!   command paints.
//!
//! Desktop only: in the browser build the crate is empty (paint layers show there, read-only).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![cfg(not(target_arch = "wasm32"))]

use figcraft_paint::{Patch, Raster, Rasterizer, Rect, Sample, Stroke, Tool};
use procraft_engine::brush::Brush;
use procraft_engine::document::{Document, LayerId};
use procraft_engine::geom::{IRect, Vec2};
use procraft_engine::input::Pointer;
use procraft_engine::stroke::{InputSettings, StrokeBuilder};
use procraft_gpu::{Canvas, Gpu, StrokeStyle, StrokeTool};

/// The brush a stroke is painted with when it names none.
pub const DEFAULT_BRUSH: &str = "Round Pen";

/// The brushes that come with the app, in library order: ProCraft's own sets.
pub fn brushes() -> Vec<Brush> {
    procraft_engine::library::library().into_iter().flat_map(|set| set.brushes).collect()
}

/// What paints strokes: the GPU device (made at the first stroke) and the brush library.
#[derive(Default)]
pub struct Painter {
    gpu: Option<Gpu>,
    brushes: Vec<Brush>,
}

impl Painter {
    /// A painter with nothing made yet: the device and the brushes come with the first stroke.
    pub fn new() -> Painter {
        Painter::default()
    }

    /// The device, made now if it wasn't: Direct3D 12 first on Windows, as the window's own (a
    /// Vulkan driver that faults takes the whole app with it), then what ProCraft tries next.
    pub fn gpu(&mut self) -> Result<Gpu, String> {
        if let Some(gpu) = self.gpu.as_ref().filter(|g| !g.is_lost()) {
            return Ok(gpu.clone());
        }
        let started = std::time::Instant::now();
        let first = if cfg!(windows) { Gpu::backends().iter().position(|b| b.contains(procraft_gpu::wgpu::Backends::DX12)).unwrap_or(0) } else { 0 };
        let (gpu, backend) = Gpu::for_canvases_from(first, |_| {}).map_err(|e| format!("painting needs a GPU, and none could be started ({e})"))?;
        log::info!("paint: the brush renderer started on {} in {} ms", Gpu::backend_name(backend), started.elapsed().as_millis());
        self.gpu = Some(gpu.clone());
        Ok(gpu)
    }

    /// The brush called `name` (the default one for an empty name).
    pub fn brush(&mut self, name: &str) -> Option<Brush> {
        if self.brushes.is_empty() {
            self.brushes = brushes();
        }
        let name = if name.is_empty() { DEFAULT_BRUSH } else { name };
        self.brushes.iter().find(|b| b.name == name).cloned()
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

    fn brushes(&self) -> Vec<String> {
        brushes().into_iter().map(|b| b.name).collect()
    }
}

/// A stroke being painted on a [`Surface`].
pub struct Live {
    builder: StrokeBuilder,
    /// The time given to the next sample that comes without one.
    clock: f64,
}

/// One paint layer on the GPU.
pub struct Surface {
    gpu: Gpu,
    canvas: Canvas,
    doc: Document,
    layer: LayerId,
    width: u32,
    height: u32,
}

fn irect(r: Rect) -> IRect {
    let i = |v: u32| i32::try_from(v).unwrap_or(i32::MAX);
    IRect::new(i(r.x), i(r.y), i(r.right()), i(r.bottom()))
}

impl Surface {
    fn new(gpu: &Gpu, pixels: &Raster) -> Result<Surface, String> {
        let (width, height) = (pixels.width(), pixels.height());
        let mut doc = Document::new(width, height);
        // (only the layer is ever read; the paper under it is ProCraft's own)
        doc.background_visible = false;
        let layer = doc.current();
        let mut canvas = Canvas::new(gpu, &doc).map_err(|e| format!("the GPU couldn't make a {width}×{height} painting ({e})"))?;
        if let Some(used) = pixels.used()
            && let Some(part) = pixels.crop(used)
        {
            canvas
                .upload_layer_part(gpu, layer, irect(used), &part.premultiplied())
                .map_err(|e| format!("the GPU didn't take the layer's pixels ({e})"))?;
        }
        canvas.render(gpu, &mut doc, None);
        Ok(Surface { gpu: gpu.clone(), canvas, doc, layer, width, height })
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Starts a stroke with `brush`, as `stroke` says (its samples are added with [`Surface::add`]).
    pub fn begin(&mut self, brush: &Brush, stroke: &Stroke) -> Live {
        let tool = match stroke.tool {
            Tool::Paint => StrokeTool::Paint,
            Tool::Erase => StrokeTool::Erase,
        };
        let unit = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 1.0 };
        let mut style = StrokeStyle::for_brush(brush, tool, stroke.color.map(unit), brush.opacity(unit(stroke.opacity)), false);
        self.canvas.use_sources(&self.gpu, &mut style, brush);
        let size = if stroke.size.is_finite() { stroke.size.clamp(0.5, figcraft_paint::stroke::MAX_SIZE) } else { 1.0 };
        let pointer = if stroke.pen { Pointer::Stylus } else { Pointer::Mouse };
        // the pen is taken as one that doesn't say how it leans, until a tablet tells us it does
        let input = InputSettings { tilt_known: false, ..InputSettings::default() };
        let builder = StrokeBuilder::with_seed(brush.clone(), size, pointer, stroke.seed).with_input(input);
        self.canvas.begin_stroke(self.layer, style);
        self.canvas.brush_across(size);
        Live { builder, clock: 0.0 }
    }

    /// Paints on along `samples` and draws what there is, so it can be read or shown.
    pub fn add(&mut self, live: &mut Live, samples: &[Sample]) {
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
            return;
        }
        let stamps = live.builder.add(&samples);
        self.canvas.add_stamps(&stamps);
        self.canvas.render(&self.gpu, &mut self.doc, None);
    }

    /// Ends the stroke. The box of pixels it changed, None when it changed none.
    pub fn end(&mut self, mut live: Live) -> Option<Rect> {
        // the whole stroke as its end leaves it (a taper, a smoothed tail)
        let all = live.builder.finish();
        self.canvas.replace_stamps(&all);
        self.canvas.end_stroke();
        self.canvas.render(&self.gpu, &mut self.doc, None);
        // the document's history is the one that counts: the renderer keeps none of its own
        self.canvas.forget_history();
        let (reached, _) = self.canvas.last_stroke()?;
        let reached = reached.intersect(IRect::from_size(self.width, self.height));
        let u = |v: i32| u32::try_from(v).unwrap_or(0);
        (!reached.is_empty()).then(|| Rect::new(u(reached.x0), u(reached.y0), reached.width(), reached.height()))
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
}
