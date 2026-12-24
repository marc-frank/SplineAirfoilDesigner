# SplineAirfoilDesigner: English (en) texts of dialogs and windows: preferences, NACA, load and folder dialogs, about, keyboard shortcuts, theme, confirmations (Fluent).
#
# Every id in this file starts with "dialogs-"; ids are unique across all
# .ftl files (a test fails on a repeat). Copy rules as in main.ftl.

## Buttons every dialog shares

dialogs-cancel = Cancel
dialogs-close = Close

## The load window (one airfoil file)

dialogs-read-title-mistakes = Mistakes in the airfoil
dialogs-read-title-paste = Paste airfoil
dialogs-read-title-open = Open airfoil
dialogs-load-corrected = Load corrected
dialogs-load-as-read = Load as read
dialogs-load = Load
dialogs-airfoil-not-loaded = Cancelled: the airfoil was not loaded
dialogs-airfoils-not-loaded = Cancelled: the airfoils were not loaded

dialogs-align = Align to data
dialogs-align-tip =
    Show the airfoil with its leading edge at (0, 0) and its trailing edge at (1, 0): moved, turned level and scaled to chord 1.
    The points are stored as read: Align in the log or under Edit reverts or changes this at any time.
# The box of the window for several files, for all of them.
dialogs-align-all = Align all airfoils to data
dialogs-align-all-tip =
    Show every airfoil of the list with its leading edge at (0, 0) and its trailing edge at (1, 0): moved, turned level and scaled to chord 1.
    The points are stored as read: Align in the log or under Edit reverts or changes this at any time.
dialogs-points = Points

# A file without mistakes; $decimals is the decimals its values are written with.
dialogs-read-holds =
    { $source } holds { $count ->
        [one] { $count } point
       *[other] { $count } points
    }, written { $decimals ->
        [0] as whole numbers
        [one] with 1 decimal
       *[other] with { $decimals } decimals
    }.

# A file with mistakes ($count), none of their corrections checked.
dialogs-mistakes-none-checked =
    { $source } has { $count } { $count ->
        [one] mistake
       *[other] mistakes
    } that would make the fitted curve loop or turn back. With no correction checked, it is loaded as read.
# The same with corrections checked: they leave out $removed of $all points.
dialogs-mistakes-checked =
    { $source } has { $count } { $count ->
        [one] mistake
       *[other] mistakes
    } that would make the fitted curve loop or turn back. With the checked corrections the airfoil leaves out { $removed } of its { $all } points.

# After the first sentence of the load window: lines after the first point that hold digits but give no point, $count of them, the first line $first.
dialogs-skipped-lines =
    { $count ->
        [one] Line { $first } has digits but no x y pair, so it is left out.
       *[other] { $count } lines have digits but no x y pair, so they are left out; the first is line { $first }.
    }

dialogs-line = Line
dialogs-mistake = Mistake
dialogs-make-all-tip = Make all corrections or none
dialogs-make-one-tip = Make this correction
dialogs-show-in-preview-tip = Show it in the preview; click again for the whole airfoil

dialogs-preview-mistakes =
    The line joins the points that are loaded. Crosses mark the points the checked corrections remove, rings the mistakes left in. Click a row to zoom to it; scroll to zoom, drag to pan.
dialogs-preview-plain = The line joins the points that are loaded, where they load. Scroll to zoom, drag to pan.

dialogs-no-chord = The points have no chord: their ends are farthest apart.
dialogs-chord-level = The chord is { $length } long and level.
dialogs-chord-turned = The chord is { $length } long and turned { $degrees } degrees.

## The load window for several files

dialogs-load-many-title = Open airfoils
dialogs-load-airfoils =
    Load { $count ->
        [one] { $count } airfoil
       *[other] { $count } airfoils
    }
dialogs-none-read = None of the files could be read
dialogs-file = File
dialogs-mistakes = Mistakes
dialogs-not-read = Not read
# Under the list: how many of its files have mistakes, how many were not read.
dialogs-files-with-mistakes =
    { $mistakes ->
        [one] { $mistakes } file has mistakes
       *[other] { $mistakes } files have mistakes
    }
dialogs-files-not-read =
    { $unread ->
        [one] { $unread } file was not read
       *[other] { $unread } files were not read
    }
dialogs-files-with-mistakes-and-not-read =
    { dialogs-files-with-mistakes }, { $unread ->
        [one] { $unread } was not read
       *[other] { $unread } were not read
    }
dialogs-file-tip =
    { $source } holds { $count ->
        [one] { $count } point
       *[other] { $count } points
    }
dialogs-file-tip-mistakes =
    { $source } holds { $count ->
        [one] { $count } point
       *[other] { $count } points
    } and has { $mistakes ->
        [one] { $mistakes } mistake
       *[other] { $mistakes } mistakes
    }
# $reason: why the file could not be read, a sentence without its period.
dialogs-unread = { $reason }. This file is not loaded.

## Progress dialogs (opening and saving projects, reading airfoils, saving splines)

dialogs-reading-airfoils-title = Opening airfoils
dialogs-open-project-title = Open project
dialogs-save-project-title = Save project
dialogs-save-splines-title = Save splines
dialogs-reading = Reading { $name }
dialogs-writing = Writing { $name }
dialogs-files =
    { $count ->
        [one] { $count } file
       *[other] { $count } files
    }
# $files is dialogs-files for $count.
dialogs-reading-files =
    { $count ->
        [one] Reading { $files }
       *[other] Reading { $files }
    }
dialogs-writing-splines =
    Writing { $count ->
        [one] { $count } spline file
       *[other] { $count } spline files
    } to { $folder }
dialogs-project-leaves = Cancel leaves the project as it was.
dialogs-save-leaves = Cancel leaves { $name } as it was.
dialogs-splines-leave-none = Cancel saves none of them.
dialogs-splines-leave-written = Cancel keeps the files written so far.
dialogs-percent = { $percent }%

## Save fitted airfoil

dialogs-save-airfoil-title = Save fitted airfoil
# $mix: yes of a mix, which was not fitted.
dialogs-save-airfoil =
    { $mix ->
        [yes] Save the curve of the mix { $name } as coordinates in a .dat file.
       *[no] Save the fitted curve of { $name } as coordinates in a .dat file.
    }
dialogs-save-airfoil-run = Save the fitted curve of { $name }, run { $run }, as coordinates in a .dat file.
dialogs-points-per-side = Points per side
dialogs-points-per-side-tip = Spaced closer toward the leading and trailing edge
dialogs-points-note =
    { $count ->
        [one] { $count } point
       *[other] { $count } points
    } in all, closer toward the leading and trailing edges
dialogs-choose-file = Choose file...

## New NACA airfoil

dialogs-naca-title = New NACA airfoil
dialogs-naca-create = Create NACA { $code }
dialogs-naca-create-airfoil = Create NACA airfoil
dialogs-naca-digits = Digits
dialogs-naca-digits-tip =
    Four digits (such as 2412): max camber (% chord), its position (steps of 10%), and thickness (% chord).
    Five digits (such as 23012): design lift coefficient (steps of { $lift }), camber position (steps of 5%), 0 simple or 1 reflexed, and thickness (% chord).
dialogs-trailing-edge = Trailing edge
dialogs-naca-closed = Closed
dialogs-naca-open = Open
dialogs-naca-why = Type four or five digits, such as 2412 or 23012
# The digits decoded: $camber in percent of the chord at $position percent
# of it, $thickness in percent.
dialogs-naca-type-digits = Four or five digits set the camber line and the thickness.
dialogs-naca-flat = NACA { $code }: no thickness and no camber, a flat line along the chord.
dialogs-naca-camber-line = NACA { $code }: no thickness, only the camber line of { $camber }% at { $position }% chord.
dialogs-naca-symmetric = NACA { $code }: symmetric, { $thickness }% thick.
dialogs-naca-symmetric-position = NACA { $code }: symmetric, { $thickness }% thick. The position digit has no effect without camber.
dialogs-naca-symmetric-camber = NACA { $code }: symmetric, { $thickness }% thick. Camber of { $camber }% needs a second digit of 1 to 9.
dialogs-naca-cambered = NACA { $code }: { $camber }% camber at { $position }% chord, { $thickness }% thick.
# Five digits: $lift the design lift coefficient ("0.3").
dialogs-naca-lift = NACA { $code }: design lift coefficient { $lift }, max camber at { $position }% chord, { $thickness }% thick.
dialogs-naca-lift-reflexed = NACA { $code }: design lift coefficient { $lift }, reflexed, camber at { $position }% chord, { $thickness }% thick.
dialogs-naca-lift-line = NACA { $code }: no thickness, camber line of design lift { $lift }, max camber at { $position }% chord.

## Export CAD

dialogs-cad-title = Export CAD
# $mix: yes of a mix, which was not fitted.
dialogs-cad-what =
    { $mix ->
        [yes] Export the curve of the mix { $name } as exact B-splines.
       *[no] Export the fitted curve of { $name } as exact B-splines.
    }
dialogs-cad-what-run = Export the fitted curve of { $name }, run { $run }, as exact B-splines.
dialogs-cad-format = Format
dialogs-cad-format-note = { $format }, written as { $suffix }
dialogs-cad-units = Units
dialogs-cad-unit-inch = inch
dialogs-cad-chord = Chord
dialogs-scale = Scale
dialogs-cad-multiplied = The coordinates are multiplied by { $factor }
dialogs-cad-sections = Sections
dialogs-cad-merge = Merge sections into one curve
dialogs-cad-merge-tip = Merge all sections into a single B-spline curve (junctions become interior knots); off exports one curve per section
dialogs-cad-close-te = Close a blunt trailing edge with a line
dialogs-cad-export = Export...

## Cancel a job of several fits

dialogs-keep-fitting = Keep fitting

## About

dialogs-about-title = About { $app }
dialogs-about-line = Fits exact B-splines to airfoil coordinates for CAD.
dialogs-version-browser = Version { $version }, in the browser
dialogs-version-browser-copy = { $app } { $version }, in the browser
# $bits: 64 or 32.
dialogs-version-desktop = Version { $version }, { $system }, { $bits }-bit
dialogs-version-desktop-copy = { $app } { $version }, { $system }, { $bits }-bit
dialogs-copy-version = Copy the version: { $text }
dialogs-copied-version = Copied the version
# The row of the table of a file's mistakes that Ctrl+C copied.
dialogs-copied-mistake = Copied the mistake
# About's link did not open; $address is its address.
dialogs-page-failed = The page did not open: { $reason }. Its address is { $address }.
dialogs-licence = License
dialogs-source = Source
dialogs-fonts = Fonts
dialogs-fonts-b612 = B612, under the SIL Open Font License 1.1
dialogs-show-licence = Show the license
dialogs-hide-licence = Hide the license

## Update

dialogs-update-title = Update
dialogs-update-available = { $app } { $version } is available. This is { $current }.
dialogs-update-no-notes = This release has no notes.
dialogs-update-no-file = This release has no file for this computer.
dialogs-downloading = Downloading { $name }
dialogs-try-again = Try again
dialogs-open-release-page = Open the release page
dialogs-later = Later
dialogs-download-failed = The download failed: { $reason }. Try again, or download it from the release page.

## Preferences

dialogs-prefs-title = Preferences
dialogs-prefs-mode-system-tip = Match the operating system's light or dark theme
dialogs-prefs-temperature = Temperature
dialogs-prefs-cool-by = Cool { $amount }
dialogs-prefs-warm-by = Warm { $amount }
dialogs-prefs-motion = Motion
dialogs-prefs-scroll-ms-tip = Smooth-scroll glide duration in lists, tables, and panels; Off jumps immediately
dialogs-prefs-zoom-ms-tip = Smooth-zoom glide duration on plots; Off jumps immediately
dialogs-prefs-transition-ms-tip = Transition duration for menus, panels, selections, and curves; Off applies changes immediately
dialogs-prefs-profiles = Profiles
dialogs-prefs-profiles-show = Show each airfoil's outline in the log

## Keyboard shortcuts

dialogs-shortcuts-title = Keyboard shortcuts
dialogs-shortcuts-none = No key or action matches "{ $filter }".
# The accessible name of a row: the action and its key.
dialogs-shortcut-row = { $action }: { $key }

## The legend strip's toggles and their popovers

dialogs-overlay-curve-tip = Show the spline curve (click arrow for sampling density)
dialogs-overlay-curve-settings = Curve settings
dialogs-overlay-curve-density-tip = Number of evaluation points per section. With higher values the curve stays smooth at deep zoom.
dialogs-overlay-comb-tip = Show curvature comb along curve normals in side colors (click arrow for quantity, scale, and density)
dialogs-overlay-comb-settings = Curvature comb settings
dialogs-overlay-comb-compressed-tip = Compress large curvature values logarithmically (like the trace) so the leading edge stays in view
dialogs-overlay-comb-linear-tip = Draw every tooth strictly proportional to its value
dialogs-overlay-comb-auto-tip = Scale automatically so the median tooth is 8 points long at any zoom
dialogs-overlay-comb-fixed-tip = Fixed tooth length in chords per unit value (consistent across runs; compressed mode applies log scaling above 1)
dialogs-overlay-comb-scale-tip = Comb tooth length in chords per unit value on a unit-chord airfoil
dialogs-overlay-deviation-tip = Show orthogonal point deviations outward from the curve; red marks points past the tolerance (click arrow for scale)
dialogs-overlay-deviation-settings = Deviation settings
dialogs-overlay-deviation-auto-tip = Scale automatically so the tolerance (or largest deviation) is 14 points long at any zoom
dialogs-overlay-deviation-fixed-tip = Magnify deviations and the tolerance band by the fixed factor below
dialogs-overlay-deviation-scale-tip = Magnification factor applied to deviations and the tolerance line (1 is true to scale)
dialogs-overlay-points-tip = Mark curvature extrema (dots) and inflections (rings); click arrow for data curvature in the trace
dialogs-overlay-points-settings = Curvature points settings
dialogs-overlay-data-curvature-tip = Show discrete data curvature from 3-point circles in the trace; highlights noise or mistyped points as scatter around the curve
dialogs-density = Density
dialogs-quantity = Quantity
dialogs-law = Law
dialogs-compressed = Compressed
dialogs-linear = Linear
dialogs-auto = Auto
dialogs-fixed = Fixed
dialogs-fixed-scale = Fixed scale
dialogs-comb-teeth-tip = Teeth in each section
