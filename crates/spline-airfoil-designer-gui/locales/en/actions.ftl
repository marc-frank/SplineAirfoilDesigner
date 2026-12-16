# SplineAirfoilDesigner: English (en) texts of file actions: opening, reading, saving and exporting files, folders and projects, recent files, paste and drop, and their status, errors and dialogs titles (Fluent).
#
# Every id in this file starts with "actions-"; ids are unique across all
# .ftl files (a test fails on a repeat). Copy rules as in main.ftl.

## Points of an airfoil, as messages say them (actions.rs)

actions-points = { $points ->
        [one] { $points } point
       *[other] { $points } points
    }
actions-points-in-equal-sections = { $points ->
        [one] { $points } point
       *[other] { $points } points
    } in { $sections } sections of { $size }
actions-points-in-sections = { $points ->
        [one] { $points } point
       *[other] { $points } points
    } in { $sections } sections of { $sizes }

## Opening files and folders

actions-dialog-open = Open
actions-dialog-open-folder = Open folder of airfoils
actions-dialog-open-project = Open project
actions-filter-airfoils-and-projects = Airfoils and projects
actions-filter-airfoil-data = Airfoil data
actions-filter-spline-project = Spline project
actions-filter-spline-data = Spline data
actions-filter-all-files = All files
actions-cannot-open = Cannot open { $name }: { $reason }
actions-cannot-open-no-extension = Cannot open files without an extension. Open an airfoil (.dat) or a project (.{ $project }).
actions-cannot-open-type = Cannot open { $ext } files. Open an airfoil (.dat) or a project (.{ $project }).
actions-not-an-airfoil = Cannot open { $name }: it is not an airfoil file (.dat).
actions-no-airfoils-in = No airfoils in { $folder }: the folder holds no .dat files.
actions-no-airfoils-in-folders = No airfoils in the { $count } folders: they hold no .dat files.
actions-folder-unread = Cannot read the folder { $folder }: { $reason }
actions-no-coordinates = No coordinates in { $name }: the file needs x y pairs, one point per line.
actions-not-found = Not found: { $path }. It may have been moved or renamed; open it from its new place (Ctrl+O).
actions-fit-runs-open = Cancel the fit first (Esc) to open a file
actions-opening-files = Opening { $count ->
        [one] { $count } file
       *[other] { $count } files
    }
actions-opening = Opening { $name }
actions-open-cancelled = Open cancelled.
# $placed: none or aligned.
actions-loaded-airfoils =
    Loaded { $count ->
        [one] { $count } airfoil
       *[other] { $count } airfoils
    }{ $placed ->
        [aligned] , aligned
       *[none] {""}
    }
# $status: actions-loaded-airfoils.
actions-loaded-some-unread = { $status } | { $count } could not be read
# The status after an airfoil loads: "Loaded e387: 61 points", "Pasted
# Pasted airfoil with 1 of 2 corrections, aligned: 61 points".
# $action: loaded, pasted or created; $corrections: none, read, its, all
# or some ($made of $all); $placed: none or aligned;
# $points: actions-points.
actions-airfoil-status =
    { $action ->
        [pasted] Pasted
        [created] Created
       *[loaded] Loaded
    } { $name }{ $corrections ->
        [read] {" "}as read
        [its] {" "}with its correction
        [all] {" "}with all { $all } corrections
        [some] {" "}with { $made } of { $all } corrections
       *[none] {""}
    }{ $placed ->
        [aligned]
            { $corrections ->
                [none] {" "}
               *[other] ,{" "}
            }aligned
       *[none] {""}
    }: { $points }
# The same for a status verb of another form, as it is.
actions-airfoil-status-other = { $action } { $name }{ $how }: { $points }
actions-opened-project =
    Opened { $name } with { $airfoils ->
        [one] { $airfoils } airfoil
       *[other] { $airfoils } airfoils
    } and { $runs ->
        [one] { $runs } run
       *[other] { $runs } runs
    }{ $changes ->
        [0] {""}
        [one] . The message log lists the change its import made.
       *[other] . The message log lists the changes its import made.
    }

## Airfoils of the project

actions-fit-runs-switch = Cancel the fit first (Esc) to show another airfoil
# $run: the run's number, or none.
actions-showing-airfoil =
    Showing { $name } ({ $points } points), { $run ->
        [none] not fitted yet
       *[other] run { $run }
    }
actions-run-aligned = Run { $run } aligned to its fitted curve.
actions-run-reverted = Run { $run } reverted to the airfoil's points as they are.

# Align: the log's icon, its popover with the three-way choice (the cells
# are core-cell-align-*), the submenus of Edit and of the row menu.
actions-align-name = Align airfoils
actions-align-icon-tip = Align all airfoils or the selected ones to their data or their curve, or revert them
actions-align-title = Align to
actions-align-all = { $count ->
        [one] { $count } airfoil in the project
       *[other] All { $count } airfoils
    }
# $rows: runlog-rows-*.
actions-align-selected = Selected: { $rows }
actions-align-nothing-selected = Selected
actions-align-select-first = Select airfoils or runs in the log first
actions-align-original-tip = As read: the points where the file has them
actions-align-data-tip = By the chord of the airfoil's points: leading edge at (0, 0), trailing edge at (1, 0)
actions-align-curve-tip =
    By the chord of each run's own fitted curve: its nose at (0, 0), its trailing edge at (1, 0).
    An airfoil that is not fitted yet is aligned to its data until it is
actions-align-note = The points stay as read, so Original brings them back exactly. New runs are aligned as their airfoil is.
actions-align-menu-original = &Original
actions-align-menu-data = Align to &data
actions-align-menu-curve = Align to &curve
# The same for the selection, under them in Edit > Align: other access keys.
actions-align-menu-selected-original = O&riginal
actions-align-menu-selected-data = Align to d&ata
actions-align-menu-selected-curve = Align to c&urve
# $what: the airfoils and runs (runlog-rows-*); $to: original, data or curve.
actions-aligned = { $to ->
        [data] Aligned to data: { $what }
        [curve] Aligned to curve: { $what }
       *[original] Reverted to original: { $what }
    }
# $status: actions-aligned; $count: airfoils and runs without a chord.
actions-aligned-some = { $status } | { $count } without a chord left as { $count ->
        [one] it was
       *[other] they were
    }
actions-align-none = { $count ->
        [0] Nothing to align
       *[other] Nothing aligned: { $count } without a chord
    }

actions-new-project = New project
actions-new-project-cancelled = Cancelled: the project stays open
actions-pasted-source = The pasted airfoil
actions-no-coordinates-pasted = No airfoil coordinates on the clipboard: copy x y pairs, one point per line
actions-cannot-create-naca = Cannot create the airfoil: { $reason }

## Removing airfoils and deleting runs

# The sentence after each question of deleting or removing.
actions-restore-hint = Edit > Restore deleted runs brings them back.
# The noun a button shows in place of a long name.
actions-noun-airfoil = airfoil
actions-noun-file = file
actions-noun-project = project
actions-remove-airfoil-title = Remove airfoil
actions-remove-airfoil-question =
    { $count ->
        [one] Remove { $name } and its run from the project, or delete its run and keep the airfoil?
       *[other] Remove { $name } and its { $count } runs from the project, or delete its { $count } runs and keep the airfoil?
    }
actions-remove-named = Remove { $name }
actions-remove-airfoil = Remove airfoil
actions-remove-airfoils = Remove { $count } airfoils
actions-remove-airfoils-title = { $count ->
        [one] Remove airfoil
       *[other] Remove airfoils
    }
actions-remove-airfoils-question =
    Remove { $airfoils ->
        [one] { $name }
       *[other] { $airfoils } airfoils
    }{ $searches ->
        [0] {""}
        [one] , and 1 tolerance search,
       *[other] , and { $searches } tolerance searches,
    } from the project?
actions-delete-runs-title = { $count ->
        [one] Delete run
       *[other] Delete runs
    }
actions-delete-searches-title = { $count ->
        [one] Delete tolerance search
       *[other] Delete tolerance searches
    }
actions-delete-runs-or-airfoils-title = { $count ->
        [one] Delete runs or airfoil
       *[other] Delete runs or airfoils
    }
actions-delete-runs-question = Delete { $runs ->
        [one] { $runs } run
       *[other] { $runs } runs
    } from the project?
actions-delete-searches-question = Delete { $searches ->
        [one] 1 tolerance search
       *[other] { $searches } tolerance searches
    } from the project?
actions-delete-runs-and-searches-question = Delete { $runs ->
        [one] { $runs } run
       *[other] { $runs } runs
    } and { $searches ->
        [one] 1 tolerance search
       *[other] { $searches } tolerance searches
    } from the project?
actions-delete-runs-button = Delete { $count ->
        [one] { $count } run
       *[other] { $count } runs
    }
actions-delete-searches-button = Delete { $count ->
        [one] 1 tolerance search
       *[other] { $count } tolerance searches
    }

## Saving and exporting

actions-dialog-save-airfoil = Save fitted airfoil
actions-dialog-save-spline = Save spline control points
actions-dialog-save-splines = Save splines of the selected runs
actions-dialog-save-project-as = Save project as
actions-dialog-export-cad = Export CAD
actions-dialog-export-runs = Export runs as Parquet
actions-saved = Saved { $path }
actions-downloaded = Downloaded { $path }
actions-save-cancelled = Save cancelled
actions-could-not-save = Could not save { $name }: { $reason }
actions-could-not-save-file = Could not save the file: { $reason }
actions-could-not-save-unchanged = Could not save { $name }: { $reason }. The file on disk is unchanged.
actions-fit-runs-save = Cancel the fit first (Esc) to save the fit
actions-no-fit-to-save = No fitted spline to save
actions-nothing-to-save = No airfoil loaded to save
actions-select-runs-first = Select runs in the log first
actions-save-splines-title = Save splines
actions-skip-existing = Skip existing
actions-spline-there = { $name } is already in { $folder }. Replace it?
actions-spline-there-of-several = { $name } is already in { $folder }. Replace it, or skip it and save the others?
actions-splines-all-there = All { $count } spline files are already in { $folder }. Replace them?
actions-splines-some-there = { $count } of the { $total } spline files are already in { $folder }. Replace them, or skip them and save the others?
actions-replace-named = Replace { $name }
actions-replace-file = Replace file
actions-replace-files = Replace { $count ->
        [one] { $count } file
       *[other] { $count } files
    }
actions-saving-splines = Saving { $count ->
        [one] { $count } spline
       *[other] { $count } splines
    } to { $folder }
# The parts of the status after splines are saved, joined by " | ".
actions-splines-saved = Saved { $count ->
        [one] { $count } spline
       *[other] { $count } splines
    } to { $folder }
actions-splines-skipped = skipped { $count } already there
actions-splines-cancelled = cancelled, { $count } not saved
actions-splines-failed = { $count } failed: { $name }: { $reason }
actions-no-fit-to-export = No fitted spline to export
actions-fit-runs-export = Cancel the fit first (Esc) to export the fit
actions-export-cancelled = Export cancelled
actions-exported = Exported { $path }
actions-could-not-export-curve = Could not export the curve: { $reason }
actions-no-runs-to-export = No runs to export
actions-exporting = The runs are still being exported
actions-closing-after-export = The window closes once the runs are exported
actions-exporting-runs = Exporting { $count ->
        [one] { $count } run
       *[other] { $count } runs
    } to { $path }
actions-exported-runs = Exported { $count ->
        [one] { $count } run
       *[other] { $count } runs
    } to { $path }
actions-could-not-export-runs = Could not export the runs: { $reason }
actions-export-runs-crashed = Could not export the runs: the export failed

## Projects

actions-unsaved-changes = Unsaved changes
actions-save-changes-to = Save the changes to { $name }? Changes that are not saved are lost.
actions-save-changes-unnamed = Save the changes to the project? Changes that are not saved are lost.
# The same where the mix of the Mixing view is not in the project: Save
# adds it first, or updates the stored mix being adjusted, run $run.
# $named: yes where the project has a file, $project its name; $changes:
# yes where the project has other changes too.
actions-save-mix-added =
    { $changes ->
        [yes]
            Add the mix { $mix } and save the changes to { $named ->
                [yes] { $project }
               *[no] the project
            }? Changes that are not saved are lost.
       *[no]
            Add the mix { $mix } to { $named ->
                [yes] { $project }
               *[no] the project
            } and save it? A mix that is not saved is lost.
    }
actions-save-mix-updated =
    { $changes ->
        [yes]
            Update run { $run } with the mix { $mix } and save the changes to { $named ->
                [yes] { $project }
               *[no] the project
            }? Changes that are not saved are lost.
       *[no]
            Update run { $run } with the mix { $mix } and save { $named ->
                [yes] { $project }
               *[no] the project
            }? A mix that is not saved is lost.
    }
actions-save-named = Save { $name }
actions-save-project = Save project
actions-save-the-project = Save the project
# The words of actions-save-the-project that give way to the noun.
actions-the-project = the project
actions-dont-save = Don't save
actions-close-cancelled = Close cancelled.
actions-save-project-title = Save project
actions-convert-question = { $name } was saved by an older version. Saving converts it to format 4, which versions before 0.4 cannot open.
actions-convert-named = Convert { $name }
actions-convert-project = Convert project
actions-save-as = Save as...
actions-file-exists = { $name } already exists. Replace it?
actions-saving = Saving { $name }

## Fits running (job.rs) and the start of the page (main.rs)

actions-fit-stopped = the fit stopped unexpectedly
actions-cancelled-before-first-step = cancelled before the first step
actions-worker-did-not-start = the fitting worker did not start: { $error }
actions-could-not-start = The app could not start: { $error }

## Comparing runs (compare.rs)

actions-compared-run = run { $number }
actions-compared-search = search { $number }
actions-compared-airfoil = airfoil
actions-compared-cancelled = { $name }, cancelled
# $kind: run, search or airfoil; $deviation: the max deviation, or none.
actions-compared-tip =
    { $kind ->
        [search] Search { $number }
        [airfoil] Airfoil
       *[run] Run { $number }
    }: { $counts } control points{ $deviation ->
        [none] {""}
       *[other] , max deviation { $deviation }
    }. Click to show it.
actions-compared-note = { $drawn } of { $total } selected runs drawn
# After the run in the title row.
actions-compared-with-some = , compared with { $drawn } of { $total } selected runs
actions-compared-with = , compared with { $names }
actions-compared-count = , { $count } compared
actions-drawn-nearest-run = Drawn beside it: { $names }, the { $count } nearest run { $run } in the log.
actions-drawn-nearest-shown = Drawn beside it: { $names }, the { $count } nearest the shown run in the log.
actions-drawn-beside = Drawn beside it: { $names }.
actions-drawn-others =
    { $count ->
        [one] 1 selected run is of another airfoil and is not drawn.
       *[other] { $count } selected runs are of other airfoils and are not drawn.
    }
actions-stopped-comparing = Stopped comparing
actions-fit-runs-show-run = Cancel the fit (Esc) to show another run
actions-selected-runs = { $count ->
        [one] { $count } run
       *[other] { $count } runs
    }
actions-selected-searches = { $count ->
        [one] { $count } search
       *[other] { $count } searches
    }
actions-selected-airfoils = { $count ->
        [one] { $count } airfoil
       *[other] { $count } airfoils
    }
actions-selected = { $items } selected
# The clauses of the report's selection line, after what is selected;
# $own: fit, run or unselected (run $run); $nearest: nearest or none.
actions-plots-show-none = the plots show none of them
actions-plots-show = the plots show { $names }
actions-plots-compare =
    the plots compare { $names }{ $nearest ->
        [nearest] , the nearest { $drawn } of { $total } in the log
       *[none] {""}
    }
actions-plots-show-own-alone =
    the plots show { $own ->
        [fit] the fit
        [unselected] run { $run } (not selected)
       *[run] run { $run }
    } alone
actions-plots-compare-own =
    the plots compare { $own ->
        [fit] the fit
        [unselected] run { $run } (not selected)
       *[run] run { $run }
    } with { $names }{ $nearest ->
        [nearest] , the nearest { $drawn } of { $total } in the log
       *[none] {""}
    }
actions-plots-others = { $count ->
        [one] 1 of another airfoil is not drawn
       *[other] { $count } of other airfoils are not drawn
    }

## The browser (web.rs, web/fs.js)

actions-web-cannot = the browser cannot { $name }
actions-web-open-failed = Open failed: { $reason }
actions-web-open-folder-failed = Opening the folder failed: { $reason }
actions-web-choose-folder-failed = Choosing the folder failed: { $reason }
actions-web-file-not-found = File not found: { $name }
actions-web-save-failed = Save failed: { $reason }
actions-web-cannot-save = the browser cannot save files
actions-web-file-not-taken = the browser did not take the file
actions-web-download-refused = the browser refused the download
actions-web-no-window = no browser window
actions-web-no-document = no document
actions-web-no-write-folder = the browser did not allow writing to the folder
actions-web-no-write-file = the browser did not allow writing { $name }
actions-web-left-empty = { $name } is left empty: the browser empties a file as soon as it is chosen to save to.
