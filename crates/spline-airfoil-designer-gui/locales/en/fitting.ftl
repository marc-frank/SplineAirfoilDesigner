# SplineAirfoilDesigner: English (en) texts of fitting: the settings column, fits, sweeps, batches, tolerance searches, progress, the fit report and its notes (Fluent).
#
# Every id in this file starts with "fitting-"; ids are unique across all
# .ftl files (a test fails on a repeat). Copy rules as in main.ftl.

## The status line and the message log (messages.rs)

# What a copied message is, in its own cell.
fitting-msg-problem = problem
fitting-msg-error = error
# The message log icon, for screen readers.
fitting-msg-messages = Messages
fitting-msg-errors-only = Errors only
fitting-msg-copied = Copied the messages

## Fits, sweeps and the fits of several airfoils (fitting.rs)

# The question before cancelling a job of several fits: its title is the
# accept button's label too.
fitting-cancel-search = Cancel search
fitting-cancel-sweep = Cancel sweep
fitting-cancel-fitting = Cancel fitting
fitting-cancel-search-question = The tolerance search has made { $count ->
        [one] { $count } fit
       *[other] { $count } fits
    }. Cancelling stops the search; the fits made so far are kept.
# The same before a fit is kept.
fitting-cancel-search-none = The tolerance search has not finished a fit yet. Cancelling stops the search.
# $done: the runs fitted; $count: the runs of the sweep.
fitting-cancel-sweep-question = { $done } of { $count ->
        [one] { $count } run
       *[other] { $count } runs
    } { $done ->
        [one] is
       *[other] are
    } fitted. Cancelling stops the sweep; the runs fitted so far are kept.
fitting-cancel-sweep-none = { $count ->
        [one] The run is not fitted yet.
       *[other] None of the { $count } runs is fitted yet.
    } Cancelling stops the sweep.
# Several airfoils with a sweep: the runs are counted.
fitting-cancel-airfoil-runs-question = { $done } of { $count ->
        [one] { $count } run
       *[other] { $count } runs
    } { $done ->
        [one] is
       *[other] are
    } fitted. Cancelling stops the rest; the runs fitted so far are kept.
fitting-cancel-airfoil-runs-none = { $count ->
        [one] The run is not fitted yet.
       *[other] None of the { $count } runs is fitted yet.
    } Cancelling stops the job.
fitting-cancel-airfoils-question = { $done } of { $count ->
        [one] { $count } airfoil
       *[other] { $count } airfoils
    } { $done ->
        [one] is
       *[other] are
    } fitted. Cancelling stops the rest; the runs fitted so far are kept.
fitting-cancel-airfoils-none = { $count ->
        [one] The airfoil is not fitted yet.
       *[other] None of the { $count } airfoils is fitted yet.
    } Cancelling stops the job.

# How a fit ended. $counts: control points per section ("2 × 11");
# $metric: rms, max, back (a search's fit that runs back on itself by more
# than the tolerance, $deviation how far) or none; $check: within, missed, unconverged or none.
fitting-fitted = Fitted { $name }: { $counts } control points{ $metric ->
        [rms] , RMS deviation { $deviation }
        [max] , max deviation { $deviation }
        [back] , runs back on itself by { $deviation }
       *[none] {""}
    }{ $check ->
        [within] , within { $tolerance }
        [missed] , missed { $tolerance }
        [unconverged] , not converged
       *[none] {""}
    }, in { $duration }
fitting-fit-cancelled-after = Cancelled { $name } after { $count ->
        [one] { $count } evaluation
       *[other] { $count } evaluations
    }

# Why the settings cannot be fitted, in the settings column's words.
fitting-settings-sections = Sections must be 1 or more
fitting-settings-tolerance = The tolerance must be above 0. Type a value such as 1e-5, or check Auto.
fitting-settings-knot-spacing = Knot spacing must be between 0 and { $most } of a section
# $spec: G3 or C3; $lower: the continuity a step lower (G2).
fitting-settings-degree = { $spec } needs degree { $least } or more. Raise the degree, or choose { $lower } or lower.
fitting-settings-bezier = A Bézier section of degree { $degree } has { $points } control points, not { $count }
fitting-settings-other = These settings cannot be fitted: { $reason }
# Why an airfoil cannot be cut as the settings cut it.
fitting-cut-too-few = { $name } has { $points } points, too few for { $sections } sections. Lower Sections to { $most } or fewer.
fitting-cut-too-few-side = { $name } has too few points on one side of its leading edge for { $sections } sections. Lower Sections to { $most } or fewer.
fitting-cut-failed = Cannot cut { $name } into its sections: { $reason }

# A sweep's combination, a value of each swept setting, joined by ", ".
fitting-combo-degree = degree { $value }
fitting-combo-control-points = { $value } control points
fitting-combo-sections = { $value ->
        [one] { $value } section
       *[other] { $value } sections
    }
fitting-combo-smoothing = smoothing { $value }

# The swept settings in a sentence, joined by "and".
fitting-over-degree = degree
fitting-over-control-points = control points
fitting-over-sections = sections
fitting-over-smoothing = smoothing

# The swept settings as axis titles of the runs chart.
fitting-axis-degree = Degree
fitting-axis-control-points = Control points
fitting-axis-sections = Sections
fitting-axis-smoothing = Smoothing
fitting-axis-max-deviation = Max deviation
fitting-axis-rms-deviation = RMS deviation

# Where a job's failures are.
fitting-failures-listed = The message log lists them.
fitting-failures-gone = The message log no longer keeps them.
fitting-failures-last = The message log lists the last { $count }.

fitting-open-airfoil-first = Open an airfoil to fit it (Ctrl+O)
# The status line as a fit starts. $mode: G3, or each junction's ("G3, G0").
fitting-start-count = Fitting { $name }: { $counts } control points, degree { $degree }, { $mode } continuity
fitting-start-tolerance = Fitting { $name } to tolerance { $tolerance }, degree { $degree }, { $mode } continuity
# The same for one section, which has no junction to join.
fitting-start-count-one = Fitting { $name }: { $counts } control points, degree { $degree }
fitting-start-tolerance-one = Fitting { $name } to tolerance { $tolerance }, degree { $degree }
fitting-cancelled-before-step = Cancelled { $name } before its first step
fitting-fit-failed = The fit failed: { $reason }
# $text: how the fit ended (fitting-fitted).
fitting-kept-search = { $text }. The project keeps its finished search of these settings.
fitting-kept-run = { $text }. The project keeps its finished run of these settings.
fitting-not-kept = { $text }, but the project could not keep it: { $reason }
# A step of a job that failed: what it fitted, and why.
fitting-step-failed = { $what }: { $reason }
# An airfoil's step of a sweep: its name and the combination.
fitting-airfoil-step = { $name }, { $combo }

fitting-sweep-start = Fitting { $count ->
        [one] { $count } run
       *[other] { $count } runs
    } of { $name } over { $axes }
# The finished fits of a job of several that fell short; $of: runs where the
# job counts airfoils, so that the runs are named.
fitting-several-missed = { $of ->
        [runs] { $count ->
            [one] { $count } run
           *[other] { $count } runs
        }
       *[fits] { $count }
    } missed the tolerance
fitting-several-unconverged = { $of ->
        [runs] { $count ->
            [one] { $count } run
           *[other] { $count } runs
        }
       *[fits] { $count }
    } did not converge
# $shortfalls: those after a comma each, or nothing.
fitting-sweep-cancelled-best = Cancelled the sweep after { $count ->
        [one] { $count } finished run
       *[other] { $count } finished runs
    } in { $duration }{ $shortfalls }. Lowest RMS deviation { $rms } at { $combo }.
fitting-sweep-done-best = Fitted { $count ->
        [one] { $count } run
       *[other] { $count } runs
    } in { $duration }{ $shortfalls }. Lowest RMS deviation { $rms } at { $combo }, now in the fit settings.
fitting-sweep-cancelled-none = Cancelled the sweep before a fit finished
fitting-sweep-none = No fit of the sweep succeeded
fitting-sweep-left-out = Left out { $count ->
        [one] { $count } combination
       *[other] { $count } combinations
    } with too few control points for their degree and junctions, or too low a degree for their continuity.
# The tooltips of the plan's marks in the runs chart; $setting is the setting
# along x ("Degree") and $value its value there.
fitting-plan-to-come = { $setting } { $value }: { $what ->
        [searches] { $count ->
            [one] { $count } tolerance search
           *[other] { $count } tolerance searches
        }
       *[fits] { $count ->
            [one] { $count } fit
           *[other] { $count } fits
        }
    } to come
fitting-plan-made = { $setting } { $value }: { $what ->
        [searches] { $count ->
            [one] { $count } tolerance search
           *[other] { $count } tolerance searches
        }
       *[fits] { $count ->
            [one] { $count } fit
           *[other] { $count } fits
        }
    } made
fitting-plan-left-out = { $setting } { $value }: left out, { $why ->
        [degree] too low a degree for the continuity
        [count] too few control points
       *[either] too few control points or too low a degree for the continuity
    }
fitting-sweep-failed = { $count } failed.
fitting-sweep-too-many = The sweep has more than { $most } combinations: narrow its range
fitting-sweep-too-few = Every combination of the sweep has too few control points for its degree and junctions, or too low a degree for its continuity

# Fit all airfoils, Fit the selected airfoils.
fitting-one-airfoil = The project holds one airfoil
fitting-one-besides-mixes = The project holds one airfoil besides its mixes
fitting-only-mixes = The project holds only mixes
fitting-select-first = Select runs or airfoils in the log first
fitting-fit-all = Fit &all airfoils
fitting-fit-all-count = Fit &all { $count } airfoils
fitting-fit-selected = Fit the &selected airfoils
fitting-fit-selected-one = Fit the 1 &selected airfoil
fitting-fit-selected-count = Fit the { $count } &selected airfoils
fitting-airfoil-progress = [{ $place }/{ $total }] Fitting { $name }...
# The airfoils a step of which failed, after a space.
fitting-airfoils-failed = ({ $count } failed)
# How the job ended; sentences follow after a full stop. $shortfalls: as of
# a sweep (fitting-several-missed); $failed: fitting-airfoils-failed, or
# nothing.
fitting-airfoils-cancelled = Cancelled after { $duration }: { $done } of { $count ->
        [one] { $count } airfoil
       *[other] { $count } airfoils
    } fitted{ $shortfalls }{ $failed }
fitting-airfoils-done = Fitted { $count ->
        [one] { $count } airfoil
       *[other] { $count } airfoils
    } in { $duration }{ $shortfalls }{ $failed }

## The rules' notes under a settings field (settings.rs)

# $cause: what the user changed (fitting-cause-*, fitting-combo-degree, G3,
# Bézier, VarPro LM or Direct LSQ).
fitting-note-raised = Raised to { $value } for { $cause }
fitting-note-lowered = Lowered to { $value } for { $cause }
fitting-note-raised-end = Raised the sweep's end to { $value } for { $cause }
fitting-note-lowered-end = Lowered the sweep's end to { $value } for { $cause }
fitting-cause-control-points = { $count ->
        [one] { $count } control point
       *[other] { $count } control points
    }
fitting-cause-sections = { $count ->
        [one] { $count } section
       *[other] { $count } sections
    }
fitting-cause-junction-chain = the junction chain
fitting-cause-these-settings = these settings

## The runs chart's axis lists (runs.rs)

fitting-group-results = Results
fitting-group-fairness = Fairness
fitting-group-junctions = Junctions
fitting-group-curve = Curve
fitting-group-method = Method
fitting-group-identity = Identity
fitting-sorted = Sorted

## Updates (update.rs)

# The update window's button: what it does with the file.
fitting-update-download-install = Download and install
fitting-update-download-open = Download and open
fitting-update-download = Download
# Why a check or a download failed, after a colon.
fitting-update-not-a-release = the answer is not a release ({ $error })
fitting-update-no-release-named = the answer names no release
fitting-update-tool-failed = { $code ->
        [none] { $tool } ended early
       *[other] { $tool } ended with code { $code }
    }
fitting-update-no-tool = neither curl nor wget is installed
fitting-update-not-text = the answer is not text
fitting-update-ended-early = the check ended early
fitting-update-no-folder = there is no folder to download to
fitting-update-bytes = { $arrived } of { $size } bytes arrived
# The status line.
fitting-update-checking = Checking for updates
fitting-update-available = { $name } { $version } is available
fitting-update-latest = { $name } { $version } is the latest release
fitting-update-check-failed = Could not check for updates: { $reason }
fitting-update-start-failed = The download did not start: { $reason }. Try again, or download it from the release page.
fitting-update-page-opened = Opened the release's page in the browser
fitting-update-page-failed = The release page did not open: { $reason }. Its address is { $address }.
fitting-update-open-failed = Downloaded { $path }, which did not open: { $reason }
fitting-update-installing = Installing { $name } { $version }: the app closes for it
fitting-update-not-installed = Update not installed: the installer is at { $path }
fitting-update-opened = Opened { $path }
fitting-update-downloaded = Downloaded { $path }
