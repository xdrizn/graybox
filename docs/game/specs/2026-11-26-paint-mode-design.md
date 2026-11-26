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
| P3 | Painting inside a shape | Select the shape (rectangle, ellipse, frame, any) and enter Paint mode: the painting is born **inside it, already clipped** by its outline. Resizing the shape later does not stretch the painting; the shape only shows more or less of it. |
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

## How it fits Graybox (direction; G18.0 settles the details and writes them here)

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
- **GPU**: prefer one device, eframe's. If `procraft-gpu` cannot take an existing device as it is,
  choose in G18.0 between a small patch carried in a vendored copy and another route, and say why.
  Do not create a GitHub fork or any outside repository without the owner's yes.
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
