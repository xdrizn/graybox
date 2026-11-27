//! A selection (G18.7): how much of each pixel of a paint layer is selected.
//!
//! One byte a pixel, rows top to bottom: 0 not selected, 255 selected, between them a soft edge.
//! The layer keeps it as a grey picture among the document's images, named by its plugin data
//! ([`KEY`]), so a selection is saved, undone and sent to a live session like any other edit.

use crate::raster::{MAX_SIDE, Raster, Rect};

/// The plugin data key of a paint layer's selection: the key of its picture among the document's
/// images (a grey PNG the size of the painting).
pub const KEY: &str = "graybox.paint.selection";
/// The most corners a freehand selection takes.
pub const MAX_POINTS: usize = 20_000;
/// The softest edge a selection can be given, in pixels.
pub const MAX_FEATHER: f32 = 250.0;
/// The most corners [`Mask::outline`] gives (a selection of single scattered pixels has millions).
pub const MAX_OUTLINE: usize = 400_000;
/// Rows a pixel is cut into when a shape's edge is drawn.
const SUB: usize = 4;

/// How a new selection joins the one that is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Replace,
    Add,
    Subtract,
    Intersect,
}

impl Op {
    pub fn named(name: &str) -> Option<Op> {
        match name {
            "replace" => Some(Op::Replace),
            "add" => Some(Op::Add),
            "subtract" => Some(Op::Subtract),
            "intersect" => Some(Op::Intersect),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Op::Replace => "replace",
            Op::Add => "add",
            Op::Subtract => "subtract",
            Op::Intersect => "intersect",
        }
    }
}

/// A selection over a picture of `width` × `height` pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mask {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

fn len(width: u32, height: u32) -> Option<usize> {
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return None;
    }
    (width as usize).checked_mul(height as usize)
}

/// The largest difference between two premultiplied pixels' channels, 0 to 255.
fn apart(a: &[u8], b: &[u8]) -> u8 {
    a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0)
}

impl Mask {
    /// Nothing selected. None for a size no layer can have.
    pub fn new(width: u32, height: u32) -> Option<Mask> {
        Some(Mask { width, height, data: vec![0; len(width, height)?] })
    }

    /// Everything selected.
    pub fn all(width: u32, height: u32) -> Option<Mask> {
        Some(Mask { width, height, data: vec![255; len(width, height)?] })
    }

    /// A selection from its bytes (`width * height` of them).
    pub fn from_data(width: u32, height: u32, data: Vec<u8>) -> Option<Mask> {
        (len(width, height)? == data.len()).then_some(Mask { width, height, data })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// How much of the pixel at `x`, `y` is selected (nothing outside the picture).
    pub fn at(&self, x: u32, y: u32) -> u8 {
        if x >= self.width || y >= self.height {
            return 0;
        }
        self.data.get(y as usize * self.width as usize + x as usize).copied().unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.data.iter().all(|&m| m == 0)
    }

    /// Whether every pixel is wholly selected.
    pub fn is_all(&self) -> bool {
        self.data.iter().all(|&m| m == 255)
    }

    /// The box round every pixel with any of it selected (None when nothing is).
    pub fn bounds(&self) -> Option<Rect> {
        let w = self.width as usize;
        let (mut x0, mut y0, mut x1, mut y1) = (w, usize::MAX, 0usize, 0usize);
        for (y, row) in self.data.chunks_exact(w).enumerate() {
            let Some(first) = row.iter().position(|&m| m != 0) else { continue };
            let last = row.iter().rposition(|&m| m != 0).unwrap_or(first);
            (x0, x1) = (x0.min(first), x1.max(last + 1));
            (y0, y1) = (y0.min(y), y + 1);
        }
        (x1 > x0).then(|| Rect::new(x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32))
    }

    /// The bytes of the box `rect`, row after row (what lies outside the picture is left out).
    pub fn part(&self, rect: Rect) -> Vec<u8> {
        let rect = rect.intersect(Rect::new(0, 0, self.width, self.height));
        let w = self.width as usize;
        let rows = self.data.chunks_exact(w).take(rect.bottom() as usize).skip(rect.y as usize);
        rows.flat_map(|r| r.get(rect.x as usize..rect.right() as usize).unwrap_or(&[]).iter().copied()).collect()
    }

    /// The whole pixels of the box from one corner to the opposite one (in the picture's pixels;
    /// the part outside the picture is left out).
    pub fn rect(width: u32, height: u32, from: (f32, f32), to: (f32, f32)) -> Option<Mask> {
        let mut mask = Mask::new(width, height)?;
        let Some(b) = boxed(width, height, from, to) else { return Some(mask) };
        let w = width as usize;
        for row in mask.data.chunks_exact_mut(w).take(b.bottom() as usize).skip(b.y as usize) {
            if let Some(span) = row.get_mut(b.x as usize..b.right() as usize) {
                span.fill(255);
            }
        }
        Some(mask)
    }

    /// The ellipse that fills the box from one corner to the opposite one, its edge smooth.
    pub fn ellipse(width: u32, height: u32, from: (f32, f32), to: (f32, f32)) -> Option<Mask> {
        if ![from.0, from.1, to.0, to.1].iter().all(|v| v.is_finite()) {
            return Mask::new(width, height);
        }
        let (x0, x1) = (f64::from(from.0.min(to.0)).round(), f64::from(from.0.max(to.0)).round());
        let (y0, y1) = (f64::from(from.1.min(to.1)).round(), f64::from(from.1.max(to.1)).round());
        let (rx, ry) = ((x1 - x0) / 2.0, (y1 - y0) / 2.0);
        if rx <= 0.0 || ry <= 0.0 {
            return Mask::new(width, height);
        }
        let (cx, cy) = (x0 + rx, y0 + ry);
        scan(width, height, y0, y1, |y, spans| {
            let t = (y - cy) / ry;
            if t.abs() < 1.0 {
                let half = rx * (1.0 - t * t).sqrt();
                spans.push((cx - half, cx + half));
            }
        })
    }

    /// The inside of the closed line through `points`, its edge smooth. A line that crosses itself
    /// selects everything it goes round.
    pub fn polygon(width: u32, height: u32, points: &[(f32, f32)]) -> Option<Mask> {
        struct Edge {
            top: f64,
            bottom: f64,
            x: f64,
            slope: f64,
            dir: i32,
        }
        let pts: Vec<(f64, f64)> =
            points.iter().filter(|p| p.0.is_finite() && p.1.is_finite()).take(MAX_POINTS).map(|p| (f64::from(p.0), f64::from(p.1))).collect();
        if pts.len() < 3 {
            return Mask::new(width, height);
        }
        let mut edges: Vec<Edge> = Vec::with_capacity(pts.len());
        let (mut top, mut bottom) = (f64::INFINITY, f64::NEG_INFINITY);
        for (i, &(ax, ay)) in pts.iter().enumerate() {
            let Some(&(bx, by)) = pts.get((i + 1) % pts.len()) else { continue };
            (top, bottom) = (top.min(ay), bottom.max(ay));
            if ay == by {
                continue;
            }
            let (dir, x, y0, y1) = if ay < by { (1, ax, ay, by) } else { (-1, bx, by, ay) };
            edges.push(Edge { top: y0, bottom: y1, x, slope: (bx - ax) / (by - ay), dir });
        }
        edges.sort_by(|a, b| a.top.total_cmp(&b.top));
        let (mut next, mut live): (usize, Vec<usize>) = (0, Vec::new());
        let mut cuts: Vec<(f64, i32)> = Vec::new();
        scan(width, height, top, bottom, |y, spans| {
            while let Some(e) = edges.get(next).filter(|e| e.top <= y) {
                if e.bottom > y {
                    live.push(next);
                }
                next += 1;
            }
            live.retain(|&i| edges.get(i).is_some_and(|e| e.bottom > y));
            cuts.clear();
            cuts.extend(live.iter().filter_map(|&i| edges.get(i)).map(|e| (e.x + (y - e.top) * e.slope, e.dir)));
            cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (mut wind, mut from) = (0, 0.0);
            for &(x, dir) in &cuts {
                if wind == 0 {
                    from = x;
                }
                wind += dir;
                if wind == 0 && x > from {
                    spans.push((from, x));
                }
            }
        })
    }

    /// The pixels joined to the one at `at` whose colour is within `tolerance` (0 to 1) of its
    /// colour, as the fill tool finds them. A soft edge between that colour and another is selected
    /// as far as it is that colour, so what is selected has the painting's own smooth edge. None
    /// when `at` is off the picture.
    pub fn by_colour(layer: &Raster, at: (u32, u32), tolerance: f32) -> Option<Mask> {
        let (width, height) = (layer.width(), layer.height());
        if at.0 >= width || at.1 >= height {
            return None;
        }
        let mut mask = Mask::new(width, height)?;
        let (w, h) = (width as usize, height as usize);
        let px = layer.premultiplied();
        let pixel = |i: usize| px.get(i * 4..i * 4 + 4);
        let start = at.1 as usize * w + at.0 as usize;
        let seed: [u8; 4] = pixel(start).and_then(|p| p.try_into().ok())?;
        let limit = if tolerance.is_finite() { (tolerance.clamp(0.0, 1.0) * 255.0).round() as u8 } else { 0 };
        let near = |i: usize| pixel(i).is_some_and(|p| apart(p, &seed) <= limit);
        // the joined pixels, a row's run at a time
        let mut stack = vec![start];
        while let Some(i) = stack.pop() {
            if mask.data.get(i) != Some(&0) || !near(i) {
                continue;
            }
            let (y, x) = (i / w, i % w);
            let (mut x0, mut x1) = (x, x + 1);
            while x0 > 0 && mask.data.get(y * w + x0 - 1) == Some(&0) && near(y * w + x0 - 1) {
                x0 -= 1;
            }
            while x1 < w && mask.data.get(y * w + x1) == Some(&0) && near(y * w + x1) {
                x1 += 1;
            }
            if let Some(run) = mask.data.get_mut(y * w + x0..y * w + x1) {
                run.fill(255);
            }
            for ny in [y.wrapping_sub(1), y + 1] {
                if ny >= h {
                    continue;
                }
                let mut open = false;
                for nx in x0..x1 {
                    let j = ny * w + nx;
                    let free = mask.data.get(j) == Some(&0) && near(j);
                    if free && !open {
                        stack.push(j);
                    }
                    open = free;
                }
            }
        }
        // the soft edge: a pixel beside them that lies between their colour and what is further
        // out is selected as far as it is their colour
        let Some(b) = mask.bounds() else { return Some(mask) };
        let grown = Rect::new(b.x.saturating_sub(1), b.y.saturating_sub(1), b.width + 2, b.height + 2).intersect(layer.bounds());
        let mut rim: Vec<(usize, u8)> = Vec::new();
        let far = |x: i64, y: i64| -> Option<u8> {
            if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 {
                return None;
            }
            pixel(y as usize * w + x as usize).map(|p| apart(p, &seed))
        };
        for y in grown.y as i64..grown.bottom() as i64 {
            for x in grown.x as i64..grown.right() as i64 {
                let i = y as usize * w + x as usize;
                if mask.data.get(i) != Some(&0) {
                    continue;
                }
                let Some(here) = far(x, y) else { continue };
                let mut most = 0u8;
                for (dx, dy) in [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)] {
                    let inside = x + dx >= 0 && y + dy >= 0 && mask.at((x + dx) as u32, (y + dy) as u32) == 255;
                    let Some(out) = far(x - dx, y - dy).filter(|_| inside) else { continue };
                    if out > here.saturating_add(8) {
                        most = most.max((255.0 * (1.0 - f32::from(here) / f32::from(out))).round() as u8);
                    }
                }
                if most > 0 {
                    rim.push((i, most.min(254)));
                }
            }
        }
        for (i, m) in rim {
            if let Some(v) = mask.data.get_mut(i) {
                *v = m;
            }
        }
        Some(mask)
    }

    /// This selection joined with `other` (of the same size; one of another size changes nothing).
    pub fn combine(&mut self, other: &Mask, op: Op) {
        if (other.width, other.height) != (self.width, self.height) {
            return;
        }
        for (a, &b) in self.data.iter_mut().zip(&other.data) {
            *a = match op {
                Op::Replace => b,
                Op::Add => (*a).max(b),
                Op::Subtract => (*a).min(255 - b),
                Op::Intersect => (*a).min(b),
            };
        }
    }

    /// What was selected is not, and the other way round.
    pub fn invert(&mut self) {
        for m in &mut self.data {
            *m = 255 - *m;
        }
    }

    /// Softens the edge over about `radius` pixels each way. The picture's own edge stays hard: a
    /// selection that reaches it is not pulled away from it.
    pub fn feather(&mut self, radius: f32) {
        if !radius.is_finite() || radius < 0.5 {
            return;
        }
        let k = ((radius.min(MAX_FEATHER) / 2.0).round() as usize).max(1);
        let Some(b) = self.bounds() else { return };
        // only the part the blur can reach is worked on
        let reach = (3 * k + 1) as u32;
        let area =
            Rect::new(b.x.saturating_sub(reach), b.y.saturating_sub(reach), b.width.saturating_add(2 * reach), b.height.saturating_add(2 * reach))
                .intersect(Rect::new(0, 0, self.width, self.height));
        let (w, aw, ah) = (self.width as usize, area.width as usize, area.height as usize);
        let (left, right) = (area.x == 0, area.right() == self.width);
        let (top, bottom) = (area.y == 0, area.bottom() == self.height);
        let mut line = vec![0u8; aw.max(ah)];
        let mut out = vec![0u8; aw.max(ah)];
        for _ in 0..3 {
            for y in 0..ah {
                let at = (area.y as usize + y) * w + area.x as usize;
                let Some(row) = self.data.get_mut(at..at + aw) else { continue };
                let Some(o) = out.get_mut(..aw) else { continue };
                blur(row, o, k, left, right);
                row.copy_from_slice(o);
            }
            for x in 0..aw {
                let at = area.y as usize * w + area.x as usize + x;
                let (Some(l), Some(o)) = (line.get_mut(..ah), out.get_mut(..ah)) else { continue };
                for (y, v) in l.iter_mut().enumerate() {
                    *v = self.data.get(at + y * w).copied().unwrap_or(0);
                }
                blur(l, o, k, top, bottom);
                for (y, v) in o.iter().enumerate() {
                    if let Some(d) = self.data.get_mut(at + y * w) {
                        *d = *v;
                    }
                }
            }
        }
    }

    /// The selection of the same painting after its sides moved: `left` and `top` are where the old
    /// top left corner is in the new picture.
    pub fn resized(&self, left: i64, top: i64, width: u32, height: u32) -> Option<Mask> {
        let mut out = Mask::new(width, height)?;
        let (w, nw) = (self.width as usize, width as usize);
        for (y, row) in self.data.chunks_exact(w).enumerate() {
            let ny = y as i64 + top;
            if ny < 0 || ny >= i64::from(height) {
                continue;
            }
            let (x0, x1) = (left.clamp(0, i64::from(width)), (left + i64::from(self.width)).clamp(0, i64::from(width)));
            if x1 <= x0 {
                continue;
            }
            let src = row.get((x0 - left) as usize..(x1 - left) as usize);
            let dst = out.data.get_mut(ny as usize * nw + x0 as usize..ny as usize * nw + x1 as usize);
            if let (Some(src), Some(dst)) = (src, dst) {
                dst.copy_from_slice(src);
            }
        }
        Some(out)
    }

    /// What a tool may change: `after` is what the tool made of `before` (both lie at `x`, `y` of
    /// the picture); the result is `before` where nothing is selected, `after` where all is, and
    /// between them along a soft edge. None when the two are not of one size.
    pub fn confine(&self, x: u32, y: u32, before: &Raster, after: &Raster) -> Option<Raster> {
        if (before.width(), before.height()) != (after.width(), after.height()) {
            return None;
        }
        let w = before.width() as usize;
        let mut out = after.rgba().to_vec();
        for (i, (o, b)) in out.chunks_exact_mut(4).zip(before.rgba().chunks_exact(4)).enumerate() {
            let m = u32::from(self.at(x.saturating_add((i % w) as u32), y.saturating_add((i / w) as u32)));
            if m == 255 || &*o == b {
                continue;
            }
            if m == 0 {
                o.copy_from_slice(b);
                continue;
            }
            // between the two, in premultiplied colour
            let (ab, aa) = (u32::from(b.get(3).copied().unwrap_or(0)), u32::from(o.get(3).copied().unwrap_or(0)));
            let alpha = (ab * (255 - m) + aa * m + 127) / 255;
            for (co, cb) in o.iter_mut().zip(b).take(3) {
                let sum = u32::from(*cb) * ab * (255 - m) + u32::from(*co) * aa * m;
                *co = (sum + alpha * 255 / 2).checked_div(alpha * 255).map_or(0, |v| v.min(255) as u8);
            }
            if let Some(a) = o.get_mut(3) {
                *a = alpha as u8;
            }
        }
        Raster::from_rgba(before.width(), before.height(), out)
    }

    /// The selection's edge as closed lines along the pixels' sides, each a list of corners (in
    /// pixels from the picture's top left; the last corner joins the first). A pixel counts as
    /// selected from half of it up. Straight runs are one step; at most [`MAX_OUTLINE`] corners.
    pub fn outline(&self) -> Vec<Vec<(u32, u32)>> {
        let Some(b) = self.bounds() else { return Vec::new() };
        let (gw, gh) = (b.width as usize + 1, b.height as usize + 1);
        let inside = |x: i64, y: i64| x >= 0 && y >= 0 && self.at(b.x + x as u32, b.y + y as u32) >= 128;
        // for every corner of the grid, the sides that leave it (bits: right, down, left, up),
        // each with the selection on its right hand
        let mut leaves = vec![0u8; gw * gh];
        let mut mark = |x: usize, y: usize, bit: u8| {
            if let Some(v) = leaves.get_mut(y * gw + x) {
                *v |= bit;
            }
        };
        for y in 0..b.height as i64 {
            for x in 0..b.width as i64 {
                if !inside(x, y) {
                    continue;
                }
                let (ux, uy) = (x as usize, y as usize);
                if !inside(x, y - 1) {
                    mark(ux, uy, 1);
                }
                if !inside(x + 1, y) {
                    mark(ux + 1, uy, 2);
                }
                if !inside(x, y + 1) {
                    mark(ux + 1, uy + 1, 4);
                }
                if !inside(x - 1, y) {
                    mark(ux, uy + 1, 8);
                }
            }
        }
        const STEP: [(i64, i64); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
        let mut loops = Vec::new();
        let mut corners = 0usize;
        for start in 0..leaves.len() {
            while let Some(first) = leaves.get(start).copied().filter(|&v| v != 0).map(|v| v.trailing_zeros() as usize) {
                let mut line: Vec<(u32, u32)> = Vec::new();
                let (mut at, mut dir) = (start, first);
                while let Some(v) = leaves.get_mut(at) {
                    // (where two lines touch at a corner, turn right: each keeps to its own pixels)
                    let Some(go) = [(dir + 1) % 4, dir, (dir + 3) % 4].into_iter().find(|d| *v & (1 << d) != 0) else { break };
                    *v &= !(1 << go);
                    if go != dir || line.is_empty() {
                        line.push((b.x + (at % gw) as u32, b.y + (at / gw) as u32));
                    }
                    dir = go;
                    let (dx, dy) = STEP.get(go).copied().unwrap_or((0, 0));
                    let (nx, ny) = ((at % gw) as i64 + dx, (at / gw) as i64 + dy);
                    if nx < 0 || ny < 0 || nx >= gw as i64 || ny >= gh as i64 {
                        break;
                    }
                    at = ny as usize * gw + nx as usize;
                    if at == start {
                        break;
                    }
                }
                // (the first corner is not one when the line arrives the way it left)
                if line.len() > 4 && dir == first {
                    line.remove(0);
                }
                corners += line.len();
                if line.len() >= 4 {
                    loops.push(line);
                }
                if corners >= MAX_OUTLINE {
                    return loops;
                }
            }
        }
        loops
    }

    /// The selection as a grey PNG file.
    pub fn to_png(&self) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, self.width, self.height);
        enc.set_color(png::ColorType::Grayscale);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut writer = enc.write_header().ok()?;
        writer.write_image_data(&self.data).ok()?;
        writer.finish().ok()?;
        Some(out)
    }

    /// The selection a PNG file holds: its grey level (the red channel of a coloured one). None for
    /// a damaged file or one larger than a layer may be.
    pub fn from_png(bytes: &[u8]) -> Option<Mask> {
        let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
        dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = dec.read_info().ok()?;
        let (width, height) = {
            let info = reader.info();
            (info.width, info.height)
        };
        let count = len(width, height)?;
        let mut buf = vec![0; reader.output_buffer_size()?];
        let frame = reader.next_frame(&mut buf).ok()?;
        let pixels = buf.get(..frame.buffer_size())?;
        let step = match frame.color_type {
            png::ColorType::Grayscale => 1,
            png::ColorType::GrayscaleAlpha => 2,
            png::ColorType::Rgb => 3,
            png::ColorType::Rgba => 4,
            png::ColorType::Indexed => return None,
        };
        let data: Vec<u8> = pixels.iter().step_by(step).copied().collect();
        Mask::from_data(width, height, data).filter(|m| m.data.len() == count)
    }
}

/// The whole pixels between two corners, inside a picture of `width` × `height` (None when none).
pub fn boxed(width: u32, height: u32, from: (f32, f32), to: (f32, f32)) -> Option<Rect> {
    if ![from.0, from.1, to.0, to.1].iter().all(|v| v.is_finite()) {
        return None;
    }
    let side = |a: f32, b: f32, most: u32| {
        let (lo, hi) = (a.min(b).round().clamp(0.0, most as f32) as u32, a.max(b).round().clamp(0.0, most as f32) as u32);
        (lo, hi - lo)
    };
    let ((x, w), (y, h)) = (side(from.0, to.0, width), side(from.1, to.1, height));
    (w > 0 && h > 0).then(|| Rect::new(x, y, w, h))
}

/// A selection from the spans each quarter row of a shape covers: `spans(y, out)` gives, for the
/// height `y`, the stretches of `x` inside the shape. A pixel is selected as far as it is covered.
fn scan(width: u32, height: u32, top: f64, bottom: f64, mut spans: impl FnMut(f64, &mut Vec<(f64, f64)>)) -> Option<Mask> {
    let mut mask = Mask::new(width, height)?;
    if !(top.is_finite() && bottom.is_finite()) {
        return Some(mask);
    }
    let w = width as usize;
    let rows = top.floor().clamp(0.0, f64::from(height)) as usize..bottom.ceil().clamp(0.0, f64::from(height)) as usize;
    let mut cover = vec![0f32; w];
    let mut found: Vec<(f64, f64)> = Vec::new();
    for row in rows {
        let (mut lo, mut hi) = (w, 0usize);
        for s in 0..SUB {
            found.clear();
            spans(row as f64 + (s as f64 + 0.5) / SUB as f64, &mut found);
            for &(a, b) in &found {
                let (a, b) = (a.clamp(0.0, w as f64), b.clamp(0.0, w as f64));
                if b.partial_cmp(&a) != Some(std::cmp::Ordering::Greater) {
                    continue;
                }
                let (first, last) = (a.floor() as usize, (b.ceil() as usize).min(w));
                (lo, hi) = (lo.min(first), hi.max(last));
                for (x, v) in cover.iter_mut().enumerate().take(last).skip(first) {
                    *v += (b.min(x as f64 + 1.0) - a.max(x as f64)).max(0.0) as f32;
                }
            }
        }
        if hi <= lo {
            continue;
        }
        let (Some(out), Some(sums)) = (mask.data.get_mut(row * w + lo..row * w + hi), cover.get_mut(lo..hi)) else { continue };
        for (o, v) in out.iter_mut().zip(sums) {
            *o = (*v / SUB as f32 * 255.0).round().clamp(0.0, 255.0) as u8;
            *v = 0.0;
        }
    }
    Some(mask)
}

/// One pass of a box blur `2k + 1` wide over `src` into `out` (of one length). Past an end the
/// line goes on as its last value when that end `holds`, as nothing when not.
fn blur(src: &[u8], out: &mut [u8], k: usize, holds_start: bool, holds_end: bool) {
    let n = src.len();
    let (Some(&first), Some(&last)) = (src.first(), src.last()) else { return };
    let before = if holds_start { u32::from(first) } else { 0 };
    let after = if holds_end { u32::from(last) } else { 0 };
    let value = |i: i64| -> u32 { if i < 0 { before } else { src.get(i as usize).map_or(after, |&v| u32::from(v)) } };
    let width = (2 * k + 1) as u32;
    let mut sum: u32 = (-(k as i64)..=k as i64).map(value).sum();
    for (i, o) in out.iter_mut().enumerate().take(n) {
        *o = ((sum + width / 2) / width) as u8;
        sum = sum + value(i as i64 + k as i64 + 1) - value(i as i64 - k as i64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(m: &Mask) -> Vec<String> {
        m.data().chunks_exact(m.width() as usize).map(|r| r.iter().map(|&v| if v >= 128 { '#' } else { '.' }).collect()).collect()
    }

    #[test]
    fn a_box_selects_whole_pixels_inside_the_picture() {
        let m = Mask::rect(6, 4, (1.2, 0.8), (3.6, 2.9)).unwrap();
        assert_eq!(rows(&m), ["......", ".###..", ".###..", "......"]);
        assert!(m.data().iter().all(|&v| v == 0 || v == 255));
        assert_eq!(m.bounds(), Some(Rect::new(1, 1, 3, 2)));
        // dragged backwards and past the edge
        let m = Mask::rect(6, 4, (9.0, 9.0), (4.0, -3.0)).unwrap();
        assert_eq!(rows(&m), ["....##", "....##", "....##", "....##"]);
        // nothing wide, junk
        assert!(Mask::rect(6, 4, (2.0, 1.0), (2.2, 3.0)).unwrap().is_empty());
        assert!(Mask::rect(6, 4, (f32::NAN, 1.0), (2.2, 3.0)).unwrap().is_empty());
        assert!(Mask::rect(0, 4, (0.0, 0.0), (2.0, 2.0)).is_none());
    }

    #[test]
    fn an_ellipse_fills_its_box_with_a_smooth_edge() {
        let m = Mask::ellipse(40, 30, (10.0, 5.0), (30.0, 25.0)).unwrap();
        assert_eq!(m.bounds(), Some(Rect::new(10, 5, 20, 20)));
        assert_eq!(m.at(20, 15), 255);
        assert_eq!(m.at(10, 5), 0, "the box's corner is outside");
        assert_eq!(m.at(5, 15), 0);
        // the area of a disc of radius 10 is 314.16 pixels
        let area: f64 = m.data().iter().map(|&v| f64::from(v) / 255.0).sum();
        assert!((area - 314.16).abs() < 2.0, "area {area}");
        // the edge has pixels that are part selected
        assert!(m.data().iter().any(|&v| v > 40 && v < 215));
        // it is the same on both sides
        for y in 5..25 {
            for x in 10..30 {
                assert!(m.at(x, y).abs_diff(m.at(39 - x, y)) <= 1 && m.at(x, y).abs_diff(m.at(x, 29 - y)) <= 1, "{x}, {y}");
            }
        }
    }

    #[test]
    fn a_freehand_line_selects_what_it_goes_round() {
        // a triangle: half of the 20 × 20 square
        let m = Mask::polygon(30, 30, &[(5.0, 5.0), (25.0, 5.0), (5.0, 25.0)]).unwrap();
        let area: f64 = m.data().iter().map(|&v| f64::from(v) / 255.0).sum();
        assert!((area - 200.0).abs() < 1.5, "area {area}");
        assert_eq!(m.at(8, 8), 255);
        assert_eq!(m.at(22, 22), 0);
        // drawn the other way round it is the same
        let back = Mask::polygon(30, 30, &[(5.0, 25.0), (25.0, 5.0), (5.0, 5.0)]).unwrap();
        assert_eq!(back, m);
        // a line that crosses itself selects both loops (a bow tie), and what both go round
        let bow = Mask::polygon(30, 30, &[(5.0, 5.0), (25.0, 25.0), (25.0, 5.0), (5.0, 25.0)]).unwrap();
        assert_eq!(bow.at(7, 15), 255);
        assert_eq!(bow.at(23, 15), 255);
        assert_eq!(bow.at(15, 7), 0);
        // fewer than three corners, and junk, select nothing
        assert!(Mask::polygon(30, 30, &[(5.0, 5.0), (25.0, 25.0)]).unwrap().is_empty());
        assert!(Mask::polygon(30, 30, &[(f32::NAN, 5.0), (25.0, f32::INFINITY), (1.0, 1.0)]).unwrap().is_empty());
        // a line far outside the picture is cut at its edge
        let big = Mask::polygon(30, 30, &[(-100.0, -100.0), (200.0, -100.0), (200.0, 200.0), (-100.0, 200.0)]).unwrap();
        assert!(big.is_all());
    }

    #[test]
    fn selections_join_take_away_and_keep_what_both_have() {
        let a = Mask::rect(6, 1, (0.0, 0.0), (4.0, 1.0)).unwrap();
        let b = Mask::rect(6, 1, (2.0, 0.0), (6.0, 1.0)).unwrap();
        let joined = |op| {
            let mut m = a.clone();
            m.combine(&b, op);
            rows(&m).remove(0)
        };
        assert_eq!(joined(Op::Replace), "..####");
        assert_eq!(joined(Op::Add), "######");
        assert_eq!(joined(Op::Subtract), "##....");
        assert_eq!(joined(Op::Intersect), "..##..");
        let mut m = a.clone();
        m.invert();
        assert_eq!(rows(&m), ["....##"]);
        // one of another size changes nothing
        m.combine(&Mask::all(2, 2).unwrap(), Op::Add);
        assert_eq!(rows(&m), ["....##"]);
        for name in ["replace", "add", "subtract", "intersect"] {
            assert_eq!(Op::named(name).unwrap().name(), name);
        }
        assert!(Op::named("xor").is_none());
    }

    #[test]
    fn a_feathered_edge_fades_evenly_and_stays_where_it_was() {
        let mut m = Mask::rect(60, 20, (0.0, 0.0), (30.0, 20.0)).unwrap();
        m.feather(6.0);
        let row: Vec<u8> = (0..60).map(|x| m.at(x, 10)).collect();
        assert_eq!(row[0], 255, "the picture's edge stays selected");
        assert_eq!(row[59], 0);
        assert!(row.windows(2).all(|p| p[0] >= p[1]), "it only fades: {row:?}");
        assert!(row[29] > 128 && row[30] < 128 && row[29] - row[30] < 60, "the middle of the fade is the old edge: {row:?}");
        assert_eq!(row[18], 255, "far inside it is whole: {row:?}");
        assert_eq!(row[41], 0, "far outside it is nothing: {row:?}");
        assert!(row[25] > row[29] && row[34] < row[30]);
        // every row is the same: the top and bottom edges of the picture don't pull it in
        for y in 0..20 {
            assert_eq!((0..60).map(|x| m.at(x, y)).collect::<Vec<u8>>(), row, "row {y}");
        }
        // everything selected stays everything; nothing stays nothing; junk radii change nothing
        let mut all = Mask::all(20, 20).unwrap();
        all.feather(8.0);
        assert!(all.is_all());
        let mut none = Mask::new(20, 20).unwrap();
        none.feather(8.0);
        assert!(none.is_empty());
        let before = m.clone();
        m.feather(f32::NAN);
        m.feather(0.0);
        assert_eq!(m, before);
    }

    /// A 40×30 clear layer with a red frame, one pixel wide, from 10, 5 to 29, 24.
    fn framed() -> Raster {
        let mut layer = Raster::new(40, 30).unwrap();
        let dot = Raster::from_rgba(1, 1, vec![255, 0, 0, 255]).unwrap();
        for x in 10..30 {
            layer.put(x, 5, &dot);
            layer.put(x, 24, &dot);
        }
        for y in 5..25 {
            layer.put(10, y, &dot);
            layer.put(29, y, &dot);
        }
        layer
    }

    #[test]
    fn the_automatic_selection_takes_the_joined_pixels_of_one_colour() {
        let layer = framed();
        let inside = Mask::by_colour(&layer, (20, 15), 0.1).unwrap();
        assert_eq!(inside.bounds(), Some(Rect::new(11, 6, 18, 18)));
        assert!(inside.data().iter().all(|&v| v == 0 || v == 255), "hard edges stay hard");
        let frame = Mask::by_colour(&layer, (10, 5), 0.1).unwrap();
        assert_eq!(frame.at(29, 24), 255);
        assert_eq!(frame.at(20, 15), 0);
        let outside = Mask::by_colour(&layer, (0, 0), 0.1).unwrap();
        assert_eq!(outside.at(39, 29), 255);
        assert_eq!(outside.at(20, 15), 0);
        assert!(Mask::by_colour(&layer, (40, 3), 0.1).is_none());
        // everything of one colour, with any tolerance
        assert!(Mask::by_colour(&Raster::new(8, 8).unwrap(), (3, 3), f32::NAN).unwrap().is_all());
    }

    #[test]
    fn the_automatic_selection_follows_a_soft_edge_and_the_tolerance() {
        // black with a smooth edge: the pixel between it and the clear part is half black
        let layer = Raster::from_rgba(5, 1, [255u8, 255, 128, 0, 0].iter().flat_map(|&a| [0, 0, 0, a]).collect()).unwrap();
        let edge = Mask::by_colour(&layer, (0, 0), 0.1).unwrap();
        assert_eq!(&edge.data()[..2], [255, 255]);
        assert!(edge.data()[2].abs_diff(128) <= 2, "half of the edge pixel: {:?}", edge.data());
        assert_eq!(&edge.data()[3..], [0, 0]);
        // black fading out to the right: a wider tolerance reaches further down the fade
        let alphas = [255u8, 255, 191, 128, 64, 0, 0];
        let layer = Raster::from_rgba(7, 1, alphas.iter().flat_map(|&a| [0, 0, 0, a]).collect()).unwrap();
        let tight = Mask::by_colour(&layer, (0, 0), 0.1).unwrap();
        assert_eq!(&tight.data()[..2], [255, 255]);
        assert_eq!(&tight.data()[4..], [0, 0, 0]);
        let wide = Mask::by_colour(&layer, (0, 0), 0.6).unwrap();
        assert_eq!(&wide.data()[..4], [255, 255, 255, 255]);
        assert!(wide.data()[4] > 0 && wide.data()[4] < 255);
        assert_eq!(wide.data()[6], 0);
    }

    #[test]
    fn a_tool_changes_only_what_is_selected() {
        let before = Raster::from_rgba(4, 1, [255, 0, 0, 255].repeat(4)).unwrap();
        let after = Raster::from_rgba(4, 1, [0, 0, 255, 255].repeat(4)).unwrap();
        // the selection lies two pixels in: the patch is at 2, 0 of a 8 × 1 picture
        let mask = Mask::from_data(8, 1, vec![0, 0, 0, 128, 255, 255, 0, 0]).unwrap();
        let out = mask.confine(2, 0, &before, &after).unwrap();
        assert_eq!(out.pixel(0, 0), [255, 0, 0, 255]);
        assert_eq!(out.pixel(1, 0), [127, 0, 128, 255]);
        assert_eq!(out.pixel(2, 0), [0, 0, 255, 255]);
        assert_eq!(out.pixel(3, 0), [0, 0, 255, 255]);
        // erasing half selected leaves half
        let clear = Raster::new(4, 1).unwrap();
        let out = mask.confine(2, 0, &before, &clear).unwrap();
        assert_eq!(out.pixel(1, 0), [255, 0, 0, 127]);
        assert_eq!(out.pixel(2, 0), [0; 4]);
        // painting on clear, half selected, keeps the colour whole and half as strong
        let out = mask.confine(2, 0, &clear, &after).unwrap();
        assert_eq!(out.pixel(1, 0), [0, 0, 255, 128]);
        assert_eq!(out.pixel(0, 0), [0; 4]);
        assert!(mask.confine(0, 0, &before, &Raster::new(3, 1).unwrap()).is_none());
    }

    #[test]
    fn the_outline_goes_round_what_is_selected() {
        let m = Mask::rect(8, 6, (2.0, 1.0), (5.0, 4.0)).unwrap();
        assert_eq!(m.outline(), [vec![(2, 1), (5, 1), (5, 4), (2, 4)]]);
        // an L: six corners
        let mut l = Mask::rect(8, 6, (1.0, 1.0), (3.0, 5.0)).unwrap();
        l.combine(&Mask::rect(8, 6, (1.0, 3.0), (6.0, 5.0)).unwrap(), Op::Add);
        assert_eq!(l.outline(), [vec![(1, 1), (3, 1), (3, 3), (6, 3), (6, 5), (1, 5)]]);
        // a ring has two lines, the inner one the other way round
        let mut ring = Mask::rect(8, 6, (1.0, 1.0), (7.0, 5.0)).unwrap();
        ring.combine(&Mask::rect(8, 6, (3.0, 2.0), (5.0, 4.0)).unwrap(), Op::Subtract);
        let lines = ring.outline();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], [(1, 1), (7, 1), (7, 5), (1, 5)]);
        let mut inner = lines[1].clone();
        inner.sort();
        assert_eq!(inner, [(3, 2), (3, 4), (5, 2), (5, 4)]);
        // two pixels that touch at a corner are two squares
        let two = Mask::from_data(2, 2, vec![255, 0, 0, 255]).unwrap();
        let lines = two.outline();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines.iter().all(|l| l.len() == 4));
        // nothing selected, and everything
        assert!(Mask::new(4, 4).unwrap().outline().is_empty());
        assert_eq!(Mask::all(4, 3).unwrap().outline(), [vec![(0, 0), (4, 0), (4, 3), (0, 3)]]);
        // a soft edge is outlined where it is half selected
        let soft = Mask::from_data(4, 1, vec![255, 200, 100, 0]).unwrap();
        assert_eq!(soft.outline(), [vec![(0, 0), (2, 0), (2, 1), (0, 1)]]);
    }

    #[test]
    fn a_selection_keeps_its_place_when_the_painting_grows_or_shrinks() {
        let m = Mask::rect(4, 3, (1.0, 1.0), (3.0, 2.0)).unwrap();
        assert_eq!(rows(&m), ["....", ".##.", "...."]);
        // a column added on the left, a row on top
        assert_eq!(rows(&m.resized(1, 1, 6, 4).unwrap()), ["......", "......", "..##..", "......"]);
        // the left column and the top row cut off
        assert_eq!(rows(&m.resized(-2, -1, 2, 2).unwrap()), ["#.", ".."]);
        assert!(m.resized(100, 100, 2, 2).unwrap().is_empty());
        assert!(m.resized(0, 0, 0, 2).is_none());
    }

    #[test]
    fn a_selection_round_trips_as_a_png() {
        let mut m = Mask::ellipse(33, 17, (2.0, 1.0), (30.0, 16.0)).unwrap();
        m.feather(2.0);
        let png = m.to_png().unwrap();
        assert_eq!(Mask::from_png(&png).unwrap(), m);
        assert!(Mask::from_png(b"junk").is_none());
        assert!(Mask::from_png(&png[..30]).is_none());
        // a coloured picture gives its red channel
        let red = Raster::from_rgba(2, 1, vec![200, 0, 0, 255, 0, 9, 9, 255]).unwrap().to_png().unwrap();
        assert_eq!(Mask::from_png(&red).unwrap().data(), [200, 0]);
    }
}
