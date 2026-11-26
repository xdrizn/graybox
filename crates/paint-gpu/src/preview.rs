//! A brush's preview in the brush list: the sample stroke ProCraft's library shows a brush with
//! (a gentle wave, its pressure swelling in the middle), painted with the brush itself and handed
//! back small, as how much ink each pixel got. Painted on demand, a brush at a time, so a list of
//! hundreds opens at once and fills in as it is looked at.

use figcraft_paint::{Raster, Rect, Sample, Stroke, Tool};
use procraft_engine::brush::Brush;
use procraft_gpu::Gpu;

use crate::Surface;

/// How many of the sample stroke's canvas pixels a preview pixel takes, each way.
const SHRINK: u32 = 4;
/// A preview's size in pixels: the sample stroke's canvas, shrunk.
pub const WIDTH: u32 = procraft_engine::preview::CANVAS.0 as u32 / SHRINK;
pub const HEIGHT: u32 = procraft_engine::preview::CANVAS.1 as u32 / SHRINK;

/// What paints previews: a small surface of its own, wiped between brushes.
pub struct Previewer {
    surface: Surface,
    /// The box the last preview's stroke left paint in.
    painted: Option<Rect>,
}

impl Previewer {
    pub fn new(gpu: &Gpu) -> Result<Previewer, String> {
        let blank = Raster::new(WIDTH * SHRINK, HEIGHT * SHRINK).ok_or("no room for a brush preview")?;
        Ok(Previewer { surface: Surface::new(gpu, &blank)?, painted: None })
    }

    /// Whether its device was lost (a new previewer on a new device is needed).
    pub fn is_lost(&self) -> bool {
        self.surface.is_lost()
    }

    /// `brush`'s preview: [`WIDTH`] × [`HEIGHT`] values, rows top to bottom, 0 no ink to 255 full.
    pub fn draw(&mut self, brush: &Brush) -> Result<Vec<u8>, String> {
        let mut out = vec![0u8; (WIDTH * HEIGHT) as usize];
        if let Some(rect) = self.painted.take()
            && let Some(blank) = Raster::new(rect.width, rect.height)
        {
            self.surface.upload(rect, &blank)?;
        }
        let stroke = Stroke {
            brush: String::new(),
            tool: Tool::Paint,
            color: [1.0; 3],
            size: procraft_engine::preview::diameter(brush),
            opacity: 1.0,
            pen: true,
            lock: false,
            seed: 1,
            samples: Vec::new(),
        };
        let samples: Vec<Sample> = procraft_engine::preview::samples(brush)
            .iter()
            .map(|s| Sample { x: s.pos.x, y: s.pos.y, pressure: s.pressure, tilt: s.tilt, azimuth: s.azimuth, time_ms: s.time_ms })
            .collect();
        let mut live = self.surface.begin(brush, &stroke);
        self.surface.add(&mut live, &samples);
        let Some(rect) = self.surface.end(live) else { return Ok(out) };
        self.painted = Some(rect);
        let stroke = self.surface.read(rect)?;
        // each preview pixel: the mean ink of the canvas pixels it covers
        let mut sums = vec![0u32; out.len()];
        for (i, px) in stroke.rgba().chunks_exact(4).enumerate() {
            let (x, y) = (rect.x + i as u32 % rect.width.max(1), rect.y + i as u32 / rect.width.max(1));
            if let (Some(sum), Some(alpha)) = (sums.get_mut(((y / SHRINK) * WIDTH + x / SHRINK) as usize), px.get(3)) {
                *sum += u32::from(*alpha);
            }
        }
        for (v, sum) in out.iter_mut().zip(sums) {
            *v = (sum / (SHRINK * SHRINK)).min(255) as u8;
        }
        Ok(out)
    }
}

/// The previews the brush list asks for, painted on a thread of their own with the shared brush
/// renderer: the list never waits for one, it shows each as it arrives.
pub struct Previews {
    /// What the list wants now, the first first (the brushes in view).
    wanted: std::sync::Mutex<Vec<String>>,
    /// What was painted since the list last took it (none: that brush can't be shown).
    done: std::sync::Mutex<Vec<(String, Option<Vec<u8>>)>>,
    wake: std::sync::Condvar,
    started: std::sync::atomic::AtomicBool,
    /// Tells the list something arrived.
    arrived: std::sync::Mutex<Option<Box<dyn Fn() + Send>>>,
    /// The longest a preview took to paint, in tenths of a millisecond, and how many were painted.
    slowest: std::sync::atomic::AtomicU64,
    painted: std::sync::atomic::AtomicU64,
}

impl Previews {
    /// The app's previews.
    pub fn shared() -> &'static Previews {
        static P: std::sync::OnceLock<Previews> = std::sync::OnceLock::new();
        P.get_or_init(|| Previews {
            wanted: std::sync::Mutex::default(),
            done: std::sync::Mutex::default(),
            wake: std::sync::Condvar::new(),
            started: std::sync::atomic::AtomicBool::new(false),
            arrived: std::sync::Mutex::default(),
            slowest: std::sync::atomic::AtomicU64::new(0),
            painted: std::sync::atomic::AtomicU64::new(0),
        })
    }

    /// Asks for the previews of the brushes called `keys`, the first first, in place of what was
    /// asked before. `arrived` is called (on another thread) whenever one is ready to take.
    pub fn want(&'static self, keys: Vec<String>, arrived: impl Fn() + Send + 'static) {
        use std::sync::PoisonError;
        use std::sync::atomic::Ordering;
        *self.arrived.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(arrived));
        let any = !keys.is_empty();
        *self.wanted.lock().unwrap_or_else(PoisonError::into_inner) = keys;
        if any && !self.started.swap(true, Ordering::Relaxed) {
            let spawned = std::thread::Builder::new().name("paint-previews".into()).spawn(move || self.work());
            if spawned.is_err() {
                self.started.store(false, Ordering::Relaxed);
            }
        }
        self.wake.notify_all();
    }

    /// The previews painted since the last call: each brush's key and its [`WIDTH`] × [`HEIGHT`]
    /// values (none: that brush can't be shown).
    pub fn take(&self) -> Vec<(String, Option<Vec<u8>>)> {
        std::mem::take(&mut *self.done.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
    }

    /// How many previews were painted and the longest one took, in milliseconds.
    pub fn stats(&self) -> (u64, f32) {
        use std::sync::atomic::Ordering;
        (self.painted.load(Ordering::Relaxed), self.slowest.load(Ordering::Relaxed) as f32 / 10.0)
    }

    fn work(&'static self) {
        use std::sync::PoisonError;
        use std::sync::atomic::Ordering;
        let mut previewer: Option<Previewer> = None;
        loop {
            let key = {
                let mut wanted = self.wanted.lock().unwrap_or_else(PoisonError::into_inner);
                while wanted.is_empty() {
                    wanted = self.wake.wait(wanted).unwrap_or_else(PoisonError::into_inner);
                }
                wanted.remove(0)
            };
            let gpu = match crate::Device::shared().progress() {
                crate::Progress::Ready(gpu) => Some(gpu),
                crate::Progress::Failed(_) => None,
                // not made yet: asked for, and this brush waits its turn again
                crate::Progress::Cold | crate::Progress::Starting => {
                    crate::Device::shared().start();
                    self.wanted.lock().unwrap_or_else(PoisonError::into_inner).insert(0, key);
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    continue;
                }
            };
            let started = std::time::Instant::now();
            let brush = crate::library::shared().with(|l| l.find(&key));
            let pixels = gpu.zip(brush).and_then(|(gpu, brush)| {
                if previewer.as_ref().is_none_or(Previewer::is_lost) {
                    previewer = Previewer::new(&gpu).ok();
                }
                previewer.as_mut()?.draw(&brush).ok()
            });
            if pixels.is_some() {
                self.painted.fetch_add(1, Ordering::Relaxed);
                self.slowest.fetch_max((started.elapsed().as_secs_f32() * 10_000.0) as u64, Ordering::Relaxed);
            }
            self.done.lock().unwrap_or_else(PoisonError::into_inner).push((key, pixels));
            if let Some(arrived) = &*self.arrived.lock().unwrap_or_else(PoisonError::into_inner) {
                arrived();
            }
        }
    }
}
