//! The colour panel pinned to the Design panel while painting (G20.4), as Procreate's and
//! Photoshop's colour panels stay open beside the canvas. "Pin to the sidebar" in the colour
//! picker (or `paint.color.pin`) docks it at the top of the Design panel: the colour square, the
//! hue, the colour fields, the file's colour styles and variables and the recent colours, always
//! there while Paint is on. Its X (or the command again) gives it back to the pill's colour button.
//! Whether it is pinned is kept with the person's settings.

use egui::{CornerRadius, Id, Rect, Sense, Stroke, Ui, pos2, vec2};
use figcraft_color::{Color, Hsb, Paint};

use crate::FigApp;
use crate::colorpicker::PickerTarget;
use crate::game::pixel::colors::PAINT;
use crate::icons::Icon;
use crate::theme::Tokens;
use crate::widgets;

/// Where it is kept among the person's settings (with the brushes').
const SETTINGS: &str = "graybox.paint";
const KEY: &str = "colorPinned";

/// Whether the colour panel is pinned.
pub(crate) fn pinned(app: &FigApp) -> bool {
    app.session.prefs.plugin_settings.get(SETTINGS).and_then(|m| m.get(KEY)).and_then(serde_json::Value::as_bool).unwrap_or(false)
}

/// Pins the colour panel or lets it go, kept with the person's settings.
pub(crate) fn set_pinned(app: &mut FigApp, on: bool) {
    if pinned(app) == on {
        return;
    }
    app.session.prefs.plugin_settings.entry(SETTINGS.to_string()).or_default().insert(KEY.to_string(), serde_json::json!(on));
    app.session.prefs_unsaved = true;
    // (the floating picker of the same colour closes: it is in the panel now)
    if on && app.ui.picker == Some(PickerTarget::Pixel { which: PAINT }) {
        crate::colorpicker::close(app);
    }
}

/// The `paint.color.pin` request: `on`, or the other way round.
pub(crate) fn request(app: &mut FigApp, data: &serde_json::Value) {
    let on = data["on"].as_bool().unwrap_or(!pinned(app));
    set_pinned(app, on);
}

/// The pill's colour button: opens the colour picker, or, while the colour panel is pinned, shows
/// the Design panel where it is.
pub(crate) fn control(app: &mut FigApp, resp: &egui::Response) {
    if !pinned(app) {
        app.picker_control(PickerTarget::Pixel { which: PAINT }, resp);
    } else if resp.clicked() {
        app.ui.right_tab = crate::RightTab::Design;
    }
}

/// In the colour picker of the paint colour: the button that pins it to the Design panel.
pub(crate) fn pin_button(app: &mut FigApp, ui: &mut Ui, t: &Tokens) {
    crate::game::pixel::panel::padded(ui, |ui| {
        if crate::game::pixel::panel::text_button(ui, "Pin to the sidebar", "Keep this colour panel open in the Design panel while painting", t, true)
        {
            app.run("paint.color.pin", serde_json::json!({"on": true}));
        }
    });
}

/// Draws the pinned colour panel while Paint is on. True when it drew.
pub(crate) fn section(app: &mut FigApp, ui: &mut Ui) -> bool {
    if !pinned(app) || !(super::active(app) || super::vector_active(app)) {
        return false;
    }
    let t = Tokens::get(ui.ctx());
    if widgets::section_header(ui, "Colour", &[(Icon::Close, "Unpin: the colour opens from the pill's colour button again")], false).is_some() {
        app.run("paint.color.pin", serde_json::json!({"on": false}));
        return true;
    }
    let [r, g, b] = app.paint.color;
    let color = Color::from_rgba8(r, g, b, 255);
    let hsb_id = Id::unique("graybox_paint_pinned_hsb");
    // (the hue is kept while the colour is grey, where the colour alone doesn't say it)
    let mut hsb = ui
        .data(|d| d.get_temp::<(f32, f32, f32, [u8; 4])>(hsb_id))
        .filter(|(_, _, _, rgba)| *rgba == color.to_rgba8())
        .map(|(h, s, b, _)| Hsb { h, s, b })
        .unwrap_or_else(|| Hsb::from_color(color));
    let side = (ui.available_width() - widgets::PAD - widgets::PAD_RIGHT).clamp(80.0, 240.0);
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), side + 4.0), Sense::hover());
    let square = Rect::from_min_size(pos2(row.min.x + widgets::PAD, row.min.y + 4.0), vec2(side, side));
    let (c1, d1) = crate::colorpicker::sv_square(ui, square, &mut hsb);
    ui.painter().rect_stroke(square, CornerRadius::same(2), Stroke::new(1.0, t.border), egui::StrokeKind::Outside);
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
    let hue = Rect::from_min_max(pos2(row.min.x + widgets::PAD + 6.0, row.min.y + 8.0), pos2(row.min.x + widgets::PAD + side - 6.0, row.max.y - 8.0));
    let (c2, d2) = crate::colorpicker::hue_slider(ui, hue, &mut hsb);
    let mut next = hsb.to_color().with_alpha(1.0);
    let (mut changed, mut done) = (c1 || c2, d1 || d2);
    if let Some((c, d)) = crate::colorpicker::model_fields(ui, next) {
        next = c.with_alpha(1.0);
        hsb = Hsb::from_color(next);
        changed = true;
        done |= d;
    }
    ui.data_mut(|d| d.insert_temp(hsb_id, (hsb.h, hsb.s, hsb.b, next.to_rgba8())));
    if changed {
        crate::game::pixel::colors::picker_write(app, PAINT, &Paint::solid(next), !done);
    }
    if done && changed {
        remember(app, next);
    }
    ui.add_space(4.0);
    // the file's colour styles and variables, and the painting's own colours
    crate::game::pixel::colors::picker_rows(app, ui, PAINT, &t);
    recent(app, ui, &t);
    ui.add_space(6.0);
    true
}

/// The recent colours, a click paints with one.
fn recent(app: &mut FigApp, ui: &mut Ui, t: &Tokens) {
    let colors: Vec<Color> = app.session.recent_colors.iter().take(16).copied().collect();
    if colors.is_empty() {
        return;
    }
    ui.horizontal(|ui| {
        ui.add_space(widgets::PAD);
        widgets::label(ui, "Recent", t.text_secondary);
    });
    let mut picked = None;
    crate::game::pixel::panel::padded(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            for c in &colors {
                if widgets::swatch(ui, &Paint::solid(*c), 14.0).on_hover_text(c.to_hex()).clicked() {
                    picked = Some(*c);
                }
            }
        });
    });
    if let Some(c) = picked {
        crate::game::pixel::colors::picker_write(app, PAINT, &Paint::solid(c.with_alpha(1.0)), false);
    }
}

/// `c` first among the recent colours (as the picker keeps them).
fn remember(app: &mut FigApp, c: Color) {
    app.session.recent_colors.retain(|x| x.to_rgba8() != c.to_rgba8());
    app.session.recent_colors.insert(0, c);
    app.session.recent_colors.truncate(16);
}
