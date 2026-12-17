# SplineAirfoilDesigner: English (en) texts of the Mixing view: the mode's tabs and menu items, the mix column with the chart of the weights, the sheet with the mix's profile over the table of its airfoils, the Add airfoil list (Fluent).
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
       *[other] { $sections } sections
    }
mixing-state-empty = No airfoils chosen
mixing-state-no-fits = No fits to mix yet
mixing-label-spline = Spline
mixing-label-mix = Mix
mixing-label-weights = Weights
# A group of fits that can be mixed, in the Spline dropdown.
mixing-group =
    Degree { $degree }, { $sections ->
        [one] { $sections } section
       *[other] { $sections } sections
    }
# How many airfoils have a fit of the group, beside it in the dropdown's list.
mixing-group-airfoils =
    { $airfoils ->
        [one] { $airfoils } airfoil
       *[other] { $airfoils } airfoils
    }
mixing-group-name = Spline group
mixing-group-tip = The degree and number of sections the fits mixed share: fits of one group mix whatever their knots
mixing-group-none = No fits yet
mixing-fact-tangent-angle = Largest tangent angle
mixing-fact-curvature-jump = Largest Δκ
mixing-facts-none = Add two airfoils with a fit of the group to measure their mix
mixing-add-to-project = Add to project
mixing-add-to-project-tip = Store the mix as an airfoil of the project, with the mixed spline as its run
# What Add to project does.
mixing-plan = Adds the mix to the project as an airfoil of its own
# The mix is in the project as it is: the line over the column's buttons, after a check, and why they add nothing.
mixing-in-project = In the project as run { $run }, { $name }
mixing-show-in-project = Show in project
mixing-show-in-project-tip = Show run { $run } in Fitting, its row selected in the project explorer
mixing-why-no-project = No project yet: open the airfoils to mix first (Ctrl+O)
# Fit > Fit all airfoils works in Mixing too; Ctrl+Enter (Fit spline) is a key of Fitting only.
mixing-why-no-fits = No fits to mix yet: fit the airfoils first (Fit > Fit all airfoils)
mixing-why-fewer =
    Choose two airfoils or more with a fit of degree { $degree } and { $sections ->
        [one] { $sections } section
       *[other] { $sections } sections
    }
mixing-why-failed = These fits do not mix: { $error }
mixing-status-added = Added { $name } to the project as run { $run }
mixing-status-failed = The mix was not added: { $error }

## The mix's name, its field in the column and the sheet's title row

mixing-label-name = Name
mixing-name-tip = The mix's name: blended from its airfoils' names by weight until you type one; clear the field to blend it again
mixing-title-empty = New mix
# What the mix is made of, the title's tooltip: its parts joined by commas ("NACA 2412 0.60, NACA 0012 0.40").
mixing-composition-part = { $name } { $weight }
# The words after the title.
mixing-title-count =
    { $airfoils ->
        [one] { $airfoils } airfoil
       *[other] { $airfoils } airfoils
    }
mixing-title-adjusting = Adjusting run { $run }
# The button at the right of the title row.
mixing-new = New mix
mixing-new-tip = Start another mix with no airfoils: what you added to the project stays there
mixing-status-new = New mix
# The mix let go was not in the project as it was.
mixing-status-new-undo = New mix. The one before is not in the project: Undo (Ctrl+Z) brings it back
mixing-export-tip = Export the mix
# A source's line on the profile, on hover ($fit: mixing-fit-item).
mixing-source-tip = { $name }: { $fit }

## The sheet, the table of the airfoils and the chart (mix_sheet.rs)

mixing-airfoils = Airfoils
# The count in the table's bar row ($out: those left out of the mix).
mixing-table-count =
    { $airfoils ->
        [one] { $airfoils } airfoil
       *[other] { $airfoils } airfoils
    }{ $out ->
        [0] {""}
       *[other] , { $out } left out
    }
mixing-hide-table = Hide the airfoils (Ctrl+Shift+E)
mixing-show-table = Show the airfoils (Ctrl+Shift+E)
# The table's heads.
mixing-head-airfoil = Airfoil
mixing-head-fit = Fit
mixing-head-weight = Weight
mixing-head-thickness = Max thickness
mixing-head-thickness-at = Thickness position
mixing-head-camber = Max camber
mixing-head-camber-at = Camber position
mixing-head-radius = Leading-edge radius
# A leading edge without a radius, a corner.
mixing-radius-sharp = sharp
# How many of the airfoils mixed lie off unit chord and are not aligned (the table's bar), the mark of such a row and what it means, on hover.
mixing-off-chord = { $count } not normalized and aligned
mixing-off-chord-row = Not normalized and aligned
mixing-off-chord-tip = The points do not run from (0, 0) to (1, 0), and the airfoil is not aligned. The mix takes every airfoil as it lies: align this one first with Edit > Align.
mixing-add-airfoil = Add airfoil
mixing-add-airfoil-tip = Choose an airfoil of the project to mix
mixing-equal = Equal weights
mixing-equal-tip = Give the unlocked airfoils equal shares of what the locked leave
mixing-equal-done = The unlocked weights are equal already
mixing-needs-two = A mix needs two airfoils: add another
# A row's fit dropdown, named for a screen reader, and its items.
mixing-fit-name = Fit of { $name }
mixing-fit-tip = The fit of this airfoil that is mixed: its newest of the group unless you choose another
mixing-fit-item =
    Run { $run }, { $points } { $count ->
        [one] control point
       *[other] control points
    }
mixing-fit-item-short = Run { $run }, { $points }
mixing-no-fit = No fit of this group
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
mixing-centre = Centre of the mix
mixing-centre-tip = Drag to move every unlocked weight at once
# The notice of chosen airfoils without a fit of the group ($names: theirs; $m: the airfoils listed).
mixing-unfitted =
    { $n } of { $m } airfoils { $n ->
        [one] has
       *[other] have
    } no fit with degree { $degree } and { $sections ->
        [one] { $sections } section
       *[other] { $sections } sections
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
mixing-remove-them = Remove them
mixing-remove-them-tip = Take the airfoils without a fit of this group out of the mix
mixing-unfitted-row =
    No fit with degree { $degree } and { $sections ->
        [one] { $sections } section
       *[other] { $sections } sections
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
       *[other] { $sections } sections
    }
mixing-popup-chosen = In the mix already
mixing-popup-none = No airfoil matches

## Storing and adjusting a mix

# A name another airfoil of the project has, numbered.
mixing-name-numbered = { $name } ({ $count })
mixing-status-updated = Updated run { $run }, { $name }
mixing-status-not-updated = The mix was not updated: { $error }
mixing-update = Update mix
mixing-update-tip = Store the mix over run { $run } and its airfoil, keeping their numbers
# What Update mix does.
mixing-plan-update = Replaces run { $run } and its airfoil with this mix, or adds it as a new airfoil
mixing-add-as-new = Add as new airfoil
mixing-add-as-new-tip = Store the mix as a new airfoil of the project: run { $run } stays as it is
mixing-stop-adjusting = Stop adjusting
mixing-stop-adjusting-tip = Keep this mix as a new one: run { $run } stays as it is, and Add to project adds the mix as an airfoil of its own
# The state line while a stored mix is adjusted ($state: the state line).
mixing-state-adjusting = Adjusting run { $run }: { $state }
mixing-status-adjusting = Adjusting run { $run }, { $name }
mixing-not-a-mix = Run { $run } is not a mix
# The notice of the fits a stored mix named that are gone ($names: their airfoils).
mixing-gone =
    { $n ->
        [one] The fit of { $names } that run { $run } mixed is no longer in the project: its newest fit of the group is mixed in its place
       *[other] The fits of { $names } that run { $run } mixed are no longer in the project: their newest fits of the group are mixed in their place
    }
# A source of the stored mix whose airfoil the project no longer holds.
mixing-missing = No longer in the project
mixing-missing-row = No longer in the project: left out of the mix

## The bridges from Fitting: Runs > Adjust mix and Mix selected airfoils, the log's row menu

mixing-menu-adjust = &Adjust mix
mixing-menu-mix-selected = &Mix selected airfoils
mixing-menu-adjust-row = Adjust mix
mixing-menu-mix-selected-row = Mix selected airfoils
mixing-adjust-why = Show or select a mix run first: Adjust mix opens a stored mix
mixing-select-first = Select airfoils or runs in the log first
mixing-selected-no-fits = The selected airfoils have no fits to mix yet: fit them first
mixing-status-mixing =
    Mixing { $count ->
        [one] { $count } airfoil
       *[other] { $count } airfoils
    }

## The steps of the mix's undo history, as Edit > Undo and Redo name them

mixing-step-add = add { $name }
mixing-step-remove = remove { $name }
mixing-step-remove-several =
    remove { $count ->
        [one] { $count } airfoil
       *[other] { $count } airfoils
    }
mixing-step-adjust = adjust run { $run }
mixing-step-new = new mix
mixing-step-airfoils = mix selected airfoils
mixing-step-stop-adjusting = stop adjusting
mixing-step-group = spline group
mixing-step-fit = fit of { $name }
mixing-step-lock = lock { $name }
mixing-step-unlock = unlock { $name }
mixing-step-weights = weights
# Add to project and Update mix.
mixing-step-store = add { $name } to project
mixing-step-update = update run { $run }
# What undoing them did, and why it (or doing them again) did not ($error: a sentence).
mixing-status-add-undone = Took run { $run }, { $name }, out of the project
mixing-status-update-undone = Put run { $run }, { $name }, back as it was before the update
mixing-status-not-undone = Not undone: { $error }
mixing-status-not-redone = Not redone: { $error }
mixing-step-deleted = Edit > Restore deleted runs can still bring back runs of { $name }.
