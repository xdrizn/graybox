//! A picture copied in another program (a browser image, a screenshot, Photoshop) pasted while a
//! sprite is open (G16.10): it goes into the sprite as the floating paste, not onto the page as a new
//! layer. It is read through the app's clipboard services, so it works the same on the desktop (the
//! system clipboard) and in the browser (the image the page was pasted).
//!
//! The PNG the sprite keeps as the source is the clipboard's picture with its alpha; one with a side
//! over what a sprite holds is first brought down to that (smoothly, proportions kept), because the
//! engine takes no more. Every later size is made from that source.

use std::io::Cursor;

use base64::Engine as _;
use figcraft_pixel::Canvas;
use image::{ImageDecoder as _, RgbaImage};

use crate::FigApp;

/// More pixels than this are not read (a decoder would have to allocate for them).
const MAX_PIXELS: u64 = 100_000_000;

/// A picture on the system clipboard.
pub(super) struct Outside {
    /// The source PNG, base64, for `pixel.paste`.
    pub(super) png: String,
    /// It is the very picture the sprite editor copied (it put it on the system clipboard itself):
    /// the editor's own copy, which knows where it came from, pastes it.
    pub(super) ours: bool,
}

/// The picture on the clipboard, or None when there is none or it can't be read (nothing is
/// changed, nothing is reported: the paste simply does nothing).
pub(super) fn read(app: &mut FigApp) -> Option<Outside> {
    let img = clipboard_image(app)?;
    let ours = app.pixel.clipboard.as_ref().is_some_and(|(c, _, _)| same_picture(c, &img));
    let png = encode(&fit_to_sprite(img))?;
    Some(Outside { png: base64::engine::general_purpose::STANDARD.encode(png), ours })
}

/// The clipboard's picture as straight RGBA (its width, its height, its pixels), brought down to
/// `most` pixels a side when it is larger (proportions kept); none when there is none or it can't
/// be read. Paint mode pastes it into a painting (G18.7).
pub(crate) fn clipboard_picture(app: &mut FigApp, most: u32) -> Option<(u32, u32, Vec<u8>)> {
    let img = fit(clipboard_image(app)?, most.max(1));
    Some((img.width(), img.height(), img.into_raw()))
}

/// Straight RGBA pixels as the source PNG (base64) `pixel.paste` takes, brought down to what a
/// sprite holds.
pub(super) fn fitted(width: u32, height: u32, rgba: Vec<u8>) -> Option<String> {
    let img = RgbaImage::from_raw(width, height, rgba).filter(|i| i.width() > 0 && i.height() > 0)?;
    Some(base64::engine::general_purpose::STANDARD.encode(encode(&fit_to_sprite(img))?))
}

/// The clipboard's image: the PNG when the platform has one, else its raw pixels.
fn clipboard_image(app: &mut FigApp) -> Option<RgbaImage> {
    let png = app.services.clipboard_get_png().filter(|png| png.len() <= crate::MAX_CLIPBOARD_PNG_BYTES);
    if let Some(img) = png.and_then(|png| decode(&png)) {
        return Some(img);
    }
    let (w, h, rgba) = app.services.clipboard_get_image()?;
    if u64::from(w) * u64::from(h) > MAX_PIXELS {
        return None;
    }
    RgbaImage::from_raw(w, h, rgba).filter(|i| i.width() > 0 && i.height() > 0)
}

/// An encoded picture (any format `image` reads) as straight RGBA, or None when it is empty, absurdly
/// big or broken.
fn decode(bytes: &[u8]) -> Option<RgbaImage> {
    let decoder = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?.into_decoder().ok()?;
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return None;
    }
    Some(image::DynamicImage::from_decoder(decoder).ok()?.to_rgba8())
}

/// The picture, brought down when a side is over [`Canvas::MAX_SIDE`] (proportions kept).
fn fit_to_sprite(img: RgbaImage) -> RgbaImage {
    fit(img, Canvas::MAX_SIDE)
}

/// The picture, brought down when a side is over `most` (proportions kept).
fn fit(img: RgbaImage, most: u32) -> RgbaImage {
    let (w, h) = img.dimensions();
    let long = w.max(h);
    if long <= most {
        return img;
    }
    let scaled = |side: u32| {
        let side = (u64::from(side) * u64::from(most) + u64::from(long) / 2) / u64::from(long);
        u32::try_from(side).unwrap_or(1).max(1)
    };
    image::imageops::resize(&img, scaled(w), scaled(h), image::imageops::FilterType::Triangle)
}

fn encode(img: &RgbaImage) -> Option<Vec<u8>> {
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// Whether `img` is `copied` as it came back from the system clipboard. The clipboard is allowed its
/// rounding of colours under a partly clear pixel (it may hold them premultiplied), and ignores the
/// colour of a pixel that is all but clear.
fn same_picture(copied: &Canvas, img: &RgbaImage) -> bool {
    if (copied.width(), copied.height()) != img.dimensions() {
        return false;
    }
    let (a, b) = (copied.to_bytes(), img.as_raw());
    a.len() == b.len()
        && a.chunks_exact(4).zip(b.chunks_exact(4)).all(|(p, q)| {
            if p[3] < 8 && q[3] < 8 {
                return true;
            }
            let slack = 3 + (255 - p[3]) / 8;
            p[3].abs_diff(q[3]) <= 2 && (0..3).all(|i| p[i].abs_diff(q[i]) <= slack)
        })
}
