# SplineAirfoilDesigner: English (en) texts of the project and its run log: columns and their tooltips, filters, views, the runs chart, copy headers, deleting and restoring runs (Fluent).
#
# Every id in this file starts with "runlog-"; ids are unique across all
# .ftl files (a test fails on a repeat). Copy rules as in main.ftl.

## The project (explorer.rs)

runlog-unsaved-project = Unsaved project
runlog-no-project = No project
# The second line of the project's name in the log's top row (its
# tooltip): what the project holds.
runlog-project-counts = { $airfoils } { $airfoils ->
        [one] airfoil
       *[other] airfoils
    }, { $runs } { $runs ->
        [one] run
       *[other] runs
    }
runlog-project-counts-searches = { $airfoils } { $airfoils ->
        [one] airfoil
       *[other] airfoils
    }, { $runs } { $runs ->
        [one] run
       *[other] runs
    }, { $searches } tolerance { $searches ->
        [one] search
       *[other] searches
    }
# A tolerance search's row, in the Run column.
runlog-search-name = Search { $search }

## Deleting and restoring runs

# Edit > Restore's item, with its access key: what it brings back.
runlog-restore-airfoil-menu = Restore &deleted { $name }
runlog-restore-airfoils-menu = Restore { $airfoils } &deleted airfoils
runlog-restore-runs-menu = Restore { $runs } &deleted { $runs ->
        [one] run
       *[other] runs
    }
runlog-restore-searches-menu = Restore { $searches } &deleted tolerance { $searches ->
        [one] search
       *[other] searches
    }
# What removing airfoils takes along, inside a sentence ($what is the
# airfoil's name or runlog-removal-airfoils).
runlog-removal-airfoils = { $airfoils } airfoils
runlog-removal-own-one = { $what } and its { $runs ->
        [one] run
       *[other] { $runs } runs
    }
runlog-removal-own-many = { $what } and their { $runs ->
        [one] run
       *[other] { $runs } runs
    }
runlog-removal-other-runs = { $runs } other { $runs ->
        [one] run
       *[other] runs
    }
runlog-removal-other-searches = { $searches } tolerance { $searches ->
        [one] search
       *[other] searches
    }
# $others: runlog-removal-other-runs and runlog-removal-other-searches.
runlog-removal-and-others = { $what }, and { $others },
runlog-remove-prompt = Remove { $what } from the project? Edit > Restore deleted runs brings them back.
runlog-delete-prompt = { $question } Edit > Restore deleted runs brings them back.
# Deleting airfoils' rows: delete their runs, or remove them too?
runlog-question-unfitted-one = Delete { $runs } { $runs ->
        [one] run
       *[other] runs
    } and keep { $name }, or remove { $name } from the project too?
runlog-question-unfitted-many = Delete { $runs } { $runs ->
        [one] run
       *[other] runs
    } and keep the { $airfoils } airfoils, or remove the { $airfoils } airfoils from the project too?
runlog-question-one = { $hidden ->
        [0] Delete { $own ->
            [one] the run
           *[other] the { $own } runs
        } of { $name } and keep the airfoil, or remove { $name } from the project with its runs?
       *[other] Delete { $own ->
            [one] the run of { $name } that passes
           *[other] the { $own } runs of { $name } that pass
        } the filters and keep the airfoil, or remove { $name } from the project with all its runs?
    }
runlog-question-many = { $hidden ->
        [0] Delete { $own ->
            [one] the run
           *[other] the { $own } runs
        } of the { $airfoils } airfoils and keep the airfoils, or remove the { $airfoils } airfoils from the project with their runs?
       *[other] Delete { $own ->
            [one] the run of the { $airfoils } airfoils that passes
           *[other] the { $own } runs of the { $airfoils } airfoils that pass
        } the filters and keep the airfoils, or remove the { $airfoils } airfoils from the project with all their runs?
    }
runlog-either-runs = { $runs ->
        [one] { $runs } other run goes
       *[other] { $runs } other runs go
    } either way.
runlog-either-searches = { $searches ->
        [one] { $searches } tolerance search goes
       *[other] { $searches } tolerance searches go
    } either way.
runlog-either-both = { $runs } other { $runs ->
        [one] run
       *[other] runs
    } and { $searches } tolerance { $searches ->
        [one] search
       *[other] searches
    } go either way.
runlog-removed = Removed { $what } from the project. Edit > Restore deleted runs brings them back.
# What a deletion took ($what: runlog-taken-runs and
# runlog-removal-other-searches), and what restoring brought back (that, or an
# airfoil and what it took along).
runlog-deleted = Deleted { $what }. Edit > Restore deleted runs brings them back.
runlog-restored = Restored { $what }
# After the line above ($status), where the names of stored mixes were taken: the names they have now.
runlog-restored-renamed = { $status }. Renamed to { $names }, as { $count ->
        [one] another airfoil has the old name
       *[other] other airfoils have the old names
    }
runlog-taken-runs = { $runs } { $runs ->
        [one] run
       *[other] runs
    }
# One run, or one search with its runs, by its number and its airfoil's name.
runlog-deleted-run = Deleted run { $number } of { $name }. Edit > Restore deleted runs brings them back.
runlog-deleted-search = Deleted { $runs ->
        [0] search { $number }
        [one] search { $number } and its run { $run }
       *[other] search { $number } and its { $runs } runs
    } of { $name }. Edit > Restore deleted runs brings them back.

## Loading and showing runs

runlog-cancel-to-show-airfoil = Cancel the fit (Esc) to show another airfoil
runlog-cancel-to-show-run = Cancel the fit (Esc) to show another run
runlog-loaded-search = Loaded the settings of search { $search } (tolerance { $tolerance }, from { $count } control points, degree { $degree }, { $sections ->
        [one] { $sections } section
       *[other] { $sections } sections
    })
runlog-loaded-run = Loaded the settings of run { $run } ({ $optimizer }, degree { $degree }, { $count } control points, { $sections ->
        [one] { $sections } section
       *[other] { $sections } sections
    })
runlog-select-run-to-load = Select one run in the log to load its settings

## The facts of a tolerance search in the report's Search group

runlog-info-target = Target
runlog-info-start-count = Start count
runlog-info-result = Result
runlog-result-cancelled = cancelled
runlog-result-within = within the tolerance
runlog-result-not-reached = tolerance not reached

## The report's Points tab

runlog-point-head = Point
runlog-points-about = { $name }: { $count ->
        [one] { $count } point
       *[other] { $count } points
    }
# What the points or control points are of ($about: the line above, or the
# control points' own), where they are shown aligned. $to: data or curve.
runlog-points-aligned = { $about }, aligned to its { $to ->
        [curve] curve
       *[data] data
    }
runlog-points-hint = Open or create an airfoil to see its coordinates
runlog-points-section = Section { $section }
runlog-control-points-about = { $name }: degree { $degree }, { $counts } control points
runlog-control-points-hint = Fit the airfoil or pick a run to see the control points of its curve
runlog-control-points-fitting = The control points show when the fit is done
runlog-points-data-tip = The airfoil's points as shown
runlog-points-control-tip = The control points of the shown curve
runlog-copied-points = Copied { $count ->
        [one] { $count } point
       *[other] { $count } points
    }
runlog-copied-control-points = Copied { $count ->
        [one] { $count } control point
       *[other] { $count } control points
    }
runlog-copied-values = Copied { $count } { $count ->
        [one] value
       *[other] values
    }

## The runs chart

runlog-runs-sorted-by = Runs sorted by { $column }
# A point's tooltip: $counts as the sidebar writes them ("2 × 30"),
# $quantity the y axis' column inside a sentence, $value its value.
runlog-chart-point = Run { $run }: { $counts } control points, { $quantity } { $value }
runlog-chart-point-cancelled = Run { $run }, cancelled: { $counts } control points, { $quantity } { $value }
runlog-chart-point-search-cancelled = Run { $run } of a cancelled search: { $counts } control points, { $quantity } { $value }
# "Plot [y] against [x]", with a dropdown for each; while a sweep runs,
# runlog-chart-the-sweep follows them.
runlog-chart-plot = Plot
runlog-chart-against = against
runlog-chart-the-sweep = : the sweep
runlog-y-axis = Y axis
runlog-x-axis = X axis
runlog-chart-y-tip = The column plotted up the y axis for each run
runlog-chart-x-tip =
    The column the runs are plotted along, or Sorted: the runs one after the other, in the order of their y values.
    Only the runs that pass the log's filter are shown.
runlog-sweep-chart-tip = The chart follows the sweep and returns to your columns when it ends
runlog-no-run-in-box = No run is inside the box: the selection stays
runlog-selected-rows = Selected { $rows }

## The log's empty states

runlog-no-project-hint = Every fit is kept here as a run, to compare, reload and save as a project.
runlog-no-match-hint = No run matches these filters.
runlog-no-airfoil-match-hint = No airfoil matches these filters.
runlog-chart-empty-hint = Each run is a point here. Fit the airfoil to plot the first.
runlog-chart-no-values = None of these runs has a value on both axes.
runlog-fit-to-see-run = Fit { $name } (Ctrl+Enter) and its run appears here.
# While that fit runs.
runlog-run-to-come = The run of { $name } appears here when it is done.

## Rows as statuses count them ("3 runs", "2 runs and 1 search")

runlog-rows-runs = { $count ->
        [one] { $count } run
       *[other] { $count } runs
    }
runlog-rows-airfoils = { $count ->
        [one] { $count } airfoil
       *[other] { $count } airfoils
    }
runlog-rows-searches = { $count ->
        [one] { $count } search
       *[other] { $count } searches
    }
# The same, as what something is in ("in 3 airfoils").
runlog-rows-runs-in = { $count ->
        [one] { $count } run
       *[other] { $count } runs
    }
runlog-rows-airfoils-in = { $count ->
        [one] { $count } airfoil
       *[other] { $count } airfoils
    }
runlog-rows-searches-in = { $count ->
        [one] { $count } search
       *[other] { $count } searches
    }
runlog-copied-rows = Copied { $rows }
# An airfoil's row, in the Run column.
runlog-not-fitted = not fitted

## The round button at the foot of the runs ($rows: runlog-rows-*-in)

runlog-follow-tip = Show the newest run and follow the runs as they are added
runlog-new-runs-below = { $count ->
        [one] { $count } new run below. Ctrl+End shows it
       *[other] { $count } new runs below. Ctrl+End shows them
    }
runlog-new-runs-right = { $count ->
        [one] { $count } new run to the right. Ctrl+End shows it
       *[other] { $count } new runs to the right. Ctrl+End shows them
    }
runlog-new-runs-below-in = { $count ->
        [one] { $count } new run below, in { $rows }. Ctrl+End shows it
       *[other] { $count } new runs below, in { $rows }. Ctrl+End shows them
    }
runlog-new-runs-right-in = { $count ->
        [one] { $count } new run to the right, in { $rows }. Ctrl+End shows it
       *[other] { $count } new runs to the right, in { $rows }. Ctrl+End shows them
    }
runlog-new-runs-below-some-in = { $count ->
        [one] { $count } new run below, { $inside } of them in { $rows }. Ctrl+End shows it
       *[other] { $count } new runs below, { $inside } of them in { $rows }. Ctrl+End shows them
    }
runlog-new-runs-right-some-in = { $count ->
        [one] { $count } new run to the right, { $inside } of them in { $rows }. Ctrl+End shows it
       *[other] { $count } new runs to the right, { $inside } of them in { $rows }. Ctrl+End shows them
    }

## F8: the runs that need attention

runlog-no-attention = No run needs attention
runlog-no-other-attention = No other runs need attention
# In place of both where the filters hide some that do.
runlog-attention-hidden = The filters hide { $count ->
        [one] { $count } run that needs attention
       *[other] { $count } runs that need attention
    }
runlog-search-missed = Search { $search } did not reach its tolerance
runlog-search-attention = Search { $search } needs attention
runlog-run-missed = Run { $run } missed its tolerance
runlog-run-not-converged = Run { $run } did not converge
runlog-run-failed = Run { $run } failed
runlog-run-attention = Run { $run } needs attention
runlog-airfoil-attention = The airfoil's best run needs attention
# $what: one of the texts above; $number its place among them.
runlog-attention-place = { $what }: { $number } of { $total ->
        [one] { $total } that needs attention
       *[other] { $total } that need attention
    }

## The log's top row

# The count of the runs, and what follows it after a comma.
runlog-count-runs = { $runs ->
        [one] { $runs } run
       *[other] { $runs } runs
    }
runlog-count-shown-runs = { $shown } of { $runs ->
        [one] { $runs } run
       *[other] { $runs } runs
    }
runlog-count-airfoils-runs = { $airfoils ->
        [one] { $airfoils } airfoil
       *[other] { $airfoils } airfoils
    }, { $runs ->
        [one] { $runs } run
       *[other] { $runs } runs
    }
runlog-count-shown-airfoils-runs = { $shown } of { $airfoils ->
        [one] { $airfoils } airfoil
       *[other] { $airfoils } airfoils
    }, { $runs ->
        [one] { $runs } run
       *[other] { $runs } runs
    }
# The rows F8 stops at.
runlog-count-attention = { $count ->
        [one] { $count } needs attention
       *[other] { $count } need attention
    }
runlog-count-selected = { $count } selected
# The count's tooltip, a sentence each.
runlog-count-tip-airfoils = { $airfoils ->
        [one] { $airfoils } airfoil
       *[other] { $airfoils } airfoils
    } listed, by airfoil.
runlog-count-tip-shown-airfoils = { $shown } of { $airfoils ->
        [one] { $airfoils } airfoil
       *[other] { $airfoils } airfoils
    } listed, by airfoil.
runlog-count-tip-passed = { $passed ->
        [one] { $passed } run passes
       *[other] { $passed } runs pass
    } the filters, of { $runs } in the project.
runlog-count-tip-runs = { $runs ->
        [one] { $runs } run
       *[other] { $runs } runs
    } in the project.
# $kinds: those of the texts under it that hold, a comma between them.
runlog-count-tip-attention = { $count ->
        [one] { $count } needs attention
       *[other] { $count } need attention
    }: { $kinds }. F8 goes to the next.
runlog-count-kind-missed = { $count ->
        [one] { $count } missed its tolerance
       *[other] { $count } missed their tolerance
    }
runlog-count-kind-not-converged = { $count } did not converge
runlog-count-kind-failed = { $count } failed
runlog-count-tip-selected = { $count } rows are selected.
runlog-delete = Delete
runlog-log-view = Log view
runlog-filter-hint = Filter runs: words, or a comparison such as >1e-5 (RMS deviation)
runlog-invert = Invert
runlog-invert-tip = Invert the filter: show the runs it does not match
# The filter's tokens.
runlog-token-not = Not
runlog-token-more = { $count } more
runlog-token-not-tip = Showing the runs the filters do not match
runlog-token-column-tip = This column's filter: a click opens it
runlog-token-comparison-tip = A bare comparison compares the RMS deviation: a click edits it
runlog-token-none = { $column }: none
runlog-token-values = { $column }: { $values }
runlog-token-not-values = { $column }: not { $values }
runlog-token-some-values = { $column }: { $kept } of { $all } values

## The rows and the Columns view

runlog-not-used = Not used
runlog-not-used-tip = Not used by this run
# A chevron's tooltip; $key the key that does the same.
runlog-hide-search-runs = Hide the runs of this search ({ $key }), with Ctrl of all searches
runlog-show-search-runs = Show the runs of this search ({ $key }), with Ctrl of all searches
runlog-hide-airfoil-runs = Hide the runs of this airfoil ({ $key }), with Ctrl of all airfoils
runlog-show-airfoil-runs = Show the runs of this airfoil ({ $key }), with Ctrl of all airfoils
# The menu of the chevron in the Run column's head (a right-click): why not.
runlog-all-open = They are all open
runlog-all-closed = They are all closed
runlog-only-differences-tip = Hide the rows that say the same for every run shown
runlog-no-differences = These runs do not differ in the columns shown.
# The row menu (a right-click on a run).
runlog-menu-compare-run = Compare with run { $run }
runlog-menu-compare-search = Compare with search { $search }
runlog-menu-copy = Copy
runlog-menu-delete = Delete...
runlog-menu-unfitted = The airfoil has no run to load settings from
# A column head's menu.
runlog-plot-as-x = Plot as &x axis
runlog-plot-as-y = Plot as &y axis
runlog-filter-column = &Filter this column...
# A column's head for a screen reader: "Degree column, sorted ascending, filtered".
runlog-head-name = { $column } column{ $sort ->
        [up] , sorted ascending
        [down] , sorted descending
       *[none] {""}
    }{ $filtered ->
        [yes] , filtered
       *[no] {""}
    }
# The Columns view's corner: "Sort by run", in the list of the mixes "Sort by number".
runlog-sort-by = So&rt by { $column }
runlog-hide-column = &Hide this column
runlog-shown-columns-again = The Shown columns menu below shows it again

## A column's filter (its drop-down)

runlog-clear-filter = Clear filter
runlog-clear-column-filter-tip = Clear this column's filter
runlog-sort-descending = Sort descending
runlog-sort-ascending = Sort ascending
runlog-condition = Condition
runlog-condition-examples = for example >1e-5, <=12, =5 or !=3
runlog-keep-matching = Keep matching
runlog-keep-matching-tip = Uncheck the values the condition does not match (Enter)
runlog-add-matching = Add matching
runlog-add-matching-tip = Check the values the condition matches (Shift+Enter)
runlog-all-values = All values
