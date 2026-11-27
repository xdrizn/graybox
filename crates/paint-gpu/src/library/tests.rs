//! The brush library and its importers. Every brush file read here is made by the test itself (a
//! brush of the engine written out, or bytes put together by hand): no file of another product.

use std::path::PathBuf;

use procraft_engine::brush::Brush;
use procraft_engine::brushfile::{self, Pictures};

use super::*;

/// A gray PNG of `side` × `side` pixels, lighter towards the right.
fn png(side: u32) -> Vec<u8> {
    let pixels: Vec<u8> = (0..side * side).map(|i| ((i % side) * 255 / side.max(1)) as u8).collect();
    let mut out = Vec::new();
    let mut encoder = ::png::Encoder::new(&mut out, side, side);
    encoder.set_color(::png::ColorType::Grayscale);
    encoder.set_depth(::png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    out
}

fn pictures<'a>(shape: &'a [u8], thumbnail: &'a [u8]) -> Pictures<'a> {
    Pictures {
        shape_png: shape,
        grain_png: None,
        metallic_png: None,
        roughness_png: None,
        thumbnail_png: thumbnail,
        author_png: None,
        signature_png: None,
        secondary: None,
    }
}

fn named(name: &str, spacing: f32) -> Brush {
    Brush { name: name.to_string(), spacing, ..Brush::round_pen() }
}

/// A `.brush` file of one brush.
fn brush_file(name: &str, spacing: f32) -> Vec<u8> {
    let (shape, thumbnail) = (png(64), png(8));
    brushfile::write(&named(name, spacing), "A test", &pictures(&shape, &thumbnail))
}

/// A `.brushset` file named `set` of brushes with these names.
fn set_file(set: &str, names: &[&str]) -> Vec<u8> {
    let (shape, thumbnail) = (png(64), png(8));
    let brushes: Vec<Brush> = names.iter().map(|n| named(n, 0.2)).collect();
    let with: Vec<(&Brush, &str, Pictures<'_>)> = brushes.iter().map(|b| (b, "A test", pictures(&shape, &thumbnail))).collect();
    brushfile::write_set(set, &with, |i| format!("brush-{i}"))
}

/// A Photoshop brush file of the old kind (version 1 or 2) with one sampled tip per name, each
/// `side` × `side` gray pixels, raw, spaced 25%.
fn abr_file(version: u16, names: &[&str], side: u32) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&version.to_be_bytes());
    out.extend_from_slice(&(names.len() as u16).to_be_bytes());
    for name in names {
        let mut body = Vec::new();
        body.extend_from_slice(&0u32.to_be_bytes());
        body.extend_from_slice(&25u16.to_be_bytes());
        if version == 2 {
            let units: Vec<u16> = name.encode_utf16().chain([0]).collect();
            body.extend_from_slice(&(units.len() as u32).to_be_bytes());
            for u in units {
                body.extend_from_slice(&u.to_be_bytes());
            }
        }
        body.push(0);
        body.extend_from_slice(&[0; 8]);
        for v in [0, 0, side as i32, side as i32] {
            body.extend_from_slice(&v.to_be_bytes());
        }
        body.extend_from_slice(&8u16.to_be_bytes());
        body.push(0);
        body.extend((0..side * side).map(|i| if (i % side + i / side).is_multiple_of(3) { 0u8 } else { 220 }));
        out.extend_from_slice(&2u16.to_be_bytes());
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(&body);
    }
    out
}

/// A folder of this test's own, empty, under the system's temporary one.
fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("graybox-brush-tests-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A library of its own (not the app's shared one), so tests don't meet.
fn own() -> &'static Shared {
    Box::leak(Box::new(Shared {
        library: Mutex::new(Library::stock()),
        version: AtomicU64::new(1),
        busy: AtomicU64::new(0),
        outcomes: Mutex::default(),
        loaded: Mutex::default(),
    }))
}

#[test]
fn the_apps_own_sets_are_there_in_shelf_order_with_a_key_each() {
    let library = Library::stock();
    let names: Vec<&str> = library.sets().iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names.len(), 21, "{names:?}");
    assert_eq!(names.first().copied(), Some("Sketching"));
    assert!(library.sets().iter().all(|s| s.file.is_none() && !s.brushes.is_empty()));
    let keys = library.keys();
    assert!(keys.len() > 100, "{} brushes", keys.len());
    let distinct: std::collections::HashSet<&String> = keys.iter().collect();
    assert_eq!(distinct.len(), keys.len(), "every key names one brush");
    for key in &keys {
        assert!(library.find(key).is_some(), "{key}");
    }
    assert_eq!(library.find("Round Pen").map(|b| b.name.clone()).as_deref(), Some("Round Pen"));
    assert!(library.find("No such brush").is_none());
}

#[test]
fn a_brush_file_is_read_as_one_brush_named_as_it_was_written() {
    let read = read("Chalk.brush", &brush_file("Soft Chalk", 0.37)).unwrap();
    assert_eq!(read.len(), 1);
    let (set, brushes) = &read[0];
    assert_eq!(set, "Chalk", "a single brush's set is called by its file");
    assert_eq!(brushes.len(), 1);
    assert_eq!(brushes[0].name, "Soft Chalk");
    assert!((brushes[0].spacing - 0.37).abs() < 0.01, "spacing {}", brushes[0].spacing);
}

#[test]
fn a_set_file_is_read_as_its_set_with_its_brushes_in_order() {
    let read = read("anything.brushset", &set_file("My Inks", &["Fine", "Bold", "Dry"])).unwrap();
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].0, "My Inks");
    let names: Vec<&str> = read[0].1.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["Fine", "Bold", "Dry"]);
}

#[test]
fn an_old_photoshop_file_is_read_as_a_brush_per_tip() {
    let read = read("Leaves.abr", &abr_file(2, &["Oak", "Birch"], 12)).unwrap();
    assert_eq!(read[0].0, "Leaves");
    let names: Vec<&str> = read[0].1.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["Oak", "Birch"]);
    assert!((read[0].1[0].spacing - 0.25).abs() < 0.2, "spacing {}", read[0].1[0].spacing);
    // version 1 has no names: the tips are numbered
    let read = super::read("Old.abr", &abr_file(1, &["", ""], 12)).unwrap();
    assert_eq!(read[0].1.len(), 2);
    assert!(read[0].1.iter().all(|b| !b.name.trim().is_empty()));
}

#[test]
fn what_is_not_a_brush_file_is_refused_with_a_sentence() {
    for (name, bytes) in [
        ("empty.brush", Vec::new()),
        ("text.abr", b"not a brush at all".to_vec()),
        ("picture.brushset", png(16)),
        ("zeros.abr", vec![0u8; 64]),
        ("zip.brush", b"PK\x03\x04 and then nothing a zip has".to_vec()),
    ] {
        let why = read(name, &bytes).err().unwrap_or_else(|| panic!("{name} was read"));
        assert!(why.contains(name), "{why}");
        assert!(why.contains("brush"), "{why}");
    }
}

#[test]
fn broken_files_never_crash_the_reader() {
    let files = [
        ("a.brush", brush_file("One", 0.1)),
        ("a.brushset", set_file("Set", &["One", "Two"])),
        ("a.abr", abr_file(2, &["One", "Two"], 9)),
        ("b.abr", abr_file(1, &["One"], 9)),
    ];
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for (name, whole) in &files {
        // cut short at every length for the small ones, at steps for the big
        let step = (whole.len() / 200).max(1);
        for len in (0..whole.len()).step_by(step) {
            let _ = read(name, &whole[..len]);
        }
        // bytes changed here and there
        for _ in 0..200 {
            let mut bytes = whole.clone();
            for _ in 0..1 + next() % 4 {
                let at = (next() % bytes.len() as u64) as usize;
                bytes[at] = next() as u8;
            }
            let _ = read(name, &bytes);
        }
    }
    // a tip that says it is huge: refused or read, never a crash or a huge allocation
    let mut huge = abr_file(1, &["One"], 4);
    let rect_at = 2 + 2 + 2 + 4 + 4 + 2 + 1 + 8;
    huge[rect_at + 8..rect_at + 16].copy_from_slice(&[0x7f, 0xff, 0xff, 0xff, 0x7f, 0xff, 0xff, 0xff]);
    let _ = read("huge.abr", &huge);
    // noise
    for len in [1usize, 7, 64, 513, 4096] {
        let bytes: Vec<u8> = (0..len).map(|_| next() as u8).collect();
        let _ = read("noise.abr", &bytes);
        let _ = read("noise.brush", &bytes);
    }
}

#[test]
fn an_imported_brush_is_known_by_its_file_and_its_name() {
    let mut library = Library::stock();
    let stock = library.keys().len();
    let added = library.add_file("My Inks.brushset", read("My Inks.brushset", &set_file("My Inks", &["Fine", "Fine", "Round Pen"])).unwrap());
    assert_eq!(added, 3);
    let set = library.sets().last().unwrap();
    assert_eq!(set.name, "My Inks");
    assert_eq!(set.file.as_deref(), Some("My Inks.brushset"));
    let keys: Vec<&str> = set.brushes.iter().map(|e| e.key.as_str()).collect();
    assert_eq!(keys, ["My Inks/Fine", "My Inks/Fine 2", "My Inks/Round Pen"], "a name twice in a file gets a number");
    assert_eq!(set.brushes[1].name, "Fine");
    // the app's own "Round Pen" is still the app's own
    assert!(library.find("Round Pen").is_some_and(|b| library.find("My Inks/Round Pen").is_some_and(|mine| !Arc::ptr_eq(&b, &mine))));
    assert!(library.has_file("My Inks.brushset"));
    // the same file again replaces what it gave, never doubles it
    library.add_file("My Inks.brushset", read("My Inks.brushset", &set_file("My Inks", &["Fine"])).unwrap());
    assert_eq!(library.keys().len(), stock + 1);
    assert!(library.find("My Inks/Fine 2").is_none());
    // and it goes out whole
    assert!(library.remove_file("My Inks.brushset"));
    assert!(!library.remove_file("My Inks.brushset"));
    assert_eq!(library.keys().len(), stock);
    assert!(library.find("My Inks/Fine").is_none());
    assert!(library.find("Round Pen").is_some());
}

#[test]
fn an_import_is_kept_as_the_file_it_was_and_read_again_at_the_next_start() {
    let dir = scratch("kept");
    let bytes = set_file("My Inks", &["Fine", "Bold"]);
    let first = own();
    let before = first.version();
    let outcome = first.import_now(Some(&dir), "My Inks.brushset", &bytes);
    assert_eq!(outcome, Outcome::Imported { file: "My Inks.brushset".to_string(), sets: vec!["My Inks".to_string()], brushes: 2, plain: 0 });
    assert!(first.version() > before, "a list of the library knows it changed");
    assert_eq!(std::fs::read(dir.join("My Inks.brushset")).unwrap(), bytes, "the file is kept byte for byte");
    assert!(first.with(|l| l.find("My Inks/Bold").is_some()));
    // a second file of the same name is kept beside the first
    let outcome = first.import_now(Some(&dir), "My Inks.brushset", &set_file("Others", &["Wet"]));
    assert_eq!(outcome, Outcome::Imported { file: "My Inks 2.brushset".to_string(), sets: vec!["Others".to_string()], brushes: 1, plain: 0 });
    assert!(first.with(|l| l.find("My Inks 2/Wet").is_some() && l.find("My Inks/Fine").is_some()));
    // something that is no brush file leaves nothing behind
    let refused = first.import_now(Some(&dir), "notes.abr", b"some notes");
    assert!(matches!(&refused, Outcome::Refused(why) if why.contains("notes.abr")), "{refused:?}");
    assert!(!dir.join("notes.abr").exists());

    // the next start: a fresh library reads the folder
    let next = own();
    next.load(&dir);
    for _ in 0..2000 {
        if !next.busy() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!next.busy(), "the folder is read in the background and finishes");
    assert!(next.with(|l| l.find("My Inks/Fine").is_some() && l.find("My Inks/Bold").is_some() && l.find("My Inks 2/Wet").is_some()));
    assert!(next.take_outcomes().is_empty(), "reading the folder at start says nothing");

    // removed: out of the library and out of the folder
    next.remove(Some(&dir), "My Inks.brushset").unwrap();
    assert!(!dir.join("My Inks.brushset").exists());
    assert!(dir.join("My Inks 2.brushset").exists());
    assert!(next.with(|l| l.find("My Inks/Fine").is_none() && l.find("My Inks 2/Wet").is_some()));
    assert!(next.remove(Some(&dir), "My Inks.brushset").is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_files_name_can_never_lead_out_of_the_folder() {
    let dir = scratch("names");
    let outside = dir.parent().unwrap().join(format!("graybox-brush-tests-{}-outside.brush", std::process::id()));
    let _ = std::fs::remove_file(&outside);
    let library = own();
    let name = format!("..\\{}", outside.file_name().unwrap().to_string_lossy());
    let outcome = library.import_now(Some(&dir), &name, &brush_file("One", 0.1));
    let Outcome::Imported { file, .. } = outcome else { panic!("{outcome:?}") };
    assert!(!file.contains(['/', '\\']), "{file}");
    assert!(dir.join(&file).is_file());
    assert!(!outside.exists());
    // a made-up "file" with a path in it takes nothing off the disk
    std::fs::write(&outside, b"mine").unwrap();
    assert!(library.remove(Some(&dir), &format!("../{}", outside.file_name().unwrap().to_string_lossy())).is_err());
    assert!(outside.exists());
    let _ = std::fs::remove_file(&outside);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn without_a_folder_an_import_lasts_the_run() {
    let library = own();
    let outcome = library.import_now(None, "One.brush", &brush_file("One", 0.1));
    assert_eq!(outcome, Outcome::Imported { file: "One.brush".to_string(), sets: vec!["One".to_string()], brushes: 1, plain: 0 });
    assert!(library.with(|l| l.find("One/One").is_some()));
}

#[test]
fn only_brush_files_are_taken_by_their_ending() {
    for yes in ["a.brush", "A.BRUSHSET", "leaves.Abr", "two.dots.abr"] {
        assert!(is_brush_file(yes), "{yes}");
    }
    for no in ["a.png", "brush", "a.brush.txt", "", ".", "abr"] {
        assert!(!is_brush_file(no), "{no}");
    }
}

/// Writes brush files of this crate's own making to the folder `GRAYBOX_BRUSH_SAMPLES` names, to
/// try the importer in the running app: `cargo test -p figcraft-paint-gpu -- --ignored samples`.
#[test]
#[ignore = "writes sample brush files to the folder GRAYBOX_BRUSH_SAMPLES names"]
fn samples_for_trying_the_importer_in_the_app() {
    let Some(dir) = std::env::var_os("GRAYBOX_BRUSH_SAMPLES").map(PathBuf::from) else { return };
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Sample Inks.brushset"), example_set("Sample Inks", &["Fine Liner", "Bold Marker", "Dry Ink"])).unwrap();
    std::fs::write(dir.join("Sample Chalk.brush"), brush_file("Soft Chalk", 0.3)).unwrap();
    std::fs::write(dir.join("Sample Leaves.abr"), abr_file(2, &["Oak", "Birch"], 48)).unwrap();
    // (one that only names its shape and grain, as a file of another app may: a plain tip stands in)
    std::fs::write(dir.join("Sample Named.brush"), naming_file("Named Chalk", "made-up-chalk.png", "made-up-paper.jpg", None)).unwrap();
    std::fs::write(dir.join("Not Brushes.abr"), b"some notes").unwrap();
}

/// A `.brush` file whose shape, grain and materials are images it only names: ones that came with
/// the app that wrote it (the names here are made up), as a file of another painting app has them.
fn naming_file(name: &str, shape: &str, grain: &str, second: Option<&str>) -> Vec<u8> {
    use procraft_engine::brush::StockImage;
    let image = |name: &str| Some(StockImage { name: name.to_string(), inverted: false });
    let mut brush = named(name, 0.2);
    brush.stock.shape = image(shape);
    brush.stock.grain = image(grain);
    brush.stock.metallic = image(grain);
    brush.stock.roughness = image(grain);
    brush.secondary = second.map(|shape| {
        let mut second = named("second", 0.2);
        second.stock.shape = image(shape);
        second.stock.grain = image(grain);
        Box::new(second)
    });
    let (png, thumbnail) = (png(64), png(8));
    let mut pictures = pictures(&png, &thumbnail);
    pictures.secondary = second.map(|_| Box::new(self::pictures(&png, &[])));
    brushfile::write(&brush, "A test", &pictures)
}

/// Whether `brush` draws with nothing made to stand in for another app's image: the round tip or
/// one of the shapes and grains ProCraft designed for itself, no picture drawn to measurements.
fn plain(brush: &Brush) -> bool {
    use procraft_engine::textures::{grain, shape};
    let stands_in = |source: &Option<procraft_engine::brush::Source>| source.as_ref().is_some_and(|s| s.stand_in_for.is_some());
    brush.stock == Default::default()
        && brush.shape.image.is_none_or(|i| i < shape::STOCK_GRAINY_DISC)
        && brush.grain.image.is_none_or(|i| i < grain::RECYCLED)
        && !stands_in(&brush.shape.source)
        && !stands_in(&brush.grain.source)
        && [&brush.metallic, &brush.roughness].iter().all(|m| m.image.is_none_or(|i| i < grain::RECYCLED) && !stands_in(&m.source))
        && brush.secondary.as_deref().is_none_or(plain)
}

#[test]
fn an_image_a_brush_file_only_names_is_stood_in_for_by_the_plain_round_tip_and_no_grain() {
    // (names whose words ProCraft's reader takes for a chalk tip and a paper, and a dotted second)
    let bytes = naming_file("Chalky", "made-up-chalk.png", "made-up-paper.jpg", Some("made-up-dots.png"));
    let (read, plain_tips) = read_noting("Chalky.brush", &bytes).unwrap();
    assert_eq!(plain_tips, 1, "one brush stands on a plain tip");
    let brush = &read[0].1[0];
    assert_eq!(brush.name, "Chalky");
    assert!(plain(brush), "nothing drawn to another app's image: {:?} {:?}", brush.shape.image, brush.grain.image);
    // the round tip as the pen has it, and no grain
    assert!(brush.shape.image.is_none() && brush.shape.source.is_none());
    assert!((brush.hardness - Brush::round_pen().hardness).abs() < 1e-6);
    assert!(brush.grain.image.is_none() && brush.grain.source.is_none());
    assert!(brush.metallic.image.is_none() && brush.roughness.image.is_none());
    let second = brush.secondary.as_deref().expect("its second brush is kept");
    assert!(second.shape.image.is_none() && second.grain.image.is_none());
}

#[test]
fn a_named_image_called_soft_is_stood_in_for_by_our_own_soft_round() {
    use procraft_engine::textures::shape;
    let bytes = naming_file("Mist", "Made-Up-Soft-Airbrush.png", "made-up-blank.png", None);
    let (read, plain_tips) = read_noting("Mist.brush", &bytes).unwrap();
    assert_eq!(plain_tips, 1);
    let brush = &read[0].1[0];
    assert_eq!(brush.shape.image, Some(shape::SOFT_ROUND));
    assert!(brush.shape.source.is_none(), "our soft round as it is, not drawn again to anything");
    assert!(plain(brush));
}

#[test]
fn a_brush_file_with_its_own_images_is_read_with_them_and_counts_no_plain_tip() {
    let (read, plain_tips) = read_noting("Chalk.brush", &brush_file("Soft Chalk", 0.37)).unwrap();
    assert_eq!(plain_tips, 0);
    assert!(read[0].1[0].shape.source.is_some(), "the file's own shape is drawn with");
}

#[test]
fn an_import_says_how_many_of_its_brushes_stand_on_a_plain_tip() {
    let library = own();
    let bytes = naming_file("Chalky", "made-up-chalk.png", "made-up-paper.jpg", None);
    let outcome = library.import_now(None, "Chalky.brush", &bytes);
    assert_eq!(outcome, Outcome::Imported { file: "Chalky.brush".to_string(), sets: vec!["Chalky".to_string()], brushes: 1, plain: 1 });
}

#[test]
fn no_brush_that_comes_with_the_app_draws_with_a_stand_in_for_another_apps_image() {
    let library = Library::stock();
    let mut seen = 0;
    for set in library.sets() {
        for entry in &set.brushes {
            assert!(plain(&entry.brush), "{} / {}", set.name, entry.name);
            seen += 1;
        }
    }
    assert!(seen >= 200, "{seen} brushes");
}
