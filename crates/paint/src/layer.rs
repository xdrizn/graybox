//! A paint layer as a document layer keeps it: its size and its tiles.
//!
//! The description is JSON in the layer's plugin data under [`KEY`]. Each tile that has something on
//! it is a PNG among the document's images, named there by its key (its content hash); a clear tile
//! has no entry. So copies, duplicates and components carry the painting by carrying the plugin
//! data, a stroke stores only the tiles it touched, and two layers that look the same share tiles.
//!
//! The tiles are cut from an endless sheet, and the layer is a window on it (`ox`, `oy`: where its
//! top left pixel is on the sheet). So a layer made bigger or cut on any side keeps its tiles as
//! they are: only those on the new edge are stored again ([`PaintLayer::resized`]).

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::raster::{MAX_SIDE, Raster, Rect};

/// The plugin data key of a paint layer's description; a layer with it is a paint layer.
pub const KEY: &str = "graybox.paint";
/// The plugin data key of a paint layer's alpha lock: a layer with it keeps its transparency, so
/// strokes and fills change the colour of what is painted and leave what is clear clear.
pub const LOCK_KEY: &str = "graybox.paint.lock";
/// The plugin data key of a clipping mask: a layer with it shows only where the layer below it
/// does (that layer is drawn as usual).
pub const CLIP_KEY: &str = "graybox.paint.clip";
/// The side of a tile, in pixels.
pub const TILE: u32 = 256;
/// The version this code writes.
const VERSION: u32 = 1;
/// The page units a pixel may take, least and most (see [`PaintLayer::scale`]).
pub const MIN_SCALE: f64 = 1.0 / 64.0;
pub const MAX_SCALE: f64 = 64.0;
/// The furthest the window may be from the sheet's own top left.
const FAR: i64 = 1 << 24;

/// Plugin data, as a layer holds it.
pub type Data = BTreeMap<String, String>;

/// A paint layer: `width` × `height` pixels, kept in tiles.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PaintLayer {
    #[serde(default)]
    v: u32,
    pub width: u32,
    pub height: u32,
    /// The tile side this layer was made with.
    #[serde(default = "tile_side")]
    tile: u32,
    /// Where the layer's top left pixel is on the sheet its tiles are cut from.
    #[serde(default, skip_serializing_if = "is_zero")]
    ox: i32,
    #[serde(default, skip_serializing_if = "is_zero")]
    oy: i32,
    /// Page units a pixel takes.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    scale: f64,
    /// The image key of each tile that isn't clear, by `"column,row"` on the sheet.
    #[serde(default)]
    tiles: BTreeMap<String, String>,
}

fn tile_side() -> u32 {
    TILE
}

fn one() -> f64 {
    1.0
}

fn is_zero(v: &i32) -> bool {
    *v == 0
}

#[allow(clippy::float_cmp)]
fn is_one(v: &f64) -> bool {
    *v == 1.0
}

/// A tile to store after a change: its place on the sheet and its new picture as a PNG (None: now
/// clear).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TileChange {
    pub column: i32,
    pub row: i32,
    pub png: Option<Vec<u8>>,
}

fn tile_name(column: i32, row: i32) -> String {
    format!("{column},{row}")
}

fn tile_place(name: &str) -> Option<(i32, i32)> {
    let (c, r) = name.split_once(',')?;
    Some((c.parse().ok()?, r.parse().ok()?))
}

/// Whether `key` can name an image of the document (as `figcraft_doc::ImageData::is_valid_key`).
fn valid_key(key: &str) -> bool {
    (1..=128).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Whether `data` holds a paint layer.
pub fn is_paint(data: &Data) -> bool {
    data.contains_key(KEY)
}

/// Whether the layer `data` is of keeps its transparency ([`LOCK_KEY`]).
pub fn is_locked(data: &Data) -> bool {
    data.contains_key(LOCK_KEY)
}

/// Whether the layer `data` is of is clipped to the layer below it ([`CLIP_KEY`]).
pub fn is_clipped(data: &Data) -> bool {
    data.contains_key(CLIP_KEY)
}

/// Sets or takes away one of a layer's flags ([`LOCK_KEY`], [`CLIP_KEY`]).
pub fn set_flag(data: &mut Data, key: &str, on: bool) {
    if on {
        data.insert(key.to_string(), "1".to_string());
    } else {
        data.remove(key);
    }
}

/// The tiles' pictures as PNGs, in order (None: one that couldn't be made). Many are made side by
/// side: a long stroke touches dozens, and the pen is already down for the next one.
fn pngs(tiles: &[&Raster]) -> Vec<Option<Vec<u8>>> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get).min(8);
        if tiles.len() >= 4 && threads >= 2 {
            let each = tiles.len().div_ceil(threads).max(1);
            let made: Vec<Option<Vec<u8>>> = std::thread::scope(|s| {
                let work = |part: &[&Raster]| part.iter().map(|t| t.to_png()).collect::<Vec<_>>();
                // (a thread the system won't give is no reason to stop: that part is made here)
                let parts: Vec<_> =
                    tiles.chunks(each).map(|part| (part, std::thread::Builder::new().spawn_scoped(s, move || work(part)).ok())).collect();
                parts
                    .into_iter()
                    .flat_map(|(part, thread)| match thread {
                        Some(thread) => thread.join().unwrap_or_default(),
                        None => work(part),
                    })
                    .collect()
            });
            if made.len() == tiles.len() {
                return made;
            }
        }
    }
    tiles.iter().map(|t| t.to_png()).collect()
}

/// The changes for `tiles` (None: the tile is now clear).
fn encoded(tiles: Vec<(i32, i32, Option<Raster>)>) -> Vec<TileChange> {
    let pictures: Vec<&Raster> = tiles.iter().filter_map(|(_, _, t)| t.as_ref()).collect();
    let mut made = pngs(&pictures).into_iter();
    let mut out = Vec::with_capacity(tiles.len());
    for (column, row, tile) in &tiles {
        match tile {
            None => out.push(TileChange { column: *column, row: *row, png: None }),
            Some(_) => {
                if let Some(Some(png)) = made.next() {
                    out.push(TileChange { column: *column, row: *row, png: Some(png) });
                }
            }
        }
    }
    out
}

impl PaintLayer {
    /// A clear layer. None for a size no layer can have.
    pub fn new(width: u32, height: u32) -> Option<PaintLayer> {
        let ok = (1..=MAX_SIDE).contains(&width) && (1..=MAX_SIDE).contains(&height);
        ok.then(|| PaintLayer { v: VERSION, width, height, tile: TILE, ox: 0, oy: 0, scale: 1.0, tiles: BTreeMap::new() })
    }

    /// The layer described in `data`, mended where damaged (tiles outside it or with names no image
    /// can have are dropped). None when there is none or it can't be read.
    pub fn load(data: &Data) -> Option<PaintLayer> {
        serde_json::from_str::<PaintLayer>(data.get(KEY)?).ok()?.sanitized()
    }

    fn sanitized(mut self) -> Option<PaintLayer> {
        let sized = (1..=MAX_SIDE).contains(&self.width) && (1..=MAX_SIDE).contains(&self.height);
        let placed = i64::from(self.ox).abs() <= FAR && i64::from(self.oy).abs() <= FAR;
        if !sized || !placed || !(16..=MAX_SIDE).contains(&self.tile) {
            return None;
        }
        if !(self.scale.is_finite() && (MIN_SCALE..=MAX_SCALE).contains(&self.scale)) {
            self.scale = 1.0;
        }
        let window = self.clone();
        self.tiles.retain(|name, key| tile_place(name).is_some_and(|(c, r)| window.on_layer(c, r) && tile_name(c, r) == *name) && valid_key(key));
        Some(self)
    }

    /// Writes the description into `data`.
    pub fn save(&self, data: &mut Data) {
        if let Ok(json) = serde_json::to_string(self) {
            data.insert(KEY.to_string(), json);
        }
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }

    /// Page units a pixel takes: the layer is `width × scale` wide on the page. Making the layer's
    /// box bigger or smaller adds or cuts pixels; only [`PaintLayer::set_scale`] changes this.
    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// Sets [`PaintLayer::scale`], kept within what a layer can have.
    pub fn set_scale(&mut self, scale: f64) {
        if scale.is_finite() {
            self.scale = scale.clamp(MIN_SCALE, MAX_SCALE);
        }
    }

    /// The layer's size on the page.
    pub fn page_size(&self) -> (f64, f64) {
        (f64::from(self.width) * self.scale, f64::from(self.height) * self.scale)
    }

    /// Where tile `column`, `row` starts, in the layer's pixels (it may start before the layer).
    fn tile_origin(&self, column: i32, row: i32) -> (i64, i64) {
        let t = i64::from(self.tile);
        (i64::from(column) * t - i64::from(self.ox), i64::from(row) * t - i64::from(self.oy))
    }

    /// Whether tile `column`, `row` has pixels of the layer.
    fn on_layer(&self, column: i32, row: i32) -> bool {
        let (x, y) = self.tile_origin(column, row);
        let t = i64::from(self.tile);
        x < i64::from(self.width) && y < i64::from(self.height) && x + t > 0 && y + t > 0
    }

    /// The tiles that meet `rect`.
    fn tiles_in(&self, rect: Rect) -> Vec<(i32, i32)> {
        let rect = rect.intersect(self.bounds());
        if rect.is_empty() {
            return Vec::new();
        }
        let t = i64::from(self.tile.max(1));
        let at = |v: u32, o: i32| i32::try_from((i64::from(v) + i64::from(o)).div_euclid(t)).unwrap_or(0);
        let (c0, c1) = (at(rect.x, self.ox), at(rect.right() - 1, self.ox));
        let (r0, r1) = (at(rect.y, self.oy), at(rect.bottom() - 1, self.oy));
        (r0..=r1).flat_map(|r| (c0..=c1).map(move |c| (c, r))).collect()
    }

    /// A stored tile's picture at the size every tile has (one stored smaller, as the first files
    /// did on the right and bottom edges, is padded; None stored: a clear one).
    fn whole_tile(&self, stored: Option<Raster>) -> Option<Raster> {
        match stored {
            Some(t) if t.width() == self.tile && t.height() == self.tile => Some(t),
            other => {
                let mut whole = Raster::new(self.tile, self.tile)?;
                if let Some(t) = other {
                    whole.put(0, 0, &t);
                }
                Some(whole)
            }
        }
    }

    /// The image keys of its tiles.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.tiles.values().map(String::as_str)
    }

    /// Its tiles, as the description keeps them (place on the sheet → image key).
    pub fn tiles(&self) -> &BTreeMap<String, String> {
        &self.tiles
    }

    /// The pixels of the layer tile `name` (as in [`PaintLayer::tiles`]) covers; none for a name
    /// that is no tile of this layer.
    pub fn tile_area(&self, name: &str) -> Option<Rect> {
        let (c, r) = tile_place(name).filter(|(c, r)| self.on_layer(*c, *r))?;
        let (x, y) = self.tile_origin(c, r);
        let t = i64::from(self.tile);
        let (x0, y0) = (x.max(0), y.max(0));
        let (x1, y1) = ((x + t).min(i64::from(self.width)), (y + t).min(i64::from(self.height)));
        let u = |v: i64| u32::try_from(v).unwrap_or(0);
        Some(Rect::new(u(x0), u(y0), u(x1 - x0), u(y1 - y0)))
    }

    /// Whether nothing is painted on it.
    pub fn is_clear(&self) -> bool {
        self.tiles.is_empty()
    }

    /// Where on the sheet its top left pixel is: with the size, the window it shows. Two
    /// descriptions with the same window hold the same pixels wherever their tiles are the same.
    pub fn origin(&self) -> (i32, i32) {
        (self.ox, self.oy)
    }

    /// The same layer with nothing painted on it.
    pub fn cleared(&self) -> PaintLayer {
        PaintLayer { tiles: BTreeMap::new(), ..self.clone() }
    }

    /// The pixels inside `rect` (cut to the layer), `image` giving the PNG stored under a key. A tile
    /// whose picture is missing or damaged reads as clear. None when `rect` misses the layer.
    pub fn read<'a>(&self, rect: Rect, image: impl Fn(&str) -> Option<&'a [u8]>) -> Option<Raster> {
        self.compose(rect, |key| image(key).and_then(Raster::from_png).map(Arc::new))
    }

    /// [`PaintLayer::read`] with the tiles' pictures already read (`tile` gives the one stored under
    /// a key), for whoever keeps them between reads.
    pub fn compose(&self, rect: Rect, mut tile: impl FnMut(&str) -> Option<Arc<Raster>>) -> Option<Raster> {
        let rect = rect.intersect(self.bounds());
        let mut out = Raster::new(rect.width, rect.height)?;
        for (c, r) in self.tiles_in(rect) {
            let Some(picture) = self.tiles.get(&tile_name(c, r)).and_then(|key| tile(key)) else { continue };
            let (x, y) = self.tile_origin(c, r);
            out.put(x - i64::from(rect.x), y - i64::from(rect.y), &picture);
        }
        Some(out)
    }

    /// A small picture of the layer (G20.9), at most `side` pixels a side: each of its pixels the
    /// average of `taps` × `taps` of the layer's, read from the tiles they fall on (`tile` gives
    /// the one stored under a key), never the whole layer put together. Premultiplied RGBA rows
    /// with their width and height; None for a layer with nothing painted.
    pub fn sampled(&self, side: u32, taps: u32, mut tile: impl FnMut(&str) -> Option<Arc<Raster>>) -> Option<(usize, usize, Vec<u8>)> {
        if self.is_clear() || self.width == 0 || self.height == 0 {
            return None;
        }
        let (w, h) = (f64::from(self.width), f64::from(self.height));
        let k = (f64::from(side.max(1)) / w.max(h)).min(1.0);
        let (tw, th) = (((w * k).round() as usize).max(1), ((h * k).round() as usize).max(1));
        let taps = taps.clamp(1, 8) as usize;
        let t = i64::from(self.tile.max(1));
        let mut kept: BTreeMap<(i64, i64), Option<Arc<Raster>>> = BTreeMap::new();
        let mut out = Vec::with_capacity(tw * th * 4);
        for y in 0..th {
            for x in 0..tw {
                let mut sum = [0u32; 4];
                for (sx, sy) in (0..taps).flat_map(|a| (0..taps).map(move |b| (a, b))) {
                    let px = ((((x * taps + sx) as f64 + 0.5) / (tw * taps) as f64 * w) as i64).clamp(0, i64::from(self.width) - 1);
                    let py = ((((y * taps + sy) as f64 + 0.5) / (th * taps) as f64 * h) as i64).clamp(0, i64::from(self.height) - 1);
                    let (sx, sy) = (px + i64::from(self.ox), py + i64::from(self.oy));
                    let place = (sx.div_euclid(t), sy.div_euclid(t));
                    let picture = kept.entry(place).or_insert_with(|| {
                        let (c, r) = (i32::try_from(place.0).ok()?, i32::try_from(place.1).ok()?);
                        self.tiles.get(&tile_name(c, r)).and_then(|key| tile(key))
                    });
                    let Some(picture) = picture else { continue };
                    let (u, v) = (sx.rem_euclid(t), sy.rem_euclid(t));
                    if u >= i64::from(picture.width()) || v >= i64::from(picture.height()) {
                        continue;
                    }
                    let o = ((v * i64::from(picture.width()) + u) * 4) as usize;
                    let Some(&[r, g, b, a]) = picture.rgba().get(o..o + 4) else { continue };
                    let a32 = u32::from(a);
                    for (s, v) in sum.iter_mut().zip([u32::from(r) * a32 / 255, u32::from(g) * a32 / 255, u32::from(b) * a32 / 255, a32]) {
                        *s += v;
                    }
                }
                let n = (taps * taps) as u32;
                out.extend(sum.map(|s| ((s + n / 2) / n) as u8));
            }
        }
        Some((tw, th, out))
    }

    /// The whole layer's pixels.
    pub fn pixels<'a>(&self, image: impl Fn(&str) -> Option<&'a [u8]>) -> Option<Raster> {
        self.read(self.bounds(), image)
    }

    /// The tiles to store so that the pixels at `x`, `y` become `patch`'s (the part on the layer):
    /// only those that end up different from what they hold now.
    pub fn changes<'a>(&self, x: i64, y: i64, patch: &Raster, image: impl Fn(&str) -> Option<&'a [u8]>) -> Vec<TileChange> {
        let clamp = |v: i64, most: u32| v.clamp(0, i64::from(most)) as u32;
        let (x0, y0) = (clamp(x, self.width), clamp(y, self.height));
        let (x1, y1) =
            (clamp(x.saturating_add(i64::from(patch.width())), self.width), clamp(y.saturating_add(i64::from(patch.height())), self.height));
        let touched = Rect::new(x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0));
        if touched.is_empty() {
            return Vec::new();
        }
        // only what is on the layer is stored: nothing is ever kept outside its window
        let inside = Rect::new(clamp(i64::from(x0) - x, patch.width()), clamp(i64::from(y0) - y, patch.height()), touched.width, touched.height);
        let Some(part) = patch.crop(inside) else { return Vec::new() };
        let mut out = Vec::new();
        for (column, row) in self.tiles_in(touched) {
            let (tx, ty) = self.tile_origin(column, row);
            let name = tile_name(column, row);
            // (a picture that is missing or damaged counts as clear)
            let stored = self.tiles.get(&name).and_then(|key| image(key)).and_then(Raster::from_png);
            let had = stored.is_some();
            let Some(mut tile) = self.whole_tile(stored) else { continue };
            let changed = tile.put(i64::from(touched.x) - tx, i64::from(touched.y) - ty, &part);
            if !changed && had {
                continue;
            }
            if !tile.is_clear() {
                out.push((column, row, Some(tile)));
            } else if self.tiles.contains_key(&name) {
                out.push((column, row, None));
            }
        }
        encoded(out)
    }

    /// The layer with its sides moved: its top left pixel `left`, `top` pixels right of and below
    /// where it was (negative: it grows there), and `width` × `height` pixels in all. What is
    /// painted stays where it is; what falls outside is cut. With it, the tiles to store (those on
    /// the new edge that lost pixels); tiles wholly outside are already gone from it. None for a
    /// size no layer can have.
    pub fn resized<'a>(
        &self,
        left: i64,
        top: i64,
        width: u32,
        height: u32,
        image: impl Fn(&str) -> Option<&'a [u8]>,
    ) -> Option<(PaintLayer, Vec<TileChange>)> {
        if !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
            return None;
        }
        let moved = |o: i32, by: i64| i32::try_from(i64::from(o).checked_add(by)?).ok().filter(|v| i64::from(*v).abs() <= FAR);
        let mut next = PaintLayer { ox: moved(self.ox, left)?, oy: moved(self.oy, top)?, width, height, ..self.clone() };
        let t = i64::from(self.tile);
        let mut cut = Vec::new();
        for (name, key) in &self.tiles {
            let Some((c, r)) = tile_place(name) else { continue };
            if !next.on_layer(c, r) {
                next.tiles.remove(name);
                continue;
            }
            let (x, y) = next.tile_origin(c, r);
            if x >= 0 && y >= 0 && x + t <= i64::from(width) && y + t <= i64::from(height) {
                continue;
            }
            // on the new edge: what it has outside the layer goes
            let Some(whole) = image(key).and_then(Raster::from_png).and_then(|p| self.whole_tile(Some(p))) else { continue };
            let u = |v: i64| u32::try_from(v).unwrap_or(0);
            let (x0, y0) = (u(-x), u(-y));
            let keep = Rect::new(x0, y0, u((i64::from(width) - x).min(t)).saturating_sub(x0), u((i64::from(height) - y).min(t)).saturating_sub(y0));
            let Some(mut kept) = Raster::new(self.tile, self.tile) else { continue };
            if let Some(part) = whole.crop(keep) {
                kept.put(i64::from(keep.x), i64::from(keep.y), &part);
            }
            if kept == whole {
                continue;
            }
            if kept.is_clear() {
                next.tiles.remove(name);
            } else {
                cut.push((c, r, Some(kept)));
            }
        }
        Some((next, encoded(cut)))
    }

    /// Records that tile `column`, `row` is now the image `key` (None: clear). The key it held
    /// before, when that changed.
    pub fn set_tile(&mut self, column: i32, row: i32, key: Option<String>) -> Option<String> {
        let name = tile_name(column, row);
        match key.filter(|k| valid_key(k)) {
            Some(key) if self.on_layer(column, row) => self.tiles.insert(name, key.clone()).filter(|old| *old != key),
            Some(_) => None,
            None => self.tiles.remove(&name),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    /// A document's images, as far as these tests need them.
    #[derive(Default)]
    struct Images(HashMap<String, Vec<u8>>);

    impl Images {
        fn get(&self, key: &str) -> Option<&[u8]> {
            self.0.get(key).map(Vec::as_slice)
        }

        /// Stores `changes` and records them in `layer`, as the engine does.
        fn apply(&mut self, layer: &mut PaintLayer, changes: Vec<TileChange>) {
            for c in changes {
                let key = c.png.map(|png| {
                    let key = format!("k{}", self.0.len());
                    self.0.insert(key.clone(), png);
                    key
                });
                layer.set_tile(c.column, c.row, key);
            }
        }
    }

    fn solid(w: u32, h: u32, px: [u8; 4]) -> Raster {
        Raster::from_rgba(w, h, px.repeat((w * h) as usize)).unwrap()
    }

    #[test]
    fn a_patch_across_tiles_reads_back_the_same() {
        let mut layer = PaintLayer::new(600, 300).unwrap();
        let mut images = Images::default();
        let patch = solid(100, 80, [200, 30, 30, 255]);
        let changes = layer.changes(220, 230, &patch, |k| images.get(k));
        // columns 0 and 1, rows 0 and 1
        assert_eq!(changes.len(), 4);
        images.apply(&mut layer, changes);
        let all = layer.pixels(|k| images.get(k)).unwrap();
        assert_eq!(all.used(), Some(Rect::new(220, 230, 100, 70)), "the part past the bottom edge is cut");
        assert_eq!(all.pixel(256, 256), [200, 30, 30, 255]);
        assert_eq!(layer.read(Rect::new(219, 229, 2, 2), |k| images.get(k)).unwrap().pixel(1, 1), [200, 30, 30, 255]);
    }

    #[test]
    fn only_tiles_that_change_are_stored_and_a_cleared_tile_leaves() {
        let mut layer = PaintLayer::new(512, 512).unwrap();
        let mut images = Images::default();
        let red = solid(10, 10, [255, 0, 0, 255]);
        let first = layer.changes(5, 5, &red, |k| images.get(k));
        images.apply(&mut layer, first);
        assert_eq!(layer.keys().count(), 1);
        assert!(layer.changes(5, 5, &red, |k| images.get(k)).is_empty(), "the same pixels again");
        assert!(layer.changes(300, 300, &Raster::new(10, 10).unwrap(), |k| images.get(k)).is_empty(), "clear over clear");
        let erase = layer.changes(0, 0, &Raster::new(256, 256).unwrap(), |k| images.get(k));
        assert_eq!(erase, vec![TileChange { column: 0, row: 0, png: None }]);
        images.apply(&mut layer, erase);
        assert!(layer.is_clear());
    }

    #[test]
    fn a_small_picture_is_read_from_the_tiles_it_needs() {
        // G20.9: a thumbnail samples the tiles; it never puts the whole layer together.
        let mut layer = PaintLayer::new(600, 300).unwrap();
        let mut images = Images::default();
        // the left half red, a half-transparent white square on the right half
        let changes = layer.changes(0, 0, &solid(300, 300, [255, 0, 0, 255]), |k| images.get(k));
        images.apply(&mut layer, changes);
        let changes = layer.changes(400, 100, &solid(100, 100, [255, 255, 255, 128]), |k| images.get(k));
        images.apply(&mut layer, changes);
        let mut asked = Vec::new();
        let (w, h, px) = layer
            .sampled(60, 3, |key| {
                asked.push(key.to_string());
                images.get(key).and_then(Raster::from_png).map(Arc::new)
            })
            .unwrap();
        assert_eq!((w, h), (60, 30), "the long side at 60, the other in proportion");
        assert_eq!(px.len(), 60 * 30 * 4);
        let at = |x: usize, y: usize| <[u8; 4]>::try_from(&px[(y * 60 + x) * 4..][..4]).unwrap();
        assert_eq!(at(10, 15), [255, 0, 0, 255], "inside the red: red");
        assert_eq!(at(45, 15), [128, 128, 128, 128], "the half-covered white, premultiplied");
        assert_eq!(at(55, 5), [0, 0, 0, 0], "clear where nothing is painted");
        assert!(asked.iter().all(|k| layer.keys().any(|s| s == k)), "only the layer's own tiles");
        // a layer of nothing has no picture; a 1 pixel side still gives one
        assert!(PaintLayer::new(10, 10).unwrap().sampled(8, 3, |_| None).is_none());
        assert_eq!(layer.sampled(1, 3, |k| images.get(k).and_then(Raster::from_png).map(Arc::new)).map(|(w, h, _)| (w, h)), Some((1, 1)));
    }

    #[test]
    fn a_patch_off_the_layer_changes_nothing() {
        let layer = PaintLayer::new(64, 64).unwrap();
        let red = solid(8, 8, [255, 0, 0, 255]);
        for (x, y) in [(-8, 0), (64, 0), (0, 64), (i64::MIN, i64::MAX), (i64::MAX, 3)] {
            assert!(layer.changes(x, y, &red, |_| None).is_empty(), "{x},{y}");
        }
        assert_eq!(layer.changes(-4, 60, &red, |_| None).len(), 1);
    }

    #[test]
    fn it_survives_the_plugin_data_round_trip() {
        let mut layer = PaintLayer::new(300, 20).unwrap();
        layer.set_tile(1, 0, Some("abc".into()));
        let mut data = Data::new();
        assert!(!is_paint(&data));
        layer.save(&mut data);
        assert!(is_paint(&data));
        assert_eq!(PaintLayer::load(&data), Some(layer));
    }

    #[test]
    fn a_damaged_description_is_mended_or_refused() {
        let load = |json: &str| PaintLayer::load(&Data::from([(KEY.to_string(), json.to_string())]));
        assert!(load("{").is_none());
        assert!(load(r#"{"width":0,"height":4}"#).is_none());
        assert!(load(r#"{"width":1e9,"height":4}"#).is_none());
        assert!(load(r#"{"width":64,"height":64,"tile":0}"#).is_none());
        let mended = load(r#"{"width":300,"height":64,"tiles":{"0,0":"a","1,0":"../x","9,9":"b","x":"c","01,0":"d"}}"#).unwrap();
        assert_eq!(mended.keys().collect::<Vec<_>>(), vec!["a"]);
    }

    #[test]
    fn a_missing_or_damaged_tile_reads_as_clear() {
        let mut layer = PaintLayer::new(64, 64).unwrap();
        layer.set_tile(0, 0, Some("gone".into()));
        assert!(layer.pixels(|_| None).unwrap().is_clear());
        assert!(layer.pixels(|_| Some(b"junk".as_slice())).unwrap().is_clear());
        // and painting over it starts from clear
        let red = solid(2, 2, [255, 0, 0, 255]);
        assert_eq!(layer.changes(0, 0, &red, |_| None).len(), 1);
    }

    #[test]
    fn tiles_outside_the_layer_are_never_recorded() {
        let mut layer = PaintLayer::new(64, 64).unwrap();
        assert_eq!(layer.set_tile(1, 0, Some("a".into())), None);
        assert_eq!(layer.set_tile(0, 0, Some("bad key!".into())), None);
        assert!(layer.is_clear());
        assert_eq!(layer.set_tile(0, 0, Some("a".into())), None);
        assert_eq!(layer.set_tile(0, 0, Some("a".into())), None, "the same key is no change");
        assert_eq!(layer.set_tile(0, 0, Some("b".into())), Some("a".into()));
        assert_eq!(layer.set_tile(0, 0, None), Some("b".into()));
    }

    /// A 600×300 layer with a red square at 220,230 (100×70 of it on the layer).
    fn painted() -> (PaintLayer, Images) {
        let mut layer = PaintLayer::new(600, 300).unwrap();
        let mut images = Images::default();
        let changes = layer.changes(220, 230, &solid(100, 80, [200, 30, 30, 255]), |k| images.get(k));
        images.apply(&mut layer, changes);
        (layer, images)
    }

    #[test]
    fn a_layer_grown_on_its_left_and_top_keeps_its_paint_in_place_and_stores_nothing() {
        let (layer, images) = painted();
        let before = layer.tiles().clone();
        // 40 more pixels on the left, 10 on top
        let (grown, changes) = layer.resized(-40, -10, 640, 310, |k| images.get(k)).unwrap();
        assert!(changes.is_empty(), "no tile had to be stored again");
        assert_eq!(grown.tiles(), &before);
        let all = grown.pixels(|k| images.get(k)).unwrap();
        assert_eq!(all.used(), Some(Rect::new(260, 240, 100, 70)));
        // and it can be painted where it grew
        let mut grown = grown;
        let mut images = images;
        let more = grown.changes(0, 0, &solid(4, 4, [0, 0, 255, 255]), |k| images.get(k));
        assert_eq!(more.len(), 1);
        assert_eq!((more[0].column, more[0].row), (-1, -1));
        images.apply(&mut grown, more);
        assert_eq!(grown.pixels(|k| images.get(k)).unwrap().pixel(3, 3), [0, 0, 255, 255]);
        assert_eq!(
            PaintLayer::load(&{
                let mut d = Data::new();
                grown.save(&mut d);
                d
            }),
            Some(grown)
        );
    }

    #[test]
    fn what_a_cut_leaves_outside_is_gone_for_good() {
        let (layer, mut images) = painted();
        // cut on the left through the square (30 of its 100 columns go) and on the right at 400
        let (mut cut, changes) = layer.resized(250, 0, 150, 300, |k| images.get(k)).unwrap();
        images.apply(&mut cut, changes);
        assert_eq!(cut.pixels(|k| images.get(k)).unwrap().used(), Some(Rect::new(0, 230, 70, 70)));
        // made as wide as before again: the columns that were cut stay clear
        let (mut back, changes) = cut.resized(-250, 0, 600, 300, |k| images.get(k)).unwrap();
        images.apply(&mut back, changes);
        assert_eq!(back.pixels(|k| images.get(k)).unwrap().used(), Some(Rect::new(250, 230, 70, 70)));
        // a cut past everything painted drops every tile
        let (empty, changes) = layer.resized(0, 0, 100, 100, |k| images.get(k)).unwrap();
        assert!(changes.is_empty() && empty.is_clear());
    }

    #[test]
    fn a_resize_to_a_size_no_layer_can_have_is_refused() {
        let (layer, images) = painted();
        assert!(layer.resized(0, 0, 0, 10, |k| images.get(k)).is_none());
        assert!(layer.resized(0, 0, MAX_SIDE + 1, 10, |k| images.get(k)).is_none());
        assert!(layer.resized(i64::MAX, i64::MIN, 10, 10, |k| images.get(k)).is_none());
    }

    #[test]
    fn the_scale_is_kept_and_kept_sane() {
        let mut layer = PaintLayer::new(200, 100).unwrap();
        assert_eq!(layer.page_size(), (200.0, 100.0));
        layer.set_scale(0.5);
        assert_eq!(layer.page_size(), (100.0, 50.0));
        layer.set_scale(f64::NAN);
        layer.set_scale(1e9);
        assert_eq!(layer.scale(), MAX_SCALE);
        let load = |json: &str| PaintLayer::load(&Data::from([(KEY.to_string(), json.to_string())])).unwrap();
        assert_eq!(load(r#"{"width":8,"height":8,"scale":0.25}"#).scale(), 0.25);
        assert_eq!(load(r#"{"width":8,"height":8,"scale":-3}"#).scale(), 1.0);
        assert_eq!(load(r#"{"width":8,"height":8}"#).scale(), 1.0);
    }

    #[test]
    fn many_tiles_at_once_are_all_stored() {
        // (more than a few go through the side-by-side encoder)
        let mut layer = PaintLayer::new(2048, 1024).unwrap();
        let mut images = Images::default();
        let changes = layer.changes(0, 0, &solid(2048, 1024, [9, 8, 7, 255]), |k| images.get(k));
        assert_eq!(changes.len(), 32);
        assert_eq!(
            changes.iter().map(|c| (c.column, c.row)).collect::<Vec<_>>(),
            (0..4).flat_map(|r| (0..8).map(move |c| (c, r))).collect::<Vec<_>>()
        );
        images.apply(&mut layer, changes);
        let all = layer.pixels(|k| images.get(k)).unwrap();
        assert_eq!(all.used(), Some(Rect::new(0, 0, 2048, 1024)));
        assert_eq!(all.pixel(2047, 1023), [9, 8, 7, 255]);
    }

    #[test]
    fn a_tile_knows_the_pixels_of_the_layer_it_covers() {
        let (layer, images) = painted();
        let (moved, _) = layer.resized(-40, -10, 640, 310, |k| images.get(k)).unwrap();
        assert_eq!(moved.tile_area("0,0"), Some(Rect::new(40, 10, 256, 256)));
        assert_eq!(moved.tile_area("-1,-1"), Some(Rect::new(0, 0, 40, 10)));
        assert_eq!(moved.tile_area("2,1"), Some(Rect::new(552, 266, 88, 44)));
        assert_eq!(moved.tile_area("9,9"), None);
        assert_eq!(moved.tile_area("x"), None);
    }
}
