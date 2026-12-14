# SplineAirfoilDesigner: English (en) texts of the Mixing view: the mode's tabs and menu items, the mix column, the sheet with its chart and Airfoils block, the Add airfoil list (Fluent).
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
# A group of fits that can be mixed, in the Spline dropdown.
mixing-group =
    Degree { $degree }, { $sections ->
        [one] { $sections } section
       *[other] { $sections } sections
    }, { $airfoils ->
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
mixing-why-no-project = No project yet: open the airfoils to mix first (Ctrl+O)
mixing-why-no-fits = No fits to mix yet: fit the airfoils first (Ctrl+Enter)
mixing-why-fewer = Choose two airfoils or more with a fit of degree { $degree } and { $sections } sections
mixing-why-failed = These fits do not mix: { $error }
mixing-status-added = Added { $name } to the project as run { $run }
mixing-status-failed = The mix was not added: { $error }

## The mix's name ($list: the airfoils mixed with their weights, "NACA 2412 0.60, NACA 0012 0.40")

mixing-name = Mix of { $list }
mixing-name-part = { $name } { $weight }
mixing-title-empty = New mix

## The sheet (mix_sheet.rs)

mixing-airfoils = Airfoils
mixing-add-airfoil = Add airfoil
mixing-add-airfoil-tip = Choose an airfoil of the project to mix
mixing-add-limit = A mix holds { $count } airfoils at most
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
# The notice of chosen airfoils without a fit of the group ($names: theirs).
mixing-unfitted = { $n } of { $m } airfoils have no fit with degree { $degree } and { $sections } sections: { $names }
mixing-remove-them = Remove them
mixing-remove-them-tip = Take the airfoils without a fit of this group out of the mix
mixing-unfitted-row = No fit with degree { $degree } and { $sections } sections: left out of the mix
mixing-invitation = Add airfoils to mix
mixing-invitation-text = Mix the fits of airfoils that share a degree and a number of sections, by weights set on a chart. The mix is exact: its control points are the weighted sum of the fits'.

## The Add airfoil list

mixing-search = Search airfoils
mixing-popup-fits =
    { $count ->
        [0] no fit
        [one] { $count } fit
       *[other] { $count } fits
    }
mixing-popup-no-fit = No fit with degree { $degree } and { $sections } sections
mixing-popup-chosen = In the mix already
mixing-popup-none = No airfoil matches
