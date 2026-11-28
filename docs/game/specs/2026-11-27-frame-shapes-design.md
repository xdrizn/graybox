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

## How it is built

**The outline is data of ours on the frame.** `graybox.frameShape` in the frame's plugin data
holds `{width, height, network}`: a vector network in the frame's own space and the size of the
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

**Commands** (all undoable, all in the Actions palette):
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
- **A shaped frame turned in 3D** (G17) is warped as a picture like any tilted frame; not looked
  at closely.
