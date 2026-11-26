//! A paint layer as a document layer keeps it: its size and its tiles.
//!
//! The description is JSON in the layer's plugin data under [`KEY`]. Each tile that has something on
//! it is a PNG among the document's images, named there by its key (its content hash); a clear tile
//! has no entry. So copies, duplicates and components carry the painting by carrying the plugin
//! data, a stroke stores only the tiles it touched, and two layers that look the same share tiles.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::raster::{MAX_SIDE, Raster, Rect};

/// The plugin data key of a paint layer's description; a layer with it is a paint layer.
pub const KEY: &str = "graybox.paint";
/// The side of a tile, in pixels (the last column and row may be narrower).
pub const TILE: u32 = 256;
/// The version this code writes.
const VERSION: u32 = 1;

/// Plugin data, as a layer holds it.
pub type Data = BTreeMap<String, String>;

/// A paint layer: `width` × `height` pixels, kept in tiles.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaintLayer {
    #[serde(default)]
    v: u32,
    pub width: u32,
    pub height: u32,
    /// The tile side this layer was made with.
    #[serde(default = "tile_side")]
    tile: u32,
    /// The image key of each tile that isn't clear, by `"column,row"`.
    #[serde(default)]
    tiles: BTreeMap<String, String>,
}

fn tile_side() -> u32 {
    TILE
}

/// A tile to store after a change: its place and its new picture as a PNG (None: now clear).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TileChange {
    pub column: u32,
    pub row: u32,
    pub png: Option<Vec<u8>>,
}

fn tile_name(column: u32, row: u32) -> String {
    format!("{column},{row}")
}

fn tile_place(name: &str) -> Option<(u32, u32)> {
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

impl PaintLayer {
    /// A clear layer. None for a size no layer can have.
    pub fn new(width: u32, height: u32) -> Option<PaintLayer> {
        let ok = (1..=MAX_SIDE).contains(&width) && (1..=MAX_SIDE).contains(&height);
        ok.then(|| PaintLayer { v: VERSION, width, height, tile: TILE, tiles: BTreeMap::new() })
    }

    /// The layer described in `data`, mended where damaged (tiles outside it or with names no image
    /// can have are dropped). None when there is none or it can't be read.
    pub fn load(data: &Data) -> Option<PaintLayer> {
        serde_json::from_str::<PaintLayer>(data.get(KEY)?).ok()?.sanitized()
    }

    fn sanitized(mut self) -> Option<PaintLayer> {
        let sized = (1..=MAX_SIDE).contains(&self.width) && (1..=MAX_SIDE).contains(&self.height);
        if !sized || !(16..=MAX_SIDE).contains(&self.tile) {
            return None;
        }
        let (columns, rows) = (self.columns(), self.rows());
        self.tiles.retain(|name, key| tile_place(name).is_some_and(|(c, r)| c < columns && r < rows && tile_name(c, r) == *name) && valid_key(key));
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

    fn columns(&self) -> u32 {
        self.width.div_ceil(self.tile.max(1))
    }

    fn rows(&self) -> u32 {
        self.height.div_ceil(self.tile.max(1))
    }

    /// The pixels tile `column`, `row` covers.
    fn tile_rect(&self, column: u32, row: u32) -> Rect {
        Rect::new(column.saturating_mul(self.tile), row.saturating_mul(self.tile), self.tile, self.tile).intersect(self.bounds())
    }

    /// The tiles that meet `rect`.
    fn tiles_in(&self, rect: Rect) -> Vec<(u32, u32)> {
        let rect = rect.intersect(self.bounds());
        if rect.is_empty() {
            return Vec::new();
        }
        let t = self.tile.max(1);
        let (c0, c1) = (rect.x / t, (rect.right() - 1) / t);
        let (r0, r1) = (rect.y / t, (rect.bottom() - 1) / t);
        (r0..=r1).flat_map(|r| (c0..=c1).map(move |c| (c, r))).collect()
    }

    /// The image keys of its tiles.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.tiles.values().map(String::as_str)
    }

    /// Whether nothing is painted on it.
    pub fn is_clear(&self) -> bool {
        self.tiles.is_empty()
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
            let at = self.tile_rect(c, r);
            out.put(i64::from(at.x) - i64::from(rect.x), i64::from(at.y) - i64::from(rect.y), &picture);
        }
        Some(out)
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
        let mut out = Vec::new();
        for (column, row) in self.tiles_in(touched) {
            let at = self.tile_rect(column, row);
            let name = tile_name(column, row);
            // (a picture that is missing, damaged or of another size counts as clear)
            let stored = self
                .tiles
                .get(&name)
                .and_then(|key| image(key))
                .and_then(Raster::from_png)
                .filter(|t| t.width() == at.width && t.height() == at.height);
            let had = stored.is_some();
            let Some(mut tile) = stored.or_else(|| Raster::new(at.width, at.height)) else { continue };
            let changed = tile.put(x - i64::from(at.x), y - i64::from(at.y), patch);
            if !changed && had {
                continue;
            }
            if tile.is_clear() {
                if self.tiles.contains_key(&name) {
                    out.push(TileChange { column, row, png: None });
                }
            } else if let Some(png) = tile.to_png() {
                out.push(TileChange { column, row, png: Some(png) });
            }
        }
        out
    }

    /// Records that tile `column`, `row` is now the image `key` (None: clear). The key it held
    /// before, when that changed.
    pub fn set_tile(&mut self, column: u32, row: u32, key: Option<String>) -> Option<String> {
        if column >= self.columns() || row >= self.rows() {
            return None;
        }
        let name = tile_name(column, row);
        match key.filter(|k| valid_key(k)) {
            Some(key) => self.tiles.insert(name, key.clone()).filter(|old| *old != key),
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
}
