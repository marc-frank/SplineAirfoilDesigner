# SplineAirfoilDesigner: English (en) texts of the window: menus, the status line, the message log, notices, overlays, the update check, undo and redo (Fluent).
#
# Every id in this file starts with "window-"; ids are unique across all
# .ftl files (a test fails on a repeat). Copy rules as in main.ftl.

## Menus (app.rs): why an item is not available

window-busy = Cancel the fit first (Esc)
# The same where what was asked for names no control: what to cancel it for.
window-busy-to = { window-busy } { $purpose ->
        [open] to open a file
        [airfoil] to show another airfoil
        [run] to show another run
        [tab] to switch projects
       *[defaults] to restore the default settings
    }
window-at-defaults = These fields hold the default settings
window-restore-defaults-tip = Set every fit setting to its default (Ctrl+Z takes it back)
window-no-project = No project yet: open an airfoil first (Ctrl+O)
window-no-fit = Fit a spline first (Ctrl+Enter)
window-no-files = Needs Chrome or Edge, which can open folders and files directly
window-select-runs-first = Select runs in the log first
window-no-runs-yet = No runs yet: fit an airfoil first
window-selected-no-runs = The selected airfoils have no run yet
window-browser-closes-page = The browser closes the page
window-nothing-to-undo = Nothing to undo
window-nothing-to-redo = Nothing to redo
window-no-deleted-runs = No deleted runs to restore
window-no-airfoil-on-screen = No airfoil on screen
window-open-airfoil-to-fit = Open an airfoil to fit it (Ctrl+O)
window-no-fit-running = No fit is running
window-no-filter-set = No filter is set
window-run-column-always = This column always shows

## Menus (app.rs): items

# Edit > Undo and Redo, naming the step they take ($step: "control
# points 25 to 30", "degree and control points", "4 settings").
window-undo = &Undo
window-undo-step = &Undo { $step }
window-redo = &Redo
window-redo-step = &Redo { $step }
# What the status line says once they took it.
window-undone = Undone
window-undone-step = Undone: { $step }
window-redone = Redone
window-redone-step = Redone: { $step }
# Edit > Restore deleted runs with no deletion to name (runlog.ftl names one).
window-restore-deleted = Restore &deleted runs
# Fit > Live preview.
window-live-minimal = &Minimal
window-live-moderate = M&oderate
window-live-detailed = &Detailed
# File > Open recent.
window-clear-recent = &Clear recent files
window-no-recent-files = No recent files

## The menu bar's right end: the version and the update

window-version-tip = { $name }. Click to check for a newer release.
window-version-tip-newer = { $name }. { $version } is available. Click to check again.
# The window's buttons in its title bar (Windows).
window-minimize = Minimize
window-maximize = Maximize
window-restore = Restore
window-close = Close
# The tabs of the open projects: the cross of one, the list of all.
window-close-project = Close { $name }
window-open-projects = Open projects
window-update-button = Update to { $version }
window-update-tip = { $app } { $version } is available: see what changed and download it.

## Status line (app.rs)

# A rule adjusted a field: its name and the rule's note.
window-adjusted = { $field }: { $note }
window-restored-defaults = Restored the default settings

## The drop overlay (app.rs): what a drop of the files dragged over the window does

window-drop-file = Drop to open the file
window-drop-unnamed = Drop to open { $count ->
        [one] { $count } file
       *[other] { $count } files
    }: every project in a tab of its own, else every airfoil (.dat)
window-drop-name = Drop to open { $name }
# $others: other files are dropped with the projects, which do not open.
window-drop-projects = Drop to open { $count ->
        [one] { $count } project
       *[other] { $count } projects
    }{ $others ->
        [yes] , not the other files
       *[no] {""}
    }
window-drop-airfoils = Drop to open { $count ->
        [one] { $count } airfoil
       *[other] { $count } airfoils
    }
window-drop-folder = Drop to open the airfoils in { $name }
window-drop-mixed = Drop to open the airfoils of { $count ->
        [one] { $count } file and folder
       *[other] { $count } files and folders
    }

## Settings column (sidebar.rs)

window-open-tip = Open an airfoil coordinate file or a project (Ctrl+O)
window-needs-varpro = A tolerance search needs VarPro LM (Optimizer)
# Between the two ends of a swept range.
window-sweep-to = to
window-sweep-end-name = { $name }, end value
# A range of values: "8 to 30".
window-range = { $from } to { $to }
window-load-holds-run = The fields hold the settings of run { $run }
window-load-holds-search = The fields hold the settings of search { $search }
window-load-run = Load the settings of run { $run }, selected in the log, into the fields (Enter in the log)
window-load-search = Load the settings of search { $search }, selected in the log, into the fields (Enter in the log)
window-hide-sidebar = Hide the sidebar (Ctrl+B)
window-show-sidebar = Show the sidebar (Ctrl+B)
window-no-airfoil-loaded = No airfoil loaded
window-no-airfoil-hint = Open a .dat file or a project (Ctrl+O)
# Under the airfoil's name: its points and the decimals of its file.
window-airfoil-detail = { $points ->
        [one] { $points } point
       *[other] { $points } points
    }, { $decimals ->
        [one] { $decimals } decimal
       *[other] { $decimals } decimals
    }
window-from-airfoil = From the airfoil
window-tol-decimals = One unit of the file's last decimal
window-tol-noise = Set by the noise of the points
window-tol-size = One millionth of the chord
window-cancelled = Cancelled
window-knot-gap-tip =
    Smallest spacing of free knots, as a fraction of a section.
    Closer knots follow the data more tightly but can bend the curve sharply between the points, and fits take longer.

# What a junction's continuity asks of the curve there.
window-continuity-g0 = G0: sections meet continuously, allowing a sharp corner
window-continuity-c0 = C0: sections meet continuously, allowing a sharp corner
window-continuity-g1 = G1: tangent direction matches across the junction (standard CAD G1 continuity; lost when airfoils are mixed)
window-continuity-g2 = G2: curvature matches across the junction (standard CAD G2 continuity; lost when airfoils are mixed)
window-continuity-g3 = G3: rate of curvature change matches across the junction (standard CAD G3 continuity; lost when airfoils are mixed)
window-continuity-c1 = C1: the first derivatives match across the junction (stricter than G1, requiring more control points; kept when airfoils are mixed)
window-continuity-c2 = C2: the first two derivatives match across the junction (stricter than G2, requiring more control points; kept when airfoils are mixed)
window-continuity-c3 = C3: the first three derivatives match across the junction (stricter than G3, requiring more control points; kept when airfoils are mixed)

# Where the points have a corner: $places lists window-place-nose and
# window-place-x items; $count is how many.
window-place-x = x { $x }
window-corner-at = { $count ->
        [one] At { $places }
       *[other] At { $places }
    }
window-corner-at-tip = A junction sits on a point where the points bend sharply, far more than beside it.
window-corner-sparse = Unclear, sparse points
window-corner-sparse-tip = The points bend sharply at a junction, but they are more than 1% of the chord apart there, and the sides do not meet at the point: too few to tell a corner from a tight bend. Not joined with G0.
window-corner-none = No junction on a corner
window-corner-none-tip = { $count ->
        [one] The points have a corner at { $places }, where the Sections setting places no junction: it is fitted like the rest of its side.
       *[other] The points have corners at { $places }, where the Sections setting places no junction: each is fitted like the rest of its side.
    }

# Where a junction sits (x/c along the chord).
window-place-nose = the nose
window-place-nose-short = nose
window-place-upper = x { $x }, upper side
window-place-lower = x { $x }, lower side

# The settings as the state line, the ticks and Edit > Undo name them.
window-field-goal = goal
window-field-target = target
window-field-max-deviation = max deviation
window-field-rms-deviation = RMS deviation
window-field-degree = degree
window-field-start-count = start count
window-field-control-points = control points
window-field-bezier = Bézier
window-field-sections = sections
window-field-continuity = continuity
window-field-per-junction = continuity per junction
window-field-corners = corners
window-field-optimizer = optimizer
window-field-knots = knots
window-field-parameterization = parameterization
window-field-knot-spacing = knot spacing
window-field-smoothing = smoothing
window-field-junctions = junction positions
# Values a run used.
window-used-single-spans = single spans
window-used-several-spans = several spans
window-used-corners-g0 = G0 at corners
window-used-corners-none = no G0 at corners
window-used-optimized-positions = optimized positions
window-used-fixed-positions = fixed positions
# A step of the settings: "control points 25 to 30".
window-step-change = { $name } { $from } to { $to }
window-step-settings = { $count ->
        [one] { $count } setting
       *[other] { $count } settings
    }

# The state line: how the settings stand to the shown run.
window-ref-run = run { $run }
window-ref-search = search { $search }
window-state-same = Same as { $reference }
window-state-differs = Differs from { $reference } in { $fields }
window-state-more = { $fields } and { $count } more
window-state-fitting = Fitting with these settings. Esc cancels.
window-state-no-run = No run shown
# A stored mix, which no fit made: the state line, and why Load settings is not available for it.
window-state-mix = Run { $run } is a mix and has no fit settings
window-tick-run = Run { $run } used { $value }
window-tick-search = Search { $search } used { $value }

# What a closed section's head says.
window-head-tolerance = Tolerance { $tolerance }
window-head-tolerance-max = Tolerance { $tolerance }, max deviation
window-head-tolerance-rms = Tolerance { $tolerance }, RMS deviation
window-head-degree = Degree { $degree }
window-head-count = { $count } control points
window-head-count-from = from { $count } control points
window-head-from = from { $count }
window-head-sections = { $sections } sections
window-head-one-section = 1 section
window-head-varpro-uniform = VarPro LM, uniform knots, smoothing { $smoothing }
window-head-varpro-free = VarPro LM, free knots, spacing { $spacing }, smoothing { $smoothing }
window-head-varpro-uniform-short = VarPro LM, uniform, smoothing { $smoothing }
window-head-varpro-free-short = VarPro LM, free, spacing { $spacing }, smoothing { $smoothing }
window-head-lsq-centripetal = Direct LSQ, centripetal
window-head-lsq-arc-length = Direct LSQ, arc length

## The Fit area (sidebar.rs): the plan line and the busy button

window-fit-more = Fit all the airfoils or the selected ones
window-progress-evaluations = { $count ->
        [one] { $count } evaluation
       *[other] { $count } evaluations
    }
window-progress-search = searching, fit { $fit }
window-progress-steps = fit { $fit } of { $of }
window-plan-starting = Starting the fit.
window-plan-tolerance-max = Tolerance search: from { $start } control points to a count that keeps every point within { $tolerance }; one control point fewer misses it.
window-plan-tolerance-rms = Tolerance search: from { $start } control points to a count that keeps the RMS deviation within { $tolerance }; one control point fewer misses it.
window-plan-fit = Fit { $count } control points, degree { $degree }.
window-plan-fit-joined = Fit { $count } control points, degree { $degree }, { $continuity }.
# A sweep's plan: its parts, then how many fits or searches.
window-sweep-from-count = from { $count } control points
window-sweep-count-range = control points { $range }
window-sweep-count-per-section = { $count } control points a section
window-sweep-degree = degree { $degree }
window-sweep-sections-range = sections { $range }
window-sweep-smoothing = smoothing { $range }
window-sweep-within-max = every point within { $tolerance }
window-sweep-within-rms = the RMS deviation within { $tolerance }
window-sweep-fits = { $count ->
        [one] { $count } fit
       *[other] { $count } fits
    }: { $parts }.
window-sweep-searches = { $count ->
        [one] { $count } tolerance search
       *[other] { $count } tolerance searches
    }: { $parts }.
window-sweep-left-out = { $count ->
        [one] 1 is left out, with too few control points for its degree and junctions or too low a degree for its continuity.
       *[other] { $count } are left out, with too few control points for their degree and junctions or too low a degree for their continuity.
    }
# What the running job does ($nth is the English ordinal suffix's
# category of $n: one, two, few or other).
window-fit-words = { $count } control points, degree { $degree }
window-fit-words-joined = { $count } control points, degree { $degree }, { $continuity }
window-doing-fit = Fitting { $what }.
window-doing-search = Tolerance search: fit { $fit }, from { $counts } control points.
window-doing-search-last-max = Tolerance search: fit { $fit }; the last fitted { $counts } control points with a max deviation of { $error }.
window-doing-search-last-rms = Tolerance search: fit { $fit }; the last fitted { $counts } control points with an RMS deviation of { $error }.
window-doing-sweep = Fitting the { $n }{ $nth ->
        [one] st
        [two] nd
        [few] rd
       *[other] th
    } of { $of }.
window-doing-sweep-step = Fitting the { $n }{ $nth ->
        [one] st
        [two] nd
        [few] rd
       *[other] th
    } of { $of }: { $step }.
window-doing-lowest = Lowest RMS deviation so far { $rms }.
window-doing-airfoil = Fitting { $name }.
window-doing-airfoil-step = Fitting { $name }: { $step }.
window-doing-airfoils = Fitting { $name }, the { $n }{ $nth ->
        [one] st
        [two] nd
        [few] rd
       *[other] th
    } of { $of } airfoils.
window-doing-airfoils-step = Fitting { $name }, the { $n }{ $nth ->
        [one] st
        [two] nd
        [few] rd
       *[other] th
    } of { $of } airfoils: { $step }.

## Junction chain (chain.rs)

window-junction-number = Junction { $number }
window-junction-at = Junction at { $place }
window-junction-set-own = { $spec }, set apart from Continuity
window-junction-set-continuity = { $spec }, as Continuity
window-junction-tip = { $title }: { $set }
window-junction-tip-corner =
    { $title }: { $corner }, on a corner of the data (Corners).
    Without Corners: { $set }
window-chain-more = +{ $count } more
window-chain-more-name = More junctions
window-chain-more-tip = The other junctions
window-same-as-continuity = Same as Continuity ({ $continuity })

## The sheet (sheet.rs)

window-invitation = Start with an airfoil
window-start-open = Open an airfoil or a project
window-start-naca = New NACA airfoil
window-start-drop = Or drop .dat files, a folder or a .splineairfoil file here.
window-recent-files = Recent files
window-hide-trace = Hide the trace
window-show-trace = Show the trace
window-show-report-column = Show the report column
window-stop-comparing = Stop comparing (Esc)
window-export = Export
window-no-airfoil = No airfoil
# The shown run in the title row, after the airfoil's name.
window-run-fitting = fitting
window-run-of-search = run { $run } of search { $search }
window-not-fitted-yet = not fitted yet
# The airfoil on screen has runs, none of them shown.
window-no-run-shown = no run shown
# A junction's chip on the profile ($at: "at the nose", or its number).
window-chip-corner = { $label }, corner
# $mix: yes of a mix, which was not fitted.
window-junction-fitted =
    { $mix ->
        [yes] Junction { $at }, { $label }
       *[no] Junction { $at }, fitted { $label }
    }
# The spaces in a quantity and before its number are no-break spaces.
window-junction-fitted-measured =
    { $mix ->
        [yes] Junction { $at }, { $label }: gap { $gap }, angle { $angle }, Δκ { $dk }, Δ dκ/ds { $ddk }
       *[no] Junction { $at }, fitted { $label }: gap { $gap }, angle { $angle }, Δκ { $dk }, Δ dκ/ds { $ddk }
    }
# The worst point's callout.
window-callout = Max deviation { $deviation }
window-callout-times = Max deviation { $deviation }, { $times } times the tolerance
window-worst-no-airfoil = There is no worst point: open an airfoil (Ctrl+O) and fit it
window-worst-fitting = The worst point shows when the fit is done
window-worst-failed = The fit failed, so there is no worst point
window-worst-unfitted = There is no worst point to zoom to: fit the airfoil first
window-worst-no-run = There is no worst point to zoom to: pick a run or fit the airfoil
window-worst-mix = A mix was not fitted to points, so it has no worst point

## Controls (widgets.rs)

window-temperature = Temperature
window-copy = Copy
window-copied = Copied
window-sweep-tip = Sweep a range of values: one fit per value, or per combination with the other swept settings
window-number-unreadable = Type a number, such as 1000, 1e-5 or { $half }
window-whole-number-unreadable = Type a whole number, such as 1000
window-number-thousands-or-ones = A thousand or one? Write { $thousands } or { $ones }
window-cancel = Cancel
window-cancelling = Cancelling...
window-remove-token = Remove { $token }
window-remove-filter = Remove this filter
window-search-columns = Search columns
window-no-column = No column matches

## Keyboard shortcuts (keys.rs): keys said in words

window-key-redo = Ctrl+Y or Ctrl+Shift+Z
window-key-open-menu = Alt and its underlined letter
window-key-shift-move = Shift with a move
window-key-ctrl-move = Ctrl with a move
window-key-box-select = Shift+drag, Ctrl+Shift+drag
window-key-filter = Ctrl+F or /
window-key-filter-pop = Backspace in the empty filter
window-key-filter-remove = Backspace or Delete
window-key-filter-keep = Enter in the filter
window-key-filter-clear = Esc in the filter
window-key-col-sort = Enter or Space
window-key-col-keep = Enter in the condition
window-key-col-add = Shift+Enter in the condition
window-key-presets = 0 to 3
window-key-recent = 1 to 5

# The step chevrons of a number field, for a screen reader.
window-step-up = Increase
window-step-down = Decrease
# The cross at the right of a text field, for a screen reader.
window-clear-field = Clear
