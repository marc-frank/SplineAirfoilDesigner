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
- **Whole-chain fitting**: the sections are fitted to all points at once.
  Each point stays on its section and slides along it as the curve fits it;
  a point two sections share is their junction, the end of the one and the
  start of the other. With Optimize positions the junction is fitted to
  that point instead of passing through it.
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
- The page asks before it is closed with unsaved runs, works offline after
  one visit, and can be installed as an app. It carries Selawik (Microsoft's
  open stand-in for Segoe UI) and Cascadia Mono, both under the SIL Open Font
  License, so it looks as on Windows.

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
report = fit.measure(points)     # deviation, curvature, junctions, LE radius,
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
| `smoothest_through(points, count)` | At least `count` points on the smoothest curve through a few |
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
  version was 2.0.0); project files record it as `app_version`.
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
  - A run saves the continuity it was fitted with
    (`SplineConfig::as_fitted`), not the one set: G0 for two sections at a
    sharp nose, per junction with more (`G3, G0, G3` for four), beside
    `split_at_corners`, which says that corners were looked for. So the
    table's Continuity column says and filters what a curve is, and the
    sidebar keeps what was set for the next airfoil; loading such a run's
    settings (also by opening a project, whose last run's settings show)
    sets the sidebar to what the run saved. Runs of projects written
    before saved their settings: they are brought to this when read, from
    the cut their airfoil is kept with.
  - A section that ends at a corner takes of the control-point count what
    its points determine: one fewer than it has, and at least what its
    ends need. With fewer points than that needs, it is fitted to its
    points and more on the smoothest curve through them
    (`corners::smoothest_through`). A tolerance search raises the count as
    far as the other sections' points allow.
  - Spline files name every junction as it is joined (`G0`), and batch
    file names say `no-corners` when corners are left alone.
  - Project files and settings written without `split_at_corners` are
    read as they were made, without it; an airfoil with corners looked
    for also stores which junctions are corners (`corner_junctions`) and
    which junction of the section count each is (`layout_junctions`,
    `layout_sections`). Earlier versions of this application cut the
    outline at every corner themselves, one section more for each beside
    the count's junctions (`section_points` then held the points a section
    beside a corner had to have): an airfoil of such a project keeps its
    cut and shows its runs as they were fitted, until it is fitted again.
- A geometric junction is written so that neither section is the reference
  (`constraints.rs`): both are reparameterized towards each other by the
  same amounts. They are the same junctions, but listing the points from
  the other end now only changes signs of the junction's parameters, so a
  fit does not depend on the direction of its points and a symmetric
  outline gets a symmetric curve without a rule for it (NACA 0010, G3, 25
  control points a side, the default smoothing: control points mirror
  within 3.4e-12; with one section the reference, 1e-7 at the smoothing of
  that time). With a smoothing below about 1e-15 a G3 fit of a symmetric
  outline can still come out lopsided (5.4e-7 at 1e-15, 2.2e-2 at 1e-16,
  2.9e-2 without smoothing; 8e-10 at 1e-14): there the points no longer
  decide the curve (its RMS error, 1.6e-7 to 2.2e-7, is below the
  rounding of the points to 1e-6), and the solver, on its way through
  hundreds to thousands of steps, turns to one side. So does a fit whose
  symmetric form is unstable: a symmetric wedge in four sections, G1,
  ends 7.7e-8 off its mirror image in its control points with the
  junctions pinned and 5.3e-7 with them fitted (G2 and G3 within 1e-8),
  rounding of about 1e-12 after ten evaluations growing about twofold
  each evaluation.
- Nothing at a junction is taken from one section's side. The point two
  sections share has its integer as its parameter, no unknown, and is a
  point of both sections (in the fit, in the knot gaps, insertions and
  removals of a tolerance search and in the per-section deviation of the
  report); the other points' parameters are unknowns of their own section,
  spread between its ends. In the source that point's parameter was an
  unknown, its column the derivative of the section starting there, and
  one normalization spread all parameters over the whole chain, so points
  crossed into the next section and a fit listed from the other end
  differed (NACA 2412, two sections of 25 control points, G1 to G3, pinned
  or fitted junction: control points 5.6e-9 to 1.9e-6 apart, now 1e-12 to
  3e-11; a wedge in four sections, G3: control points 1.2e-2 off its
  mirror image, now 3e-10 pinned and 8e-9 fitted). The reference fit
  took 39 evaluations for Python's 33 (31 with the junction point's
  parameter free); it takes 32 since the smoothing weighs the curve's
  bending (below).
- A parametric junction (C1 to C3, and every junction of Direct LSQ) is
  the join of one curve over the points' parameter, cut where the
  sections meet: `C_a^(r)(1) / T_a^r = C_b^(r)(0) / T_b^r` with
  `T_s = Σ |ΔD|^e` the interval of section `s`'s points in their
  parameterization (centripetal, `e` = 0.5, for VarPro; Direct LSQ's own),
  the geometric junction with its speed ratio fixed at `T_a / T_b`
  (`constraints.rs`); a geometric junction's speed ratio is pulled
  towards the same `T_a / T_b`. Python equated the derivatives per unit
  of each section's own parameter, which asked the section of the shorter
  interval to cross the junction as fast as the other, so where the cut
  fell shaped the curve, and took the speed ratio of a geometric junction
  from the sections' lengths, which centripetal points do not imply.
  A section whose points all coincide is refused: it takes no interval.
  Python gave it the length 1, in the data's unit, for a geometric
  junction's speed ratio, so such a fit changed with the scale.
  Sections of equal intervals are joined as before, and reversing the
  points asks for the same curve. NACA 2412 cut at points 70 and 80 (15,
  8 and 15 control points, the nose section 1/19 as long as the upper
  one), VarPro: RMS 7.48e-6, 8.08e-6, 6.63e-6 at C1, C2, C3, now 3.39e-6,
  3.48e-6, 3.64e-6 (4.85e-6, 5.26e-6, 5.70e-6 with the lengths' ratio);
  Direct LSQ, centripetal: 4.90e-5, 5.43e-5, 7.70e-5 (6.42e-5, 2.17e-4,
  3.35e-4 with the lengths' ratio). The reference Direct LSQ C2 fit is
  1.893e-5, max deviation 4.313e-5, RMS deviation 8.747e-6 (Python
  1.897e-5, 4.722e-5, 8.807e-6).
- A junction between sections that share no point (the library and the
  Python module take such chains; the application always cuts at a
  point) is fitted, pinned or not (`ChainConstraints`): there is no data
  point on it to pin it to. Python pinned it to the last point of the
  ending section and evaluated that point on the next one, so listed the
  other way round the other section's first point was the reference
  (NACA 2412 cut as points `[..80]` and `[80..]`, G2: pinned at
  (4.1e-5, 3.49e-3) one way and (0, 0) the other, control points 1.0e-2
  apart). Both end points now start half a step off the junction, each
  on its own section (`chain_parameters`).
- Open uniform knots are mirror-exact (`open_uniform_knots`): the upper
  half is `i / m` and each lower knot `1 -` its mirror image, so the
  vector reversed is itself bit for bit. Python's `i * (1 / m)` left a
  knot an ulp off its mirror image for most counts.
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
- Direct LSQ solves for the control points' offsets from the data
  centroid, and a fairing term, the chain's bending at a weight of 1e-15
  (in the Smoothing weight's units), takes the place of Python's ridge
  `1e-10·|P|²`. The ridge pulled the control points towards the
  coordinate origin: NACA 2412 moved by 1e5 gave control points 1.05e-5
  apart, now 3.1e-11; with more control points than the points determine
  (30 to 21 points a side) a shift of 1 moved the curve by 0.10, and the
  curve left the airfoil by 2.2e-3 between the points. Of the curves that
  fit the points equally well the fit now takes the one that bends least
  (7.2e-5 from the airfoil), whatever the points' position and direction
  (to the rounding of a solve the points leave ill-conditioned: 4e-8 at
  worst for the points moved by 1e5 or reversed).
  A fit the points determine changes by less than 1e-6 of its RMS (the
  reference C2 fit by 4e-10). A chain of degree 1, which does not bend,
  takes the one that stretches least (weight 1e-11): control points the
  points leave open lie on the line between their neighbours, 1.46e-3
  from the airfoil at 30 control points to 21 points a side, where the
  smallest offsets dipped towards the centroid, 2e-2. Counts the points do
  not determine are fitted rather than refused: Direct LSQ is the method
  that always gives a curve from one solve.
- The KKT solver (`KktSolver`) scales every constraint row to unit norm
  before its regularity test, its LU and its fallback, and scales the
  multipliers back. A G3 row's entries grow as the cube of the control
  points, so Python's unscaled matrix had a condition number of 5.5e7 at
  25 control points a section and 3.0e9 at 60 (NACA 2412), 1.3e2 and
  1.8e2 with the rows scaled, and its pivots could fail the test on a
  regular problem. A singular system is solved on the null space of the
  constraints, at the smallest norm of the control points' offsets from
  the data centroid. Python's pseudo-inverse of the whole matrix gives the
  same offsets where the constraints are consistent (the norm of the
  multipliers does not pull on them) and differs only where they
  conflict; its fault was that its cutoff, like the regularity test, was
  relative to the unscaled rows. The fallback's factorizations are
  rank-revealing QR (complete orthogonal decompositions), not an SVD:
  nalgebra's SVD came back wrong without an error on such a matrix (a
  degree-1 fit with more control points than points), and the fit was no
  minimizer and moved by 1.6e-3 with the listing.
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
- A deviation whisker runs on the line from the point's foot to the point.
  Where the foot is a junction, it is on both sections, and its side is
  that of both; Python took the first-listed section's normal, so at a
  corner the whisker pointed along one section's normal, another one when
  the points were listed the other way, and reached the point in neither.
  Beyond an open end of the chain it now reaches the point too.
- The live deviation searches the foot points on each step's curve instead
  of refining the previous step's: the solver's steps move a point's
  parameter anywhere on the curve, and the refined feet then joined points to
  the wrong part of it (whiskers across the airfoil).
- The Smoothing weight weighs the chain's parametric bending as one
  curve, `Σ_s (T/T_s)³ ∫|C_s''|² du` with `T_s` the interval of section
  `s`'s points in their centripetal parameterization and `T` the chain's
  (`problem::bending_weights`): the same for the same curve on any knots
  and at any count, and cut anywhere the points' parameters are in step
  with their measure. It is parametric, as Python's was: it measures how
  the curve is run as well as its shape, equals `L³ ∫κ² ds` only at a
  steady speed, and the fit, which moves the points' parameters, lowers it
  mostly by running the curve more evenly (NACA 2412, two sections of 25,
  G2: the default smoothing lowers it 45 times from the fit without
  smoothing, RMS 1.64e-7 to 8.79e-7, the geometric bending the same to
  five digits). Python divided each section's
  `∫|C''|² du` by the trace of its matrix, a property of the knots, so the
  weight acted per knot span (per unit of smoothing 8.3e-4 at 8 control
  points, 8.3e-6 at 25, 8.8e-7 at 60 on NACA 2412) and per section length
  cubed, and free knots lowered the penalty by packing onto the gap floor
  without changing the curve (NACA 0012, two sections of 12, G2: both
  sections' first knots at 0.05, 0.10, 0.15, RMS 5.04e-7 against 4.55e-7
  on uniform knots; now none on the floor, 2.76e-7 against 2.94e-7). The
  weight now has no unit and means the same at any scale, knots and
  control-point count. It weighs the bending against the mean
  squared distance of the points (the penalty times the point count),
  where Python weighed it against their sum, so more points of the same
  outline turned the smoothing down: NACA 2412, G3, 15 control points, 81
  and 161 points a side (the parameter's midpoints interleaved), curves
  2.6e-6 apart in Python's way, 4.1e-8 now. The reported errors and the
  loss history stay per point (RMS and maximum distance), without the
  penalty. Its default 5e-12 is the 1-2-5 value nearest the one that
  gives the default fit (25 control points, G3, 161 points) of NACA 0012
  and 2412 the bending weight Python's 1e-3 gave it (6.46e-12); the
  library's tolerance search takes 5e-16 for Python's 1e-7. Smoothing
  values quoted in this list from earlier measurements are of Python's
  weight. The window keeps the sidebar's weight under a new name, so a
  smoothing kept by an earlier version is not read; project files keep the
  weights their runs were fitted with, of Python's kind.
  - The reference fit is 8.889e-7 in 32 evaluations (Python 8.978e-7 in
    33), max deviation 4.509e-6 (Python 4.587e-6).
  - The reference tolerance search (1e-6, G2, free knots) ends at 9 and
    10 control points after 8 refits, max deviation 9.32e-7 (Python 11
    and 11 after 9, 7.93e-7); on uniform knots at 11 and 12 (19 and 18
    with the old penalty, which weighed the bending far more at few
    control points).
  - A short section's bending counts like any part of the curve's, where
    the trace all but exempted it: the three-point face of a cut nose,
    between two corners, is flattened by 5.2e-5 at its middle point by the
    default smoothing (1.1e-6 before), and fits of few control points are
    smoothed far less than before (Saratov at 8: RMS 1.6e-4, was 2.9e-4).
- A free-knot fit has no preferred end. The penalty's square root is its
  own quadrature, a row of weighted second derivatives at every Gauss node
  of every knot span, from which the penalty matrix is built too; Python
  took its Cholesky factor, which is triangular in the order of the control
  points, so the points listed the other way ran another model once the
  knots moved. The knot columns of the Jacobian are exact, the derivatives
  of the basis, the penalty rows and the junction rows passed through the
  same KKT sensitivity as the other columns; Python took forward
  differences of fresh solves, a step in the direction the points run, whose
  rounding differed between mirror-image knots and stopped fits early. A
  symmetric outline now gets mirror-image free knots and control points
  (NACA 0012, 21 and 31 points a side, 7 and 8 control points: 1e-12 to
  3e-10 apart, were 2.3e-6 to 0.29; at 81 points a side a G3 fit can
  still stop lopsided in a flat valley above the symmetric fit, spec 8.11), and a
  cambered one the same fit from either end (NACA 2412, 15 of the same 16
  fits: 3e-12 to 7.9e-9 apart, were 4.8e-7 to 7.2e-5; G3 at 7 control
  points and 31 points a side, in a flat valley, 3.9e-5, and with the
  junction fitted at 21 a side 1.2e-5, as far as the same points moved
  by a quarter end from the first, 5.8e-6: rounding grown along a flat
  valley, spec 8.11). The fits follow flat valleys to the optimizer's own
  test instead of stopping on the noise: more evaluations (25 control
  points a side: 1111 to 2566, were 49 to 422), each a third to a fourth
  of the time, and lower errors (NACA 2412 at 25: RMS 2.46e-7 to 2.57e-7,
  were 3.06e-7 to 3.43e-7).
- The library's tolerance search (`fit_to_tolerance`, also in the Python
  module) has no section order, and a tie in it is a tie. It lowers the
  counts, or removes free knots, in rounds from one common fit: every
  section tries a step down, the trial of least deviation is kept, and
  trials tied with it (deviations within 1e-4 of each other, what the
  fits' stopping test resolves) are taken together, the search ending if
  together they miss the tolerance.
  Free knots go into every span tied for the worst deviation, one knot per
  peak of the deviation (neighbouring tied points are one peak, at their
  middle), tied knots are removed together, and a point on a knot is in
  both its spans. Python lowered section 0 as far as the tolerance allowed
  before it tried section 1, and broke ties by index, so a symmetric
  outline got a lopsided result that changed sides with the listing (NACA
  0012, 61 points a side, G3, 1e-5: 6 and 8 control points on uniform
  knots, now 8 and 8; free knots 6 and 7, now 7 and 7 with mirror-image
  knots; one section holding both surfaces, 1e-4: 10 control points, every
  interior knot on one surface, now 8 with mirror-image knots and a lower
  deviation, 2.35e-5 against 2.49e-5). More control points in all can be
  the price: a symmetric search stops where the symmetric step misses the
  tolerance. A tied group is inserted or removed in one round, so a round
  can add or remove more than one knot. The search is as symmetric as its
  fits and no more: where rounding turns a fit of a symmetric outline to
  one side (G1 to G3 junctions at the search's weak smoothing, spec 8.11),
  the search goes on from it (NACA 0012, two sections, G3, uniform knots,
  2e-6: 9 and 7 control points, the 9 on the surface listed first, as the
  warm-started fit at 9 and 9 is 1.22e-6 off one surface and 6.79e-7 the
  other).
- Tolerance fits use the sidebar's Smoothing weight (Python used a fixed
  1e-7 and greyed the field out), and it can be swept in tolerance mode.
  Project files are format 1.1.0; tolerance runs of older files are loaded
  with the 1e-7 they were fitted with.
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
  settings replaces it. Project files are format 1.2.0: searches are under
  `tolerance_searches`, each run names its search (`search`); readers of
  format 1.0 see the runs as plain fixed-count runs.
- A project holds several airfoils, where Python's held one. Opening,
  pasting or creating an airfoil adds it to the open project and shows it
  (one the project holds already is shown again, with its latest fit)
  instead of asking about unsaved runs and starting a new project; File >
  New project starts an empty one, and Edit > Remove airfoil from project
  removes the one on screen with its runs (Restore deleted runs brings them
  back). Every run and search names its airfoil: the run table has an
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
  report's title; the first line is in the Data section's tooltip and in
  the explorer's info box, and stays the first line of the files written. An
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
- The explorer has three tables behind tabs under the project's line:
  Runs, Coordinates (the points of the airfoil on screen as it is
  loaded, with the decimals of its file) and Control points (those of
  the fit on screen, a table a section, with the 12 decimals a spline
  file has). The copy glyph at the right end of the line over a table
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
- Project files are format 2.0.0, written on every save: `airfoils` (each
  with an `airfoil_id`), every run and search with its `airfoil`. The copies
  format 1 carried are gone (the airfoil's `sections` and `num_sections`,
  the result's `degree`, the metadata's `format_version`), a list of numbers
  is written on one line and the loss history as three lists, which makes a
  file less than half as large (a project of 1171 runs: 44 MB, from 104).
  Projects of format 1, Python's too, are read; release 0.1.0 and the
  Python version do not open format 2 and say to update.
- The run table lays its rows out when the runs, the filters or the sorting
  change instead of on every frame, and writing a project no longer expands
  every number to 800 digits to look for a rounding tie: a project of
  12 000 runs draws in under 10 ms a frame and saves in about 9 s.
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
- The Fit spline button is at the end of the run bar and stays there: the
  result of a fit (its readouts and the three export buttons) shows above
  it, where Python showed it below and the button moved up with every fit.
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
  for it, and the search, the report ("RMS tolerance"), the readout under
  Fit spline, the run table's Target column and the runs plot's tolerance
  line follow it. The deviation overlay draws its tolerance line only for
  the largest deviation, a bound for every point. Projects and batch file
  names record an RMS target (`tolerance_metric`, `.rms`); others keep the
  layout of format 1.0.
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
  curvature extrema the fit report counts, each a dot in its section's
  comb colour (where the curvature is level at an extremum, at the middle
  of the level, so either direction of travel finds it), and the
  inflections (where the curvature changes sign, as on a reflexed or
  concave surface; on a straight stretch, where rounding flips the sign at
  random or leaves an exact zero, which has no sign, the flip nearest its
  middle, so either direction of travel finds it), each a ring in that
  colour (kept between sessions); Python only gave the number of extrema.
- Curvature extrema are counted along the chain, across every junction
  where the tangent is continuous (G1, C1 and up), and anew after a
  corner (`diagnostics::fairness`, `curvature_extrema`). Python counted
  each section on its own, so a peak on a junction was never counted: the
  NACA 0012 default fit reported 2 extrema for its 3, the leading edge's
  on the junction missing, and the curvature points left out its dot.
  The reference Direct LSQ C2 fit of NACA 2412 reports 9 for Python's 8
  for the same reason. Where the curvature may jump at a knot (every knot
  of a quadratic, a knot of multiplicity degree - 1 or more) both its
  limits are sampled, as at a junction; Python sampled it once, from the
  right, so a quadratic whose curvature rises to a knot, drops there and
  rises again lost those two extrema (a degree-2 G1 fit of NACA 0012 with
  15 control points a section counts 29, 21 sampled once), and an extremum
  at a knot was a sample before it one way and at it the other. A report
  saved earlier, or by Python, has its curvature measures taken again
  when it is shown, so that its count is that of the curvature points.
- The leading edge is looked for along the chain as one curve
  (`airfoil::leading_edge`): a junction belongs to both sections, so a
  leading edge on or beside one is found from both sides of it. On a
  junction whose tangents turn, a sharp nose, the leading-edge radius is 0
  and the report says "sharp" (projects store the number 0); where only the
  tangent goes on (G1, C1) it is the smaller of the two sides' radii, and
  from G2 up the one radius both sides have. A knot inside a curve is read
  the same way, between its two spans, so a leading edge on a vertex of a
  degree-1 curve is sharp (it was infinite, the zero curvature of one
  span). Python took the first-listed
  section's end, so a sharp nose reported a finite radius that depended on
  the direction of the points (a cambered nose of 157.5°: 0.6488 one way,
  1.1005 the other; a symmetric wedge 1050). The leading edge is the zero
  of the distance's derivative, bisected, so the two directions find the
  same point to rounding (2e-9 apart before, Brent's method on the flat
  top of the distance). A top found within rounding of a junction (1e-12
  of its curve's domain) is on the junction: where a smooth top lies
  exactly on a G1 junction, rounding alone decides the side the bisection
  lands on, and the radius was that side's in 45 of 3600 placements of a
  G1 nose. Every top of the distance is refined, and the tops equally far
  to within rounding (1e-12 of the coordinates' size) are all the leading
  edge: Python's first-listed of two mirror-image tops, as on a symmetric
  nose that bulges on both sides of its middle or is flat, tilted the
  chord toward it (NACA 0012, Direct LSQ, G0: camber -0.0258 % one way
  round, +0.0258 % the other; a flat nose ∓4.97 %). The leading edge is
  then where the curve between them crosses the line from the
  trailing-edge midpoint through their middle, on a symmetric outline its
  axis, and the radius the smallest of theirs.
- Thickness and camber are measured along the chord line, as XFOIL
  measures them (`airfoil::thickness_and_camber`): the leading edge is the
  point farthest from the trailing-edge midpoint, the airfoil is moved,
  turned and scaled so the chord from there to that midpoint runs from
  (0, 0) to (1, 0), and the surfaces are split at that leading edge and
  compared at equal x, each surface as seen from the trailing edge (a
  stretch across the chord, as a flat nose, or back toward the leading
  edge is hidden behind the rest; sorted by x it was mixed in by its
  rounding). Python moved and scaled it but did not turn it,
  and took the smallest x as the leading edge, so the measures changed
  with the airfoil's angle: a NACA 2412 fit turned by 1° had a camber of
  -1.563 % at the leading edge, by -3° +5.694 % at 18.7 %. They are now
  the same at any angle, position and scale and in either direction of
  the points (within 2e-13). A camber within rounding of zero (1e-12 of
  the chord), as of a symmetric airfoil, is 0 at 50 % of the chord, the
  middle of a level that is the whole chord: its sign and place were
  those of the largest rounding noise, and moved when the airfoil was
  turned. On a cambered nose the point farthest from
  the trailing edge is a little above the mean line's start (0.0016 on
  NACA 2412), so the chord is turned by a little (0.09°) against the x
  axis, and NACA 2412 reads 1.907 % camber at 41.7 % where Python read
  2.000 % at 40.65 %. The report of a saved fit takes its shape again when
  it is shown, as it does its curvature measures.
- The arc-length table that resampling (`airfoil::resample`, the
  resampled export) and the thickness and camber measures place points by
  has every knot among its samples, and each trapezoid step takes the
  speeds of the span it lies in. Python's steps across a knot where the
  speed jumps (a vertex of a degree-1 curve) averaged two spans' speeds,
  up to 3.8e-4 off on a five-leg polyline, and differently on the two
  sides of a mirror-symmetric one.
- The dκ/ds and d³κ/ds³ combs stay on their side when the points are
  listed the other way, as the κ and d²κ/ds² combs always did: their
  teeth are drawn along the right-hand normal times the orientation of
  the chain (+1 counterclockwise, by its signed area). Listed clockwise,
  the right-hand normal turns round while those two quantities keep their
  sign, so Python drew them on the other side. Counterclockwise (Selig)
  points show them as before. A curve that encloses no area to within
  rounding (a straight line, or an S whose two lobes cancel) has no
  turning sense, and rounding gave its area a sign that was often the same
  both ways round; it counts as counterclockwise when it runs from left to
  right (bottom to top when it runs straight up or down).
- Every plot autoscales as pyqtgraph's do: it follows its data until you
  zoom or pan; then a button in its lower left corner (the corners of a
  frame, where pyqtgraph shows "A") or a double-click shows all the data
  again and follows it. Before, a double-click only set the airfoil and
  runs plots to follow without fitting them, so only the convergence and
  shape plots rescaled.
- Ctrl+Enter fits (also from a field you are typing in: the typed value
  counts), Esc cancels a running fit; Python had no keys for either.
- The sidebar hides to a rail as the explorer does (the chevron on its Data
  caption, View > Sidebar or Ctrl+B), and both panels keep their width and
  whether they are shown between sessions.
- Pivot is a small icon toggle beside Invert and stays on or off between
  sessions.
- Unsaved runs, replacing a project file and deleting runs ask in a dialog
  of the app, in its theme, instead of the system's message box.
- The fit report is not a window: the bottom-left block has tabs for the
  convergence plot, the report and the thickness and camber chart of the
  shown fit (View > Fit report or Ctrl+R picks Report), and the chosen tab
  is kept between sessions. The copy glyph at the right of the tabs puts
  the report on the clipboard as tab separated text, which pastes into a
  spreadsheet as cells.
- The empty window says how to start: the main plot names the ways to load
  an airfoil (with their keys), the empty run table what it will hold.
- A fit that missed its tolerance shows its Max deviation readout in the
  warning colour, with the tolerance in the tooltip.
- Curve and Control polygon toggles show and hide the fitted curve and its
  control polygon (Python always drew both), so the data, the comb or the
  deviation can be looked at alone. The Curve toggle's settings set how
  many points each section is drawn through (1000 unless set), for a
  smooth curve when zoomed in far. The toggles take a second row where
  the plot is too narrow for one.
- The plot toggles (Curve, Control polygon, Knots, Curvature comb,
  Curvature points, Deviation, with their settings),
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
- A library tolerance search (`fit_to_tolerance`, also in the Python
  module) that the limit of control points stops says so, with the
  sections it holds back ("Tolerance not reached: the next refinement
  takes more control points than the limit allows (section 1: 8 of at most
  7)."); Python said no knot span could be refined further. With free
  knots a section's tied knots are inserted together or not at all, so the
  limit can stop a search with room for one control point left.
- Enter in a dialog presses its accept button (or the push button that has
  the focus). In the Python window the segmented choices were push buttons
  that took the default: Enter chose "Closed" in New NACA airfoil and "mm"
  in Export CAD, and reset Scrolling and zooming.
- Library features nothing used (tangent end conditions, averaged knots, knot
  insertion, the second airfoil reader, all-finite-difference Jacobians) and the
  retired settings (`smoothing_factor`, `early_stop_patience`,
  `relative_tolerance`, `custom_parameters`) are gone; projects that hold
  them still open.

The GUI follows the **Loft** design language,
[docs/design-language.md](docs/design-language.md).

## License

GPL-3.0-or-later
