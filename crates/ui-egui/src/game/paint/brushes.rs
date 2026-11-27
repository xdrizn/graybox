//! Paint mode's brush list: the library set by set, each brush with its name and a stroke painted
//! with it, a search over all of them and the brushes painted with last. It opens from the brush
//! button in the pill, over it. The brush picked is the tool's own from then on (the brush, the
//! eraser and the smudge each keep theirs), and what each tool has and the brushes used last are
//! kept with the app's preferences.
//!
//! Brush files of other painting apps (`.brush`, `.brushset`, `.abr`) are imported here too: the
//! app keeps a copy of the file in the `Brushes` folder beside its preferences and reads the folder
//! again at each start, so imported brushes are the person's own data and stay through an update.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use egui::{Align2, ColorImage, CornerRadius, Id, Key, Rect, Sense, Stroke, TextureHandle, TextureOptions, Ui, UiBuilder, pos2, vec2};
use serde_json::{Value, json};
use web_time::Instant;

use super::board::{Imported, Preview, ShelfSet};
use super::{MAX_BRUSH, Tip};
use crate::FigApp;
use crate::icons::Icon;
use crate::theme::Tokens;
use crate::widgets;

/// The brush a tool has until one is picked ("" in a stroke).
pub(crate) const DEFAULT: &str = "Round Pen";
/// How many of the brushes used last the list keeps.
pub(crate) const MAX_RECENT: usize = 8;
/// Where Paint mode's settings are kept in the preferences (beside the plugins' own settings).
const SETTINGS: &str = "graybox.paint";
/// The file endings a brush file may have.
pub(crate) const FILES: [&str; 3] = ["brush", "brushset", "abr"];
/// The list's size, its column of sets and its rows.
const WIDTH: f32 = 580.0;
const HEIGHT: f32 = 420.0;
const SETS_W: f32 = 160.0;
const SET_H: f32 = 26.0;
const ROW_H: f32 = 56.0;
const PAD: f32 = 8.0;
/// The part of a preview a row shows (the sample stroke runs along the middle of its canvas, so
/// the row shows it larger), and how wide that is for each point of its height.
const PREVIEW_PART: [f32; 4] = [0.03, 0.2, 0.97, 0.8];
const PREVIEW_ASPECT: f32 = (1060.0 * (PREVIEW_PART[2] - PREVIEW_PART[0])) / (324.0 * (PREVIEW_PART[3] - PREVIEW_PART[1]));
/// The most previews kept as pictures.
const MAX_PREVIEWS: usize = 600;
/// How long a change of brush, size or opacity waits before it is written to the preferences.
const KEEP_AFTER: std::time::Duration = std::time::Duration::from_millis(800);
/// The brush button in the pill, and the names the tests find things by.
pub(crate) const BUTTON_W: f32 = 124.0;
pub(crate) const BUTTON: &str = "Brush library";
pub(crate) const SEARCH: &str = "Search brushes";
pub(crate) const RECENT: &str = "Recent";
pub(crate) const IMPORT: &str = "Import…";

/// The brush list's state.
#[derive(Default)]
pub(crate) struct Picker {
    pub(crate) open: bool,
    pub(crate) search: String,
    /// The set shown, by its place in the library (none: the brushes used last).
    pub(crate) set: Option<usize>,
    /// The library as last read, and its version then.
    pub(crate) shelf: Vec<ShelfSet>,
    seen: Option<u64>,
    known: HashSet<String>,
    /// Each brush's preview as a picture (none: it can't be shown).
    previews: HashMap<String, Option<TextureHandle>>,
    /// The previews last asked for.
    asked: Vec<String>,
    /// The brushes painted with last, the latest first.
    pub(crate) recent: Vec<String>,
    /// The preferences were read.
    loaded: bool,
    /// The folder imported files are kept in was given to the renderer.
    housed: bool,
    /// What the preferences hold of the tools' brushes and the recent ones, and since when that is
    /// no longer what is set.
    kept: Option<Kept>,
    changed: Option<Instant>,
    /// The search field takes the keyboard on the next frame.
    focus: bool,
    /// The imported file whose set the list goes to once it is in the library.
    go_to: Option<String>,
    /// When the list was asked to open, until its first frame; then until the previews in view
    /// are all painted.
    opened: Option<Instant>,
    filling: Option<Instant>,
    /// The list took this frame's Esc and closed: Paint mode's own Esc leaves it alone.
    pub(crate) took_esc: bool,
    /// The set shown is scrolled into view in the column of sets (the list has just opened, or
    /// gone to a set of its own accord).
    reveal: bool,
    /// The list went to a set just imported, which it shows first when it is next opened.
    landed: bool,
}

impl Picker {
    /// `key` was painted with: it leads the brushes used last.
    pub(crate) fn used(&mut self, key: &str) {
        let key = if key.is_empty() { DEFAULT } else { key };
        self.recent.retain(|k| k != key);
        self.recent.insert(0, key.to_string());
        self.recent.truncate(MAX_RECENT);
    }

    /// The name the library shows the brush called `key` by.
    pub(crate) fn name_of(&self, key: &str) -> String {
        let key = if key.is_empty() { DEFAULT } else { key };
        let found = self.shelf.iter().flat_map(|s| &s.brushes).find(|(k, _)| k == key).map(|(_, name)| name.clone());
        // (an imported brush before the library is read: its name without its file)
        found.unwrap_or_else(|| key.rsplit_once('/').map_or(key, |(_, name)| name).to_string())
    }

    /// Reads the library again when it changed.
    fn follow(&mut self, app: &mut FigApp) {
        let version = app.paint.studio.shelf_version();
        if self.seen == Some(version) {
            return;
        }
        self.seen = Some(version);
        let shown = self.set.and_then(|i| self.shelf.get(i)).map(|s| (s.name.clone(), s.file.clone()));
        self.shelf = app.paint.studio.shelf();
        self.known = self.shelf.iter().flat_map(|s| s.brushes.iter().map(|(key, _)| key.clone())).collect();
        // the same set stays shown, wherever it is now
        self.set = shown.and_then(|(name, file)| self.shelf.iter().position(|s| s.name == name && s.file == file));
        // an imported set's previews are painted again (the file may be another now)
        let own: HashSet<&String> = self.shelf.iter().filter(|s| s.file.is_none()).flat_map(|s| s.brushes.iter().map(|(key, _)| key)).collect();
        self.previews.retain(|key, _| own.contains(key));
        self.asked.clear();
    }

    /// The list's rows now: each brush's key, its name and its set's name.
    fn rows(&self) -> Vec<(&str, &str, &str)> {
        let words = self.search.trim().to_lowercase();
        if !words.is_empty() {
            let has = |text: &str| text.to_lowercase().contains(&words);
            return self
                .shelf
                .iter()
                .flat_map(|s| {
                    s.brushes.iter().filter(|(_, name)| has(name) || has(&s.name)).map(|(key, name)| (key.as_str(), name.as_str(), s.name.as_str()))
                })
                .collect();
        }
        match self.set.and_then(|i| self.shelf.get(i)) {
            Some(set) => set.brushes.iter().map(|(key, name)| (key.as_str(), name.as_str(), set.name.as_str())).collect(),
            None => {
                let find = |key: &String| {
                    self.shelf
                        .iter()
                        .find_map(|s| s.brushes.iter().find(|(k, _)| k == key).map(|(k, name)| (k.as_str(), name.as_str(), s.name.as_str())))
                };
                self.recent.iter().filter_map(find).collect()
            }
        }
    }
}

/// The folder imported brush files are kept in: `Brushes`, beside the app's preferences.
pub(crate) fn folder(app: &FigApp) -> Option<PathBuf> {
    Some(app.session.plugins.install_dir.as_ref()?.parent()?.join("Brushes"))
}

/// What the preferences keep: see [`now`].
type Kept = ([Tip; 3], Vec<String>, f32, super::steady::Set, super::vector::Set, Option<f64>);

/// What the preferences hold of a tool: its brush, size and opacity.
fn kept_tip(tip: &mut Tip, v: &Value) {
    if let Some(brush) = v.get("brush").and_then(Value::as_str).filter(|b| b.chars().count() <= 300) {
        tip.brush = brush.to_string();
    }
    if let Some(size) = v.get("size").and_then(Value::as_f64).filter(|s| s.is_finite()) {
        tip.size = (size as f32).clamp(1.0, MAX_BRUSH);
    }
    if let Some(opacity) = v.get("opacity").and_then(Value::as_f64).filter(|o| o.is_finite()) {
        tip.opacity = (opacity as f32).clamp(0.01, 1.0);
    }
}

/// Reads what the preferences hold, once: each tool's brush, size and opacity, and the brushes
/// used last.
fn load(app: &mut FigApp) {
    app.paint.picker.loaded = true;
    let Some(kept) = app.session.prefs.plugin_settings.get(SETTINGS) else { return };
    if let Some(tips) = kept.get("tips").and_then(Value::as_array) {
        for (tip, v) in app.paint.tips.iter_mut().zip(tips) {
            kept_tip(tip, v);
        }
    }
    if let Some(recent) = kept.get("recent").and_then(Value::as_array) {
        app.paint.picker.recent =
            recent.iter().filter_map(Value::as_str).filter(|k| k.chars().count() <= 300).take(MAX_RECENT).map(str::to_string).collect();
    }
    if let Some(bend) = kept.get("pressure").and_then(Value::as_f64) {
        app.paint.pen.curve = figcraft_paint::pen::Curve::new(bend as f32);
    }
    if let Some(steady) = kept.get("steady") {
        app.paint.steady.set.take(steady);
    }
    if let Some(vector) = kept.get("vector") {
        app.paint.vector.take(vector);
    }
    if let Some(resolution) = kept.get("resolution") {
        app.paint.resolution.take(resolution);
    }
    app.paint.picker.kept = Some(now(app));
}

/// What is kept, as it is now: each tool's brush, size and opacity, the brushes used last, the
/// pen's pressure curve, how strokes are steadied and the vector pencil's line.
fn now(app: &FigApp) -> Kept {
    (
        app.paint.tips.clone(),
        app.paint.picker.recent.clone(),
        app.paint.pen.curve.bend(),
        app.paint.steady.set,
        app.paint.vector,
        app.paint.resolution.fresh,
    )
}

/// Writes each tool's brush, size and opacity and the brushes used last to the preferences, when
/// they are no longer what the preferences hold.
pub(crate) fn keep_now(app: &mut FigApp) {
    let now = now(app);
    app.paint.picker.changed = None;
    if app.paint.picker.kept.as_ref() == Some(&now) || !app.paint.picker.loaded {
        return;
    }
    let tips: Vec<Value> = now.0.iter().map(|t| json!({"brush": t.brush, "size": t.size, "opacity": t.opacity})).collect();
    let kept = app.session.prefs.plugin_settings.entry(SETTINGS.to_string()).or_default();
    kept.insert("tips".to_string(), json!(tips));
    kept.insert("recent".to_string(), json!(now.1));
    kept.insert("pressure".to_string(), json!(now.2));
    kept.insert("steady".to_string(), now.3.kept());
    kept.insert("vector".to_string(), now.4.kept());
    kept.insert("resolution".to_string(), app.paint.resolution.kept());
    app.session.prefs_unsaved = true;
    app.paint.picker.kept = Some(now);
}

/// Keeps the tools' brushes and the recent ones a moment after they last changed (not while a
/// number is being dragged or a stroke drawn).
pub(crate) fn keep(app: &mut FigApp, ctx: &egui::Context) {
    let same = app.paint.picker.kept.as_ref() == Some(&now(app));
    if same {
        app.paint.picker.changed = None;
        return;
    }
    let since = *app.paint.picker.changed.get_or_insert_with(Instant::now);
    if since.elapsed() >= KEEP_AFTER && !ctx.input(|i| i.pointer.any_down()) && app.paint.drawing.is_none() {
        keep_now(app);
    } else {
        ctx.request_repaint_after(KEEP_AFTER);
    }
}

/// Run every frame: the preferences read once, the folder of imported brushes given to the
/// renderer once it is woken, what the imports came to said, and a brush that is no longer in the
/// library given up for the default one.
pub(crate) fn tick(app: &mut FigApp) {
    app.paint.picker.took_esc = false;
    if !app.paint.picker.loaded {
        load(app);
    }
    if !app.paint.studio.woken() {
        return;
    }
    if !app.paint.picker.housed {
        app.paint.picker.housed = true;
        let dir = folder(app);
        app.paint.studio.keep_in(dir);
    }
    for outcome in app.paint.studio.imported() {
        match outcome {
            Imported::Done { file, sets, brushes, plain } => {
                let set = sets.first().cloned().unwrap_or_default();
                app.toast(import_said(&set, brushes, plain));
                app.paint.picker.go_to = Some(file);
                app.paint.picker.search.clear();
            }
            Imported::Refused(why) => app.toast(why),
        }
    }
    // The library is read when something needs it: the list, or a tool with a brush of its own.
    let needed = app.paint.picker.open || app.paint.picker.go_to.is_some() || app.paint.tips.iter().any(|t| !t.brush.is_empty());
    if !needed {
        return;
    }
    let mut picker = std::mem::take(&mut app.paint.picker);
    picker.follow(app);
    if let Some(file) = &picker.go_to
        && let Some(at) = picker.shelf.iter().position(|s| s.file.as_deref() == Some(file.as_str()))
    {
        picker.set = Some(at);
        picker.go_to = None;
        picker.reveal = true;
        picker.landed = true;
    }
    // (not while files are read: an imported brush may be on its way)
    if !picker.shelf.is_empty() && !app.paint.studio.importing() {
        for tip in &mut app.paint.tips {
            if !tip.brush.is_empty() && !picker.known.contains(&tip.brush) {
                tip.brush.clear();
            }
        }
    }
    app.paint.picker = picker;
}

/// Opens or closes the list. It opens where it was left when the brush in hand is there (its set,
/// or the brushes used last), else on that brush's set.
pub(crate) fn toggle(app: &mut FigApp) {
    if std::mem::take(&mut app.paint.picker.open) {
        return;
    }
    let key = app.paint.tip().map(|tip| tip.brush.clone()).filter(|k| !k.is_empty()).unwrap_or_else(|| DEFAULT.to_string());
    let mut picker = std::mem::take(&mut app.paint.picker);
    picker.follow(app);
    picker.open = true;
    picker.focus = true;
    picker.reveal = true;
    picker.opened = Some(Instant::now());
    picker.filling = picker.opened;
    picker.search.clear();
    let holds = |set: &ShelfSet| set.brushes.iter().any(|(k, _)| *k == key);
    let there = match picker.set {
        Some(at) => picker.shelf.get(at).is_some_and(holds),
        None => picker.recent.contains(&key),
    };
    if !there && !picker.landed {
        picker.set = picker.shelf.iter().position(holds).or((!picker.shelf.is_empty()).then_some(0));
    }
    app.paint.picker = picker;
}

/// Closes the list if it is open, for Esc; whether it was (or has just closed for this Esc).
pub(crate) fn close_if_open(app: &mut FigApp) -> bool {
    let took = std::mem::take(&mut app.paint.picker.took_esc);
    std::mem::take(&mut app.paint.picker.open) || took
}

/// Asks for a brush file and imports it.
fn import_dialog(app: &mut FigApp) {
    app.pick_open("Import brushes", &FILES, import);
}

/// Imports the brush file at `path`.
pub(crate) fn import(app: &mut FigApp, path: PathBuf) {
    app.paint.studio.wake();
    tick(app);
    app.paint.studio.import(path);
}

/// The `paint.brush.import` and `paint.brush.remove` requests a command made.
pub(crate) fn request(app: &mut FigApp, kind: &str, data: &Value) {
    match kind {
        "paint.brush.import" => match data.get("path").and_then(Value::as_str) {
            Some(path) => import(app, PathBuf::from(path)),
            None => import_dialog(app),
        },
        _ => {
            let Some(file) = data.get("file").and_then(Value::as_str) else { return };
            match app.paint.studio.remove(file) {
                Ok(()) => app.toast(format!("\"{file}\" was removed from the brush library")),
                Err(why) => app.toast(why),
            }
        }
    }
}

/// The brush button in the pill: the brush of the tool in hand, by its name. A click opens the list.
pub(crate) fn button(app: &mut FigApp, ui: &mut Ui, r: Rect, t: &Tokens) {
    let key = app.paint.tip().map(|tip| tip.brush.clone()).unwrap_or_default();
    let name = app.paint.picker.name_of(&key);
    let resp = ui.interact(r, ui.scope_id().with("paint_brush_button"), Sense::click()).on_hover_text(format!("{BUTTON}  ·  {name}"));
    crate::a11y::menu_button(&resp, BUTTON, app.paint.picker.open);
    let fill = if app.paint.picker.open || resp.hovered() { t.hover } else { t.field };
    ui.painter().rect_filled(r, CornerRadius::same(5), fill);
    let font = crate::theme::regular(11.5);
    let shown = widgets::elide_font(ui, &name, r.width() - 30.0, font.clone());
    ui.painter().text(pos2(r.min.x + 8.0, r.center().y), Align2::LEFT_CENTER, shown, font, t.text);
    crate::icons::paint(
        ui.painter(),
        Rect::from_center_size(pos2(r.max.x - 12.0, r.center().y), vec2(10.0, 10.0)),
        Icon::ChevronUp,
        t.icon_secondary,
    );
    if resp.clicked() {
        toggle(app);
    }
}

/// What a frame of the list asked for.
enum Act {
    Pick(String, bool),
    Set(Option<usize>),
    Import,
    Remove(String),
    Close,
}

/// A preview as a picture: white, as strong as the ink, to be tinted with the text's colour.
fn picture(ctx: &egui::Context, key: &str, preview: &Preview) -> Option<TextureHandle> {
    let [w, h] = preview.size;
    if w == 0 || h == 0 || preview.ink.len() != w * h {
        return None;
    }
    let rgba: Vec<u8> = preview.ink.iter().flat_map(|a| [*a; 4]).collect();
    Some(ctx.load_texture(format!("graybox-brush-{key}"), ColorImage::from_rgba_premultiplied([w, h], &rgba), TextureOptions::LINEAR))
}

/// Where the list is over the pill at `pill`, by the brush button at `button`.
fn place(canvas: Rect, pill: Rect, button: Rect) -> Rect {
    let size = vec2(WIDTH.min(canvas.width() - 16.0).max(240.0), HEIGHT.min(pill.min.y - canvas.min.y - 16.0).max(160.0));
    let left = (button.center().x - size.x / 2.0).min(canvas.max.x - 8.0 - size.x).max(canvas.min.x + 8.0);
    Rect::from_min_size(pos2(left, pill.min.y - 8.0 - size.y), size)
}

/// Where the list's parts are in `rect`: the search field, the column of sets, Import under it
/// and the rows.
fn parts(rect: Rect) -> (Rect, Rect, Rect, Rect) {
    let inner = rect.shrink(PAD);
    let sets = Rect::from_min_max(inner.min, pos2(inner.min.x + SETS_W, inner.max.y - 36.0));
    let import = Rect::from_min_max(pos2(inner.min.x, inner.max.y - 28.0), pos2(inner.min.x + SETS_W, inner.max.y));
    let search = Rect::from_min_max(pos2(sets.max.x + PAD + 1.0, inner.min.y), pos2(inner.max.x, inner.min.y + 28.0));
    let rows = Rect::from_min_max(pos2(search.min.x, search.max.y + 6.0), inner.max);
    (search, sets, import, rows)
}

/// Where things are in the list as it is laid out now (tests click them as a person would): the
/// set at `place` in the column (0: Recent), and the row at `place` in the rows.
#[cfg(test)]
pub(crate) fn set_at(app: &FigApp, pill: Rect, button: Rect, place: usize) -> egui::Pos2 {
    let (_, sets, _, _) = parts(self::place(app.canvas.rect, pill, button));
    pos2(sets.center().x, sets.min.y + place as f32 * (SET_H + 2.0) + SET_H / 2.0)
}

#[cfg(test)]
pub(crate) fn row_at(app: &FigApp, pill: Rect, button: Rect, place: usize) -> egui::Pos2 {
    let (_, _, _, rows) = parts(self::place(app.canvas.rect, pill, button));
    pos2(rows.center().x, rows.min.y + place as f32 * (ROW_H + 2.0) + ROW_H / 2.0)
}

/// The list, when it is open: over the pill at `pill`, by the brush button at `button`.
pub(crate) fn show(app: &mut FigApp, ui: &mut Ui, pill: Rect, button: Rect) {
    if !app.paint.picker.open {
        return;
    }
    let ctx = ui.ctx().clone();
    let t = Tokens::get(&ctx);
    let mut picker = std::mem::take(&mut app.paint.picker);
    picker.follow(app);
    for (key, preview) in app.paint.studio.previews() {
        let made = preview.and_then(|p| picture(&ctx, &key, &p));
        picker.previews.insert(key, made);
    }
    let current = app.paint.tip().map(|tip| tip.brush.clone()).filter(|k| !k.is_empty()).unwrap_or_else(|| DEFAULT.to_string());
    let reading = app.paint.studio.importing();
    let rect = place(app.canvas.rect, pill, button);
    let (search_at, sets_at, import_at, rows_at) = parts(rect);
    let mut act = None;
    let mut wanted: Vec<String> = Vec::new();
    egui::Area::new(Id::unique("paint_brush_list")).order(egui::Order::Foreground).fixed_pos(rect.min).show(&ctx, |ui| {
        let frame = egui::Frame::NONE
            .fill(t.panel)
            .stroke(Stroke::new(1.0, t.border))
            .corner_radius(CornerRadius::same(10))
            .shadow(egui::epaint::Shadow { offset: [0, 2], blur: 12, spread: 0, color: t.shadow });
        frame.show(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(rect.size(), Sense::hover());
            // It takes the press over the canvas (a stroke would start under it).
            ui.interact(rect, ui.scope_id().with("paint_brush_list_bg"), Sense::CLICK | Sense::DRAG);
            ui.painter().line_segment(
                [pos2(sets_at.max.x + PAD / 2.0, rect.min.y + PAD), pos2(sets_at.max.x + PAD / 2.0, rect.max.y - PAD)],
                Stroke::new(1.0, t.border),
            );

            // The search over every set.
            let field = widgets::search_box(ui, search_at, Id::unique("paint_brush_search"), &mut picker.search, SEARCH);
            crate::a11y::text(&field, SEARCH, &picker.search);
            if std::mem::take(&mut picker.focus) {
                field.request_focus();
            }
            let searching = !picker.search.trim().is_empty();
            let reveal = std::mem::take(&mut picker.reveal);
            picker.landed = false;
            let rows = picker.rows();
            if field.lost_focus()
                && ui.input(|i| i.key_pressed(Key::Enter))
                && let Some((key, _, _)) = rows.first()
            {
                act = Some(Act::Pick(key.to_string(), true));
            }

            // The sets: the brushes used last, the app's own, then the imported ones.
            let mut col = ui.new_child(UiBuilder::new().max_rect(sets_at));
            col.spacing_mut().item_spacing = vec2(0.0, 2.0);
            egui::ScrollArea::vertical().id_salt("paint_brush_sets").auto_shrink([false, false]).show(&mut col, |ui| {
                let mut set_row = |ui: &mut Ui, name: &str, which: Option<usize>, file: Option<&str>| {
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), SET_H), Sense::click());
                    let on = !searching && picker.set == which;
                    crate::a11y::toggle(&resp, name, on);
                    if on && reveal {
                        resp.scroll_to_me(Some(egui::Align::Center));
                    }
                    if on {
                        ui.painter().rect_filled(r, CornerRadius::same(5), t.selected_row);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(r, CornerRadius::same(5), t.hover);
                    }
                    let room = r.width() - 16.0 - if file.is_some() { 20.0 } else { 0.0 };
                    let font = if on { crate::theme::semibold(11.5) } else { crate::theme::regular(11.5) };
                    let shown = widgets::elide_font(ui, name, room, font.clone());
                    ui.painter().text(
                        pos2(r.min.x + 8.0, r.center().y),
                        Align2::LEFT_CENTER,
                        shown,
                        font,
                        if on { t.text } else { t.text_secondary },
                    );
                    if resp.clicked() {
                        act = Some(Act::Set(which));
                    }
                    // An imported set can be taken out again (the copy the app keeps; the person's file stays).
                    if let Some(file) = file
                        && ui.rect_contains_pointer(r)
                    {
                        let x = Rect::from_center_size(pos2(r.max.x - 12.0, r.center().y), vec2(18.0, 18.0));
                        let tip = "Remove this imported set (your own file stays where it is)";
                        if widgets::icon_button_at(ui, ui.scope_id().with(("paint_brush_remove", file)), x, Icon::Close, tip) {
                            act = Some(Act::Remove(file.to_string()));
                        }
                    }
                };
                set_row(ui, RECENT, None, None);
                let mut imported = false;
                for (i, set) in picker.shelf.iter().enumerate() {
                    if set.file.is_some() && !std::mem::replace(&mut imported, true) {
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), SET_H), Sense::hover());
                        ui.painter().text(
                            pos2(r.min.x + 8.0, r.max.y - 6.0),
                            Align2::LEFT_BOTTOM,
                            "Imported",
                            crate::theme::regular(10.5),
                            t.text_tertiary,
                        );
                    }
                    set_row(ui, &set.name, Some(i), set.file.as_deref());
                }
            });

            // Import, under the sets.
            let mut bar = ui.new_child(UiBuilder::new().max_rect(import_at).layout(egui::Layout::left_to_right(egui::Align::Center)));
            bar.spacing_mut().item_spacing.x = 8.0;
            let import = widgets::button(&mut bar, IMPORT, false, true).on_hover_text("Add the brushes of a .brush, .brushset or .abr file");
            if import.clicked() {
                act = Some(Act::Import);
            }
            if reading {
                bar.label(egui::RichText::new("Reading…").font(crate::theme::regular(11.0)).color(t.text_tertiary));
            }

            // The brushes: a name and a stroke painted with each.
            let mut list = ui.new_child(UiBuilder::new().max_rect(rows_at));
            list.spacing_mut().item_spacing = vec2(0.0, 2.0);
            if rows.is_empty() {
                let note = if picker.shelf.is_empty() {
                    "Brushes come with the desktop app".to_string()
                } else if searching {
                    format!("No brush called \"{}\"", picker.search.trim())
                } else if picker.set.is_none() {
                    "The brushes you paint with show up here".to_string()
                } else {
                    "This set has no brushes".to_string()
                };
                list.painter().text(
                    rows_at.center_top() + vec2(0.0, 28.0),
                    Align2::CENTER_CENTER,
                    note,
                    crate::theme::regular(11.5),
                    t.text_tertiary,
                );
            }
            let salt = ("paint_brush_rows", picker.set, searching);
            egui::ScrollArea::vertical().id_salt(salt).auto_shrink([false, false]).show_rows(&mut list, ROW_H, rows.len(), |ui, range| {
                for (key, name, set) in rows.get(range).unwrap_or_default() {
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
                    let on = *key == current;
                    crate::a11y::toggle(&resp, name, on);
                    if on {
                        ui.painter().rect_filled(r, CornerRadius::same(6), t.selected_row);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(r, CornerRadius::same(6), t.hover);
                    }
                    let preview_h = ROW_H - 8.0;
                    let preview_at = Rect::from_min_size(
                        pos2(r.max.x - 6.0 - preview_h * PREVIEW_ASPECT, r.min.y + 4.0),
                        vec2(preview_h * PREVIEW_ASPECT, preview_h),
                    );
                    let room = preview_at.min.x - r.min.x - 18.0;
                    let font = if on { crate::theme::semibold(12.0) } else { crate::theme::regular(12.0) };
                    let shown = widgets::elide_font(ui, name, room, font.clone());
                    let name_y = if searching { r.center().y - 7.0 } else { r.center().y };
                    ui.painter().text(pos2(r.min.x + 10.0, name_y), Align2::LEFT_CENTER, shown, font, t.text);
                    if searching {
                        let font = crate::theme::regular(10.5);
                        let shown = widgets::elide_font(ui, set, room, font.clone());
                        ui.painter().text(pos2(r.min.x + 10.0, r.center().y + 9.0), Align2::LEFT_CENTER, shown, font, t.text_tertiary);
                    }
                    match picker.previews.get(*key) {
                        Some(Some(texture)) => {
                            let [x0, y0, x1, y1] = PREVIEW_PART;
                            ui.painter().image(texture.id(), preview_at, Rect::from_min_max(pos2(x0, y0), pos2(x1, y1)), t.text);
                        }
                        Some(None) => {}
                        None => wanted.push(key.to_string()),
                    }
                    if resp.double_clicked() {
                        act = Some(Act::Pick(key.to_string(), true));
                    } else if resp.clicked() {
                        act = Some(Act::Pick(key.to_string(), false));
                    }
                }
            });
        });
    });

    // The previews in view that aren't painted yet are asked for, the first first.
    if wanted != picker.asked {
        app.paint.studio.want_previews(wanted.clone(), &ctx);
        picker.asked = wanted;
    }
    if let Some(since) = picker.opened.take() {
        log::info!("paint: the brush list opened in {:.1} ms ({} sets)", since.elapsed().as_secs_f32() * 1000.0, picker.shelf.len());
    } else if picker.asked.is_empty()
        && let Some(since) = picker.filling.take()
    {
        log::info!("paint: the brush list's previews in view were all there {:.0} ms after it opened", since.elapsed().as_secs_f32() * 1000.0);
    }
    if picker.previews.len() > MAX_PREVIEWS {
        picker.previews.clear();
    }
    // Esc closes it, and so does a press anywhere else (which goes on to what is under it: a
    // stroke starts at once).
    let outside =
        ctx.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()).flatten()).is_some_and(|p| !rect.contains(p) && !button.contains(p));
    let esc = ctx.input(|i| i.key_pressed(Key::Escape));
    if esc || outside {
        act = act.or(Some(Act::Close));
    }
    // (the keys reach Paint mode after the pill is drawn, unless a field has the keyboard)
    picker.took_esc = esc;
    app.paint.picker = picker;
    match act {
        Some(Act::Pick(key, close)) => {
            if let Some(tip) = app.paint.tip_mut() {
                tip.brush = if key == DEFAULT { String::new() } else { key };
            }
            app.paint.picker.open = !close;
        }
        Some(Act::Set(which)) => {
            app.paint.picker.set = which;
            app.paint.picker.search.clear();
        }
        Some(Act::Import) => import_dialog(app),
        Some(Act::Remove(file)) => {
            app.run("paint.brush.remove", json!({"file": file}));
        }
        Some(Act::Close) => app.paint.picker.open = false,
        None => {}
    }
}

/// What an import that went well says: how many brushes came and as which set, and, when some of
/// them use an image that came with the app that made the file (which the file doesn't hold and
/// Graybox draws nothing like), that a plain tip stands in for it.
fn import_said(set: &str, brushes: usize, plain: usize) -> String {
    let came = format!("{brushes} {} imported as \"{set}\"", if brushes == 1 { "brush" } else { "brushes" });
    match plain {
        0 => came,
        1 if brushes == 1 => format!("{came}. It uses an image that came with the other app: a plain tip stands in"),
        1 => format!("{came}. 1 uses an image that came with the other app: a plain tip stands in"),
        n => format!("{came}. {n} use an image that came with the other app: a plain tip stands in"),
    }
}
