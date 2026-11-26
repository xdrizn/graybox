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
    Stroke { brush: "Round Pen".into(), tool, color: [0.9, 0.1, 0.1], size: 14.0, opacity: 1.0, pen: false, lock: false, seed: 7, samples }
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

/// Alpha lock (G18.6): a stroke on a locked layer colours what is painted and leaves the rest clear.
#[test]
fn a_locked_layers_stroke_paints_only_what_is_painted_already() {
    let Some(mut painter) = painter() else { return };
    let mut layer = Raster::new(160, 96).unwrap();
    layer.put(60, 28, &Raster::from_rgba(40, 40, [0, 0, 255, 255].repeat(1600)).unwrap());
    let across = line((20.0, 48.0), (140.0, 48.0), 1.0);
    let locked = painter.stroke(&layer, &Stroke { lock: true, ..stroke(Tool::Paint, across.clone()) }).unwrap().expect("paint");
    let mut after = layer.clone();
    after.put(i64::from(locked.x), i64::from(locked.y), &locked.raster);
    // on the block: the stroke's colour, as opaque as the block was
    let on = after.pixel(80, 48);
    assert!(on[3] > 250 && on[0] > 200 && on[2] < 60, "{on:?}");
    // beside it: as clear as before, and the block's edge where it was
    assert_eq!((after.pixel(40, 48), after.pixel(120, 48)), ([0; 4], [0; 4]));
    assert_eq!(after.pixel(80, 30), [0, 0, 255, 255]);
    // unlocked, the same stroke paints the clear layer too
    let free = painter.stroke(&layer, &stroke(Tool::Paint, across)).unwrap().expect("paint");
    layer.put(i64::from(free.x), i64::from(free.y), &free.raster);
    assert!(layer.pixel(40, 48)[3] > 240, "{:?}", layer.pixel(40, 48));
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

#[test]
fn a_stroke_shows_while_it_is_painted_and_is_on_the_layer_only_once_it_ends() {
    let Some(mut painter) = painter() else { return };
    let brush = painter.brush("").unwrap();
    let mut surface = painter.open(&Raster::new(256, 128).unwrap()).unwrap();
    let s = stroke(Tool::Paint, line((40.0, 64.0), (200.0, 64.0), 1.0));
    let mut live = surface.begin(&brush, &s);
    let (first, rest) = s.samples.split_at(20);
    let mut seen = surface.add(&mut live, first).expect("the first half paints");
    while surface.unsettled() {
        seen = surface.settle().unwrap_or(seen);
    }
    // the box to show is round the part painted so far, not the whole layer
    assert!(seen.x <= 40 && seen.right() >= 116 && seen.right() < 140 && seen.y >= 30 && seen.bottom() <= 100, "{seen:?}");
    let (at, shown) = surface.shown(seen).unwrap();
    assert_eq!((at, shown.len()), (seen, seen.width as usize * seen.height as usize * 4));
    let px = |x: u32, y: u32| {
        let i = ((y - at.y) * at.width + (x - at.x)) as usize * 4;
        [shown[i], shown[i + 1], shown[i + 2], shown[i + 3]]
    };
    let mid = px(80, 64);
    assert!(mid[3] > 240 && mid[0] > 200 && mid[1] < 60, "the stroke is in what is shown: {mid:?}");
    assert_eq!(px(80, at.y + 1), [0; 4]);
    // and it reaches the pointer (the 20th sample is at x = 116) without running past it (the box
    // above ends near it): the brush smooths its path some way behind the pen, the tip drawn on
    // from there is what keeps the stroke under it
    let tip = px(114, 64);
    assert!(tip[3] > 200 && tip[0] > 150, "the stroke comes up to the pointer: {tip:?}");
    // the layer itself doesn't have it yet
    assert!(surface.read(seen).unwrap().is_clear());
    surface.add(&mut live, rest);
    let rect = surface.end(live).unwrap();
    assert!(rect.x <= 40 && rect.right() >= 200, "{rect:?}");
    // ended: what is shown is the layer, pixel for pixel
    let stored = surface.read(rect).unwrap();
    assert!(stored.pixel(80 - rect.x, 64 - rect.y)[3] > 240);
    assert_eq!(surface.shown(rect).unwrap().1, stored.premultiplied());
}

#[test]
fn a_cancelled_stroke_leaves_the_layer_as_it_was() {
    let Some(mut painter) = painter() else { return };
    let brush = painter.brush("").unwrap();
    let mut before = Raster::new(128, 64).unwrap();
    before.put(4, 4, &Raster::from_rgba(8, 8, [0, 0, 255, 255].repeat(64)).unwrap());
    let mut surface = painter.open(&before).unwrap();
    let s = stroke(Tool::Paint, line((20.0, 32.0), (100.0, 32.0), 1.0));
    let mut live = surface.begin(&brush, &s);
    surface.add(&mut live, &s.samples);
    let rect = surface.cancel(live).expect("it had painted");
    assert!(surface.shown(rect).unwrap().1.iter().all(|b| *b == 0), "nothing of it is left on screen");
    let all = Rect::new(0, 0, 128, 64);
    assert_eq!(surface.read(all).unwrap(), before);
    // and the next stroke paints as usual
    let mut live = surface.begin(&brush, &s);
    surface.add(&mut live, &s.samples);
    assert!(surface.end(live).is_some());
    assert!(surface.read(all).unwrap().pixel(60, 32)[3] > 240);
}

#[test]
fn pixels_uploaded_take_the_place_of_what_was_there() {
    let Some(mut painter) = painter() else { return };
    let mut surface = painter.open(&Raster::new(64, 64).unwrap()).unwrap();
    // (as the renderer keeps them: half-clear green)
    let green = Raster::from_premultiplied(16, 16, [0, 100, 0, 128].repeat(256)).unwrap();
    surface.upload(Rect::new(8, 8, 16, 16), &green).unwrap();
    assert_eq!(surface.read(Rect::new(8, 8, 16, 16)).unwrap(), green);
    assert_eq!(surface.shown(Rect::new(8, 8, 16, 16)).unwrap().1, green.premultiplied());
    // clear pixels over it take it away
    surface.upload(Rect::new(8, 8, 8, 16), &Raster::new(8, 16).unwrap()).unwrap();
    assert!(surface.read(Rect::new(8, 8, 8, 16)).unwrap().is_clear());
    assert_eq!(surface.read(Rect::new(16, 8, 8, 16)).unwrap().pixel(0, 0), green.pixel(0, 0));
    // a box of another size than the pixels changes nothing
    surface.upload(Rect::new(0, 0, 4, 4), &green).unwrap();
    assert!(surface.read(Rect::new(0, 0, 4, 4)).unwrap().is_clear());
}

#[test]
fn the_device_is_made_once_on_its_own_thread_and_shared() {
    use figcraft_paint_gpu::{Device, Progress};
    let device = Device::new();
    assert!(matches!(device.progress(), Progress::Cold));
    device.start();
    device.start();
    assert!(!matches!(device.progress(), Progress::Cold));
    match device.wait() {
        Ok(gpu) => {
            assert!(matches!(device.progress(), Progress::Ready(_)));
            // a painter on it paints at once, on the same device
            let mut painter = Painter::on(device.clone());
            assert_eq!(gpu.device, painter.gpu().unwrap().device);
            let blank = Raster::new(64, 64).unwrap();
            assert!(painter.stroke(&blank, &stroke(Tool::Paint, line((10.0, 32.0), (50.0, 32.0), 1.0))).unwrap().is_some());
        }
        Err(why) => {
            eprintln!("skipped: {why}");
            assert!(matches!(device.progress(), Progress::Failed(_)));
        }
    }
}

/// The live route's speed on a large layer with a mid-size soft brush, as the editor uses it: each
/// frame adds a few samples, draws, and reads back only the box they changed (run with
/// `cargo test -p figcraft-paint-gpu --release -- --ignored --nocapture live_route`).
#[test]
#[ignore = "a measurement, not a check"]
fn live_route_timings_on_a_2048_layer() {
    let Some(mut painter) = painter() else { return };
    let blank = Raster::new(2048, 2048).unwrap();
    let soft = painter.brushes().into_iter().find(|n| n.to_lowercase().contains("soft")).unwrap_or_default();
    for (name, size) in [(soft.as_str(), 60.0), (soft.as_str(), 200.0), ("", 40.0)] {
        let brush = painter.brush(name).unwrap();
        let mut surface = painter.open(&blank).unwrap();
        for round in 0..3 {
            // 2 s of drawing at 250 samples a second, 4 samples a frame
            let samples: Vec<Sample> = (0..500)
                .map(|i| {
                    let t = i as f32 / 500.0;
                    Sample {
                        x: 200.0 + 1600.0 * t,
                        y: 1024.0 + 500.0 * (t * 9.0 + round as f32).sin(),
                        pressure: 0.4 + 0.5 * (t * 5.0).sin().abs(),
                        tilt: 0.0,
                        azimuth: 0.0,
                        time_ms: f64::from(i) * 4.0,
                    }
                })
                .collect();
            let s = Stroke { size, brush: name.into(), ..stroke(Tool::Paint, Vec::new()) };
            let mut live = surface.begin(&brush, &s);
            let (mut frames, mut bytes) = (Vec::new(), 0usize);
            for chunk in samples.chunks(4) {
                let f = std::time::Instant::now();
                if let Some(rect) = surface.add(&mut live, chunk) {
                    bytes += surface.shown(rect).unwrap().1.len();
                }
                frames.push(f.elapsed().as_micros());
            }
            let ended = std::time::Instant::now();
            let rect = surface.end(live).unwrap();
            let end_us = ended.elapsed().as_micros();
            let r = std::time::Instant::now();
            let patch = surface.read(rect).unwrap();
            let read_us = r.elapsed().as_micros();
            frames.sort_unstable();
            eprintln!(
                "{:>14} {size:>5} px, stroke {round}: a frame (4 samples, draw, read the changed box) median {} µs, 95% {} µs, worst {} µs; {} KB read a frame; end {} ms; reading its {}×{} box {} ms",
                if name.is_empty() { "Round Pen" } else { name },
                frames[frames.len() / 2],
                frames[frames.len() * 95 / 100],
                frames[frames.len() - 1],
                bytes / frames.len() / 1024,
                end_us / 1000,
                patch.width(),
                patch.height(),
                read_us / 1000
            );
        }
    }
}

#[test]
fn a_smudge_drags_the_paint_that_is_there_and_lays_none_of_its_own() {
    let Some(mut painter) = painter() else { return };
    // a blue block on the left half, nothing on the right
    let mut layer = Raster::new(200, 80).unwrap();
    layer.put(20, 10, &Raster::from_rgba(80, 60, [20, 40, 230, 255].repeat(80 * 60)).unwrap());
    let mut s = stroke(Tool::Smudge, line((60.0, 40.0), (160.0, 40.0), 1.0));
    s.size = 24.0;
    let patch = painter.stroke(&layer, &s).unwrap().expect("it moved paint");
    let mut after = layer.clone();
    after.put(i64::from(patch.x), i64::from(patch.y), &patch.raster);
    // past the block's edge (x = 100) there is paint now, and it is the block's blue, not the stroke's red
    let pulled = after.pixel(112, 40);
    assert!(pulled[3] > 40, "paint was dragged out of the block: {pulled:?}");
    assert!(pulled[2] > pulled[0], "it is the paint that was there: {pulled:?}");
    // far from the stroke nothing changed
    assert_eq!(after.pixel(190, 5), [0; 4]);
    assert_eq!(after.pixel(30, 15), [20, 40, 230, 255]);
    // on a clear layer a smudge has nothing to drag
    let nothing = painter.stroke(&Raster::new(200, 80).unwrap(), &s).unwrap();
    assert!(nothing.is_none_or(|p| p.raster.is_clear()), "nothing comes from nothing");
}

#[test]
fn a_fill_pours_inside_a_painted_ring_and_shows_at_once() {
    let Some(mut painter) = painter() else { return };
    let brush = painter.brush("").unwrap();
    let mut surface = painter.open(&Raster::new(160, 160).unwrap()).unwrap();
    // a closed square drawn with the brush, red
    let corners = [(40.0, 40.0), (120.0, 40.0), (120.0, 120.0), (40.0, 120.0), (40.0, 40.0)];
    for side in corners.windows(2) {
        let s = stroke(Tool::Paint, line(side[0], side[1], 1.0));
        let mut live = surface.begin(&brush, &s);
        surface.add(&mut live, &s.samples);
        surface.end(live).expect("it painted");
    }
    let all = Rect::new(0, 0, 160, 160);
    let before = surface.read(all).unwrap();
    assert!(before.pixel(80, 80)[3] == 0 && before.pixel(80, 40)[3] > 240);
    let rect = surface.fill((80, 80), [0.0, 0.0, 1.0], 0.1, false).unwrap().expect("it filled");
    // inside the square's box, and not the whole layer
    assert!(rect.x >= 20 && rect.y >= 20 && rect.right() <= 140 && rect.bottom() <= 140, "{rect:?}");
    let after = surface.read(all).unwrap();
    assert_eq!(after.pixel(80, 80), [0, 0, 255, 255]);
    assert_eq!(after.pixel(60, 100), [0, 0, 255, 255]);
    assert_eq!(after.pixel(10, 10), [0; 4], "nothing outside the square");
    assert_eq!(after.pixel(150, 80), [0; 4]);
    assert_eq!(after.pixel(80, 40), before.pixel(80, 40), "the line's middle is as it was");
    // no pale rim: where the line's soft inner edge was see-through, the blue is behind it
    for y in 41..80 {
        assert_eq!(after.pixel(80, y)[3], 255, "row {y} is opaque from the line to the fill");
    }
    // what is shown is what was read
    let (at, shown) = surface.shown(rect).unwrap();
    assert_eq!(shown, after.crop(at).unwrap().premultiplied());
    // the same fill again changes nothing; a point off the layer is no fill
    assert_eq!(surface.fill((80, 80), [0.0, 0.0, 1.0], 0.1, false).unwrap(), None);
    assert_eq!(surface.fill((500, 80), [0.0, 0.0, 1.0], 0.1, false).unwrap(), None);
}
