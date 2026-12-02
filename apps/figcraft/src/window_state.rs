//! Graybox (G24.1): the main window opens the way it was left — maximised, fullscreen, or a window
//! with its size and place — and maximised (the taskbar still showing) the very first time.
//!
//! The state is kept in `window.json` in the settings folder, beside the preferences' `state.json`
//! (which upstream rewrites whole from several places). A place no monitor shows any more (a
//! monitor unplugged, a position off every screen) opens maximised on the main monitor instead.
//!
//! The window is placed while it is still hidden, from eframe's window-created hook, where the monitors
//! can be asked; a run with `--control` (tests, automation) is left exactly as before: neither
//! placed nor remembered.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use egui_winit::winit;
use serde_json::{Value, json};
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::window::{Fullscreen, Window};

/// The file, in the settings folder.
const FILE: &str = "window.json";
/// How much of the window's top strip (where it is dragged from) must be on a monitor for the saved
/// place to be kept, in physical pixels.
const STRIP: i64 = 40;
const MIN_ON_SCREEN_WIDTH: i64 = 160;
const MIN_ON_SCREEN_HEIGHT: i64 = 20;
/// The smallest saved size kept (the window's own minimum is 800 × 500 points).
const MIN_SIDE: u32 = 200;

/// How the window was left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Maximized,
    Fullscreen,
    Normal,
}

impl Mode {
    fn name(self) -> &'static str {
        match self {
            Mode::Maximized => "maximized",
            Mode::Fullscreen => "fullscreen",
            Mode::Normal => "normal",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s {
            "maximized" => Some(Mode::Maximized),
            "fullscreen" => Some(Mode::Fullscreen),
            "normal" => Some(Mode::Normal),
            _ => None,
        }
    }
}

/// A rectangle in physical pixels: a window's outer position with its inner size, or a monitor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    fn overlap(&self, other: &Rect) -> (i64, i64) {
        let x0 = i64::from(self.x).max(i64::from(other.x));
        let y0 = i64::from(self.y).max(i64::from(other.y));
        let x1 = (i64::from(self.x) + i64::from(self.width)).min(i64::from(other.x) + i64::from(other.width));
        let y1 = (i64::from(self.y) + i64::from(self.height)).min(i64::from(other.y) + i64::from(other.height));
        ((x1 - x0).max(0), (y1 - y0).max(0))
    }

    /// A window three quarters of `self`'s size, centred in it.
    fn centred_window(&self) -> Rect {
        let (w, h) = (self.width / 4 * 3, self.height / 4 * 3);
        Rect { x: centre(self.x, self.width, w), y: centre(self.y, self.height, h), width: w.max(MIN_SIDE), height: h.max(MIN_SIDE) }
    }
}

fn centre(start: i32, outer: u32, inner: u32) -> i32 {
    let offset = i64::from(outer.saturating_sub(inner) / 2);
    i32::try_from(i64::from(start) + offset).unwrap_or(start)
}

/// What is remembered: the mode, and the place and size of the window when it is neither maximised
/// nor fullscreen (also where a maximised window goes back to, and on which monitor it is).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Saved {
    pub mode: Mode,
    pub normal: Option<Rect>,
}

impl Saved {
    fn to_json(self) -> Value {
        let normal = self.normal.map(|r| json!({"x": r.x, "y": r.y, "width": r.width, "height": r.height}));
        json!({"mode": self.mode.name(), "normal": normal})
    }

    fn from_json(v: &Value) -> Option<Self> {
        let mode = Mode::parse(v.get("mode")?.as_str()?)?;
        let normal = v.get("normal").and_then(|n| {
            let int = |k: &str| n.get(k).and_then(Value::as_i64).and_then(|v| i32::try_from(v).ok());
            let size = |k: &str| n.get(k).and_then(Value::as_u64).and_then(|v| u32::try_from(v).ok()).filter(|v| *v >= MIN_SIDE);
            Some(Rect { x: int("x")?, y: int("y")?, width: size("width")?, height: size("height")? })
        });
        Some(Saved { mode, normal })
    }
}

/// Where and how the window opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub mode: Mode,
    /// Where to put the window before it is maximised or made fullscreen (`None`: where the system
    /// puts it, on the main monitor).
    pub place: Option<Rect>,
}

/// The plan for `saved` with these `monitors`: the first time maximised; then what was left, unless
/// its place is on no monitor now, which opens maximised on the `primary` monitor.
pub fn plan(saved: Option<&Saved>, monitors: &[Rect], primary: Option<Rect>) -> Plan {
    let Some(saved) = saved else {
        return Plan { mode: Mode::Maximized, place: None };
    };
    match saved.normal {
        Some(r) if on_a_monitor(&r, monitors) => Plan { mode: saved.mode, place: Some(fit(r, monitors)) },
        _ => Plan { mode: Mode::Maximized, place: primary.or_else(|| monitors.first().copied()).map(|m| m.centred_window()) },
    }
}

/// Whether enough of the window's top strip is on one monitor to grab it there.
fn on_a_monitor(r: &Rect, monitors: &[Rect]) -> bool {
    let strip = Rect { height: r.height.min(STRIP as u32), ..*r };
    let need = MIN_ON_SCREEN_WIDTH.min(i64::from(r.width));
    monitors.iter().any(|m| {
        let (w, h) = strip.overlap(m);
        w >= need && h >= MIN_ON_SCREEN_HEIGHT.min(i64::from(strip.height))
    })
}

/// `r` no larger than the largest monitor.
fn fit(r: Rect, monitors: &[Rect]) -> Rect {
    let max_w = monitors.iter().map(|m| m.width).max().unwrap_or(r.width);
    let max_h = monitors.iter().map(|m| m.height).max().unwrap_or(r.height);
    Rect { width: r.width.min(max_w).max(MIN_SIDE), height: r.height.min(max_h).max(MIN_SIDE), ..r }
}

/// The remembered state in `dir` (`None` the first time, or when the file can't be read).
pub fn load(dir: Option<&Path>) -> Option<Saved> {
    let text = std::fs::read_to_string(dir?.join(FILE)).ok()?;
    Saved::from_json(&serde_json::from_str(&text).ok()?)
}

/// Keep `saved` in `dir` (a temporary file renamed over the old one: a crash leaves either whole).
pub fn store(dir: &Path, saved: Saved) {
    let tmp = dir.join("window.json.tmp");
    let written = std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::write(&tmp, saved.to_json().to_string()))
        .and_then(|()| std::fs::rename(&tmp, dir.join(FILE)));
    if let Err(e) = written {
        log::warn!("window state: couldn't save it in {}: {e}", dir.display());
    }
}

fn monitor_rect(m: &winit::monitor::MonitorHandle) -> Rect {
    let (p, s) = (m.position(), m.size());
    Rect { x: p.x, y: p.y, width: s.width, height: s.height }
}

/// Places the main window as it was left, the moment eframe creates it (still hidden), where the
/// monitors can be asked ([`plan`]). Installed as eframe's viewport hooks.
pub struct Placer {
    saved: Option<Saved>,
    /// What the window opened as, once placed.
    placed: Mutex<Option<Saved>>,
}

impl Placer {
    pub fn new(saved: Option<Saved>) -> Arc<Self> {
        Arc::new(Self { saved, placed: Mutex::new(None) })
    }
}

impl eframe::ViewportHooks for Placer {
    fn window_created(&self, viewport: egui::ViewportId, window: &Window) {
        let mut placed = self.placed.lock().unwrap_or_else(PoisonError::into_inner);
        if viewport != egui::ViewportId::ROOT || placed.is_some() {
            return;
        }
        let monitors: Vec<Rect> = window.available_monitors().map(|m| monitor_rect(&m)).collect();
        let primary = window.primary_monitor().map(|m| monitor_rect(&m));
        let plan = plan(self.saved.as_ref(), &monitors, primary);
        if let Some(r) = plan.place {
            let _ = window.request_inner_size(PhysicalSize::new(r.width, r.height));
            window.set_outer_position(PhysicalPosition::new(r.x, r.y));
        }
        match plan.mode {
            Mode::Fullscreen => window.set_fullscreen(Some(Fullscreen::Borderless(None))),
            // Maximised while hidden without a flash (eframe's own way for a restored window).
            Mode::Maximized => egui_winit::set_maximized(window, true),
            Mode::Normal => {}
        }
        *placed = Some(Saved { mode: plan.mode, normal: plan.place });
    }
}

/// Follows the main window while the app runs, and keeps how it was left when the app quits.
pub struct Tracker {
    placer: Arc<Placer>,
    dir: Option<PathBuf>,
    last: Option<Saved>,
}

impl Tracker {
    pub fn new(placer: Arc<Placer>, dir: Option<PathBuf>) -> Self {
        Self { placer, dir, last: None }
    }

    /// Read the main window's state (each frame). Not while it is minimised, nor while Play or a
    /// presentation fills the screen (`presenting`): quitting from there reopens the editor as it was.
    pub fn observe(&mut self, ctx: &egui::Context, presenting: bool) {
        if self.last.is_none() {
            self.last = *self.placer.placed.lock().unwrap_or_else(PoisonError::into_inner);
        }
        let Some(last) = self.last.as_mut() else { return };
        let (info, ppp) = ctx.input(|i| (i.viewport().clone(), i.pixels_per_point));
        if presenting || info.minimized == Some(true) || !ppp.is_finite() || ppp <= 0.0 {
            return;
        }
        // egui reports points; the window is placed in pixels.
        let px = |r: egui::Rect| {
            let (min, size) = (r.min * ppp, r.size() * ppp);
            let fits = min.x.abs() < 1e7 && min.y.abs() < 1e7 && size.x.is_finite() && size.y.is_finite();
            fits.then(|| Rect {
                x: min.x.round() as i32,
                y: min.y.round() as i32,
                width: size.x.round().max(0.0) as u32,
                height: size.y.round().max(0.0) as u32,
            })
        };
        let mode = if info.fullscreen == Some(true) {
            Mode::Fullscreen
        } else if info.maximized == Some(true) {
            Mode::Maximized
        } else {
            Mode::Normal
        };
        last.mode = mode;
        let outer = info.outer_rect.and_then(px);
        if mode == Mode::Normal {
            if let (Some(o), Some(inner)) = (outer, info.inner_rect.and_then(px))
                && inner.width >= MIN_SIDE
                && inner.height >= MIN_SIDE
            {
                last.normal = Some(Rect { x: o.x, y: o.y, width: inner.width, height: inner.height });
            }
        } else if last.normal.is_none()
            && let Some(o) = outer
        {
            // Maximised from the start: going back opens a smaller window on the same monitor.
            last.normal = Some(o.centred_window());
        }
    }

    /// Keep the last state seen (the app is quitting).
    pub fn save(&self) {
        if let (Some(dir), Some(last)) = (&self.dir, self.last) {
            store(dir, last);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: Rect = Rect { x: 0, y: 0, width: 1920, height: 1080 };
    const RIGHT: Rect = Rect { x: 1920, y: 0, width: 2560, height: 1440 };

    #[test]
    fn the_first_launch_opens_maximised_where_the_system_puts_it() {
        assert_eq!(plan(None, &[MAIN], Some(MAIN)), Plan { mode: Mode::Maximized, place: None });
    }

    #[test]
    fn a_later_launch_opens_as_it_was_left() {
        let win = Rect { x: 100, y: 80, width: 1200, height: 800 };
        for mode in [Mode::Normal, Mode::Maximized, Mode::Fullscreen] {
            let saved = Saved { mode, normal: Some(win) };
            assert_eq!(plan(Some(&saved), &[MAIN], Some(MAIN)), Plan { mode, place: Some(win) });
        }
    }

    #[test]
    fn a_window_on_a_second_monitor_goes_back_there() {
        let win = Rect { x: 2100, y: 100, width: 1400, height: 900 };
        let saved = Saved { mode: Mode::Maximized, normal: Some(win) };
        assert_eq!(plan(Some(&saved), &[MAIN, RIGHT], Some(MAIN)).place, Some(win));
    }

    #[test]
    fn a_monitor_that_is_gone_opens_maximised_on_the_main_one() {
        let win = Rect { x: 2100, y: 100, width: 1400, height: 900 };
        for mode in [Mode::Normal, Mode::Maximized, Mode::Fullscreen] {
            let p = plan(Some(&Saved { mode, normal: Some(win) }), &[MAIN], Some(MAIN));
            assert_eq!(p.mode, Mode::Maximized);
            let place = p.place.unwrap();
            assert!(on_a_monitor(&place, &[MAIN]) && place.x >= 0 && place.x + place.width as i32 <= 1920, "{place:?}");
        }
    }

    #[test]
    fn a_place_off_every_screen_opens_maximised_on_the_main_monitor() {
        for win in [
            Rect { x: -5000, y: 200, width: 1000, height: 700 },
            Rect { x: 300, y: 1070, width: 1000, height: 700 },
            Rect { x: 300, y: -600, width: 1000, height: 700 },
            Rect { x: 1850, y: 300, width: 1000, height: 700 },
        ] {
            let p = plan(Some(&Saved { mode: Mode::Normal, normal: Some(win) }), &[MAIN], Some(MAIN));
            assert_eq!(p.mode, Mode::Maximized, "{win:?}");
        }
        // Half off the left edge, its top still easy to grab: kept.
        let win = Rect { x: -500, y: 200, width: 1000, height: 700 };
        assert_eq!(plan(Some(&Saved { mode: Mode::Normal, normal: Some(win) }), &[MAIN], Some(MAIN)).mode, Mode::Normal);
    }

    #[test]
    fn no_saved_place_opens_maximised_on_the_main_monitor() {
        let p = plan(Some(&Saved { mode: Mode::Normal, normal: None }), &[RIGHT, MAIN], Some(MAIN));
        assert_eq!(p.mode, Mode::Maximized);
        assert!(p.place.is_some_and(|r| r.x >= 0 && r.x < 1920));
        // No monitor reported at all: the system decides.
        assert_eq!(plan(Some(&Saved { mode: Mode::Normal, normal: None }), &[], None), Plan { mode: Mode::Maximized, place: None });
    }

    #[test]
    fn a_window_larger_than_every_monitor_is_made_to_fit() {
        let win = Rect { x: 0, y: 0, width: 9000, height: 9000 };
        let p = plan(Some(&Saved { mode: Mode::Normal, normal: Some(win) }), &[MAIN], Some(MAIN));
        assert_eq!(p.place, Some(Rect { x: 0, y: 0, width: 1920, height: 1080 }));
    }

    #[test]
    fn the_state_survives_the_file_and_junk_is_ignored() {
        let dir = std::env::temp_dir().join(format!("graybox-window-state-{}", std::process::id()));
        let saved = Saved { mode: Mode::Fullscreen, normal: Some(Rect { x: -20, y: 30, width: 1000, height: 700 }) };
        store(&dir, saved);
        assert_eq!(load(Some(&dir)), Some(saved));
        for junk in ["", "{}", "[]", "{\"mode\":\"huge\"}", "{\"mode\":3}", "not json"] {
            std::fs::write(dir.join(FILE), junk).unwrap();
            assert_eq!(load(Some(&dir)), None, "{junk}");
        }
        // A bad place is dropped, the mode kept.
        std::fs::write(dir.join(FILE), r#"{"mode":"normal","normal":{"x":1e30,"y":0,"width":-4,"height":"a"}}"#).unwrap();
        assert_eq!(load(Some(&dir)), Some(Saved { mode: Mode::Normal, normal: None }));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(load(None), None);
    }
}
