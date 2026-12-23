# SplineAirfoilDesigner: English (en) texts of the Mixing view: the mode's tabs and menu items, the mix column with the chart of the weights, the sheet with the mix's profile over the list of the mixes, the Add airfoil list (Fluent).
#
# Every id in this file starts with "mixing-"; ids are unique across all
# .ftl files (a test fails on a repeat). Copy rules as in main.ftl.

## The mode: the tabs in the left column's head, View > Fitting and Mixing

mixing-mode-fitting = Fitting
mixing-mode-mixing = Mixing
mixing-menu-fitting = Fittin&g
mixing-menu-mixing = &Mixing

## The mix column (mixing.rs)

# The state line under the tabs ($airfoils: the airfoils mixed).
mixing-state =
    { $airfoils ->
        [one] { $airfoils } airfoil
       *[other] { $airfoils } airfoils
    }, degree { $degree }, { $sections ->
        [one] { $sections } section
       *[other] { $sections } sections, { mixing-group-continuity }
    }
mixing-state-empty = No airfoils chosen
mixing-state-no-fits = No fits to mix yet
mixing-label-mix = Mix
mixing-label-weights = Weights
# A group of fits that can be mixed, in the Spline group dropdown.
mixing-group =
    Degree { $degree }, { $sections ->
        [one] { $sections } section
       *[other] { $sections } sections, { mixing-group-continuity }
    }
# How many airfoils have a fit of the group, beside it in the dropdown's list.
mixing-group-airfoils =
    { $airfoils ->
        [one] { $airfoils } airfoil
       *[other] { $airfoils } airfoils
    }
# The continuity of a group of several sections, as an item of the list says it and in a sentence ($continuity: C3 and the like, or "any").
mixing-group-continuity =
    { $continuity ->
        [any] any
       *[other] { $continuity }
    }
mixing-group-joined =
    { $continuity ->
        [any] any continuity
       *[other] { $continuity }
    }
mixing-group-name = Spline group
mixing-group-tip = The degree, number of sections and continuity the fits mixed share (any: whichever each has). Fits of one group mix whatever their knots
mixing-group-none = No fits yet
mixing-fact-tangent-angle = Largest tangent angle
mixing-fact-curvature-jump = Largest Δκ
mixing-facts-none = Add two airfoils with a fit of the group to measure their mix
mixing-add-to-project = Add to project
mixing-add-to-project-tip = Store the mix as an airfoil of the project, with the mixed spline as its run
# The line at the column's foot of a mix that undo took out of the project, or that could not be stored.
mixing-plan = This mix is not in the project
# Of a stored mix with fewer than two airfoils left to mix.
mixing-plan-kept = Run { $run } stays as it was: a mix needs two airfoils
# The mix is in the project as it is: the line at the column's foot, after a check.
mixing-in-project = In the project as run { $run }, { $name }
mixing-show-in-project = Show in project
mixing-show-in-project-tip = Show run { $run } in Fitting, its row selected in the run log
mixing-why-no-project = No project yet: open the airfoils to mix first (Ctrl+O)
# Fitting is the view: only there are fits started.
mixing-why-no-fits = No fits to mix yet: fit the airfoils in Fitting first
mixing-why-fewer =
    Choose two airfoils or more with a fit of degree { $degree } and { $sections ->
        [one] { $sections } section
       *[other] { $sections } sections joined with { mixing-group-joined }
    }: their mix is in the project at once
mixing-why-failed = These fits do not mix: { $error }
mixing-status-added = Added { $name } to the project as run { $run }
# A change of a stored mix that cannot be updated in place made a new one ($old: the run that stays; $error: why).
mixing-status-added-instead = Added { $name } to the project as run { $run }. Run { $old } stays as it was: { $error }.
mixing-being-fitted = { $name } is being fitted
mixing-status-failed = The mix was not added: { $error }

## The mix's name, its field in the column and the sheet's title row

mixing-label-name = Name
mixing-name-tip = The mix's name: blended from its airfoils' names by weight until you type one; clear the field to blend it again
mixing-title-empty = New mix
# What the mix is made of, the title's tooltip: its parts joined by commas ("NACA 2412 0.600, NACA 0012 0.400").
mixing-composition-part = { $name } { $weight }
# The words after the title.
mixing-title-count =
    { $airfoils ->
        [one] { $airfoils } airfoil
       *[other] { $airfoils } airfoils
    }
# The same of a mix in the project ($airfoils: mixing-title-count).
mixing-title-run = Run { $run }, { $airfoils }
# The same where the mix on the sheet is another than its run.
mixing-title-differs = Differs from run { $run }, { $airfoils }
# The tooltip of the plus in the list's bar, and why it is not available.
mixing-new-tip = Start another mix: this one stays in the list
mixing-new-why = The mix on the sheet is a new one already: add airfoils to it
mixing-status-new = New mix
mixing-export-tip = Export the mix
# Why the exports wait: the mix on the sheet is another than its run.
mixing-export-update = Update mix first: the exports write run { $run } as the project holds it
# A source's line on the profile, on hover ($fit: mixing-fit-item).
mixing-source-tip = { $name }: { $fit }

## The sheet, the list of the mixes and the chart (mix_sheet.rs, mix_list.rs)

mixing-airfoils = Airfoils
# The list of the mixes the project holds.
mixing-mixes = Mixes
mixing-mixes-count =
    { $count ->
        [one] { $count } mix
       *[other] { $count } mixes
    }
# The same with filters set: how many of them they leave.
mixing-mixes-count-shown =
    { $shown } of { $count ->
        [one] { $count } mix
       *[other] { $count } mixes
    }
# The count's tooltip, a sentence (with filters set, the second).
mixing-mixes-count-tip =
    { $count ->
        [one] { $count } mix
       *[other] { $count } mixes
    } in the project.
mixing-mixes-count-tip-shown =
    { $shown ->
        [one] { $shown } mix passes
       *[other] { $shown } mixes pass
    } the filters, of { $count } in the project.
# In the Number column: the mix on the sheet, not in the project yet.
mixing-draft = Draft
# The tooltips of the bin in the list's bar: of a stored mix, of several, of the draft, with no mix in the project, with none selected.
mixing-delete-tip = Delete the selected mix from the project (Delete). Undo (Ctrl+Z) brings it back
mixing-delete-several-tip = Delete the selected mixes from the project (Delete). Undo (Ctrl+Z) brings them back
mixing-discard-tip = Let this draft go
mixing-delete-none = No mix to delete
mixing-select-mixes-first = Select mixes in the list first
mixing-none-yet = No mixes in the project yet
mixing-copy-tip = Copy the selected mixes with column headers as tab-separated text (Ctrl+C)
mixing-status-copied =
    Copied { $count ->
        [one] { $count } mix
       *[other] { $count } mixes
    }
# The list's filter, as the log's (runlog-filter-hint, log-filter-field-tip), and its tokens.
mixing-filter-hint = Filter mixes: words, or a comparison such as >12 (max thickness in %)
# $number: a number with the decimal sign the filter reads.
mixing-filter-tip =
    Filter mixes across all columns plus active column filters.
    Every word must match. Text matches substrings (such as part of the name of an airfoil mixed).
    Comparisons filter the max thickness in % (>12, <={ $number }); =sharp matches an exact cell.
    Press Enter to apply and return to the table (Ctrl+F or / focuses the filter).
mixing-invert-tip = Invert the filter: show the mixes it does not match
mixing-token-not-tip = Showing the mixes the filters do not match
mixing-token-comparison-tip = A bare comparison compares the max thickness in %: a click edits it
mixing-no-match = No mix matches these filters.
mixing-reset-columns-tip = Reset the columns to their default order (Number, Mix, Max thickness, ...)
# A cell without a value (an airfoil without camber has no camber position), and its tooltip.
mixing-none = None
mixing-none-tip = This mix has none
# The list's two views: a row a mix, or pivoted a column a mix.
mixing-view = View of the mixes
mixing-view-tip = Switch between Rows (R) and Columns (P)
mixing-view-rows-tip = Table with one row per mix (R; press P to pivot to Columns)
mixing-view-columns-tip = Pivoted table with one column per mix (P; press P again for Rows)
mixing-only-differences-tip = Hide the rows that say the same for every mix shown
mixing-no-differences = These mixes do not differ in the columns shown.
mixing-hide-table = Hide the mixes (Ctrl+Shift+E)
# In View, in place of the run log's item.
mixing-menu-mixes = Mi&xes
mixing-show-table = Show the mixes (Ctrl+Shift+E)
# The table's heads.
mixing-head-mix = Mix
mixing-head-number = Number
mixing-head-number-tip = The number the mix has as a run of the project
mixing-head-thickness = Max thickness
mixing-head-thickness-at = Thickness position
mixing-head-camber = Max camber
mixing-head-camber-at = Camber position
mixing-head-radius = Leading-edge radius
# A leading edge without a radius, a corner.
mixing-radius-sharp = sharp
# How many of the airfoils mixed lie off unit chord and are not aligned (the line under the rows), the button that marks such a row, what it means and what to do, on hover.
mixing-off-chord = { $count } not aligned
mixing-off-chord-row = Align { $name }
mixing-off-chord-row-tip = The points do not run from (0, 0) to (1, 0), and the airfoil is not aligned. The mix takes every airfoil as it lies: choose here what to align this one to.
mixing-off-chord-tip = Their points do not run from (0, 0) to (1, 0), and they are not aligned. The mix takes every airfoil as it lies: align the airfoils that have this mark first, with the mark in their rows.
mixing-add-airfoil = Add airfoil
mixing-add-airfoil-tip = Choose an airfoil of the project to mix
mixing-equal = Equal weights
mixing-equal-tip = Give the unlocked airfoils equal shares of what the locked leave
mixing-equal-done = The unlocked weights are equal already
# With one airfoil mixed, and with none.
mixing-needs-another = A mix needs two airfoils: add another
mixing-needs-two = A mix needs two airfoils
# A row's fit dropdown, named for a screen reader, and its items.
mixing-fit-name = Fit of { $name }
mixing-fit-tip = The fit of this airfoil that is mixed: its newest of the group unless you choose another, a cancelled one only where all are cancelled
mixing-fit-item =
    Run { $run }, { $points } { $count ->
        [one] control point
       *[other] control points
    }
# The same where the group has fits of any continuity ($item: mixing-fit-item, $continuity: C3 and the like).
mixing-fit-item-joined = { $item }, { $continuity }
# An item of a cancelled fit, and of a fit of a cancelled search
# ($item: mixing-fit-item).
mixing-fit-item-cancelled = { $item }, cancelled
mixing-fit-item-search-cancelled = { $item }, of a cancelled search
# A row's weight field, named for a screen reader.
mixing-weight-name = Weight of { $name }
mixing-weight-tip = Its share of the mix, 0 to 1: the other unlocked weights make room
mixing-weight-locked = Locked: unlock the weight to change it
mixing-lock = Lock the weight of { $name }
mixing-lock-tip = Keep this weight while the others change
mixing-unlock-tip = Let this weight change again
mixing-lock-refused = Two weights stay unlocked, so that the others can move
mixing-remove = Remove { $name }
mixing-remove-tip = Take this airfoil out of the mix
# The chart's handles: a spoke's, named for a screen reader, and the centre.
mixing-handle = Weight of { $name } on the chart
mixing-handle-tip = Drag along the spoke, or use the arrow keys
mixing-handle-locked-tip = Locked: unlock its weight to move it
mixing-centre = Center of the mix
mixing-centre-tip = Drag to move every unlocked weight at once
# The notice of chosen airfoils without a fit of the group ($names: theirs; $m: the airfoils listed).
mixing-unfitted =
    { $n } of { $m } airfoils { $n ->
        [one] has
       *[other] have
    } no fit with degree { $degree } and { $sections ->
        [one] { $sections } section
       *[other] { $sections } sections joined with { mixing-group-joined }
    }: { $names }
# The notice of the sources of a stored mix adjusted whose airfoil the project no longer holds ($names: theirs).
mixing-missing-notice =
    { $names } { $n ->
        [one] is
       *[other] are
    } no longer in the project: left out of the mix
# Both notices in one ($unfitted: mixing-unfitted; $missing: mixing-missing-notice).
mixing-notice-both = { $unfitted }. { $missing }
# The fits mixed that are not joined with C continuity, which a mix keeps ($best: C3, or the highest the degree has).
mixing-rough =
    { $n ->
        [one] One fit is
       *[other] { $n } fits are
    } not joined with { $best }, so the mix is less smooth at the junctions. Fit again with continuity { $best }: mixing keeps C1 to C3, but not G1 to G3. Not { $best }: { $names }
# The button under it where the airfoils have fits that are joined so.
mixing-newer-fits = Mix their smooth fits
mixing-newer-fits-tip = Mix the newest fits of these airfoils that a mix keeps smooth, in place of the ones mixed now
mixing-remove-them = Remove them
mixing-remove-them-tip = Take the airfoils left out off the list
mixing-unfitted-row =
    No fit with degree { $degree } and { $sections ->
        [one] { $sections } section
       *[other] { $sections } sections joined with { mixing-group-joined }
    }: left out of the mix
mixing-invitation = Add airfoils to mix
mixing-invitation-text = Mix the fits of airfoils that share a degree and a number of sections, by weights set on a chart. The mix is exact: its control points are the weighted sum of the fits'.
# The button under it in a project with stored mixes, and an item of its list.
mixing-open-stored = Adjust a stored mix
mixing-open-stored-tip = Open a mix of this project again with its airfoils, weights and locks
mixing-stored-item = { $name }, run { $run }

## The Add airfoil list

mixing-search = Search airfoils
mixing-popup-fits =
    { $count ->
        [0] no fit
        [one] { $count } fit
       *[other] { $count } fits
    }
mixing-popup-no-fit =
    No fit with degree { $degree } and { $sections ->
        [one] { $sections } section
       *[other] { $sections } sections joined with { mixing-group-joined }
    }
mixing-popup-chosen = In the mix already
mixing-popup-itself = This is the mix itself
mixing-popup-made-of-it = Made of this mix
mixing-popup-none = No airfoil matches

## Storing, adjusting and deleting a mix

# A name another airfoil of the project has, numbered.
mixing-name-numbered = { $name } ({ $count })
mixing-status-updated = Updated mix { $run }, { $name }
mixing-status-not-updated = The mix was not updated: { $error }
mixing-update = Update mix
mixing-update-tip = Store the mix over run { $run } and its airfoil, keeping their numbers
# The line at the column's foot where the mix is another than its run, whatever changed (a fit, a weight, the group looked at): what Update mix is for.
mixing-plan-update = This mix differs from run { $run } as the project has it
mixing-status-adjusting = Adjusting mix { $run }, { $name }
mixing-status-deleted = Deleted mix { $run }, { $name }. Undo (Ctrl+Z) brings it back
mixing-status-deleted-several = Deleted { $count } mixes. Undo (Ctrl+Z) brings them back
mixing-menu-delete = Delete mix
mixing-menu-delete-several = Delete { $count } mixes
# In Edit and Runs, for the list of the mixes.
mixing-menu-copy-selected = &Copy selected mixes
mixing-menu-delete-selected = De&lete selected mixes
mixing-menu-filter = &Filter mixes
mixing-not-a-mix = Run { $run } is not a mix
# The notice of the fits a stored mix named that are gone ($names: their airfoils).
mixing-gone =
    { $n ->
        [one] The fit of { $names } that run { $run } mixed is no longer in the project: its newest fit of the group is mixed in its place
       *[other] The fits of { $names } that run { $run } mixed are no longer in the project: their newest fits of the group are mixed in their place
    }
# A source of the stored mix whose airfoil the project no longer holds.
mixing-missing-row = No longer in the project: left out of the mix

## The bridges from Fitting: Runs > Adjust mix and Mix selected airfoils, the log's row menu

mixing-menu-adjust = &Adjust mix
mixing-menu-mix-selected = &Mix selected airfoils
mixing-adjust-why = Show or select a mix run first: Adjust mix opens a stored mix
mixing-adjust-why-open = This mix is on the sheet
# Runs in Mixing: another mix, and a copy of the one selected in the list.
mixing-menu-new = New &mix
mixing-menu-duplicate-selected = Duplic&ate mix
mixing-duplicate-why = Select one mix in the list first
mixing-select-first = Select airfoils or runs in the log first
mixing-selected-no-fits = The selected airfoils have no fits to mix yet: fit them first
mixing-status-mixing =
    Mixing { $count ->
        [one] { $count } airfoil
       *[other] { $count } airfoils
    }
# The same where $rest of the airfoils chosen have no fit of the group mixed: $count are mixed.
mixing-status-mixing-some = { mixing-status-mixing }; { $rest } { $rest ->
        [one] has
       *[other] have
    } no fit with degree { $degree } and { $sections ->
        [one] { $sections } section
       *[other] { $sections } sections joined with { mixing-group-joined }
    }

## The steps of the mix's undo history, as Edit > Undo and Redo name them

mixing-step-add = add { $name }
mixing-step-remove = remove { $name }
mixing-step-remove-several =
    remove { $count ->
        [one] { $count } airfoil
       *[other] { $count } airfoils
    }
mixing-step-adjust = adjust mix { $run }
mixing-step-new = new mix
mixing-step-airfoils = mix selected airfoils
mixing-step-duplicate = duplicate mix
mixing-step-delete = delete { $name }
mixing-step-delete-several = delete { $count } mixes
mixing-step-name = name
mixing-step-group = spline group
mixing-step-fit = fit of { $name }
mixing-step-lock = lock { $name }
mixing-step-unlock = unlock { $name }
mixing-step-weights = weights
# Add to project and Update mix.
mixing-step-store = add { $name } to project
mixing-step-update = update mix { $run }
# What undoing them did, and why it (or doing them again) did not ($error: a reason that follows the colon).
mixing-status-add-undone = Took run { $run }, { $name }, out of the project
mixing-status-delete-undone = Restored mix { $run }, { $name }
mixing-status-delete-several-undone = Restored { $count } mixes
mixing-status-not-undone = Not undone: { $error }
mixing-status-not-redone = Not redone: { $error }
mixing-step-deleted = Edit > Restore can still bring back runs of { $name }
