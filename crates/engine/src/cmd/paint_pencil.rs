//! Painting (G18.8): the vector pencil. What the Pencil makes of a stroke drawn by hand: a few
//! smooth curves fitted to the samples ([`figcraft_paint::fit`]) with the corners kept, a width
//! that follows the pen's pressure (the layer's width profile), a shape closed when the stroke
//! ends where it began, and the size, colour and opacity chosen in the Paint panel
//! (`paint.pencil`). What it leaves is an ordinary vector layer, edited like any other.
//!
//! The canvas shows the stroke in progress from the same pieces ([`drawing`], [`tolerance`],
//! [`closes`], [`widths`]), so the line does not change when the pen is lifted.

use figcraft_color::{Color, Paint};
use figcraft_doc::{WidthPreset, WidthProfile};
use figcraft_geom::{BezPath, Point};
use figcraft_paint::fit::{Fitter, Piece};
use serde_json::{Value, json};

use super::CommandSpec;
use crate::automation::params::color_of;
use crate::cmd::create::frame_at;
use crate::tools::{Gesture, PENCIL_STROKE, ToolId};
use crate::{Result, Session, bad, spec};

/// How far from the hand's samples the fitted line may stray, in screen pixels: the same at
/// every zoom.
pub const TOLERANCE_PX: f64 = 1.5;
/// The narrowest and the widest pencil.
pub const MIN_SIZE: f64 = 0.1;
pub const MAX_SIZE: f64 = 1000.0;
/// A stroke that ends this near its start (screen pixels) is closed.
const CLOSE_PX: f64 = 8.0;
/// The lightest touch still draws this part of the pencil's size.
const LIGHTEST: f64 = 0.08;

/// What the Paint panel chose for the pencil.
#[derive(Clone, Debug, PartialEq)]
pub struct Pencil {
    /// The line's width; with a pen, its width at full pressure.
    pub size: f64,
    /// The line's colour (None: black, or white over something dark).
    pub color: Option<Color>,
    pub opacity: f64,
    /// A stroke that ends where it began becomes a closed shape.
    pub close: bool,
    /// A line drawn without a pen's pressure thins out towards its ends.
    pub taper: bool,
}

impl Default for Pencil {
    fn default() -> Self {
        Pencil { size: PENCIL_STROKE.1, color: None, opacity: 1.0, close: true, taper: false }
    }
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![spec!(
        "paint.pencil",
        "Set the vector pencil",
        "{size? (the line's width, 0.1–1000; with a pen, its width at full pressure), color? (a colour, or null: black, or white over something dark), opacity? (0–1), close? (true: a stroke that ends where it began becomes a closed shape), taper? (true: a line drawn without a pen's pressure thins out towards its ends), inside? (a layer's id: the lines drawn from now on are made inside it, and it stays selected. In a frame, a group or a section: on top of what it holds. Any other layer, a shape, text, a picture: right above it and clipped to it (paint.clip), so they show only where it does. In the app it holds, whatever is selected, until the selection changes or the pencil is put down: then the selected layer is the one drawn inside. null: on the page or the frame under them, as always)}  what the Pencil draws with from now on, as the Paint panel chooses it; with nothing given, says what is set → {size, color, opacity, close, taper, inside (the layer's id, or null)}",
        false,
        pencil
    )]
}

fn pencil(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "paint.pencil";
    let had = s.tool.graybox_pencil.clone();
    let mut set = had.clone().unwrap_or_default();
    let given = |key: &str| p.get(key);
    if let Some(v) = given("size").filter(|v| !v.is_null()) {
        let size = v.as_f64().filter(|v| (MIN_SIZE..=MAX_SIZE).contains(v));
        set.size = size.ok_or_else(|| bad(cmd, "`size` must be a number from 0.1 to 1000"))?;
    }
    match given("color") {
        None => {}
        Some(Value::Null) => set.color = None,
        Some(v) => {
            let color = color_of(v).filter(|c| [c.r, c.g, c.b].iter().all(|v| v.is_finite()));
            let color = color.ok_or_else(|| bad(cmd, "`color` must be a colour (\"#RRGGBB\") or null"))?;
            set.color = Some(Color::new(color.r.clamp(0.0, 1.0), color.g.clamp(0.0, 1.0), color.b.clamp(0.0, 1.0), 1.0));
        }
    }
    if let Some(v) = given("opacity").filter(|v| !v.is_null()) {
        let opacity = v.as_f64().filter(|v| (0.0..=1.0).contains(v));
        set.opacity = opacity.ok_or_else(|| bad(cmd, "`opacity` must be a number from 0 to 1"))?;
    }
    if let Some(v) = given("close").filter(|v| !v.is_null()) {
        set.close = v.as_bool().ok_or_else(|| bad(cmd, "`close` must be true or false"))?;
    }
    if let Some(v) = given("taper").filter(|v| !v.is_null()) {
        set.taper = v.as_bool().ok_or_else(|| bad(cmd, "`taper` must be true or false"))?;
    }
    if let Some(v) = given("inside") {
        super::inside::set(s, cmd, v)?;
    }
    let inside = super::inside::target(s).map(|id| id.0);
    let said = json!({"size": set.size, "color": set.color.map(Color::to_css_hex), "opacity": set.opacity, "close": set.close, "taper": set.taper, "inside": inside});
    // (asking what is set does not set anything, and neither does naming only the layer to draw
    // inside: the Pencil's line stays as it was made)
    let asked = p.as_object().is_none_or(|o| o.keys().all(|k| k == "inside"));
    if !asked || had.is_some() {
        s.tool.graybox_pencil = Some(set);
    }
    Ok(said)
}

/// What the Paint panel chose for the pencil; None when nothing was chosen (the Pencil then draws
/// as it always did: two wide, black or white).
pub fn settings(s: &Session) -> Option<&Pencil> {
    s.tool.graybox_pencil.as_ref()
}

/// The stroke the Pencil is drawing: its samples on the page and the pen's pressure at each.
pub fn drawing(s: &Session) -> Option<(&[Point], &[Option<f32>])> {
    match &s.tool.gesture {
        Gesture::Pencil { points, pressure } if s.tool.tool == ToolId::Pencil => Some((points, pressure)),
        _ => None,
    }
}

/// How far from its samples a stroke drawn at `zoom` may stray, on the page.
pub fn tolerance(zoom: f64) -> f64 {
    TOLERANCE_PX / if zoom.is_finite() { zoom.clamp(1e-4, 1e4) } else { 1.0 }
}

/// Whether a stroke through `points`, drawn at `zoom` with a line `weight` wide, ends where it
/// began: near enough to its start, after going well away from it.
pub fn closes(points: &[Point], zoom: f64, weight: f64) -> bool {
    let (Some(first), Some(last)) = (points.first(), points.last()) else { return false };
    let weight = if weight.is_finite() { weight.clamp(0.0, MAX_SIZE) } else { 0.0 };
    let reach = (CLOSE_PX * tolerance(zoom) / TOLERANCE_PX).max(weight * 0.75);
    if points.len() < 6 || (*last - *first).hypot() > reach {
        return false;
    }
    let step = |w: &[Point]| match w {
        [a, b] => (*b - *a).hypot(),
        _ => 0.0,
    };
    let long: f64 = points.windows(2).map(step).sum();
    let away = points.iter().map(|p| (*p - *first).hypot()).fold(0.0, f64::max);
    long >= reach * 6.0 && away >= reach * 2.0
}

/// A stroke as the Pencil leaves it.
pub struct Drawn {
    pub pieces: Vec<Piece>,
    pub closed: bool,
}

/// The line fitted to a stroke through `points` drawn at `zoom` with a line `weight` wide; closed
/// when it ends where it began and `may_close`. None when the stroke has no length.
pub fn drawn(points: &[Point], zoom: f64, weight: f64, may_close: bool) -> Option<Drawn> {
    let mut fitter = Fitter::new(tolerance(zoom));
    for p in points {
        fitter.push([p.x, p.y]);
    }
    if may_close && closes(points, zoom, weight) {
        let pieces = fitter.closed();
        if !pieces.is_empty() {
            return Some(Drawn { pieces, closed: true });
        }
    }
    let pieces = fitter.pieces();
    (!pieces.is_empty()).then_some(Drawn { pieces, closed: false })
}

/// The pieces as a path.
fn path_of(drawn: &Drawn) -> BezPath {
    let mut path = BezPath::new();
    let at = |p: [f64; 2]| Point::new(p[0], p[1]);
    for (k, piece) in drawn.pieces.iter().enumerate() {
        if k == 0 {
            path.move_to(at(piece.from));
        }
        if piece.line {
            path.line_to(at(piece.to));
        } else {
            path.curve_to(at(piece.c1), at(piece.c2), at(piece.to));
        }
    }
    if drawn.closed {
        path.close_path();
    }
    path
}

/// The pen's pressure along a stroke as a width profile's points `[t, scale]`: `t` by length
/// along the stroke, `scale` times the line's width. None when no sample has pressure (a mouse:
/// a line as wide all along).
///
/// With the Paint panel's pencil (`own`) the line is its size at full pressure and thinner the
/// lighter the touch; otherwise as the Pencil always was: its width at medium pressure, from a
/// tenth to twice it. The pressure is smoothed a little and only the points where the width
/// changes its course are kept, at most [`WidthProfile::MAX_POINTS`]. A closed stroke comes back
/// to the width it began with.
pub fn widths(points: &[Point], pressure: &[Option<f32>], closed: bool, own: bool) -> Option<Vec<[f64; 2]>> {
    let known = |i: usize| pressure.get(i).copied().flatten().filter(|p| p.is_finite()).map(|p| f64::from(p).clamp(0.0, 1.0));
    let first_known = (0..points.len()).find_map(known)?;
    // Each sample's place along the stroke and its pressure (one that has none: the one before's).
    let mut at: Vec<[f64; 2]> = Vec::with_capacity(points.len() + 1);
    let (mut so_far, mut last) = (0.0, first_known);
    for (i, p) in points.iter().enumerate() {
        if let Some(before) = i.checked_sub(1).and_then(|j| points.get(j)) {
            let step = (*p - *before).hypot();
            if !step.is_finite() {
                return None;
            }
            so_far += step;
        }
        last = known(i).unwrap_or(last);
        at.push([so_far, last]);
    }
    if closed && let (Some(first), Some(end)) = (points.first(), points.last()) {
        so_far += (*first - *end).hypot();
        at.push([so_far, at.first().map_or(last, |a| a[1])]);
    }
    if !(so_far.is_finite() && so_far > 0.0) {
        return None;
    }
    // (to four places: a pen's pressure is not finer, and the file stays readable)
    let scale = |p: f64| ((if own { p.max(LIGHTEST) } else { (p / 0.5).clamp(0.1, 2.0) }) * 1e4).round() / 1e4;
    // Smoothed a little (the ends as they are), each place once.
    let mut line: Vec<[f64; 2]> = Vec::with_capacity(at.len());
    for (i, here) in at.iter().enumerate() {
        let near = (i.checked_sub(1).and_then(|j| at.get(j)), at.get(i + 1));
        let p = match near {
            (Some(a), Some(b)) => (a[1] + 2.0 * here[1] + b[1]) / 4.0,
            _ => here[1],
        };
        let t = here[0] / so_far;
        match line.last_mut() {
            Some(l) if t <= l[0] => l[1] = scale(p),
            _ => line.push([t, scale(p)]),
        }
    }
    // Only the points the width changes its course at: more is let go while they are too many.
    let mut within = if own { 0.02 } else { 0.04 };
    let mut kept = course(&line, within);
    for _ in 0..24 {
        if kept.len() <= WidthProfile::MAX_POINTS {
            break;
        }
        within *= 1.5;
        kept = course(&line, within);
    }
    kept.truncate(WidthProfile::MAX_POINTS);
    Some(kept)
}

/// How wide the line of a stroke is along its way: the pen's pressure ([`widths`]); without one,
/// thinner towards its ends when the pencil tapers (`set`; not a closed shape, which has no
/// ends); else none: as wide all along.
pub fn profile(points: &[Point], pressure: &[Option<f32>], closed: bool, set: Option<&Pencil>) -> Option<WidthProfile> {
    if let Some(pressed) = widths(points, pressure, closed, set.is_some()) {
        return Some(WidthProfile::new(pressed.iter().map(|p| (p[0], p[1]))));
    }
    (set.is_some_and(|s| s.taper) && !closed).then(|| WidthPreset::Taper.profile()).flatten()
}

/// The points of `line` (`[t, value]`, by `t`) that a line through the kept ones would miss by
/// more than `within` (Ramer, Douglas and Peucker's way, by value).
fn course(line: &[[f64; 2]], within: f64) -> Vec<[f64; 2]> {
    let Some(last) = line.len().checked_sub(1) else { return Vec::new() };
    let mut keep = vec![false; line.len()];
    for k in [0, last] {
        if let Some(slot) = keep.get_mut(k) {
            *slot = true;
        }
    }
    let mut todo = vec![(0, last)];
    while let Some((a, b)) = todo.pop() {
        let (Some(from), Some(to)) = (line.get(a), line.get(b)) else { continue };
        let (mut worst, mut at) = (within, None);
        for (i, p) in line.iter().enumerate().take(b).skip(a + 1) {
            let span = to[0] - from[0];
            let on = if span > 0.0 { from[1] + (to[1] - from[1]) * (p[0] - from[0]) / span } else { from[1] };
            let off = (p[1] - on).abs();
            if off > worst {
                (worst, at) = (off, Some(i));
            }
        }
        if let Some(i) = at {
            if let Some(slot) = keep.get_mut(i) {
                *slot = true;
            }
            todo.push((a, i));
            todo.push((i, b));
        }
    }
    line.iter().zip(&keep).filter(|(_, k)| **k).map(|(p, _)| *p).collect()
}

/// Makes the layer of a stroke the Pencil drew through `points` (on the page), `pressure` the
/// pen's at each; `auto` is the colour it has when none was chosen. One undo step.
pub(crate) fn finish(s: &mut Session, points: &[Point], pressure: &[Option<f32>], auto: Color) -> Result<()> {
    let set = s.tool.graybox_pencil.clone();
    let zoom = s.ds()?.view.zoom;
    let weight = set.as_ref().map_or(PENCIL_STROKE.1, |p| p.size);
    let Some(drawn) = drawn(points, zoom, weight, set.as_ref().is_none_or(|p| p.close)) else { return Ok(()) };
    let page = s.page()?;
    // Inside the layer set (G18.10); else in the frame under its start, or on the page.
    let home = super::inside::target(s).and_then(|target| super::inside::home(s.doc().ok()?, target));
    let parent = match &home {
        Some(home) => home.parent,
        None => frame_at(s.doc()?, page, points.first().copied().unwrap_or_default(), &[]).unwrap_or(page),
    };
    let mut path = path_of(&drawn);
    // (a layer made in a group is placed in the space of the frame the group is in: `node.create`)
    let doc = s.doc()?;
    let follows = doc.node(parent).is_some_and(|p| p.kind.bounds_follow_children());
    let space = if follows { doc.world_transform(parent) * doc.frame_relative(parent).inverse() } else { doc.world_transform(parent) };
    path.apply_affine(space.inverse());
    let mut paint = Paint::solid(set.as_ref().and_then(|p| p.color).unwrap_or(auto));
    paint.opacity = set.as_ref().map_or(1.0, |p| p.opacity as f32);
    let stroke = serde_json::to_value(&paint).unwrap_or_else(|_| json!(auto.to_css_hex()));
    let mut props = json!({
        "fills": [],
        "strokes": [stroke],
        "strokeWeight": weight,
        "strokeCap": "round",
        "strokeJoin": "round",
        "strokeAlign": "center",
    });
    if let (Some(profile), Some(o)) = (profile(points, pressure, drawn.closed, set.as_ref()), props.as_object_mut()) {
        let along: Vec<[f64; 2]> = profile.points.iter().map(|p| [p.t, p.scale]).collect();
        o.insert("widthProfile".to_string(), json!(along));
    }
    if let (Some(brush), Some(o)) = (&s.tool.pencil_brush, props.as_object_mut()) {
        o.insert("brush".to_string(), serde_json::to_value(brush).unwrap_or_default());
    }
    let mut make = json!({"type": "vector", "path": path.to_svg(), "closed": drawn.closed, "parent": parent, "name": "Vector"});
    if let (Some(home), Some(o), Some(props)) = (&home, make.as_object_mut(), props.as_object_mut()) {
        // (the layer it is drawn inside stays selected: the next line goes there too)
        o.insert("select".to_string(), json!(false));
        if let Some(index) = home.index {
            o.insert("index".to_string(), json!(index));
        }
        if home.clip {
            props.insert("pluginData".to_string(), json!({figcraft_paint::layer::CLIP_KEY: "1"}));
        }
        if home.absolute {
            props.insert("absolute".to_string(), json!(true));
        }
    }
    if let Some(o) = make.as_object_mut() {
        o.insert("props".to_string(), props);
    }
    let made = s.execute("node.create", &make)?;
    let line = made.get("id").and_then(crate::automation::params::id_of);
    super::inside::made(s, line.filter(|_| home.is_none()));
    Ok(())
}
