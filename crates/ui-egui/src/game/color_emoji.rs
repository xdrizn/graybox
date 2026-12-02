//! Colour emoji in the interface (G24): page and document icons, the emoji picker, and emoji inside
//! page names, drawn with the system's colour emoji font (Segoe UI Emoji on Windows, Apple Color
//! Emoji on macOS, Noto Color Emoji on Linux), found by the system font scan like every other font
//! and drawn by Graybox's own text engine (its COLR layers and bitmap strikes). No emoji font or
//! image is shipped with the app.
//!
//! Where there is no colour emoji font (the browser build, a system without one, the first moments
//! before the font scan ends) the emoji is drawn with the interface's own fonts, in one colour, as
//! before; [`can_show`] says whether either way draws it, so a row never shows a box.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use egui::{Align2, Color32, FontId, Id, Painter, Pos2, Rect, pos2, vec2};
use figcraft_color::{Color, Paint};
use figcraft_doc::{Document, Node, NodeKind, TextData, TextStyle};

/// The colour emoji families looked for, in order.
const FAMILIES: [&str; 3] = ["Segoe UI Emoji", "Apple Color Emoji", "Noto Color Emoji"];
/// Emoji rendered per frame at most (the picker shows a few hundred): the rest wait for the next
/// frames, drawn in one colour meanwhile.
const PER_FRAME: usize = 24;
/// Textures kept before the cache starts over.
const MAX: usize = 1500;
/// Longest emoji text rendered (a family with skin tones is about 11 chars).
const MAX_CHARS: usize = 16;
/// The largest emoji drawn, in device pixels.
const MAX_PX: f32 = 256.0;

/// A rendered emoji, cut to its ink.
#[derive(Clone)]
struct Ink {
    tex: egui::TextureHandle,
    /// Width over height of the ink.
    aspect: f32,
}

#[derive(Clone, Default)]
struct Cache(Arc<Mutex<Cached>>);

#[derive(Default)]
struct Cached {
    inks: HashMap<(String, u32), Option<Ink>>,
    /// Emoji the colour font has but draws without colour (Windows' flags are letters).
    no_color: HashSet<String>,
    /// The frame and how many emoji were rendered in it.
    frame: u64,
    rendered: usize,
}

fn cache(ctx: &egui::Context) -> Cache {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Cache>(Id::unique("graybox_color_emoji")).clone())
}

/// The system's colour emoji face, once the system fonts are known.
fn face() -> Option<Arc<figcraft_text::Face>> {
    // Tests see the same picture on every machine (as the browser does): whether another test
    // already scanned the system fonts must not change what is drawn.
    if cfg!(test) {
        return None;
    }
    FAMILIES.iter().filter_map(|f| figcraft_text::find_face(f, "Regular")).find(|f| f.has_color() && FAMILIES.contains(&f.family.as_str()))
}

/// Characters an emoji sequence carries that draw nothing by themselves: joiners, variation
/// selectors, tag characters, the keycap mark.
fn invisible(c: char) -> bool {
    matches!(c, '\u{200D}' | '\u{FE0E}' | '\u{FE0F}' | '\u{20E3}' | '\u{E0020}'..='\u{E007F}')
}

/// Whether the colour emoji font has `emoji` (every character it draws).
fn in_color_font(emoji: &str) -> bool {
    !emoji.is_empty() && emoji.chars().count() <= MAX_CHARS && face().is_some_and(|f| emoji.chars().filter(|c| !invisible(*c)).all(|c| f.has_char(c)))
}

/// Whether `emoji` shows: in colour, or else with the interface's fonts (never a box).
pub(crate) fn can_show(ctx: &egui::Context, emoji: &str, size: f32) -> bool {
    !emoji.is_empty() && ((in_color_font(emoji) && !colorless(ctx, emoji)) || in_ui_fonts(ctx, emoji, size))
}

/// Whether `emoji` was found to draw without colour.
fn colorless(ctx: &egui::Context, emoji: &str) -> bool {
    cache(ctx).0.lock().unwrap_or_else(PoisonError::into_inner).no_color.contains(emoji)
}

/// `emoji` without what draws nothing (the interface's fonts would show a box for a variation
/// selector).
fn plain(emoji: &str) -> String {
    emoji.chars().filter(|c| !invisible(*c)).collect()
}

/// Whether the interface's own fonts draw `emoji` as one sign: not a joined sequence, which they
/// would draw as its parts side by side.
fn in_ui_fonts(ctx: &egui::Context, emoji: &str, size: f32) -> bool {
    let plain = plain(emoji);
    !plain.is_empty() && !emoji.contains('\u{200D}') && ctx.fonts_mut(|f| f.has_glyphs(&crate::theme::regular(size), &plain))
}

/// Whether `grapheme` (one user-perceived character) is an emoji: a pictograph, a flag, a keycap or
/// anything asked to draw as an emoji (U+FE0F).
pub(crate) fn is_emoji(grapheme: &str) -> bool {
    let Some(first) = grapheme.chars().next() else { return false };
    grapheme.contains('\u{FE0F}')
        || grapheme.contains('\u{20E3}')
        || matches!(u32::from(first), 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0x2300..=0x23FF)
}

/// `emoji` in colour about `size` points tall, or `None` while it can't be (no colour font, not
/// rendered yet: asks for another frame then).
fn ink(ctx: &egui::Context, emoji: &str, size: f32) -> Option<Ink> {
    if emoji.is_empty() || !size.is_finite() || size <= 0.0 {
        return None;
    }
    let px = (size * ctx.pixels_per_point()).clamp(4.0, MAX_PX).round() as u32;
    let key = (emoji.to_string(), px);
    let cache = cache(ctx);
    let mut c = cache.0.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = c.inks.get(&key) {
        return known.clone();
    }
    // Before the system fonts are known, nothing is decided (the colour font may come).
    if !figcraft_text::system_fonts_scanned() && !cfg!(target_arch = "wasm32") {
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
        return None;
    }
    let frame = ctx.cumulative_frame_nr();
    if c.frame != frame {
        c.frame = frame;
        c.rendered = 0;
    }
    if c.rendered >= PER_FRAME {
        ctx.request_repaint();
        return None;
    }
    c.rendered += 1;
    let in_font = in_color_font(emoji);
    let made = in_font.then(|| render(ctx, emoji, px)).flatten();
    if c.inks.len() > MAX {
        c.inks.clear();
        c.no_color.clear();
    }
    if in_font && made.is_none() {
        c.no_color.insert(emoji.to_string());
    }
    c.inks.insert(key, made.clone());
    made
}

/// Render `emoji` with the colour font, `px` device pixels tall, cut to its ink. `None` when the
/// font draws it without colour (it would read as a white shape).
fn render(ctx: &egui::Context, emoji: &str, px: u32) -> Option<Ink> {
    let face = face()?;
    let mut doc = Document::new("emoji");
    let page = doc.first_page()?;
    let id = doc.alloc_id();
    let mut td = TextData::new(emoji);
    // The font size that makes the ink about `px` tall (emoji fill about 0.9 em).
    td.style = TextStyle { font_family: face.family.clone(), font_style: face.style.clone(), font_size: f64::from(px) * 1.1, ..TextStyle::default() };
    let mut n = Node::new(id, NodeKind::Text(td), "emoji", 1.0, 1.0);
    n.fills = vec![Paint::solid(Color::BLACK)];
    let (w, h) = figcraft_text::auto_size(&n)?;
    n.width = w.min(f64::from(MAX_PX) * 4.0);
    n.height = h.min(f64::from(MAX_PX) * 2.0);
    let (layout, _) = figcraft_text::layout_node(&n)?;
    // Every glyph that draws something is in colour. A variation selector or a joiner gets a glyph
    // of its own in the same cluster that draws nothing (no outline, no colour): skipped.
    let colored = layout.glyphs.iter().filter(|g| g.color(1.0).is_some()).count();
    let plain_ink = layout.glyphs.iter().any(|g| g.color(1.0).is_none() && !g.path().elements().is_empty());
    if colored == 0 || plain_ink {
        return None;
    }
    doc.insert(n, page, None).ok()?;
    let pix = figcraft_render::render_node(&doc, id, 1.0)?;
    let (pw, ph) = (pix.width() as usize, pix.height() as usize);
    let rgba = figcraft_render::to_rgba8(&pix);
    if rgba.len() != pw * ph * 4 || pw == 0 || ph == 0 {
        return None;
    }
    let (x0, y0, x1, y1) = ink_box(&rgba, pw, ph)?;
    let (cw, ch) = (x1 - x0, y1 - y0);
    let mut cut = Vec::with_capacity(cw * ch * 4);
    for row in y0..y1 {
        cut.extend_from_slice(rgba.get((row * pw + x0) * 4..(row * pw + x1) * 4)?);
    }
    let img = egui::ColorImage::from_rgba_unmultiplied([cw, ch], &cut);
    let tex = ctx.load_texture(format!("emoji-{emoji}"), img, egui::TextureOptions::LINEAR);
    Some(Ink { tex, aspect: cw as f32 / ch.max(1) as f32 })
}

/// The box of the pixels that show (end exclusive), or `None` when none do.
fn ink_box(rgba: &[u8], w: usize, h: usize) -> Option<(usize, usize, usize, usize)> {
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if rgba.get((y * w + x) * 4 + 3).is_some_and(|a| *a > 8) {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    (x1 > x0 && y1 > y0).then_some((x0, y0, x1, y1))
}

/// Paint `emoji` centred on `centre`, fitting a `size`-point square: in colour when it can be,
/// else in `ink` with the interface's fonts. False when neither draws it (nothing painted).
pub(crate) fn paint(painter: &Painter, centre: Pos2, emoji: &str, size: f32, ink_color: Color32) -> bool {
    if paint_color(painter, centre, emoji, size) {
        return true;
    }
    if !in_ui_fonts(painter.ctx(), emoji, size) {
        return false;
    }
    // The interface's glyphs are drawn a little smaller than their em: about the same size.
    painter.text(centre, Align2::CENTER_CENTER, plain(emoji), crate::theme::regular(size * 1.05), ink_color);
    true
}

/// Paint `emoji` in colour centred on `centre`, fitting a `size`-point square; false when it can't be
/// (yet).
fn paint_color(painter: &Painter, centre: Pos2, emoji: &str, size: f32) -> bool {
    let Some(i) = ink(painter.ctx(), emoji, size) else { return false };
    let (w, h) = if i.aspect >= 1.0 { (size, size / i.aspect) } else { (size * i.aspect, size) };
    let r = Rect::from_center_size(centre, vec2(w, h));
    painter.image(i.tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    true
}

/// A name with its emoji in colour, from `left_center`, at most `max_w` wide (ending in "…" when
/// cut). Names without emoji, and right-to-left ones, are painted as the rest of the UI paints
/// names ([`crate::bidi::paint_name`]).
pub(crate) fn paint_name(painter: &Painter, left_center: Pos2, name: &str, font: FontId, color: Color32, max_w: f32) -> Rect {
    let parts = split(name);
    if right_to_left(name) || !parts.iter().any(|(_, e)| *e) {
        return crate::bidi::paint_name(painter, left_center, name, font, color, max_w);
    }
    let emoji_size = font.size * 1.2;
    let gap = font.size * 0.12;
    let mut x = left_center.x;
    let end = left_center.x + max_w.max(0.0);
    let mut height = font.size;
    for (i_part, (text, emoji)) in parts.iter().enumerate() {
        let room = end - x;
        if room <= 0.0 {
            break;
        }
        if *emoji && let Some(i) = ink(painter.ctx(), text, emoji_size) {
            // As tall as the text around it; a sequence drawn as several signs is as wide as they are.
            let ink_w = emoji_size * i.aspect.clamp(0.5, 4.0);
            let w = ink_w + gap * 2.0;
            // An emoji that doesn't fit whole is cut like text: "…" in its place.
            let last = i_part + 1 == parts.len();
            if w > room || (!last && w + font.size > room) {
                let g = painter.layout_no_wrap("…".into(), font.clone(), color);
                painter.galley(pos2(x, left_center.y - g.size().y / 2.0), g, color);
                break;
            }
            let r = Rect::from_center_size(pos2(x + w / 2.0, left_center.y), vec2(ink_w, ink_w / i.aspect.max(0.01)));
            painter.image(i.tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            x += w;
            height = height.max(r.height());
            continue;
        }
        // Text, and an emoji without colour as the interface's fonts draw it, at its own width.
        let text = if *emoji && in_ui_fonts(painter.ctx(), text, font.size) { plain(text) } else { text.clone() };
        let mut job = egui::text::LayoutJob::simple_singleline(text, font.clone(), color);
        job.wrap = egui::text::TextWrapping { max_width: room, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
        let g = painter.layout_job(job);
        let size = g.size();
        let cut = g.elided;
        painter.galley(pos2(x, left_center.y - size.y / 2.0), g, color);
        x += size.x;
        height = height.max(size.y);
        // The name was cut here ("…"): nothing more fits.
        if cut {
            break;
        }
    }
    Rect::from_min_max(pos2(left_center.x, left_center.y - height / 2.0), pos2(x, left_center.y + height / 2.0))
}

/// Whether `name` has Hebrew or Arabic letters (painted by the bidi-aware path). Not the variation
/// selectors (U+FE00–FE0F) that sit between the Arabic presentation forms.
fn right_to_left(name: &str) -> bool {
    name.chars().any(|c| matches!(u32::from(c), 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFC))
}

/// `text` in runs: plain text, and each emoji on its own (`true`).
fn split(text: &str) -> Vec<(String, bool)> {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<(String, bool)> = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let next = figcraft_text::grapheme_step(text, at, true).clamp(at + 1, chars.len());
        let g: String = chars.get(at..next).map(|s| s.iter().collect()).unwrap_or_default();
        let emoji = is_emoji(&g);
        match out.last_mut() {
            Some((run, false)) if !emoji => run.push_str(&g),
            _ => out.push((g, emoji)),
        }
        at = next;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_split_into_text_and_emoji() {
        assert_eq!(split("Menu"), vec![("Menu".to_string(), false)]);
        assert_eq!(split("🎮 Menu 👨‍👩‍👧!"), vec![("🎮".into(), true), (" Menu ".into(), false), ("👨‍👩‍👧".into(), true), ("!".into(), false)]);
        assert_eq!(split("🇧🇷❤️"), vec![("🇧🇷".into(), true), ("❤️".into(), true)]);
        assert!(split("").is_empty());
    }

    #[test]
    fn an_emoji_with_a_variation_selector_is_not_right_to_left() {
        assert!(!right_to_left("Inventário ❤️ 👨‍👩‍👧"));
        assert!(right_to_left("שלום 🎮") && right_to_left("مرحبا") && right_to_left("ﻻ"));
    }

    #[test]
    fn what_counts_as_an_emoji() {
        for e in ["😀", "🎮", "❤️", "⚔", "🇧🇷", "1️⃣", "👍🏽", "⭐"] {
            assert!(is_emoji(e), "{e}");
        }
        for e in ["a", "1", "●", "→", "", "ü"] {
            assert!(!is_emoji(e), "{e}");
        }
    }

    #[test]
    fn the_ink_box_is_where_pixels_show() {
        let mut px = vec![0u8; 4 * 4 * 4];
        for (x, y) in [(1, 1), (2, 2)] {
            px[(y * 4 + x) * 4 + 3] = 255;
        }
        assert_eq!(ink_box(&px, 4, 4), Some((1, 1, 3, 3)));
        assert_eq!(ink_box(&[0; 16], 2, 2), None);
    }
}
