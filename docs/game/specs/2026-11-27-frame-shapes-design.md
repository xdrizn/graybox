# G19 — Frames that can do what shapes do (design)

Owner's request (2026-11-27, in Portuguese): "quero que frames tenham a opcao de cantos iguais as
das formas e funcione pra limitar o conteudo dentro deles, basicamente quero que seja permitido
fazer tudo que da pra fazer com uma forma, mascara, adicionar nós extras pra poder fazer frames de
formas diferentes, etc". Game UI use: a panel, a portrait or a minimap that is a hexagon, a
slanted banner or any drawn outline, and still a frame: it holds layers, lays them out and cuts
them by its outline.

What was already there (checked in the installed build): a frame has Corner radius, a radius per
corner, Corner style (Chamfer, Scoop, Notch, V-notch) and Clip content, and its content is cut by
the styled corner. The Corner style picker only showed once the radius was above 0, which hid it.
What was missing is a frame with a free outline that cuts its content.

## Decided with the owner (2026-11-27)

- **P1 Corner style** is always shown, for frames and rectangles, also at radius 0.
- **P2 Editing a frame's outline**: the frame selected and Enter, or **Edit shape** in the Design
  panel, opens the point editing a shape has (add points, curves, delete, a corner per point). A
  double click keeps going into the content.
- **P3 Turn into frame** (right click and a command) on an ellipse, polygon, star, rectangle or
  drawn vector gives a frame with that outline, fill, stroke and effects, same place, same look.
- **P4 Auto layout** arranges the layers by the frame's rectangular box; the outline only cuts.
  First version: the outline cuts in Graybox, in Play and Prototype and in picture exports (PNG,
  SVG, PDF). Unity comes after, as its own step.

## What the owner sees (G19.1)

- A frame (or a component) selected: the Design panel has **Edit shape** beside Corner style.
  Enter does the same. The frame's outline shows its points; he drags them, adds one on a side,
  bends a side, rounds a point, deletes one, exactly as on a vector shape. Enter or Esc leaves.
- The frame is now that outline: its fill, its stroke (inside, centre, outside) and its effects
  follow it, and with Clip content on, what it holds is cut by it. Off, the layers show whole,
  as with any frame.
- A click inside the frame's box but outside its outline is not a click on the frame.
- The frame's box is always the box around its outline: dragging a point outwards grows the box,
  and the layers inside stay where they are on the page.
- Resizing the frame stretches the outline with it.
- **Reset shape** (Design panel) makes it the rectangle of its box again.
- Corner style at radius 0: the picker is there. A style chosen at radius 0 is kept and draws as
  soon as a radius is set; while it draws nothing yet (a style other than Round, no radius) a
  line under the picker says "Shows once Corner radius is above 0", and the picker's tip says the
  same at any time.
- Each step is one Ctrl+Z. Save, reopen, copy, paste and duplicate keep the outline. An instance
  draws its main component's outline and follows it when the main's changes.

## What the owner sees (G19.2): Turn into frame

- Right click on a rectangle, an ellipse, a polygon, a star, a closed vector or a boolean group:
  **Turn into frame**, under Frame selection. The layer looks as it did, in the same place and the
  same box; it is a frame now, with Clip content on: what he drops or draws into it is cut by its
  outline. Its fill, stroke and effects are the shape's. One Ctrl+Z gives the shape back.
- It is the same layer (the Layers panel row stays where it was, prototype links stay).
- A rectangle becomes an ordinary frame with the same corners (Corner radius and Corner style go
  on working). Any other shape becomes a frame with a shape of its own, edited with Edit shape.
- The lines drawn inside the shape with the pencil, and its painting, go into the frame and show
  only on it, as before.
- A shape with a hole (a ring) or several parts keeps them, however they were drawn: the hole and
  the gap cut what goes in too. So does a hole of a boolean group.
- A turned shape stays turned. In an auto layout nothing moves: its place, its order and its room
  are the same.
- A mask stays a mask, and a shape clipped to another stays clipped to it. An instance follows
  when the shape in its main component is turned.
- A boolean group becomes a frame with the outline it drew; its shapes are gone (they are the
  outline now).
- Not offered, and refused by the command with the reason:
  - no area: a line, an open path, a boolean group that draws nothing;
  - what a frame could not draw the same: loose lines beside a closed area, areas with a fill of
    their own, points whose stroke has a corner of its own, over 4096 points, lines drawn inside a
    shape that is 9-sliced and stretched (a 9-sliced frame stretches what it holds);
  - no shape: text, a painting, pixel art, a part of a board object, the points of a frame being
    edited, a group, a section, an instance, a frame;
  - a shape that belongs to something else: to an instance, to a boolean group (at any depth).

## How it is built

**The outline is data of ours on the frame.** `graybox.frameShape` in the frame's plugin data
holds `{width, height, network, unclosed?}`: a vector network in the frame's own space and the size of the
box it was drawn for. Drawn, it is scaled to the box the frame has now. A frame without the key is
read and written exactly as before, so upstream and older Graybox builds open the file and see an
ordinary frame (older builds draw the rectangle). `crates/doc/src/frame_shape.rs`.

**One hook makes everything follow.** `figcraft_doc::geometry::shape_path` is what the renderer,
the clip, the shadows, the hit test, the selection outline and the SVG and PDF writers ask a layer
for its outline. For a frame with the key it answers the outline. A handful of places that took a
shortcut for "a frame is a rectangle" (a square clip, strokes per side, the far-zoom splat, the
"this covers everything behind it" test, glass, the SVG stroke shortcut) step aside for such a
frame. All are listed in STATUS, "Upstream hooks".

**The box is the outline's bounds.** The renderer paints a frame inside its box, so the outline
never leaves it: every time the outline changes, the frame's box becomes its bounds and the frame's
children are shifted back so they stay where they were on the page (an auto layout frame arranges
them again instead).

**Editing reuses the vector editor through a helper.** The editor edits vector layers, and a frame
is none (it holds layers). While a frame's shape is edited a helper stands in: a vector layer on
the page, drawn exactly over the frame, with the outline for network and nothing to paint. Every
edit of the helper is copied into the frame as the edit is settled (`derived::normalize`), in the
same undo step and during the drag too, so what he sees move is the frame itself. Leaving the
editor removes the helper without an undo step (as the editor already does with an empty layer); a
helper brought back by an undo, or found in a file saved mid-edit, is removed the same way.
`crates/engine/src/cmd/frame_shape.rs`.

Why a helper and not a new kind of frame or a field on the node: a field changes the file format
and every place upstream builds a node; the helper costs four one-line hooks.

**Turn into frame changes the layer's kind in place** (`cmd/frame_shape/turn.rs`): the outline
the shape draws (as when a shape is edited as a vector) is given to the same layer, now a frame
that clips. The layers marked as clipped to it (`graybox.paint.clip`, G18.6 and G18.10) are moved
into it and lose the mark.

The frame keeps the shape's box: `FrameShape` is stored for that box, and the outline may take
only a part of it (a star's). The helper of Edit shape is placed over the outline's bounds, not
over the box. Only an outline that reaches out of its box makes the box its own bounds.

A frame is drawn, clipped, clicked and exported by the non-zero rule, and a vector may be even-odd
(the vector editor makes its holes that way). `cmd/frame_shape/rule.rs` turns round the loops that
need it: a loop that lies in another runs the other way than the one right round it. It then
compares the areas that the two rules fill (the non-zero one never fills less, so the same area is
the same shape). When they differ (an outline that crosses itself) the outline is traced along
what the even-odd rule fills. Loops are listed from the point where a vector's stroke starts, so
dashes and width profiles start there too.

A whole ellipse or ring is drawn as a line that ends where it began without being closed, and
dashes and brushes treat that line's two ends as ends. Its frame's shape says so (`unclosed` in
`FrameShape`, left out of the file when false), and the outline is drawn the same way. The first
edit of a point closes it, as for an ellipse edited as a vector.

A shape that is 9-sliced and stretched gets the outline it has at the size its 9-slice was set for,
which is how it is drawn: its round corners keep their radius.

**Commands** (all in the Actions palette; each is one undo step, but `frame.shape.edit`, which is none):
- `frame.shape.from {ids?}` → `{ids}` (Turn into frame)
- `frame.shape.edit {id?}` → `{id, helper}`
- `frame.shape.set {id?, points: [[x, y, radius?], …]}` (3 to 1024 points, straight sides, in the
  frame's own units) → `{id, width, height}`
- `frame.shape.reset {ids?}` → `{ids}`

## Steps

- **G19.1** Free outline, clip, Edit shape, Reset shape; the Corner style picker always shown.
- **G19.2** Turn into frame (P3).
- **G19.3** The rest: Corner radius in the panel setting every point of a shaped frame; the
  vector pencil inside a shaped frame checked and fixed where needed (a painting inside one is
  cut by the outline already: checked in G19.1); instances with a shape of their own; Unity (a
  mask from the outline in the Live Link package).

## Limits (G19.1)

- **Unity**: the export has never cut a frame's content (Clip content is not sent, for any
  frame). A shaped frame goes as its own sprite, which has the outline's shape, with its layers
  on top, whole. Nothing is lost and nothing crashes; what is outside the outline shows in Unity
  until the mask step (G19.3).
- **Corner radius in the panel** does nothing for a shaped frame: each point has its radius, set
  in Edit shape. The panel says so in the picker's place.
- **An instance** takes its main component's shape; Edit shape on an instance, or on a frame
  inside one, is refused with "change the shape in its main component".
- **While editing**, the helper shows in the Layers panel as "Shape of (frame)", and the Design
  panel shows the helper's own fields.
- **A frame that hugs its content** stops hugging on the side(s) it hugged when its shape is
  edited: the outline gives the size.
- **The inside of the outline** is filled by the winding rule (an outline that crosses itself
  fills both loops).
- **.fig export** writes the frame as a rectangle (the format has no such frame).
- **Turn into frame** (G19.2):
  - A frame's stroke is drawn over what the frame holds. Lines drawn inside a shape with the pencil
    were over its stroke; in the frame they go under it.
  - Those lines showed as much as the shape did (faint on a faint fill, on its outside stroke too,
    not at all where it had no fill). In the frame they show all over the inside of the outline,
    and the frame's opacity, blend mode and effects apply to them as well.
  - A polygon's or a star's corner radius becomes curves in the outline (more points than corners).
    The points of an outline that crosses itself by the even-odd rule change (it is traced).
  - Dashes shift on a hole that has to be turned round, unless they fit its sides, and along areas
    that share a side. Those of an ellipse shift with the first edit of a point.
  - The first edit of a point makes the frame's box the outline's bounds, as for any frame with a
    shape of its own: in an auto layout a star's neighbours move then.
- **A shaped frame turned in 3D** (G17) is warped as a picture like any tilted frame; not looked
  at closely.
