# SplineAirfoilDesigner core: English (en) texts of the application core
# (Fluent): errors, file mistakes, run-log columns, display names, search
# and project messages. Every id starts with "core-". The GUI shows these
# too; the Python module reads them in English.
#
# Copy rules (Logbook design language): sentence case, spelled out (never
# "pts"), no trailing colons on labels, no emoji, bullets or middle dots.

## Helpers (spline_airfoil_designer::i18n)

# The last two items of a list ("a, b and c"); $head holds the items
# before the last, joined by ", ".
core-list-and = { $head } and { $last }
# Three or more numbers in a row: "1 to 3".
core-list-range = { $first } to { $last }

## Airfoil and spline files (io.rs)

# A mistake found in an airfoil file; $count is how often the point is
# written (2 or more).
core-mistake-repeated = { $count ->
    [2] Written twice in a row
   *[other] Written { $count } times in a row
}
core-mistake-repeated-outline = The whole outline again, { $points ->
    [one] { $points } more point
   *[other] { $points } more points
}
core-mistake-after-trailing-edge = A stray point after the closing trailing edge
core-mistake-spike = Sticks out of the outline: mistyped
core-mistake-far-off = Far off the rest of the outline
core-export-no-coordinates = No coordinates to export.
core-export-no-control-points = No control points to export.
core-export-no-degree = The spline has no degree.
core-export-knot-vectors = Need one knot vector per section.
core-export-knot-length = Knot vector length must be control points + degree + 1.
core-spline-file-count = { $path }: expected { $expected } control points, found { $found }.

## Outlines, sections and cuts (geometry.rs)

core-leading-edge-empty = Cannot find leading edge in empty coordinate list
core-sections-at-least-one = num_sections must be >= 1, got { $count }
core-sections-too-few-points = Need at least { $least } points for { $count ->
    [one] { $count } section
   *[other] { $count } sections
}, got { $points }
core-sections-too-few-side-points = Need at least { $least } points on each side of the leading edge for { $count ->
    [one] { $count } section
   *[other] { $count } sections
}, got { $upper } and { $lower }
# The name of an airfoil whose file and first line name none.
core-airfoil-unnamed = Airfoil
# The problems of a cut (after "...cut: "), lower case.
core-cut-seams = it has { $junctions ->
    [one] { $junctions } junction
   *[other] { $junctions } junctions
} but { $seams ->
    [one] { $seams } seam
   *[other] { $seams } seams
}
core-cut-junction-at-point = junction { $junction } is at point { $point }, not inside an outline of { $points } points
core-cut-junction-after-point = junction { $junction } is inserted after point { $after }, not inside an outline of { $points } points
core-cut-junction-not-finite = junction { $junction } is inserted at a point that is not finite
core-cut-not-increasing = its junctions are not increasing
core-cut-junction-between-one = junction { $junction } is inserted between points { $after } and { $next }, which are one point
core-cut-corner-not-looked-for = junction { $junction } is a corner, but the settings do not look for corners
core-cut-corner-inserted = junction { $junction } is a corner, but is inserted between points
core-cut-neither = junction { $junction } is neither a junction of the layout nor a corner
core-cut-beyond-layout = junction { $junction } is junction { $layout } of a layout of { $sections ->
    [one] { $sections } section
   *[other] { $sections } sections
}
core-cut-layout-order = its junctions of the layout are not in order

## Fit settings and results (models.rs)

core-optimizer-varpro-tip =
    Levenberg-Marquardt Variable Projection (bspline-varpro).
    Tolerance search: a number of control points that keeps a tolerance, where one fewer misses it, with the knots as set.
    Geometric (G) or parametric (C) continuity per junction.
    Recommended for CAD-quality results.
core-optimizer-direct-lsq-tip =
    Direct LSQ: a single solve, no iteration.
    One constrained least-squares solve on uniform knots, with the data parameters taken from the point spacing (Parameterization).
    Parametric continuity; junctions fixed or free (Junctions).
    Fastest, but less accurate than VarPro LM.
# What a tolerance limits, as the window shows it.
core-metric-max-deviation = Max deviation
core-metric-rms-deviation = RMS deviation
core-settings-bezier-count = A Bezier curve of degree { $degree } has { $count } control points, got { $got }
core-settings-continuity-degree = { $continuity } continuity requires degree >= { $minimum }, got { $degree }
core-settings-continuity-entries = { $sections ->
    [one] { $sections } section has
   *[other] { $sections } sections have
} { $junctions ->
    [one] { $junctions } junction
   *[other] { $junctions } junctions
}, but { $entries ->
    [one] { $entries } continuity entry was
   *[other] { $entries } continuity entries were
} given
core-settings-invalid-continuity = Invalid junction continuity { $spec }; use e.g. G2 or C1
core-settings-spec-degree = { $spec } continuity requires degree >= { $minimum }
core-settings-parameterization = parameterization must be 'centripetal' or 'arc_length', got { $value }
core-settings-knot-placement = knot_placement must be 'uniform' or 'free', got { $value }
core-settings-tolerance-metric = tolerance_metric must be 'max_deviation' or 'rms_deviation', got { $value }
core-settings-tolerance-positive = tolerance must be positive, got { $value }
core-settings-knot-gap = min_knot_gap must be between 0 and 0.5, got { $value }
# The problems of a fitted curve (after "...curve: "), lower case.
core-curve-no-control-points = it has no control points
core-curve-knot-vectors = it has { $sections } sections of control points but not as many knot vectors
core-curve-section-degree = section { $section } is no curve of degree { $degree } ({ $reason })

## Mixing airfoils (mixing.rs)

# How a run that is a mix was made, where a fit's names its optimizer.
core-method-mix = Mix
# The message the curve of a mix keeps, stored in English: $count fits
# were mixed.
core-mix-message = { $count ->
    [one] Mixed from 1 fit by weight.
   *[other] Mixed from { $count } fits by weight.
}
# Why a stored mix cannot be updated in place (Update mix), a reason that
# follows a colon, as those of undo below; $run is the
# mix run's number, $airfoil the mix airfoil's name.
core-mix-update-gone = run { $run } is no longer in the project
core-mix-update-not-mix = run { $run } is not a mix
core-mix-update-other-runs = { $airfoil } has runs besides its mix, fitted to the outline that updating the mix would replace
core-mix-update-own-source = a mix cannot be one of its own sources
# Why storing a mix cannot be undone or redone (undo in Mixing); $run is
# the mix run's number, $airfoil an airfoil's name.
core-mix-step-there = run { $run } is in the project already
core-mix-step-changed = run { $run } was changed since
core-mix-step-airfoil-there = { $airfoil } is in the project already
core-mix-step-airfoil-gone = { $airfoil } is no longer in the project
core-mix-step-airfoil-changed = { $airfoil } was changed since
core-mix-step-other-runs = { $airfoil } has other runs now
core-mix-step-name = another airfoil is called { $airfoil } now
# $airfoil is the other mix's name.
core-mix-step-source = run { $run } is a source of the mix { $airfoil }

## The fit report (analysis.rs)

# One line for the status bar, after the airfoil's name.
core-summary = max deviation { $max }, RMS { $rms }, { $count } control points
core-summary-tolerance = max deviation { $max }, RMS { $rms }, { $count } control points (tolerance { $tolerance })
core-summary-rms-tolerance = max deviation { $max }, RMS { $rms }, { $count } control points (RMS tolerance { $tolerance })

## Run log columns (runs_table.rs): names and tooltips as the window shows them

core-column-run = Run
core-column-run-tip = Order in which the runs were done; a number stays when other runs are deleted
core-column-airfoil = Airfoil
core-column-airfoil-tip = The airfoil of the run
core-column-optimizer = Optimizer
core-column-goal = Goal
core-column-tolerance = Tolerance
core-column-tolerance-tip = The tolerance the search had to meet, for the deviation its Target names
core-column-target = Target
core-column-target-tip = What the tolerance limits: the largest distance of a point to the curve, or their RMS
core-column-knots = Knots
core-column-knot-spacing = Knot spacing
core-column-knot-spacing-tip = Smallest spacing of the free knots, as a fraction of a section
core-column-parameterization = Parameterization
core-column-degree = Degree
core-column-control-points = Control points
core-column-control-points-tip =
    Control points per section of the curve (a tolerance search: of the fit it ended on).
    Where the sections differ, each section's from the start of the outline on, as 13, 12:
    a section at a corner of the data takes of the count what its points determine.
    Sorted by the total of all sections; a condition and the runs plot take the most of any section.
core-column-sections = Sections
core-column-continuity = Continuity
core-column-type = Type
core-column-per-junction = Per junction
core-column-per-junction-tip =
    The continuity the curve has at each junction, from the start of the outline on:
    G0 (C0) where a junction sits on a corner of the data; Direct LSQ joins with C continuity
core-column-g0-at-corners = G0 at corners
core-column-g0-at-corners-tip =
    A junction that sits on a corner of the data is joined with G0 (C0):
    Per junction of a run that had one says so
core-column-smoothing = Smoothing
core-column-optimize-junctions = Optimize junctions
core-column-max-deviation = Max deviation
core-column-rms-deviation = RMS deviation
core-column-evaluations = Evaluations
core-column-time = Time
core-column-converged = Converged
core-column-date = Date
core-column-worst-point = Worst point
core-column-worst-point-tip = Where the max deviation is: the x/c of the point farthest from the curve, along the chord, and its side
core-column-runs-back = Runs back
core-column-runs-back-tip = How far the curve runs back on itself between two neighbouring points at most, in chords (0: it runs forward), which the deviations at the points do not show
core-column-curvature-extrema = Curvature extrema
core-column-curvature-extrema-tip = The peaks and dips of the curvature along the curve (wiggles)
core-column-inflections = Inflections
core-column-inflections-tip = Where the curvature changes sign along the curve
core-column-max-curvature = Max curvature
core-column-max-curvature-tip = The largest curvature of the curve, on the airfoil scaled to a unit chord
core-column-roughness = Roughness
core-column-roughness-tip = The integral of the square of the curvature's slope along the curve, ∫(dκ/ds)² ds
core-column-junction-gap = Junction gap
core-column-junction-gap-tip = The largest gap between the ends of two sections at a junction
core-column-junction-angle = Junction angle
core-column-junction-angle-tip = The largest angle between the tangents of two sections at a junction, in degrees
core-column-junction-curvature-jump = Junction Δκ
core-column-junction-curvature-jump-tip = The largest jump of the curvature at a junction
core-column-junction-slope-jump = Junction Δ dκ/ds
core-column-junction-slope-jump-tip = The largest jump of the curvature's slope at a junction
core-column-alignment = Alignment
core-column-alignment-tip =
    What the run is aligned to: as read (Original), or leading edge at (0, 0) and trailing edge at (1, 0) by the chord of its airfoil's points (Data) or of its own curve (Curve)
core-column-junction-caution = Junction caution
core-column-junction-caution-tip =
    Whether a junction's curvature, or its slope, jumps where the junction's continuity rules that out:
    the report's caution on that junction
# The texts of the run log's cells.
core-cell-goal-tolerance = Tolerance
core-cell-goal-fixed = Fixed count
core-cell-knots-uniform = Uniform
core-cell-knots-free = Free
core-cell-centripetal = Centripetal
core-cell-arc-length = Arc length
core-cell-geometric = Geometric
core-cell-parametric = Parametric
# Where the worst point is: its x/c along the chord and its side.
core-cell-worst-upper = { $x }, upper
core-cell-worst-lower = { $x }, lower
core-cell-worst-nose = nose
core-cell-align-original = Original
core-cell-align-data = Data
core-cell-align-curve = Curve
core-cell-yes = yes
core-cell-no = no

## The runs table as a Parquet file (runs_parquet.rs)

core-parquet-columns-once = The columns of the runs table are not each named once.
core-parquet-no-number = A run has no number.
core-parquet-fewer-columns = The runs table has fewer columns than its schema.

## Fits and tolerance searches (optimize)

core-chain-continuity-entries = Expected { $expected ->
    [one] { $expected } continuity entry
   *[other] { $expected } continuity entries
}, got { $got }.
core-search-tolerance-positive = Tolerance must be positive.
core-search-section-too-short = Section { $section } has { $points } points, too few for its end conditions: they need { $count } control points, so at least { $least } points.
core-search-bezier-too-few = The sections have too few points for Bézier curves that meet their end conditions.
# How a tolerance search ended. Stored in English in project files; the
# window shows it in its language. $counts is the control points per
# section ("13, 12"), $x the x/c where the closest fit is farthest off,
# or, in the -back messages, where it runs back on itself by $back of the
# chord, more than the tolerance and its deviation.
core-search-stopped = Stopped by callback.
core-search-within = Within tolerance { $tolerance }.
core-search-not-reached-fits = Tolerance not reached in { $fits } fits; the closest fit, { $counts } control points, is farthest near x { $x }.
core-search-not-reached-limit = Tolerance not reached: { $limit } control points are as many as the points of a section allow; the closest fit, { $counts } control points, is farthest near x { $x }.
core-search-not-reached-fits-back = Tolerance not reached in { $fits } fits; the closest fit, { $counts } control points, runs back on itself by { $back } near x { $x }.
core-search-not-reached-limit-back = Tolerance not reached: { $limit } control points are as many as the points of a section allow; the closest fit, { $counts } control points, runs back on itself by { $back } near x { $x }.
# What stopped a search that did not reach its tolerance, as a sentence.
core-search-reason-fits = The search stopped after { $fits ->
    [one] { $fits } fit
   *[other] { $fits } fits
}.
core-search-reason-limit = { $limit } control points are as many as the points of a section allow.
# How the fitting library's own tolerance search ended (projects of the
# Python application hold it), stored and read back as above. $sections
# lists each section held back, as core-search-section-held says it,
# joined by "; ".
core-search-not-reached-refinement = Tolerance not reached: the next refinement takes more control points than the limit allows ({ $sections }).
core-search-section-held = section { $section }: { $count } of at most { $limit }
core-search-not-reached-knot-spacing = Tolerance not reached: the worst knot spans are as narrow as the knot spacing { $spacing } allows.
core-search-not-reached-no-refinement = Tolerance not reached: no knot span can be refined further.
core-search-not-reached-rounds = Tolerance not reached within max_iterations.
core-search-reason-refinement = The next refinement takes more control points than the limit allows ({ $sections }).
core-search-reason-knot-spacing = The worst knot spans are as narrow as the knot spacing { $spacing } allows.
core-search-reason-no-refinement = No knot span can be refined further.
core-search-reason-rounds = The search stopped at its limit of iterations.

## Project files: places, errors and warnings (project)

# Why the system refused to read or write a file: a reason that follows a
# colon ("Cannot open a.dat: the disk is full"), so without a full stop.
core-io-not-found = The file or folder was not found
core-io-denied = Access is denied, for want of permission or because another program uses it
core-io-in-use = Another program is using the file
core-io-disk-full = The disk is full
core-io-write-protected = The disk is write-protected
core-io-network = The network path cannot be reached
# Any other reason; $text is the system's own text, in its own language.
core-io-other = The system reports: { $text }
# A file that cannot be replaced.
core-file-read-only = { $path } is read-only.
core-project-no-run-number = The project has no number left to give a new run.
core-project-no-search-number = The project has no number left to give a new search.
core-project-run-airfoil-missing = Run { $run }: its airfoil is not in the project.
# Places in a project file that errors name: "Airfoil 2 (e387), run 5".
core-place-airfoil = Airfoil { $index }
core-place-airfoil-named = Airfoil { $index } ({ $name })
core-place-airfoil-unknown = Airfoil
core-place-in = { $within }, { $item }
core-item-run = run { $number }
core-item-search = search { $number }
core-item-fit = fit { $number }
core-item-search-fit = search { $search }, fit { $number }
# A run, search or fit by its place in its list: "2nd run". $suffix is the
# English ordinal's ending.
core-ordinal = { $n }{ $suffix }
core-item-nth-run = { $nth } run
core-item-nth-search = { $nth } search
core-item-nth-fit = { $nth } fit
# A run or search of a list of the older formats.
core-place-run = Run { $number }
core-place-search = Search { $number }
# An error at a place of the file; $part is a key of the file (settings,
# cut, curve...), as the file writes it.
core-error-at = { $place }: { $problem }.
core-error-at-part = { $place } { $part }: { $problem }.
# Warnings of opening a project of an older format.
core-import-run-no-number = Run { $number }: the project has no number left to give it.
core-import-search-no-number = Search { $number }: the project has no number left to give it.
core-import-run-too-large = Run { $number } has a number too large for a project; it is now run { $given }.
core-import-search-too-large = Search { $number } has a number too large for a project; it is now search { $given }.
core-import-run-twice = Run { $number } appeared twice; the later one is now run { $given }.
core-import-search-twice = Search { $number } appeared twice; the later one is now search { $given }.
core-import-search-missing = Run { $run } names a search the file does not hold; it is now a run of its own.
core-import-search-no-fits = Search { $search } has no fits; it is left out.
core-import-fit-other-airfoil = Run { $run } was a fit of search { $search } on another airfoil; it is now a run of its own, without its search's tolerance.
core-import-search-end-missing = Search { $search } ended on a fit it does not hold; it shows its last fit.
core-import-fit-other-cut = Run { $run } was a fit of search { $search } on another cut; it is now a run of its own, without its search's tolerance.
core-import-degree = Run { $run }: its curve is of degree { $degree } with { $count } control points per section, its settings said degree { $given } and { $asked }; they are now those of the curve.
core-import-report = Run { $run }: its report does not fit its curve; it is left out.
core-import-cut-unknown = Run { $run }: the file does not tell how its airfoil was cut for it; it is drawn on the cut of its settings.
# What the JSON reader says of a project file, as serde_json says it.
# Names and values ($name, $value, $a, $b, $token) come with their quotes.
core-serde-at-line = { $problem } at line { $line } column { $column }
core-serde-invalid-type = invalid type: { $unexpected }, expected { $expected }
core-serde-invalid-value = invalid value: { $unexpected }, expected { $expected }
core-serde-invalid-length = invalid length { $length }, expected { $expected }
core-serde-unknown-variant = unknown variant { $name }, expected { $expected }
core-serde-unknown-field = unknown field { $name }, expected { $expected }
core-serde-missing-field = missing field { $name }
core-serde-duplicate-field = duplicate field { $name }
core-serde-eof-list = EOF while parsing a list
core-serde-eof-object = EOF while parsing an object
core-serde-eof-string = EOF while parsing a string
core-serde-eof-value = EOF while parsing a value
core-serde-expected-ident = expected ident
core-serde-expected-value = expected value
core-serde-expected-token = expected { $token }
core-serde-expected-either = expected { $a } or { $b }
core-serde-invalid-escape = invalid escape
core-serde-invalid-number = invalid number
core-serde-number-out-of-range = number out of range
core-serde-invalid-code-point = invalid unicode code point
core-serde-control-character = control character (\u0000-\u001F) found while parsing a string
core-serde-key-string = key must be a string
core-serde-lone-surrogate = lone leading surrogate in hex escape
core-serde-trailing-comma = trailing comma
core-serde-trailing-characters = trailing characters
core-serde-hex-escape-end = unexpected end of hex escape
core-serde-recursion = recursion limit exceeded
core-serde-found-boolean = boolean { $value }
core-serde-found-integer = integer { $value }
core-serde-found-float = floating point { $value }
core-serde-found-character = character { $value }
core-serde-found-string = string { $value }
core-serde-found-null = null
core-serde-found-bytes = byte array
core-serde-found-unit = unit value
core-serde-found-sequence = sequence
core-serde-found-map = map
core-serde-expected-float = a number or 'NaN', 'Infinity' or '-Infinity'
core-serde-expected-version = the integer 3 or 4, or a version text
core-serde-expected-whole = a whole number
core-serde-expected-unsigned = a whole number from 0 to 4294967295
core-serde-expected-signed = a whole number from -2147483648 to 2147483647
core-serde-expected-list = a list
core-serde-expected-even = an even number of coordinates
core-serde-expected-continuity = a continuity such as G2 or C1
core-serde-expected-key = a key
core-serde-expected-object = an object
core-serde-expected-two = two coordinates
core-serde-expected-junction = a point index or an inserted junction
core-serde-expected-any = a value
core-serde-expected-boolean = a boolean
core-serde-expected-string = a string
core-serde-one-of = one of { $names }
core-serde-either = { $a } or { $b }
# Parts of a run of the older formats: "Run 3 fit settings".
core-place-control-points = { $place } control points
core-place-spline-settings = { $place } spline settings
core-place-fit-settings = { $place } fit settings
core-place-result = { $place } result
core-place-loss-history = { $place } loss history
core-place-run-list = Run list
core-place-metadata = Metadata
core-place-airfoil-list = Airfoil list
core-place-head = Head
# What is wrong with a value of a project file; $key is its key.
core-json-missing = the '{ $key }' field is missing
core-json-not-object = it is not an object
core-json-not-number = '{ $key }' is not a number
core-json-not-count = '{ $key }' is not a count
core-json-not-bool = '{ $key }' is not true or false
core-json-not-text = '{ $key }' is not a text
core-json-not-list = '{ $key }' is not a list
core-json-point-short = a point of '{ $key }' has fewer than two coordinates
core-json-few-points = '{ $key }' holds fewer than two points
core-json-junctions-split = the junction indices do not split the coordinates
core-json-corner-junctions = 'corner_junctions' holds something other than true or false
core-json-corners-layout = the corner and layout junctions do not describe the junction indices
core-json-lists-differ = its lists differ in length
core-json-search-tolerance = the search has no tolerance
# Runs or searches of an optimizer that is none of today's ($known:
# retired, or unknown): $stored is its name in the file, $shown the one
# they are shown as, $numbers their numbers ("1 to 3 and 11").
core-import-run-optimizer = { $count ->
    [one] Run { $numbers } was made with the { $known } optimizer '{ $stored }' and is shown as { $shown }.
   *[other] { $count } runs were made with the { $known } optimizer '{ $stored }' and are shown as { $shown }: runs { $numbers }.
}
core-import-search-optimizer = { $count ->
    [one] Search { $numbers } was made with the { $known } optimizer '{ $stored }' and is shown as { $shown }.
   *[other] { $count } searches were made with the { $known } optimizer '{ $stored }' and are shown as { $shown }: searches { $numbers }.
}
core-import-run-continuity = Run { $run }: continuity '{ $named }' is unknown; it is now G1.
core-import-search-continuity = Search { $search }: continuity '{ $named }' is unknown; it is now G1.
core-project-not-project = The file is not a project file: { $reason }.
core-project-holds-none = The file is not a project file: it holds no project.
core-project-version-invalid = Project file version { $version } is not valid.
core-project-format-begin = A project of format { $format } must begin with its format_version.
core-project-version-unsupported = Project file version { $version } is not supported. Please update the application.
core-project-airfoil-id-twice = Airfoil { $airfoil }: another airfoil has its id.
# What std says of a file that is not UTF-8.
core-utf8-invalid = invalid utf-8 sequence of { $length } bytes from index { $index }
core-utf8-incomplete = incomplete utf-8 byte sequence from index { $index }
# What is wrong with a unit of a project file of format 3 (after its
# place), lower case. $key is a key of the file.
core-check-at-least-one = '{ $key }' must be at least 1, got { $value }
core-check-too-large = '{ $key }' is { $value }, more than a file holds
core-check-comes-before = '{ $missing }' must come before '{ $key }'
core-check-no-tolerance = it has no tolerance
core-check-not-of-layout = it has { $junctions ->
    [one] { $junctions } junction
   *[other] { $junctions } junctions
} and no layout, but { $sections ->
    [one] { $sections } section has
   *[other] { $sections } sections have
} { $layout }
core-check-curve-degree = it is of degree { $degree }, but its settings are of degree { $settings }
core-check-curve-sections = it has { $has ->
    [one] { $has } section
   *[other] { $has } sections
}, but its cut makes { $sections }
core-check-values-sections = '{ $key }' has { $has ->
    [one] { $has } value
   *[other] { $has } values
}, but the curve has { $sections ->
    [one] { $sections } section
   *[other] { $sections } sections
}
core-check-values-junctions = '{ $key }' has { $has ->
    [one] { $has } value
   *[other] { $has } values
}, but the curve has { $junctions ->
    [one] { $junctions } junction
   *[other] { $junctions } junctions
}
core-check-report-point = '{ $key }' is point { $point }, not one of an outline of { $points } points
core-check-number-below = number { $number } is not below { $key }
core-check-run-number-taken = another run has number { $number }
core-check-search-number-taken = another search has number { $number }
core-check-layout-entries = it has { $junctions ->
    [one] { $junctions } junction
   *[other] { $junctions } junctions
} but { $entries ->
    [one] { $entries } layout entry
   *[other] { $entries } layout entries
}
core-check-corners-increasing = its corners are not increasing
core-check-corner-junction = corner { $corner } is not one of its junctions
core-check-history-lengths = '{ $key }' has { $has ->
    [one] { $has } value
   *[other] { $has } values
}, but 'error' has { $errors }
core-check-comes-without = '{ $key }' comes without '{ $other }'
core-check-transform-finite = its nose and trailing edge must be finite points
core-check-transform-one-point = its nose and trailing edge are one point
# The problems of what a mix run was made of (after "...mix: ").
core-check-mix-empty = it names no airfoils
core-check-mix-weights = its weights must be finite, at least 0 and add up to 1
core-check-mix-of-fit = a fit of a search cannot be a mix
core-check-mix-of-itself = it names its own run as a source
core-check-no-fits = it has no fits
core-check-ended-on = it did not end on one of its fits
core-check-fit-airfoil = its airfoil is not its search's
core-check-fit-date = its date is not its search's
core-check-fit-cut = its cut is not its search's
# A save that failed, and why.
core-save-search-airfoil-missing = Search { $search }: its airfoil is not in the project.
core-save-run-search-missing = Run { $run }: its search { $search } is not in the project.

## Messages between the browser's window and its fitting worker (wire.rs)

core-place-fit-request = Fit request
core-place-fit-report = Fit report
core-place-fit-result = Fit result
core-place-worker-message = Worker message
core-wire-run-back = the run-back is not [] or [point, distance]
core-wire-shape = the shape is not [thickness, at, camber, at]
core-wire-unknown-type = unknown type '{ $kind }'
core-wire-inserted-junction = an inserted junction is not [after, x, y]
core-wire-junction = a junction is not [gap, angle, jump, jump] with its size or without

## What the fitting library says (said.rs): its errors, said from their
## English. The English is the library's, byte for byte.

core-lib-degree-at-least-one = Degree must be at least 1, got { $degree }.
core-lib-count-above-degree = Number of control points ({ $count }) must be greater than degree ({ $degree }).
core-lib-knots-finite = Knot vector needs at least { $count } finite values.
core-lib-knots-nondecreasing = Knot vector must be nondecreasing.
core-lib-knots-clamped = Knot vector must be clamped on [0, 1] (degree + 1 zeros and ones).
core-lib-interior-knots-inside = Interior knots must lie strictly inside (0, 1).
core-lib-interior-knot-multiplicity = Interior knot multiplicity must not exceed the degree.
core-lib-knots-length = Knot vector length must be control points + degree + 1.
core-lib-section-parameters = Parameters must match each section and increase from 0 to 1.
core-lib-chain-parameters = Chain parameters need one value per point, increasing from 0 to the section count, the points of the k-th section from k - 1 to k.
core-lib-continuity-order = Continuity order must be between 0 and 3.
# $spec is the text given, in double quotes.
core-lib-invalid-continuity = Invalid continuity { $spec }; use e.g. 'G2' or 'C1'.
core-lib-derivative-order = Derivative order { $order } exceeds the spline degree { $degree }.
core-lib-junction-per-pair = Need one junction per pair of consecutive sections.
core-lib-junction-order = Junction { $junction }: continuity order exceeds the degree.
core-lib-section-end-conditions = Section { $section } needs at least { $count } control points for its end conditions.
core-lib-section-no-length = Section { $section } has no length: its points all coincide.
core-lib-section-limit = Section { $section } needs { $count } control points for its end conditions, more than the limit of { $limit }.
core-lib-units = units must be 'mm', 'm', or 'inch'.
core-lib-export-format = Unsupported export format '{ $format }'; use .step, .iges, or .dxf.
core-lib-export-non-finite = Cannot export non-finite coordinates or knots.
# $name is the layer name in double quotes; $quote is the character ".
core-lib-dxf-layer = Invalid DXF layer name { $name }: it must not be empty or contain control characters or any of < > / \ { $quote } : ; ? * | = `.
core-lib-no-sections-to-merge = There are no sections to merge.
core-lib-merge-same-degree = All sections must have the same degree to be merged.
core-lib-knot-gap = min_knot_gap must be between 0 and 0.5.
core-lib-section-points = Each section needs at least two finite points shaped (n, dim).
core-lib-count-per-section = Need one control-point count per section.
core-lib-count-at-least = Control-point count must be at least degree + 1.
core-lib-smoothing = Smoothing weight must be finite and nonnegative.
core-lib-regularization = Regularization must be finite and nonnegative.
core-lib-parameterization-exponent = Parameterization exponent must be finite and nonnegative.
core-lib-max-nfev = max_nfev must be at least 1 or None.
core-lib-knot-vector-per-section = Need one knot vector per section.
core-lib-max-iterations = max_iterations must be at least 1.
core-lib-naca-digits = NACA 4-digit code must have four digits.
core-lib-two-points-per-side = Need at least two points per side.
core-lib-nose-at-end = Leading edge found at an end; expected an airfoil (TE -> LE -> TE).
core-lib-insert-inside = A knot to insert must lie strictly inside the curve's domain.
core-lib-refine-knots = The knots to refine to must hold every knot of the curve.
core-lib-mix-weights = Weights must be finite and nonnegative, and add up to 1.
core-lib-mix-no-chains = Need at least one chain to mix.
core-lib-mix-weight-per-chain = Need one weight per chain.
core-lib-mix-sections = Every chain needs the same number of sections, at least one.
core-lib-mix-degree = Every section needs the same degree.
core-lib-mix-domain = Section { $section } does not have the same parameter domain in every chain.
