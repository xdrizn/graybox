# Pixel art in Graybox

## Resumo (pt-BR)

Graybox desenha pixel art direto no canvas, para UI de jogo:

- **Camada de pixel art**: um sprite (largura × altura em pixels de arte, cada um com `escala`
  unidades). Fica nítido em qualquer zoom, no canvas, no Prototype, no Play e nos exports.
- **Modo Pixel** (botão "Pixel" no seletor de modos, duplo clique na camada ou "Edit pixels"):
  lápis, borracha, balde, conta-gotas, linha, retângulo, elipse, seleções, mover, espelho, modo
  tile, grade, sombra (Shade) e duas cores (botão direito usa a segunda).
- **Fundo do sprite**: o botão de xadrez (ao lado da grade) desliga o fundo; aí o que está embaixo
  do sprite no canvas aparece através dos pixels vazios, para desenhar por cima de uma referência.
- **Vetor virando pixel**: copie uma camada ou grupo no canvas (`Ctrl+C`), abra um sprite e cole
  (`Ctrl+V`): vira pixel na hora, no tamanho dele em pixels de arte, cabendo no quadro, com a borda
  cortada (sem franja transparente) e pronta para editar pixel a pixel.
- **Colar flutuante**: o que você cola num sprite (pixels copiados ou um vetor copiado) aparece
  flutuando, com uma caixa e 8 alças. Arraste uma alça para aumentar ou diminuir (o tamanho encaixa
  em pixels de arte inteiros e um rótulo mostra "L × A px"); `Shift` mantém as proporções da imagem;
  arrastar por dentro move; as setas movem 1 pixel (`Shift`: 10). `Enter`, um clique fora da caixa,
  trocar de ferramenta ou qualquer outro comando fixa a colagem no sprite, num único `Ctrl+Z`. `Esc`,
  `Delete` ou `Ctrl+Z` cancelam e deixam a arte como estava. A colagem sempre é refeita a partir do
  original: uma imagem usa o pixel mais próximo (quadrados nítidos) e um vetor é desenhado de novo no
  tamanho novo, então diminuir e voltar a aumentar não estraga nada.
  Uma imagem copiada em **outro programa** (imagem do navegador, print de tela, cópia do
  Photoshop; PNG com transparência vale) também entra assim no sprite aberto, no meio da prancha, e
  não vira camada na página. Se for maior que a prancha, começa do maior tamanho que cabe, com a
  proporção mantida; a imagem original continua sendo a fonte ao redimensionar (acima de 1024 px de
  lado ela é primeiro reduzida a 1024, o máximo que um sprite guarda). Área de transferência vazia ou
  ilegível: não acontece nada. Fora do modo Pixel, nada muda.
- **Painel com o sprite aberto**: a seção Fill vira as duas cores do desenho (não "image 100%"), e
  **Selected colors** (as cores da arte) fica entre Fill e Stroke. O conta-gotas pega cor de
  qualquer ponto do canvas, não só de dentro do quadro.
- **Cores do Graybox**: as duas cores abrem o seletor de cor padrão, com os estilos de cor e as
  variáveis do arquivo; a cor lembra de que estilo veio, e se o estilo mudar o painel oferece
  "Update from styles". Paletas `.gpl`/`.hex` viram estilos de cor (Palette > Import…).
- **UI de jogo**: 9-slice em pixels de arte, camada que cresce sem esticar a arte, Pixel text
  (texto nítido na grade) e troca de paleta como variante.
- **Animação**: timeline (botão na barra ou Alt+T) com frames, duração, tags (idle, hover…), onion skin; a tag toca no
  Prototype e no Play.
- **Export/Import**: PNG, PNG por frame, sprite sheet + JSON, GIF e Unity (com o Live Link criando
  sprites, clips e Animator). Importa PNG ou sheet cortada em frames.
- **Claude**: peça no chat "desenha um ícone 16×16 de moeda" — ele usa `pixel.paint`.
- **Quadro (board)**: no modo Pixel o W/H do painel é o tamanho do quadro em pixels de arte;
  digite ou arraste as bordas para crescer ou cortar (Alt: pelo centro). Fora do modo Pixel a camada
  abraça só os pixels desenhados, e W/H são de camada normal.
- **9-slice na pixel art (um jeito só)**: o quadro do sprite é o "azulejo" de origem e os cortes são
  linhas sobre o quadro, em pixels de arte. Três formas de chegar nele, todas com os mesmos dados:
  (1) *editando*: no modo Pixel, clique no botão de 9-slice da barra (ou no + da seção 9-slice) e
  arraste as abinhas fora do quadro (embaixo e à direita) para mover os cortes, sem parar de
  desenhar; (2) *depois de editar*: selecione a camada, + na seção 9-slice, e arraste as linhas
  tracejadas ou digite os valores; (3) *num frame comum* (forma, imagem, componente): o + da seção
  9-slice, como sempre. Num frame com auto layout a seção mostra o caminho: use a pixel art como
  fundo dele. A seção 9-slice guarda tudo: cortes, Repeat/Stretch e "Cuts as padding". Ao ligar o
  9-slice o quadro é cortado rente à arte (mesma aparência) e daí em diante a camada mostra o quadro
  inteiro: desenhar um pixel a mais para cima ou para a esquerda não mexe mais nos cortes, e dá para
  aumentar o quadro (W/H no modo Pixel) com os cortes mantendo a distância da própria borda.
- **9-slice com componentes**: aplique no componente principal ou na camada de pixel dentro dele;
  as instâncias redimensionam junto, com os cantos intactos.

The rest of this guide is in English, like the other docs in the repository.

## Pixel layers

A pixel layer is an ordinary layer (it can sit in frames, auto layout, components) whose picture is
a sprite: a grid of art pixels with its own layers, frames, tags and palette. Each art pixel is drawn
`scale` page units big, with no smoothing at any zoom.

- Make one: Pixel mode with nothing selected (drag a box, or Create with the size in the pill).
- The **Pixel art** section of the Design panel: scale, size, what plays, how it grows when resized
  (Middle, Edges, Tile; a 9-sliced sprite keeps Repeat or Stretch and Cuts as padding in the 9-slice section), Export and
  Import. While a sprite is edited it also lists the sprite's layers and Palette (Import… makes
  colour styles from a `.gpl` or `.hex` file; Save… writes the sprite's colours as `.gpl`). The
  section comes last, after Effects, and folds away with its arrow.
- **The board and the layer.** In Pixel mode the layer is a board: the Design panel's W and H are
  its size in art pixels. Type a size, or drag the board's sides or corners, to add or cut art
  pixels on that side (Alt: on both sides, from the centre); the art stays where it is and the scale
  stays. Outside Pixel mode the layer hugs the pixels it uses (all frames, visible layers): its box
  is the box round them, where they are on the page, so leaving Pixel mode never moves the art. An
  empty board keeps the board's size. In Design its W and H are a layer's, and resizing it grows
  the trimmed art the way the section says (9-slice, Edges, Tile, Middle). The Pixel art section
  shows the board's size ("Board: 32 × 32 art pixels").
- **The sprite's title.** While a sprite is open its name sits just above the board's top-left
  corner, like a frame's name on the canvas. Click it to select the layer, drag it to move the whole
  sprite around the canvas. Closed, there is no title: the layer goes on hugging its pixels.
- The layer's image fill is the frame at rest, so files opened elsewhere still show the art.

## Pixel mode

Enter with the mode switcher's **Pixel**, a double-click on a pixel layer, or **Edit pixels**. Leave
with **Done**, `Esc` or `Enter`.

| Tool | Key | Notes |
|---|---|---|
| Pencil | `B` | Size `[` `]` or `Alt` + scroll, square or round, Pixel-perfect lines, **Shade** |
| Eraser | `E` | |
| Bucket | `G` | Contiguous or the whole layer, tolerance |
| Eyedropper | `I` | Or hold `Alt` with any tool |
| Replace colour | `R` | Paints only over the second colour |
| Line / Rectangle / Ellipse | `L` / `U` / `Shift+U` | Filled option, `Shift` for square or circle |
| Marquee / Lasso / Magic wand | `M` / `Q` / `W` | `Shift` adds, `Alt` takes away, both keep the overlap |
| Move | `V` | Arrows move the selected pixels (`Shift`: 10) |

- Two colours: the main button draws the first, the right button the second; `X` swaps them. A
  click on either opens Graybox's colour picker: a custom colour, the file's colour styles (by
  folder), colour variables and the colours in this sprite. A colour taken from a style or variable
  keeps that link in the sprite, so when the style changes **Update from styles** (Selected colors)
  repaints those pixels, and Replace colour moves the link to the new colour.
- **The panel while a sprite is open**: the Fill section shows the two drawing colours instead of
  the layer's image fill ("image 100 %" says nothing while drawing). Click either swatch for the
  standard colour picker — a plain colour, one of the file's colour styles or a colour variable, and
  the link to it is kept; the header's swap button and `X` swap them. They stay in the pill too.
  **Selected colors** (the colours the art is drawn with; changing one changes it everywhere, live) sits
  between Fill and Stroke.
- Mirror left/right and up/down, with pink handles past the top and left sides to drag each axis
  (the pointer turns into a resize arrow over them); with both on, the ring where they cross drags
  both at once. Tile mode wraps drawing round the edges and shows the sprite repeated around
  itself; the pixel grid shows when zoomed in.
- **The sprite's background** (the checkerboard button, next to the grid): turn it off and the empty
  pixels are see-through, so whatever sits under the sprite on the canvas — a reference picture, a
  frame, a vector — shows while you draw over it. It only changes what you see while editing: the
  sprite's pixels, its export and the layer outside Pixel mode are the same.
- **The eyedropper (`I`, or Alt with a drawing tool) picks from the whole canvas**: a painted art
  pixel gives its own colour; over an empty art pixel it takes what is drawn under the sprite, and
  outside the board it takes whatever the page shows there (another layer, a photo, a vector, the
  page's own colour). The colour picker's own eyedropper works the same way over a sprite, and its
  colour goes to the drawing colour the picker was opened on. By command:
  `pixel.colorAt {x, y}` → `{color}`.
- **Undo inside a sprite**: `Ctrl+Z` takes back the sprite's own steps (one per stroke) and stops where
  you opened it, saying "Nothing more to undo in this sprite"; it never undoes what you did on the
  canvas before. Esc, look, open the same sprite again: the stroke steps are still there. After
  leaving, `Ctrl+Z` on the canvas walks back through the strokes. Selecting is not an undo step.
- **Brush size**: `[` and `]`, or hold `Alt` and scroll (one notch is one size; `Ctrl`+scroll is the
  zoom). While `Alt` is held after scrolling the footprint of the brush stays shown.
- **Esc in a number**: in the right-hand panel, `Esc` applies the number you typed (like `Enter`) and
  leaves the field; `Esc` again leaves Pixel mode. `Ctrl+Z` takes a number back.
- **Pointer**: over the board the pointer is a plain crosshair for every tool, with the brush
  footprint outlined under it. Off the board it is the normal arrow (the eyedropper keeps the
  crosshair: it picks anywhere on the page). It never turns into a text cursor or a resize arrow
  left over from the canvas; the mirror axes, the board's sides and the 9-slice tabs keep their own
  resize pointers.
- Shift-click draws a line from the last point. `Ctrl+A`, `Ctrl+D`, `Ctrl+Shift+I` select all,
  none, invert; `Ctrl+C`/`X`/`V` copy, cut and paste pixels; `Delete` clears.
- **Shade**: with the pencil's Shade option on, each pixel you pass over moves one colour along a
  ramp (main button: the next colour, right button: the one before), once per stroke. The ramp is
  the colour style folder the first colour came from (e.g. `Skin/1`…`Skin/4`), dark to light; with
  no such folder, the sprite's palette or its own colours from dark to light.
- The pill fits narrow windows by leaving out the zoom label and folding the mirror buttons into one.

## Game UI

- **9-slice** on a pixel layer cuts on whole art pixels; the corners stay and the edges and middle
  repeat (or stretch) by whole pixels, so a button frame grows without blurring. On a frame with
  auto layout the cuts can be its padding. The board is the source tile and the cuts are four lines
  on it, each a whole number of art pixels from its own edge. A 9-sliced sprite shows its whole
  board (turning 9-slice on first cuts a hugging board down to its art, which looks the same), so
  drawing never moves the cuts against the art, and the board can still be made bigger or smaller
  (W and H in Pixel mode, or its sides): the cuts keep their distance from their own edges. The
  9-slice section sits just above Export and holds the cuts, Repeat or Stretch and Cuts as padding.
- **One workflow, three doors.** While editing: the 9-slice button in the pill (or the section's +)
  turns it on, the cuts are drawn over the board (the parts that repeat tinted) and moved by the
  tabs outside the board, under it for the left and right cuts and at its right for the top and
  bottom cuts: a drag is one undo step, snapped to whole art pixels, and drawing is never taken
  over. After editing: select the layer, the dashed cuts on the canvas and the fields are the same
  data. On a frame, shape, image or component without auto layout the + works as it always did. A
  frame with auto layout cannot be sliced itself: its section says so and offers **Use pixel art
  as background** when a sprite sits in it. (On a narrow canvas the pill leaves its button out
  last; the section's + always works.)
- **9-slice with components**: set it on the main component, on the pixel layer inside it, or on the
  pixel layer before making it a component: instances resized keep the corners, and the section says
  so ("Applies to this layer; instances of the component resize with it").
- **Pixel text**: any text layer, drawn sharp on the art-pixel grid of the pixel art around it.
- **Vector into pixels**: copy any layer or group on the canvas (`Ctrl+C`), open a sprite and paste
  (`Ctrl+V`): it is drawn into the current sprite layer as pixels, at its own size in art pixels and
  made smaller if it wouldn't fit the board. The alpha is cut at half, so there is no half
  transparent fringe round the shape, and every pixel can then be edited like any other. The pasted
  pixels arrive selected with the Move tool, ready to be put where they belong. The vector itself
  stays on the page. By command: `pixel.paste {id, source}` for a layer in the file, or
  `pixel.paste {id, clipboard: true}`; `width` and `height` (art pixels, together) bring it to that size; `threshold` (0–100 %) changes where the alpha is cut, and 0
  keeps it as drawn.
- **Floating paste** (G16.10): what is pasted into a sprite (copied pixels or a copied vector) floats
  over it with a box and eight handles, as in Aseprite. Drag a handle to resize it (the size snaps to
  whole art pixels, with a "W × H px" label while it changes); `Shift` keeps the picture's own
  proportions; dragging inside moves it; the arrows move it a pixel (`Shift`: ten). `Enter`, a click
  outside the box, picking another tool or any other command lands it on the cel in one undo step;
  `Esc`, `Delete` or `Ctrl+Z` take it back and leave the art as it was. It is always made again from
  the original, never from pixels already scaled: a picture takes the nearest pixel (flat squares), a
  vector is drawn again at the new size, so going down and back up loses nothing. The paste is one
  engine gesture held open (the same `pixel.paste`, which now takes `width` and `height`).
  A picture copied in **another program** (a browser image, a screenshot, a Photoshop copy; PNG
  with alpha included) pastes into the open sprite the same way instead of making a layer on the
  page. It is read through the app's clipboard services (`clipboard_get_png`, else
  `clipboard_get_image`), so the desktop and the wasm build behave alike. It starts centred on the
  board, at its own size or, when bigger, the largest size that fits with its proportions kept
  (`float::start_on_board`); the clipboard's picture stays the source of every later size, only a
  side over 1024 is first brought down to 1024 (smooth), the most `pixel.paste` takes. A picture the
  editor itself put on the clipboard (a `Ctrl+C` of pixels) is recognised, with the clipboard's
  rounding allowed, and pastes where it was copied from; one copied afterwards elsewhere wins over
  pixels copied earlier. An empty, unreadable or too big (over 100 M pixels) clipboard picture pastes
  nothing. Outside Pixel mode the app's own paste is unchanged.
- **Colour swap**: in Selected colors, click a colour and change it in the picker: the art follows at once while you drag, and the whole drag is one `Ctrl+Z`. There is no Replace button. **Palette swap**: tick **As a new variant** before changing it (the art stays as it is), then **Create variant** makes a new variant
  ("Palette=Red") with the colours swapped.

## Animation

In Pixel mode the timeline sits over the pill once turned on (the pill's timeline button, `Alt+T`,
or "Show pixel timeline" in Actions; Graybox remembers it; hidden, you draw on the frame shown): frames across (number and duration), the sprite's
layers down. Add, duplicate, delete and drag frames; `,` and `.` step; Play loops the current tag.
**New tag** names a run of frames (direction Forward, Reverse or Ping-pong, Repeat). The tag that
**plays** (panel: Plays) runs in Prototype and Play; a hover or pressed variant that plays another
tag switches animation with the prototype's own triggers. Onion skin shows the frame before (red) and
after (blue).

## Export and import

Pixel art panel → **Export pixel art**: a preset (Unity sheet, Sprite sheet + JSON, PNG, PNG per
frame, GIF), scale, padding, which frames (all or one tag), Packed / Grid / Row, Trim. Sheets come
with a JSON (frames, durations, tags, 9-slice borders, pivot). **Import pixel art** makes a new pixel
layer from a PNG, cut into frames by the frame size given.

Unity: the screen export (`game.unity.export`) marks pixel layers so they import sharp, and writes an
animated layer as a sheet; the Live Link package slices sheets, sets borders and pivots, and makes a
clip per tag and an Animator.

## Claude

Claude reaches every pixel command through the `graybox` MCP tools (`run_command`). The useful ones:

- `pixel.create {width, height, scale, x, y, name?}` → `{id}`.
- `pixel.paint {id, rows, palette, x?, y?, clear?}`: a whole sprite in one step, one character a
  pixel, e.g. `{"rows": ["..kk..", ".kffk."], "palette": {"k": "#1b1b2a", "f": "#e8b830"}}`.
- `pixel.get {id, pixels: true}` reads the pixels back.
- `pixel.stroke`, `pixel.shape`, `pixel.fill`, `pixel.replaceColor`, `pixel.outline`,
  `pixel.frame.add`, `pixel.tag.add`, `pixel.text`, `pixel.colorAt`, `pixel.paste` (a PNG, a layer drawn as pixels,
  or what Copy took),
  `pixel.export`, `pixel.import`. `list_commands` with `filter: "pixel"` lists them all with their
  parameters.

## Limits

1024 art pixels a side, 64 sprite layers, 1024 frames, 256 tags and palette colours; exports up to
8192 pixels a side. Not done yet: Aseprite file import.
