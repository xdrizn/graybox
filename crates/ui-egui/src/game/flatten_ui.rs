//! Graybox (G22): Flatten effects in the Design panel (under the Effects list) and in the canvas's
//! right click. The panel asks what to make (a painting, a picture or a vector) and how finely
//! (1×, 2×, 4×, 8× or a number of pixels a unit); the right click makes a painting at 4× or a
//! vector.

use egui::{Id, Ui};
use figcraft_doc::NodeId;
use figcraft_engine::cmd::flatten_effects::{self, DEFAULT_QUALITY, To};
use serde_json::json;

use crate::FigApp;
use crate::right::row;
use crate::theme::Tokens;
use crate::widgets::{self, Lead};

/// The right click's items: (label, command).
pub(crate) const TO_PAINTING: (&str, &str) = ("Flatten effects", "effect.flatten");
pub(crate) const TO_VECTOR: (&str, &str) = ("Flatten effects to vector", "effect.flattenToVector");

/// The usual qualities, as a painting's resolution.
const STEPS: [f64; 4] = [1.0, 2.0, 4.0, 8.0];
const KINDS: [(&str, To); 3] = [("Painting", To::Painting), ("Picture", To::Picture), ("Vector", To::Vector)];

/// What the panel remembers between frames: open or not, what to make, the quality.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Choice {
    open: bool,
    kind: usize,
    quality: f64,
}

impl Default for Choice {
    fn default() -> Self {
        Choice { open: false, kind: 0, quality: DEFAULT_QUALITY }
    }
}

fn key() -> Id {
    Id::unique("graybox_flatten_effects")
}

fn choice(ctx: &egui::Context) -> Choice {
    ctx.data(|d| d.get_temp::<Choice>(key())).unwrap_or_default()
}

fn remember(ctx: &egui::Context, c: Choice) {
    ctx.data_mut(|d| d.insert_temp(key(), c));
}

/// Whether the right click offers Flatten effects: every selected layer has effects to flatten.
pub(crate) fn offered(app: &FigApp) -> bool {
    let ids = app.session.selection();
    let Ok(doc) = app.session.doc() else { return false };
    !ids.is_empty() && ids.iter().all(|i| flatten_effects::has_effects(doc, *i))
}

/// Under the Effects list: a Flatten effects button that opens what to make and how finely, and
/// makes it.
pub(crate) fn panel(app: &mut FigApp, ui: &mut Ui, ids: &[NodeId]) {
    let Ok(doc) = app.session.doc() else { return };
    if ids.is_empty() || !ids.iter().all(|i| flatten_effects::has_effects(doc, *i)) {
        return;
    }
    let t = Tokens::get(ui.ctx());
    let mut c = choice(ui.ctx());
    row(ui, 32.0, |ui| {
        // (The UI font has no arrow glyphs: the same label open or closed.)
        let label = "Flatten effects…";
        if widgets::button(ui, label, false, true)
            .on_hover_text("Apply the effects and make the layer a painting, a picture or a vector with that look")
            .clicked()
        {
            c.open = !c.open;
        }
    });
    if !c.open {
        remember(ui.ctx(), c);
        return;
    }
    let names: Vec<&str> = KINDS.iter().map(|k| k.0).collect();
    row(ui, 32.0, |ui| {
        if let Some(k) = widgets::segmented_text(ui, &names, c.kind.min(KINDS.len() - 1)) {
            c.kind = k;
        }
    });
    let to = KINDS.get(c.kind).map_or(To::Painting, |k| k.1);
    let steps: Vec<String> = STEPS.iter().map(|q| format!("{q}×")).collect();
    let step_names: Vec<&str> = steps.iter().map(String::as_str).collect();
    let on = STEPS.iter().position(|q| (q - c.quality).abs() < 1e-9);
    row(ui, 32.0, |ui| {
        if let Some(i) = widgets::segmented_text(ui, &step_names, on.unwrap_or(usize::MAX)) {
            c.quality = STEPS.get(i).copied().unwrap_or(DEFAULT_QUALITY);
        }
    });
    row(ui, 32.0, |ui| {
        // The whole row: half of it cuts "Quality".
        let w = ui.available_width();
        let typed = widgets::number_field(ui, Id::unique("graybox_flatten_quality"), Lead::Text("Quality"), Some(c.quality), "×", w, 0.5);
        if let Some(widgets::FieldEdit::Set(v) | widgets::FieldEdit::Scrub(v, _)) = typed
            && v.is_finite()
            && v > 0.0
        {
            c.quality = v.clamp(1.0 / 64.0, 64.0);
        }
    });
    let refusal = app.session.doc().ok().and_then(|doc| ids.iter().find_map(|i| flatten_effects::refused(doc, *i, to)));
    let what = match to {
        To::Painting => "A painting you can paint on. Glass, CRT and background blur stay as effects.",
        To::Picture => "A picture (an image fill). Glass, CRT and background blur stay as effects.",
        To::Vector => "The Texture becomes the outline, as paths; the other effects stay on.",
    };
    widgets::note(ui, refusal.as_deref().unwrap_or(what), if refusal.is_some() { t.danger } else { t.text_secondary });
    let mut go = false;
    row(ui, 32.0, |ui| {
        go = widgets::button(ui, "Flatten", true, refusal.is_none()).clicked();
    });
    remember(ui.ctx(), c);
    if go {
        let name = match to {
            To::Painting => "painting",
            To::Picture => "picture",
            To::Vector => "vector",
        };
        app.run("effect.flatten", json!({"ids": ids.iter().map(|i| i.0).collect::<Vec<_>>(), "to": name, "quality": c.quality}));
    }
}
