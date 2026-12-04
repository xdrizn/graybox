# Game layer — plan

What this fork adds to FigCraft: design game UI with everything FigCraft already offers (frames,
components, variants, auto layout, variables, prototype interactions), then press **Play** and play
that UI on top of a generic, low-poly game scene, with keyboard, mouse and controller, sound and
animations.

The owner is a game UI designer. Every feature must be **simple to use from the editor**, with good
defaults, and work the same on desktop and in the browser build.

## What already exists upstream (reuse, don't rebuild)
- Prototype player (`crates/ui-egui/src/present*`): all triggers incl. key/gamepad (17 standard
  buttons), all actions (navigate, overlays, change to variant, set variable, conditional), all
  transitions and easings, smart animate, interactive components.
- Variables and modes; components and variants; auto layout.
- Controller reading on Windows and in the browser (`services.rs: gamepad_held`).
- Auto-save of the file (3 s after a change, when on) and version-history checkpoints (30 min).

## Milestones

### G0 — Setup
- [x] `crates/game` (pure simulation, L2) and `crates/ui-egui/src/game/` skeleton; registered in
  `cargo xtask layers`; native and wasm checks pass (pre-existing test failures: see STATUS.md).
- [x] `docs/game/STATUS.md` kept up to date, with the list of upstream hook points.
- [~] Auto-save: on by default (done); checkpoint and recovery copy every **2 minutes** (not yet) (also for files
  not saved yet).

### G1 — Play mode and FPS test scene
Visual and gameplay spec: [`LOWPOLY-SCENE.md`](LOWPOLY-SCENE.md) (read its adaptation note first:
plain wgpu in egui, no Bevy).
- [x] **Play** button in the toolbar (and shortcut) opens the current frame in Play mode:
  **fullscreen**, the low-poly 3D scene drawn underneath, the frame's UI on top (frame background
  transparent). **F10** leaves Play mode (in the browser, Esc also leaves fullscreen: browser rule).
- [x] Scene: the arena of `LOWPOLY-SCENE.md` §3 (pillars, stairs, ramp, crates, portal), with its
  look (§1–§2: greys, orange only emissive, flat shading, 16² nearest textures, exp² fog, one
  shadowed key light, bloom on orange). The whole look comes from one theme struct, easy to change.
- [x] Sentinel enemies (§5) as targets that take damage and shoot back.
- [x] Rendering through egui-wgpu paint callback (WebGPU/WebGL2 on web). Keep it light: 60 fps on a
  laptop iGPU in the browser.
- [x] FPS controller: walk, run, jump, crouch, mouse/stick look (pointer locked), the low-poly pistol
  of §4 (pose, kick, reload dip, bob, muzzle flash) with shoot, reload, ammo; take damage, deal damage, heal, die and respawn; status effects as
  states (e.g. on fire), no VFX needed.

- [x] Editor branding: map [`tokens.json`](tokens.json) (black/orange, dark by default, light
  variant) onto FigCraft's `theme::Tokens`; orange only for selection, focus, primary button,
  active toggles. Space Grotesk and JetBrains Mono (OFL) loaded like FigCraft's other fonts, not
  committed as files. Keep this to a small, listed hook in the upstream theme.

### G2 — Input
- [x] Default bindings ready out of the box: keyboard + mouse and controller (Xbox and PlayStation
  layouts named correctly).
- [x] Rebinding panel; bindings saved in the `.figcraft` file.
- [~] Controllers on macOS and Linux too (gilrs code in, never run on Linux/macOS) (e.g. `gilrs`), keeping Windows and web working.

### G3 — Game ↔ prototype bridge
- [x] Game state published every frame as prototype **variables** in a "Game" collection, default
  names from `LOWPOLY-SCENE.md` §7: `vida, vidaMax, municao, reserva, atacante, ultimoDano, arma`,
  plus crouching, on fire…
  Bind them to text, fills, widths like any variable.
- [x] New trigger **Game event**: health changed, took damage, died, respawned, shot, reloaded,
  ammo empty, healed, status started/ended… usable on frames, layers, instances and variants.
- [x] Actions that reach the game: pause/resume, release/capture cursor.
- [x] Default event names, renamable.

### G4 — Game screens made simple
**No fixed screen types.** Any frame is a game screen; what it does is plain prototype
interactions in the Prototype tab (owner's decision, 2026-11-03). HUD, Inventory, Pause, Map and
Death are only *examples* in the starter kit, never required.
- [x] No screen roles in the file: opening a screen is a normal interaction (key/gamepad or game
  event trigger → Open overlay / Navigate), with its own transition, position and sound.
- [x] Pause game / cursor actions run together with Open overlay are undone when that overlay
  closes, however it closes (key, Esc, click outside, Close overlay).
- [x] Game event trigger picked from a list of the game's events (no typing).
- [x] File-level game settings (controls, sounds, share) live in the Prototype tab when nothing is
  selected; no separate floating window.
- [x] **Navigable menus**: switch on "Navigable menu" for any auto layout frame (list, row, grid);
  in Play, focus moves with mouse, keyboard and controller, the `State` variant shows focus, Confirm
  runs the item's interactions, Back closes the overlay. Spec:
  [`specs/2026-11-03-menu-navigation-design.md`](specs/2026-11-03-menu-navigation-design.md)
  (phase 1; nested tab menus are phase 2).
- [x] Starter kit file: INDIRECT-style wireframe components (rectangles with white border and white
  inside separated by transparent padding, colours editable) for HUD bars, lists, grids, tabs,
  buttons. Its example screens use ordinary interactions only.

### G5 — Sound
- [x] Sound library per file: import WAV/OGG/MP3 into the `.figcraft` file.
- [x] **Play sound** action on any trigger (click, hover, key/gamepad, game event, after delay),
  including interactions inside component variants (hover sound on a button variant, etc.).
- [x] **Master volume** and **per-sound volume** (plus optional groups: UI, SFX, music), adjustable
  in the editor and in Play mode.
- [x] Desktop and web (web audio starts on the Play click). Pure-Rust audio crate (rodio + symphonia).
  Desktop checked in the app; the web build compiles (sound not yet heard in a browser).

### G6 — Ready-made animations
- [x] Library of preset animations: fade in/out, slide in/out (4 directions), scale pop, pulse,
  shake, bounce, blink, with duration and easing (reuse upstream easings).
- [x] **Play animation** action on any trigger, applicable to any layer, instance or variant.
- [x] Components with variants accept animations, sounds and game events in their interactions,
  so a button or a health bar component carries its own behaviour everywhere it is used.

### G7 — Share
- [ ] Share a prototype as a link (web build + upstream server) that opens straight in Play mode.

### G8 — Figma-like editing and screen tools (owner's list, 2026-11-04)
- [x] Rename fields edit on the same line as the name (file, frame titles).
- [x] Component panel like Figma: compact Properties for a set, Current variant for a variant.
- [x] Prototype connections between variants of a set (Change to) from the canvas.
- [x] Only the selected screen's connections on the canvas.
- [x] Game behind each screen: running / paused / none.
- [x] Game bars: a layer's width follows health or ammo as a percentage of its drawn size.
- [x] Maps: pan and zoom with mouse and controller.
- [x] Same UI font on every PC: Space Grotesk and JetBrains Mono (OFL) embedded from the
  craft-fonts checkout beside the repo; setup in [`FONTS.md`](FONTS.md).
- [x] Menu navigation and game settings sections padded like the rest of the panel.
- [x] Named game inputs (T for a watch, E to pick up by default) as Game event triggers.
- [x] Hotbars: keys 1-9, wheel and LB/RB select a slot.
- [x] Wireframe hotbars (experimental): plain frames, no components; the first slot is drawn as
  the selected look and moves to the picked slot (size, scale, paints, corners, opacity).
- [x] Play fills any monitor: the frame takes the monitor's shape at its designed scale and the
  layers' constraints anchor them (corners, centre, stretched edges).
- [ ] "Selecting one selects all": not reproduced yet; needs a capture from the owner.

### G9 — Editing polish (owner's list, 2026-11-06)
- [ ] Auto layout padding typed as 0 applies at once (not reproduced yet; needs the owner's steps).
- [x] A click anywhere on a frame that shows its hover outline selects it.
- [x] Selection colors: near-equal colours are one row; folds past three colours (Figma-like).
- [x] Auto layout eases its other layers in and out when a layer is dropped in or taken out.
- [x] No light line around frames covered by a screenshot or background.
- [x] Alt and a drag anywhere on a number field changes its value (normal rate; Shift ×10).
- [x] Fonts installed while the app runs are found when its window comes back to the front.
- [x] No FigCraft update prompt or "Check for updates" (Graybox ships its own builds).
- [x] A boolean (union, subtract, intersect, exclude) has its result's box, not all its shapes'.
- [x] No padding handles on the canvas (they took clicks near frame edges).
- [x] Delete leaves Play, like F10.
- [x] Layers anchor by where they sit in their frame (9-slice thirds, stretch across) until set by
  hand; Figma-like Constraints box; "Auto (by position)"; "Anchor layers by position" on a frame.
- [x] CRT effect in Effects: a layer over the screen gives what lies behind it curvature, vignette,
  scanlines (size, thickness, opacity, bleed, direction), RGB split, phosphor, glow and brightness;
  static. Spec: [`specs/2026-11-06-crt-effect-design.md`](specs/2026-11-06-crt-effect-design.md).
- [x] Corner styles: the corner radius draws Round, Chamfer, Scoop, Notch or V-notch corners
  (per corner sizes, strokes, clipping, hit testing, SVG/PDF); a Corner style picker in Design.
- [x] A cut-corner shape squashed very short no longer shows a white triangle through its border.
- [x] Shift-click adds the layer at the selected layer's depth (frames in different auto layouts).
- [x] Frame selection on one rectangle turns it into the frame.
- [x] Right-click an image in a frame: Set as frame background.
- [x] Ctrl-drag crops images inside auto layout too.
- [x] A fill or stroke with a colour style shows only the style (swatch, name, detach).
- [x] Gradient Rotate 90° turns about the layer's middle.
- [x] FigCraft v0.17 merged (Developer Mode, pick select, Alt-scrub on number fields, web fonts...).
- [x] A whole ellipse edits with four points.
- [x] Nested pages: the Pages list is the Docs tab's tree (chevron, indent, drag in or before/after, row
  menu with Add subpage and Move out); the expanded state is saved in the file; the tree order is the page
  order everywhere.
- [x] The Pen shows no selection box while drawing; a click's wobble (8 px) makes no curve.
- [x] Join selection welds the meeting ends of several layers (an arrow of three lines).
- [x] Cmd/Ctrl-drag from a frame's background selects the layers inside it.
- [x] Working inside a frame needs no Ctrl: with a top-level frame selected (or a layer in it, or the view
  zoomed onto it) a click selects the layer under the pointer, a drag on its empty background draws a
  marquee (never moves the frame), the frame shows no hover outline over its background, and the frame
  moves by its name label.
- [x] An upright line shows its length as H.
- [x] No Game settings button beside Play; game sections in the Prototype tab use the panel's headers.
- [ ] Line resized with Shift "behaves strangely": not reproduced (dragging an end with Shift is fine).
- [x] 9-slice: a section under Layout, cuts dragged on the canvas, corners kept while the middle stretches.
- [x] Pseudo-localization preview (Prototype tab switch, canvas only).
- [x] Unity export (layout.json + sprites per screen, again on save) and the Graybox Live Link
  package (run in Unity 2022.3.39 with a test screen: the Canvas matches Graybox's render).
- [x] Owner's batch (2026-11-13): the Pen with Shift never curves; Pencil strokes without spikes
  (upstream #1741); organic brushes (Brush pen, Dry brush, Chalk, Marker) and Taper on/off with start
  and end; a Union keeps a corner radius (upstream #2222); the Eraser in design files; the bottom bar
  is Draw · Pixel · Design with Inspect by Play; no spacing handles on the canvas; 9-slice crossings
  dragged (Shift: symmetric); the Claude guide brought up to date and its panel lined up.

### G10 — Claude inside Graybox (owner's request, 2026-11-10)
Spec: [`specs/2026-11-10-claude-chat-design.md`](specs/2026-11-10-claude-chat-design.md).
- [x] G10.1 Chat: a button beside Play opens a Claude panel; Claude edits the open file through the
  installed Claude Code CLI (his own plan, no API key) and the `graybox` MCP tools.
- [ ] G10.2 Icons from sketches: references, a brush sketch, and Claude turns it into a clean icon frame.

### G11 — More games under the UI (owner's request, 2026-11-11)
Spec: [`specs/2026-11-11-third-person-design.md`](specs/2026-11-11-third-person-design.md). Each file
chooses the game Play runs (new-file card and the Prototype tab); the first new game is a third-person
action game, original, made in code. One session per phase, each ends committed and checked in the app.
- [x] G11.1 Game kind plumbing: `GameKind`, `game.kind.set`, the new-file choice, the Game dropdown, Play
  dispatch, a placeholder third-person scene (flat ground, a capsule hero, an orbit camera).
- [x] G11.2 World: terrain, grass, props, lights, river, waterfall, sky, climbable tags, budgets test
  (parallel with G11.3).
- [x] G11.3 Hero and animation: rig, meshes, clips and crossfades, test pose viewer (parallel with G11.2).
- [x] G11.4 Movement and camera: controller (walk to climb), orbit camera with collision, bindings,
  interpolation. Needs G11.2 and G11.3. (Camera easing, bow over-the-shoulder and crowns in the camera's
  way moved to G11.6.)
- [x] G11.5 Combat and the bridge: weapons, bow, dummies and husks, damage, game variables and events.
  Needs G11.4. (No third-person starter HUD: Adriel's own UI uses the variables and events.)
- [x] G11.6 Polish and performance: browser at 60 fps, memory and size budgets, feel tuning, installed copy.
  (The bow's hip shot, aim mode over the shoulder, crosshair and shoulder swap; the camera easing back
  behind the hero, crowns in the camera's way, the browser check. The installed copy comes with the batch
  install at the end of this round.)

### G13 — Documents (owner's request, 2026-11-12)
Spec: [`specs/2026-11-12-documents-design.md`](specs/2026-11-12-documents-design.md) (decisions P1–P10).
Notion-like documents inside the project file, a Documents tab, versions closed by signature.
- [x] G13.1 Model, commands and the Documents tab (tree, open a document).
- [x] G13.2 Block editor: left handle (turn into anything), `/` menu, formatting, embeds, tables.
- [x] G13.3 Page layout, canvas card that follows the document, PDF and Markdown export.
- [x] G13.4 Close version (fingerprint, read-only), new version, diff, decision block and log.
- [ ] G13.5 Templates, Claude reads and writes documents, auto-tables, per-section approval.
- [x] G13.6 Emoji on page and document icons: double-click the icon, one picker for both lists.
- [x] G13.7 For signature: a header toggle adds a signature section (Adriel and the client: name, role,
  date line), also a Signature block in `/`; Close and Sign (G13.4) fill Adriel's slot. Before G13.2.
- [ ] G13.8 Docs polish to the level of the rest of the app: spacing, typography, the tree, empty states.

### G14 — Graybox online (owner's request, 2026-11-12)
- [ ] G14.1 Client links on our own `figcraft-server`: view and play, comment, read and download
  documents; password, expiry, revoke (tested on localhost).
- [ ] G14.2 Deploy on the owner's server and domain (waiting for his choice, P6).

### G15 — Signing through a link (owner's request, 2026-11-12)
- [ ] G15.1 Signers, email code, drawn or typed signature, audit trail signed by the server,
  certificate page, Verify. Needs G13.4 and G14.1.

### G16 — Pixel art (owner's request, 2026-11-12)
Spec: [`specs/2026-11-12-pixel-art-design.md`](specs/2026-11-12-pixel-art-design.md) (decisions D1–D10).
Pixel layers edited in place in a Pixel mode, Aseprite-style standard tools, smart resize with pixel
9-slice, pixel buttons that grow with their text, basic animation, Unity-first export.
- [x] G16.1 Core and drawing: `crates/pixel`, pixel layer, sharp render, Pixel mode, pencil to ellipse,
  brush, mirror with an axis, grid, undo.
- [x] G16.2 Selection, transform and colour: marquee, lasso, wand, move, outline, replace colour,
  palette tied to styles and variables, Selection colours, sprite layers.
- [x] G16.3 Smart resize, pixel 9-slice, insets as padding, Pixel text, tile mode,
  components and palette-swap variants.
- [x] G16.4 Animation: timeline, durations, onion skin, tags, playback in Prototype and Play.
- [x] G16.5 Export and import: exporter trait, PNG, sheet and JSON, Unity with Live Link, PNG and sheet import.
- [x] G16.6 Polish: shade, Claude MCP tools, performance, guide, installed copy.
- [x] G16.7 Pixel feedback: the board's size in Pixel mode and the layer hugging its art in Design,
  9-slice above Export and with components, easy mirror handles.
- [x] G16.8 Pixel feedback (2026-11-13): the Pixel button starter and pixel fonts dropped (never
  asked for; Pixel text on ordinary text layers stays), the open sprite titled above its board like a
  frame, the art no longer jumping when a sprite inside an auto layout is drawn on, the brush shape
  picked next to the brush size, the sprite's background turned off to trace what is under it, a
  copied vector pasted in as pixels, the eyedropper picking from the whole canvas (the colour
  picker's too), and the panel's Fill showing the two drawing colours with Selected colors between
  Fill and Stroke.
- [x] G16.9 Pixel feedback (2026-11-18), from daily use: 0 the stale canvas drag a double-click
  left open (art reverting, the sprite jumping to the colour picker), 1 undo that stays inside the
  sprite, 2 regression tests for both, 3 Alt + scroll sizes the brush, 4 a cursor for each tool,
  5 colour replacement that is instant, 6 Esc applies a typed number, 7 one 9-slice workflow for
  pixel art (while editing, after, on a frame).
- [x] G16.10 Floating paste (2026-11-24), Adriel's request: a picture or vector pasted into a
  sprite floats with a box and eight handles before it lands. Drag a handle to resize (whole art
  pixels, size label, Shift keeps the proportions), drag inside to move; Enter, a click outside or
  another tool lands it in one undo step; Esc, Delete or Ctrl+Z take it back. Always made again from
  the original (nearest pixel for a picture, the vector drawn again), so it never degrades. A
  picture copied in another program (browser, screenshot, Photoshop) floats the same way (2026-11-25).

### G17 — 3D rotation of frames (owner's request, 2026-11-13)
Spec: [`specs/2026-11-13-frames-3d-design.md`](specs/2026-11-13-frames-3d-design.md). Diegetic, tilted HUD
panels (a health bar with its left side nearer), still editable.
- [x] G17.1 X, Y and Perspective on frames (Design panel "3D"), drawn by a homography warp in the one
  renderer (canvas, Prototype, Play, PNG), clicks through the tilt, shown flat while editing inside,
  smart animate, Unity export + Live Link.
- [x] G17.2 A canvas handle to drag the tilt; the flat selection box hidden behind the tilted outline;
  SVG/PDF export of a tilted frame (rasterised).

### G18 — Painting (owner's request, 2026-11-26)
Spec: [`specs/2026-11-26-paint-mode-design.md`](specs/2026-11-26-paint-mode-design.md). Digital painting
in the Procreate tradition, on a paint layer of the canvas, with ProCraft's engine (MIT OR Apache-2.0).
User guide: [`painting.md`](painting.md).
- [x] G18.0 Spike and architecture: the ProCraft engine brought in, one real brush stroke painted into a
  paint layer in the app, saved, reopened, undone; the architecture written into the spec.
- [x] G18.1 Paint layer: created with a size, double-click to paint, Esc to leave, in the file, undo per
  stroke, exported, safe in collaboration, read-only in the browser build.
- [x] G18.2 Paint mode: Draw becomes Paint with a Pixel / Vector switch; brush, eraser, smudge, fill,
  eyedropper; size and opacity; Graybox's colour picker.
- [x] G18.3 Brushes: the library with the stock sets and previews; import of Procreate and Photoshop brushes.
- [x] G18.4 Pen: pressure, a pressure curve, a live readout (the owner's One by Wacom). Tilt is not read
  (his tablet has none; see the spec, "The pen").
- [x] G18.5 Stabilisation: smoothing, and the pulled-string mode, for pixel and vector strokes.
- [x] G18.6 Layers: blend mode, opacity, alpha lock, clipping by the parent (painting inside a selected
  shape), groups that do not mask.
- [x] G18.7 Selection: rectangle, ellipse, freehand, automatic; add, subtract, invert, feather; move, scale,
  rotate; cut, copy, paste; painting only inside it.
- [x] G18.8 Vector brush: the vector pencil made good: few clean curves, corners kept, width by pressure,
  its size, colour and opacity in the Paint panel, shapes that close.
- [x] G18.9 Guide ([`painting.md`](painting.md)) and wrap-up: the full pass of Paint in the release app,
  its fixes (the bar in two rows on a narrow canvas, a painted shape moved with its painting, undo of
  strokes still waiting, a save that places the piece in hand), limits in one list (the spec, "Limits
  and what is left out").
- [x] G18.10 Drawing in vector inside a shape (the Vector half of "draw inside shapes with the mask
  applied", left out of G18.6): with a layer selected, the pencil's lines are born inside it and show
  only where it does, while drawn and after; the bar says "Inside (name)"; Pixel and Vector share the
  layer.
- [x] G18.11 A painting's resolution: how many pixels it has for a page unit (1×, 2×, 4×, 8× or a
  number), set in the Paint bar ("Resolution", over the Pixel / Vector switch) and in the Design
  panel. The painting stays where it is and as large as it is; its paint is drawn once more on the
  new pixels, one undo step. A painting made inside a layer starts sharp (enough for the zoom, at
  least 2×), and the brush's Size is its width on the page at any resolution.

### G19 — Frames that can do what shapes do (owner's request, 2026-11-27)
Spec: [`specs/2026-11-27-frame-shapes-design.md`](specs/2026-11-27-frame-shapes-design.md). A frame
with a free outline (a hexagon, a slanted banner, anything drawn) that still holds layers, lays
them out and cuts them by its outline.
- [x] G19.1 A frame's own shape: Edit shape (Design panel, or Enter on a selected frame) edits the
  frame's outline point by point as a shape's; fill, stroke, effects, Clip content and clicks follow
  the outline in Graybox, Prototype, Play, PNG, SVG and PDF; Reset shape; the Corner style picker
  always shown, also at radius 0.
- [x] G19.2 Turn into frame: an ellipse, polygon, star, rectangle, drawn vector or boolean group
  becomes a frame with that outline, fill, stroke and effects, same place, same look, that clips
  what is put inside (right click and `frame.shape.from`). The lines and the painting clipped to
  the shape go into the frame.
- [ ] G19.3 The rest: Corner radius in the panel for a shaped frame, the vector pencil inside one
  (a painting inside one is cut by the outline already), instances with a shape of their own, the
  Unity mask.

### G20 — Painting at any size, sharp exports, layers and colour while painting (owner's request, 2026-12-02)
Adriel drew inside a triangle, the painting came out small and blurry in the export, and he could
make either the painting or the triangle bigger, never both.
- [x] G20.1 A painting and the pencil lines drawn inside a layer grow and shrink with it (handles, the
  Scale tool, W/H, a frame's constraints, several layers together; a shape turned into a frame), at
  their resolution; past 4096 pixels a side the resolution steps down and the Paint bar says so.
- [x] G20.2 Sharp exports: every layer kind at 0.5× to 4× or a width/height, paintings with all their
  pixels, frames with their paintings, Copy as PNG the same.
- [x] G20.3 Layers while painting: a Layers section in the right sidebar in Paint mode for the
  paintings stacked in the same place (thumbnail, name, eye, new, delete, duplicate, rename, drag,
  opacity, blend mode, alpha lock, clip, merge down).
- [x] G20.4 The colour panel pinned in the right sidebar while painting, remembered.
- [x] G20.5 A painting is named "Painting N", not by its first size (which went wrong once it grew).
- [x] G20.6 Alt + scroll in Paint mode makes the brush bigger and smaller (as in Pixel mode).
- [x] G20.7 Shift + click paints a straight line from the last stroke's end (Photoshop); Shift while
  dragging keeps a stroke horizontal or vertical.
- [x] G20.8 The left Layers panel lists a shape's paint layers under the shape, indented, top first,
  behind its disclosure triangle (as Figma lists a frame's children).
- [x] G20.9 Painting stays light while painting (measured on a 3840×2160 painting): no pause for the
  layer thumbnail after a stroke, a long stroke stored as the tiles it crossed, no copy of every
  stroke kept in memory. Export and the saved file keep the full resolution.

### G21 — Figma parity of tools, clicks and shortcuts (owner's request, 2026-12-02)
Graybox must feel one to one like Figma on Windows. Audit, one row per behaviour:
[`figma-parity-audit.md`](figma-parity-audit.md).
- [x] G21.1 Lines and the pen: a line opened for editing and left untouched stays a line (any
  shape does); a line's end dragged with Shift keeps its angle, with Alt moves both ends about the
  centre, and so does a straight path's end in edit mode; the size label reads "length × 0"; two
  pen clicks are two points; Esc after a pen path takes the Move tool, the next leaves.
- [x] G21.2 Esc deselects at once (upstream selected the parent first); `]` and `[` bring to front
  and send to back, Ctrl+Shift+P toggles Pixel preview, as Figma's Windows panel shows.
- [x] G21.3 The audit written down: every shortcut of Figma's panel, the clicks of selection,
  moving, resizing, text, zoom and pan, with whose gap each mismatch was.
- [x] G21.4 The owner's screenshot, followed up: a single pen click after a path, then Esc, no
  longer leaves a lone point in the layer (Figma drops it). His exact steps stay unknown; what was
  tried is in the audit.
- [x] G21.5 The line's size label lies along the line; Tab with several layers selected keeps the
  highest in the Layers panel, Shift+Tab the lowest, as in Figma.
- [x] G21.6 Second audit pass: the right-click menu as Figma's (no Bring forward / Send backward
  or Delete; Ungroup, Remove all auto layout and Detach instance only when they apply; Rename;
  Convert to section first; `]` / `[` shown); the Layers panel and Ctrl+D / G / Alt+G / Shift+A
  already matched.
- [ ] G21.7 Left over: an Annotation tool (Y) (a feature); Figma's own service items in the menu.

### G24 — The window and colour emoji (owner's request, 2026-12-02)
- [x] G24.1 The window opens maximised the first time (the taskbar still shows), then as it was
  left: maximised, fullscreen, or a window with its size and place. A place on no monitor (one
  unplugged, a position off every screen) opens maximised on the main monitor. Runs with
  `--control` open as before. The browser build is unchanged.
- [x] G24.2 Colour emoji for page and document icons, drawn with the system's colour emoji font
  (Segoe UI Emoji on Windows; never shipped with the app), in the Pages list, the Documents tree and
  emoji inside page names; a picker with a search (English or Portuguese words) over a catalog of
  about 560 emoji. Where there is no colour font (the browser) the emoji are drawn in one colour.
- [x] G24.3 Typing emoji with the Windows emoji panel (Win + .) into page names and other text
  fields; emoji in names kept by save, reopen and .fig export.
- [x] G24.4 The Pages list has the same room under its last page as above its first (owner's
  request, 2026-12-03).

### G22 — Organic texture effects (owner's request, 2026-12-02)
Texture effects he can rely on for organic lines and shapes: the old Texture made squares.
- [x] G22.1 Texture rebuilt: edges torn by smooth noise (Size, Radius, Clip to shape, as the
  reference tool's), organic at every zoom and export scale, on fills and on lines; old files
  draw with it.
- [x] G22.2 Paper: a new effect for an aged, painted surface (lighter and darker, more and less
  opaque in patches): scale, contrast, opacity range, colour variation, seed.
- [x] G22.3 Flatten effects: a layer's effects applied and turned into a vector (the textured
  outline as paths) or a painting or picture at 1×–8× or a typed quality; a command, the right
  click and the Design panel's Effects; one undo step.
- [x] G22.4 The same everywhere: canvas, Play, PNG, SVG, PDF, Unity, the browser build; quick on
  large layers. (Unity sprites cut what paints past a layer's box, shadows included: G22.5.)
- [x] G22.5 Unity sprites take in everything a layer paints past its box (a Texture's torn edge,
  centred and outside strokes, a line's thickness, shadows, blur); older layout.json files still
  import.

### G23 — Vector brushes for strokes (owner's request, 2026-12-02)
A few brushes for strokes (pen, pencil, line and shape strokes), each of real quality, organic and
adjustable, in place of today's set. His verdict: width profiles such as "eye" stay as they are;
Ribbon, Marker, Dots, Stars, Confetti and Chalk go; Bristle and Dry brush were weak; Ink was fixed.
- [x] G23.1 Seven brushes made in code (Smooth, Ink, Brush pen, Calligraphy, Pencil, Charcoal, Dry
  brush), with Organic, Grain, Pressure, Seed, Thin the ends (taper), Fade start / end, the nib's
  angle and, on closed shapes, the ends shown where he chooses or an even loop. One drawing for
  canvas, Play, PNG, SVG, PDF, Unity and the browser. The older brushes still open and draw.
- [x] G23.2 The settings in Stroke ▸ Brush; the menu offers only the seven.
- [x] G23.3 Checked in the release app (sheet of every brush at 100% and 400%), guide in STATUS.
- [x] G23.4 Fade start / end are real transparency along the stroke, smooth (no dots), in every
  output: canvas, Present and Play, PNG, SVG, PDF, Android XML and Unity sprites.

### G25 — Media on the canvas (owner's request, 2026-12-03)
- [x] G25.1 Animated GIFs play on the design canvas (display only): in their stacking order, under
  the layers above them, clipped, masked and with their effects, inside frames and instances. The
  canvas wakes only at the next frame of a GIF on screen and redraws only what the GIF covers.
  Exports, thumbnails, Unity and the saved file keep the first frame and the file as it is.

## Later
Third-person preset (now G11), 2D platformer and top-down presets, safe-area guides and resolution presets,
export package for engines (assets + spec sheet, 9-slice), Godot scene export, Unity plugin,
comparing a game screenshot with the design.
