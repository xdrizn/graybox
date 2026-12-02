//! Graybox (G22): the Paper effect's fields in the Design panel's effect settings: Scale and
//! Contrast, the opacity range (its thinnest and fullest patches), Colour variation and Seed.

use egui::{Id, Ui};
use figcraft_doc::Paper;

use crate::FigApp;
use crate::right::row;
use crate::widgets::{self, FieldEdit, Lead};

/// Applies a field's edit: (app, the edit, how the typed value lands on the effect).
pub(crate) type Edit<'a> = dyn Fn(&mut FigApp, Option<FieldEdit>, &dyn Fn(f64) -> Paper) + 'a;

/// One Paper field: (key, label, value shown, suffix, step, how a typed value lands).
type Field<'a> = (&'a str, &'a str, f64, &'a str, f64, &'a dyn Fn(&mut Paper, f64));

/// Paper `p`'s fields, of effect `i`, two a row.
pub(crate) fn fields(app: &mut FigApp, ui: &mut Ui, i: usize, p: &Paper, edit: &Edit<'_>) {
    let pct = |v: f64| (v * 100.0).round();
    let unit = |v: f64| (v / 100.0).clamp(0.0, 1.0);
    let rows: [[Field<'_>; 2]; 3] = [
        [
            ("scale", "Scale", p.scale, "", 1.0, &|q, v| q.scale = v.clamp(Paper::MIN_SCALE, Paper::MAX_SCALE)),
            ("contrast", "Contrast", pct(p.contrast), "%", 1.0, &|q, v| q.contrast = unit(v)),
        ],
        [
            ("opacityMin", "Opacity", pct(p.opacity_min), "%", 1.0, &|q, v| q.opacity_min = unit(v)),
            ("opacityMax", "to", pct(p.opacity_max), "%", 1.0, &|q, v| q.opacity_max = unit(v)),
        ],
        [
            ("colorVariation", "Colour", pct(p.color_variation), "%", 1.0, &|q, v| q.color_variation = unit(v)),
            ("seed", "Seed", f64::from(p.seed), "", 1.0, &|q, v| q.seed = v.round().clamp(0.0, f64::from(u32::MAX)) as u32),
        ],
    ];
    let tips = [
        ["How large the patches are", "How much lighter and darker the patches get"],
        ["Opacity of the thinnest patches", "Opacity of the fullest patches"],
        ["How far the patches' colour wanders from the layer's own", "Another seed draws other patches"],
    ];
    for (pair, tip) in rows.iter().zip(tips) {
        row(ui, 32.0, |ui| {
            let half = widgets::col_width(ui.available_width());
            for ((key, label, value, suffix, step, land), tip) in pair.iter().zip(tip) {
                let r =
                    ui.scope(|ui| widgets::number_field(ui, Id::unique(("paper", *key, i)), Lead::Text(label), Some(*value), suffix, half, *step));
                r.response.on_hover_text(tip);
                edit(app, r.inner, &|v| {
                    let mut q = p.clone();
                    land(&mut q, v);
                    q
                });
            }
        });
    }
}
