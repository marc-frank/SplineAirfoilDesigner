# Guide

What SplineAirfoilDesigner does, feature by feature. The
[README](../README.md) gives the short tour; the
[specification](spec.md) states every rule exactly.

## Features

- **Tolerance mode** (VarPro LM): a number of control points whose curve keeps
  its maximum or its RMS orthogonal deviation from the points within a
  tolerance, where one control point fewer misses it, with uniform or free knots as set. The automatic tolerance follows the file's decimals (or the noise
  level of scanned data).
- **Continuity per junction**: geometric G0-G3 or parametric C0-C3, one
  setting for all junctions or a list such as `G2, C1, G3`. C3 is the
  default, as a mix of airfoils keeps it.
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
  point magnified along the normal, live while a fit runs. Deviation also
  shows the dashed tolerance line. Auto and Fixed use the same scale for
  misses as for every other point. Other plots show convergence and compare
  the project's runs along any column.
- **Zoom and pan** the profile and trace with the mouse. Turn the main
  wheel to zoom about the pointer. Use the thumb wheel to pan sideways
  or scroll across the run log.
- **Inspect a point** by clicking or tapping it in the profile, the trace
  or the Points table. All three mark it. Ctrl+C copies the selected values.
  Click blank space or press Esc to clear the selection.
- **Projects**: every fit is kept as a run in a `.splineairfoil` file
  (standard JSON; the `.asfproj` files of Airfoil Spline Fitter open too), each refit of a tolerance search too; the run log filters, sorts
  and lays out the runs as rows, as columns or as a chart, and applies a run's settings. A project holds any
  number of airfoils: each one opened joins it, and the runs of all of them
  compare in one table, which File > Export runs as Parquet writes as a data
  frame for pandas or polars (desktop and Python). Several projects can be
  open at once, each a tab in the bar at the top (Ctrl+Tab switches).
- **Sweeps** of degree, control points, sections and smoothing, and **Fit
  all airfoils** (or the selected ones) of a project, a sweep each where
  one is on; the airfoils of a folder open together and join the project.
- **Mixing** (View > Mixing, Ctrl+2): mix the fits of any number of airfoils of
  a project that share a degree and a number of sections, by weights set
  on a radar chart (equal weights halfway out) or
  typed, with locks and equal shares. The mix is
  exact: its control points are the weighted sum of the fits'. Fits joined
  with C3 mix into a curve that is C3 at its junctions; of fits joined
  with G3 only the junction point is kept (the column says which, and a
  notice under the airfoils names the fits to make again with C3). Spline
  group chooses which fits are mixed: those of one degree, number of
  sections and continuity, so C3 and G3 fits are entries of their own, or
  those of any continuity together. The view
  is laid out as Fitting's: in the left column the radar chart, the
  airfoils mixed with their weights and locks (a chevron chooses the fit
  where an airfoil has several), and the mix's thickness, camber,
  leading-edge radius and junctions; the mix's profile over its sources
  with Fitting's legend strip, where Mixed airfoils hides the sources, and
  its curvature trace, the sources' curvature beside the mix's; under it the
  list of all mixes of the project, where a click opens one again. Each airfoil is mixed as it
  lies, so one that is neither at unit chord nor
  aligned is marked, to be aligned first (Edit > Align). A row, a spoke or a source's line under the
  pointer lights the other two. The name is blended from the airfoils'
  names by weight until you type one. As soon as two airfoils mix, the mix
  is in the project as an airfoil of its own, its run naming the runs it
  was mixed of, and every change goes with it; the column says where it
  is, and Show in project opens it there. The plus over the list adds
  another entry to it, and the one before stays. The list is the log's
  table: it sorts, filters, moves and hides its columns, is pivoted to a
  column a mix to compare them side by side (P), and takes the arrow keys, and several mixes are copied or deleted at once. A click on a mix in
  the list, or Adjust mix (in the report of a stored mix, on its row in
  the log or in Runs), opens it again with its weights and locks; the bin
  over the list, or Delete, deletes it, and Duplicate mix in its
  right-click menu copies it. Where a fit it was mixed of was made again
  or deleted since, the stored mix stays as it was until you click Update
  mix. A mix of aligned airfoils need not have its own nose at (0, 0):
  its report says where it lies (Curve: Nose, Chord length, Chord angle), and
  Align moves it there. Runs > Mix selected airfoils starts a mix of the airfoils
  selected in the log. File's Save fitted airfoil, Save spline and Export
  CAD write the mix, and Undo and Redo step through its changes, in the
  project too, deleted mixes included.
- Reads Selig and Lednicer files in many number formats (decimal commas,
  Fortran exponents, fixed-width columns), keeping the airfoil where the
  file has it, in its units (a drawing in millimetres stays one), and
  drops common file mistakes that make a fit loop: a point far off the
  outline (a line of prose or an end-of-data mark read as a point), a point
  written twice, the outline written twice, stray points after the closing
  trailing edge, and a single mistyped point sticking out of the outline to
  either side.
  Every airfoil opened, dropped or pasted waits in a load window with a
  preview of its points, and a check box, Align to data, that shows it
  with its leading edge at (0, 0) and its trailing edge at (1, 0). A file with
  mistakes lists each with its line and a check box (all checked), crosses out
  the points the checked corrections remove, and loads corrected or as
  read. Several airfoils open at once (several files chosen,
  File > Open folder of airfoils, or files or a folder dropped) in one
  load window that lists them, each with its own corrections, the box
  aligning them all.
- Aligns airfoils and their runs at any time, all of them or those
  selected in the log (its Align icon, Edit, or the row menu): Original
  (as read), Data (the chord of the points from (0, 0) to (1, 0)) or
  Curve (the chord of each run's own curve). The points and curves
  are stored as they were, so Original brings them back exactly, and fits
  are the same whatever the choice. The log's Alignment column says what
  each airfoil and run has.
- Tolerances and measures are in chords of the airfoil, whatever its units,
  place and tilt: 1e-5 means the same on a file in millimetres as at unit
  chord, and a worst point "at x 0.570" is 57 % of the way along the
  chord.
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
