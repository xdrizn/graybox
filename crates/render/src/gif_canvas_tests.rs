//! Animated GIFs on the canvas (G25.1): the retained canvas redraws only a GIF whose frame changed,
//! layers above it still cover it, and everything but the canvas keeps the first frame.

#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use figcraft_color::{Color, ImageScaleMode, Paint};
use figcraft_doc::{Document, ImageData, NodeId, NodeKind};
use figcraft_geom::Rect;
use image::codecs::gif::{GifEncoder, Repeat};
use image::{Delay, Frame, RgbaImage};

use crate::{Options, Retained, View, Work, gif_canvas};

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

/// Three solid frames, 300 ms each.
fn gif() -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = GifEncoder::new(&mut out);
        enc.set_repeat(Repeat::Infinite).unwrap();
        let frame = |c: [u8; 4]| Frame::from_parts(RgbaImage::from_pixel(8, 8, image::Rgba(c)), 0, 0, Delay::from_numer_denom_ms(300, 1));
        enc.encode_frames([frame(RED), frame(GREEN), frame(BLUE)]).unwrap();
    }
    out
}

/// A page with a 100 × 100 GIF at 10, 10 inside a frame, half covered by a white square above it.
fn scene(hash: &str) -> (Arc<Document>, NodeId, NodeId, NodeId) {
    let mut d = Document::new("gif canvas");
    let page = d.add_page("Page 1");
    let frame = d.create(page, NodeKind::Frame, "Frame", 0.0, 0.0, 300.0, 200.0).unwrap();
    let gif_layer = d.create(frame, NodeKind::Rectangle, "GIF", 10.0, 10.0, 100.0, 100.0).unwrap();
    d.images.insert(hash.to_string(), ImageData { bytes: Arc::new(gif()), width: 8, height: 8 });
    d.get_mut(gif_layer).unwrap().fills = vec![Paint::image(hash.to_string(), ImageScaleMode::Fill)];
    let cover = d.create(frame, NodeKind::Rectangle, "Cover", 60.0, 10.0, 50.0, 100.0).unwrap();
    d.get_mut(cover).unwrap().fills = vec![Paint::solid(Color::from_hex("FFFFFF").unwrap())];
    (Arc::new(d), page, frame, gif_layer)
}

fn rgb(p: &tiny_skia::Pixmap, x: u32, y: u32) -> [u8; 3] {
    let c = p.pixel(x, y).unwrap();
    [c.red(), c.green(), c.blue()]
}

#[test]
fn the_canvas_redraws_only_a_gif_whose_frame_changed_and_layers_above_still_cover_it() {
    let (doc, page, _, _) = scene("gif-canvas-retained");
    let view = View { origin: (0.0, 0.0), scale: 1.0, width: 400, height: 300 };
    let at = |t: f64| Options { lod: true, magnified_image_pixels: true, time: t, ..Default::default() };
    let mut r = Retained::default();
    let (_, pix, work) = r.render(&doc, page, &view, &at(0.0)).unwrap();
    assert_eq!(work, Work::Full);
    assert_eq!(rgb(pix, 30, 50), [255, 0, 0], "first frame");
    let (_, pix, work) = r.render(&doc, page, &view, &at(0.35)).unwrap();
    assert_eq!(rgb(pix, 30, 50), [0, 255, 0], "350 ms in: the second frame");
    assert_eq!(rgb(pix, 80, 50), [255, 255, 255], "the layer above still covers it");
    let Work::Partial { pixels } = work else { panic!("a GIF moving on is a partial render: {work:?}") };
    assert!(pixels <= 110 * 110, "only the GIF's area is drawn again: {pixels}");
    let (_, pix, work) = r.render(&doc, page, &view, &at(0.65)).unwrap();
    assert_eq!(rgb(pix, 30, 50), [0, 0, 255]);
    assert!(matches!(work, Work::Partial { .. }));
    // Another moment showing the same frames: nothing is drawn.
    let (_, _, work) = r.render(&doc, page, &view, &at(0.7)).unwrap();
    assert_eq!(work, Work::Reused);
    // The patched image is what a full render at that time draws.
    let full = crate::render_view(&doc, page, &crate::retained::snap(&view).unwrap().0, &at(0.7)).unwrap();
    let (_, pix, _) = r.render(&doc, page, &view, &at(0.7)).unwrap();
    assert!(pix.data() == full.data(), "a patched GIF matches a full render");
}

#[test]
fn exports_and_every_other_render_keep_the_first_frame() {
    let (doc, page, frame, _) = scene("gif-canvas-first");
    assert_eq!(Options::default().time, 0.0);
    let view = View { origin: (0.0, 0.0), scale: 1.0, width: 200, height: 150 };
    assert_eq!(rgb(&crate::render_view(&doc, page, &view, &Options::default()).unwrap(), 30, 50), [255, 0, 0]);
    assert_eq!(rgb(&crate::render_node(&doc, frame, 1.0).unwrap(), 30, 50), [255, 0, 0], "an export of the frame");
}

#[test]
fn only_gifs_on_screen_keep_the_clock_and_hidden_ones_are_not_listed() {
    let (doc, page, frame, gif_layer) = scene("gif-canvas-clock");
    let layers = gif_canvas::on_page(&doc, page);
    assert_eq!(layers.iter().map(|l| l.0).collect::<Vec<_>>(), vec![gif_layer]);
    let screen = Rect::new(0.0, 0.0, 400.0, 300.0);
    let (key, next) = gif_canvas::clock(&doc, &layers, screen, 0.1).unwrap();
    assert!((next - 0.2).abs() < 1e-9, "the next frame is 200 ms away: {next}");
    assert_ne!(key, gif_canvas::clock(&doc, &layers, screen, 0.4).unwrap().0, "another frame, another key");
    assert_eq!(key, gif_canvas::clock(&doc, &layers, screen, 0.2).unwrap().0, "the same frame, the same key");
    assert!(gif_canvas::clock(&doc, &layers, Rect::new(2000.0, 2000.0, 2400.0, 2300.0), 0.1).is_none(), "scrolled off screen");
    // A hidden frame hides its GIF; a file without GIFs lists nothing.
    let mut d = (*doc).clone();
    d.get_mut(frame).unwrap().visible = false;
    assert!(gif_canvas::on_page(&d, page).is_empty());
    let mut plain = Document::new("plain");
    let p = plain.add_page("Page 1");
    plain.create(p, NodeKind::Rectangle, "R", 0.0, 0.0, 10.0, 10.0).unwrap();
    assert!(gif_canvas::on_page(&plain, p).is_empty() && gif_canvas::layers(&plain).is_empty());
    assert!(gif_canvas::is_gif(&gif()) && !gif_canvas::is_gif(b"\x89PNG"));
}
