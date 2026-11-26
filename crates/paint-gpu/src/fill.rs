//! Filling by colour: ProCraft's flood and pour (`procraft_engine::fill`) over a layer's pixels.
//! No GPU is needed for it.

use figcraft_paint::{Patch, Raster, Rect};
use procraft_engine::fill::{self, Flood};

/// Pours `color` (RGB, 0 to 1) into the part of `layer` joined to the pixel at `at` whose colour is
/// within `tolerance` (0 to 1) of that pixel's. A line's soft edge stays soft: poured into what is
/// see-through, the colour goes on under the edge it stopped at, leaving no pale rim. With `lock`
/// every pixel keeps its transparency: what is painted takes the colour, what is clear stays
/// clear. The box it changed and its pixels; none when `at` is off the layer or nothing changed.
pub fn pour(layer: &Raster, at: (u32, u32), color: [f32; 3], tolerance: f32, lock: bool) -> Option<Patch> {
    let (w, h) = (layer.width(), layer.height());
    let tolerance = if tolerance.is_finite() { tolerance.clamp(0.0, 1.0) } else { 0.0 };
    let color = color.map(|c| if c.is_finite() { c.clamp(0.0, 1.0) } else { 0.0 });
    let mut pixels = layer.premultiplied();
    let flood = Flood::new(w, h, &pixels, at)?;
    let (mut mask, within) = flood.mask_bounded(tolerance);
    if flood.colour[3] == 0 {
        // (a clear area of a locked layer stays clear)
        if lock {
            return None;
        }
        match within {
            Some(bounds) => fill::under_edges_within(&mut mask, &pixels, bounds),
            None => fill::under_edges(&mut mask, &pixels),
        }
    }
    let [x, y, bw, bh] = mask.bounds()?;
    let rect = Rect::new(x, y, bw, bh).intersect(layer.bounds());
    fill::pour(&mut pixels, &mask, flood.colour, color, lock);
    // only the pixels the fill took are replaced: the rest of the box stays exactly as it was
    let poured = Raster::from_premultiplied(w, h, pixels)?.crop(rect)?;
    let mut out = layer.crop(rect)?.rgba().to_vec();
    let stride = w as usize;
    let mut changed = false;
    for (row, (new, old)) in poured.rgba().chunks_exact(rect.width as usize * 4).zip(out.chunks_exact_mut(rect.width as usize * 4)).enumerate() {
        let from = (rect.y as usize + row) * stride + rect.x as usize;
        let taken = mask.data.get(from..from + rect.width as usize)?;
        for ((new, old), &m) in new.chunks_exact(4).zip(old.chunks_exact_mut(4)).zip(taken) {
            if m != 0 && new != old {
                old.copy_from_slice(new);
                changed = true;
            }
        }
    }
    let raster = Raster::from_rgba(rect.width, rect.height, out)?;
    changed.then_some(Patch { x: rect.x, y: rect.y, raster })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [f32; 3] = [0.0, 0.0, 1.0];

    /// A 40×30 clear layer with a red frame, one pixel wide, from 10, 5 to 29, 24.
    fn framed() -> Raster {
        let mut layer = Raster::new(40, 30).unwrap();
        let dot = Raster::from_rgba(1, 1, RED.to_vec()).unwrap();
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

    fn filled(layer: &Raster, patch: &Patch) -> Raster {
        let mut out = layer.clone();
        out.put(i64::from(patch.x), i64::from(patch.y), &patch.raster);
        out
    }

    #[test]
    fn a_fill_stops_at_the_line_round_it() {
        let layer = framed();
        let patch = pour(&layer, (20, 15), BLUE, 0.1, false).unwrap();
        let out = filled(&layer, &patch);
        assert_eq!(out.pixel(20, 15), [0, 0, 255, 255]);
        assert_eq!(out.pixel(11, 6), [0, 0, 255, 255], "up to the corner inside the frame");
        assert_eq!(out.pixel(10, 15), RED, "the frame is as it was");
        assert_eq!(out.pixel(5, 15), [0; 4], "nothing outside the frame");
        assert_eq!(out.pixel(35, 28), [0; 4]);
        // the box it changed lies inside the frame's
        assert!(patch.x >= 10 && patch.y >= 5 && patch.x + patch.raster.width() <= 30 && patch.y + patch.raster.height() <= 25);
    }

    #[test]
    fn a_fill_on_a_colour_takes_that_colour_only() {
        let layer = framed();
        let patch = pour(&layer, (10, 5), BLUE, 0.1, false).unwrap();
        let out = filled(&layer, &patch);
        assert_eq!(out.pixel(10, 5), [0, 0, 255, 255]);
        assert_eq!(out.pixel(29, 24), [0, 0, 255, 255], "the whole frame, which is one joined line");
        assert_eq!(out.pixel(20, 15), [0; 4], "what the frame holds stays clear");
    }

    #[test]
    fn a_fill_outside_reaches_the_layers_edges_and_leaves_the_inside() {
        let layer = framed();
        let out = filled(&layer, &pour(&layer, (0, 0), BLUE, 0.1, false).unwrap());
        for at in [(0, 0), (39, 29), (39, 0), (0, 29), (9, 15)] {
            assert_eq!(out.pixel(at.0, at.1), [0, 0, 255, 255], "{at:?}");
        }
        assert_eq!(out.pixel(20, 15), [0; 4]);
    }

    #[test]
    fn filling_with_the_colour_that_is_there_changes_nothing() {
        let layer = framed();
        assert!(pour(&layer, (10, 5), [1.0, 0.0, 0.0], 0.1, false).is_none());
    }

    #[test]
    fn a_locked_layer_keeps_its_transparency_under_a_fill() {
        let mut layer = framed();
        // a half see-through pixel of the frame
        layer.put(10, 5, &Raster::from_rgba(1, 1, vec![255, 0, 0, 128]).unwrap());
        assert!(pour(&layer, (20, 15), BLUE, 0.1, true).is_none(), "a clear area stays clear");
        let out = filled(&layer, &pour(&layer, (29, 24), BLUE, 0.1, true).unwrap());
        assert_eq!(out.pixel(29, 24), [0, 0, 255, 255], "what is painted takes the colour");
        assert_eq!(out.pixel(20, 15), [0; 4]);
        for y in 0..30 {
            for x in 0..40 {
                assert_eq!(out.pixel(x, y)[3], layer.pixel(x, y)[3], "the coverage at {x}, {y}");
            }
        }
    }

    #[test]
    fn a_point_off_the_layer_and_junk_numbers_are_no_fill() {
        let layer = framed();
        assert!(pour(&layer, (40, 3), BLUE, 0.1, false).is_none());
        assert!(pour(&layer, (u32::MAX, u32::MAX), BLUE, 0.1, false).is_none());
        // junk tolerance and colour are read as zero
        let patch = pour(&layer, (20, 15), [f32::NAN, f32::INFINITY, 2.0], f32::NAN, false).unwrap();
        assert_eq!(filled(&layer, &patch).pixel(20, 15), [0, 0, 255, 255]);
    }
}
