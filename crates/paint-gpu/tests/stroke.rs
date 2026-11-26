//! Real brush strokes on a real GPU (skipped where the machine has none). What is checked doesn't
//! depend on the GPU's model: where paint lands, its colour, and that erasing takes it away.
#![cfg(not(target_arch = "wasm32"))]

use figcraft_paint::{Raster, Rasterizer, Rect, Sample, Stroke, Tool};
use figcraft_paint_gpu::Painter;

fn painter() -> Option<Painter> {
    let mut p = Painter::new();
    match p.gpu() {
        Ok(_) => Some(p),
        Err(e) => {
            eprintln!("skipped: {e}");
            None
        }
    }
}

fn line(from: (f32, f32), to: (f32, f32), pressure: f32) -> Vec<Sample> {
    (0..=40)
        .map(|i| {
            let t = i as f32 / 40.0;
            Sample {
                x: from.0 + (to.0 - from.0) * t,
                y: from.1 + (to.1 - from.1) * t,
                pressure,
                tilt: 0.0,
                azimuth: 0.0,
                time_ms: f64::from(i) * 8.0,
            }
        })
        .collect()
}

fn stroke(tool: Tool, samples: Vec<Sample>) -> Stroke {
    Stroke { brush: "Round Pen".into(), tool, color: [0.9, 0.1, 0.1], size: 14.0, opacity: 1.0, pen: false, seed: 7, samples }
}

#[test]
fn a_stroke_paints_along_its_path_and_nowhere_else() {
    let Some(mut painter) = painter() else { return };
    let blank = Raster::new(160, 96).unwrap();
    let patch = painter.stroke(&blank, &stroke(Tool::Paint, line((30.0, 48.0), (130.0, 48.0), 1.0))).unwrap().expect("paint");
    // the box it changed holds the path and stays near it
    let rect = Rect::new(patch.x, patch.y, patch.raster.width(), patch.raster.height());
    assert!(rect.x <= 30 && rect.right() >= 130 && rect.y <= 44 && rect.bottom() >= 52, "{rect:?}");
    assert!(rect.y >= 20 && rect.bottom() <= 76, "{rect:?}");
    let mut after = blank.clone();
    after.put(i64::from(patch.x), i64::from(patch.y), &patch.raster);
    // on the path: the colour asked for, opaque
    let mid = after.pixel(80, 48);
    assert!(mid[3] > 240 && mid[0] > 200 && mid[1] < 60 && mid[2] < 60, "{mid:?}");
    // away from it: nothing
    assert_eq!(after.pixel(80, 10), [0; 4]);
    assert_eq!(after.pixel(5, 48), [0; 4]);
    // about as wide as the brush
    let across = (0..96).filter(|&y| after.pixel(80, y)[3] > 127).count();
    assert!((8..=18).contains(&across), "{across} px across");
}

#[test]
fn the_same_stroke_paints_the_same_pixels() {
    let Some(mut painter) = painter() else { return };
    let blank = Raster::new(128, 64).unwrap();
    let s = stroke(Tool::Paint, line((20.0, 20.0), (100.0, 44.0), 0.7));
    let a = painter.stroke(&blank, &s).unwrap();
    let b = painter.stroke(&blank, &s).unwrap();
    assert!(a.is_some());
    assert_eq!(a, b);
}

#[test]
fn erasing_takes_paint_away_and_leaves_the_rest() {
    let Some(mut painter) = painter() else { return };
    let mut layer = Raster::new(160, 96).unwrap();
    let painted = painter.stroke(&layer, &stroke(Tool::Paint, line((30.0, 48.0), (130.0, 48.0), 1.0))).unwrap().unwrap();
    layer.put(i64::from(painted.x), i64::from(painted.y), &painted.raster);
    // across the middle of it
    let erased = painter.stroke(&layer, &stroke(Tool::Erase, line((80.0, 20.0), (80.0, 76.0), 1.0))).unwrap().unwrap();
    layer.put(i64::from(erased.x), i64::from(erased.y), &erased.raster);
    assert!(layer.pixel(80, 48)[3] < 10, "{:?}", layer.pixel(80, 48));
    assert!(layer.pixel(45, 48)[3] > 240 && layer.pixel(115, 48)[3] > 240);
}

#[test]
fn what_was_on_the_layer_stays_under_a_new_stroke() {
    let Some(mut painter) = painter() else { return };
    let mut layer = Raster::new(64, 64).unwrap();
    layer.put(2, 2, &Raster::from_rgba(2, 2, [0, 0, 255, 255].repeat(4)).unwrap());
    let patch = painter.stroke(&layer, &stroke(Tool::Paint, line((30.0, 30.0), (50.0, 30.0), 1.0))).unwrap().unwrap();
    layer.put(i64::from(patch.x), i64::from(patch.y), &patch.raster);
    assert_eq!(layer.pixel(2, 2), [0, 0, 255, 255]);
    assert!(layer.pixel(40, 30)[3] > 240);
}

#[test]
fn an_unknown_brush_and_a_stroke_off_the_layer_say_so_or_paint_nothing() {
    let Some(mut painter) = painter() else { return };
    let blank = Raster::new(64, 64).unwrap();
    let mut s = stroke(Tool::Paint, line((10.0, 10.0), (20.0, 10.0), 1.0));
    s.brush = "No Such Brush".into();
    assert!(painter.stroke(&blank, &s).unwrap_err().contains("No Such Brush"));
    let off = stroke(Tool::Paint, line((-500.0, -500.0), (-400.0, -500.0), 1.0));
    assert_eq!(painter.stroke(&blank, &off).unwrap(), None);
    let junk =
        Stroke { size: f32::NAN, opacity: f32::INFINITY, color: [f32::NAN; 3], ..stroke(Tool::Paint, line((10.0, 10.0), (20.0, 10.0), f32::NAN)) };
    assert!(painter.stroke(&blank, &junk).is_ok());
}

/// How long the parts of a stroke take on a large layer, for the architecture notes (run with
/// `cargo test -p figcraft-paint-gpu --release -- --ignored --nocapture`).
#[test]
#[ignore = "a measurement, not a check"]
fn timings_on_a_2048_layer() {
    let started = std::time::Instant::now();
    let Some(mut painter) = painter() else { return };
    eprintln!("device and pipelines: {} ms", started.elapsed().as_millis());
    let blank = Raster::new(2048, 2048).unwrap();
    let brush = painter.brush("").unwrap();
    let t = std::time::Instant::now();
    let mut surface = painter.open(&blank).unwrap();
    eprintln!("open a clear 2048 layer: {} ms", t.elapsed().as_millis());
    for round in 0..3 {
        let s = Stroke { size: 40.0, ..stroke(Tool::Paint, line((200.0, 300.0 + 200.0 * round as f32), (1800.0, 900.0), 0.8)) };
        let t = std::time::Instant::now();
        let mut live = surface.begin(&brush, &s);
        let mut frames = Vec::new();
        for chunk in s.samples.chunks(2) {
            let f = std::time::Instant::now();
            surface.add(&mut live, chunk);
            let _ = surface.read(Rect::new(0, 0, 400, 400)).unwrap();
            frames.push(f.elapsed().as_micros());
        }
        let ended = std::time::Instant::now();
        let rect = surface.end(live).unwrap();
        let end_ms = ended.elapsed().as_millis();
        let r = std::time::Instant::now();
        let patch = surface.read(rect).unwrap();
        frames.sort_unstable();
        eprintln!(
            "stroke {round}: {} ms in all; a frame (2 samples + a 400×400 read) median {} µs, worst {} µs; end {end_ms} ms; reading its {}×{} box {} ms",
            t.elapsed().as_millis(),
            frames[frames.len() / 2],
            frames[frames.len() - 1],
            patch.width(),
            patch.height(),
            r.elapsed().as_millis()
        );
    }
    let t = std::time::Instant::now();
    let all = surface.read(Rect::new(0, 0, 2048, 2048)).unwrap();
    eprintln!("reading the whole 2048 layer: {} ms", t.elapsed().as_millis());
    let t = std::time::Instant::now();
    let png = all.to_png().unwrap();
    eprintln!("the whole layer as one PNG: {} ms, {} KB", t.elapsed().as_millis(), png.len() / 1024);
}
