# Game layer — status

**Current milestone:** G7 — Share (and G0.3, G2.3 leftovers)

## Done
- G25.1 (2026-12-03): animated GIFs play on the design canvas (display only). The owner: "consegue
  fazer rapidinho o g box suportar gif no canvas? só exibição mesmo"
  - The canvas renders at a time (`figcraft_render::Options::time`; 0, the first frame, for every
    other render: PNG, JPG, PDF and SVG exports, thumbnails, Unity, Paint mode's pictures). Each UI
    frame `game/gif_canvas.rs` looks at the GIF layers of the page that meet the screen: when one of
    them shows another frame, the canvas asks for a render at the new time, and the UI wakes at the
    next frame of a GIF on screen. With no GIF on screen the time stays and nothing wakes.
  - The retained renderer (`retained.rs`) redraws only the GIFs whose frame changed (with what
    paints from them: the layers a mask clips, groups with effects, boolean groups), layers above
    included, as for an edit. Checked in the release app with a 400 × 400 GIF at 100%: each new frame redraws
    161,604 pixels (its square), and the UI draws about 11 frames a second at 0.5 ms each (3.3 GIF
    frames a second, each shown when its render arrives). Scrolled off screen: no frames.
  - The GIF's frames are decoded on the UI thread the first time it is on screen (as the presenter
    does); the caps stay 500 frames and 128 MB. A GIF fill inside a pattern source redraws the whole
    view at each frame.
  - `docs/file-format-parity.md`'s GIF row (upstream's, not ours to edit) still says "the canvas
    shows the first frame"; in Graybox the canvas plays it.
  - Release app check (`tools/p25-1.js` in the session scratchpad): a synthetic GIF (red, green,
    blue; 300 ms each) shows its colours change in screenshots 300 ms apart; a white square above
    its right half covers it while it plays.
  - Tests: `gif_canvas::tests` (render: only the GIF redrawn and the layers above still cover it,
    the patch matches a full render, exports keep the first frame, only GIFs on screen keep the
    clock); `idle_tests::an_animated_gif_on_screen_wakes_the_canvas_only_at_its_frames` (was
    `..._wakes_only_the_presenter_...`) and `idle_tests::an_animated_gif_off_screen_wakes_nothing`.
- G20.9 (2026-12-03): painting stays light. The owner: "ta pesando bastante na hora de pintar, o que
  vc sugere pra manter a qualidade de exportação mas deixar mais leve?"
  - **Measured** (release, this PC: RTX 4070, Direct3D 12): a 1920×1080 frame at density 2 (3840×2160
    pixels a layer), 5 paint layers, 240 shapes and 60 texts behind; brush size 40; strokes sent
    through the control channel (`tools/p20-9.js` in the session scratchpad). Each stroke logs its
    frames (`paint: that stroke's frames ...`, `paint: a stroke of ...`).
  - **While a stroke is drawn it was never heavy**: a frame every 5 ms (200 a second), the interface
    built in 1-2 ms, the changed part read back from the renderer in about 1 ms and uploaded in
    0.01-0.1 ms; a Multiply layer adds 0.7 ms a frame. The rest of the canvas is not redrawn (its
    picture is reused), the layers below and above are already kept as pictures (G18.6), and only
    the changed part is uploaded: three of the four ideas in the brief were already there.
  - **What was heavy: the moment a stroke ends.**
    - The right sidebar's thumbnail of the layer put the whole 3840×2160 painting together on the
      interface thread: 32 ms, every stroke. Now it reads only the pixels it shows from the tiles
      (`PaintLayer::sampled`, `paint_layer::thumbnail`): no longer measurable.
    - A stroke was stored as the whole box it spans: a long diagonal read back, sent and stored
      2364×2160 pixels when it had changed 18 tiles. Now only the tiles it touched are read back and
      stored (`touched.rs`), with one `paint.put` of several `patches` (one undo step).
    - The engine's command log kept every stroke's pixels (as base64 text), up to 5000 strokes:
      +221 MB over 40 strokes. Now it keeps none (as for imported files): +91 MB (the undo history
      and the tile caches, both bounded); 12 strokes: no growth.
  - **Before → after** (the slow frames at a stroke's end):
    - short strokes one after another (hatching): 15 + 34 ms → one frame under 20 ms (the store,
      about 12 ms);
    - a long diagonal across the painting: 60-71 ms → 28-32 ms;
    - a long stroke across, at 100%: stored in 8-13 ms → 5.5-7 ms.
  - **Export unchanged**: the stored painting is 3840×2160 with every stroke; the frame exported at
    2x is 3840×2160 with them. Saving, flattening and Unity read the same tiles, untouched.
  - Left as they are: zooming in Paint mode takes one 70 ms frame (the whole layer's picture read
    again for the new view); the stroke store still sends its pixels as base64 text (about 7 ms of
    a long stroke's 27). Not measured: a pen (the strokes came as mouse moves), another PC.
  - Tests: `a_small_picture_is_read_from_the_tiles_it_needs` (paint crate); in the engine
    `one_put_of_several_patches_is_one_undo_step`, `a_put_keeps_no_copy_of_its_pixels_in_the_command_log`;
    3 in `game/paint/touched.rs`; `a_long_diagonal_is_stored_as_the_tiles_it_crossed_and_nothing_is_lost`
    (`game/paint/light_tests.rs`).
- G20.8 (2026-12-03): paint layers nested under their shape in the left Layers panel. The owner:
  "os layers devem aparecer nesteados no canva ou forma selecionada nos layers da esquerda,
  atualmente essa exibiçao está esquisita".
  - **Before (what looked wrong)**: a shape's paintings (paint layers clipped to it, G18.6) were
    listed as separate rows above the shape, at the same level, with only a small arrow to say
    they belonged to it; the shape had no triangle. A painting inside a frame was already the
    frame's child.
  - **What he sees**: the shape's row has a disclosure triangle; open, its paint layers are listed
    under it, one level in, the top layer first (the arrow stays). Selecting a painting (in Paint
    mode, on the canvas, in the right sidebar's Layers) opens its shape's row; a click on a painting
    row in Paint mode paints on that layer, as the right sidebar does (G20.3). Hiding the shape keeps
    them there. Left arrow on a painting row goes to its shape; a layer dropped above the shape's
    row goes above its paintings too. Display only: the document is unchanged (they are still the
    shape's siblings, clipped to it).
  - Code: `Riders`, `listed_under` and `drop_above` in `crates/ui-egui/src/game/paint/layers.rs`;
    hooks in `crates/ui-egui/src/panels/layers.rs` (see Upstream hooks).
  - Tests: 4 in `crates/ui-egui/src/game/paint/nest_tests.rs` (the rows closed and open, top first,
    the frame's painting unchanged, a hidden shape; selecting a painting opens its row and Left goes
    back to the shape; a click on a painting row in Paint mode paints on it; a drop above the shape).
  - Checked in the release app (scratch document, own APPDATA, off screen): before and after shots
    in Paint mode and with the shape selected.
- G20.7 (2026-12-03): straight lines with Shift while painting. The owner: "quando apertar shift
  fazer uma linha reta do ultimo ponto desenhado pro novo assim como no photoshop".
  - **Before**: Shift did nothing to a stroke in Paint mode.
  - **What he sees**: after a stroke, Shift + click paints a straight stroke from where the last
    one ended to the click, with the brush in hand (brush, eraser or smudge); Shift + click again
    goes on from there (zigzags, outlines). Each is one undo step. With no stroke before in that
    painting (or in another painting) it is a plain dab. Shift held while dragging keeps the stroke
    on the row or the column it was pressed on, whichever way it first went; pressed with Shift,
    it first joins the last stroke's end, as Photoshop does.
  - Code: `from_last_end` and `straight` in `crates/ui-egui/src/game/paint/input.rs`; the last end
    is `Paint::last_end` (per painting, kept as a stroke finishes).
  - Tests: 4 in `crates/ui-egui/src/game/paint/line_tests.rs` (the line and its chain, one undo
    step, eraser and smudge; a dab with nothing before; Shift-drag horizontal and vertical, a plain
    drag free; the last point is the painting's own).
  - Checked in the release app (scratch document, own APPDATA, off screen): a stroke, then three
    Shift + clicks drew a straight zigzag (one undo step each); a Shift-drag that wobbled 10 units
    came out flat. Not checked with a pen.
- G20.6 (2026-12-03): Alt + scroll sizes the brush in Paint mode. The owner: "alt + scroll no
  modo paint aumenta e diminui o tamanho do brush".
  - **What he sees**: with a painting open, Alt + the mouse wheel over the canvas makes the brush
    (or the eraser, or the smudge: each its own size) one step bigger per notch up and one smaller
    per notch down, the steps of `[` and `]` (1 px under 10, then 2, 5, 10, 25: about a tenth),
    from 1 to 1000 px as the size slider. The view neither zooms nor scrolls, the brush circle
    stays on the canvas at its new size (Alt doesn't turn into the eyedropper while it sizes), and
    the Paint bar's Size follows. Outside Paint mode Alt + scroll is as before.
  - Code: `alt_wheel` in `crates/ui-egui/src/game/paint/input.rs`; the notch counting shared with
    Pixel mode (`pixel::alt_notches`). Hook in `canvas/input.rs`, beside Pixel mode's.
  - Tests: 2 in `crates/ui-egui/src/game/paint/tests.rs` (sizes up and down within 1 to 1000, the
    view kept, no eyedropper while Alt is held, the eraser's own size, a plain scroll still moves
    the view; nothing outside Paint mode).
  - Checked in the release app (scratch document, own APPDATA, off screen): Alt + six notches up
    took the brush from 12 to 26, three down to 20; the circle grew and shrank on the canvas; the
    view stayed. Not checked with a physical mouse wheel (the control channel sends the same wheel
    events with Alt).
- G20.5 (2026-12-02): a painting's name no longer says a wrong size. A painting was named by the
  size it was made at ("Painting 400×360"); once its shape grew (G20.1) the Layers panel showed a
  size it no longer had.
  - **What he sees**: a new painting is "Painting 1", "Painting 2"… (the first number no painting
    of the file has, as G20.3's new layers). A painting of an older file still named by its first
    size is named "Painting N" the moment it is resized (its shape made larger, its own box, its
    Resolution), in that same undo step: Ctrl+Z brings back both. A name he gave is never changed,
    and one that still says the right size is kept.
  - Code: `new_name` and `rename_resized` in `crates/engine/src/cmd/paint_stack.rs`, called from
    `paint.create`, `paint_layer::settle` (after every edit) and `stretch::bake_these` (as a drag
    ends). No upstream hook.
  - Tests: 1 in `crates/engine/src/paint_stack_tests.rs` (new names; moved keeps the old name;
    resized with its shape renames, one undo step, undo brings it back; resized alone renames; a
    given name stays); the first-name test in `paint_layer_tests.rs` now expects "Painting 1".

- G22.5 (2026-12-02): **Unity sprites no longer cut at the layer's box.** A layer's sprite takes in
  everything it paints: a Texture's torn edge, centred and outside strokes, a line's thickness (it
  was a sprite 1 pixel tall), drop shadows, blur.
  - **What he sees in Unity**: the layer's rect, anchors and children are where they were; its
    picture sits on a first child, "Graybox Sprite", larger than the rect and stretched with it.
    Plain layers, 9-sliced layers, pixel art and the screen itself import as before (the Image on
    the layer). Re-importing moves the Image between the layer and the child with no duplicates;
    an Image he added himself stays.
  - **Format**: `layout.json` gains `"spriteRect": {x, y, width, height}` on such layers (page
    units from the layer's top-left; the PNG is exactly that times the scale). Older files import
    as before, and an older package ignores the field.
  - Tests in `unity_export.rs`: a textured layer, a line, a shadow below, a plain layer (no
    `spriteRect`). The package's C# compiled with Unity's Roslyn (TextMeshPro and legacy Text);
    not run inside Unity (no licence here). Checked in the release app on the G22 scratch screen
    at 2×: the ring's and the old paper's torn edges reach past their boxes, uncut; the ink line's
    sprite is 101 pixels tall (it was 1).
  - Also: `effect.add`'s parameter doc now lists `crt` and `paper`.
- G20.4 (2026-12-02): the colour panel pinned while painting. The owner wanted the colour panel to
  stay open beside the canvas while painting, as in Procreate and Photoshop, and remembered.
  - **What he sees**: the paint colour's picker (the pill's colour button) has **Pin to the
    sidebar**. Pinned, the picker closes and a **Colour** section sits at the top of the Design
    panel, above Layers, whenever Paint (or the vector pencil) is on: the colour square, the hue,
    the colour fields, the file's colour styles and variables, the painting's own colours and the
    recent ones. Picking there paints with it at once. The pill's colour button then just shows the
    Design panel. The X in the section's title unpins it (the button opens the floating picker
    again). Pinned or not is kept with his settings, so it is still pinned after a restart.
  - Code: `crates/ui-egui/src/game/paint/colour.rs` (new: the section, the pin button, the
    pill's button), `paint.color.pin {on?}` in `crates/engine/src/cmd/paint_stack.rs`. Hooks in
    `app/commands.rs` (the request) and `widgets/colorpicker.rs` (the square, the hue and the
    fields shared). The pin button is offered from `game/pixel/colors.rs` `picker_rows`.
  - Tests: 1 in `crates/engine/src/paint_stack_tests.rs` (the request, junk refused), 2 in
    `crates/ui-egui/src/game/paint/colour_tests.rs` (pinned from the picker, the picker closed,
    kept in the settings, a click in the square paints, the X unpins and the button opens the
    picker again; shown only while painting; kept for the next start; the command toggles).
  - Checked in the release app (scratch document, own APPDATA, off screen): the picker shows
    "Pin to the sidebar"; a click closed it and put Colour at the top of the Design panel, above
    Layers; a click in its square and its hue gave a dark teal, a line painted with it, and Recent
    filled in; after a restart the panel was still pinned when Paint opened.
- G20.3 (2026-12-02): layers while painting. The owner wanted a layers panel like Photoshop's while
  painting, for the paintings stacked on one shape, frame or part of the page.
  - **What he sees**: in Paint mode the Design panel starts with a **Layers** section: one row per
    painting in the same place as the open one (top first), each with a small picture of its paint,
    its name, its opacity when under 100 %, a lock or clip mark, and an eye. The open painting's
    row is lit. **+** in the section's title makes a new clear painting of the same size, place,
    clip and Resolution right above the open one, named "Painting 2", 3…, and opens it (one undo
    step). A click on a row opens that painting; a double click on its name renames it; dragging a
    row above or below another reorders them; the eye hides or shows one. Under the rows, for the
    open painting: Opacity, Blend mode, and **Duplicate** (a copy above it, opened), **Merge down**
    (its paint goes into the painting below, as it shows: opacity, blend mode and clip; the one
    below is then open) and **Delete** (the one below, or above, is then open). Alpha lock and clip
    stay the buttons of the Painting section and the Paint bar. No + in the bottom bar; the left
    Layers panel is as it was.
  - Code: `crates/engine/src/cmd/paint_stack.rs` (new: `paint.stack`, `paint.above` "New paint
    layer", `paint.merge` "Merge down"), `figcraft_render::paint_layer::merged` (the merged
    pixels), `crates/ui-egui/src/game/paint/stack.rs` (the section). Hook in
    `panels/right.rs` (`design`). The pixel panel's text buttons now have their name for screen
    readers.
  - Tests: 4 in `crates/engine/src/paint_stack_tests.rs` (the new layer: same box, clip,
    place, name, one undo step; what is in a stack; merge down of a half-transparent layer; what is
    refused), 2 in `crates/ui-egui/src/game/paint/stack_tests.rs` (+ and a row click, the eye,
    Merge down and Delete, driven as a person would).
  - Checked in the release app (scratch document, own APPDATA, off screen): a rectangle with a
    painting, Paint mode: the Layers section at the top with its row; + made "Painting 2" above
    and opened it (one undo step "New paint layer"); a double click renamed it "Shadow"; at 50 %
    its row says so; Merge down left one painting that looks the same (the bar half see-through);
    a row dragged below the other reordered them.
- G20.2 (2026-12-02): sharp exports. The owner: "the export is coming out at very low resolution."
  - **The cause**: an export is drawn at its export scale, not at the painting's resolution. A
    painting in a 100 × 80 triangle exported at 1× is 100 × 80 pixels however finely it is painted
    (Paint inside paints at 2× at least), and a painting drawn smaller than its pixels took one pixel
    in four (fine paint came out jagged and shimmering, not just small). And a shape exported alone
    left its painting out.
  - **What he sees now**: Export's + on a painting, on a shape with a painting inside, or on a frame
    holding one, adds a first row at the painting's resolution (painted at 4×: "4x", every pixel
    kept; plain layers still get 1x). Under the rows, when one exports a painting smaller than it is
    painted: "Painted at 4×: export at 4x to keep every pixel". A painting exported at its
    resolution is pixel for pixel; smaller, every pixel is the average of the ones it covers
    (smooth); larger, smoothed as pictures are. A shape exports with what is drawn inside it.
    Frames export with their paintings. Copy as PNG copies a painting at its resolution (at least
    2× as before). Vectors and text are drawn at the export scale, sharp at any.
  - **How to export sharp** (for the owner): 1. choose the painting's Resolution before painting
    (2×, 4×, 8× in the Painting section or the Paint bar's tag); 2. export at that scale (the first
    row now is); a 100-unit shape at 4× gives 400 pixels. Making the shape larger keeps the
    resolution (G20.1), so more pixels.
  - Code: `crates/render/src/paint_layer.rs` (`exported`: how an export draws a painting;
    `shrunk`), `crates/engine/src/cmd/paint_export.rs` (new: `finest`, `first_setting`,
    `copy_scale`, `with_riders`), the hint in `game/paint/resolution.rs`. Hooks in
    `cmd/edit.rs` (`export.add`), `cmd/file/export.rs` (`drawn_layers`, `copy_png`) and
    `panels/export_panel.rs`.
  - Tests: 3 in `crates/engine/src/paint_export_tests.rs` (a 4× painting of 1-pixel checks
    exported at 4× pixel for pixel, alone, with its shape, the shape alone and in a frame; at 1×,
    0.5× every pixel a quarter red, from a red column in four; the first export row and Copy as
    PNG).
  - Checked in the release app (scratch document, own APPDATA, off screen): a triangle with a
    painting at 4×, Export's + gives "4x"; set to 1x, the hint shows under the row; the file at 4x is
    400 × 320 with every fine line, at 1x 100 × 80 and smooth. Not checked in the app: Copy as PNG
    (the clipboard was left alone; tested).
- G20.1 (2026-12-02): a painting grows and shrinks with what it is drawn inside. The owner: "I drew
  inside a triangle, it came out very small; I could make the painting or the triangle bigger,
  never both. Let me, without changing the resolution."
  - **What he sees**: a shape made larger or smaller, whatever the way (its handles, the Scale tool
    K, W and H, a frame's constraints, the shape and its painting selected together), takes its
    painting and the pencil lines drawn inside it along: they cover the same part of the shape.
    While the handle is dragged the painting is drawn stretched; when it is let go it is made on
    its new pixels, at its own resolution (2× stays 2×: twice as large is twice the pixels each
    way). One Ctrl+Z puts both back.
  - **Past 4096 pixels a side** the painting gets the largest of 1×, 2×, 4×, 8× that fits under
    the one it had (or as many as fit), and the Paint bar's tag says so ("3000 × 2000 px, lowered
    from 4× (at most 4096 px a side)"). Made smaller again, it gets its own back. Choosing a
    resolution by hand forgets the old one.
  - **A shape turned into a frame** (G19.2) and a frame resized with Scale constraints do the same:
    what Turn into frame moves into the frame gets Scale constraints, set as by hand.
  - **Unchanged**: a painting resized alone by its handles still gains or loses pixels at its sides
    and is not stretched (G18.1); Scale in the Painting section still keeps every pixel.
  - Code: `crates/engine/src/cmd/paint_stretch.rs` (new), `paint_layer.rs` `follow`,
    `crates/paint/src/resample.rs` (`stretched`: each side its own ratio), the tag in
    `game/paint/resolution.rs`, `frame_shape/turn.rs` (Scale constraints). Two hooks in
    `session/undo.rs`.
  - Tests: 8 in `crates/engine/src/paint_stretch_tests.rs` (W/H, a handle drag before and after it
    is let go, the Scale tool, the shape and its painting together, a painting alone, a frame's
    constraints, the 4096 cap and back, a line and its stroke, a turned frame), 1 in
    `resample.rs`, 1 in `game/paint/resolution_tests.rs` (the tag). The G18.9 test that said
    "made larger: the painting stays" now says it grows.
  - Checked in the release app (scratch document, own APPDATA, off screen): a checker painted at 2×
    inside a 100 × 80 triangle, its bottom right handle dragged to 200 × 160: stretched while
    dragged, 400 × 320 pixels after, the same look and sharp, one undo step; the Scale tool back to
    200 × 160 pixels; W 300 widens it; a 600 × 400 rectangle at 4× made 1500 × 1000 gets 3000 ×
    2000 pixels at 2× and the tag says "lowered from 4×". Not checked: a frame's constraints and a
    turned frame in the app (tests only).

- G21 (2026-12-02): Figma parity of tools, clicks and shortcuts. The audit, one row per behaviour
  with whose gap each mismatch was: [`figma-parity-audit.md`](figma-parity-audit.md). Figma was
  watched in the owner's scratch file through the app's browser (screenshots in the gitignored
  `plan/figma/screenshots/g21/`) and read in its Ctrl+Shift+? panel.
  - **G21.5 Line label and Tab.** A selected line's size label lies along the line, under its
    middle, never upside down (`crates/ui-egui/src/game/line_label.rs`). Tab with several layers
    selected keeps only the one highest in the Layers panel, Shift+Tab the lowest, whatever order
    they were picked in, as watched in Figma (`crates/engine/src/tab_many.rs`).
  - **G21.6 Second pass.** The right-click menu as Figma's (`crates/ui-egui/src/game/menu_parity.rs`):
    no Bring forward / Send backward (Ctrl+] / Ctrl+[ still work) and no Delete; Ungroup only for
    a group or frame, Remove all auto layout only with auto layout, Detach instance only for an
    instance; Rename before Flatten; Convert to section first in its block; Bring to front and
    Send to back show `]` and `[`. The Layers panel (double-click rename, drag to reorder and
    into frames, sweeps over eyes and padlocks, Alt+click on the arrow) and Ctrl+D, Ctrl+G,
    Ctrl+Alt+G and Shift+A already matched. The audit lists what is left.
  - **Checked in the release app** (screenshots in the gitignored
    `plan/figma/screenshots/g21/graybox/`, `g215-line-label.png`, `g216-context-menu.png`): a
    30° line's label "200 × 0" along it; Tab and Shift+Tab with a line and an ellipse selected;
    the rectangle's menu. Not checked: Alt+click on a Layers row's eye or padlock in Figma (the
    browser doesn't pass Alt).
  - **G21.1 Lines and the pen.** A line opened with Enter or a double-click and left with nothing
    moved stays a line (end handles, "length × 0"); so does a rectangle, an ellipse, a polygon or a
    star; no empty undo step is left (`crates/engine/src/vector_untouched.rs`). Moving one of its
    points makes it a vector, as in Figma. A line's end dragged with Shift slides along the line
    at its angle, with Alt the other end moves the opposite way about the centre, both together
    about the centre at its angle (`line_ends.rs`); the end of a straight path in edit mode does
    the same (Alt when the path is that one segment). The size label of a line reads "length × 0".
    Pen: after a path, Esc keeps the pen (the next path joins the layer), the next Esc takes the
    Move tool, the third leaves, as in Figma. Two pen clicks are two points, also diagonally (it was
    so already; tests pin it). Tests: 8 in `line_tool_tests.rs`, 5 in `line_ends.rs`.
  - **The reported Line-tool bug**: not reproduced. The Line tool makes a line with two end handles
    by the control channel, by L and a mouse drag in the release app, and in the engine. What
    matches the report (a box "10.84 × 26.92" with four handles, a black bar when zoomed in) is a
    line once opened for editing (it stayed a vector), fixed above. After his screenshot came
    (G21.4): the box is axis-aligned, its four corner handles wide of the bar, which is drawn
    only on the right edge, so the layer reaches left with nothing drawn there. Tried in the
    release app and the engine, none of which gives that box: pen, two clean clicks vertical
    and diagonal; a jittery second click; a dragged handle at either end; Enter or a
    double-click to end; a single click and Esc; a horizontal line opened and one end dragged
    straight down; a near-vertical line opened for editing; the paint pencil's closing rule
    (only when the stroke ends where it began). Found on the way: a single pen click after a
    path, then Esc, left a lone point in that layer (Figma drops it); fixed in G21.4. The exact
    steps stay unknown.
  - **G21.2 Esc and three keys.** Esc on a selection selects nothing at once, nested or not (upstream
    went to the parent first; Shift+Enter or `\` does that). `]` and `[` bring to front and send to
    back, Ctrl+Shift+P toggles Pixel preview, as Figma's Windows panel shows (the old keys still
    work).
  - **Kept by choice**: Enter on a frame edits its shape (G19.1); a click on the empty background of
    a top-level frame selects it (G9); Ctrl+Shift+S is Save as (Figma's browser app has it for
    Convert to slot).
  - **Checked in the release app** (scratch document, own APPDATA, control channel; screenshots in
    the gitignored `plan/figma/screenshots/g21/graybox/`): a -30° line, "200 × 0"; its end dragged
    with Shift off the line: 183.3 long, still -30°; with Alt: the other end mirrored about the
    centre; Enter then Esc, and a double-click then Esc: still a LINE, no undo step left; two pen
    clicks: one VECTOR, 2 points, 1 segment, diagonal; Esc 1 pen kept, Esc 2 Move, Esc 3 out; Esc on
    a layer two levels deep: nothing selected; `[` / `]` send to back / bring to front; Ctrl+Shift+P
    Pixel preview. Not checked by hand: the Shift / Alt end of a path in edit mode (engine tests
    only), and Figma's own Shift / Alt on a line's end (the browser doesn't pass modifiers on a drag;
    taken from the owner's description).
  - **Gates**: fmt, clippy, layers, assets, docs, wasm pass; workspace tests (collab-net left out)
    fail only the two known engine tests and `i18n::tests::every_key_in_the_code_is_in_the_english_catalog_and_no_other`,
    whose catalog was baked by another worktree's build in the shared target dir (emoji keys
    this branch doesn't have).

- G24.4 (2026-12-03): room under the last page in the Pages list, as above the first.
  - **What he sees**: the empty band between the last page and the line above Layers is now the
    same as between the Pages title and the first page (21 px each; it was 7 px below). It sits
    inside the list's scroll, so a long list ends with it too. Checked in the app with six pages.
- G24.3 (2026-12-02): typing emoji with the Windows emoji panel, and emoji kept by the files.
  - **What he does**: renaming a page (double click), Win + . opens Windows' emoji panel and the
    emoji he picks goes into the name; after Enter the name shows it in colour. Checked in the
    release app: a page renamed this way got 🙉, drawn in colour in the Pages list. The same works
    in any text field (it is the system's text input), but there the emoji is drawn in one colour
    (see Decisions).
  - **Kept**: emoji in page names and page icons (people with skin tones, families joined with
    ZWJ, flags, keycaps, ❤️ with its variation selector) survive saving and reopening a .figcraft
    file; page names keep them through .fig save and open (a .fig has no page icons).
  - Test: `page_tree_tests::emoji_in_page_names_and_icons_survive_saving_and_fig_export`.
- G24.2 (2026-12-02): colour emoji for page and document icons.
  - **What he sees**: page icons, emoji in page names (Pages list) and in document titles (Docs
    tree), and the callout icon in a document, drawn in full colour with Windows' own emoji
    (Segoe UI Emoji), like a chat app; before they were one faded colour. The picker (click a
    page's icon) shows them in colour, in groups (Pages, Game, Work, Smileys, People, Nature, Food,
    Places, Objects, Symbols; about 560), with a search field on top: English or Portuguese words,
    accents optional ("coracao" finds ❤️, "controle" and "controller" 🎮); Enter picks the first
    match. The icons he chose before are the same emoji, now in colour.
  - **How**: `crates/ui-egui/src/game/color_emoji.rs` (ours) finds the colour emoji font among the
    system fonts the app already scans (Segoe UI Emoji, Apple Color Emoji or Noto Color Emoji),
    draws each emoji once with our own text engine (its colour layers) into a small picture, and
    keeps it (at most 24 new ones a frame, 1500 in all). No emoji font or picture is shipped.
    `emoji_catalog.rs` is the list with its words; `emoji_picker.rs` the picker.
  - **Where there is no colour font** (the browser build, a system without one), the emoji are
    drawn in one colour by the app's own font, as before; the picker offers only those it can draw.
  - Tests: `color_emoji::tests` (names split into text and emoji, what counts as an emoji, the
    crop), `emoji_catalog::tests` (search in both languages, every emoji listed once),
    `page_icon_tests` (most emoji still show without a colour font; typing "controle" in the
    picker shows 🎮 and Enter picks it).
- G24.1 (2026-12-02): the window opens as it was left.
  - **What he sees**: the first time Graybox opens maximised, the Windows taskbar still showing.
    After that it opens the way he left it: maximised, fullscreen (F11 / View), or a window with
    its size and place, on the same monitor. A place no monitor shows any more (a monitor
    unplugged, a position off every screen) opens maximised on the main monitor.
  - **How**: `apps/figcraft/src/window_state.rs` (ours). eframe's viewport hook `window_created`
    places the main window while it is still hidden (the monitors are asked there): size and
    place, then maximised (egui-winit's flash-free way) or fullscreen. Each frame the window's
    state is read from egui (not while Play or a presentation fills the screen, nor while
    minimised), and kept in `window.json` in the settings folder when the app quits.
  - Checked in the release app with its own settings folder: first launch maximised with the
    taskbar showing; a 1200 × 800 window at 300, 200 came back exactly; fullscreen came back
    fullscreen; a position 6000 px off screen opened maximised on the main monitor; a `--control`
    run launched minimised stayed minimised at 1440 × 900 and saved nothing.
  - Runs with `--control` (tests, automation) are left exactly as before: 1440 × 900, not placed,
    not remembered (so a minimised test run never grows over Adriel's apps). The browser build is
    unchanged (the file is in the desktop app only).
  - Tests: `window_state::tests` (first launch, each mode back, a second monitor, a monitor gone,
    positions off screen, a too-large window, the file and junk in it).

- G22.4 (2026-12-02): Texture, Paper and Flatten effects checked in the release app (a scratch
  document, its own settings folder) and in every output.
  - **Same look** on the canvas at 100% and 800%, in Present, in game Play (the UI over the
    scene), in a PNG export at 4×, in SVG and PDF (the layers with Texture or Paper embedded as
    pictures, the rest vectors) and in Unity sprites. The right click and the Design panel flatten
    to a vector (the torn outline as paths, the same at 800%) and to a painting (the same look,
    1600 × 600 pixels for a 400 × 150 layer at 4×).
  - **Speed** (release build): a 4000 × 3000 layer takes about 0.85 s with Texture and the same
    with Paper, once; the canvas draws only what is on screen and keeps it. Tests guard it
    (`a_large_layer_is_quick` in `organic_tests` and `paper_tests`: 2 s in release).
  - **Fixed while checking**: the Flatten effects button's arrow showed as an empty box (the UI
    font has no arrow glyph) and the Quality field's label was cut ("Qual…"): now the label stays
    "Flatten effects…" and Quality takes the whole row.
  - **Known gap (fixed in G22.5): Unity sprites are cut at the layer's own box.** The export
    draws each sprite over the layer's box (`unity_export.rs`, `world_bounds`), so whatever paints
    past it is cut: a Texture's torn edge past the box comes out straight, a line is a sprite one
    pixel tall, and (as before G22) drop shadows and outside strokes are cut too. The fix needs the
    layout and the Live Link package (an image larger than its rect): a follow-up for the
    `unity-livelink` agent.
  - Browser build: `cargo xtask wasm` builds and lints it with Texture, Paper and Flatten in
    (rows run in order there, not in parallel); not opened in a browser.
- G22.3 (2026-12-02): **Flatten effects**: a layer's effects applied, the result a layer of its
  own in the same place, one undo step.
  - **What he sees**: right click on a layer with effects: **Flatten effects** (a painting at 4×)
    and **Flatten effects to vector**, under Outline stroke. In the Design panel, under the
    Effects list: **Flatten effects…** opens Painting / Picture / Vector, the quality (1×, 2×,
    4×, 8× or a typed number, pixels a unit) and **Flatten**; a line under it says what happens
    or why it can't (in red).
  - **Painting**: a paint layer drawn with every effect (texture, Paper, shadows…), brushes go on
    over it. **Picture**: a rectangle with the look as its image fill. **Vector**: the outline
    torn by the Texture, traced into smooth editable paths and filled with the layer's own
    paints (a stroke becomes a second vector); the other effects stay on.
  - It keeps the layer's name, place among the layers, rotation, opacity, blend mode,
    constraints, prototype links and export settings.
  - Commands: `effect.flatten {ids?, to? painting|picture|vector, quality?}` and
    `effect.flattenToVector {ids?, quality?}` (our `crates/engine/src/cmd/flatten_effects.rs`);
    the outline tracing is our `crates/render/src/trace.rs`; the panel and menu are our
    `crates/ui-egui/src/game/flatten_ui.rs`.
  - **Tests**: `crates/engine/src/flatten_effects_tests.rs` (10: the same look as a painting, a
    picture and a vector; fill and stroke; a line; a turned layer; a large layer; refusals that
    change nothing; junk), `trace.rs`'s own (2), `crates/ui-egui/src/game/flatten_ui_tests.rs`
    (the right click and the panel).
- G22.2 (2026-12-02): **Paper**, a new effect for an aged paper or painted surface.
  - **What he sees**: "Paper" in the effect type list (after CRT). It covers the layer with soft
    organic patches: some lighter, some darker, some thinner (more see-through), with fine
    mottling inside them. Its fields, two a row: **Scale** (how large the patches are, 48 by
    default), **Contrast** (how much lighter and darker, 30%), **Opacity … to …** (the thinnest
    and fullest patches, 55% to 100%), **Colour** (how far the patches' colour wanders from the
    layer's own, 0%) and **Seed** (another seed draws other patches). It works on fills, strokes
    and lines, and with Texture (in list order: Texture after Paper tears the patched layer).
  - **How**: smooth noise in the layer's own coordinates (the same as Texture's, our
    `crates/render/src/organic.rs`), lightly warped so patches wander like stains; drawn on the
    layer's own pixels only (nothing past its edge), so it is the same at every zoom and scale.
    Code: `crates/doc/src/paper.rs` (the settings), `crates/render/src/paper.rs` (drawing),
    `crates/ui-egui/src/game/paper_ui.rs` (the fields).
  - **Exports**: PNG and Unity sprites draw it (Unity cuts it at the layer's box: see G22.4); SVG and PDF embed the layer as a picture (as they
    do for Texture); the Figma file export and Android vector drawables leave it out with a
    warning (they have no such effect).
  - **Tests**: `crates/doc/src/paper_tests.rs` (3), `crates/render/src/paper_tests.rs` (9: the
    range, nothing past the layer, the same at every scale, seed, colour, with Texture, hostile
    values), `crates/ui-egui/src/game/paper_ui_tests.rs` (the fields edit the effect).
- G22.1 (2026-12-02): Texture rebuilt. The owner called the old one a hack: it made squares
  instead of organic shapes (one edge organic, the other blocky).
  - **What he sees**: the Texture effect (Size, Radius, Clip to shape, as before) tears the
    layer's edges like torn paper or dry ink, with specks past them, smooth at 100% and at 800%
    and in a 4× export. It works on fills, strokes and lines (a line comes out wobbly and broken in
    places). A new Texture starts at Size 4, Radius 4 (the reference tool's).
  - **How**: smooth gradient noise in the layer's own coordinates, four octaves (the size, then
    half, a quarter, an eighth), moves each pixel's colour by up to the radius, read between
    pixels. Upstream moved square cells of pixels by whole pixels: zoomed in, each cell was a
    block. Code: our `crates/render/src/organic.rs`; `grain::texture` calls it.
  - **Old files** keep their Size and Radius and draw with the new texture: a small size (0.5,
    the old default) is a fine organic spray where it was a scatter of pixels.
  - **Speed**: tiles whose pixels within the radius are all the same are skipped, and bands run in
    parallel on the desktop (a 4000 × 3000 layer is a test with a time limit).
  - **Tests**: 5 in `crates/render/src/organic_tests.rs` (the edge a curve at 800% for sizes 0.5
    to 8, which fails on upstream's squares; the same edge at 1× and 8×; a line textured; clipped
    stays inside; a large layer quick); upstream's `grain_tests` pass unchanged.

- G23 (2026-12-02): vector brushes for strokes (the owner's request; decisions under
  "Decisions", hooks under "Upstream hooks").
  - **What he sees**: Stroke settings (the ⋯ beside the stroke weight) ▸ **Brush** offers seven
    brushes, each with a preview: **Smooth** (the old Taper, renamed), **Ink**, **Brush pen**,
    **Dry brush**, **Calligraphy**, **Pencil**, **Charcoal**. They work on any stroke: pen, pencil,
    line, rectangle, ellipse, polygon, star, vector. Width profiles (the "eye" too) still shape them.
  - **The settings under the menu**, on every one of the seven: **Organic** (0% clean and straight,
    100% rough and wavering), **Grain** (holes of paper texture inside the stroke, never outside),
    **Pressure** (how much the width profile swings: 0% even, 100% as drawn, 200% stronger),
    **Seed** (another version of the same brush), **Thin the ends (taper)** with **Thin start** and
    **Thin end**, **Fade start** and **Fade end** (the end turns transparent, see G23.4),
    and for Calligraphy the **Nib angle**. With a closed shape selected: **Closed shapes: show the
    ends** (off: the loop is even all round, no ends) and **Ends meet at** (empty: on the longest
    side; else a percent of the way round).
  - **Old files**: every brush id still opens and draws as before (Ribbon, Marker, Dots, Stars,
    Confetti, Leaves, Chalk, Bristle…); they are only left out of the menu. A file saved before G23
    gets the new settings at their defaults; unset settings are not written to the file.
  - **Same result everywhere**: the brush is an outline computed once (`crates/pathops`) and every
    output draws that outline: canvas, Play, PNG/JPG, SVG, PDF, Unity sprites, the browser build.
  - **Checked** (pictures in the gitignored `plan/g23/`): the sheet of every brush and variants on a
    straight line, an S curve and a circle at 100% and 400% (`brushes-100.png`,
    `brushes-400-*.png`, from `crates/render/tests/g23_brush_sheet.rs`); in the release app on a
    scratch SVG with its own APPDATA: all seven plus legacy Chalk on canvas (`app-100-fit.png`),
    Charcoal at 340% (`app-400-charcoal-s.png`), the Stroke settings with every row
    (`app-stroke-settings.png`), Fade end typed in the panel and drawn (`app-fade-end-40.png`), the
    menu (`app-brush-menu.png`), Play (`app-play.png`); PNG export, and the SVG export opened in
    Edge, look the same as the canvas. Speed: moving 24 brush strokes about 1 ms of UI and 9 ms of
    drawing a frame; stretching a Charcoal S curve (its outline redone every frame) under 1.5 ms.
    Found and fixed in the check: the Dry brush's menu preview drew long spikes.
  - **Not checked**: the PDF export by eye (written, 0.8 MB; no PDF viewer here); a Unity import
    (sprites come from the same renderer; the cut-at-the-box limit found in G18.8 applies to brush
    strokes too); the browser build running (it builds); a real tablet's pen pressure; Figma's
    brushes side by side (not opened).
- G23.4 (2026-12-02): real transparency at a brush stroke's ends (the owner asked to control how
  opaque the end is; dots read to him as the old Dots brush).
  - **What he sees**: **Fade start** and **Fade end** now make the stroke's colour go smoothly
    from clear at the tip to solid, with no dots and no torn edge; the stroke's shape stays exactly
    as without a fade (taper, grain, the nib's cut ends). Same names, same settings: old files
    open with the same numbers and now draw the smooth fade.
  - **Everywhere**: canvas, Present and Play, PNG/JPG and Unity sprites (all the renderer),
    SVG (bands of opacity inside a `<clipPath>` of the outline), PDF (the same, a clip path) and
    Android XML (a clipped group). No output needed the fallback.
  - **How**: `crates/pathops/src/organic/fade.rs` cuts the line into up to 64 bands (about one page
    unit apart, so steps are under 2% of opacity), stacked with opacities that add up to the
    fade's curve, and every output paints them under the stroke's outline used as a clip
    (`crates/render/src/stroke_fade.rs` for the renderer, cached; `crates/pdf/src/stroke_fade.rs`).
  - **Checked**: tests that the opacity along a faded stroke falls smoothly pixel by pixel for six
    brushes (`crates/render/tests/g23_stroke_fade.rs`), that the bands cover the whole outline,
    and the SVG / PDF / Android XML shapes; the brush sheet at 100% and 400% (`plan/g23/g234/`).
    In the release app (scratch SVG, own APPDATA), pictures in `plan/g23/g234/`: all seven faded
    over a yellow frame (`app-100-fade.png`), the Ink S curve at 343% and the Dry brush circle
    (`app-400-*.png`), Fade end typed as 80% in the panel and drawn (`app-panel-fade-end-80.png`,
    `app-zoom-fade-end-80.png`), Present (`app-play.png`); the PNG export and the SVG export opened
    in Edge look the same as the canvas (`export-*.png`). Moving 24 faded strokes: 1.3 ms mean,
    3.2 ms worst frame.
  - **Not checked**: the PDF by eye (no viewer here; a test checks the clip and the opacities);
    a Unity import (sprites come from the renderer).
  - **Limits**: a faded stroke's drop shadow stays the full stroke's shadow (shadows use the
    outline). Faded strokes make the SVG larger (the sheet of 21 faded strokes: 3.1 MB).
- G19.2 (2026-12-01): Turn into frame (the owner's P3).
  - **What he does**: right click on a rectangle, an ellipse, a polygon, a star, a closed vector
    or a boolean group, **Turn into frame** (under Frame selection). The layer looks as it did, in
    the same place and the same box, and is a frame with Clip content on: what goes into it is cut
    by its outline. Same layer (its row in the Layers panel, its prototype links); one Ctrl+Z back.
  - **By kind**: a rectangle becomes a plain frame with its corners and corner style; an ellipse a
    frame with four points (a slice or a ring keeps its outline); a polygon and a star a frame with
    their points (a corner radius is drawn into the outline); a vector keeps its points, holes and
    separate parts; a boolean group becomes a frame with the outline it drew, holes too, its shapes
    removed.
  - **Holes, however they were drawn**: the hole of a ring cuts what goes into the frame and is not
    clicked, by both fill rules (the vector editor makes even-odd ones, and a frame is drawn by the
    other rule). An outline that crosses itself keeps its gap; that one is traced (its points
    change).
  - **What was clipped to the shape** (pencil lines drawn inside it, its painting) goes into the
    frame, in the same order, and shows only on it. Above a mask nothing moves: there the lines are
    masked, not clipped.
  - **Kept**: rotation; the box, so in an auto layout neither the shape nor its neighbours move
    (Fill goes on filling) and a gradient stays where it was; fill, stroke (dashes, brush and width
    profile too), effects; being a mask; being clipped to another shape. An instance follows its
    main component.
  - **Refused with the reason** (and not offered in the menu): a line, an open path, closed areas
    with loose lines beside them, areas with a fill of their own, points with a stroke corner of
    their own, over 4096 points, a boolean group that draws nothing, a shape 9-sliced and stretched
    with lines drawn inside it (a frame would stretch them), text, a painting, pixel art,
    a part of a board object, the points of a frame being edited, a group, a section, an instance,
    a frame, a shape of an instance, a shape anywhere inside a boolean group.
  - `frame.shape.from {ids?}` → `{ids}`, one undo step. Code:
    `crates/engine/src/cmd/frame_shape/turn.rs` and `rule.rs` (an even-odd outline made one that a
    frame draws the same), `unclosed` in `crates/doc/src/frame_shape.rs` (an ellipse's outline has
    two ends, as an ellipse has: its dashes and brush depend on it); the menu item:
    `game/corner_style_ui.rs` (`TURN`, `turns`) and one hook in `menus.rs`.
  - **Tests**: 26 in `crates/engine/src/frame_from_tests.rs`: pictures before and after for each
    kind, 66 pairs (6 shapes, an ellipse's ring and slice among them, by 11 strokes, dashes, width
    profile, brush, shadows and blur), areas that share a side, dashes on loops listed four ways;
    what goes inside is cut (rings, an island, a crossing star, subtract, exclude); a star and a
    polygon in an auto layout; Edit shape on a turned star, opened, closed and edited; clipped
    lines, masks, hidden shapes, an instance; 9-sliced and stretched shapes; every refusal, junk.
    1 in `game/corner_style_ui_tests.rs` (the menu item shows for a star, not for a text or a
    frame, and a click turns the star), one more junk row in the sweep.
  - **Found by reading the work again before the commit, each seen failing in a test first**: an
    even-odd hole and a crossing outline were filled in; a star's box shrank to its points, which
    pulled its neighbours in an auto layout and shifted its gradient; dashes started elsewhere on a
    vector that had been edited; an ellipse's dashes and brush changed; the round corners of a
    polygon 9-sliced and stretched did too. Found by reading, then tested: the box of an ellipse's
    ring was worked out again (its curves stray 0.008 from it: `HAIR`); areas lost fills of their
    own; a painting, a sprite and the points being edited could be turned; so could a shape in a
    group in a boolean group; the lines above a mask went into it.
  - **Checked in the release test app** (scratch document, own APPDATA): a right click on a star,
    the menu with Turn into frame under Frame selection, the item clicked with the mouse; by the
    command, with the same look: an ellipse with two pencil lines drawn inside it with the mouse
    (inside the frame after, no longer marked as clipped), rings (both fill rules, one dashed with
    an island), a crossing star, a subtract, a union, a triangle with round corners turned 20°, and
    a star and a filling polygon with gradients in an auto layout (every box the same before and
    after); bars inside them cut by the holes and outlines; auto layout added inside the star, its
    rows cut by its points; Enter on a star in a row, its ten points over it, nothing changed on
    leaving; a painting clipped to an ellipse, inside the frame after and still cut; six refusals
    with their words, and no Turn into frame in a painting's menu; undo and redo; PNG and SVG of
    the dashed ring looked at, PDF written; saved, closed, reopened. Then, on the code as it is
    committed: a dashed ellipse, one with the taper brush, a dashed ring and a slice of an ellipse,
    one with a shadow, the dashed even-odd ring and a polygon and a vector 9-sliced and stretched,
    before and after; every box the same.
  - **Not checked in the app**: Play mode and Prototype (the same frame as G19.1's, checked
    there), the PDF's look, the browser build beyond `cargo xtask wasm`.
  - **Seen, not ours to fix here**: a vector layer 9-sliced and stretched is drawn wrong
    (`crates/render/src/nine_slice.rs` sets its box back to the size it was sliced at, not its
    points). As a frame it is drawn right.
  - **Limits**, in the spec: the stroke of a frame is drawn over what it holds, and lines drawn
    inside a shape were over its stroke; a polygon's or a star's corner radius becomes curves (more
    points than corners); the first edit of a point makes the box the outline's bounds, as for any
    frame with a shape of its own.
- G19.1 (2026-11-27): a frame's own shape. The owner: "quero que frames tenham a opcao de cantos
  iguais as das formas e funcione pra limitar o conteudo dentro deles (…) adicionar nós extras pra
  poder fazer frames de formas diferentes". Spec:
  [`specs/2026-11-27-frame-shapes-design.md`](specs/2026-11-27-frame-shapes-design.md).
  - **What he does**: a frame (or a component) selected, **Edit shape** in the Design panel (beside
    Corner style) or Enter. The frame's outline shows its points and he edits them as a vector
    shape's: drag, add on a side, bend, round, delete. Enter, Esc or Done leaves. **Reset shape**
    makes it the rectangle of its box again.
  - **What follows the outline**: the fill, the stroke (inside, centre, outside), the effects,
    Clip content (what the frame holds is cut by the outline), a click (the corner of the box the
    outline leaves out is the page, also for a drag-select started there), the hover outline, PNG,
    SVG (a path for clip), PDF, Prototype and Play (one renderer). The frame's box is always the
    box around the outline; the layers inside stay where they are on the page when it changes;
    resizing the frame stretches the outline.
  - **Kept**: save and reopen, copy and paste, duplicate, undo and redo (each edit of a point is
    one step; opening and leaving the editor is none). A component gives its shape to its
    instances, and they follow when the main's shape changes or is reset.
  - **Corner style** (P1): the picker is always there for rectangles and frames, also at radius
    0. A style other than Round chosen while no corner has a radius gets the line "Shows once
    Corner radius is above 0" under the picker; its tip says the same at any time.
  - **Folded in**: the Paint selection's Feather field said "px"; it measures page units like
    the brush's Size since G18.11, so the unit is gone and its tips say what it measures.
  - `frame.shape.edit {id?}`, `frame.shape.set {id?, points}`, `frame.shape.reset {ids?}`. Data:
    `crates/doc/src/frame_shape.rs`; commands and the editing helper:
    `crates/engine/src/cmd/frame_shape.rs`; panel and Enter: `game/corner_style_ui.rs`.
  - **Tests**: 8 in `crates/doc/src/frame_shape_tests.rs`, 15 in
    `crates/engine/src/frame_shape_tests.rs` (fill, clip, box, auto layout, the helper, undo,
    reset, junk, file, duplicate, copy/paste, click, drag-select, stroke, SVG, PDF, Unity,
    components, radius handles), 5 in `game/corner_style_ui_tests.rs` (picker at radius 0, Enter,
    the buttons, an instance, Enter that ends a field stays the field's), two junk rows in the
    sweep.
  - **Checked in the release app** (scratch document, own APPDATA, minimised): Enter on a frame
    opens the point editor on its outline; two points dragged with the mouse, the frame clipping
    an image and a text following the drag; Enter leaves. A click and a drag-select in the cut
    corner take nothing, inside they take the layer or the frame. One drag is one Ctrl+Z, Enter
    then Esc none, and no helper is left. The panel line, Edit shape and Reset shape; no radius
    handles on the canvas. A hexagon by command, rounded points, an inside stroke; resized, the
    outline stretches. Undo to the rectangle and redo back. PNG (the cut corner transparent), SVG
    (a path in the clip) and PDF written. Saved, closed, reopened. The Prototype preview. A
    painting made inside the hexagon and a brush stroke across it, cut by the outline. A
    component and its instance. The Corner style picker at radius 0 with its line, Chamfer kept
    at 0 and drawn at 24.
  - **Not checked in the app**: copy and paste (it would overwrite the owner's clipboard; covered
    by an engine test), Play mode with a shaped HUD frame (same renderer as the canvas and the
    Prototype preview), the vector pencil drawing inside a shaped frame (G19.3), the browser
    build beyond `cargo xtask wasm`.
  - **Limits**, all in the spec ("Limits"): Unity gets the frame's sprite with the outline's
    shape and the layers on top uncut (the export has never cut a frame's content); Corner radius
    in the panel does nothing for a shaped frame (each point has its radius, in Edit shape; the
    panel says so and the canvas shows no radius handles); Edit shape is refused on an instance;
    the helper shows in the Layers panel while editing; .fig export writes the rectangle.
- G18.11 (2026-11-27): a painting's resolution. The owner, after painting inside small shapes:
  "o pixel fica com qualidade muito baixa dependendo da forma, permita que eu ajuste isso". A
  painting made inside a layer got as many pixels as the layer has page units, so a 120 × 40
  button got 120 × 40 pixels.
  - **What he does**: a tag over the Pixel / Vector switch says "Resolution 2×  240 × 80 px". A
    click opens 1×, 2×, 4×, 8× and a number of his own; the same choice is in the Design panel's
    Painting section, under Scale. The painting stays where it is and as large as it is on the
    page; the paint that is there is drawn once more on the new pixels; Ctrl+Z takes it back. A
    step that would pass 4096 pixels a side is greyed, with the reason in its tip and in the panel.
  - **A new painting starts sharp**: inside a layer or dragged out on the page it gets enough
    pixels for the zoom he paints at, at least 2 a page unit (see Decisions). With no painting
    yet, the same tag sets what new paintings get (Auto, or a fixed resolution; remembered).
  - **The brush's Size is its width on the page**, so a 12 brush is as wide on a 4× painting as
    on a 1× one (see Decisions). The feather radius follows.
  - **Downstream**: resolution is the other way round of the scale a painting has had since
    G18.1, which the renderer, the exports and the browser build already draw by. No file format
    change.
  - **Found and fixed, Unity**: a painting went to Unity with no sprite at all (a painting has no
    fill, and the export only made a sprite of a layer with a fill, a stroke or an effect; so
    since G18.1). It now gets one, and when the painting is finer than the export's scale the
    sprite has every pixel of it (a 100 × 32 button painted at 4× goes as 400 × 128; the layout
    stays in page units and Unity stretches the sprite over the rect). A 9-sliced painting still
    goes at the export's scale (its border is counted in those pixels).
  - `paint.resolution {id?, density}`; `paint.inside {density?}`. The resampler is
    `crates/paint/src/resample.rs`; the command and the default `cmd/paint_resolution.rs`; the
    tag, the panel and the Design row `crates/ui-egui/src/game/paint/resolution.rs`.
  - **Checked** in the release app on a scratch document (own APPDATA, minimised): two 100 × 32
    round buttons painted with the same marks at 1× and at 4×, side by side at 800 % (the 1× one
    blocky, the 4× one sharp, the 3 and 5 brushes as wide on both); by itself a painting inside
    the button got 200 × 64 at 100 % zoom and 800 × 256 at 800 %; the tag and its panel with a
    painting open and with none (Auto); the 1× painting made 4× (smooth, same place) and one undo
    back; 8× on a 600 wide painting refused with the reason; on the 4× painting a fill, a
    marquee, the piece in hand moved and placed, a stroke clipped by the round corner, a wider
    box (480 × 128, same resolution); PNG at 1×, 2×, 4× (400 × 128, sharp), SVG and PDF; Unity
    (sprites 100 × 32 and 400 × 128, which is how the missing sprite was found); save, reopen,
    paint again. Not checked again: the browser build's read-only view (same renderer; the wasm
    gate builds it).
- G18.10 (2026-11-27): drawing in vector inside a shape. The owner found it after installing
  G18.9: "nao funciona desenhar em vetor dentro de uma forma?". His P3 asked for drawing inside
  shapes with the mask applied "in vector or pixel", and G18.6 built the Pixel half only (the
  pencil's line went into the frame under its first point, or the page, whatever was selected).
  A gap in the delivery, closed here.
  - **What he does**: selects a rectangle, an ellipse, a text, a picture, a frame or a group and
    chooses Vector. A tag over the Pixel / Vector switch says "Inside (name)"; every line is born
    inside that layer and shows only where it does, while it is drawn and after. The layer
    stays selected, so the next lines go inside it too, until he selects something else (which
    becomes the layer drawn in), clicks the tag's ✕, or puts the pencil down.
  - **The lines are ordinary vector layers** (stroke, points, width profile), right above the
    shape, marked in the Layers panel with the arrow a clipped painting has. They go with the
    shape when it moves (G18.9's rule), are kept in the file, and show clipped in PNG, SVG,
    PDF, Prototype, Play and Unity's sprites. An exported picture of the shape with its lines
    is as large as the shape (the hidden ends of the lines take no room). In a frame or a group the line is its top layer
    (a frame clips, a group does not), as `paint.inside` does for a painting.
  - **Pixel and Vector share the layer.** Found while checking: going from Vector to Pixel with
    a shape selected did *not* paint inside it (Pixel started a new painting on the page).
    Both ways keep the shape now.
  - **Checked**: engine tests (`paint_layer_tests::inside`, 12), app tests (`game::paint`,
    the tag, the clipped stroke in hand, the selection rules, Pixel ↔ Vector), the release app
    on a scratch document (a rectangle and an ellipse drawn in, the stroke in hand, moving the
    shape, save and reopen, PNG / SVG / PDF, a Unity screen, Pixel ↔ Vector by the switch), and
    the browser build opened in a browser pane (lines drawn inside both shapes, no console
    error). The room an export takes was changed after the release-app pass and is covered by
    its engine test only. See "Decisions" for the mechanism and why,
    and the spec ("Drawing in vector inside a shape") for the limits.
  - **Fixed after (found by the orchestrator's check)**: `paint.pencil {inside: X}` given while
    another layer Y was selected and the pencil was down answered X, but as the pencil was taken
    up the app took the selection (Y) for the layer to draw inside. Now the layer the command
    named holds as the pencil is taken up, until the selection changes or the pencil is put
    down; a selection made between the command and taking the pencil up still wins. The command's
    doc says so. `game/paint/vector.rs` `aim` (ours); two app tests in `vector_tests.rs`.
- G18.9 (2026-11-27): the full pass of Paint, its fixes, and the guide
  [`painting.md`](painting.md) (pt-BR summary first). **G18 is complete.**
  - **The pass**: every Paint tool, chip, panel, shortcut and command run in the release app on
    a scratch document (separate settings folder, window kept minimised), against the spec's
    P1 to P6 and each G18.0 to G18.8 line of the plan. Covered: settings kept between runs;
    undo and redo for every tool and across leaving and re-entering a painting; Esc and Enter
    at every stage; Paint · Pixel · Design changed under a stroke and under a floating piece;
    save, close, reopen; a 4096 × 4096 painting; resize by handles; painting inside a shape,
    then moving and resizing the shape; clipped layers and alpha lock; the selection with each
    tool; the floating piece and undo; import of `.brush`, `.brushset`, `.abr` and of a file
    that is none; SVG, PDF and PNG export; strokes drawn before the renderer is ready; the
    browser build (built, and opened in a browser pane: paintings show, painting is refused
    with its sentence, no console error).
  - **Found and fixed** (each with its tests):
    - The bar was cut off under the Design panel on any canvas narrower than 868 points (a
      1280-point window, or the interface scaled up). It is now two rows there: tools, colour
      and Done below, the tool's options above. The new-painting bar drops its hint line first,
      and the Pixel / Vector switch moves left to keep the chip at its right on the canvas.
    - A chip's tooltip opened over the bar's buttons under it; it opens over the chip now.
      The bar had two dividers side by side before Done, and Done ran into the bar's padding.
    - **A shape painted inside (P3) left its painting behind when moved.** The painting now
      goes with its shape when the shape is moved (drag, arrows, X and Y), turned, flipped, put
      in a frame or grouped. While the shape is selected, a press on its painting drags the two.
    - Undo did nothing useful for strokes drawn in the app's first seconds (they wait for the
      renderer and are not yet document steps: Ctrl+Z undid the step *before* them). Ctrl+Z now
      takes the last waiting stroke back and Ctrl+Shift+Z / Ctrl+Y brings it back; undo and
      redo run from a menu or a command wait for the renderer first, as a save does.
    - A save or an export with a piece in hand (Move) wrote the paint where it was lifted,
      not where it had been carried (it landed only when strokes still waited for the
      renderer). They place it first now, as one undo step.
  - **Checked and found right**: every setting meant to be kept is kept between runs (each
    tool's brush, size and opacity, Recent, the pressure curve, smoothing, the pencil's size,
    opacity, Taper ends and Close shapes); the pencil's default size is 2; one undo step a
    tool; the same pixels after save and reopen; tooltips name their shortcuts; both themes
    read well (colours are the theme's tokens); Paint's strings are plain English literals, as
    the rest of the game interface (nothing to move to translations).
  - **Measured on 4096 × 4096** (RTX 4070, release): strokes fluid; fill about 0.9 s; automatic
    selection about 1.4 s; placing a moved piece about 1.5 s; undo 0.3 to 0.7 s. A save made
    while strokes still waited for the renderer waited 7.6 s and kept them all.
  - **Does not match what was written, said plainly**: the plan's G18.4 line and the owner's
    P4 said "pressure and tilt"; tilt is not read (the windowing library gives none, and his
    One by Wacom has none). The plan's line now says so.
  - **Limits and what is left out are in one list**: the spec, "Limits and what is left out".
  - **Only the owner can check** (his One by Wacom, his brush files): pressure arriving with
    Windows Ink on, the readout's words with it off, the feel of the pressure curve and of
    Smooth and String under a real pen, the vector pencil's width by pressure, his own
    `.brush` / `.brushset` / `.abr` files, and the bar on his own window sizes.
- G18.8 (2026-11-27): the vector pencil made good. The owner had not said what was bad, so it was
  looked at first in the release app and written down (the list is in the spec, "The vector
  pencil"): every sample became a point joined by straight lines, the line was always 2 wide in
  black or white, a pen's pressure showed only after the pen was lifted, a shape drawn back to
  its start stayed open.
  - **The line follows the hand and comes out as few points.** The samples are fitted with
    curves (our own code, `figcraft_paint::fit`): as few as stay within 1.5 screen pixels of
    what was drawn, at every zoom. Corners stay corners with straight sides; a shaky straight
    line is one straight line; a curve drawn fast is round between its few samples.
  - **Nothing jumps on release**: the stroke in hand is drawn from the same fit, in the line's
    own width and colour, so what shows while drawing is what stays.
  - **Pen pressure shapes the width**, thin to thick along the line, seen while drawing. It is
    the layer's own width profile (upstream's `widthProfile`): still one editable path, kept
    by save and reopen, drawn by the SVG, PDF and PNG exports and in the Unity export's sprite.
    The pressure goes through Paint's pressure curve.
  - **Size, colour and opacity** in a chip beside the Pixel / Vector switch, with two switches:
    **Taper ends** (a line drawn with a mouse thins out towards its ends) and **Close shapes**
    (a stroke that ends where it began becomes a closed shape; a ring shows round the start
    while letting go would close it). Command: `paint.pencil`.
  - **Smoothing** Off / Smooth / String is the same control as the brushes' (G18.5).
  - What is left is an ordinary vector layer (stroke, no fill, round caps) that the Design
    panel edits, points included. One undo step.
  - **The same strokes before and after** (release app, 100% zoom, smoothing Off; samples →
    points before → points now):

    | Stroke | Samples | Before | Now |
    |---|---|---|---|
    | S curve drawn slowly, shaky | 169 | 170 | 4 |
    | The same curve drawn fast | 14 | 14 (a polygon) | 4 (round) |
    | Zigzag | 155 | 54 | 6 |
    | Square, back to its start | 146 | 80, open | 4, closed |
    | Straight line, trembling | 122 | 122 | 2 |
    | Signature | 282 | 284 | 11 |
    | Five short ticks | 27 | 6, 9, 9, 2, 11 | 2 each |
    | Small regular wave | 201 | 252 | 62 (kept: it is bigger than the tolerance) |
    | Circle, ending near its start | 144 | 144, open | 3, closed |
    | Arc with a pen, light-heavy-light | 110 | 116 | 3, and 13 width points |

    With **Smooth**: 4, 4, 7, 5 (closed), 2, 11, 2 each, 2 (the wave is smoothed away), 3
    (closed), 3. With **String** (40 px): 3, 3, 6, 5, 2, 7; as in Pixel, the line stops a
    string's length behind the pointer (so a shape does not close) and a tick shorter than the
    string draws nothing.
  - Code: `crates/paint/src/fit.rs` (the fit: 15 tests), engine `cmd/paint_pencil.rs`
    (`paint.pencil`, the stroke made from the fit, the width profile, closing: 10 tests, and
    upstream's own pencil tests pass unedited), app `game/paint/vector.rs` (chip, stroke in
    hand: 4 UI tests).
  - **Checked in the app** (release, scratch document, own settings folder; pointer strokes
    and pen strokes through the control channel's `{touch}` event): the ten strokes above with
    Off, Smooth and String; a pen stroke 14 wide in blue at 80% (134 samples → 3 points and 13
    width points) looked at in hand and once lifted (the same), a signature with wavering
    pressure (282 → 12 points, 47 width points), a tapered mouse line, a closed circle, a pen
    stroke inside a frame; all five the same after save, restart and reopen; SVG, PDF and PNG
    of the pen stroke; the Unity export of the frame.
  - **Found, not fixed** (see "Next"): the Unity export crops every sprite to its layer's box,
    so a wide stroke loses half its width at the box's edges. This is the export's way with any
    stroked line (a Pen line too), not new with the pencil.
  - Only the owner can check: how it feels with his One by Wacom (the tip under the pen, the
    width against how hard he presses), since the pen strokes here were sent by the control
    channel, not by a pen.
- G18.7 (2026-11-26): Selection. A painting can be selected in part, and everything then works
  on that part only:
  - **Four selection tools** in Paint mode, sharing one button of the pill: rectangle (M),
    ellipse (M again or Shift+M), freehand (Q), automatic by colour with a tolerance (W). Shift
    adds, Alt takes away, both keep what the two share; the pill shows the same four choices as
    buttons, lit while a key is held. A moving outline ("marching ants") shows what is selected.
  - **Select all, deselect, invert, feather** in a chip beside the Pixel / Vector switch, with
    Ctrl+A, Ctrl+D and Shift+Ctrl+I; each shortcut is in its tooltip.
  - **Brush, eraser, smudge and fill change only what is selected**, live as the stroke is drawn
    (the mask goes to ProCraft's shaders), by command too (`paint.stroke`, `paint.fill`).
  - **Move (V)**: what is selected floats with handles: drag to move, corners and sides to
    scale, the knob to turn, buttons to flip and to turn a quarter; Enter lands it as one undo
    step, Esc or Ctrl+Z put it back. Nothing is resampled until it lands (see Decisions for the
    resampling).
  - **Cut, copy, paste, delete**: through Graybox's own clipboard path, as the sprite's. A
    selection copied in a painting pastes into another painting, into a sprite and into Design
    as a picture; a picture another program copied floats in the middle of the painting.
  - The selection is the layer's own: saved with the file, one undo step for each change.
  - Code: `crates/paint/src/select.rs` (`Mask`: shapes, flood, combine, invert, feather,
    outline, confine) and `place.rs` (`Matrix`, `lift`, `placed`, `moved`, `lay`), both pure and
    built for wasm; engine `cmd/paint_select.rs` (`paint.select`, `paint.clear`,
    `paint.transform`, `paint.paste`; `paint.stroke`, `paint.fill` and `paint.get` know the
    selection); `crates/paint-gpu` `Surface::select`; app `game/paint/select.rs` (tools, chip,
    outline, clipboard) and `float.rs` (the floating piece). Tests: 21 of the masks and the
    placing, 10 of the commands, 15 UI tests (`select_tests.rs`; the clipboard is a stand-in,
    none touches the real one).
  - **Checked in the app** (release, scratch file, own settings folder; no copy, cut or paste
    there, so the owner's clipboard was never touched): each tool and each way of joining, the
    keys, the four painting tools inside a feathered selection, the piece moved, scaled, turned,
    landed (one step each) and put back with Esc, Delete, and the selection still there after a
    save and a restart. **Numbers on a 2048×2048 painting**: the outline of an ellipse 1750 px
    wide (4100 corners) is drawn in 0.12 ms a frame (95%: 0.14), a wobbly freehand one (9068
    corners) in 0.20 ms (95%: 0.24, longest 0.27); a floating piece of 1436×1496 up to the whole
    2048×2048 is carried, scaled and turned at a frame every 5.0 ms (95%: 5.1 to 10.1, longest
    10.4: the pace the test sent the pointer at, the app never fell behind). Once each: a new
    selection read, outlined and given to the board 14 to 21 ms; the piece lifted 39 to 63 ms;
    landing 87 to 98 ms after a move (pixels copied), 137 ms turned, 178 ms scaled (resampled,
    stored and encoded); the automatic selection 60 ms.
  - Only the owner can check: the pen's feel with the selection tools and the handles, and copy
    and paste to and from other programs through the real Windows clipboard.
- G18.6 leftovers (2026-11-26), asked by the orchestrator before G18.7 (alpha lock and Clip in
  the panel, the click, and the open painting's look: three commits):
  - **An open painting shows with its own blend mode and opacity**, as the page will show it once
    it is left (it showed as Normal). All 17 modes; the opacity as before, and now exact with
    clipped layers too. Its own effects still wait until it is left (see Decisions).
  - **The layers clipped to the open painting stay in sight** and follow its strokes: where a
    stroke paints, the clipped layer shows at once; where the eraser clears, it goes (they were
    hidden while the painting was open).
    Both come from one thing, the open layer's picture being *dressed* on its way to the screen
    (`game/paint/dress.rs`, new: `Dress::apply`, `riders_alone`, `mix`; `inplace.rs` `pictures`,
    `own_blend`, `ready`; `draw.rs` `show`): each pixel takes its opacity, the colour its blend
    mode makes of it and of the page behind it, and the clipped layers over that. The page behind
    and the clipped layers are pictures made with the ones around the open layer (two more
    renders when there are clipped layers), so a stroke frame only works on the pixels it
    changed. 7 new tests (4 of the arithmetic, 3 comparing the screen with the real page for
    six blend modes and opacities, alone and with a clipped layer, and after a new stroke).
    **Checked in the app** (release): a painting that multiplies at 80% over a square and a disc,
    with a painting clipped to it, looks the same open as in Design, and the same after a stroke
    and after leaving. Cost: a 640×400 painting is dressed in 1.3 to 2.4 ms when opened and stroke
    frames take 0.71 ms (95%: 1.17); a 2048×2048 one is read and dressed in 30 ms (9.4 + 20.1)
    each time the pictures around it are made (opening it, a view change that settled, a change
    to the document around it: not its own strokes) and its stroke frames take 1.98 ms (95%:
    4.03). A plain painting (Normal, nothing clipped to it) costs what it did.
  - **Alpha lock and Clip are in the Design panel's Painting section**, beside Scale: the same
    two buttons the pill has while painting, there with the painting only selected (they run
    `paint.lock` and `paint.clip`, one undo step each, and don't open the painting).
    `game/paint/layers.rs` (`in_panel`, `pair`), `game/paint/panel.rs` (`section`), 1 new test.
  - **A click on the hidden part of a clipped layer is not for it.** In Design, a click where a
    layer clipped to the one below it doesn't show reaches what is behind (or nothing), and
    "Select layer" in the context menu doesn't list it there; with the layer below hidden, the
    clipped one takes no click at all. The layer below counts by its shape, as a mask does (a
    painting or a picture with clear parts counts all over its box).
    `crates/doc/src/paint_tiles.rs` (`clipped_out`), 1 new engine test.
- G18 warm-up (2026-11-26), asked by the orchestrator after the G18.5 follow-up's check: the
  brush renderer's start no longer gets in the way of the first strokes.
  - **The renderer starts with the app**, in the background, as the second frame begins (the
    first is on screen no later than before; nothing waits for it). It used to start when a file
    with a painting was open or Paint mode was entered. One that can't start says so only once
    Paint mode is entered (the notice there was before).
  - **A painting never looks empty while strokes wait.** Strokes drawn before the renderer is
    ready showed as plain lines only while their painting was open; now they show in Design too
    (and while another painting is open) until they are painted.
  - **A save, an export or closing the file waits for them** (`paint::before_run`: the command
    is held until the renderer is ready, 30 s at the longest, and the strokes are painted first,
    so the file written has them).
  - **A stroke waits for its own file.** Strokes waiting when another file's tab is brought
    forward used to be painted on that file's layer of the same number; now each is kept with
    its file and painted when that file is the one open.
  - **Where the start's seconds go** (release build, RTX 4070, Direct3D 12): the GPUs listed in
    4 ms, the device made in 86 ms, **the pipelines in 9469 ms**, the brushes' shapes and grains
    in 270 ms, the first stroke about 50 ms: 9.9 s in all, 96% of it Direct3D 12's old shader
    compiler (FXC) compiling ProCraft's shaders. wgpu 30 has no pipeline cache on Direct3D 12
    (`create_pipeline_cache` there does nothing; the feature is Vulkan's only), so nothing is
    kept on disk. See Decisions for the two ways to make the start itself shorter, both left.
  - `game/paint/mod.rs` (`warm_up`, `Waiting`, `hold`, `waits`, `before_run`),
    `game/paint/draw.rs` (`waiting_elsewhere`), `game/paint/board.rs` (`Studio::wait`), 5 new
    tests in Paint mode's.
  - **Checked in the app** (release build, scratch file, scratch `APPDATA`): nobody asking, the renderer was ready 9.7 to 10.3 s after the app started (before: that long after the first Paint); two strokes drawn 1 s after the start showed as their lines in Paint mode and still after it was left at 1.5 s; a save asked at 2 s waited 6.2 s and the file, opened again, has both strokes; Paint mode entered later painted a stroke at once, with no notice. Not measured: the time to the app's first frame (the start runs on a thread of its own).
- G18.5 follow-up (2026-11-26): two things G18.5 left.
  - **J changes how strokes are steadied**: off, smooth, string, and round again, on a painting
    and with the vector pencil. The chip's tip says so. It runs `paint.steady`, so each way keeps
    its own number and the choice is kept as the chip's is.
  - **A smoothed stroke ends leaning towards the way the pointer went.** Let go in a turn, it
    used to cut straight across to the pointer; now the brush reaches it in steps that lean from
    the straight way towards where the brush would be with less and less smoothing, so the
    stroke ends round the turn, with no corner where the ending starts. The steps take as long
    as the brush was behind (the brush engine sees the brush go on at the speed it had). The same
    for the vector pencil (the canvas sends the steps as moves before the release).
    `crates/paint/src/steady.rs` (`Steadier::finish` now gives the steps, from the pointer's last
    256 moves), `game/paint/steady.rs` (`next_way`, `pencil_end`), 3 new tests in the steadier's
    and 3 in Paint mode's.
  - **Checked in the app** (release build, scratch file, scratch `APPDATA`): a sharp turn drawn
    fast at 100%, 60% and 35% smoothing and an arc, each ending at the pointer in one calm
    sweep; five ways of ending painted side by side to choose (see Decisions); J going round
    the chip's three ways; the sample brush that only names its images imported with its notice.
- G18.3 follow-up (2026-11-26): an imported brush whose file only names an image (one that came
  with the app that made the file) now draws with a **plain tip of ProCraft's own**: the round
  tip, or the soft round when the name says soft; no grain. Before, it drew with a picture shaped
  by measurements of the image named. The import's message says how many brushes that is.
  `crates/paint-gpu/src/library.rs` (`read_noting`, `without_named_images`), 5 new tests there
  and 1 in Paint mode's. See Decisions.
- G18.6 (2026-11-26): Layers. A painting is now a layer among the others:
  - **Alpha lock**: a button in Paint mode's pill (after the pen's), lit while on. The brush, the
    smudge and the fill then colour only what is painted on the layer; what is clear stays
    clear. The eraser still erases. It is the layer's own and is kept in the file.
  - **Clipping mask**, "Clip to the layer below": the button beside it. The painting shows only
    where the layer under it shows; that layer keeps its look; several clipped paintings stack
    on the same layer. The Layers panel marks a clipped layer with a small arrow.
  - **Painting inside a layer (P3)**: select a shape, a text, a frame, a group and choose
    Paint. A painting is made inside it at once, as large as its box: on top inside a frame or a
    group (a frame clips it by its Clip content, corners and all; a group never masks), right
    above a shape and clipped to it. Selecting the same layer again opens the same painting. A
    painting made this way and left without a stroke is taken away again.
  - **In its place while it is painted**: the open painting no longer lies over everything. It
    shows clipped by its shape or frame, behind the layers in front of it (a half clear layer
    tints the paint as it will), under its frame's border, through its parents' opacity. What
    the screen shows while painting is what the page shows after.
  - **Layers panel**: a painting has the brush for its icon (it had the rectangle's).
  - **Blend mode and opacity** were the layer's own already (Design panel).
  - **Commands**: `paint.lock {id?, on?}`, `paint.clip {id?, on?}`, `paint.inside {id?}`; all
    three are in the Actions palette ("Alpha lock", "Clip to the layer below", "Paint inside
    the layer") and work on the selected layer.
  - **Measured** (release build, this machine, Direct3D 12): the pictures of the page around the
    open painting took 1.7 to 4.4 ms for a 360×260 box at 100% and 16.7 ms at 250% (900×650
    device pixels). They are made when the painting opens, when something around it changes and
    when the view comes to rest, never for a stroke. Strokes on a clipped painting: a frame
    every 5.0 to 5.2 ms (95%: 5.4 to 9.7), painting 0.5 to 2.2 ms a frame, stored in 1.5 to
    1.8 ms: as before.
  - **Checked in the app** (new file, scratch `APPDATA`): Paint with a disc selected (the
    painting appears above it in the Layers panel with the brush and the arrow, the clip button
    lit); two wide lines drawn from outside the disc's box corner to corner show only on the
    disc and under a half clear square in front, the same before and after leaving; a frame
    with round corners and a thick border (the paint stays inside the corners, under the
    border, the same open and left); alpha lock (a yellow line across the red ones coloured only
    them); the clip switched off and on while open; 250% (the disc's edge stays sharp over the
    paint); undo.
  - **Tests**: engine 4 new (lock, clip through the renderer and the vector exports, `paint.inside`); UI 7 new
    (the pill's buttons, Paint with a shape and with a frame selected, the open painting against
    the renderer's own picture of the stored page, the pictures not made again for strokes, the
    arithmetic); the brush engine 2 new (a locked stroke on the GPU, a locked fill).
  - **Only the owner can check**: alpha lock and a clipped painting with his pen (pressure goes
    the same way as before; nothing in this milestone touches the pen's input).
- G18.5 (2026-11-26): Stabilisation. A stroke can now be **steadied**, a painted one and the
  vector pencil's alike, in two ways:
  - **Smooth**: the brush runs after the pointer, so a shaky hand draws a calm line; the more
    smoothing, the further behind. It goes on towards the pointer while the hand rests and
    reaches it when the stroke ends.
  - **String**: the brush is pulled on a string of a set length and stays put while the string
    is slack, so the hand can turn on the spot before it pulls on. The stroke ends where the
    brush is. **The string is drawn on screen**, from the brush to the pointer (hanging while it
    is slack), with the brush's ring at the brush.
  - **Where it is set**: a chip beside the Pixel / Vector switch ("Smoothing: off", "Smooth 50%",
    "String 40 px"), in the same place on both sides of the switch. It opens a small panel: Off /
    Smooth / String, one slider (the amount, or the string's length) and a line that says what the
    way does. The panel stays open while the canvas is drawn on, so a setting is tried at once;
    Esc or its × closes it. Off until it is asked for; kept with the other Paint settings.
  - **Command**: `paint.steady {mode?: off | smooth | string, amount?: 0.01–1, length?: 2–200}`.
  - **Measured** (release build, this machine, Direct3D 12; a shaky line of 87 pointer positions
    drawn in about 0.6 s, off, smoothed and on a string): a frame every 5.0 ms each time (95%: 5.3
    to 5.5 ms); painting the new samples 1.3 to 2.5 ms a frame; the stroke stored in 1.6 to
    4.3 ms. The shake was drawn 14 pixels high with a brush of 5: the stroke's stored box was 28
    pixels high off, 15 smoothed at 50% and 22 on a string of 40.
  - **Checked in the app** (scratch file, scratch `APPDATA`): the same shaky line with the three
    ways, on a painting and with the vector pencil; the string slack and taut, with the ring at
    the brush; a smoothed brush reaching a resting pointer; the panel; the chip over Paint mode's
    pill and over the app's own with the pencil; the vector lines' sizes in the document (520
    wide off and smoothed, 460 on a string of 60: a string's length short); what the settings file
    keeps.
  - **Only the owner can check**: the feel under his hand and pen, and which amount he wants to
    start from.
  - **Known limits**: a smoothed stroke's last step to the pointer, when the button is let go,
    is a straight one (seen only when the hand is far ahead: heavy smoothing, a fast stroke); the
    pressure is not smoothed; no key for it; the vector eraser is not steadied. In the browser
    build only the vector pencil has it (paintings are read-only there).
- G18.4 (2026-11-26): Pen. A tablet's pen now paints with its **pressure**: the brush answers to
  it as each brush is made to (a pen's line swells and thins, an airbrush gets denser). The mouse
  paints as before, at the brush's full size.
  - **The readout**: a pen button in the pill (after the tool's options) opens a small panel that
    says plainly what is arriving: **"Receiving pressure  62%"** with a bar while the pen is down,
    **"Pressure is arriving"** with the range of the last press ("5% to 100%") after it,
    **"The last press had no pressure"** when a press came in as a mouse (with what to do: turn on
    "Use Windows Ink" in Wacom Tablet Properties) or as a touch without pressure, and
    **"Waiting for the pen"** before any press. It counts every press in the window and stays open
    while the canvas is painted on, so the pressure can be watched during a stroke. The button's
    light turns green once pressure has arrived (it is never a warning for someone with a mouse).
  - **The pressure curve** (in the same panel): one handle dragged up for a lighter hand (a light
    press already paints strongly) or down for a heavier one; Reset, or a double click, gives the
    tablet's own pressure back. It is the app's, for every brush, before the brush's own answer to
    pressure, and is kept with the other Paint settings.
  - **Command**: `paint.pen {curve}` (0.25 to 4; 1 is the tablet's own).
  - **Measured** (release build, this machine, Direct3D 12, pen strokes of 61 to 121 samples): a
    frame every 5.0 ms (95%: 5.7 ms); painting the new samples 0.5 to 2.4 ms a frame; the stroke
    stored in 1.4 to 6 ms.
  - **Checked in the app** (scratch file, scratch `APPDATA`): strokes whose pressure rises, falls
    and pulses, sent as a pen's touches through the control channel (the line swells and pinches
    with it); the readout in each of its states; the curve dragged, set by command, kept, and
    back after a restart. And **Windows's own pen path**, with a synthetic pen made by the system
    (`CreateSyntheticPointerDevice`: the pointer messages a tablet with Windows Ink sends): the
    app heard its hover, its landing at 5%, every pressure up to 100% and its lift, painted the
    stroke where it was drawn and said "Pressure is arriving, 5% to 100%". Two strokes of two; a
    first try, made the moment the synthetic pen was created, brought nothing to the app (most
    likely the system's device was not ready; the same stroke sent again arrived whole).
  - **Only the owner can check**: his One by Wacom itself. Whether its driver has Windows Ink on
    (the readout says so at the first press), the range his hand reaches, and the feel.
  - **Known limits**: with Windows Ink turned off in the tablet's driver the pen is a mouse to
    the app, without pressure (see Decisions); no tilt is read (his tablet has none); the curve
    has one handle; the vector pencil does not use the curve yet (G18.8).
- G18.3 (2026-11-26): Brushes. The pill has a **brush button** (the brush of the tool in hand, by
  name) that opens the **brush list** over it: the sets in a column, each brush as a row with its
  name and a stroke painted with it, a search over every set, and **Recent** (the eight brushes
  painted with last).
  - **What ships**: ProCraft's own library, **204 brushes in 21 sets** (Sketching, Inking, Drawing,
    Painting, Watercolour, Calligraphy, Airbrushing, Spray Paint, Charcoals, Textures, Abstract,
    Elements, Vintage, Luminance, Industrial, Organic, Nature, Effects, Touchups, Retro, Pixel),
    defined in code in `procraft-engine`, their shapes and grains drawn in code. No brush file or
    image is in this repository. See Decisions for why ProCraft's larger "stock" library is not in.
  - **The list**: a click on a brush gives it to the tool in hand and the list stays; a double
    click, or Enter in the search, takes the brush and closes it; Esc or a press anywhere else
    closes it (the press goes on to the canvas, so painting starts at once). It opens on the set
    of the brush in hand. Brush, eraser and smudge **each remember their own brush**.
  - **Previews** are painted by the real brush engine on a thread of its own, only for the rows
    in view, and kept for the session: the list never waits for one.
  - **Import**: `Import…` in the list (or `paint.brush.import`) takes Procreate's `.brush` and
    `.brushset` and Photoshop's `.abr`. Each file becomes a set of its own under "Imported", with a
    small × to take it out again. The app keeps **a copy of the file as it was** in the `Brushes`
    folder beside its preferences (`%APPDATA%\FigCraft\Brushes` on Windows) and reads that folder
    in the background at each start: imported brushes are the person's data, never in the app or
    the repository, and an update of the app leaves them alone.
  - **Kept between sessions**: each tool's brush, size and opacity and the Recent list, in the
    app's preferences.
  - **The pill no longer changes** with the tool: the colour, the options' room and Done are in
    the same place for all five tools (the fill shows its tolerance there, the eyedropper a hint).
    The smudge's icon was redrawn as large and as heavy as the other four.
  - **Commands**: `paint.brushes {search?}` lists the library; `paint.brush.import {path?}` and
    `paint.brush.remove {file}` ask the app.
  - **Measured** (release build, this machine, Direct3D 12): the list opens in 0.8 to 2.7 ms (23
    sets); the previews in view are all there 30 to 120 ms later, the first time; 5 imported
    brushes of 2 files are read at start in 5 ms, off the interface's thread.
  - **Checked in the app** (scratch file, scratch `APPDATA`): the pill and the icons; the list,
    several sets, the search and Enter; a stroke with the brush picked; three files of this
    repository's own making imported (`.brushset`, `.abr`, `.brush`) and a stroke with an
    imported tip; a file that is no brush file refused with a sentence; the app closed and opened
    again (the imports and the last brush are back); a set removed (gone from the list and the
    folder).
  - **Not checked**: a real file from Procreate or Photoshop (none may be in the repository, and
    the tests make their own); the owner importing one of his is the real test. ProCraft's own
    tests cover Photoshop's newer `.abr` form (version 6 and on); ours make the older one.
  - **Known limits**: a dual brush paints with its first part; a brush file can't be dragged
    onto the window yet; the list has no arrow keys; every imported file is held in memory whole
    (a very large set costs its size at each start); the `paint.stroke` command of the command
    line tool knows the app's own brushes only.
- G18.2 (2026-11-26): Paint mode. The toolbar's mode switcher reads **Paint · Pixel · Design**
  (Draw is gone); Paint is brushes on a paint layer, with a small **Pixel / Vector** switch over
  the pill that goes to the vector pencil and back. The pill has five tools, the colour, and the
  numbers of the tool in hand.
  - **The stroke's tip is under the pointer.** G18.1's stroke trailed the pointer by about two
    samples and caught up at pen up. The cause was **the engine holding back the last points**
    (ProCraft's path smoothing waits for the next sample before it lays the last stretch), not a
    frame of read-back. ProCraft's own answer is ported: a live tip drawn up to the pointer each
    frame and taken back when the next sample comes (`add_kept`, `tip_now`, `set_tip`), and the
    pen-up lays only what it changes (`finish_changed` / `end_with`) instead of the whole stroke
    again. A delay is now only what stabilisation (G18.5) will add when it is turned on.
  - **Tools**: Brush (B), Eraser (E), Smudge (S), Fill (G), Eyedropper (I), by key or in the pill.
    Brush, eraser and smudge each keep their own brush, size and opacity (the smudge's opacity
    reads "Strength"); `[` `]` size, 1 to 9 and 0 opacity in tenths. Alt held with any tool is
    the eyedropper. The eyedropper takes the colour the page shows under it and shows it in a ring
    beside the pointer. The fill pours the colour over the joined area of like colour, with a
    Tolerance field (10% first); poured where the layer is clear it runs under the edge of the
    paint around it, so no pale rim is left. A fill is one undo step, like a stroke.
  - **Colour**: the pill's swatch opens Graybox's own picker (slot `PAINT` of
    `game/pixel/colors.rs`); the colour is opaque (opacity is the tool's).
  - **The switch**: Pixel / Vector floats over Paint mode's pill, and over the app's own toolbar
    while the vector pencil or its eraser is in hand. Paint remembers which of the two it was for
    the session. With nothing selected Paint gives the New painting pill; with a painting selected
    it opens it.
  - **Design panel**: a selected paint layer is called **Painting** (several: Paintings; with
    other layers: Mixed), and Corner radius is not offered for it, in the panel or as handles on
    the canvas.
  - **Engine**: `paint.stroke` takes `tool` (paint, erase, smudge); new `paint.fill {id, x, y,
    color?, tolerance?}` through the rasterizer (one undo step); `paint.brush` takes `tool` and
    `tolerance`. The fill itself is ProCraft's (`procraft_engine::fill`), in
    `crates/paint-gpu/src/fill.rs` (desktop only, as it uses threads).
  - **Icons**: a brush and a smudge blot, drawn in code from primitives (`icons/draw.rs`
    `draw_painting`), original.
  - **Measured** (RTX 4070, Direct3D 12, release build, a 2048×2048 layer shown whole at 36%,
    through the control channel): with the live tip, "Soft Pencil" 60 px: a short stroke 0.72 ms a
    frame (95%: 1.20, longest 1.53); two strokes of 901 samples across the layer 1.86 ms (95%:
    2.39, longest 8.95) and 0.56 ms (95%: 0.76, longest 1.05) a frame; a frame every 5.0 to 5.1 ms
    while dragging; stored at pen up in 38 to 47 ms for a box of nearly the whole layer. Smudge
    90 px: 0.59 ms a frame (95%: 2.55). Fill: a 400×488 box in 31.9 ms + 5.0 ms to store; the
    whole 2048×2048 layer in 90.0 ms + 63.2 ms to store. The renderer was ready 10.3 s after the
    start, in the background.
  - Tests: `paint_layer_tests` 25 (engine: the fill through the rasterizer and its undo, junk
    refused, `tool` on the stroke and the brush), `figcraft-paint-gpu` 5 + 11 on the real GPU
    (+ 2 ignored timing tests: the tip, a smudge, a fill inside a ring with no pale rim),
    `game::paint::tests` 25 (keys and pill pick the five tools; each stroking tool's own size and
    opacity; the smudge reaching the renderer; a fill clicked, undone, and one waiting for the
    renderer; the eyedropper and Alt; the colour set in the picker; the switcher's Paint, the
    switch to the pencil and back; when the switch shows; the Design panel's name and no corner
    radius), upstream's `pen_mode_tests` changed for Paint; a
    painting has no radius handles (engine).
  - **In the app** (release build, its own `APPDATA`, a scratch file, the window off screen): the
    pill with the five tools, the swatch, Size, Opacity and the switch; a stroke photographed with
    the button still down ending under the brush circle; G picked Fill (Tolerance 10%); a fill
    inside a ring and one outside it, undone and redone; the smudge picked in the pill smeared the
    paint; I and a click on red made the swatch red; the swatch opened the picker.
    From a new file with nothing selected, Paint in the mode switcher gave the New painting pill
    with the switch over it; Vector gave the app's toolbar with the pencil lit and the switch
    still over it; Pixel came back to the New painting pill; Create made a 2048×2048 painting;
    after Esc the Design panel read "Painting" with Opacity alone, and the canvas showed no
    radius handles.
  - Not checked: a real pen and how the stroke feels in the hand (only Adriel can say); the
    browser build in a browser (it compiles; Paint mode there shows paintings read-only).
  - Known limits: the pill's width follows the tool in hand, as Pixel mode's does, so the swatch
    moves when the tool changes; the eyedropper reads the page as shown (what is under or over the
    painting counts); a corner radius given to a paint layer by command still clips it.
- G18.1 (2026-11-26): the paint layer can be made and painted on with the pointer. A painting is
  made with a size (2048×2048 offered first), opened by a double-click or the Design panel's Paint
  button, drawn on with a brush or the eraser, the stroke showing under the pointer while it is
  drawn, and left with Esc, Enter or Done. Each stroke is one undo step. The Paint mode of G18.2
  (the mode switch, the other tools, the colour picker, the brush list) is not here yet: the brush
  and the colour are set by the `paint.brush` command, the pill has brush, eraser and size.
  - **The layer** (`crates/paint`): its tiles are cut from an endless sheet (`ox`, `oy`), and a
    pixel takes `scale` page units. Resizing the layer by its handles, its W/H fields or a command
    **adds or crops canvas** on the side that moved and never stretches the painting (it rides on
    the resize's undo step); `paint.canvas` does it by numbers with an anchor; `paint.scale` (the
    Scale field) makes the whole painting bigger or smaller and keeps every pixel.
  - **Carried along**: SVG and PDF export (the layer as one picture), copy and paste between files,
    library publishing, the unused-image sweep (`crates/doc/src/paint_tiles.rs`,
    `figcraft_doc::node_images`). Tile pictures are stored through `figcraft_format::add_image`
    (content-hash keys), so a live session takes a stroke and its undo (tested with
    `figcraft_collab::diff` and a strict `Replica`).
  - **Paint mode** (`crates/ui-egui/src/game/paint/`): double-click on the selected paint layer, or
    Paint in the Design panel's Painting section, or `paint.mode`; with no painting selected,
    `paint.mode` offers a new one (click for the chosen size, drag for a size, presets 1024, 2048,
    1080p, 4K; one larger than the view is fitted in it). A pill has Brush (B), Eraser (E), Size
    (`[` `]`), the size in pixels and Done. The brush cursor is a circle of the brush's size. Esc
    under a stroke drops the stroke. Undo and redo work inside the mode. Selecting something else,
    another tab or file, or Pixel mode ends it. Instances and read-only files don't open.
  - **Live route**: the open layer is one egui texture drawn by Paint mode; each frame the
    pointer's events are painted on the GPU surface, the box that changed is read back and only
    that part of the texture replaced. The canvas's own picture leaves the open layer out
    (`paint::view`); the swap in and out waits for the canvas, so nothing flickers.
  - **Warm-up**: the brush renderer starts on a background thread when the open file has a paint
    layer or the mode is entered. Strokes drawn before it is ready show as plain lines with the
    notice "Preparing the brushes… you can draw already: the strokes are painted in a moment" and
    are painted in order, each one undo step, when it is (also after leaving the mode). A renderer
    that can't start says why and ends the mode.
  - **The first ink** is the one that shows on what is behind the painting (light on a dark page,
    dark on a light one), until a colour is chosen.
  - **Measured** (RTX 4070, Direct3D 12, **release build**, a 2048×2048 layer shown whole at 36%,
    "Soft Pencil" 60 px, three strokes of 360 to 480 samples across the whole layer, through the
    control channel): a frame every 5.0 ms while dragging (95%: 5.9 to 6.1 ms, longest 6.9 to
    10.7 ms); painting, reading back and showing the new part **0.6 to 1.3 ms a frame** (95%: 1.3
    to 3.1, longest 5.4 ms), in the frame that got the pointer's event. Pen up: the stroke's end 0.4 to 3 ms, and
    storing it 5 ms for a 370×278 box, 31 to 49 ms for a stroke across the whole layer (reading
    it back 4 to 8 ms, the command's text 5 to 9 ms, the document 21 to 28 ms): once, after the
    stroke is on screen, and no pointer event is dropped meanwhile. Opening a painted 2048×2048
    layer: one frame of about 0.12 s.
    The renderer was ready 6 to 13 s after the file got its first paint layer, in the background.
  - Tests: `figcraft-paint` 20, `paint_layer_tests` 22 (engine), `figcraft-paint-gpu` 9 on the
    real GPU (+ 2 ignored timing tests), `game::paint::tests` 15 (the app with a plain-memory
    stand-in for the GPU: open and leave, a stroke shown while drawn and one undo step, undo and
    redo reaching the open board, strokes before the renderer is ready, a renderer that fails,
    Esc under a stroke, keys, a new painting, resizing while open, the canvas leaving the open
    layer out, other modes ending it, the brush command, the first ink, the browser
    stand-in), both junk sweeps.
  - **In the app** (dev and release builds, their own `APPDATA`, scratch files): the Painting
    section; double-click opens (pill, outline, brush circle); a stroke seen mid-drag and stored
    at pen up ("Put pixels on a paint layer" in the History); undo and redo inside the mode; Esc
    back to Design; the left handle dragged in 100 px cropped (x 200 → 300, the painting stayed
    put, one "Resize" step) and the bottom one out grew it; Scale 50% halved it on the page with
    the same pixels; saved, SVG exported. In the release build: the saved file and a recovery copy
    reopened with their paintings; the renderer warmed up by itself after the start; two strokes
    drawn 1.4 s after the start showed as plain lines under the notice and became brush strokes,
    two undo steps, when it was ready; `paint.mode` with nothing selected gave the New painting
    pill, 1080p and Create made a 1920×1080 painting, opened, and a stroke landed on it; the first
    ink was the light one on the dark page.
  - **The browser build** compiles (`cargo xtask wasm`) and has no brush renderer: a test runs
    the app with the browser's stand-in (a painting shows as it is, a double-click says "it works
    in the desktop app only", nothing is painted). It was not opened in a browser.
  - Not checked: a real pen (pressure comes in G18.4; the mouse and the pen's pointer draw at
    full pressure); how it feels in the hand, which only Adriel can say; copy and paste of a
    painting between files in the app (tested in the engine; the app check would have replaced
    his clipboard).
  - Known limits (in the spec, "Left by G18.1"): the open layer is drawn above everything while
    open (G18.6); the live stroke trails the pointer by about two samples and catches up at pen up
    (fixed in G18.2); no smaller copies when zoomed far out; Enter on a selected paint layer still starts
    upstream's vector edit.
- G18.0 (2026-11-26): the spike of the painting mode. ProCraft's brush engine is in, and a real
  brush stroke is painted into a paint layer of the running app, saved, reopened and undone. No
  tool on screen yet: the layer and the strokes are commands (G18.1 and G18.2 give them a UI). The
  architecture is written in `specs/2026-11-26-paint-mode-design.md` ("How it fits Graybox").
  - **ProCraft** comes in as a Cargo git dependency pinned to commit `cab1062d` (`procraft-engine`,
    `procraft-gpu`), unmodified; nothing of theirs is copied in; `NOTICE` names it.
  - **`crates/paint`** (`figcraft-paint`, L2, pure, builds for wasm): `Raster` (straight RGBA8, PNG
    in and out, exact to and from the renderer's premultiplied pixels), `PaintLayer` (size + 256 px
    tiles, kept in the node's plugin data `graybox.paint`), `Stroke` / `Sample` / `Patch` and the
    `Rasterizer` trait.
  - **`crates/paint-gpu`** (`figcraft-paint-gpu`, L3, desktop only): `Painter` (a wgpu device of
    its own, made at the first stroke; ProCraft's 21 own brush sets) and `Surface` (one layer on the
    GPU: `begin` / `add` / `end` / `read`). `Painter` is the engine's rasterizer; the app installs it
    (`game/paint/mod.rs` `tick`).
  - **Engine** (`cmd/paint_layer.rs`): `paint.create`, `paint.stroke` (brush, colour, size, opacity,
    erase, points with pressure and time), `paint.put` (stores pixels painted elsewhere), `paint.get`.
    One undo step each; only the tiles that changed are rewritten, and tile pictures nothing uses
    any more leave the file. A change that changes nothing makes no undo step.
  - **Render** (`render/paint_layer.rs`): the layer's picture over its box, from tile and picture
    caches; called from our `pixel::fill`.
  - Tests: `figcraft-paint` 14, `paint_layer_tests` 12 (engine, with fake rasterizers: undo/redo,
    tiles replaced and removed, duplicate shares tiles, save/open, the renderer, junk), both junk
    sweeps, `figcraft-paint-gpu` 5 on the real GPU (a stroke lands on its path with its colour and
    width, the same stroke gives the same pixels, erasing, what was there stays, junk) plus an
    ignored timing test.
  - **In the app** (dev build, its own `APPDATA`, scratch file): a 900×600 paint layer, a red
    "Round Pen" S-curve with pressure and a translucent blue stroke over it, seen on the canvas;
    saved (51 KB, 10 tile pictures); undo twice (10 → 6 → 0 tiles) and redo twice, the History names
    "Paint a brush stroke"; the app closed and reopened with the file: the painting is there, not
    dirty; a third stroke painted and undone in the reopened file.
  - Measured (RTX 4070, Direct3D 12, dev build, 2048×2048 layer): a frame of a live stroke with a
    400×400 read-back under 1 ms; a whole stroke's box 5 ms; the whole layer 17 ms. **The first
    stroke of a run waits about 7 s** while the device and the renderer's pipelines are made: G18.1
    warms it up in the background when a paint layer is opened.
  - Not done here, by design: no way to paint with the pointer or pen yet; SVG/PDF export, copy
    between files and library publishing do not carry a painting yet (G18.1); the browser build
    compiles and draws paint layers, but that was not looked at in a browser.
- G16.10 (2026-11-24): a pasted image or shape floats over the sprite and can be resized before
  it lands (Adriel: "quando eu colar uma imagem/forma dentro de um frame de pixel art me permita
  aumentar e diminuir o tamanho do objeto colado"). No upstream hook: it is all in our files.
  - **Engine** (`cmd/pixel/edit.rs`): `pixel.paste` takes `width` + `height` (art pixels, 1 to
    1024, together). A PNG is resized from the original with the nearest pixel
    (`Canvas::scaled_nearest`); a copied layer is rendered again from the vector at least that large
    and averaged down to the size (premultiplied), then the alpha is cut like any vector paste, so
    it stays crisp and is never taken from scaled pixels. The renderer is untouched (it only scales
    uniformly, so a stretched vector is drawn at the larger factor and averaged).
  - **Box maths** (`crates/pixel/src/float.rs`, pure, tested): `resize` (handle `(hx, hy)`, drag in art
    pixels, the opposite side stays, whole pixels, 1 to 1024, Shift locks to the picture's own
    ratio led by the side dragged furthest; an edge handle scales the other axis about its middle) and
    `moved`.
  - **Editor** (`game/pixel/floating.rs`): the paste is one engine gesture held open
    (`begin_interaction("Paste")`); each change cancels it and pastes again from the source (the
    original PNG, or the copied layers), so what shows is the real art and Enter is one undo step
    and Esc/Delete/Ctrl+Z (`cancel_interaction`) leave the art as it was. There was no floating
    state in the Move tool to reuse (it moves the selection straight on the cel), so this is new.
    Lands on: Enter, a press outside the box on the board or off the canvas, another tool, another
    layer or frame, the colour picker opening, any pixel command (`close_open_gesture`), Done. Arrows
    move it. If the gesture can't be opened it pastes at once as before. A paste that changes nothing
    (pasted onto the same pixels) records no step.
  - Pictures from other programs (2026-11-25, Adriel: "Sim, faz isso"): while a sprite is open, a
    bitmap copied elsewhere (browser image, screenshot, Photoshop) floats in the sprite the same way
    instead of becoming a page layer. `game/pixel/outside.rs` reads it through the existing
    `Services::clipboard_get_png`, else `clipboard_get_image` (desktop arboard and the web build's
    pasted file both already come through these, so wasm is covered), as straight RGBA with alpha.
    Starts centred, at its own size or the largest that fits the board with the proportions kept
    (`float::start_on_board`, pure and tested); the PNG stays the source of every later size, except a
    side over 1024 is first brought down to 1024 (smooth), the most `pixel.paste` takes. The editor's
    own `Ctrl+C` picture is recognised by comparing it with the clipboard (rounding allowed) and still
    pastes where it was copied from; an outside picture copied after wins over older copied pixels.
    Empty, broken or over 100 M pixels: nothing is pasted. **No new upstream hook**: the existing
    `shortcuts.rs` → `game::pixel::paste_events` (G16.2) now takes every image paste while a sprite is
    open, with or without copied pixels. Outside Pixel mode nothing changed. A clipboard that
    carries text and an image arrives as a text paste on the desktop; Pixel mode's paste reads the
    picture in that case too.
  - Image layers copied on the canvas are drawn again from their fill like any layer.
  - Tests: `crates/pixel/src/float.rs` (snapping, limits, aspect lock, resampling from the source),
    `pixel_tests.rs` (resize from the original, crisp vector, bad sizes), `game/pixel/tests.rs`
    (floats, corner/inside/arrow drags, Shift, down-and-up, Enter = one step, Esc/Delete/Ctrl+Z, click
    outside, tool, command, Done, vector).
- G16.9 (2026-11-18): Adriel's pixel feedback after daily use, one commit per item (decision memo
  in the local `plan/2026-11-18-pixel-advisor-memo.md`).
  - **0. A canvas drag left open when a sprite is opened by double-click.** Confirmed with tests
    before the fix. The second press of the double-click starts the Move tool's drag (the engine
    snapshots the document, `canvas.dragging` is true); Pixel mode takes the pointer on the release
    and the canvas never sends its `Up`. While it stayed open: strokes recorded no undo step (so
    Ctrl+Z walked out into the canvas edits before), the next time the pointer crossed into a panel
    the canvas sent the overdue `Up`, which cancelled the drag and restored the snapshot (the art
    "went back as if Ctrl+Z"), and a press on anything floating over the canvas (the colour picker,
    the pill) became a `Move` that dragged the layer to the pointer ("a arte vai para onde está a
    cor"). Fix in `game/pixel`: `enter` ends the press (`end_canvas_press`: drops the engine
    gesture, clears `canvas.dragging`); `edit` hands the pointer back to the canvas while it has a
    press of its own; `commit_stroke`, `commit_shape` and `on_cel` commit any open gesture first.
    Tests (`game/pixel/tests.rs`): the drag is closed after the double-click, strokes are one undo
    step each, the art survives the pointer entering a panel, a press on the picker does not move
    the layer, and a stroke closes a gesture left open.
  - **2. Regression tests for both reports** (`double_click_draw_pick_a_colour_press_esc_and_move_on_keeps_the_art_in_place`
    and the item 0 tests): double-click open, draw, work inside the colour picker, Esc, move on to a
    panel; the art and the layer stay, Ctrl+Z takes back only the stroke.
  - **1. Undo that stays inside the sprite.** One history (the document's), plus a floor. Ctrl+Z
    in Pixel mode is Pixel mode's own key (`input::undo`): mid-stroke it only drops the stroke;
    otherwise it undoes the sprite's last step, down to the floor (the undo depth when the sprite
    was opened); at the floor it does nothing and says "Nothing more to undo in this sprite". It
    never walks into canvas steps and never leaves Pixel mode. Esc, look, open the same sprite
    again with nothing else done keeps the old floor (`Editor::left`); the history cap's dropped
    steps are counted (`History::evicted`, `cmd::pixel::undo_evicted`) and move the floor down with
    them. Leaving changes nothing in the document (test). `pixel.select` is no longer an undo step
    (marquee, Ctrl+A, Esc-deselect used to eat a Ctrl+Z each; the selection still travels with the
    strokes' snapshots). Art drawn on a frame other than the one at rest now grows the layer's box
    (`edit_cel` re-hugs for every frame, not only the rest one), so it is not cut off when the
    sprite is closed. Not done, not reproduced: `retrim` storing a new trim before its `natural`
    check on a layer resized in Design (the memo's secondary candidate for a jump).
  - **3. Alt + scroll sizes the brush** (`input::alt_wheel`): a notch up is one size bigger, down one
    smaller, trackpad steps add up, the wheel never also zooms or scrolls. Ctrl+wheel is the zoom
    and Shift+wheel the sideways scroll, so Alt is the free key. From the first tick until Alt is
    let go the brush footprint stays shown (and Alt-click draws) instead of the Alt eyedropper
    preview (`Editor::alt_sizing`).
  - **4. The pointer is never stale.** `game/pixel/input.rs` (ours, no new upstream hook). Over the
    board every tool gets egui's plain `CursorIcon::Crosshair` (a system cursor, so desktop and web
    match), with the brush footprint outlined at any size. Off the board it is the normal arrow, the
    eyedropper keeps the crosshair (it picks anywhere), dragging out a new sprite is a crosshair.
    The first version drew a code-drawn glyph of the tool beside the pointer (and hid the system
    one); Adriel did not like it, so it was removed (`pixel/cursor.rs` is gone). Tests in
    `game/pixel/tests.rs`.
  - **5. Instant colour replacement** (`game/pixel/colors.rs`). Changing a colour in Selected colors
    changes the art while the picker is dragged; the Replace and Cancel buttons are gone. A drag
    opens an engine gesture ("Replace colour") and each tick cancels it and re-applies
    original-colour → current, so passing through a colour the art already has never merges the two;
    release (or a typed hex, or a swatch) commits one undo step, and the swap then continues from
    the new colour. A drag cut short (picker closed) still ends as one step (`settle_swap`). Sprites
    above 1M pixels (layers × frames × size) show the change on release only. "As variant" is now a
    checkbox "As a new variant" chosen before the first change (the art stays as it is) plus a
    "Create variant" button. Differs from the memo: no new engine function (`replace_in`) was
    needed — the existing `pixel.replaceColor` command runs inside the gesture. Upstream hook:
    `widgets/colorpicker.rs` `write` passes `live` to `picker_write`.
  - **6. Esc applies in the Design panel's numeric fields.** `widgets.rs` `number_field_impl`: Esc
    now commits what was typed like Enter and leaves the field (it used to discard); text that is
    not a number still reverts, and Ctrl+Z takes a change back. Only `number_field` (text, rename,
    dialogs, popovers, search and the palette are untouched). The shortcuts already ignore keys
    while a field is focused, so the first Esc only closes the field and the second leaves Pixel
    mode (test in `game/pixel/tests.rs`). Upstream hook: `widgets.rs` `number_field_impl`
    (`// Graybox: Esc applies`); the upstream test `field_tests::arithmetic_commits_tab_moves_on_and_escape_applies`
    (was `..._escape_restores`) now expects that.
  - **7. One 9-slice workflow — the board is the source tile** (principle: the board is the source
    tile, the cuts are a property of the sprite in board art pixels, the layer's size is only how
    big it is drawn).
    - *7a, engine.* A 9-sliced pixel layer shows its **whole board** (no hug, the exception
      `retrim` already made for auto layout). Turning 9-slice on cuts a hugging layer's board down
      to the art it showed (`board::fit_board`; same look, nothing lost), so the cuts are measured
      from the board's own edges and drawing one pixel further up or left no longer moves them
      against the art (that was the real cause of the "cuts jump": `retrim` updated `base` but
      not the insets). Layers saved sliced and hugging before are cut down the first time they are
      fitted. `is_board` is true for sliced layers, so the board's W/H row and edge drag work; a
      resize keeps the cuts at their distance from their own edges and updates `base`. Memo
      difference: nothing outside the box was lost, so no extra migration step was needed beyond
      `fit_board`. Tests: `pixel_tests/trim.rs` (sliced shows the whole board, cuts stay, board
      can grow, legacy hugging cut down), `board.rs`, `io.rs`.
    - *7b, UI.* One 9-slice section: cuts, **Repeat/Stretch** and **Cuts as padding** moved there
      from the Pixel art section (`nine_slice_ui.rs`; `pixel/panel.rs` `resize_rows` now just points
      to it when sliced). In Pixel mode a **9-slice button in the pill** (new code-drawn icon
      `Icon::NineSlice`; the first thing the pill drops when the canvas is too narrow, the + in the
      section always works) turns it on and off; the cuts are drawn over the board by
      `game/pixel/slice.rs` (repeating parts tinted, dashed lines on art-pixel boundaries) and moved
      by tabs outside the board (under it for the left/right cuts, at its right for top/bottom), so
      drawing is never taken over; a drag shows where the cut lands and is one undo step
      (`game.nineSlice.set`). The old canvas cuts (`nine_slice_ui` draw/input) stand down in Pixel
      mode on that layer. An auto-layout frame without a sprite shows the section with one line, and
      "Use pixel art as background" when a sprite sits inside it (`game.image.toBackground`).
      Memo differences: the pill button is on/off for *slicing* (guides are always shown while
      sliced, a separate "guides" state was not needed); the cut drag is a preview line committed on
      release (no engine gesture held open, so Esc/leave can never strand one); no auto-layout
      "disabled" greyed look beyond the explanatory line. Upstream hooks: `icons.rs` /
      `icons/draw.rs` (`NineSlice`, the Checkerboard/Shade pattern). Tests: `game/pixel/tests.rs`
      (pill button, tab drag, one section, auto-layout note), `pill.rs` fit.
  - **After Adriel's test (2026-11-23):** (a) the code-drawn tool glyphs are gone; Pixel mode's
    pointer is egui's plain crosshair over the board (see item 4). (b) **The opacity slider follows
    the pointer.** Only Pixel mode's picker was off (the app's normal picker was fine): it reads
    through `colors::picker_write`, which multiplied the colour's alpha by the paint's opacity a
    second time (`Paint::solid_color` already folds it in), so 50% under the pointer was stored as
    25% and the knob jumped back. No upstream hook needed (our file). Checked in the app on both the
    pill's colours and Selected colors at 0, 25, 50 and 100%. Test:
    `game/pixel/tests.rs::the_opacity_slider_sets_the_value_under_the_pointer`.
- G9 fix (2026-11-18): a shape with cut corners squashed far below its corner size, with an inside
  stroke, showed a white triangle breaking through the border at the sharp tip. Cause: the stroke's
  inner edge (`corner_style::offset_outline`, moved in by the weight) walked each side between two
  corner cuts, and when the cuts reach each other (a corner size clamped to half the height) that
  side ran backwards, so the inner edge folded over itself and the fold was a hole in the ring.
  Fix, all in `crates/doc/src/corner_style.rs` (ours, no upstream hook): Chamfer and Notch edges are
  built exactly (the box cut by each corner's moved diagonal; the box row by row), so they come to a
  sharp tip or to nothing; Scoop and V-notch cuts that cross are trimmed at the crossing. Round
  corners were never affected. Tests: `corner_style_tests.rs` (no edge crosses itself for every
  style, several sizes and insets; exact tip positions; a stroke thicker than the box leaves no
  inner edge).
- G9 owner's batch (2026-11-13): nine reports from the owner.
  - **Pen**: with Shift held, the Pen never curves. Every segment is straight and snapped to 45°, both
    when drawing and in vector edit mode. The 8 px click wobble is now measured from where the press
    landed, not from the snapped anchor, so a horizontal Shift-click no longer counts as a drag.
    Shift is read live during the drag, as in Figma. Letting go of it mid-drag pulls the curve's
    handles out of the point Shift placed (vector edit mode measured them from the press before).
    Pressing it again straightens the segment again. A Shift press keeps the previous point's
    handle off.
    Tests: `crates/engine/src/pen_tests.rs`.
  - **Pencil strokes with spikes** (the "broken brush strokes"): fixed by taking upstream's
    #1741 fix (`figcraft_geom::simplify_path`, upstream 0aba3f76 and 61389cdd) on its own,
    without a full merge. A stroke that turns back on itself, or that runs almost straight, no
    longer gets a curve that shoots off it. Upstream's tests came with it. The Brush and Width
    profile menus do open (an earlier probe had injected the press and the release in the same frame).
  - **Organic brushes and Taper**: four new stretch brushes made in code: Brush pen (ink with
    varying width), Dry brush (strands with gaps), Chalk (rough edges with grain), and Marker
    (chisel ends). They live in `crates/pathops/src/organic.rs`. The taper, ink, bristle and
    organic brushes are now built per subpath from a unit outline. `Brush` gained
    `taper` (on by default), `taperStart` and `taperEnd` (0..1 of the length; unset means the
    preset's own), with the controls Taper the ends, Taper start and Taper end under Brush. Taper
    also shrinks a scatter brush's ends. A closed path's brush starts and ends in the middle of its
    longest side, so a rectangle no longer gets a thin corner.
  - **Boolean corner radius**: upstream #2222 taken on its own (c48d844d, 4c91f908, 529134b8,
    bae366ba, ec105d0f). A boolean group has a Corner radius field that rounds the corners of its
    result. Layers inside keep their own radius.
  - **Eraser in design files**: the Eraser works on any page, not only on boards. On a board it
    still erases ink. In a design file it removes open, stroked, unfilled vectors under it, such
    as Pencil strokes; frames, shapes and filled paths are left alone. `tool.set {tool: eraser}`
    and `tool.eraser` no longer ask for a board. The Pen tool group now holds Pen, Pencil, Eraser
    and Shape builder. Draw mode is lit for both the Pencil and the Eraser.
    Logic: `crates/engine/src/design_eraser.rs`.
  - **Bottom bar**: the mode switcher shows only Draw · Pixel · Design. Prototype is a tab of the
    right panel. Inspect is a new small button left of Play at the top of the right panel
    (`crates/ui-egui/src/game/inspect_button.rs`), and Shift+D still works.
  - **No spacing handles on the canvas**: no gap handles either (the padding ones were already
    gone). Gaps and padding are set in the right panel.
  - **9-slice crossings**: a small square marks each of the four places where the cuts cross.
    Dragging one moves both of its cuts. With Shift, the opposite cuts follow, so the slice stays
    symmetric; Shift does the same when dragging a single cut. Code:
    `crates/ui-egui/src/game/nine_slice_nodes.rs`.
  - **Claude chat**: the guide now covers nested pages, Documents, 9-slice, the game kinds, the
    third-person game's variables and events, and Unity export. It also names what is planned
    (closing a document version with a signature, signing through a link, client links), so
    Claude says these are not there yet. A test checks that every command the guide names exists.
    The panel's title, close box, input and Send button now line up (Send moved to the input's
    right edge).
  - Checked in the real app on a scratch file: the brushes, Taper on and off on rectangles, the
    eraser, the Union radius, the absence of gap handles, the 9-slice crossings (the Shift case is
    covered by tests; the control channel does not hold Shift during a drag), and the chat panel.
    Limits: the design-file Eraser hit-tests top-level layers, so a stroke inside a frame is not
    erased; a boolean group's radius always rounds, whatever its Graybox corner style is.
- G17.1 3D rotation of layers (2026-11-13, owner's request; spec
  [`specs/2026-11-13-frames-3d-design.md`](specs/2026-11-13-frames-3d-design.md)): a frame, component,
  instance or group gets **X, Y and Perspective** in a "3D" section of the Design panel (under Position;
  `+` turns it on, `−` off). Unity's numbers: +X tips the top away, +Y brings the right side near (the
  owner's "left side nearer" health bar is Y negative); ±80°, perspective 50–100 000 (default 1000,
  raised so no corner of the box comes closer than a fifth of it). Stored in plugin data
  `graybox.rotation3d` = `x,y,perspective` (copies, undo and old builds keep or ignore it). Math in the
  new pure crate `crates/tilt` (`figcraft-tilt`, L0): a 3×3 homography about the layer's centre in its
  parent's space, after its own Z rotation (Unity's Z, X, Y order), with the near-plane cut for what
  overflows; property-tested (corners finite and in front at any angle, inverse round-trips, bounds
  hold the corners, junk strings). `crates/doc/src/tilt.rs`: reading it, the hit-test point mapping and
  the "edit flat" set. Rendering (`crates/render/src/tilt.rs`): the layer is drawn flat into its own
  pixmap (cached while its subtree's `Arc`s, scale and flags are unchanged: moving or panning only
  warps again), then each covered device pixel maps back through the inverse homography and samples
  bilinearly; bounds, culling, repaint of a change inside a tilted frame and PNG/JPG export follow the
  warp. The canvas, Prototype and Play all show it (one renderer). **Editable**: its layers stay real
  layers; a click hits what is drawn under the pointer; while a layer inside it is selected the frame
  shows flat (canvas picture and hit test) so handles, text editing and dragging line up, and it tilts
  back when the selection leaves. A selected tilted layer is outlined where it is drawn (its flat box
  keeps its handles). Smart animate animates X, Y and perspective. Command `node.rotation3d.set {ids?,
  x?, y?, perspective?, enabled?}` (undoable; in the junk sweep). Unity export writes
  `rotation3d: {x, y, perspective}` and renders the sprite flat; the Live Link sets
  `localRotation = Euler(x, y, 0)` about the rect's centre (pivot already 0.5), README notes that
  perspective needs a Screen Space – Camera or World Space canvas (compiled with Roslyn against Unity
  2022.3.39 dlls, not run in Unity). Checked in the real app on a scratch file: a 320 × 56 health bar
  at Y −40°, perspective 600 (left side near), a click above its flat box selects it, selecting its
  label shows it flat, fill width and text changed, deselected it tilts back with the changes, PNG
  export takes in the near end, Prototype shows it tilted. Not checked: Play over the game scene, the
  browser build beyond `cargo xtask wasm`, the Live Link inside Unity. Code review (high) fixed: the
  flat drawing's effect scale inside scaled parents, the cache keyed on the presenter's clock (it
  missed every frame in Play; now keyed on GIF/pixel frames), the cache ignoring layers left out or
  outlined, "Select layer" not following edit flat. Left for G17.2: the flat selection box and hover
  outlines inside an unselected tilted frame, nested tilted outlines, the root frame's tilt in smart
  animate. Limits: SVG and PDF export draw it flat; background blur / glass
  inside a tilted frame sees only the frame's content; a blend mode on the tilted layer itself
  composites as normal; no canvas handle to drag the tilt yet (G17.2).
- G17.2 the tilt on the canvas (2026-11-13): a selected tilted layer (alone, Move tool) gets a **round
  handle** 18 pt above the middle of its drawn top edge; dragging it turns the layer like a trackball
  (right: Y−, down: X−, 0.5° a point, Shift snaps to 5°), shows "X …° Y …°" while held, and is one
  "3D rotation" undo step; it keeps the pointer until the release, even off the canvas. **Selection
  shows the tilted shape**: the selection box, its handles, hover and selection outlines and the frame
  name label follow the warp (`tilt_ui::warp`/`drawn`/`drawn_box`, through `doc::tilt::page_warp`:
  the page-space warp of a layer and its tilted ancestors, inner first, edit-flat ones left out), and
  the corner radius / arc handles hide on a tilted layer. **Handles through the tilt**: a press on a
  drawn handle maps back to the flat one (`cmd::tilt::handle_point` in `handle_at`) and the drag runs
  in the layer's flat frame (`cmd::tilt::pointer` in `Session::pointer`, inside `with_flat`); a resize
  solves, from the press, the flat corner whose new box is drawn with that corner under the pointer
  (`figcraft_tilt::Resize::solve`, damped Newton, property-tested), so the corner follows the pointer
  exactly with no drift; where no solution exists the last one stays (no jump). **SVG and PDF export**
  embed a tilted layer as its picture (rasterised whole over its drawn bounds, like a blurred layer).
  Checked in the real app on a scratch file: a 320 × 56 bar at Y −40°: the outline and handles on the
  drawn corners, the round handle turning it to Y −60° X −2° in one undo step, a corner drag landing
  under the pointer and holding its size, edit flat on its fill, PDF and SVG exports tilted. Code
  review (high) fixed: the inside-flag reset however the tools return, the held drag tied to its
  document, the knob drag ending off the canvas, no jump when the solver fails. Limits: the resize
  model is a plain corner/side resize (Alt from the centre, Shift keeping the ratio and the Scale tool
  drift from the pointer on a tilted layer, as does dragging a corner past the opposite one); an
  outline point that falls behind the eye is drawn flat; the hover outline was checked by a unit test,
  not in the app.
- G9 working inside a frame (2026-11-12, owner's report): with a top-level **frame** (not a component,
  instance, widget, board object or empty frame) that has layers in it **selected**, a press on its empty
  background draws a marquee of the layers inside (no Ctrl; it used to drag the frame), a press on a layer in
  it selects that layer directly (already so), and the frame moves by its **name label** (and an empty frame
  by its body). The frame's hover outline is hidden over its background while it is worked in: selected, a
  layer in it selected, or the view zoomed onto it (the frame covers 70 % of the viewport along an axis; an
  unselected frame still marquees and a click selects it, as before). The resize handles on its edges and
  corners work as before. Several selected layers are still dragged together from a gap; Shift-click on the
  background of a selected frame takes it out. Logic:
  `crates/engine/src/canvas/tools/frame_work.rs` (ours); tests `frame_work_tests.rs`; checked in the real
  app at 100 % and zoomed on a scratch frame (marquee, click, label drag, Shift).
- G9 nested pages (2026-11-12): the **Pages list is the same tree as the Docs tab**, and pages can sit
  inside other pages. Every page keeps its own canvas; nesting only organises the list. Data in
  `crates/doc/src/page_tree.rs` (ours): `Document::page_tree` = each nested page's parent + the collapsed
  pages, saved under `page_tree` only when something is nested or collapsed (old files open flat, upstream
  ignores the key); `Document::pages` stays a flat list but is **always the tree walked top to bottom**, so
  next/previous page, the page menus, the Actions palette, the prototype and the Unity export follow the tree
  with no change. `settle_pages` (run on load through `validate`/`repair`, and after every page edit) drops a
  parent that is not a page, cuts cycles and puts the list back in tree order; a page whose parent is missing
  is top-level. Commands in `crates/engine/src/cmd/page_tree.rs` (ours): `page.nest {id?, parent?, index?}`,
  `page.unnest {id?}` (right after its parent), `page.collapse {id?, collapsed?}` and `page.reveal {id?}`
  (not undo steps, but they make the file dirty), read-only `page.tree`; and the page commands learned
  `page.add {parent}` (one undo step), `page.delete {subpages}` (by default the pages inside move up a
  level), `page.duplicate` (the copy sits in the page its source is in), `page.move` (settles). Going to a
  page (`page.select`, next/previous page, the list seeing the open page hidden after undo or opening a
  file) opens the pages above it. UI: `crates/ui-egui/src/game/tree_list.rs` (ours) is the tree widget the Docs
  tab and the Pages list both use (row 28 high, chevron, indent 16, hover, `+` and `…` at the end, drag
  indicator, top/bottom quarter = before/after, middle = inside); `game/page_list.rs` is the Pages list
  (dividers stay lines and hold nothing; search lists matches flat, also inside closed pages; Dev Mode opens
  and collapses but nests nothing; layers dragged onto a page row still move there; half a row of slack above
  the first and below the last row; Escape cancels a drag). Delete (menu or key) on a page with pages inside
  asks: Cancel / Keep the subpages / Delete with subpages. Strings in `en.toml` and `pt-BR.toml`. Tests:
  `doc/src/page_tree_tests.rs`, `engine/src/page_tree_tests.rs` (also the junk sweep), `game/page_list/tests.rs`.
  Not synced in live collaboration (like `docs` and `game`): a collaborator's page edits keep the list
  valid but may flatten the nesting. Found in the real app and fixed for both lists: a row's `+` and `…`
  buttons vanished as soon as the pointer moved onto them (the row stops counting as hovered under its own
  buttons), so the `…` menu could not be opened; `tree_list::hovered` asks the row's rectangle instead.
- G13.1 (2026-11-12): documents, the model, the commands and the Documents tab (spec
  [`specs/2026-11-12-documents-design.md`](specs/2026-11-12-documents-design.md), decisions P1-P10 there).
  Model in `crates/doc/src/docs.rs` (ours): `Documents` is a tree of `Doc`s (id, title, icon, children),
  each with versions (`number`, `state` draft or closed, room for a `fingerprint` and `closed_at`, the
  `blocks`). A `Block` has an id, a kind (paragraph, heading 1-4, bulleted, numbered, checklist, toggle,
  callout, quote, divider, table, link, image, shape, swatch, embed by node id with live or pinned, decision,
  auto-table, signature), text `Run`s (bold, italic, underline, strike, code, colour, highlight, link,
  mention), a style (font, size, colour, background) and child blocks. It sits in `Document::docs` and is
  saved under `docs` only when there is one, so older files are byte for byte what they were and upstream
  ignores it. Loading repairs a hand-edited file (cycles, duplicate ids, deep nesting, out-of-range data) and
  caps everything. Closed versions refuse every block edit (the store already honours it; closing itself is
  G13.4). Commands in `crates/engine/src/cmd/docs.rs` (ours): `doc.create`, `doc.rename`, `doc.move`,
  `doc.delete`, `doc.set_icon`, `doc.block.insert|set|turn_into|move|delete`, all undoable, plus the
  read-only `doc.get` (the tree, or one document with its blocks). UI in `crates/ui-egui/src/game/docs/`
  (ours): a **Documents** tab in the left rail (File, Assets, Documents, Variables) with the tree (New
  document, click to open, double-click or the row menu to rename, + to nest, drag to reorder or nest, icon
  picker, delete with a question) and, for an open document, an editor in place of the canvas (editable
  title; text and heading blocks; Enter adds a block, Backspace on an empty one removes it; a handle on the
  left turns a block into Text or Heading 1-3, or deletes it; "Back to canvas"). Other kinds show as a dim
  chip until G13.2. Typing is sent as one command after a pause, on losing focus, or before any other
  command (hook in `FigApp::run`), so a burst of typing is one undo step and a save never misses the last
  words. Tests: `docs_tests.rs` (doc), `docs_cmd_tests.rs` (engine, including save and reload and junk
  parameters), `game/docs/tests.rs` (UI).
  Not synced in live collaboration (like `game` settings). Typing in a block with several styled runs keeps
  the styles of what did not change (only the changed characters are cut and put in; words after a mention
  start a plain run). A block kind this build does not know loads as a dim "unknown" chip instead of
  refusing the project, but saving from this build drops that block's data (a file from a newer Graybox).
  Checked in the real app on a scratch file: tab, new document, typing, heading, nesting by drag, save,
  close and reopen. Not checked: emoji icons in the picker (they come from egui's own font and may show as
  boxes), controller, the browser build beyond `cargo xtask wasm`. Not virtualised: a document with
  thousands of blocks lays out every block each frame (G13.2).
  Code review (high, twice) caught and fixed: Enter in a nested block added the new block at the wrong
  place (it used the flat position as the top-level index); typing in a block with bold words or links
  flattened them; dropping a document while the pointer was over the panel header could hit a row scrolled
  out of view; one unknown block kind, or a document with no id, made the whole project fail to open;
  `doc.block.set` hid why a style or data was refused; deep blocks were indented wrongly (an `i8` cast);
  words typed after a mention joined the mention; `doc.get` used `blocks` for a count in the list and for
  the blocks of one document (the list says `blockCount` now); editor state of closed files was never freed;
  dead code, and no tests for Enter, drag-and-drop and the delete question (added).
- G13.3 (2026-11-13): a document version as A4 pages, a canvas card that follows the document, PDF and
  Markdown export. One layout for everything: `crates/engine/src/docs_page.rs` (ours) lays a version out
  as A4 pages (595 x 842 pt, 56 pt margins, title block with icon, "Version N - Draft/Closed", a footer on
  every page with the title, the version, the fingerprint when there is one and "Page i of N") and the
  same frames feed the PDF, the canvas card and later the web view. Text is measured with the real text
  layout, split between lines at page breaks (never a heading alone at the bottom, never one lone line of
  a short paragraph, no blank first line on the next page), capped at 300 pages and 12 levels of nesting.
  Every block kind has a look (lists with bullets, right-aligned numbers and checkboxes, toggles open,
  callouts, quotes, dividers, tables that never split a row, decisions with who/when/why, signature lines;
  images, embeds and auto-tables are placeholders until G13.2). A closed version gets a seal on page 1.
  `crates/engine/src/docs_render.rs` (ours) turns the layout into real nodes and into a PDF through the
  existing PDF export (a scratch document, so the PDF matches the card). Commands: `doc.export` (`pdf` or
  `md`, to a path or back as data), `doc.card.create` and `doc.card.refresh`. The card is a transparent
  frame with the locked pages side by side, marked in `plugin_data` (`graybox.doc`, `graybox.doc.version`,
  `graybox.doc.hash`); every document edit rebuilds the cards of that document in the same step, so one
  undo takes back the words and the card together, and a card stays as a record when its document is
  deleted. Markdown: `crates/doc/src/docs_md.rs` (ours). UI: Export pill at the top right of the editor
  (PDF, Markdown, Put on the canvas), the same three items in a tree row's menu, and dragging a document
  from the tree onto the canvas puts its card there. Tests: `docs_page_tests.rs`, `docs_export_tests.rs`
  (engine), `docs_md_tests.rs` (doc), `game/docs/tests.rs` (UI).
  Checked in the real app on a scratch file: a 4-page card on the canvas, footers, the Export menu, a card
  by the menu and by dragging from the tree; the PDF was opened and sent to Adriel. Not checked: emoji
  icons inside the card and the PDF (they need a font with the glyph), the browser build beyond
  `cargo xtask wasm`. Page furniture ("Version", "Page 1 of 4", "Draft") is in English for now; G13.4
  decides the language. The card is rebuilt whole after every typing pause (fine for small documents;
  G13.2 can rebuild only changed pages).
  Code review (high, three passes) caught and fixed: text dropped at a page break; a drop on the panel
  over the canvas made a card; card pages could be edited by hand and then lost (now locked); the next
  page started with a blank line; the canvas rect could be zero on first use (zooms to the card); pages
  were measured after the 300-page cap; every card was rebuilt on any document's edit; an untitled
  document gave a card with no name; `doc.card.refresh` could not repair a card whose page was deleted by
  hand; the widow fix could leave an orphan; the PDF was laid out twice; list numbers of 10 and more
  wrapped onto two lines; the Markdown result reported `pages: null`. Skipped: a card pasted into another
  file follows a document of the same id there.
- G13.6 (2026-11-13): emoji on page and document icons. A double-click on the small icon at the left
  of a row in the Pages list or the Documents tree (lit under the pointer, with a tip) opens an emoji
  picker; the row menu's "Change the icon…" opens it too. The picked emoji replaces the icon; "Remove
  the icon" brings the built-in one back. One picker for both (`crates/ui-egui/src/game/emoji_picker.rs`,
  ours): 96 emoji and symbols in six groups (Pages, Game, Work, People, Nature, Shapes), drawn with
  egui's monochrome emoji font. Only emoji the app's fonts can draw are offered, and a row whose icon
  the fonts cannot draw (a hand-edited file, Claude) shows the built-in icon, so never a box; a test
  checks every emoji on offer. Nine of the first choices, and the document icon list of G13.1 (its
  🗂), were boxes and were replaced. A page's icon is Graybox data saved in the file under
  `page_tree.icons`, not in the page name (`Document::page_icon`, `set_page_icon`; cleaned and capped at
  16 characters when a file loads, forgotten when its page is deleted, kept by Duplicate page). Command
  `page.set_icon {id?, icon}` (undoable; empty removes); `page.tree` lists `icon`. Tests:
  `page_tree_tests.rs` (doc and engine), `game/page_icon_tests.rs` (UI).
  Checked in the real app on a scratch file: the hover state and tip, the picker from a double-click
  on a page icon and from a document's menu, the emoji in both lists; screenshots sent to Adriel.
  Not checked: colour emoji (egui's font is monochrome), emoji in a document card or PDF title (G13.4).
  Code review (high) caught and fixed: the picker was keyed by the row's place, so a list that changed
  while it was open could send the pick to another page (now keyed by the page or document).
- G13.4 and G13.7 (2026-11-13): closing a version, new versions, compare, the decision log, "For
  signature" and signing on this computer.
  - Close version… (asks first) records the SHA-256 fingerprint of what the version says (its blocks,
    "for signature" and signers: `docs_version::canonical`) and the closing time, and the version can no
    longer change. Its short code `GBX-XXXX-XXXX` (the first 40 bits in Crockford base 32) shows in the
    version bar, on every PDF footer and in the Markdown. New version: a draft copy whose blocks keep
    their ids. The version menu reads an earlier version (read-only, with a note), compares a version
    with the one before (added, removed and changed blocks, a removed block where it was) and opens the
    decision log (every Decision block of the file with who, when and why; a click opens its document).
  - A closed version whose words no longer match its fingerprint says "Changed outside Graybox" and
    cannot be signed (the editor checks again once a second). A test pins the shape of what the
    fingerprint covers: a field added to blocks or signers later must be skipped when it is default, or
    every version closed before would read as changed.
  - For signature (G13.7): a switch in the version bar adds a Signatures section at the end with a slot
    for the Designer and one for the Client (name and role fields; add or remove signers, up to 20). A
    Signature block (Turn into → Signature; the `/` menu comes with G13.2) shows the slot of the role it
    names anywhere in the document. In the PDF each slot is a line with the name, role and a date line;
    a signed slot shows its mark and "Signed <time>".
  - Sign… on a closed version: draw the signature with the mouse or a pen on a 3:1 pad, or type the name
    in one of three handwriting styles. No font ships with Graybox (craft-fonts has no handwriting
    fonts): each style uses the first installed of a short list (Dancing Script, Segoe Script…; Caveat,
    Ink Free…; Great Vibes, Lucida Handwriting, Gabriola…), else Inter italic. A signature records the
    name, role, time, the fingerprint it agreed to and how it was given ("graybox"); the model has room
    for G15 (a signer's email, the server's time, "link").
  - The PDF of a closed version for signature (or signed) ends with a certificate page: the code, the
    SHA-256, the closing time, each signer (signed in Graybox on this computer, or not signed yet) and
    the line for the client's co-signature through gov.br (assinador.iti.br). The Markdown ends with the
    signers. Times are UTC: the engine has no local time zone.
  - Model `crates/doc/src/docs_version.rs` (ours). Commands in `crates/engine/src/cmd/docs/version.rs`
    (ours): `doc.version.close`, `doc.version.new`, `doc.version.for_signature`, `doc.version.signers`,
    `doc.version.sign`, `doc.versions`, `doc.diff`, `doc.decisions`. Page: `docs_page/sign.rs`; a card
    draws a drawn mark as a vector (`Item::Ink`), layout revision 2. UI:
    `crates/ui-egui/src/game/docs/{versions,sign,compare}.rs`. Tests: `docs_version_tests.rs` (doc and
    engine), `game/docs/version_tests.rs`, junk sweep entries.
  - Checked in the real app on a scratch session with its own config folder: the switch, closing,
    signing typed and drawn, the PDF and its certificate page, the card on the canvas, compare.
    Screenshots and the PDF sent to Adriel.
  - Code review (high) caught and fixed: the fingerprint's shape was not pinned; the Sign dialog's name
    changed only on Enter (the previews lagged, the first click on Sign could miss); Compare stayed open
    over another document; the card layout revision was not bumped; a closed version without a
    fingerprint looked intact in the editor but could not be signed; a removed block showed after the
    block added in its place; a slot without a name printed "Name" in bold.
  - Not done: local times, page furniture in Portuguese, the `/` menu (G13.2), signing through a link
    (G15).
- G13.2, first part (2026-11-13): the blocks look and edit like Notion's.
  - Each kind draws its mark on the line of its words: a bullet (dot, ring, square by depth), the number
    of its run (a block of another kind starts the count again), a checkbox that ticks (a done task is
    struck through and dim), a toggle arrow that opens and closes (its content hides), a callout with its
    icon on a tinted card, a quote bar, a decision card with who, when and why, a link with its address.
    An empty block says what it is ("Heading 2", "List", "To-do"...).
  - Markdown marks typed at the start of a block turn it, and the mark goes: `#` to `####`, `-` `*` `+`,
    `1.` `1)`, `[]` `[ ]` `[x]`, `>` `"`, and `---` (a divider; writing goes on in a new line below).
  - Enter splits at the cursor (selected words go first); a list, task, toggle or quote goes on as the
    same kind, a heading is followed by text; Enter on an empty list item ends the list (out one level,
    else text). Shift+Enter breaks the line inside the block. Backspace at the start turns a list item,
    heading, quote or callout into text, then takes a nested block out a level, then joins it to the
    block above (the cursor lands at the joint); an empty decision or link turns into text, a filled one
    stays. Tab nests under the block above (opening it if it is a closed toggle), Shift+Tab takes it out;
    the arrows cross from block to block at the first and last character. Each is one undo step.
  - A handle (six dots) left of the hovered block opens a menu: Duplicate, Delete, Turn into (13
    kinds), the colour of the words and the background (9 colours that read on both themes, or none).
  - Model: `crates/doc/src/docs/edit.rs` (ours): `split_block`, `merge_block`, `duplicate_block`; the
    words that move keep their block's colours, a new empty line starts plain. Commands `doc.block.split`,
    `doc.block.merge`, `doc.block.duplicate`; `doc.block.turn_into` takes `text?`. UI:
    `crates/ui-egui/src/game/docs/blocks.rs` (the editor page in `editor.rs` now only lays them out). The
    editor counts as the canvas for keyboard navigation, so Tab nests a block instead of moving to the
    panels. Tests: `docs/edit/tests.rs`, `docs_cmd_tests.rs`, `game/docs/blocks_tests.rs` (raw keys).
  - Checked in the real app on a scratch session: the kinds, typing `## ` and `[] `, Enter twice to end a
    list, Tab, the handle menu, a background colour. Screenshots sent to Adriel.
  - Code review (high, two rounds) caught and fixed: Enter split where the cursor was a frame earlier;
    an empty heading turned into text on Enter; Backspace emptied a decision or link into text; Tab
    nested under a divider; the new block lost its colour; a split at the deepest level made a block
    too deep; Shift+Enter split instead of breaking the line and Shift+arrows left the block; Enter kept
    selected words; an empty decision could not be removed with Backspace; an empty new line took the
    heading's colour and size.
  - Next parts: the `/` menu, drag to move, the formatting bar, images, embeds, tables, links and
    mentions, selecting several blocks, Font in the handle menu. Delete at the end does not join the next
    block yet.
- G13.2, the `/` menu (2026-11-13): typing `/` at the start of a block or after a space opens a list of
  blocks under the cursor (Text, Heading 1 to 3, the lists, Toggle list, Callout, Quote, Divider,
  Decision, Link, Signature). The letters after the `/` filter it, in the app's language or English and
  without accents ("titulo" finds "Título"); the arrows choose, Enter or a click picks, Escape closes
  and leaves the words. An empty block turns into the kind picked; a block with words keeps them
  (without the `/` and its letters) and gets the new block below. When nothing matches, Enter is an
  ordinary Enter; a space after letters that find nothing, or the cursor going before the `/`, closes
  the menu. The only empty line of a document, and the line being written, say "Type “/” for blocks";
  an empty block's hint uses the block's own font.
  - "Toggle" read "Alternar" in Portuguese (upstream's word for a switch): the block is now "Toggle
    list" ("Lista recolhível").
  - Code: `crates/ui-egui/src/game/docs/slash.rs` (ours), wired in `blocks.rs`; tests in
    `game/docs/slash_tests.rs` and `slash.rs`.
  - Checked in the real app, in Portuguese: the hint, the menu, the filter without accents, the arrows
    and Enter. Screenshots sent to Adriel.
  - Review (high) caught and fixed: the menu was 600 px wide (egui's first-pass width); Enter was
    swallowed when nothing matched; the hint was smaller than the line's text.
- G13.2, moving blocks (2026-11-13): drag a block by its handle (the six dots; a click still opens its
  menu). While it is dragged, an accent line shows where it will land: between two blocks, at the level
  of the block below the line, or one level in (after a nested block) when the pointer is that far
  right. Letting go moves it with what is inside it, in one undo step; it never lands inside its own
  content; Escape cancels; near the top or bottom of the editor the page scrolls. Ctrl+Shift+↑/↓ (⌘ on
  a Mac) moves the block with the keyboard among its neighbours. The handle's tooltip now says "Click
  for the menu, drag to move".
  - Code: `crates/ui-egui/src/game/docs/drag.rs` (ours; where a drop lands is a pure function with
    tests), the handle in `blocks.rs`, `editor.rs` collects each block's row. Tests:
    `game/docs/drag_tests.rs` (raw pointer drags and keys).
  - Checked in the real app: the line while dragging and the block landing. Screenshots sent to Adriel.
  - Review (high) caught and fixed: egui ends a drag on Escape too, which dropped the block instead of
    cancelling; no scrolling while dragging in a long document; the line crossed the tops of letters.
- G13.2, formatting words (2026-11-13): select words in a block and a bar comes up over them: bold,
  italic, underline, strike, code, link and colour (text colour and highlight swatches). The keys do the
  same: Ctrl+B, I, U, E (code), K (link) and Ctrl+Shift+X (strike), ⌘ on a Mac; pressed again they take
  the look off. The words stay selected after each change, so looks stack. Ctrl+K (or the link button)
  asks for an address; Enter links the words, an empty address unlinks them, Escape goes back. Links
  are drawn in the accent colour, underlined; Ctrl+click opens them (web and e-mail addresses only,
  never files or programs). Words typed next to formatted ones take their look. Each change is one
  undo step through the new command `doc.block.format {doc, id, from, to, mark, value?, on?}` (also for
  MCP, the CLI and the control channel).
  - Code: `crates/doc/src/docs/format.rs` (the range formatting, pure, with tests), the command in
    `crates/engine/src/cmd/docs.rs` (in the junk sweep), `crates/ui-egui/src/game/docs/inline.rs` (the
    bar, the keys, drawing the looks, Ctrl+click). Tests: `game/docs/format_tests.rs`.
  - Checked in the real app: the bar, bold, the colours, Ctrl+K and the drawn looks. Screenshots sent
    to Adriel.
  - Review (high) caught and fixed: Ctrl+click would have opened any address (a `file://` link in a
    document from someone else could launch a program); Ctrl+Shift+U/K still deleted words (egui's
    own keys); the bar could carry over to the same-numbered block of another document; coloured words
    in a task done were not dimmed. Found while checking in the app: opening the colours closed the bar
    and lost the selection (a field given the keyboard reports no selection in that frame).
  - Not yet: Ctrl+B with nothing selected does not "type bold"; the per-frame copy of the runs could be
    shared (small cost in long documents).
- G13.2, tables (2026-11-13): `/table` puts a table of three rows by three cells in the document, the
  first row a header (semibold on a tinted row), and writing starts in its first cell. Tab and
  Shift+Tab go to the next and previous cell, Enter to the cell below; past the last cell they add a
  row. With the pointer near the table, a + bar under it adds a row and one on its right adds a column.
  Right-click a cell: insert a row above or below, a column left or right, delete the row or the
  column (never the last one), switch the header row. Words in cells keep their looks when edited.
  Each change is one undo step through the new commands `doc.table.cell {doc, id, row, col, text}` and
  `doc.table.change {doc, id, op, at, on?}` (also for MCP, the CLI and the control channel; a delete
  must name its row or column).
  - Code: `crates/doc/src/docs/table.rs` (the table edits, pure, with tests), the commands in
    `crates/engine/src/cmd/docs.rs` (in the junk sweep), `crates/ui-egui/src/game/docs/table.rs` (the
    grid, the cells, the + bars, the cell menu). Tests: `game/docs/table_tests.rs`.
  - Checked in the real app: the table, padding in the cells, typing, Tab from the last cell adding a
    row, the cell menu. Screenshots sent to Adriel.
  - Review (high) caught and fixed: Ctrl+U and Ctrl+K in a cell deleted its words (egui's own keys);
    Tab past a full table sent the keyboard to a row that was never added; `doc.table.change` with no
    `at` deleted the first row. Found while checking in the app: the cells had no room around their
    words (a field without its own frame ignores its margin).
  - Not yet: bold and the other looks cannot be set inside a cell (the bar is for blocks only); arrow
    keys do not move between cells; columns all share the width; the table is copied every frame
    (small cost in big tables).
- G13.2, images (2026-11-13): `/image` puts an empty image block in the document and asks for a
  picture file ("Choose image" on the block does it again); image files dragged onto an open document
  go in where they are dropped, one after the other, each named after its file. A picture shows as
  wide as the column allows but never wider than itself, and at most 560 points tall. The picture goes
  into the file's images (as on the canvas), through the new command `doc.block.image {doc, data |
  path, alt?, id? (an empty image block), parent?, index?}` (one undo step; also for MCP, the CLI and
  the control channel).
  - Code: the command in `crates/engine/src/cmd/docs.rs` (in the junk sweep; a refused block leaves no
    picture behind), `crates/ui-egui/src/game/docs/media.rs` (drawing, the empty block, drops).
    Tests: `game/docs/media_tests.rs`.
  - Hook: `crates/ui-egui/src/pending_open.rs` (the "Adding to…" card also names `doc.block.image`).
  - Checked in the real app: a 1200×600 picture and an empty image block. Screenshot sent to Adriel.
    Not clicked in the app: "Choose image" (it opens the system's file window); it uses the same
    picker as the colour picker's "Upload from computer".
  - Found by the tests and fixed: a picture wider than 2048 pixels crashed the window (the graphics
    card refuses such textures); pictures are now made no bigger than they show.
  - Review (high) caught and fixed: `/image` left a cursor position behind for the next field.
  - Not yet: images in the canvas card, PDF and Markdown exports are still placeholders; a caption
    and resizing by hand; files dropped on a closed version are ignored without a message; the same
    picture shown at two very different widths is decoded again each frame.
- G13.2, frames and components in documents (2026-11-13): `/` "Frame or component" puts an embed
  block in the document and opens a searchable list of the file's frames, components, variants and
  instances (top layers of every page, and those inside sections and component sets). The layer shows
  fitted to the column (never larger than itself), with "Live" or "Pinned" and its name under it.
  Live follows the layer as it changes (redrawn only when its layers or the components its instances
  show change); the handle menu's "Follow the layer" switches to Pinned, a picture of it as it is now,
  and "Choose another layer" changes it. Closing a version pins every live layer in it, so what was
  signed keeps showing what it showed. A deleted layer says so and offers the list again. One new
  command, `doc.block.embed {doc, node, live?, id?, parent?, index?}` (one undo step; also for MCP,
  the CLI and the control channel).
  - Code: `crates/engine/src/cmd/docs.rs` (the command, `snapshot`, `pin_live_embeds`, called by
    `doc.version.close` in `cmd/docs/version.rs`), `crates/ui-egui/src/game/docs/embed.rs` (drawing,
    the list). Tests: `game/docs/embed_tests.rs`, `docs_cmd_tests.rs`.
  - Checked in the real app: a live HUD frame, the list with search, Enter picking, pinned. Screenshots
    sent to Adriel.
  - Caught by the tests and fixed: a layer picked from the list was pinned instead of live. Review
    (high) caught and fixed: a live layer's picture could pass the graphics card's size limit by one
    pixel.
  - Not yet: embeds in the canvas card, PDF and Markdown exports are still placeholders; a very large
    live layer redraws on the window's own thread; the list does not open upwards near the bottom.
- G13.2, colour swatches, shapes, mentions and several blocks at once (2026-11-13): `/` "Colour
  swatch" adds a colour chip with its code and a name; clicking the chip opens the palette and a
  code field. `/` "Shape" adds a rectangle, ellipse or line with a fill, changed from its menu. Typing
  `@` opens a list of the file's other documents and frames (search as you type, Enter picks); the
  pick becomes a blue pill in the words, and Ctrl+click on it opens that document or goes to that
  frame on the canvas (selected and zoomed). Escape in a block selects it; Shift+Up/Down and
  Shift+click grow the selection (shown as one blue band), Delete removes the selected blocks in one
  undo step, Ctrl+C copies them as Markdown and Ctrl+V pastes them back as blocks (in an empty line,
  in its place). Two new commands: `doc.block.mention {doc, id, from, to, layer | document}` and
  `doc.block.paste {doc, blocks, parent?, index?}`; `doc.block.delete` also takes `ids` (all in one
  step).
  - Code: `crates/doc/src/docs/{mention,clip}.rs`, `crates/engine/src/cmd/docs.rs`,
    `crates/ui-egui/src/game/docs/{select,slash,inline,blocks}.rs`. Tests: `select_tests.rs`,
    `mention_tests.rs`, `swatch_tests.rs`, `docs_cmd_tests.rs`.
  - Checked in the real app: swatches, an ellipse, the `@` list and a frame mention, Ctrl+click going
    to the frame, Escape + Shift+Down + Delete (one undo). Screenshots sent to Adriel.
  - Review (high) caught and fixed: copying took the blocks of the last version while an older one
    was shown; Enter on a selection could give the keyboard to an image.
  - Not yet: pasting blocks into an empty line is two undo steps; an image pasted while blocks are
    selected lands on the canvas; the swatch code field keeps an invalid code until reopened.
- G13.2, fonts, pasted pictures, Delete that joins, and the canvas kept out (2026-11-13): the block's
  handle menu now starts with Duplicate and Delete, then Font (Default or Mono), Colour and
  Background; "Turn into" comes last as a short list that scrolls, so the menu fits a small window.
  A Mono block is drawn in the app's monospaced face (exports use JetBrains Mono when installed). A
  picture copied in another app and pasted (Ctrl+V) goes in as an image block after the block written
  in, or after the selected blocks. Delete at the end of a block joins the next block's words to it.
  While a document is open, the canvas hidden behind it takes no keys and no pastes (Delete, tool
  keys, copy, paste used to act on the hidden layers); undo, redo, save, open, Actions and tabs still
  work.
  - Code: `crates/ui-egui/src/game/docs/{blocks,media,mod}.rs`; the canvas hook in `shortcuts.rs`.
    Tests: `blocks_tests.rs` (Mono, Delete), `media_tests.rs` (pasted picture),
    `select_tests.rs` (keys with a document open; fails without the hook).
  - Checked in the real app: a Mono paragraph and the new menu. Screenshots sent to Adriel.
  - Review caught and fixed: "Monotype Corsiva" counted as monospaced; "Default" showed checked for
    a block with another font of its own.
  - Not yet: in the browser an image-only clipboard is not pasted into a document (the browser sends
    only the key); the handle menu does not open upwards near the bottom.
- G13.8, Docs polish, first pass (2026-11-13): headings stand apart from what is above them (more room
  over a heading 1 than a heading 3), and callouts, quotes and decisions keep a little away from their
  neighbours. The canvas toolbar no longer floats over an open document. A callout without an icon of
  its own shows a drawn "i" in a ring (the light bulb emoji drew as an outline). An empty document
  offers "Start with" chips under its hint: Text, Heading 1, To-do list, Table, Image, Frame or
  component. The `/` and `@` lists and the list of layers open above their line when there is no room
  below.
  - Code: `crates/ui-egui/src/game/docs/{blocks,editor,slash,embed}.rs`; the toolbar in the existing
    `app.rs` hook. Tests: `blocks_tests.rs` (empty document), `slash.rs` (where a list opens).
  - Checked in the real app: the briefing with headings, the empty document, `/` near the bottom.
    Screenshots sent to Adriel.
  - Not yet: the right panel still shows the canvas' page properties while a document is open (that
    panel is another session's area); Up/Down step over tables, images and embeds.
- G11.6, the bow (2026-11-13, Adriel's changes): a click shoots from the hip, holding aim goes over the
  shoulder with a crosshair in the middle of the screen, and the shoulder button swaps sides.
  - Hip shot: a left click alone with the bow turns the hero to where the camera looks and shoots after
    a quick 0.18 s draw (no aim mode, no crosshair).
  - Aim mode (`tps/combat.rs`, new action `aim`: right click, controller LT): only with the bow chosen;
    the camera eases in over the right shoulder (1.9 m behind, 1.5 m up, 0.65 m to the side: the hero on
    the left of the screen), the hero walks at aim pace facing the camera, the bow up with an arrow
    nocked (new clip `bowAim`). A click there draws from the nocked pose (0.35 s) and shoots; a click
    during the follow-through shoots next. Letting go of aim mid-draw drops the shot; a roll, a climb or
    a fall ends aim mode and it comes back after.
  - Shoulder swap (new action `shoulder`: mouse 4 and 5, controller RS): the camera eases across to the
    other shoulder (`tps/camera.rs`, interpolated between steps like the hero). Both are in the controls
    panel; files made before them play the default keys, less any key the file already uses.
  - Where arrows go (`tps/aim.rs`): a ray from the camera through the middle of the screen, starting past
    the hero, to the first foe, solid or ground (80 m); the arrow leaves the hand aimed a little high so
    its drop brings it onto that point.
  - The crosshair: a small light dot with a dark ring, drawn by the game under the screens, only in aim
    mode, fading with the camera. `mirando` is true in aim mode. "Crosshair when aiming" under the Game
    picker (command `game.crosshair.set {visible}`, undoable, saved in the file) hides it for a UI that
    draws its own.
  - Code review (high) caught and fixed: aiming right after a hip click lost that shot; old files fired
    the default aim keys over their own inputs; the crosshair ray ran every step; the controls panel
    rebuilt the default settings every frame. Each has a test or a guard.
  - Tests: `tps/bow_tests.rs` (hip shot, aim mode, crosshair hits near and far, easing in and out,
    shoulder swap, no aim without the bow, roll, junk camera), `engine/src/game_kind_tests.rs` (the
    crosshair command, the new keys), `game/tps.rs` (crosshair and `mirando`), `game/input.rs` (default
    keys).
  - Checked in the real app on a scratch file: aim mode over the right shoulder, the crosshair on a
    dummy and the arrow hitting it (45 → 20), the swap to the left shoulder (by the controller's RS:
    the control channel cannot send mouse 4/5), the camera easing back, a hip shot.
  - Still to check: in the browser, that mouse 4/5 do not also move the page back or forward (eframe
    already stops the right-click menu). Over the right shoulder the raised bow is mostly hidden by the
    hero's head (seen clearly from the left shoulder): a pose tweak for the feel pass.
- G11.6, the rest (2026-11-13): the camera eases back behind the hero, tree crowns fade out of its way,
  the feel pass and the browser check.
  - Camera (`tps/camera.rs`): after 2.5 s with no camera input, no steering and no aim mode it eases
    back behind the hero and to its usual height on a critically damped spring (about 2 s, starting
    gently, the short way round, drawn between steps). Any camera input restarts the wait; it never
    turns while the player steers.
  - Something between the camera and the hero still pulls it in at once (G11.4); it now eases back out
    (5 per second) instead of jumping.
  - Jumps and falls: the view's height trails the hero's on a spring (at most 1 m), so a jump moves the
    hero up the screen instead of bobbing the view; on the ground, a ladder or a wall it springs back,
    so hills keep the hero in the middle of the screen.
  - Crowns (`Prop::crown_in_the_way` in `tps/props.rs`, `fade_crowns` in the renderer, `prop_fragment`
    in `tps.wgsl`): a pine or oak crown on the line from the camera to the hero thins to a fine
    screen-door pattern (at most 85% of its pixels gone) and the hero shows through; its shadow stays.
    It fades smoothly with the distance from that line; only tree batches that changed are uploaded.
  - Bow, seen in play: over the right shoulder the hood hid the bow. The ready and draw poses hold it a
    little to the right and the aim camera now sits 1.0 m to the side (was 0.65) and 1.6 m up (was
    1.5), so it shows on both shoulders; the string hand waits behind the grip instead of sticking out.
  - Crossfades: G11.3's are kept (strikes fade in under 0.1 s on purpose, so a hit lands when pressed).
  - Browser (`game/browser_buttons.rs`): while a game plays (and half a second after) the page cancels
    the browser's own action for mouse 4 and 5 (press, release and auxclick), so they swap the shoulder
    instead of going back or forward; the editor keeps the browser's behaviour.
  - Checked in Edge (1256x708): the third-person game runs at the display's 200 fps, every frame under
    5.2 ms; every mouse 4/5 event is cancelled while playing and none in the editor. Budgets: 116,896
    triangles drawn plus 32,374 in the shadow map (limit 250k), 33 draw calls (limit 150), 18.9 MB of
    GPU memory on the desktop and 6.9 MB in the browser (limit 40 MB). The release wasm is 65 MB before
    wasm-opt and compression.
  - Not yet: a real mouse 4/5 click in the browser (automation cannot press them, and some mice send
    back and forward as keys through their driver, which no page can stop); the string hand dips a
    little mid-draw (keys blend angle by angle); in aim mode the crown test uses the line to the
    crosshair point, beside the hero. The installed copy comes with the batch install of this round.
  - Tests: `tps/camera_tests.rs` (10), `bow_tests::over_either_shoulder_the_head_never_hides_the_bow`,
    and the renderer's `tree_crowns_are_flagged_…` and `the_crowns_in_the_way_fade_…`.
- G11.5, rest (2026-11-13, "continue todos os trabalhos"): foes, damage, arrows, and the variables
  and events the designed UI uses.
  - Foes (`tps/foes.rs`): three training dummies in a row 8 m in front of the start and five husks
    around the valley (placed on dry, flat, open ground). A husk sees the hero at 16 m, walks over
    (1.5 m/s, never into the river, at most 26 m from home), winds up 0.7 s with its arms raised, then
    hits for 15 with a push if the hero is still in reach in front of it; a hit staggers it and loses
    the wind-up. Dummies wobble. Broken foes fly apart and come back (dummies 4 s, husks 14 s); husks
    walk home while the hero is dead. The hero is pushed out of foes (no walking through them).
  - Strikes land once each in the middle of the swing (sword 18/18/28, spear 26 reaching 2.9 m, club 36
    with a big push). The bow, drawn 0.35 s or more, shoots an arrow (`tps/arrows.rs`) where the camera
    looks: 32 m/s with a little drop, 25 damage, stuck in solids and the ground for 6 s, at most 16.
  - Health (`tps/damage.rs`): 100; a fall over 4 m without a roll hurts 6 per metre; a hit knocks back
    and flinches (not over a weapon draw or the drawn bow); at 0 the hero falls and lies there (the fall
    plays even when a death screen pauses the game); Enter respawns at the start, weapon kept.
  - Events and variables: `vida-mudou`, `tomou-dano`, `vida-zero`, `renasceu`, `atirou`,
    `inimigo-morreu`. A third-person file's Game collection adds `stamina`, `staminaMax`, `escalando` and
    `mirando` (`arma` starts as "Sword"); Play publishes vida, vidaMax, ultimoDano, stamina, staminaMax,
    agachado, escalando, mirando, atacante and arma (`game/tps.rs` `variables`). Game bars can follow
    `stamina`.
  - No third-person starter HUD (Adriel's choice: his own UI reads the variables and events).
  - Drawn (`renderer/tps/foes.rs`): faceted husks with two orange slit eyes (their only emissive), straw
    dummies on posts, a white flash and a lean on a hit, pieces when broken, arrows with a fletch.
  - Code review (high) caught and fixed: the hero walked through dummies; a hit during a weapon draw left
    the weapon on the back (and dropped the drawn bow's pose); a first-person stamina bar followed the
    reserve ammo; broken arm pieces sank into the ground; a death screen that pauses froze the hero
    standing; publishing the variables allocated every frame. Each has a test.
  - Tests: `tps/combat_tests.rs`, `renderer/tps/tests.rs` (foes and arrows), `game/tps.rs` (the bridge),
    `engine/src/game_kind_tests.rs` (the variables, a stamina bar).
  - Checked in the real app on a scratch file: a HUD bound to the variables, a dummy broken by the sword, a husk hitting
    (100 → 85), the death screen with the hero lying down, Enter respawning, an arrow hitting a dummy.
- G11.5, first part (2026-11-12, with G11.4, same request from Adriel): weapons and strikes.
  - Weapons (`tps/combat.rs`): 1–4 pick sword, spear, club, bow (drawn from the back; the same key again
    puts it away; also in the air; a key pressed mid-strike counts when the strike ends); click strikes
    (drawn at once if on the back): three sword strikes chain when clicked in time, the spear thrusts, the
    club swings; a strike slows the hero, lunges a little and keeps the facing; the bow draws while the
    button is held (walk pace, facing where the camera looks) and shoots on release. Nothing is hit yet.
  - Input: `Input::weapon` (`game/input.rs`, 1–4); the attack is the existing "shoot" binding. The Play
    help line lists both. `inspect` shows `strike` and `aiming`.
  - Code review (high, twice) caught and fixed: an attack during the sheathe moved the sword to the back
    mid-swing; a weapon key during a strike or a jump was lost; a strike cut short by walking off an edge
    kept playing its swing in the air. Each has a test.
  - Tests (`tps/movement_tests.rs`): the sword combo, weapon keys and the bow; the three fixes above.
  - Checked in the real app: sword combo, 2 spear, 3 club, 4 bow (held: aiming, released: shot); sheathe
    then click keeps the sword in hand; 4 during a club swing switches when it ends; 2 in a jump draws.
- G11.4 (2026-11-12, asked by Adriel after trying G11.3: "the hero walks through things, does not
  climb, does not attack"): movement and camera.
  - Collision (`tps/collide.rs`): the hero is a standing cylinder; the world's solid boxes push it out
    and cancel the part of its speed that runs into them; their tops are ground (it stands on crates,
    the tower's base, the wall's top), also after a long fall; a step of 0.3 m is walked up; downhill it
    keeps its feet on the ground instead of hopping.
  - Controller (`tps/controller.rs`, rewritten): jump with 0.12 s of coyote time and a 0.12 s buffered
    press; Ctrl rolls (a dodge, 15 stamina), and Ctrl just before landing turns the landing into a roll;
    a fall of more than 7 m without it knocks the hero down (knockdown, then get-up; damage comes with
    G11.5); walking into a ladder grabs it (W/S up and down, Space lets go with a small push, off the top
    onto what is behind when there is room, off the bottom onto the ground); walking into a ledge, crate
    or block 0.45–2 m high mantles onto it; walking into the rock wall climbs it on both axes (W/S, A/D;
    what stands in front of it, like the broken pillar, stops the hero) and costs stamina (it lets go when
    spent); running costs stamina (back after 0.8 s; spent out, it jogs until 25).
  - Camera: stops short of solids and hills between it and the hero.
  - Input: `Input::roll` (`game/input.rs`): "roll" reads the file's binding when it has one, else Ctrl or
    the controller's X. `inspect` shows `action` and `stamina`.
  - Code review (high, twice) caught and fixed: Space on a ladder or the wall also fired a full jump
    (coyote time from before the grab); a fall faster than 18 m/s went through crate tops; climbing the
    wall sideways went through the broken pillar; the top of a ladder or wall could pull the hero into a
    box behind it. Not fixed (small): the default Ctrl roll also fires when Shift changes while Ctrl is
    held, because egui gives no "Ctrl went down" event; fixing it needs last frame's modifiers through
    the upstream Play hook.
  - Tests (`tps/movement_tests.rs`): never inside a solid while walking every way from the start; a wall
    stops the hero; every ladder of the valley climbs to the top; down and off a ladder, jump lets go with
    only a small push; the rock wall climbs to the top, costs stamina, and sideways stops at the pillar;
    every ledge, crate and block with room on top is mantled onto, and landed on from up to 30 m; roll;
    hard fall knocks down unless rolled; buffered jump; the camera stops in front of a wall.
  - Checked in the real app: walked to the crate by the start and climbed it, jumped off; trunks and
    walls stop the hero; Ctrl roll; the tower ladder (Space off it rises 0.17 m); on the wall, sideways
    stops at the broken pillar. Seen: the camera goes into tree crowns (only trunks are solid) — G11.6.
- G11.3 (2026-11-11): the third-person hero and its animation. An 18-bone rigid-part skeleton
  (`crates/game/src/tps/rig.rs`: pelvis, spine, chest, head, two cloak bones, arms, legs; `Pose` holds
  a rotation per bone and a root offset), an original faceted hooded adventurer with a cloak, belt, strap
  and boots (no emblems; `renderer/tps/hero.rs`, under 3000 triangles) and four weapons (sword, spear,
  club, bow) held in the hand or worn on the back. A clip format (`tps/clip.rs`: keyed bone angles and
  root offsets, smooth Catmull-Rom or eased keys, loop / once / hold, full-body or upper-body layers) and
  all 26 clips of the spec authored in code (`tps/clips.rs`): idle, walk, jog, run, crouch idle and walk,
  jump up, fall, land, land roll, ladder and wall climb, mantle, three sword strikes, spear thrust, club
  swing, bow draw and shoot, hit, knockdown, get up, die, weapon draw and sheathe. The animator
  (`tps/animator.rs`) blends the six locomotion cycles by speed and crouch on one shared phase, goes to
  jump / fall / land from the controller's grounded state and vertical speed, crossfades every change from
  the pose on screen (no pops), and adds lean into turns, a pitch on speed changes, head yaw and nod, and
  a cloak that flares with speed and flutters. It runs in the fixed 60 Hz step and is drawn interpolated.
  `HeroPose` carries the skeleton, tilt, weapon, bow draw and clip. Debug builds preview clips in Play:
  F6 / Shift+F6 next / previous clip (name top left, camera closer), F7 ends it.
  Tests (`tps/animation_tests.rs`, `tps/rig.rs`, `renderer/tps/hero.rs`): blend weights sum to 1 at every
  speed and crouch; crossfades are continuous step by step; each clip loops or ends as declared; bone
  count and mesh budget; feet stay on the ground in the cycles; junk input.
  Checked in the real app on a scratch Third person file: every clip previewed from the front and the
  side, weapons along the forearm in the strikes, and held W (jog 5 m/s), Shift+W (run 8.5), release
  (settles to idle), C and C+W (crouch idle and crouched walk 2.4), Space (jump up, fall, land) with
  bursts of screenshots: legs alternate, the cloak swings, no jumps between frames. Not checked: walk
  (light stick only), a controller, the browser beyond `cargo xtask wasm`.
- G11.2 (2026-11-11): the third-person world. `crates/game/src/tps/` gets `terrain.rs` (an 80 x 80 cell
  heightfield, 2 m cells, made from integer-hash noise and smoothstep only, so it is bit-identical on
  wasm: a hill start in the south, a cliff drop, a river valley, plateaus with ruins, a waterfall at x=-44),
  `props.rs` (prop kinds with their solids and climb tags), `layout.rs` (everything placed on it: trees,
  rocks, ruined arches and pillars, the watchtower with a beacon, mountain and keep cards outside the
  map) and the rewritten `world.rs`. `World::ground_height` reads the very triangles that are drawn;
  `spawn`, `solids`, `climbables` (ladders, mantle blocks, a climb wall, for G11.4), `beacon`, `river`,
  `in_water`, `grass_cover`, `walk_limit` and `checksum` are the boundary. The renderer
  (`renderer/tps/`: `world`, `props`, `grass`, `sky`, `scene`, `gpu`, `shapes`, `tps.wgsl`) draws the
  ground and one-off pieces in one buffer, props instanced (one draw per kind, shadow too), grass as
  instanced tufts of 3 blades with the wind, the distance fade and the bend away from the hero done in the
  vertex shader (`grass_vertex`), the river and waterfall as emissive strips with a moving glow
  (`water_fragment`), and a thin eclipse ring with a halo in the sky; the beacon is the scene's one point
  light. Measured by the tests: 88k triangles drawn, 32k into the shadow, 32 draw calls, 19.6 MB of GPU
  memory on desktop and 7.0 MB with the 1024 shadow on web, 52 KB of world data in RAM.
  Checked in the real app on a scratch Third person file: Play shows the valley, ring, tower, ruins and
  trees; W walked over the ground at its height; the grass sways, bends away from the hero, fades with
  distance; trees, rocks and the hero cast shadows; the first-person arena looks exactly as before. Not
  checked: the waterfall and river up close, a controller, the browser beyond `cargo xtask wasm` (it
  compiles; its size growth was not measured), a slow GPU.
  The camera can still end up inside a tree or a pillar (G11.4 owns the camera).
  Failing test that is G11.3's: `renderer::tps::hero::tests::the_hero_is_drawn_where_it_stands_with_finite_vertices`
  assumes the ground is at y = 0 and says "feet on the ground: 8.78" now that the valley has hills. It
  should compare with `World::ground_height`.
- G11 clean look (2026-11-11, Adriel's change to the spec: the third-person game must look clean, not
  like the grainy first-person arena). The whole look is one struct, `TpsLook`
  (`renderer/tps/look.rs`), applied by `paint`; the first-person look is untouched and could take
  another `TpsLook` later. What it sets and does: no pixel-noise textures (every surface is its tone's
  flat colour, the project's greys stay the palette; the hero takes its tones from the same theme), no
  random facet or tuft shades (the ground tone depends on the slope only), a smooth sky gradient
  (a dome shaded by view direction: `sky_fragment`) that is also the fog colour, the picture stored
  sRGB-encoded so dark gradients have no steps, soft shadows (a 4 x 4 filter of a bilinear comparison
  sampler, 1.5 texels wide, no acne or dither), bloom still only from the emission buffer, and edge
  smoothing by a cheap luma-edge filter (FXAA's idea) in the composite pass. Multisampling was not
  used: the scene has three targets, so 4x would add well over 100 MB at 1440p and a resolve per target;
  the filter costs no memory and works on WebGL2. Neither shader had grain or dither already (checked
  `scene.wgsl` and `post.wgsl`). Hooks (our renderer files, small): `Uniform.look` (x shadow softness,
  y edge smoothing; 0 keeps the arena's behaviour) in `renderer/mod.rs`, `scene.wgsl` (the soft
  filter behind `look.x > 0`), `post.wgsl` (`smooth_edges` behind `look.y`) and the frame colour format
  in `renderer/gpu.rs`. Checked in the real app: the valley, shadows and sky are smooth, the arena looks
  as before. Not checked: the browser build beyond `cargo xtask wasm`; a slow GPU (the shadow filter
  is 16 taps a pixel).
- G11.1 (2026-11-11): which game a file plays. `GameSettings::kind` (`figcraft_doc::game::GameKind`: First
  person, the default, or Third person; older files read as first person and are saved byte for byte as
  before); the undoable command `game.kind.set {kind: fps|thirdPerson}` (`cmd/game_kind.rs`); the "Game"
  dropdown first in the Prototype tab (nothing selected); a new design file (File ▸ New, the + tab, Home)
  shows a "Choose the game" card with two choices (Esc or the X keeps first person; programmatic
  `file.new` never shows it); Play runs the chosen game. Third person is a **placeholder** that proves
  the path: `crates/game/src/tps/` (fixed 60 Hz step, flat ground with scattered blocks, a faceted
  capsule hero moving 360° relative to the camera with acceleration and smoothed facing, jump, an orbit
  camera turned by mouse and right stick on its own, hero centred, drawn between two steps), drawn by the
  same renderer, theme, fog, key light and shadow (`renderer/tps/`). Input is the file's own bindings
  (WASD, mouse, Space, Shift, C, left/right stick, A). The first-person game is unchanged.
  Checked in the real app on a scratch file: the + tab showed the card, "Third person" set the Game
  dropdown, Play drew the hero and the ground with the same shadow and fog, W walked 5 m/s, the mouse
  turned the camera with the hero staying put and centred, W then went the way the camera looked and the
  hero turned to face it, Space jumped and landed; switching the dropdown back to First person and
  pressing Play gave the usual arena. Not checked: a controller (the same input path), the browser build
  beyond `cargo xtask wasm`, 60 fps on an iGPU.
  File ownership for the next phases (so G11.2 and G11.3 can run side by side without touching each other):
  - G11.2 World owns `crates/game/src/tps/world.rs` (+ new files for terrain, props, climb tags) and
    `crates/ui-egui/src/game/renderer/tps/world.rs` (+ new files). It keeps `World::ground_height`,
    `World::objects` (or replaces it by a mesh the renderer batches) and `World::spawn` as the boundary.
    It may add grass/terrain pipelines in `renderer/gpu.rs` (the `statics(third_person)` switch).
  - G11.3 Hero and animation owns `crates/game/src/tps/hero.rs` (`HeroPose`: the input of the rig; add
    fields it needs, such as lean or a clip time) plus new rig/animation files in `crates/game/src/tps/`,
    and `crates/ui-egui/src/game/renderer/tps/hero.rs` (+ new files). It draws from `HeroPose` only.
  - G11.4 Movement and camera owns `tps/controller.rs` and `tps/camera.rs`; G11.5 adds its own files.
  - Shared and small: `tps/mod.rs` (the `Tps` struct, `Frame`) and `renderer/tps/mod.rs`: change them
    only to add a field or a call.
  - Not done yet in G11.1, on purpose: the game's own variables, events and bindings (third person
    still reads the first-person bindings and leaves `vida`, `municao`… at their starting values), the
    cards' still renders (they are small drawings made of lines), collision with the blocks, sound.
- G9 (2026-11-11): an opaque inside stroke the colour of what lies behind a shape (a dark ring on a dark
  frame) no longer shows a thin light line along its outer edge: the fill stops a pixel inside the
  stroke instead of on the same curve (rectangles, rounded rectangles, ellipses; `render/covered.rs`
  `fill_under_stroke`, tests in `render/stroke_edge_tests.rs`). Centre and outside strokes never had it.
  Dashed, per-side, translucent, blended, gradient strokes and other shapes draw as before.
- G0.1 (2026-11-03): `crates/game` (`figcraft-game`, pure simulation, L2) with the game's fixed
  60 Hz clock (`Game::advance`, `FixedClock`); `crates/ui-egui/src/game/` with `Play`, which
  drives the game from egui's frame time. Not shown in the app yet (Play mode is G1).
- Branding (2026-11-03): the app shows "Graybox by INDIRECT®" (window title and Windows file
  properties; "Graybox" in the Home wordmark and Help ▸ About Graybox). About credits FigCraft.
  Code in `crates/ui-egui/src/game/brand.rs`.
- Audit (2026-11-03): the big "feat: add graybox" commit (32b0bc22, another agent) brought most of
  G1–G6; checked in the app (Play scene, HUD bound to variables) and ticked in PLAN.md.
- G4 rework (2026-11-03): no screen roles. Any frame is a game screen; opening, pausing and
  freeing the cursor are ordinary prototype interactions. Pause game / cursor actions run with an
  overlay are undone when it closes (`game::Play::settle`). Game settings (controls, events,
  sounds, share, example screens) moved from a floating window to the Prototype tab with nothing
  selected. The starter kit's HUD, Inventory, Pause, Map and Death are examples built from plain
  interactions (`cmd::game::example_interactions`); `examples/game-starter.figcraft` regenerated.
- G5 (2026-11-03): sound checked end to end on desktop (import, Play sound from a key trigger in
  Play, no errors). Added the player's own Volume slider in Play, bottom right while the mouse is
  free; it scales every sound on top of the file's master, group and sound volumes and is kept
  for the app run. `cargo xtask wasm` passes.
- G6 (2026-11-03): components carry their behaviour. Instances already played their main's
  interactions (sounds, game events); "Play animation" now aims at the instance's own copy of
  the layer (`cmd::game::aim_animations_at_instances`, via each layer's `source`), so a button
  that pulses its glow pulses the hovered button, not the main component.

- G4 navigable menus (2026-11-03): any auto layout frame (list, row, grid) can be switched on as
  "Navigable menu" in the Prototype tab (`game.menu.set`, stored in `GameSettings::menus`). In
  Play, focus moves with arrows/WASD/D-pad/left stick and the mouse, holding repeats (0.4 s, then
  every 0.12 s), Confirm (Enter/Space/A) runs the item's On click (or On press), Back (Escape/B) closes the
  overlay. A wrapping vertical layout navigates like a grid (↑↓ in a column, ←→ across).
  Items that are instances of a set with a `State` property show `Focused`/`Pressed`;
  others get an orange outline. Navigation math in `figcraft_game::menu`, focus in
  `ui-egui/src/game/menu.rs`, applied by `present/game.rs`. Starter kit: Button, Tab and Grid
  cell are State sets; the Inventory grid, Pause buttons and library List/Grid are menus. Checked
  in the app (Pause list with ↓, Inventory grid with the D-pad). Spec and plan in `docs/game/specs/`.
  Fix (2026-11-04): the mouse finds menu items through layers drawn over the menu (a monitor
  bezel image covered the whole screen and hid the items from the pointer).
- G9 CRT effect (2026-11-06): new effect type `crt` (`figcraft_doc::Crt`, our `doc/src/crt.rs`),
  a backdrop effect drawn like glass by our `render/src/crt.rs`: bulge, red/blue split, glow,
  box-filtered scanlines with bleed, phosphor columns, vignette, brightness, all in the layer's own
  coordinates. A render with a visible CRT in view on its page is drawn in one piece (no bands),
  canvas patches redraw CRT layers whole, and its backdrop reads clamp at a cut view's edge; the CRT clears its shape on the surface below as far as its picture
  will not cover it, so in Play (transparent frame) the unbent layers never show. In Play it bends the UI layers only, not the 3D scene.
  Figma and Vector Drawable exports leave it out with a warning. Checked in the app: canvas,
  zoomed to 30 % and 300 %, Play. Spec and plan in `docs/game/specs/2026-11-06-crt-effect-*`.
- Play never waits for a heavy screen (2026-11-06): a full-screen CRT took ~460 ms a redraw and
  froze the game on every HUD change (a shot with ammo, a hotbar slot). The CRT now shades rows
  in parallel, blurs its glow at half/quarter size and reads one channel per split (~140 ms), and
  Play redraws a changed screen off the UI thread (`game/frames.rs`): the last image shows until
  the new one is ready, newest request wins. The browser draws at once, as before.
- G9 Unity Live Link run in a real Unity (2022.3.39f1, Personal licence, 2026-11-10): a synthetic
  screen (9-sliced panel with stroke and radius, gradient shape, texts left/centre/right/middle,
  constraints left/right/centre/stretch/scale, three levels of nested frames, one translucent
  layer) exported by `figcraft-cli run`, imported in batch mode with the new
  `GrayboxLiveLink.ImportBatch` (`-executeMethod`, `-grayboxFolder`, optional `-grayboxScene`), and
  the Canvas rendered to PNG through a camera: it matches Graybox's render (only the font differs:
  Unity has no Inter) both at the design size and with the screen made larger (anchors act as
  Graybox's constraints). Both text paths (TextMeshPro, legacy Text) import clean; a second export
  after edits (move, recolour, text, rename, delete, add, fill removed) updates in place with no
  duplicates. Found and fixed: Watch never fired (Mono's `FileSystemWatcher` filter `layout.json`
  does not match files in sub-folders: now watches all files and picks `layout.json` by name);
  opacity was applied twice (sprite and Image colour: now the sprite is exported opaque and the
  layout's opacity becomes a `CanvasGroup`, which the layers inside inherit); auto-width texts
  wrapped in Unity's wider font (the export now carries `text.autoResize`; auto width stays on one
  line); a layer that lost its fill kept its old Image; the package had no `.meta` files (a
  `GrayboxNode` in a scene is referenced by its script GUID, so those are committed). Not tried:
  the window's buttons by hand (the editor opens the window and its Watch runs, headless).
- G9 Live Link prepared for the Unity 6 (6000.3) project of a collaborator, and for pixel art: a
  "Pixel art (no smoothing)" switch in the window (`GrayboxLiveLink.PixelArt`: Point filter, no
  compression); `FindFirstObjectByType` under `UNITY_2023_1_OR_NEWER`. Compiled against 2022.3.39f1
  (TextMeshPro, legacy Text, and the 2023+ branch); NOT run in Unity 6 (not installed here), and
  `enableWordWrapping` may warn there (see the package README).
- G10.1 (2026-11-11): chat with Claude. A speech-bubble button right after Play (`Icon::Chat`, drawn
  in code) toggles a floating Claude panel (bottom right of the canvas, left of the Design panel;
  resize by dragging its top-left corner): messages with small Markdown, a one-line trace of what
  Claude does, Send (Enter; Shift+Enter is a new line), Stop, New chat, per-file conversation kept in
  memory. Code in `crates/ui-egui/src/game/claude/` (`events` stream-json parser, `runner` spawns
  `claude -p … --output-format stream-json`, `discover` finds `claude` and `figcraft-cli`, `state`,
  `panel`, `markdown`, `guide` = the Graybox system prompt, `control` = the port). Command id
  `game.claude.toggle`. The browser build shows the button and says the chat needs the desktop app.
  Checked in the real app on a scratch file with a **stand-in `claude.exe`** that speaks stream-json
  and drives the real `figcraft-cli mcp --attach`: "create a 400×300 frame named Menu with a centred
  title" made the frame and title (the agent avatar showed), "make the title orange" (a second
  message, `--resume`) changed that same title to #FF8800, Stop ended the process tree and said
  "Stopped.", and the real `claude` printed the sign-in message in the panel (his login had
  expired). After he signed in again, the same three steps were run with the **real Claude** (2026-11-11,
  scratch file): it made the Menu frame (auto layout, dark navy, bold white "Menu" title centred) and
  said what it did; "make the title orange" changed that same Title to #FF8A00; Stop ended
  `claude.exe` and its tool server (no `figcraft-cli` left) and showed "Stopped.". The first reply
  takes about 15 s to start ("Starting…").
  Part 2 (G10.2 icons) is not built; the runner takes extra image paths (`Turn::images`) and returns
  `Event`s, which is what it will use.

- G16.1 (2026-11-12): pixel art core and drawing. Plan: pure crate first (canvas, raster, brush and
  fill, sprite model, storage in plugin data), then the engine commands, the sharp render hook, and
  last the Pixel mode editor on the canvas. Built:
  - `crates/pixel` (L2, pure): `Canvas` (RGBA, max 1024 a side), raster lines/rects/ellipses
    (Bresenham, Zingl), pixel-perfect strokes, square/round brushes 1–64, mirror axes on half
    pixels, tile wrap, bucket fill (contiguous or global, tolerance), the `Sprite` model (layers,
    frames, tags, palette) and its store: sprite JSON under `graybox.pixel`, one PNG cel per
    `graybox.pixel.cel.<layer>.<frame>`. The layer's image fill is the flattened frame 0, so exports,
    Figma files and older Graybox builds still show the art.
  - Commands `pixel.create`, `pixel.stroke`, `pixel.shape`, `pixel.fill`, `pixel.clear`, `pixel.pick`,
    `pixel.get`, `pixel.set`, `pixel.mode` (`crates/engine/src/cmd/pixel.rs`, tests in
    `pixel_tests.rs`, all in the junk sweep). Each stroke is one undo step.
  - Render: a pixel layer is drawn with nearest-neighbour sampling (`crates/render/src/pixel.rs`),
    sharp at any zoom, in the canvas, exports and Play.
  - Pixel mode (`crates/ui-egui/src/game/pixel/`): "Pixel" in the mode switcher, double-click a pixel
    layer, or Edit pixels in the new Pixel art section of the Design panel. A tool pill replaces the
    toolbar: Pencil B, Eraser E, Bucket G, Eyedropper I (Alt holds it), Line L, Rectangle U, Ellipse
    Shift+U; two colours (right button draws the second, X swaps), brush size [ ] and shape, Pixel
    perfect, Filled, Contiguous, Mirror X/Y (pink axis handles to drag), Tile, Grid (shows from 6
    screen px per art pixel), Done/Esc/Enter. Shift-click draws a line from the last point. Over the
    sprite: checkerboard for transparency, live preview of the stroke, brush outline with its mirror
    images. With no pixel layer selected, Pixel mode makes a new sprite by dragging (or a click / the
    Create button uses the size in the pill). A stroke released off the canvas still lands.
  - Checked in the real app on an Untitled document: sharp at 100 % and 293 %, grid and checker,
    Pixel art section, the pill, a mouse stroke with one "Draw pixels" undo step, handles hidden.

- G16.2 (2026-11-12): selection, transform and colour. Plan: pure pieces first (selection mask,
  transforms, palette files, sprite layers), then the commands, then Pixel mode and the panel.
  Built:
  - `crates/pixel`: `select::Mask` (rect, lasso polygon, magic wand contiguous or global with
    tolerance, add/subtract/intersect, invert, move, outline edges merged into runs, stored packed
    under `graybox.pixel.selection`), `transform` (move, flip, quarter turns, outline, replace colour,
    copy/paste, clip to the selection), `palette` (`.gpl` and `.hex` read and write), sprite layers
    (add, remove, move). Every drawing command keeps to the selection when there is one.
  - Commands `pixel.select`, `pixel.transform`, `pixel.outline`, `pixel.replaceColor` (one sprite or
    `ids`, every layer and frame), `pixel.copy`, `pixel.paste` (a PNG or any layer drawn at the
    sprite's scale, at most 1024 art pixels a side), `pixel.layer.add/delete/set/move/merge`,
    `pixel.palette.set/export` (`crates/engine/src/cmd/pixel/edit.rs`); in the junk sweep.
  - Pixel mode: Replace colour R (paints only over the second colour), Marquee M, Lasso Q, Magic
    wand W, Move V. The pill groups Line/Rectangle/Ellipse and Marquee/Lasso/Wand in one button each
    (a corner mark; a click on the group in hand takes the next tool). Shift adds to the selection,
    Alt takes away, both keep the overlap. Marching ants; the Move tool and the arrows (Shift: 10)
    move the selected pixels; Flip H, Flip V, Rotate and Outline buttons with the selection tools.
    Ctrl+A / Ctrl+D / Ctrl+Shift+I select all, none, invert; Ctrl+C / X / V copy, cut and paste
    pixels (also as a picture on the system clipboard); Delete clears; Esc lets go of the
    selection first, then leaves.
  - Design panel: while a sprite is edited, the Pixel art section lists its sprite layers (eye,
    pick the one drawn on, opacity, up, down, merge down, delete, +) and the palette (the sprite's
    colours, Load/Save `.gpl`/`.hex`, then the file's colour styles and colour variables: click
    takes the first colour, right click the second). New section "Pixel colors" under Selection
    colours: the colours of the selected pixel layers (also inside selected frames); a click opens a
    picker beside the panel and Replace swaps that colour everywhere in those sprites (one undo).
  - Checked in the real app on an Untitled document: marquee and wand selection with marching ants,
    a Move tool drag, the sprite layers and palette in the panel, Pixel colors replacing a colour.
- G16.3 (2026-11-12): pixel art for game UI. Plan: the pure smart resize first (worked examples),
  then the renderer, then the commands (9-slice in art pixels, Pixel text, Pixel button, palette
  swap), then the panel. Built:
  - `crates/pixel/src/resize.rs`: `fit` regrows a frame to any art size by whole pixels: without
    9-slice the middle row and column repeat (Middle, default), the last ones repeat outward
    (Edges) or the sprite repeats (Tile); with 9-slice the corners stay and the edges and middle
    repeat or stretch by whole pixels. Sprites keep `resize`, `sliceFill`, `slicePadding`.
    `transform::swap_colors` swaps several colours at once.
  - Renderer: a pixel layer at another size than its sprite is regrown, never scaled; an instance
    of a pixel component draws its main's pixels (`pixel::source`), so editing the main updates
    every instance. Pixel text (`graybox.pixelText` = art scale): a text layer drawn at one pixel
    per art pixel on its parent's art grid, each pixel ink or not, then scaled up sharp; its
    effects come out pixel-sharp too, its opacity applies to the result.
  - Commands: `game.nineSlice.set` on a pixel layer snaps the cuts to whole art pixels (a new
    slice cuts a quarter of the shorter side), works with auto layout, and gives the cuts as the
    frame's padding; `pixel.set` takes `resize`, `sliceFill`, `slicePadding` and keeps the cuts in
    art pixels when the scale changes; `game.image.toBackground` moves a sprite onto its frame;
    `pixel.text`; `pixel.button` (a component set State=Default/Hover/Pressed: frame with auto
    layout, 9-sliced original art, its cuts the padding, a Pixel text label, hugging);
    `pixel.paletteVariant` (a new variant, Palette=<value>, with colours swapped in every pixel
    layer in it). Both starters are one undo step. Pixel commands refuse an instance.
  - Panel: Pixel art shows "When resized: Middle / Edges / Tile", or with 9-slice "Repeat /
    Stretch" and "Cuts as padding"; the 9-slice section reads a pixel layer's cuts in art pixels;
    a Pixel text section for text layers (on/off, its pixel scale); a "Pixel button" button in the
    New sprite pill; "As variant" beside Replace in the Pixel colors picker when a component is
    selected.
  - Checked in the real app: Pixel button from the pill (three sharp states, a longer label grows
    the button), a sprite resized with Middle, 9-slice and Tile, the Pixel text section, and a
    palette swap made into a variant from the Pixel colors picker.
- G16.4 (2026-11-12): animation. Plan: the pure playback first (`crates/pixel/src/anim.rs`: which
  frame shows at a moment, per tag and direction, worked examples), frame and tag edits on the
  sprite (tags follow inserted and deleted frames), then the commands (`pixel.frame.*`,
  `pixel.tag.*`, `pixel.set {play}`), then the renderer (a pixel layer shows its frame at the
  presenter's time, and the animation clock wakes Prototype and Play), then the timeline strip in
  Pixel mode (frames × layers, durations, drag, onion skin, play) and a "Plays" row in the panel.
  Built:
  - `crates/pixel/src/anim.rs`: `sequence` (a tag's frames in its direction; ping-pong shows each
    end once a turn), `frame_in` / `frame_at` (the frame at a moment from each frame's duration,
    looping, or stopping on the last frame after `repeat` runs). Sprites keep `play` (the tag
    played in Prototype and Play) and tags keep `repeat`; `insert_frame`, `remove_frame`,
    `move_frame` keep tags in step.
  - Commands: `pixel.frame.add {index?, copy?, duration?}` (new or duplicate), `pixel.frame.delete
    {frame | frames}` (one undo step), `pixel.frame.move`, `pixel.frame.set {frame | frames,
    duration}`, `pixel.tag.add / set / delete`, `pixel.set {play}`. The image fill shows the
    played tag's first frame.
  - Renderer: a pixel layer shows the frame its tag is at at the presenter's time; the animation
    clock counts pixel layers, so Prototype and Play redraw when a frame is due (same path as
    animated GIFs).
  - Pixel mode: a timeline strip over the pill (frames across with number and duration, layers
    down with a dot per cel that has pixels, tags as coloured bands), play/stop, previous/next
    (`,` and `.`), new, duplicate and delete frames, one duration for the picked frames, drag a
    frame header to move it, Shift+click picks a run of frames, New tag, a tag row (name,
    Forward/Reverse/Ping-pong, Repeat, Plays in Prototype, Delete tag), and onion skin (the frame
    before in red, after in blue, under the one drawn on). The panel has a "Plays" menu.
  - Checked in the real app: a 4-frame bouncing ball with a ping-pong tag, onion skin, playing in
    the editor and in Prototype (the presented screen redraws as the frames change).
- G16.5 (2026-11-12): export and import. Plan: the pure exporters first
  (`crates/pixel/src/export.rs`: a `PixelExporter` trait over frames already drawn, with PNG, PNG
  per frame, sprite sheet + JSON, GIF and Unity; scale, tag, layers, trim, padding, extrude,
  power of two, layout), then sheet import (`crates/pixel/src/import.rs`: a PNG cut by a grid into
  frames), then the commands (`pixel.export` writes files or returns them, `pixel.import` makes a
  pixel layer), then the Unity screen export marking pixel layers and writing a sheet for animated
  ones, then the Live Link side (C#, through the `unity-livelink` agent, batchmode check), then
  the Export and Import section in the Pixel art panel with presets.
  Built:
  - `crates/pixel/src/export.rs`: `PixelExporter` (frames already drawn + options → files, no
    disk), with `Png` (first frame), `Frames` (`name_0.png`…), `Sheet` (PNG + JSON in the common
    sprite-sheet layout: `frames[]` with `frame`, `spriteSourceSize`, `sourceSize`, `duration`,
    `pivot`, `border`; `meta` with `frameTags`, `slices`), `Gif` (the tag in its direction, its
    repeats, exact colours up to 256) and `Unity` (a sheet whose `meta.unity` says Sprite Multiple,
    Point, no compression, pixels per unit, the tag to play). Options: scale 1–16, one tag, layers
    (hidden ones too when picked), trim (the empty border all frames share, so the pivot holds),
    padding, extrude, power of two, layout (packed: near square and identical frames stored once;
    grid; row). Caps: 8192 a side, 32 M pixels a picture, 64 M pixels a whole export.
  - `crates/pixel/src/import.rs`: a PNG (up to 8192 a side) cut by a frame size into frames, left
    to right then down; empty cells after the last painted one are dropped.
  - Commands: `pixel.export {id, format, dir?, …}` (writes into `dir`, or hands the files back as
    base64 for Claude, the CLI and the browser; in the junk-sweep skip list since it writes) and
    `pixel.import {path | data, frameWidth?, frameHeight?, duration?, scale?, x?, y?, parent?}`
    (a new pixel layer, one undo step). The layer's 9-slice goes into the JSON (slices, borders).
  - Unity screen export (`unity_export.rs`, ours): a pixel layer's entry says `pixel: true`, and an
    animated one also writes `sprites/<id>_anim.png/.json` (`animation`), each art pixel as big as
    on the screen; a sheet too big to make is left out and the still sprite stays.
  - Live Link (C#, through the `unity-livelink` agent): `GrayboxSheet.cs` imports a Graybox sheet
    (Sprite Multiple, one sprite per unique frame, pivot and border, Point, uncompressed, PPU), a
    clip per tag (ping-pong without repeating the ends) and an AnimatorController whose default
    state is the played tag; an `AssetPostprocessor` does it for a PNG + JSON dropped into Assets.
    Screen import: `pixel` layers always import sharp; animated ones get an Animator on their
    Image (the still sprite stays at rest). Checked in Unity 2022.3.39f1 batchmode.
  - Pixel art panel: "Export pixel art" (presets Unity sheet, Sprite sheet + JSON, PNG, PNG per
    frame, GIF; scale, padding, which frames, Packed/Grid/Row, Trim; Export… asks for a folder, the
    browser downloads) and "Import pixel art" (frame size, Import… makes the layer beside it).
  - Checked in the real app: the panel, a GIF and a Unity sheet of the bouncing ball written to a
    folder, a row sheet imported back as a 4-frame layer, a screen with it sent to Unity.
- G16.6 (2026-11-12): polish. Plan: pixel fonts (a pure glyph-sheet → TrueType writer in
  `crates/pixel/src/font.rs`, a text-crate hook so a redrawn font replaces its earlier version, the
  `pixel.font.*` commands, a Font menu in Pixel text), then shade mode (`paint::shade` along the
  sprite palette, `pixel.stroke {shade}`, a pill toggle), then `pixel.paint` and the Claude guide,
  then a measured performance pass, then the guide `docs/game/pixel-art.md`.
  Built:
  - Pixel fonts: any pixel layer can be a glyph sheet (`pixel.font.set {id, name?, chars?,
    cellWidth?, cellHeight?, baseline?, spacing?, off?}`), or `pixel.font.sheet` makes a new one
    (6 × 8 cells, printable ASCII, a faint cell grid and baseline row drawn under half opacity so
    they aren't glyphs). Its first frame becomes a TrueType font (each glyph its painted pixels as
    squares, proportional: painted columns + spacing; an empty cell is half a cell wide) loaded
    under the font's name, so text lays out, wraps and hugs in it like any font. Drawing on the
    sheet reloads the font and re-measures the text that uses it; the app also reloads fonts
    whose sheet changed every frame (open, undo). `pixel.text {font}` sets text layers in it at
    one glyph pixel per art pixel. In Pixel mode a glyph sheet shows each cell's character and
    baseline. Panel: a Pixel font section (name, cell W/H, baseline, gap, characters, "n of m
    drawn"), and a Font menu in Pixel text. The new-sprite pill has a "Pixel font" button.
  - Shade mode (stretch goal of G16.2): a pencil option; the main button moves each pixel it
    covers one colour on along the sprite's palette, the other button one back (once per stroke,
    stopping at the ends, empty pixels and colours not on the ramp untouched). Without a palette
    the ramp is the cel's colours dark to light. `pixel.stroke {shade: ±n}`.
  - `pixel.paint {id, rows, palette, x?, y?, clear?}`: a sprite drawn from rows of characters in
    one undo step (a typo changes nothing), how Claude draws. The in-app Claude guide now explains
    pixel layers, `pixel.paint`, fonts and export; MCP reaches every `pixel.*` command through
    `run_command`, so no new MCP tool (no upstream hook in `crates/mcp`).
  - Performance (ignored timing test `pixel_tests::perf`, 256 × 256, 8 layers, 24 frames, noisy
    art, debug-optimised build): animation clock and sprite parsing 0.01 ms per layer per frame,
    render cache key 0.3–0.5 ms, a frame composed on a cache miss 6–11 ms, font refresh ~0 ms, a
    stroke 19 ms on the frame at rest (was 27–32) and 11–20 ms on another frame: drawing on a frame
    that isn't the one at rest no longer remakes the layer's image fill. No caches added for the
    clock or Pixel text (measured cheap; Pixel text draws at art size, scale² fewer pixels).
  - Checked in the real app: a glyph sheet with P, l, a, y drawn, a text "Play" set in it (sharp,
    hugging 120 × 48), the font loading again after the file was reopened, the cell labels, and a
    shade stroke each way on a 5-colour ramp.
  - Guide: [`pixel-art.md`](pixel-art.md) (pt-BR summary first). Review fixes: one sheet per font
    name (a copied sheet no longer reloads the font every frame; the panel says it is a copy),
    names avoid installed families, `shade` with `erase` is refused, the palette-less ramp keeps
    the most used colours, the glyph guide shows on the first frame only.
- G16 "Done when" check (2026-11-12, real app + Unity 2022.3.39f1 batchmode): a 24 × 24 button
  drawn with the mirror, 9-sliced, hugging a Pixel text label, as a component with Hover and
  Pressed variants each playing a 2-frame tag, its outline recoloured in every state, then sent to
  Unity both as a sheet (`pixel.export` unity: 2 sprites, border 8, Point, a "hover" clip) and on a
  screen (`game.unity.export`). The in-app Claude chat drew a 16 × 16 coin with `pixel.create` +
  `pixel.paint`. Found and fixed: a 9-sliced pixel layer on a screen went to Unity as one sprite
  with its layers baked in (the label cropped into the art); now the sprite is the art alone at
  its own size and the layers follow as children (`unity_export.rs`), checked in Unity (a sliced
  Image with a "Label" Text child, an Animator playing "hover"). Seen, not changed: "Cuts as
  padding" applies when the cuts are set, so turning auto layout on after 9-slice keeps padding 0
  until the cuts are set again or the option toggled.
- G16.8 (2026-11-13): four things Adriel asked for, one commit each.
  - **Pixel button and pixel fonts dropped.** He never asked for either. Gone: the two starters in
    the new-sprite pill, the Pixel font section and the Font menu in the Design panel, the glyph
    sheet itself (`crates/pixel/src/font.rs`), the `pixel.font.*` commands
    (`engine/src/cmd/pixel/font.rs`), the `pixel.button` command and `pixel.text {font}`, the
    per-frame font refresh (`game/fonts.rs`), their tests, the guide entries and the pixel-font
    parts of `pixel-art.md` and the spec. **Pixel text on ordinary text layers stays** — that one he
    wants. An old file that holds a glyph sheet still opens: the key is ignored, the art is an
    ordinary sprite, and a text layer set in the old font falls back to a normal one
    (`pixel_tests.rs::an_old_file_with_a_glyph_sheet_opens_as_an_ordinary_sprite`).
  - **The open sprite is titled above its board** (`game/pixel/title.rs`): while a sprite is open,
    its name sits just above the board's top-left corner in the canvas accent colour, like a frame's
    label. It is pushed onto the engine's own `tools::labels`, so clicking it selects the layer and
    dragging it moves the whole sprite with the canvas's existing rules. Closed, there is no title:
    the layer goes on hugging its pixels, which he likes.
  - **The art no longer jumps when a sprite inside an auto layout is drawn on.** Cause found by
    repro, not by reading: hugging (`board::retrim`) moves the layer on the page to keep the art
    still, and an auto layout puts it straight back, so the shown box changed while the position did
    not — the art shifted on every stroke, and closed it was cut to the wrong box, which read as
    "the edit came back old" or "Esc undid it". Fix: a layer an auto layout places shows the **whole
    board** (no trim, nothing moved); a layer marked absolute hugs as before. Tests:
    `pixel_tests/trim.rs` (two) and `game/pixel/tests.rs` (in a layout across open-draw-leave, an
    edit surviving Esc and reopening, undo taking back only that edit).
  - **The brush shape sits with the brush size** (`game/pixel/pill.rs`): one field reading
    `− n +`, a hairline, then two cells (square, circle) with the chosen one lit on an accent tint,
    tooltips on both halves. `[` / `]` and the shape shortcut still work. He had not found the old
    separate toggle.
  - Checked in the real app on a scratch file (a 16 × 16 "Coin" in a horizontal auto layout next to a
    rectangle): the title over the board, the whole board shown inside the row, a pixel drawn at
    (0, 0) leaving `absoluteBounds` at exactly 188, 116, 96 × 96, the art still there after Esc and
    after reopening, and the new brush field in the pill.
  - Three more the owner asked for the same day, each its own commit:
    - **The sprite's background turns off** (the checkerboard button beside the grid): the empty
      pixels become see-through, so a reference under the sprite can be traced. Only how the board
      is shown while editing — the pixels, the export and the layer in Design are untouched.
      `Editor::background` (remembered like the grid), `draw.rs` leaves the checker quads out, new
      `Icon::Checkerboard` drawn in code.
    - **A vector copied on the canvas pastes in as pixels**: `pixel.paste` grows `clipboard` (the
      copied layers are put on the page, drawn, and taken straight back out inside the one command)
      and `threshold` (default 50 %: alpha under it is left out and the rest comes in solid, so
      there is no feathered fringe; 0 keeps the alpha as drawn). A layer bigger than the board is
      fitted to it instead of refused. Pixel mode's Paste takes the newest copy, pixels or layers,
      by the clipboard's own copy count (`layers_generation`).
    - **Colours in Pixel mode.** The eyedropper reads the whole canvas: a painted art pixel gives
      its own colour, an empty one what is drawn under the sprite, and outside the board whatever
      the page shows (new `pixel.colorAt {x, y}`). The colour picker's own eyedropper works over a
      sprite too (Pixel mode lets a press through while `tool.pick_only` is set), and its colour
      goes to the drawing colour it was opened on, where the file's colour styles and variables were
      already offered. In the panel, while a sprite is open the Fill section is the two drawing
      colours (each opening the standard picker, the style or variable link kept, the header's swap
      button and `X` swapping them) instead of "image 100 %", and "Pixel colors" is now **Selected
      colors**, between Fill and Stroke.

## Decisions
- G20.9 (2026-12-03): no "Apply" button. The measurements show painting itself is light; what was
  felt is the work done once as each stroke ends, and a button would not remove it (each stroke must
  still be stored, one undo step). The tiles a stroke touched come from the boxes the renderer says
  changed while it was drawn (the same ones the screen is brought up to date with).
- G20.8 (2026-12-03): the nesting is the panel's view only, not a change to the document (a painting
  on a shape that cannot hold children stays its sibling, clipped to it). A painting rides on the
  layer `paint_tiles::clip` finds below it whether or not that layer is shown; one on a mask, or with
  nothing below it, stays a row of its own. The search filter keeps its flat list.
- G20.7 (2026-12-03): the last point is per painting (a new layer starts with none) and shared by
  the brush, the eraser and the smudge, as Photoshop keeps one; Shift-drag picks its axis from the
  first 3 points of movement and keeps it while Shift is held.
- G20.6 (2026-12-03): Alt + scroll in Paint mode steps the brush as `[` and `]` do (about 10 % a
  notch, at least 1 px), so the keys and the wheel agree; Photoshop and Procreate grow a brush
  in proportion too.
- G20.5 (2026-12-02), asked by the coordinating session: an old painting is renamed only when its
  name is exactly "Painting W×H" (digits) and W×H is not its pixel size any more; numbers are
  counted over the file's paintings, so two stacks never share "Painting 2".
- G20.4 (2026-12-02), without the owner, Procreate's and Photoshop's way:
  - **Pinned at the top of the Design panel, above Layers**, as Photoshop docks Color above
    Layers; shown only while painting (Paint or the vector pencil), so the design panel is as it was
    otherwise.
  - **"Pin to the sidebar" lives in the picker itself** and the section's X unpins (one place to
    pin, one to unpin). While pinned the pill's colour button shows the Design panel instead of a
    second, floating picker.
  - **The pin is a setting of the person, not of the file** (kept with the brushes' settings).
  - **Only the paint colour is pinned** (one colour, as Procreate's); Pixel mode's two colours keep
    their floating picker.
- G20.3 (2026-12-02), without the owner, Photoshop's and Procreate's way:
  - **A stack is the paintings drawn in the same place**: next to each other in the layers, with
    the same box (on the same shape, frame or part of the page). A pencil line drawn inside between
    them does not break it; any other layer does. Why: a shape can hold paintings at different
    places, and those are not layers of one picture.
  - **A new layer is clear, above the open one, the same box, clip and Resolution**, named
    "Painting N" (Procreate's "Layer N"), and opens.
  - **Merge down merges as it shows** (the upper's opacity, blend mode and clip baked in); the one
    below keeps its own opacity and blend mode. A hidden layer is not merged (refused; Photoshop
    greys it out).
  - **Delete is greyed out on the last layer of a stack** (Procreate keeps one layer); delete the
    shape for that.
  - **Alpha lock and clip are not repeated in the section**: they are already beside Resolution in
    the Painting section and in the Paint bar; a row shows a mark when on.
- G20.2 (2026-12-02), without the owner: a layer exports with what is drawn inside it (its
  clipped paintings and lines), as the canvas shows it (Figma exports a layer alone, but here a
  painting inside a shape is part of the shape, G20.1). The first export row of a layer with a
  painting is at the painting's resolution, not 1× (Procreate exports a canvas at its own pixels).
  Copy as PNG: 2× as Figma, or the painting's resolution when finer.
- G20 (2026-12-02), taken without the owner (he is away and trusts our calls), Procreate's and
  Photoshop's way where there was a choice:
  - **What is drawn inside a shape scales with it as a picture**: the painting's pixels and the
    pencil lines with their stroke (as a transform in Procreate scales a layer). Not: the lines'
    stroke kept as it was (what Figma's handles do), which would make painted and drawn strokes
    differ.
  - **A painting resized alone still adds or crops canvas** (G18.1): only what holds it scales it.
  - **Resolution is kept, not pixels**: a painting made twice as large has twice the pixels each
    way, its paint drawn once more on them (smooth, not new detail). Past 4096 pixels a side it
    steps down to the next of 1×, 2×, 4×, 8× that fits (Procreate also caps a canvas), remembers
    the one it had and gets it back when made smaller.
  - **Not made again at every move of a drag**: drawn stretched while dragged, made once when let
    go. Why: a large painting made again 60 times a second would stall the drag.
  - **In a frame its constraints decide** (Scale scales the painting); what Turn into frame moves in
    gets Scale. Other frames keep their constraints: a painting in a screen frame does not grow
    with the screen unless set to Scale.

- G21 (2026-12-02), taken without the owner, Figma-like:
  - **G21.6 Delete leaves the right-click menu**, as Figma has none there; the Delete and
    Backspace keys are unchanged. **Rename shows in the canvas menu too**: Graybox has one menu
    for the canvas and the Layers rows, and an extra item is better than a missing one.
  - **G21.6 Rename duplicated layers stays off by default**: Figma has the same preference (on
    in the owner's Figma); turning it on changes every Ctrl+D name in tests and files, so it is
    left to Preferences.
  - **Shift on a line's end keeps its angle** and **Alt moves both ends about the centre**, as the
    owner described; Figma's panel names Shift "resize proportionally" and Alt "resize from
    center", which for a line is the same. The 45° snap stays for drawing a line with Shift.
  - **Any shape opened for editing and left untouched stays what it was** (not only lines): Figma
    turns a shape into a vector on the first edit of a point, not on opening. This holds for the
    `vector.edit.begin` / `vector.edit.end` commands too (an agent converting a shape uses
    `vector.flatten`).
  - **Esc deselects at once**: watched in Figma (a layer two levels deep, Esc: nothing selected).
  - **The old keys stay** beside the new ones (Ctrl+Alt+P, Ctrl+Shift+] and [): nothing the owner
    learned stops working.
  - **Ctrl+Shift+S stays Save as**, not Convert to slot: a desktop app needs Save as.

- G24 (2026-12-02), taken without the owner (he asked us not to wait):
  - **The window's state is its own file** (`window.json` in the settings folder), not a field of
    upstream's `state.json`: upstream rewrites that file whole, so a field of ours would be lost
    or need a hook in its writer.
  - **Placed before it shows** (eframe's `window_created` hook), so the window does not open small
    and then jump. egui-winit's own maximise is used (the one that does not flash).
  - **`--control` runs are not touched**: they are tests and automation, often launched minimised;
    placing them would grow a window over Adriel's apps. They neither read nor write the file.
  - **Play and presentations filling the screen are not remembered** (the window state is not read
    while they run), else quitting from Play would reopen Graybox fullscreen.
  - **Text fields keep the app's one-colour emoji**: giving the whole interface the 13 MB colour
    font costs memory and start time for every text, and egui draws a font's colour layers in one
    colour anyway. Colour is drawn where icons and names are painted by our code (Pages list, Docs
    tree, callouts, the picker). The file tabs show the file's name, not page icons (a
    presentation's title, file and page name, is plain text: emoji there in one colour); exported images
    contain the canvas, not the page list, so there is no page icon to draw there.
  - **No country flags in the picker**: Windows' emoji font has none (it shows two letters, 🇧🇷 is
    "B R"). A flag typed into a name is drawn as those letters, at its own width.
  - **Joined emoji are drawn as Windows draws them**: one picture where Segoe UI Emoji has one
    (👨‍👩‍👧, 🧑‍💻), else their signs side by side, as wide as they are. A glyph that is only a
    variation selector or a joiner (drawing nothing) does not make an emoji count as one-colour.
  - **Words in two languages** in the catalog (English and Portuguese, accents optional), so the
    search works whichever language the interface is in.
  - **The browser keeps one-colour emoji** (no system colour font there, and shipping one is not
    allowed); the picker offers only emoji the app's own font can draw.

- G22 (2026-12-02), taken without the owner (he is away), Figma-like where there was a choice:
  - **Texture keeps its fields** (Size, Radius, Clip to shape) and the file format: only how it
    is drawn changed, so old files open and draw the new, organic texture with their own values.
  - **Size is the size of the edge's largest bumps** (one lattice cell of the noise), the radius
    the furthest a pixel moves. A new Texture is Size 4, Radius 4, as the reference tool's new
    Texture (seen in the owner's scratch file); ours was 0.5, a speck.
  - **The texture moves pixels, it doesn't erase them**: the inside of a flat fill stays flat, as
    in the reference tool; Clip to shape keeps it within the layer's own pixels.
  - **The reference tool was looked at only briefly**: the browser pane was hidden, so its canvas
    stopped redrawing after the first look (a rectangle with the default Texture at 174%: torn,
    organic edges with specks, no squares). The rest follows its public help.
  - **Paper is its own effect, not a Texture option**: Texture moves edges, Paper changes the
    inside; apart, they combine in either order like the other effects. The reference tool has
    no such effect, so its fields are ours, named plainly.
  - **Paper's pattern comes from its Seed only**, not from the layer: the same seed draws the same
    patches on every layer (an instance matches its main); change the Seed for other patches.
  - **Paper never paints past the layer's own pixels** and never makes them more opaque than they
    were: lighter goes towards white, darker towards black, thinner towards transparent.
  - **Flatten effects makes a painting by default**, at 4 pixels a unit (sharp at 400%), so
    brushes can go on over it; Picture (an image fill) and Vector are the other choices. The
    reference tool has no such command (its Flatten joins vectors), so it is our own.
  - **Flatten to vector takes only the Texture into the outline**; shadows, blurs, noise and Paper
    stay on the new vector as effects (the look is kept, and they stay editable). A fill and a
    stroke become two vectors ("Fill", "Stroke") in a group named like the layer; a line is one.
    Layers that hold others (frames, groups), paintings and pixel art go to a painting or picture
    instead: one outline can't keep their colours.
  - **Backdrop effects (background blur, glass, CRT) stay as effects** on a painting or picture:
    they read what is under the layer, which changes. Hidden effects are left out.
  - **A layer too large for the quality lowers it to fit** (a painting is at most 4096 pixels a
    side, a picture 8192); the command answers the quality it used.
  - **G22.5: a Unity sprite covers everything the layer paints**, its box grown by strokes,
    Texture, shadows and blur, snapped out to whole sprite pixels. The layer's own rect, anchors and
    children stay as they were; `layout.json` says where the larger sprite sits (`spriteRect`), and
    Live Link puts it on a first child, "Graybox Sprite", stretched with the layer. Not grown: the
    screen itself (its box is the canvas), 9-sliced layers (the border needs the base box) and
    pixel art (its own sharp grid; an animated sheet drives the layer's own Image).
  - **The grown sprite catches clicks over its whole area** (shadow and torn edge included), as a
    Unity Image does; a Button on the layer is pointed at it. Simple to change if he wants clicks
    kept to the box.
  - **The format stays `"graybox": 1`**: `spriteRect` is an extra field. Older layout.json files
    import as before, and an older Live Link package reads a new file with the sprite stretched
    over the box, as it did.

- G23 (2026-12-02), vector brushes. Taken without the owner (he is away and trusts our calls):
  - **Seven brushes**: Smooth, Ink, Brush pen, Calligraphy, Pencil, Charcoal, Dry brush. Chosen for
    game UI and illustration: clean lines (Smooth, Ink), lettering and icons (Brush pen,
    Calligraphy), sketchy and textured looks (Pencil, Charcoal, Dry brush).
  - **No watercolour.** A wet edge is a darker rim over a lighter wash: it needs transparency
    inside one stroke, which a vector stroke (one shape, one colour) does not have.
  - **Fade is real transparency (G23.4; G23.1 had dots).** The owner wants to control how opaque
    the end is, and dots read as the Dots brush he dropped. The stroke's outline is a clip; under
    it, bands along the line are stacked (band k of n at opacity 1/(n+1−k), so the stack shows
    k/n), giving even steps of the fade's smooth curve. Bands rather than a gradient because a
    gradient along a curved path exists in no output format, and nested bands under one clip
    leave no seams (overlapping pieces of the outline would). Up to 64 steps, about one page unit
    apart: under 2% each, not visible at 100% or 400%. Bands use a quarter of the outline's
    sampling steps, so a faded stroke costs well under twice an unfaded one. The fade's numbers
    are kept, and with them their names: a rename was not clearer.
  - **The older brushes stay in files, out of the menu.** Ribbon, Bristle, Chalk, Marker, Dots,
    Stars, Confetti and Leaves (not judged, but as plain as the others) still open and draw
    exactly as before; the menu offers only the seven, and picking one replaces them. Ink, Brush
    pen and Dry brush keep their ids, so files that use them get the new drawing.
  - **The Taper brush is now called Smooth** (same id `taper`, the same drawing at its default
    settings): the brush and the setting both said "Taper". The setting reads **Thin the ends
    (taper)**, with Thin start and Thin end.
  - **Pressure scales the width profile's swing** (and the brush's own swell): 100% is the
    profile as drawn, so an "eye" profile looks exactly as before unless Pressure is changed;
    0% an even width, 200% twice the swing.
  - **Settings stay unset until changed** (`None`: the brush's own), so a later tuning of a
    brush's look reaches every stroke that never touched that setting.
  - **Closed shapes** keep G9's default (the ends meet halfway along the longest side, thinned or
    faded there). "Closed shapes: show the ends" off makes an even loop (the texture wraps, so
    there is no seam); "Ends meet at" (0–100% along the shape) moves the meeting point.
  - **Grain** is holes the non-zero fill leaves empty, laid on a grid a part of the weight wide but
    0.5–8 page units (paper tooth), never touching each other or an edge, at most 6000 per
    subpath; on the dry brush, Grain is how dry it gets.
  - **Calligraphy's nib angle** is on the page (40° rising to the right by default), so a turned
    layer turns its nib with it.
  - Figma's Draw brushes were not opened for this: the look comes from how real tools behave
    (pressure, bristles, paper tooth), and nothing of theirs was used.
- G19 (2026-11-27). Decided with the owner (he accepted the four as recommended): P1 the Corner
  style picker always shown; P2 Enter or Edit shape edits a frame's outline, a double click keeps
  going into the content; P3 Turn into frame on shapes; P4 auto layout arranges by the box, the
  outline only cuts, Unity after. Taken while building G19.1:
  - **A style chosen at radius 0 is kept** and draws once a radius is set; a line under the picker
    says "Shows once Corner radius is above 0" while the style chosen draws nothing yet (not for
    Round, the plain corner: the panel stays one line shorter for every rectangle and frame). Not:
    giving the layer a radius by itself (a second property changed behind his back).
  - **Edit shape sits beside the picker** (the picker one column wide for a single frame), so a
    frame's panel grows by the picker's row only.
  - **Enter on a frame edits its shape**, so it no longer selects the frame's layers (that was
    upstream's Enter; a double click still goes in). Enter on an instance does what it did.
  - **The outline is our data on the frame** (`graybox.frameShape` in plugin data), not a new
    kind of layer or a field on the node: the file format and upstream's node stay as they are, a
    frame without the key is the frame it was, and one hook in `geometry::shape_path` makes fill,
    stroke, effects, clip, clicks and the exports follow.
  - **The frame's box is the outline's bounds**, always: the renderer paints a frame inside its
    box. A point dragged out grows the box; the layers inside are shifted back so they stay where
    they are on the page (an auto layout frame arranges them again instead). A frame that hugs
    its content stops hugging when it gets a shape: the outline gives the size.
  - **Editing goes through a helper** (a vector layer over the frame, "Shape of (frame)", removed
    when the editor is left), so the vector editor is reused whole instead of being taught to
    edit frames. Opening the editor is no undo step; each edit is one, with the frame's change in
    it; an undo that brings a helper back removes it again.
  - **An instance has its main's shape** (taken at every sync) and cannot have one of its own
    yet (G19.3).
  - **A drag-select that starts in the cut corner starts on the page**: upstream starts it inside
    the frame whose box holds the point and selects by boxes, so a click that moved a hair in the
    cut corner selected the layer hidden there.
  - **Unity meanwhile**: nothing changes in the export. It never sent Clip content (no mask for any
    frame), so a shaped frame's own look arrives right (its sprite is drawn with the outline) and
    its layers arrive whole. Stated in the spec; the mask is G19.3 (the `unity-livelink` agent).
  Taken while building G19.2 (Turn into frame):
  - **The shape stays the same layer**: only its kind changes (its id, its place among the
    layers, its transform, paints, effects, constraints and prototype links stay). Not: a new
    frame made beside it and the shape deleted, which would lose what points at the layer.
  - **A rectangle becomes a plain frame** with the same corners and corner style: nothing of ours
    is written, and Corner radius goes on working in the panel.
  - **The other shapes get the outline they draw**, as when a shape is edited as a vector: a
    whole ellipse has four points; a polygon's or a star's corner radius is drawn into the
    outline as curves; a vector keeps its points and their radii.
  - **The frame keeps the shape's box**, though a star's outline does not reach all its sides:
    "same place" includes the neighbours in an auto layout, and a gradient is painted over the
    box. Only an outline that reaches out of its box makes the box its own bounds. Not: the bounds
    always (what editing a star as a vector does), which moved both.
  - **An even-odd outline is turned into one the non-zero rule fills the same** (`rule.rs`): the
    loops that have to run the other way are turned round, so the points stay; the filled areas of
    the two are compared, and an outline that crosses itself is traced instead. Not: teaching
    every place that draws, clips, clicks or exports a frame the other rule, which is upstream
    code in five crates.
  - **What was clipped to the shape goes into the frame** (the lines drawn inside it, its
    painting): they lose the clip mark, the frame cuts them. A shape that was itself clipped to
    another stays clipped to it; above a mask nothing moves.
  - **A boolean group becomes a frame with the outline it drew**; the shapes it was made of are
    removed (they are the outline now). One Ctrl+Z brings them back.
  - **What a frame could not draw the same is refused, with the reason**, rather than turned into
    something that looks different: loose lines, areas with a fill of their own, points with a
    stroke corner of their own, a stretched 9-slice with lines drawn inside it. The same for what
    only looks like a shape: a painting, pixel art,
    a board object's parts. Also refused: a line and an open path ("closes no area"), text, a
    group, a section, an instance, a frame ("is already a frame"), a shape of an instance ("turn
    the shape in its main component"), a shape anywhere inside a boolean group ("turn the group
    itself"). One that is refused stops the whole command: nothing is half done.
  - **The answer of `ui.key` for Enter is left as it is** (`{"command":"select.children"}`): upstream
    answers the key's binding whatever it then does (the same for Enter on a star or a text), so
    it is not ours alone to change.
- G18.11 (2026-11-27), taken without the owner (he asked to be able to adjust the quality; the
  rest was left to us):
  - **The name is Resolution**, shown as "2×" with the pixels it comes to. Not "Quality": beside
    Scale and "480 × 160 px" Resolution reads as what it is, and Quality suggests compression.
  - **The default for a new painting inside a layer or dragged on the page ("Auto")**: the first of
    1×, 2×, 4×, 8× that is at least the zoom the page is shown at, never under 2×, and no more than
    a painting's 4096 pixels a side allow (a layer too large even for 1× gets as many as it can,
    as before). Why: 2× is sharp on a HiDPI screen and in a 2× export, which is where game UI art
    is looked at; the zoom says how closely he is about to paint (a button painted at 800 % gets
    8×, 960 × 320 pixels); steps keep the number readable and the pixels whole multiples of the
    box; and it costs little (a 1920 × 1080 frame at 2× is 3840 × 2160 pixels, about 33 MB while
    open, with only painted tiles stored). Existing paintings are not touched.
  - **A painting made by its size (Create, a click with W × H) keeps exactly those pixels**: a
    pixel a page unit at Auto, as before (it is a canvas); with a fixed resolution chosen it is
    that much smaller on the page.
  - **The brush's Size is in page units** (its width on the page at 100 % zoom), not in the
    painting's pixels. Why: the number in the bar must mean the same on every painting, and a 12
    brush must not look a quarter as wide after a painting goes from 1× to 4×. It changes what Size
    means on a painting whose Scale is not 100 % (there it was pixels; rare). The scripting command
    `paint.stroke` stays in the painting's own pixels, as `paint.put` and `paint.fill` are.
  - **Raising the resolution smooths, it does not redraw**: the paint is resampled once
    (Catmull-Rom up, area average down); the strokes are not replayed, since a painting does not
    keep them. Said in the guide.
  - **The untouched painting made on entering Paint mode is made again** at the resolution chosen,
    not resampled: one undo step still, and leaving without a stroke still takes it away.
- G18.10 (2026-11-27), taken without the owner (Affinity Designer's draw-inside was his reference):
  - **A line drawn inside a shape carries the same mark as a clipped painting**
    (`graybox.paint.clip`), on an ordinary vector layer right above the shape; not a Figma-style
    mask (`is_mask`). Why: the clip rule in the document model, the renderer, hit testing, moving
    with the shape and the Layers panel's arrow were all written for any layer with that mark, so
    Pixel and Vector are one feature that looks and behaves the same; and the shape stays the
    layer the owner made (a mask in the Figma sense hides the mask layer, so the shape would
    have to be duplicated and wrapped in a group, which also changes what Unity is given).
  - **SVG and PDF get a real mask**: only in the exported copy, each run of lines goes in a group
    with a copy of its shape as the mask, since those two are drawn without our renderer.
  - **The selection is the target, and stays.** The line just drawn is not selected when it is
    drawn inside something (so the shape stays in hand); drawn on the page it is selected as
    before, and is not itself taken for a shape to draw in. Selecting a line already inside a
    shape means that shape.
  - **A lone line or a painting is not a shape to draw in** (an open path with no fill, a box
    thinner than 2): drawing next to a selected line must not vanish into it.
  - **The stroke in hand is clipped by a picture of the shape** (rendered once per view), not by
    its box or outline: text, pictures with clear parts and rounded frames all clip as they
    will after the pen is lifted.
  - **`paint.clip` takes any layer**, so a line can be released or clipped again with the button
    and command the paintings already have; no second command.
- G18.9 (2026-11-27), taken without the owner (what a Procreate or Photoshop user expects):
  - **A painted shape and its painting move as one, and are still two layers.** The painting
    follows a change of the shape's place, angle or parent; it does **not** follow a change of
    size (P3: the shape shows more or less of the paint), nor duplicate, delete, cut or reorder
    (select both, or group them: a group and a frame carry what they hold).
  - **A click on a painted shape picks the painting** (the layer on top), and dragging it moves
    the paint inside the shape, as a clipped layer does in Photoshop. With the shape selected
    (from the Layers panel), a press on the painting drags the shape, and the painting with it.
  - **On a narrow canvas the bar is two rows**, not a scrolling or shrunken one: every button
    keeps its size and place in its row. Under about 460 points of canvas the rows are cut, as
    upstream's toolbar is.
  - **Undo of a stroke still waiting for the renderer** takes it off the waiting list; redo puts
    it back until a new stroke is drawn or the renderer is ready. The document's own redo, when
    there is one, goes first.
  - **Saving places the piece in hand** (rather than refusing, or saving without it): what is
    seen is what is written; it is one undo step and Ctrl+Z puts it back.
  - **The colour picker stays where upstream opens every picker** (beside the Design panel),
    though it covers the right end of the bar while open: moving it would be a change to
    upstream's picker for all of the app.
  - **The translucent pencil line darker at its crossings while drawn** was left: not small and
    not safe (the stroke in hand would have to be drawn as one flat shape through a layer of
    its own). **Continuing a line with the pencil** stays out; the guide sends to the Pen.
  - **Paint's strings stay English literals**, like the game interface's others.
- G18.8 (2026-11-27), taken without the owner (what someone used to drawing in vector expects):
  - **Variable width is upstream's own width profile**, not a new kind of layer: one editable
    centre line with up to 64 width points. Save, the canvas and the exports already knew it.
    In SVG and PDF it is written as the stroke's outline (those formats have no line of
    changing width); the editable line stays in the Graybox file.
  - **Size is the width at full pressure**, as with the Pixel brushes; the lightest touch is
    0.08 of it. A mouse draws the full width all along.
  - **The size starts at 2** (upstream's pencil width; its own preview test expects it).
  - **The colour is Paint's own colour**; until one is chosen the pencil draws black, or white
    over something dark, as it always did (the chip's swatch is then half black, half white).
  - **Accuracy is 1.5 screen pixels at every zoom**: zoomed in, the pencil keeps finer detail.
    A turn of 50 degrees or more made at once is a corner. A hairpin tighter than about 3
    pixels comes out as a pointed corner.
  - **Closing is on by default** (a switch turns it off): the end within 8 screen pixels of the
    start, after going well away from it. A closed shape gets no fill; Design gives one.
  - **Taper ends** is a switch for lines drawn without pressure (upstream's taper preset); with
    a pen the pressure decides and the switch does nothing.
  - **Continuing a line from its end with the pencil was not built.** The Pen tool already does
    it (with the stroke selected, press on its end point); doing it with the pencil means
    joining two fits and two width profiles, which is not cheap and safe enough for this step.
  - **Marker and Highlighter keep upstream's stroke**; only the Pencil was changed.
  - Without the Paint panel (a command, a test) the Pencil keeps its width of 2, its black or
    white and upstream's pressure range; the fit, the closing and the preview are the same.
- G18.7 (2026-11-26), taken without the owner (what someone used to painting apps expects):
  - **The selection is the layer's own and is saved with the file** (a grey picture kept with the
    layer); every change to it is one undo step, as in the painting apps. Leaving Paint mode
    keeps it: opened again, the layer still paints only inside it.
  - **Keys**: Shift adds, Alt takes away, both keep what the two share; the pill's four buttons
    (New, Add, Take away, Keep what both select) do the same for a pen with no keyboard at
    hand and light up while a key is held. Shift pressed *after* the press makes a square or a
    circle (pressed before, it adds). A click without a drag deselects. Alt is the eyedropper
    only with a tool that paints.
  - **Shortcuts** (all free in Paint mode): M rectangle (M again or Shift+M: ellipse), Q
    freehand, W automatic, V move; Ctrl+A all, Ctrl+D deselect, Shift+Ctrl+I invert; Delete
    clears what is selected (nothing with no selection: a slip of the finger must not empty a
    painting); Ctrl+C / X / V. Each is in its tooltip.
  - **The four selection tools share one button of the pill** (it shows the one used last; a
    click on it while one is in hand takes the next), so the pill keeps its width at 1440.
  - **The Move tool lifts at once**: with it in hand the selected pixels (the whole painting with
    nothing selected) already float with their handles. A drag anywhere moves the piece, a
    corner scales keeping proportions (Shift frees them), a side scales one way, the knob over
    the top turns (Shift: steps of 15°); arrows nudge by 1 pixel (Shift: 10). Moves are on whole
    pixels. **Enter lands, Esc or Ctrl+Z put it back**; another tool, Done, a save or an export
    land it too. A piece nobody touched lands as nothing (no undo step). Esc goes in order: a
    selection being dragged out, the piece, the selection, then leaving Paint mode.
  - **Resampling**: nothing is resampled while the piece floats (the screen stretches one
    texture). Landing resamples once, from the pixels lifted: bilinear in premultiplied colour,
    and when shrinking each new pixel averages a grid of spots (up to 8×8) so nothing shimmers;
    whole-pixel moves, flips and quarter turns copy pixels exactly. Scaling a piece twice in two
    landings resamples twice (as everywhere); scaling it twice before landing resamples once.
  - **Paste**: a picture another program copied floats in the middle, made to fit when it is
    larger than the painting; our own copy floats where it was copied; with neither, the copy a
    sprite made. The pixels copied last win between a sprite and a painting, and both give way
    to layers copied later in Design. A pasted piece lands *over* what is there and lets go of
    the selection. With nothing selected, copy and cut take the whole painting.
  - **A feathered selection moved leaves a faint ring where it was** (each edge pixel was taken
    in part, and paint laid through the same soft edge is taken in part again): this is what
    the painting apps do too.
  - **The selection's chip** (select all, deselect, invert, feather) floats right of the Pixel /
    Vector switch while a selection tool or Move is in hand or something is selected. Feather
    starts at 8 px, the automatic selection's tolerance at 15%.
  - Limits: a floating piece shows as Normal at the layer's opacity until it lands (a blend mode
    on the layer shows again as it lands); the automatic selection refuses while strokes still
    wait for the renderer; a stroke drawn in the app's first seconds (the renderer starting)
    shows as a plain line across the selection until it is painted, inside it only; a pasted
    picture larger than the GPU's largest texture shows only its box while it floats; in Design,
    paste with exactly one layer selected that takes image fills puts the picture in that
    layer's fill (upstream's behaviour) instead of making a new picture layer.
- G18.6 leftovers (2026-11-26):
  - **The blend mode and the clipped layers are one commit**, not two as asked: both are the same
    step (the open layer's picture dressed from the pictures around it), and one without the
    other would have been a commit that draws the clipped layers wrongly over a blending layer.
  - **The open painting's own effects are still not shown while it is open** (they come back as
    it is left). They are not cheap: a blur or a shadow depends on the pixels around each pixel,
    so every stroke frame would have to run the effect again over what the stroke changed grown
    by the effect's radius, through the document's renderer (about 18 ns a pixel: 4.5 ms a frame
    for a 500×500 region, plus reading the layer back from the GPU), where a stroke frame now
    takes 1 to 2 ms. Possible later as "effects catch up when the pen lifts".
  - **Where the open painting still falls back to Normal**: inside a parent that blends, is
    faint, has effects or is a mask (the page behind it is then not what it blends with). And a
    layer clipped to the open one shows as Normal while it is open, whatever its own blend mode.
  - **A painting or a picture below a clipped layer counts over its whole box for clicks**, as
    upstream's masks do; a shape counts by its outline.
- G18 warm-up (2026-11-26):
  - **Saving waits, it doesn't go ahead without them.** The other way (save now, paint later)
    writes a file that lacks strokes the person saw, and leaves the file unsaved again a moment
    later. The wait is the rest of the renderer's start: none in ordinary use, since it starts
    with the app, and under 10 s on the owner's machine in the worst case (a stroke and a save in
    the app's first seconds). The window freezes for that time. After 30 s the command goes
    ahead and the strokes stay waiting. Recovery copies written in those seconds don't have the
    waiting strokes.
  - **The renderer starts for everybody**, also for somebody who never paints: a second GPU
    device and some seconds of one processor core in the background at each start. It was the
    orchestrator's call; the alternative (start when a painting is in the file) is what made the
    first strokes wait.
  - **The start itself was not made shorter**, the numbers are in Done. Two ways, both the
    owner's to decide: (1) Microsoft's newer shader compiler (`dxcompiler.dll` and `dxil.dll`
    beside the app: ProCraft uses them when they are there, and says it halved the time on the
    GPU it measured), which means shipping two files of another company, with their licences;
    (2) Vulkan for the brush renderer: measured here, **2.8 s** instead of 9.9 s (pipelines
    2262 ms), and ProCraft keeps a pipeline cache on disk there (`keep_pipelines_in`), but G18.0
    chose Direct3D 12 first because a Vulkan driver that faults takes the whole app with it.
- G18.3 follow-up (2026-11-26), asked by the orchestrator, **until the owner decides**:
  - **Nothing is drawn to another product's image.** A brush file of another painting app may
    only *name* an image for its shape, grain or materials: one that came with that app and is
    not in the file. ProCraft's reader (the copy in `crates/paint-gpu/src/procraft/`) stands in
    for it with a picture of its own, picked by the image's name and then **shaped by
    measurements of the image named** (`procraft-engine`'s `stock_tones.rs`: its tones, its ink
    row by row and column by column, its feature sizes; and the shapes `STOCK_*`, `SLIM_OVAL`,
    `ULTRA_SOFT_ROUND`, `DAISY`, `FLICKS`, `SPINDLE`, `STUBBLE` and the grains from `SHEET` on,
    drawn to such an image's proportions or tones). That reads as a "lookalike redraw" under the
    asset rule, so Graybox never lets the reader see such a name:
    `library::without_named_images` takes them out of the file before `brush_from` runs. The
    shape becomes the **round tip** (ProCraft's own `SOFT_ROUND` when the image's name says
    soft, air, blur or glow: by the name alone), the grain and the materials **none**; the brush
    keeps every setting of its file. The import says so ("2 use an image that came with the
    other app: a plain tip stands in"). The copied files are untouched; the tables stay in the
    binary as data of the `procraft-engine` dependency that nothing reaches.
  - Checked by a test: **none of the 204 brushes that ship** uses one of those shapes or grains,
    names an image or holds a stand-in. They use shapes 0 to 42 and grains 0 to 28 only.
  - A Photoshop file (`.abr`) holds its own tips and patterns and is not affected.
  - To turn the measured stand-ins on again (only on the owner's word): take the call to
    `without_named_images` out of `library::read_noting`.
- G18.6 (2026-11-26), taken without the owner:
  - **Alpha lock and the clipping mask are the layer's own** (a flag each, kept in the file),
    not a setting of the brush: the layer stays locked or clipped until it is switched off,
    whatever paints on it (the brush, a fill, a script).
  - **Alpha lock, as Procreate has it**: the brush, the smudge and the fill colour only what is
    painted; a fill clicked on a clear spot does nothing; **the eraser still erases** (ProCraft's
    does, and a locked layer that can't be corrected is a trap).
  - **A clipping mask is "clip to the layer below"**, Procreate's and Photoshop's: the painting
    shows only where the layer under it does, that layer keeps its own look, and several clipped
    paintings stack on the one layer under them all. Hiding that layer hides them; with nothing
    under it a clipped painting shows whole. It is not upstream's mask (which hides the masking
    shape and masks everything above it up to the next mask), and no shape is turned into a
    frame: the Layers panel shows the shape and, above it, the painting with a small arrow.
  - **Painting inside a layer (P3)**: with one layer selected that is not a painting, Paint mode
    opens a painting inside it, made at that moment. A frame, group, section or component gets it
    as its top child (a frame clips it as it clips anything, by its Clip content; **a group never
    masks**); a shape, a text or an instance gets it right above, clipped to it. It is as large
    as the layer's box, one pixel a page unit (fewer, larger pixels past 4096 a side). The same
    layer selected again opens the same painting.
  - **A painting made by entering and left without a stroke is taken away again** (the step is
    undone): looking into Paint mode leaves no empty layers behind.
  - **Coming from the vector pencil, the Pixel side paints inside nothing**: what is selected
    then is the line just drawn, not a layer chosen to paint in.
  - **While a painting is open it shows in its place**: clipped, behind what is in front of it,
    through its parents' opacity. What waits until it is left: its own effects (its blend mode
    and the layers clipped to it did too, until the leftovers above). With the canvas in
    outlines or pixel preview, or the layer hidden, it is drawn over everything as before, so it
    can always be painted on.
  - The two controls are **in the pill, after the pen's button**, lit while on, so the state of
    the open layer is in sight while painting; the Layers panel marks a clipped layer with an
    arrow and shows every painting with the brush.
- G18.5 (2026-11-26), taken without the owner:
  - **One setting for the app**, for every brush and for the vector pencil, like the pressure
    curve; not a setting of each brush. It works on the pointer before the brush engine sees it,
    so a brush's own smoothing (ProCraft's, part of the brush) still does what the brush says.
  - **Off until asked for.** A new user's first stroke is under the pointer.
  - **Smoothing goes by time**: the brush covers a share of its way to the pointer each
    millisecond, the same however many pointer positions a frame brings. At 100% the gap falls to
    about a third in 0.3 s; the time grows with the square of the amount (50%: 75 ms), so the
    low half of the slider is gentle.
  - **The string's length is in screen points** (2 to 200, 40 to start): what is drawn on screen
    is what is set, at any zoom.
  - **How a stroke ends**: smoothed, at the pointer (the brush goes there, along the way the
    pointer went: see the follow-up in Done); on a string, where the brush is (the string is
    not reeled in).
  - **The ending leans half way** (follow-up). A smoothed brush always heads straight for the
    pointer, so the straight way is the only ending with no turn in it; an ending that comes in
    exactly as the pointer did has to turn twice, and painted side by side (straight, the
    pointer's way with a corner where it starts, blended all the way, blended quickly, half
    way) the full blend wavered at strong smoothing, which is the opposite of what smoothing is
    for. Half way (`END_LEAN` in `steady.rs`) stays one calm sweep and still ends round the
    turn. At the smoothing people draw with (the brush a few pixels behind) the five look the
    same.
  - **J is the key** (follow-up): it is free in Paint mode (B, E, S, G, I are its tools) and in
    the app's own keys, which the vector pencil's side keeps (Shift+S, the mnemonic, is the
    Section tool there). No letter says "smoothing" that is free on both sides.
  - **The chip is beside the Pixel / Vector switch**, not in the pill: the app's own pill (shown
    with the vector pencil) is upstream's, and one place for both sides is easier to find again.
  - The settings panel **stays open while drawing**, like the pen's readout; the brush list, the
    pen's readout and it show one at a time.
  - The eraser and the smudge of a painting are steadied as the brush is; the **vector eraser is
    not** (it rubs out what it passes over: it should be where the pointer is).
  - The pointer positions of one frame are now given times spread over the time **since the frame
    before** (before: since the last sample), so a brush that stood still for a while does not
    make the next samples look slow to the brush engine.
  - Seen while checking, left for G18.8: the vector pencil's own fitting already irons out a
    small regular shake (a zigzag 14 high came out as a straight line with smoothing off).
- G18.4 (2026-11-26), taken without the owner:
  - **The pen is read through Windows Ink** (the system's pointer messages, which the app's
    windowing library turns into touches that carry pressure). The other way a tablet can speak
    (WinTab, used when "Use Windows Ink" is off in the driver) is not read: it needs direct system
    calls, which this repository forbids (`unsafe_code = "forbid"`). Wacom's driver normally has Windows
    Ink on by default; when it is off the readout says the press came in as a mouse and how to
    turn it on.
  - **No tilt**: the windowing library gives a touch's pressure and not its lean, and the owner's
    tablet has none. A stroke's samples carry no tilt and the brush engine is told the pen does not
    say how it leans. PLAN's "pressure and tilt" is ticked with this said.
  - **The pressure curve is one bend** (an exponent, 0.25 to 4), not a curve of many points: it
    answers "I have to press too hard" and "it is full too soon", which is what an app's pressure
    curve is used for. More points can come if the owner asks.
  - **A stroke is the pen's when its press brings pressure** (the brush engine then treats it as a
    pen: no made-up taper). A press without pressure (the mouse, a finger) paints at the brush's
    full size. A pen that lands so lightly that its first word has no pressure becomes a pen's
    stroke at its next word, before anything is painted.
  - A pen that stops saying its pressure during a stroke (as it leaves the tablet) keeps the last
    one; the brush ends the stroke in its own way. A pen pressed harder where it stands is a new
    sample.
  - A touch the system takes back (no release ever comes) **ends the stroke and keeps it**.
  - The readout **stays open while painting** (unlike the brush list, which a press outside
    closes) and the brush list hides it while that is open; Esc closes it before it leaves Paint
    mode.
  - Each touch is written to the log at debug level
    (`RUST_LOG=figcraft_ui_egui::game::paint::pen=debug`), to see what a tablet really sends.
- G18.3 (2026-11-26), taken without the owner (what a Procreate user would expect):
  - **Only ProCraft's original library ships** (204 brushes, 21 sets, `procraft_engine::library`:
    "designed for ProCraft"). ProCraft also has a 394-brush "stock" library in 37 sets, which its
    own `docs/stock-brushes.md`, `NOTICE` and `ATTRIBUTION.md` describe as variants of another
    app's default brushes, their settings "modelled on that type" and then moved by 1% to 3%.
    This repository's asset rule forbids a preset library taken from another product, lookalikes
    included, and says that unclear provenance means "don't add it". **It stays out.** The owner
    saw the question twice on 2026-11-26 and did not say yes, which is taken as no: nothing of
    `stock_brushes.rs` or `stock_library.rs` is in the build or in this repository. Should he
    ever say yes in his own words, the path is: (1) copy ProCraft's
    `crates/core/src/stock_brushes.rs` (the settings) and `stock_library.rs` (what makes the
    sets from them) into `crates/paint-gpu/src/procraft/`, as the two reader files were, each
    with its header and a line in `NOTICE`; (2) have `Library::stock` put those sets before
    ProCraft's own (`stock_library::shipped()` gives both, in its shelf order); (3) those
    brushes are drawn with the measured stand-ins (`Texture::Drawn`), so that needs his yes to
    the decision above on stand-ins as well; (4) a paragraph here and in the spec. No other
    code changes: the brush list, the keys and the previews take whatever the library holds.
  - **Imported brushes are the person's own data**: kept as the files they were in
    `<settings>/Brushes`, read again at each start. Nothing imported is written into a document
    (a painting stores pixels), so a file painted with an imported brush opens anywhere.
  - A brush is named by a **key**: its name for the app's own (`Round Pen`), `file/name` for an
    imported one (`My Inks/Fine`); a name twice in one file gets a number. `paint.brush`,
    `paint.stroke` and the preferences use the key.
  - The files are read by ProCraft's own readers (`brushfile`, `abr`); what turns a file's
    settings into a brush lives in `procraft-core`, which Graybox does not depend on, so those
    two files are **copied** into `crates/paint-gpu/src/procraft/` with their licence header
    (`NOTICE` says so). They are kept in ProCraft's formatting (`rustfmt::skip`).
  - The list **stays open after a click** (to try brushes one after another, as the brush library
    of a painting app does) and a press on the canvas closes it and paints.
  - **Recent** holds the brushes actually painted with, not the ones only clicked.
  - A tool whose brush is **no longer in the library** (its set removed) paints with the default
    brush; it is not an error.
  - Removing an imported set asks nothing: only the app's copy goes, the person's file stays
    where it was, and importing it again brings it back.
  - Paint mode's settings are kept in the preferences under `plugin_settings["graybox.paint"]`
    (the plugins' own corner of the preferences file): no new upstream hook, and it goes through
    the app's own saving on every platform.
  - The pill is **as wide for every tool** (the options have one fixed room), in place of
    G18.2's "as Pixel mode's does": the owner's pointer finds the colour and Done in one place.
- G18.2 (2026-11-26), taken without the owner (what a Procreate user would expect; the
  orchestrator's points of that day are in):
  - **With smoothing at zero the stroke's tip is under the pointer.** A delay is only the visible
    effect of stabilisation the user turned on (G18.5).
  - Paint opens as **Pixel** (brushes) first and remembers Pixel or Vector for the session only.
    The switch floats over the pill: Paint mode's own, and the app's while the vector pencil or
    its eraser is in hand; it hides under the Actions palette.
  - Entering the brushes from the switcher **puts the design tool down** (Move), so a path being
    drawn ends as Esc ends it. Upstream's test of the switcher expects Move for Paint.
  - Keys **B E S G I** as in Pixel mode, `[` `]` size, 1 to 9 and 0 opacity, Alt holds the
    eyedropper. Brush, eraser and smudge **each keep their own brush, size and opacity** (first
    sizes 12, 24, 24 px).
  - The fill's tolerance is **10%** first. A fill is done on the open board and stored like a
    stroke (one undo step); asked for before the renderer is ready it waits its turn with the
    strokes. `paint.fill` exists as a command for scripts.
  - The eyedropper takes **what the page shows** (not the layer alone) and stays in hand.
  - The colour is opaque; opacity belongs to the tool. `paint.brush`'s `eraser` stays as the
    older spelling of `tool`.
  - The pill's width follows the tool in hand, **as Pixel mode's does**, so the three modes read
    as one family.
  - In the Design panel a paint layer is a **Painting** and has **no Corner radius** (nor the
    radius handles on the canvas). Fill (the
    paper under the painting), Stroke, Effects, opacity, size and position stay: they all apply.
- G18.1 (2026-11-26), taken without the owner (what a Procreate user would expect; the
  orchestrator's three points of that day are in):
  - **Resizing a paint layer grows or crops its canvas** (as the sprite board does) and never
    stretches the painting; **scaling the picture is its own action** (`paint.scale`, the Scale
    field). This replaces G18.0's "stretches for now".
  - A new painting is **2048×2048** unless another size is chosen (presets 1024, 2048, 1080p, 4K;
    a drag gives any size); one larger than the view is zoomed to fit. `paint.create` by command
    keeps 1024×1024 when no size is given.
  - **No stroke is lost to the warm-up**: strokes drawn before the renderer is ready are kept,
    shown as plain lines with a notice, and painted in order when it is.
  - Esc and Enter leave Paint mode, like Pixel mode; Esc under a stroke drops only the stroke.
    Undo inside the mode is the document's undo (it is not stopped at the moment the mode was
    entered). One mode at a time: Paint mode ends Pixel mode and the other way round.
  - While painting, letters, digits, Delete and Backspace do nothing in the document (so B, E and
    the brackets can't trigger a Design tool or delete the layer).
  - The brush's first colour is the ink that shows on what is behind the painting (off-white
    `#f2f2f2` on a dark page, `#1b1d29` on a light one) until a colour is chosen; default size 12.
  - `paint.mode` and `paint.brush` are commands (not undoable) so the control channel, scripts and
    the MCP can open a painting and set its brush.
- G18.0 (2026-11-26), taken without the owner (he said to go on; the spec has the reasons):
  - ProCraft is a **git dependency pinned to a commit**, not a vendored copy; no patch, no fork.
    Only its stock brush data (G18.3) will be copied in, with notices, because it lives in a crate
    whose dependencies we don't want.
  - The brush renderer has **its own GPU device**, beside the window's (ProCraft's `Gpu` can't take
    an existing device without a patch; a fault there can't take the window down; the read-back
    costs under 1 ms a frame). Direct3D 12 is tried first on Windows, like the window.
  - A painting is stored as **256 px PNG tiles in the document's image store**, described in the
    layer's plugin data; one stroke is one undo step that rewrites only its tiles.
  - A paint layer is **at most 4096 px a side**, 1024×1024 when no size is given (Procreate's
    screen-size default is of that order; the limit keeps one layer under 64 MB of pixels).
  - A stroke sent as bare points (a script, the MCP, no times) is given the clock of a steady hand
    (0.4 px/ms), so speed-sensitive brushes paint at their normal width; a point may carry its own
    pressure and time.
  - (Replaced by G18.1: resizing a paint layer grows or crops its canvas, it never stretches.)
- G18 painting, decided with the owner on 2026-11-26 (full table in
  `specs/2026-11-26-paint-mode-design.md`): a paint layer is a layer on the canvas with a size in pixels,
  opened like the sprite (not a separate document); the pencil's mode becomes Paint with a Pixel / Vector
  switch, the vector pencil stays but must get much better, and strokes get stabilisation including the
  pulled-string kind; selecting a shape and entering Paint paints inside it, clipped, and resizing the
  shape never stretches the painting; the first version has brush, eraser, smudge, fill, eyedropper, the
  brush library with Procreate and Photoshop import, layer blend/opacity/alpha lock/clipping/groups, pen
  pressure, and complete selection; his tablet is a One by Wacom; the first version paints only in the
  desktop app (the browser shows paintings read-only). The engine is ProCraft's (sibling app, MIT OR
  Apache-2.0), reused rather than rewritten. Still open: what exactly is bad about the vector pencil.
- G16 pixel art, details the spec left open (chosen as a pixel artist would expect):
  - New sprites are 32×32 at scale 4 (one art pixel = 4 page units); default colours a near-black
    `#1b1d29` and an off-white `#f3f1ea` (G16.3; original, no third-party palette). Pixel perfect is on.
  - Pixel mode sits between Draw and Design in the mode switcher. Esc and Enter leave it, like Done.
  - The pixel grid shows only from 6 screen pixels per art pixel, so it never hides small art.
  - Shift-click with the pencil draws a straight line from where the last stroke ended.
  - Mirror axes sit on whole or half pixels (an even-width sprite mirrors around its middle line).
  - Smart resize (G16.3) default: the middle row and column repeat, so corners and borders stay;
    "edges" and "tile" are the other choices.
  - The Design panel title of a pixel layer still reads "Rectangle" (upstream); the Pixel art
    section under Position says what it is.
  - G16.2: a selection tool's Alt subtracts (it no longer holds the eyedropper there). A click
    without a drag deselects. Moving, flipping and Delete act on the current sprite layer; with
    nothing selected they act on the whole layer, and the arrows nudge the layer itself as before.
  - G16.2: Paste puts the pixels back where they were copied from, selected, with the Move tool in
    hand. Until pixels are copied in this session, a paste of a picture from another app still
    makes a new image layer.
  - G16.2: Outline draws outside the art in the first colour by default; Pixel colors lists at most
    32 colours, most used first.
  - G16.3: the default colours are now an original near-black `#1b1d29` and warm off-white
    `#f3f1ea` (the old pair matched a well-known palette's ends).
  - G16.3: a pixel layer's 9-slice is the same `graybox.nineSlice` key as any layer's, in page
    units that are whole art pixels; its base is the sprite's own size. Alt+drag scaling by whole
    multiples is left out: the Scale field does it, and Alt+drag already resizes from the centre.
  - G16.3: the Pixel button's label is 12 art pixels (8 broke up in a smooth font) until pixel
    fonts (G16.6); the set doesn't clip, so a state that grows with its label stays in view. A
    palette-swap variant is named by its new colour (`Palette=#c4833a`); rename it in the panel.
  - G16.3: the tileset preview is the Tile resize (a pixel layer made larger shows its sprite
    repeated); drawing in tile mode already wraps (G16.1).
  - G16.3: Pixel text ignores the text's blend mode, and a layer whose size isn't a whole number
    of art pixels has its art stretched by that fraction (keep pixel layers at multiples of the
    scale; the Pixel button's label line height is whole art pixels for that reason).
  - G16.3 review, left for the G16.6 performance pass: Pixel text is drawn again each frame (no
    cache yet), and its ink can sit up to one art pixel outside the text's own bounds (a redraw
    of that sliver needs an upstream bounds hook).
  - G16.3: new cuts keep any padding beyond the old ones (the Pressed button's lower label);
    turning "Cuts as padding" on sets the padding to the cuts. An instance of a pixel component
    shows (and `pixel.get` reads) its main's pixels; it isn't drawn on, recoloured or sliced as
    pixel art itself.
  - G16.4: switching what plays on hover or press is a variant whose sprite plays another tag
    (the Pixel button's Hover and Pressed states), so every prototype trigger already switches
    tags; no new prototype action. A layer with no tag chosen plays every frame. Design shows the
    first frame of what it plays (still); Pixel mode plays with its own button. The play button
    runs the tag the current frame is in (the played one first), else every frame, always looping.
  - G16.4: a new frame after a tag's last frame joins the tag (as you'd add a frame to `idle`);
    a moved frame leaves the tags where they are. Enter stays Done in Pixel mode (as in vector
    edit), so play has no key; `,` and `.` step frames. Onion skin is one frame each side, drawn
    under the frame drawn on, hidden while playing.
  - G16.4 review, left for the G16.6 performance pass: the animation clock reads each pixel
    layer's sprite description every time it is asked (each presented frame).
  - G16.5: export settings last for the session (not saved in the file). Presets: Unity sheet and
    Sprite sheet + JSON start with 1 px padding (no bleed between frames), GIF at ×4, PNG at ×1.
    Trim is shared by all exported frames (Aseprite's "trim sprite", not per cel), so one pivot
    fits every frame. Pixels per unit default 16 art pixels a unit (× the export scale); screens
    use the Live Link's 100 × layout scale so a sheet matches its still sprite. A GIF tag with
    Repeat 1 plays once; Unity clips loop unless a repeat is set (Unity can't count repeats).
  - G16.5 review, left: the export param parsers repeat the anim ones (small); an animated pixel
    layer resized without 9-slice exports frames at art size, so Unity stretches them (resize the
    art instead, or use 9-slice).
  - G16.6: a pixel font's em is the cell height rounded up to a power of two (8 for 6 × 8 cells),
    because text layout puts advances on a 1/1024-em grid: other ems give glyph pixels a fraction
    off and hugging text rounds up a pixel. Text in a pixel font is `em × scale` points. Glyph
    pixels are those at least half opaque (the sheet's guide tints aren't). The font is read from
    the sheet's first frame. Font names stay unique in a file ("Pixel Font 2"). Shade's ramp is
    the sprite palette in its own order (as Aseprite's shading ink uses a palette range), main
    button forward. A bitmap font export for Unity was left out (time).
  - G16.6 follow-ups Adriel asked for (2026-11-12):
    - **D6 changed: one colour system.** The pill's two colours and a Pixel colors swap open
      Graybox's own colour picker (`PickerTarget::Pixel {which}`: custom colour, then the file's
      colour styles by folder, colour variables, and "In this sprite"); the local pixel palette is
      gone from the panel (Palette: Import… makes colour styles from a `.gpl` / `.hex`,
      `pixel.palette.import`; Save… writes the sprite's colours). A colour picked from a style or
      variable keeps its link: painting records `colour → style:<id> | var:<id>` in the sprite
      (`Sprite::links`), Replace colour moves the link, and when a style changes the Pixel colors
      section offers "Update from styles" (`pixel.styles.follow`). Shade steps along the primary
      colour's style folder (or variable group), dark to light, else the sprite's colours
      (`pixel.stroke {ramp}`). The old `palette` field still reads and `pixel.palette.*` still work.
    - The Pixel art section comes last in the Design panel (after Effects) and folds away.
    - The timeline over the pill is off until turned on: a pill button (lit while on), Alt+T, or
      "Show pixel timeline" in Actions (`pixel.timeline {on?}`, kept in the app's View prefs, not
      the file). Hidden, the sprite shows the frame being edited; Prototype and Play still play.
    - The pill no longer fits a ~900-point canvas with the Timeline button added: when narrow it
      leaves the zoom label out, then folds the two mirror buttons into one that steps through them.
  - G16.7 pixel feedback from Adriel (2026-11-13):
    - **Board and trim (decided by the orchestrator).** In Pixel mode a pixel layer is a board: the
      Design panel's W and H (where a frame's sit) are its size in art pixels, and typing a size or
      dragging the board's sides adds or cuts art pixels there (`pixel.canvas {width, height,
      anchor | offset}`; anchor is the side kept, Alt drags from the centre; the scale stays).
      Outside Pixel mode the layer hugs its used pixels: `show()` calls `board::retrim`, which
      stores the box round the pixels of every frame's visible layers as plugin data
      (`graybox.pixel.trim`, `store::shown_box`; each cel's box is cached by the hash of its stored
      text, so a stroke decodes one cel) and, when the layer is at the size of the box it showed,
      moves and sizes it to the new box so the art never moves on the page. A layer resized in
      Design keeps its size (its art regrows by its grow mode); an empty board keeps the board's
      size. The renderer, the image fill and the Unity animation sheet draw `store::shown_image`
      (the trimmed art); 9-slice cuts and base are measured on it, and `pixel.export` (the whole
      board, as before) moves the cuts out by the margins. Pixel mode draws the whole board round
      the layer (`art_to_page` offsets by the trim). The Pixel art section reads "Board: W × H art
      pixels". A 9-sliced layer or an instance is not a board (no sides to drag, no W/H in art
      pixels).
    - The 9-slice section sits just above Export (it was under Layout).
    - 9-slice with components already worked on the main component, on its pixel layer and on a
      layer sliced before it became a component (instances resized keep the corners); now tested,
      and the section says "Applies to this layer; instances of the component resize with it" on
      a component or a layer inside one.
    - Mirror axes: the pink handles grab from 13 points away and turn the pointer into a resize
      arrow (Pixel mode tells the canvas it set its own pointer, `pixel::has_cursor`); with both
      axes on, a ring where they cross drags both. Handles win over the board's sides.
    - The pixel Text tool (text drawn into pixels) was started and cancelled by Adriel before it was
      committed; Pixel text and pixel fonts stay as they were.
  - G16.8 pixel feedback from Adriel (2026-11-13):
    - Pixel fonts and the Pixel button starter are **dropped, not hidden**: the model, the commands
      and their files are gone, so nothing carries their weight. Old files keep opening (an unknown
      plugin-data key is ignored and a missing font family falls back), but they do not come back.
    - **A sprite an auto layout places is its whole board.** Hugging and a layout cannot both decide
      where a layer sits, and the artist already sized the board, so inside a layout the slot is the
      board. Outside one, hugging is unchanged; `absolute` on the layer brings hugging back.
    - The sprite's title is a canvas label, not a new widget: it joins `ToolState::labels`, so
      select and drag behave exactly as a frame's own name does, with no new command.
    - The brush shape joins the size field rather than keeping its own button (Aseprite reads that
      way, and he looked for it there); the shortcuts stay so nobody loses them.
    - The sprite's background is a **view** toggle, nothing in the file: an exported sprite and the
      layer in Design look the same whether it is on or off.
    - A vector pasted into a sprite is **rasterised, not linked**: it becomes ordinary pixels to be
      edited, and the vector it came from stays on the page untouched. Alpha is cut rather than
      feathered by default, since a pixel artist wants a sharp edge; `threshold: 0` keeps the alpha
      for anyone who wants the soft one. No new command: `pixel.paste` already drew a layer as
      pixels, so it gained `clipboard` and `threshold` instead of a second path.
    - The eyedropper takes what is **rendered** at that point, so over empty canvas it picks the
      page's own colour (the app's own eyedropper does the same). Picking transparency by clicking
      an empty art pixel is gone: the eraser is how a pixel is cleared.
    - "Selected colors" sits where the owner asked (between Fill and Stroke) and keeps everything it
      did. The app's own upstream section is "Selection colors", under Effects: a near name but a
      different thing, far apart in the panel, and he named this one himself.
- G11.4 movement (recommended option each time):
  - No physics engine: one cylinder against the world's axis-aligned boxes (two passes) plus the
    heightfield; a few hundred boxes per step is cheap at 60 Hz and the same on wasm.
  - Roll is Ctrl / controller X by default without adding an action to `GameSettings` (adding one would
    change how every saved file reads back); a file can still bind "roll" itself. The spec's B is crouch
    in the first-person defaults, so X was free.
  - Falls only knock down for now (no health yet); the damage numbers of the spec (4 m / 12 m) come
    with G11.5's health.
- G11.5 strikes (recommended option each time):
  - Attack is the existing "shoot" binding (left click / RT); weapons are the number keys 1–4. D-pad and
    wheel switching wait for G11.5's bindings.
  - The sword combo counts a click after 35% of the current strike; a strike blocks jump, roll and
    climbing until it ends.
- G11.5 foes and the bridge (recommended option each time):
  - Foes are cylinders pushed apart after moving, no pathfinding: husks walk straight at the hero and
    slide along solids. Health lives in the simulation; the Game variables carry it to the UI.
  - Arrows fly parallel to the camera from the shoulder. The aim dot sits on the hero's back until G11.6
    puts the camera over the shoulder; then the arrow aims at the point under the dot.
- G11.6 bow (Adriel's spec; recommended option where it left a choice):
  - Aim mode needs the bow: right click does nothing with a melee weapon.
  - Mouse 4 and mouse 5 both swap (a toggle), so the controller needs one button for it.
  - The crosshair point is computed in the simulation and arrows aim at it, so the dot never lies, even
    with the shoulder offset. The game draws only the dot; the designed UI can replace it.
- G11.6 camera, crowns and browser (the recommended option each time):
  - Easing back waits while the player steers instead of slowing down: turning the camera turns the
    stick's directions, and the hero would run in circles.
  - The view trails the hero only in a jump or a fall; on the ground it follows exactly.
  - Crowns fade with a screen-door pattern (discard), not blending: nothing to sort, the same on WebGL2,
    and the shadow stays whole.
  - Mouse 4/5 are cancelled only while a game plays, from one capture listener on the window (eframe
    already turns them into the Extra1 and Extra2 buttons).
- G11.2 world (Adriel was away; the recommended option each time):
  - The ground is a heightfield with alternating triangle splits, and the walking height is looked up in
    those same triangles, so what you see is what you stand on. Only integer hashing and smoothstep make
    it, so the golden checksums in `world_tests.rs` hold on every machine and in the browser.
  - A tuft is 3 blades in one instance (a third of the instances for the same look). Each chunk row of
    8 m is its own draw, with the vertex-buffer slice moved instead of `first_instance` (WebGL2 has none).
  - Third person has its own shadow map (2048 on desktop, 1024 on web); its texel size goes to the shader
    in `Uniform.bloom.w` (0 means the first-person 2048), so the arena is untouched. Near and far planes
    are 0.1 and 420 here (0.05 and 200 in the arena).
  - `scene.wgsl`'s fragment body moved into `fn shade` (entry points cannot be called) so the water
    fragment can light itself the same way; the arena's output is unchanged.
  - The third-person theme dims the arena's (fog x0.55, key x0.55, hemisphere x0.6, ambient x0.7), turns
    pixel textures off (clean look) and puts the one point light on the watchtower beacon.
  - Mountain and keep cards sit outside the walkable map and are flagged like the first-person gun: no
    fog and no scene lights, so they stay dark silhouettes. Orange is only emissive: the ring, the beacon,
    the tower windows and the waterfall.
- G11.3 hero and animation (Adriel was away; the recommended option each time):
  - Skinning runs on the CPU: each bone has its own rigid mesh, built once; every frame its vertices
    are moved by the bone matrix into the dynamic vertex buffer the hero already used, so the hero stays
    one draw call with its shadow and needs no shader change (no clash with G11.2's pipelines; works on
    wasm). A GPU bone buffer can come in G11.6 if profiling asks for it.
  - 18 bones (limit 24); keys hold Euler angles in degrees, quaternions at run time.
  - Only the equipped weapon is drawn (`Weapon` lives in the animator; G11.5 will set it). The bow is
    held in the left hand, and draw and sheathe are mirrored for it. The weapon moves from back to hand at
    a time written in the clip (`swap_at`). Weapons are angled along the forearm in the hand.
  - Crossfades start from the pose on screen and carry on with its own angular speed, which dies out (a
    light inertialization), so a change mid-swing never pops. The gait speed goes through a spring before
    it picks the blend.
  - The clip preview is debug-only (F6/F7, `cfg!(debug_assertions)`); it freezes movement input and
    brings the camera to 3 m.
  - Clean look (Adriel's change to the spec): the hero, cloak and weapons are solid flat-shaded parts.
    Each part only names a grey tone (0-5) of the scene theme, with no colour, texture or emissive of its
    own, so the third-person theme G11.2 owns (`renderer/tps/mod.rs`: palette, fog, no pixel textures)
    decides how it looks. An orange or white glow, if one is wanted later, would be a small emissive
    detail through the same material, not a second palette.
- G11.1 game kind (Adriel was away; the recommended option each time):
  - Both games take the same `figcraft_game::Input` (filled by `game/input.rs` and the presenter), so
    bindings, gamepad sticks and "the mouse is free" behave the same. The third-person simulation is a
    separate type (`figcraft_game::tps::Tps`), held next to the first-person `Game` in `Play`
    (`Play::tps`); Play picks one with `game::tps::sync` from the file's `kind` and routes the frame step,
    the drawing, the help line and `inspect` through `game/tps.rs`. A third kind later is one enum entry
    plus one more `Option` there.
  - The renderer keeps one scene pipeline: a `Snapshot` carries `focus` (where the key light's shadow map
    centres: the hero in third person, the origin in first person) and an optional hero. Third person
    gets its own static buffer (built the first time it is drawn) and no first-person portal light.
  - Camera yaw and pitch change every display frame (a mouse turn shows at once); the hero moves in fixed
    steps, using the camera yaw at that step. The picture is interpolated between two steps.
  - Jog is the default speed (5 m/s), a light stick walks slower, Shift runs (8.5), crouch (2.4) only
    slows down for now (no lower capsule). Gravity 20, jump 7 (about 1.2 m).
  - The new-file card is skipped in this crate's own tests (`cfg!(test)` in `kind_ui::after_run`): they
    create files all the time. The card is shown by `FigApp::run`, so File ▸ New, the + tab and the Home
    cards ask; the control channel (`engine.execute`) and `main.rs`'s first file never do.
- G10.1 Claude chat:
  - The CLI runs with `--strict-mcp-config` (only the `graybox` server), `--tools Read` (reading the
    images of G10.2), `--allowedTools "mcp__graybox Read"`, `--permission-mode dontAsk`,
    `--setting-sources project` (his user settings, plugins, hooks and skills stay out of it),
    `--disable-slash-commands`, in a scratch folder `%TEMP%\graybox-claude`. The prompt goes through
    stdin. `ANTHROPIC_API_KEY` is removed from its environment so it always uses his plan.
  - Only the native `claude.exe` is used (PATH, then `~/.local/bin`, `~/.claude/local`): a `.cmd`
    wrapper (npm install) cannot take the guide as an argument on Windows.
  - The control channel: with `--control` it is the one already open; otherwise `apps/figcraft`
    opens one on a free 127.0.0.1 port when the first message is sent (`chat_control.rs`). From then
    on that port stays open for the run (anything on this PC can drive the app through it, as with
    `--control`).
  - Chat state is a thread-local in the `claude` module (not in `FigApp`), so upstream state is
    untouched. Edits go to whichever file is active when Claude calls the tools; if he switches tabs
    mid-turn they land in the other file.
  - Stop kills the `claude` process and what it started (`taskkill /T` on Windows) and shows
    "Stopped." at once.
  - Errors are plain: not installed, `figcraft-cli` missing, not signed in (anything that looks like
    a login/401 problem), otherwise the last lines the CLI said.
  - The install now ships `figcraft-cli.exe` beside `graybox.exe` (`graybox-update-stable` skill);
    his installed copy in `C:\Users\Adriel\Apps\Graybox` does not have it until the next update.
- Play redraws its whole screen when a variant changes on hover. Costly unchanged layers (layer blur,
  big image fills) are kept between renders instead (owner's "essa aqui" screen: ~450 to ~120 ms per
  hover, identical pixels). Going further would mean redrawing only the changed area.
- Fonts (owner, 2026-11-04): Google Fonts / Noto families download to this computer only when picked
  (font picker's "Google Fonts" rows), never into the repo or the program. Sharing (`game.share`)
  puts the font store fonts the text uses into the file (`game.fonts`, base64, capped); whoever
  opens it loads them (`game::fonts::load_shared`, desktop and browser). System fonts never travel.
- State looks without special names (owner, 2026-11-04): hotbars and navigable menus show selected /
  focused / pressed / disabled with a variant the designer picks from the items' own variants
  ("When selected: Property 1 = hover"), or Auto (found by names like hover, selected, focused,
  pressed, disabled), or an orange outline. "Create a variant for it" adds one. Warnings say when
  an item is the original component or not a component copy. Older State=Focused files work on Auto.
- Hotbars (owner, 2026-11-04): an auto layout row marked as a hotbar keeps one selected slot in Play:
  keys 1-9 pick, the wheel (unless a map is open) and LB/RB step, without stopping the player. The
  selected slot shows its State=Focused variant.
- Wireframe hotbars (owner, 2026-11-06, experimental): when no slot is a component copy and the
  first slot is drawn differently from the second, the first slot is the selected look and the
  second the plain one. Picking slot 4 gives slot 4 the first one's look and the first the
  second's, at once, no animation: size, scale and rotation, fills, strokes, effects, corners and
  opacity move; what each slot holds and its place stay (auto layout reflows). Play only, the file
  is untouched. Identical slots keep the orange outline (`game::hotbar::base_looks`).
- Any monitor (owner, 2026-11-06): in Play the screen frame as designed is the reference size. It is
  scaled until its width or height meets the monitor's (nothing cut, no bars) and stretched along
  the other side to the monitor's shape; the layers' Constraints (Design tab) anchor them: Right +
  Top keeps a minimap in that corner, Center the crosshair in the middle, Left & Right stretches.
  A 16:9 design on a 16:9 monitor looks as before; 4K is the same layout twice as big. Overlays keep
  their designed size. The presenter's Fit / Fill options don't apply in Play (`game::screen_fit`).
- Named inputs (owner, 2026-11-04): the designer names keys/buttons (Prototype, nothing selected →
  Game inputs); a press fires the Game event of that name on the screen on top only, so one key
  can open a screen and close it from that screen. Every file starts with `pegar-item` on E /
  D-pad right. Keys can't clash with gameplay actions or other inputs.
- Maps (owner, 2026-11-04): any frame can be a map (Prototype tab). In Play, while the mouse is
  free, its content pans (mouse drag, left stick) and zooms (wheel; right stick or R2/R1 as chosen),
  between the chosen limits. The view is Play state only.
- Game behind a screen (owner, 2026-11-04): per top-level frame, Game running (default) / Game
  paused / No game, decided by the screen on top (overlay, else the frame). Paused and No game
  freeze the simulation and free the mouse. Game bars: a layer follows vida, municao or reserva as
  a share of its maximum (health max, magazine, starting reserve) and keeps its drawn width as
  the full mark; the binding of a variable to W stays as upstream has it.
- Component panel like Figma (owner, 2026-11-04): a set lists each property on one compact row
  that opens its editor; a variant shows only "Current variant" (its own values, changing one
  renames the variant). Not yet in the compact panel: drag to reorder properties, instance-swap
  default and preferred components (upstream's matrix had them). Upstream's panel tests run with
  the compact panel off (`game::components::COMPACT`).
- Navigable menus (2026-11-03): menu keys live in `menu_bindings`, separate from gameplay keys
  (WASD may move the player and the menu); a menu owns input only while the open screen has one,
  and the player stops moving meanwhile. A key/controller interaction on the open screen for the
  same input wins over the menu (Escape → Close overlay closes one overlay, not two). The first
  menu in layer order owns focus (tab bars switching menus are phase 2). A focused Disabled item
  keeps its look and gets the outline.
- Game screens are free-form (owner, 2026-11-03): no predefined screen types. The kit's screens
  only show what interactions can do. Files with old `screens` or inventory/pause/map bindings
  still open; those are dropped on load.
- Escape in Play frees the mouse only when no screen is open and the frame has no Escape
  interaction of its own (so a pause menu on Escape works). F10 always leaves Play.
- G9 (2026-11-06): a click on a top-level frame's background selects the frame (its hover outline
  already suggested it); a drag there still draws a marquee. Selection colors folds past three
  colours. Auto layout glides last 0.18 s (cubic ease in and out) and only on the canvas. A frame
  fill hidden by a covering layer isn't drawn, which removes the light line around screenshot
  frames. "Padding 0 stays 10" not reproduced (frame, instance and main all apply 0): tests pin it;
  waiting for the owner's steps.
- G9 anchoring (2026-11-07): a layer in a frame without auto layout takes the constraints of the
  third (each way) holding most of it; two thirds or more, or first third into last, stretches. Only
  when its middle is inside the frame (scroll content keeps its own), not inside instances, and not
  when the frame itself was resized (its layers move by their constraints then). Set by hand →
  `GameSettings::anchored` (not plugin data: `.fig` export warns about plugin data). Older layers
  change only when moved or with "Anchor layers by position".
- G9 corner styles (2026-11-07): `Corners::style` (`figcraft_doc::CornerStyle`, our
  `doc/src/corner_style.rs`): Round (upstream's, the only one smoothing shapes), Chamfer (straight
  cut, CSS `bevel`), Scoop (concave quarter circle around the corner, CSS `scoop`), Notch (square
  step, CSS `notch`), V-notch (a V opening half the size along each side, its tip at the full size
  on the diagonal). Every style fits the same size × size square, clamped like round corners, so
  the radius field grows and shrinks it. Round is not written to files (older files load as they
  were). Strokes offset each cut parallel to itself (mitred); other joins take the generic stroke
  outline. `node.set` `cornerStyle` (aliases bevel, inverse round, inset, inverted chamfer; null =
  round). The picker shows only when the selection has a radius or a style. `.fig` export warns
  (Figma draws round corners); code export (CSS, SwiftUI…) still writes plain border radius.
- Branding stops at what the user sees. Internal names stay upstream's: crates, `figcraft.exe`,
  the `.figcraft` extension, the settings folder (`FigCraft`, so settings are kept) and command ids.
  Messages that mention FigCraft in passing (errors, sharing) still do; renaming them would mean
  editing every language catalog.
- The game advances in fixed 1/60 s steps, at most 5 per frame; a late frame (hidden window,
  stall) drops the backlog instead of fast-forwarding. Same game on 30, 60 and 144 Hz displays.
- `crates/game` has no dependencies yet; `crates/ui-egui/src/game/` is where wgpu, input and
  audio will come in (it is the only place that may know about egui).

## Upstream hooks
Every place where we changed an upstream FigCraft file, so merges stay easy:
- G25.1 animated GIFs on the canvas.
  - `crates/render/src/lib.rs`: `mod gif_canvas`; `Options::time`; `render_one` draws at
    `opts.time` (was 0).
  - `crates/render/src/retained.rs`: `Frame::time`, `Sensitive::gifs` (from
    `gif_canvas::layers`); `patch` adds the areas of GIFs whose frame changed between the two times.
  - `crates/ui-egui/src/lib.rs`: `mod gif_canvas` (declared there with `#[path = "game/gif_canvas.rs"]`
    because `game/mod.rs` held another session's work in progress; move it there later) and the
    `FigApp::gifs` field; `crates/ui-egui/src/app.rs`: its default.
  - `crates/ui-egui/src/canvas.rs`: `show` calls `gif_canvas::tick` before `request_render`.
  - `crates/ui-egui/src/canvas/render.rs`: `JobKey::time`, `Job::time` from `app.gifs.time`.
  - `crates/ui-egui/src/canvas/render_worker.rs`: `Job::time`, `options` passes it, `same_request`
    compares it. The tests that build a `Job` (`zoom_preview_tests.rs`, `canvas_fixes_tests.rs`,
    `idle_tests.rs`) give `time: 0.0`.
- G20.9 painting stays light. `crates/engine/src/session/exec.rs`: `command_carries_import_bytes`
  counts `paint.put` (via `cmd::paint_layer::carries_pixels`), and `last_command` keeps no
  `paint.put` either: the command log keeps no copy of a stroke's pixels.
- G20.8 paint layers under their shape. `crates/ui-egui/src/panels/layers.rs`: `collect` skips a
  layer riding on another and lists it under that one's row (`game::paint::Riders`, with the new
  local `riders_rows`); `reveal_selection`, `start_rename` and `collapse_all` also open the row a
  painting is listed under (`game::paint::listed_under`); `key_nav` Left goes to it; `drop_layers`
  puts a layer dropped above a row above its paintings (`game::paint::drop_above`).
- G20.6 Alt + scroll in Paint mode. `crates/ui-egui/src/canvas/input.rs` (after the wheel and zoom
  are read, beside G16.9's Pixel mode line): `game::paint::alt_wheel` takes the wheel it used.
- G20.4 the colour panel pinned. `crates/ui-egui/src/app/commands.rs`: the `paint.color.pin` request
  goes to `game::paint::pin_request`. `crates/ui-egui/src/widgets/colorpicker.rs`: `sv_square`,
  `hue_slider` and `model_fields` made `pub(crate)` (used by `game/paint/colour.rs`).
- G20.3 layers while painting. `crates/ui-egui/src/panels/right.rs` `design`: after the header,
  `game::paint::sidebar` (the Layers section in Paint mode), then a separator when it showed.
  `crates/ui-egui/src/game/pixel/panel.rs` is ours (`text_button` now names itself for screen readers).
- G20.2 sharp exports. `crates/engine/src/cmd/edit.rs` `export.add`: the first row of a layer with
  a painting is `paint_layer::export::first_setting`. `crates/engine/src/cmd/file/export.rs`:
  `drawn_layers` adds `export::with_riders`, `copy_png` copies at `export::copy_scale`.
  `crates/ui-egui/src/panels/export_panel.rs` `section`: `game::paint::export_hint` under the rows.
- G20.1 a painting grows with its shape. `crates/engine/src/session/undo.rs`: `preview` settles a
  drag's preview inside `paint_layer::stretch::previewing` (a painting is only drawn stretched
  then), and `commit_interaction` calls `stretch::bake` (it is made on its new pixels as the
  drag ends). The rest is in our files (`cmd/paint_stretch.rs`, `paint_layer.rs` `follow`).

- G21 Figma parity. Our modules: `crates/engine/src/line_ends.rs`, `vector_untouched.rs`,
  `line_tool_tests.rs`, `tab_many.rs` (`mod` lines in `crates/engine/src/lib.rs`);
  `crates/ui-egui/src/game/line_label.rs`, `menu_parity.rs` (in `game/mod.rs`).
  - `crates/engine/src/cmd/edit/select.rs` `select_sibling`: several selected go through
    `tab_many::pick` first (G21.5).
  - `crates/ui-egui/src/canvas/overlays.rs` `selection_overlay`: a line's label is drawn by
    `game::line_label::draw` instead of under the box (G21.5).
  - `crates/ui-egui/src/menus.rs`, the canvas context menu: one call to `game::menu_parity::adjust`
    after Graybox's own insertions (G21.6).
  - `crates/engine/src/keymap.rs`: `]` and `[` listed first for Bring to front / Send to back, so
    menus show them (G21.6); `shortcut_parity_tests.rs` rows follow.
  - `crates/engine/src/canvas/tools/drag.rs` `resize_drag`: a line's end handles go through
    `line_ends::dragged` (Shift keeps the angle, Alt about the centre; was a 45° snap).
  - `crates/engine/src/canvas/vectoredit/pointer.rs` `vector_drag`, `VGesture::Points`: one end of a
    straight path dragged with Shift or Alt goes through `line_ends::straight_end`/`path_end`.
  - `crates/engine/src/canvas/vectoredit.rs` `end`: `vector_untouched::restore` first; `escape`:
    `vector_untouched::drop_lone_point` when a pen path ends (G21.4), the Move tool before leaving.
  - `crates/engine/src/canvas/tools/keys.rs` `escape`: selects nothing (was the parent first); the
    unused `Node` import dropped.
  - `crates/engine/src/keymap.rs`: `view.pixelPreview` also `Shift+Cmd+P`, `arrange.front`/`back`
    also `]`/`[` (Windows).
  - `crates/ui-egui/src/canvas/overlays.rs` `selection_overlay`: a line's label "length × 0".
  - Upstream tests changed to match: `shortcut_parity_tests.rs` (three rows),
    `selection_behaviour_tests.rs` (the Esc row), `pen_end_tests.rs` and
    `canvas/vectoredit/tests.rs` (the third Esc), `devfocus_tests.rs` (Esc in the focus view
    selects nothing, then leaves), `crates/ui-egui/src/proto_editor_tests.rs` (the second Esc
    selects nothing), `transform_behaviour_tests.rs` `lines_and_text` (Shift keeps the
    angle), `vector_fill_rule_tests.rs` `vector_layer` (makes its vector with `vector.create`:
    opening a rectangle and leaving no longer converts it).

- G24.1 The window as it was left (logic in our `apps/figcraft/src/window_state.rs`):
  - `apps/figcraft/src/main.rs`: `mod window_state;`; a `window` field on `App`; in `logic`, one
    line `w.observe(...)` (not while presenting); in `on_exit`, `w.save()` first; before
    `run_native`, the placer set as `options.viewport_hooks` only when not `--control`.
  - `apps/figcraft/Cargo.toml`: `egui-winit` (same version eframe uses, no default features) for
    its flash-free maximise.
- G24.2 Colour emoji (our files under `crates/ui-egui/src/game/`: `color_emoji.rs`,
  `emoji_catalog.rs`, `emoji_picker.rs`, and our `tree_list.rs`, `page_list.rs`, `docs/`):
  - `crates/ui-egui/locales/en.toml` and `pt-BR.toml`: the picker's group names and search
    strings, in the nested pages block beside the G13.6 picker strings.

- G22.5: `crates/engine/src/cmd/edit.rs` `effect.add`'s parameter doc lists `crt` and `paper`
  among the types (text only). The Unity export itself is ours (`unity_export.rs`, Live Link).
- G22.3 Flatten effects (the command, tracing, panel and menu are ours:
  `crates/engine/src/cmd/flatten_effects.rs`, `crates/render/src/trace.rs`,
  `crates/ui-egui/src/game/flatten_ui.rs`, each with tests):
  - `crates/engine/src/cmd.rs`: `pub mod flatten_effects;` and `list.extend(flatten_effects::specs());`.
  - `crates/engine/src/lib.rs`: `mod flatten_effects_tests;`.
  - `crates/engine/src/tests.rs` `every_command_survives_junk_params`: three junk rows.
  - `crates/render/src/lib.rs`: `pub mod trace;`.
  - `crates/ui-egui/src/panels/right/effects.rs` `effects`: last line calls
    `game::flatten_ui::panel`.
  - `crates/ui-egui/src/menus.rs`, the canvas context menu (6 lines, before our Turn into frame
    hook): the two Flatten effects items after Outline stroke when `game::flatten_ui::offered`.
- G22.2 Paper (the settings, drawing and fields are ours: `crates/doc/src/paper.rs`,
  `crates/render/src/paper.rs`, `crates/ui-egui/src/game/paper_ui.rs`, each with tests):
  - `crates/doc/src/lib.rs`: `pub mod paper; pub use paper::Paper;` and `mod paper_tests;`.
  - `crates/doc/src/props.rs`: `EffectKind::Paper`, a ninth `Effect::TYPES` row ("Paper",
    "paper"), `Effect::paper()`, its `of_type` and `label` arms.
  - `crates/doc/src/colors.rs` `for_each_color_mut`: Paper in the no-colour arm (fmt split the arm
    over lines).
  - `crates/render/src/lib.rs`: `pub mod paper;` and `mod paper_tests;`.
  - `crates/render/src/draw.rs` `layer_effects`: the Paper arm; `draw_layer`: Paper counts as a
    layer effect for drop shadows (fmt rewrapped that line).
  - `crates/svg/src/lib.rs` `raster_whole` and `crates/pdf/src/draw.rs` (the raster condition):
    Paper drawn by the renderer, like Texture.
  - `crates/format/src/fig/export/paint.rs` `figma_effects` and `effect`: Paper left out with a
    warning, like CRT. `crates/vectordrawable/src/warnings.rs` and `walk.rs`: `Warn::Paper`.
  - `crates/engine/src/cmd/arrange.rs` (scaling: Paper's Scale scales),
    `crates/engine/src/dev/devinspect.rs` (a Paper row), `crates/engine/src/effects_tests.rs`
    (`effect_add_takes_every_type` lists Paper and counts `Effect::TYPES`).
  - `crates/ui-egui/src/panels/right/effects.rs` `effect_settings`: the Paper arm calls
    `game::paper_ui::fields`. `crates/ui-egui/src/game/mod.rs` (ours): the modules.
- G22.1 Texture rebuilt (`crates/render/src/organic.rs` and `organic_tests.rs` are ours):
  - `crates/render/src/grain.rs` `texture`: rewritten as the owner asked; it calls
    `crate::organic::texture` (upstream's square-cell scatter is gone), and the module's first
    doc line says so.
  - `crates/render/src/lib.rs`: `pub mod organic;` and `mod organic_tests;`.
  - `crates/doc/src/props.rs` `Texture::default`: size 4 (was 0.5).
  - `crates/engine/src/effects_tests.rs` `scaling_scales_grain_and_glass`: a new texture's size
    doubled is 8 (was 1).

- G23 vector brushes. The brushes are ours (`crates/pathops/src/organic.rs`,
  `organic/kit.rs`, `organic/kit/tests.rs`, `crates/ui-egui/src/game/brush_taper.rs`,
  `crates/render/tests/g23_brush_sheet.rs`); upstream is touched at:
  - `crates/doc/src/props.rs` `Brush`: fields `organic`, `grain`, `pressure`, `fade_start`,
    `fade_end`, `loop_ends`, `seam`, `angle` (Default, `sanitized`), `graybox_bits`,
    `pressure_or_default`; `reach_factor` takes Pressure into account.
  - `crates/pathops/src/brush.rs`: `PRESETS` (`taper` labelled Smooth; `nib`, `pencil`,
    `charcoal`), `outline` (`organic::pressed` in `scale`, `organic::seam`,
    `organic::stretch_unit(id, brush, &line, width)`).
  - `crates/render/src/draw.rs` `cached_stroke_outline`: hashes `graybox_bits`.
  - `crates/engine/src/cmd/props.rs` `BRUSH_HELP` and `cmd/edit.rs` `stroke.brush` doc.
  - `crates/engine/src/brush_tests.rs`: `vector_brush_settings_through_commands`.
  - G23.4 (faded ends; ours: `crates/pathops/src/organic/fade.rs` + `fade/tests.rs`,
    `crates/render/src/stroke_fade.rs`, `crates/pdf/src/stroke_fade.rs`, the `g23_stroke_fade.rs`
    tests in render, svg and vectordrawable):
    - `crates/pathops/src/organic.rs`: `pub mod fade;`.
    - `crates/pathops/src/brush.rs`: `STRETCH_STEPS`, `MAX_STRETCH_STEPS` and `stretch` are
      `pub(crate)`.
    - `crates/render/src/lib.rs`: `pub mod stroke_fade;`.
    - `crates/render/src/draw.rs`: `fill_masked` (after `fill_paints`), and `draw_content`'s
      stroke paints through `stroke_fade::fill`.
    - `crates/svg/src/lib.rs`: `stroke_paths` calls `faded_stroke` (new method) for a faded brush.
    - `crates/pdf/src/lib.rs`: `mod stroke_fade;`; `crates/pdf/src/draw.rs`: the stroke loop is
      `self.stroke_paints(...)`.
    - `crates/vectordrawable/src/walk.rs`: `strokes` keeps the bands with the area and calls
      `faded_stroke` (new method, a clipped group).
  - `crates/ui-egui/src/panels/right/stroke.rs`: `brush_art` (no grain in the preview, drawn as loose segments),
    `brush_row` (the menu filtered by `organic::kit::handles`).
  - Locales `en.toml`, `pt-BR.toml`: Calligraphy, Charcoal, Smooth.
- G19.2 Turn into frame. The command is ours (`crates/engine/src/cmd/frame_shape/turn.rs` and
  `rule.rs`, modules of `cmd/frame_shape.rs`, registered in its `specs()`: no new line in
  `cmd.rs`).
  - `crates/ui-egui/src/menus.rs`, the canvas context menu (6 lines, after our hook for Join
    selection): "Turn into frame" under Frame selection when
    `game::corner_style_ui::turns(app)`.
  - `crates/engine/src/tests.rs` `every_command_survives_junk_params`: one more junk row beside
    G19.1's two.
- G19.1 A frame's own shape. The data, the commands and the interface are in our files
  (`crates/doc/src/frame_shape.rs`, `crates/engine/src/cmd/frame_shape.rs`,
  `crates/ui-egui/src/game/corner_style_ui.rs`); upstream is touched at these one- or two-line
  hooks, each calling `figcraft_doc::frame_shape` or `cmd::frame_shape`:
  - `crates/doc/src/lib.rs`: `pub mod frame_shape;` (and its test module).
  - `crates/doc/src/geometry.rs` `shape_path` (first lines: a frame with a shape answers its
    outline) and `hits_node_itself` (the frame arm: hit inside the outline).
  - `crates/render/src/draw.rs` `side_strokes` (none for a shaped frame) and
    `draw_children_clipped` (`square_aligned` is false for one, so it clips by its path).
  - `crates/render/src/lod.rs` `splat_fills` and `crates/render/src/glass.rs`
    `RoundedRect::of`: a shaped frame is no rectangle.
  - `crates/svg/src/lib.rs` (the per-side stroke shortcut of `W`): not for a shaped frame.
  - `crates/engine/src/cmd.rs`: `pub mod frame_shape;` and its `specs()`.
  - `crates/engine/src/derived.rs` `normalize`: `cmd::frame_shape::settle` (after
    `paint_layer::follow`: an edited helper's outline goes into its frame) and
    `cmd::frame_shape::follow` (at the end: the helper stays over the frame).
  - `crates/engine/src/canvas/vectoredit.rs` `end` (first line: `cmd::frame_shape::ended`).
  - `crates/engine/src/doc_state.rs` `clean_selection` (last line: `cmd::frame_shape::orphaned`).
  - `crates/engine/src/canvas/tools/pointer.rs` `marquee_within` (`cmd::frame_shape::holds`).
  - `crates/engine/src/canvas/shape_handles.rs` `target` (no radius handles for a shaped frame,
    beside the G18.2 line for paintings).
  - `crates/engine/src/assets/components/sync.rs` `fresh_root` (after the instance keeps its
    own plugin data: `frame_shape::inherit(&mut fresh, comp)`).
  - `crates/engine/src/tests.rs` `every_command_survives_junk_params` (two junk rows).
  - `crates/ui-egui/src/shortcuts.rs` `enter_text` (the last arm, was `_ => false`:
    `game::corner_style_ui::enter`).
  - Two upstream tests met the new behaviour and got a line each:
    `crates/ui-egui/src/dash_pattern_tests.rs` `scene` (its rectangle gets a chamfer, so the word
    "Round" its tests click is the stroke menu's, not the Corner style picker's) and
    `crates/ui-egui/src/field_tests.rs` `typing_auto_is_zero_only_where_zero_is_the_automatic_value`
    (an Escape after an Enter pressed with no field in focus, which now opens the frame's shape).
  - Ours, changed with it: `crates/render/src/covered.rs` `covers` and
    `crates/render/src/draw.rs` `inset_outline` (a shaped frame does not fill its box).
- G18.11 A painting's resolution: `crates/engine/src/tests.rs`
  `every_command_survives_junk_params` (two junk rows for `density`). Nothing else upstream: the
  command and the default are in our `cmd/paint_resolution.rs` (a `#[path]` module of
  `cmd/paint_layer.rs`), the resampler in our `crates/paint`, the interface in our
  `game/paint/resolution.rs`.
- G18.10 Vector lines inside a shape: `crates/engine/src/canvas/tools.rs` `ToolState` (one field,
  `graybox_inside`: the layer `paint.pencil {inside}` named); `crates/engine/src/cmd/file.rs`
  `export_file` (the G18.1 hook now calls `paint_layer::flattened_for(doc, ids)` and exports the
  ids it gives back, so lines clipped to a shape go out masked in SVG and PDF);
  `crates/engine/src/cmd/file/export.rs` `export_area` (a layer's room is first asked of
  `paint_layer::inside::shown_bounds`: a clipped layer takes the room of what shows of it);
  `crates/engine/src/tests.rs` `every_command_survives_junk_params` (`inside` added to the two
  junk rows of `paint.pencil`, and one row more). Not upstream: the target and where a line lands
  are in our `cmd/paint_inside.rs` (a `#[path]` module of `cmd/paint_layer.rs`), the coverage
  picture in our `crates/render/src/paint_layer.rs`, the tag and the clipped preview in
  `game/paint/vector.rs`.
- G18.9 A painted shape moves with its painting: `crates/engine/src/derived.rs` `normalize`
  (right after its early return: `cmd::paint_layer::follow(doc, before, &mut touched)`);
  `crates/engine/src/canvas/tools/drag.rs` `move_down` (after `target` is found:
  `cmd::paint_layer::base_when_selected`, a press on a painting clipped to a selected layer is
  a press on that layer). Not upstream: both functions are in our `cmd/paint_layer.rs`; the
  two-row bar, the tips, the undo of waiting strokes and the save that places the piece are in
  `crates/ui-egui/src/game/paint/` (`before_run` was already called by the "G18 warm-up" hooks below).
- G18.8 Vector pencil: `crates/engine/src/canvas/tools.rs` `ToolState` (one field,
  `graybox_pencil`: what `paint.pencil` set); `crates/engine/src/canvas/tools/pen.rs`
  `pencil_finish` (after the two-points check: the Pencil's stroke is made by
  `cmd::paint_layer::pencil::finish`; Marker and Highlighter go on as upstream);
  `crates/ui-egui/src/canvas/overlays.rs` `pen_overlay` (the pencil's branch first asks
  `game::paint::pencil_preview`, which draws the stroke in hand and says so);
  `crates/ui-egui/src/canvas/input.rs` (the pressure kept for the tools goes through
  `game::paint::pencil_pressure`); `crates/engine/src/tests.rs`
  `every_command_survives_junk_params` (two junk rows for `paint.pencil`). Not upstream: the
  command and the stroke are in our `cmd/paint_pencil.rs` (a `#[path]` module of
  `cmd/paint_layer.rs`), the fit in `crates/paint/src/fit.rs`, the chip and the preview in
  `game/paint/vector.rs`.
- G18.7 Selection: `crates/ui-egui/src/icons.rs` / `icons/draw.rs` (six icons drawn in code:
  `SelectEllipse`, `SelectNew`, `SelectAll`, `Deselect`, `SelectInvert`, `Feather`);
  `crates/engine/src/tests.rs` `every_command_survives_junk_params` (two junk rows for
  `paint.select`, `paint.clear`, `paint.transform`, `paint.paste`). Not upstream: the commands
  are in our `cmd/paint_select.rs` (a `#[path]` module of `cmd/paint_layer.rs`), the masks in
  `crates/paint/src/select.rs` and `place.rs`.
- G18.6 Layers: `crates/render/src/draw.rs` `draw_layer` (a layer clipped to the one below it is
  drawn by `paint_layer::clipped`), and `mask_pixels` and `draw_masked` made `pub(crate)` for
  it; `crates/ui-egui/src/panels/layers.rs` `node_icon` (a paint layer shows the brush) and the
  row's icon (`game::paint::row_mark` draws the clipped layer's arrow before it).
- G18.6 leftovers: `crates/doc/src/geometry.rs` `masked_out` (first lines →
  `paint_tiles::clipped_out`: a layer clipped to the one below it takes no click where that layer
  doesn't show; every hit test already asks `masked_out`), and `covers` there made
  `pub(crate)` for it.
- G18 warm-up: `crates/ui-egui/src/app/commands.rs` `FigApp::run` and
  `crates/ui-egui/src/control.rs` `handle` (`"engine.execute"`): one line each before the
  command runs → `game::paint::before_run` (a save, an export or closing the file waits for the
  strokes still to be painted).
- G18.5 Stabilisation: `crates/ui-egui/src/app/commands.rs` UI request (`"paint.steady"` →
  `game::paint::steady_request`); `crates/ui-egui/src/canvas/input.rs` `send` (every pointer
  event to the tools goes through `game::paint::steady_pencil`, which gives the pencil's stroke
  the steadied point and anything else its own; before a release it first sends the moves
  `game::paint::steady_pencil_end` gives, a smoothed stroke's last steps to the pointer).
- G18.4 Pen: `crates/ui-egui/src/app/commands.rs` UI request (`"paint.pen"` →
  `game::paint::pen_request`); `crates/ui-egui/src/control.rs` `ui_input` (a `{touch}` event →
  `game::paint::control_touch`, which makes the touch and the pointer events a window makes of
  it); `docs/control-protocol.md` (that event, in `ui.input`'s list).
- G18.3 Brushes: `crates/ui-egui/src/app/commands.rs` UI requests (`"paint.brush.import"` and
  `"paint.brush.remove"` → `game::paint::library_request`); `crates/ui-egui/src/icons/draw.rs`
  `draw_painting` (the smudge redrawn). Everything else is in our own files
  (`crates/paint-gpu`, `crates/paint`, `crates/engine/src/cmd/paint_layer.rs`,
  `crates/ui-egui/src/game/paint/`).
- G18.2 Paint mode: `crates/ui-egui/src/toolbar.rs` `mode_switcher` (the first mode is
  `(Icon::PaintBrush, "Paint")` in place of Draw; comments) and `pick_mode` (mode 0 calls
  `game::paint::enter_from_switcher` and returns); `crates/ui-egui/src/icons.rs` (`PaintBrush`,
  `Smudge`) and `crates/ui-egui/src/icons/draw.rs` (`draw_painting`, and its arm in `draw`);
  `crates/ui-egui/src/pen_mode_tests.rs` (the switcher's tests say Paint, and expect the Move
  tool after it); `crates/ui-egui/src/panels/right.rs` `header`
  (`game::paint::kind_label`: a paint layer is a Painting) and
  `crates/ui-egui/src/panels/right/paints.rs` `appearance` (`game::paint::in_selection`: no
  Corner radius for a painting); `crates/engine/src/canvas/shape_handles.rs` `target` (no
  radius handles on a paint layer). `tr("Draw")` is still used by `game/docs/sign.rs`, so the key
  stays alive.
- G18.1 Paint mode and the paint layer's travels: `crates/ui-egui/Cargo.toml` (`figcraft-paint`);
  `crates/ui-egui/src/lib.rs` `FigApp` (field `paint: game::paint::Editor`);
  `crates/ui-egui/src/app.rs` (`paint: Default::default()` where the app is made; in `ui`,
  `game::paint::tick(self)` now takes the app); `crates/ui-egui/src/app/commands.rs` UI requests
  (`"paint.mode"` → `game::paint::ui_request`, `"paint.brush"` → `game::paint::brush_request`);
  `crates/ui-egui/src/canvas/render.rs` `request_render` (`game::paint::view` after the tilt
  view: the canvas's picture leaves the open painting out); `crates/ui-egui/src/canvas.rs`
  (`game::paint::draw` before `handles::draw`: Paint mode draws the open painting and hides the
  handles); `crates/ui-egui/src/canvas/overlays.rs` (`game::paint::or_pixel` in place of
  `game::pixel::active`); `crates/doc/src/lib.rs` (`mod paint_tiles;`) and
  `crates/doc/src/library.rs` `node_images` (a painting's tiles count as the node's images);
  `crates/engine/src/derived.rs` `normalize` (`paint_layer::settle`: a resized paint layer gains
  or loses pixels); `crates/engine/src/cmd/edit/clipboard.rs` (`paint_layer::copy_tiles`);
  `crates/engine/src/cmd/file.rs` and `cmd/file/export.rs` (`paint_layer::flattened` for SVG and
  PDF); `crates/engine/src/tests.rs` (a third junk row for `paint.*`). Not upstream:
  `game/pixel/{input,mod,pill,panel}.rs` and `game/tilt_ui.rs` (ours) call Paint mode first.
- G18 painting: `Cargo.toml` `[workspace.dependencies]` (`figcraft-paint`, `figcraft-paint-gpu`,
  and ProCraft's `procraft-engine` + `procraft-gpu` pinned to a commit; `Cargo.lock` follows);
  `xtask/src/layers.rs` `TABLE` (`("paint", 2)`, `("paint-gpu", 3)`); `crates/engine/Cargo.toml`
  and `crates/render/Cargo.toml` (`figcraft-paint`); `crates/ui-egui/Cargo.toml`
  (`figcraft-paint-gpu`, desktop targets only); `crates/engine/src/cmd.rs` (`pub mod paint_layer;`
  and `paint_layer::specs()` in `registry`); `crates/engine/src/lib.rs` (`mod paint_layer_tests;`);
  `crates/engine/src/tests.rs` `every_command_survives_junk_params` (two junk rows for `paint.*`);
  `crates/render/src/lib.rs` (`pub mod paint_layer;`); `crates/ui-egui/src/app.rs` `ui` (after
  `poll_dialog`: `game::paint::tick()`, which hands the engine the brush renderer); `NOTICE` (the
  ProCraft paragraph). Not upstream: `crates/render/src/pixel.rs` `fill` (ours) calls
  `paint_layer::fill` first.
- `crates/ui-egui/src/present/layout.rs` `layout`: in Play the frame is sized and scaled by
  `game::screen_fit::fit` (anchoring to any monitor).
- `Cargo.toml` `[workspace.dependencies]`: `figcraft-game` path entry.
- `crates/ui-egui/Cargo.toml`: depends on `figcraft-game`.
- `crates/ui-egui/src/lib.rs`: `pub mod game;`.
- `xtask/src/layers.rs` `TABLE`: `("game", 2)`.
- `crates/ui-egui/src/theme.rs` `paint_wordmark`: calls `game::brand::paint_wordmark`.
- `crates/ui-egui/src/windows.rs` `title_of`: calls `game::brand::window_title`.
- `crates/ui-egui/src/dialogs.rs`: About window title and `about_body` text (`game::brand`).
- `crates/ui-egui/src/toolbar.rs` Help menu: `game::brand::ABOUT`.
- `apps/figcraft/src/main.rs` and `startup.rs`: window / error box title `game::brand::FULL_NAME`.
- `apps/figcraft/build.rs`: Windows `ProductName`, `FileDescription`, `CompanyName`.
- `crates/ui-egui/src/panels/proto_panel.rs` `prototype`: calls `game::prototype_section` after the
  prototype settings.
- `crates/ui-egui/src/app/commands.rs` `game.settings`: selects nothing and shows the Prototype tab.
- `crates/ui-egui/src/present/chrome.rs` `finish`: sounds scaled by `Play::volume`.
- `crates/engine/src/proto_run.rs` `play_interactions`: calls `cmd::game::aim_animations_at_instances`.
- `crates/ui-egui/src/panels/component_panel.rs` `instance_section`: a set or main component goes to
  `game::components::section` (compact Properties / Current variant) before upstream's matrix.
- `crates/ui-egui/src/canvas/proto_canvas.rs` `draw` / `input`: a connection dropped on another variant
  of the source's set becomes Change to (`game::proto_targets::variant_at`).
- `crates/ui-egui/src/canvas/proto_canvas.rs` `noodles`: with a selection, only the selected screens'
  connections (`game::proto_targets::shows_connection`).
- `crates/ui-egui/src/panels/proto_panel.rs` `prototype`: `game::screen_ui::section` (game behind the screen,
  game bar) after the menu section.
- `crates/ui-egui/src/present/navigate.rs` `display`: maps show their content moved and zoomed
  (`game::map::apply`).
- `crates/engine/src/cmd/arrange.rs` `scale_node`: an instance scaled (itself or inside a scaled frame)
  gets its "size" override, so a variant change keeps its size (upstream only marked layers inside
  instances).
- `crates/engine/src/canvas/tools/drag.rs` `move_down` (`board_background`, and the selection-box
  fallback) and `pointer.rs` `hover`: a selected top-level frame with layers marquees instead of being
  dragged, and shows no hover over its background (`tools/frame_work.rs`, new, `mod` in `tools.rs`;
  `frame_work_tests` in `lib.rs`); `draw.rs` `board_click`: Shift-click takes a selected frame out.
- `crates/ui-egui/src/present/actions.rs` Change to: `cmd::game::keep_instance_size` before the swap.
- `apps/figcraft/src/main.rs`: with nothing to open, start in the most recent file that still exists.
- `crates/ui-egui/src/services.rs` `Services::cursor_screen_pixels` (desktop Windows: `mouse_position`
  crate) and `canvas/input.rs` `import_dropped`: dropped files land under the mouse.
- `crates/engine/src/fonts/download.rs` `catalog_families` (+ wasm stub in `fonts.rs`); `typography/picker.rs`: the
  font store's families not installed listed under "Google Fonts: downloads when picked";
  `typography/fields.rs`: a pick runs `game::fonts::fetch`.
- `crates/engine/src/cmd/game_share.rs` `share`: `cmd::game::embed_shared_fonts` before publishing.
- `crates/ui-egui/src/app.rs` `frame`: `game::fonts::load_shared`.
- `crates/ui-egui/src/theme.rs` `install_fonts`: Inter stays a fallback behind Space Grotesk (shortcut glyphs).
- `crates/render/src/effect_cache.rs` (new, `mod` in `lib.rs`) and `draw.rs` `draw_layer`: a layer blur and a
  plain image layer reuse their pixels while unchanged (same node `Arc`, place, size, scale, colour
  profile, image bytes, GIF frame); drop shadow casters only for layers with drop shadows.
- `crates/engine/src/canvas/tools/draw.rs` `up` (+ `board_click`): a click without a drag on the
  background of a top-level frame selects it (upstream: deselects); `selection_behaviour_tests`
  row changed to match.
- `crates/engine/src/selection/selection_colors.rs` `collect`: colours group by how they read
  (8-bit channels, whole percent), so near-equal greys are one row.
- `crates/ui-egui/src/panels/selection_colors.rs` `section`: shows by `game::color_fold::shown` (one
  colour too, when it comes from more than the one selected layer); header from `game::color_fold` (folds
  past three colours to a preview and "+N").
- `crates/render/src/covered.rs` (new, `mod` in `lib.rs`) and `draw.rs` `draw_content`: a frame fill
  a layer inside covers completely (opaque, axis-aligned, whole box) is not drawn (no light seam).
  Same file: `draw.rs` `inset_outline` (the ring builder of `stroke_area`, pulled out as a function) and the
  fill call in `draw_content` use `covered::fill_under_stroke` (fill inset under an opaque inside stroke).
- `crates/ui-egui/src/canvas/render.rs` `request_render` and `canvas.rs`: the drawn document goes
  through `game::layout_ease::view`; the canvas repaints while layers glide.
- `crates/ui-egui/src/panels/typography/spacing.rs` `spacing_input`: Alt and a drag anywhere on a
  spacing field scrubs it (`game::alt_scrub`). Number fields do it upstream since v0.17 (merged
  2026-11-10: our `widgets.rs` Alt-scrub was dropped for theirs).
- `apps/figcraft/src/main.rs` (`set_startup_update_check(false)`), `crates/ui-egui/src/toolbar.rs` (Help
  menu row removed), `menus.rs` (`help.checkForUpdates` does nothing) and `dialogs/updates_ui.rs`
  (`check` kept, unused): no FigCraft update check or prompt; its menu string is kept in `game/brand.rs`.
- `crates/ui-egui/src/lib.rs` (`font_watch` field) and `app.rs` `frame`: `game::font_watch::tick`
  looks at the font folders in the background when the window comes back to the front and walks them
  again only when a font file came or went (no refit: a walk reports most families as changed).
- `crates/engine/src/boolean_box.rs` (new, `mod` in `lib.rs`) and `derived.rs` `normalize` step 3: a
  boolean group's box is its result's bounds (after `fit_to_children`).
- `crates/ui-egui/src/canvas/handles.rs` `al_zones`: no padding bands (no padding handles on the
  canvas; gap handles stay).
- `crates/engine/src/anchors.rs` (new, `pub(crate) mod` in `lib.rs`), `derived.rs` `normalize` (after step
  3) and `cmd/props.rs` `"constraints"`: layers placed or moved in a frame without auto layout anchor
  by position (9-slice thirds) until set by hand (`GameSettings::anchored`); `game.anchors.auto`.
- `crates/ui-egui/src/panels/right.rs` `position_fields`: `game::anchor_ui` (Figma-like constraints
  with a clickable box; "Anchor layers by position" for a frame); `constraints_row`/`pretty` kept unused.
- Upstream tests changed for position anchoring: `history_behaviour_tests` scene and
  `canvas_fixes_tests::a_selected_layer_shows_its_constraint_guides_in_its_frame` anchor by hand.
- `crates/engine/src/shift_select.rs` (new, `mod` in `lib.rs`) and `canvas/tools/drag.rs` press: Shift-click
  adds the layer at the selected layers' depth (same top-level frame), not the plain click's level.
- `crates/engine/src/rect_to_frame.rs` (new, `mod` in `lib.rs`), `cmd/structure.rs` `wrap` and
  `cmd/component.rs` (passes `wrapOnly`): "Frame selection" on one rectangle makes it the frame.
- `crates/ui-egui/src/menus.rs` canvas context menu: "Set as frame background" (`game.image.toBackground`,
  in `cmd/game.rs`) after "Crop image" for one image layer in a frame.
- `crates/engine/src/canvas/tools/drag.rs` `resize_drag`: Ctrl crops images inside auto layout too
  (not a layer with its own auto layout, nor one with a min/max size in an auto layout parent).
- `crates/ui-egui/src/panels/right/paints.rs` `paints`: a Fill/Stroke linked to one paint style is one row
  (`game::style_fill`: swatch, name, detach), not the style's paints.
- `crates/ui-egui/src/widgets/colorpicker.rs` gradient "Rotate 90°": `game::gradient_turn::quarter` (a
  linear gradient turns about the layer's middle; others about their centre).
- Upstream v0.17 merge (2026-11-10): `theme.rs` dark `text_tertiary` raised to 136 (upstream's 3:1
  contrast test); `shortcut_parity_tests` pins F9 (`game.play`); `canvas_fixes_tests` pencil preview
  uses a light page (Graybox pages start dark); `crates/text/build.rs` keeps Space Grotesk and
  JetBrains Mono in web builds next to upstream's `FIGCRAFT_EMBED_SCRIPTS`/`FIGCRAFT_WEB_FONTS`.
- `crates/engine/src/canvas/vectoredit.rs` `ensure_vector`: a whole ellipse edits with four points
  (`ellipse_points.rs`, new, `mod` in `lib.rs`).
- `crates/ui-egui/src/canvas/overlays.rs` selection overlay: hidden while the Pen draws a path.
- `crates/engine/src/canvas/tools/drag.rs` pen drag: 8 screen px pull out no handle (was 3); press
  filter: a Cmd/Ctrl press always starts a marquee (not the selection-box drag either), leaving out
  the layer it began on; `draw.rs` `board_click` turns a Cmd/Ctrl click into the deep select.
  `selection_cache_tests` moves with Control (snapping off) instead of Cmd.
- `crates/engine/src/cmd/structure.rs` `join`: several layers joined have their meeting ends welded
  (`weld.rs`, new, `mod` in `lib.rs`; 2 units).
- `crates/ui-egui/src/toolbar.rs`: no Game settings button beside Play (`main_width` counts 5 cells).
- `crates/ui-egui/src/panels/layout_panel.rs` `dimensions`: an upright line shows its length as H
  (`game::line_dims`).
- 9-slice (`crates/doc/src/nine_slice.rs`, `pub mod` in doc `lib.rs`; stored as plugin data
  `graybox.nineSlice`): `crates/render/src/draw.rs` `draw_layer` (now `pub(crate)`) calls
  `nine_slice::draw` (new, `mod` in render `lib.rs`); `cmd/props.rs` `resize_node` keeps a sliced
  layer's children put; `game.nineSlice.set` in `cmd/game.rs`; UI: `panels/right.rs` (section just
  above Export since G16.7), `canvas.rs` (cuts drawn), `canvas/input.rs` (cuts dragged) →
  `game::nine_slice_ui`.
- Pseudo-localization: `crates/engine/src/pseudo.rs` (new, `pub mod`); `canvas/render.rs` draws
  `game::pseudo_view::view(doc)`; `canvas.rs` banner; switch in `game::prototype_section`.
- Unity export: `crates/engine/src/unity_export.rs` (new), `game.unity.export` in `cmd/game.rs`
  (skipped by the junk sweep in `tests.rs`: it writes files), `GameSettings::{unity_dir,
  unity_frames}`; UI `game::unity_ui` (frame switch via `panels/proto_panel.rs`, settings part, export
  on save from `app.rs`). The Unity side is C# (`integrations/unity/`, a UPM package): the one place
  that isn't Rust, as Unity plugins can't be.
- `crates/ui-egui/src/bidi.rs` `single_line`: control height capped to the row, so rename fields edit
  on the same line as the name (theme interact size 24 > row 20).
- `crates/ui-egui/src/panels/proto_panel.rs` `prototype`: calls `game::menu_section` for one
  selected layer (after Scroll behavior).
- `crates/ui-egui/src/present/player.rs` `player`: calls `game::menu_overlay` right after `draw`.
- `crates/ui-egui/src/present/actions.rs` `texture`: in Play, a changed screen asks
  `game::frames` and shows its last image meanwhile.
- `crates/doc/src/game.rs` and `crates/engine/src/cmd/game.rs` are ours (game settings, game commands).
- CRT effect (`crates/doc/src/crt.rs`, `crates/render/src/crt.rs` are ours):
  - `doc/src/lib.rs`: `pub mod crt; pub use crt::{Crt, CrtDirection};`, `mod crt_tests`.
  - `doc/src/props.rs`: `EffectKind::Crt`, `Effect::TYPES` entry, `crt()`, `of_type`, `label`,
    `backdrop_radius` arm. `doc/src/colors.rs`: no-colour arm.
  - `engine/src/cmd/arrange.rs` (scale: line size), `engine/src/dev/devinspect.rs` (row),
    `engine/src/effects_tests.rs` (type list).
  - `format/src/fig/export/{paint,layer,assets}.rs`: `figma_effects` leaves CRT out.
  - `vectordrawable/src/{walk,warnings}.rs`: `Warn::Crt`.
  - `render/src/lib.rs` (`mod crt`, `band_overlap` none with a CRT, `render_alone` filter),
    `render/src/backdrop.rs` (`has_effects`, `effects` arm), `render/src/draw.rs` (reach arm,
    `crt::clear_under` before the layer's composite), `render/src/effect_cache.rs`,
    `render/src/retained.rs` (`sensitive`).
  - `ui-egui/src/panels/right.rs` (imports), `ui-egui/src/panels/right/effects.rs` (the CRT
    fields arm and `CrtField`).
- Corner styles (`crates/doc/src/corner_style.rs`, `ui-egui/src/game/corner_style_ui.rs` are ours):
  - `doc/src/props.rs` `Corners::style`; `doc/src/lib.rs` (`pub mod corner_style`, `CornerStyle`,
    `mod corner_style_tests`); `doc/src/node.rs` (component set corners use `..Default`);
    `doc/src/geometry.rs` `shape_path` (rect-like outlines through `corner_style::outline`).
  - `render/src/draw.rs` `side_strokes` and `stroke_area` (styled rings), `render/src/glass.rs`
    `RoundedRect::of` (round only), `svg/src/lib.rs` stroke shortcut (round only).
  - `format/src/fig/export/shape.rs` (stroke geometry), `layer.rs` (warning).
  - `engine/src/cmd/props.rs` (`cornerStyle` / `cornerShape`, help, override group "corners"),
    `automation/inspect.rs` (`cornerStyle` when not round), `cmd/edit/clipboard.rs` (copied and
    pasted with the radius), `tests.rs` (junk sweep rows), `lib.rs` (`mod corner_style_tests`).
  - `ui-egui/src/panels/right/paints.rs` `appearance`: `game::corner_style_ui::section` after the
    radius row; Corner smoothing only for round corners. `ui-egui/src/game/mod.rs`: the module.
- Claude chat (G10.1; `crates/ui-egui/src/game/claude/` and `apps/figcraft/src/chat_control.rs` are ours):
  - `crates/ui-egui/src/game/mod.rs`: `pub mod claude;`.
  - `crates/ui-egui/src/app.rs` `frame`: `game::claude::tick` (with the other game ticks) and
    `game::claude::show` after `updates_ui::show` (the panel).
  - `crates/ui-egui/src/app/commands.rs`: `"game.claude.toggle"` arm in the UI requests.
  - `crates/engine/src/cmd/game.rs`: `game.claude.toggle` (asks the UI; no params).
  - `crates/ui-egui/src/toolbar.rs`: the chat button after Play; `main_width` counts 6 cells and 4 gaps.
  - `crates/ui-egui/src/icons.rs` / `icons/draw.rs`: `Icon::Chat`.
  - `apps/figcraft/src/main.rs`: `mod chat_control;`, `claude::control::set_port` when started with
    `--control`, and `chat_control::open_if_asked` in `App::logic`.
- Game kind and third person (G11.1; `crates/ui-egui/src/game/{kind_ui,tps}.rs`, `renderer/tps/`,
  `crates/game/src/tps/`, `crates/engine/src/cmd/game_kind.rs` are ours):
  - `crates/doc/src/game.rs` (ours): `GameKind`, `GameSettings::kind`.
  - `crates/engine/src/cmd.rs`: `pub mod game_kind;` and `list.extend(game_kind::specs())`;
    `crates/engine/src/lib.rs`: `mod game_kind_tests;`.
  - `crates/ui-egui/src/app/commands.rs` `run`: `game::kind_ui::after_run` (a new file asks its game);
    `crates/ui-egui/src/app.rs` `frame`: `game::kind_ui::show` (the card), after the Claude panel.
  - `crates/ui-egui/src/present/game.rs` `show`: `game::tps::sync` (which game runs), `game::tps::paint`
    (draws it), and the help line for third person.
  - G11.3, same `show`: `game::tps::debug_keys` after `sync` (clip preview keys, debug builds) and the
    help line now comes from `game::tps::help(play)`.
  - G11.5, same file: `game::tps::respawn_on_request` after the first-person respawn,
    `game::tps::drain_events` for the events, `game::tps::bar_share` first in `bar_widths` (a
    first-person bar on stamina stays full), `game::tps::variables` in `publish` (the first-person values
    as fixed arrays too), `game::tps::dead` in the help line. `crates/ui-egui/src/game/screen_ui.rs`
    (ours): the Stamina bar choice.
  - G11.6, same file: `game::tps::paint` takes the crosshair flag (`!doc.game.hide_crosshair`).
  - G11.6, `crates/ui-egui/Cargo.toml`: the wasm `web-sys` features gain `Window`, `Performance`,
    `EventTarget`, `Event`, `MouseEvent` and `AddEventListenerOptions` (the mouse 4/5 listener).
  - `crates/ui-egui/src/game/mod.rs` (ours): `Play::tps`, hooks in `frame` and `inspect`, the Game picker
    first in `prototype_section`; `browser_buttons::playing()` in `frame` (G11.6).
- Documents (G13.1; `crates/doc/src/docs.rs`, `crates/engine/src/cmd/docs.rs`, `crates/ui-egui/src/game/docs/` are ours):
  - `crates/doc/src/lib.rs`: `pub mod docs;`, `Document::docs` (serde default, skipped when empty), its
    initialiser in `without_pages`, `mod docs_tests;`.
  - `crates/engine/src/cmd.rs`: `pub mod docs;` and `list.extend(docs::specs())`; `engine/src/lib.rs`:
    `mod docs_cmd_tests;`.
  - `crates/ui-egui/src/state.rs`: `LeftTab::Documents`. `icons.rs` / `icons/draw.rs`: `Icon::Document`.
  - `crates/ui-egui/src/panels/layers.rs`: the rail item, the header title (like Assets) and the match arm
    that calls `game::docs::panel`. `app.rs`: the panel's accessible label, and in the central panel
    `game::docs::show_editor` before `canvas::show`. `app/commands.rs` `run`: `game::docs::before_run`.
    `control.rs`: `leftTab: "documents"`. `game/mod.rs`: `pub(crate) mod docs;`.
  - `crates/ui-egui/locales/en.toml` and `pt-BR.toml`: a "Graybox: Documents" block of strings at the end
    of `[ui]` (the other languages show English until translated).
  - G13.3: `crates/doc/src/lib.rs`: `pub mod docs_md;` and `mod docs_md_tests;`. `crates/engine/src/lib.rs`:
    `mod docs_page; mod docs_render;` and the test mods `docs_export_tests`, `docs_page_tests`.
    `crates/engine/src/tests.rs`: `"doc.export"` in the junk sweep's skip list (it writes files). Locales:
    "Put on the canvas", "Export as PDF…", "Export as Markdown…", "Document put on the canvas".
  - G13.6: `crates/ui-egui/src/game/mod.rs`: `pub(crate) mod emoji_picker;` and `mod page_icon_tests;`.
    `crates/engine/src/tests.rs`: two page-icon junk entries. Locales: "Change the icon…", "Double-click
    to change the icon", "Game", "Work", "People", "Nature" (the unused "Icon" removed).
  - G13.4: `crates/doc/src/lib.rs`: `pub mod docs_version;` and `mod docs_version_tests;`.
    `crates/engine/src/lib.rs`: `pub mod doc_versions` (what the editor needs: `code_of`, `intact`,
    `hand_font`, `when`) and `mod docs_version_tests;`. `crates/engine/src/tests.rs`: two junk entries
    for `doc.version.*`. Locales: the version, signature, compare and decision-log strings
    ("Version {n} · {state}" replaces "Version {n} · draft" and "Version {n} · closed, it can no longer
    change").
  - G13.2: no new hook. Locales: the block editor strings ("Turn into, duplicate, colour, delete"
    replaces "Turn into, delete"; "Heading {n}", "List", "To-do", "Decision", "Who", "When", "Why",
    "Brown", "Purple"...).
  - G13.2 `/` menu: no new hook. Locales: "Type “/” for blocks", "Blocks", "No results", "Toggle list".
  - G13.2 moving blocks: no new hook. Locales: "Click for the menu, drag to move" replaces "Turn into,
    duplicate, colour, delete".
  - G13.2 tables: no new hook. Locales: "Header row", "Insert row above", "Insert row below", "Insert column left", "Insert column right", "Delete row", "Delete column".
  - G13.2 images: `crates/ui-egui/src/pending_open.rs`, `pending_opens`: the card title arm also matches `doc.block.image` (pictures dropped on a document). Locales: "or drop one here", "Drop images to add them here".
  - G13.2 embeds: no new hook. Locales: "Live", "Pinned", "This layer was deleted", "Show a frame or component of this file", "Choose a layer", "No frames or components", "Frame or component", "Follow the layer", "Choose another layer".
  - G13.2 swatches, shapes, mentions, selection: no new hook. Locales: "Colour swatch", "Colour name".
  - G13.2 fonts and pastes: `crates/ui-egui/src/shortcuts.rs`, after `game::pixel::paste_events`:
    `game::docs::canvas_input` drops the keys, clipboard events and image pastes meant for the canvas
    while a document is shown (undo, redo and the app's own keys pass). Locales unchanged.
  - G13.8: `crates/ui-egui/src/app.rs`, the Documents hook in the central panel: `show_editor`'s answer
    also hides the canvas toolbar while a document is shown. Locales: "Start with".
  - G13.2 formatting words: no new hook. Locales: "Bold", "Highlight", "Paste a link".
- Nested pages (G9; `crates/doc/src/page_tree.rs`, `crates/engine/src/cmd/page_tree.rs`,
  `crates/ui-egui/src/game/tree_list.rs` and `page_list.rs` are ours):
  - `crates/doc/src/lib.rs`: `pub mod page_tree;`, `Document::page_tree` (serde default, skipped when
    empty), its initialiser in `without_pages`, `validate` (reports a nesting that is not in order, so
    loading repairs it), `repair` (calls `settle_pages`), `mod page_tree_tests;`.
  - `crates/engine/src/cmd.rs`: `pub mod page_tree;` and `list.extend(page_tree::specs())`;
    `engine/src/lib.rs`: `mod page_tree_tests;`; `engine/src/tests.rs`: three junk entries in the sweep.
  - `crates/engine/src/cmd/page.rs`: `page.add` (`parent`), `page.select` (`reveal`), `page.delete`
    (`subpages`, `before_delete`), `page.duplicate` (`place_copy`), `page.move` (`settle_pages`);
    `cmd/view.rs` `page_step`: `reveal`.
  - `crates/ui-egui/src/panels/layers.rs`: `pages` calls `game::page_list::show` instead of drawing its own
    list (the old loop is gone); `delete_page` asks via `game::page_list::ask_before_delete`;
    `page_rename_start_id`, `layer_drag_id` and `dragged_layers` became `pub(crate)`; the `trf` import went.
  - `crates/ui-egui/src/game/mod.rs`: `pub(crate) mod page_list;` and `tree_list;`.
    `game/docs/tree.rs` now draws through `tree_list` (same look and behaviour).
  - `crates/ui-egui/locales/en.toml` and `pt-BR.toml`: a "Graybox: nested pages" block of strings.
- G16 pixel art (the code is ours: `crates/pixel`, `crates/engine/src/cmd/pixel.rs`,
  `engine/src/pixel_tests.rs`, `crates/render/src/pixel.rs`, `crates/ui-egui/src/game/pixel/`):
  - `Cargo.toml`: `figcraft-pixel` path entry; `xtask/src/layers.rs`: `("pixel", 2)`; engine,
    render and ui-egui `Cargo.toml`: depend on it.
  - `crates/engine/src/cmd.rs`: `pub mod pixel;` and `list.extend(pixel::specs())`;
    `engine/src/lib.rs`: `mod pixel_tests;`; `engine/src/tests.rs`: two junk rows in the sweep.
  - `crates/render/src/lib.rs`: `pub mod pixel;`; `render/src/draw.rs` `draw_content`: fills go through
    `pixel::fill`, which draws other paints through the new `fill_paints` helper.
  - `crates/ui-egui/src/lib.rs`: field `FigApp::pixel`; `app.rs`: its default; `game/mod.rs`:
    `pub(crate) mod pixel;`.
  - `crates/ui-egui/src/canvas.rs`: in Pixel mode `game::pixel::draw` instead of `handles::draw`;
    `canvas/input.rs`: `game::pixel::input` after panning, `game::pixel::off_canvas` when the pointer
    is off the canvas; `canvas/overlays.rs`: no selection box in Pixel mode.
  - `crates/ui-egui/src/shortcuts.rs`: key events go through `game::pixel::key` first.
  - `crates/ui-egui/src/app/commands.rs`: the `pixel.mode` UI request.
  - `crates/ui-egui/src/toolbar.rs`: `show` gives the bar to `game::pixel::toolbar` in Pixel mode;
    the mode switcher has a fifth mode "Pixel" (widths and Play position follow); `pill`, `divider`,
    `tool_cell`, `done_button`, `pretty_shortcut` and the size constants became `pub(crate)`.
  - `crates/ui-egui/src/panels/right.rs`: `game::pixel::section` after Effects (above Layout
    until G16.6).
  - `crates/ui-egui/src/icons.rs` and `icons/draw.rs`: `PixelArt`, `PixelPerfect`, `Tiles` (drawn in code).
  - G16.2: `panels/right.rs`: `game::pixel::colors::section` after Selection colours;
    `shortcuts.rs`: `game::pixel::paste_events` after the key filter (an image paste while a sprite
    is edited pastes its copied pixels, and from G16.10 a picture copied in another program too);
    `icons.rs` / `icons/draw.rs`: `Marquee`, `MagicWand`,
    `Outline`, `ReplaceColor`, and the pixel icons moved into `draw_pixel_art` (one arm in `draw`).
  - G16.3: `render/src/draw.rs` `draw_layer`: the 9-slice hook now calls `pixel::layer` (Pixel
    text, then `nine_slice::draw`); `render/src/nine_slice.rs` (ours) leaves pixel layers to
    `pixel`; `engine/src/cmd/game.rs` (ours): `game.nineSlice.set` and `game.image.toBackground`
    call `cmd::pixel::kit` for pixel layers.
  - G16.4: `render/src/images.rs` `animation_clock`: one line, `pixel::tick` adds pixel layers'
    frames to the clock (Prototype and Play redraw when a frame is due).
  - G16.5: `engine/src/tests.rs`: `pixel.export` in the junk-sweep skip list (it writes files);
    `crates/pixel/Cargo.toml` (ours) uses the workspace `image` for GIFs.
  - G16.6: `icons.rs` / `icons/draw.rs`: `Shade` (in `draw_pixel_art`).
    Follow-ups: `widgets/colorpicker.rs`: `PickerTarget::Pixel {which}` (`current_paint`, `write` passes `live` to `picker_write` (G16.9),
    no paint-type or blend rows, `game::pixel::colors::picker_rows` before "On this page");
    `icons.rs` / `icons/draw.rs`: `Timeline`.
  - G16.7: `panels/layout_panel.rs` `dimensions`: `game::pixel::board::dims_row` (a board's W and H
    in art pixels, in Pixel mode); `panels/right.rs`: the 9-slice section moved above Export;
    `canvas/input.rs`: the Pixel mode hook returns `!game::pixel::has_cursor` (its own pointer
    over a mirror handle or a board side stays).
  - G16.8 (colours and the background): `icons.rs` / `icons/draw.rs`: `Checkerboard` (in
    `draw_pixel_art`); `panels/right.rs`: `game::pixel::colors::fill_section` takes the Fill
    section's place while a sprite is edited, and `colors::section` moved from under Selection
    colours to between Fill and Stroke.
  - G16.8: no other new hook, and one **removed**: pixel fonts are gone, so `crates/text/src/fontdb.rs`
    `replace_font_bytes` / `FontDb::replace_bytes` and their re-export in `crates/text/src/lib.rs`
    were deleted (upstream text is untouched again). The sprite's title reuses the engine's own
    `tools::labels` list from our module, so the canvas needed no change.
  - G16.9: `crates/ui-egui/src/canvas.rs` `CanvasState::dragging` is `pub(crate)` (was private) so
    Pixel mode can end the press a double-click left open.
  - G16.9: `crates/engine/src/doc_state.rs` `History::evicted` (a counter, bumped in `push_undo`
    where the cap drops the oldest step) so Pixel mode's undo floor follows the cap.
  - G16.9: `crates/ui-egui/src/canvas/input.rs` `input`: one line after `wheel_zoom` calls
    `game::pixel::alt_wheel` (Alt + scroll sizes the brush in Pixel mode and takes that wheel).
  - G16.9: `crates/ui-egui/src/widgets/colorpicker.rs` `write`: passes `live` to
    `game::pixel::colors::picker_write` (a Selected colors change follows the drag).
  - G16.9: `crates/ui-egui/src/widgets.rs` `number_field_impl`: Esc applies the typed number like
    Enter (`// Graybox:`); upstream test `field_tests` updated to match.
  - G16.9: `crates/ui-egui/src/icons.rs` / `icons/draw.rs`: `NineSlice` (drawn in `draw_pixel_art`).
- G17 (3D rotation of layers): workspace `Cargo.toml` (`figcraft-tilt`), `xtask/src/layers.rs`
  (`tilt` at L0), `crates/doc/Cargo.toml` (depends on `figcraft-tilt`), `crates/doc/src/lib.rs`
  (`pub mod tilt`); `crates/doc/src/geometry.rs` `hit_rec` and `layers_at` (the point goes back
  through a tilted layer's warp, `tilt::flat_point`); `crates/render/src/lib.rs` (`mod tilt`;
  `export_bounds`: a tilted layer exports its `paint_bounds`); `crates/render/src/draw.rs`
  `draw_layer` (`tilt::draw` before `pixel::layer`), `bounds_within` (`tilt::grow`),
  `paint_bounds` (`tilt::inside_tilted`); `crates/engine/src/cmd.rs` (`mod tilt`, its specs);
  `crates/engine/src/canvas/tools/keys.rs` `Session::hit` (runs the hit test as `hit_shown` inside
  `tilt::with_flat`, edit flat); `crates/engine/src/tests.rs` (two junk entries);
  `crates/ui-egui/src/canvas/render.rs` `request_render` (`tilt_ui::view`); `canvas.rs`
  (`tilt_ui::draw`); `panels/right.rs` (`tilt_ui::section` under Position);
  `present/transition.rs` `smart_interpolate` (`tilt_ui::lerp`); `crates/engine/src/cmd/edit/select.rs`
  `layers_at` and `crates/ui-egui/src/menus/select_layer.rs` (inside `tilt::with_flat`, edit flat);
  `xtask/src/layers.rs` `same_layer_ok` (`figcraft-tilt` → `figcraft-geom` within L0).
  G17.2: `crates/render/src/lib.rs` `raster_bounds` (a tilted layer: `paint_bounds`);
  `crates/svg/src/lib.rs` `raster_whole` and `crates/pdf/src/draw.rs` (a tilted layer is embedded as
  its picture); `crates/engine/src/canvas/tools/pointer.rs` `Session::pointer` (`cmd::tilt::pointer`);
  `tools/handles.rs` `handle_at` (`cmd::tilt::handle_point`); `tools/keys.rs` `arc_handles_shown`
  (`!cmd::tilt::selected_tilted`); `crates/ui-egui/src/canvas/outline.rs` `node_quad` and
  `outline_shape`, `canvas/frame_labels.rs` `draw` (`tilt_ui::warp`/`drawn`); `canvas/overlays.rs`
  `selection_geometry` (`tilt_ui::drawn_box`); `canvas/input.rs` (`tilt_ui::input`, the round handle).

- G9 owner's batch (2026-11-13): `crates/engine/src/canvas/tools.rs` (`Gesture::PenDrag.press`,
  `pen_wobble`), `tools/pen.rs` `pen_down` (Shift: no out handle, 45°), `tools/drag.rs` (pen drag:
  Shift or wobble makes no curve), `vectoredit/pointer.rs` (the same in vector edit; `pen_tests`);
  `crates/pathops/src/brush.rs` (four presets; stretch shapes from `organic::stretch_unit` per
  subpath after `seam_on_a_side`; scatter size × `organic::envelope`), `pathops/src/lib.rs`
  (`pub mod organic`); `crates/doc/src/props.rs` `Brush` (`taper`, `taper_start`, `taper_end`,
  sanitized); `crates/render/src/draw.rs` `cached_stroke_outline` (hashes the taper settings);
  `crates/engine/src/cmd/props.rs` `BRUSH_HELP` and `cmd/edit.rs` `stroke.brush` doc (new presets,
  taper keys); `crates/ui-egui/src/panels/right/stroke.rs` `brush_row` (`game::brush_taper::rows`);
  locales (Brush pen, Dry brush, Chalk); `crates/engine/src/lib.rs` (`mod design_eraser`, tests),
  `cmd/view.rs` `tool.set` and `boards/board.rs` `tool.eraser` (the Eraser needs no board),
  `boards/board/tools.rs` `board_down` (Eraser in design files) and `erase_at`
  (`design_eraser::erasable`, no document clone); `crates/ui-egui/src/toolbar.rs` (`GROUPS` pen group
  with the Eraser, `MODES` = Draw · Pixel · Design, `mode_switcher`, `pick_mode`, widths),
  `pen_mode_tests.rs` (Draw instead of Prototype/Inspect, no-Prototype test),
  `panels/right.rs` `right_panel` (`game::inspect_button::show` left of Play);
  `crates/ui-egui/src/canvas/handles.rs` `al_zones` (`gaps.clear()`), `gap_handle_tests.rs` (both
  ignored). Upstream fixes taken on their own, no merge: #1741 (0aba3f76, 61389cdd) and #2222
  (c48d844d, 4c91f908, 529134b8, bae366ba, ec105d0f; plus `..Default::default()` for
  `Corners::style` in `format/src/fig/export_tests.rs`).
- The G1–G6 commit 32b0bc22 changed more upstream files (present/*, toolbar, theme, services,
  prefs, proto model…) without listing them here; to list.

## Known issues (not ours)
- With craft-fonts in the build, `components_scale_tests::editing_deep_mains_keeps_every_override_and_matches_a_full_rebuild`
  fails when the whole engine suite runs in parallel and passes alone (also with the scale fix
  reverted); `board_tables_tests::a_double_click…` passes now.
- This machine now builds with `../craft-fonts` (plus the Graybox faces, see FONTS.md); the same three
  engine tests still fail (board tables row growth, .fig font names, example .fig export).
- Fail on this Windows machine before the G4 rework too: `fig_export_assets_tests::every_example_keeps_its_variables_and_styles`
  (.fig export drops the starter kit's number→text binding) and `fig_font_names_tests`
  (depends on installed fonts).
- `figcraft-engine` test `board_tables_tests::a_double_click_types_in_the_cell_and_its_row_grows_with_the_text`
  fails on this machine at upstream commit `db3cb317` too, before any game change (checked on a
  clean worktree). Probably text measurement without `../craft-fonts`. Everything else in
  `cargo xtask ci` passes. `collab_live_tests::edits_sync_and_undo_takes_back_only_your_own`
  failed once and passed on the rerun (flaky).
- Dev machine (Arch): the web target comes from `pacman -S rust-wasm` (no rustup).

## Next
- G20 (painting at any size, exports, layers and colour while painting): G20 done (G20.1 to G20.4); G19.3 waits.

- G24 (window and colour emoji) is done. For the owner to try: the window after a restart with
  two monitors (only one was here), and Win + . in his own text fields. Not built, should he ask:
  colour emoji inside every text field (see Decisions).

- G23 (vector brushes) is done. For the owner: try the seven brushes with his tablet (pressure)
  and say which look still feels wrong. G23.4 made Fade start / end real transparency: he should
  try them and say whether the fade's curve feels right.
- G19 (frames that can do what shapes do; spec
  [`specs/2026-11-27-frame-shapes-design.md`](specs/2026-11-27-frame-shapes-design.md)): G19.1
  and G19.2 are done. Next G19.3: Corner radius in the panel for a shaped frame, the vector
  pencil inside one, an instance's own shape, the Unity mask (the `unity-livelink` agent).
- G18 (Painting) is complete. For the owner, with his One by Wacom and his own brush files: the
  checklist at the end of the G18.9 entry above ("Only the owner can check"); what does not work
  or was left out is one list in the spec
  ([`specs/2026-11-26-paint-mode-design.md`](specs/2026-11-26-paint-mode-design.md), "Limits and
  what is left out"). Not built, should he ask: a painting that also follows its shape's
  duplicate and delete; a colour picker beside the bar; painting in the browser.
- Found in G18.8, fixed in G22.5: the Unity export (`crates/engine/src/unity_export.rs` `sprite`)
  renders each sprite over its layer's box, so what a layer paints outside its box is cut: half
  the width of a centred stroke, of any line. Growing the sprite changes `layout.json` and the
  Live Link package's side (the `unity-livelink` agent's work).
- G11 (third-person game; spec [`specs/2026-11-11-third-person-design.md`](specs/2026-11-11-third-person-design.md)).
  Milestone G11 is done (`PLAN.md`); the installed copy comes with the batch install. Left from
  G11.6: one real mouse 4/5 click in the browser, the string hand's dip mid-draw.
- Navigable menus phase 2: tab bars (LB/RB) switching the menu below; spatial focus for layers
  without auto layout. To check: Tab sent through the control channel did not open the starter
  Inventory in Play (the controller's View did).
- G0.3: checkpoint and recovery copy every 2 minutes.
- G2.3: try controllers on Linux/macOS (gilrs code is in).
- G7: share link opening in Play (code is in, untested).
