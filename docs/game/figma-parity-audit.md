# Figma parity audit (G21, 2026-12-02)

What Graybox does against Figma on Windows for the tools, clicks and shortcuts a designer uses
every minute. Clean-room: Figma was only watched from the outside (its Ctrl+Shift+? shortcuts
panel, help.figma.com, and clicks in a scratch file the owner made for this); no code, bundle or
traffic was read. Reference screenshots stay in the gitignored `plan/figma/screenshots/g21/`.

How to read it:
- **Figma**: what Figma does. "Seen" = watched in the running app; "Panel" = its shortcuts panel
  (Windows layout, December 2026); "Docs" = help.figma.com.
- **Graybox**: what Graybox did when the audit started (`2fbe06ca`).
- **Match**: yes, no, or *by choice* (a difference the owner asked for).
- **Gap**: whose it was: ours (with the G milestone) or upstream FigCraft's.
- **Fixed in**: the G21 commit that made it match.

## Bugs the owner reported

| Behaviour | Figma | Graybox before | Match | Gap | Fixed in |
|---|---|---|---|---|---|
| Line tool (L), drag | A line: two end handles, label "202.56 × 0" along it, H 0 (seen) | A line with two end handles (the tool itself was right) | yes | — | — |
| Opening a line for editing (Enter or double-click) and leaving with nothing changed | Still a line, end handles (seen) | Became a vector for good: a box, four handles, "W × H", the stroke a black bar when zoomed in | no | upstream | G21.1 `172ad7ce` |
| Same for a rectangle, ellipse, polygon or star | Still that shape | Became a vector | no | upstream | G21.1 `172ad7ce` |
| Moving a point of a line in edit mode | Becomes a vector path with a box and four handles (seen) | The same | yes | — | — |
| Line size label | "length × 0" (seen) | "length" | no | upstream | G21.1 `172ad7ce` |
| Line size label's place | Along the line, under its middle, never upside down (seen) | Under the box, level | no | upstream | G21.5 |
| Pen: two clicks, then Esc | One straight segment, two points; diagonal too (seen) | Two points (engine tests); diagonal too | yes | — | G21.1 `172ad7ce` (tests pin it) |
| Pen: Esc after the path | 1st Esc ends the path, pen still in hand; 2nd takes Move; 3rd leaves edit mode (seen) | 2nd Esc left edit mode | no | upstream | G21.1 `172ad7ce` |
| Pen: after a path, one click, then Esc | The lone point goes; the box stays as it was (seen) | The lone point stayed in the layer (3 points) | no | upstream | G21.4 |
| The owner's screenshot: an axis-aligned box "10.84 × 26.92", four corner handles, the bar only on its right edge | — | Not reproduced; exact steps unknown. Tried: pen (clean, jittery, dragged handles, Enter, double-click, one click and Esc), a line opened and an end dragged, a near-vertical line opened, the paint pencil's closing rule | — | — | causes found fixed in G21.1 and G21.4 |
| A pen path's selection | A box with four handles (seen) | The same | yes | — | — |
| Line end dragged | Follows the pointer (seen) | The same | yes | — | — |
| Line end dragged with Shift | Slides along the line, keeping its angle (owner's description; Shift is Figma's "resize proportionally") | Snapped to 45° steps | no | upstream | G21.1 `172ad7ce` |
| Line end dragged with Alt | Both ends move about the centre (owner; Alt is Figma's "resize from center") | Only the dragged end moved | no | upstream | G21.1 `172ad7ce` |
| End point of a straight path in edit mode, Shift / Alt | As a line's end (owner) | Shift locked the move to an axis; Alt did nothing | no | upstream | G21.1 `172ad7ce` |

## Selection

| Behaviour | Figma | Graybox before | Match | Gap | Fixed in |
|---|---|---|---|---|---|
| Click a layer inside a group inside a top-level frame | Selects the group (seen) | Selects the group | yes | — | — |
| Double-click it | Selects the layer under the pointer (seen) | The same | yes | — | — |
| Double-click a selected shape | Edits its points (seen) | The same | yes | — | — |
| Enter on a group | Selects its children (seen) | The same | yes | — | — |
| Enter on a frame | Selects its children | Edits the frame's shape (G19.1) | by choice | ours, G19.1 (accepted by the owner) | — |
| Shift+Enter, `\` | Selects the parent (seen, panel) | The same | yes | — | — |
| Tab / Shift+Tab | Next / previous sibling (seen, panel) | The same | yes | — | — |
| Tab / Shift+Tab with several selected | Tab keeps only the selected layer highest in the Layers panel, Shift+Tab the lowest, whatever order they were picked in (seen) | Moved from the last one picked | no | upstream | G21.5 |
| Esc on a selection, nested or not | Selects nothing (seen) | Selected the parent first, then nothing | no | upstream | G21.2 `c4e704b4` |
| Esc in text or vector edit | Leaves the editor, the layer stays selected (seen) | The same | yes | — | — |
| Click on the empty background of a top-level frame | Selects nothing (seen) | Selects the frame | by choice | ours, G9 (owner's list) | — |
| Ctrl+click | Deep select (panel) | The same | yes | — | — |
| Ctrl+drag | Deep select within the rectangle (panel) | The same | yes | — | — |
| Shift+click | Adds or removes (seen) | The same | yes | — | — |
| Marquee from empty canvas | Selects what it touches | The same | yes | — | — |
| Layers panel: click / Ctrl+click / Shift+click a row | Selects it / adds or removes it (seen) / selects the range (docs) | The same | yes | — | — |
| Layers panel: arrows | Up / down move the selection, Shift extends, Left / Right fold (docs) | The same | yes | — | — |

## Moving, resizing, rotating

| Behaviour | Figma | Graybox before | Match | Gap | Fixed in |
|---|---|---|---|---|---|
| Alt while moving | Duplicates (panel) | The same (the copy or move decided at release) | yes | — | — |
| Shift while moving | Keeps to one axis (docs) | The same | yes | — | — |
| Shift while resizing | Proportional (panel) | The same | yes | — | — |
| Alt while resizing | From the centre (panel) | The same | yes | — | — |
| Ctrl while resizing | Crop images / ignore constraints of frames (panel) | The same | yes | — | — |
| Ctrl or Cmd held while dragging | Suspends snapping (docs) | The same | yes | — | — |
| Hover just outside a corner, drag | Rotates; Shift in 15° steps (docs) | The same | yes | — | — |
| Hold Alt over another layer | Measures the distance (panel) | The same | yes | — | — |
| Arrows / Shift+arrows | Nudge 1 / 10 (docs) | The same | yes | — | — |
| Ctrl+arrows | Resize by the nudge (docs) | The same | yes | — | — |

## Text

| Behaviour | Figma | Graybox before | Match | Gap | Fixed in |
|---|---|---|---|---|---|
| Enter on a text layer | Edits it, all the text selected (seen) | The same | yes | — | — |
| Double-click a text layer | Edits it at the click | The same | yes | — | — |
| Esc while editing | Leaves, the text layer stays selected (seen) | The same | yes | — | — |
| Ctrl+B / I / U, Ctrl+Shift+X, Ctrl+Shift+U, Ctrl+Shift+7/8 | Bold, italic, underline, strikethrough, link, lists (panel) | The same | yes | — | — |
| Ctrl+Alt+L/T/R/J | Align left, centre, right, justified (panel) | The same | yes | — | — |
| Ctrl+Shift+< >, Ctrl+Alt+< >, Alt+< >, Alt+Shift+< > | Size, weight, letter spacing, line height (panel) | The same | yes | — | — |

## Zoom and pan

| Behaviour | Figma | Graybox before | Match | Gap | Fixed in |
|---|---|---|---|---|---|
| Space+drag, middle button drag | Pan (panel) | The same (side buttons too) | yes | — | — |
| Wheel / Shift+wheel / Ctrl+wheel | Pan up-down / sideways / zoom at the pointer (docs) | The same | yes | — | — |
| Ctrl + and Ctrl − | Zoom in, out (panel) | The same | yes | — | — |
| Ctrl+0, Shift+0 | 100% (panel, docs) | The same | yes | — | — |
| Shift+1 / Shift+2 | Fit all / the selection (panel) | The same | yes | — | — |
| N / Shift+N, Home / End | Next / previous frame (panel) | The same | yes | — | — |
| Page Up / Page Down | Previous / next page (panel) | The same | yes | — | — |

## Shortcuts panel, tab by tab (Windows)

Every shortcut the panel lists, as Figma shows it on Windows. Graybox's own list is in
`crates/engine/src/keymap.rs`, and `shortcut_parity_tests.rs` checks each documented key fires.

| Tab | Figma | Graybox before | Match | Gap | Fixed in |
|---|---|---|---|---|---|
| Essential | Ctrl+\ Show/Hide UI, Shift+I Component search, Ctrl+K Actions | The same | yes | — | — |
| Tools | V, F, P, Shift+P, T, R, O, L, Shift+L, C, I, S | The same | yes | — | — |
| Tools | Y Annotation tool | No annotation tool | no | upstream (a feature, not a key) | not fixed: listed under follow-ups |
| View | Ctrl+\, Ctrl+Alt+\, Shift+R, Ctrl+Shift+O, Shift+G, Shift+', Alt+1/2/3/8/9 | The same | yes | — | — |
| View | Ctrl+Shift+P Pixel preview | Ctrl+Alt+P only | no | upstream | G21.2 `c4e704b4` (both work) |
| Zoom | (see Zoom and pan) | | yes | — | — |
| Text | (see Text) | | yes | — | — |
| Shape | Alt+/ remove fill, Shift+/ remove stroke, Shift+X swap, Ctrl+Alt+O outline stroke, Alt+Shift+F flatten, Ctrl+J join, Shift+Backspace delete and heal, Shift+B paint (editing a shape) | The same | yes | — | — |
| Selection | Ctrl+A, Ctrl+Shift+A, Esc, Ctrl+click, Enter, `\`, Tab, Shift+Tab, Ctrl+Alt+A, Ctrl+G, Ctrl+Backspace, Ctrl+Alt+G, Ctrl+Shift+H, Ctrl+Shift+L | The same keys (Esc: see Selection) | yes | — | — |
| Cursor | Alt measure, Alt duplicate, Ctrl click, Ctrl drag, Alt resize from centre, Shift proportional, Ctrl crop | The same | yes | — | — |
| Edit | Ctrl+C/X/V, Ctrl+Shift+R, Ctrl+Shift+V, Ctrl+D, Ctrl+R, Ctrl+Shift+E, Ctrl+F, Ctrl+Shift+C, Ctrl+Alt+C/V | The same | yes | — | — |
| Transform | Shift+H, Shift+V, Ctrl+Alt+M, Enter edit shape, Ctrl+Shift+K, 1…9 and 0 opacity, 0 0 for 0% | The same | yes | — | — |
| Arrange | Ctrl+] / Ctrl+[ forward / backward | The same | yes | — | — |
| Arrange | ] / [ bring to front / send to back | Ctrl+Shift+] / [ only | no | upstream | G21.2 `c4e704b4` (both work) |
| Arrange | Alt+A/D/W/S/H/V align, Alt+Shift+H/V distribute, Ctrl+Alt+Shift+T tidy, Shift+A, Alt+Shift+A, Ctrl+Alt+Shift+A | The same | yes | — | — |
| Components | Alt+2, Alt+3, Ctrl+Alt+K, Ctrl+Alt+B, Shift+I | The same | yes | — | — |
| Components | Ctrl+Shift+S Convert to slot | Ctrl+Shift+S is Save as | by choice | ours: a desktop app saves files, Figma's browser app doesn't | — |

## Second pass (G21.6): right-click menu, Layers panel, grouping keys

Watched in the scratch file on a rectangle (canvas and its Layers row) and on a frame's row.

| Behaviour | Figma | Graybox before | Match | Gap | Fixed in |
|---|---|---|---|---|---|
| Menu: Copy, Paste here (canvas), Paste to replace, Copy/Paste as | Seen | Copy, Paste here, Paste to replace, Copy as | yes (the submenu is "Copy as") | — | — |
| Menu: Build this with code, Add motion, Plugins, Widgets, Set as thumbnail, More layout options | Seen | Not there | no | upstream (features, not menu items) | listed below |
| Menu: arrange block | Bring to front `]`, Send to back `[` only | Also Bring forward, Send backward; shortcuts shown as Ctrl+Shift+] / [ | no | upstream | G21.6 (the four keys all still work) |
| Menu: Convert to section on a frame | First of the grouping block | After Wrap in new section | no | upstream | G21.6 |
| Menu: Ungroup | Only for a group or frame (seen on a frame, not on a rectangle) | Always | no | upstream | G21.6 |
| Menu: Rename | On a Layers row's menu, after Ungroup | Not in the menu (double-click, Ctrl+R, F2) | no | upstream | G21.6 (in the one menu Graybox has, so also on the canvas) |
| Menu: Remove all auto layout, Detach instance | Only when they apply | Always | no | upstream | G21.6 |
| Menu: Delete | Not in the menu | Last item | no | upstream | G21.6 (Delete and Backspace keys unchanged) |
| Menu: Wrap in new section | Not in the menu | There | kept | upstream | — (a feature Figma reaches elsewhere; harmless) |
| Menu: Turn into frame, Join selection, Flatten effects | Not in Figma | Ours (G19.2, G22, Join) | by choice | ours | — |
| Layers: double-click a name | Renames (docs) | The same | yes | — | — |
| Layers: drag a row | Reorders, or drops into a group or frame (docs) | The same, holding over a closed one opens it | yes | — | — |
| Layers: drag across eyes or padlocks | Hides / locks every row passed (docs) | The same | yes | — | — |
| Layers: Alt+click the arrow | Opens or closes everything inside (docs) | The same | yes | — | — |
| Layers: Alt+click the eye or padlock | Not documented; the browser doesn't pass Alt to Figma, so not watched | Toggles that layer | unknown | — | — |
| Ctrl+D | The copy in the same place, above the original, named "Rectangle 2" (seen) | The same place and order; the name is bumped only with Preferences ▸ Rename duplicated layers (off by default) | yes (the name follows a preference both apps have) | — | — |
| Ctrl+G | A "Group N" where the topmost layer was (docs) | The same | yes | — | — |
| Ctrl+Alt+G | A "Frame N" where the topmost layer was, holding it (seen on one layer) | The same; one rectangle alone becomes the frame itself | by choice | ours, G9 | — |
| Shift+A on a frame | Auto layout on that frame, no new wrapper (seen) | The same | yes | — | — |
| Shift+A on other layers | Wrapped in a new auto layout frame (docs) | The same | yes | — | — |

## Known differences left

- No Annotation tool (Y): a feature, not a fix.
- Figma's menu items for its own services: Build this with code, Add motion, Plugins, Widgets,
  Set as thumbnail, More layout options.
- Rename shows in the canvas menu too (Graybox has one menu for both places).
- Alt+click on a Layers row's eye or padlock: Figma's behaviour not pinned down.
