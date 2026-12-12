# SplineAirfoilDesigner — English (en) UI copy & tooltips (Fluent)
#
# Copy rules (Logbook design language):
# - Sentence case everywhere (except the product name SplineAirfoilDesigner)
# - Spelled out ("control points", "points", never "pts")
# - Consistent American English (color, center, license, neighbor, minimize)
# - No trailing colons on labels; no emoji, bullets, or middle dots
# - Icon-button tooltips include their keyboard shortcut in parentheses

## Menus & top bar

menu-file = &File
menu-edit = &Edit
menu-fit = F&it
menu-runs = &Runs
menu-view = &View
menu-help = &Help

menu-new-naca = &New NACA airfoil...
menu-open-airfoil = &Open airfoil...
menu-open-folder = Open &folder of airfoils...
menu-open-recent = Open &recent
menu-clear-recent = &Clear recent files
menu-save-airfoil = Save fitted airfoil (.dat)...
menu-save-spline = Save spline (.spline.dat)...
menu-save-splines = Save splines of the selected runs...
menu-export-cad = Export CAD (STEP, IGES, DXF)...
menu-new-project = Ne&w project
menu-open-project = Open &project...
menu-save-project = &Save project
menu-save-project-as = Save project &as...
menu-export-parquet = Export runs as Parquet...
menu-exit = E&xit

menu-copy-runs = &Copy selected runs
menu-delete-runs = De&lete selected runs
menu-restore-runs = Restore &deleted runs
menu-paste-airfoil = &Paste airfoil
menu-remove-airfoil = Re&move airfoil from project

menu-fit-spline = &Fit spline
menu-cancel-fit = &Cancel
menu-load-settings = &Load settings
menu-restore-defaults = &Restore default settings
menu-live-preview = Live &preview
menu-live-minimal = &Minimal
menu-live-moderate = M&oderate
menu-live-detailed = &Detailed

menu-filter-runs = &Filter runs
menu-clear-filters = &Clear all filters
menu-invert-filter = &Invert filter
menu-next-attention = &Next run that needs attention
menu-prev-attention = Pre&vious run that needs attention
menu-rows = &Rows
menu-columns = C&olumns
menu-chart = C&hart
menu-only-differences = Only &differences
menu-shown-columns = &Shown columns
menu-reset-column-order = Put the columns in their first &order

menu-fit-report = &Fit report
menu-sidebar = &Sidebar
menu-explorer = Project &explorer
menu-trace = Tr&ace
menu-report-column = &Report column
menu-theme = &Theme...
menu-motion = Scrolling and &zooming...
menu-preferences = &Preferences...
menu-trace-deviation = &Deviation
menu-trace-curvature = &Curvature

menu-shortcuts = &Keyboard shortcuts
menu-about = &About
menu-check-updates = Check for &updates
menu-check-on-start = Check when the app &starts

menu-open-airfoil-tip = Open an airfoil file or project (Ctrl+O)
menu-select-runs-first = Select runs in the log first
menu-project-empty = Project is already empty
menu-no-runs-yet = Fit an airfoil first
menu-browser-closes-page = Close the browser tab to exit
menu-nothing-to-undo = Nothing to undo
menu-nothing-to-redo = Nothing to redo
menu-no-deleted-runs = No deleted runs to restore
menu-no-airfoil = No airfoil loaded
menu-open-airfoil-to-fit = Open an airfoil to fit (Ctrl+O)
menu-no-fit-running = No fit is running
menu-no-filter-set = No filter is active
menu-columns-only-differences = Only available in Columns view (P)
menu-run-column-always-shown = The Run column is always visible
menu-window-too-narrow-report = Window is too narrow for the side column; use the Report tab instead
menu-no-recent-files = No recent files
menu-recent-files-hint = Recently opened files appear here
menu-cancel-fit-first = Cancel the running fit first (Esc)
menu-settings-already-default = Fit settings are already at their defaults
menu-restore-defaults-tip = Reset all fit settings to their defaults (Ctrl+Z to undo)
menu-no-project-yet = Open an airfoil first to start a project (Ctrl+O)
menu-fit-spline-first = Fit a spline first (Ctrl+Enter)
menu-needs-chrome-or-edge = Requires Chrome or Edge for direct folder and file access
menu-update-check-again = { $name }. Version { $version } is available. Click to check again.
menu-update-check-tip = { $name }. Click to check for a newer release.
menu-update-available-tip = { $name } { $version } is available. Click to view release notes and download.

## UI labels — Sidebar & Choices

label-fit-settings = Fit settings
label-airfoil = Airfoil
label-goal = Goal
label-target = Target
label-max-deviation = Max deviation
label-rms-deviation = RMS deviation
label-degree = Degree
label-control-points = Control points
label-start-count = Start count
label-step = Step
label-bezier = Bézier
label-single-span = Single span
label-sections = Sections
label-continuity = Continuity
label-per-junction = Per junction
label-corners = Corners
label-join-g0 = Join with G0
label-optimizer = Optimizer
label-knots = Knots
label-parameterization = Parameterization
label-knot-spacing = Knot spacing
label-smoothing = Smoothing
label-junctions = Junctions
label-optimize-positions = Optimize positions
label-live-preview = Live preview
label-curve = Curve
label-solver = Solver
label-auto = Auto
label-fit-spline = Fit spline

choice-fixed-count = Fixed count
choice-tolerance = Tolerance
choice-uniform = Uniform
choice-free = Free
choice-centripetal = Centripetal
choice-arc-length = Arc length
choice-minimal = Minimal
choice-moderate = Moderate
choice-detailed = Detailed

## UI labels — Panels, tabs & Preferences

tab-profile = Profile
tab-trace = Trace
tab-report = Report
tab-points = Points
tab-data = Data
tab-control-points = Control points
tab-rows = Rows
tab-columns = Columns
tab-chart = Chart

toggle-curve = Curve
toggle-polygon = Control polygon
toggle-knots = Knots
toggle-comb = Curvature comb
toggle-points = Curvature points
toggle-deviation = Deviation

prefs-title = Preferences
prefs-appearance = Appearance
prefs-mode = Mode
prefs-mode-system = System
prefs-mode-light = Light
prefs-mode-dark = Dark
prefs-temperature = Temperature
prefs-cool = Cool
prefs-warm = Warm
prefs-neutral = Neutral
prefs-language = Language
prefs-language-system = System
prefs-language-system-tip = Follow the operating system's language
prefs-motion = Motion
prefs-scrolling = Scrolling
prefs-zooming = Zooming
prefs-default = Default
prefs-runs = Runs
prefs-profiles = Profiles
prefs-profiles-show = Show each airfoil's outline in the log
prefs-close = Close
prefs-off = Off
prefs-ms-suffix =  milliseconds

## Sidebar — Fit settings

sidebar-open-tip = Open an airfoil coordinate file or project (Ctrl+O)
sidebar-tolerance-needs-varpro = Tolerance search requires VarPro LM (Solver)
sidebar-tolerance-only = Available only when Goal is set to Tolerance
sidebar-sweep-end-tip = End value of the parameter sweep
sidebar-sweep-step-tip = Step size between swept values
sidebar-restore-defaults = Restore default settings
sidebar-load-settings = Load settings
sidebar-hide = Hide the sidebar (Ctrl+B)
sidebar-show = Show the sidebar (Ctrl+B)
sidebar-no-airfoil = No airfoil loaded
sidebar-no-airfoil-hint = Open a .dat file or project (Ctrl+O)
sidebar-fit-running = Fitting with these settings. Press Esc to cancel.
sidebar-no-run-shown = No run shown
sidebar-same-as-run = Settings match run { $run }
sidebar-same-as-search = Settings match search { $search }
sidebar-load-run-tip = Load settings from run { $run } into these fields (Enter in the log)
sidebar-load-search-tip = Load settings from search { $search } into these fields (Enter in the log)
sidebar-load-select-one = Select a single run in the log to load its settings

sidebar-goal-fixed-tip = Fit using the specified number of control points per section
sidebar-goal-tolerance-tip = Find the fewest control points that keep the airfoil within the target tolerance
sidebar-target-max-tip = Keep every data point within the tolerance of the curve
sidebar-target-rms-tip = Keep the root mean square distance of all data points within the tolerance (individual points may exceed it)
sidebar-tol-max-tip = Maximum allowed orthogonal distance from any data point to the curve, in chords
sidebar-tol-rms-tip = Target root mean square orthogonal distance from the data points to the curve, in chords
sidebar-tol-auto-derived-tip = Derived from the airfoil data; uncheck Auto to enter a custom tolerance
sidebar-tol-auto-tip = Derive the tolerance from the file's decimal precision and estimated point noise
sidebar-tol-note-decimal = One unit of the file's last decimal place
sidebar-tol-note-noise = Estimated from data point noise
sidebar-tol-note-millionth = One millionth of the chord

sidebar-bezier-degree-locked = In Bézier mode, tolerance search adjusts degree together with control points
sidebar-degree-tip = Polynomial degree of each B-spline section (typically 3, 4, or 5)
sidebar-count-locked = Automatically chosen during tolerance search
sidebar-count-tip = Control points per section. More points allow tighter fits but take longer to optimize.
sidebar-bezier-tip =
    On: each section is a single-span Bézier curve (control points = degree + 1); tolerance search adjusts degree and count together.
    Off: degree and control points are independent, allowing multi-span B-splines.
sidebar-sections-tip = Number of spline sections joined end to end. Two sections (default) split the upper and lower surfaces at the leading edge.
sidebar-one-section-no-junctions = A single section has no junctions
sidebar-direct-lsq-parametric = Direct LSQ always uses parametric (C) continuity
sidebar-per-junction-tip = Override continuity at individual junctions; click a chip to change it
sidebar-corners-tip =
    Allow a G0 (or C0) corner at any junction that lands on a sharp corner in the data, preventing curvature spikes at a sharp nose.
    Off applies Continuity to every junction.
sidebar-corner-detected = A junction lands on a sharp corner in the data.
sidebar-corner-sparse-title = Unclear, sparse points
sidebar-corner-sparse-tip = The points bend sharply near a junction, but spacing exceeds 1% chord and the two sides do not meet at a vertex, so no G0 corner is inserted.
sidebar-corner-no-junction-title = Corner outside junctions
sidebar-corner-no-junction-tip = A sharp corner was detected at { $where }, where Sections does not place a junction; it will be fitted smoothly.

sidebar-continuity-g0 = { $letter }0: sections meet continuously, allowing a sharp corner
sidebar-continuity-g = G{ $order }: { $what } matches across the junction (standard CAD G{ $order } continuity)
sidebar-continuity-c = C{ $order }: { $derivatives } match across the junction with respect to the data parameter (stricter than G{ $order }, requiring more control points)
sidebar-continuity-tangent = tangent direction
sidebar-continuity-curvature = curvature
sidebar-continuity-curvature-rate = rate of curvature change
sidebar-continuity-deriv-1 = the first derivative
sidebar-continuity-deriv-2 = the first two derivatives
sidebar-continuity-deriv-3 = the first three derivatives

sidebar-knots-uniform-tip = Keep knots evenly spaced in the curve parameter
sidebar-knots-free-tip = Optimize knot positions to reduce deviation
sidebar-knots-spacing-locked = Available only with Free knots; uniform knots are evenly spaced
sidebar-knots-spacing-tip = Minimum gap between free knots as a fraction of a section. Smaller gaps follow tight features closer but can introduce oscillations and slow down fitting.
sidebar-smoothing-tip = Bending-energy weight for VarPro LM (0 disables smoothing; default { $default })
sidebar-param-centripetal-tip = Space initial parameters by the square root of chord distances; follows high-curvature noses more closely
sidebar-param-arc-tip = Space initial parameters proportionally to arc length along the data points
sidebar-optimize-junctions-tip = Allow junction coordinates to move freely to best fit the shared point instead of pinning them to the data vertex

sidebar-live-minimal-tip = Update plots only when the fit finishes
sidebar-live-moderate-tip = Refresh plots once per second while fitting
sidebar-live-detailed-tip = Refresh plots on every iteration while fitting (slower)
sidebar-cancel-sweep-tip = Stop the sweep (Esc)
sidebar-cancel-airfoils-tip = Stop fitting the airfoils (Esc)
sidebar-cancel-search-tip = Stop the tolerance search (Esc)
sidebar-cancel-fit-tip = Stop the fit (Esc)
sidebar-fit-tip = Fit the spline (Ctrl+Enter)
sidebar-fit-batch-disabled = Open an airfoil first to fit multiple airfoils (Ctrl+O)
sidebar-fit-batch-tip = Fit all airfoils or the selected airfoils in the project

## Sheet, profile plot & overlays

sheet-start-heading = Start with an airfoil
sheet-hide-trace = Hide the trace
sheet-show-trace = Show the trace
sheet-show-report = Show the report column
sheet-stop-comparing = Stop comparing runs (Esc)
sheet-export-tip = Export the shown fit
sheet-export-disabled-tip = Fit the airfoil first to export
sheet-control-polygon-tip = Show control points and control polygons for each section
sheet-knots-tip = Mark knot locations along each section
sheet-drop-hint = Or drop .dat files, a folder, or a .splineairfoil project here.
sheet-no-worst-no-airfoil = Open an airfoil (Ctrl+O) and fit it to inspect the worst point
sheet-no-worst-fitting = The worst point appears once the fit finishes
sheet-no-worst-failed = The fit failed, so there is no worst point
sheet-no-worst-unfitted = Fit the airfoil first to zoom to the worst point

plot-autoscale-tip = Reset view to fit all data (double-click plot)
plot-worst-offscreen-tip = Worst point is off-screen. Click or press Z to zoom to it.
plot-worst-tip = Zoom to worst point (Z); press Z again to return

overlay-curve-tip = Show the fitted curve (click arrow for sampling density)
overlay-curve-settings = Curve settings
overlay-curve-density-tip = Number of evaluation points per section. Higher values stay smooth at deep zoom.
overlay-comb-tip = Show curvature comb along curve normals in side colors (click arrow for quantity, scale, and density)
overlay-comb-settings = Curvature comb settings
overlay-comb-compressed-tip = Compress large curvature values logarithmically (like the trace) so the leading edge stays in view
overlay-comb-linear-tip = Draw every tooth strictly proportional to its value
overlay-comb-auto-tip = Scale automatically so the median tooth is 8 points long at any zoom
overlay-comb-fixed-tip = Fixed tooth length in chords per unit value (consistent across runs; compressed mode applies log scaling above 1)
overlay-comb-scale-tip = Comb tooth length in chords per unit value on a unit-chord airfoil
overlay-deviation-tip = Show orthogonal point deviations outward from the curve; alert red marks points past the tolerance (click arrow for scale)
overlay-deviation-settings = Deviation settings
overlay-deviation-auto-tip = Scale automatically so the tolerance (or largest deviation) is 14 points long at any zoom
overlay-deviation-fixed-tip = Magnify deviations and the tolerance band by the fixed factor below
overlay-deviation-scale-tip = Magnification factor applied to deviations and the tolerance line (1 is true to scale)
overlay-points-tip = Mark curvature extrema (dots) and inflections (rings); click arrow for data curvature in the trace
overlay-points-settings = Curvature points settings
overlay-data-curvature-tip = Show discrete data curvature from 3-point circles in the trace; highlights noise or mistyped points as scatter around the fitted curve

## Trace

trace-unfitted-hint = Fit the airfoil to measure point deviations along the outline.
trace-failed-hint = The fit failed, so there is nothing to measure.
trace-axis-tip = Outline station axis, stretched near the nose (half arc length, half turning angle) so leading-edge curvature stays legible
trace-data-curvature-toggle = Show discrete data curvature in the trace
trace-show-on-profile = Show on profile
trace-quantity-tip = Choose the derivative shown in the trace and curvature comb
trace-deviation-tip = Orthogonal deviation of each data point along the outline (up = outside the curve, down = inside)

## Report & Points

report-empty-lead = Fit metrics appear here once a run is shown: deviation, fairness, continuity, and airfoil shape.
report-empty-action = Fit the airfoil (Ctrl+Enter) or select a run.
report-fitting-wait = Fit metrics will appear here when the fit finishes.
report-hide = Hide the report column
report-copy-tip = Copy the report as tab-separated text for spreadsheets
report-copy-table-tip = Copy the table as tab-separated text for spreadsheets
report-normalize-tip = Transform this run so its fitted curve runs from (0, 0) to (1, 0). Other runs and raw airfoil points stay unchanged.
report-normalized-note = Normalized and aligned to its fitted curve. The raw airfoil points are unchanged; this run displays them transformed.
report-revert-tip = Revert this run to its original fitted coordinates
report-max-dev-tip = Largest orthogonal distance from any data point to the curve
report-rms-dev-tip = Root mean square orthogonal distance of all data points to the curve
report-rounding-tip = Largest geometric error attributable to coordinate rounding alone
report-loss-x-iter-tip = Plot solver iterations on the horizontal axis
report-loss-x-time-tip = Plot elapsed fit time on the horizontal axis
report-log-none-tip = Linear scale on both axes
report-log-x-tip = Logarithmic horizontal axis, linear vertical axis
report-log-y-tip = Linear horizontal axis, logarithmic vertical axis
report-log-both-tip = Logarithmic scale on both axes
report-points-no-airfoil = Open or create an airfoil to view its coordinates
report-points-no-fit = Fit the airfoil to view its control points
report-points-data-tip = Airfoil data points as loaded
report-points-cp-tip = Control points of the shown fit
report-no-run-selected = Select a run to view details

## Project explorer / Run log

log-no-project = Fitted runs appear here so you can compare, reload settings, and save as a project.
log-no-match = No runs match the current filters.
log-no-airfoil-match = No airfoils match the current filters.
log-chart-empty = Each run appears as a point here. Fit an airfoil to plot the first run.
log-sweep-chart-tip = The chart follows the running sweep and returns to your chosen axes when it finishes
log-filter-hint = Filter runs by text or comparison, such as >1e-5 (RMS deviation)
log-not-used-tip = Not used by this run
log-no-attention = No runs need attention
log-no-other-attention = No other runs need attention
log-follow-newest-tip = Jump to the newest run and follow incoming runs
log-clear-filters-tip = Clear filter text, tokens, and column filters
log-hide = Hide the project explorer (Ctrl+Shift+E)
log-copy-runs-tip = Copy selected runs with column headers as tab-separated text (Ctrl+C)
log-delete-runs-tip = Delete selected runs (Delete). Use Edit > Restore deleted runs to undo.
log-load-settings-tip = Load the selected run's settings into the sidebar (Enter or double-click)
log-view-rows-tip = Table with one row per run (R; press P to pivot to Columns)
log-view-columns-tip = Pivoted table with one column per run (P; press P again for Rows)
log-view-chart-tip = Scatter plot of runs along two chosen columns (C)
log-view-switcher-tip = Switch between Rows (R), Columns (P), and Chart (C)
log-filter-inverted-tip = Showing runs that do not match the current filters
log-column-filter-tip = Active column filter; click to edit
log-bare-comparison-tip = Bare comparison applies to RMS deviation; click to edit
log-filter-field-tip =
    Filter runs across all columns plus active column filters.
    Every word must match. Text matches substrings (e.g., varpro or tolerance).
    Comparisons filter RMS deviation (>1e-5, <=3e-4); =free matches an exact cell.
    Press Enter to apply and return to the table (Ctrl+F or / focuses the filter).
log-invert-filter-tip = Invert the filter to show non-matching runs
log-chart-no-values = None of the visible runs have values on both axes.
log-chart-y-tip = Column plotted on the vertical axis
log-chart-x-tip = Column plotted on the horizontal axis, or Sorted to order runs by their vertical value
log-no-run-to-load = This airfoil has no fitted run yet
log-select-run-to-load = Select a run to load its settings
log-only-differences-tip = Hide rows whose values are identical across all visible runs
log-shown-columns-tip = Re-enable hidden columns from the Shown columns menu
log-reset-columns-tip = Restore default column order (Run, Airfoil, Max deviation, RMS deviation, ...)
log-sort-desc-tip = Sort descending (largest first)
log-sort-asc-tip = Sort ascending (smallest first)
log-condition-tip =
    Uncheck values that do not match. Enter applies; Shift+Enter adds matches instead.
    Every word must match. Comparisons filter numeric values (>1e-5, <=12, =5, !=3); =free matches an exact cell.
log-condition-hint = e.g., >1e-5, <=12, =5, or !=3
log-keep-matching-tip = Keep only values matching the condition (Enter)
log-add-matching-tip = Check values matching the condition (Shift+Enter)
log-profiles-tip = Miniature airfoil outline scaled to fit its cell (1.5x vertical stretch)

## Junction chain

chain-same-as-continuity-tip = Use the main Continuity setting for this junction
chain-corner-override-tip = This junction sits on a data corner and uses { $corner } while Corners is checked

## Dialogs & Preferences

dialog-about-tagline = Fit exact B-spline curves to airfoil coordinates for CAD export.
dialog-load-normalize-tip = Move the leading edge to (0, 0) and scale the chord to 1 (divides percent-chord files by 100 first)
dialog-load-align-tip = Rotate the outline around the leading edge so the chord lies on the x axis
dialog-load-preview-mistakes-tip = Line shows loaded points. Red rings mark removed mistakes; gray rings mark kept mistakes. Click a row to zoom; scroll to zoom, drag to pan.
dialog-load-preview-plain-tip = Line shows loaded points. Scroll to zoom, drag to pan.
dialog-load-toggle-all-tip = Toggle all corrections on or off
dialog-load-toggle-one-tip = Toggle this correction
dialog-load-zoom-mistake-tip = Zoom preview to this mistake; click again to reset view
dialog-naca-digits-tip = Four digits: max camber (% chord), camber position (tenths of chord), and thickness (% chord). Example: 2412 has 2% camber at 40% chord and 12% thickness; 0012 is symmetric.
dialog-naca-closed-tip = Sharp trailing edge using the modified thickness coefficient
dialog-naca-open-tip = Thin blunt trailing edge using the original NACA thickness coefficient
dialog-naca-invalid-tip = Enter four digits, such as 2412 or 0012
dialog-cad-scale-tip = Exported airfoil chord length in the chosen units
dialog-cad-merge-tip = Merge all sections into a single B-spline curve (junctions become interior knots); off exports one curve per section
dialog-cad-close-te-tip = Add a closing line segment across a blunt trailing edge
dialog-save-airfoil-spacing = Cosine-spaced, clustered toward the leading and trailing edges
dialog-progress-open-cancel = Cancelling keeps the current project open.
dialog-progress-save-cancel = Cancelling leaves the saved project unchanged.
dialog-progress-splines-none = Cancelling saves none of the files.
dialog-progress-splines-kept = Cancelling keeps files already written.

prefs-mode-system-tip = Match the operating system's light or dark theme
prefs-temperature-tip = Tint interface grays cool (blue) or warm (sand); centered is neutral
prefs-neutral-tip = Reset to neutral grays
prefs-scroll-ms-tip = Smooth-scroll glide duration in lists, tables, and panels; Off jumps immediately
prefs-zoom-ms-tip = Smooth-zoom glide duration on plots; Off jumps immediately
prefs-motion-default-tip = Reset to 350 milliseconds scrolling, 650 milliseconds zooming

## Messages popover

msg-show-explorer-tip = Show the project explorer (Ctrl+Shift+E)
msg-log-tip = Session message log
msg-log-unseen-tip =
    { $count ->
        [one] Session message log (1 unread error)
       *[other] Session message log ({ $count } unread errors)
    }
msg-copy-tip = Copy session messages with timestamps as tab-separated text
msg-no-errors = No errors in this session.
msg-empty = No messages yet.

## Keyboard shortcuts window

keys-search-hint = Search shortcuts or actions
keys-no-match = No shortcut matches "{ $query }".

keys-group-anywhere = Anywhere
keys-open-any = Open an airfoil or project
keys-open-project = Open a project
keys-new-naca = New NACA airfoil
keys-paste-airfoil = Paste airfoil coordinates
keys-save-project = Save project
keys-save-project-as = Save project as a new file
keys-new-project = New project
keys-export-cad = Export CAD
keys-undo = Undo fit settings change
keys-redo = Redo fit settings change
keys-fit-report = Open Fit report
keys-toggle-sidebar = Show or hide the sidebar
keys-toggle-explorer = Show or hide the project explorer
keys-focus-plots = Move keyboard focus to the profile, then the trace
keys-next-attention = Next run needing attention
keys-prev-attention = Previous run needing attention
keys-zoom-worst = Zoom profile and trace to the worst point (press again to return)
keys-escape-anywhere = Clear pinned point, stop comparing runs, or return focus to the run log
keys-shortcuts = Show Keyboard shortcuts
keys-open-menu = Open a menu
keys-exit = Exit

keys-group-fitting = Fitting
keys-fit-spline = Fit spline (commits the active field first)
keys-cancel-fit = Cancel the running fit (closes an open menu or popover first)

keys-group-log = Run log
keys-log-move = Next or previous run (Left and Right in Columns view)
keys-log-page = Scroll one page of runs
keys-log-ends = First or last run
keys-log-range = Extend selection to moved run
keys-log-focus-only = Move focus without changing selection
keys-log-toggle = Toggle selection on focused run
keys-log-expand = Expand or collapse a search or airfoil folder (Down and Up in Columns view)
keys-log-load = Load the selected run's settings
keys-log-select-all = Select all visible runs
keys-log-copy = Copy selected runs
keys-log-delete = Delete selected runs
keys-log-views = Switch to Rows or Chart view
keys-log-pivot = Pivot between Rows and Columns view
keys-log-box-select = Box-select runs in Chart view (hold Ctrl to add to selection)
keys-log-filter = Focus the run filter
keys-log-filter-pop = Remove the last filter token
keys-log-filter-remove = Remove the focused filter token
keys-log-filter-keep = Apply filter and return to runs
keys-log-filter-clear = Clear filter; press again to return to runs

keys-group-column-menus = Column filter menus
keys-col-sort = Sort by the focused column header
keys-col-open = Open the focused column's filter menu
keys-col-keep = Keep matching values in condition
keys-col-add = Add matching values in condition

keys-group-points = Points table
keys-points-all = Select all cells
keys-points-copy = Copy selected cells

keys-group-profile = Profile plot
keys-profile-pan = Pan view
keys-profile-zoom = Zoom in or out
keys-profile-reset = Reset view to whole airfoil

keys-group-trace = Trace
keys-trace-step = Move probe to the next or previous station
keys-trace-ends = Jump probe to the first or last station
keys-trace-presets = Zoom trace presets (0 = whole outline, 1–3 = sides and nose)
keys-trace-unpin = Clear pinned point

keys-group-fields = Numeric fields
keys-field-step = Step value up or down
keys-field-commit = Commit value and fit

keys-group-choices = Choices and continuity matrix
keys-choice-move = Change selected option
keys-choice-open = Open focused dropdown
keys-matrix-move = Move within the continuity matrix

keys-group-dialogs = Dialogs
keys-dialog-accept = Activate default button
keys-dialog-cancel = Cancel and close dialog
keys-dialog-tab = Next or previous control
keys-dialog-space = Press focused button or toggle checkbox
keys-dialog-copy-mistake = Copy the highlighted file mistake

keys-group-prefs-temp = Preferences: theme temperature
keys-temp-step = Cooler or warmer
keys-temp-page = Larger temperature step
keys-temp-ends = Coolest or warmest
keys-temp-neutral = Reset to neutral

keys-group-empty = Empty window
keys-empty-recent = Open a recent file
