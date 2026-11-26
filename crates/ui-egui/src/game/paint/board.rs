//! What an open paint layer is painted on: the brush renderer's surface in the desktop app
//! (`figcraft-paint-gpu`: ProCraft's engine on a GPU device of its own), a plain stand-in in tests,
//! and nothing in the browser build, where paint layers only show.

use figcraft_paint::{Raster, Rect, Sample, Stroke};

/// One paint layer held ready to be painted, a stroke at a time.
pub(crate) trait Board {
    /// The renderer's device is gone: the board has to be made again.
    fn lost(&self) -> bool;
    /// Puts `pixels` in the place of what box `at` held (undo, redo, another hand's change).
    fn upload(&mut self, at: Rect, pixels: &Raster) -> Result<(), String>;
    /// Starts `stroke` (its samples come with [`Board::add`]). False when its brush doesn't exist.
    fn begin(&mut self, stroke: &Stroke) -> bool;
    /// Paints the next samples of the stroke; the box of the layer that looks different now.
    fn add(&mut self, samples: &[Sample]) -> Option<Rect>;
    /// Draws what the renderer still owed of the last samples (it spreads heavy work over frames);
    /// the box that changed, none when it owed nothing.
    fn settle(&mut self) -> Option<Rect>;
    /// Ends the stroke, which is now part of the layer: the box it changed (none: it painted nothing).
    fn end(&mut self) -> Option<Rect>;
    /// Drops the stroke: the box that shows the layer as it was again.
    fn cancel(&mut self) -> Option<Rect>;
    /// Pours `color` (RGB, 0 to 1) into the area joined to the pixel at `at` whose colour is
    /// within `tolerance` (0 to 1) of that pixel's: the box it changed (none: nothing changed).
    /// Not under an open stroke.
    fn fill(&mut self, at: (u32, u32), color: [f32; 3], tolerance: f32) -> Result<Option<Rect>, String>;
    /// The layer's pixels in `rect`, without a stroke still open.
    fn read(&self, rect: Rect) -> Result<Raster, String>;
    /// What is to be shown of `rect` (the part on the layer): the layer with the open stroke, as
    /// premultiplied RGBA rows.
    fn shown(&mut self, rect: Rect) -> Result<(Rect, Vec<u8>), String>;
}

/// How far the brush renderer is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Progress {
    /// Being made (seconds, the first time).
    Starting,
    // (never in the browser build: it has no brush renderer)
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Ready,
    /// There is none, and why.
    Failed(String),
}

/// Where boards come from.
pub(crate) trait Studio {
    /// Starts making the renderer, if it isn't made or being made. Returns at once.
    fn wake(&mut self);
    /// Whether [`Studio::wake`] was ever asked for.
    fn woken(&self) -> bool;
    fn progress(&mut self) -> Progress;
    /// A board holding `pixels`; only once the renderer is ready.
    fn open(&mut self, pixels: &Raster) -> Result<Box<dyn Board>, String>;
}

/// The app's studio: the GPU brush renderer on the desktop, none in the browser.
pub(crate) fn studio() -> Box<dyn Studio> {
    // Tests paint on a plain stand-in: no test starts a GPU device.
    #[cfg(test)]
    {
        Box::new(super::tests::Fake::default())
    }
    #[cfg(all(not(test), not(target_arch = "wasm32")))]
    {
        Box::new(gpu::Gpu::default())
    }
    #[cfg(target_arch = "wasm32")]
    {
        Box::new(Unavailable)
    }
}

/// The browser build has no brush renderer (tests have it too, to see what the browser does).
#[cfg(any(test, target_arch = "wasm32"))]
pub(super) struct Unavailable;

#[cfg(any(test, target_arch = "wasm32"))]
impl Studio for Unavailable {
    fn wake(&mut self) {}

    fn woken(&self) -> bool {
        true
    }

    fn progress(&mut self) -> Progress {
        Progress::Failed("it works in the desktop app only (here paint layers show as they are)".to_string())
    }

    fn open(&mut self, _: &Raster) -> Result<Box<dyn Board>, String> {
        Err("there is no brush renderer in the browser".to_string())
    }
}

#[cfg(all(not(test), not(target_arch = "wasm32")))]
mod gpu {
    use figcraft_paint::{Raster, Rect, Sample, Stroke};
    use figcraft_paint_gpu::{Device, Live, Painter, Surface};

    use super::{Board, Progress, Studio};

    /// The shared brush renderer ([`Device::shared`]: the `paint.stroke` command paints with it too).
    #[derive(Default)]
    pub(super) struct Gpu {
        woken: bool,
    }

    impl Studio for Gpu {
        fn wake(&mut self) {
            self.woken = true;
            Device::shared().start();
        }

        fn woken(&self) -> bool {
            self.woken
        }

        fn progress(&mut self) -> Progress {
            match Device::shared().progress() {
                figcraft_paint_gpu::Progress::Cold => {
                    self.wake();
                    Progress::Starting
                }
                figcraft_paint_gpu::Progress::Starting => Progress::Starting,
                figcraft_paint_gpu::Progress::Ready(_) => Progress::Ready,
                figcraft_paint_gpu::Progress::Failed(why) => Progress::Failed(why),
            }
        }

        fn open(&mut self, pixels: &Raster) -> Result<Box<dyn Board>, String> {
            let figcraft_paint_gpu::Progress::Ready(gpu) = Device::shared().progress() else {
                return Err("the brush renderer isn't ready".to_string());
            };
            let surface = Surface::new(&gpu, pixels)?;
            Ok(Box::new(Painted { surface, live: None, painter: Painter::on(Device::shared().clone()) }))
        }
    }

    /// A layer on the GPU and the stroke open on it.
    struct Painted {
        surface: Surface,
        live: Option<Live>,
        /// Where the brushes come from.
        painter: Painter,
    }

    impl Board for Painted {
        fn lost(&self) -> bool {
            self.surface.is_lost()
        }

        fn upload(&mut self, at: Rect, pixels: &Raster) -> Result<(), String> {
            self.surface.upload(at, pixels)
        }

        fn begin(&mut self, stroke: &Stroke) -> bool {
            if let Some(open) = self.live.take() {
                self.surface.cancel(open);
            }
            let Some(brush) = self.painter.brush(&stroke.brush) else { return false };
            self.live = Some(self.surface.begin(&brush, stroke));
            true
        }

        fn add(&mut self, samples: &[Sample]) -> Option<Rect> {
            let live = self.live.as_mut()?;
            self.surface.add(live, samples)
        }

        fn settle(&mut self) -> Option<Rect> {
            if self.surface.unsettled() { self.surface.settle() } else { None }
        }

        fn end(&mut self) -> Option<Rect> {
            let live = self.live.take()?;
            self.surface.end(live)
        }

        fn cancel(&mut self) -> Option<Rect> {
            let live = self.live.take()?;
            self.surface.cancel(live)
        }

        fn fill(&mut self, at: (u32, u32), color: [f32; 3], tolerance: f32) -> Result<Option<Rect>, String> {
            if self.live.is_some() {
                return Err("a stroke is being drawn".to_string());
            }
            self.surface.fill(at, color, tolerance)
        }

        fn read(&self, rect: Rect) -> Result<Raster, String> {
            self.surface.read(rect)
        }

        fn shown(&mut self, rect: Rect) -> Result<(Rect, Vec<u8>), String> {
            self.surface.shown(rect)
        }
    }
}
