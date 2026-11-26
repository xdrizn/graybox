//! A brush stroke as it is asked for, and what paints it.
//!
//! The brush engine and its renderer are not in this crate (they need a GPU): whoever has them
//! implements [`Rasterizer`], and the engine's `paint.stroke` command hands it the stroke.

use crate::raster::Raster;

/// The most input samples one stroke takes.
pub const MAX_SAMPLES: usize = 100_000;
/// The widest a brush may be asked to paint, in pixels.
pub const MAX_SIZE: f32 = 4096.0;

/// What the stroke does to the layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Paint,
    Erase,
    /// Drags the paint that is there along with the brush; lays none of its own.
    Smudge,
}

/// One point of the pen's path, in the layer's pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub x: f32,
    pub y: f32,
    /// How hard the pen presses, 0 to 1.
    pub pressure: f32,
    /// How far the pen leans from upright, radians (0 upright).
    pub tilt: f32,
    /// Which way it leans, radians clockwise from up.
    pub azimuth: f32,
    /// When, in milliseconds from any fixed start.
    pub time_ms: f64,
}

impl Sample {
    pub fn is_finite(&self) -> bool {
        [self.x, self.y, self.pressure, self.tilt, self.azimuth].iter().all(|v| v.is_finite()) && self.time_ms.is_finite()
    }
}

/// A whole stroke: which brush, how, and where it went.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    /// The brush's name in the brush library.
    pub brush: String,
    pub tool: Tool,
    /// The colour, sRGB, each 0 to 1.
    pub color: [f32; 3],
    /// The brush's width in pixels.
    pub size: f32,
    /// 0 to 1.
    pub opacity: f32,
    /// Whether the samples carry real pen pressure (a mouse's don't: the brush then draws at full
    /// pressure).
    pub pen: bool,
    /// The layer's transparency is locked: the stroke changes the colour of what is painted and
    /// leaves what is clear clear.
    pub lock: bool,
    /// What the brush's random parts (jitter, scatter) start from: the same seed paints the same
    /// stroke.
    pub seed: u32,
    pub samples: Vec<Sample>,
}

/// The pixels a stroke changed: `raster` goes at `x`, `y` of the layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Patch {
    pub x: u32,
    pub y: u32,
    pub raster: Raster,
}

/// Something that can paint a stroke.
pub trait Rasterizer: Send {
    /// Paints `stroke` over `layer` and gives the pixels it changed (None when it changed none).
    /// The error says, for the person who asked, why it couldn't.
    fn stroke(&mut self, layer: &Raster, stroke: &Stroke) -> Result<Option<Patch>, String>;

    /// Pours `color` (RGB, 0 to 1) into the part of `layer` joined to the pixel at `at` whose
    /// colour is within `tolerance` (0 to 1) of that pixel's, soft edges kept soft. With `lock`
    /// the layer's transparency stays as it is. The pixels it changed (None when it changed none).
    fn fill(&mut self, layer: &Raster, at: (u32, u32), color: [f32; 3], tolerance: f32, lock: bool) -> Result<Option<Patch>, String> {
        let _ = (layer, at, color, tolerance, lock);
        Err("this brush renderer doesn't fill".to_string())
    }

    /// The names of the brushes it knows, in library order.
    fn brushes(&self) -> Vec<String>;
    /// The brush sets it knows, in library order: each set's name and its brushes' names.
    fn brush_sets(&self) -> Vec<(String, Vec<String>)> {
        vec![("Brushes".to_string(), self.brushes())]
    }
}
