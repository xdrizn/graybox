//! Pixels: a rectangle of straight (not premultiplied) RGBA8, rows top to bottom.

/// The longest side a paint layer may have, in pixels.
pub const MAX_SIDE: u32 = 4096;

/// A box of whole pixels: its top left corner and its size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub fn new(x: u32, y: u32, width: u32, height: u32) -> Rect {
        Rect { x, y, width, height }
    }

    pub fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// The right and bottom edges (one past the last pixel).
    pub fn right(self) -> u32 {
        self.x.saturating_add(self.width)
    }

    pub fn bottom(self) -> u32 {
        self.y.saturating_add(self.height)
    }

    /// The part of both boxes (empty when they don't meet).
    pub fn intersect(self, other: Rect) -> Rect {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let (r, b) = (self.right().min(other.right()), self.bottom().min(other.bottom()));
        Rect { x, y, width: r.saturating_sub(x), height: b.saturating_sub(y) }
    }
}

/// A picture: `width` × `height` straight RGBA8 pixels. A pixel with no alpha is always all zero,
/// so two pictures that look the same are the same bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raster {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

/// The bytes of `width` × `height` pixels, when both are within [`MAX_SIDE`] and not zero.
fn byte_len(width: u32, height: u32) -> Option<usize> {
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return None;
    }
    (width as usize).checked_mul(height as usize)?.checked_mul(4)
}

impl Raster {
    /// A clear picture. None for a size no layer can have.
    pub fn new(width: u32, height: u32) -> Option<Raster> {
        Some(Raster { width, height, rgba: vec![0; byte_len(width, height)?] })
    }

    /// A picture from its pixels (`width * height * 4` bytes). None when the size is wrong.
    pub fn from_rgba(width: u32, height: u32, mut rgba: Vec<u8>) -> Option<Raster> {
        if byte_len(width, height)? != rgba.len() {
            return None;
        }
        for px in rgba.chunks_exact_mut(4) {
            if px.get(3) == Some(&0) {
                px.fill(0);
            }
        }
        Some(Raster { width, height, rgba })
    }

    /// A picture from premultiplied pixels, as the brush renderer keeps them.
    pub fn from_premultiplied(width: u32, height: u32, mut rgba: Vec<u8>) -> Option<Raster> {
        if byte_len(width, height)? != rgba.len() {
            return None;
        }
        for px in rgba.chunks_exact_mut(4) {
            let a = u32::from(px.get(3).copied().unwrap_or(0));
            for c in px.iter_mut().take(3) {
                // (a clear pixel has no colour)
                *c = (u32::from(*c) * 255 + a / 2).checked_div(a).map_or(0, |v| v.min(255) as u8);
            }
        }
        Some(Raster { width, height, rgba })
    }

    /// The pixels premultiplied, as the brush renderer and the canvas renderer take them.
    pub fn premultiplied(&self) -> Vec<u8> {
        let mut out = self.rgba.clone();
        for px in out.chunks_exact_mut(4) {
            let a = u32::from(px.get(3).copied().unwrap_or(0));
            for c in px.iter_mut().take(3) {
                *c = ((u32::from(*c) * a + 127) / 255) as u8;
            }
        }
        out
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }

    /// The pixel at `x`, `y` (clear outside the picture).
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        if x >= self.width || y >= self.height {
            return [0; 4];
        }
        let i = (y as usize * self.width as usize + x as usize) * 4;
        self.rgba.get(i..i + 4).and_then(|p| <[u8; 4]>::try_from(p).ok()).unwrap_or([0; 4])
    }

    /// Whether nothing is drawn on it.
    /// The picture with each pixel's alpha taken down to `cover`'s share of it (one byte a pixel,
    /// rows top to bottom; 255 leaves the pixel as it is). None when `cover` is of another size.
    pub fn covered(&self, cover: &[u8]) -> Option<Raster> {
        if cover.len() != self.width as usize * self.height as usize {
            return None;
        }
        let mut rgba = self.rgba().to_vec();
        for (px, c) in rgba.chunks_exact_mut(4).zip(cover) {
            if let Some(a) = px.get_mut(3) {
                *a = ((u32::from(*a) * u32::from(*c) + 127) / 255) as u8;
            }
        }
        Raster::from_rgba(self.width, self.height, rgba)
    }

    pub fn is_clear(&self) -> bool {
        self.rgba.chunks_exact(4).all(|px| px.get(3) == Some(&0))
    }

    /// The box round every pixel that isn't clear (None when all are).
    pub fn used(&self) -> Option<Rect> {
        let (w, h) = (self.width as usize, self.height as usize);
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0usize, 0usize);
        for (y, row) in self.rgba.chunks_exact(w * 4).enumerate() {
            for (x, px) in row.chunks_exact(4).enumerate() {
                if px.get(3) != Some(&0) {
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
                }
            }
        }
        (x1 > x0 && y1 > y0).then(|| Rect::new(x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32))
    }

    /// One row of `rect` (which must lie inside the picture).
    fn row(&self, x: u32, y: u32, width: u32) -> Option<&[u8]> {
        let start = (y as usize * self.width as usize + x as usize) * 4;
        self.rgba.get(start..start + width as usize * 4)
    }

    /// The part inside `rect` (None when it is empty or leaves the picture).
    pub fn crop(&self, rect: Rect) -> Option<Raster> {
        if rect.is_empty() || rect.intersect(self.bounds()) != rect {
            return None;
        }
        let mut rgba = Vec::with_capacity(byte_len(rect.width, rect.height)?);
        for y in rect.y..rect.bottom() {
            rgba.extend_from_slice(self.row(rect.x, y, rect.width)?);
        }
        Some(Raster { width: rect.width, height: rect.height, rgba })
    }

    /// Replaces the pixels at `x`, `y` with `other`'s (the part that fits; `x` and `y` may be
    /// negative: `other` then starts outside). Whether any pixel changed.
    pub fn put(&mut self, x: i64, y: i64, other: &Raster) -> bool {
        let (w, h) = (i64::from(self.width), i64::from(self.height));
        let (x0, y0) = (x.clamp(0, w), y.clamp(0, h));
        let (x1, y1) = (x.saturating_add(i64::from(other.width)).clamp(0, w), y.saturating_add(i64::from(other.height)).clamp(0, h));
        if x1 <= x0 || y1 <= y0 {
            return false;
        }
        let len = (x1 - x0) as usize * 4;
        let mut changed = false;
        for row in y0..y1 {
            let Some(src) = other.row((x0 - x) as u32, (row - y) as u32, (x1 - x0) as u32) else { continue };
            let start = (row as usize * self.width as usize + x0 as usize) * 4;
            let Some(dst) = self.rgba.get_mut(start..start + len) else { continue };
            if dst != src {
                dst.copy_from_slice(src);
                changed = true;
            }
        }
        changed
    }

    /// The picture as a PNG file.
    pub fn to_png(&self) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, self.width, self.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut writer = enc.write_header().ok()?;
        writer.write_image_data(&self.rgba).ok()?;
        writer.finish().ok()?;
        Some(out)
    }

    /// The picture a PNG file holds (any colour type, 8 or 16 bits). None for a damaged file or one
    /// larger than a layer may be.
    pub fn from_png(bytes: &[u8]) -> Option<Raster> {
        let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
        dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = dec.read_info().ok()?;
        let (width, height) = {
            let info = reader.info();
            (info.width, info.height)
        };
        byte_len(width, height)?;
        let mut buf = vec![0; reader.output_buffer_size()?];
        let frame = reader.next_frame(&mut buf).ok()?;
        let pixels = buf.get(..frame.buffer_size())?;
        let count = width as usize * height as usize;
        let rgba: Vec<u8> = match frame.color_type {
            png::ColorType::Rgba => pixels.to_vec(),
            png::ColorType::Rgb => pixels.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
            png::ColorType::GrayscaleAlpha => pixels.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
            png::ColorType::Grayscale => pixels.iter().flat_map(|&g| [g, g, g, 255]).collect(),
            png::ColorType::Indexed => return None,
        };
        if rgba.len() != count * 4 {
            return None;
        }
        Raster::from_rgba(width, height, rgba)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dot(w: u32, h: u32, at: (u32, u32), px: [u8; 4]) -> Raster {
        let mut r = Raster::new(w, h).unwrap();
        r.put(i64::from(at.0), i64::from(at.1), &Raster::from_rgba(1, 1, px.to_vec()).unwrap());
        r
    }

    #[test]
    fn sizes_no_layer_can_have_are_refused() {
        assert!(Raster::new(0, 4).is_none());
        assert!(Raster::new(MAX_SIDE + 1, 4).is_none());
        assert!(Raster::from_rgba(2, 2, vec![0; 15]).is_none());
        assert!(Raster::new(MAX_SIDE, 1).is_some());
    }

    #[test]
    fn a_clear_pixel_is_all_zero_whatever_colour_came_with_it() {
        let r = Raster::from_rgba(1, 1, vec![200, 100, 50, 0]).unwrap();
        assert_eq!(r.pixel(0, 0), [0; 4]);
        assert!(r.is_clear());
    }

    #[test]
    fn png_round_trips_every_pixel() {
        let mut r = dot(5, 3, (4, 2), [10, 20, 30, 255]);
        r.put(1, 1, &Raster::from_rgba(1, 1, vec![255, 0, 128, 77]).unwrap());
        let back = Raster::from_png(&r.to_png().unwrap()).unwrap();
        assert_eq!(back, r);
    }

    #[test]
    fn damaged_and_huge_pngs_are_refused() {
        assert!(Raster::from_png(b"not a png").is_none());
        let png = dot(4, 4, (0, 0), [1, 2, 3, 4]).to_png().unwrap();
        // (cut before the pixels end; a file missing only its last bytes still gives its picture)
        for cut in [0, 8, 20, 40] {
            assert!(Raster::from_png(&png[..cut]).is_none(), "cut at {cut}");
        }
    }

    #[test]
    fn premultiplied_pixels_come_back_the_same_after_a_round_trip() {
        // every premultiplied value a pixel can hold at a few alphas
        for a in [1u8, 2, 37, 128, 254, 255] {
            let pre: Vec<u8> = (0..=a).flat_map(|c| [c, c / 2, 0, a]).collect();
            let n = pre.len() as u32 / 4;
            let r = Raster::from_premultiplied(n, 1, pre.clone()).unwrap();
            assert_eq!(r.premultiplied(), pre, "alpha {a}");
        }
    }

    #[test]
    fn put_clips_at_the_edges_and_tells_whether_anything_changed() {
        let mut r = Raster::new(4, 4).unwrap();
        let red = Raster::from_rgba(2, 2, [255, 0, 0, 255].repeat(4)).unwrap();
        assert!(r.put(-1, -1, &red));
        assert_eq!(r.pixel(0, 0), [255, 0, 0, 255]);
        assert_eq!(r.pixel(1, 1), [0; 4]);
        assert!(!r.put(-1, -1, &red), "the same pixels again change nothing");
        assert!(!r.put(9, 9, &red));
        assert!(r.put(3, 3, &red));
        assert_eq!(r.used(), Some(Rect::new(0, 0, 4, 4)));
    }

    #[test]
    fn crop_takes_only_boxes_inside() {
        let r = dot(4, 4, (2, 1), [9, 9, 9, 255]);
        assert_eq!(r.crop(Rect::new(2, 1, 1, 1)).unwrap().pixel(0, 0), [9, 9, 9, 255]);
        assert!(r.crop(Rect::new(3, 3, 2, 2)).is_none());
        assert!(r.crop(Rect::new(0, 0, 0, 2)).is_none());
        assert_eq!(r.used(), Some(Rect::new(2, 1, 1, 1)));
    }
}
