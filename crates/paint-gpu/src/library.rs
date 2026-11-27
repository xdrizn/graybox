//! The brush library: the sets that come with the app (ProCraft's own, designed for its engine)
//! and the sets read from the brush files a person imports (`.brush`, `.brushset`, `.abr`).
//!
//! An imported file is kept as it was given, in a folder of the person's settings; the library
//! reads the folder again at each start, so nothing of it is ever in the app itself, and an update
//! of the app leaves it alone. A brush is known by its **key**: its name for the brushes that come
//! with the app, `file/name` for an imported one.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use procraft_engine::brush::Brush;

use crate::procraft::files::{abr_brush, brush_from};

/// The largest brush file read (a set with hundreds of big shapes stays far under it).
pub const MAX_FILE_BYTES: u64 = 512 << 20;
/// The most brushes taken from one file.
pub const MAX_BRUSHES_PER_FILE: usize = 4096;
/// The most files kept in the folder of imported brushes.
pub const MAX_FILES: usize = 512;
/// The file endings a brush file may have.
pub const EXTENSIONS: [&str; 3] = ["brush", "brushset", "abr"];

/// One brush of the library.
#[derive(Clone)]
pub struct Entry {
    /// What a stroke names it by.
    pub key: String,
    pub name: String,
    pub brush: Arc<Brush>,
}

/// A set of brushes.
#[derive(Clone)]
pub struct Set {
    pub name: String,
    /// The imported file it was read from, as kept in the folder (none: it comes with the app).
    pub file: Option<String>,
    pub brushes: Vec<Entry>,
}

/// The sets, the app's own first.
#[derive(Clone, Default)]
pub struct Library {
    sets: Vec<Set>,
    /// Where each key's brush is: its set and its place in it.
    index: HashMap<String, (usize, usize)>,
}

impl Library {
    /// The sets that come with the app: ProCraft's own, in the order its library shows them.
    pub fn stock() -> Library {
        let mut all: Vec<Option<procraft_engine::library::BrushSet>> = procraft_engine::library::library().into_iter().map(Some).collect();
        let mut library = Library::default();
        let mut taken: HashMap<String, usize> = HashMap::new();
        for at in procraft_engine::library::SHELF {
            let Some(set) = all.get_mut(at).and_then(Option::take) else { continue };
            let brushes = set
                .brushes
                .into_iter()
                .map(|brush| {
                    let key = unique(&mut taken, brush.name.clone());
                    Entry { key, name: brush.name.clone(), brush: Arc::new(brush) }
                })
                .collect();
            library.push(Set { name: set.name.to_string(), file: None, brushes });
        }
        library
    }

    fn push(&mut self, set: Set) {
        let at = self.sets.len();
        for (i, entry) in set.brushes.iter().enumerate() {
            self.index.insert(entry.key.clone(), (at, i));
        }
        self.sets.push(set);
    }

    fn reindex(&mut self) {
        self.index.clear();
        for (at, set) in self.sets.iter().enumerate() {
            for (i, entry) in set.brushes.iter().enumerate() {
                self.index.insert(entry.key.clone(), (at, i));
            }
        }
    }

    pub fn sets(&self) -> &[Set] {
        &self.sets
    }

    /// The brush a stroke names `key`.
    pub fn find(&self, key: &str) -> Option<Arc<Brush>> {
        let (set, at) = *self.index.get(key)?;
        self.sets.get(set)?.brushes.get(at).map(|e| e.brush.clone())
    }

    /// Every key, in library order.
    pub fn keys(&self) -> Vec<String> {
        self.sets.iter().flat_map(|s| s.brushes.iter().map(|e| e.key.clone())).collect()
    }

    /// Whether the folder's file `file` is in the library.
    pub fn has_file(&self, file: &str) -> bool {
        self.sets.iter().any(|s| s.file.as_deref() == Some(file))
    }

    /// Adds what was read from the imported file kept as `file`; how many brushes came.
    pub fn add_file(&mut self, file: &str, read: Vec<(String, Vec<Brush>)>) -> usize {
        self.remove_file(file);
        let stem = stem_of(file);
        let mut taken: HashMap<String, usize> = HashMap::new();
        let mut count = 0;
        for (name, brushes) in read {
            let brushes: Vec<Entry> = brushes
                .into_iter()
                .map(|brush| {
                    let name = shown_name(&brush.name);
                    let key = unique(&mut taken, format!("{stem}/{name}"));
                    Entry { key, name, brush: Arc::new(brush) }
                })
                .collect();
            count += brushes.len();
            let name = shown_name(&name);
            self.push(Set { name: if name == "Brush" { stem.to_string() } else { name }, file: Some(file.to_string()), brushes });
        }
        count
    }

    /// Takes the sets read from the folder's file `file` out; whether there were any.
    pub fn remove_file(&mut self, file: &str) -> bool {
        let before = self.sets.len();
        self.sets.retain(|s| s.file.as_deref() != Some(file));
        self.reindex();
        self.sets.len() != before
    }
}

/// `key`, or `key 2`, `key 3`… when it was taken already.
fn unique(taken: &mut HashMap<String, usize>, key: String) -> String {
    let n = taken.entry(key.clone()).or_insert(0);
    *n += 1;
    if *n == 1 { key } else { format!("{key} {n}") }
}

/// A name as the library shows it: one line, not endless, never empty.
fn shown_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).take(80).collect();
    let name = name.trim();
    if name.is_empty() { "Brush".to_string() } else { name.to_string() }
}

/// A file's name without its ending.
fn stem_of(file: &str) -> &str {
    file.rsplit_once('.').map_or(file, |(stem, _)| stem)
}

/// What a brush file holds: its sets, each with its name and its brushes.
pub type Sets = Vec<(String, Vec<Brush>)>;

/// The brushes in a brush file's bytes, set by set: a brush file's own (`.brush`: one brush;
/// `.brushset`: a set) or a Photoshop file's (`.abr`), told apart by what the bytes hold. `name`
/// is the file's name, which names the set when the file doesn't.
pub fn read(name: &str, bytes: &[u8]) -> Result<Sets, String> {
    read_noting(name, bytes).map(|(read, _)| read)
}

/// [`read`], and how many of the brushes stand on a plain tip of ours because their file only
/// names an image: one that came with the app that made the file (see [`without_named_images`]).
pub fn read_noting(name: &str, bytes: &[u8]) -> Result<(Sets, usize), String> {
    use procraft_engine::{abr, brushfile};
    let stem = shown_name(stem_of(name));
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(format!("\"{name}\" is too large to read as a brush file"));
    }
    let made = |mut brushes: Vec<Brush>, set: String, plain: usize| {
        brushes.truncate(MAX_BRUSHES_PER_FILE);
        if brushes.is_empty() { Err(format!("\"{name}\" holds no brush Graybox can read")) } else { Ok((vec![(set, brushes)], plain)) }
    };
    let plain_brush = |mut file: brushfile::BrushFile, plain: &mut usize| {
        *plain += usize::from(without_named_images(&mut file));
        brush_from(&file)
    };
    if let Some((set, files)) = brushfile::read_set(bytes) {
        let set = if set.trim().is_empty() || set == "Imported" { stem } else { set };
        let mut plain = 0;
        let brushes = files.into_iter().take(MAX_BRUSHES_PER_FILE).map(|file| plain_brush(file, &mut plain)).collect();
        return made(brushes, set, plain);
    }
    if let Some(file) = brushfile::read(bytes) {
        let mut plain = 0;
        return made(vec![plain_brush(file, &mut plain)], stem, plain);
    }
    if let Some(presets) = abr::read_brushes(bytes) {
        // each made a brush side by side (a big tip takes a while), in their order (a Photoshop
        // file holds its own tips and patterns: it names no image of the app's)
        let presets: Vec<abr::AbrBrush> = presets.into_iter().take(MAX_BRUSHES_PER_FILE).collect();
        let brushes = procraft_engine::par::side_by_side(&presets, abr_brush).into_iter().flatten().collect();
        return made(brushes, stem, 0);
    }
    Err(format!("\"{name}\" is not a brush file Graybox can read (.brush, .brushset or .abr)"))
}

/// Takes out of `file` (and of its second brush) every image it only names: one that came with
/// the app that made the file, which is not in the file and which Graybox has not. True when there
/// was one.
///
/// ProCraft's reader would draw such a brush with a picture of its own shaped by measurements of
/// the image named. Graybox draws nothing made to look like another product's image, so the reader
/// is never given one to stand in for: the shape becomes the round tip (ProCraft's own soft round
/// when the image's name says it is soft), the grain and the materials none.
fn without_named_images(file: &mut procraft_engine::brushfile::BrushFile) -> bool {
    use procraft_engine::brushfile::{Pick, StandIn, Texture};
    let named = |t: &Texture| matches!(t, Texture::Stock { .. });
    let mut any = false;
    if let Texture::Stock { name, .. } = &file.shape {
        // (said by its name alone, as whole words: nothing of the image itself is known or used)
        let name = name.to_lowercase();
        let soft = name.split(|c: char| !c.is_alphanumeric()).any(|word| SOFT_WORDS.iter().any(|soft| word.starts_with(soft)));
        file.shape = if soft {
            Texture::Drawn(StandIn { pick: Pick::Ours(Some(procraft_engine::textures::shape::SOFT_ROUND)), key: NO_IMAGE, inverted: false })
        } else {
            Texture::None
        };
        any = true;
    }
    for texture in [&mut file.grain, &mut file.metallic, &mut file.roughness] {
        if named(texture) {
            *texture = Texture::None;
            any = true;
        }
    }
    if let Some(second) = file.secondary.as_deref_mut() {
        any |= without_named_images(second);
    }
    any
}

/// The words in a named image's name that say its tip is soft.
const SOFT_WORDS: [&str; 4] = ["soft", "air", "blur", "glow"];

/// The key no image's measurements are kept under in ProCraft's tables (they are kept by a hash of
/// the image's name): our soft round standing in is drawn as it is, to nothing measured.
const NO_IMAGE: u64 = 0;

/// A name for a new file in `dir` like `name`, made safe for a folder and not one already there.
fn free_name(dir: &Path, name: &str) -> String {
    let clean: String = name.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { '_' } else { c }).take(120).collect();
    let clean = clean.trim().trim_matches('.').to_string();
    let clean = if clean.is_empty() { "brushes".to_string() } else { clean };
    let (stem, ext) = match clean.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem.to_string(), format!(".{ext}")),
        _ => (clean.clone(), String::new()),
    };
    let mut candidate = format!("{stem}{ext}");
    let mut n = 1;
    while dir.join(&candidate).exists() && n < 10_000 {
        n += 1;
        candidate = format!("{stem} {n}{ext}");
    }
    candidate
}

/// What an import or a start-up read came to, for the app to say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// A file was imported: its sets' names and how many brushes.
    /// `plain` of them stand on a plain tip, their file naming an image it doesn't hold.
    Imported { file: String, sets: Vec<String>, brushes: usize, plain: usize },
    /// A file could not be imported (why).
    Refused(String),
}

/// The app's one library, shared by everything that paints (the open painting, the `paint.stroke`
/// command, the brush list).
pub struct Shared {
    library: Mutex<Library>,
    /// Counts the library's changes, so a list of it can be kept until it changes.
    version: AtomicU64,
    /// Imports under way.
    busy: AtomicU64,
    outcomes: Mutex<Vec<Outcome>>,
    /// The folder of imported files that was read at start (once).
    loaded: Mutex<Option<PathBuf>>,
}

/// The shared library.
pub fn shared() -> &'static Shared {
    static S: OnceLock<Shared> = OnceLock::new();
    S.get_or_init(|| Shared {
        library: Mutex::new(Library::stock()),
        version: AtomicU64::new(1),
        busy: AtomicU64::new(0),
        outcomes: Mutex::default(),
        loaded: Mutex::default(),
    })
}

impl Shared {
    /// Something done with the library as it is now.
    pub fn with<T>(&self, f: impl FnOnce(&Library) -> T) -> T {
        f(&self.library.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn change<T>(&self, f: impl FnOnce(&mut Library) -> T) -> T {
        let out = f(&mut self.library.lock().unwrap_or_else(PoisonError::into_inner));
        self.version.fetch_add(1, Ordering::Relaxed);
        out
    }

    /// A number that changes whenever the library does.
    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Relaxed)
    }

    /// Whether files are being read (imports, or the folder at start).
    pub fn busy(&self) -> bool {
        self.busy.load(Ordering::Relaxed) > 0
    }

    /// What finished since the last call.
    pub fn take_outcomes(&self) -> Vec<Outcome> {
        std::mem::take(&mut *self.outcomes.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn done(&self, outcome: Option<Outcome>) {
        if let Some(outcome) = outcome {
            self.outcomes.lock().unwrap_or_else(PoisonError::into_inner).push(outcome);
        }
        self.busy.fetch_sub(1, Ordering::Relaxed);
    }

    /// Reads the imported files kept in `dir`, on a thread of its own, the first time it is asked
    /// (a file that can no longer be read is left where it is and skipped).
    pub fn load(&'static self, dir: &Path) {
        {
            let mut loaded = self.loaded.lock().unwrap_or_else(PoisonError::into_inner);
            if loaded.is_some() {
                return;
            }
            *loaded = Some(dir.to_path_buf());
        }
        let dir = dir.to_path_buf();
        self.busy.fetch_add(1, Ordering::Relaxed);
        let spawned = std::thread::Builder::new().name("paint-brushes".into()).spawn(move || {
            let started = std::time::Instant::now();
            let mut files: Vec<String> = std::fs::read_dir(&dir)
                .map(|entries| entries.filter_map(|e| e.ok()?.file_name().into_string().ok()).filter(|n| is_brush_file(n)).collect())
                .unwrap_or_default();
            files.sort();
            files.truncate(MAX_FILES);
            let mut brushes = 0;
            for file in &files {
                match read_stored(&dir.join(file), file) {
                    Ok(read) => brushes += self.change(|l| l.add_file(file, read)),
                    Err(why) => log::warn!("paint: an imported brush file was skipped: {why}"),
                }
            }
            if !files.is_empty() {
                log::info!("paint: {brushes} imported brushes read from {} files in {} ms", files.len(), started.elapsed().as_millis());
            }
            self.done(None);
        });
        if spawned.is_err() {
            self.done(None);
        }
    }

    /// Imports the brush file `name` holding `bytes`: read on a thread of its own, kept in `dir`
    /// (none: for this run only) and added to the library. What came of it is in
    /// [`Shared::take_outcomes`] when it is done.
    pub fn import(&'static self, dir: Option<PathBuf>, name: String, bytes: Vec<u8>) {
        self.busy.fetch_add(1, Ordering::Relaxed);
        let work = {
            let (name, dir) = (name.clone(), dir.clone());
            move || self.done(Some(self.import_now(dir.as_deref(), &name, &bytes)))
        };
        if std::thread::Builder::new().name("paint-import".into()).spawn(work).is_err() {
            self.done(Some(Outcome::Refused(format!("\"{name}\" could not be read: no thread to read it on"))));
        }
    }

    /// Imports the brush file at `path`, read and all on a thread of its own ([`Shared::import`]).
    pub fn import_path(&'static self, dir: Option<PathBuf>, path: PathBuf) {
        self.busy.fetch_add(1, Ordering::Relaxed);
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let work = {
            let name = name.clone();
            move || {
                let outcome = match std::fs::metadata(&path) {
                    Ok(meta) if meta.len() > MAX_FILE_BYTES => Outcome::Refused(format!("\"{name}\" is too large to read as a brush file")),
                    Ok(_) => match std::fs::read(&path) {
                        Ok(bytes) => self.import_now(dir.as_deref(), &name, &bytes),
                        Err(e) => Outcome::Refused(format!("\"{name}\" could not be read ({e})")),
                    },
                    Err(e) => Outcome::Refused(format!("\"{name}\" could not be read ({e})")),
                };
                self.done(Some(outcome));
            }
        };
        if std::thread::Builder::new().name("paint-import".into()).spawn(work).is_err() {
            self.done(Some(Outcome::Refused(format!("\"{name}\" could not be read: no thread to read it on"))));
        }
    }

    /// [`Shared::import`], done before it returns.
    pub fn import_now(&self, dir: Option<&Path>, name: &str, bytes: &[u8]) -> Outcome {
        let (read, plain) = match read_noting(name, bytes) {
            Ok(read) => read,
            Err(why) => return Outcome::Refused(why),
        };
        let file = match dir {
            Some(dir) => {
                let kept = self.with(|l| l.sets().iter().filter_map(|s| s.file.clone()).collect::<std::collections::HashSet<_>>().len());
                if kept >= MAX_FILES {
                    return Outcome::Refused("There are too many imported brush files: remove some first".to_string());
                }
                let file = free_name(dir, name);
                if let Err(e) = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(dir.join(&file), bytes)) {
                    return Outcome::Refused(format!("\"{name}\" could not be kept in {} ({e})", dir.display()));
                }
                file
            }
            // (kept for this run only: a name no other import of the run has)
            None => {
                let mut n = 1;
                let mut file = name.to_string();
                while self.with(|l| l.has_file(&file)) && n < 10_000 {
                    n += 1;
                    file = format!("{} {n}", stem_of(name));
                }
                file
            }
        };
        let sets = read.iter().map(|(set, _)| shown_name(set)).collect();
        let brushes = self.change(|l| l.add_file(&file, read));
        Outcome::Imported { file, sets, brushes, plain }
    }

    /// Takes the imported file `file` out of the library and out of `dir`.
    pub fn remove(&self, dir: Option<&Path>, file: &str) -> Result<(), String> {
        if !self.change(|l| l.remove_file(file)) {
            return Err(format!("\"{file}\" is not an imported brush file"));
        }
        // (only a plain file name of the folder: never a path out of it)
        if let Some(dir) = dir.filter(|_| !file.contains(['/', '\\']) && file != ".." && file != ".") {
            let path = dir.join(file);
            if path.is_file() {
                std::fs::remove_file(&path).map_err(|e| format!("\"{file}\" could not be removed ({e})"))?;
            }
        }
        Ok(())
    }
}

/// Whether a file called `name` is one the importer takes, by its ending.
pub fn is_brush_file(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext)))
}

fn read_stored(path: &Path, file: &str) -> Result<Vec<(String, Vec<Brush>)>, String> {
    let size = std::fs::metadata(path).map_err(|e| format!("{file} ({e})"))?.len();
    if size > MAX_FILE_BYTES {
        return Err(format!("{file} is too large"));
    }
    read(file, &std::fs::read(path).map_err(|e| format!("{file} ({e})"))?)
}

/// A brush set file called `set` holding the app's default brush under each of `names`, as the
/// importer reads one: something to try the importer with (tests, a check in the running app)
/// that is no other product's file.
pub fn example_set(set: &str, names: &[&str]) -> Vec<u8> {
    use procraft_engine::brushfile::{self, Pictures};
    // a soft round dot for the shape, a flat strip for the thumbnail
    let side = 64u32;
    let dot: Vec<u8> = (0..side * side)
        .map(|i| {
            let (x, y) = ((i % side) as f32 - 31.5, (i / side) as f32 - 31.5);
            ((1.0 - (x.hypot(y) / 31.5)).clamp(0.0, 1.0) * 255.0) as u8
        })
        .collect();
    let shape = crate::procraft::files::sized_gray_png(side, side, &dot);
    let thumbnail = crate::procraft::files::sized_gray_png(8, 8, &[128; 64]);
    let brushes: Vec<Brush> = names.iter().map(|name| Brush { name: (*name).to_string(), ..Brush::round_pen() }).collect();
    let pictures = || Pictures {
        shape_png: &shape,
        grain_png: None,
        metallic_png: None,
        roughness_png: None,
        thumbnail_png: &thumbnail,
        author_png: None,
        signature_png: None,
        secondary: None,
    };
    let with: Vec<(&Brush, &str, Pictures<'_>)> = brushes.iter().map(|b| (b, "Graybox", pictures())).collect();
    brushfile::write_set(set, &with, |i| format!("brush-{i}"))
}

#[cfg(test)]
mod tests;
