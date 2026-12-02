//! The colour panel pinned while painting (G20.4), driven as a person would: the pill's colour
//! button opens the picker, "Pin to the sidebar" docks it at the top of the Design panel, a click
//! in its colour square paints with that colour, and its X gives it back to the pill.

use figcraft_engine::Session;
use serde_json::json;

use super::super::colour;
use super::{Ui, button, click, frames, open, painting};
use crate::colorpicker::PickerTarget;
use crate::game::pixel::colors::PAINT;

const UNPIN: &str = "Unpin: the colour opens from the pill's colour button again";

/// Whether a button called `label` is on screen, as a screen reader finds it.
fn shown(u: &mut Ui, label: &str) -> bool {
    u.ctx.enable_accesskit();
    u.frame(vec![]);
    let out = u.frame_output(vec![]);
    let nodes = out.platform_output.accesskit_update.map(|a| a.nodes).unwrap_or_default();
    nodes.iter().any(|(_, n)| n.role() == egui::accesskit::Role::Button && n.label() == Some(label))
}

#[test]
fn the_colour_picker_pins_to_the_sidebar_paints_from_there_and_unpins() {
    let (mut u, _fake, p) = painting(200, 100);
    open(&mut u, p);
    u.app.paint.color = [200, 30, 30];
    // the pill's colour button opens the picker, which offers to be pinned
    let colour = button(&mut u, "Colour");
    click(&mut u, colour);
    frames(&mut u, 2);
    assert_eq!(u.app.ui.picker, Some(PickerTarget::Pixel { which: PAINT }), "the picker is open");
    let pin = button(&mut u, "Pin to the sidebar");
    click(&mut u, pin);
    frames(&mut u, 2);
    assert!(colour::pinned(&u.app), "pinned");
    assert_eq!(u.app.ui.picker, None, "the floating picker closed: it is in the panel now");
    assert_eq!(u.app.session.prefs.plugin_settings["graybox.paint"]["colorPinned"], json!(true), "kept with the settings");
    // the pill's colour button no longer opens a picker over the canvas
    click(&mut u, colour);
    frames(&mut u, 2);
    assert_eq!(u.app.ui.picker, None);
    // a click near the colour square's top left corner (under the section's title, at the
    // Layers rows' eye): almost white
    let x = button(&mut u, UNPIN);
    let hide = format!("Hide {}", u.app.session.doc().unwrap().node(p).unwrap().name);
    let eye = button(&mut u, &hide);
    click(&mut u, egui::pos2(eye.x, x.y + 34.0));
    frames(&mut u, 1);
    let [r, g, b] = u.app.paint.color;
    assert!(r > 200 && g > 200 && b > 200, "the square paints with its colour: {:?}", [r, g, b]);
    // its X gives it back to the pill
    let x = button(&mut u, UNPIN);
    click(&mut u, x);
    frames(&mut u, 2);
    assert!(!colour::pinned(&u.app));
    let colour = button(&mut u, "Colour");
    click(&mut u, colour);
    frames(&mut u, 2);
    assert_eq!(u.app.ui.picker, Some(PickerTarget::Pixel { which: PAINT }), "the button opens the picker again");
}

#[test]
fn the_pin_is_kept_between_launches_and_shows_only_while_painting() {
    let (mut u, _fake, p) = painting(200, 100);
    u.app.run("paint.color.pin", json!({"on": true}));
    frames(&mut u, 2);
    assert!(colour::pinned(&u.app));
    assert!(!shown(&mut u, UNPIN), "only while painting");
    open(&mut u, p);
    assert!(shown(&mut u, UNPIN), "shown while painting");
    // the next start, with the same settings
    let mut s = Session::new();
    s.prefs = u.app.session.prefs.clone();
    let next = Ui::new(s);
    assert!(colour::pinned(&next.app));
    // the command with no `on` turns it the other way
    u.app.run("paint.color.pin", json!({}));
    frames(&mut u, 1);
    assert!(!colour::pinned(&u.app));
    assert!(!shown(&mut u, UNPIN));
}
