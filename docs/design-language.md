# Logbook: the SplineAirfoilDesigner design language

A fitting session is a logbook: every run is an entry, and the window reads
like a technical drawing laid on it. Ink is the product, greys are the
drawing's construction, and colour appears only where it carries a meaning.

> Ink for the curve and the one action that makes it; pencil and edge
> greys for everything that is not the product; sky and earth for the two
> sides; alert red for what needs you. Nothing else is coloured.

Everything below is implemented in
[`crates/spline-airfoil-designer-gui/src/theme.rs`](../crates/spline-airfoil-designer-gui/src/theme.rs)
(colours, sizes, type, the line grammar, glyphs) and
[`fonts.rs`](../crates/spline-airfoil-designer-gui/src/fonts.rs) (the typeface).
`theme.rs` is the **only** place colours, sizes and radii are defined.
[`tests/design_language.rs`](../crates/spline-airfoil-designer-gui/tests/design_language.rs)
fails if another GUI module sets its own ("Adding to the GUI: checklist"). Only the insides of
a framed chart (`show_plot`'s margins round its plot area) stay with the
function that draws it.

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
4. **Sheets on the frame.** The window is one plane without shadows.
   Reading surfaces are rounded sheets standing on the grey frame,
   parted by 8-point gaps; the settings column stands directly on the
   frame.
5. **The layout never jumps on its own.** Region sizes change only with the
   window or by the user's hand, sliding smoothly when opened or folded;
   the status line never wraps.
6. **One theme, owned by the app.** The look does not depend on the OS:
   only light or dark follows it, and only while the user leaves it so.

---

## 2. Colour

### Theme setting (Preferences)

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
| **Sheet** | Reading surfaces: plots, tables, the report, and their title rows and bars | `#FAFAFA` | `#1E1E1E` |
| **Frame** | Chrome: the sidebar, menu bar, status line, and the gaps around the sheets | `#ECECEC` | `#272727` |
| **Ink** | Text, the fitted curve, the primary button, the chosen segment; the focus of a control whose border is the edge grey already, of a choice's track, and on a fill the edge grey does not stand out on (`selected`) | `#1E1E1E` | `#EBEBEB` |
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
| `grid` | `#E6E6E6` | `#2E2E2E` | Plot grid: one level, at the major ticks |
| `raised` | `#E1E1E1` | `#313131` | A control or row under the pointer on the frame; a toggle that is on; the track of a choice |
| `selected` | `#D7D7D7` | `#3C3C3C` | Selected rows and items; the pressed state |
| `rule` | `#D1D1D1` | `#464646` | 1-point separators, axes, field side borders |
| `disabled` | `#9E9E9E` | `#636363` | Labels and glyphs of disabled controls: dim but visible |
| `edge` | `#868686` | `#808080` | Edges that must reach 3:1 (field bottoms, checkboxes); the line in a dragged gap; the focus (a control's border with the keys, as a field's); data rings; polygon dashes |
| `pencil` | `#585858` | `#B1B1B1` | Secondary text, tick labels, knots, control points, the tolerance line |
| `ink` | `#1E1E1E` | `#EBEBEB` | See above |
| `ink_hover`, `ink_pressed` | `#353535`, `#0D0D0D` | `#D1D1D1`, `#FCFCFC` | The primary button and chosen segment under the pointer and pressed |
| `key_hint` | `#B8B8B8` | `#5C5C5C` | A shortcut written on the ink button |
| `key_hint_hover` | sheet at 70 % over `ink_hover` | the same | The shortcut while the button is under the pointer |
| `sky`, `earth`, `alert` | | | The fixed colours above |
| `alert_tint`, `alert_pressed` | alert at 10 %, 18 % | at 16 %, 22 % | Destructive button under the pointer and pressed |
| `sky_tooth`, `earth_tooth` | at 35 % | at 40 % | Comb teeth |
| `scrim` | black at 28 % | at 50 % | Over the main window behind a modal dialog |
| `scroll_thumb` | ink at 30 %, see-through | at 24 % | Every scroll bar's thumb: the same step on any surface, about 1.9:1 in both modes, and over the overview ruler's ticks |
| `dense_dot` | ink at 60 % | the same | The runs chart's small dots past 500 runs |
| `box_fill` | ink at 6 %, see-through | the same | The box that selects runs in their chart |
| `popup_shadow`, `dialog_shadow` | | | The two elevations ("Radii and elevation") |

Mixed tokens are mixed in sRGB over the sheet. `Palette::section(i)` and
`Palette::tooth(i)` give a section's colour and its teeth's colour.
Contrast: every text pair is at least 4.5:1, every edge at least 3:1, in
both modes and at both ends of the temperature;
`contrast_holds_at_every_setting` checks it, the shortcut on the button
under the pointer and alert on a destructive button included, and the
border that shows the keys on every fill it is drawn on (`Palette::focus`:
the edge grey is 2.5:1 on `selected` and 2.8:1 on `raised` in light, so the
border is ink there). The lowest
text pairs are alert on `selected` in dark (4.65) and pencil on `selected`
in light (4.9). Two departures from the design's table keep this:
`alert_pressed` in dark is alert at 22 % rather than 26 % (which gave
4.3), and the shortcut under the pointer has its own `key_hint_hover`
(`key_hint` on `ink_hover` gave 4.4 in dark). The chosen cell of a
choice that is locked or not available is sheet on edge, 3.5:1 in light
and 4.2 in dark: a disabled control, exempt from 4.5:1, kept above 3:1 so
the choice stays readable. The labels, values and glyphs of a control that
is not available, and the settings' labels while a fit runs, are
`disabled` on the frame, 2.3:1 in light and 2.5:1 in dark (on the sheet
2.6 and 2.8): dim beside pencil's 6:1 and 7:1, and read. egui fades
nothing a second time (`Palette::visuals` sets its `disabled_alpha` to 1,
where egui's half would leave 1.5:1).

### Plot items

| Item | Drawing |
|---|---|
| The fitted curve | ink, thick (2; 1.75 in dark) |
| The curve while a fit runs, or of a cancelled run (provisional) | ink, long dashed (8 on, 5 off) |
| Chord line | thin chain in rule, from the leading edge (the point farthest from the trailing edge's midpoint; where two are as far, the place between them the outline is cut at) to that midpoint: the chord x/c is measured along; none for an open curve that has no leading edge (an arc); a reference, never a toggle. It is the chord of the data, except of a run aligned to its curve: then the curve's own, the one the run stands level on |
| Data points | 5-point rings in edge, 1 stroke, sheet fill, under the curve; 2-point edge dots where their median spacing on screen is under 6 |
| Control polygon | thin dashed (4 on, 3 off) in edge |
| Control points | 5-point hollow squares in pencil |
| Knots | ticks across the curve, 7 long, medium (1.5), in pencil |
| Comb | teeth thin in the section's tooth colour, envelope medium (1.5) in sky or earth. Compressed by default (`r asinh(v / r)`, r the median of the quantity along the outline) or linear; at the automatic scale the median tooth is 8 points at any zoom; fixed, a tooth is 0.05 chord for each unit of the quantity, the compressed law's r fixed at 1, so one value draws one length in every run. Linear and automatic, a tooth past 64 points ends open: a 3-point gap, then a 4-point cap, and the envelope breaks there |
| Deviation | whiskers and envelope thin in pencil; beyond the tolerance, thick whiskers in alert with a larger tip, but only of a run whose lamp in the report is for a tolerance missed (`App::attention`): all in pencil, as the trace's stems ("The trace"), while a fit runs, as a step needs nothing of the user, of the step a cancelled fit stopped at, of the fit a cancelled search ended on and of an earlier fit of a search. The side is the tip: a 4-point dot outside the curve, a 5-point ring inside. At the automatic scale a deviation as large as the reference (the tolerance, else the largest) is 14 points. The tolerance is the shown run's own, for the deviation, the tolerance line, the key and the worst point alike; the settings' only before the first fit and while fitting; fixed, so many times its size. Every deviation uses the same scale, including misses, without a separate length cap in either mode |
| Tolerance | thin phantom line in pencil, the reference length out from the data; shown only with Deviation |
| Junctions (more than one section) | an ink tick across the curve, 12 long, 2; a chip (Micro ink on sheet, rule border, 6-point corners, 16 tall, a label with a tooltip) 16 out along the normal, slid along the curve by up to 24 to keep off the data, inside the outline where the outside has no room in the frame. Where the shown run's own cut put them (`Run::cut`, an inserted junction too), whatever the settings or a sweep's steps cut since. The chip says the continuity fitted there (`App::junction_facts`); where a junction fitted G2 or higher (C2 and C3 too, which hold all that G2 and G3 do) measures a jump in κ (G2) or dκ/ds (G3) past the solver's resolution of their size (`JunctionReport::contradicts`: on a unit chord, more than the square root of `LM_TOLERANCE` times the larger κ, or dκ/ds, of the two sides there, `junction_sizes`, and times 1 where that is smaller; the chord from the trailing edge to the point farthest from it, whatever cut is on screen), its border is alert and its tooltip begins "Fitted G2, but the curvature jumps by 4.20e-01 here.", the jump in the readout's `.2e`, as the measures under it (of a stored mix, which was not fitted: "Joined with C3, but ...") |
| Curvature extrema, inflections | 5-point dots (as wide as they show) in a sheet halo, and rings on the sheet, medium (1.5), in the section colour |
| Worst point | an 11-point ring with four 4-point ticks, pencil, alert beyond the tolerance. A miss (only of a run whose whiskers can be misses, the row Deviation) shows it whatever is on, with its callout ("Max deviation 1.69e-05, 17 times the tolerance", two figures below 10, more where they would read 1; Micro ink on a sheet halo, a 1-point leader, beside it or over or under it as far as the frame has room, at its right, its left or its middle: the nearest place with the least of the curve and the data under it, clear of the chips, the compared runs' labels and a floating notice, `Drawn::clearest`); else it shows with the deviation, the callout on hover |
| Selected points | rows selected in the Points tab: 9-point ink rings (data) or squares (control points) |
| Hover | within 12 points of the curve a 9-point ink ring on it; within 6 of a data point its readout ("Point 31: x 0.500587, y 0.072303. Deviation 7.31e-06, outside the curve", the file's decimals, the deviation in chords) on one line, never wrapped, a deviation below 1e-12 chord, which is rounding, as "Deviation 0, on the curve"; a click selects its row in the Points tab. Of the marks in reach the nearest wins (a ring or a point measured from its edge, the curve from its line); marks within a point of each other are one place, taken in the order worst point, data point, curve, compared run, so the shown run's marks come before a compared run lying on them; a compared run's label under the pointer is that run's |
| The key | a Micro pencil line a scale in use, on a sheet halo, in the frame's first corner (top right first) with nothing of the curve, the data, the other labels or a floating notice under it. With no corner free there is no key, and the tooltips of the Curvature comb and Deviation toggles end with their lines of it |
| Selected runs (the runs chart) | a 9-point pencil ring |
| The shown run (the runs chart) | an 11-point ink ring |
| Grid and axes | one grid level, at the major ticks, in `grid`; axes in `rule`; tick labels in pencil; never dashed. In the framed charts (the report's, the runs chart, the load window's preview) a tick label that would overlap one already drawn on its axis is left out (major labels first), a label at an end of the plot area reaches past it by half its size where the margin inside the box holds that (at the left the y axis's labels leave it 5 points), and a log axis with a power of ten in view has its grid lines at powers of ten alone. It labels them, their multiples 2 and 5 too while fewer than two powers have room for their labels, and every multiple where none has. It has one style of label: where any label in view takes the exponent form, written as the app writes its numbers ("1e-05"), all do ("1e-04", not "0.0001"). So has a linear axis, the profile's too: the decimals of its steps while the largest label at a major tick takes at most nine digits, else an exponent for all (`axes::linear_labels`) |

Sky and earth on a plot mean only the sections (the comb, the curvature
marks); the deviation's side is told by the shape of its tip, and alert
marks the points the fit missed.

**The profile's frame** (`Axes::profile`): the sheet itself, no box;
gutters of 44 (left, shared with the trace; wider where the y labels in
view need it, such as 3000.05, and narrower again with them), 8, 20 and
8; ticks of one level, 1, 2 or 5 times a power of ten at least 48 points
apart, pointing 4 out of the axis lines with a Micro pencil label each;
the axis titles "y/c" and "x/c" ("y" and "x" unless the outline lies at
unit chord and level within 5e-3, by its farthest point from the
trailing edge or with its foremost x at 0 as its designer drew it: a
matter of the titles, as every place and length is in its true chord)
written level at the top and
the foot of the left gutter, "y/c" under the focus line. Another airfoil
of about the size of the one before (neither twice the other) keeps the
view where that shows it: whole in a view the user has not zoomed or
panned, in part in one they have. One cut off, elsewhere or of another
size (in millimetres after a unit chord) is fitted. A view nobody moved
is also fitted again when its frame changes size (a column folded, the
window resized).
Autoscale leaves 16 points round the data, and with the comb on round its
teeth, up to an airfoil half as large as without them. While the view
follows its data it is fitted again when the comb is switched on or off,
its quantity, law, scale or density changes or its teeth need more room
(`MainPlot::comb_room`); needing less they
keep it, so the view does not move at each step of a fit. F6 or a click gives it the
keys (nothing marks it, so nothing covers the plot): arrows pan 48 points, + and -
zoom about the centre by three notches of the wheel a press (a quarter of
one a repeat of the key held) and add to a zoom still gliding, 0
autoscales. Its keys are not typing: the
window's keys (Delete, undo and redo, paste, Ctrl+A and Ctrl+C in the
Points tab) still work, so picking a point leaves them in reach.
Z (from the log, the profile, the trace or the Points table) zooms the profile to the
shown run's worst point, a twentieth of the autoscaled width wide, and
the trace to the stretch of the outline round it inside that view
(near a thin trailing edge the other side, in view too, is left out). It
turns the sheet from the Report or the Points tab to the profile and
brings a folded sheet back; the worst point stands in the
middle of the plot, or of the part a floating notice leaves free, and its
target shows while so zoomed. A second Z on that run, with the point still
in view (on the Trace tab, in the trace's), puts both views back
as they were; moved off the point, Z goes to it again; on another run Z
goes to that run's worst point, and the
views before the first Z stay the ones to go back to.
The mouse has the same way: on the worst point's target the pointer is a
hand ("Zoom to worst point (Z); press Z again to return")
and a click zooms there. Zoomed with the worst point out of view, a
7-point triangle just inside the plot area's edge points to it, alert on
a miss, else pencil ("Worst point is off-screen. Click or press Z to
zoom to it."), and a click on it, or Z, goes there. Where Z has no
worst point the status line says why (no airfoil, a fit running, a fit
that failed, no run shown, no fit yet). While the profile is zoomed away from its
autoscale, "Zoomed 20 times" ("Zoomed out 3 times"; two figures, whole
numbers from 10 on, and "Zoomed" alone where that is 1) stands in Micro
pencil on a sheet halo 6 points right of the autoscale icon. Every halo
of a label, here and in the trace, is its text and 2 points each side
(`size::HALO`, `widgets::halo_label`). Both are
drawn over the grid and the marks, and a junction's chip keeps clear of
them where it has room. A junction out of view has no chip.

**Drawing order** (back to front): chord, comb, deviation, tolerance,
control polygon, data, compared runs, curve, knots, junctions, curvature
points, worst point, selected points, the probe (a 9-point ink ring at the
curve point of its data point, pinned with a 13-point thin ink ring apart
round it), the key; the hover over all. The curve covers the
data it fits, so a point beside the curve is a deviation worth seeing.

**Compared runs** (`compare.rs`): the selected rows other than the shown
run that hold a fit of its airfoil (runs, and searches through the fit
they ended on; a search and that fit's own row, both selected, are one
run, named by its own row); selecting is comparing. At most three are drawn, the
three nearest the shown run's row in the log (on a tie the one above;
while a fit runs, the row of the run shown before it; with no run shown,
the first three in the log), and the
key says "3 of 5 selected runs drawn" when there are more. Each is a thin
phantom pencil line 1.25 wide under the shown curve, labelled "run 9410"
("run 9410, cancelled") in Micro on a sheet halo 6 points past its
trailing edge; where the labels do not all fit there (the autoscaled view
leaves the edge little room) they stack 13 apart above the trailing edge,
clear of what is in view of every curve and point, in the log's order from
the top. Either way the stack is moved into the plot area where it would
leave it, so a line in view has its name however the profile is zoomed.
Curve off takes them from the profile with the shown run's curve; the
trace keeps them. In the trace each is a phantom pencil line through its deviations (no stems)
and its curvature, mapped onto the shown run's stations through each data
point's foot (a deviation beyond the channel's scale takes the line out
of the channel and back), under the channel's own marks and without a
label, which would stand on the lines. The log's
row under the pointer draws its run in ink; a compared
line under the pointer (within 6 points), on the profile or in the trace,
gives its row (its column in the Columns view) an ink outline of 2
(`size::LINKED_BORDER`, `grid::linked_border`) over the selected fill,
which stays, as a compared run is selected (2, as the focus border of a
selected row is a 1-point line in ink),
and the tooltip "Run 9410: 2 × 11 control points, max deviation
8.244e-06. Click to show it.", and a click shows it (the selection stays,
so the run shown before is compared now). The title row reads "run 9412,
compared with run 9410 and run 9411" (past three "compared with 3 of 7
selected runs", narrow ", 2 compared"; its tooltip names those drawn and
the selected runs of other airfoils), with a Stop comparing x icon at
the end of its words, before its tabs and Export ("Stop comparing (Esc)"
and, under it, what is compared), which selects the shown run alone; while
a fit runs, when the selected runs stay beside the live curve and Esc
cancels the fit, there is no icon. Esc:
a popup closes, else the fit is cancelled, else a pinned probe is let
go, else comparing stops. With several rows selected the Report tab
stays the shown run's report (the run the plots show; while a fit runs,
the fit's), and over its title one line in pencil, wrapped, names the
selection and what the plots draw of it, the compared runs as the title
row names them: "5 runs selected; the plots compare run 1 with run 2,
run 3 and run 24; 1 of another airfoil is not drawn". The selection is
counted by kind ("2 runs and 1 search selected", "2 airfoils
selected"); the shown run is marked "(not selected)" where no selected
row holds it (its own, its search's or its airfoil's); past three it
says ", the nearest 3 of 4 in the log"; with nothing compared "the plots
show run 1 alone"; with no run shown (a failed fit) "the plots compare
run 1, run 2 and run 3". With one row selected the title names it and
there is no such line. While a fit runs the selected runs of its airfoil
stay drawn behind the live curve; while several airfoils are fitted, those
of the airfoil being fitted, which the title row names.

### The trace (`trace.rs`)

A recorder strip under the legend strip, exactly as wide as the profile,
its plot areas on the profile's gutters (44 or as the profile's y labels
widen it, and 8), so the two line up.
Two channels over one station axis that runs in the file's order: from
the first point's trailing edge round the nose to the other, so in Selig
order (counterclockwise) from the upper trailing edge to the lower one.
Its side names stand under their sides by the outline's orientation (each
side's where it passes x/c 0.5): of a file listed clockwise the lower
side comes first. A trace
narrower than its gutters (a narrow page in the browser) is not drawn.

- **Stations** are the comb's own measure (`overlays::Stations`): half
  arc length, half turning angle, 0 to 1 over the whole outline, so the
  nose gets about a third of the width. A data point stands at its foot
  on the curve (`FootPoints::curve` and `parameter`; where two curves
  are as near, as at a closed trailing edge, the one the chain has
  reached, so the first point stands at the start and the last at the
  end); before a fit, at the same blend along the data
  (`polyline_stations`). The shape (the stations, the curvature's
  reference, the curvature points) is measured anew with every curve,
  but while a fit runs or a held key steps through the runs at most ten
  times a second: between, the points are placed on the stations last
  measured, and the run shown gets its own once the key is let go.
- **Heights**: each channel (a 16 title line in Micro pencil over its
  plot area) is 64 in a sheet of at least 450, 52 from 360, 48 from 330;
  below, the one last chosen in View > Trace at 48 while the sheet is at
  least 280; the axis row is 30 (`TRACE_CHANNELS`, `TRACE_ONE_CHANNEL`).
  The steps decide how many channels show; the top edge of the trace
  (`widgets::drag_rule`, a 6-point grab along its top) sets
  their height: dragged, the channels share the room down to the axis row
  equally, the profile giving or taking it and the log keeping its
  height, from 48 to what leaves the sheet its 140
  (`trace::channel_range`); remembered (`panels/trace_height`), a
  double-click gives the steps back. A channel turned off leaves the
  other at that height.
  Where it does not fit it is a Trace tab of the title row (once it fits
  again the sheet, in Mixing too, is back on the profile), after
  Profile (Profile | Trace | Report | Points), and takes all of the sheet
  there, its channels sharing the height down to the axis row (with no
  draggable edge).
  The flat chevron at the legend strip's right end slides it shut, down,
  "Hide the trace", and open, up, "Show the trace": folded, it is
  neither drawn nor a tab, its room is the profile's, the log keeps its height, F6 and Z skip it, and View > Trace
  keeps its channels; remembered (`panels/trace_folded`). A channel turned
  on in View > Trace unfolds it.
  View > Trace turns Deviation and Curvature on and off; with neither the
  log takes the rows the trace would have had (23 at 1500 x 950) and the
  strip has no chevron.
- **Deviation**: zero line in rule; a stem a data point, up outside the
  curve and down inside ("outside" and "inside" in the gutter), pencil 1
  with a 2.5 dot, beyond a largest-deviation tolerance alert 2 with a 4
  dot (each stem centred to fill whole pixels, its dot on its line) and an alert-tint wash over its stations where the report's lamp is for a
  tolerance missed
  (while a fit runs a step needs nothing of the user, nor does the one a
  cancelled fit stopped at: its stems stay
  pencil, clipped at the channel's edge, with no wash, as the design's
  running mockup draws them; those of an earlier fit of a search, or of
  the fit a cancelled search ended on, are pencil with no wash too, whole); where stems come closer
  than 3, a band per pixel column from the lowest to the highest
  (`STEM_CROWD`). The corridor: phantom lines at plus and minus a
  largest-deviation tolerance; dotted at an RMS target with a thin line
  at the fit's RMS; none for a fixed count. The data's rounding is a 45°
  hatch every 4 in grid. Its legend stands at the right of the title line
  ("Tolerance 2e-05", "Data rounding 3.54e-07", each after its swatch).
  The title's tooltip says what the channel shows ("Deviation of each
  data point from the curve, along the outline: up for a point outside
  the curve, down for one inside."), and names any legend entry the title
  line has no room for.
  The scale is linear: the larger of 1.15 times the largest deviation and
  1.6 times the tolerance; while a fit runs, and of a cancelled one, 1.6
  times its tolerance, so
  the corridor stays where it is and the stems come and go inside it.
  While a fit runs the largest deviation of the step drawn stands after
  the title ("Largest deviation 3.10e-05", Micro pencil): without a
  tolerance the scale follows the deviations, and the stems alone would
  not show them fall.
  After the fit the worst stem gets its tag ("8.24e-06 at x 0.570", Micro
  ink, alert where its stem is, on a sheet
  halo with a rule border and
  a 1-point leader in the edge grey, apart from the pencil stems) in the
  title line, after the title drawn: over its
  stem, or slid as near it as the line allows with the leader slanting
  down to the tip, so it covers no stem. The tag wins the line (the
  collision order of the plot kit): where it takes the legend's place at
  the right end, the legend stands directly left of it, and gives up
  entries, the data's rounding first, only where it does not fit there
  either. Only where the title line has no room for the tag at all does it
  stand beside the stem at the top of the channel.
- **The title lines**: what stands in a channel's title line takes its
  place in turn (the title, the junctions' chips, a running fit's largest
  deviation, the worst tag, the words at the right end, the probe's
  readout), each as near its own place as the line has room beside those
  before it, 8 apart, so none covers another (`trace::TitleLine`). A chip,
  the largest deviation or "Compressed scale" without room is left out.
- **Curvature**: the comb's quantity, titled as the comb names it
  ("Curvature (κ)"), "Compressed scale" at the right (left of a chip that
  stands there). Its values are the
  comb's teeth, sign included, signed by the outline's orientation
  (`overlays::shown_sign`): κ positive where the outline is convex, its
  derivatives along the arc run counterclockwise, the same whichever end
  the points are listed from; the data's own curvature and the readout
  likewise. With a curve the
  title is a dropdown (a drop-down's chevron after it, down closed and
  up open while its menu opens below) of the four quantities:
  choosing one there changes the comb's too, and the comb's popover
  changes the trace's. Before a fit the channel shows the data's own
  curvature, the one quantity there is, and says "Curvature (κ)" whatever
  the comb's choice. The scale is `asinh(v / r)` with the comb's
  reference r on a unit chord (the comb's own where the comb is on); ticks at 0, ±1, ±10, ±100 and
  ±1000 kept 14 apart, and where the range holds fewer than three of these
  (a flat stretch, a weakly curved outline) at its round values too (1, 2
  or 5 times a power of ten apart); the range fits the stretch in view. A 1.5 line in
  the section's colour, long-dashed while a fit runs or for a cancelled
  run; the curvature points as on the profile (dots, rings on zero) with
  that layer on, for κ. The data's own curvature (the circle through each
  point and its neighbours) as 2.5 edge dots: always before a fit, after
  one from the Curvature points popover ("Also show each point's own
  curvature in the trace").
- **Junctions**: a 1-point line in the edge grey through each channel's
  plot area with the junction's chip (as on the profile, its caution's
  alert border too, `widgets::plot_chip`, but 15 tall, as the worst
  point's tag, a point less than the line) in the curvature channel's title line, clear of the
  title and its chevron; while a fit runs, the continuity it
  is fitted with.
- **The axis row**: a rule from the channels' left axis on, which
  stands in line with the profile's above (the gutter
  holds the curvature scale's numbers, the lowest across the rule's
  height; where the channel's zero line would lie on the row beside the
  rule, the rule alone stands for it), 4-point ticks where the outline passes x/c 1,
  0.8, 0.6, 0.4, 0.2, 0.1, 0.05, 0.02, 0.01 and 0.002 on each side (x/c
  measured along the chord from the leading edge, as every place the app
  names, "x 0.570" included: the same in millimetres, moved or tilted) and
  the leading edge (the design's list to 0.02, with the mockup's 0.01 and
  0.002, so the stretched nose keeps labels when it is zoomed to) (labelled 0, the side name "Nose" under it; with a fit too the
  data's leading edge, where a cut puts its junction, not the fitted
  curve's own farthest point), labels in Micro
  pencil, placed by rank, the nose, 1 and 0.4 first and the finest last,
  each where it stands 14 clear of those placed; the end labels stand
  inside the axis. Where a zoom leaves fewer than three of these ticks in
  view, the round x/c in view (1, 2 or 5 times a power of ten apart) have
  ticks too, and their labels take the room left. Under them "Upper
  side", "Nose" (where x/c is below 0.05) and "Lower side", Base pencil,
  each centred on a fixed place of the outline, so they keep still as the
  view zooms and as a running fit's curve changes: a side's name where
  that side passes x/c 0.5 (the crossing nearest the nose; the middle of
  its stretch where it never does), "Nose" on the 0 tick. Zoomed, a name
  stands as near its place as the part of its stretch in view holds it,
  clear of Whole outline, and none where that part is narrower than the
  word (centred on the stretch's screen middle they read about 0.4 on the
  compressed axis and moved with the zoom and the crossings). The
  stretch in view is its click area: a click zooms to it, the one in view
  in ink, as is the one under the pointer; "Whole outline" at the right
  end while zoomed, in ink under the pointer. An outline that is
  not two-sided keeps its ticks and drops the names.
- **The probe** (`trace::Probe`, app state): one place along the outline
  that the profile, the trace and the Points table show together. It
  stands at a data point: the one under the pointer in the trace (the
  nearest station), on the profile (a data point within 6, or the curve
  within 12 at the data point whose foot is nearest) or in the Points
  table's data (its row). The trace draws an ink hairline through both
  channels' plot areas there with its readout ("x 0.300, upper side:
  deviation +3.10e-07; κ 0.68", ".2e" as every readout, and "0" without a
  sign for one below 1e-12 chord, which is rounding) on a sheet halo in
  the first channel's title line, over the hairline or as near it as the
  line has room, so it covers no stem; where the line has none, beside the
  hairline in the half of the channel, above or below zero, where it is
  clear of the worst tag and covers the fewer tips; the
  profile rings the point's foot on the curve; its row in the Points
  table has the hover fill. A click on a data point, the curve, a trace
  station or a data-table row pins it and selects that same point in all three
  views. Another point replaces it; re-selecting the same point keeps it
  (including a different cell of that row). A blank plot/table click or Esc
  clears the pin and data selection. A popup takes Esc first.
  While pinned, the profile adds a 13-point thin ink ring, the trace a 6 x 4 ink
  triangle on the station axis pointing down to the hairline and a
  pencil hairline where the pointer is, and the Points table brings the
  row into view. Table ranges retain their cell selection and show their
  selected stations as thin ink lines in the trace, with one active probe
  anchor. Control-point rows keep their own identity and never select data
  stations. A pin keeps its station and stands at the data point
  nearest it in whichever run is shown, so a place is compared from run
  to run; it stays when the trace is not drawn. The wheel zooms the stations
  about the pointer with the zooming glide, a drag pans, a double-click
  returns to the whole outline; the profile stays. The context menu's
  "Show this place on the profile" zooms the profile to a tenth of the
  chord there (from the Trace tab, the sheet turns to the profile), as
  Enter does for the pinned point while the trace has the keys. F6 a
  second time gives the trace the keys (in the Trace tab the first time),
  unmarked, as the profile: Left and Right step the pinned point, Home and End the first
  and last, 0 to 3 the whole outline and the three stretches. Zoomed in,
  a step past the stretch in view takes it along, as wide as it is, just
  far enough to hold the point (`Trace::follow`); a point pinned in the
  profile or the Points table leaves it.
- **States**: no airfoil, not drawn; before a fit "Fit the airfoil to
  measure each point's deviation along the outline." (where the airfoil
  has runs and none is shown "Pick a run or fit the airfoil to ...", and
  the title row says "no run shown", not "not fitted yet") and the data's
  curvature; while fitting, each step's deviation as it comes, from its
  own foot points placed on the stations last measured, while the shape
  (stations, reference, axis, curvature line) is measured at most ten
  times a second, so the trace does not slow a Detailed fit; cancelled,
  "Deviation of the last step"; failed, "The fit failed, so there is
  nothing to measure." in each channel and a readout of the place alone
  (the profile without a curve, the verdict "Failed" with its cross, and
  no run shown: Export and the Save items are dimmed, the state line
  says "No run shown", the log marks no run; until another run shows or
  a fit starts).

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
- **Numbers** take the decimal sign of the system's number format (on
  Windows the regional format's, not the display language's; in the
  browser its locale's) and no group separators: format with
  `spline_airfoil_designer::formatting::number`, never a bare
  `format!`. The one exception is a number of things in a sentence
  ("1,600 points", "12,407 runs"), which has thousands separators:
  `i18n::count` in a message, `formatting::grouped` beside one. A name
  ("run 1600") and the value of a setting have none. A message holds no
  number with a decimal sign or a separator itself: it goes in as an
  argument (a test of `i18n.rs` checks the catalogs). A number field reads a point and a comma alike as the
  decimal sign. Small or large values are written in e-notation
  (`1.23e-05`).
  A junction's gap, angle and jumps that cannot be told from zero in double
  precision read `0` (`analysis::jump_text` of `resolved_junctions`).
  Values spanning decades use `widgets::scientific_field` (1-2-5 steps).

---

## 4. Space, lines and shape (`theme::size`, `theme::Line`)

**The spacing scale**: 2, 4, 6, 8, 12, 16. Use the named gaps, not
numbers; a gap beside the scale is a constant of `theme::size` with a name
of its own (`SECTION_END`, 10).

| Token | Points | Between |
|---|---|---|
| `CONTROL_GAP` | 4 | Controls in a row; parts of one composite control |
| `CELL_PADDING` | 6 | Inside a cell, a field or a dropdown |
| `LABEL_GAP` | 8 | A label column and its control; a caption and its content |
| `STACKED_BUTTONS` | 8 | Stacked buttons (the invitations); a notice's are a row that wraps, `CONTROL_GAP` apart |
| `INSET` | 12 | Content from its region's edge; between sections |
| `WIDE_GAP` | 16 | Between tabs and between columns of facts |

**Heights.** `CONTROL_HEIGHT` 26: every button, field, dropdown, segmented
choice, checkbox row, menu item and icon button (26 x 26). `BAR_HEIGHT`
30: a bar row, one control and 2 above and below, the window's bar with
the menus too. Status line 26, table rows 22. A checkbox is a 14 box and its text, standing in a row
26 tall; the box and text are its hit area, so it also fits
a 22 table row. Glyphs sit on a 16 grid. The radar chart's handles,
which are no buttons: a weight's dot 10 (a locked one 6), the centre's
ring 12, each taking the pointer and the keys in a 20 square
(`RADAR_HANDLE`, `RADAR_LOCKED`, `RADAR_CENTRE`, `RADAR_HIT`).

**The settings grid.** The sidebar's rows share two columns measured in
B612 (`SettingsGrid`, checked by `the_settings_grid_follows_b612`):

| Inset | Label column | Gap | Control column | Gap | Trailing slot | Inset |
|---|---|---|---|---|---|---|
| 12 | 92 (the widest label, rounded up to 4) | 8 | 188 at the least width, and every point above it | 4 | 26 | 12 |

The least sidebar width is their sum, **342**; in every language it is
within the column's widest, 420, and leaves the report column its place
beside the profile at 1366 (`every_language_leaves_room_for_the_report_column`),
so a language shortens a label that is too long ("Max. Abweichung"). The
widths here are those of the English texts: the grid is measured for the
language in use, and one that needed more than 420 would have it, as the
column grows rather than cut a label (`SettingsGrid::sidebar_max`). The
grid is computed, not
typed: `SettingsGrid::of` measures it once, when the fonts are in place,
from `SETTINGS_LABELS` and `SETTINGS_CHOICES`, and the dialogs' form rows
(`widgets::form_row`) lay their label column out from it. Every row of
the settings column takes its three parts from `SettingsGrid::row`: the
sidebar lays its rows out only through `Form::row` (which checks that
the label is in `SETTINGS_LABELS`, paints it and the row's tick, and
gives the label column, control column and slot) and its choices only
through `choice` (`the_settings_grid_measures_the_sidebar` checks that
it uses nothing else, and that only sweep toggles stand in a row's
slot). A new or longer label so widens the grid, and the columns stay
aligned. One choice is not measured into it: Live preview
(`FIT_AREA_CHOICE`), whose three cells at 8 each side would take 204 and
widen the column past 342, so that the legend strip's names would no
longer fit at 1366 x 768. Its cells share the control column equally as
every choice's do, and at the least width each holds its label whole
with at least 4 each side (about 5), which `the_settings_grid_follows_b612`
checks.

Three rules of the owner's hold for the settings column:

1. **Every settings control has the same width.** One control column,
   with one left and one right edge, for every row.
   - **What fills the control column**, from edge to edge: number and
     text fields with their steppers (with or without a sweep icon
     beside them), the Step row of a sweep, sweep pairs ("[start] to
     [end]": "to" in pencil, centred in a 20-wide gap, the two ends
     sharing the rest), segmented choices (their cells share the width
     equally, or, where a word is wider than that, with the same room
     around each word), the continuity matrix, the junction chain and the Live
     preview choice.
   - **Checkbox rows** start on the control column's left edge and have
     no right edge to keep. A checkbox never follows a field in its row:
     Auto has a row of its own under the tolerance field, its label
     column empty, with the source of the value under it in a Micro
     pencil note (`Form::note`: "One unit of the file's last decimal",
     "Set by the noise of the points" or "One millionth of the chord",
     from `airfoil::default_tolerance_and_source`). Checked, the field
     shows the derived value in pencil (`widgets::derived_value`), in
     chords of the airfoil as the typed one is.
   - **Notes** start on the control column's left edge and wrap at its
     right edge, never cut short.
   - **The trailing slot** (26) holds only icon buttons: a row's sweep
     toggle (|←→|), the head's hide icon and the Airfoil block's open
     icon. A row without one leaves the slot empty rather than widening
     its control.
2. **Fit spline is the last control.** The Fit area closes the column:
   the plan line, Live preview (a settings row: label, and the segmented
   choice Minimal | Moderate | Detailed across the control column, as the
   log's Rows | Columns | Chart, one Tab stop that Left and Right move, live
   while a fit runs, which follows it at once), then the primary button
   Fit spline at the very bottom. Fit spline spans the label and control columns (12 to
   300 at the least width), so it ends on the same right edge.
3. **The convergence chart stays viewable after a fit.** It is the first
   thing in the report column's Solver group, open by default, for every
   run (from its stored loss history), and live while fitting, as Live
   preview draws (closed, the group stays closed then too, its values in
   its head); the facts beside it are the running job's own. Without a
   record it says so in its middle, in pencil, with no axes.

`every_settings_control_ends_on_one_right_edge` checks the first rule in
the window, at 342 and at 420 with every kind of row showing, and
`fit_spline_is_the_last_control_under_live_preview` the second.

**The column, from the top** (`sidebar.rs`):

- **Top row** (30): the mode's caption tabs, Fitting and Mixing (see
  "The Mixing view"), in the label column, Restore default
  settings (`Glyph::Reset`, as Preferences' resets, named "Restore
  default settings") and 4 to its right Load settings (an icon, named
  "Load settings") ending on the control edge, the hide chevron in the
  slot. Load settings loads the run selected in the log, whichever is
  shown (after a fit the new run is shown and the old one still
  selected). It has four places that act alike (`App::settings_to_load`):
  this icon, the log's, Enter in the log and Fit > Load settings. The
  tooltips name the run ("Load the settings of run 9, selected in the
  log, into the fields (Enter in the log)"). It is not available, and
  says why, where the fields already hold those settings ("The fields
  hold the settings of run 9"), with none or several selected ("Select
  one run in the log to load its settings"), for an airfoil without a
  run, and while a fit runs.
  Restore default settings sets every fit setting to the
  value the window starts with on a first run (`Settings::default`: Auto
  checked, every sweep off; not Live preview or the airfoil) as one undo
  step, with the rules after, as a run's settings are loaded; it asks
  nothing, since Undo takes it back ("Set every fit setting to its
  default (Ctrl+Z takes it back)"), and says "Restored the default
  settings". It dims where the fields already hold the defaults ("These
  fields hold the default settings") and while a fit runs ("Cancel the
  fit first (Esc)"). At the least width the name keeps its room left of
  both icons.
- **State line** (Micro pencil, at most two lines, as wide as the
  controls): "Same as run 9", "Differs from run 9 in degree and
  smoothing" (up to three fields, then "and 2 more"), "No run shown";
  while fitting "Fitting with these settings. Esc cancels." The row
  compared is the shown run, or where the shown run is a fit of a
  tolerance search, that search ("Same as search 4": the fields hold a
  search's settings), whichever row is selected. Only fields the
  settings show as used count, and of those only what makes the next fit
  another by the rule of a fit again (spec 19.16.4): Bézier only with a
  tolerance, the continuity as the junctions are fitted (G2 and G3 are
  the same at a sharp nose). A field that sweeps always differs
  (the next fit is a sweep).
  Each row that differs has a 2 x 12 ink tick
  centred in the gap before its control, saying "Run 9 used 25" on
  hover. Load settings dims where the fields hold the selected row's
  settings, compared or not.
- **Airfoil block**: its head (30) with Open (a folder icon, named
  "Open...") in the slot; the name in Title Bold on an 18 line, the
  file's first line and "1,161 points, 6 decimals" (`i18n::count`) in
  Base pencil on 15 lines, each one line. Empty: "No airfoil loaded" and
  "Open a .dat file or a project (Ctrl+O)".
- **Sections Goal, Curve and Solver**: a head (30) with the chevron and
  the title in Base Bold; closed, the section's values in pencil from the
  control column's left edge ("Solver  VarPro LM, uniform knots,
  smoothing 5e-12"), with free knots their spacing too ("free knots,
  spacing 0.010"), and where there are junctions "no G0 at corners" with
  Corners off and "optimized positions" with that checked. Where they do
  not fit, the head says them in short
  ("VarPro LM, uniform, smoothing 5e-12", "Degree 5, 2 × 10, G3"), every
  value kept; only then is anything cut with an ellipsis, and they are
  whole on hover. The whole head folds and unfolds it, in the
  Preferences Transitions time (cubic ease-out; at once when Off or
  where the browser asks for reduced motion), also while a fit runs;
  with the keys it shows the focus border. Each is remembered
  (`settings/open/<name>`), open by default. Rows are 26 tall, 4 apart;
  10 under the last row, with no rules between sections.
  - Goal: Goal, Target, the tolerance field named by its metric, Auto,
    and Auto's note. With Direct LSQ, Goal and Target dim and say "A
    tolerance search needs VarPro LM (Optimizer)" over the label and the
    control alike; with a fixed count Target, the tolerance and Auto say
    "Available only when Goal is set to Tolerance", alike.
  - Curve: Degree, Control points (Start count in a search), Bézier,
    Sections, Continuity (the matrix), Per junction (the chain, VarPro
    LM), Corners and its note.
  - Solver: Optimizer, Knots, Knot spacing, Smoothing (with its Step row
    while swept) and Junctions, or with Direct LSQ Parameterization and
    Junctions.
- **The continuity matrix** (`widgets::continuity_matrix`): G0 to G3 over
  C0 to C3 across the control column, 2 x 26, on a raised track with a
  sliding ink marker 2 in from the track (`widgets::choice_cells`); a
  cell sets the order and the kind. With Direct LSQ the G row dims
  ("Direct LSQ joins sections parametrically"); with one section the
  whole matrix ("One section has no junctions"), taking a rule outline
  without a track. It is one Tab stop: with the keys the track gets an
  ink outline, Left and Right move the order and Up and Down the kind. A
  segmented choice is one stop too, with Left and Right.
- **The junction chain** (`chain.rs`): a line for each section, in its
  side's colour (sky, earth, as the plots), its number in a gap at its
  middle (none has a number where one would leave a piece of its line
  shorter than 6, `CHAIN_LINE_MIN`, as with 4 sections in the narrowest
  column); between them a 26-tall chip a junction with the continuity the
  next fit gives it (a 1.5 ink border where it is set apart from
  Continuity; G0 in pencil, set by the rule, where Corners joins a
  junction on a corner of the data, which its tooltip says), a gap of 4
  each side, its place under it in Micro ("nose", "x 0.400"); a chip
  shows the keys by its border in the edge grey (one set apart keeps its
  ink border and is raised instead). A chip opens a popover, "Junction at the nose",
  with the matrix and "Same as Continuity (G3)"; it stays open, and keeps
  the keys, while a continuity is chosen, and a click outside, Esc or a fit
  starting closes it. Past the width, a last chip "+4 more" lists the rest (only the
  chips that fit are laid out, so thousands of junctions cost no more).
  The Per junction setting holds for each junction a continuity of its
  own or none: one with none follows Continuity, and one set apart stays
  as set while Continuity changes, also where the two are equal, until
  "Same as Continuity". A section count resizes it, under either
  optimizer: a new junction follows Continuity.
- **Sweeps**: the sweep icon in the slot; swept, "[start] to [end]"
  fills the control column. In a tolerance search the count's icon dims
  ("A tolerance search sets the count itself"). Turned off and on again,
  or after a sweep ended, a sweep takes its last end (and step) back
  (`IntSweep::last_end`, `FloatSweep::last_range`, for the session).
- **The Fit area**: 9 above, the plan line (Micro pencil, at most three
  lines, as wide as the controls), 6, Live preview, 4, Fit spline, 8. It
  takes its content's height on the frame the content changes (the frame
  is laid out again), so a plan line grown to two lines never covers Live
  preview for a frame.
  The plan line says what Fit spline will do (a sweep: how many fits or
  tolerance searches, every setting they use, the swept ones as ranges
  and the others as values, "23 fits: control points 8 to 30, degree 5,
  2 sections, G3.", and how many the sweep's rule leaves out; of more than
  10,000 combinations, that it has too many, and Fit spline is not
  available; of settings no fit can have, as C3 with degree 2, why, in the
  words Fit spline refuses them in), or while
  running what the job does ("Tolerance search: fit 4; the last fitted
  2 × 23 control points with a max deviation of 1.20e-05.", "Fitting the
  5th of 23: degree 5, 12 control points. Lowest RMS deviation so far
  6.65e-05.", "Fitting e387, the 3rd of 12 airfoils."). It says a fixed
  count as each section gets it ("13, 25" where the first is at a corner
  of few points), and how each junction is joined, those set in the
  junction chain and those on a corner of the data too ("G2, G0, G2";
  one label where all have it; with the sections swept, Continuity's).
  Curve's closed head names the junctions in the same words.
  Fit spline is a split button: its chevron part, a control's height wide
  at its right, opens a menu of Fit all {n} airfoils and Fit the {k}
  selected airfoils (as the Fit menu's items, each saying why it is not
  available) above it, over the settings (below only where the window
  leaves no room above), so its chevron points up closed and down open;
  the two parts are as wide as the column's controls.
  While a fit runs, Fit spline's place holds the
  busy button (`widgets::busy_button`): Cancel on a raised track with how
  far the job is at its right ("12 evaluations", "searching, fit 4",
  "fit 5 of 23"; a sweep or the fits of several airfoils fill the track with
  ink as their fits end), "Cancelling..." once cancelled; its tooltip
  names what it stops ("Stop fitting the airfoils (Esc)"). Esc cancels
  too. A single fit stops at once; a job of several fits (a sweep, the
  fits of several airfoils, a tolerance search) asks first, "Cancel
  fitting" (section "Dialogs"), and goes on meanwhile.

### The frame (`sheet.rs`, `report.rs`)

From top to bottom: the bar (30, frame, no rule under it); the body on
the grey frame; the status line (26, frame, no rule over it). In the
body, the profile with its trace, the report column and the log are
rounded sheets (12-point corners, `widgets::sheet`) standing on the grey
frame with 8-point gaps (`SHEET_GAP`) between them and at the window's
right edge:

- **The settings column** stands directly on the frame (no card, no
  rules at its head, at its foot or between sections), at the left, 342
  by default and at least (more in a language whose labels need it), up
  to 420 (`SIDEBAR_MAX_WIDTH`), dragged by its right edge
  (`widgets::drag_rule`) and remembered once it was, a double-click
  resets it; Ctrl+B slides it to a 28 rail. Mixing's column is the same
  frame (`App::left_column` in `column.rs`): the width, the head, the
  pinned area (with no rule over it) and the scrolling rows, which Tab
  brings into view and which stay scrolled where they were in each mode.
  Its head row (30) holds the mode's tabs, Fitting and Mixing, with Restore default settings,
  Load settings and the hide chevron at its right; the Fit area (plan line, Live preview, Fit
  spline) is pinned under the scrolling form. The form's scroll bar, here and in Mixing,
  floats in the column's right inset, so the form keeps its width
  whether it scrolls or not and its controls end on the Fit area's
  right edge either way; content scrolled past the head or the pinned
  area fades out over 12 points (`widgets::scroll_in_the_inset`).
- **The sheet** across the top of the rest, a rounded sheet on the
  frame: a title row (30, sheet, no frame fill and no rule under it) with
  the airfoil and the run, and the Export icon (a tray with an arrow out)
  whose menu holds the three exports; the profile; the legend strip (30,
  sheet, no frame fill and no rule over it): the toggles are the legend.
  Each is its 16 x 12 swatch and its name, with 6 at each end when names
  show and 8 when swatches only; on, raised with an ink label and the swatch in colour (under the
  pointer, `selected`, a step further); off, no fill (raised under the
  pointer), a pencil label and the swatch in the edge grey; disabled while no curve is shown or fitting
  (nothing to draw on), the label and the swatch's outline in `disabled`,
  the arrows still live. Hollow marks of a swatch are filled with the
  toggle's own fill. The last whisker of Deviation's swatch is in alert,
  thick with a larger tip, only while the shown run misses its tolerance,
  else in pencil as the others. Curve, Curvature
  comb, Curvature points and Deviation have an arrow a point away that
  opens their popover (Curve: Density; comb: Quantity, Law, Scale, Fixed
  scale, Density; Curvature points: the data's own curvature in the
  trace; Deviation: Scale, Fixed scale; every control as wide). The
  strip stands under the profile, so a popover opens upward, over the
  profile, its left edge on its arrow's (its right edge where the window
  ends first; downward only where the window leaves no room above, as at
  the smallest window with the log dragged tall). A click elsewhere, the
  arrow again or Esc closes it, as every popover; a click in the list of
  its Quantity chooses and leaves it open. The arrow's chevron
  is a drop-down's: closed, it points the way its popover opens; open,
  back toward the arrow. The side is where egui
  places it this frame for the size it had when last shown (a popover
  never shown yet is laid out once, unseen, so the arrow knows). At its
  right end, while View > Trace has a channel on, the chevron that folds
  and unfolds the trace, 8 apart from the toggles as the log's own
  chevron is (its room kept before the names are measured). Under the legend strip, the trace (below). Where
  the names do not all fit, every toggle shows its swatch alone with its
  name in its tooltip: never a mix, never a second row, so the strip
  never scrolls (the names fit from 1366 x 768).
  With nothing loaded the whole sheet is the invitation instead: "Start
  with an airfoil" (Display), the three ways to start with their keys,
  the drop line and up to five recent files with their folders (cut from
  the left at a separator, `widgets::cut_path`), which the
  keys 1 to 5 open (never behind a dialog or an open menu). The report column beside it
  only says what it is for: the invitation is the one action offered.
- **The report column**, a rounded sheet at the profile sheet's right
  where it leaves the profile at least 640 (`PROFILE_MIN_WIDTH`): 280
  wide, 320 in windows of 1440 and more, dragged by the 8-point gap at
  its left (`widgets::drag_rule`) from 240 to 480 and remembered; with
  that gap and the 8-point gap at the window's right edge, it shows from
  a window of 1278 (342 + 640 + 8 + 280 + 8).
  It folds only where the smaller of the user's width and the default
  does not leave the profile 640; a column dragged wide narrows first
  (`App::report_column_width`). View > Report column slides it out past
  the window's right edge and back in. Its tab row (sheet tone, no frame
  fill and no rule under it) has Report and Points, the copy icon and
  the hide chevron. Where it
  does not fit, Report and Points are tabs of the title row (Profile |
  Trace | Report | Points, Trace where the trace does not fit under the
  profile), and the short verdict stands beside the run. The tabs stand
  at the right before the icons (the copy icon of Report and Points keeps
  its place on the others), so no word of the row moves them. The words
  have what is left, all on one line of type: where it is too narrow a
  verdict without a lamp goes first, for one with a lamp the run makes
  room, then the verdict says its shortest form (`Verdict::shortest`:
  "Missed", "Not converged"), and only then is the name cut short. The
  run's words are cut short in the room they have, whole on hover, and
  left out where that is under 32 (`size::LEAST_WORDS`). View > Fit report (Ctrl+R) shows the
  column, or picks the Report tab where it is folded, and brings a sheet
  folded to its title row back, as a click on a tab does, also on the one
  that is on; without a fit the report says how to make one.
- **The Report tab** heads with the run, what it is and its verdict
  (with several rows selected, under the line that names them; see
  comparing runs above). The
  header is not pinned: it is the first part of the content and scrolls
  away with the groups, at every height, so the groups and the
  convergence chart get the whole column. The report of a search's row
  begins with the group Search: its target, start count and result. The
  copy icon copies the tab's title, the lines under it and the facts of
  its groups, open or closed. The report's charts sit in a page
  that scrolls: the wheel scrolls the page, Ctrl+wheel zooms a chart
  (`View::in_page`). Each report chart is as tall as what `show_plot`
  keeps round its plot area (the insets, the band above it, 24 for a key
  and 4 without one, the tick labels and the x title under it) and a plot area that holds its turned
  y title whole and three major ticks 48 apart (`plots::chart_height`):
  about 150 for the convergence chart, 183 for the shape chart, whose
  "Percent of the chord" is the longer. The shape chart's key (a 20-point
  sample of each line, 8 before its name in Base pencil, 16 between
  entries, `size::KEY_SAMPLE`) stands in the band above the plot area,
  ending at its right edge, so it never covers the curves (their maxima
  5-point dots in the line's grey with a sheet halo, `MAXIMUM_DOT`); where one row
  does not fit, the band grows a line for each row more.
- **The log**, a rounded sheet across the full width under the sheet,
  past an 8-point gap (`widgets::drag_rule`): about 48 % of the
  body in whole rows (`LOG_SHARE`), dragged and remembered, a double-click
  resets it; dragged above the sheet's minimum (140) the sheet folds to its
  title row; hidden, it slides past the body's bottom. It is sized in
  whole rows of 22 under its top row (30), its heads (34) and the
  sideways bar (8): `LOG_FIXED`. What it holds is below, under "The log".

Every size is worked out on every frame from the window and the drags,
never from content. The least window is 880 x 420 (`MIN_WINDOW`).

### The status line and the message log (`messages.rs`)

- **The status line** (26, frame) is one line
  that never wraps: a long message ends in an ellipsis and shows whole on
  hover. Three kinds of message (`messages::Kind`): ordinary, in pencil;
  a problem (a tolerance missed, a solver that did not converge), its
  lamp, then ink text; an error, the alert cross, then ink text, and the
  error chime (`App::fail`). The glyph carries the colour; the text stays
  ink, for reading.
- **At its right**: the message log icon (three lines, named
  "Messages"), with the count of errors not yet seen in alert Base Bold
  beside it; the size grip in the corner when the window is not
  maximized (none in the browser); the chevron that shows a hidden log.
- **The drop overlay** (`App::drop_overlay`): while files are dragged
  over the window, a 2-point ink inset frame with 12-point corners round
  the body (pencil while
  a fit runs or when a drop would open nothing) and one Base ink line
  centred on the profile, else on the sheet, on a level-1 box; the empty
  window's invitation says the line itself, in ink in place of its own
  "Or drop .dat files ..." (where that is in view), so no button is
  covered: "Drop to open e387.dat", "Drop
  to open 12 airfoils", "Drop to open the airfoils in uiuc", "Drop to
  open 3 projects", "Drop to open 1 project, not the other files",
  "Cancel the fit first (Esc) to open a file", or the type refused ("Cannot open .txt files. ..."). A
  drop is never ignored silently: refused, the status line says why.
- **Progress has one home, the Fit area.** The status line announces a job
  and says how it ended, in the action's own words: "Fitting e387: 2 × 11
  control points, degree 5, G3 continuity", "Fitted e387: 2 × 11 control
  points, max deviation 8.24e-06, missed 2e-06, in 6 ms" (where a section
  at a corner takes fewer, each section's: "13, 12 control points"),
  "Fitted 23 runs in 3.80 s. Lowest RMS deviation 5.49e-07 at degree 5, 30
  control points, now in the fit settings.", with fits that fell short a
  problem that counts them, as one such fit is ("Fitted 12 airfoils in
  8.20 s, 2 missed the tolerance"), "[3/12] Fitting e387...",
  "Fitted 1,597 airfoils in 4m 12s (3 failed). The message log lists
  them.", "Cancelled after 1m 5s: 40 of 1,600 airfoils fitted",
  "Cancelled e387 after 31 evaluations".
- **The message log**: a level-1 popover over the line's right end, 520
  x 320 (smaller where the window leaves less above the status line):
  "Errors only" and the copy icon in its top row, then the session's last
  200 messages, newest first, each with its time (pencil) and glyph,
  wrapped under itself. The failures of a sweep or of the fits of several
  airfoils land here one line each ("e912 has 3 points, too few for 6
  sections. Lower Sections to 2 or fewer."; `App::log_error`) and the
  job's end counts them once; where the log no longer keeps them all, the
  end says how many it lists ("The message log lists the last 199.").
  The icon counts the errors the log holds that are not seen yet: the
  same error said again is one line and counts once. Opening it marks the
  errors seen. A message's text is selected and copied as the status
  line's is; Up, Down, Page Up, Page Down, Home and End scroll the list
  while it is open, unless a text field has the keys. Esc, a modal
  dialog that opens or a click
  elsewhere closes it, and while a job runs
  Esc is first a text field's that has the keys (it drops what was
  typed), then an open menu's or popover's, which it closes; only the next Esc cancels. Copy
  gives a line per message, its time, kind and text tab separated.
- **What it says**: an action and its result use the same words, the
  verb then its object, no colon after the verb: "Created naca2412: 161
  points in 2 sections of 81", "Opened library.splineairfoil with 3
  airfoils and 120 runs", "Saved C:\data\e387.splineairfoil", "Copied the report",
  and where the clipboard did not take it "Could not copy: ...". What the import of an older project changed lands in the
  message log one line each, and the status line says that they are there,
  or how many of them the log keeps. The library's words for a setting the
  column keeps ("num_sections must be >= 1") are said as the column says
  them ("Sections must be 1 or more"). Nothing is said at the start.
- **Wording**: one-line statuses have no final period; messages of more
  than one sentence end each with one. A name comes first and the error
  after it in lower case where its first word is a plain word
  and without its own final period (`i18n::clause`): "Cannot open library.splineairfoil: the
  file is not a project file".

### Notices and adjustment notes (`report.rs`, `sheet.rs`, `settings.rs`)

- **A notice** says what a run needs from the user and offers what to do
  next, each a fix known to work, as secondary buttons (`report::Notice`,
  `NoticeAction`). It stands in the Report tab under the verdict: a
  3-point alert bar at its left (`NOTICE_BAR`), its text in Reading ink,
  the buttons under it in whole rows. The notices:
  - a missed tolerance, where the verdict's lamp is for it; the
    search's sentence is of the fit it ended on alone (`ended_on`, the
    closest of them all where none reached the tolerance), and
    its other fits have no notice of a tolerance. The lines over it in
    the column say already what was missed and by how much, so there it
    says what they do not, what stopped the search, or has its buttons
    alone. Floating over the profile it says both (`Notice::known`,
    `Notice::alone`): "Search 3 did not reach 2e-06. The closest
    of its fits, 2 × 11 control points, is 8.24e-06 off near x 0.570, lower
    side.", or, where that is why the search did not reach it, "runs
    back on itself by 1.13e-05 near the nose."; [Show the point] picks the worst point (the first of the two
    the curve runs back between) and shows it on the profile, [Use 1e-05
    as the tolerance] sets the next 1-2-5 step the fit already meets
    (never below the data's rounding);
  - a tolerance below the data's rounding: [Use Auto tolerance,
    3.05e-04], with the value Auto sets, only where the shown fit meets
    it: where it does not, the missed tolerance offers one it does;
  - a cancelled fit: [Fit again], which loads its settings (the
    search's, for a fit of a search) and fits them.

  How the shown run lies is no problem, so it is no notice, and it never
  floats over the profile: a line after the notices (a fix of the fit
  comes first), in Reading ink without the alert bar, with one secondary
  button under it. It is there where the fitted curve's chord does not run
  from (0, 0) to (1, 0) by more than the run's largest deviation and the
  data's rounding, whichever is larger, of points at unit chord
  (`ChordFrame::at_unit_chord`, as the axes say x/c): one sentence naming
  the fitted curve first, only the clauses that are off, then the scope,
  "On the fitted curve, the nose is 0.00432 from (0, 0), the chord is
  0.246 degrees off level and 0.000469 too long. Align to curve transforms this
  run only."; [Align to curve], whose
  tooltip says what it does ("Transform this run, its curve and its
  data together, so the fitted curve's nose lies at (0, 0) and its
  trailing edge at (1, 0). Other runs and the airfoil's points stay as
  they are."), shows that run alone on its curve's chord (its nose,
  the curve's point farthest from the midpoint of its ends, on (0, 0),
  that midpoint on (1, 0)), and the status line says what was done
  ("Run 3 aligned to its fitted curve"). Points in
  their own units get none: the numbers would only say the outline is
  not aligned.

  The report of an aligned run says in the same place "Aligned to its
  curve. The airfoil's
  points are unchanged; this run shows them transformed with it." (or "Aligned
  to its data: ..."), with
  [Revert] (secondary, its tooltip "Revert this run to its original
  coordinates") under it.

  A fit that failed has no notice: its verdict says it. A cancelled fit's
  notice adds what its verdict does not say: "Fit again runs these
  settings from the start." The fit a cancelled search shows is the best
  it finished, a finished fit in every way: its verdict is by the
  tolerance, its curve is not dashed and it can be its airfoil's best
  run. It has the same notice, and the "what this run is" line says
  "Tolerance search 1 was cancelled. Of the fits it finished, this one
  comes closest to 2e-06." (or "... has the fewest control points within
  2e-06."). A search cancelled in its first fit has only that one,
  cancelled: "Tolerance search 1 was cancelled on this fit." [Use ... as the tolerance]
  and [Use Auto tolerance] set the shown run's settings (its search's,
  for a fit of a search) with that tolerance, as one undo step, so that
  the next fit is that run again. With the report column folded the
  first notice that offers something floats over the profile, 8 points
  inside its axes at the top left
  (level 1, at most 520 wide with its frame, `NOTICE_MAX_WIDTH`, its text
  cut at three lines and whole on hover; not shown where it would leave
  its text less than `NOTICE_MIN_WIDTH`, nor where it is too tall, whole
  and with its margins, for the upper half of the plot's frame,
  `report::notice_height`, `plots::notice_room`: the airfoil has the other
  half). It never pushes the plot: the
  frame and axes stay, and the profile's automatic range keeps the
  notice's band clear above the airfoil (`View::clear_below`), so it
  covers none of the curve. A view the user zoomed or panned (or Z or Show
  the point) is theirs; its autoscale keeps the band clear. The plot's key
  and the worst point's callout keep off the notice.
- **An adjustment note**: where the rules that keep the curve fittable
  change a field beyond the user's edit, a Micro pencil note under that
  field says so in the words of the edit, until the next edit: "Raised
  to 5 for G3", "Lowered to G2 for degree 2", "Raised the sweep's end to
  8 for G3" (`Settings::settle_noting`). The status line announces it
  too (the field may be scrolled out of view), as an ordinary message
  ("Continuity: lowered to G2 for degree 2"), which the message log
  keeps. Undo
  takes back the edit and its adjustment as one step, and the note with
  them. Bézier's pairing of the degree and the count is what Bézier
  means, not an adjustment: the one that follows the other, set by the
  user, has no note. Bézier switched on has one where it replaces the
  count: "Lowered to 6 for Bézier".

### Menus (`menu.rs`: `Menu`)

Every menu, the bar's, a submenu, a context menu or a drop-down's, is a
`Menu`: its items in order, each with its text, key, check, reason and
action, measured and drawn by `Menu::show`.

- **The window's bar** (30, frame; `app/title_bar.rs`), from the left: the
  menus File, Edit, View, Fit and Runs; Save, Undo and Redo, flat icons
  that do what their items do and are not available with the items'
  reason; the open projects as tabs. At the right, from left to right: a
  gear icon for Preferences ("Preferences... (Ctrl+,)"); a question mark
  in a circle for the Help menu ("Help (Alt+H)"); the GitHub cat's head
  ("SplineAirfoilDesigner on GitHub"), opening the project's page (left out
  where the bar has no room for it); a newer
  release, the
  one button of the bar with a border, as it is the one thing there that
  is news; and the version. A rule stands between the groups at the left.
  **A project's tab**
  (26 tall) is a caption tab: its name ("*" while unsaved) in pencil, the
  one shown in ink over the ink underline, and a cross (12) at its right
  that closes it, on the tab shown and under the pointer; New project's
  plus follows the last. The tabs share the room the bar has, less 48 to
  hold the window by, the longest names cut first. Under 96 each
  (`PROJECT_TAB_MIN`) as many stand there as have room, the one shown
  among them, and a chevron lists them all. An empty window has none. **On Windows it is the title bar
  too**: the app's icon (16) and its name in pencil before the menus (the
  name only where it leaves the tabs their whole width), and in the right corner
  Minimize, Maximize or Restore, and Close, 46 wide and as high as the
  bar, their glyphs in ink, raised under the pointer, `selected` pressed,
  Close as the others: red is for what needs the user. The bar's empty
  places hold the window. macOS, Linux and the browser keep their own
  title bar above it.
- **The menus**: File, Edit, View, Fit, Runs at the left, and Help as a
  question-mark icon at the right (the three every desktop app has
  first, then the app's own), each with an access key (underlined on
  the worded titles; Alt and the key opens it, Alt+H for Help, also in
  place of a menu that is open; the key alone chooses an item of the
  open menu, of its submenu where one is open, and with Alt it is the
  bar's). A menu opened by its key has the
  keys: a field being typed in takes what was typed first, the arrows
  and Enter work the menu, not the table behind it, and closed it gives
  them up to what holds them by default (the log; in Mixing the list of
  the mixes). While a menu or a popover is open, the window's own letters
  (Z, the log's R, P and C) and F8 are not the window's, nor with Alt.
- **A menu** is the level-1 surface (sheet, a rule outline, 10-point
  corners, the level-1 shadow), 4 above and below its items. Items are
  26 tall: a check column of 16 at the left, the text in Base ink, the
  shortcut right-aligned at one shared edge at least 32 from the longest
  text, in Base pencil; a submenu's chevron in the shortcut column. One
  item at a time is raised (in a block 4 in from the sides, `ROW_INSET`,
  with 6-point corners), the one with the keys, which Enter chooses:
  the pointer moved over an available item gives it the keys, and the
  arrows go on from there. An entry whose submenu is open is raised too.
  A pressed item has the selected fill.
  Separators are 1-point rules with 4 above and below.
- **Not available**: the text, shortcut and underline in `disabled`, and
  the reason in the tooltip, which stands beside the menu, level with
  the item, and covers no other item ("Cancel the fit first (Esc)", "Select runs
  in the log first"; in a browser without folder access "Needs Chrome or
  Edge, which can open folders and files directly"). Items that change
  data are not available while a fit runs, Fit spline among them, with
  the same reason. View > Report column is not available where the
  window is too narrow for the column (its check keeps the choice for a
  wider window; the Report tab holds the report). The sizes are
  `theme::size::MENU_*`.
- **An item does what its shortcut does**: Fit > Load settings loads the
  run Enter in the log loads (the one selected;
  `App::settings_to_load`). Ctrl+S and Ctrl+Shift+S save also from a field
  being typed in, which gives up the focus and commits its text first,
  as for Ctrl+Enter, Ctrl+E, Ctrl+O, Ctrl+Shift+O, Ctrl+N and
  Ctrl+Shift+N, for files dropped on the window and for the window's
  close; so does a field that Ctrl+B (the left column's) or
  Ctrl+1 and Ctrl+2 (the mode's) take off the screen, while one that
  stays keeps the focus. A button or an icon clicked beside a field (Fit
  spline, Restore default settings, Load settings, Equal weights, a mix
  row's lock, Add to project, Update mix) acts once the
  field has committed its text, so the field writes nothing back over
  what the button set, and what it stores has the text; a screen
  reader's click does as the mouse's. Enter or
  Ctrl+Enter on a text a number field cannot read does nothing but keep
  it there (Field, below): no default button, no fit; and while a field
  holds such a text, the fits do nothing (a field of the window's
  panels): Fit spline clicked, Fit all and Fit the selected airfoils
  chosen from the Fit menu or Fit spline's chevron, and a notice's Fit
  again, which loads no settings then; nor do, for a weight field of
  the mix column, Add to project, Update mix and the
  File menu's saves and exports; nor does a dialog's default button
  clicked (a field of the dialog).
  Each command of the File and Edit menus (their submenus aside),
  Preferences and the Fit menu's Fit spline is one entry (`app::Command`),
  its item's text,
  key, reason and action written once: the menu draws the item from it,
  and the key does what the item does or, where the item is not
  available, changes nothing and says its reason on the status line ("No
  project yet: open an airfoil first (Ctrl+O)" for Ctrl+S without a
  project; "Cancel the fit first (Esc)" for Ctrl+E while a fit runs, as
  the fit kept is the one before, no longer the one on screen). Undo and
  Redo first settle, as reaching their item would, what is pending in
  Mixing (a handle of the chart held lets go, a name typed is taken); but
  with a number typed and not entered, Ctrl+Z takes back that number
  alone. A control that is a
  command's (the Airfoil block's Open, the settings column's Fit spline,
  the sheet's Export and its menu) is not available where the item is
  not, its reason in the tooltip; while a fit runs, Cancel stands in Fit
  spline's place. The browser's menus and its empty window name the
  shortcuts the page receives (Ctrl+Shift+S; Ctrl+F and Ctrl+R, which `web/fs.js` keeps from
  the browser, as it keeps F1 and F6), not those the browser keeps
  (Ctrl+N, Ctrl+Shift+N, Ctrl+W, Ctrl+Tab, Ctrl+1, Ctrl+2, Alt+F4). The Mac app names the Command key ("Cmd",
  German "Befehl") in every text where the others name Ctrl
  (`i18n::files`).
- **Access keys**: one key per item of a menu, a letter (a key the
  keyboard has: German's Öffnen... takes f, not Ö, and Über b).
- **Contents**: File: opening, then starting anew, the project, and
  what is written out of it: Open... (Ctrl+O; any file the app opens,
  an airfoil or a project, as the side bar's Open), Open folder of
  airfoils..., Open recent; New NACA airfoil... (Ctrl+N), New project
  (Ctrl+Shift+N), Close project (Ctrl+W); Save project (Ctrl+S), Save project as...
  (Ctrl+Shift+S); Export CAD (STEP, IGES, DXF)... (Ctrl+E),
  Save spline (.spline.dat)..., Save fitted airfoil (.dat)... (in this order in the sheet's Export menu too), Save splines of
  the selected runs... (not available with "No runs yet: fit an airfoil
  first", "Select runs in the log first" or "The selected airfoils have no
  run yet", or in a browser without folder access; available while a fit
  runs, as it writes the runs the project holds); Exit. Ctrl+Shift+O, a project only, has no item of its own (the
  Keyboard shortcuts window lists it); Edit:
  Undo and Redo naming their step ("Undo control points 25 to 30", of a
  setting that is on or off its name alone, "Undo Bézier"),
  Restore deleted runs with what it brings back ("Restore 3 deleted
  runs"), Copy selected runs (Ctrl+C), Delete selected... (Delete),
  Paste airfoil (Ctrl+V), Remove airfoil from project, and Align (a
  submenu); View: Fitting (Ctrl+1) and Mixing
  (Ctrl+2), the one shown checked, Fit report (Ctrl+R), Sidebar (Ctrl+B),
  Run log (in Mixing Mixes; Ctrl+Shift+E), Trace (Deviation, Curvature),
  Report column; Fit: Fit spline
  (Ctrl+Enter), Fit all {n} airfoils and Fit the {k} selected airfoils
  (not available with "No project yet: open an airfoil first (Ctrl+O)",
  "The project holds one airfoil", "Select runs or airfoils in the log
  first", while a fit runs, or, as Fit spline, in Mixing: "Only available
  in Fitting"), Cancel (Esc), Load settings (Enter),
  Restore default settings (not available with "These fields hold the
  default settings", or while a fit runs), Live preview
  (Minimal, Moderate, Detailed); Runs: Filter runs (Ctrl+F), Clear all
  filters, Invert filter, Next and Previous run that needs attention
  (F8, Shift+F8; disabled with "No run needs attention", or "The filters
  hide 2 runs that need attention"), Mix selected airfoils (in Mixing New mix and Duplicate mix, the one mix
  selected in the list, in their place), Rows, Columns
  and Chart (R, P, C; P pivots between Rows and Columns), Expand all
  airfoils and Expand all searches (Collapse all ... while one is open), Only
  differences (the Columns view's), Shown columns (the column heads' menu
  has it too); what acts on the table shows it where it is hidden; Help
  (the bar's question-mark icon): Keyboard
  shortcuts (F1), Check for updates, Check when the app starts (the
  desktop), About

### The log (`log.rs`, `profiles.rs`)

What the rows are made from (the filter, the
sort, the counts, the lamps, the columns' widths and the ruler's ticks)
is worked out when they change (`App::table`, kept as `log::Table`), not
on every frame: a library has 12,407 runs. Each row's cells are written
once for what the row is made of (`log::RowCells`: the run and its
airfoil, a search with its fit, an airfoil with its best run, held
weakly, so a run put anew in its place is another) and measured once
(`grid::CellMeasures`), so a filter typed, a sort, Only differences, a
hidden column or a run added writes and measures no other row again;
the ruler's ticks are worked out when the rows, the selection or the
track's height change. The chart's tooltips are written when hovered
(`plots::Labels`), its profiles drawn then. A batch's finished fit costs
the window one frame of about 20 ms with the library open, where it
cost 0.3 to 0.7 s (`perf_tests`, the frame times of the real window).

- **Top row** (30, sheet): "Run log" in Base Bold, the project's name and
  what it holds in its tooltip; the tokens, then the filter field, then the
  "not" icon (`Glyph::InvertFilter`, `widgets::named_icon_toggle`, named
  "Invert": raised while on, and a "Not" token leads the row); the count
  in pencil, in Rows and Columns "37 of 12,400 airfoils, 12,407 runs", in
  the Chart "37 of 12,407 runs" (the "of" part while a filter is set),
  ", 12 need attention" in alert (the rows F8 stops at, those inside
  closed rows too, their kinds in the tooltip: "12 need attention: 9
  missed their tolerance, 3 did not converge. F8 goes to the next."; the
  clause is a button, a hand under the pointer, that goes to the next as
  F8 does), ", 3 selected" from two, the whole count saying in its tooltip
  what each part counts; [Rows | Columns | Chart], kept, each segment its
  label with 8 each side (`widgets::segmented_by_labels`); the flat icons
  Align, Load settings, Delete and Copy; and, 8 apart at the right end, the
  chevron that hides the log ("Hide the run log
  (Ctrl+Shift+E)"). Tooltips say what the icon does with its key, the detail
  after it ("Delete selected (Delete). Edit > Restore undoes this."). The filter
  keeps `FILTER_MIN` (240): as the row narrows the name goes first,
  then the view becomes a dropdown, then the count drops its parts, then
  it goes, and the view has its segments back where they fit, else stays a
  dropdown; only then do the first tokens fold into one "3 more" token
  (listing them on hover: a label, not a button). View > Run log, Ctrl+Shift+E and the
  status line's chevron hide and show it too.
- **Tokens** (`widgets::token`): 26 tall on `raised`, their text and an ×
  (named "Remove ..."). Not first, then the warnings filter ("Warnings:
  Tolerance missed"), then each column filter in the
  columns' order, then each bare comparison: a comparison in the field
  compares the RMS deviation, and Enter makes it a token that says so
  ("RMS deviation > 1e-05", its number with as many digits as say it
  exactly). A column token says the condition that set it ("Max
  deviation > 2e-06") while the filter is what it set: then the filter
  is the condition (`Filters::said`), applied to every run, those another
  filter hid when it was set and those added since. Else the token says
  the values it keeps (two at most, "Optimizer: VarPro LM") or leaves out
  ("Knots: not Free"), else "Degree: 3 of 5 values". A click opens the
  column's popup (a comparison token goes back into the field); with the
  keys, Backspace or Delete removes it.
- **Keys.** The log holds the keys by default (`log::table_focus`, not
  typing): after a click in it, at the start, after the filter's Enter
  or Esc, and after Esc anywhere a field gives them up; a click elsewhere
  leaves them there (a word selected in the report is what Ctrl+C copies)
  until Esc, and a click in a menu, a drop-down or a modal dialog leaves
  them where they were. R and C choose Rows and Chart, and P pivots the table, Rows
  to Columns and Columns back to Rows (from the Chart, Columns); Ctrl+F
  or / reach the filter
  (in the browser too: `web/fs.js` keeps Ctrl+F from its Find bar), where
  Enter keeps it and returns (the Enter is the field's alone), Esc
  empties the field and then returns, and Backspace pressed at its start
  takes the last token back (held on from the text it takes none). The
  keys start from the focus row (below). Shift selects from the row
  clicked last; where that is not listed, with the keys from the focus
  row, and a Shift-click selects its row alone, from which the next one
  selects. Arrows, Page Up and Down, Ctrl+Home and Ctrl+End,
  Shift and Ctrl, Ctrl+Space, Right and Left on folders (searches and
  airfoils; Down and Up in the Columns view; with Ctrl all of them),
  Delete and
  Ctrl+C as before, none of them while a menu is open (a row's menu
  holds the keys, its arrows moving among its items); Enter loads the selected run's settings, or says
  on the status line why it cannot;
  Ctrl+A selects every row. With the log hidden (Ctrl+Shift+E) its keys
  still do what the menu items that name them do (`App::hidden_table_keys`,
  the list of the mixes' too): R, P, C, Ctrl+F and / show it and act
  there, Delete and Ctrl+C are Edit's Delete and Copy, of the selected
  runs, and where the item is not available say its reason ("Select runs
  in the log first" with none selected, "No runs yet: fit an airfoil
  first" where there are none); Ctrl+C only while the log holds
  the keys (any click on the window while it is hidden is elsewhere, until
  Esc); Ctrl+A
  waits for the log. F8 and Shift+F8, from anywhere but a field,
  select and show the next or previous row with an alert lamp, wrapping,
  in the order of the rows with the fits of closed searches in their
  place (such a fit's search opens to show it); the status line says, as
  a problem with its lamp, what it needs and where it stands ("Run 23
  missed its tolerance: 1 of 2 that need attention"), or "No other runs need
  attention" ("No run needs attention" with none at all); where the filters
  hide some that do, in place of both "The filters hide 2 runs that need
  attention". A row revealed
  within a page of the view scrolls just into it with a row's margin;
  farther (F8, a chart click) it comes a third of the way down.
- **Heads** (34, sheet, over a 1-point rule): Base ink, on one line each where the table has the
  room for all its columns so, else on up to two lines broken where the head
  is narrowest, left over text and right over numbers (a property of the
  column, `Spec::numbers`, whatever is listed), ending where the
  numbers end (`NUMBER_RIGHT`, 22 in from the column's edge: left of the
  funnel's box, which never covers a head); two lines stand in the
  middle, one where the second would. A 1-point rule 16 tall
  (`HEAD_DIVIDER`) between heads; the sorted column's 7-point triangle
  after its name (over numbers, before it, on the last line); the funnel
  (`Glyph::Filter`) in an 18 box at the right under the pointer (the box
  `selected` under it), filled (`Glyph::FilterFilled`) and always shown
  while the column is filtered. Hover fills `hover` (pressed `selected`)
  in a rounded block (6-point corners, 2 in from the cell's edges; 4 in
  at the left for the Columns view's row names). With the keys a head
  has the focus border round that block, Enter or
  Space sorts and Alt+Down opens its popup. A drag reorders: dropped on
  another head, to either side, it takes that one's place (Run and Airfoil
  stay pinned), and Esc ends the drag with the order as it was; a click on
  the funnel, or on the filter's token, closes the popup it opened; a
  head's menu, a menu as the others (above), has Plot as x
  axis and Plot as y axis (which show the Chart), Filter this column, Clear all filters (not
  available with "No filter is set"; Invert filter alone is one), Hide
  this column (never Run), Shown
  columns (the menu of Runs > Shown columns: each column checked while it
  shows, the menu staying open as columns are chosen, so several are
  shown or hidden in turn, the list scrolled where the window is too low, over Reset column
  order) and Reset column order. Order and hidden columns are kept
  by name ("explorer/columns", "explorer/hidden").
- **Columns**: results first by default (`runs_table::DEFAULT_ORDER`: Run,
  Airfoil, Max deviation, RMS deviation, Tolerance, Control points,
  Alignment, ..., Date; Control points reads as the count where the sections have it
  alike, "12" beside Sections, else each section's, "13, 12", and sorts by
  the total of the sections); a saved order wins, a column it lacks
  following the one before it in the first order. The gutter (18), Run and
  Airfoil are pinned. The gutter's head (`lamps_head`) has no name: it
  always shows a funnel (`Glyph::Filter`) in pencil, in ink while pointed
  at, open or filtered (then `Glyph::FilterFilled`), tooltip "Filter by
  warning"; sorted by the lamps, the sort triangle stands under it, and a
  click opens the column popup for Warnings (the list of mixes has no
  lamps and no such head). Initial sort is Airfoil ascending. A column is
  as wide as its widest cell or its head
  with the triangle and funnel's room; the Airfoil column gives way to
  the widest head of the columns that scroll (`Grid::lay`), so that
  each can be scrolled into view, a longer name cut with an ellipsis and
  whole on hover; numbers stand right, 22 in, under
  the end of their head. A cell that does not apply is a pencil en dash,
  "Not used by this run" on hover. The report's measures follow Time:
  Worst point ("0.570, upper", x/c along the chord, sorted by it),
  Runs back (0 where the curve runs forward), Curvature extrema, Inflections, Max curvature, Roughness, the largest
  Junction gap, Junction angle, Junction Δκ and Junction Δ dκ/ds, and
  Junction caution ("yes" where the report's junction block cautions), all
  read from what the run stores, every length in chords of the airfoil.
  Alignment, after Control points by default, says Original, Data or Curve, on
  the airfoils' rows too.
  A measure of an older project not measured yet is a blank cell (no
  dash: it will have a value), sorted last; the background
  measuring fills it in without a word, as the cells are remade. Widths
  are measured once per shape of text (digits as 0, B612's being tabular
  and not kerned).
- **The row menu** (a right-click on a row, in Rows and in Columns): Load
  settings (Enter), "Compare with run 9410" (a row outside the selection
  whose run is of the shown airfoil and not shown: Ctrl-click's adding),
  Align (a submenu: Original, Align to data, Align to curve, the one the
  rows have checked; the selection when the row is in it, else that row),
  Copy (Ctrl+C: likewise), a
  rule, Delete... (Delete: the row selected first when it is not). A
  right-click leaves the selection as it is, so "Compare with" can add to
  it.
- **Align** (`Glyph::Align`, an airfoil over a level line) in the log's
  top row opens a popover (`size::ALIGN_POPOVER`, 264 or three times its
  widest cell): the caption "Align to", then the three-way segmented
  choice Original, Data, Curve twice, under "All 12,407 airfoils" and
  under "Selected: 3 airfoils" (not available without a selection), and
  a muted line that the points stay as read. Each choice shows what all
  of its rows have, no cell chosen where they differ. The popover stays
  open until a click elsewhere or Esc. Edit > Align has the same in one
  submenu: the three choices under "All 12,407 airfoils" and, after a
  rule, under "Selected: 3 airfoils", the headings in pencil
  (`Menu::heading`), `disabled` with its choices where nothing is
  selected, the choice all of a group have checked.
- **Rows** (22): banded in threes (`band` under rows 4 to 6, 10 to 12,
  ...), no rules; selected wins over hover, which wins over the band.
  Row fills (bands of three, hover, selection) are blocks 4 in from the
  sides (`ROW_INSET`) with 6-point corners (`CONTROL_RADIUS`),
  neighbouring rows of one colour drawn as one block
  (`widgets::row_blocks`, `row_ground`).
  While a row's menu is open that row has the hover fill, not the one
  under the pointer. The
  gutter has the shown run's 2-point ink bar at the left edge of its
  row's ground (`SHOWN_BAR`, short of the corners) and, 2 after it, a
  10-point lamp (`runs::Attention`): a filled
  triangle for a tolerance missed (a run's own, or a search's), a hollow
  one for not converged, a cross for failed, all in alert; a hollow
  pencil square for cancelled. The shown run's bar and, when it alone is
  selected, its selection ground slide from the run shown before
  (`grid::Mark`); a new run's row unfolds as it arrives. A fit of a search is not judged by the
  search's tolerance. The report's verdict takes its lamp from here
  (`App::attention`): the search's where it reports a search's row, else
  the run's; reported as itself, the fit a search ended on without
  reaching its tolerance has the search's filled triangle, too. Its words
  say more than the lamp: an earlier fit of a search is compared with the
  search's tolerance without one, and a fit within its tolerance, or over
  it, that did not converge says both ("Within 2e-06, not converged"). A
  fit without a finite deviation is failed. The shown run's number is bold; a closed search
  whose fit is shown stands for it. While the log has the keys the focus
  row (in Columns, the focus column: the current one, the row clicked or
  moved to last, or where that is not listed the shown run's) has the
  focus border: a 1-point
  outline inside its ground (6-point corners), in the edge grey, in ink where it is selected. Search rows read "Search 3"
  after a 12 chevron (`ROW_CHEVRON`); their runs stand 12 in
  (`SEARCH_INDENT`). An airfoil is a folder too, always (the project
  holds airfoil > runs and searches, search > fits, and these are its
  only containers; no setting turns it off): a row an airfoil, in the
  Rows and the Columns views (the Chart shows runs), a chevron, then
  "4 runs", "1 run" or "not fitted" in pencil (sorted as the count), its
  outline and name, and its best run's Max deviation and Control points
  (the smallest max deviation, the latest of ties); every other cell
  blank and the lamp its best run's. Under a filter it sums up, and
  stands for, the runs that pass alone (of a search whose own row passes,
  the fit it ended on too): "2 of 6 runs", sorted as the 2, with the best
  of those, their lamp, and that run where the row is clicked, its
  settings loaded or its spline saved (`App::summed_up`). Open (the chevron, Right and Left),
  its runs and searches stand 12 in and a search's fits 12 more.
  All at once: the Run head has a chevron of its own, over the rows'
  (its name stands over theirs), that opens every airfoil of the project,
  or closes them where one is open ("Expand all airfoils", "Collapse all
  airfoils"; in the Columns view at the end of the corner). Ctrl with a
  row's chevron, or with Right and Left, does so for every row of its
  kind, airfoils or searches (Ctrl+Left on a run: those of the folder it
  is in; with no search open, the airfoils); Runs > Expand all airfoils and
  Expand all searches too, which read Collapse all ... while one is open. A
  right-click on any of these chevrons has both ways in a menu: Expand
  all airfoils, Collapse all airfoils and, where the project has searches,
  a rule, Expand all searches, Collapse all searches
  (`App::folders_menu`).
  Searches opened, the airfoils that hold them open with them
  (`App::fold_all`). The row it is done on keeps its place on the screen,
  from the head or the menu the first row in view (`App::kept_offset`).
  Open or closed: a project opened from a file starts with its folders
  closed, but those that hold the run its opening shows open
  (`App::open_to`); an airfoil added in the session (opened, pasted,
  created) opens, so its first fit shows; a fit of the airfoil on screen
  opens its airfoil (a search's row stays closed, standing for its fit);
  a run shown from the chart or by F8 opens the folders that hold it.
  Selecting a closed folder's row does not open it. A filter shows an airfoil when
  one of its runs passes, one not fitted when its name and alignment do ("No airfoil
  matches these filters."); the count reads "37 of 12,400 airfoils,
  12,407 runs, 12 need attention". Selecting an airfoil's row shows its best run,
  or the airfoil not fitted. Runs never take their airfoil along: an
  airfoil stays, with its points, when its last run goes, and goes only
  where the user asks to remove it. Delete on airfoils' rows asks one
  question for all of them, saying what each answer keeps ("Delete runs
  or remove airfoil": "Delete the 2 runs of naca0012 and keep the airfoil, or
  remove naca0012 from the project with its runs? 1 other run goes
  either way."; under a filter that hides runs of it the runs that pass
  are deleted, "Delete the 2 runs of naca0012 that pass the filters and
  keep the airfoil, or remove naca0012 from the project with all its
  runs?"): Delete 3 runs, the default, keeps the airfoils; Remove
  naca0012 (the name by `dialogs::Reply::naming`; "Remove 2 airfoils"
  for several) removes them with their runs; Cancel. Airfoils without
  runs, nothing else selected, have no runs to delete: the question is
  only "Remove naca4415 from the project?" (`explorer::Removal`), with
  Cancel the default: Delete then Enter never removes an airfoil, also
  not one the last deletion emptied of runs and left selected. Edit >
  Remove airfoil from project asks the same with Remove first, the
  default, as it names it ("Remove naca0012", "Delete 2 runs", Cancel:
  the sentence says what goes with it, so the question keeps its 380). A Shift range covers what lies between its ends: an
  open folder's row there is passed over (its rows listed below it are
  what the range takes), a closed one's taken; an end is always taken.
  An airfoil not
  fitted is filtered by its name and alignment (`Matcher::shows_not_fitted`:
  the words of the text and the filters of the Airfoil and the Alignment
  column, whose lists hold its values; a filter on a column it has no value
  in leaves it shown). Its row's Load
  settings is not offered. The Chart, which shows runs, turns an
  airfoil's row in the selection into its best run's. The open airfoils
  and searches are the project's: another
  project starts with them closed. Copying says the rows copied ("Copied
  2 airfoils", `rows_words`); while a fit runs a click on an airfoil's
  row says "Cancel the fit first (Esc) to show another airfoil". The shown
  run's bar stands on the nearest row listed that holds it, not bold. Runs appended below the rows in view
  (a batch's the user scrolled away from, or a single
  fit's; in the Columns view, to the right of the columns in view) bring
  up the log's round button (see Following a batch; no ribbon across the
  rows' foot since 2026-12-10, the owner's request: one control), its
  arrow down (right), its tooltip and its name for a screen reader
  counting them, "248 new runs below. Ctrl+End shows them" ("... to the
  right ..." in the Columns view); a run inside a closed row (a search's,
  an airfoil's) is counted at that row, "12 new runs below, in 3
  airfoils" (`log::new_runs_text`). Outside a batch the view keeps its
  place, its rows where they are on the screen, a row (column) scrolled into view leaves the count,
  and a click on the button or Ctrl+End shows them.
- **Profiles** (`profiles.rs`): each airfoil's outline in a 64 x 18 box
  before its name, 1.5 times as tall as true, at its own scale: the
  largest at which it fits the box less `PROFILE_INSET` (half its line
  and half a pixel) all round, from the box's left, its height centred.
  So no outline is ever cut, however thick, cambered or spiked: a broken
  file shows as a shape squeezed small or a spike, not as a cut line.
  1-point pencil (ink in the shown row, the
  row whose number is bold: a closed search standing for its shown fit
  too, not an airfoil's row that only carries the bar);
  simplified once and kept by airfoil. Its tooltip says how it is scaled
  (`log-profiles-tip`). Also over the name in the Columns view (a 40 row),
  where the outline itself, not its box, is centred over the name,
  in the Airfoil column's popup and in the chart's tooltip (drawn when
  first hovered). Preferences >
  Runs > Profiles turns them off ("explorer/profiles").
- **The overview ruler** (`widgets::overview_ruler`, as wide as every scroll bar) is the
  rows' vertical scroll bar: a 2-tall alert tick a row that needs
  attention (each row F8 stops at, a closed row once for those inside it
  that do: an airfoil's whose best run is fine but another missed), pencil ticks across the right half for the selected rows, a
  3-tall ink tick for the shown run, the thumb over them.
  The ticks are worked out into whole points of the track, those of a
  kind that touch merged into one (`widgets::ruler_marks`), so a cluster
  reads as a band and a ruler draws a few hundred at most. A click on a
  tick brings its row (of a merged tick, the row at the click) to the
  middle; elsewhere it pages.
- **The Columns view**: a run a column (its widest cell, 12 apart,
  `size::RUN_COLUMN_GAP`), a row a column of the log, the rows' names
  as heads. It was named Pivot until 2026-12-09; its key P pivots the
  table, to Columns and back to Rows, and a choice kept under the old name ("explorer/pivot") is read until the
  next choice replaces it with "explorer/columns_view". The view's
  name is Columns as a whole; a column of the table is a column, and the
  menu that shows and hides them is Shown columns, so the Runs menu has
  no two entries of one name. Rows that agree in every run
  shown are pencil, rows that differ ink. A closed airfoil is compared by
  what its row says, an open one not, as its runs are listed; a blank
  cell differs from nothing. Only differences, in the
  corner, hides the first (kept) where at least two runs or closed
  airfoils are listed: one differs from nothing and keeps every row.
  Where it hides every row, "These runs do not differ in the columns
  shown." stands in their place, in pencil.
  The run numbers stand in the head row and have no name among the heads,
  nor do the lamps: a right-click on the corner opens their menu, "Sort by
  run" and "Filter by warning" (in the list of the mixes, which has no
  lamps, "Sort by number" alone) over the items of a head's.
  The shown run's column has the ink bar
  along the top of its ground (short of the corners, sliding with its
  selection ground when selected alone, `grid::Mark`) and its number in
  bold; run columns' fills (selection, hover) are blocks 4 in from the
  top and bottom with 6-point corners, neighbouring columns of one
  colour drawn as one block, and row bands across names and runs are
  4-in rounded blocks; a lamp sits in the run's head just before its number
  (or a folder's chevron), 6 from it as in the gutter.
  Folders are columns: an airfoil's ("2 runs" in pencil) and a search's
  have the 12 chevron before their name in the head ("Show the runs of
  this airfoil (Down)"; Down and Up open and close, as Right and Left do
  in Rows, the runs going across here), their runs and searches as
  columns after them while open; a closed folder whose run is shown
  wears the bar, not bold.
- **Chart**: "Plot [y] against [x]" in pencil around two searchable,
  grouped dropdowns (`widgets::searchable_combo`: Results, Fairness,
  Junctions, Curve, Method, Identity, and Sorted for x). Up to 500 runs,
  6-point ink dots with a 1.5 sheet halo; past that, 3-point `dense_dot`
  dots. A cancelled run (its value is only that of the step it had
  reached) is a hollow 6-point pencil ring at either size, in no line,
  its tooltip "Run 12, cancelled: ...", in the sweep's chart too. There,
  within a tolerance, a point is a search, and a cancelled search is drawn
  so, its tooltip "Run 12 of a cancelled search: ...".
  Exceptions (the alert lamps) in alert on top; selected runs a
  9-point pencil ring, the shown run an 11-point ink ring (the run shown
  now, however it came to be), the point under the pointer a 9-point ink
  ring with its tooltip. Lines (1.5 pencil) join only the runs that differ
  in the setting along x alone (a sweep's series, of one airfoil; a
  setting that does not apply to a run is alike with any value of it) or
  the fits of one search; along a result nothing is joined, and Sorted is one line (a
  distribution). Where all plotted runs have one tolerance and y is the
  deviation it is for, the tolerance is a phantom pencil line across the
  plot area, which an automatic range keeps in view. Empty: "Each run is
  a point here. Fit the airfoil to plot the first."; without a project,
  the no-project sentence of the other views. Shift-drag draws a box (a 1-point pencil dashed border, 4 on 3,
  over `box_fill`) in place of panning; on release it selects the runs
  inside it (a closed search's fits by its row), Ctrl+Shift adding to the
  selection, and the status line says "Selected 14 runs" ("Selected 2 runs
  and 1 search"); a box with no run inside leaves the selection as it was
  ("No run is inside the box: the selection stays"). In Rows and Columns
  the runs selected in the Chart are listed, their folders opened. The box belongs to
  the drag that drew it: a release the chart did not see drops it, and the
  view does not pan under it. The sweep's own chart has no box, and a
  click on a point picks nothing there.
- **The sweep in the chart**: while a sweep is switched on (an airfoil
  open, no other fit running, at most 10,000 combinations) and while it runs, the chart follows it on
  its own axes: RMS deviation, on a log axis, against the swept setting
  with the most values, every run of the project with the sweep's other
  settings a point with a run's tooltip. A line (1.5 pencil) joins the
  points along x, of a sweep over several settings one for each value of
  the others. The sentence names those axes with both dropdowns
  disabled and adds ": the sweep"; their tooltip says "The chart follows
  the sweep and returns to your columns when it ends", and it does when
  the sweep is switched off (a finished sweep switches itself off). Its
  plan runs along the bottom: a thin dashed pencil baseline 12 above the
  plot area's bottom, a 6-point hollow pencil ring on it at each value
  along x the sweep fits, and a 5-point pencil cross (1 point) at each
  value it only leaves out (too few control points for the degree and
  junctions, or too low a degree for the continuity; a value with a fit
  keeps its ring). An automatic range keeps the points clear of the
  baseline, and before the first run the y axis has no values. A ring
  fills (a pencil dot) when every fit at its value has been made, one
  that failed too; each cross stands on a sheet square so the baseline's
  dashes do not run through it; the best fit so far is ringed in ink
  (11, 1.5) and labelled "lowest RMS deviation" in Micro ink on a sheet
  halo, 8 to its right (to its left at the frame's edge). Each mark has a
  tooltip: "Degree 5: 3 fits to come", "Degree 5: 3 fits made" (tolerance
  searches in a sweep of those), or "Degree 8: left out, too few control
  points" (or "too low a degree for the continuity"); where a run's point is
  under the pointer too, the tooltip is the run's.
  A sweep stopped before its end keeps its chart, rings filled as far as
  it got, until a setting changes; a ring empties where one of its runs is
  deleted, and the best is that of the runs left.
- **The column popup**: 300 wide, level 1, under its head. The column's
  name in Base Bold with Sort ascending, Sort descending and, at the top
  right, Clear filter (`Glyph::ClearFilter`, dimmed while unfiltered);
  Condition, with the keys as it opens (asked again after the popup's
  sizing frame), with "for example >1e-5, <=12, =5 or !=3" in Micro
  pencil under it; Keep matching (Enter) and Add matching (Shift+Enter);
  "All values" (tristate) with its count; then the values in rows of 22,
  ten before it scrolls, each with how many rows hold it, "Not used"
  among them ("No warning" for Warnings, where each occurring warning draws
  its lamp beside the count), profiles in the Airfoil column's; a value too long for the
  room before these is cut with an ellipsis and whole on hover. While a condition is typed
  the values it rules out show unchecked, in pencil; the table is filtered
  once it is kept. A click outside, a sort button and Enter on another
  control of the popup close it and keep the condition typed, as Keep
  matching does; the rows stay in their places until the mouse button is
  up, so that the click ends on the run or the head it began on. Esc
  closes it and drops what was typed, as in a field; Clear filter drops
  it too. A condition kept on a column that has one
  already joins it: both must hold, and the token says both ("Max
  deviation < 1e-04 > 1e-06").
- **Empty**: without a project "Every fit is kept here as a run, to
  compare, reload and save as a project."; with an airfoil and no runs the
  heads, then "Fit naca2412 (Ctrl+Enter) and its run appears here.",
  while that fit runs "The run of naca2412 appears here when it is done.";
  where the filters hide every run "No run matches these filters." and
  Clear all filters.
- **While fitting** the log stays usable, but picking a run says "Cancel
  the fit first (Esc) to show another run" rather than showing it, and
  loading one's settings "Cancel the fit first (Esc)".
- **Following a batch** (`log::Follow`): while a sweep or Fit all adds
  runs one after another, the log follows them as a chat follows an
  answer being written. Each new run's row (the nearest row listed that
  holds it: its closed search's, its airfoil's) is brought into view as it
  is added, by as little a scroll as does it, with a row's margin: at the
  end where new runs are listed last, wherever the sort puts it otherwise
  (at the top, newest first). In the Columns view the new runs are new
  columns, followed sideways. A scroll of the user's (the wheel, the
  ruler or scroll bar, the keys, a row revealed) that leaves the newest
  run's row out of view stops following: the view stays where they put
  it, its rows in place on the screen (`App::kept_offset`), however many
  the batch adds, takes away or moves before them (an airfoil sorted by
  its run count passes behind those with fewer runs): of the rows in view
  as many as can stay do, the first at its place; a row that moves away
  itself leaves, and does not take the view along. At the very start of
  the rows there is nothing to scroll back to: what moves away there
  brings the next up. The round button (`widgets::round_icon_button`, 26,
  on the frame in a rule border) shows right of the cells, over none: while
  it does, the rows (the Columns view's columns) leave a strip 34 wide free
  for it, before the ruler (`Grid::strip`). It stands there at the table's
  foot, 12 up from it (in the Columns view in the middle; in a box too short
  for that inset, as near its foot as the box leaves room, and none in one
  shorter than the button). It is the log's one control for runs out of
  view (`log::new_runs_button`): it shows while new runs are past the
  view's end (as above) or a batch's newest run is out of view, and its
  arrow points the way to them: to the newest run where that is away
  (`Glyph::ArrowDown`, up where the sort puts it above, left and right in
  the Columns view), else down (right). Its tooltip, and its name for a
  screen reader, counts the new runs where there are any
  (`log::new_runs_text`), else says "Show the newest run and follow the
  runs as they are added"; a click, or Enter or Space with the keys
  (Shift+Tab from the rows reaches it), brings the newest run into view
  and follows again where it is away, else scrolls to the end (as
  Ctrl+End), clears the count and gives the keys back to the log. Where
  the newest run is away the other way (up, or left), the button is for
  it alone: the follow tip, and the new runs below stay counted, the
  button showing them once the newest is in view. A batch's runs that
  come while the log follows them are not counted: each is brought into
  view as it comes, and the button never flashes up for the frame before
  the view reaches it. A scroll that brings the newest run's
  row back into view (to the end) follows again too. The batch over, its
  last run in view, new runs leave the view where it is. The chart
  follows by its range, which takes in each new point (during a batch it
  is plotted run by run while it is the log's view): zoomed or panned by
  the user it stays so while the batch adds points on the same axes, and
  its autoscale button (or a double-click) shows every point again and
  follows them. The same holds while a tolerance search adds its refits. A
  tolerance search on its own adds its fits to the log at its end, at
  once, as one closed row: it is no batch.

### The Mixing view (`mixing.rs`, `mix_sheet.rs`, `mix_rows.rs`, `mix_list.rs`)

The window's second mode (View > Mixing, Ctrl+2; the tabs in the left
column's head row: caption tabs as the sheet's, the chosen one ink and
underlined, the other the caption grey). Kept as `panels/mode`.

The Mixing view takes the Fitting view's frame, so the two read as one
tool and spend no new tokens: the radar chart is its one bold element.

- **The mix column** in the settings column's place, its width and its
  hide chevron: the head row (30) with the tabs, a state line under them
  in pencil ("3 airfoils, degree 5, 2 sections, C3"). Four groups in the
  settings grid, with no rules between them: Spline group (its dropdown) and Name (a
  text field whose hint, in pencil, is the name by the mix's shape, such as
  "SAD 13.2-30-2.8-40"; what is typed replaces it until the field is
  cleared) as label rows, their controls in the control column, as wide
  as every control of the column; Weights, its head in Base Bold with
  Equal weights (`Equal`, a flat icon) in the slot, then, `LABEL_GAP`
  under the head, the radar chart from the label column's left to the
  slot's right, with one height for any number of airfoils
  (`RadarChart::height_for`: the largest disc with room for labels at
  its sides, and the labels over and under it), so what is under it
  stays in place and a short column scrolls. Drawn on the frame; Mix,
  the mix's facts as label rows of 22
  (label pencil left, value ink right, tabular digits; the value a label
  of the toolkit's, selectable, as the report's facts). At its foot,
  pinned as the Fit area is (with no rule over it), nothing stands while
  the project holds the mix as it is or the mix is empty. A mix
  is in the project as soon as there is one and every change of what it
  mixes with it (a new name or a lock written into it as stored, another
  spline group only looked at), so the view has no primary button. Of a
  draft with airfoils a line in pencil says what it lacks, and of fits
  that do not mix why. Where the project, undo or another spline group
  looked at made the mix another than its stored mix, or a draft was
  taken out of the project, a secondary button stands under the line,
  Update mix or Add to project, and the line says "This mix differs from
  mix 7 as the project has it" (or "This mix is not in the project").
- **The body** is Fitting's (`App::view_body`, `sheet_title` and
  `sheet_plots` in `sheet.rs`, one of each for both views): the profile
  sheet over the Mixes table, both rounded sheets on the frame with an
  8-point gap between them, its height, folding and
  Ctrl+Shift+E the log's. No report column.
- **The sheet**: a title row (30, sheet, no frame fill and no rule under
  it) with the mix's name in Title
  Bold, what it mixes on hover, "Mix 7, 3 airfoils" in pencil where both
  fit whole ("Differs from mix 7, 2 airfoils" where the project changed
  under it), and at the right the tabs Profile and Trace, where the trace
  does not fit, and Export (the title row's whole-sheet action,
  as Fitting's). The profile is the main plot a second time
  (`MainPlot::of_sources`, its own view): the mix in ink at the curve
  width with the marks the legend strip shows, its junctions with their
  chips ("C3", as on the trace), the chord line, no data points; the fits mixed are compared runs drawn `Phantom` in `rule`, the
  chord line's grey, so they stay behind the mix; the one lit (its row,
  its spoke, or its line under the pointer) in ink with its label, the
  only label. The legend strip is Fitting's, without Deviation and with
  Mixed airfoils last (two phantom arcs), which hides the sources, its other
  choices shared with Fitting. Under it Fitting's trace, of the curvature
  alone, with its chevron, its drag rule, its linked probe and, in a short
  sheet, its tab: the mix in sky and earth, the sources as in the profile,
  each beside the place of the mix with its parameter. While the weights
  are dragged the mix moves at once and the trace's scale at most ten
  times a second.
- **The airfoils mixed**, a group of the column between Weights and Mix:
  its head in Base Bold with Add airfoil (`Plus`) in the slot, then rows
  of 30 in the order of the spokes, the row under the pointer or lit from
  the profile or the chart `raised` in a block 4 in from the sides with
  6-point corners (its icon buttons under the pointer, and
  a lock that is on, then `selected`). A row: the thumbnail (pencil, ink
  when lit), the name (its fit and measures on hover), a
  dropdown (`widgets::listed_combo`) showing the fit's continuity
  (disabled where the airfoil has only one mixable fit; in a one-section
  group showing the run's number only where there are two or more) and
  listing all fits of the airfoil with the group's degree and sections,
  whatever their continuity, the weight
  field (70, named "Weight of {name}"), the lock toggle and remove
  (`Delete`, the bin a run is deleted with) at the slot's right edge. An
  airfoil neither on unit chord nor aligned has `Align` in alert
  after its name, an icon button that opens the three choices for that
  airfoil, and a line under the rows counts them after the same glyph (14):
  the mix takes every fit as it lies, so it is the user's to align. An
  airfoil without a fit of the group keeps its row, its lamp before the
  name in alert, its weight and lock disabled (where it has a fit of
  another continuity its dropdown stays live, empty, and choosing a fit
  mixes it); the notice under the rows says
  so and offers Remove them. A source of a stored mix whose
  airfoil is gone has a row after the others, without a thumbnail. A
  notice without a button says which fits the stored mix named are gone
  and replaced by the airfoil's newest.
- **The list of the mixes** in the log's place is the log's table
  (`grid.rs`, filled by `mix_list.rs` as `log.rs` fills it with the runs):
  heads, rows, sort, filter, column menus, selection, keys and scroll bars
  are one component, so a change to one is a change to both, the Columns
  view (`grid/columns.rs`) and the bar (`grid/bar.rs`: what gives way as
  it narrows, the count's words and tooltip) with them. A bar row (30,
  sheet) in the log's
  order: Mixes in Base Bold, the filter with its tokens, the count in
  pencil, the view (Rows, Columns; a dropdown where it is narrow), then for
  the selected mixes New mix (`Plus`), Delete mix
  (`Delete`; not asked about, as undo takes it back) and Copy, apart from
  them the hide chevron. Number (the mix's number) and Mix (the thumbnail and the name, 240 at
  most, less in a narrow table, as in the log) are pinned, then the measures with their numbers at the right and
  last what it is mixed of (in the Columns view a line an airfoil, the
  weights under each other). The measures are the run's report's, blank while
  the background measuring takes what an older project's report lacks;
  an en dash where a measure does not apply, "sharp" for no radius. A click,
  or a move with the keys, opens the mix; a right-click has Adjust mix (of
  the mix open already not available: "This mix is on the sheet"),
  Duplicate mix, Copy and Delete mix. A new mix is a row at
  once, over the others: Draft for its number, its name, what it is made of so
  far. Hidden, its keys act as the log's do: R, P, Ctrl+F and / show it,
  Delete and Ctrl+C are Edit's Delete selected mixes and Copy selected
  mixes.
- **The Add airfoil list**: a popover under its button, 380 wide or the
  button's width, a searched list ("Components": its search field
  first, empty whenever it opens) of 26 rows
  (12 in view, `ScrollArea::show_rows`): thumbnail, name, the count of
  fits of the group at the right in pencil; an airfoil that cannot be
  added is dimmed with its reason in its tooltip. Enter adds the first
  that can be and empties the search for the next. It stays open while
  airfoils are added, where it was when its button is no longer on
  screen (the invitation gone with the first airfoil, the column hidden).
  With the list of the mixes hidden, the status line's chevron that shows
  it is named "Show the mixes" in Mixing.
- **Nothing chosen** the sheet under its title row is the invitation:
  "Add airfoils to mix" (Display), what mixing does, and Add airfoil (a
  secondary button the invitation's width) opening the list under it. In
  a project whose list of mixes is hidden a second one under it, Adjust a stored mix,
  opens a menu of them, newest first.

### The line grammar (`theme::Line`)

The weight says what a line is, and a dash always means "not the
product". Every pattern is drawn by `Line::draw`, which keeps a pattern's
phase along a line so it does not crawl as the view pans.

| Line | Pattern | Weight | For |
|---|---|---|---|
| `Thick` | solid | 2 | The fitted curve; the current tab's underline |
| `Medium` | solid | 1.5 | Comb envelope, curves in charts, icon strokes |
| `Thin` | solid | 1 | Rules, axes, grid, borders, comb teeth, data rings |
| `Dotted` | 1 on, 3 off | 1 | Levels rather than lines |
| `Dashed` | 4 on, 3 off | 1 | Construction: the control polygon, the camber line |
| `LongDashed` | 8 on, 5 off | 2 | Provisional: the curve while a fit runs |
| `Chain` | 12, 3, 2, 3 | 1 | Reference: the chord line |
| `Phantom` | 12, 3, 2, 3, 2, 3 | 1 | Limits and alternatives: the tolerance |

A curve in a chart or in the trace keeps 1.5 whatever its pattern; a
compared run's is 1.25 there as on the profile.
Grids and axes are never dashed; patterns appear only on plots.

### Radii and elevation

Corners are rounded rectangles, never capsules; every radius comes from
`theme::size`:

| Radius | For |
|---|---|
| 4 (`INNER_RADIUS`) | What stands inside a control: the marker of a choice, the box of a checkbox, a number field's step chevrons (and hovered value rows inside a column popup) |
| 6 (`CONTROL_RADIUS`) | Things you press or type into, and row fills: buttons, fields, dropdowns, segmented choices, the continuity matrix, chips (including plot chips), tokens, scroll bar thumbs, progress tracks, tab underlines, and the fills of rows and columns in tables, lists and menus |
| 10 (`MENU_RADIUS`) | Things that come and go, and framed panels inside a surface: menus, dropdown lists, popovers, tooltips, and lists, tables, documents and charts framed inside a panel or dialog |
| 12 (`SHEET_RADIUS`) | Rounded sheets standing on the frame: the profile sheet, the report column, the run log and the Mixes table (and the drop overlay's inset frame) |
| 14 (`DIALOG_RADIUS`) | Dialogs drawn inside the browser window (and under test) |

Level 0 is the window, without shadows. Level 1 (menus, popups, tooltips)
has a 1-point rule border and one tight shadow (`popup_shadow`, offset 2,
blur 8); a popup of the app's own takes it from the style
(`visuals.popup_shadow`), never writes its own. Level 2 (dialogs in the browser) has `dialog_shadow` (offset 8,
blur 24) over the scrim.

### Motion (Preferences)

Preferences > Motion holds three times, each from 0 (Off) to 1000 ms in
steps of 25, saved (`motion/scroll_ms`, `motion/zoom_ms`,
`motion/transition_ms`), with Default resetting all three: **Scrolling**
(350 ms), **Zooming** (650 ms), and **Transitions** (175 ms,
`DEFAULT_TRANSITION_MS`). Where the browser asks for reduced motion, all
three are 0 while the user's own stay stored.

The wheel glides with smooth momentum rather than jumping: 350 ms for
scrolling and horizontal panning, 650 ms for zooming a plot about the
cursor. Consecutive turns carry velocity
and coast smoothly to rest, focused or not, on every mouse. A glide starts
with the wheel event and excludes earlier idle time. Two fingers on a
touchpad scroll without a glide where the system tells a touchpad from a
wheel (macOS, Wayland); in the browser, on Windows and on X11 it does not,
and a touchpad is treated as a wheel. Pinching zooms directly
about the fingers. On Windows, vertical scrolling and zooming follow the
system's lines per notch and horizontal scrolling follows its characters
per notch, permanently whether the window has focus or not. Both keep
fractional steps, as in Chrome. The run log scrolls over pinned
names and headers as well as over cells. A horizontal wheel pans the
profile, standalone charts and the zoomed trace. Charts inside a scrolling
page leave horizontal movement to the page.
On Windows, high-resolution HID++ wheel reports are observed automatically
over the window in either focus state without changing mouse settings,
matching Windows' scroll direction. A number field steps after a full
physical notch of the main wheel.

All transitions (`motion.rs`) use cubic ease-out (`theme::install` sets
egui's own `animation_time` to 0 so only `motion.rs` drives them; a
theme change settles them at once):

- **Control fills** fade in half the Transitions time (about 88 ms at
  default): buttons, icon buttons, legend strip toggles and arrows,
  section heads, checkboxes, choice cells under the pointer and the
  edge-grey line in a dragged gap.
- **Markers slide** in the Transitions time: the chosen option of a
  segmented choice and of the continuity matrix (labels blending across
  the marker), the active tab's underline, and the shown run's bar and
  (when selected alone) its selection ground in the log and Mixes table.
- **Pages** (`motion::Page`, `motion::page`): what a tab or a choice of
  views shows comes in from the side its tab lies on, starting 40 points
  beside its place (`PAGE_SLIDE`) and sliding there while it fades in,
  in the Transitions time. The page before is gone at once; only what is
  painted moves, so clicks count at the final place at once, and the
  tabs themselves stay where they are. This is so for Fitting and Mixing
  and the open projects (the left column below its tabs, and the sheets
  beside it), Report and Points, the sheet's own tabs in a narrow window
  (Profile, Trace, Report, Points), the data and control points, the
  log's Rows, Columns and Chart, and the list of the mixes' Rows and
  Columns.
- **Things open from where they belong**: menus, popovers, tooltips and
  in-window dialogs fade in over the Transitions time, and one opened by
  a click grows from 0.92 of its size (`ENTRANCE_SCALE`) out of the
  click while what is under the pointer takes clicks at its final place;
  all close at once. The left column, report column, log or Mixes table,
  and trace slide open and shut; settings sections and report groups
  fold (`widgets::folded`); the row of a new run unfolds in the log.
- **Movements on a plot** take one and a half times the Transitions time
  (about 263 ms at default): choosing another run of similar overlapping
  size morphs the curve and its comb from those shown to the new ones;
  the trace goes along with the profile's curve, its curvature line with
  its points, its deviation stems and both channels' scales going from
  what was shown to the new run's in the same time and ending exactly
  there, while its numbers and labels change at once (as the curve, it
  is there at once while a weight is dragged, during live fit steps and
  when the picture is another one); switching the comb on grows its
  teeth out of the curve (changing its quantity or density morphs it);
  autoscale, "Show this place on the profile", zooming to and returning
  from the worst point, and jumping to a mistake in the load window
  glide smoothly.
- **Never animated**: numbers and texts change at once; anything dragged
  follows the pointer directly (including a mix whose weights are
  dragged); live fit steps and cancelled runs are drawn as they come;
  window and frame resizing snaps at once; nothing moves by itself or
  bounces.

---

## 5. Glyphs (`theme::Glyph`)

No emoji and no icon font. Glyphs are paths on a 16 grid (the check and
the dash of a checkbox on its 14 box), stroked 1.5 in the current colour
by `Glyph::paint`, so a theme change recolours them all; the sort arrows
are filled.

- **Chevrons**: a disclosure chevron (a folder or search row, a section
  of the report or a dialog) points right closed and down open. Sideways
  chevrons fold a side panel toward the edge it folds into; a number
  field's step chevrons, a submenu's and the log's sort and filter glyphs
  are their own. A **drop-down's chevron** (a control that opens a menu
  or list of its own: Fit spline's chevron part, a dropdown, the
  curvature channel's title, a mixed airfoil's fits, a legend strip arrow) points by where its
  menu stands (`Glyph::drop_down`): closed, the way the menu will open,
  down for a menu below the control and up for one above; open, back
  toward the control, the way the menu folds away (up for a menu below,
  down for one above). Not available, it shows where it would open. The
  side is where egui really places the menu (`widgets::menu_above`):
  open, where it stands; closed, the side the popup's place picks for the
  size the menu had when last shown (for a searchable list, the size of
  the whole list, as it opens again unfiltered), or about its size before
  it ever was, so the closed chevron never disagrees with the menu that
  opens.
- **The funnel filters**: hollow (`Filter`) where a filter can be set,
  filled (`FilterFilled`) where one is; with a slash (`InvertFilter`) it
  inverts, with a cross (`ClearFilter`) it clears.
- **Lamps** say what needs the user: a filled triangle (missed), a hollow
  one (not converged), a cross (failed), in alert; a hollow square
  (cancelled) in pencil.
- **The sweep toggle is a dimension line** (`Glyph::Sweep`, |←→|).
- **An arrow points to the newest run** (`ArrowDown`, `ArrowUp`,
  `ArrowRight`, `ArrowLeft`), in the log's round button while a batch's
  newest run or new runs are out of view.
- **Three lines are the message log** (`Glyph::Messages`), at the status
  line's right.
- **A plus adds, the bin removes** (`Glyph::Plus`, `Delete`): an airfoil
  to and from the mix (the mix column's Airfoils group: its head and its
  rows) and a mix to and from the list of the mixes (New mix and Delete
  mix in its bar row), the bin as it deletes a run in the log. **A padlock locks** (`Lock`) a weight of the mix, an icon toggle
  raised while on; **an equals sign** (`Equal`) gives the unlocked weights
  equal shares (the mix column's Weights head).
- **A gear opens Preferences, a question mark in a circle opens Help, and
  the GitHub cat's head opens the project's page** (`Glyph::Gear`, `Help`,
  `GitHub`), at the right of the window's bar.
- Text symbols are limited to → (from one value to the next), Greek
  letters for maths (κ, dκ/ds) and × between numbers ("2 × 10").

---

## 6. Components

Every component is a function in `widgets.rs` (or a view in its module)
that takes the `Palette`; none sets colours of its own.

| Component | How |
|---|---|
| Section head | `widgets::caption`: Base Bold, ink, sentence case. `widgets::section_head` is that of a settings section and of a group of the report: a control 26 tall as wide as the column, raised under the pointer (in a block 4 in from the sides with 6-point corners, fill fading), with the chevron, the title and, closed, its values (in the settings from the control column's left edge, in the report after the title; cut short, whole on hover), after the hollow-triangle lamp in alert where something inside needs caution |
| Form row | `widgets::form_row` (label in ink, in disabled grey when the row is off or locked) and `widgets::labelled_row` (its label column given: a dialog's is 112); the settings column's `Form::row` and `Form::note` ("The settings grid" above) |
| Continuity matrix | `widgets::continuity_matrix`: two rows of four cells on a raised track with a sliding ink marker 2 in from the track (`widgets::choice_cells`), one chosen |
| Chip | `widgets::chip`: 26 tall, its text and 8 each side in a rule border, raised under the pointer; a 1.5 ink border where it is set apart |
| Sentence of an empty view | `plots::centred_hint`: Base text in the middle of what is shown of the view, and a label for a screen reader; left out where its lines do not all fit the height, as is a button under it (Clear all filters) that does not |
| Derived value | `widgets::derived_value`: a value set by a rule, in pencil with no fill, a label that is selected and copied, named by its row for a screen reader |
| Primary button | `widgets::split_primary_button`: ink fill (ink hover, ink pressed), its label Base Bold in the sheet colour 12 in from the left, its shortcut ("Ctrl+Enter") at the right in `key_hint`; at its right a chevron part 26 wide, ink too, that opens a menu of more ways to take the action, divided from it by a 1-point line in the labels' colour (`sheet`), 4 short of each edge; each part with its own hover, press, Tab stop and focus border over the ink; not available, raised with the label in `disabled` and the reason in its tooltip (Fit spline without an airfoil; the chevron without a project). **One per view** at most: Fit spline; Mixing, where a mix and every change of what it mixes are in the project at once, has none. Busy, `widgets::busy_button` takes its place: Cancel in Base Bold on a raised track (`selected` under the pointer, `rule` pressed, as a token), the progress at its right in pencil, an ink fill for the share of a sweep or of several airfoils done (the label drawn twice, sheet over the ink; the focus border over both, on each in the colour that shows there), "Cancelling..." dimmed once cancelled |
| Secondary button | `widgets::push_button` (`push_button_sized` for a given width): no fill, a rule border; raised with an edge border under the pointer (fill fading), `selected` pressed; with the keys the focus border alone, as a field's (not drawn as pressed) |
| Icon toggle | `widgets::named_icon_toggle`: an icon button that is a state (a sweep toggle, the filter's Invert, a weight's lock), raised while on, named by its action ("Invert") with its state |
| Token | `widgets::token`: 26 tall on `raised`, its text and an × part (named "Remove ..."); with the keys, the focus border (the × part, a Tab stop of its own, its own), and Backspace or Delete removes it; the log's filters. The one that folds several has no × and does nothing: a label, its fill the same under the pointer |
| Searchable dropdown | `widgets::searchable_combo`: a dropdown whose list has a search field, which stays while the rows under it scroll, and its items under Base Bold group captions, a check at the current one; Enter with nothing typed closes the list and keeps the item; closed it is a dropdown (one function draws both, `Dropdown::show`): not available, it looks as one and says why on hover |
| Searched list | The body of the searchable dropdown and of the Add airfoil list: a clearable search field (`widgets::list_search`), empty and with the keys whenever the list opens; the rows that hold every word of the search, in any order and case (`widgets::words_match`, also Keyboard shortcuts' rule); Enter in the field takes the first that can be taken and leaves the field the keys while the list stays open; rows 26 tall (`widgets::list_row`), raised under the pointer (6-point corners), reached by Tab, the edge border with the keys; where nothing matches, one line in pencil that says so (`widgets::list_none`) |
| Scroll bar | One look everywhere, shown whenever there is more than the view, with or without the pointer: no track, a thumb 6 wide (`size::SCROLL_BAR`, 8, less a margin of 1 either side), at least 24 long, the control radius (6), in `scroll_thumb`, the edge grey under the pointer. egui's own (`ScrollArea`, a dropdown's list) take it from the installed style (`Palette::visuals`, `theme::install`), so a new one needs nothing; the log's are `widgets::scroll_bar`. In a left column it stands in the right inset and content scrolled past the head or pinned foot fades out over 12 points (`widgets::scroll_in_the_inset`). `every_scroll_bar_looks_the_same_and_shows_without_the_pointer` opens each |
| Overview ruler | `widgets::overview_ruler`: a scroll bar that maps its rows with ticks, worked out once by `widgets::ruler_marks` (the log, section "The log") |
| Segmented choice (2 to 4 options) | `widgets::segmented` (`widgets::choice_cells`): equal cells (where a word is wider than its share, cells with the same room around each word) on a soft raised track (6-point corners), no outline and no dividers; the chosen option has an ink marker 2 in from the track (`TRACK_INSET`, 4-point corners `INNER_RADIUS`) with its label in the sheet colour, sliding to the next choice as labels blend across it; another cell under the pointer fades to `selected` (pressed `rule`). Locked or not available: no track fill, a 1-point rule outline, labels in `disabled`, the chosen marker in `edge` with a sheet label, at full strength |
| Field | `widgets::number_field`, `int_field`, `scientific_field`, `text_field`, `clearable_field`: field fill, 6-point corners, rule sides and an edge bottom running round the lower corners to their midpoints, step chevrons only under the pointer or with focus (their pressed fill and focus border with 4-point corners, `INNER_RADIUS`). A chevron is a Tab stop of its own: with the keys, Enter or Space steps it, and a dialog's default button leaves that Enter to it. With the keys, the edge all round and the caret, no focus ring, so nothing beside a field is covered (a note under it, as the example under the column popup's Condition). A text field's text or hint longer than the field is whole on hover, over the field's own tooltip, as a dropdown's value; the hint is cut with an ellipsis, the text scrolls with the cursor. The × of a clearable field is part of the field: with the pointer on it the field has its border under the pointer, and a click on it empties the text and gives the field the keys. For a screen reader a field has the label of its row; one of a list, or a row's second, is named by `Field::with_name` ("Weight of naca2412", "Smoothing, end value"), so they are told apart. Esc in a number field drops what was typed. Enter, Tab or a click elsewhere on a text a number field cannot read ("250 mm", or "1,000", a thousand or one) keeps the text, and the keys where no other control took them (a menu's items have them only while it is open), draws the border in alert all round and says what the field reads in a tooltip under it ("Type a number, such as 1000, 1e-5 or 0.5", "A thousand or one? Write 1000 or 1"), in the place of the field's own, until the text is edited or dropped: what needs the user. Without the keys the field says it on hover. Not available or locked, a number field shows its value and keeps nothing typed, so it holds no text in alert. A tooltip, not a Micro note under the field as a dialog's form has (section "Dialogs"), so a field says it alike wherever it stands and nothing under it moves |
| Dropdown | `widgets::named_combo`: drawn as a field with a drop-down's chevron (down closed, up open; up closed, down open where egui places the list above for want of room below), named by its label; with the keys, Space, Enter or Alt+Down opens it (`widgets::alt_down_opens`, also for the searchable one and the curvature channel's title). A value longer than its room beside the chevron is cut with an ellipsis (`widgets::elided`), whole on hover and for a screen reader. Its list's items are those of the searchable one (one function draws both, `widgets::list_item`): rows 26 tall with nothing between them, a check before the item chosen. A list opens with the item chosen in view, wherever it was scrolled to before, and brings the item that Tab reaches into view, the searchable one too. What one chooses an item by but need not read once it is chosen stands in the list only, at the items' right edge in pencil (`widgets::listed_combo` builds items and notes only while the list is open, for a row's fit dropdown; `widgets::noted_combo` is built on it, as for the Mixing view's Spline group, "Degree 5, 2 sections, C3" with "3 airfoils") |
| Checkbox | `widgets::checkbox`: a 14 box with 4-point corners (`INNER_RADIUS`) and an edge border; checked it is ink with a check in the sheet colour (fill fading between states); with the keys, the box's own border shows it: ink round an empty box (as under the pointer), the edge grey round a checked one. A click or Space checks and clears it, never Enter, which a dialog's default button takes. Named, with its state, for a screen reader; one that shows a bar as partly checked |
| Focus | Shown as a field shows it, and nothing else: with the keys a control's own border, whole, 1 point (`Line::Thin`), in the edge grey, on the control's edge and inside it, so it covers nothing in the control or beside it; never a ring. On a fill where the edge grey is under 3:1 (a selected row, a pressed button, in light a raised one) it is ink, and where ink is too (the ink button under the pointer in dark) the sheet colour (`Palette::focus`, which takes the ground). `widgets::focus_border` draws it for a control without a border of its own (the primary and busy buttons, over their ink too; icon buttons, the legend strip's toggles and split arrow, tokens and their ×, a number field's chevron and a clearable field's ×, section heads, the log's heads, the log's focus row and column, rows of the Points table, of the recent files and of the read report, links and disclosures, the message log's button, the radar chart's handles (their square); the report's and the sheet's caption tabs, each a control's height round its word with room either side; a log row's disclosure chevron; the count's runs that need attention ("2 need attention") and the trace's curvature title, their words with room). The trace's side names and Whole outline, words of its axis under the tick labels, have no room for a border round them: with the keys a 1-point line in the edge grey runs under the word, the border's foot. A control with a border of its own draws that one so: a secondary button, a key button, a chip, a dropdown (as a field: the field fill and the edge all round), the plots' autoscale button, the log's round button. Where the border is the edge grey already it turns ink (a check box's empty box), and a segmented choice's or continuity matrix's track gets a 1-point ink outline; where it is ink already the control is raised instead (a chip set apart). A dialog's focused button is its default and shows it by the default's 1.5 border. The temperature slider's handle takes the edge grey for its border. The profile and the trace show none (their keys are their own). What the keys cannot work is not a Tab stop: the framed charts (the report's, the runs chart, the load window's preview), the scroll bars and the ruler, the draggable gaps and edges between regions, the size grip, the log's click areas under its rows and columns. A control Tab reaches in a scrolled column (the settings, the report, a junction popover, the stored mixes) is scrolled into view by as little as shows it (`widgets::keys_into_view`); a long list of controls makes only its rows in view and one on either side of them, so Tab goes through all of it (`widgets::scrolled_controls`). Every Tab stop has a role and a name for a screen reader: a head of the log says its sort and filter, a field, a choice of several cells and a derived value are named by their row's label (`widgets::named_by`, which `labelled_row` and the settings' form use), a choice says the one chosen as its value, and in no row a choice is named by its cells and a text field by its hint or its tooltip, a plot says what it shows, a menu item with a check whether it is checked; menu items are raised, as under the pointer; egui's own buttons left in the menu bar and the context menus show the keys as pressed |
| Not available | the control keeps its place: no fill, a rule outline, its value, labels and glyphs in `disabled`; a checked box in `disabled`. Each control draws this look itself, once and at full strength, egui's own buttons too (the log's Hide this column on Run's head, its text in `disabled`): egui fades nothing ("Colour", contrast) |
| Locked (a fit runs) | `widgets::lock_form` around the settings: the labels in `disabled`, fields and dropdowns with no fill and no border and their values in pencil, so they stay readable and nothing looks editable; a checked box in pencil; choices as not available; a control its own rule had switched off stays as not available, since the fit does not use it (`widgets::available_ui`); the junction chain's lines in rule, its numbers and places in `disabled` |
| Icon button | One look (`widgets::icon_button`, which the ones here and the icon toggle call): 26 square, the glyph in ink, raised under the pointer, `selected` pressed and while the popover or menu it opens is open; not available, the glyph in `disabled` and no fill. Always with a tooltip, and named for a screen reader. `flat_icon_button` is named by its tooltip; `named_icon_button` keeps an action's old name ("Load settings", "Delete", "Export") and says in its tooltip why it is not available; `popover_icon_button` is the message log's, with room for its count, and Mixing's Add airfoil |
| Round button | `widgets::round_icon_button`: a 26 circle that floats beside a list's cells (the log's, back to a batch's newest run or to the new runs), on the frame in a 1-point rule border, the glyph in ink; raised under the pointer, `selected` pressed; with the keys its border in the edge grey, as a field's. Always with a tooltip, and named by it |
| Tool of a block | `widgets::copy_button`: an icon button at the block's top right, never a worded button under it; a check shows for 1.5 s after a copy the clipboard took; not available, its tooltip says why |
| Tabs of a block | `widgets::caption_tabs`: Base text, pencil or ink, a 2-point ink underline with rounded ends under the current tab, hanging below the line of the row's other texts and sliding from the tab chosen before |
| Report facts | `report.rs`: a group's section head (folding and unfolding in the Transitions time, `widgets::folded`), then label (Base pencil, 112 wide; under the convergence chart as wide as the two labels, so its choices fit their cells in the narrowest column) and value (Base ink, selectable) rows; a value that needs attention in alert with a 3-point bar, and a Micro pencil note under it; a fact with a caution (Runs back) is such a value and says the caution on hover of its label and value. A block head (a junction's: "Junction at the nose, fitted G3", of a stored mix "Junction at the nose, C3") is a Base ink line across the width over its facts; a cautioned junction's begins with the hollow-triangle lamp in alert, and says what was found on hover; of its four values the jump that contradicts its continuity (in curvature, or in curvature slope) is such a value, the others in ink. Closed, a group with a caution inside begins its values with that lamp and says it on hover: "1 junction, fitted G2, jumps", "3 junctions, fitted G3; 1 jumps" |
| Draggable gap | `widgets::drag_rule`: the 8-point gap between sheets (left of the report column, between the sheet and the log or Mixes table), or a 6-point grab along a bordering edge (right of the left column, above the trace), with the resize cursor; invisible at rest, a 2-point line in the edge grey fading in at its middle (short of the sheets' corners) only under the pointer or while dragged by the primary button alone, each drawn after what it borders so its grab wins |
| Progress | `widgets::progress_bar`: a rounded raised track filled in ink (`CONTROL_RADIUS`), read by a screen reader with the percentage beside it. Align, which cannot be cancelled, has none: the frame of the choice shows the busy pointer and the next one aligns |
| Plot | `plots::show_plot` with its `Axes`; items painted through the `Canvas` in palette colours and the line grammar, in drawing order |
| Radar chart | `radar::RadarChart`, the Mixing view's weights: a spoke an airfoil (as many as the mix holds; a label that would meet one placed before it is left out, the one under the pointer or lit from its row placed first, then that of the handle with the keys, then the heaviest first; a name over or under the disc has 72 at least, so none is only an ellipsis), spoke 0 at the top and the others clockwise, the disc and its labels centred as a whole in the chart's rect (with an odd number of spokes none points down, so the disc stands lower than the rect's middle), warped radially (`r = w^p`, `p = ln 2 / ln n`, so the equal share stands at half the radius; two spokes are not warped, `p = 1`). On the frame (the mix column), back to front: the weight polygon's tone in `sheet`, opaque (the sheet's tone shows on the frame in light and dark, where `band` was nearly lost in dark) (its edges straight in the weights and drawn warped); inside the polygon its mesh in `grid`, thin: the polygon shrunk towards the centre handle to 0.25, 0.5 and 0.75 and the lines from the handle to the corners, each straight in the weights and drawn warped, cut to the polygon (`radar::mesh`); the rings at 0.05, 0.25, 0.5 and 1, warped as the edges are (for two spokes circles at 0.25, 0.5, 0.75 and 1), and the spokes, all thin in `rule` and never dashed: they are the chart's scale, so they are stronger than the mesh, which stands for no value; the outline in ink, `Line::Medium`; the rings' values in Micro pencil, each centred on its own ring, along the top spoke, on a halo in the colour of its ground (the outer ring, the tips, none; a value that would meet another ring, the value outside it or the middle, or come nearer the weight polygon's outline or a handle than the spokes' labels come to one another, left out; where that leaves none, they stand along the next direction with room for one: the other spokes clockwise, then halfway between two; in a small disc where no direction has room, the outermost value stands alone, off the handles, its halo covering as few lines as it can); at each spoke's end, beyond it by the label gap, its name in Base ink (cut with an ellipsis to its room, whole on hover) over its weight in Base pencil, three decimals. A weight's handle is an ink dot with a sheet rim (`size::RADAR_HANDLE`, 10), dragged along its spoke, the unlocked others giving way in the proportions they had when it began to move (so back where it began, after the rim too, it gives them back); a locked weight's is 0.6 of it in pencil and not taken (why, on hover, in the caller's words). The centre handle is the weights' centroid `(1/n) sum w_i d_i`, the average of the corners, warped (so all the weight on one spoke puts it at half the radius): a ring (`RADAR_CENTRE`, 12; sheet fill, ink 1.5), dragged to move the mix, which takes the weights whose centroid is there, within what the locked leave, nearest one rest (a place out of reach, the nearest it reaches): the weights last set otherwise, or equal ones where they lead to the same. So its place alone says the weights, whatever way it came, and back in its old place it gives the old weights back (`radar::move_centre`). Only the primary button takes a handle. A press on a spoke's track, off its handle, takes the handle there, also a tap that is over within a frame; handles lying on one another (weights at 0 all stand in the middle) are told apart by the way the pointer first moves. Under the pointer (or the caller's `highlight`, its row's) or with the keys a handle is `ink_hover` and its spoke `edge`, the centre raised; a locked weight's spoke is lit too, and its row with it. The cursor is grab, grabbing while held, move on the centre, and the arrow where nothing moves. A handle's tooltip opens beside the handle and is its description for a screen reader; a track's and a cut name's open at the pointer. Each handle is a Tab stop and a slider for a screen reader, its square (`RADAR_HIT`, 20) taking the pointer and showing the keys by `widgets::focus_border` (a press on a handle or its track gives them to it, and the window's keys still work, as from the profile): arrows 0.01, Page Up and Down 0.1, Home and End to the ends; the centre's arrows move it a hundredth of the radius on the screen, Page Up and Down a tenth up and down, Home gives equal weights. The handles are no buttons, so not 26 tall. The weight math is pure functions in `radar.rs`: every weight at or above 0, their sum 1 to rounding, and the lock rule leaves at least two weights unlocked. With fewer than two spokes it draws the scale of two (its rings, their values and a line up and down) with one grey point that does not move: with none in the middle, with one at the top spoke's tip under its name and 1.000. Every text is the caller's (`RadarTexts`) |
| Table | no grid lines; rows 22 (the log's) banded in threes (the Points tab counts them from the first row of each of its tables); row fills (bands, `hover`, `selected`) are blocks 4 in from the sides (`ROW_INSET`) with 6-point corners, neighbouring rows of one colour drawn as one block (`widgets::row_blocks`, `row_ground`); numbers right-aligned; captions in sentence case. The small tables of the load window (`plain_table.rs`: the files, the mistakes) have a head of 26 on the sheet over a 1-point rule in Base ink, which the Points tab's tables share, and a 1-point rule border with 10-point corners (`MENU_RADIUS`). Up, Down, Page Up, Page Down, Home and End select a row, and the row with the keys is the table's one Tab stop (its check boxes are their own). In the Points tab's table they keep the columns selected, Left and Right go by cells, Shift extends the selection and Space or Enter takes the whole row; its row with the keys shows the focus border round its ground |
| Dialog | `dialogs.rs`, one kit (section "Dialogs" below): a sentence, a form with 112-wide labels, the buttons right-aligned, default first |

**Values are labels of the toolkit's**, never painted text, so they can be
selected and copied; the words beside them are not.

### Dialogs (`dialogs.rs`)

Every dialog is built from one kit:

- **Where.** On the desktop a dialog is a window of its own, its title in
  the system's title bar; its first frame measures it hidden, then it
  shows centred on the main window and takes the keys. While a modal one
  is open the main window lies under the scrim and takes no input
  (`App::paint_scrim`); told to close then (its X, the taskbar, Alt+F4),
  it stays and the dialog comes to the front (`App::answer_close`). A
  dialog window has no taskbar button of its own, hides while the main
  window is minimized, is placed in its own monitor's points, and on
  closing hands the keys back to the main window. A native file picker
  that a dialog's answer opens waits until the dialog's window is gone
  (`App::after_dialog`): Save fitted airfoil and Export CAD wait so, and
  the answer to a question as a whole, as it may save the project first
  (Save project as); only that to Cancel fitting's question acts at
  once, as it opens nothing. Until then the main window takes no input and lies
  under the scrim. In the browser, and under test, a dialog is an
  `egui::Modal` over the scrim: the sheet, a rule border, radius 14
  (`DIALOG_RADIUS`), the level-2 shadow, its title as the first line
  (Title Bold, left), 8 above the body. A click on the scrim does nothing.
- **Placed once.** A dialog is centred as it opens; from then on its top
  stays where it is, or where the user dragged it, and it grows or shrinks
  downward as its content changes, so nothing moves under the caret or the
  pointer. One that grows past the main window's lower end moves up by what
  is past it, by no more than it grew and not above the main window's
  top. What changes above a field keeps its room: New NACA airfoil's sentence keeps two lines, and
  the line of a disabled default's reason is kept while the default is
  available.
- **In a low page.** Where the main window is too low for a dialog inside
  it (the browser's), its body scrolls between its title and its buttons,
  which stay in view. Tab scrolls the control it goes to into view.
- **Body.** A sentence that says what happens or is asked (Reading, ink,
  at most 440 wide, about 64 characters a line), then a form (labels 112
  wide in Base ink, then the control column; a note under a control in
  Micro pencil, 2 under it), then the buttons; 12 between the groups.
- **Buttons** 26 tall, at least 72 wide, 8 apart, right-aligned in
  Windows order: the action asked for (the default) first, then the
  alternatives, then Cancel or Close. A question before files are
  replaced keeps Replace first but makes the safe answer the default:
  Cancel (Save project as), or Skip existing (Save splines, where some of the files are new). No fill and a rule border, the
  hover fill under the pointer (raised on the frame); the default has a
  1.5 border, ink, or alert on a destructive one. Destructive ones
  (delete, remove, replace, convert, Don't save) are alert, the alert
  tint under the pointer. A label names the action and its object
  ("Delete 3 runs", "Delete run 12", "Remove e387", "Convert python.asfproj", "Create
  NACA 2412"), its noun where the name is longer than 16 characters
  ("Save project" for library.splineairfoil, "Replace file"), or where
  the buttons with the name would not fit the question's width
  (`Reply::noun`: "Remove airfoil" beside "Delete 12 runs"). One exception:
  "Don't save" stands beside "Save wing.asfproj" (or "Save project"),
  which names the project for both. A label that
  changes keeps the width of its longest form. Not available, a button
  says why in Micro pencil over the buttons and in its tooltip, in a few
  words; what is wrong is said once, under the form.
- **Long text.** Sentences wrap. On one line a path is cut from the left
  at a separator ("…\Temp\airfoils\uiuc"), a file name in the middle,
  keeping its extension and the last 8 characters of its stem
  ("Reading airfoil_libr…26_final.splineairfoil"); the whole is in the
  tooltip.
- **Keys.** The first control takes the focus (a question without a form
  gives it to its default button) and shows the focus (a field by its
  caret and edge border, every other control by its own border as a
  field's: "Focus" in "Components"); Enter
  belongs to the control with the keys: a focused button presses itself,
  as a link, an icon and a field's chevron (which steps) do, and the
  default then does not; a number a field cannot read keeps it (Field, in
  "Components"), and the default does not act, clicked or by Enter, while a
  field of the dialog holds one; elsewhere Enter presses the default,
  also on a checkbox, which only a click or Space checks and clears; Esc
  and closing the window cancel, closing it as its Close or Cancel button
  does: a number typed is taken first (Preferences keeps it), and it
  closes also while a field holds a text it cannot read, which goes
  with the dialog. Page Up and Page Down scroll a long text (the release
  notes, the font licence, the list of shortcuts) by what is in view less a
  row; Home and End go to its ends, unless a text field has the caret.
- **Not modal.** Preferences and Keyboard shortcuts leave the main window
  live, so the theme is judged on the window itself: no scrim. Their keys
  are theirs only while they have them: Enter presses Close and Esc
  closes them then (Esc before it cancels a running fit), while Enter in
  the main window, or in a dialog over them, is not theirs. Asked for
  again while open (the bar's gear or Ctrl+,; Help > Keyboard
  shortcuts or F1 in the main window), a window comes
  to the front and its first control takes the keys. F1 gives Keyboard shortcuts the keys, opening it if it
  is closed; F1 in it closes it; F1 does nothing while a field is typed
  in. The browser keeps F1 from opening its own help (`web/fs.js`).

| Dialog | Width | What it holds |
|---|---|---|
| New NACA airfoil | 320 | the digits decoded as typed ("NACA 2412: 2% camber at 40% chord, 12% thick.", or five digits such as "NACA 23012: design lift coefficient 0.3, max camber at 15% chord, 12% thick."), in two lines at most, whose room is kept; the profile in the log's thin ink line, true to scale and as large as fits in 280 x 60, with the chord (the chord alone without a valid four- or five-digit code); Digits, Points per side with its total, Trailing edge; Create waits for a valid four- or five-digit code |
| Export CAD | 420 | Format and Units as segmented choices, the format in full under it, Chord (of the exported airfoil, in those units) with what it multiplies the coordinates by ("The coordinates are multiplied by 0.25" for a chord of 1000 in the file), the two checkboxes |
| Save fitted airfoil | 380 | the curve written with its run, as Export CAD names it, Points per side with its total, then the file dialog (Choose file...) |
| Preferences | 440 | Appearance (Mode, Temperature, the reset icon Neutral, Language), Motion (Scrolling, Zooming, Transitions, the reset icon Default), Runs (Profiles); a reset icon with nothing to reset says so ("The grays are neutral", "These are the default times"); applied as they change; Close only. The temperature slider steps 5 with Left and Right, 25 with Page Up and Page Down, goes to its ends with Home and End and to neutral with 0; the pointer within 4 of the middle gives neutral |
| Questions | 380, or as wide as the row of buttons needs (also the two below) | the sentence and destructive buttons that name their object |
| Save splines | 380 | asked once where spline files of the selected runs are in the folder already: "2 of the 12 spline files are already in C:\splines. Replace them, or skip them and save the others?"; Replace 2 files (destructive), Skip existing (the default, which Enter presses), Cancel; where all the files are there Replace and Cancel only, Cancel the default |
| Cancel fitting, Cancel sweep, Cancel search | 380 | Cancel (the busy button, Esc, Fit > Cancel) of a job of several fits: how far it is and what cancelling keeps ("12 of 1,600 airfoils are fitted. Cancelling stops the rest; the runs fitted so far are kept.", with a sweep on its runs: "40 of 36,000 runs ..."; before the first is kept "None of the 1,600 airfoils is fitted yet. Cancelling stops the job."), its count following the job; the title's action (not destructive: what was fitted stays), then Keep fitting, the default, which Enter and Esc press, so a second Esc does not end the job. The job goes on behind it; its end closes it. A single fit is not asked about |
| Open airfoil, Paste airfoil (the load window) | 640 | every airfoil read alone (opened, dropped, pasted) waits here, several read together in Open airfoils below: what was read ("e387.dat holds 61 points, written with 5 decimals."), the preview of the points where they load (as tall as the window leaves: at least what its axis labels, its title and three ticks need, `plots::chart_height`, and at most 280; the table of mistakes gives up rows for it first, down to three; x/c and y/c only at unit chord and level), Points with the one checkbox "Align to data" (the user's last choice, off at first) and a note on the chord that shows ("The chord is 250 long and level."); Load, Cancel. The checkbox takes the keys first; Enter on a checkbox loads |
| Open airfoils (the load window for several files) | 876 | several files opened together (Open, Open folder of airfoils, a drop): at the left the list of them, 224 wide (`size::LOAD_LIST`) and as tall as the tallest column shown beside it, its head on the sheet over a rule in Base ink ("File", "Points", "Mistakes", as the mistakes table's), a row of 22 per file with its name (cut in the middle), its points and the count of its mistakes in alert where it has any (alert there only), "Not read" in pencil for a file that could not be read, banded in threes, the selected row in the selection fill, a rule border with 10-point corners round it; the list takes the keys first (Up, Down, Page Up, Page Down, Home, End). Beside it the file selected as the load window shows one (what was read, or its mistakes table with its own checks, the preview, the note on its chord), or why it was not read ("No coordinates in c.dat: ... This file is not loaded."); under both, Micro in pencil, how many files have mistakes and how many were not read ("3 files have mistakes, 1 was not read"), where any, then Points with one checkbox for all files, "Align all airfoils to data"; Load {n} airfoils (default; not available where none was read: "None of the files could be read"), Cancel. Enter loads, also on a checkbox |
| Mistakes in the airfoil | 640 | the load window where the reader found mistakes: the file (or the pasted airfoil) as subject, the table (x and y right-aligned with the file's decimals, the head on the sheet over a rule in Base ink, a rule border with 10-point corners round it; its keys are those of the list of files, and Space checks and clears the row's box) above the preview (framed with 10-point corners), which crosses out the points the checked corrections remove (crosses in alert) and rings the mistakes left in (in grey); Load corrected, Load as read, Cancel |
| Open and save (Open project, Save project, Opening airfoils, Save splines) | 380 | work on files that takes over a second, one dialog (`Dialog::Working`) for all of it (`actions::FileWork`, begun with `App::begin_work`): shown where its first 100 ms neither finished it nor did a tenth of it (else what is left is done at once). What it is doing, a long file name cut in the middle and a folder's path from the left ("Long text" above) ("Reading library.splineairfoil", "Writing library.splineairfoil", "Reading 12,407 files", "Writing 12,407 spline files to C:\splines"), a bar with its percentage (99% at most until done), what Cancel leaves ("Cancel leaves library.splineairfoil as it was.", "Cancel leaves the project as it was.", "Cancel keeps the files written so far."), Cancel (Esc). The window is drawn meanwhile and the bar moves ten times a second: airfoil files are read and spline files written by threads on the desktop, the rest a slice of 100 ms a frame. Behind it the main window takes no input, as behind any modal dialog, so nothing starts twice; the status line says what goes on ("Opening library.splineairfoil", "Opening 12,407 files", "Saving 12,407 splines to C:\splines") and then how it ended. Airfoil files, read, go on to Open airfoils, which opens anew in their place; Cancel there loads none ("Cancelled: the airfoils were not loaded") |
| Update (the desktop) | 560 | what changed, "This release has no file for this computer." where it has none, the download with its bar; a failure inside it with Try again and Open the release page |
| About | 440 | the version (copied by the icon at the right, centred on the version line; its tooltip says what it copies), the one line, the licence, the source, the fonts and their licence |
| Keyboard shortcuts | 560 | every key, grouped by where it works (`keys.rs`), with a field that finds the keys whose action or key holds every word typed; a test keeps it in step with the menus |

---

## 7. Copy rules

The wording of every text is that of the message catalogs
(`crates/*/locales/en/*.ftl`); a text quoted in this document says which one
is meant. `i18n::text_problems` holds the rules on sentence case,
abbreviations, colons, emoji and bullets as far as a test can read them;
the tests of the catalogs (`i18n::copy_rule_problems`) apply it to every
message in both languages, and `tests/design_language.rs` to the texts in the
sources.

- **Sentence case** everywhere ("Fit spline", "Optimization runs"); only
  the product name, SplineAirfoilDesigner, keeps its capitals and is one
  word, never shortened. Captions are sentence case too, never set in
  capitals.
- **Spelled out**: "Control points", not "Ctrl pts"; "points", not "pts".
  The only abbreviations are RMS, LSQ, NACA, CAD, STEP, IGES, DXF, mm and
  units, and the field's own "Max deviation".
- **Never cut to fit.** Labels, choices and notes in the settings column
  are written out in full, never truncated or abbreviated to fit a width:
  the grid is derived from them, and a note wraps.
- **No trailing colons** on labels. Menu items that open a dialog that
  asks for more before it acts end with an ellipsis ("Export CAD...",
  "Save project as..."); one that only shows a window (Keyboard shortcuts, About)
  does not.
- **A status of one sentence has no full stop** ("Save cancelled"); where
  whole sentences follow, it takes one (`i18n::followed_by`).
- **English is spelled as in America** ("Center of the mix", "License",
  "neighboring"), with "cancelled" as the one exception
  (`i18n::copy_rule_problems` checks it).
- **No emoji, no bullets or middle dots** as separators: use a comma.
- A name in bold that is cut (a title, the settings' airfoil, the
  project's in the log's top row) is whole in the first line of its
  tooltip, in the tooltips' own font, what else it says under it
  (`widgets::cut_label`).
- Any other text painted on one line that is cut to its room with an
  ellipsis is whole on hover. `widgets::line_in` paints one, and its galley
  says whether it was cut (`widgets::cut_line` lays it out alone); a cell of
  the log and the value of a dropdown are cut by `widgets::elided`.
- Every icon button has a tooltip saying what it does, with its shortcut in
  brackets.
- A control that is not available or locked keeps a tooltip: why, where a
  reason is known, else what it does (`widgets::Tip`, `why_or`). egui
  shows `on_hover_text` over an enabled widget only.

---

## 8. Adding to the GUI: checklist

1. Need a colour, size or font? Take it from `theme.rs`. If none fits, add
   a **named** token there (named by role, not hue) and document it here.
   A new grey is a lightness pair in `GREY_LIGHTNESS`.
2. Check it in light and dark, cool and warm (Preferences), and that it
   follows a switch while the window is open.
3. A new widget look is a function in `widgets.rs` drawn from the palette,
   26 tall, using the theme's radii and `motion.rs` for any transition.
4. Drawing in a plot? Decide what the item is (product, construction,
   data, reference, limit) and give it its line from the grammar and its
   token.
5. Run `cargo test -p spline-airfoil-designer-gui`. `tests/design_language.rs`
   checks the sources, all of each file but its module of tests
   (`the_checks_read_all_the_code`): colours only from `theme.rs`, sky and
   earth only on plots and the junction chain, no monospace face, the copy rules, radii
   from tokens, no constant in points outside `theme.rs`
   (`sizes_come_from_the_theme`, with the exceptions it names), dashes only through `theme::Line` and only on
   plots, icon buttons with tooltips and names, and the sidebar's rows
   measured by the grid. The window tests check what only the running
   window shows: every control 26 tall and every button and checkbox
   named (`every_control_is_control_height`, and in the dialogs
   `every_dialog_in_its_states`), every settings control on
   one right edge (`every_settings_control_ends_on_one_right_edge`), Fit
   spline the last control, a choice that is not available drawn at full
   strength, what is not available or locked in the disabled grey drawn
   once (the settings column while a fit runs,
   `the_settings_column_stays_readable_while_a_fit_runs`; a submenu's
   entries; egui's own dropdowns and buttons) and a dim button in a live
   one's place, the tabular digits, the settings grid, and the
   transitions (`motion_tests.rs`). They can save screenshots of each step (`SPLINE_AIRFOIL_DESIGNER_SHOTS`).

The licence of B612 travels with every copy: beside the app in the
packages, and in the app itself (Help > About, Show the license), so a
lone executable carries it too.
