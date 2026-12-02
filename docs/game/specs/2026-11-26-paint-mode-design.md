# G18 — Painting (design)

Owner's request, 2026-11-26. Digital painting inside Graybox, replacing the Draw mode behind the
pencil icon of the mode switcher. The top reference is Procreate; Photoshop (for illustration) and
Affinity Designer (drawing in vector or in pixels in one place) are the others.

His words, in short: draw inside shapes with the shape already applied as a mask; opacity works;
keep the colour picker; keep the layers as they are (a layer inside another uses its parent as a
mask) and also allow layer groups, which are not the same as nesting; pen tablet support; add
well-known brushes from Photoshop, Affinity Designer and Procreate.

## Decisions taken with the owner (2026-11-26)

| # | Question | Decision |
|---|---|---|
| P1 | Where do I paint? | A **paint layer on Graybox's canvas**. It behaves like the sprite: created with a size in pixels (presets, e.g. 2048×2048), double-click to paint, Esc to leave. It lives beside frames and game UI. Not a separate full-screen document. |
| P2 | Vector or pixel? | The pencil's mode becomes **Paint**, with a **Pixel / Vector** switch inside it, as in Affinity. Pixel uses the new brushes. Vector keeps today's pencil and eraser, **but the vector brush must get much better** (he finds it "bem ruim"), and both get **stroke stabilisation**, including the kind "where it looks like you are pulling a little string". |
| P3 | Painting inside a shape | Select the shape (rectangle, ellipse, frame, any) and enter Paint mode: the painting is born **inside it, already clipped** by its outline. Resizing the shape later does not stretch the painting; the shape only shows more or less of it. (G20.1, the owner, 2026-12-02: now the painting grows and shrinks with the shape, at its resolution: `cmd/paint_stretch.rs`.) |
| P4 | First version | Brush, eraser, smudge, fill bucket, eyedropper. The brush library with import from Procreate and Photoshop. Size, opacity and stroke smoothing. Layers: blend mode, opacity, alpha lock, clipping mask, groups. Pen pressure and tilt. **Complete selection** (he added it to the first version). |
| P5 | His tablet | **One by Wacom** (no screen, pressure, no tilt, no eraser end). Windows 11. |
| P6 | Browser build | The first version **paints only in the desktop app**. In the browser a file opens and shows its paintings, but cannot paint them. Painting in the browser is a later step. The wasm build must keep compiling and running (`cargo xtask wasm`). |

Already settled by his message: the colour picker and the Layers panel stay Graybox's own; opacity
works; a layer inside another is masked by its parent; a group does not mask.

Later, in steps (not the first version): the full brush editor (a "Brush Studio"), adjustments
(hue, curves, blurs), distort/warp/liquify, symmetry and drawing guides, PSD export, painting in the
browser, Affinity brush files (no public reader exists).

Open with the owner: **what exactly is bad about today's vector pencil** (asked 2026-11-26; needed
only for G18.8).

## The reference: ProCraft

<https://github.com/artcraft-android/procraft> is a sibling of FigCraft (same family of apps):
Rust, **MIT OR Apache-2.0**, wgpu **30** (the version Graybox already builds), egui 0.37 on the
desktop. Because the licence is ours and the stack matches, **we reuse its code rather than write a
painting engine**. What it has that we need:

- `crates/engine` (`procraft-engine`): no GPU, no platform code; depends only on serde, serde_json
  and miniz_oxide. Brushes and their settings, stroke geometry (stroke path, stabilisation, taper,
  shape and grain sources, wet mix, colour dynamics, pressure and tilt), selection, transform, fill,
  and readers for brush files: Procreate (`.brush`, `.brushset`, `.brushlibrary`), Photoshop
  (`.abr`), GIMP (`.gbr`, `.gih`, `.vbr`), Krita (`.kpp`, `.bundle`), Clip Studio (`.sut`, `.sutg`).
- `crates/gpu` (`procraft-gpu`): the wgpu renderer for strokes, layers and compositing. Layers are
  premultiplied RGBA8 textures. It makes its own device today (`Gpu::for_surface`, `headless`, with
  `pollster::block_on`); there is no constructor from an existing device.
- `crates/core` (`procraft-core`): the app session above the renderer, the stock brush library
  (394 brushes in 37 sets, settings in `stock_brushes.rs`, every shape and grain drawn in code), and
  heavy dependencies we do not want (UniFFI, wasmi, cosmic-text).
- `desktop/src/pen*`: how its desktop app reads a pen on Windows.

Rules for reuse:

- Keep its licence notices; add ProCraft to `NOTICE` and, for any file brought in as an asset
  (a brush library file, a shape), a row in `ATTRIBUTION.md`.
- **Stock brushes**: ProCraft's own stock library is allowed (MIT OR Apache-2.0, drawn in code, see
  its `docs/stock-brushes.md`). Never ship a brush file from Procreate, Adobe, Affinity or anyone
  else. Brushes the owner imports are his data: they live in his settings folder or his file, never
  in this repository.
- Our code stays in our own places: a new crate for the simulation side and
  `crates/ui-egui/src/game/paint/` for the UI. Upstream FigCraft files are touched only at small
  named hooks, each listed in `STATUS.md`.

## How it fits Graybox: the architecture (settled in G18.0, 2026-11-26)

Proven by the spike: two real ProCraft brush strokes painted into a paint layer of the running
app, saved, reopened, a third painted and undone. The later milestones build on this as it is.

### How ProCraft's code comes in

- **A git dependency pinned to one commit**, not a vendored copy: `procraft-engine` and
  `procraft-gpu` at `cab1062d358e5628650ea581151c2f0e0e858a1c` (root `Cargo.toml`). Nothing is
  patched; a ProCraft update is a new `rev` and a run of the paint tests. Graybox already takes
  `craft-libs` the same way. `NOTICE` names it. One part is copied (G18.3): see "The brush
  library".
- **Only those two crates.** `procraft-core` (UniFFI, wasmi, cosmic-text, the app session) stays out.
- **The brushes that ship.** `procraft_engine::library::library()` gives ProCraft's own 21 sets
  (204 brushes) with no further code: that is the library Graybox ships. ProCraft's 394-brush
  "stock" library (data in `procraft-core`, `stock_brushes.rs`) is **not** brought in: its own
  documents call it variants of another app's default brushes, which this repository's asset rule
  does not allow without the owner's word. He was asked twice and did not say yes, so it is out
  (STATUS, Decisions, G18.3, has the path to bring it in should he ever say yes).

### The GPU: a device of its own

`procraft-gpu`'s `Gpu` can only be made by its own constructors (its other fields are private), so
sharing eframe's device would need a patch, hence a vendored copy of about 70 000 lines. We don't:
**the brush renderer has its own wgpu device** (`Gpu::for_canvases_from`), beside the window's.

- Why it is the better route here, not only the cheaper: the window's device is made by upstream
  FigCraft's start-up code (its backends, FXC, its limits, its retries), ProCraft's renderer wants
  its own (the adapter's limits, its error and lost-device handlers, its pipeline cache). Two
  devices keep both as their authors made them, and a fault in the paint device (a lost device, a
  validation error) can't take the window down.
- What it costs, measured on the owner's machine (RTX 4070, Direct3D 12, dev build, a 2048×2048
  layer): painting a stroke's new samples and reading a 400×400 box back, **under 1 ms a frame**;
  reading a whole stroke's box (1625×626) 5 ms; the whole layer 17 ms. So the live stroke is shown
  by reading back the box that changed each frame and drawing it with egui; no texture is shared.
- **Start-up**: making the device and compiling the renderer's pipelines takes 6 to 13 s on
  Direct3D 12 (FXC), about 3 s on Vulkan. Since G18.1 this runs on a background thread
  (`Device::shared`, thread "paint-device") **as soon as the open file has a paint layer or Paint
  mode is entered**, so it is usually over before the first stroke. A stroke drawn before it is
  over is not lost: it shows as a plain line with a notice ("Preparing the brushes… you can draw
  already") and is painted, in order, each as its own undo step, the moment the renderer is ready.
  Direct3D 12 is tried first on Windows, as for the window (upstream found a Vulkan driver that
  takes the app down); then ProCraft's own order.
- A file with no paint layer never wakes it, so a session that never paints pays nothing.

### Crates and layers

| Crate | Layer | What |
|---|---|---|
| `crates/paint` (`figcraft-paint`) | L2, pure, builds for wasm | `Raster` (straight RGBA8), `PaintLayer` (size + tiles, its plugin-data storage), `Stroke`/`Sample`/`Patch`, the `Rasterizer` trait |
| `crates/paint-gpu` (`figcraft-paint-gpu`) | L3, desktop only (empty on wasm) | `Device` (the shared device and its warm-up), `Painter` (the brushes), `Surface` (one paint layer on the GPU: `begin` / `add` / `settle` / `end` / `cancel` / `read` / `shown` / `upload`), `Painter: Rasterizer` |
| `crates/engine/src/cmd/paint_layer.rs` | L5 | the `paint.*` commands; `set_rasterizer`; what keeps a layer's pixels with its box (`settle`), with a copy (`copy_tiles`) and with an SVG/PDF export (`flattened`) |
| `crates/doc/src/paint_tiles.rs` | L1 | the tile pictures a node uses, read from its plugin data without knowing the format's crate (so `node_images`, the clipboard, library publishing and the unused-image sweep count them) |
| `crates/render/src/paint_layer.rs` | L3 | draws a paint layer (tile and picture caches) |
| `crates/ui-egui/src/game/paint/` | L6 | Paint mode: `mod.rs` (the editor's state, entering and leaving, keeping the board in step, the commit), `board.rs` (the `Board` / `Studio` seam: the GPU on desktop, "desktop only" on wasm, a plain-memory stand-in in tests), `input.rs`, `draw.rs`, `panel.rs` |

The engine knows no GPU. The app installs the `Painter` as the engine's rasterizer
(`cmd::paint_layer::set_rasterizer`); without one (browser, CLI, MCP without the app) `paint.stroke`
says so and everything else works.

### Where the pixels live

- **A paint layer is a Rectangle node** whose plugin data has `graybox.paint`: JSON
  `{v, width, height, tile, tiles: {"column,row": imageKey}}`. Its pixels are cut into **256×256
  tiles**; each tile that has paint is a PNG (straight RGBA8) in the document's image store
  (`doc.images`, keyed by content hash, saved as `images/<hash>` in the `.figcraft` archive). A clear
  tile has no entry and no file.
- Why tiles in the image store and not one picture or base64 in plugin data: a stroke rewrites only
  the tiles it touched (a few KB), so the undo history, a live session and a save all carry a small
  change; the store already travels through saving, versions, branches and collaboration; identical
  tiles (a duplicate layer) are stored once.
- **One stroke = one command = one undo step.** `paint_layer::write` computes the tiles that end
  up different, adds their PNGs, updates the description, and removes from the store the pictures
  no paint layer and no fill uses any more (undo restores the document that had them). A change
  that changes nothing leaves the document untouched: no undo step.
- **The tiles are cut from an endless sheet** (G18.1): the description also has `ox`, `oy` (where
  the layer's top left pixel is on that sheet; tile columns and rows may be negative) and `scale`
  (page units a pixel takes, 1/64 to 64, default 1). The layer is a window on the sheet:
  - **Resizing the layer by its handles grows or crops the window** (as the sprite board does):
    the painting stays where it is on the page and is never stretched; pixels are added on the
    side that was dragged or cut there (tiles wholly outside leave the file, the ones on the new
    edge are rewritten). It rides on the resize's own undo step (`derived::normalize` calls
    `paint_layer::settle`), so every way of changing the box (handles, the W/H fields, a command,
    a parent's constraints or auto layout) does the same. `paint.canvas` does it by numbers.
  - **Scaling the picture is an explicit action**: `paint.scale` (the Scale field of the Design
    panel's Painting section) changes `scale` and the box together and keeps every pixel.
- Limits: a side is at most **4096 px** (`raster::MAX_SIDE`); `paint.create`'s default is 1024×1024
  (the app's New painting offers 2048×2048 first, with 1024, 1080p and 4K presets).
- Premultiplied pixels (the brush renderer's) and straight ones (the file's) convert without loss
  in the direction that matters (`Raster::from_premultiplied` then `premultiplied`, tested for
  every value).

### Commands (G18.0)

`paint.create {x, y, width, height, parent, name, select}`, `paint.stroke {id, points: [[x, y,
pressure?, time?]], brush, color, size, opacity, erase, pen, seed}` (through the rasterizer),
`paint.put {id, x, y, width, height, pixels}` (stores pixels painted elsewhere: what the editor's
live strokes commit with from G18.1), `paint.get {id, png?, x, y, width, height}`. All are in the
junk-parameter sweep.

Added in G18.1: `paint.canvas {id, width, height, anchor | offset}` (grow or crop), `paint.scale
{id, scale | width | height}`, `paint.mode {id?, on?}` (asks the app to open the layer; not
undoable) and `paint.brush {brush, size, opacity, color, eraser}` (what the next strokes of Paint
mode are painted with; not undoable; it is how a script or the control channel sets the brush
until G18.2 gives it a UI).

Added in G18.6: `paint.lock {id?, on?}` (the layer's alpha lock) and `paint.clip {id?, on?}` (its
clipping mask: it shows only where the layer below it does); both take the selected paint layer
when no `id` is given, toggle when no `on` is given, answer `{id, on}` and are one undo step.
`paint.inside {id?}` gives the painting inside a layer (the selected one when no `id` is given),
making it when there is none yet: `{id, made}`. `paint.create` takes `index` (its place among its
parent's layers); `paint.get` says `lock: true` and `clip: true` when they are on. All are in the
junk-parameter sweep.

Added in G18.8: `paint.pencil {size?, color?, opacity?, close?, taper?}` (what the vector Pencil
draws with: the line's width, 0.1 to 1000, which is its width at full pressure with a pen; a
colour, or `null` for black, or white over something dark; an opacity of 0 to 1; whether a stroke
that ends where it began closes; whether a line drawn without pressure thins out towards its
ends). Not undoable; with nothing given it says what is set; the chip beside the switch follows
it. In the junk-parameter sweep.

Added in G18.10: `paint.pencil {inside?}` (the layer the Pencil's lines are born inside: an id, or
`null` for none; the answer always carries `inside`, `null` when there is none or the layer is
gone). Naming only the layer leaves the pencil's line as it was. `paint.clip` takes any layer now,
not only a painting (the selected painting, else the one layer selected, when no `id` is given).

Added in G18.11: `paint.resolution {id?, density}` (undoable; the pixels a page unit has, 1/64 to
64; → `{id, density, width, height, changed}`), and `density?` on `paint.inside` (default: the rule
in "Resolution" below). Both in the junk-parameter sweep. `paint.brush {size}` is the brush's
width on the page.

Added in G18.7: `paint.select {id, kind, op?, from?, to?, points?, x?, y?, tolerance?, radius?}`
(`kind`: `rect`, `ellipse`, `lasso`, `color`, `all`, `none`, `invert`, `feather`; `op`: `replace`,
`add`, `subtract`, `intersect`), `paint.clear {id}` (clears what is selected, the whole painting
when nothing is), `paint.transform {id, matrix}` (lifts what is selected, carries it through the
matrix and lays it back over what is there; the selection goes with it) and `paint.paste {id, png,
x?, y? | matrix?}` (lays a picture over the layer; the selection is let go). Each is one undo
step. `paint.stroke` and `paint.fill` change only what is selected; `paint.get` says `selection`
(the box round it) and takes `selected: true` with `png`; `paint.brush` takes the tools
`marquee`, `ellipse`, `lasso`, `wand` and `move`. All are in the junk-parameter sweep.

Added in G18.5: `paint.steady {mode?, amount?, length?}` (how strokes are steadied: `off`,
`smooth` with an amount of 0.01 to 1, or `string` with a length of 2 to 200 screen points; asks
the app, not undoable).

Added in G18.4: `paint.pen {curve}` (the app's pressure curve, 0.25 to 4; asks the app, not
undoable).

Added in G18.3: `paint.brushes {search?}` (the library set by set, the names `paint.brush` and
`paint.stroke` take); `paint.brush.import {path?}` (asks the app to import a `.brush`,
`.brushset` or `.abr` file; with no path the app asks for one, which a programmatic call
never sees); `paint.brush.remove {file}` (an imported file, by the name the app keeps it under).
None is undoable; none writes a file in the engine (the app does), so all three are in the
junk-parameter sweep.

Added in G18.2: `paint.stroke` takes `tool` (`paint`, `erase`, `smudge`; `erase: true` is the
older spelling); `paint.fill {id, x, y, color?, tolerance?}` pours a colour over the joined area
of like colour through the rasterizer (one undo step; `tolerance` 0 to 1, 0.1 when not given);
`paint.brush` takes `tool` (`brush`, `eraser`, `smudge`, `fill`, `eyedropper`) and `tolerance`,
and sets brush, size and opacity on the tool in hand.

### Paint mode's tools (as built in G18.2)

- The toolbar's mode switcher is Paint · Pixel · Design. Paint is two things under one name: the
  brushes on a paint layer (**Pixel**) and the vector pencil (**Vector**), chosen with a small
  switch that floats over the pill. The switch shows over Paint mode's own pill, and over the
  app's toolbar while the pencil or its eraser is in hand.
- (Since G18.7 the pill also has the selection tools and Move: see "Selection".)
- Five tools: brush, eraser, smudge, fill, eyedropper (B, E, S, G, I). Brush, eraser and smudge
  are strokes (`figcraft_paint::Tool::{Paint, Erase, Smudge}`) and each keeps its own brush, size
  and opacity. Fill and eyedropper are clicks.
- **The live tip**: ProCraft's path smoothing holds back the last points of a stroke until the
  next sample comes, which showed as the stroke trailing the pointer. Each frame the stroke is
  now drawn up to the pointer with a tip that is taken back when the next sample arrives
  (`StrokeBuilder::add_kept`, `tip_now`, `set_tip`), and the pen-up lays only what it changes
  (`finish_changed` / `end_with`). With no stabilisation the tip is under the pointer.
- **Fill** (`crates/paint-gpu/src/fill.rs`): the whole layer is read, ProCraft's flood finds the
  joined area within the tolerance, and where the seed is clear the fill runs under the edges of
  the paint around it (`under_edges`), so a ring filled inside keeps no pale rim. The patch is
  uploaded to the board and stored like a stroke.
- **Eyedropper**: takes the colour the page shows under the pointer (everything drawn there, not
  the layer alone). Alt holds it with any tool.
- **Colour**: Graybox's own picker, through slot `PAINT` of `game/pixel/colors.rs`.

### The brush library (as built in G18.3)

- **`figcraft_paint_gpu::library`**: `Library` is the sets (`Set { name, file, brushes }`, each
  brush an `Entry { key, name, brush }`), the app's own first (`Library::stock`, in ProCraft's
  shelf order). `library::shared()` is the one library of the app, behind a lock, with a version
  number that changes whenever it does: the open painting, the `paint.stroke` command
  (`Rasterizer::brushes` / `brush_sets`) and the brush list all read it.
- **Keys**: the app's own brushes go by their name, an imported one by `file stem/name`; a name
  twice gets ` 2`, ` 3`. `""` is the default brush (`Round Pen`).
- **Import** (`library::read`): the bytes are tried as a set file, a brush file and a Photoshop
  file, in that order, with ProCraft's own readers (`procraft_engine::brushfile`, `abr`); what
  turns a file's settings into a `Brush` (`brush_from`, `abr_brush`, the stand-ins for the images
  a file only names) is ProCraft's `crates/core/src/brush_files.rs` and `stand_ins.rs`, **copied**
  into `crates/paint-gpu/src/procraft/` (headers say from where, at which commit, and what was
  left out). **The stand-ins are never reached**: an image a file only names is taken out of the
  file first (`without_named_images`: the round tip, or the soft round by its name; no grain, no
  material image), because ProCraft's stand-ins are drawn to measurements of the image named; the
  import's outcome counts those brushes (`Outcome::Imported { plain }`) and the toast says a plain
  tip stands in. Limits: 512 MB a file, 4096 brushes a file, 512 files. A file that isn't one is
  refused with a sentence; the tests cut short and scramble files of their own making.
- **Where imports live**: `Shared::import_path` reads the file on a thread, writes a copy into the
  folder (`<settings>/Brushes`: the app gives it with `Studio::keep_in`, from the folder its
  preferences are in) and adds its sets. `Shared::load` reads that folder once, in the
  background, when the renderer is first woken. `Shared::remove` takes a file out of both (a
  plain file name only, never a path).
- **Previews** (`figcraft_paint_gpu::preview`): `Previewer` paints ProCraft's sample stroke
  (`procraft_engine::preview::samples`) with the brush on a small surface of its own and hands
  back the ink, a quarter the size. `Previews::shared()` does it on a thread: the list says which
  keys are in view (`want`), takes what is ready (`take`), and is asked for a frame when one
  arrives.
- **The interface** (`game/paint/brushes.rs`): `Picker` is the list's state. The studio trait
  (`board.rs`) carries the library to it (`shelf`, `shelf_version`, `import`, `imported`,
  `remove`, `want_previews`, `previews`), so tests run it on the real library with stand-in
  previews and the browser build has none. The library is read only when it is needed (the list
  opens, or a tool has a brush of its own) and again when its version changes. Each tool's
  brush, size and opacity and the Recent list are kept in the preferences
  (`plugin_settings["graybox.paint"]`), written a moment after they change and when Paint mode is
  left.
- **The pill** (`panel.rs`): tools, colour, the options' room (`OPTIONS_W`: brush button, size,
  opacity; the fill's tolerance; the eyedropper's hint), the layer's size, Done. Its width is
  the same for every tool.

### Layers (as built in G18.6)

- **Blend mode and opacity** are the node's own, set in the Design panel as for any layer.
- **Alpha lock** is a flag in the layer's plugin data (`graybox.paint.lock`), set with
  `paint.lock`. Every way of painting reads it from the layer: `paint.stroke` and the editor's
  strokes carry it as `Stroke.lock` (ProCraft's `preserve_alpha`), `paint.fill` gives it to the
  fill (the alpha stays; a click on a clear pixel changes nothing). The eraser erases all the
  same, as ProCraft's does.
- **Clipping mask** is a flag too (`graybox.paint.clip`, set with `paint.clip`): the layer shows
  only where the layer below it in its parent does. "Below" is the nearest sibling under it that
  is not itself clipped, so clipped layers stack on one base; with nothing below, or a mask
  below (a mask already clips what follows it), it shows whole; with its base hidden it is
  hidden. `figcraft_doc::paint_tiles::clip` answers that for everyone. The renderer's
  `draw_layer` asks `paint_layer::clipped`, which draws the layer through upstream's
  `draw_masked` with the base as an alpha mask; the base is drawn as usual, in its own turn.
  What flattens a painting (SVG, PDF) multiplies the base's alpha in (`clip_coverage`).
- **Painting inside a layer (P3)** is `paint.inside`: a frame, group, section or component holds
  the painting as its top child, as large as itself (a frame clips it by its own Clip content, a
  group never does); any other layer (a shape, a text, an instance, another painting) gets a
  painting right above it, as large as its box, with the clip flag on. Nothing is converted and
  no mask group is made: the Layers panel shows the shape and, above it, the painting with a
  small arrow. A layer larger than 4096 gets a painting with fewer, larger pixels. Asked again,
  the command gives the painting that is there.
- **In the app** (`game/paint/layers.rs`): the pill has two buttons after the pen's, "Alpha
  lock" and "Clip to the layer below", with their state; the Layers panel shows a painting with
  the brush and marks a clipped layer with an arrow. Entering Paint mode with one layer selected
  that is not a painting paints inside it (`paint.inside`); a painting made that way and left
  without a stroke is taken away again (the step is undone). The Pixel side of the switch
  reached from the vector pencil paints inside nothing (what is selected is what was drawn).
- **The open layer in its place** (`game/paint/inplace.rs`). The live picture is still a quad
  drawn over the canvas, but two pictures of the page around it are drawn with it, one under and
  one over, so it shows clipped, behind what is in front and through its parents' opacity, as the
  page will show it once the stroke is stored. They come from the document's own renderer: the
  layer's box on screen is drawn three times, with the layer empty (N), all black (B) and all
  white (W). With ordinary blending the screen is linear in the layer's colour: W − B is how much
  of the layer reaches the screen (T), B is what is in front of it or shows instead of it, and
  N − B what shows through it. The picture over is B with the alpha 1 − T; the picture under is
  (N − B) / T, opaque. Under, live, over, three plain quads, give N where nothing is painted and
  the stored page where something is (a test compares the two through the renderer).
  - Made when the layer opens, when the document changes around the layer (never for a stroke
    stored on the layer itself: `inplace::kept`), and 120 ms after the view stops moving; not
    under a stroke. Meanwhile the ones there are drawn where they belong on the page, stretched.
    They cover the layer's box on screen and 160 points beyond the canvas's edge.
  - Not made, and the layer drawn over everything as before, when the canvas shows outlines,
    whole pixels (pixel preview) or a soft proof, or when the layer or a layer it is in is hidden
    (it can still be painted on).
  - Limits: while open, the layer shows without its own effects (its blend mode, its opacity and
    the layers clipped to it do show since the G18.6 leftovers: `game/paint/dress.rs`); inside a
    parent that blends, is faint or has effects it blends as Normal; a blend mode on a layer in
    front of it is approximated where it overlaps the paint.

### Selection (as built in G18.7)

- **What it is**: one byte of coverage for each pixel of the layer (`figcraft_paint::Mask`,
  `crates/paint/src/select.rs`), kept as a grey PNG in the document's images and named by the
  layer's plugin data (`graybox.paint.selection`). It is the layer's own: saved with the file,
  undone and redone like any change, and it follows the canvas when the painting grows or is
  cropped (it is in the painting's pixels, so scaling the painting on the page leaves it as it
  is). A soft edge (feather) selects in part.
- **Making one** (`paint.select`): a rectangle, an ellipse, the inside of a freehand line (even-odd,
  up to 20 000 points), or the joined area of like colour round a pixel (ProCraft's flood, with a
  tolerance); each replaces, adds to, takes from or intersects the one there. All, none, invert
  and feather (a box blur run three times, 0.5 to 250 pixels) act on the one there.
- **Painting inside it**: every way of painting keeps to it. The engine's `paint.stroke` and
  `paint.fill` mix what they painted with what was there by the coverage (`Mask::confine`). The
  open layer's board gives the mask to ProCraft's canvas (`Canvas::set_selection`), whose stamp
  and smudge shaders multiply by it, so the live stroke is confined on the GPU as it is drawn;
  the fill confines its patch before it is uploaded. `paint.put` stores what the board painted
  as it is (confining twice would thin a soft edge).
- **Moving, scaling, turning** (`crates/paint/src/place.rs`, `paint.transform`): the selected
  pixels are lifted (`lift`: the piece, and the layer without it), carried through a matrix and
  laid back over what is there (`placed`, `lay`); the selection is carried too (`moved`). A move
  by whole pixels, a flip and a quarter turn copy pixels exactly; anything else is resampled
  once: bilinear in premultiplied colour, each new pixel averaging a grid of spots (up to 8×8)
  when the piece shrinks, on up to 8 threads for large pieces (one on wasm).
- **In the app** (`game/paint/select.rs`, `float.rs`):
  - Tools: rectangle (M), ellipse (M again, or Shift+M), freehand (Q), automatic (W), sharing
    one button of the pill, and Move (V). Shift adds, Alt takes away, both intersect; the pill's
    four buttons do the same and light up with the keys. Shift after the press squares.
  - The chip right of the Pixel / Vector switch: select all (Ctrl+A), deselect (Ctrl+D), invert
    (Shift+Ctrl+I), feather (a field and a button).
  - The outline ("marching ants") is the mask's edge at half coverage as closed lines along
    pixel sides (`Mask::outline`, made once for each selection), drawn each frame as one mesh:
    a white line with black dashes that move; only the part in sight is drawn.
  - **The floating piece**: with Move in hand what is selected is lifted at once: the board
    shows the layer without it and the piece is one texture drawn through a matrix, so carrying,
    scaling and turning it cost a quad a frame and resample nothing. It lands (`paint.transform`,
    one undo step) on Enter, another tool, Done, a save or an export; Esc or Ctrl+Z put it back.
    A piece nobody touched lands as nothing.
  - **Cut, copy, paste, delete**: copy keeps the pixels in the app and puts a picture on the
    system clipboard (the sprite's path: `services::egui_copy_png`). Paste takes, in order, a
    picture another program copied (floating in the middle, made to fit), our own copy (floating
    where it was copied), the copy a sprite made; it lands with `paint.paste`. A sprite pastes
    what a painting copied, and Design pastes it as a picture layer. No test touches the real
    clipboard (a stand-in for the app's services).
  - While the renderer is still starting, the outline is read from the document and strokes that
    wait are painted inside the selection once it is ready.
- Limits: a floating piece shows as Normal at the layer's opacity until it lands; a feathered
  selection moved leaves a faint ring where it was (its edge pixels are taken in part); the
  automatic selection refuses, with a line saying so, while strokes still wait for the renderer;
  a stroke drawn while the renderer starts shows as a plain line across the selection until it
  is painted; in the browser build
  paintings are read-only, so there is no selection to make there.

### The vector pencil (as built in G18.8)

What was wrong before (looked at in the release app, written down before any change): no curve
was fitted (every sample became a point joined by straight lines: 170 points for a slow curve, a
14-sided polygon for the same curve drawn fast); the accuracy was in page units, not screen
pixels; the line was always 2 wide in black or white; a pen's pressure showed only once the pen
was lifted; a shape drawn back to its start stayed open.

- **The fit** (`figcraft_paint::fit`, `crates/paint/src/fit.rs`, pure, built for wasm; our own
  code after Schneider's published method, "An Algorithm for Automatically Fitting Digitized
  Curves", Graphics Gems, 1990). The samples are cut at their corners, and each run between two
  corners is covered with as few cubic curves as will do: each curve reaches as far along the
  samples as one curve can while staying within the tolerance of them (least squares, the
  samples' places on the curve corrected a few times), then the next begins. A hand's tremor
  inside the tolerance leaves no point behind.
  - Tolerance: 1.5 screen pixels at every zoom (`pencil::tolerance`).
  - A corner is a turn of 50 degrees or more made at once: measured over a window of four
    tolerances, and at least 0.7 of it over half that window (a curve turns half as much over
    half the way). Each way is taken to the middle of several samples, so a mouse's whole
    pixels do not make corners of a curve. Samples far apart (a fast hand) need a sharper turn,
    up to 120 degrees: a hand slows down at a corner, so few samples in a turn mean a curve.
    A sample much further off than the window is not looked at: a line that goes straight out
    and straight back keeps the point it turned at.
  - A run that stays within the tolerance of the straight way between its ends is one straight
    line. Curves that meet inside a run share their tangent, taken from the parabola nearest
    to the samples around the joint (least squares), not from two samples. At a corner and at
    the stroke's two ends the curve's handle is free: it is found with the curve (four unknowns
    instead of two), so the line does not hook where it starts or stops. A last piece much
    shorter than the one before it is evened out with it.
  - It is fed sample by sample (`Fitter`): the runs that end at a corner two windows behind
    the pen, and of a long smooth run all but its last two curves, are settled and never change
    again; the same samples always give the same pieces. The canvas draws the stroke in hand
    from them, so the line does not change when the pen is lifted.
- **Width by pressure**: the layer's own width profile (upstream's `widthProfile`, up to 64
  points, drawn by the canvas and by every export as the outline of the stroke). The pencil's
  Size is the line's width at full pressure; lighter is thinner, down to 0.08 of it. The
  pressure goes through Paint's pressure curve (G18.4), is smoothed a little, and only the points
  where the width changes its course are kept (`pencil::widths`). The stroke in hand is drawn
  with that width (a soft-edged strip with round ends, `vector::ribbon`). A mouse draws a line
  as wide all along; with **Taper** on, one that thins out towards its ends (the `taper` preset).
- **Closing**: a stroke that ends within 8 screen pixels of its start (or three quarters of its
  own width, when that is more), after going well away from it, becomes a closed shape: fitted
  anew as a loop, smooth where it closes unless it arrives at an angle. A ring shows round the
  start while letting go would close it. It has no fill (the Design panel gives one). A switch
  in the chip turns it off.
- **The chip** beside the Pixel / Vector switch (`game/paint/vector.rs`): the colour (Paint's
  own, in Graybox's picker; half black, half white until one is chosen: the pencil then draws
  black, or white over something dark, as it always did), Size, Opacity, Taper, Close shapes.
  Kept in the preferences with the brushes' settings.
- **What it leaves** is an ordinary vector layer named Vector: stroke colour with the opacity as
  the paint's own, weight, round caps and joins, no fill. The Design panel edits all of it, and
  its points with the vector editing tools. One undo step.
- **Smoothing** Off, Smooth and String is G18.5's, shared with the brushes: the pointer is
  steadied before the pencil gets it, and the fit works on the steadied samples.
- Without the Paint panel's line (a command, a test, a headless tool) the Pencil keeps
  its width of 2 and its black or white, and pressure widens it as it did (its width at medium
  pressure, a tenth to twice it); the fit, the closing and the preview are the same.
- A hairpin tighter than about 3 screen pixels comes out as a pointed corner.
- With String, as in Pixel, the line stops a string's length behind the pointer: a shape drawn
  that way does not close, and a tick shorter than the string draws nothing.
- The Unity export renders a layer's sprite over the layer's box, so a wide stroke loses half
  its width at the box's edges (any stroked line does; not fixed here, see STATUS "Next").
- Not built: continuing a line from its end with the pencil (the Pen tool does it: with the
  stroke selected, press on its end point). A stroke seen through (opacity under 100%) shows
  darker in hand where it crosses itself; lifted, it is even.

### Drawing in vector inside a shape (G18.10)

The owner's P3 was "draw inside shapes with the mask applied", for drawing "in vector or pixel".
G18.6 built the Pixel half only: the pencil's line went into the frame under its first point, or
the page, whatever was selected. This is the Vector half.

- **What he does.** A shape, a text, a picture, a frame or a group selected, and the Vector side
  chosen: every line is born inside that layer and shows only where it does, the stroke in hand
  included. The layer stays selected and stays the target for the next strokes, until he selects
  something else (which becomes the target, when it can be one), clicks the ✕ of the tag, or
  puts the pencil down. A tag over the Pixel / Vector switch says "Inside (name)".
- **The mechanism: the same mark as a clipped painting** (`graybox.paint.clip` in the layer's
  plugin data, `figcraft_doc::paint_tiles::CLIP_KEY`), on an ordinary vector layer placed right
  above the shape (above the layers already clipped to it). Why this and not a Figma-style mask
  (`is_mask`):
  - The document model's clip rule (`paint_tiles::clip`), the renderer
    (`render::paint_layer::clipped`), hit testing (`paint_tiles::clipped_out`), moving with the
    shape (`paint_layer::follow`, G18.9) and the Layers panel's arrow (`layers::row_mark`) were
    written for *a node with that key*, not for paintings only. A line gets all five with no new
    rule, and looks in the Layers panel exactly as a clipped painting does: the Pixel side and
    the Vector side are one feature.
  - The shape stays what it is: an ordinary layer with its own look, at its own place. A mask
    in the Figma sense hides the mask layer, so the shape would have to be duplicated and the
    pair wrapped in a group, changing the layers the owner made and what Unity is given.
  - For a frame, a group or a section nothing is marked: the line is its top child, the frame
    clips as it always does, a group does not (the same rule as `paint.inside`). In an auto
    layout the line is taken out of the flow (`absolute`).
- **Where it lands** (`cmd::paint_layer::inside`, `crates/engine/src/cmd/paint_inside.rs`):
  `home(doc, target)` gives the parent, the index and whether to mark; `paint.pencil`'s `finish`
  uses it instead of the frame under the stroke's first point. The target is held in
  `ToolState.graybox_inside` with the file it belongs to, and checked each time it is read
  (another file, a deleted layer, a part of an instance: none). The line is not selected, so
  the selection that started it stays.
- **Which layer a selection means** (`inside::suits`, asked by the app each frame the Pencil is in
  hand and the selection has changed, `vector::aim`): a frame, group or section is itself; a
  layer already clipped means the layer it is clipped to; a hidden layer, a part of an instance,
  a line (an open path with no fill, or a box thinner than 2) and a lone painting mean none. The
  line the pencil has just drawn and selected is not taken (`inside::take_own`), so drawing with
  nothing selected stays what it was.
- **The stroke in hand** (`vector::through`): the target's coverage is rendered once
  (`render::paint_layer::coverage`: the base's own alpha, or a clipping frame's outline) into a
  texture, kept until the view, the file or the canvas changes, and the stroke's strip is
  drawn through it. Nothing jumps as the pen is lifted.
- **Exports.** PNG, the canvas, Prototype, Play and Unity's sprites go through the renderer and
  need nothing. SVG and PDF draw without it: `flattened_for` puts each run of clipped vector
  layers in a group with a copy of their shape as a mask (`is_mask`, alpha), in the exported
  copy of the document only, and gives the exported ids their group. A hidden shape hides its
  lines there too. **The room an export takes** is what shows: a picture of a shape with its
  lines is as large as the shape, in every format (`inside::shown_bounds`, asked by
  `export_area`; before, a PNG was as large as the lines' whole boxes, hidden ends included,
  while the SVG was not). This holds for a clipped painting too.
- **Pixel and Vector share the layer**: Pixel paints inside the pencil's target; back on Vector,
  the layer the open painting was made inside is selected again. (Before G18.10, going from
  Vector to Pixel with a shape selected did not paint inside it.)
- Limits: a shape with no fill shows the lines only on its outline (alpha is the rule, as for a
  clipped painting); duplicate, delete and reorder of the shape do not take the lines (as for
  paintings); a deleted shape leaves its lines clipped to whatever is then below them (`paint.clip`
  releases them); the tag is the Vector side's (Pixel shows the relation with its Clip button
  and the Layers arrow); a `.fig` export keeps the lines without their clipping; in SVG and PDF
  each run of lines carries one copy of its shape as the mask.

### Resolution (G18.11)

The owner, after painting inside small shapes: "o pixel fica com qualidade muito baixa dependendo da
forma, permita que eu ajuste isso". A painting made inside a layer got as many pixels as the layer
has page units, so a 120 × 40 button got 120 × 40 pixels: blocky zoomed in, played larger or
exported at 2×.

- **What it is.** A painting's resolution is the pixels it has for a page unit ("2×"). It is the
  other way round of `PaintLayer::scale` (page units a pixel takes), which is what the file has
  kept since G18.1, so nothing changes in the file format and every painting already has one. The
  renderer, the exports and the browser build draw a painting by its scale and needed no change.
- **Unity** (`crates/engine/src/unity_export.rs`): a painting had no sprite at all (no fill, no
  stroke, no effect: the export took it for a layer with no look, since G18.1). It now counts as a
  layer that paints, and its sprite is rendered at the painting's own resolution when that is
  finer than the export's scale, within 4096 a side (`sprite_scale`); the layout stays in page
  units, and Unity's Image stretches a simple sprite over its rect. A clipped painting goes as
  what shows of it. A 9-sliced painting keeps the export's scale: its border is in those pixels
  and the package sets pixels per unit from the layout's scale.
- **Changing it** (`paint.resolution {id?, density}`): the layer's box is left alone; the pixels
  are `round(box / scale)` exactly as `settle` counts them, so the edit that follows adds or crops
  nothing. The paint is read whole, made once more on the new pixels (`figcraft_paint::resample`)
  and stored as new tiles; the old tiles and the old selection's picture are let go; the selection
  is carried the same way; alpha lock and clip are plugin-data keys of their own and stay. One
  undo step. No change (the same density) is no step. Refused inside an instance, and when a side
  would pass 4096 pixels, with the size it would have and the most that painting can have.
- **The resampler** (`crates/paint/src/resample.rs`, pure, builds for the browser): premultiplied;
  with fewer pixels each new one is the area average of the old ones it covers (a flat colour stays
  flat, whole-pixel blocks stay sharp, nothing shimmers); with more, Catmull-Rom between the old
  ones (a soft edge stays soft, a sharp one keeps its place with one soft pixel either side). Old
  pixels past the picture's side count as the last one when enlarging (an edge stays as opaque as
  it was) and as nothing when shrinking. Each row is clamped before rows are mixed, so the curve's
  two dips never multiply into a speck at a corner. Colour is clamped to alpha. Work is done row by
  row for each new pixel (no second copy of the picture), on the threads `place::rows` uses.
- **The default for a new painting** (`resolution::fitting(zoom, width, height)`): the first of
  1, 2, 4, 8 that is at least the zoom the page is shown at, never under 2, and no more than the
  largest of them that keeps the longer side within 4096 pixels. A layer too large for 1× gets as
  many as it can (as before). Why: 2 keeps a painting sharp on a HiDPI screen and in a 2× export,
  which is where game UI art is looked at; the zoom is the best sign of how closely he is about to
  paint; steps keep the numbers readable ("2×", not "2.37×") and a painting's pixels whole
  multiples of its box; the cap is the renderer's. Memory: a 1920 × 1080 frame at 2× is 3840 × 2160
  pixels, about 33 MB while it is open, and only painted tiles are stored. `paint.inside` uses it
  when no `density` is given (the session's view zoom), and takes `density`.
- **What new paintings get** is a setting of Paint mode (`resolution.new` in `graybox.paint`
  preferences): Auto (the rule above), or a fixed number. It applies to a painting dragged out on
  the page and to one made inside a layer. A painting made by its size (Create, a click) keeps
  exactly those pixels: a pixel a page unit at Auto (a canvas, as before), and at a fixed resolution
  that much smaller on the page.
- **The interface.** A tag over the Pixel / Vector switch ("Resolution 2×  240 × 80 px"; with no
  painting yet "Resolution Auto  2× at this zoom") opens a panel: the steps (Auto first, for new
  paintings), a number of one's own (taken when the drag or the typing ends, so the paint is made
  anew once), the pixels it comes to, and a line of what happens. Steps that would pass 4096 pixels
  are greyed, with the reason in their tip and in the panel. The Design panel's Painting section
  has a Resolution field and the four steps under Scale. Named **Resolution**, not Quality:
  beside "Scale" and "480 × 160 px" it reads as what it is, and "Quality" suggests compression.
- **The painting made on entering Paint mode** and still untouched is made again at the resolution
  chosen (its making is undone and `paint.inside {density}` run), so it is still one undo step and
  still taken away when Paint mode is left without a stroke.
- **Size is on the page.** The brush's Size is its width on the page (what it spans at 100 % zoom);
  the stroke the renderer gets has `size / scale` pixels. Why: a 12 brush on a button must not look
  a quarter as wide after the button's painting goes from 1× to 4×, and the number in the bar must
  not depend on a property of the layer. The cursor ring, the waiting stroke's line and the
  feather radius follow. `paint.stroke` (the scripting command) stays in the painting's own pixels;
  `paint.brush {size}` is the bar's Size.
- **Before it runs**, `paint.resolution` waits for strokes still to be painted and places a piece
  in hand (it joins the list of commands `before_run` holds), since both are on the old pixels. The
  open board cannot follow a painting of another size and is opened again, as after a resize.
- Limits: going up does not bring back detail (the strokes are not replayed); the selection gets a
  soft pixel at its edge when enlarged; a painting larger than the GPU's largest texture is not
  opened for painting (older than this: "it is larger than this GPU shows"), which 8× can reach on
  an old GPU; Size tops out at 4096 of the painting's pixels, so on an 8× painting a brush wider
  than 512 is 512 wide.

### Stabilisation (as built in G18.5)

- **`figcraft_paint::steady`** (pure, tested): `Steady` is `Off`, `Smooth(amount)` or
  `String(length)`; a `Steadier` is one stroke's brush as it follows the pointer:
  `follow(pointer, time_ms)` gives where the brush goes (none: it stays), `finish(pointer)` the
  last step when the pointer is let go (a smoothed brush reaches it; one on a string stays),
  `behind(pointer)` whether a smoothed brush is still on its way. Smoothing is an exponential
  approach by time (the gap falls to 1/e in `amount² × 300 ms`), so it does not depend on how
  many pointer positions a frame brings; the string moves the brush only by what the pointer is
  further than its length. Positions are in the caller's unit: screen points here.
- **Painted strokes** (`game/paint/input.rs`): the stroke being drawn carries its `Steadier` and
  the pointer's place. Each pointer position goes through `follow` and the brush's place is the
  sample; each frame the brush also follows a pointer that rests; the release does `finish`.
  With `Off` the brush is the pointer and nothing changes.
- **The vector pencil** (`game/paint/steady.rs` `pencil`, called from the canvas's `send`): a
  press with the pencil in hand starts a `Steadier`; moves and the release are given to the
  engine's pencil at the brush's place. Its time is the frame's (`clock`).
- **On screen** (`steady::string`): a line from the brush to the pointer, a small dot at each
  end; a slack string hangs (a curve as low as a string of its length would hang). A painting's
  brush ring is drawn at the brush.
- **The setting** is the app's (`plugin_settings["graybox.paint"].steady`:
  `{mode, amount, length}`), set with the chip beside the Pixel / Vector switch or
  `paint.steady`.

### The pen (as built in G18.4)

- **How a pen arrives.** On Windows the windowing library (winit) reads the system's pointer
  messages (Windows Ink) and gives a pen as *touches*, each with its pressure (0 to 1; none while
  it hovers, or lifts); the interface library (egui) passes each on as `Event::Touch` and, right
  after it, the pointer events it makes of it (a move; a press at the landing; a release at the
  lift). A mouse brings pointer events alone. In a browser a stylus arrives the same way.
- **`game/paint/pen.rs`**: `listen` goes through a frame's events once and gives every pointer
  event where it came from (`From::Mouse`, or `From::Touch(pressure)`: the touch just before it,
  with nothing else between). `input::stroke` draws from that list: a press that brings pressure
  starts a pen's stroke (`Stroke::pen`, which the brush engine takes as a stylus), and each
  sample's pressure is the touch's through the app's curve. It also keeps what the readout shows:
  the pressure now, the least and most of the last press, what the last press came in as, and
  whether any pressure has arrived since the app started.
- **The pressure curve** is `figcraft_paint::pen::Curve` (pure, tested): `pressure.powf(bend)`,
  bend 0.25 to 4; its handle is where half pressure lands (`through_half`). Kept in the
  preferences as `plugin_settings["graybox.paint"].pressure`.
- **Not read**: tilt (winit's touches have none), and a tablet speaking WinTab only (Windows Ink
  off): reading either needs direct system calls. A One by Wacom has no tilt.
- **Checking it without a tablet**: the control channel's `ui.input` takes
  `{touch: [x, y], phase: start | move | end | cancel, force?}` (what egui would get from a
  window); and Windows can make a synthetic pen (`CreateSyntheticPointerDevice`) whose messages
  take the real path through winit, which is how G18.4 was checked.

### How an interactive stroke runs (as built in G18.1)

1. Opening a paint layer (double-click, the Paint button, `paint.mode`) makes a `Surface` from its
   pixels (uploaded once) on the paint device. From then on **the open layer is drawn by Paint
   mode**, as one egui texture over the canvas at the layer's place, and the canvas's own picture
   leaves it out (`paint::view` hands the canvas a document whose layer is clear). The swap waits
   until the canvas has redrawn without the layer, and on leaving the texture stays until the
   canvas has drawn the layer again, so nothing flickers.
2. Each frame, the pointer's events of that frame are fed in order (`Surface::add`), the box that
   changed is read back (`Surface::shown`, premultiplied) and only that box of the texture is
   replaced (`set_partial`). **Painting, reading back and showing happen in the frame that got the
   event**: nothing waits for the canvas renderer.
3. Pen up: `Surface::end` gives the stroke's box; its pixels are read back and stored with
   `paint.put` (one undo step, only the tiles that changed). The board already shows them, so
   nothing is uploaded back.
4. Undo, redo or any other change to the layer's description while it is open: the board is
   brought back in step from the document (the tiles whose pictures differ are uploaded); a change
   of size or origin makes a new board.
5. Esc under a stroke drops the stroke (`Surface::cancel`); Esc or Enter otherwise leave.

Measured on the owner's machine (RTX 4070, Direct3D 12, **release build**, a 2048×2048 layer shown
whole at 36%, "Soft Pencil" 60 px, strokes of 360 to 480 samples across the layer, driven through
the control channel): the app drew a frame every 5.0 ms while dragging (95%: 6.1 ms, longest 6.9
to 10.7 ms); painting, reading back and uploading the new part took **0.6 to 1.3 ms a frame**
(95%: 1.3 to 3.1 ms, longest 5.4 ms). So the route keeps a 60 Hz screen (16.7 ms a frame) with
room to spare, and the dirty-box read-back stays.

ProCraft's own undo history, layer stack and file format are not used: the document is the truth.

### Rendering

`render::paint_layer::fill` is called from our `pixel::fill` (no new upstream hook): the layer's
fills as usual, then its picture at `scale` page units a pixel from the box's top left, never
stretched to the box (bilinear; squares from 2× as images do).
Decoded tiles and whole pictures are cached, so after a stroke only the changed tiles are decoded.
Everything that draws through `figcraft-render` shows paint layers: canvas, Prototype, Play, PNG.

### The full pass (G18.9)

Every tool, chip, panel, shortcut and command was run in the release app on a scratch document,
against P1 to P6 above and each G18.0 to G18.8 line of the plan, the awkward paths included. What
it changed:

- **The bar fits a narrow canvas** (`panel.rs` `edit_rows`). The one-row bar is 852 points wide;
  on a canvas with less room (a 1280-point window with both side panels, or a larger interface
  scale) it is two rows: the tools, the colour and Done below, the tool's options above, the
  chips over those. The new-painting bar drops its hint line first. The Pixel / Vector switch
  moves left when the chip at its right would leave the canvas (`kind_cells`).
- **A chip's tip opens over the chip** (`panel::tip_over`), not over the bar under it.
- **A painting clipped to a layer goes with it** (`cmd::paint_layer::follow`, called by
  `derived::normalize`, so every command and every gesture preview gets it). When a layer's
  transform or parent changes and its size does not, the paintings clipped to it (as they were
  before the edit, and that the edit did not move themselves) get the same change: a move, a
  turn, a flip, into a frame or a group (right over the layer, in order). A change of size is
  not followed (P3: the shape shows more or less of the paint). Duplicate, delete, cut and
  reorder of the layer do not take the painting: both are selected, or grouped.
- **A press on a painted shape** (`paint_layer::base_when_selected`, in the Move tool's
  `move_down`): the painting is the layer on top, so a press picks it and a drag moves the paint
  inside the shape, as in Procreate and Photoshop; while the *shape* is selected, a press on
  its painting is a press on the shape, so the two are dragged as one.
- **Undo reaches the strokes still waiting for the renderer** (`game::paint::undo_waiting`,
  `redo_waiting`): in the first seconds after the app starts, Ctrl+Z takes back the last stroke
  drawn (it was not yet a step of the document) and Ctrl+Shift+Z or Ctrl+Y brings it back,
  until a new stroke is drawn or the renderer is ready. `edit.undo` and `edit.redo` run any
  other way (menu, command) wait for the renderer first, as a save does.
- **A save, an export or closing the file places the piece in hand** (`before_run` →
  `float::land`), so the file has what the screen shows.

Checked and found right: the settings kept between runs (each tool's brush, size and opacity,
Recent, the pressure curve, the smoothing, the pencil's size, opacity, Taper ends and Close
shapes); one undo step for every tool, across leaving and coming back; Esc and Enter at each
stage; Paint · Pixel · Design changed under a stroke and under a floating piece; save, close and
reopen (the same pixels); a 4096 × 4096 painting; resizing by the handles; alpha lock and Clip;
the selection with each tool; import of `.brush`, `.brushset` and `.abr` and a file that is none;
PNG, SVG and PDF export; strokes drawn before the renderer is ready; the browser build (built
and opened: it shows the paintings and says painting is the desktop app's).

Strings: Paint's labels and tips are plain English literals, as all of Graybox's game interface
is (only upstream's own Done button goes through its translations).

### Limits and what is left out (one list, as of G18.9)

**Size and speed**
- A painting is at most 4096 × 4096 pixels; a larger layer gets fewer pixels, each larger.
- On 4096 × 4096 (RTX 4070, release build): strokes stay fluid; a fill about 0.9 s, an
  automatic selection about 1.4 s, placing a moved piece about 1.5 s, an undo 0.3 to 0.7 s.
- The renderer needs about 10 s after the app starts (Direct3D 12 compiling shaders). Strokes
  drawn before show as plain lines and are painted in order once it is ready; a save, an export
  or closing wait for them (30 s at the longest); the automatic selection refuses meanwhile.
- Zoomed far out, the open painting has no smaller copies (mips): fine lines shimmer.

**While a painting is open**
- It shows without its own effects (they come back as it is left); inside a parent that blends,
  is faint or has effects it blends as Normal; a blend mode on a layer in front of it is
  approximated where it overlaps the paint.
- A floating piece shows as Normal at the layer's opacity until it lands. A feathered selection
  moved leaves a faint ring where it was.
- A mouse stroke's start changes from a round end to a taper as the button is let go.

**The pen**
- No tilt (the windowing library's touches have none) and no tablet speaking WinTab only
  (Windows Ink off in the driver): the pen is then a mouse. The pressure curve has one handle.
  The pressure itself is not smoothed.

**Brushes**
- No brush editor: size and opacity are the tool's, the rest is the brush's.
- A dual brush paints with its first part. An image a brush file only names (not carries) is
  replaced by a plain round tip, and the import says how many.
- Brush files can't be dropped on the window; the list has no arrow keys; importing the same
  file twice gives a second copy; imported files are held in memory whole.

**Layers and shapes**
- A painted shape takes its painting along when moved, turned, put in a frame or grouped; not
  when duplicated, deleted, cut or reordered. Resizing the shape never stretches the paint (P3).
- Enter on a selected painting outside Paint mode starts upstream's vector edit (double-click
  and the Paint button are the ways in). A painting with no fill can't be clicked on its clear
  parts from Design. Its name keeps the size it was made with. A corner radius given to a
  painting by command still clips it, though no panel offers one.
- The Unity export of a clipped painting: checked in G18.11 (its sprite is what shows of it); a
  9-sliced painting goes at the export's scale, not its own resolution.

**The vector pencil**
- A hairpin tighter than about 3 screen pixels becomes a corner. With String the line stops a
  string's length behind the pointer (so a shape drawn that way does not close).
- A translucent line looks darker where it crosses itself while it is drawn; lifted, it is even.
  (Looked at in G18.9: making the stroke in hand one flat shape is not a small change.)
- Continuing a line from its end is the Pen tool's, not the pencil's.
- The Unity export crops any stroked line to its layer's box (older than G18; STATUS "Next").
- Lines drawn inside a shape (G18.10): see that section's limits (no fill, no lines; duplicate,
  delete and reorder leave them; `.fig` keeps them unclipped).
- Resolution (G18.11): see that section's limits (more pixels do not bring back detail; 4096 a
  side caps it; Size tops out at 4096 of the painting's pixels).

**The interface**
- The colour picker opens where upstream puts every picker, beside the Design panel, and covers
  the right end of the bar while it is open.
- On a canvas narrower than about 460 points even the two-row bar is cut at the canvas's edge,
  as upstream's own toolbar is.
- Paint's labels are English only.

**Not in the first version** (the owner's "later"): a brush editor, adjustments (hue, curves,
blurs), distort / warp / liquify, symmetry and drawing guides, PSD export, painting in the
browser (paintings are read-only there), Affinity brush files.

### Open for the next milestones

(The milestones' own notes, kept as they were written. What stands today is the list above.)

- Done in G18.1: SVG and PDF export get the layer as one picture (`paint_layer::flattened`); the
  clipboard between files, library publishing and the unused-image sweep count the tiles
  (`figcraft_doc::node_images`); resizing grows or crops, scaling is its own action.
- Left by G18.1:
  - (Done in G18.6: the open layer is drawn in its place, clipped and behind what is in front of
    it; see "Layers". Its own blend mode and effects still wait until it is left.)
  - (Done in G18.2: the live stroke no longer trails the pointer; see "Paint mode's tools".)
  - A mouse stroke's start changes from a round end to a taper at pen up (ProCraft lays the whole
    stroke again at its end, `replace_stamps`).
  - Zoomed far out, the open layer's texture has no smaller copies (mips): fine lines shimmer.
  - Enter on a selected paint layer outside Paint mode still starts upstream's vector edit (the
    double-click and the Paint button are the ways in). A layer with no fill can't be clicked on
    its clear parts from Design. The layer's name keeps the size it was made with.
- Left by G18.6: while a layer is open it shows without its own effects (they come back as it
  is left: running them on every stroke frame costs several times the frame itself); inside a
  parent that blends, is faint or has effects it blends as Normal while open; entering Paint
  mode inside a layer says nothing about it (the Layers panel shows the new painting and its
  arrow); the Unity export of a clipped painting is not checked. (Done since: alpha lock and
  Clip are in the Design panel's Painting section too, beside Scale; a click in Design on a
  clipped layer's hidden part reaches what is behind it, the layer below counting by its shape;
  an open painting shows with its own blend mode and opacity, and the layers clipped to it stay
  in sight and follow its strokes.)
- The renderer's start (fixed after the G18.5 follow-up's check): it starts with the app, in the
  background, once the first frame is on screen (about 10 s on the owner's machine, nearly all of
  it Direct3D 12 compiling shaders; no pipeline cache exists on that backend). Strokes drawn
  before it is ready show as plain lines wherever their painting shows, in Design too, until
  they are painted; a save, an export or closing the file waits for them (30 s at the longest);
  each waits for its own file.
- Left by G18.5: the pressure is not smoothed; the vector pencil's own fitting is G18.8's (done:
  see "The vector pencil"). (Done
  since: **J** goes round off, smooth and string; a smoothed stroke ends in steps that lean
  half way from the straight way towards the way the pointer went, `Steadier::finish`.)
- Left by G18.4: no tilt and no WinTab (see "The pen"); the pressure curve has one handle; the
  vector pencil goes through the curve since G18.8.
- Left by G18.3: a dual brush (a brush's second stroke) paints with its first part (none of the
  app's own brushes is dual; imported ones can be); brush files can't be dropped on the window;
  the list has no arrow keys; there is no brush editor (size and opacity are the tool's, the rest
  is the brush's); imported files are held in memory whole.
- (Done in G18.3: a brush's own shape and grain images are used, `use_sources`; the pill keeps
  its width and the colour its place for every tool.)
- (Done in G18.2: the end of a stroke lays only what it changes, `finish_changed` / `end_with`.)
- Left by G18.2: a corner radius given to a paint layer by command still clips
  it though neither the Design panel nor the canvas offers one. (Done in G18.6: the Layers panel
  shows a painting with the brush.)

### Direction (as written before the spike; still holds)

- **A paint layer is a document node**, like the pixel layer (G16), not a document of its own. The
  Layers panel, blend modes, opacity, nesting and groups are Graybox's. So ProCraft's own layer
  stack is not what the owner sees: each Graybox paint layer is one raster surface the brush engine
  draws on. Alpha lock is a property of the paint layer.
- **Clipping** follows the tree: a paint layer inside a shape or frame is clipped by its parent; a
  paint layer inside another paint layer is clipped by the parent's alpha (a clipping mask). A Group
  never masks. P3 (paint inside a selected shape) must end in a structure the Layers panel shows
  honestly; `is_mask` already exists on nodes.
- **Pixels live in the file** (compressed), are drawn by the one renderer everywhere (canvas,
  Prototype, Play, PNG/SVG/PDF export) and travel through collaboration without breaking it. Big
  layers must not make every frame slow: paint on the GPU, commit to the document when a stroke
  ends, one undo step per stroke.
- **Everything is a command** (`paint.*` in `crates/engine/src/cmd/`), with tests and the junk
  parameter sweep; programmatic calls never open dialogs.
- **GPU**: settled above (a device of its own, no patch, no vendored renderer). Do not create a
  GitHub fork or any outside repository without the owner's yes.
- **Layering** (`cargo xtask layers`): the simulation crate has no egui/eframe/winit; register new
  crates. wgpu code lives where the layering allows it.
- **wasm**: gate desktop-only code so the browser build compiles and shows paint layers read-only.
- **Never crash**: brush files are hostile input; cap sizes; no `unwrap`/`expect`/`panic!`; every
  crash fix has a regression test.

## Milestones

Each is one or more commits prefixed with its id. Verify each in the real app
(`graybox-app-check`) before ticking it.

- **G18.0 Spike and architecture.** Bring the ProCraft engine in (decide: pinned git dependency or
  vendored copy; which crates). One real brush stroke painted into a paint layer in the running
  app, saved, reopened, undone. Write the chosen architecture into this file.
- **G18.1 Paint layer.** The node: create with size presets, double-click to paint, Esc to leave,
  move/resize like a frame, stored in the file, undo per stroke, exported, safe in collaboration,
  read-only in the browser build.
- **G18.2 Paint mode.** The mode switcher's Draw becomes Paint with the Pixel / Vector switch. The
  tool pill: brush, eraser, smudge, fill, eyedropper; size and opacity; Graybox's colour picker.
- **G18.3 Brushes.** A brush library panel with the stock sets and a preview stroke each; import of
  `.brush`, `.brushset`, `.abr` (and the other formats the engine already reads, if they come free).
- **G18.4 Pen.** Pressure (and tilt where the device reports it) reaching the brush engine; a
  pressure curve; a small live readout so the owner can confirm his One by Wacom works (Windows Ink
  and, if needed, WinTab). We cannot hold his pen: say plainly what only he can verify.
- **G18.5 Stabilisation.** Smoothing amount, and the pulled-string mode: the brush trails the
  pointer on a string of a set length, drawn on screen. For pixel and for vector strokes.
- **G18.6 Layers.** Blend mode, opacity, alpha lock, clipping by the parent (including P3: painting
  inside a selected shape), groups that do not mask.
- **G18.7 Selection.** Rectangle, ellipse, freehand, automatic (by colour, with a threshold); add,
  subtract, invert, feather, select all, deselect; move, scale and rotate what is selected; cut,
  copy, paste; paint, fill and erase only inside the selection.
- **G18.8 Vector brush.** Make the vector pencil good, from the owner's answer on what is bad:
  cleaner curves from fewer points, pressure-driven width, taper, the same stabilisation.
- **G18.9 Guide and wrap-up.** `docs/game/painting.md` (user guide, in English, with the pt-BR
  terms the owner uses), STATUS, known limits.

## Testing

- Engine commands: unit tests plus the junk-parameter sweep.
- Stroke results: compare pixels of a scripted stroke (deterministic input) against expectations
  that do not depend on the GPU model (coverage, bounds, alpha lock respected, clip respected).
- Brush import: a tiny synthetic file per format made in the test, plus truncated and oversized
  ones. Never commit a third-party brush file as a fixture.
- App check: paint over the control channel on a scratch copy; screenshot; save, reopen, undo.
- `cargo xtask ci` before every commit (the two known engine failures and the hanging
  `figcraft-collab-net` tests are not ours).
