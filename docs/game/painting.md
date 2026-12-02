# Painting in Graybox

## Resumo (pt-BR)

Graybox pinta com pincéis direto no canvas, ao lado dos frames e da UI de jogo.

- **Começar**: clique em **Paint** no seletor de modos da barra de baixo (Paint · Pixel · Design).
  Sem nada selecionado, clique ou arraste no canvas para criar uma pintura (ou use **Create** com um
  tamanho: 1024, 2048, 1080p, 4K ou L × A, até 4096 px de lado). Com uma pintura selecionada, ela
  abre. Duplo clique numa pintura também abre. **Esc**, **Enter** ou **Done** saem.
- **Pintar dentro de uma forma**: selecione um retângulo, elipse, texto, frame ou grupo e clique em
  Paint. A pintura nasce dentro dele, já recortada pelo contorno.
- **Qualidade (Resolution)**: a etiqueta **Resolution** em cima do seletor Pixel / Vector mostra
  quantos pixels a pintura tem por unidade da página ("Resolution 2×  240 × 80 px"). Clique nela e
  escolha **1×, 2×, 4×, 8×** ou digite um valor: a pintura fica no mesmo lugar e do mesmo tamanho, só
  ganha (ou perde) pixels, e a tinta que já existe é redesenhada uma vez. Ctrl+Z desfaz. O mesmo
  controle fica no painel Design, seção Painting. Uma pintura nova dentro de uma forma já nasce
  nítida (o bastante para o zoom em que você está, no mínimo 2×). O **Size** do pincel é a largura
  dele na página: não muda quando você troca a resolução.
- **Ferramentas** (teclas): pincel **B**, borracha **E**, esfumar **S**, balde **G**, conta-gotas
  **I** (ou segure **Alt**), seleção **M** / **Q** / **W**, mover **V**. Tamanho **[** e **]**,
  opacidade **1** a **9** e **0**, suavização **J**.
- **Pincéis**: o botão com o nome do pincel abre a lista (204 pincéis em 21 grupos, busca e
  Recentes). **Import…** traz pincéis do Procreate (`.brush`, `.brushset`) e do Photoshop (`.abr`).
- **Caneta (Wacom)**: o botão da caneta mostra se a pressão está chegando. Se disser "The last
  press had no pressure", ligue **Use Windows Ink** nas Propriedades da Mesa Digitalizadora Wacom.
  No mesmo painel fica a curva de pressão (mão mais leve ou mais pesada).
- **Suavização**: o chip "Smoothing" tem Off, Smooth (o pincel segue o cursor com calma) e String
  (o pincel é puxado por uma cordinha).
- **Camadas**: modo de mesclagem e opacidade no painel Design; **Alpha lock** (pinta só onde já
  tem tinta) e **Clip** (a pintura aparece só onde a camada de baixo aparece) na barra e no painel.
- **Seleção**: retângulo, elipse, à mão livre e automática por cor; somar (Shift), tirar (Alt),
  inverter, suavizar a borda (Feather). Com **V** o que está selecionado flutua: mover, escalar,
  girar, espelhar; Enter fixa, Esc devolve. Copiar, recortar e colar funcionam.
- **Lápis vetorial**: no lado **Vector** do seletor Pixel / Vector. Poucas curvas limpas, cantos
  mantidos, largura pela pressão da caneta, com tamanho, cor e opacidade próprios. Para continuar
  uma linha já feita, use a ferramenta Pen.
- **Desenhar em vetor dentro de uma forma**: selecione a forma (retângulo, elipse, texto, imagem,
  frame ou grupo) e escolha **Vector**. A barra mostra "Inside (nome)" e cada linha nasce dentro
  dela, aparecendo só onde a forma aparece. O **✕** da etiqueta (ou selecionar outra coisa) para.
- **Navegador**: a versão web abre o arquivo e mostra as pinturas, mas não pinta (só no app de
  desktop).
- **Janela estreita**: quando a barra não cabe numa linha, ela vira duas (opções em cima,
  ferramentas embaixo).

The rest of this guide is in English, like the other docs of the repository.

## Start painting

1. Click **Paint** in the mode switcher at the right of the bottom toolbar (Paint · Pixel · Design).
2. With nothing selected, the bar offers a new painting: click or drag on the canvas, or press
   **Create** for one in the middle of the view. Sizes offered: 1024, 2048, 1080p, 4K, or type
   W × H. A painting is at most **4096 pixels** a side.
3. Paint. Each stroke is one undo step.
4. **Esc**, **Enter** or **Done** leave the painting. Double-click a painting to open it again, or
   select it and click Paint (the Design panel's Painting section has a brush button too).

A painting is a layer like any other: it sits beside frames and game UI, has a blend mode and an
opacity (Design panel), can be moved, grouped, exported and put inside frames.

**On a narrow window** the bar does not fit in one row: it becomes two, the tool's options above
the tools. Nothing is hidden.

**Resizing a painting** by its handles adds or crops canvas; the paint is never stretched and stays
where it is on the page. **Scale** in the Painting section makes the whole painting larger or
smaller on the page and keeps every pixel.

### Resolution: how sharp a painting is

A painting is as large on the page as its box. Its **resolution** says how finely that is painted:
the pixels it has for each page unit. A 120 × 40 button painted at 1× has 120 × 40 pixels, which
looks blocky as soon as you zoom in, play at a larger size or export at 2×; at 4× it has 480 × 160.

- **The tag over the Pixel / Vector switch** says it: "Resolution 2×  240 × 80 px". Click it for
  **1×, 2×, 4×, 8×** and a number of your own (drag it, or click and type). The same choice is in
  the Design panel's Painting section, under Scale, for the selected painting.
- **Changing it keeps the painting where it is and as large as it is.** The paint that is there is
  drawn once more on the new pixels (averaged when there are fewer, joined by a smooth curve when
  there are more). One undo step. Going up does not bring back detail that was never painted: it
  gives the *next* strokes more pixels.
- **A painting is at most 4096 pixels a side**, so a step that would pass that is greyed, with the
  reason in its tip (8× is not offered for a painting 600 wide).
- **A new painting starts sharp.** Made inside a layer or dragged out on the page, it gets enough
  pixels for the zoom you are painting at, never fewer than 2 a page unit, one of 1, 2, 4 and 8, as
  far as 4096 pixels allow ("Auto"). With no painting yet, the tag sets what the next ones get
  instead (Auto or a fixed resolution; it is remembered). A painting made by its size (**Create**,
  or a click) has exactly those pixels: at Auto a pixel a page unit, at a fixed resolution that
  much smaller on the page.
- **The brush's Size is its width on the page** (what it spans at 100 % zoom), at any resolution:
  a 12 brush is as wide on a 4× painting as on a 1× one. The feather radius is measured the same
  way.
- Scale and Resolution are two views of one number. **Scale** keeps the pixels and changes the
  size on the page; **Resolution** keeps the size on the page and changes the pixels. (A painting
  at 4× reads Scale 25 %: each pixel is a quarter of a page unit.)
- **Exports and Unity**: a PNG export at 2× or 4× uses the pixels the painting has. A screen sent
  to Unity gets each painting as a sprite with every pixel it has, over the same rect.

### Painting inside a shape

Select a rectangle, an ellipse, a text, a picture, a frame or a group and click **Paint**. The
painting is made inside it, as large as its box:

- **In a frame or a group**: on top of what it holds. A frame clips it (round corners and all); a
  group does not.
- **On any other layer**: a painting right above it, **clipped to it**, so the paint shows only on
  the shape. The Layers panel marks it with a small arrow.

Selecting the same layer and clicking Paint again opens the same painting. **Making the shape
larger or smaller takes the painting and the lines drawn inside it along**, whatever the way (its
handles, the Scale tool K, W and H, a frame's constraints): they cover the same part of it, at the
painting's own resolution (twice as large, twice the pixels each way). Past 4096 pixels a side the
resolution steps down, and the Resolution tag says so ("lowered from 4×"); made smaller again, the
painting gets its own back.

**Exporting sharp.** An export is drawn at its export scale: a 100-unit shape at 1× is 100
pixels, however finely it is painted. Paint at the Resolution you need (2×, 4×, 8×), then export at
that scale: Export's + already adds the first row at the painting's resolution, and the section
says so when a row is smaller ("Painted at 4×: export at 4x to keep every pixel"). A shape exports
with what is painted inside it; Copy as PNG copies a painting at its resolution.

**Layers while painting.** In Paint mode the Design panel starts with **Layers**: the paintings
stacked in the same place as the open one, top first, each with a small picture, its name and an
eye. **+** adds a clear painting right above the open one (same size, place and Resolution) and
opens it. Click a row to paint on it, double-click its name to rename it, drag rows to reorder.
Under the rows: the open painting's Opacity and Blend mode, **Duplicate**, **Merge down** (into the
one below, as it shows) and **Delete**.

**The colour panel, pinned.** In the colour picker (the colour button in the Paint bar), **Pin to
the sidebar** keeps the colour square, the hue, the fields, the styles and the recent colours at the
top of the Design panel while painting. Its X unpins it. It stays pinned the next time the app opens.

**Moving a painted shape.** The painting goes with its shape when the shape is moved, turned, put in
a frame or grouped. A click on the painted shape picks the *painting* (it is the layer on top), and
dragging it then moves the paint inside the shape. To move the two together, select the shape in
the Layers panel and drag it on the canvas (or use the arrow keys or X and Y); or select both.
Duplicating, deleting or reordering the shape does **not** take its painting along: select both
first, or group them (Ctrl+G) and work with the group. A frame holds its painting inside it, so a
frame needs none of this.

## Tools and shortcuts

These keys work while a painting is open.

| Tool or action | Key | What it does |
|---|---|---|
| Brush | B | Paints with the brush, colour, size and opacity in the bar |
| Eraser | E | Erases, with a brush, size and opacity of its own |
| Smudge | S | Drags the paint that is there; "Strength" instead of opacity |
| Fill | G | Pours the colour into the area clicked, as far as **Tolerance** allows |
| Eyedropper | I, or hold Alt | Takes the colour under the pointer, from anywhere on the canvas |
| Rectangle selection | M | Drag; Shift makes a square |
| Ellipse selection | M again, or Shift+M | Drag; Shift makes a circle |
| Freehand selection | Q | Draw round what you want |
| Automatic selection | W | Click a colour; **Tolerance** says how alike |
| Move and transform | V | What is selected floats, with handles |
| Size | [ and ] | Smaller and larger brush |
| Opacity | 1 to 9, 0 | 10% to 90%, and 100% |
| Smoothing | J | Off, Smooth, String, in turn |
| Select all / Deselect / Invert | Ctrl+A / Ctrl+D / Ctrl+Shift+I | |
| Copy / Cut / Paste | Ctrl+C / Ctrl+X / Ctrl+V | The selected pixels; a pasted picture floats |
| Clear | Delete | Clears what is selected |
| Undo / Redo | Ctrl+Z / Ctrl+Shift+Z | One step a stroke, a fill, a selection, a landed piece |
| Nudge a floating piece | Arrows | One pixel; ten with Shift |
| Place a floating piece | Enter | It lands as one undo step |
| Back out | Esc | In order: closes an open list or panel, drops the stroke being drawn, puts a floating piece back, deselects, leaves the painting |

Brush, eraser and smudge each remember their own brush, size and opacity. The colour is Graybox's
own colour picker, with the file's styles and variables.

## Brushes

The button with the brush's name opens the **brush list**: the sets in a column, each brush with a
stroke painted by it, a search over all sets, and **Recent** (the last eight you painted with). A
click takes a brush and keeps the list open; a double click, or Enter in the search, takes it and
closes the list.

Graybox comes with 204 brushes in 21 sets (Sketching, Inking, Drawing, Painting, Watercolour,
Calligraphy, Airbrushing, Spray Paint, Charcoals, Textures, and more).

### Importing your brushes

1. Open the brush list and click **Import…**.
2. Pick a Procreate file (`.brush` or `.brushset`) or a Photoshop file (`.abr`).
3. The file becomes a set of its own under "Imported". The small × beside its name takes it out
   again.

Your brushes are yours: Graybox keeps a copy of each file in `%APPDATA%\FigCraft\Brushes` and reads
that folder at each start. An update of the app leaves them alone.

What to know: a file that is not a brush file is refused with a sentence; importing the same file
twice gives a second copy of the set; a "dual" brush paints with its first part; a brush file can't
be dragged onto the window yet.

## Pen setup: a Wacom on Windows

A pen paints with its **pressure**: a pen's line swells and thins, an airbrush gets denser.

1. Open a painting and press once with the pen.
2. Click the **pen button** in the bar (after the size and opacity). It says what is arriving:
   - **Receiving pressure 62%** (while the pen is down) or **Pressure is arriving, 5% to 100%**:
     all is well. The button's light is green.
   - **The last press had no pressure**: the pen came in as a mouse. Open **Wacom Tablet
     Properties**, choose the pen, and on the Mapping tab tick **Use Windows Ink** (that is
     where most driver versions have it). Press again.
3. In the same panel, the **pressure curve**: drag its dot up for a lighter hand (a light press
   already paints strongly) or down for a heavier one. **Reset** gives the tablet's own pressure
   back. The curve is for every brush and for the vector pencil.

A One by Wacom has pressure and no tilt; Graybox reads no tilt. With Windows Ink off in the driver,
the pen is a mouse to the app and paints at the brush's full size.

## Smoothing

The **Smoothing** chip (left of the Pixel / Vector switch; key **J**) steadies a stroke, a painted
one and the vector pencil's alike:

- **Off**: the brush is on the pointer.
- **Smooth**: the brush runs after the pointer, so a shaky hand draws a calm line. More smoothing,
  further behind. It reaches the pointer when the stroke ends.
- **String**: the brush is pulled on a string of the length you set, and stays put while the string
  is slack, so the hand can turn on the spot. The string is drawn on screen. The stroke ends where
  the brush is, a string's length short of the pointer.

The chip's panel stays open while you draw, so a setting can be tried at once.

## Layers: blend, opacity, alpha lock, clip

- **Blend mode and opacity** are the layer's own, in the Design panel, as for any layer.
- **Alpha lock** (button in the bar, and in the Painting section): the brush, the smudge and the
  fill colour only what is already painted; what is clear stays clear. The eraser still erases.
- **Clip to the layer below** (the button beside it): the painting shows only where the layer under
  it shows. Several clipped paintings stack on the same layer.
- A painting inside a frame is masked by the frame; a group never masks.

While you paint, the painting is shown in its place: clipped by its shape or frame, behind the
layers in front of it. What you see while painting is what the page shows after.

## Selection

Four selection tools share one button: rectangle (M), ellipse (M again), freehand (Q) and automatic
(W). **Shift** adds to the selection, **Alt** takes away, both keep what the two share; the bar has
the same four choices as buttons. The chip beside the Pixel / Vector switch has Select all,
Deselect, Invert and **Feather** (soften the edge by a distance measured on the page, like the
brush's Size).

While something is selected, the brush, the eraser, the smudge and the fill change only that part.

**Move (V)** lifts what is selected (the whole painting, with nothing selected): drag to move, the
corners and sides to scale, the knob to turn, and the bar's buttons to flip or turn a quarter.
**Enter** places it as one undo step; **Esc** or Ctrl+Z put it back. Saving or exporting with a
piece in hand places it first, so the file has what you see.

Copy, cut and paste work between paintings, into a sprite and into Design (as a picture). A picture
copied in another program pastes into the open painting and floats in its middle.

## The vector pencil

The **Vector** side of the Pixel / Vector switch is the pencil: it draws an ordinary vector layer
that the Design panel edits, points included.

- The line follows the hand and comes out as **few points**: corners stay corners, a shaky straight
  line is one straight line.
- **Pen pressure shapes the width**, thin to thick along the line, seen while drawing.
- Its chip has the **colour**, **Size** (2 by default), **Opacity**, **Taper ends** (a line drawn
  with a mouse thins out towards its ends) and **Close shapes** (a stroke that ends where it began
  becomes a closed shape; a ring shows round the start while letting go would close it).
- Smoothing works as for the brushes.

The pencil always starts a new line. **To continue a line that is already there, use the Pen
tool**: it adds to a path's open end.

### Drawing inside a shape

Select a rectangle, an ellipse, a text, a picture, a frame or a group, then choose **Vector** (or
take the Pencil up). A tag over the Pixel / Vector switch says **Inside (the layer's name)**, and
every line drawn from then on is born inside that layer:

- **On a shape, a text or a picture**: the line is a layer right above it, **clipped to it**: it
  shows only where the shape shows, while it is drawn and after. The Layers panel marks it with
  the same small arrow as a clipped painting.
- **In a frame or a group**: the line is the top layer among what it holds. A frame clips it; a
  group does not.

The shape stays selected, so the next line goes inside it too. It stops when you click the tag's
**✕**, select something else (another layer starts drawing inside *that* one; nothing selected
draws on the page again) or put the pencil down. A line the pencil has just drawn is not taken for
a shape to draw in; to draw inside a closed shape made with the pencil, select it again.

The lines stay ordinary vector layers: stroke, colour, points and width are edited as always. They
go with the shape when it is moved, turned, put in a frame or grouped, and they are kept in the
file and in PNG, SVG and PDF exports. **Clip to the layer below** (Painting's button, and the
command `paint.clip`) releases a line so it shows whole, or clips it again.

Pixel and Vector share the layer: with a shape selected, the Pixel side paints inside it and the
Vector side draws inside it, and switching between the two keeps the shape.

What to know: a shape with no fill shows the lines only on its outline (the shape's own paint is
what lets them show, as for a clipped painting); duplicating, deleting or reordering the shape does
not take its lines along (select both, or group them).

## What is remembered

Between runs of the app: each tool's brush, size and opacity, the recent brushes, the pressure
curve, the smoothing way and amount, the pencil's size, opacity, Taper ends and Close shapes, and
the resolution new paintings get (Auto, or the one chosen).
Not remembered: the colour, the tolerances, the feather radius and the tool in hand.

## Limits

- A painting is at most 4096 × 4096 pixels. A larger layer gets fewer pixels, each covering more of
  the page. That also caps the resolution: a painting 1000 units wide can have 4×, not 8×.
- A higher resolution makes what is painted *next* sharper; paint made at a lower one is smoothed,
  not redrawn from the strokes.
- Changing the resolution of a 4096 pixel painting takes about a second.
- On a 4096 × 4096 painting, strokes stay fluid; a fill takes about a second, an automatic
  selection about a second and a half, placing a moved piece about a second and a half, an undo
  about half a second (measured on a desktop GPU).
- In the first seconds after the app starts, the brush engine is still getting ready (about 10
  seconds). Strokes drawn then are kept and painted in order as soon as it is ready;
  a save waits for them; undo takes the last one back.
- A translucent pencil line looks darker where it crosses itself *while it is drawn*; once the pen
  is lifted it is even.
- The vector pencil turns a hairpin tighter than about 3 pixels into a corner.
- A moved shape takes its clipped painting and the lines drawn inside it along; a duplicated,
  deleted or reordered one does not (see "Moving a painted shape").
- In an SVG or a PDF, the lines drawn inside a shape are put in a group with a copy of the shape as
  their mask (that is how those formats say "show only here"). A `.fig` export keeps the lines but
  not their clipping.
- The Unity export crops a stroked line to its layer's box, so a wide line loses half its width at
  the box's edges (true of any stroked line, the Pen's too).
- The colour picker opens beside the Design panel, as everywhere in Graybox, and covers the right
  end of the bar while it is open.
- Paint's labels are in English.
- No tilt, no brush editor, no adjustments (hue, curves, blur), no symmetry, no PSD export yet.

The complete list, with the reasons, is in the design document:
[`specs/2026-11-26-paint-mode-design.md`](specs/2026-11-26-paint-mode-design.md), "Limits and what is
left out".

## The browser build

The web version opens a file and **shows** its paintings as they are, with their blend mode,
opacity and clipping. It does not paint: a double click on a painting says "Painting isn't
available: it works in the desktop app only". Everything else in the file works as usual, and the
vector pencil works there too.

## For Claude and scripts

Everything above is a command: `paint.create`, `paint.inside`, `paint.mode`, `paint.stroke`,
`paint.fill`, `paint.brush`, `paint.brushes`, `paint.brush.import`, `paint.pen`, `paint.steady`,
`paint.lock`, `paint.clip`, `paint.select`, `paint.clear`, `paint.transform`, `paint.paste`,
`paint.canvas`, `paint.scale`, `paint.resolution`, `paint.pencil`, `paint.put`, `paint.brush.remove`, `paint.get`. `figcraft-cli commands` lists their
parameters. `paint.resolution {id, density}` sets the pixels a page unit has; `paint.inside` takes
`density` too. `paint.stroke` and `paint.fill` are in the painting's own pixels (a script that
paints a 4× painting gives sizes and points four times as large); `paint.brush {size}` is Paint
mode's Size, on the page.
