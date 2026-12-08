# Spline Fitter

B-spline fitting of airfoil coordinates for CAD: the fewest control points
that keep every point within a tolerance, with geometric G0-G3 continuity
where sections meet, written exactly to STEP, IGES or DXF.

## Features

- **Tolerance mode** (VarPro LM): the fewest control points, with non-uniform
  knots, whose curve stays within a maximum orthogonal deviation of every
  point. The automatic tolerance follows the file's decimals (or the noise
  level of scanned data).
- **Continuity per junction**: geometric G0-G3 or parametric C0-C3, one
  setting for all junctions or a list such as `G2, C1, G3`.
- **Whole-chain fitting**: the sections are fitted to all points at once. The
  split only sets where the junctions start; points move between sections as
  the curve fits them, and with Optimize positions the junctions move too.
- **Two methods**: VarPro Levenberg-Marquardt (variable projection with the
  exact reduced Jacobian; tolerance search, free knots as unknowns of the
  same loop, geometric continuity) and Direct LSQ (a single constrained
  least-squares solve).
- **CAD export**: STEP AP214, IGES 5.3 and DXF R2000, per section or merged
  into one curve, optionally closing a blunt trailing edge.
- **Fit report**: maximum and RMS deviation, control points and knots,
  curvature extrema, junction continuity, leading-edge radius, maximum
  thickness and camber with a chart along the chord.
- **Plots**: knots, a curvature comb (κ to d³κ/ds³) and the deviation of every
  point magnified along the normal with the tolerance band, live while a fit
  runs; convergence; and a comparison of the project's runs along any column.
- **Projects**: every fit is kept as a run in an `.asfproj` file (standard
  JSON), each refit of a tolerance search too; the explorer filters, sorts
  and pivots the runs and applies a run's settings. A project holds any
  number of airfoils: each one opened joins it, and the runs of all of them
  compare in one table.
- **Sweeps** of degree, control points, sections and smoothing, and **batch
  conversion** of a folder of airfoils, whose fits are kept in the project.
- Reads Selig and Lednicer files in many number formats (decimal commas,
  Fortran exponents, fixed-width columns, 0-100 scaling), keeping the file's
  chord line, and drops common file mistakes that make a fit loop: a point
  written twice, the outline written twice, stray points after the closing
  trailing edge, and a single mistyped point sticking out of the outline.
  Opening or pasting such a file lists each mistake with its line and a
  check box (all checked), with a preview of the points the checked
  corrections remove; batch conversion makes every correction and counts
  the files.
- Joins sections with G0 at a junction that sits on a corner of the data:
  a point where the points turn far more than beside it. With two
  sections that is a sharp nose. One smooth curve squeezes a corner into
  a curvature spike. The Sections setting alone places the junctions, and
  the others keep their Continuity; a corner without a junction on it (a
  ridge, a flap's hinge) is fitted like the rest of its side. Corners are
  read from the points alone, of any curve (`bspline_varpro::corners`).
  Where the points are over 1 % of the chord apart, a corner counts only
  when its sides, extended, meet at it (a sparsely sampled round nose
  passes the turn test but its sides meet well ahead). A turn counts only
  by as much as the coordinates' rounding cannot explain, so a round nose
  written with three decimals shows no corner. The Corners row of the
  sidebar says where a junction sits on one; clearing its Join with G0
  box gives every junction the Continuity set.

## Building and running

Requires a Rust toolchain (1.80 or later).

```bash
cargo run --release
```

The binary is `target/release/spline-fitter`. Tests:

```bash
cargo test --workspace
```

The free-knot and tolerance-search reference fits take from seconds to
minutes and are ignored by default:

```bash
cargo test --release -p bspline-varpro -- --ignored
```

Projects of your own are imported, saved and opened again by ignored tests
named by environment variables (the files are only read):
`SPLINE_FITTER_LIBRARY` names a project of format 1 or 2 (also opened and
saved, as a copy, in the window) and `SPLINE_FITTER_AG25` one whose runs
used retired optimizers; `SPLINE_FITTER_AIRFOILS` names a folder of `.dat`
files for the zoom to every mistake in them.

```bash
SPLINE_FITTER_LIBRARY=library.asfproj cargo test --release -p spline-fitter -p spline-fitter-gui -- --ignored real_project --nocapture
```

Building the workspace needs Python 3.9 or later installed, for the Python
module's crate.

## Packages and the browser version

The release workflow ([`.github/workflows/release.yml`](.github/workflows/release.yml))
builds every package when the `release` branch is pushed and attaches them
to a draft GitHub release:

| Platform | Files, each `airfoil-spline-fitter-<version>-<system>-<arch>` |
| --- | --- |
| Windows x64, x86, arm64 | `.msi` installer and `.exe` that runs as it is |
| macOS (universal) | `.dmg` (ad-hoc signed: first launch with right-click > Open) |
| Linux x86_64, aarch64 | AppImage and `.deb` |

Twelve files with the checksums; the browser version is not one of them (it
is published on GitHub Pages, see below).

Each package can also be built locally with its script in
[`packaging/`](packaging), for example
`powershell -File packaging/windows/package.ps1 -Arch x64` (needs WiX 5) or
`packaging/linux/package.sh`; the files land in `dist/release/`.

The same app runs in the browser: [Trunk](https://trunkrs.dev) builds it to
WebAssembly (`cd crates/spline-fitter-gui && trunk serve` for a local copy),
and the Pages workflow ([`.github/workflows/pages.yml`](.github/workflows/pages.yml))
publishes it on GitHub Pages with every release: after the release workflow
has built a push to `release`, from that commit (once Settings > Pages >
Source is set to GitHub Actions). In the browser:

- Fits run in a web worker ([`crates/spline-fitter-worker`](crates/spline-fitter-worker)),
  so the page stays responsive with the live preview. One worker is kept
  between fits and started with the page (starting one takes 30 to 300 ms,
  as long as a fit); Cancel ends it, keeps its last step and starts the
  next. Fits use one thread there, so free-knot fits are slower than on the
  desktop, and the Detailed live mode draws as often as it can instead of
  after every step.
- The mouse wheel is read as on the desktop: a browser reports a notch as
  100 pixels (Chrome, Edge, Safari) or 3 lines (Firefox), and the page
  counts either as one notch, so a notch zooms a plot, steps a number and
  scrolls a list as far as in the desktop app.
- In Chrome and Edge, files are opened and saved through the File System
  Access API: Save writes over the opened project, recent files reopen, and
  batch conversion works on folders. Other browsers open with the file picker
  or by dropping a file on the page and save as downloads.
- Save project as asks where to save before it writes, while the click
  still lets the page show the picker. Chrome and Edge empty the chosen file
  as soon as it is chosen, so a Save as that is then cancelled or fails
  leaves that file empty, and the status line says so. Save over the opened
  project leaves it as it was when cancelled, as on the desktop.
- The page asks before it is closed with unsaved runs, works offline after
  one visit, and can be installed as an app. It carries the same typeface as
  the desktop app, B612 (SIL Open Font License), so it looks the same.

## Python

The fitting library is also a Python module, `bspline_varpro`, built from
the same Rust code ([`crates/bspline-varpro-py`](crates/bspline-varpro-py)).
Install it into the active Python with [maturin](https://www.maturin.rs):

```bash
pip install maturin
cd crates/bspline-varpro-py
maturin develop --release
```

or build a wheel with `maturin build --release`. One wheel serves Python
3.9 and every later version.

```python
import bspline_varpro as bv

name, points, decimals = bv.read_airfoil("naca2412.dat")
fit = bv.fit_airfoil(points, decimals=decimals)   # as the app fits it
print(fit)                       # control points, RMS error, max deviation
report = fit.measure(points)     # deviation and worst point, curvature and
                                 # inflections, junctions, LE radius,
                                 # max thickness and camber
fit.export("naca2412.step", scale=100.0, units="mm", merge=True)
```

| Function | Does |
|---|---|
| `read_airfoil(path)` | `(name, points, decimals)` of a Selig or Lednicer file |
| `naca4(code, n_per_side=81)` | Points of a NACA 4-digit section |
| `split_sections(points, count=2)` | Sections sharing their junction points, as the app cuts an airfoil |
| `corners(points)` | `(index, turn, clear)` of every corner of any ordered points |
| `split_at_corners(points)` | Any ordered points cut at their clear corners, for a `"G0"` fit |
| `smoothest_through(points, count)` | `count` points on the smoothest curve through a few |
| `default_tolerance(points, decimals=None)` | The tolerance the data support |
| `fit_airfoil(points, tolerance=None, ...)` | The app's tolerance search with its defaults (`corners=True`: G0 at a junction on a corner of the data; `bezier=True`: one Bézier curve a section, the search from `degree` to the lowest degree within the tolerance) |
| `fit(sections, control_points, ...)` | A fit with fixed control-point counts |
| `fit_to_tolerance(sections, tolerance, ...)` | The library's free-knot tolerance search |

A `Fit` holds `control_points`, `knots`, `degree`, `rms_error`,
`max_deviation`, `success` and `message`, and has `evaluate(u)`,
`resample(n)`, `deviations(points)`, `measure(points)` and
`export(path, ...)`. Points come back as NumPy arrays; `continuity` is one
spec for all junctions (`"G2"`) or one per junction (`["G2", "C1"]` or
`"G2, C1"`). Tests: `pytest crates/bspline-varpro-py/tests` after
`maturin develop`.

## Workspace

| Crate | Purpose |
|---|---|
| [`bspline-varpro`](crates/bspline-varpro) | The fitting library: knots and basis, variable projection, Levenberg-Marquardt, tolerance search, free knots, diagnostics, airfoil helpers, STEP/IGES/DXF export. No GUI. |
| [`spline-fitter`](crates/spline-fitter) | The application core: airfoil and spline files, section splitting, fit settings, the VarPro and Direct LSQ adapters, the fit report, project files, batch naming, optimizer logs. |
| [`spline-fitter-gui`](crates/spline-fitter-gui) | The desktop application (egui): sidebar, plots, explorer, dialogs. |
| [`bspline-varpro-py`](crates/bspline-varpro-py) | The Python module `bspline_varpro` (PyO3): reading, fitting, measuring and exporting from scripts and notebooks. |

## Spline file format

`.spline.dat` files start with the airfoil name, followed by comment lines
that describe the curves exactly:

```
NACA 2412
# spline-fitter B-spline v2
# degree 5
# sections 2
# continuity G2
# section 1 control_points 13
# knots 1 0.0 0.0 0.0 0.0 0.0 0.0 0.259864810632751 ... 1.0 1.0 1.0 1.0 1.0 1.0
# section 2 control_points 12
# knots 2 0.0 0.0 0.0 0.0 0.0 0.0 0.43274513071260046 ... 1.0 1.0 1.0 1.0 1.0 1.0
1.000000000000 0.000000000000
...
```

The coordinate lines hold the control points of all sections in order, each
shared junction point once, so tools that only read coordinates still work.
Older files without the header load as one section on uniform knots.

## Behaviour

[docs/spec.md](docs/spec.md) specifies the behaviour in full: algorithms,
constants, file formats, messages and the window, with the design changes
D1 to D24 of its revision 3. It was written for the earlier Python version,
which this workspace replaces. The Rust version follows it, reproduces its
reference fits and file outputs (the tests in `crates/*/tests` hold the
Python results), and differs on purpose where the behaviour was a defect:

- The application starts its own version numbering at 0.1.0 (the Python
  version was 2.0.0); project files record the version that last saved
  them as `app`.
- The side bar's Open button opens any file the app opens, an airfoil
  or a project, as the line beside it says (Python's opened airfoils
  only). The menu's Open airfoil and Open project each ask for their
  kind.
- The version of the running copy stands at the right end of the menu
  bar (`v0.2.0`); in the desktop app a click on it checks for a newer
  release.
- The desktop app looks for a newer release when it starts and offers it
  at the right end of the menu bar, left of the version (`Update to
  0.3.0`). Its window shows
  the release's notes and downloads the file of this copy: the installer
  is run when the app was installed, the disk image or package opened,
  the standalone program shown in the Downloads folder. The check asks
  GitHub for the latest release through the system's `curl` and sends
  nothing about you or your files; Help > Check when the app starts
  turns it off, Help > Check for updates asks now.
- Sections can be Bézier curves (Curve > Bézier, `SplineConfig.bezier`):
  a single span each, the control points one more than the degree. The
  window then sets degree and control points together, of the values and
  of a sweep, and a tolerance search raises and lowers the degree with the
  count, to the lowest degree within the tolerance; each fit of the search
  is saved with its own degree. Python had no such option.
- A junction that sits on a corner of the data is joined with G0 (C0 by
  Direct LSQ and with parametric continuity), whatever continuity is set
  for it (`SplineConfig.split_at_corners`, on in a new window;
  `geometry::cut_into_sections`): with two sections, a sharp nose. Python
  joined every junction alike. Round the sharp nose of a 401-point wedge
  a smooth curve took a minute to fit; two sections joined there with G0
  take a quarter of a second.
  - The section count alone places the junctions; a corner only decides
    how the junction on it is joined. A corner is a clear one of
    `bspline_varpro::corners`, and the junction has to sit on that very
    point. So the setting is one thing, the continuity of a junction, and
    a corner without a junction on it (a ridge, a flap's hinge, a sharp
    nose under one section or an odd count) is fitted like the rest of its
    side. The library still finds and cuts at the corners of any curve
    (`corners`, `split_at_corners`).
  - Of 12,407 library files 1,010 have a clear corner. In 987 it is the
    nose point, where the junction of two sections sits: joined. In the
    other 23 no junction of two sections sits on it: 17 with the corner a
    point or two beside the nose point, and two files each of GOE 777
    (four points behind a round nose), rc0864c (a nose cut off straight,
    a corner a point each side of it) and Saratov (a ridge at 40 % of the
    chord).
  - A run keeps the settings as they were set and the cut it was fitted
    on; the continuity its curve has is derived from the two by the
    function the fit sets its junctions up with
    (`optimize::fitted_junctions`): G0 for two sections at a sharp nose,
    per junction with more (`G3, G0, G3` for four). The table's Per
    junction column, the info box and spline files show that; Load
    settings (also by opening a project, whose last run's settings show)
    gives back what was set, G3 at the nose included. Runs of 2.0 files
    that saved the continuity as fitted keep it as their setting.
  - A section that ends at a corner takes of the control-point count what
    its points determine: one fewer than it has, and at least what its
    ends need. With fewer points than that needs, it is fitted to its
    points and more on the smoothest curve through them
    (`corners::smoothest_through`). A tolerance search raises the count as
    far as the other sections' points allow.
  - Spline files name every junction as it is joined (`G0`), and batch
    file names say `no-corners` when corners are left alone.
  - Project files and settings written without `split_at_corners` are
    read as they were made, without it. Each run stores its cut: the
    junction indices and which of them are corners. Earlier versions of
    this application cut the outline at every corner themselves, one
    section more for each beside the count's junctions: a run of such a
    project keeps that cut (with its `layout`) and shows as it was fitted;
    a new fit cuts the outline by its settings.
- A geometric junction is written so that neither section is the
  reference (`constraints.rs`): both are reparameterized towards each
  other by the same amounts. They are the same junctions, but listing the
  points from the other end now only changes signs of the junction's
  parameters, so a fit does not depend on the direction of its points and
  a symmetric outline gets a symmetric curve without a rule for it (NACA
  0010, G3, smoothing 1e-3: control points mirror within 1.5e-12, 1e-7
  before). The reference fit takes 31 evaluations for Python's 33. With a
  smoothing below about 1e-6 a G3 fit of a symmetric outline can still
  come out lopsided: there the points no longer decide the curve (fits
  that differ by 0.05 in their control points differ by 1 % in an RMS
  error below the rounding of the points), and the solver, on its way
  through thousands of steps, turns to one side.
- The airfoil reader drops repeated points, a repeated outline, stray points
  after the closing trailing edge and lone mistyped points
  (`io::clean_outline`); Python kept them, and the fit had to loop or stop
  and turn back to pass them (half of a 12,400-file library repeats its
  leading-edge point).

- Progress goes through typed observers, not process-global counters and
  callback signature inspection; a stopped fit is a flag, not a message
  comparison.
- Direct LSQ builds its junction constraints with the library's chain
  constraints instead of a second hand-written copy.
- Changes the window makes as one action (applying a run, the best values
  of a sweep) are one undo step because the settings settle once per frame,
  not through an explicit history group.
- The fit report is a native table, not HTML.
- The deviation overlay draws every whisker outward, its length the size of
  the deviation, in sky blue for a point inside the curve and rose for one
  outside; Python drew signed whiskers on both sides in the section colors.
  The tolerance is one dashed line outside the data points, not one on each
  side, shown from the sidebar's tolerance as soon as the goal is one.
  Python's Height (a share of the chord the tolerance was stretched to) is
  a Scale: whiskers and the tolerance line are that many times the real
  distance, 100 by default, so the line shows how far the tolerance really is.
- The live deviation searches the foot points on each step's curve instead
  of refining the previous step's: the solver's steps move a point's
  parameter anywhere on the curve, and the refined feet then joined points to
  the wrong part of it (whiskers across the airfoil).
- Tolerance fits use the sidebar's Smoothing weight (Python used a fixed
  1e-7 and greyed the field out), and it can be swept in tolerance mode.
  Tolerance runs of project files before format 1.1 are loaded with the
  1e-7 they were fitted with.
- A tolerance search is a series of fixed-count fits, each exactly the fit
  a single run of that count makes (fresh, from the same start, the same
  count in every section, with free knots too): from the start count one
  more at a time until a fit meets the tolerance, or, when the start count
  meets it, one fewer at a time while they still do. Double-clicking one of
  its runs sets the sidebar to that fixed-count run, which fits the same
  curve again. Python started each refit from the one before and added
  control points where the fit was worst (one per knot span beyond the
  tolerance, so the count nearly doubled each round: 6, 7, 9, 13, 21, ...),
  and no single run could repeat its fits. Measured on one section from 6
  with uniform knots and smoothing 0.001, the fresh fits end within 4
  control points of a warm-started search and as fast (HM51 at 1e-4: 28
  control points in 0.9 s; Darkstar root at 1e-5: 67, against 65). With
  smoothing 1e-7 fresh fits can need more (HM51 at 1e-5: 48, where warm
  starts reached 30).
- A tolerance search is a folder in the run table, "Search 1", "Search
  2", ...: its row shows the search's settings and the fit it ended on
  (Control points and Max deviation of that fit; Iterations counts its fits,
  Converged says whether it met the tolerance). The chevron, or Right and
  Left, opens and closes it; inside are its runs, plain fixed-count runs.
  Double-clicking the search's row sets the sidebar back to the tolerance
  search; Delete on it deletes it with its runs. A new search of the same
  settings replaces it. In the project file a search holds its runs.
- A project holds several airfoils, where Python's held one. Opening,
  pasting or creating an airfoil adds it to the open project and shows it
  (one the project holds already is shown again, with its latest fit)
  instead of asking about unsaved runs and starting a new project; File >
  New project starts an empty one, and Edit > Remove airfoil from project
  removes the one on screen with its runs (Restore deleted runs brings them
  back). Every run and search is of one airfoil: the run table has an
  Airfoil column, and selecting a run shows its airfoil (the Data section
  names the airfoil on screen; there is no list of them beside the
  table). Opening a project selects the first run of the table, so the
  table, the plots and the info box are of one run, with the sidebar set
  to the last run's settings. A fit replaces the run of the
  same settings of its own airfoil only, and a sweep compares the runs of
  the airfoil on screen. The table and the runs plot show the runs of every
  airfoil; the Airfoil column's filter narrows them to one.
- An airfoil is called by its file, not by the first line of the file: a
  file is named after its airfoil, while the first line says anything
  about it (`as5045.dat` begins "AS5045 (15%) | Ref: http://..."). The file
  name stands in the Data section, the Airfoil column, the statuses and the
  report's title; the first line is in the Data section's tooltip and
  under the report's title, and stays the first line of the files written. An
  airfoil made by New NACA airfoil is `naca2412`; a pasted one, without a
  file, is called by its first line.
- Batch conversion keeps every finished fit in the project, on its
  airfoil, beside the file it writes (a fit that missed its tolerance writes
  no file and is kept too), so a batch can be sorted, filtered and looked
  through in the explorer and saved as a project. Of a tolerance search a
  batch keeps one fit, the one it ended on (within the tolerance, or else
  the closest), in a folder that says how many fits the search took, so
  the project does not grow by every fit of every file. A search run from
  the sidebar or in a sweep keeps all its fits.
- The window is laid out as the Logbook design has it: the settings
  column at the left, the sheet (the airfoil's title row with the Export
  icon, the profile and the strip of plot toggles) with the report column
  at its right, and the project explorer as a log across the full width
  under them, past a rule that can be dragged. In windows too narrow for
  the report column (below about 1262 wide) its Report and Points are tabs
  of the sheet's title row. The least window is 880 x 420.
- The report column's Points tab has the tables of points:
  Data (the points of the airfoil on screen as it is
  loaded, with the decimals of its file) and Control points (those of
  the fit on screen, a table a section, with the 12 decimals a spline
  file has). The copy glyph in the column's tab row
  (not a button under it) puts the table on the clipboard, tab separated,
  so it pastes into a spreadsheet as cells, and shows a check for a
  moment. A click selects a
  cell of such a table, a Shift-click the block from the first selected
  cell to that one, a click beside the columns the row, Ctrl+A all, and
  Ctrl+C copies what is selected. In the run table Ctrl+C copies the
  selected runs under the heads of their columns. The values elsewhere
  (the info box, the result, the report with its junctions, the status
  line) are text that is selected with the pointer and copied with
  Ctrl+C; in the window of a file's mistakes Ctrl+C copies the row shown
  in the preview. The tab is kept
  between sessions.
- A project that takes longer than a second to open or to save does so
  behind a progress bar with Cancel, the window drawn ten times a second
  meanwhile. A cancelled save writes no file and changes none; the file
  is of the project as it was when the saving began.
- Project files are format 3.0.0 (spec section 15), written on every
  save. Release 0.2 and the Python version do not open them and say to
  update; files of formats 1 and 2 (Python's, releases 0.1 and 0.2) are
  imported once on opening. What differs from format 2 and release 0.2:
  - The file nests as the project does: an airfoil holds its points (one
    flat list), its runs and its searches, a search its fits. There are no
    ids; run and search numbers are the ids and are never given again,
    also after reopening (the counters `next_run` and `next_search` are in
    the file). One compact record per line: the 96 MB library is 56.6 MB
    and opens in 1.6 s, as format 2 did, and saves in 0.6 s, where it took
    4.2 s; AG 25 is 36 MB, from 104.
  - Each run stores the settings as set and the cut it was fitted on
    (above); it is drawn, and its report measured, on its own sections,
    not on the airfoil's last split, so runs of different section counts
    live side by side. Direct LSQ runs show the continuity they have (C2
    for a G2 setting, C0 at a corner), where the table showed G2.
  - A refit replaces the run, or search, of the same airfoil, cut and
    settings as far as they change the fit (the continuity compared as
    fitted on the cut; the smallest knot gap only with free knots; Bézier
    and the target only with a tolerance), and keeps its number and its
    place.
  - Deleting the fit a search ended on keeps the search, which then shows
    its last fit, and Restore brings both back; the file no longer points
    at a run that is gone. The fits of a search take its date. The fitting
    library's message of each fit and a search's deviation are kept.
  - A run's report also keeps where its largest deviation is, as the
    index of that point among the airfoil's points (its x and its side, by
    the leading edge, follow from them), and how many inflections the
    curvature has. Reports of older files have neither: nothing is measured
    again on import, and the window measures them when the run is shown.
  - Left out where they are their default: open-uniform knots, the RMS
    error equal to the error, iteration numbers 1, 2, ..., a fit's settings
    equal to its search's, and what a report repeats of the fit (counts,
    degree, tolerance, precision floor, which a Python-era report may get
    back changed in its last digit). Every float reopens bit for bit.
  - Read strictly: a fractional integer, an unknown name, a key given
    twice, a number taken twice, a bad cut, a search without fits or one
    that ended on a fit it does not hold is an error naming its place,
    never a silent default. Older files are still repaired on import, now
    with the repairs in the status line: runs naming a missing search,
    searches without runs, numbers given twice, an unknown continuity, a
    cut the file does not tell.
  - Dates carry their UTC offset and microseconds, and the Date column
    sorts by the instant; imported dates keep their text. `app` and
    `platform` name the last application to save the file. A file without
    a version is format 1.0.0, as the spec says (release 0.2 took 2.0.0).
  - Saving streams the file: on the desktop to a temporary file that
    takes the project's place at the end, in Chrome and Edge to the file's
    writable stream, elsewhere to a download offered when it is whole; the
    whole text is never held, and a cancelled save leaves the file as it
    was. In the browser a project must be UTF-8, as on the desktop.
  - Saving over a file of format 1 or 2 asks once: "<file> was saved by an
    older version. Saving converts it to format 3, which versions before
    0.3 cannot open." Convert, Save as... (the old file stays) or Cancel.
  - Adding an airfoil, and removing one without runs, are changes that New
    project and Open ask to save. Smoothing values of older projects' runs
    are kept as they were written. The view (the airfoil and run on
    screen) and the airfoils' source paths are not saved.
- The run table lays its rows out when the runs, the filters or the sorting
  change instead of on every frame, and writing a project no longer expands
  every number to 800 digits to look for a rounding tie: a project of
  12 000 runs draws in under 10 ms a frame.
- The run table is one grid for both views, rows and pivoted, that lays
  out only the cells in view along both axes: with a project of 12,407
  runs either view adds 0.3 ms to a frame, where the rows added 4.5 ms and
  the pivoted table 240 ms. Pivoted, the wheel scrolls it sideways where
  all its rows show (it did nothing there without Shift). A selected run
  is in the selection grey and the run under the pointer in the hover
  grey in both views (as rows the selection was the grey of selected text
  and the hover brighter than it), both scroll bars page on a click
  beside the handle, and Delete deletes the selected runs pivoted too.
- The run table's box is as tall as its pivoted view needs (a row per
  column), pivoted or not, instead of filling the panel and standing half
  empty when pivoted. The buttons stay at the panel's end, and one info
  box between the table and them takes the place of the run details: the
  airfoil's name as its title, what the airfoil's file says of it, then
  the facts of the selected run, each with its label (the optimizer too,
  which was the details' title). The empty table's hint stands beside the
  row names when pivoted, not over them.
- Fit spline is the last control of the settings column and stays there,
  under Live preview and a plan line that says what it will do ("Fit 2 ×
  25 control points, degree 5, G3.", "23 fits: control points 8 to 30,
  degree 5, 2 sections, G3." with every setting the sweep's fits use and
  how many the sweep leaves out, "6 tolerance searches: ..." where each
  step is a search, "Tolerance search: the fewest control points, from 6,
  ...") or what the running fit does;
  Python's button moved up with every fit and said nothing before a sweep.
  While a fit runs, Cancel takes its place with how far it is ("12
  evaluations", "searching, fit 4", "5 of 23", a sweep's share filled in
  ink); Esc cancels too.
- The settings column has the sections Goal, Curve and Solver under the
  Airfoil block, each opening and closing (remembered), a closed one
  saying its values; the Advanced section is gone (Per junction is in
  Curve, Smoothing and Optimize positions in Solver), and with it its "N
  changed" badge. Every control fills one control column, so all end on
  one right edge; the trailing slot holds only sweep icons, and a swept
  setting reads "[start] to [end]". A state line under the column's head
  says how the fields stand to the shown run, or to the tolerance search
  the shown run is a fit of ("Differs from run 9 in degree and
  smoothing", "Same as search 4"; a swept field always differs), and a
  tick marks each such field, saying what the run used on hover.
- Continuity and Type are one matrix, G0 to G3 over C0 to C3: a cell sets
  the order and the kind together (Direct LSQ dims the G row). The Per
  junction text field is a chain of the sections with a chip a junction
  (its continuity, its place under it); a chip sets the junction apart or
  back to Continuity, so the setting always holds one valid entry a
  junction (the wrong count or an unknown entry can no longer be typed).
  An entry that is Continuity's follows Continuity, and a new section
  count keeps the entries of the junctions that stay; a run's settings
  loaded keep the run's entries as they were. A junction that Corners
  joins with G0 shows G0 (in pencil, the tooltip saying why), where
  Python's text field showed only the setting. A per-junction text kept
  from before that the chain cannot show is dropped on start, not left
  to block every fit.
- Auto has a row of its own under the tolerance field, which then shows
  the derived value in pencil, with a note saying where it comes from:
  one unit of the file's last decimal, the noise of the points, or one
  millionth of the airfoil's size.
- The facts of a run say what its curve is, where they said its settings:
  Continuity is the continuity at each junction of the fitted curve, G0
  where a junction sat on a corner (the setting, G3, was shown there,
  beside "Corners G0" whether a corner was found or not), and is left out
  for a curve of one section; G0 at corners says whether corners were
  looked for; Control points reads as in the sidebar ("2 × 7"); a
  tolerance has its target beside it; and the solver's RMS error shows
  only for a run without a report, not as a second number beside the RMS
  deviation.
- The run table has one Control points column: per section, of the fit
  (a search: of the fit it ended on). Python showed the count as set (for
  a tolerance run, its start count) and the fitted count of the whole
  curve in a second column, Fitted control points, which is gone.
- A tolerance can limit the largest deviation (as in Python) or the RMS
  deviation: Target in the sidebar, under Goal. The field below is named
  for it, and the search, the report ("RMS tolerance"), the plan line over
  Fit spline, the run table's Target column and the runs plot's tolerance
  line follow it. The deviation overlay draws its tolerance line only for
  the largest deviation, a bound for every point. Projects record each
  run's target (`tolerance_metric`), and batch file names an RMS one
  (`.rms`).
- A tolerance search runs until a fit meets the tolerance, up to 200 fits
  (Python: 40 rounds) or as many control points as a section's points
  allow; one that ends without meeting it keeps the closest fit and names
  where that fit is farthest from the data. There is no rule that stops a
  search whose deviation stays level: fresh fits stay level for many counts
  and then drop (Darkstar tip at 1e-5, smoothing 1e-7: about 3e-5 from 19
  to 57 control points, within the tolerance at 64), so such a rule ended
  searches that would have met it. Esc cancels a search that takes too
  long and keeps the closest fit so far.
- With sections of different counts the control-point readout gives the
  curve's count, each junction point once, as the status text and the runs
  plot do; Python added the sections' counts, so it read 13 where the status
  said 12.
- The runs plot plots any column against any other (only the result
  columns were offered for y): its Y axis choice stands first and lists
  every column, and a column of text is drawn by its values as labels. Along x
  there is also Sorted: the runs one after the other in the order of their
  y values, which shows how a result is spread over a project's runs.
- The main plot keeps its view when another airfoil takes the place of
  the one on screen, zoomed in or not, so the airfoils of a project show
  one after the other in the same frame; the autoscale button or a
  double-click fits the one on screen. An empty plot fits its airfoil.
- A point in the runs plot names its run on hover, and a click selects that
  run, shows its fit and scrolls its row into view (in Python the points
  did nothing): after a tolerance search, click any count to see that fit
  (its search opens to show the run).
- While a tolerance search runs, the runs plot follows it: a point per
  finished fit (control points against max deviation), the latest one
  marked, under the tolerance line. Python showed the search's runs only
  at its end.
- The runs plot draws the tolerance as a dashed line when its y axis is the
  metric the tolerance limits and every plotted run belongs to a search of
  the same tolerance (or is a tolerance run of an older project).
- The run table has no Error column. Python's Error was the solver's error
  for a fixed-count run and the largest deviation for a tolerance run, so
  it compared different things; the runs are compared by Max deviation and
  RMS deviation. The runs plot plots the RMS deviation by default, a number
  in the filter (">1e-5") compares it, and the solver's error is called
  RMS error wherever it shows (status bar, convergence plot, run details).
- A Curvature points toggle beside Curvature comb marks on the curve the
  curvature extrema the fit report counts, each a dot in its section's comb
  colour, and the inflections (where the curvature changes sign, as on a
  reflexed or concave surface), each a ring in that colour (kept between
  sessions); Python only gave the number of extrema.
- Every plot autoscales as pyqtgraph's do: it follows its data until you
  zoom or pan; then a button in its lower left corner (the corners of a
  frame, where pyqtgraph shows "A") or a double-click shows all the data
  again and follows it. Before, a double-click only set the airfoil and
  runs plots to follow without fitting them, so only the convergence and
  shape plots rescaled.
- Ctrl+Enter fits (also from a field you are typing in: the typed value
  counts), Esc cancels a running fit; Python had no keys for either.
- The sidebar hides to a rail (the chevron in its head, View > Sidebar or
  Ctrl+B), the explorer's log to the status line (Ctrl+Shift+E); the
  sidebar's width, the log's height, the report column's width and what is
  shown are kept between sessions.
- The log shows its runs as Rows, Pivot or Chart (the runs plot), chosen
  in its top row and kept between sessions.
- Unsaved changes (runs, and airfoils added or removed), replacing a
  project file and deleting runs ask in a dialog of the app, in its theme,
  instead of the system's message box; the question about unsaved changes
  is titled `Unsaved changes` and says `Changes that are not saved are
  lost.`
- The fit report is not a window: the report column shows the report of
  the shown run, the selected search or the fit running, in groups
  (Deviation, Fairness, Junctions, Curve, Shape with the thickness and
  camber chart, Solver with the convergence chart first); Deviation and
  Solver start open and each group's state is kept between sessions. View
  > Fit report or Ctrl+R shows it, also without a fit (the report then
  says how to make one, where the spec has the status `No fitted
  spline.`). The copy glyph in its tab row puts the
  report on the clipboard as tab separated text, which pastes into a
  spreadsheet as cells.
- The empty window says how to start: in place of the profile, "Start
  with an airfoil" over buttons for the three ways (Open, Paste, New NACA,
  each with its key), the drop line and up to five recent files with their
  folders, which the keys 1 to 5 open; the empty run table says what it
  will hold.
- A fit that missed its tolerance says so in the report's verdict, after
  a lamp, and its Tolerance row reads "not met" in the warning colour; in
  a narrow window the short verdict stands in the sheet's title row.
- Curve and Control polygon toggles show and hide the fitted curve and its
  control polygon (Python always drew both), so the data, the comb or the
  deviation can be looked at alone. The Curve toggle's settings set how
  many points each section is drawn through (1000 unless set), for a
  smooth curve when zoomed in far. The toggles are the profile's legend,
  one row under it, each with a swatch of what it draws; where their names
  do not all fit, every one shows its swatch alone (its name in its
  tooltip).
- The profile (the main plot) is drawn as the Logbook design has it: no
  box, the axis titles x/c and y/c level in the left gutter, one level of
  ticks pointing out, a chain line along the chord, and a tick and a chip
  ("G3", "G0, corner") at every junction, its measured jumps in its
  tooltip. The comb is compressed (`r asinh(v / r)`, as the trace is)
  and at an automatic scale by default, its median tooth 8 points at any
  zoom; Linear and Fixed (0.05 chord for each unit of the quantity) give
  Python's comb, and Fixed with the compressed law fixes its reference at
  1, so one value draws one tooth in every run. The deviation is at an
  automatic scale by default (the tolerance, else the largest deviation,
  is 14 points at any zoom, and the tolerance line stands that far out);
  Fixed is Python's ×100. Once a fit is shown, the deviation, the
  tolerance line, the key and the worst point all judge it against its own
  tolerance, not the one typed for the next fit; the sidebar's tolerance
  draws the line only before the first fit and while fitting (Python's
  line always followed the sidebar). A key in a
  corner of the plot says which scales are in use. The worst point has a
  target; a missed tolerance shows it with its callout ("Max deviation
  1.69e-05, 17 times the tolerance") whatever else is on. The pointer
  reads out the data point under it, with its deviation, and a click
  selects it in the Points tab; rows selected there are ringed on the
  profile. A cancelled run's curve is long-dashed, as a running fit's is.
  F6 or a click gives the profile the keys: arrows pan, + and - zoom, 0
  autoscales; the window's keys (Delete, undo, paste) keep working. The
  plot's toggles are disabled while there is no curve to draw on; their
  arrows still open the settings.
- Under the profile, the trace (Python had none): the outline unrolled
  from the upper trailing edge round the nose to the lower one, spaced as
  the comb's teeth are (half arc length, half turning, so the nose has
  room), in two channels. The deviation channel draws each data point's
  signed distance from the curve as a stem inside the corridor of the
  run's tolerance, over the data's rounding, alert beyond it, with the
  worst one's tag; the curvature channel the comb's quantity on the
  comb's compressed law, in the sections' colours, with the junctions,
  the curvature points and, before a fit or on request, each data
  point's own curvature. The side names under it zoom to the upper side,
  the nose or the lower side; the pointer reads out the point under it
  and rings it on the profile. While a fit runs it shows each step (in
  pencil: alert marks a miss only once the run has ended). The
  curvature channel's title chooses the quantity, the comb's. View
  > Trace turns its channels on and off; where the window has no room it
  is a tab of the sheet's title row.
- A fit that fails clears the curve from the profile and says "Failed"
  in the verdict, with the error, until another run is shown or a fit
  starts, so the profile and the report never show an older run as the
  result of the failed fit; meanwhile no run is shown, so Export and
  Save act on none (Python redrew the previous fit). The status line
  says "The fit failed: ..." (Python: "Fitting error: ...").
- The plot toggles (Curve, Control polygon, Knots, Curvature comb,
  Curvature points, Deviation, with their settings: the comb's law and
  scale and the deviation's scale too), the trace's channels and its
  data curvature option,
  Live preview, the convergence axes and the runs plot's columns are kept
  between sessions, and so are the sidebar's fit settings (sweeps start
  off).
- Failures (a file not found, a fit that failed, a save that failed) show
  in the status bar in the error colour, as the error chime plays.
- The explorer keeps the column order you drag its headers into between
  sessions (Python started from the default order every time).
- Each run of a tolerance search keeps the loss history and the time of
  its own fit, as the run would alone; Python kept the history from the
  search's start in each, which made a project several megabytes per
  search.
- The runs plot ticks only whole numbers when every run's x value is one
  (control points, sections, degree); pyqtgraph also ticked 25.2, 25.4, ...
- A search that misses its tolerance ends its status with its own message
  ("Tolerance not reached: ..."); Python put "Solver did not converge:"
  before it, though every fit of the search converged.
- A tolerance fit of a section with too few points names the section and
  the counts ("Section 1 has 4 points, too few for its end conditions: they
  need 6 control points, so at least 7 points.").
- Enter in a dialog presses its accept button (or the push button that has
  the focus). In the Python window the segmented choices were push buttons
  that took the default: Enter chose "Closed" in New NACA airfoil and "mm"
  in Export CAD, and reset Scrolling and zooming.
- Library features nothing used (tangent end conditions, averaged knots, knot
  insertion, the second airfoil reader, all-finite-difference Jacobians) and the
  retired settings (`smoothing_factor`, `early_stop_patience`,
  `relative_tolerance`, `custom_parameters`) are gone; projects that hold
  them still open.

The GUI follows the **Logbook** design language,
[docs/design-language.md](docs/design-language.md).

## License

GPL-3.0-or-later
