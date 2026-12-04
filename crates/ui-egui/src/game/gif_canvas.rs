//! Animated GIFs play on the canvas (G25.1). Each frame the canvas looks at the GIFs on screen: when
//! one of them shows another frame, the canvas renders at the new time (the retained renderer
//! draws only the GIFs whose frame changed, `figcraft_render::gif_canvas`), and the UI wakes at
//! the next frame of a GIF on screen. With no GIF on screen nothing changes and nothing wakes.

use std::sync::Arc;

use figcraft_doc::{Document, NodeId};
use figcraft_geom::Rect;

use crate::FigApp;

/// The canvas's GIF clock.
#[derive(Default)]
pub(crate) struct Gifs {
    /// The document and page [`Self::layers`] lists.
    of: Option<(Arc<Document>, NodeId)>,
    /// Its layers with GIFs and where they paint on the page.
    layers: Vec<(NodeId, Rect)>,
    /// The time the canvas draws GIFs at (seconds on the UI's clock; 0, their first frame, until
    /// one is on screen).
    pub(crate) time: f64,
    /// The frames the GIFs on screen show at [`Self::time`].
    key: Option<u64>,
}

impl Gifs {
    /// The time to draw `doc`'s `page` at, with `visible` (page coordinates) on screen `now`
    /// seconds in, and the seconds until a GIF on screen shows its next frame.
    pub(crate) fn tick(&mut self, doc: &Arc<Document>, page: NodeId, visible: Rect, now: f64) -> (f64, Option<f64>) {
        if !self.of.as_ref().is_some_and(|(d, p)| Arc::ptr_eq(d, doc) && *p == page) {
            self.layers = figcraft_render::gif_canvas::on_page(doc, page);
            self.of = Some((doc.clone(), page));
        }
        if self.layers.is_empty() {
            self.key = None;
            return (self.time, None);
        }
        // egui wakes a display frame before the time asked for, a little earlier still at times:
        // a frame due within a few milliseconds counts as due (as the presenter does).
        let t = if now.is_finite() { now.max(0.0) + 0.005 } else { 0.005 };
        let Some((key, next)) = figcraft_render::gif_canvas::clock(doc, &self.layers, visible, t) else {
            self.key = None;
            return (self.time, None);
        };
        if self.key != Some(key) {
            self.key = Some(key);
            self.time = t;
        }
        (self.time, Some(next))
    }
}

/// Brings the canvas's GIF clock up to date for this frame and wakes the UI at the next frame of a
/// GIF on screen.
pub(crate) fn tick(app: &mut FigApp, ctx: &egui::Context) {
    let Ok(ds) = app.session.ds() else { return };
    let (ox, oy) = ds.view.origin();
    let z = ds.view.zoom.max(1e-9);
    let visible = Rect::new(ox, oy, ox + ds.view.vw / z, oy + ds.view.vh / z);
    let (doc, page) = (ds.doc.clone(), ds.page);
    let now = ctx.input(|i| i.time);
    if let (_, Some(next)) = app.gifs.tick(&doc, page, visible, now) {
        crate::repaint_in(ctx, next + f64::from(ctx.input(|i| i.predicted_dt)));
    }
}
