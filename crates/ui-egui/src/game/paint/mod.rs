//! Graybox painting (G18): a paint layer painted in place on the canvas, live.
//!
//! The brush renderer (`figcraft-paint-gpu`: ProCraft's engine on a GPU device of its own) holds the
//! open layer. Each frame the samples the pointer brought are painted there, the box they changed
//! is read back and put in the picture drawn over the canvas, so the stroke shows under the pointer
//! while it is drawn. When the stroke ends, its box goes into the document with `paint.put` (one
//! undo step); an undo, a redo or anything else that changes the layer's tiles is sent back to the
//! renderer. The renderer takes seconds to start the first time: it starts in the background when
//! a file with a paint layer is open or Paint mode is entered, and strokes drawn before it is ready
//! are kept, shown as plain lines and painted in order once it is. In the browser build there is
//! no renderer: paint layers show there, read-only.

use std::sync::Arc;

use egui::Pos2;
use figcraft_doc::{Document, NodeId};
use figcraft_geom::{Affine, Point};
use figcraft_paint::layer::KEY;
use figcraft_paint::{Mask, PaintLayer, Rect, Stroke};
use web_time::Instant;

use crate::FigApp;

mod board;
mod brushes;
mod colour;
mod draw;
mod dress;
mod float;
mod inplace;
mod input;
mod layers;
mod panel;
mod pen;
mod resolution;
mod select;
mod stack;
mod steady;
#[cfg(test)]
mod tests;
mod touched;
mod vector;

pub(crate) use board::{Board, Progress, Studio};
pub(crate) use draw::draw;
pub(crate) use input::{alt_wheel, input, key, off_canvas};
pub(crate) use layers::{Riders, drop_above, is_painting, listed_under, row_mark};
pub(crate) use panel::{section, toolbar};
pub(crate) use resolution::export_hint;
pub(crate) use select::{copied, forget_copy, paste_events};

/// The inks a brush starts with, before a colour is chosen.
const INK_DARK: [u8; 3] = [0x1b, 0x1d, 0x29];
const INK_LIGHT: [u8; 3] = [0xf2, 0xf2, 0xf2];
/// The widest a brush is set to here, in the layer's pixels.
pub(crate) const MAX_BRUSH: f32 = 1000.0;
/// How unlike the pixel clicked a fill's area may be until it is set: a flat area with its soft
/// edge, not the next colour.
const DEFAULT_TOLERANCE: f32 = 0.1;
/// How long the picture drawn over the canvas waits for the canvas's own picture to follow a
/// change of what it hides, at most.
const CATCH_UP: std::time::Duration = std::time::Duration::from_millis(1000);

/// Whether Paint mode is on and what it paints.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    #[default]
    Off,
    /// On with no paint layer yet: a click or a drag on the canvas makes one.
    New,
    Edit(NodeId),
}

/// What the mode switcher's Paint draws with: brushes on a paint layer, or the vector pencil.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Kind {
    #[default]
    Pixel,
    Vector,
}

/// Paint mode's tools.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tool {
    #[default]
    Brush,
    Eraser,
    /// Drags the paint that is there along with the brush.
    Smudge,
    /// Pours the colour into the area clicked.
    Fill,
    /// Takes the colour the page shows under the pointer.
    Eyedropper,
    /// Selects a rectangle, an ellipse, what a freehand line goes round, or the area of one
    /// colour (G18.7).
    Marquee,
    Ellipse,
    Lasso,
    Wand,
    /// Moves, scales and turns what is selected (the whole painting with nothing selected).
    Move,
}

impl Tool {
    pub(crate) const ALL: [Tool; 10] =
        [Tool::Brush, Tool::Eraser, Tool::Smudge, Tool::Fill, Tool::Eyedropper, Tool::Marquee, Tool::Ellipse, Tool::Lasso, Tool::Wand, Tool::Move];
    /// The tools as the pill lays them out: each has a button of its own, but the four that
    /// select share one (it shows the one used last; a click on it while one of them is in hand
    /// takes the next).
    pub(crate) const SLOTS: [&'static [Tool]; 7] = [
        &[Tool::Brush],
        &[Tool::Eraser],
        &[Tool::Smudge],
        &[Tool::Fill],
        &[Tool::Eyedropper],
        &[Tool::Marquee, Tool::Ellipse, Tool::Lasso, Tool::Wand],
        &[Tool::Move],
    ];

    /// Its name in the `paint.brush` command.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Tool::Brush => "brush",
            Tool::Eraser => "eraser",
            Tool::Smudge => "smudge",
            Tool::Fill => "fill",
            Tool::Eyedropper => "eyedropper",
            Tool::Marquee => "marquee",
            Tool::Ellipse => "ellipse",
            Tool::Lasso => "lasso",
            Tool::Wand => "wand",
            Tool::Move => "move",
        }
    }

    pub(crate) fn named(name: &str) -> Option<Tool> {
        Tool::ALL.into_iter().find(|t| t.name() == name)
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Tool::Brush => "Brush",
            Tool::Eraser => "Eraser",
            Tool::Smudge => "Smudge",
            Tool::Fill => "Fill",
            Tool::Eyedropper => "Eyedropper",
            Tool::Marquee => "Rectangle selection",
            Tool::Ellipse => "Ellipse selection",
            Tool::Lasso => "Freehand selection",
            Tool::Wand => "Automatic selection",
            Tool::Move => "Move and transform",
        }
    }

    /// Its key (the same letters as Pixel mode's pencil, eraser, bucket, eyedropper, marquee,
    /// lasso, wand and move).
    pub(crate) fn key(self) -> &'static str {
        match self {
            Tool::Brush => "B",
            Tool::Eraser => "E",
            Tool::Smudge => "S",
            Tool::Fill => "G",
            Tool::Eyedropper => "I",
            Tool::Marquee => "M",
            Tool::Ellipse => "Shift+M",
            Tool::Lasso => "Q",
            Tool::Wand => "W",
            Tool::Move => "V",
        }
    }

    pub(crate) fn icon(self) -> crate::icons::Icon {
        use crate::icons::Icon;
        match self {
            Tool::Brush => Icon::PaintBrush,
            Tool::Eraser => Icon::Eraser,
            Tool::Smudge => Icon::Smudge,
            Tool::Fill => Icon::PaintBucket,
            Tool::Eyedropper => Icon::Eyedropper,
            Tool::Marquee => Icon::Marquee,
            Tool::Ellipse => Icon::SelectEllipse,
            Tool::Lasso => Icon::Lasso,
            Tool::Wand => Icon::MagicWand,
            Tool::Move => Icon::Move,
        }
    }

    /// Which tip it draws its strokes with (none: it draws no stroke).
    fn tip(self) -> Option<usize> {
        match self {
            Tool::Brush => Some(0),
            Tool::Eraser => Some(1),
            Tool::Smudge => Some(2),
            Tool::Fill | Tool::Eyedropper | Tool::Marquee | Tool::Ellipse | Tool::Lasso | Tool::Wand | Tool::Move => None,
        }
    }

    /// Whether it makes a selection.
    pub(crate) fn selects(self) -> bool {
        matches!(self, Tool::Marquee | Tool::Ellipse | Tool::Lasso | Tool::Wand)
    }

    /// Which button of the pill it is ([`Tool::SLOTS`]).
    #[cfg(test)]
    pub(crate) fn slot(self) -> usize {
        Tool::SLOTS.iter().position(|s| s.contains(&self)).unwrap_or(0)
    }

    /// Whether it draws strokes.
    pub(crate) fn strokes(self) -> bool {
        self.tip().is_some()
    }
}

/// What a tool draws its strokes with. The brush, the eraser and the smudge each keep their own.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Tip {
    /// The brush's name in the library ("": the default one).
    pub(crate) brush: String,
    /// Its width in the layer's pixels.
    pub(crate) size: f32,
    /// How much of the stroke shows, 0 to 1 (the smudge: how strongly it drags).
    pub(crate) opacity: f32,
}

impl Tip {
    fn of(size: f32) -> Tip {
        Tip { brush: String::new(), size, opacity: 1.0 }
    }
}

/// A fill asked for: the layer's pixel, the colour, how unlike that pixel the area may be, and
/// whether the layer keeps its transparency (its alpha lock).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pour {
    pub(crate) at: (u32, u32),
    pub(crate) color: [f32; 3],
    pub(crate) tolerance: f32,
    pub(crate) lock: bool,
}

/// What waits for the renderer: drawn or asked for before it was ready.
#[derive(Clone, Debug)]
pub(crate) enum Job {
    Stroke(Stroke),
    Fill(Pour),
}

/// A stroke or a fill that waits for the renderer, and the layer it is for.
#[derive(Clone, Debug)]
pub(crate) struct Waiting {
    /// The file ([`figcraft_engine::DocState::uid`]) the layer is in: it is painted there only.
    pub(crate) file: u64,
    pub(crate) layer: NodeId,
    pub(crate) job: Job,
}

/// The selection of the open layer, as its board has it.
pub(crate) struct Held {
    pub(crate) mask: Mask,
    /// Its outline: closed lines along the sides of pixels, in the layer's pixels.
    pub(crate) loops: Vec<Vec<(u32, u32)>>,
}

/// A paint layer on its board, and the picture of it drawn over the canvas.
pub(crate) struct Open {
    pub(crate) id: NodeId,
    pub(crate) board: Box<dyn Board>,
    /// The layer's description when the board last held exactly its pixels, and its text.
    pub(crate) synced: PaintLayer,
    seen: String,
    pub(crate) texture: Option<egui::TextureHandle>,
    /// The texture shows hard pixels (zoomed in), as the canvas does.
    pub(crate) nearest: bool,
    /// The part of the texture that is out of date.
    pub(crate) stale: Option<Rect>,
    /// Which making of the pictures around the layer its texture was last given the blend mode
    /// and the clipped layers from ([`inplace::dress`]); 0: it shows the layer's own pixels.
    pub(crate) dressed: u64,
    /// The picture of the document the layer's selection was last read from (none: it had none),
    /// and that selection: strokes and fills on the board keep inside it.
    pub(crate) selected: Option<String>,
    pub(crate) selection: Option<Held>,
    /// The tiles the stroke being drawn has changed so far (G20.9).
    pub(crate) touched: touched::Touched,
    /// Parts of the texture to bring up to date besides [`Open::stale`]: those a stroke just
    /// stored (G20.9).
    pub(crate) fresh: Vec<Rect>,
}

/// The stroke under the pointer.
pub(crate) struct Drawing {
    pub(crate) id: NodeId,
    /// As asked so far: its samples grow while the pointer moves.
    pub(crate) stroke: Stroke,
    /// How many of its samples the board has painted (0: the board hasn't begun it).
    pub(crate) fed: usize,
    /// The last sample's time.
    pub(crate) clock_ms: f64,
    /// It began with a touch (a pen, or a finger), not the mouse.
    pub(crate) touch: bool,
    /// Where its brush is as it follows the pointer steadied (screen points), and where the
    /// pointer is.
    pub(crate) steady: figcraft_paint::steady::Steadier,
    pub(crate) pointer: Pos2,
    /// Where it was pressed (screen points), and, with Shift held, the way it is kept to: across
    /// (true) or up and down (G20.7).
    pub(crate) origin: Pos2,
    pub(crate) axis: Option<bool>,
}

/// What the canvas's own picture leaves out because it is drawn live over it, since when, and
/// that picture for the document it was last asked about.
#[derive(Default)]
struct Hidden {
    id: Option<NodeId>,
    since: Option<Instant>,
    view: Option<(Arc<Document>, Arc<Document>)>,
}

/// How a stroke went, for the log: the time between frames while it was drawn and the time each
/// frame spent painting and showing it.
#[derive(Default)]
pub(crate) struct Stats {
    pub(crate) frames: Vec<f32>,
    pub(crate) work: Vec<f32>,
    pub(crate) last_frame: Option<Instant>,
    /// Each frame's showing of it (G20.9), in milliseconds: reading the changed part back from the
    /// renderer, giving it what the page gives it, handing it to the screen; and how many pixels
    /// that part had.
    pub(crate) read: Vec<f32>,
    pub(crate) dress: Vec<f32>,
    pub(crate) upload: Vec<f32>,
    pub(crate) pixels: Vec<f32>,
    /// The whole interface's frames while it was drawn, in milliseconds (their building only).
    pub(crate) ui: Vec<f32>,
    /// The last stroke's way into the document, in milliseconds: reading it back from the
    /// renderer, writing it as the command's text, the command itself.
    pub(crate) stored: [f32; 3],
}

/// Paint mode's state: the brush and its settings, the open layer, what is being drawn.
pub struct Editor {
    pub(crate) mode: Mode,
    /// The file ([`figcraft_engine::DocState::uid`]) the mode is on in.
    file: u64,
    /// What the mode switcher's Paint was last used as.
    pub(crate) kind: Kind,
    pub(crate) tool: Tool,
    /// Alt is held: the eyedropper has the pointer until it is let go.
    pub(crate) picking: bool,
    /// Where the last stroke ended, in its painting's pixels: Shift + click paints a straight
    /// line from there (G20.7).
    pub(crate) last_end: Option<(NodeId, [f32; 2])>,
    /// Alt + scroll is sizing the brush (G20.6): its circle stays shown, not the eyedropper.
    pub(crate) alt_sizing: bool,
    /// The scroll wheel's notches not yet a size step (a trackpad's small steps add up).
    wheel_acc: f32,
    /// The brush's, the eraser's and the smudge's own brush, size and opacity.
    pub(crate) tips: [Tip; 3],
    /// The colour painted and filled with (sRGB).
    pub(crate) color: [u8; 3],
    /// How unlike the pixel clicked a fill's area may be, 0 to 1.
    pub(crate) tolerance: f32,
    /// The New painting size, in pixels.
    pub(crate) new_size: [u32; 2],
    pub(crate) studio: Box<dyn Studio>,
    pub(crate) open: Option<Open>,
    /// The layer just left, still drawn until the canvas shows it again, and when it was left.
    linger: Option<(Open, Instant)>,
    pub(crate) drawing: Option<Drawing>,
    /// Strokes drawn and fills asked for before the renderer was ready, oldest first, each with
    /// its layer.
    pub(crate) waiting: Vec<Waiting>,
    /// Those taken back with Ctrl+Z while they still waited, the last one last: Ctrl+Shift+Z
    /// brings them back, until a new stroke is drawn or the renderer is ready.
    pub(crate) taken_back: Vec<Waiting>,
    /// A new painting being dragged out (page points).
    pub(crate) dragging_new: Option<(Point, Point)>,
    /// Where the pointer was last seen on the canvas.
    pub(crate) pointer: Option<Pos2>,
    /// The pointer Paint mode asked for this frame.
    pub(crate) cursor: Option<egui::CursorIcon>,
    hidden: Hidden,
    /// When the canvas's picture on screen was asked for (the latest known), and the latencies
    /// last read from the canvas, to see a new picture land.
    canvas_asked: Option<Instant>,
    canvas_latency: (Option<u64>, Option<u64>),
    /// What the next stroke's random parts start from.
    seed: u32,
    pub(crate) stats: Stats,
    /// How many frames the app has begun, as far as the renderer's start cares (it starts once
    /// the first one is on screen).
    pub(crate) frames: u8,
    /// The Painting section of the Design panel is folded away.
    pub(crate) panel_closed: bool,
    /// The brush list, and the brushes painted with last.
    pub(crate) picker: brushes::Picker,
    /// The pen: its pressure curve, and what has been heard of it.
    pub(crate) pen: pen::Pen,
    /// How strokes are steadied (smoothing, the pulled string).
    pub(crate) steady: steady::Steadying,
    /// The painting made as Paint mode was entered with another layer selected, and the document
    /// it was made in: left as it was made, it is taken away again.
    pub(crate) born: Option<(NodeId, usize)>,
    /// The open layer's place on the page: what is drawn under and over its live picture.
    pub(crate) place: inplace::Place,
    /// The selection tools, a piece that floats, and the pixels copied (G18.7).
    pub(crate) sel: select::State,
    /// The vector pencil's size, opacity and closing (G18.8), and the line the pencil was last
    /// given from them.
    pub(crate) vector: vector::Set,
    pub(crate) vector_given: Option<figcraft_engine::cmd::paint_layer::pencil::Pencil>,
    /// The selection the pencil's layer to draw inside was last taken from (G18.10).
    pub(crate) vector_aimed: vector::Aimed,
    /// The layer a command named for the pencil while it was down (`vector::aim`).
    pub(crate) vector_named: vector::Named,
    /// The painting made (or found) inside a layer as Paint mode was entered, and that layer: the
    /// Vector side draws inside the same one.
    pub(crate) inside_of: Option<(NodeId, NodeId)>,
    /// The resolution new paintings get, and the panel that sets it (G18.11).
    pub(crate) resolution: resolution::State,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            mode: Mode::Off,
            file: 0,
            kind: Kind::Pixel,
            tool: Tool::Brush,
            picking: false,
            last_end: None,
            alt_sizing: false,
            wheel_acc: 0.0,
            // (an eraser and a smudge are wider than the line they work on)
            tips: [Tip::of(12.0), Tip::of(24.0), Tip::of(24.0)],
            color: INK_DARK,
            tolerance: DEFAULT_TOLERANCE,
            new_size: [2048, 2048],
            studio: board::studio(),
            open: None,
            linger: None,
            drawing: None,
            waiting: Vec::new(),
            taken_back: Vec::new(),
            dragging_new: None,
            pointer: None,
            cursor: None,
            hidden: Hidden::default(),
            canvas_asked: None,
            canvas_latency: (None, None),
            seed: 1,
            stats: Stats::default(),
            frames: 0,
            panel_closed: false,
            picker: brushes::Picker::default(),
            pen: pen::Pen::default(),
            steady: steady::Steadying::default(),
            born: None,
            place: inplace::Place::default(),
            sel: select::State::default(),
            vector: vector::Set::default(),
            vector_given: None,
            vector_aimed: None,
            vector_named: None,
            inside_of: None,
            resolution: resolution::State::default(),
        }
    }
}

impl Editor {
    /// The tool the pointer has now: the eyedropper while Alt is held.
    pub(crate) fn tool_now(&self) -> Tool {
        if self.picking { Tool::Eyedropper } else { self.tool }
    }

    /// Takes `tool` in hand. A selection tool is then the one its button shows.
    pub(crate) fn pick(&mut self, tool: Tool) {
        self.tool = tool;
        if tool.selects() {
            self.sel.shown = tool;
        }
        // (a selection half dragged out with another tool is let go)
        self.sel.drag = None;
    }

    /// What the tool in hand draws its strokes with (none: it draws no stroke).
    pub(crate) fn tip(&self) -> Option<&Tip> {
        self.tips.get(self.tool.tip()?)
    }

    pub(crate) fn tip_mut(&mut self) -> Option<&mut Tip> {
        self.tips.get_mut(self.tool.tip()?)
    }

    /// The stroke a press starts now (none: the tool in hand draws no stroke).
    pub(crate) fn new_stroke(&mut self) -> Option<Stroke> {
        let tip = self.tip()?.clone();
        self.picker.used(&tip.brush);
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        Some(Stroke {
            brush: tip.brush,
            tool: match self.tool {
                Tool::Eraser => figcraft_paint::Tool::Erase,
                Tool::Smudge => figcraft_paint::Tool::Smudge,
                _ => figcraft_paint::Tool::Paint,
            },
            color: self.color.map(|c| f32::from(c) / 255.0),
            size: tip.size.clamp(1.0, MAX_BRUSH),
            opacity: tip.opacity.clamp(0.0, 1.0),
            pen: false,
            lock: false,
            seed: self.seed,
            samples: Vec::new(),
        })
    }

    /// The fill a click at the layer's pixel `at` asks for now.
    pub(crate) fn new_pour(&self, at: (u32, u32)) -> Pour {
        Pour { at, color: self.color.map(|c| f32::from(c) / 255.0), tolerance: self.tolerance.clamp(0.0, 1.0), lock: false }
    }

    /// The layer the canvas's own picture leaves out now: the one open, once its picture can be
    /// drawn over the canvas.
    fn hides(&self) -> Option<NodeId> {
        match (self.mode, &self.open) {
            (Mode::Edit(id), Some(open)) if open.id == id && open.texture.is_some() => Some(id),
            _ => None,
        }
    }

    /// Whether the canvas shows a picture asked for after `since` (or has had long enough to).
    fn caught_up(&self, since: Instant) -> bool {
        self.canvas_asked.is_some_and(|asked| asked >= since) || since.elapsed() >= CATCH_UP
    }

    /// Notes a picture the canvas has just put on screen (its latencies changed: `preview`,
    /// `refined`, in ms from asking to showing).
    fn watch_canvas(&mut self, preview: Option<f64>, refined: Option<f64>) {
        let now = Instant::now();
        let bits = (preview.map(f64::to_bits), refined.map(f64::to_bits));
        let landed = |new: Option<f64>, old: Option<u64>| {
            let ms = new.filter(|ms| Some(ms.to_bits()) != old && ms.is_finite() && *ms >= 0.0)?;
            now.checked_sub(std::time::Duration::from_secs_f64((ms / 1000.0).min(3600.0)))
        };
        let asked = [landed(preview, self.canvas_latency.0), landed(refined, self.canvas_latency.1)].into_iter().flatten().max();
        if let Some(asked) = asked {
            self.canvas_asked = Some(self.canvas_asked.map_or(asked, |a| a.max(asked)));
        }
        self.canvas_latency = bits;
    }
}

/// The canvas picture's document: the layer being painted with nothing on it (it is drawn live
/// over the canvas) and flat. The same document comes back while nothing changes.
pub(crate) fn view(e: &mut Editor, doc: Arc<Document>) -> Arc<Document> {
    let hide = e.hides();
    if hide != e.hidden.id {
        e.hidden = Hidden { id: hide, since: Some(Instant::now()), view: None };
    }
    let Some(id) = hide else { return doc };
    if let Some((asked, out)) = &e.hidden.view
        && Arc::ptr_eq(asked, &doc)
    {
        return out.clone();
    }
    let mut d = (*doc).clone();
    if let Some(n) = d.node_mut(id)
        && let Some(paint) = PaintLayer::load(&n.plugin_data)
    {
        paint.cleared().save(&mut n.plugin_data);
        n.plugin_data.remove(figcraft_doc::tilt::KEY);
    }
    let out = Arc::new(d);
    e.hidden.view = Some((doc, out.clone()));
    out
}

/// Whether Paint mode is on.
pub(crate) fn active(app: &FigApp) -> bool {
    app.paint.mode != Mode::Off
}

/// Whether Paint mode or Pixel mode is on: the canvas is theirs, the selection shows no handles.
pub(crate) fn or_pixel(app: &FigApp) -> bool {
    active(app) || crate::game::pixel::active(app)
}

/// Whether Paint mode asked for its own pointer this frame.
pub(crate) fn has_cursor(app: &FigApp) -> bool {
    app.paint.cursor.is_some()
}

/// Whether layer `id` is a paint layer.
pub(crate) fn is_paint_layer(app: &FigApp, id: NodeId) -> bool {
    app.session.doc().ok().and_then(|d| d.node(id)).is_some_and(|n| figcraft_paint::layer::is_paint(&n.plugin_data))
}

/// Whether `n` is a paint layer itself (an instance shows its main's painting and is an instance).
fn paints(n: &figcraft_doc::Node) -> bool {
    !matches!(n.kind, figcraft_doc::NodeKind::Instance { .. }) && figcraft_paint::layer::is_paint(&n.plugin_data)
}

/// Whether a paint layer is among `sel`.
pub(crate) fn in_selection(doc: &Document, sel: &[NodeId]) -> bool {
    crate::selection_cache::with_nodes(doc, sel, |it| it.flatten().any(paints))
}

/// What the Design panel's header calls `sel` when a paint layer is in it: "Painting",
/// "Paintings", or `mixed` with other layers among them. None with no paint layer: the panel
/// names the selection as it does any other.
pub(crate) fn kind_label(doc: &Document, sel: &[NodeId], mixed: &str) -> Option<String> {
    if !in_selection(doc, sel) {
        return None;
    }
    Some(match sel {
        _ if !crate::selection_cache::every(doc, sel, paints) => mixed.to_string(),
        [_] => "Painting".into(),
        _ => "Paintings".into(),
    })
}

/// Whether paint layer `id` keeps its transparency (its alpha lock is on).
pub(crate) fn locked(app: &FigApp, id: NodeId) -> bool {
    app.session.doc().is_ok_and(|d| figcraft_engine::cmd::paint_layer::locked(d, id))
}

/// The description of paint layer `id` as the document has it.
pub(crate) fn layer_of(app: &FigApp, id: NodeId) -> Option<PaintLayer> {
    app.session.doc().ok().and_then(|d| d.node(id)).and_then(|n| PaintLayer::load(&n.plugin_data))
}

/// Layer `id`'s pixels to page space.
pub(crate) fn to_page(app: &FigApp, id: NodeId, paint: &PaintLayer) -> Option<Affine> {
    let doc = app.session.doc().ok()?;
    doc.node(id)?;
    let xf = doc.world_transform(id) * Affine::scale(paint.scale());
    (xf.determinant().abs() > 1e-12).then_some(xf)
}

/// Screen points a pixel of the layer spans (along its width).
pub(crate) fn zoom_of(app: &FigApp, xf: Affine) -> f32 {
    let at = |x: f64| {
        let p = xf * Point::new(x, 0.0);
        app.to_screen(p.x, p.y)
    };
    at(0.0).distance(at(1.0))
}

fn file_of(app: &FigApp) -> u64 {
    app.session.ds().map(|ds| ds.uid).unwrap_or(0)
}

/// Until a colour is chosen the brush has the ink that shows on what is behind the painting: the
/// light one over a dark page, the dark one over a light page (a first stroke nobody can see reads
/// as a brush that does not work).
fn first_ink(app: &mut FigApp, id: NodeId) {
    if ![INK_DARK, INK_LIGHT].contains(&app.paint.color) {
        return;
    }
    let Some((w, h)) = layer_of(app, id).map(|paint| paint.page_size()) else { return };
    let Ok(doc) = app.session.doc() else { return };
    let middle = doc.world_transform(id) * figcraft_geom::Point::new(w / 2.0, h / 2.0);
    let Some([r, g, b, _]) = figcraft_engine::cmd::pixel::page_color(&app.session, middle.x, middle.y) else { return };
    let light = 0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b);
    app.paint.color = if light < 128.0 { INK_LIGHT } else { INK_DARK };
}

/// Paint mode on for layer `id`: selected, in Design, the renderer woken.
pub(crate) fn enter(app: &mut FigApp, id: NodeId) {
    let paints = app
        .session
        .doc()
        .ok()
        .and_then(|d| d.node(id))
        .is_some_and(|n| !matches!(n.kind, figcraft_doc::NodeKind::Instance { .. }) && figcraft_paint::layer::is_paint(&n.plugin_data));
    if !paints {
        return;
    }
    if app.session.active_read_only().is_some() {
        app.toast("This file can't be changed: its paintings show as they are");
        return;
    }
    // One mode at a time: a sprite being edited is left.
    if crate::game::pixel::active(app) {
        crate::game::pixel::leave(app);
    }
    if app.paint.mode != Mode::Edit(id) {
        close(app);
    }
    app.paint.mode = Mode::Edit(id);
    app.paint.file = file_of(app);
    app.paint.dragging_new = None;
    crate::game::pixel::end_canvas_press(app);
    app.ui.right_tab = crate::RightTab::Design;
    if app.session.selection() != vec![id] {
        app.run("select.set", serde_json::json!({"ids": [id.0]}));
    }
    app.paint.studio.wake();
    first_ink(app, id);
    // The layer just left and opened again is taken back as it is.
    if let Some((open, _)) = app.paint.linger.take_if(|(o, _)| o.id == id && !o.board.lost()) {
        app.paint.open = Some(open);
    }
}

/// Paint mode on with nothing to paint yet: the selected paint layer when there is one; a
/// painting inside the selected layer when it is of another kind (P3); else a painting to make.
pub(crate) fn enter_new(app: &mut FigApp) {
    enter_with(app, true);
}

/// [`enter_new`]; with `inside` off a selected layer that is not a painting is left alone.
fn enter_with(app: &mut FigApp, inside: bool) {
    if let [id] = app.session.selection().as_slice()
        && is_paint_layer(app, *id)
    {
        let id = *id;
        enter(app, id);
        if app.paint.mode == Mode::Edit(id) {
            return;
        }
    }
    let of = app.session.selection().first().copied();
    if inside
        && !crate::game::pixel::active(app)
        && let Some((id, made)) = layers::inside_selected(app)
    {
        enter(app, id);
        if app.paint.mode == Mode::Edit(id) {
            if made {
                layers::born(app, id);
            }
            app.paint.inside_of = of.map(|of| (id, of));
            return;
        }
    }
    if app.session.active_read_only().is_some() {
        app.toast("This file can't be changed: its paintings show as they are");
        return;
    }
    if crate::game::pixel::active(app) {
        crate::game::pixel::leave(app);
    }
    close(app);
    app.paint.mode = Mode::New;
    app.paint.file = file_of(app);
    app.paint.dragging_new = None;
    app.ui.right_tab = crate::RightTab::Design;
    app.paint.studio.wake();
}

/// The mode switcher's Paint was chosen: brushes on a painting (the selected one, or a new one),
/// or the vector pencil, whichever Paint was last used as.
pub(crate) fn enter_from_switcher(app: &mut FigApp) {
    match app.paint.kind {
        Kind::Pixel => pixel(app),
        Kind::Vector => vector(app),
    }
}

/// Paint with brushes on a paint layer.
pub(crate) fn pixel(app: &mut FigApp) {
    app.paint.kind = Kind::Pixel;
    app.ui.right_tab = crate::RightTab::Design;
    // A path or a line being drawn with a design tool ends as Esc ends it. Coming from the
    // pencil, what is selected is what it just drew: that is not painted inside. The layer the
    // pencil was drawing inside is: the brushes paint inside the same one (G18.10).
    let target = figcraft_engine::cmd::paint_layer::inside::target(&app.session);
    let drew = app.session.tool.tool != figcraft_engine::ToolId::Move;
    if drew {
        app.run("tool.set", serde_json::json!({"tool": "move"}));
    }
    if let Some(target) = target.filter(|t| app.session.selection() != vec![*t]) {
        app.run("select.set", serde_json::json!({"ids": [target.0]}));
    }
    enter_with(app, !drew || target.is_some());
}

/// Draw vector strokes with the pencil.
pub(crate) fn vector(app: &mut FigApp) {
    app.paint.kind = Kind::Vector;
    // The layer the open painting was made inside is the one selected again: the pencil draws
    // inside the same one (G18.10).
    let of = match app.paint.mode {
        Mode::Edit(open) => app.paint.inside_of.filter(|(painting, _)| *painting == open).map(|(_, of)| of),
        _ => None,
    };
    leave(app);
    crate::game::pixel::leave(app);
    app.ui.right_tab = crate::RightTab::Design;
    if let Some(of) = of.filter(|of| app.session.doc().is_ok_and(|d| d.node(*of).is_some()) && app.session.selection() != vec![*of]) {
        app.run("select.set", serde_json::json!({"ids": [of.0]}));
    }
    app.run("tool.set", serde_json::json!({"tool": "pencil"}));
}

/// Whether the vector pencil or its eraser is in hand in a design file: Paint's Vector side.
pub(crate) fn vector_active(app: &FigApp) -> bool {
    use figcraft_engine::ToolId;
    app.paint.mode == Mode::Off
        && !crate::game::pixel::active(app)
        && app.ui.right_tab == crate::RightTab::Design
        && matches!(app.session.tool.tool, ToolId::Pencil | ToolId::Eraser)
        && app.session.active_read_only().is_none()
        && app.session.ds().is_ok_and(|ds| ds.vector_edit.is_none())
        && !app.session.doc().is_ok_and(figcraft_engine::board::is_board)
}

/// Ends what is being drawn and lets the open layer go: it stays drawn over the canvas until the
/// canvas shows it again.
fn close(app: &mut FigApp) {
    input::finish(app);
    // A piece that floats lands; the board then has what the document has, for the picture that
    // stays drawn until the canvas shows the layer again.
    app.paint.sel.drag = None;
    if app.paint.sel.float.is_some() {
        float::land(app);
        if let Some(mut open) = app.paint.open.take()
            && follow(app, &mut open)
        {
            app.paint.open = Some(open);
        }
    }
    if let Some(open) = app.paint.open.take() {
        app.paint.linger = open.texture.is_some().then(|| (open, Instant::now()));
    }
    layers::drop_untouched(app);
}

/// Paint mode off (back to Design). A stroke being drawn ends as it is; strokes still waiting for
/// the renderer are painted when it is ready.
pub(crate) fn leave(app: &mut FigApp) {
    close(app);
    app.paint.picker.open = false;
    app.paint.pen.open = false;
    app.paint.steady.open = false;
    app.paint.resolution.open = false;
    brushes::keep_now(app);
    app.paint.mode = Mode::Off;
    app.paint.dragging_new = None;
    app.paint.cursor = None;
}

/// The `paint.mode` request a command made.
pub(crate) fn ui_request(app: &mut FigApp, data: &serde_json::Value) {
    let on = data.get("on").and_then(serde_json::Value::as_bool).unwrap_or(true);
    match data.get("id").and_then(figcraft_engine::params::id_of) {
        Some(id) if on => enter(app, id),
        _ if on => enter_new(app),
        _ => leave(app),
    }
}

/// The `paint.brush` request a command made: the tool it names is in hand, and the brush, size
/// and opacity it gives are that tool's from now on.
pub(crate) fn brush_request(app: &mut FigApp, data: &serde_json::Value) {
    let e = &mut app.paint;
    if let Some(tool) = data.get("tool").and_then(serde_json::Value::as_str).and_then(Tool::named) {
        e.pick(tool);
    }
    if let Some(color) = data.get("color").and_then(serde_json::Value::as_array) {
        let byte = |i: usize| color.get(i).and_then(serde_json::Value::as_u64).map_or(0, |v| v.min(255) as u8);
        e.color = [byte(0), byte(1), byte(2)];
    }
    if let Some(tolerance) = data.get("tolerance").and_then(serde_json::Value::as_f64) {
        e.tolerance = (tolerance as f32).clamp(0.0, 1.0);
    }
    // (with the fill or the eyedropper in hand they are the brush's)
    let Some(tip) = e.tips.get_mut(e.tool.tip().unwrap_or(0)) else { return };
    if let Some(name) = data.get("brush").and_then(serde_json::Value::as_str) {
        tip.brush = name.to_string();
    }
    if let Some(size) = data.get("size").and_then(serde_json::Value::as_f64) {
        tip.size = (size as f32).clamp(1.0, MAX_BRUSH);
    }
    if let Some(opacity) = data.get("opacity").and_then(serde_json::Value::as_f64) {
        tip.opacity = (opacity as f32).clamp(0.0, 1.0);
    }
    // (kept at once outside Paint mode, where no pill is there to keep it a moment later)
    if app.paint.mode == Mode::Off {
        brushes::keep_now(app);
    }
}

/// The `paint.pen` request a command made: the pen's pressure curve.
pub(crate) fn pen_request(app: &mut FigApp, data: &serde_json::Value) {
    pen::request(app, data);
    if app.paint.mode == Mode::Off {
        brushes::keep_now(app);
    }
}

/// The `paint.steady` request a command made: how strokes are steadied.
pub(crate) fn steady_request(app: &mut FigApp, data: &serde_json::Value) {
    steady::request(app, data);
    if app.paint.mode == Mode::Off {
        brushes::keep_now(app);
    }
}

/// The vector pencil's pointer event `kind` at screen point `pos`, steadied as a painted stroke
/// is: where the pencil is given it.
pub(crate) fn steady_pencil(app: &mut FigApp, kind: figcraft_engine::tools::PointerKind, pos: Pos2) -> Pos2 {
    steady::pencil(app, kind, pos)
}

/// The points the vector pencil's smoothed stroke still passes as the pointer is let go at `pos`
/// (see [`steady::pencil_end`]): the canvas sends each to the pencil as a move, then the release.
pub(crate) fn steady_pencil_end(app: &mut FigApp, kind: figcraft_engine::tools::PointerKind, pos: Pos2) -> Vec<Pos2> {
    steady::pencil_end(app, kind, pos)
}

/// The stroke the vector pencil has in hand, drawn as it will be when the pen is lifted (see
/// [`vector::preview`]): where the canvas draws the pencil's preview. False: it draws its own.
pub(crate) fn pencil_preview(app: &FigApp, painter: &egui::Painter, zoom: f64, auto: figcraft_color::Color) -> bool {
    vector::preview(app, painter, zoom, auto)
}

/// The pen's pressure as the vector pencil is given it (through Paint's pressure curve): where the
/// canvas reads the pen.
pub(crate) fn pencil_pressure(app: &FigApp, force: Option<f32>) -> Option<f32> {
    vector::pressure(app, force)
}

/// A pen or finger touch for the control channel's `ui.input`: the touch and the pointer events
/// a window makes of it, as they come from a tablet. Whether `e` was one.
pub(crate) fn control_touch(e: &serde_json::Value, events: &mut Vec<egui::Event>) -> Result<bool, String> {
    pen::control_touch(e, events)
}

/// The `paint.brush.import` and `paint.brush.remove` requests a command made.
pub(crate) fn library_request(app: &mut FigApp, kind: &str, data: &serde_json::Value) {
    brushes::request(app, kind, data);
}

/// The colour the page shows at screen point `pos` becomes the colour painted with.
pub(crate) fn pick(app: &mut FigApp, pos: Pos2) {
    let p = app.to_page(pos);
    if let Some([r, g, b, _]) = figcraft_engine::cmd::pixel::page_color(&app.session, p.x, p.y) {
        app.paint.color = [r, g, b];
    }
}

/// Pours the colour into layer `id` from its pixel `at`: one undo step. Before the renderer is
/// ready it is kept, and done in its turn once it is.
pub(crate) fn pour(app: &mut FigApp, id: NodeId, at: (u32, u32)) {
    let job = Pour { lock: locked(app, id), ..app.paint.new_pour(at) };
    if waits(app) {
        hold(app, id, Job::Fill(job));
        return;
    }
    let Some(mut open) = app.paint.open.take_if(|o| o.id == id && !o.board.lost()) else {
        hold(app, id, Job::Fill(job));
        return;
    };
    run_pour(app, &mut open, job);
    app.paint.open = Some(open);
}

fn run_pour(app: &mut FigApp, open: &mut Open, job: Pour) {
    let started = Instant::now();
    match open.board.fill(job.at, job.color, job.tolerance, job.lock) {
        Ok(Some(rect)) => {
            let filled = started.elapsed().as_secs_f32() * 1000.0;
            commit(app, open, rect);
            log::info!(
                "paint: a fill of a {}×{} box took {filled:.1} ms, stored in {:.1} ms more",
                rect.width,
                rect.height,
                started.elapsed().as_secs_f32() * 1000.0 - filled
            );
        }
        // (the colour that is there already: nothing to do)
        Ok(None) => {}
        Err(why) => app.toast(format!("The fill couldn't be done: {why}")),
    }
}

/// Keeps the mode consistent with the app: the same file, Design shown, the layer still there and
/// a paint layer, and the one selected.
pub(crate) fn settle(app: &mut FigApp) {
    if app.paint.mode == Mode::Off {
        return;
    }
    if app.ui.right_tab != crate::RightTab::Design || app.session.ds().is_err() || file_of(app) != app.paint.file || crate::game::pixel::active(app) {
        leave(app);
        return;
    }
    if let Mode::Edit(id) = app.paint.mode {
        if !is_paint_layer(app, id) {
            leave(app);
            return;
        }
        // Another layer selected (Layers panel, undo): another painting is painted in its place;
        // anything else ends Paint mode.
        let sel = app.session.selection();
        if sel != [id] {
            match sel.as_slice() {
                [other] if is_paint_layer(app, *other) => enter(app, *other),
                _ => leave(app),
            }
        }
    }
}

/// Keeps `job` for layer `id` of the open file until the renderer is ready.
pub(crate) fn hold(app: &mut FigApp, id: NodeId, job: Job) {
    let file = file_of(app);
    // (a new stroke forgets those taken back, as an edit forgets what was undone)
    app.paint.taken_back.clear();
    app.paint.waiting.push(Waiting { file, layer: id, job });
}

/// Ctrl+Z while strokes of the open file still wait for the renderer takes the last of them back.
/// The app's own undo does not know them yet: it undid an older step (the layer's making, say)
/// and left the stroke to be painted. False when nothing waits.
pub(crate) fn undo_waiting(app: &mut FigApp) -> bool {
    let file = file_of(app);
    let Some(at) = app.paint.waiting.iter().rposition(|w| w.file == file) else { return false };
    let taken = app.paint.waiting.remove(at);
    app.paint.taken_back.push(taken);
    true
}

/// Ctrl+Shift+Z brings back the stroke taken back last, once the app has nothing of its own to
/// redo (what it has is older). False when none was taken back.
pub(crate) fn redo_waiting(app: &mut FigApp) -> bool {
    if app.session.ds().is_ok_and(|d| !d.history.redo.is_empty()) {
        return false;
    }
    let file = file_of(app);
    let Some(at) = app.paint.taken_back.iter().rposition(|w| w.file == file) else { return false };
    let back = app.paint.taken_back.remove(at);
    app.paint.waiting.push(back);
    true
}

/// Whether strokes or fills of the open file wait for the renderer.
pub(crate) fn waits(app: &FigApp) -> bool {
    let file = file_of(app);
    app.paint.waiting.iter().any(|w| w.file == file)
}

/// The commands that write the file out, or let it go: they wait for the strokes still to be
/// painted (see [`before_run`]). So does the one that makes a painting anew at another resolution
/// (G18.11): the strokes and the piece in hand are on the pixels it has now.
const WRITES: [&str; 5] = ["file.save", "file.export", "file.close", "game.unity.export", "paint.resolution"];
/// Undo and redo wait for them too, when they are not Paint mode's own keys (a menu, another
/// mode): the steps they walk through then have every stroke.
const STEPS: [&str; 2] = ["edit.undo", "edit.redo"];
/// The longest a command waits for the renderer.
const LONGEST_HELD: std::time::Duration = std::time::Duration::from_secs(30);

/// Run before command `id`: a save, an export or closing the file waits until the strokes drawn
/// before the renderer was ready are painted, so what is written has them. With a renderer that
/// takes longer than [`LONGEST_HELD`] the command goes ahead, and the strokes are painted later.
pub(crate) fn before_run(app: &mut FigApp, id: &str) {
    let writes = WRITES.iter().any(|w| id.starts_with(w));
    if writes {
        // A piece that floats lands first: what is written has it where it is seen.
        float::land(app);
    }
    if !(writes || STEPS.contains(&id)) || !waits(app) {
        return;
    }
    let started = Instant::now();
    app.paint.studio.wait(LONGEST_HELD);
    paint_waiting(app);
    log::info!("paint: {id} waited {} ms for the strokes still to be painted", started.elapsed().as_millis());
}

/// Run every frame: gives the engine what paints `paint.stroke`, starts the brush renderer once
/// the app's first frame is on screen, and paints the strokes that waited for it.
pub(crate) fn tick(app: &mut FigApp) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let painter = figcraft_paint_gpu::Painter::on(figcraft_paint_gpu::Device::shared().clone());
            figcraft_engine::cmd::paint_layer::set_rasterizer(Some(Box::new(painter)));
        });
    }
    warm_up(app);
    brushes::tick(app);
    paint_waiting(app);
    // The layer the vector pencil draws inside follows the selection (G18.10).
    vector::aim(app);
}

/// Starts the renderer (in the background: seconds, the first time) as the app's second frame
/// begins, so the first one is on screen no later than it was and the first stroke rarely waits.
/// A renderer that can't start says so only once Paint mode is entered.
fn warm_up(app: &mut FigApp) {
    if app.paint.studio.woken() {
        return;
    }
    app.paint.frames = app.paint.frames.saturating_add(1);
    if app.paint.frames > 1 {
        app.paint.studio.wake();
    }
}

/// The text of layer `id`'s description in `doc`.
fn description(doc: &Document, id: NodeId) -> Option<&str> {
    doc.node(id)?.plugin_data.get(KEY).map(String::as_str)
}

fn image<'a>(doc: &'a Document) -> impl Fn(&str) -> Option<&'a [u8]> {
    move |key| doc.images.get(key).map(|i| i.bytes.as_slice())
}

fn union(a: Option<Rect>, b: Rect) -> Option<Rect> {
    if b.is_empty() {
        return a;
    }
    let Some(a) = a.filter(|a| !a.is_empty()) else { return Some(b) };
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    Some(Rect::new(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y))
}

/// A board holding layer `id` as the document has it. None when the layer can't be read or the
/// renderer can't hold it (said in a toast).
fn make_open(app: &mut FigApp, id: NodeId) -> Option<Open> {
    let read = app.session.doc().ok().and_then(|doc| {
        let text = description(doc, id)?.to_string();
        let paint = PaintLayer::load(&doc.node(id)?.plugin_data)?;
        let pixels = paint.pixels(image(doc))?;
        Some((text, paint, pixels))
    });
    let Some((seen, synced, pixels)) = read else {
        app.toast("This painting couldn't be read");
        return None;
    };
    match app.paint.studio.open(&pixels) {
        Ok(board) => {
            let mut open = Open {
                id,
                board,
                synced,
                seen,
                texture: None,
                nearest: false,
                stale: None,
                dressed: 0,
                selected: None,
                selection: None,
                touched: touched::Touched::default(),
                fresh: Vec::new(),
            };
            if let Ok(doc) = app.session.doc() {
                follow_selection(doc, &mut open);
            }
            Some(open)
        }
        Err(why) => {
            app.toast(format!("This painting can't be painted here: {why}"));
            None
        }
    }
}

/// Makes `open`'s board hold what the document has: the tiles that are no longer the same (an
/// undo, a redo, a command, another hand) are sent to it. False when the board can't follow (the
/// layer is gone or has another size: it has to be opened again).
fn follow(app: &FigApp, open: &mut Open) -> bool {
    let Ok(doc) = app.session.doc() else { return false };
    let Some(text) = description(doc, open.id) else { return false };
    if text == open.seen {
        follow_selection(doc, open);
        return true;
    }
    let Some(paint) = doc.node(open.id).and_then(|n| PaintLayer::load(&n.plugin_data)) else { return false };
    if (paint.width, paint.height, paint.origin()) != (open.synced.width, open.synced.height, open.synced.origin()) {
        return false;
    }
    follow_selection(doc, open);
    let (was, now) = (open.synced.tiles(), paint.tiles());
    let changed: Vec<&String> = was.keys().chain(now.keys()).filter(|name| was.get(*name) != now.get(*name)).collect();
    let mut done = std::collections::BTreeSet::new();
    for name in changed {
        if !done.insert(name) {
            continue;
        }
        let Some(area) = paint.tile_area(name) else { continue };
        let Some(pixels) = paint.read(area, image(doc)) else { return false };
        if open.board.upload(area, &pixels).is_err() {
            return false;
        }
        open.stale = union(open.stale, area);
    }
    open.seen = text.to_string();
    open.synced = paint;
    true
}

/// Makes `open`'s board keep strokes and fills inside the selection the document has for its
/// layer now (read anew only when that selection's picture is another one).
fn follow_selection(doc: &Document, open: &mut Open) {
    let key = figcraft_engine::cmd::paint_layer::selection_key(doc, open.id);
    if key == open.selected.as_deref() {
        return;
    }
    let started = Instant::now();
    let held = figcraft_engine::cmd::paint_layer::selection(doc, open.id).map(|mask| Held { loops: mask.outline(), mask });
    open.board.select(held.as_ref().map(|h| &h.mask));
    if let Some(h) = &held {
        log::info!(
            "paint: a selection on a {}×{} layer read, outlined ({} lines) and given to the board in {:.1} ms",
            h.mask.width(),
            h.mask.height(),
            h.loops.len(),
            started.elapsed().as_secs_f32() * 1000.0
        );
    }
    open.selected = key.map(str::to_string);
    open.selection = held;
}

/// Keeps the open layer's board the same as the document, and opens it once the renderer is
/// ready. Not under a stroke being painted.
pub(crate) fn sync(app: &mut FigApp) {
    let Mode::Edit(id) = app.paint.mode else { return };
    if app.paint.drawing.as_ref().is_some_and(|d| d.fed > 0) {
        return;
    }
    if let Some(mut open) = app.paint.open.take() {
        if open.id == id && !open.board.lost() && follow(app, &mut open) {
            app.paint.open = Some(open);
            return;
        }
        if open.board.lost() {
            app.paint.studio.wake();
        }
        // (a piece lifted off that board has no board to go back to: the layer is read anew)
        app.paint.sel.float = None;
    }
    match app.paint.studio.progress() {
        Progress::Starting => {}
        Progress::Ready => match make_open(app, id) {
            Some(open) => app.paint.open = Some(open),
            None => leave(app),
        },
        Progress::Failed(why) => {
            app.paint.waiting.clear();
            app.paint.drawing = None;
            leave(app);
            app.toast(format!("Painting isn't available: {why}"));
        }
    }
}

/// Stores what the stroke that just ended on `open`'s board changed (`rect`) in the document, as
/// one undo step. When the document doesn't take it, the board goes back to what the document has.
pub(crate) fn commit(app: &mut FigApp, open: &mut Open, rect: Rect) -> bool {
    commit_parts(app, open, rect, vec![rect])
}

/// [`commit`] of only `parts` of `rect` (G20.9): the tiles a stroke touched, read back and
/// stored in one step; the rest of the box it spans is as it was.
pub(crate) fn commit_parts(app: &mut FigApp, open: &mut Open, rect: Rect, parts: Vec<Rect>) -> bool {
    use base64::Engine;
    let id = open.id;
    let in_step = app.session.doc().ok().and_then(|d| description(d, id)) == Some(open.seen.as_str());
    let started = Instant::now();
    let ms = |since: Instant| since.elapsed().as_secs_f32() * 1000.0;
    let read: Result<Vec<_>, String> = parts.iter().map(|r| open.board.read(*r).map(|pixels| (*r, pixels))).collect();
    let stored = match read {
        Ok(read) => {
            let at = ms(started);
            let patches: Vec<serde_json::Value> = read
                .iter()
                .map(|(r, pixels)| {
                    let text = base64::engine::general_purpose::STANDARD.encode(pixels.rgba());
                    serde_json::json!({"x": r.x, "y": r.y, "width": r.width, "height": r.height, "pixels": text})
                })
                .collect();
            let params = serde_json::json!({"id": id.0, "patches": patches});
            let (read, written) = (at, ms(started));
            let before = inplace::doc_of(app);
            let done = app.run("paint.put", params).is_some();
            inplace::kept(app, id, before);
            app.paint.stats.stored = [read, written - read, ms(started) - written];
            done
        }
        Err(why) => {
            app.toast(format!("The stroke couldn't be kept: {why}"));
            false
        }
    };
    open.fresh.extend(parts);
    let doc = app.session.doc().ok();
    if stored && in_step {
        // The board holds exactly what was stored: nothing to send back to it.
        if let Some((text, paint)) = doc.and_then(|d| Some((description(d, id)?, PaintLayer::load(&d.node(id)?.plugin_data)?))) {
            open.seen = text.to_string();
            open.synced = paint;
        }
    } else if !stored {
        let was = doc.and_then(|d| PaintLayer::load(&d.node(id)?.plugin_data)?.read(rect, image(d)));
        if let Some(was) = was {
            let _ = open.board.upload(rect, &was);
        }
    }
    stored
}

/// Paints the strokes drawn and does the fills asked for before the renderer was ready, in the
/// order they came, each one undo step.
fn paint_waiting(app: &mut FigApp) {
    if !waits(app) {
        // (with the renderer ready, a stroke taken back while it waited is past bringing back)
        if !app.paint.taken_back.is_empty() && !matches!(app.paint.studio.progress(), Progress::Starting) {
            app.paint.taken_back.clear();
        }
        return;
    }
    match app.paint.studio.progress() {
        Progress::Starting => return,
        Progress::Failed(why) => {
            app.paint.waiting.clear();
            app.toast(format!("Painting isn't available: {why}"));
            return;
        }
        Progress::Ready => {}
    }
    // (those of another file stay until that file is the one open)
    let file = file_of(app);
    let (now, later): (Vec<Waiting>, Vec<Waiting>) = std::mem::take(&mut app.paint.waiting).into_iter().partition(|w| w.file == file);
    app.paint.waiting = later;
    for Waiting { layer: id, job, .. } in now {
        if app.paint.mode == Mode::Edit(id) {
            sync(app);
        }
        // The open board when it is this layer's, else one for this stroke.
        let own = app.paint.open.take_if(|o| o.id == id);
        let kept = own.is_some();
        let Some(mut open) = own.or_else(|| is_paint_layer(app, id).then(|| make_open(app, id)).flatten()) else { continue };
        match job {
            Job::Stroke(stroke) => {
                if open.board.begin(&stroke) {
                    open.board.add(&stroke.samples);
                    if let Some(rect) = open.board.end() {
                        commit(app, &mut open, rect);
                    }
                }
            }
            Job::Fill(pour) => run_pour(app, &mut open, pour),
        }
        if kept || (app.paint.mode == Mode::Edit(id) && app.paint.open.is_none()) {
            app.paint.open = Some(open);
        }
    }
}

/// The top of the Design panel while painting: the colour panel when pinned (G20.4) and the Layers
/// of the open painting (G20.3).
pub(crate) fn sidebar(app: &mut FigApp, ui: &mut egui::Ui, doc: &Document) -> bool {
    // (G20.4: the colour panel, when pinned, comes first)
    let colour = colour::section(app, ui);
    if colour {
        crate::widgets::separator(ui);
    }
    stack::section(app, ui, doc) || colour
}

/// In the paint colour's picker: "Pin to the sidebar", unless the colour panel is pinned already.
pub(crate) fn pin_offer(app: &mut FigApp, ui: &mut egui::Ui, t: &crate::theme::Tokens) {
    if !colour::pinned(app) {
        colour::pin_button(app, ui, t);
    }
}

/// The `paint.color.pin` request: the colour panel pinned to the Design panel or let go (G20.4).
pub(crate) fn pin_request(app: &mut FigApp, data: &serde_json::Value) {
    colour::request(app, data);
}
