//! What an open paint layer is painted on: the brush renderer's surface in the desktop app
//! (`figcraft-paint-gpu`: ProCraft's engine on a GPU device of its own), a plain stand-in in tests,
//! and nothing in the browser build, where paint layers only show.

use figcraft_paint::{Mask, Raster, Rect, Sample, Stroke};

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
    /// With `lock` the layer's transparency stays as it is. Not under an open stroke.
    fn fill(&mut self, at: (u32, u32), color: [f32; 3], tolerance: f32, lock: bool) -> Result<Option<Rect>, String>;
    /// Sets the layer's selection (none: all of it): strokes begun and fills poured from now on
    /// change only what is selected.
    fn select(&mut self, mask: Option<&Mask>);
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

/// A set of the brush library, as the brush list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ShelfSet {
    pub(crate) name: String,
    /// The imported file it was read from, as the app keeps it (none: it comes with the app).
    pub(crate) file: Option<String>,
    /// Each brush: what a stroke names it by, and its name.
    pub(crate) brushes: Vec<(String, String)>,
}

/// What an import of a brush file came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Imported {
    /// The file it is kept as, its sets' names and how many brushes came; `plain` of them draw
    /// with a plain tip, their file naming an image that came with the app that made it.
    Done { file: String, sets: Vec<String>, brushes: usize, plain: usize },
    /// Why the file wasn't taken.
    Refused(String),
}

/// A brush's preview: how much ink each pixel of its sample stroke got, rows top to bottom.
pub(crate) struct Preview {
    pub(crate) size: [usize; 2],
    pub(crate) ink: Vec<u8>,
}

/// Where boards come from, and the brushes they are painted with.
pub(crate) trait Studio {
    /// Starts making the renderer, if it isn't made or being made. Returns at once.
    fn wake(&mut self);
    /// Whether [`Studio::wake`] was ever asked for.
    fn woken(&self) -> bool;
    fn progress(&mut self) -> Progress;
    /// Waits, for `most` at the longest, while the renderer is being made; how far it is then.
    fn wait(&mut self, most: std::time::Duration) -> Progress;
    /// A board holding `pixels`; only once the renderer is ready.
    fn open(&mut self, pixels: &Raster) -> Result<Box<dyn Board>, String>;
    /// A number that changes whenever the brush library does.
    fn shelf_version(&self) -> u64;
    /// The brush library, set by set: the app's own, then the imported ones.
    fn shelf(&self) -> Vec<ShelfSet>;
    /// Where imported brush files are kept from now on (none: for this run only). What is there
    /// is read in the background.
    fn keep_in(&mut self, dir: Option<std::path::PathBuf>);
    /// Imports the brush file at `path`, in the background ([`Studio::imported`] says how it went).
    fn import(&mut self, path: std::path::PathBuf);
    /// Whether brush files are being read.
    fn importing(&self) -> bool;
    /// The imports that finished since the last call.
    fn imported(&mut self) -> Vec<Imported>;
    /// Takes the imported file `file` out of the library and out of where it is kept.
    fn remove(&mut self, file: &str) -> Result<(), String>;
    /// Asks for the previews of these brushes, the first first, in place of what was asked
    /// before; `ctx` is asked for a frame when one is ready.
    fn want_previews(&mut self, keys: Vec<String>, ctx: &egui::Context);
    /// The previews painted since the last call (none: that brush can't be shown).
    fn previews(&mut self) -> Vec<(String, Option<Preview>)>;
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

    fn wait(&mut self, _: std::time::Duration) -> Progress {
        self.progress()
    }

    fn open(&mut self, _: &Raster) -> Result<Box<dyn Board>, String> {
        Err("there is no brush renderer in the browser".to_string())
    }

    fn shelf_version(&self) -> u64 {
        0
    }

    fn shelf(&self) -> Vec<ShelfSet> {
        Vec::new()
    }

    fn keep_in(&mut self, _: Option<std::path::PathBuf>) {}

    fn import(&mut self, _: std::path::PathBuf) {}

    fn importing(&self) -> bool {
        false
    }

    fn imported(&mut self) -> Vec<Imported> {
        Vec::new()
    }

    fn remove(&mut self, _: &str) -> Result<(), String> {
        Err("there are no brushes in the browser".to_string())
    }

    fn want_previews(&mut self, _: Vec<String>, _: &egui::Context) {}

    fn previews(&mut self) -> Vec<(String, Option<Preview>)> {
        Vec::new()
    }
}

#[cfg(all(not(test), not(target_arch = "wasm32")))]
mod gpu {
    use figcraft_paint::{Mask, Raster, Rect, Sample, Stroke};
    use figcraft_paint_gpu::library::{self, Outcome};
    use figcraft_paint_gpu::preview::{self, Previews};
    use figcraft_paint_gpu::{Device, Live, Painter, Surface};

    use super::{Board, Imported, Preview, Progress, ShelfSet, Studio};

    /// The shared brush renderer ([`Device::shared`]: the `paint.stroke` command paints with it too).
    #[derive(Default)]
    pub(super) struct Gpu {
        woken: bool,
        /// Where imported brush files are kept.
        dir: Option<std::path::PathBuf>,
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

        fn wait(&mut self, most: std::time::Duration) -> Progress {
            let started = std::time::Instant::now();
            loop {
                let now = self.progress();
                if now != Progress::Starting || started.elapsed() >= most {
                    return now;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }

        fn open(&mut self, pixels: &Raster) -> Result<Box<dyn Board>, String> {
            let figcraft_paint_gpu::Progress::Ready(gpu) = Device::shared().progress() else {
                return Err("the brush renderer isn't ready".to_string());
            };
            let surface = Surface::new(&gpu, pixels)?;
            Ok(Box::new(Painted { surface, live: None, painter: Painter::on(Device::shared().clone()) }))
        }

        fn shelf_version(&self) -> u64 {
            library::shared().version()
        }

        fn shelf(&self) -> Vec<ShelfSet> {
            library::shared().with(|l| {
                let set = |s: &library::Set| ShelfSet {
                    name: s.name.clone(),
                    file: s.file.clone(),
                    brushes: s.brushes.iter().map(|b| (b.key.clone(), b.name.clone())).collect(),
                };
                l.sets().iter().map(set).collect()
            })
        }

        fn keep_in(&mut self, dir: Option<std::path::PathBuf>) {
            if let Some(dir) = &dir {
                library::shared().load(dir);
            }
            self.dir = dir;
        }

        fn import(&mut self, path: std::path::PathBuf) {
            library::shared().import_path(self.dir.clone(), path);
        }

        fn importing(&self) -> bool {
            library::shared().busy()
        }

        fn imported(&mut self) -> Vec<Imported> {
            let said = |o: Outcome| match o {
                Outcome::Imported { file, sets, brushes, plain } => Imported::Done { file, sets, brushes, plain },
                Outcome::Refused(why) => Imported::Refused(why),
            };
            library::shared().take_outcomes().into_iter().map(said).collect()
        }

        fn remove(&mut self, file: &str) -> Result<(), String> {
            library::shared().remove(self.dir.as_deref(), file)
        }

        fn want_previews(&mut self, keys: Vec<String>, ctx: &egui::Context) {
            let ctx = ctx.clone();
            Previews::shared().want(keys, move || ctx.request_repaint());
        }

        fn previews(&mut self) -> Vec<(String, Option<Preview>)> {
            let size = [preview::WIDTH as usize, preview::HEIGHT as usize];
            Previews::shared().take().into_iter().map(|(key, ink)| (key, ink.map(|ink| Preview { size, ink }))).collect()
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
            // (a brush that is no longer in the library, its set removed: the default one paints)
            let Some(brush) = self.painter.brush(&stroke.brush).or_else(|| self.painter.brush("")) else { return false };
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

        fn fill(&mut self, at: (u32, u32), color: [f32; 3], tolerance: f32, lock: bool) -> Result<Option<Rect>, String> {
            if self.live.is_some() {
                return Err("a stroke is being drawn".to_string());
            }
            self.surface.fill(at, color, tolerance, lock)
        }

        fn select(&mut self, mask: Option<&Mask>) {
            self.surface.select(mask);
        }

        fn read(&self, rect: Rect) -> Result<Raster, String> {
            self.surface.read(rect)
        }

        fn shown(&mut self, rect: Rect) -> Result<(Rect, Vec<u8>), String> {
            self.surface.shown(rect)
        }
    }
}
