//! Graybox: Stroke settings ▸ Brush: the settings of the vector brushes (G23) and the taper.
//!
//! - **Organic** (0% clean and straight, 100% rough) and **Grain** (paper grain; on the dry brush,
//!   how dry it gets).
//! - **Pressure**: how much the width follows the pen's pressure (the width profile) and the
//!   brush's own swell; 100% is as drawn. **Seed**: another pattern of the same look.
//! - **Thin the ends (taper)**, with how long the start and end thin, and **Fade start / end**:
//!   how much of each end breaks up into fine dots.
//! - **Nib angle** (Calligraphy).
//! - On closed shapes: whether the ends show where they meet, and where (0–100% along the shape).
//!
//! The older brushes files may still use (Ribbon, Marker, Chalk…) show only the taper rows.

use egui::{Id, Ui};
use figcraft_doc::{Brush, NodeId};
use serde_json::json;

use crate::FigApp;
use crate::widgets::{self, Lead};

/// The panel's row layout: a row `h` tall with the section's margins, its controls added by the
/// closure.
pub(crate) type RowFn<'a> = &'a dyn Fn(&mut Ui, f32, &mut dyn FnMut(&mut Ui));

/// The brush rows for brush `b` on layers `ids`.
pub(crate) fn rows(app: &mut FigApp, ui: &mut Ui, ids: &[NodeId], b: &Brush, panel_w: f32, row: RowFn) {
    let half = widgets::col_width(panel_w);
    let with = |f: &dyn Fn(&mut Brush)| {
        let mut nb = b.clone();
        f(&mut nb);
        serde_json::to_value(nb.sanitized()).unwrap_or_default()
    };
    let own = figcraft_pathops::organic::kit::own(&b.preset);
    let pct = |v: f64| (v * 100.0).round();
    if let Some((organic, grain)) = own {
        widgets::sublabels(ui, "Organic", Some("Grain"));
        row(ui, 32.0, &mut |ui| {
            let e = widgets::number_field(
                ui,
                Id::unique("brush_organic"),
                Lead::Named("Organic"),
                Some(pct(b.organic.unwrap_or(organic))),
                "%",
                half,
                1.0,
            );
            app.field(ids, "brush", e, |v| with(&|nb| nb.organic = Some(v / 100.0)));
            let e = widgets::number_field(ui, Id::unique("brush_grain"), Lead::Named("Grain"), Some(pct(b.grain.unwrap_or(grain))), "%", half, 1.0);
            app.field(ids, "brush", e, |v| with(&|nb| nb.grain = Some(v / 100.0)));
        });
        widgets::sublabels(ui, "Pressure", Some("Seed"));
        row(ui, 32.0, &mut |ui| {
            let e =
                widgets::number_field(ui, Id::unique("brush_pressure"), Lead::Named("Pressure"), Some(pct(b.pressure_or_default())), "%", half, 1.0);
            app.field(ids, "brush", e, |v| with(&|nb| nb.pressure = Some(v / 100.0)));
            let e = widgets::number_field(ui, Id::unique("brush_seed"), Lead::Named("Seed"), Some(f64::from(b.seed)), "", half, 1.0);
            app.field(ids, "brush", e, |v| with(&|nb| nb.seed = v.clamp(0.0, f64::from(u32::MAX)).round() as u32));
        });
    }
    let mut toggled = false;
    row(ui, 32.0, &mut |ui| toggled = widgets::checkbox(ui, b.taper, "Thin the ends (taper)"));
    if toggled {
        app.run("node.set", json!({"ids": ids, "props": {"brush": with(&|nb| nb.taper = !nb.taper)}}));
    }
    if b.taper {
        let (start, end) = figcraft_pathops::organic::taper_of(b);
        widgets::sublabels(ui, "Thin start", Some("Thin end"));
        row(ui, 32.0, &mut |ui| {
            let e = widgets::number_field(ui, Id::unique("brush_taper_start"), Lead::Named("Thin start"), Some(pct(start)), "%", half, 1.0);
            app.field(ids, "brush", e, |v| with(&|nb| nb.taper_start = Some(v / 100.0)));
            let e = widgets::number_field(ui, Id::unique("brush_taper_end"), Lead::Named("Thin end"), Some(pct(end)), "%", half, 1.0);
            app.field(ids, "brush", e, |v| with(&|nb| nb.taper_end = Some(v / 100.0)));
        });
    }
    if own.is_none() {
        return;
    }
    widgets::sublabels(ui, "Fade start", Some("Fade end"));
    row(ui, 32.0, &mut |ui| {
        let e = widgets::number_field(
            ui,
            Id::unique("brush_fade_start"),
            Lead::Named("Fade start"),
            Some(pct(b.fade_start.unwrap_or(0.0))),
            "%",
            half,
            1.0,
        );
        app.field(ids, "brush", e, |v| with(&|nb| nb.fade_start = Some(v / 100.0)));
        let e =
            widgets::number_field(ui, Id::unique("brush_fade_end"), Lead::Named("Fade end"), Some(pct(b.fade_end.unwrap_or(0.0))), "%", half, 1.0);
        app.field(ids, "brush", e, |v| with(&|nb| nb.fade_end = Some(v / 100.0)));
    });
    if b.preset == "nib" {
        widgets::sublabels(ui, "Nib angle", None);
        row(ui, 32.0, &mut |ui| {
            let e = widgets::number_field(
                ui,
                Id::unique("brush_nib_angle"),
                Lead::Named("Nib angle"),
                Some(b.angle.unwrap_or(40.0).round()),
                "°",
                half,
                1.0,
            );
            app.field(ids, "brush", e, |v| with(&|nb| nb.angle = Some(v)));
        });
    }
    // Closed shapes: where the ends meet, or an even loop.
    let closed = app.session.doc().is_ok_and(|d| ids.iter().any(|i| d.node(*i).is_some_and(figcraft_doc::geometry::is_closed)));
    if !closed {
        return;
    }
    let mut toggled = false;
    row(ui, 32.0, &mut |ui| toggled = widgets::checkbox(ui, b.loop_ends, "Closed shapes: show the ends"));
    if toggled {
        app.run("node.set", json!({"ids": ids, "props": {"brush": with(&|nb| nb.loop_ends = !nb.loop_ends)}}));
    }
    if b.loop_ends {
        widgets::sublabels(ui, "Ends meet at", None);
        row(ui, 32.0, &mut |ui| {
            let at = b.seam.map(pct);
            let e = widgets::number_field_or(ui, Id::unique("brush_seam"), at, "Longest side", half, 1.0);
            app.field(ids, "brush", e, |v| with(&|nb| nb.seam = Some(v / 100.0)));
        });
    }
}

/// The brushes' names (`figcraft_pathops::brush::PRESETS`), shown through `tr` by the Brush menu
/// and by the menu's label for a layer that still has one of the older brushes.
#[allow(dead_code)]
const PRESET_LABELS: [&str; 6] = [
    crate::i18n::tr_noop("Brush pen"),
    crate::i18n::tr_noop("Dry brush"),
    crate::i18n::tr_noop("Chalk"),
    crate::i18n::tr_noop("Smooth"),
    crate::i18n::tr_noop("Calligraphy"),
    crate::i18n::tr_noop("Charcoal"),
];
