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

menu-open = &Open...
menu-new-naca = &New NACA airfoil...
menu-open-folder = Open &folder of airfoils...
menu-open-recent = Open &recent
menu-save-airfoil = Save fi&tted airfoil (.dat)...
menu-save-spline = Save s&pline (.spline.dat)...
menu-save-splines = Save sp&lines of the selected runs...
menu-export-cad = &Export CAD (STEP, IGES, DXF)...
menu-new-project = Ne&w project
menu-close-project = &Close project
menu-save-project = &Save project
menu-save-project-as = Save project &as...
menu-exit = E&xit

menu-copy-runs = &Copy selected runs
menu-delete-runs = De&lete selected...
menu-paste-airfoil = &Paste airfoil
menu-remove-airfoil = Re&move airfoil from project
menu-align = &Align
menu-preferences = Pr&eferences...

menu-fit-spline = &Fit spline
menu-cancel-fit = &Cancel
menu-load-settings = &Load settings
menu-restore-defaults = &Restore default settings
menu-live-preview = Live &preview

menu-filter-runs = &Filter runs
menu-clear-filters = &Clear all filters
menu-invert-filter = &Invert filter
menu-next-attention = &Next run that needs attention
menu-prev-attention = Pre&vious run that needs attention
menu-rows = &Rows
menu-columns = C&olumns
menu-chart = C&hart
menu-open-all-airfoils = Expand a&ll airfoils
menu-close-all-airfoils = Collapse a&ll airfoils
menu-open-all-searches = Expand all s&earches
menu-close-all-searches = Collapse all s&earches
menu-only-differences = Only &differences
menu-shown-columns = &Shown columns
menu-reset-column-order = Reset column &order

menu-fit-report = &Fit report
menu-sidebar = &Sidebar
menu-log = Run &log
menu-trace = Tr&ace
menu-report-column = &Report column
menu-trace-deviation = &Deviation
menu-trace-curvature = &Curvature

menu-shortcuts = &Keyboard shortcuts
menu-about = &About
menu-check-updates = Check for &updates
menu-check-on-start = Check when the app &starts

menu-project-empty = Project is already empty
menu-one-project = Only one project is open
menu-rows-columns-only = Only available in Rows and Columns view (R, P)
menu-no-airfoil-with-runs = No airfoil has runs yet
menu-no-searches = The project has no searches yet
menu-fitting-only = Only available in Fitting
menu-columns-only-differences = Only available in Columns view (P)
menu-window-too-narrow-report = Window is too narrow for the report column; use the Report tab instead
menu-recent-files-hint = Recently opened files appear here

## UI labels — Sidebar & Choices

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
toggle-sources = Mixed airfoils

prefs-appearance = Appearance
prefs-mode = Mode
prefs-mode-system = System
prefs-mode-light = Light
prefs-mode-dark = Dark
prefs-cool = Cool
prefs-warm = Warm
prefs-neutral = Neutral
prefs-language = Language
prefs-language-system = System
prefs-language-system-tip = Follow the operating system's language
prefs-scrolling = Scrolling
prefs-zooming = Zooming
prefs-transitions = Transitions
prefs-default = Default
prefs-runs = Runs
prefs-off = Off
prefs-ms-suffix =  milliseconds

## Sidebar — Fit settings

sidebar-tolerance-only = Available only when Goal is set to Tolerance
sidebar-sweep-end-tip = End value of the parameter sweep
sidebar-sweep-step-tip = Step size between swept values

sidebar-goal-fixed-tip = Fit using the specified number of control points per section
sidebar-goal-tolerance-tip = Find a number of control points that keeps the airfoil within the target tolerance, where one control point fewer misses it
sidebar-target-max-tip = Keep every data point within the tolerance of the curve
sidebar-target-rms-tip = Keep the root mean square distance of all data points within the tolerance (individual points may exceed it)
sidebar-tol-max-tip = Maximum allowed orthogonal distance from any data point to the curve, in chords
sidebar-tol-rms-tip = Target root mean square orthogonal distance from the data points to the curve, in chords
sidebar-tol-auto-derived-tip = Derived from the airfoil data; uncheck Auto to enter a custom tolerance
sidebar-tol-auto-tip = Derive the tolerance from the file's decimal precision and estimated point noise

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

sidebar-knots-uniform-tip = Keep knots evenly spaced in the curve parameter
sidebar-knots-free-tip = Optimize knot positions to reduce deviation
sidebar-knots-spacing-locked = Available only with Free knots; uniform knots are evenly spaced
sidebar-smoothing-tip = Bending-energy weight for VarPro LM (0 disables smoothing; default { $default })
sidebar-param-centripetal-tip = Space initial parameters by the square root of chord distances; follows high-curvature noses more closely
sidebar-param-arc-tip = Space initial parameters proportionally to arc length along the data points
sidebar-optimize-junctions-tip = Let each junction move to where the curve fits the points best, instead of holding it on the data point

sidebar-live-minimal-tip = Update plots only when the fit finishes
sidebar-live-moderate-tip = Refresh plots once per second while fitting
sidebar-live-detailed-tip = Refresh plots on every evaluation while fitting (slower)
sidebar-cancel-sweep-tip = Stop the sweep (Esc)
sidebar-cancel-airfoils-tip = Stop fitting the airfoils (Esc)
sidebar-cancel-search-tip = Stop the tolerance search (Esc)
sidebar-cancel-fit-tip = Stop the fit (Esc)
sidebar-fit-tip = Fit the spline (Ctrl+Enter)
sidebar-fit-batch-disabled = Open an airfoil first to fit multiple airfoils (Ctrl+O)
sidebar-fit-batch-tip = Fit all airfoils or the selected airfoils in the project

## Sheet, profile plot & overlays

sheet-export-tip = Export the shown curve
sheet-control-polygon-tip = Show control points and control polygons for each section
sheet-knots-tip = Mark knot locations along each section
sheet-sources-tip = Show the airfoils mixed under the mix

plot-autoscale-tip = Reset view to fit all data (double-click plot)
plot-worst-offscreen-tip = Worst point is off-screen. Click or press Z to zoom to it.
plot-worst-tip = Zoom to worst point (Z); press Z again to return

## Trace

trace-axis-tip = Outline station axis, stretched near the nose (half arc length, half turning angle) so leading-edge curvature stays legible
trace-quantity-tip = Choose the quantity shown in the trace and curvature comb

## Report & Points

report-hide = Hide the report column
report-copy-tip = Copy the report as tab-separated text for spreadsheets
report-copy-table-tip = Copy the table as tab-separated text for spreadsheets
report-revert-tip = Revert this run to its original coordinates
report-max-dev-tip = Largest orthogonal distance from any data point to the curve
report-rms-dev-tip = Root mean square orthogonal distance of all data points to the curve
report-loss-x-evaluations-tip = Plot evaluations on the horizontal axis
report-loss-x-time-tip = Plot elapsed fit time on the horizontal axis
report-log-none-tip = Linear scale on both axes
report-log-x-tip = Logarithmic horizontal axis, linear vertical axis
report-log-y-tip = Linear horizontal axis, logarithmic vertical axis
report-log-both-tip = Logarithmic scale on both axes

## Run log

log-clear-filters-tip = Clear filter text, tokens, and column filters
log-hide = Hide the run log (Ctrl+Shift+E)
log-show = Show the run log (Ctrl+Shift+E)
log-copy-runs-tip = Copy selected runs with column headers as tab-separated text (Ctrl+C)
log-delete-runs-tip = Delete selected (Delete). { actions-restore-hint }
log-view-rows-tip = Table with one row per run (R; press P to pivot to Columns)
log-view-columns-tip = Pivoted table with one column per run (P; press P again for Rows)
log-view-chart-tip = Scatter plot of runs along two chosen columns (C)
log-view-switcher-tip = Switch between Rows (R), Columns (P), and Chart (C)
log-filter-field-tip =
    Filter runs across all columns plus active column filters.
    Every word must match. Text matches substrings (such as varpro or tolerance).
    Comparisons filter RMS deviation (>1e-5, <=3e-4); =free matches an exact cell.
    Press Enter to apply and return to the table (Ctrl+F or / focuses the filter).
log-reset-columns-tip = Reset the columns to their default order (Run, Airfoil, Max deviation, RMS deviation, ...)
log-sort-desc-tip = Sort descending (largest first)
log-sort-asc-tip = Sort ascending (smallest first)
log-condition-tip =
    Uncheck values that do not match. Enter applies; Shift+Enter adds matches instead.
    Every word must match. Comparisons filter numeric values (>1e-5, <=12, =5, !=3); =free matches an exact cell.
log-profiles-tip = Miniature airfoil outline scaled to fit its cell ({ $stretch } × vertical stretch)

## Junction chain

chain-same-as-continuity-tip = Use the main Continuity setting for this junction
chain-corner-override-tip = This junction sits on a data corner and uses { $corner } while Corners is checked

## Dialogs & Preferences

dialog-naca-closed-tip = Sharp trailing edge using the modified thickness coefficient
dialog-naca-open-tip = Thin blunt trailing edge using the original NACA thickness coefficient
dialog-cad-scale-tip = Exported airfoil chord length in the chosen units

prefs-temperature-tip = Tint interface grays cool (blue) or warm (sand); centered is neutral
prefs-neutral-tip = Reset to neutral grays
prefs-neutral-why = The grays are neutral
prefs-motion-default-tip = Reset to 350 milliseconds scrolling, 650 milliseconds zooming, and 175 milliseconds transitions
prefs-motion-default-why = These are the default times

## Messages popover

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

keys-group-anywhere = Anywhere
keys-open-any = Open an airfoil or project
keys-open-project = Open a project
keys-new-naca = New NACA airfoil
keys-paste-airfoil = Paste airfoil
keys-save-project = Save project
keys-save-project-as = Save project as a new file
keys-new-project = New project
keys-close-project = Close project
keys-next-project = Show the next open project
keys-previous-project = Show the previous open project
keys-export-cad = Export CAD
keys-undo = Undo the last change of the fit settings or the mix
keys-redo = Redo the last undone change of the fit settings or the mix
keys-fit-report = Open Fit report
keys-toggle-sidebar = Show or hide the sidebar
keys-toggle-log = Show or hide the run log, or in Mixing the mixes
keys-mode-fitting = Show the fitting view
keys-mode-mixing = Show the mixing view
keys-focus-plots = Move keyboard focus to the profile, then the trace
keys-next-attention = Next run needing attention
keys-prev-attention = Previous run needing attention
keys-zoom-worst = Zoom profile and trace to the worst point (press again to return)
keys-escape-anywhere = Clear pinned point, stop comparing runs, or return focus to the run log
keys-preferences = Open Preferences
keys-shortcuts = Show Keyboard shortcuts
keys-open-menu = Open a menu
keys-exit = Exit

keys-group-fitting = Fitting
keys-fit-spline = Fit spline (commits the active field first)
keys-cancel-fit = Cancel the running fit (closes an open menu or popover first)

keys-group-log = Run log
keys-log-move = Next or previous run (Left and Right in Columns view)
keys-log-page = Run one page down or up
keys-log-ends = First or last run
keys-log-range = Extend selection to the run moved to
keys-log-focus-only = Move focus without changing selection
keys-log-toggle = Toggle selection on focused run
keys-log-expand = Expand or collapse a search or airfoil folder (Down and Up in Columns view)
keys-log-expand-all = Expand or collapse all searches or all airfoils (Ctrl+Down and Ctrl+Up in Columns view)
keys-log-load = Load the selected run's settings
keys-log-select-all = Select all visible runs
keys-log-copy = Copy selected runs
keys-log-delete = Delete selected
keys-log-views = Switch to Rows or Chart view
keys-log-pivot = Pivot between Rows and Columns view
keys-log-box-select = Box-select runs in Chart view (hold Ctrl to add to selection)
keys-log-filter = Focus the run filter
keys-log-filter-pop = Remove the last filter token
keys-log-filter-remove = Remove the focused filter token
keys-log-filter-keep = Apply filter and return to runs
keys-log-filter-clear = Clear filter; press again to return to runs

keys-group-mixes = List of mixes
keys-mixes-move = Open the next or previous mix (Left and Right in Columns view)
keys-mixes-page = Open the mix one page down or up
keys-mixes-ends = Move focus to the first or last mix (Home and End in Columns view open it)
keys-mixes-range = Extend selection to the mix moved to
keys-mixes-focus-only = Move focus without changing selection
keys-mixes-toggle = Toggle selection on the focused mix
keys-mixes-open = Open the focused mix
keys-mixes-select-all = Select all visible mixes
keys-mixes-copy = Copy selected mixes
keys-mixes-delete = Delete selected mixes
keys-mixes-rows = Switch to Rows view
keys-mixes-pivot = Pivot between Rows and Columns view
keys-mixes-filter = Focus the filter of the mixes

keys-group-weights = Weights chart
keys-weights-step = Change the focused weight, or move the center handle, by { $step }
keys-weights-page = Change the focused weight, or move the center handle, by { $step }
keys-weights-ends = Lowest or highest value of the focused weight (Home on the center handle: equal weights)

keys-group-column-menus = Column filter menus
keys-col-sort = Sort by the focused column header
keys-col-open = Open the focused column's filter menu
keys-col-keep = Keep the values that match the condition
keys-col-add = Add the values that match the condition

keys-group-points = Points table
keys-points-move = Next or previous row
keys-points-cell = Next or previous cell
keys-points-page = Row one page down or up
keys-points-ends = First or last point
keys-points-range = Extend selection to the cell moved to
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
keys-trace-show = Show the pinned point on the profile
keys-trace-unpin = Clear pinned point

keys-group-fields = Numeric fields
keys-field-step = Step value up or down
keys-field-commit = Commit value and fit
keys-field-drop = Drop typed text and keep value

keys-group-choices = Choices and continuity matrix
keys-choice-move = Change selected option
keys-choice-open = Open focused dropdown
keys-matrix-move = Move within the continuity matrix

keys-group-dialogs = Dialogs
keys-dialog-accept = Activate default button
keys-dialog-cancel = Cancel and close dialog
keys-dialog-tab = Next or previous control
keys-dialog-space = Press focused button or toggle checkbox
keys-dialog-row = Next or previous row in a list of files or mistakes
keys-dialog-row-far = Row one page down or up, or first or last row, in a list of files or mistakes
keys-dialog-page = Scroll a long text or list by a page
keys-dialog-ends = Scroll a long text or list to its start or end (not while typing)
keys-dialog-copy-mistake = Copy the highlighted file mistake

keys-group-messages = Message log
keys-messages-line = Scroll by a line
keys-messages-page = Scroll by a page
keys-messages-ends = Newest or oldest message

keys-group-prefs-temp = Preferences: theme temperature
keys-temp-step = Cooler or warmer
keys-temp-page = Larger temperature step
keys-temp-ends = Coolest or warmest
keys-temp-neutral = Reset to neutral

keys-group-empty = Empty window
keys-empty-recent = Open a recent file
