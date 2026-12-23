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
actions-not-an-airfoil = Cannot open { $name }: it is not an airfoil file (.dat)
actions-no-airfoils-in = No airfoils in { $folder }: the folder holds no .dat files
actions-no-airfoils-in-folders = No airfoils in the { $count } folders: they hold no .dat files
actions-folder-unread = Cannot read the folder { $folder }: { $reason }
actions-no-coordinates = No coordinates in { $name }: the file needs x y pairs, one point per line
actions-not-found = Not found: { $path }. It may have been moved or renamed; open it from its new place (Ctrl+O).
actions-opening-files = Opening { $count ->
        [one] { $count } file
       *[other] { $count } files
    }
actions-opening = Opening { $name }
actions-open-cancelled = Open cancelled
# $placed: none or aligned.
actions-loaded-airfoils =
    Loaded { $count ->
        [one] { $count } airfoil
       *[other] { $count } airfoils
    }{ $placed ->
        [aligned] , aligned
       *[none] {""}
    }
# $status: actions-loaded-airfoils; $corrected of the $count airfoils
# loaded with corrections.
actions-loaded-corrected =
    { $status }, { $count ->
        [one] corrected
       *[other] { $corrected } of them corrected
    }
# $status: actions-loaded-airfoils or actions-loaded-corrected.
actions-loaded-some-unread = { $status }. { $count } could not be read.
# The status after an airfoil loads: "Loaded e387: 61 points", "Pasted
# Pasted airfoil with 1 of 2 corrections, aligned: 61 points".
# $action: loaded, pasted or created; $corrections: none, read, its, both,
# all or some ($made of $all); $placed: none or aligned;
# $points: actions-points.
actions-airfoil-status =
    { $action ->
        [pasted] Pasted
        [created] Created
       *[loaded] Loaded
    } { $name }{ $corrections ->
        [read] {" "}as read
        [its] {" "}with its correction
        [both] {" "}with both corrections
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
actions-opened-project =
    Opened { $name } with { $airfoils ->
        [one] { $airfoils } airfoil
       *[other] { $airfoils } airfoils
    } and { $runs ->
        [one] { $runs } run
       *[other] { $runs } runs
    }{ $listed ->
        [none] {""}
        [all] . The message log lists { $changes ->
            [one] the change
           *[other] the changes
        } its import made.
       *[last] . The message log lists the last { $kept } of the { $changes } changes its import made.
    }

# Opened again after its changes were saved to the file: the file holds the
# project as it is, which stays open.
actions-saved-open = Saved { $name }; it is the project that is open

## Airfoils of the project

actions-run-aligned = Run { $run } aligned to its fitted curve
actions-run-reverted = Run { $run } reverted to the airfoil's points as they are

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
actions-align-data-tip = By the chord of the airfoil's points: leading edge at (0, 0), trailing edge at (1, 0)
actions-align-curve-tip =
    By the chord of each run's own curve: its nose at (0, 0), its trailing edge at (1, 0).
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
actions-aligned-some = { $status }. { $count } without a chord { $count ->
        [one] stays as it was
       *[other] stay as they were
    }.
actions-align-none = { $count ->
        [0] Nothing to align
       *[other] Nothing aligned: { $count } without a chord
    }

actions-new-project = New project
actions-new-project-cancelled = Cancelled: the project stays open
actions-pasted-source = The pasted airfoil
# Why nothing was copied or pasted: a reason that follows a colon.
actions-clipboard-in-use = Another program is using the clipboard
actions-clipboard-unread = Could not read the clipboard: { $reason }
actions-copy-failed = Could not copy: { $reason }
actions-no-coordinates-pasted = No airfoil coordinates on the clipboard: copy x y pairs, one point per line
actions-cannot-create-naca = Cannot create the airfoil: { $reason }

## Removing airfoils and deleting runs

# The sentence after what deletes or removes: the menu item names what it
# brings back ("Restore 2 deleted runs").
actions-restore-hint = Edit > Restore undoes this.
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
actions-delete-runs-title = { $count ->
        [one] Delete run
       *[other] Delete runs
    }
actions-delete-searches-title = { $count ->
        [one] Delete tolerance search
       *[other] Delete tolerance searches
    }
actions-delete-runs-or-airfoils-title = { $count ->
        [one] Delete runs or remove airfoil
       *[other] Delete runs or remove airfoils
    }
actions-delete-runs-question = Delete { $runs } runs from the project?
actions-delete-run-question = Delete run { $number } of { $name }?
actions-delete-run-button = Delete run { $number }
actions-delete-searches-question = Delete { $searches } tolerance searches from the project?
actions-delete-search-question = Delete { $runs ->
        [0] search { $number }
        [one] search { $number } and its run { $run }
       *[other] search { $number } and its { $runs } runs
    } of { $name }?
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
actions-delete-searches-button = Delete { $count } tolerance searches
actions-delete-search-button = Delete search { $number }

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
# The file was there before.
actions-could-not-save-unchanged = Could not save { $name }: { $reason }. The file on disk is unchanged.
# No file is there.
actions-could-not-save-elsewhere = Could not save { $name }: { $reason }. The project is not saved there. Choose another place with Save project as (Ctrl+Shift+S).
actions-settings-not-read = Could not read the settings: { $reason }
actions-settings-not-written = Could not save the settings: { $reason }
actions-settings-put-aside = The settings were damaged and are put aside as { $name }
actions-no-fit-to-save = No fitted spline to save
actions-save-splines-title = Save splines
actions-skip-existing = Skip existing
actions-spline-there = { $name } is already in { $folder }. Replace it?
# $left: how many of the files are not there yet.
actions-spline-there-of-several = { $name } is already in { $folder }. Replace it, or skip it and save { $left ->
        [one] the other one
       *[other] the others
    }?
actions-splines-both-there = Both spline files are already in { $folder }. Replace them?
actions-splines-all-there = All { $count } spline files are already in { $folder }. Replace them?
actions-splines-some-there = { $count } of the { $total } spline files are already in { $folder }. Replace them, or skip them and save { $left ->
        [one] the other one
       *[other] the others
    }?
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
# The status after splines are saved, and the sentences that follow it.
actions-splines-saved = Saved { $count ->
        [one] { $count } spline
       *[other] { $count } splines
    } to { $folder }
actions-splines-skipped = Skipped { $count } already there.
actions-splines-cancelled = Cancelled, { $count } not saved.
actions-splines-failed = { $count } failed: { $name }: { $reason }.
actions-export-cancelled = Export cancelled
actions-exported = Exported { $path }
actions-could-not-export = Could not export { $name }: { $reason }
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
actions-save-named = Save { $name }
actions-save-project = Save project
actions-save-the-project = Save the project
actions-dont-save = Don't save
actions-save-unfinished = Save not finished
actions-wait-question = The browser is still saving the project. Wait until it is saved? If you go on now and the save fails, the project can be lost.
actions-wait = Wait
actions-dont-wait = Don't wait
actions-waiting-for-save = Waiting until the project is saved
actions-close-cancelled = Close cancelled
actions-save-project-title = Save project
actions-convert-question = { $name } was saved by an older version. Saving converts it to format 4, which versions before 0.4 cannot open.
actions-convert-named = Convert { $name }
actions-convert-project = Convert project
actions-changed-question = { $name } was changed by another window or program since it was opened or last saved here. Replacing it loses what was saved there.
actions-not-saved-changed = { $name } was not saved: another window or program changed it since it was opened or last saved here
actions-save-as = Save as...
actions-file-exists = { $name } already exists. Replace it?
actions-saving = Saving { $name }

## Fits running (job.rs) and the start of the page (main.rs)

actions-fit-stopped = the fit stopped unexpectedly
actions-cancelled-before-first-step = cancelled before the first step
actions-worker-did-not-start = the fitting worker did not start: { $error }
actions-worker-of-another-version = another version of the app has been published since this page was opened. Save the project and reload the page to fit.
actions-could-not-start = The app could not start: { $error }
# The message box after an error ended the app on the desktop (crash.rs):
# its title, and its text with and without the file it is written to.
actions-crashed-title = The app stopped
actions-crashed = An error stopped the app, and changes that were not saved are lost. What happened is written in { $path }.
actions-crashed-unwritten = An error stopped the app, and changes that were not saved are lost.

## Comparing runs (compare.rs)

actions-compared-run = run { $number }
actions-compared-search = search { $number }
actions-compared-cancelled = { $name }, cancelled
# $kind: run or search; $deviation: the max deviation, or none.
actions-compared-tip =
    { $kind ->
        [search] Search { $number }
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
actions-drawn-first = Drawn beside it: { $names }, the first { $count } in the log.
actions-drawn-beside = Drawn beside it: { $names }.
actions-drawn-others =
    { $count ->
        [one] 1 selected run is of another airfoil and is not drawn.
       *[other] { $count } selected runs are of other airfoils and are not drawn.
    }
actions-stopped-comparing = Stopped comparing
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
# $own: fit, run or unselected (run $run); $nearest: nearest, first or none.
actions-plots-show-none = the plots show none of them
actions-plots-show-none-of-others = the plots show none of them, as they are of other airfoils
# The airfoil on the sheet, selected, with no run shown.
actions-plots-show-points =
    the plots show { $name }{ $fitted ->
        [no] , not fitted yet
       *[yes] {""}
    }
actions-plots-show = the plots show { $names }
actions-plots-compare =
    the plots compare { $names }{ $nearest ->
        [nearest] , the nearest { $drawn } of { $total } in the log
        [first] , the first { $drawn } of { $total } in the log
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
        [first] , the first { $drawn } of { $total } in the log
       *[none] {""}
    }
actions-plots-others = { $count ->
        [one] 1 of another airfoil is not drawn
       *[other] { $count } of other airfoils are not drawn
    }

## The browser (web.rs, web/fs.js)

actions-web-cannot = the browser cannot { $name }
actions-web-open-failed = Could not open the file: { $reason }
actions-web-open-folder-failed = Could not open the folder: { $reason }
actions-web-choose-folder-failed = Could not choose the folder: { $reason }
actions-web-file-not-found = File not found: { $name }
actions-web-cannot-save = the browser cannot save files
actions-web-file-not-taken = the browser did not take the file
actions-web-download-refused = the browser refused the download
actions-web-no-window = no browser window
actions-web-no-storage = the browser keeps no data for this page
actions-web-no-write-folder = the browser did not allow writing to the folder
actions-web-no-write-file = the browser did not allow writing { $name }
actions-web-no-read-file = the browser did not allow reading { $name }
actions-web-clipboard-unread = The browser did not allow reading the clipboard. Press Ctrl+V to paste.
actions-web-no-clipboard = the browser gives a page a clipboard only over https
actions-web-left-empty = { $name } is left empty: the browser empties a file as soon as it is chosen to save to.
