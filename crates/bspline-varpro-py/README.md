# bspline_varpro

The fitting library is also a Python module, `bspline_varpro`, built from
the same Rust code ([`crates/bspline-varpro-py`](https://github.com/marc-frank/SplineAirfoilDesigner/tree/main/crates/bspline-varpro-py)).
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
                                 # inflections, junctions (with the size of
                                 # the curvature and its slope there), LE
                                 # radius, max thickness and camber
fit.export("naca2412.step", scale=100.0, units="mm", merge=True)
```

| Function | Does |
|---|---|
| `read_airfoil(path, normalize=False, align=False, correct=True)` | `(name, points, decimals)` of a Selig or Lednicer file, where the file has the points (`align`: turned about the leading edge until the chord is level; `normalize`: moved and scaled to a unit chord from (0, 0)). The mistakes the app finds in a file (points written again, strays after the trailing edge, mistyped or far-off points) are left out, and a `UserWarning` names each with its line (of several points the first, and how many more); `correct=False` keeps every point |
| `naca4(code, n_per_side=81)` | Points of a NACA 4-digit section |
| `split_sections(points, count=2)` | Sections sharing their junction points, as the app cuts an airfoil (where two points tie for a junction, both sections end on a point between them) |
| `corners(points, decimals=None)` | `(index, turn, clear)` of every corner of any ordered points (give the decimals of points turned or scaled after they were rounded) |
| `split_at_corners(points, decimals=None)` | Any ordered points cut at their clear corners, for a `"G0"` fit |
| `smoothest_through(points, count)` | At least `count` points on the smoothest curve through a few |
| `default_tolerance(points, decimals=None, per_chord=False)` | The tolerance the data support, in the units of the points (as `fit` and `fit_to_tolerance` take it) or, with `per_chord`, in chords of the airfoil (as `fit_airfoil` takes it) |
| `fit_airfoil(points, tolerance=None, ...)` | The app's tolerance search with its defaults (`continuity="C3"`, which a mix keeps; `corners=True`: G0 at a junction on a corner of the data; `bezier=True`: one Bézier curve a section, the search starting at `degree` and trying one degree after another for one within the tolerance; `metric="rms"`: the tolerance limits the RMS deviation instead of the largest, `"max"`; `fix_junctions=False`: the junction positions are fitted, as with the app's Optimize positions); a search that misses the tolerance returns its closest fit with `success` false and the search's message. Points in any units, place and tilt; as in the app, its tolerance (by default the data's own), `rms_error`, `max_deviation` and the message's place are in chords of the airfoil |
| `fit(sections, control_points, ...)` | A fit with fixed control-point counts; `initial_parameters` (here and in `fit_to_tolerance`) is where the points start on the curve, one list per section from 0 to 1 or one for the chain from 0 to the number of sections, by default centripetal |
| `fit_to_tolerance(sections, tolerance, ...)` | The library's tolerance search, for any chain of sections: the fewest control points of each section, by itself, with free knots (`knots="uniform"`: evenly spaced), between the `initial_control_points` it starts from and `max_control_points`; a search that misses the tolerance returns its closest fit with `success` false |
| `mix(fits, weights, align=False)` | The fits mixed by weights (at least 0, adding up to 1): each section the weighted sum of the fits' sections, exactly, on the union of their knots (so fits of one degree and section count with different knots mix), each listed in Selig order (counterclockwise) and mixed where it lies, as the app mixes airfoils; with `align`, each placed on its own chord first; a mix of fits joined `C1` to `C3` is joined so too, of `G1` to `G3` fits only the junction point is sure |
| `runs_table(project, parquet)` | Writes the runs table of a project file (any format the app opens) to a Parquet file as File > Export runs as Parquet does, in the log's first order; returns it as a `pyarrow.Table` when pyarrow is installed, else `None` (read the file with `pandas.read_parquet` or `polars.read_parquet`) |

A `Fit` holds `control_points`, `knots`, `degree`, `rms_error`,
`max_deviation`, `success`, `message`, `parameters` (the chain parameter
of every point, of a fit of `fit` or `fit_to_tolerance`; else `None`) and `chord` (the curve's leading
edge, its point farthest from the midpoint of its ends, and that
midpoint), and has `evaluate(u)`, `resample(n)`, `deviations(points)`,
`measure(points)`, `refine(knots)` (the same curve on finer knots, one vector per section), `normalized_and_aligned(points=None)` (the fit and
the points mapped by the one map that puts the curve's chord from (0, 0)
to (1, 0), as the app's Align to curve does) and
`export(path, ...)`;
`deviations` and `measure` are in the units of the points, and `export`'s `scale` multiplies the coordinates (for a fit at
unit chord, the chord in `units`). Files are named by strings or `pathlib` paths. Points come back as NumPy arrays;
Ctrl+C (in a notebook, Interrupt) ends a running fit;
`continuity` is one spec for all junctions (`"G2"`) or one per junction
(`["G2", "C1"]` or `"G2, C1"`);
with `knots="free"`, `min_knot_gap=0.05` is the smallest spacing of the
knots, as a fraction of a section (at most half a section shared evenly
among its knot spans), in all three fitting functions. Tests: `pytest crates/bspline-varpro-py/tests` after
`maturin develop`.
