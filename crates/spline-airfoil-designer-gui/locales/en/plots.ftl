# SplineAirfoilDesigner: English (en) texts of plots and charts: axis titles, legends, readouts, hover text, chart captions, the trace (Fluent).
#
# Every id in this file starts with "plots-"; ids are unique across all
# .ftl files (a test fails on a repeat). Copy rules as in main.ftl.

## Axis titles (plots.rs, trace.rs)

plots-axis-xc = x/c
plots-axis-x = x
plots-axis-yc = y/c
plots-axis-y = y

## Curvature comb quantities (overlays.rs)

plots-quantity-curvature = Curvature (κ)
plots-quantity-gradient = Gradient (dκ/ds)
plots-quantity-acceleration = Acceleration (d²κ/ds²)
plots-quantity-jerk = Jerk (d³κ/ds³)

## Profile plot (plots.rs)

# The zoom readout beside the autoscale icon; $times is a formatted number.
# A zoom in or out so small that $times would be 1 says only that it is one.
plots-zoomed = Zoomed
plots-zoomed-in = Zoomed { $times } times
plots-zoomed-out = Zoomed out { $times } times

# The profile's key: a line for each scale in use.
plots-key-deviation-times = Deviation { $times } times its size
plots-key-deviation-tolerance = Deviation against the tolerance: the tolerance line is at { $tolerance }
plots-key-deviation-largest = Deviation against the largest, { $deviation }
# $law is compressed or linear; $scale is automatic or fixed.
plots-key-comb =
    { $law ->
        [compressed] Comb compressed
       *[linear] Comb linear
    }, { $scale ->
        [automatic] automatic scale
       *[fixed] fixed scale { $height }
    }

# A data point under the pointer; $side is outside, inside or on.
plots-point-readout = Point { $point }: x { $x }, y { $y }
plots-point-readout-deviation =
    Point { $point }: x { $x }, y { $y }. Deviation { $deviation }, { $side ->
        [outside] outside the curve
        [inside] inside the curve
       *[on] on the curve
    }

## Convergence chart and shape chart (plots.rs)

# What a chart is called for a screen reader, by its axes: "RMS error over Evaluations".
plots-chart-name = { $y } over { $x }
plots-loss-evaluations = Evaluations
plots-loss-time = Time (s)
plots-loss-rms-error = RMS error
# In place of the convergence chart: of a running fit whose steps the live
# preview has not drawn, and of a fit that kept no record of them.
plots-loss-hint-fitting = The steps are drawn with the live preview, or when the fit ends
plots-loss-hint-none = This fit has no record of its steps
# The best fit's label in a sweep's plan.
plots-best-label = lowest RMS deviation
plots-shape-thickness = Thickness
plots-shape-camber = Camber
plots-shape-x = Chord (%)
plots-shape-y = Percent of the chord

## Trace (trace.rs)

plots-trace-not-fitted = Fit the airfoil to measure each point's deviation along the outline.
# The airfoil has runs, none of them shown.
plots-trace-no-run = Pick a run or fit the airfoil to measure each point's deviation along the outline.
plots-trace-mix = A mix was not fitted to points, so it has no deviation.
plots-trace-failed = The fit failed, so there is nothing to measure.
plots-trace-data-curvature = Also show each point's own curvature in the trace
plots-trace-show-on-profile = Show this place on the profile
plots-trace-whole-outline = Whole outline
plots-trace-upper-side = Upper side
plots-trace-nose = Nose
plots-trace-lower-side = Lower side
plots-trace-compressed-scale = Compressed scale
plots-trace-outside = outside
plots-trace-inside = inside
plots-trace-deviation = Deviation
plots-trace-deviation-last-step = Deviation of the last step
plots-trace-deviation-tip = Deviation of each data point from the curve, along the outline: up for a point outside the curve, down for one inside.
# While a fit runs: the largest deviation of the step drawn.
plots-trace-largest = Largest deviation { $deviation }
plots-trace-legend-rounding = Data rounding { $rounding }
plots-trace-legend-tolerance = Tolerance { $tolerance }
plots-trace-legend-rms = RMS deviation { $deviation }
plots-trace-legend-rms-tolerance = RMS tolerance { $tolerance }
# The worst stem's tag.
plots-trace-worst-tag = { $deviation } at x { $x }
# The hairline's readout: the place ($side is upper, lower, nose or none),
# then its values after a colon.
plots-trace-place =
    { $side ->
        [upper] x { $x }, upper side
        [lower] x { $x }, lower side
        [nose] x { $x }, nose
       *[none] x { $x }
    }
plots-trace-readout-deviation = deviation { $value }

## Report column (report.rs)

plots-loss-x-axis = X axis
plots-loss-log-scale = Log scale
plots-loss-x-evaluations = Evaluations
plots-loss-x-time = Time
plots-loss-log-none = None
plots-loss-log-x = X
plots-loss-log-y = Y
plots-loss-log-both = Both

plots-group-deviation = Deviation
plots-group-fairness = Fairness
plots-group-junctions = Junctions
plots-group-curve = Curve
plots-group-shape = Shape
plots-group-solver = Solver
plots-group-search = Search

plots-yes = yes
plots-no = no
plots-not-counted = not counted

plots-copied-report = Copied the report

# Where a place is; $side is upper, lower or nose.
plots-place-at =
    { $side ->
        [upper] at x { $x }, upper side
        [lower] at x { $x }, lower side
       *[nose] at the nose
    }
plots-place-near =
    { $side ->
        [upper] near x { $x }, upper side
        [lower] near x { $x }, lower side
       *[nose] near the nose
    }

# A jump at a junction that the continuity fitted rules out, or a mix's,
# which was not fitted ($mix: yes).
plots-caution-curvature =
    { $mix ->
        [yes] Joined with { $continuity }, but the curvature jumps by { $jump } here.
       *[no] Fitted { $continuity }, but the curvature jumps by { $jump } here.
    }
plots-caution-curvature-slope =
    { $mix ->
        [yes] Joined with { $continuity }, but the slope of the curvature, dκ/ds, jumps by { $jump } here.
       *[no] Fitted { $continuity }, but the slope of the curvature, dκ/ds, jumps by { $jump } here.
    }

# The offer to align a run to its curve; $case says what of the chord is off.
plots-align-to-curve-tip = Transform this run, its curve and its data together, so the fitted curve's nose lies at (0, 0) and its trailing edge at (1, 0). Other runs and the airfoil's points stay as they are.
# $to: data or curve.
plots-shown-aligned = { $to ->
        [data] Aligned to its data: leading edge at (0, 0), trailing edge at (1, 0). The airfoil's points are unchanged; this run shows them transformed.
       *[curve] Aligned to its curve. The airfoil's points are unchanged; this run shows them transformed with it.
    }
plots-revert = Revert
# $length in plots-chord-off: by how much the chord is off 1.
plots-chord-length-off = { $way ->
        [short] { $length } too short
       *[long] { $length } too long
    }
plots-chord-off =
    { $case ->
        [nose] On the fitted curve, the nose is { $nose } from (0, 0). Align to curve transforms this run only.
        [angle] On the fitted curve, the chord is { $angle } degrees off level. Align to curve transforms this run only.
        [length] On the fitted curve, the chord is { $length }. Align to curve transforms this run only.
        [angle-length] On the fitted curve, the chord is { $angle } degrees off level and { $length }. Align to curve transforms this run only.
        [nose-angle] On the fitted curve, the nose is { $nose } from (0, 0) and the chord is { $angle } degrees off level. Align to curve transforms this run only.
        [nose-length] On the fitted curve, the nose is { $nose } from (0, 0) and the chord is { $length }. Align to curve transforms this run only.
       *[all] On the fitted curve, the nose is { $nose } from (0, 0), the chord is { $angle } degrees off level and { $length }. Align to curve transforms this run only.
    }
# The message log, after Align to curve.
plots-run-aligned = Run { $run } aligned to its fitted curve (nose { $nose } from (0, 0), chord { $angle } degrees off level and { $length } long before).

# What stopped a tolerance search, from its stored (English) message.
plots-search-stopped-after-fits = The search stopped after { $count ->
    [one] { $count } fit
   *[other] { $count } fits
}.
plots-search-stopped-after = The search stopped after { $fits }.
plots-search-reason-section-limit = { $count } control points are as many as the points of a section allow.
plots-search-reason-limit = The next refinement takes more control points than the limit allows ({ $limit }).

# Notices of the shown run and their actions.
plots-fit-again = Fit again
plots-notice-cancelled = Fit again runs these settings from the start.
plots-notice-below-rounding =
    The tolerance { $tolerance } is below the rounding of the file's { $decimals ->
        [one] { $decimals } decimal
       *[other] { $decimals } decimals
    } ({ $rounding }): a curve that close follows the rounding, not the airfoil.
plots-use-auto-tolerance = Use Auto tolerance, { $tolerance }
# $off is max-near (with $place), max or rms; of a search also back (with
# $place): its fit runs back on itself by $deviation.
plots-notice-search-missed =
    Search { $search } did not reach { $tolerance }. The closest of its fits, { $counts } control points, { $off ->
        [back] runs back on itself by { $deviation } { $place }
        [max-near] is { $deviation } off { $place }
        [max] is { $deviation } off
       *[rms] has an RMS deviation of { $deviation }
    }.
plots-notice-fit-missed =
    This fit did not reach { $tolerance }: with { $counts } control points it { $off ->
        [max-near] is { $deviation } off { $place }
        [max] is { $deviation } off
       *[rms] has an RMS deviation of { $deviation }
    }.
plots-show-point = Show the point
plots-use-tolerance = Use { $tolerance } as the tolerance
plots-status-tolerance-set = Set the tolerance to { $tolerance }: fit again (Ctrl+Enter) for the run within it
plots-status-tolerance-auto = Set the tolerance to Auto, { $tolerance }: fit again (Ctrl+Enter) for the run within it

# The verdict: its short form and its sentence. $metric is max-at (with
# $place), max or rms, of a missed tolerance also back (with $place): the
# curve runs back on itself by $deviation. -and-not-converged follows
# either, of a fit that did not converge. $case of the plain verdict is plain, at, rounded
# or at-rounded.
plots-verdict-failed = Failed
plots-verdict-failed-full = The fit failed: { $reason }.
plots-verdict-no-deviation = The fit failed: its curve has no finite deviation from the points.
plots-verdict-cancelled = Cancelled
plots-verdict-cancelled-full =
    { $count ->
        [one] Cancelled after { $count } evaluation: the last step, not a finished fit.
       *[other] Cancelled after { $count } evaluations: the last step, not a finished fit.
    }
plots-verdict-within = Within { $tolerance }
plots-verdict-within-full =
    { $metric ->
        [max-at] Within tolerance { $tolerance }: max deviation { $deviation } { $place }.
        [max] Within tolerance { $tolerance }: max deviation { $deviation }.
       *[rms] Within RMS tolerance { $tolerance }: RMS deviation { $deviation }.
    }
plots-verdict-missed = Missed { $tolerance }: { $deviation }
# The title row's word where { plots-verdict-missed } does not fit.
plots-verdict-missed-shortest = Missed
plots-verdict-missed-full =
    { $metric ->
        [max-at] Missed tolerance { $tolerance }: max deviation { $deviation } { $place }.
        [max] Missed tolerance { $tolerance }: max deviation { $deviation }.
        [back] Missed tolerance { $tolerance }: the curve runs back on itself by { $deviation } { $place }.
       *[rms] Missed RMS tolerance { $tolerance }: RMS deviation { $deviation }.
    }
plots-verdict-and-not-converged = { $verdict }, not converged
plots-verdict-and-not-converged-full = The solver stopped before converging.
plots-verdict-not-converged = Not converged
plots-verdict-not-converged-full = The solver stopped before converging: max deviation { $deviation }.
plots-verdict-max = Max deviation { $deviation }
plots-verdict-max-full =
    { $case ->
        [at] Max deviation { $deviation } { $place }.
        [rounded] Max deviation { $deviation }; rounding alone moves the points by up to { $rounding }.
        [at-rounded] Max deviation { $deviation } { $place }; rounding alone moves the points by up to { $rounding }.
       *[plain] Max deviation { $deviation }.
    }

# The report's title and what the run is; $metric is max or rms.
plots-report-fitting = Fitting
plots-report-fitting-what = The report of this fit shows when it is done.
plots-report-empty = The report of the shown fit appears here: how close it keeps to the points, how fair it is, and its shape.
# $runs: the project's runs.
plots-report-empty-airfoil = The report of the shown fit appears here: how close it keeps to the points, how fair it is, and its shape. { $runs ->
        [0] Fit the airfoil (Ctrl+Enter)
       *[other] Fit the airfoil (Ctrl+Enter) or pick a run
    }.
plots-report-title-search = Search { $search }
plots-report-title-run = Run { $run }
plots-report-title-fit = Fit
# $fewer: yes where the project holds the search's fit of one control point
# fewer, which missed the tolerance.
plots-what-search-ended =
    Tolerance search { $search } ended on this fit, which keeps { $metric ->
        [rms] the RMS deviation
       *[max] every point
    } within { $tolerance }{ $fewer ->
        [yes] ; one control point fewer misses it.
       *[no] .
    }
plots-what-search-cancelled = Tolerance search { $search } was cancelled on this fit.
plots-what-search-cancelled-fewest = Tolerance search { $search } was cancelled. Of the fits it finished, this one has the fewest control points within { $tolerance }.
plots-what-search-cancelled-closest = Tolerance search { $search } was cancelled. Of the fits it finished, this one comes closest to { $tolerance }.
plots-what-search-not-reached = The closest fit of tolerance search { $search }, which did not reach { $tolerance }.
plots-what-search-one-of = One of the fits of tolerance search { $search }: { $counts } control points.
plots-what-tolerance-fit =
    { $metric ->
        [rms] A tolerance fit of { $counts } control points that keep the RMS deviation within { $tolerance }.
       *[max] A tolerance fit of { $counts } control points that keep every point within { $tolerance }.
    }
# The same of a fit that does not keep to its tolerance.
plots-what-tolerance-fit-missed = A tolerance fit of { $counts } control points, for { $tolerance }.
plots-what-fixed-count-fit = A fixed-count fit of { $counts } control points.
# A stored mix ($parts: the heaviest airfoils with their weights; $more: how many others).
plots-what-mix = A mix of { $airfoils ->
        [one] { $airfoils } airfoil
       *[other] { $airfoils } airfoils
    }, { $counts } control points: { $more ->
        [0] { $parts }.
       *[other] { $parts } and { $more } more.
    }
plots-adjust-mix-tip = Open this mix in Mixing with its airfoils, weights and locks, to change it

# The facts of the groups and their summaries.
plots-fact-evaluations = Evaluations
plots-fact-rms-error = RMS error
plots-fact-time = Time
plots-fact-max-deviation = Max deviation
plots-fact-rms-deviation = RMS deviation
plots-fact-max-per-section = Max per section
plots-fact-tolerance = Tolerance
plots-fact-rms-tolerance = RMS tolerance
plots-tolerance-met = { $tolerance }, met
plots-tolerance-not-met = { $tolerance }, not met
plots-fact-rounding = Data rounding
plots-fact-runs-back = Runs back
plots-runs-back-after = after the point { $place }
plots-caution-runs-back = Between two neighboring points the curve runs back on itself, by { $distance } of the chord, which the deviation at the points does not show. Fewer control points or more smoothing keep it on the course of its points.
plots-fact-rounding-tip = The largest error the rounding of the points alone causes
plots-rounding-decimals =
    { $rounding }, { $decimals ->
        [one] { $decimals } decimal
       *[other] { $decimals } decimals
    }
plots-rounding-tolerance-below = the tolerance { $tolerance } is below it
plots-deviation-summary = max { $deviation }

plots-fact-curvature-extrema = Curvature extrema
plots-fact-inflections = Inflections
plots-fact-max-curvature = Max curvature
plots-fact-roughness = Roughness ∫(dκ/ds)² ds
plots-fairness-summary =
    { $extrema ->
        [one] { $extrema } extremum
       *[other] { $extrema } extrema
    }, { $inflections ->
        [one] { $inflections } inflection
       *[other] { $inflections } inflections
    }
plots-fairness-summary-uncounted =
    { $extrema ->
        [one] { $extrema } extremum
       *[other] { $extrema } extrema
    }, inflections not counted

# A junction's block; $place is "at the nose", "at x 0.300, upper side"
# (plots-place-at) or its number.
plots-junction-head = Junction { $place }
# $mix: yes of a mix, which was not fitted.
plots-junction-head-fitted =
    { $mix ->
        [yes] Junction { $place }, { $continuity }
       *[no] Junction { $place }, fitted { $continuity }
    }
plots-junction-caution = Junction { $place }: { $caution }
plots-fact-gap = Gap
plots-fact-tangent-angle = Tangent angle
plots-fact-curvature-jump = Δκ
plots-fact-curvature-slope-jump = Δ dκ/ds
# The Junctions group's head: how many and as fitted ($fitted: yes, mix of a
# mix, which was not fitted, or no where the continuity is not known).
plots-junctions-summary =
    { $fitted ->
        [yes]
            { $count ->
                [one] { $count } junction
               *[other] { $count } junctions
            }, fitted { $continuity }
        [mix]
            { $count ->
                [one] { $count } junction
               *[other] { $count } junctions
            }, { $continuity }
       *[no]
            { $count ->
                [one] { $count } junction
               *[other] { $count } junctions
            }
    }
# A lone junction that jumps.
plots-junctions-summary-jumps =
    { $fitted ->
        [yes] { $count } junction, fitted { $continuity }, jumps
        [mix] { $count } junction, { $continuity }, jumps
       *[no] { $count } junction, jumps
    }
# Several junctions, $jumped of them jump.
plots-junctions-summary-some-jump =
    { $fitted ->
        [yes]
            { $count } junctions, fitted { $continuity }; { $jumped ->
                [one] { $jumped } jumps
               *[other] { $jumped } jump
            }
        [mix]
            { $count } junctions, { $continuity }; { $jumped ->
                [one] { $jumped } jumps
               *[other] { $jumped } jump
            }
       *[no]
            { $count } junctions; { $jumped ->
                [one] { $jumped } jumps
               *[other] { $jumped } jump
            }
    }

plots-fact-optimizer = Optimizer
plots-fact-degree = Degree
plots-fact-control-points = Control points
plots-in-the-chain = { $count } in the chain
plots-fact-interior-knots = Interior knots
# Where the curve of a stored mix lies: its nose, and the length and angle of its chord.
plots-fact-nose = Nose
plots-nose-at = x { $x }, y { $y }
plots-fact-chord-length = Chord length
plots-fact-chord-angle = Chord angle
plots-fact-g0-at-corners = G0 at corners
plots-fact-smoothing = Smoothing
plots-curve-summary = degree { $degree }, { $counts }
plots-curve-summary-optimizer = { $optimizer }, degree { $degree }, { $counts }

plots-fact-max-thickness = Max thickness
plots-fact-max-camber = Max camber
plots-fact-leading-edge-radius = Leading-edge radius
plots-at-chord = { $value }% at { $x }% chord
plots-shape-summary = { $thickness }% thick at { $x }%, { $camber }% camber

plots-fact-fits = Fits
plots-fact-converged = Converged
plots-solver-lead =
    { $evaluations ->
        [one] { $evaluations } evaluation
       *[other] { $evaluations } evaluations
    }, { $converged ->
        [yes] converged
       *[no] not converged
    }
plots-solver-lead-optimizer =
    { $optimizer }, { $evaluations ->
        [one] { $evaluations } evaluation
       *[other] { $evaluations } evaluations
    }, { $converged ->
        [yes] converged
       *[no] not converged
    }
