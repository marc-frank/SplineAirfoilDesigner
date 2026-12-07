# Logbook: the Spline Fitter design language

A fitting session is a logbook: every run is an entry, and the window reads
like a technical drawing laid on it. Ink is the product, greys are the
drawing's construction, and colour appears only where it carries a meaning.

> Ink for the curve and the one action that makes it; pencil and edge
> greys for everything that is not the product; sky and earth for the two
> sides; alert red for what needs you. Nothing else is coloured.

Everything below is implemented in
[`crates/spline-fitter-gui/src/theme.rs`](../crates/spline-fitter-gui/src/theme.rs)
(colours, sizes, type, the line grammar, glyphs) and
[`fonts.rs`](../crates/spline-fitter-gui/src/fonts.rs) (the typeface).
`theme.rs` is the **only** place colours, sizes and radii are defined.
[`tests/design_language.rs`](../crates/spline-fitter-gui/tests/design_language.rs)
fails if another GUI module sets its own (section 8).

---

## 1. Principles

1. **Ink is the product.** The fitted curve, the text and the primary
   button are ink. Construction, data and references are greys, and a dash
   always means "not the product".
2. **Colour is information.** Sky and earth mean the two sides (alternate
   sections). Alert means "this needs you": a missed tolerance, a failed
   fit, an error, a destructive action. A run within its tolerance draws no
   colour anywhere.
3. **One control height.** Every input and button is 26 tall, and every
   bar row is 30.
4. **Tone and rules, not boxes.** The window is one plane without shadows.
   Regions are told apart by tone (sheet against frame) and 1-point rules.
5. **The layout never jumps on its own.** Region sizes change only with the
   window or by the user's hand; the status line never wraps.
6. **One theme, owned by the app.** The look does not depend on the OS:
   only light or dark follows it, and only while the user leaves it so.

---

## 2. Colour

### Theme setting (View > Theme...)

The user picks the **mode** (system, light or dark) and the
**temperature** (-100 cool .. 0 neutral .. +100 warm). Both are saved and
applied live.

- **Greys are lightness values, never hex.** Each grey is an OKLCH
  lightness pair (light, dark) in `GREY_LIGHTNESS`. The temperature tints
  the greys only: hue 250 (cool) or 75 (warm), chroma rising from 0 at the
  centre to 0.012 at either end, brought into the sRGB gamut. At the cool
  end the light sheet is `#F7FAFE`, at the warm end `#FEF9F3`.
- **Sky, earth and alert are fixed** and never tinted.
- **Read the palette at draw time.** Every view takes the `Palette` it is
  given; nothing caches a colour across frames.
- **No flash when switching.** `theme::install` builds both egui `Visuals`
  from the palette and hands them over with `set_visuals_of`; the mode is
  chosen with `set_theme`, and the app's palette follows the theme egui
  actually shows (`ctx.theme()`).

### The six named colours

| Name | Role | Light | Dark |
|---|---|---|---|
| **Sheet** | Reading surfaces: plots, tables, the report | `#FAFAFA` | `#1E1E1E` |
| **Frame** | Chrome: the sidebar, menu bar, status line, toolbars | `#ECECEC` | `#272727` |
| **Ink** | Text, the fitted curve, the primary button, the chosen segment, focus | `#1E1E1E` | `#EBEBEB` |
| **Sky** | Odd sections (the upper side): comb, deviation, swatches | `#2370BD` | `#4B95E5` |
| **Earth** | Even sections (the lower side), the same uses | `#926502` | `#BD871C` |
| **Alert** | A missed tolerance, a failed fit, an error, a destructive action. Nothing else | `#9B1207` | `#FE8674` |

In dark the reading surfaces are darker than the chrome, so the plots sit
like sheets in a frame; in light it is the reverse. Dark is designed, not
inverted: the curve is 1.75 rather than 2 (light lines on dark look
heavier), comb teeth are 40 % rather than 35 %, alert is lighter than earth.

### Every token (`Palette`)

| Token | Light | Dark | Use |
|---|---|---|---|
| `field` | `#FFFFFF` | `#171717` | Fill of fields, dropdowns and checkboxes |
| `sheet` | `#FAFAFA` | `#1E1E1E` | Reading surfaces |
| `band` | `#F5F5F5` | `#222222` | Banded rows |
| `hover` | `#EEEEEE` | `#2A2A2A` | A row or item under the pointer, on the sheet |
| `frame` | `#ECECEC` | `#272727` | Chrome |
| `grid` | `#E6E6E6` | `#2E2E2E` | Plot grid (lower tick levels fade into the sheet) |
| `raised` | `#E1E1E1` | `#313131` | A control under the pointer on the frame; a toggle that is on; scroll tracks |
| `selected` | `#D7D7D7` | `#3C3C3C` | Selected rows and items; the pressed state |
| `rule` | `#D1D1D1` | `#464646` | 1-point separators, axes, field side borders |
| `disabled` | `#9E9E9E` | `#636363` | Labels and glyphs of disabled controls: dim but visible |
| `edge` | `#868686` | `#808080` | Edges that must reach 3:1 (field bottoms, checkboxes, segmented outlines); data rings; polygon dashes |
| `pencil` | `#585858` | `#B1B1B1` | Secondary text, tick labels, knots, control points, the tolerance line |
| `ink` | `#1E1E1E` | `#EBEBEB` | See above |
| `ink_hover`, `ink_pressed` | `#353535`, `#0D0D0D` | `#D1D1D1`, `#FCFCFC` | The primary button and chosen segment under the pointer and pressed |
| `key_hint` | `#B8B8B8` | `#5C5C5C` | A shortcut written on the ink button |
| `sky`, `earth`, `alert` | | | The fixed colours above |
| `alert_tint`, `alert_pressed` | alert at 10 %, 18 % | at 16 %, 26 % | Destructive button under the pointer and pressed |
| `sky_tooth`, `earth_tooth` | at 35 % | at 40 % | Comb teeth |
| `scrim` | black at 28 % | at 50 % | Over the main window behind a modal dialog |
| `scroll_thumb` | ink at 16 % | at 24 % | Scroll bar thumbs |
| `popup_shadow`, `dialog_shadow` | | | The two elevations (section 4) |

Mixed tokens are mixed in sRGB over the sheet. `Palette::section(i)` and
`Palette::tooth(i)` give a section's colour and its teeth's colour.
Contrast: every text pair is at least 4.5:1 (the lowest, pencil on
selected, is 4.9), every edge at least 3:1, at both ends of the
temperature; `contrast_holds_at_every_setting` checks it.

### Plot items

| Item | Drawing |
|---|---|
| The fitted curve | ink, thick (2; 1.75 in dark) |
| Data points | 5-point rings in edge, 1 stroke, sheet fill, under the curve |
| Control polygon | thin dashed (4 on, 3 off) in edge |
| Control points | 5-point hollow squares in pencil |
| Knots | 7-point diamonds in pencil |
| Comb | teeth thin in the section's tooth colour, envelope medium (1.5) in sky or earth |
| Deviation | whiskers and envelope in sky (inside) and earth (outside) |
| Tolerance | thin phantom line in pencil |
| Curvature extrema, inflections | dots, and rings on the sheet, in the section colour |
| The marked run | a 9-point ink dot ringed in the sheet colour |
| Grid and axes | grid in `grid`, axes in `rule`, tick labels in pencil; never dashed |

**Drawing order**: comb and deviation < tolerance < construction < data <
curve < knots < derived points. The curve covers the data it fits, so a
point beside the curve is a deviation worth seeing.

---

## 3. Type

**One family: B612**, Regular and Bold, embedded (`assets/fonts`, with
its licence `OFL-B612.txt`) so the app looks the same on every system and
in the browser. Airbus commissioned it for cockpit displays to keep easily
confused characters apart at small sizes: s1223 against e387, 1e-06
against 1e-08.

- **No monospace anywhere.** B612's digits are tabular (one advance,
  0.65 em), so numbers line up without a code face; `digits_are_tabular`
  checks every size. egui's `Monospace` style points at B612 too.
- **Coverage.** B612 has every sign the app writes (κ Δ ∫ µ × ° ² ³ − ⁻ ≤ ≥
  → ← –); `b612_has_every_sign` checks it without fallbacks. egui's own
  fonts stay last in each family as a safety net.
- **The scale** (`typeface`): five sizes.

| Name | Size | Line | Weight | For |
|---|---|---|---|---|
| `MICRO` | 10 | 13 | Regular | Tick labels, notes under fields, readout labels |
| `BASE` | 11 | 15 | Regular; Bold for names | Labels, values, cells, column heads, menus, buttons, tabs, tooltips, the status line |
| `READING` | 12 | 18 | Regular | Sentences meant to be read; result readouts |
| `TITLE` | 14 | 18 | Bold | The airfoil's name, a report's title, dialog titles |
| `DISPLAY` | 18 | 24 | Regular | The empty window's one line |

- **Bold is for names only**: the airfoil, a report's run title, section
  heads. A current tab, a sorted column or a chosen segment never turns
  bold, so switching never changes widths. No italic, no letter spacing.
- **Numbers** take the decimal point of the system locale and no group
  separators: format with `spline_fitter::formatting::number`, never a bare
  `format!`. Small or large values are written in e-notation (`1.23e-05`).
  Values spanning decades use `widgets::scientific_field` (1-2-5 steps).

---

## 4. Space, lines and shape (`theme::size`, `theme::Line`)

**The spacing scale**: 2, 4, 6, 8, 12, 16. Use the named gaps, not
numbers.

| Token | Points | Between |
|---|---|---|
| `CONTROL_GAP` | 4 | Controls in a row; parts of one composite control |
| `CELL_PADDING` | 6 | Inside a cell, a field or a dropdown |
| `LABEL_GAP` | 8 | A label column and its control; a caption and its content |
| `INSET` | 12 | Content from its region's edge; between sections |
| `WIDE_GAP` | 16 | Between tabs and between columns of facts |

**Heights.** `CONTROL_HEIGHT` 26: every button, field, dropdown, segmented
choice, checkbox row, menu item and icon button (26 x 26). `BAR_HEIGHT`
30: a bar row, one control and 2 above and below. Menu bar 28, status line
26, table rows 22. Checkboxes are a 14 box in a 26 row; glyphs sit on a 16
grid.

**The settings grid.** The sidebar's rows share two columns measured in
B612 (`SettingsGrid::measure`, checked by `the_settings_grid_follows_b612`):

| Inset | Label column | Gap | Control column | Gap | Trailing slot | Inset |
|---|---|---|---|---|---|---|
| 12 | 92 (the widest label, rounded up to 4) | 8 | 188 at the least width, and every point above it | 4 | 26 | 12 |

The least sidebar width is their sum, **342**. Two rules of the owner's
hold for the settings column:

1. **Every settings control has the same width.** Each field, dropdown,
   segmented choice and checkbox row fills the control column and ends on
   its right edge, so the column's right side is one straight line. The
   trailing slot after it holds only a sweep toggle (|←→|); a row without
   one leaves the slot empty rather than widening its control.
2. **Fit spline is the last control.** The Fit area closes the column:
   Live preview above it, then the primary button Fit spline, at the very
   bottom.

The sidebar today still lays its rows out by hand and has Live preview in
the plot toolbar; moving it onto the grid and into this order is the next
layout change.

### The line grammar (`theme::Line`)

The weight says what a line is, and a dash always means "not the
product". Every pattern is drawn by `Line::draw`, which keeps a pattern's
phase along a line so it does not crawl as the view pans.

| Line | Pattern | Weight | For |
|---|---|---|---|
| `Thick` | solid | 2 | The fitted curve; the focus ring; the current tab's underline |
| `Medium` | solid | 1.5 | Comb envelope, curves in charts, icon strokes |
| `Thin` | solid | 1 | Rules, axes, grid, borders, comb teeth, data rings |
| `Dotted` | 1 on, 3 off | 1 | Levels rather than lines |
| `Dashed` | 4 on, 3 off | 1 | Construction: the control polygon, the camber line |
| `LongDashed` | 8 on, 5 off | 2 | Provisional: a curve still being fitted |
| `Chain` | 12, 3, 2, 3 | 1 | Reference: the chord line |
| `Phantom` | 12, 3, 2, 3, 2, 3 | 1 | Limits and alternatives: the tolerance |

Grids and axes are never dashed; patterns appear only on plots.

### Radii and elevation

| Radius | For |
|---|---|
| 0 | Things you read: plots, tables and their rows, the report, bars, progress tracks |
| 2 (`CONTROL_RADIUS`) | Things you press or type into: buttons, fields, dropdowns, segmented choices, checkboxes |
| 4 (`MENU_RADIUS`) | Things that come and go: menus, dropdown lists, popups, tooltips |
| 6 (`DIALOG_RADIUS`) | Dialogs drawn inside the browser window |

Level 0 is the window, without shadows. Level 1 (menus, popups, tooltips)
has a 1-point rule border and one tight shadow (`popup_shadow`, offset 2,
blur 8). Level 2 (dialogs in the browser) has `dialog_shadow` (offset 8,
blur 24) over the scrim.

### Motion (View > Scrolling and zooming...)

The wheel glides rather than jumps: 350 ms per notch for scrolling, 650 ms
for zooming a plot about the cursor, each from 0 (off) to 1000, saved.
Over a number field the wheel steps its value. Nothing else animates.

---

## 5. Glyphs (`theme::Glyph`)

No emoji and no icon font. Glyphs are paths on a 16 grid (the check and
the dash of a checkbox on its 14 box), stroked 1.5 in the current colour
by `Glyph::paint`, so a theme change recolours them all; the sort arrows
are filled.

- **Chevrons mean disclosure**: right is closed, down is open. Sideways
  chevrons fold a side panel toward the edge it folds into.
- **The sweep toggle is a dimension line** (`Glyph::Sweep`, |←→|).
- Text symbols are limited to → (from one value to the next), Greek
  letters for maths (κ, dκ/ds) and × between numbers ("2 × 10").

---

## 6. Components

Every component is a function in `widgets.rs` (or a view in its module)
that takes the `Palette`; none sets colours of its own.

| Component | How |
|---|---|
| Section head | `widgets::caption`: Base Bold, ink, sentence case. `widgets::collapsible_header` adds a chevron |
| Form row | `widgets::form_row` (label in ink, in disabled grey when the row is off) and `widgets::check_row` |
| Primary button | `widgets::primary_button`: ink fill, bold label in the sheet colour. **One per view**: Fit spline |
| Secondary button | `widgets::push_button`: no fill, a rule border, raised under the pointer |
| Toggle | `widgets::toggle_button`: raised fill while on |
| Segmented choice (2 to 4 options) | `widgets::segmented`: equal cells in an edge outline, the chosen one ink with a sheet label |
| Field | `widgets::number_field`, `int_field`, `scientific_field`, `text_field`: field fill, rule sides, an edge bottom, step chevrons only under the pointer or with focus |
| Dropdown | `widgets::combo`, `named_combo`: drawn as a field with a chevron |
| Checkbox | `widgets::checkbox`: a 14 box with an edge border; checked it is ink with a check in the sheet colour |
| Focus | a 2-point ink ring 1 point outside the control |
| Disabled | the control keeps its place: a rule outline, labels and glyphs in `disabled`, no fill |
| Icon button | `widgets::icon_button` (can be on) and `flat_icon_button`: 26 square, the glyph in ink, raised under the pointer. Always with a tooltip, and named for a screen reader by it |
| Tool of a block | `widgets::copy_button`: a flat glyph at the block's top right, never a worded button under it; a check shows for 1.5 s after a copy |
| Tabs of a block | `widgets::caption_tabs`: Base text, pencil or ink, a 2-point ink underline under the current tab |
| Readouts | `widgets::readout_list`: Micro pencil labels with Base ink values |
| Progress | `widgets::progress_bar`: a raised track filled in ink |
| Plot | `plots::show_plot` with its `Axes`; items painted through the `Canvas` in palette colours and the line grammar, in drawing order |
| Table | no grid lines; the row under the pointer in `hover`, selected rows or cells in `selected`; numbers right-aligned; captions in sentence case |
| Dialog | `dialogs.rs`: form rows and the buttons at the right (reset left, then accept, then reject) |

**Values are labels of the toolkit's**, never painted text, so they can be
selected and copied; the words beside them are not.

---

## 7. Copy rules

- **Sentence case** everywhere ("Fit spline", "Optimization runs"); only
  the product name, Airfoil Spline Fitter, keeps its capitals. Captions are
  sentence case too, never set in capitals.
- **Spelled out**: "Control points", not "Ctrl pts"; "points", not "pts".
- **No trailing colons** on labels. Menu items that open a dialog end with
  an ellipsis ("Export CAD...").
- **No emoji, no bullets or middle dots** as separators: use a comma.
- Every icon button has a tooltip saying what it does, with its shortcut in
  brackets.

---

## 8. Adding to the GUI: checklist

1. Need a colour, size or font? Take it from `theme.rs`. If none fits, add
   a **named** token there (named by role, not hue) and document it here.
   A new grey is a lightness pair in `GREY_LIGHTNESS`.
2. Check it in light and dark, cool and warm (View > Theme...), and that it
   follows a switch while the window is open.
3. A new widget look is a function in `widgets.rs` drawn from the palette,
   26 tall.
4. Drawing in a plot? Decide what the item is (product, construction,
   data, reference, limit) and give it its line from the grammar and its
   token.
5. Run `cargo test -p spline-fitter-gui`. `tests/design_language.rs`
   checks the sources: colours only from `theme.rs`, sky and earth only on
   plots, no monospace face, the copy rules, control heights and radii
   from tokens, dashes only through `theme::Line` and only on plots, icon
   buttons with tooltips and names. The window tests check what only the
   running window shows: every control 26 tall and every button named
   (`every_control_is_control_height`), the tabular digits and the settings
   grid. They can save screenshots of each step (`SPLINE_FITTER_SHOTS`).
