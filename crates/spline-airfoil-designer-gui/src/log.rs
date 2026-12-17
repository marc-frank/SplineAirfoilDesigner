//! The log (Logbook section 7.4, with the table of section 8.6): the
//! project's runs across the window under the sheet, as rows, as columns
//! or as a chart. Its top row holds the project, the filter's tokens and
//! field, the count, the view and the actions on the selected runs.
//!
//! What the rows are made from (the filter, the sort, the counts, the
//! columns' widths, the ruler's ticks) is worked out when they change, not
//! on every frame: a project has thousands of runs. The table itself, its
//! heads, filters and selection, is [`crate::grid`]'s, which Mixing's list
//! of the mixes shares.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use eframe::egui::{self, Align, FontId, Key, Layout, Rect, RichText, Sense, Ui};
use spline_airfoil_designer::project::{AirfoilKey, AlignTo, ProjectAirfoil, Run, Search};

use crate::app::App;
use crate::explorer::{Folders, Row};
use crate::i18n;
use crate::grid::{
    english_cells, hint, name_cell, row_fill, row_popup, scroll_pinned, tokens_kept, Cells, Draw, HeadAsked, List, Look, Move, RunInset, Spec, Texts, Value,
    Values, FILTER_MIN as LOG_FILTER_MIN, HEAD, HEAD_EXTRA, NOT_USED, ROW,
};
use crate::runs::{
    alignment, run_attention, search_attention, Attention, Cell, XAxis, AIRFOIL_COLUMN, ALIGNMENT_COLUMN, COLUMNS, CONTROL_POINTS_COLUMN, GROUPS,
    MAX_DEVIATION_COLUMN, NOT_FITTED_COLUMNS, RMS_DEVIATION_COLUMN, RUN_COLUMN,
};
use crate::theme::{size, typeface, Glyph, Palette};
use crate::widgets;

// The texts below are the English ones, as the tests find them; the window
// shows each in the user's language (`runlog.ftl`, the functions after them).

/// What the log says without a project, or without runs and an airfoil to
/// fit (Logbook section 7.4, Empty log).
#[allow(dead_code)]
pub const NO_PROJECT_HINT: &str = "Every fit is kept here as a run, to compare, reload and save as a project.";
/// What it says where the filters hide every run.
#[allow(dead_code)]
pub const NO_MATCH_HINT: &str = "No run matches these filters.";
/// The same, where the airfoils are rows (the Rows and the Columns views).
#[allow(dead_code)]
pub const NO_AIRFOIL_MATCH_HINT: &str = "No airfoil matches these filters.";
/// What the empty chart says.
#[allow(dead_code)]
pub const CHART_EMPTY_HINT: &str = "Each run is a point here. Fit the airfoil to plot the first.";
/// The chart's choices while it follows a sweep.
#[allow(dead_code)]
pub const SWEEP_CHART_TIP: &str = "The chart follows the sweep and returns to your columns when it ends";
/// F8 with no row that needs attention, and with none but the current.
#[allow(dead_code)]
pub const NO_ATTENTION: &str = "No run needs attention";
#[allow(dead_code)]
pub const NO_OTHER_ATTENTION: &str = "No other runs need attention";

/// [`NO_ATTENTION`] in the user's language (also the reason a menu item
/// gives for being off).
pub(crate) fn no_attention() -> &'static str {
    i18n::s("runlog-no-attention")
}

/// A column's name as the window shows it, in the user's language: in
/// heads, tokens, the clipboard's heads, the Shown columns menu and the
/// chart's axes. `COLUMNS[c].name` is its key (kept settings, Parquet,
/// filters), and stays English.
pub(crate) fn column_label(column: usize) -> &'static str {
    COLUMNS[column].label()
}

/// A column's tooltip as the window shows it ("" where it has none).
fn column_tip(column: usize) -> &'static str {
    COLUMNS[column].help()
}

/// The log's table.
pub(crate) static LOG: Spec = Spec {
    id: "log",
    store: "explorer",
    columns: COLUMNS.len(),
    key: |c| COLUMNS[c].name,
    label: column_label,
    help: column_tip,
    order: crate::runs::default_order,
    sort: (RUN_COLUMN, true),
    name_max: f32::INFINITY,
    compared: RMS_DEVIATION_COLUMN,
    plotted: true,
    texts: Texts {
        filter_hint: "runlog-filter-hint",
        filter_tip: "log-filter-field-tip",
        invert_tip: "runlog-invert-tip",
        not_tip: "runlog-token-not-tip",
        comparison_tip: "runlog-token-comparison-tip",
        unused: "runlog-not-used",
        unused_tip: "runlog-not-used-tip",
        reset_tip: "log-reset-columns-tip",
    },
};

/// The log's keyboard focus ([`Spec::focus`]).
pub(crate) fn table_focus() -> egui::Id {
    LOG.focus()
}

/// The head of a column of the log ([`Spec::head_id`]).
#[cfg(test)]
pub(crate) fn head_id(column: usize) -> egui::Id {
    LOG.head_id(column)
}

/// Whether the log showed its Columns view when it was last chosen:
/// "explorer/columns_view", or where that was never written,
/// "explorer/pivot", the key of the view's old name (Pivot), so a choice
/// made before the rename is kept.
pub(crate) fn kept_columns_view(store: &crate::store::Store) -> bool {
    store.bool("explorer/columns_view", store.bool("explorer/pivot", false))
}

/// A row of the run table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowKind {
    /// A run of its own.
    Run,
    /// A tolerance search, its runs shown below it when open.
    Search { open: bool },
    /// A run of an open search.
    InSearch,
    /// An airfoil, its runs and searches shown below it (in the Columns
    /// view, after it) when open; `runs`: it has runs to open to.
    Airfoil { open: bool, runs: bool },
}

impl RowKind {
    /// Whether the row opens and closes: a chevron before its Run cell.
    fn opens(self) -> bool {
        matches!(self, RowKind::Search { .. } | RowKind::Airfoil { runs: true, .. })
    }
}

/// The rows of the log and what is worked out from them, kept until what
/// they are made from changes.
pub(crate) struct Table {
    key: TableKey,
    list: List<Row>,
    kinds: Vec<RowKind>,
    /// How far each row stands in, in steps of `SEARCH_INDENT`: 1 for a
    /// fit of an open search or a run of an open airfoil, 2 for a fit of
    /// an open search of an open airfoil.
    depths: Vec<u8>,
    /// The rows are grouped by airfoil (the Rows and the Columns views).
    pub grouped: bool,
    /// Grouped: the airfoils shown, and those of the project.
    pub airfoils_shown: usize,
    pub airfoils_total: usize,
    /// The airfoil of each row.
    airfoils: Vec<AirfoilKey>,
    /// What each row's lamp says.
    pub(crate) lamps: Vec<Option<Attention>>,
    /// Runs that pass the filters, runs in all, and shown rows that missed.
    pub passed: usize,
    pub total: usize,
    pub missed: usize,
    /// A row opens and closes: the Run column has room for its chevron.
    has_chevrons: bool,
    /// An airfoil's row is open.
    airfoil_open: bool,
    /// The deepest a row stands in.
    max_depth: u8,
    /// What F8 walks, in table order: each row with an alert lamp, and
    /// after a closed row (a search's, an airfoil's) each row with one it
    /// opens to, as (place, 0 for the row or k for the k-th inside it,
    /// row, lamp).
    pub(crate) walk: Vec<(usize, usize, Row, Attention)>,
    /// Where each row inside a closed row would stand: the closed row's
    /// place and its own place below it, from 1.
    closed_fits: HashMap<Row, (usize, usize)>,
    /// The project the rows are of (when it was made) and its largest run
    /// number: runs past it in the next table are new.
    project: Option<String>,
    max_run: u32,
    /// In the Columns view: where each run's column begins and, last, where the last
    /// ends, for a font scale and the rows shown.
    lefts: RefCell<Option<((u32, Vec<usize>, bool), Rc<Vec<f32>>)>>,
}

impl std::ops::Deref for Table {
    type Target = List<Row>;

    fn deref(&self) -> &List<Row> {
        &self.list
    }
}

/// What the rows are made from.
#[derive(PartialEq)]
struct TableKey {
    stamp: u64,
    /// Airfoils, runs and searches (a change that was not stamped).
    counts: [usize; 3],
    filters: crate::runs::Filters,
    sort: (usize, bool),
    expanded: BTreeSet<u32>,
    /// Grouped by airfoil, and the airfoils open.
    grouped: bool,
    open_airfoils: BTreeSet<AirfoilKey>,
    /// The language its texts are in.
    locale: i18n::Locale,
}

/// The rows a closed row opens to, each with its lamp.
type ClosedFits = Vec<(Row, Option<Attention>)>;

/// The rows as built: [`App::build_rows`].
pub(crate) struct Built {
    pub rows: Vec<(Row, Cells)>,
    kinds: Vec<RowKind>,
    depths: Vec<u8>,
    airfoils: Vec<AirfoilKey>,
    lamps: Vec<Option<Attention>>,
    /// The rows inside closed rows that pass the filters, in the order the
    /// row lists them open: by the closed row's place, each with its lamp.
    closed: Vec<(usize, ClosedFits)>,
    passed: usize,
    total: usize,
    /// The runs of their own and searches shown that missed.
    missed: usize,
    grouped: bool,
    airfoils_total: usize,
    tokens: BTreeMap<usize, String>,
}

/// A row of the log as it is built: its row, cells, airfoil and lamp.
type Entry = (Row, Cells, AirfoilKey, Option<Attention>);

/// The Run cell of an airfoil's row: how many runs it has ("4 runs", "1
/// run"), sorted by that count, or "not fitted", as 0.
fn airfoil_run_cell(runs: usize) -> (Cell, String) {
    let text = if runs == 0 { i18n::t("runlog-not-fitted") } else { i18n::tf("runlog-rows-runs", &[("count", i18n::count(runs))]) };
    (Cell::Keyed(runs as f64, text.clone()), text)
}

/// The cells of an airfoil's row: its run count, its
/// name, what it is aligned to, and its best run's Max deviation and
/// Control points (`best`, that run's cells); every other cell blank, as it
/// sums its runs up.
fn airfoil_cells(runs: usize, name: &str, align: Option<AlignTo>, best: Option<&[(Cell, String)]>) -> Vec<(Cell, String)> {
    let mut cells = vec![(Cell::Blank, String::new()); COLUMNS.len()];
    cells[RUN_COLUMN] = airfoil_run_cell(runs);
    cells[AIRFOIL_COLUMN] = (Cell::Text(name.to_string()), name.to_string());
    cells[ALIGNMENT_COLUMN] = (alignment(align), AlignTo::label(align).to_string());
    if let Some(best) = best {
        for c in [MAX_DEVIATION_COLUMN, CONTROL_POINTS_COLUMN] {
            cells[c] = best[c].clone();
        }
    }
    cells
}

/// Each row's cells, made once for what the row is made of: the log's
/// rows, remade when a filter is typed, a sort chosen, a search opened or
/// a run added, take them from here rather than writing every number of
/// every run again; a run added or changed makes its own row's cells
/// alone. Forgotten when the decimal point changes.
#[derive(Default)]
pub(crate) struct RowCells {
    point: Option<(char, i18n::Locale)>,
    /// Each row's source, its cells, and in a language other than
    /// English what the filter's words match ([`crate::grid::filtered_cells`]).
    rows: HashMap<Row, (Source, Option<Cells>, Option<Cells>)>,
}

/// What a row's cells are made of, held weakly: the same allocation is the
/// same content. The project changes a run, search or airfoil only through
/// `Arc::make_mut`, which (as a weak reference is held here) moves the
/// changed one to another allocation, and no other is made where a held
/// one was: cells made of one allocation are made of what it holds.
pub(crate) enum Source {
    /// A run and its airfoil.
    Run(std::sync::Weak<Run>, Option<std::sync::Weak<ProjectAirfoil>>),
    /// A search, the fit it shows and its airfoil.
    Search(std::sync::Weak<Search>, Option<std::sync::Weak<Run>>, Option<std::sync::Weak<ProjectAirfoil>>),
    /// An airfoil, how many runs it has and its best.
    Airfoil(std::sync::Weak<ProjectAirfoil>, usize, Option<std::sync::Weak<Run>>),
}

/// A weak reference to `arc`.
fn weak<T>(arc: &std::sync::Arc<T>) -> std::sync::Weak<T> {
    std::sync::Arc::downgrade(arc)
}

/// Whether `held` refers to `arc`'s allocation.
fn is_of<T>(held: &std::sync::Weak<T>, arc: &std::sync::Arc<T>) -> bool {
    std::ptr::eq(held.as_ptr(), std::sync::Arc::as_ptr(arc))
}

/// The same of what may be none (both none, too).
fn same<T>(held: &Option<std::sync::Weak<T>>, arc: Option<&std::sync::Arc<T>>) -> bool {
    match (held, arc) {
        (Some(w), Some(a)) => is_of(w, a),
        (None, None) => true,
        _ => false,
    }
}

/// What a row's cells are made of, as the project holds it now.
#[derive(Clone, Copy)]
pub(crate) enum Made<'a> {
    Run(&'a std::sync::Arc<Run>, Option<&'a std::sync::Arc<ProjectAirfoil>>),
    Search(&'a std::sync::Arc<Search>, Option<&'a std::sync::Arc<Run>>, Option<&'a std::sync::Arc<ProjectAirfoil>>),
    Airfoil(&'a std::sync::Arc<ProjectAirfoil>, usize, Option<&'a std::sync::Arc<Run>>),
}

impl Made<'_> {
    /// Whether `source` is what this is made of.
    fn is(&self, source: &Source) -> bool {
        match (self, source) {
            (Made::Run(r, a), Source::Run(sr, sa)) => is_of(sr, r) && same(sa, *a),
            (Made::Search(s, r, a), Source::Search(ss, sr, sa)) => is_of(ss, s) && same(sr, *r) && same(sa, *a),
            (Made::Airfoil(a, n, b), Source::Airfoil(sa, sn, sb)) => is_of(sa, a) && n == sn && same(sb, *b),
            _ => false,
        }
    }

    fn source(&self) -> Source {
        match *self {
            Made::Run(r, a) => Source::Run(weak(r), a.map(weak)),
            Made::Search(s, r, a) => Source::Search(weak(s), r.map(weak), a.map(weak)),
            Made::Airfoil(a, n, b) => Source::Airfoil(weak(a), n, b.map(weak)),
        }
    }
}

impl Source {
    /// Whether what it was made of is still held by the project (or a
    /// deletion that can be restored).
    fn alive(&self) -> bool {
        match self {
            Source::Run(r, _) => r.strong_count() > 0,
            Source::Search(s, _, _) => s.strong_count() > 0,
            Source::Airfoil(a, _, _) => a.strong_count() > 0,
        }
    }
}

impl RowCells {
    /// Forgets the cells written with another decimal point, or in
    /// another language.
    pub(crate) fn keep_for_point(&mut self) {
        let point = (spline_airfoil_designer::formatting::decimal_point(), i18n::active());
        if self.point != Some(point) {
            self.point = Some(point);
            self.rows.clear();
        }
    }

    /// The cells of `row`, made of `made` by `make` where they were not yet.
    pub(crate) fn of(&mut self, row: Row, made: Made, make: impl Fn() -> Vec<(Cell, String)>) -> Cells {
        self.of_some(row, made, || Some(make())).expect("made")
    }

    /// The cells of `row` where it has some, made of `made` by `make` where
    /// they were not yet (in another language than English, made in
    /// English too, for the filter: [`Self::filtered`]).
    fn of_some(&mut self, row: Row, made: Made, make: impl Fn() -> Option<Vec<(Cell, String)>>) -> Option<Cells> {
        if let Some((_, cells, _)) = self.rows.get(&row).filter(|(source, _, _)| made.is(source)) {
            return cells.clone();
        }
        let cells = make().map(Rc::new);
        let english = cells.as_ref().and_then(|shown| english_cells(shown, &make));
        self.rows.insert(row, (made.source(), cells.clone(), english));
        cells
    }

    /// What the filter matches of `row`, whose cells (made here) are
    /// `shown`: those, and in another language than English the English
    /// texts that differ ([`crate::grid::filtered_cells`]).
    pub(crate) fn filtered(&self, row: Row, shown: &Cells) -> Cells {
        self.rows
            .get(&row)
            .filter(|(_, cells, _)| cells.as_ref().is_some_and(|c| Rc::ptr_eq(c, shown)))
            .and_then(|(_, _, english)| english.clone())
            .unwrap_or_else(|| shown.clone())
    }

    /// Runs that moved to another allocation unchanged in what the log
    /// shows (`moved`: where each was, and it): the cells made of them stay.
    pub(crate) fn moved(&mut self, moved: &[(*const Run, std::sync::Arc<Run>)]) {
        if moved.is_empty() {
            return;
        }
        let to: HashMap<*const Run, &std::sync::Arc<Run>> = moved.iter().map(|(was, run)| (*was, run)).collect();
        let repoint = |held: &mut std::sync::Weak<Run>| {
            if let Some(run) = to.get(&held.as_ptr()) {
                *held = weak(run);
            }
        };
        for (source, _, _) in self.rows.values_mut() {
            match source {
                Source::Run(run, _) | Source::Search(_, Some(run), _) | Source::Airfoil(_, _, Some(run)) => repoint(run),
                Source::Search(_, None, _) | Source::Airfoil(_, _, None) => {}
            }
        }
    }

    /// Forgets the rows of runs, searches and airfoils that are no more,
    /// where it holds more rows than the project has (`rows`).
    fn prune(&mut self, rows: usize) {
        if self.rows.len() > rows {
            self.rows.retain(|_, (source, _, _)| source.alive());
        }
    }
}

/// What the row menu's item chosen does.
#[derive(Debug, Clone, Copy, PartialEq)]
enum RowAction {
    Load,
    Compare,
    Copy,
    Delete,
    /// Adjust mix: the row's mix run opened in Mixing.
    Adjust(u32),
    /// Mix selected airfoils.
    MixSelected,
}

/// What a box in the chart round no run says.
#[allow(dead_code)]
pub const NO_RUN_IN_BOX: &str = "No run is inside the box: the selection stays";

/// Rows as the statuses count them: "3 runs", "2 runs and 1 search",
/// "2 airfoils".
pub(crate) fn rows_words(rows: &BTreeSet<Row>) -> String {
    rows_said(rows, false)
}

/// The same, `inside` as what something is in ("in 3 airfoils": German
/// has it in the dative).
fn rows_said(rows: &BTreeSet<Row>, inside: bool) -> String {
    let count = |kind: fn(&Row) -> bool| rows.iter().filter(|r| kind(r)).count();
    let runs = count(|r| matches!(r, Row::Run(_)));
    let searches = count(|r| matches!(r, Row::Search(_)));
    let airfoils = count(|r| matches!(r, Row::Airfoil(_)));
    let ids = if inside {
        ["runlog-rows-runs-in", "runlog-rows-airfoils-in", "runlog-rows-searches-in"]
    } else {
        ["runlog-rows-runs", "runlog-rows-airfoils", "runlog-rows-searches"]
    };
    let mut parts: Vec<String> =
        [(airfoils, ids[1]), (searches, ids[2])].into_iter().filter(|(n, _)| *n > 0).map(|(n, id)| i18n::tf(id, &[("count", i18n::count(n))])).collect();
    if runs > 0 || parts.is_empty() {
        parts.insert(0, i18n::tf(ids[0], &[("count", i18n::count(runs))]));
    }
    i18n::and_list(&parts)
}

/// What the round button says of the new runs past the view's end (its
/// tooltip, and its name for a screen reader), of the rows that hold them
/// (a run's own, or a closed search's or airfoil's, with how many are
/// inside): "248 new runs below. Ctrl+End shows them"; "12 new runs below,
/// in 3 airfoils. ..."; "14 new runs below, 12 of them in 3 airfoils.
/// ...". In the Columns view they are "to the right".
pub(crate) fn new_runs_text(unseen: &BTreeMap<Row, usize>, columns: bool) -> String {
    let runs: usize = unseen.values().sum();
    let closed: BTreeSet<Row> = unseen.keys().copied().filter(|r| !matches!(r, Row::Run(_))).collect();
    let inside: usize = closed.iter().map(|r| unseen[r]).sum();
    let id = match (inside, columns) {
        (0, false) => "runlog-new-runs-below",
        (0, true) => "runlog-new-runs-right",
        (n, false) if n == runs => "runlog-new-runs-below-in",
        (n, true) if n == runs => "runlog-new-runs-right-in",
        (_, false) => "runlog-new-runs-below-some-in",
        (_, true) => "runlog-new-runs-right-some-in",
    };
    let rows = rows_said(&closed, true);
    i18n::tf(id, &[("count", i18n::count(runs)), ("inside", i18n::count(inside)), ("rows", rows.into())])
}

/// The round button's tooltip, and its name for a screen reader, where no
/// new runs are past the view's end (`new_runs_text` says those).
#[allow(dead_code)]
pub const FOLLOW_TIP: &str = "Show the newest run and follow the runs as they are added";

/// What the log says where its rows end, if anything ([`App::empty_log`]).
#[derive(Clone, PartialEq)]
enum Empty {
    /// No project, or no runs and no airfoil: [`NO_PROJECT_HINT`].
    NoProject,
    /// No runs yet, with an airfoil to fit (its name).
    Fit(String),
    /// The filters hide every run: [`NO_MATCH_HINT`].
    NoMatch,
    /// They hide every airfoil: [`NO_AIRFOIL_MATCH_HINT`].
    NoAirfoilMatch,
    /// The chart has no point to draw.
    NoValues,
    ChartEmpty,
}

impl Empty {
    /// Its sentence in the user's language.
    fn text(&self) -> String {
        match self {
            Empty::NoProject => i18n::t("runlog-no-project-hint"),
            Empty::Fit(name) => i18n::tf("runlog-fit-to-see-run", &[("name", name.as_str().into())]),
            Empty::NoMatch => i18n::t("runlog-no-match-hint"),
            Empty::NoAirfoilMatch => i18n::t("runlog-no-airfoil-match-hint"),
            Empty::NoValues => i18n::t("runlog-chart-no-values"),
            Empty::ChartEmpty => i18n::t("runlog-chart-empty-hint"),
        }
    }

    /// Filters hide the rows: a button clears them.
    fn filtered(&self) -> bool {
        matches!(self, Empty::NoMatch | Empty::NoAirfoilMatch)
    }
}

/// Whether the log follows the runs a batch of fits adds one after another
/// (a sweep, Fit all airfoils), as a chat follows its answer while it is
/// written.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Following {
    /// No batch runs: new runs leave the view where it is.
    #[default]
    Off,
    /// Each new run's row is brought into view as it is added.
    On,
    /// The user scrolled away from the newest run: the view stays where they
    /// put it, and the round button at the foot brings it back.
    Away,
}

/// The log following a batch's runs (Logbook section 7.4, While fitting):
/// on as the batch starts; away once the user scrolls the newest run's row
/// out of view; on again when they scroll it back into view (to the end,
/// where new runs are listed last) or press the round button; off once the
/// batch has ended and its last run is in view.
#[derive(Debug, Default)]
pub(crate) struct Follow {
    pub(crate) state: Following,
    /// The run added last.
    pub(crate) newest: Option<u32>,
    /// Its row is to be brought into view the next time the runs are drawn.
    pending: bool,
    /// The batch ended: following ends once the runs have been drawn.
    ending: bool,
    /// The view the runs were drawn in last (the Columns view or not), how
    /// far along the runs it was scrolled (a change the log did not make is
    /// the user's) and how long the runs were.
    last: Option<(bool, f32, f32)>,
    /// The newest run's row was in view as last drawn.
    #[cfg(test)]
    pub(crate) newest_shown: bool,
}

impl Follow {
    /// A batch starts: its runs are followed.
    pub(crate) fn start(&mut self) {
        *self = Follow { state: Following::On, last: self.last, ..Follow::default() };
    }

    /// A batch added `run` (or put it in an earlier run's place).
    pub(crate) fn added(&mut self, run: u32) {
        if self.state != Following::Off {
            self.newest = Some(run);
            self.pending = true;
        }
    }

    /// The batch ended: a last run still to show is shown, then following
    /// ends.
    pub(crate) fn end(&mut self) {
        if self.state == Following::On && self.pending {
            self.ending = true;
        } else {
            self.state = Following::Off;
            self.pending = false;
        }
    }

    /// Whether a batch's runs are being followed (or were, until the user
    /// scrolled away).
    pub(crate) fn active(&self) -> bool {
        self.state != Following::Off
    }

    /// The round button: the newest run in view again, and followed.
    pub(crate) fn resume(&mut self) {
        if self.state != Following::Off {
            self.state = Following::On;
            self.pending = self.newest.is_some();
        }
    }

    /// Whether the newest run's row is to be brought into view now, the
    /// runs `length` long in the view `columns`: it is followed and has not
    /// been yet. Not while the runs are longer than they were drawn last:
    /// a scroll area takes an offset past the length it last had for a pull
    /// past its end, and springs back from it; the next frame brings it.
    fn take_pending(&mut self, ui: &Ui, columns: bool, length: f32) -> bool {
        if self.state != Following::On {
            self.pending = false;
        }
        if !self.pending {
            return false;
        }
        if !self.last.is_some_and(|(c, _, was)| c == columns && length <= was + 0.5) {
            ui.ctx().request_repaint();
            return false;
        }
        self.pending = false;
        true
    }

    /// Where the view drawn as `columns` was scrolled to, as last drawn.
    fn offset(&self, columns: bool) -> Option<f32> {
        self.last.filter(|(c, _, _)| *c == columns).map(|(_, at, _)| at)
    }

    /// The log scrolls the view drawn as `columns` to `at` itself, to keep
    /// its rows in place ([`App::kept_offset`]): no scroll of the user's.
    fn kept_at(&mut self, columns: bool, to: f32) {
        if let Some((c, at, _)) = self.last.as_mut().filter(|(c, _, _)| *c == columns) {
            (*c, *at) = (columns, to);
        }
    }

    /// The runs were drawn scrolled to `at`; `ours` where the log scrolled
    /// them itself. A scroll of the user's (the wheel, the scroll bar or
    /// ruler, the keys, a row revealed) follows the newest run where it
    /// leaves its row in view and stops following where it does not.
    fn drawn(&mut self, columns: bool, at: f32, length: f32, ours: bool, newest_in_view: bool) {
        let moved = !ours && self.offset(columns).is_some_and(|was| (was - at).abs() > 0.5);
        if moved && self.state != Following::Off {
            self.state = if newest_in_view { Following::On } else { Following::Away };
        }
        self.last = Some((columns, at, length));
        #[cfg(test)]
        {
            self.newest_shown = newest_in_view;
        }
    }

    /// The end of a frame of the log, its runs `listed` as rows or columns
    /// (not in the chart, which follows by its range): a batch that ended
    /// stops being followed once its last run is in view.
    pub(crate) fn frame_done(&mut self, listed: bool) {
        if !listed {
            self.pending = false;
        }
        if self.ending && !self.pending {
            self.ending = false;
            self.state = Following::Off;
            self.pending = false;
        }
    }
}

/// The runs as the Rows or the Columns view drew them last, to keep the
/// rows in view at their place once the table has others
/// ([`App::kept_offset`]).
pub(crate) struct Drawn {
    table: Rc<Table>,
    columns: bool,
    /// In the Columns view: where each run's column begins and the last ends.
    lefts: Option<Rc<Vec<f32>>>,
    /// How far along the runs it was scrolled, and how much of them it showed.
    at: f32,
    view: f32,
}

#[cfg(test)]
impl Drawn {
    /// Where run `i` begins along the runs, and on the screen from the
    /// view's start.
    pub(crate) fn start(&self, i: usize) -> f32 {
        extent(self.lefts.as_ref().map(|l| l.as_slice()), i).0
    }

    pub(crate) fn place(&self, i: usize) -> f32 {
        self.start(i) - self.at
    }

    pub(crate) fn view(&self) -> f32 {
        self.view
    }
}

/// Where run `i` begins and ends along the runs: a row each, or columns at
/// `lefts`.
fn extent(lefts: Option<&[f32]>, i: usize) -> (f32, f32) {
    match lefts {
        Some(lefts) => (lefts[i], lefts[i + 1]),
        None => (i as f32 * ROW, (i + 1) as f32 * ROW),
    }
}

/// How far to scroll with rows that were in a view `view` long and stand
/// elsewhere now (each where it was and is, as `extent`s): so that as many
/// of them as can be are in view still, the first of them at its place
/// where that leaves a choice. A row that moved away from the others (an
/// airfoil sorted by its run count, with a run more) does not take the view
/// along, and a row that came between them moves those after it.
fn shift_keeping(rows: &[((f32, f32), (f32, f32))], at: f32, view: f32) -> Option<f32> {
    let mut best: Option<(usize, f32)> = None;
    for &((was, _), (is, _)) in rows {
        let to = at + is - was;
        let kept = rows.iter().filter(|(_, (start, end))| *end > to + 0.5 && *start < to + view - 0.5).count();
        if best.is_none_or(|(most, _)| kept > most) {
            best = Some((kept, is - was));
        }
    }
    best.map(|(_, shift)| shift)
}

/// The offset that brings `start..start + len` into a view `view` long
/// scrolled to `at`, with `margin` beside it where there is room: as little
/// a move as does it (none where it is in view), and from an unknown place,
/// to show it last. Within `0..content - view`.
fn into_view(start: f32, len: f32, margin: f32, at: Option<f32>, view: f32, content: f32) -> f32 {
    let end = start + len + margin - view;
    let to = match at {
        Some(at) if start < at => start - margin,
        Some(at) if start + len > at + view => end,
        Some(at) => at,
        None => end,
    };
    to.clamp(0.0, (content - view).max(0.0))
}

impl App {
    /// The rows of the log in table order, with their cells, and what the
    /// count and the tokens say. The runs of their own and the tolerance
    /// searches that pass the filters, sorted; below an open search, its
    /// runs that pass the filters, sorted the same way. A search shows when
    /// it or one of its runs passes the filters. Grouped by airfoil (the
    /// Rows and the Columns views,
    /// [`crate::explorer::ExplorerState::grouped`]), a row an airfoil,
    /// sorted by its own cells, and below an open one those rows of its
    /// airfoil; an airfoil shows when one of its rows does, or, without
    /// runs, when its name passes the filters.
    pub(crate) fn build_rows(&self) -> Built {
        let filters = &self.explorer.grid.filters;
        let matcher = self.explorer.grid.matcher(None);
        let mut own: Vec<Entry> = Vec::new();
        let mut fits: BTreeMap<u32, Vec<(Entry, bool)>> = BTreeMap::new();
        let mut passed = 0;
        // Every text of each filtered column, for its token.
        let mut values: BTreeMap<usize, BTreeSet<String>> = filters.excluded.keys().map(|c| (*c, BTreeSet::new())).collect();
        let mut note = |cells: &[(Cell, String)]| {
            for (c, all) in values.iter_mut() {
                all.insert(cells[*c].1.clone());
            }
        };
        // Each row's cells are made once (`RowCells`): a filter typed, a
        // sort or a run added only matches and orders them.
        let mut made = self.explorer.row_cells.borrow_mut();
        made.keep_for_point();
        made.prune(self.projects.runs().len() + self.projects.searches().len() + self.projects.airfoils().len());
        for r in self.projects.runs() {
            let cells = self.run_row_cells(&mut made, r);
            note(&cells);
            let shows = matcher.shows(&made.filtered(Row::Run(r.number), &cells));
            passed += usize::from(shows);
            let entry = (Row::Run(r.number), cells, r.airfoil, run_attention(r));
            match r.search {
                None if shows => own.push(entry),
                None => {}
                Some(s) => fits.entry(s).or_default().push((entry, shows)),
            }
        }
        for s in self.projects.searches() {
            let Some(cells) = self.search_row_cells(&mut made, s) else { continue };
            note(&cells);
            let any = fits.get(&s.number).is_some_and(|f| f.iter().any(|(_, shows)| *shows));
            if any || matcher.shows(&made.filtered(Row::Search(s.number), &cells)) {
                own.push((Row::Search(s.number), cells, s.airfoil, search_attention(s)));
            }
        }
        self.explorer.grid.sort_rows(&mut own, |e| &e.1);
        let grouped = self.explorer.grouped();
        let mut built = Built {
            rows: Vec::new(),
            kinds: Vec::new(),
            depths: Vec::new(),
            airfoils: Vec::new(),
            lamps: Vec::new(),
            closed: Vec::new(),
            passed,
            total: self.projects.runs().len(),
            missed: own.iter().filter(|e| e.3 == Some(Attention::Missed)).count(),
            grouped,
            airfoils_total: self.projects.airfoils().len(),
            tokens: BTreeMap::new(),
        };
        // A row and, open, those inside it (closed, where they would
        // stand, for F8).
        let push = |built: &mut Built, (id, cells, airfoil, lamp): Entry, kind: RowKind, depth: u8| {
            built.kinds.push(kind);
            built.depths.push(depth);
            built.rows.push((id, cells));
            built.airfoils.push(airfoil);
            built.lamps.push(lamp);
        };
        // A run's or search's row at `depth`, its search's fits under it.
        let mut place_entry = |built: &mut Built, entry: Entry, depth: u8, closed: Option<&mut ClosedFits>| {
            let id = entry.0;
            let open = id.search().is_some_and(|s| self.explorer.expanded.contains(&s));
            let lamp = entry.3;
            let kind = if id.search().is_some() { RowKind::Search { open } } else { RowKind::Run };
            let mut inside: Vec<(Entry, bool)> = id.search().and_then(|s| fits.remove(&s)).unwrap_or_default().into_iter().filter(|(_, shows)| *shows).collect();
            self.explorer.grid.sort_rows(&mut inside, |e| &e.0 .1);
            match closed {
                // Inside a closed airfoil: the row and its fits, in order.
                Some(list) => {
                    list.push((id, lamp));
                    list.extend(inside.into_iter().map(|((id, _, _, lamp), _)| (id, lamp)));
                }
                None => {
                    push(built, entry, kind, depth);
                    if open {
                        for (fit, _) in inside {
                            push(built, fit, RowKind::InSearch, depth + 1);
                        }
                    } else if !inside.is_empty() {
                        built.closed.push((built.rows.len() - 1, inside.into_iter().map(|((id, _, _, lamp), _)| (id, lamp)).collect()));
                    }
                }
            }
        };
        if grouped {
            let mut by_airfoil: BTreeMap<AirfoilKey, Vec<Entry>> = BTreeMap::new();
            for entry in own {
                by_airfoil.entry(entry.2).or_default().push(entry);
            }
            // Each airfoil's runs, in one pass (a library holds thousands).
            let mut runs_of: HashMap<AirfoilKey, Vec<&std::sync::Arc<Run>>> = HashMap::new();
            for r in self.projects.runs() {
                runs_of.entry(r.airfoil).or_default().push(r);
            }
            let mut airfoils: Vec<(Entry, Vec<Entry>, bool)> = Vec::new();
            for a in self.projects.airfoils() {
                let of = runs_of.remove(&a.key).unwrap_or_default();
                let runs = of.len();
                let inside = by_airfoil.remove(&a.key).unwrap_or_default();
                let facts = crate::runs::Of::airfoil(Some(a));
                let name = facts.name;
                let best = crate::explorer::best_run(of.iter().map(|r| &***r));
                let best_arc = best.and_then(|b| of.iter().copied().find(|r| std::ptr::eq(&***r, b)));
                let cells = made.of(Row::Airfoil(a.key), Made::Airfoil(a, runs, best_arc), || {
                    airfoil_cells(runs, name, a.align, best.map(|r| crate::runs::row(r, facts)).as_deref())
                });
                // With runs, it shows for its rows that show; without, for
                // its name and alignment: the words of the text and those
                // columns' filters, whose tokens count them among the
                // values.
                let shows = if runs > 0 {
                    !inside.is_empty()
                } else {
                    for c in NOT_FITTED_COLUMNS {
                        if let Some(all) = values.get_mut(&c) {
                            all.insert(cells[c].1.clone());
                        }
                    }
                    matcher.shows_not_fitted(&made.filtered(Row::Airfoil(a.key), &cells))
                };
                if shows {
                    airfoils.push(((Row::Airfoil(a.key), cells, a.key, best.and_then(run_attention)), inside, runs > 0));
                }
            }
            self.explorer.grid.sort_rows(&mut airfoils, |e| &e.0 .1);
            for (entry, inside, has_runs) in airfoils {
                let key = entry.2;
                let open = has_runs && self.explorer.open_airfoils.contains(&key);
                push(&mut built, entry, RowKind::Airfoil { open, runs: has_runs }, 0);
                let at = built.rows.len() - 1;
                let mut closed = ClosedFits::new();
                for e in inside {
                    place_entry(&mut built, e, 1, (!open).then_some(&mut closed));
                }
                if !closed.is_empty() {
                    built.closed.push((at, closed));
                }
            }
        } else {
            for entry in own {
                place_entry(&mut built, entry, 0, None);
            }
        }
        built.tokens = self.explorer.grid.column_tokens(&values);
        built
    }

    /// The cells of a run's row, from `made` where they were made of the run
    /// and its airfoil as they are.
    pub(crate) fn run_row_cells(&self, made: &mut RowCells, run: &std::sync::Arc<Run>) -> Cells {
        let airfoil = self.projects.airfoil_arc(run.airfoil);
        made.of(Row::Run(run.number), Made::Run(run, airfoil), || crate::runs::row(run, crate::runs::Of::airfoil(airfoil.map(|a| &**a))))
    }

    /// The cells of a search's row (none where it has no fit), from `made`
    /// where they were made of the search, its fit and airfoil as they are.
    pub(crate) fn search_row_cells(&self, made: &mut RowCells, search: &std::sync::Arc<Search>) -> Option<Cells> {
        let result = self.projects.search_result_arc(search);
        let airfoil = result.and_then(|r| self.projects.airfoil_arc(r.airfoil));
        made.of_some(Row::Search(search.number), Made::Search(search, result, airfoil), || self.search_cells(search))
    }

    /// The log's rows ([`Self::build_rows`]) and what is worked out from
    /// them, made anew only when the project, the filters, the sorting or
    /// the open searches changed.
    /// The run whose settings Enter in the log and Fit > Load settings
    /// load: the shown run's row where the log lists it (a closed search's,
    /// for its fit), else the one run selected.
    pub(crate) fn settings_row(&mut self) -> Option<Row> {
        let table = self.table();
        self.settings_row_in(|row| table.places.contains_key(&row))
    }

    /// The same, with `listed` saying which rows the log lists.
    fn settings_row_in(&self, listed: impl Fn(Row) -> bool) -> Option<Row> {
        let shown = self.projects.shown_run.and_then(|n| {
            let row = Row::Run(n);
            if listed(row) {
                return Some(row);
            }
            let search = Row::Search(self.projects.run(n)?.search?);
            listed(search).then_some(search)
        });
        let one = (self.projects.selected.len() == 1).then(|| *self.projects.selected.iter().next().unwrap());
        shown.or(one)
    }

    pub(crate) fn table(&mut self) -> Rc<Table> {
        let key = TableKey {
            stamp: self.projects.stamp,
            counts: [self.projects.airfoils().len(), self.projects.runs().len(), self.projects.searches().len()],
            filters: self.explorer.grid.filters.clone(),
            sort: self.explorer.grid.sort,
            expanded: self.explorer.expanded.clone(),
            grouped: self.explorer.grouped(),
            open_airfoils: if self.explorer.grouped() { self.explorer.open_airfoils.clone() } else { BTreeSet::new() },
            locale: i18n::active(),
        };
        if let Some(table) = self.explorer.table.as_ref().filter(|t| t.key == key) {
            return table.clone();
        }
        // Another language: the runs plot's axes and tooltips are said anew.
        if self.explorer.table.as_ref().is_some_and(|t| t.key.locale != key.locale) {
            self.explorer.forget_points();
            self.refresh_comparison();
        }
        let _s = crate::perf::span("table.rebuild");
        let build_span = crate::perf::span("table.build_rows");
        let built = self.build_rows();
        drop(build_span);
        let derive_span = crate::perf::span("table.derive");
        let project = self.projects.file.as_ref().map(|f| f.created.clone());
        let max_run = self.projects.runs().iter().map(|r| r.number).max().unwrap_or(0);
        // (An airfoil's row, blank but for what sums its runs up, is not
        // compared.)
        let mut list = List::new(&LOG, built.rows, built.tokens, |row| !matches!(row, Row::Airfoil(_)));
        let order = &list.order;
        // An airfoil's row wears its best run's lamp, but F8 goes to the
        // run itself.
        let alert = |i: usize| built.lamps[i].filter(|l| l.alert() && !matches!(order[i], Row::Airfoil(_)));
        // F8's walk: the rows with an alert lamp, and below a closed row
        // (a search's, an airfoil's) those inside it with one, where
        // opening it shows them.
        let mut closed_fits = HashMap::new();
        let mut inside: HashMap<usize, Vec<(usize, Row, Attention)>> = HashMap::new();
        for (place, fits) in &built.closed {
            for (k, (row, lamp)) in fits.iter().enumerate() {
                closed_fits.insert(*row, (*place, k + 1));
                if let Some(lamp) = lamp.filter(|l| l.alert()) {
                    inside.entry(*place).or_default().push((k + 1, *row, lamp));
                }
            }
        }
        let mut walk = Vec::new();
        for i in 0..order.len() {
            if let Some(lamp) = alert(i) {
                walk.push((i, 0, order[i], lamp));
            }
            for &(k, row, lamp) in inside.get(&i).into_iter().flatten() {
                walk.push((i, k, row, lamp));
            }
        }
        // The ruler ticks every row F8 stops at or inside: a closed row
        // once for all that need attention inside it.
        list.attention = walk.iter().map(|w| w.0).collect();
        list.attention.dedup();
        let table = Rc::new(Table {
            key,
            has_chevrons: built.kinds.iter().any(|k| k.opens()),
            airfoil_open: built.kinds.iter().any(|k| matches!(k, RowKind::Airfoil { open: true, .. })),
            max_depth: built.depths.iter().copied().max().unwrap_or(0),
            grouped: built.grouped,
            airfoils_shown: built.kinds.iter().filter(|k| matches!(k, RowKind::Airfoil { .. })).count(),
            airfoils_total: built.airfoils_total,
            depths: built.depths,
            list,
            kinds: built.kinds,
            airfoils: built.airfoils,
            lamps: built.lamps,
            passed: built.passed,
            total: built.total,
            missed: built.missed,
            walk,
            closed_fits,
            project,
            max_run,
            lefts: Default::default(),
        });
        drop(derive_span);
        let _unseen = crate::perf::span("table.unseen");
        // Runs appended to the project's: the view keeps its place, and
        // those below it are counted by its round button, each at the row that
        // lists it, or else at the closed row it is inside (its search's,
        // its airfoil's). Not a batch's runs while the log follows them:
        // each is brought into view as it comes (a frame later where the
        // runs grew), so the button would flash up for a frame.
        match self.explorer.table.as_ref() {
            Some(old) if old.project == table.project && table.max_run > old.max_run && self.explorer.follow.state == Following::On => {}
            Some(old) if old.project == table.project && table.max_run > old.max_run => {
                for r in self.projects.runs().iter().filter(|r| r.number > old.max_run) {
                    let rows = [Some(Row::Run(r.number)), r.search.map(Row::Search), Some(Row::Airfoil(r.airfoil))];
                    if let Some(row) = rows.into_iter().flatten().find(|row| table.places.contains_key(row)) {
                        *self.explorer.unseen.entry(row).or_default() += 1;
                    }
                }
            }
            Some(old) if old.project == table.project => {}
            _ => self.explorer.unseen.clear(),
        }
        self.explorer.table = Some(table.clone());
        table
    }

    /// F8 and Shift+F8: the next (or previous) run with an alert lamp
    /// after the current row, wrapping, selected, shown and brought into
    /// view; a fit inside a closed search counts where it would stand, and
    /// its search opens to show it. With none, the status line says so;
    /// else it says what the run needs, with its lamp.
    pub(crate) fn next_attention(&mut self, forward: bool) {
        let table = self.table();
        if table.walk.is_empty() {
            self.set_status(no_attention());
            return;
        }
        let at = |row: Row| table.places.get(&row).map(|&i| (i, 0)).or_else(|| table.closed_fits.get(&row).copied());
        let shown = self.projects.shown_run.map(Row::Run);
        let from = self.explorer.grid.current.and_then(at).or_else(|| shown.and_then(at));
        let others: Vec<&(usize, usize, Row, Attention)> = table.walk.iter().filter(|w| Some((w.0, w.1)) != from).collect();
        let next = match (forward, from) {
            (true, Some(f)) => others.iter().find(|w| (w.0, w.1) > f).or(others.first()),
            (false, Some(f)) => others.iter().rev().find(|w| (w.0, w.1) < f).or(others.last()),
            (true, None) => others.first(),
            (false, None) => others.last(),
        };
        let Some(&&(place, sub, row, lamp)) = next else {
            self.set_status(i18n::s("runlog-no-other-attention"));
            return;
        };
        // Inside a closed row: the rows it stands in open.
        if sub > 0 {
            self.open_to(row);
        }
        self.select_run(row);
        self.explorer.grid.reveal = true;
        // What it needs, and where it stands among them.
        let what = match (row, lamp) {
            (Row::Search(s), Attention::Missed) => i18n::tf("runlog-search-missed", &[("search", s.into())]),
            (Row::Search(s), _) => i18n::tf("runlog-search-attention", &[("search", s.into())]),
            (Row::Run(n), Attention::Missed) => i18n::tf("runlog-run-missed", &[("run", n.into())]),
            (Row::Run(n), Attention::NotConverged) => i18n::tf("runlog-run-not-converged", &[("run", n.into())]),
            (Row::Run(n), Attention::Failed) => i18n::tf("runlog-run-failed", &[("run", n.into())]),
            (Row::Run(n), _) => i18n::tf("runlog-run-attention", &[("run", n.into())]),
            (Row::Airfoil(_), _) => i18n::t("runlog-airfoil-attention"),
        };
        let number = table.walk.iter().position(|w| (w.0, w.1) == (place, sub)).map_or(0, |k| k + 1);
        if !self.fitting() {
            let text = i18n::tf("runlog-attention-place", &[("what", what.into()), ("number", number.into()), ("total", table.walk.len().into())]);
            self.say_kind(text, crate::messages::Kind::Problem(lamp.glyph()));
        }
    }

    /// Whether any run of the log has an alert lamp, a fit inside a closed
    /// search too.
    pub(crate) fn has_attention(&mut self) -> bool {
        !self.table().walk.is_empty()
    }

    /// The row of the shown run: its own, or the nearest row listed that
    /// it stands inside: the closed search it is a fit of, or its closed
    /// airfoil's. With no run shown, the shown airfoil's row.
    pub(crate) fn shown_place(&self, table: &Table) -> Option<usize> {
        let at = |row: Row| table.places.get(&row).copied();
        let Some(number) = self.projects.shown_run else {
            return self.projects.current.filter(|_| table.grouped).and_then(|k| at(Row::Airfoil(k)));
        };
        let run = self.projects.run(number);
        at(Row::Run(number))
            .or_else(|| at(Row::Search(run?.search?)))
            .or_else(|| at(Row::Airfoil(run?.airfoil)))
    }

    /// The row of the run a batch added last: its own, or the nearest row
    /// listed that holds it (its closed search's, its airfoil's).
    fn newest_place(&self, table: &Table) -> Option<usize> {
        let number = self.explorer.follow.newest.filter(|_| self.explorer.follow.active())?;
        self.place_holding(table, Row::Run(number))
    }

    /// The place of `row`, or of the nearest row listed that holds it (a
    /// fit's closed search, a run's or search's closed airfoil).
    fn place_holding(&self, table: &Table, row: Row) -> Option<usize> {
        let (search, airfoil) = match row {
            Row::Run(n) => self.projects.run(n).map_or((None, None), |r| (r.search, Some(r.airfoil))),
            Row::Search(s) => (None, self.projects.search(s).map(|s| s.airfoil)),
            Row::Airfoil(_) => (None, None),
        };
        [Some(row), search.map(Row::Search), airfoil.map(Row::Airfoil)].into_iter().flatten().find_map(|row| table.places.get(&row).copied())
    }

    /// Where the runs `length` long are to be scrolled so that those in
    /// view stay where they are on the screen, the table having others than
    /// when they were drawn last: runs added (a batch's, the user scrolled
    /// away from them) or removed, folders opened or closed (the one the
    /// user opened stays under the pointer, else the first row in view).
    /// None where it has not changed, or the view is not to hold still: the
    /// rows sorted or filtered otherwise, a batch's runs followed, or the
    /// view at its start with no batch to keep it from what comes there.
    fn kept_offset(&mut self, ui: &Ui, table: &Rc<Table>, lefts: Option<&Rc<Vec<f32>>>, view: f32, length: f32) -> Option<f32> {
        let columns = lefts.is_some();
        let hold = self.explorer.hold.take();
        let settle = self.explorer.settle.take();
        let old = self.explorer.drawn.as_ref().filter(|old| old.columns == columns && old.table.project == table.project)?;
        let to = if Rc::ptr_eq(&old.table, table) {
            settle?
        } else {
            let (was, is) = (&old.table.key, &table.key);
            if was.sort != is.sort || was.filters != is.filters || was.locale != is.locale || was.grouped != is.grouped {
                return None;
            }
            let folded = was.stamp == is.stamp && was.counts == is.counts;
            let state = self.explorer.follow.state;
            if !folded && (state == Following::On || (state == Following::Off && old.at < 0.5)) {
                return None;
            }
            let before = |i: usize| extent(old.lefts.as_ref().map(|l| l.as_slice()), i);
            let after = |i: usize| extent(lefts.map(|l| l.as_slice()), i);
            let in_view = |i: usize| before(i).1 > old.at + 0.5 && before(i).0 < old.at + old.view - 0.5;
            let seen: Vec<usize> = match &old.lefts {
                Some(l) => l[1..].partition_point(|&x| x <= old.at + 0.5)..old.table.order.len(),
                None => ((old.at + 0.5) / ROW).floor().max(0.0) as usize..old.table.order.len(),
            }
            .take_while(|&i| in_view(i))
            .collect();
            let moved = |i: usize| self.place_holding(table, old.table.order[i]).map(|k| after(k).0 - before(i).0);
            let held = hold.and_then(|row| old.table.places.get(&row).copied()).filter(|&i| in_view(i)).and_then(moved);
            let kept = || {
                let rows: Vec<_> = seen.iter().filter_map(|&i| Some((before(i), after(*table.places.get(&old.table.order[i])?)))).collect();
                shift_keeping(&rows, old.at, view)
            };
            let first = || seen.iter().find_map(|&i| moved(i));
            old.at + held.or_else(|| if folded { None } else { kept() }).or_else(first)?
        };
        let to = to.clamp(0.0, (length - view).max(0.0));
        // Past the length the runs had last, a scroll area takes an offset
        // for a pull past its end: as far as that now, the rest in the next
        // frame.
        let last = self.explorer.follow.last.filter(|(c, _, _)| *c == columns).map_or(length, |(_, _, l)| l);
        let now = to.min((last - view).max(0.0));
        if to > now + 0.5 {
            self.explorer.settle = Some(to);
            ui.ctx().request_repaint();
        }
        self.explorer.follow.kept_at(columns, now);
        Some(now)
    }

    /// The chevron that opens every airfoil of the project, or closes them
    /// where one is open: over the rows' chevrons in the Run column's head,
    /// and in the Columns view at the end of the corner, before the runs'
    /// heads. Whether it was clicked; a right-click asks for the folders'
    /// menu in `menu`.
    #[allow(clippy::too_many_arguments)]
    fn all_airfoils_chevron(&mut self, ui: &Ui, p: &Palette, id: egui::Id, centre: egui::Pos2, clip: Rect, table: &Table, menu: &mut Option<Option<Row>>) -> bool {
        let clip = clip.intersect(ui.clip_rect());
        // As tall as a control, inside the head where the chevron stands on
        // its last line.
        let middle = centre.y.min(clip.bottom() - size::CONTROL_HEIGHT / 2.0);
        let hit = Rect::from_center_size(egui::pos2(centre.x, middle), egui::vec2(size::ROW_CHEVRON + size::CONTROL_GAP, size::CONTROL_HEIGHT)).intersect(clip);
        if !hit.is_positive() {
            return false;
        }
        let open = table.airfoil_open;
        let chevron = ui.interact(hit, id, Sense::click());
        let painter = ui.painter().with_clip_rect(clip);
        let glyph = if open { Glyph::ChevronDown } else { Glyph::ChevronRight };
        glyph.paint(&painter, centre, size::ROW_CHEVRON, if chevron.hovered() { p.ink } else { p.pencil });
        if chevron.has_focus() {
            let around = Rect::from_center_size(centre, egui::vec2(size::ROW_CHEVRON, ROW - size::CONTROL_GAP)).intersect(hit);
            painter.add(widgets::focus_border(p, around, widgets::control_radius()));
        }
        let tip = i18n::s(if open { "runlog-close-all-airfoils" } else { "runlog-open-all-airfoils" });
        chevron.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
        if chevron.secondary_clicked() {
            *menu = Some(None);
        }
        let clicked = chevron.on_hover_text(tip).clicked();
        if clicked {
            self.fold_all(Folders::Airfoils, !open);
            ui.ctx().request_repaint();
        }
        clicked
    }

    /// A click on a row's chevron, or the key that does the same: opens or
    /// closes it, or with Ctrl (`all`) every row of its kind. It stays where
    /// it is on the screen.
    fn toggle_row(&mut self, row: Row, open: bool, all: bool) {
        match row {
            Row::Search(_) if all => self.fold_all(Folders::Searches, open),
            Row::Airfoil(_) if all => self.fold_all(Folders::Airfoils, open),
            Row::Search(search) => self.toggle_search(search, open),
            Row::Airfoil(key) => self.toggle_airfoil(key, open),
            Row::Run(_) => {}
        }
        self.explorer.hold = Some(row);
    }

    /// The folders' menu, opened by a right-click on a chevron (`opened`:
    /// on which row's, None inside for the Run head's): opens or closes all
    /// the airfoils, and all the searches where the project has any. The
    /// row stays where it is on the screen. One menu of the whole log, so
    /// it stays though its row scrolls away.
    fn folders_menu(&mut self, ui: &Ui, p: &Palette, id: egui::Id, opened: Option<Option<Row>>) {
        if let Some(row) = opened {
            self.explorer.menu_folder = row;
        }
        let mut chosen = None;
        egui::Popup::new(id, ui.ctx().clone(), egui::PopupAnchor::PointerFixed, ui.layer_id())
            .kind(egui::PopupKind::Menu)
            .layout(Layout::top_down_justified(Align::Min))
            .open_memory(opened.map(|_| egui::SetOpenCommand::Bool(true)))
            .style(crate::app::menu_items_style(p))
            .show(|ui| {
                let items = [
                    (Folders::Airfoils, true, "runlog-open-all-airfoils"),
                    (Folders::Airfoils, false, "runlog-close-all-airfoils"),
                    (Folders::Searches, true, "runlog-open-all-searches"),
                    (Folders::Searches, false, "runlog-close-all-searches"),
                ];
                let items = if self.projects.searches().is_empty() { &items[..2] } else { &items[..] };
                let entries: Vec<_> = items.iter().map(|&(_, _, text)| (i18n::s(text), "")).collect();
                let m = crate::app::MenuLayout::of(ui, &entries);
                for (k, (&(folders, open, _), &entry)) in items.iter().zip(&entries).enumerate() {
                    if k == 2 {
                        crate::app::menu_separator(ui);
                    }
                    let why = if open {
                        self.all_open(folders).then(|| i18n::s("runlog-all-open"))
                    } else {
                        (self.any_open(folders) != Some(true)).then(|| i18n::s("runlog-all-closed"))
                    };
                    if m.item_why(ui, p, entry, why) {
                        chosen = Some((folders, open));
                    }
                }
            });
        if let Some((folders, open)) = chosen {
            self.fold_all(folders, open);
            self.explorer.hold = self.explorer.menu_folder;
            ui.ctx().request_repaint();
        }
    }

    /// The round button of the runs `area` shows (Logbook section 7.4,
    /// While fitting), at the middle of its foot (in the Columns view, of
    /// its right edge): shown while new runs are past the view's end or a
    /// batch's newest run, followed, is scrolled out of view (`away`, the
    /// arrow pointing to it). Its arrow points the way to them, its tooltip
    /// says how many new runs there are (`new_runs_text`), or else
    /// `FOLLOW_TIP`. A click brings them into view: following again where
    /// the newest run is away, else to the end (`end`, as Ctrl+End); the
    /// count cleared and the keys back with the log. Where the newest run
    /// is away the other way (the sort puts it above, or left), the button
    /// is for it alone: the follow tip, and the runs below stay counted,
    /// the button showing them once the newest is in view.
    fn new_runs_button(&mut self, ui: &mut Ui, p: &Palette, id: egui::Id, area: Rect, columns: bool, away: Option<Glyph>, end: f32) {
        let ahead = if columns { Glyph::ArrowRight } else { Glyph::ArrowDown };
        let toward = away.is_none_or(|glyph| glyph == ahead);
        let unseen = toward && !self.explorer.unseen.is_empty();
        if away.is_none() && !unseen {
            return;
        }
        // In a box too short (narrow) for the inset, nearer its edge.
        let side = size::CONTROL_HEIGHT;
        if area.width() < side || area.height() < side {
            return;
        }
        let room = if columns { area.width() } else { area.height() };
        let inset = size::INSET.min((room - side) / 2.0) + side / 2.0;
        let centre = if columns { egui::pos2(area.right() - inset, area.center().y) } else { egui::pos2(area.center().x, area.bottom() - inset) };
        let tip = if unseen { new_runs_text(&self.explorer.unseen, columns) } else { i18n::t("runlog-follow-tip") };
        if widgets::round_icon_button(ui, p, id, centre.round(), away.unwrap_or(ahead), &tip).clicked() {
            if away.is_some() {
                self.explorer.follow.resume();
            } else {
                self.explorer.grid.scroll_to[if columns { 0 } else { 1 }] = Some(end);
            }
            if toward {
                self.explorer.unseen.clear();
            }
            ui.memory_mut(|m| m.request_focus(table_focus()));
            ui.ctx().request_repaint();
        }
    }

    /// The log: its top row over the rows, the columns or the chart, in
    /// `rect` across the body under the sheet.
    pub fn log_band(&mut self, ui: &mut Ui, rect: Rect) {
        let p = self.palette.clone();
        // A click in the log takes the keys from the report's Points table
        // and gives the log its keys again; a click elsewhere leaves them
        // there (a word selected in the report is what Ctrl+C copies).
        // Esc returns the keys to the log (Logbook section 7.4, Keys), from
        // a field that gives them up or a word selected in the report.
        let esc = self.dialog.is_none() && !self.explorer.grid.popup_open();
        if self.explorer.grid.take_keys(ui, rect, esc) == Some(true) || (esc && ui.input(|i| i.key_pressed(Key::Escape))) {
            self.explorer.points_have_keys = false;
        }
        self.log_view_keys(ui);
        let table = self.table();
        let top = Rect::from_min_size(rect.min, egui::vec2(rect.width(), size::BAR_HEIGHT.min(rect.height())));
        ui.painter().rect_filled(top, 0.0, p.frame);
        let mut row = ui.new_child(egui::UiBuilder::new().max_rect(top.shrink2(egui::vec2(size::INSET, 2.0))).layout(Layout::left_to_right(Align::Center)));
        row.set_clip_rect(top.intersect(ui.clip_rect()));
        self.log_top_row(&mut row, &table);
        let below = Rect::from_min_max(egui::pos2(rect.left(), top.bottom()), rect.max);
        if below.height() < 1.0 {
            return;
        }
        self.explorer.grid.table_rect = below;
        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(below));
        inside.set_clip_rect(below.intersect(ui.clip_rect()));
        let empty = self.empty_log(&table);
        if self.explorer.chart {
            self.log_chart(&mut inside, below, &table, empty);
        } else if self.projects.file.is_none() {
            ui.painter().rect_filled(below, 0.0, p.sheet);
            hint(ui, below, below, &Empty::NoProject.text(), p.pencil);
            LOG.hold_focus(&inside, false);
        } else {
            let cells = if self.explorer.columns_view { self.columns_view(&mut inside, below, &table) } else { self.rows_view(&mut inside, below, &table) };
            if let Some(empty) = empty {
                if self.explorer.grid.empty_state(ui, &p, cells, &empty.text(), empty.filtered()) {
                    self.filters_changed();
                }
            }
        }
        self.run_keys(ui, &table);
        self.explorer.follow.frame_done(!self.explorer.chart && self.projects.file.is_some());
        // The log holds the keys by default (Logbook section 7.4, Keys).
        if self.dialog.is_none() {
            self.explorer.grid.take_free_keys(ui);
        }
    }

    /// What the log says where its rows end, if anything: no runs, with
    /// the airfoil to fit (under the airfoils' rows, not fitted); or filters
    /// that hide every run.
    fn empty_log(&self, table: &Table) -> Option<Empty> {
        // The airfoils not fitted are rows of their own (not in the Chart).
        let airfoil_rows = table.grouped && self.projects.airfoils().len() > 0;
        if airfoil_rows && table.rows.is_empty() {
            return Some(Empty::NoAirfoilMatch);
        }
        if self.projects.runs().is_empty() {
            return Some(match &self.airfoil {
                Some(a) => Empty::Fit(a.display_name().to_string()),
                None => Empty::NoProject,
            });
        }
        (!airfoil_rows && table.rows.is_empty()).then_some(Empty::NoMatch)
    }

    /// Clears every filter of the log, the inverting too.
    pub fn clear_filters(&mut self) {
        self.explorer.grid.filters.clear();
        self.filters_changed();
    }

    /// The filters changed: the chart is plotted anew.
    pub(crate) fn filters_changed(&mut self) {
        self.explorer.forget_points();
        self.refresh_comparison();
    }

    /// The log's view keys and the view each chooses now: R Rows, C Chart,
    /// and P pivots the table, Rows to Columns and Columns back to Rows
    /// (from the Chart, Columns).
    fn view_keys(&self) -> [(Key, usize); 3] {
        let pivoted = if self.explorer.columns_view { 0 } else { 1 };
        [(Key::R, 0), (Key::P, pivoted), (Key::C, 2)]
    }

    /// The keys that choose the log's view and reach its filter, while no
    /// field has the keys: R and C for Rows and Chart, P to pivot between
    /// Rows and Columns; Ctrl+F or / for the filter field.
    fn log_view_keys(&mut self, ui: &Ui) {
        if self.typing(ui.ctx()) || self.dialog.is_some() || self.explorer.grid.popup.is_some() {
            return;
        }
        for (key, view) in self.view_keys() {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
                self.set_log_view(view);
            }
        }
        self.explorer.grid.find_keys(ui.ctx());
    }

    /// The log's top row: the project's name, the tokens and the filter
    /// with its "not" icon, the count, the view, then Align, Load settings,
    /// Delete and Copy, and the chevron that hides the log. As it narrows, the name gives way first, then the view's
    /// segments become a dropdown, then the count shortens and goes, and
    /// the tokens fold into one, so the filter keeps `LOG_FILTER_MIN`.
    fn log_top_row(&mut self, ui: &mut Ui, table: &Table) {
        let p = self.palette.clone();
        let base = FontId::proportional(typeface::BASE);
        let measure = |ui: &Ui, s: &str, f: &FontId| crate::fonts::layout_width(ui, s, f);
        let name_font = crate::fonts::bold_id(typeface::BASE);
        let name = match &self.projects.file {
            None => i18n::t("runlog-no-project"),
            Some(_) => format!("{}{}", self.projects.name(), if self.projects.modified { "*" } else { "" }),
        };
        let filters = &self.explorer.grid.filters;
        let (airfoils, total) = (("airfoils", i18n::count(table.airfoils_total)), ("runs", i18n::count(table.total)));
        let runs = match (table.grouped, filters.is_set()) {
            // The airfoils shown, then the runs.
            (true, true) => i18n::tf("runlog-count-shown-airfoils-runs", &[("shown", i18n::count(table.airfoils_shown)), airfoils.clone(), total.clone()]),
            (true, false) => i18n::tf("runlog-count-airfoils-runs", &[airfoils.clone(), total.clone()]),
            (false, true) => i18n::tf("runlog-count-shown-runs", &[("shown", i18n::count(table.passed)), total.clone()]),
            (false, false) => i18n::tf("runlog-count-runs", &[total.clone()]),
        };
        // Each after a comma, as the count goes on.
        let missed = (table.missed > 0).then(|| format!(", {}", i18n::tf("runlog-count-missed", &[("count", i18n::count(table.missed))])));
        let k = self.projects.selected.len();
        let selected = (k >= 2).then(|| format!(", {}", i18n::tf("runlog-count-selected", &[("count", i18n::count(k))])));
        // The count in full, as sentences.
        let mut count_tip = if filters.is_set() {
            i18n::tf("runlog-count-tip-passed", &[("passed", i18n::count(table.passed)), total.clone()])
        } else {
            i18n::tf("runlog-count-tip-runs", &[total.clone()])
        };
        if table.grouped {
            let listed = if filters.is_set() {
                i18n::tf("runlog-count-tip-shown-airfoils", &[("shown", i18n::count(table.airfoils_shown)), airfoils.clone()])
            } else {
                i18n::tf("runlog-count-tip-airfoils", &[airfoils.clone()])
            };
            count_tip = format!("{listed} {count_tip}");
        }
        if table.missed > 0 {
            count_tip += &format!(" {}", i18n::tf("runlog-count-tip-missed", &[("count", i18n::count(table.missed))]));
        }
        if k >= 2 {
            count_tip += &format!(" {}", i18n::tf("runlog-count-tip-selected", &[("count", i18n::count(k))]));
        }
        let tokens = self.explorer.grid.tokens(&table.tokens);
        // What each part takes.
        let gap = size::LABEL_GAP;
        let icons = 5.0 * size::CONTROL_HEIGHT + 3.0 * size::CONTROL_GAP + gap;
        let (rows_label, columns_label, chart_label) = (i18n::s("tab-rows"), i18n::s("tab-columns"), i18n::s("tab-chart"));
        let segments = widgets::segmented_by_labels_width(ui, &[rows_label, columns_label, chart_label]);
        let dropdown = widgets::combo_width(ui, &[columns_label, chart_label, rows_label]);
        let count_full = [Some(&runs), missed.as_ref(), selected.as_ref()].iter().flatten().map(|t| measure(ui, t, &base)).sum::<f32>();
        let count_short = measure(ui, &runs, &base);
        let name_width = measure(ui, &name, &name_font) + gap;
        let token_widths: Vec<f32> = tokens.iter().map(|t| widgets::token_width(ui, t.text(), true) + size::CONTROL_GAP).collect();
        let row = ui.available_width();
        let field_room = |name: bool, view: f32, count: f32, tokens: f32| {
            row - if name { name_width } else { 0.0 } - tokens - (size::CONTROL_HEIGHT + size::CONTROL_GAP) - gap - count - if count > 0.0 { gap } else { 0.0 } - view - gap - icons
        };
        let all_tokens: f32 = token_widths.iter().sum();
        let fits = |name, view, count| field_room(name, view, count, all_tokens) >= LOG_FILTER_MIN;
        let (show_name, view_width, count) = if fits(true, segments, count_full) {
            (true, segments, 2)
        } else if fits(false, segments, count_full) {
            (false, segments, 2)
        } else if fits(false, dropdown, count_full) {
            (false, dropdown, 2)
        } else if fits(false, dropdown, count_short) {
            (false, dropdown, 1)
        } else {
            (false, dropdown, 0)
        };
        let count_width = [0.0, count_short, count_full][count];
        // Tokens that do not fit fold, the earliest first, into one.
        let room = field_room(show_name, view_width, count_width, 0.0) - LOG_FILTER_MIN;
        let folded = tokens.len() - tokens_kept(ui, &tokens, room);
        let as_dropdown = view_width == dropdown;
        ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
        if show_name {
            ui.add(egui::Label::new(RichText::new(name).font(name_font).color(p.ink)).truncate()).on_hover_text(self.projects.label());
            ui.add_space(gap - size::CONTROL_GAP);
        }
        let mut changed = false;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
            // The log's own chevron, apart from the actions on runs.
            if widgets::flat_icon_button(ui, &p, Glyph::ChevronDown, crate::i18n::s("log-hide")).clicked() {
                self.set_explorer_visible(false);
            }
            ui.add_space(gap - size::CONTROL_GAP);
            let fitting = self.fitting();
            let k = self.projects.selected.len();
            let tip = crate::i18n::s("log-copy-runs-tip");
            let copy = widgets::copy_button(ui, &p, k > 0, tip);
            if copy.clicked() && self.copy_selected_runs(ui.ctx(), table) {
                widgets::mark_copied(ui.ctx(), &copy);
            }
            let tip = crate::i18n::s("log-delete-runs-tip");
            if widgets::named_icon_button(ui, &p, Glyph::Delete, !fitting && k > 0, i18n::s("runlog-delete"), tip).clicked() {
                self.confirm_delete_runs();
            }
            let mix = self.projects.selected.iter().next().filter(|_| k == 1).and_then(|&row| self.mix_without_settings(row));
            let tip = mix.as_deref().unwrap_or(crate::i18n::s("log-load-settings-tip"));
            if widgets::named_icon_button(ui, &p, Glyph::LoadSettings, !fitting && k == 1 && mix.is_none(), i18n::s("runlog-load-settings"), tip).clicked() {
                let row = *self.projects.selected.iter().next().unwrap();
                self.load_settings(row);
            }
            self.align_button(ui, &p);
            ui.add_space(gap - size::CONTROL_GAP);
            let mut view = if self.explorer.chart { 2 } else if self.explorer.columns_view { 1 } else { 0 };
            let items = [
                (0, crate::i18n::s("tab-rows"), crate::i18n::s("log-view-rows-tip")),
                (1, crate::i18n::s("tab-columns"), crate::i18n::s("log-view-columns-tip")),
                (2, crate::i18n::s("tab-chart"), crate::i18n::s("log-view-chart-tip")),
            ];
            let chose = if as_dropdown {
                let tip = crate::i18n::s("log-view-switcher-tip");
                let names = [crate::i18n::s("tab-rows"), crate::i18n::s("tab-columns"), crate::i18n::s("tab-chart")];
                widgets::named_combo(ui, &p, "log_view", i18n::s("runlog-log-view"), &mut view, &names, 0.0, tip)
            } else {
                widgets::segmented_by_labels(ui, &p, &mut view, &items)
            };
            if chose {
                self.set_log_view(view);
            }
            if count > 0 {
                ui.add_space(gap - size::CONTROL_GAP);
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    if count == 2 {
                        if let Some(text) = &selected {
                            ui.label(RichText::new(text).color(p.pencil)).on_hover_text(&count_tip);
                        }
                        // The misses: a text button that goes to the next
                        // run that needs attention, as F8 does.
                        // With the keys it shows the focus border round
                        // its words, the comma before it left out.
                        if let Some(text) = &missed {
                            let words = text.trim_start_matches(", ");
                            let font = base.clone();
                            let space = crate::fonts::layout_width(ui, ", x", &font) - crate::fonts::layout_width(ui, ",x", &font);
                            let galley = ui.painter().layout_no_wrap(words.to_string(), font, p.alert);
                            // The room after the words reaches into the gap
                            // before the view's choice (a point where the
                            // selected count follows); the space before them
                            // is the room on their left.
                            let room = if selected.is_some() { crate::theme::Line::Thin.width() } else { size::CONTROL_GAP };
                            ui.add_space(-room);
                            let (rect, clause) = ui.allocate_exact_size(egui::vec2(space + galley.size().x + room, size::CONTROL_HEIGHT), Sense::click());
                            ui.painter().galley(egui::pos2(rect.right() - room - galley.size().x, rect.center().y - galley.size().y / 2.0), galley, p.alert);
                            if clause.has_focus() {
                                ui.painter().add(widgets::focus_border(&p, rect, widgets::control_radius()));
                            }
                            clause.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, words));
                            if clause.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(&count_tip).clicked() {
                                self.next_attention(true);
                            }
                            ui.label(RichText::new(",").color(p.alert)).on_hover_text(&count_tip);
                        }
                    }
                    ui.label(RichText::new(&runs).color(p.pencil)).on_hover_text(&count_tip);
                });
            }
            ui.add_space(gap - size::CONTROL_GAP);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
                changed |= self.explorer.grid.filter_tokens(ui, &p, &tokens, folded);
                changed |= self.explorer.grid.filter_field(ui, &p);
            });
        });
        if changed {
            self.filters_changed();
        }
    }

    /// Chooses the log's view: rows, columns or chart; kept between
    /// sessions ([`kept_columns_view`]; the old key goes).
    pub fn set_log_view(&mut self, view: usize) {
        let was = self.explorer.grouped();
        self.explorer.columns_view = view == 1;
        self.explorer.chart = view == 2;
        let (columns_view, chart) = (self.explorer.columns_view, self.explorer.chart);
        self.store.set_many(|s| {
            s.remove("explorer/pivot");
            s.set_bool("explorer/columns_view", columns_view);
            s.set_bool("explorer/chart", chart);
        });
        self.ungroup_rows(was);
    }

    /// Rows that were grouped by airfoil and are not any more (the Chart
    /// view, which shows runs): an airfoil's row in the
    /// selection, or as the current or the anchor row, becomes the row of
    /// the run it showed, its best (its search's where the log lists the
    /// search and not the fit), or goes where the airfoil has no run. So
    /// nothing acts on a row no view lists: Delete does not remove an
    /// airfoil out of sight.
    fn ungroup_rows(&mut self, was_grouped: bool) {
        if !was_grouped || self.explorer.grouped() {
            return;
        }
        let table = self.table();
        let instead = |row: Row| -> Option<Row> {
            let Row::Airfoil(key) = row else { return Some(row) };
            let best = self.projects.best_run_of(key)?;
            let run = Row::Run(best.number);
            let search = best.search.map(Row::Search).filter(|s| !table.places.contains_key(&run) && table.places.contains_key(s));
            Some(search.unwrap_or(run))
        };
        let selected: BTreeSet<Row> = self.projects.selected.iter().filter_map(|&r| instead(r)).collect();
        let (current, anchor) = (self.explorer.grid.current.and_then(instead), self.explorer.grid.anchor.and_then(instead));
        let changed = selected != self.projects.selected;
        self.projects.selected = selected;
        (self.explorer.grid.current, self.explorer.grid.anchor) = (current, anchor);
        if changed {
            self.mark_selection();
        }
    }

    /// Shows or hides a column of the log; kept between sessions. The Run
    /// column always shows.
    pub fn set_column_hidden(&mut self, column: usize, hidden: bool) {
        self.explorer.grid.set_hidden(&mut self.store, column, hidden);
    }

    /// The Columns view hides its rows that say the same for every run shown, or
    /// not; kept between sessions.
    pub fn set_only_differences(&mut self, on: bool) {
        self.explorer.only_differences = on;
        self.store.set_bool("explorer/only_differences", on);
    }

    /// Draws the airfoils' profiles in the log, or not; kept between
    /// sessions.
    pub fn set_log_profiles(&mut self, on: bool) {
        self.explorer.profiles = on;
        self.store.set_bool("explorer/profiles", on);
    }

    /// Puts the columns back in their first order (results first).
    pub fn reset_column_order(&mut self) {
        self.explorer.grid.reset_order(&mut self.store);
    }

    /// The Chart view: "Plot [y] against [x]" over the runs plot.
    fn log_chart(&mut self, ui: &mut Ui, rect: Rect, table: &Table, empty: Option<Empty>) {
        let p = self.palette.clone();
        let choices = Rect::from_min_size(rect.min, egui::vec2(rect.width(), size::BAR_HEIGHT.min(rect.height())));
        ui.painter().rect_filled(rect, 0.0, p.sheet);
        let mut row = ui.new_child(egui::UiBuilder::new().max_rect(choices.shrink2(egui::vec2(size::INSET, 2.0))).layout(Layout::left_to_right(Align::Center)));
        row.set_clip_rect(choices.intersect(ui.clip_rect()));
        row.spacing_mut().item_spacing.x = size::CONTROL_GAP;
        self.runs_choices(&mut row);
        let plot = Rect::from_min_max(egui::pos2(rect.left() + size::CONTROL_GAP, choices.bottom()), rect.max - egui::vec2(size::CONTROL_GAP, size::CONTROL_GAP));
        if plot.height() < 1.0 {
            return;
        }
        // A sweep switched on, or its settings changed: the chart follows.
        if self.sweep_chart_key() != self.sweep_key {
            self.refresh_comparison();
        }
        let nothing = self.comparison.points.is_empty() && !self.fitting() && self.comparison.plan.is_none();
        if nothing {
            let empty = match empty {
                // Nothing to fit: the sentence of the other views.
                Some(empty @ (Empty::NoMatch | Empty::NoProject)) => empty,
                _ if !table.rows.is_empty() => Empty::NoValues,
                _ => Empty::ChartEmpty,
            };
            LOG.hold_focus(ui, false);
            if self.explorer.grid.empty_state(ui, &p, plot, &empty.text(), empty.filtered()) {
                self.filters_changed();
            }
            return;
        }
        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(plot).layout(Layout::top_down(Align::Min)));
        inside.set_clip_rect(plot.intersect(ui.clip_rect()));
        // The ink ring is on the run shown now, however it came to be shown.
        let shown = self.projects.shown_run;
        self.comparison.shown = shown.and_then(|n| self.explorer.points.as_ref()?.iter().find(|(number, _)| *number == n).map(|(_, q)| *q));
        let chart_span = crate::perf::span("log.chart");
        let picked = self.comparison.show(&mut inside, &p, self.zoom_ms);
        drop(chart_span);
        // A run picked in the chart gives the log the keys, as one clicked
        // in the rows does (Ctrl+C copies the selected runs).
        LOG.hold_focus(&inside, picked.is_some());
        match picked {
            Some(crate::plots::ChartPick::Clicked(i)) => self.click_plotted_run(i),
            Some(crate::plots::ChartPick::Boxed(points, add)) => self.box_select_runs(&points, add, &table),
            None => {}
        }
    }

    /// A box drawn in the chart (Shift-drag): selects the runs of its
    /// points (a closed search's fit by the search's row), adding to the
    /// selection with Ctrl.
    fn box_select_runs(&mut self, points: &[usize], add: bool, table: &Table) {
        let numbers: Vec<u32> = points.iter().filter_map(|&i| self.explorer.points.as_ref()?.get(i).map(|(n, _)| *n)).collect();
        let rows: BTreeSet<Row> = numbers
            .iter()
            .filter_map(|&n| {
                let own = Row::Run(n);
                if table.places.contains_key(&own) {
                    return Some(own);
                }
                let search = Row::Search(self.projects.run(n)?.search?);
                table.places.contains_key(&search).then_some(search)
            })
            .collect();
        // A box round no run leaves the selection as it is.
        if rows.is_empty() {
            self.set_status(i18n::s("runlog-no-run-in-box"));
            return;
        }
        if !add {
            self.projects.selected.clear();
        }
        self.projects.selected.extend(rows.iter().copied());
        if let Some(first) = rows.iter().min_by_key(|r| table.places.get(r)) {
            self.explorer.grid.anchor = Some(*first);
        }
        self.on_selection_changed();
        self.set_status(i18n::tf("runlog-selected-rows", &[("rows", rows_words(&rows).into())]));
    }

    /// The chart's axes as one sentence: "Plot [RMS deviation] against
    /// [Control points]", each a searchable list grouped as Results,
    /// Curve, Method and Identity (along x also Sorted).
    pub fn runs_choices(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let columns: Vec<&str> = (0..COLUMNS.len()).map(column_label).collect();
        let sorted = crate::runs::sorted_label();
        let along: Vec<&str> = std::iter::once(sorted).chain(columns.iter().copied()).collect();
        let groups: Vec<(&str, Vec<usize>)> =
            GROUPS.iter().map(|(caption, names)| (crate::runs::caption(caption), names.iter().filter_map(|n| crate::runs::column_named(n)).collect())).collect();
        let shifted: Vec<(&str, Vec<usize>)> =
            std::iter::once((sorted, vec![0])).chain(groups.iter().map(|(c, m)| (*c, m.iter().map(|i| i + 1).collect()))).collect();
        let label = |ui: &mut Ui, text: &str| ui.label(RichText::new(text).color(p.pencil));
        label(ui, i18n::s("runlog-chart-plot"));
        // While the chart follows a sweep its axes are the sweep's, and the
        // choices wait for it to end.
        let sweep = self.comparison.plan.as_ref().map(|plan| plan.x_column);
        let mut y = match sweep {
            Some(_) => crate::runs::column_named("RMS deviation").unwrap_or(self.explorer.y_column),
            None => self.explorer.y_column,
        };
        let mut x = match (sweep.and_then(crate::runs::column_named), self.explorer.x_axis) {
            (Some(c), _) => c + 1,
            (None, XAxis::Sorted) => 0,
            (None, XAxis::Column(c)) => c + 1,
        };
        let (y_tip, x_tip) = match sweep {
            Some(_) => (i18n::s("runlog-sweep-chart-tip"), i18n::s("runlog-sweep-chart-tip")),
            None => (i18n::s("runlog-chart-y-tip"), i18n::s("runlog-chart-x-tip")),
        };
        ui.add_enabled_ui(sweep.is_none(), |ui| {
            if widgets::searchable_combo(ui, &p, "cmp_y", i18n::s("runlog-y-axis"), &mut y, &columns, &groups, y_tip) {
                self.explorer.y_column = y;
                self.filters_changed();
            }
        });
        label(ui, i18n::s("runlog-chart-against"));
        ui.add_enabled_ui(sweep.is_none(), |ui| {
            if widgets::searchable_combo(ui, &p, "cmp_x", i18n::s("runlog-x-axis"), &mut x, &along, &shifted, x_tip) {
                self.explorer.x_axis = x.checked_sub(1).map_or(XAxis::Sorted, XAxis::Column);
                self.filters_changed();
            }
        });
        if sweep.is_some() {
            // The colon against the dropdown, as in the sentence written.
            ui.add_space(-ui.spacing().item_spacing.x);
            label(ui, i18n::s("runlog-chart-the-sweep"));
        }
    }

    /// Copies the selected rows as text: the heads of the columns shown, in
    /// their order, then a line a run, tab separated, so they paste into a
    /// spreadsheet as cells. True when something was copied.
    pub(crate) fn copy_selected_runs(&mut self, ctx: &egui::Context, table: &Table) -> bool {
        let rows = self.projects.selected.clone();
        self.copy_rows(ctx, table, &rows)
    }

    /// Copies `rows` as [`Self::copy_selected_runs`] copies the selected.
    fn copy_rows(&mut self, ctx: &egui::Context, table: &Table, rows: &BTreeSet<Row>) -> bool {
        let Some((text, copied)) = self.explorer.grid.text_of(table, rows) else { return false };
        ctx.copy_text(text);
        // Said as the rows copied are: "Copied 3 airfoils".
        self.set_status(i18n::tf("runlog-copied-rows", &[("rows", rows_words(&copied).into())]));
        true
    }

    /// The row menu, opened by a right-click on a row (`at` finds the row
    /// under a point). On a selected row it acts on the selection; on
    /// another it acts on that row and leaves the selection as it is, so
    /// that "Compare with run 9412" (a run of the shown run's airfoil that
    /// is not shown) can add it: "Load settings  Enter", "Compare with run
    /// 9412", "Align", "Copy  Ctrl+C", then "Delete...  Delete".
    fn row_context_menu(&mut self, response: &egui::Response, at: &dyn Fn(egui::Pos2) -> Option<Row>, table: &Table) {
        let menu_row = self.explorer.grid.menu_row_of(response, at);
        let p = self.palette.clone();
        let chosen = row_popup(response, &p, menu_row, |ui, row| self.row_menu(ui, &p, row));
        let Some(row) = menu_row else { return };
        match chosen {
            Some(RowAction::Load) => self.load_settings(row),
            Some(RowAction::Compare) => self.click_run(row, &table.order, egui::Modifiers::COMMAND),
            Some(RowAction::Copy) => {
                let rows = if self.projects.selected.contains(&row) { self.projects.selected.clone() } else { BTreeSet::from([row]) };
                self.copy_rows(&response.ctx, table, &rows);
            }
            Some(RowAction::Delete) => {
                if !self.projects.selected.contains(&row) {
                    self.select_run(row);
                }
                self.confirm_delete_runs();
            }
            Some(RowAction::Adjust(number)) => self.adjust_mix(number),
            Some(RowAction::MixSelected) => self.mix_selected_airfoils(),
            None => {}
        }
    }

    /// The row menu's items for `row`; the one chosen.
    fn row_menu(&mut self, ui: &mut Ui, p: &crate::theme::Palette, row: Row) -> Option<RowAction> {
        let busy = self.fitting().then(|| i18n::s("runlog-menu-busy"));
        let in_selection = self.projects.selected.contains(&row);
        // Compared: a run (or a search, through its fit) of the shown run's
        // airfoil, not shown and not yet selected.
        let shown = self.projects.shown_run.and_then(|n| self.projects.run(n)).map(|r| (r.number, r.airfoil));
        let compare = match (row, shown, self.projects.run_of_row(row)) {
            (_, _, _) if in_selection => None,
            (Row::Run(n) | Row::Search(n), Some((number, airfoil)), Some(run)) if run.airfoil == airfoil && run.number != number => {
                Some(if matches!(row, Row::Search(_)) {
                    i18n::tf("runlog-menu-compare-search", &[("search", n.into())])
                } else {
                    i18n::tf("runlog-menu-compare-run", &[("run", n.into())])
                })
            }
            _ => None,
        };
        // The bridges to Mixing: a mix run's row adjusts it; a row of the
        // selection mixes the selected airfoils.
        let mix = self.projects.run_of_row(row).filter(|r| r.is_mix() && r.search.is_none()).map(|r| r.number);
        let mix_selected = in_selection.then(|| self.mix_selected_why_not());
        let keys = [i18n::shortcut("Enter"), i18n::shortcut("Ctrl+C"), i18n::shortcut("Delete")];
        let mut entries = vec![(i18n::s("runlog-menu-load-settings"), keys[0].as_str())];
        if let Some(text) = &compare {
            entries.push((text.as_str(), ""));
        }
        if mix.is_some() {
            entries.push((i18n::s("mixing-menu-adjust-row"), ""));
        }
        if mix_selected.is_some() {
            entries.push((i18n::s("mixing-menu-mix-selected-row"), ""));
        }
        entries.extend([(i18n::s("runlog-menu-align"), ""), (i18n::s("runlog-menu-copy"), keys[1].as_str()), (i18n::s("runlog-menu-delete"), keys[2].as_str())]);
        let m = crate::app::MenuLayout::of(ui, &entries).with_submenus();
        let mut chosen = None;
        // An airfoil not fitted has no run to load the settings of, and a
        // mix no settings.
        let unfitted = self.projects.run_of_row(row).is_none().then(|| i18n::s("runlog-menu-unfitted"));
        let no_settings = self.mix_without_settings(row);
        if m.item_why(ui, p, entries[0], busy.or(unfitted).or(no_settings.as_deref())) {
            chosen = Some(RowAction::Load);
        }
        let mut k = 1;
        if compare.is_some() {
            if m.item_why(ui, p, entries[1], None) {
                chosen = Some(RowAction::Compare);
            }
            k += 1;
        }
        if let Some(number) = mix {
            if m.item_why(ui, p, entries[k], None) {
                chosen = Some(RowAction::Adjust(number));
            }
            k += 1;
        }
        if let Some(why) = &mix_selected {
            if m.item_why(ui, p, entries[k], why.as_deref()) {
                chosen = Some(RowAction::MixSelected);
            }
            k += 1;
        }
        self.submenu(ui, p, &m, entries[k].0, busy, Self::align_row_menu);
        k += 1;
        if m.item_why(ui, p, entries[k], None) {
            chosen = Some(RowAction::Copy);
        }
        crate::app::menu_separator(ui);
        if m.item_why(ui, p, entries[k + 1], busy) {
            chosen = Some(RowAction::Delete);
        }
        chosen
    }

    /// The keys on the selected runs, in every view of the log: Delete asks
    /// to delete them; while the log has the keys, Ctrl+C copies them and
    /// Ctrl+A selects every row the filters leave.
    fn run_keys(&mut self, ui: &Ui, table: &Table) {
        // Delete is the log's while no field has the keys (a field would
        // take it to delete a character); the profile's keys leave it.
        let delete = ui.input(|i| i.key_pressed(Key::Delete));
        if delete && !self.typing(ui.ctx()) && !self.projects.selected.is_empty() && self.dialog.is_none() {
            self.confirm_delete_runs();
        }
        let has_keys = ui.memory(|m| m.has_focus(table_focus())) && !self.explorer.points_have_keys;
        if !has_keys {
            return;
        }
        if ui.input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, Key::A))) && !table.order.is_empty() {
            self.projects.selected = table.order.iter().copied().collect();
            self.explorer.grid.anchor = table.order.first().copied();
            self.on_selection_changed();
        }
        if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
            self.copy_selected_runs(ui.ctx(), table);
        }
    }

    /// The log's keys while the log is hidden (Ctrl+Shift+E), as the menu
    /// items that name them do: R, P and C, Ctrl+F and / show the log and
    /// act there; Delete and Ctrl+C act on the selected runs. Ctrl+A,
    /// which selects what the log lists, waits for the log to be shown.
    pub(crate) fn hidden_log_keys(&mut self, ctx: &egui::Context) {
        if self.typing(ctx) || self.dialog.is_some() || self.explorer.grid.popup.is_some() || self.popover_open(ctx) {
            return;
        }
        for (key, view) in self.view_keys() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
                self.set_explorer_visible(true);
                self.set_log_view(view);
            }
        }
        if self.explorer.grid.find_keys(ctx) {
            self.set_explorer_visible(true);
        }
        if self.projects.selected.is_empty() {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Delete)) {
            self.confirm_delete_runs();
        }
        // Ctrl+C is the selected runs' unless the report's Points table or
        // a word selected there has the keys.
        let elsewhere = self.explorer.points_have_keys || self.explorer.grid.keys_elsewhere;
        if !elsewhere && ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
            let table = self.table();
            self.copy_selected_runs(ctx, &table);
        }
    }

    /// The table's keys while the log has the focus. The runs are rows
    /// (in the Columns view: columns): Up and Down (there Left and Right) move to
    /// the next run and select it, Page Up and Page Down a page of rows,
    /// Ctrl+Home and Ctrl+End (there Home and End) to the first and
    /// last. Shift selects from the anchor to there; Ctrl moves without
    /// selecting, and Ctrl+Space then selects or deselects the run. Enter
    /// loads the shown run's settings. The run moved to, to scroll into
    /// view.
    fn table_keys(&mut self, ui: &Ui, order: &[Row], columns_view: bool, page: usize) -> Option<usize> {
        if order.is_empty() || !self.explorer.grid.has_keys(ui) {
            return None;
        }
        if ui.input(|i| i.key_pressed(Key::Enter) && i.modifiers.is_none()) {
            // With neither a shown run nor one selected, the status says why.
            match self.settings_row_in(|row| order.contains(&row)) {
                Some(row) => self.load_settings(row),
                None => self.set_status(i18n::t("runlog-select-run-to-load")),
            }
            return None;
        }
        let current = self.explorer.grid.current.and_then(|c| order.iter().position(|x| *x == c));
        // Right opens the current search or airfoil, Left closes it (or,
        // on a row inside one, goes up to it); in the Columns view, whose
        // runs go across, Down and Up.
        let (opens, closes) = if columns_view { (Key::ArrowDown, Key::ArrowUp) } else { (Key::ArrowRight, Key::ArrowLeft) };
        // With Ctrl, all the rows of its kind: on a run, Left those of the
        // folder it is in, and once no search is open, the airfoils.
        let (right, left, all) = ui.input(|i| (i.key_pressed(opens), i.key_pressed(closes), i.modifiers.command));
        if let (Some(c), true, true) = (current, right || left, all) {
            let searches = match order[c] {
                Row::Run(number) => self.projects.run(number).is_some_and(|r| r.search.is_some()),
                Row::Search(_) => true,
                Row::Airfoil(_) => false,
            };
            if left || !matches!(order[c], Row::Run(_)) {
                let folders = if searches && (right || !self.explorer.expanded.is_empty()) { Folders::Searches } else { Folders::Airfoils };
                self.fold_all(folders, right);
                self.explorer.hold = Some(order[c]);
                ui.ctx().request_repaint();
            }
            return None;
        }
        if let (Some(c), true) = (current, right || left) {
            let open = match order[c] {
                Row::Search(search) => Some(self.explorer.expanded.contains(&search)),
                Row::Airfoil(key) if self.projects.runs().iter().any(|r| r.airfoil == key) => Some(self.explorer.open_airfoils.contains(&key)),
                _ => None,
            };
            if let Some(open) = open.filter(|open| (right && !open) || (left && *open)) {
                self.toggle_row(order[c], !open, false);
                ui.ctx().request_repaint();
                return None;
            }
            if left {
                // Up: a fit to its search, a run or search of its own to
                // its airfoil.
                let up = match order[c] {
                    Row::Run(number) => self.projects.run(number).map(|r| r.search.map_or(Row::Airfoil(r.airfoil), Row::Search)),
                    Row::Search(s) => self.projects.search(s).map(|s| Row::Airfoil(s.airfoil)),
                    Row::Airfoil(_) => None,
                };
                if let Some(at) = up.and_then(|row| order.iter().position(|x| *x == row)) {
                    self.click_run(order[at], order, egui::Modifiers::NONE);
                    return Some(at);
                }
            }
        }
        let to = match self.explorer.grid.moved(ui, order, columns_view, page)? {
            Move::Pick(i) => {
                self.click_run(order[i], order, egui::Modifiers::COMMAND);
                return None;
            }
            Move::Current(i) => {
                self.explorer.grid.current = Some(order[i]);
                i
            }
            Move::To(i, modifiers) => {
                self.click_run(order[i], order, modifiers);
                i
            }
        };
        ui.ctx().request_repaint();
        Some(to)
    }
}

/// A chevron's tooltip: what a click does to the runs of its search's
/// row (`search`) or airfoil's, and the key that does it too.
fn chevron_tip(open: bool, search: bool, key: &str) -> String {
    let id = match (open, search) {
        (true, true) => "runlog-hide-search-runs",
        (false, true) => "runlog-show-search-runs",
        (true, false) => "runlog-hide-airfoil-runs",
        (false, false) => "runlog-show-airfoil-runs",
    };
    i18n::tf(id, &[("key", i18n::shortcut(key).into())])
}

/// How far the Run column's text stands in at most, room for a chevron
/// where a row opens and the indent of the deepest row, and its head's name,
/// after the chevron for all the airfoils.
fn run_inset(table: &Table) -> RunInset {
    let chevron = if table.has_chevrons { size::ROW_CHEVRON } else { 0.0 };
    RunInset { cells: chevron + table.max_depth as f32 * size::SEARCH_INDENT, head: chevron }
}

/// What the log's rows look like beside their cells: their lamps, the
/// folders' chevrons, the airfoils' profiles.
struct LogLook<'a> {
    table: &'a Table,
    /// The project's airfoils, where their profiles are drawn.
    file: Option<&'a spline_airfoil_designer::project::ProjectFile>,
    outlines: &'a mut crate::profiles::Profiles,
}

impl Look<Row> for LogLook<'_> {
    fn lamp(&self, i: usize) -> Option<Attention> {
        self.table.lamps[i]
    }

    fn inset(&self, i: usize) -> f32 {
        self.table.depths[i] as f32 * size::SEARCH_INDENT + if self.table.has_chevrons { size::ROW_CHEVRON } else { 0.0 }
    }

    fn fold(&self, i: usize) -> Option<(bool, String)> {
        let (open, search) = match self.table.kinds[i] {
            RowKind::Search { open } => (open, true),
            RowKind::Airfoil { open, runs: true } => (open, false),
            _ => return None,
        };
        Some((open, chevron_tip(open, search, if open { "Left" } else { "Right" })))
    }

    fn sums_up(&self, i: usize) -> bool {
        matches!(self.table.order[i], Row::Airfoil(_))
    }

    fn profile(&mut self, i: usize) -> Option<crate::profiles::Outline> {
        crate::profiles::airfoil_of(self.file?, self.table.airfoils[i]).map(|a| self.outlines.of(a))
    }
}

impl App {
    /// The rows view ([`Grid::show`]), the log following a batch's runs and
    /// keeping its place as rows come and go. Where the rows leave room
    /// below them (all of it without rows), for the empty log's sentence.
    ///
    /// [`Grid::show`]: crate::grid::Grid::show
    fn rows_view(&mut self, ui: &mut Ui, area: Rect, table: &Rc<Table>) -> Rect {
        let p = self.palette.clone();
        let profiles = self.explorer.profiles;
        let laid = self.explorer.grid.lay(ui, &p, area, table, run_inset(table), profiles);
        let view = laid.viewport.height();
        let order = &table.order;
        let reveal = self.table_keys(ui, order, false, laid.page()).or_else(|| self.explorer.grid.take_reveal(order));
        // A batch's newest run: its row brought into view as it comes, while
        // the log follows the batch (a scroll bar dragged on this frame
        // first).
        let newest = self.newest_place(table);
        let mut followed = false;
        let mut scroll = self.kept_offset(ui, table, None, view, laid.content.y);
        if self.explorer.grid.scroll_to[1].is_none() && self.explorer.follow.take_pending(ui, false, laid.content.y) {
            let at = self.explorer.follow.offset(false);
            scroll = newest.map(|i| into_view(i as f32 * ROW, ROW, ROW, at, view, laid.content.y));
            followed = newest.is_some();
        }
        let shown = self.shown_place(table);
        // A compared run's line under the pointer on the profile: its row
        // has the hover fill, as if the pointer were on it.
        let linked = self.explorer.hovered_on_plot.and_then(|r| table.places.get(&r).copied());
        let draw = Draw { list: table, selected: &self.projects.selected, shown, linked, reveal, scroll };
        let mut look = LogLook { table, file: self.projects.file.as_ref().filter(|_| profiles), outlines: &mut self.explorer.outlines };
        let drawn = self.explorer.grid.show(ui, &p, &mut self.store, &laid, draw, &mut look);
        self.head_asked(drawn.head);
        let at = drawn.offset.y;
        self.explorer.drawn = Some(Drawn { table: table.clone(), columns: false, lefts: None, at, view });
        let in_view = |i: usize| i as f32 * ROW >= at - 0.5 && (i + 1) as f32 * ROW <= at + view + 0.5;
        let newest_in_view = newest.map_or(at >= laid.end() - 0.5, in_view);
        self.explorer.follow.drawn(false, at, laid.content.y, followed && reveal.is_none(), newest_in_view);
        // New runs seen (in view or above it) leave the round button's count.
        let seen = ((at + view) / ROW + 0.01).floor().max(0.0) as usize;
        self.explorer.unseen.retain(|row, _| table.places.get(row).is_some_and(|&i| i >= seen));
        let grid = ui.scope_id().with("run_rows");
        let mut menu = drawn.fold_menu.map(Some);
        let mut all = false;
        if table.has_chevrons {
            // Over the rows' chevrons the one for all the airfoils.
            let (rect, clip) = drawn.run_head;
            let centre = egui::pos2(rect.left() + size::CELL_PADDING + size::ROW_CHEVRON / 2.0 - 2.0, rect.center().y + typeface::BASE_LINE / 2.0);
            all = self.all_airfoils_chevron(ui, &p, grid.with("open_all"), centre, clip, table, &mut menu);
        }
        // New runs below the view, or a batch's newest run scrolled away
        // from: the round button at the middle of the foot, its arrow
        // pointing to them, shows them (and follows again).
        let away = newest.filter(|&i| self.explorer.follow.state == Following::Away && !in_view(i));
        let glyph = away.map(|i| if (i as f32) * ROW < at { Glyph::ArrowUp } else { Glyph::ArrowDown });
        self.new_runs_button(ui, &p, grid.with("follow"), laid.rows_rect, false, glyph, laid.end());
        // A right-click on a row: the row menu.
        for response in &drawn.responses {
            self.row_context_menu(response, &|q| drawn.row_at(q).map(|i| order[i]), table);
        }
        self.folders_menu(ui, &p, grid.with("folders_menu"), menu);
        LOG.hold_focus(ui, drawn.clicked.is_some() || drawn.toggle.is_some() || all);
        if let Some((row, open)) = drawn.toggle {
            self.explorer.grid.current = Some(row);
            self.toggle_row(row, open, ui.input(|i| i.modifiers.command));
        } else {
            if let Some((i, modifiers)) = drawn.clicked {
                self.click_run(order[i], order, modifiers);
            }
            if let Some(i) = drawn.double {
                self.load_settings(order[i]);
            }
        }
        drawn.rest
    }

    /// Does what a head of the log was asked.
    fn head_asked(&mut self, asked: Option<HeadAsked>) {
        match asked {
            Some(HeadAsked::PlotAsX(column)) => self.explorer.x_axis = XAxis::Column(column),
            Some(HeadAsked::PlotAsY(column)) => self.explorer.y_column = column,
            Some(HeadAsked::Changed) => {}
            None => return,
        }
        self.filters_changed();
    }

    /// The Columns view: a column per run and a row per column of the log, the
    /// runs' numbers in a head row and the rows' names at the left, both
    /// in view while the rest scrolls. Rows that agree in every run shown
    /// are in pencil, rows that differ in ink; "Only differences" hides
    /// the first. Where the columns leave room right of them (all of the
    /// cells' box without columns), for the empty log's sentence.
    fn columns_view(&mut self, ui: &mut Ui, area: Rect, table: &Rc<Table>) -> Rect {
        let p = self.palette.clone();
        let (pinned, rest) = self.explorer.grid.shown_columns();
        self.explorer.grid.begin_heads(ui);
        let mut settings: Vec<usize> = pinned.into_iter().chain(rest).filter(|&c| c != RUN_COLUMN).collect();
        if self.explorer.only_differences {
            settings.retain(|&c| table.differs[c]);
        }
        let profiles = self.explorer.profiles;
        let height = |c: usize| if c == AIRFOIL_COLUMN && profiles { size::PROFILE_ROW } else { ROW };
        let mut tops = vec![0.0];
        for &c in &settings {
            tops.push(tops.last().unwrap() + height(c));
        }
        let widths = self.explorer.grid.widths(ui, table, run_inset(table), profiles, false);
        let font = FontId::proportional(typeface::BASE);
        let bold = crate::fonts::bold_id(typeface::BASE);
        // The corner: Only differences, then the chevron for all airfoils.
        let all_room = if table.has_chevrons { size::ROW_CHEVRON + size::CONTROL_GAP } else { 0.0 };
        let corner = widgets::checkbox_width(ui, i18n::s("runlog-only-differences")) + 2.0 * size::CELL_PADDING + all_room;
        let names = settings.iter().map(|&c| widths.names[c] + HEAD_EXTRA).fold(corner, f32::max).ceil();
        // A run's column: its widest cell (the profile in the Airfoil row),
        // its number in bold with its lamp (a folder's, an airfoil's or a
        // search's, with its chevron before it), and 12 between columns.
        // The cells are measured once; which rows show only picks among
        // them.
        let key = (ui.ctx().pixels_per_point().to_bits(), settings.clone(), profiles);
        let kept = table.lefts.borrow().as_ref().filter(|(k, _)| *k == key).map(|(_, l)| l.clone());
        let lefts = kept.unwrap_or_else(|| {
            let cells = self.explorer.grid.cell_widths(ui, table);
            let n = COLUMNS.len();
            let mut lefts = Vec::with_capacity(table.rows.len() + 1);
            let mut at = 0.0;
            lefts.push(at);
            for (i, widths) in cells.chunks_exact(n).enumerate() {
                let chevron = if table.kinds[i].opens() { size::ROW_CHEVRON + size::CONTROL_GAP } else { 0.0 };
                let head = widths[RUN_COLUMN] + chevron + 2.0 * (size::LAMP + size::CONTROL_GAP);
                let widest = settings.iter().map(|&c| if c == AIRFOIL_COLUMN && profiles { widths[c].max(size::PROFILE[0]) } else { widths[c] }).fold(head, f32::max);
                at += (widest + size::RUN_COLUMN_GAP).ceil();
                lefts.push(at);
            }
            let lefts = Rc::new(lefts);
            *table.lefts.borrow_mut() = Some((key, lefts.clone()));
            lefts
        });
        let runs = table.rows.len();
        let content = egui::vec2(*lefts.last().unwrap(), *tops.last().unwrap());
        ui.painter().rect_filled(area, 0.0, p.sheet);
        let head = Rect::from_min_size(area.min, egui::vec2(area.width(), HEAD.min(area.height())));
        ui.painter().rect_filled(head, 0.0, p.frame);
        let body = Rect::from_min_max(egui::pos2(area.left(), head.bottom()), area.max.max(head.left_bottom()));
        self.explorer.grid.names = egui::vec2(names, 0.0);
        let mut bars = [false; 2];
        for _ in 0..2 {
            bars[0] = content.x > body.width() - names - if bars[1] { size::SCROLL_BAR } else { 0.0 };
            bars[1] = content.y > body.height() - if bars[0] { size::SCROLL_BAR } else { 0.0 };
        }
        let right = (body.right() - if bars[1] { size::SCROLL_BAR } else { 0.0 }).max(body.left());
        let bottom = (body.bottom() - if bars[0] { size::SCROLL_BAR } else { 0.0 }).max(body.top());
        let viewport = Rect::from_min_max(egui::pos2((body.left() + names).min(right), body.top()), egui::pos2(right, bottom));
        let heads = Rect::from_min_max(egui::pos2(viewport.left(), head.top()), egui::pos2(viewport.right(), head.bottom()));
        let order = &table.order;
        let reveal = self.table_keys(ui, order, true, 1).or_else(|| self.explorer.grid.take_reveal(order));
        // The wheel scrolls through the runs: sideways, where the rows all
        // show and there is nothing to scroll down to.
        if !bars[1] && ui.rect_contains_pointer(area) {
            ui.input_mut(|i| {
                if i.smooth_scroll_delta.x == 0.0 {
                    i.smooth_scroll_delta = egui::vec2(i.smooth_scroll_delta.y, 0.0);
                }
            });
        }
        let grid = ui.scope_id().with("run_columns_view");
        let mut area_ = egui::ScrollArea::both()
            .id_salt("run_columns_view")
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        // A batch's newest run: its column brought into view as it comes.
        let newest = self.newest_place(table);
        let mut followed = false;
        let kept = self.kept_offset(ui, table, Some(&lefts), viewport.width(), content.x);
        if let Some(x) = self.explorer.grid.scroll_to[0].take() {
            area_ = area_.horizontal_scroll_offset(x);
        } else if self.explorer.follow.take_pending(ui, true, content.x) {
            if let Some(i) = newest {
                let at = self.explorer.follow.offset(true);
                area_ = area_.horizontal_scroll_offset(into_view(lefts[i], lefts[i + 1] - lefts[i], 0.0, at, viewport.width(), content.x));
                followed = true;
            }
        } else if let Some(x) = kept {
            area_ = area_.horizontal_scroll_offset(x);
        }
        if let Some(y) = self.explorer.grid.scroll_to[1].take() {
            area_ = area_.vertical_scroll_offset(y);
        }
        let focused = ui.memory(|m| m.has_focus(table_focus()));
        let shown = self.shown_place(table);
        let current = self.explorer.grid.current.and_then(|c| table.places.get(&c).copied()).or(shown);
        let run_at = |x: f32, offset: f32| -> Option<usize> {
            let x = x - viewport.left() + offset;
            let i = lefts.partition_point(|&l| l <= x);
            (i >= 1 && i <= runs).then(|| i - 1)
        };
        let columns_area = Rect::from_min_max(heads.min, viewport.max);
        let mut drawn = egui::Vec2::ZERO;
        let mut hovered = None;
        let mut clicked: Option<(usize, egui::Modifiers)> = None;
        let mut double = None;
        let mut cells_ui = ui.new_child(egui::UiBuilder::new().max_rect(viewport));
        cells_ui.set_clip_rect(viewport.intersect(ui.clip_rect()));
        let selected = &self.projects.selected;
        let file = self.projects.file.as_ref();
        let outlines = &mut self.explorer.outlines;
        let scrolled = area_.show_viewport(&mut cells_ui, |ui, visible| {
            scroll_pinned(ui, area, viewport);
            drawn = visible.min.to_vec2();
            let (all, _) = ui.allocate_exact_size(content, Sense::hover());
            let over = |r: Rect| ui.ctx().rect_contains_pointer(ui.layer_id(), r);
            hovered = ui.ctx().pointer_hover_pos().filter(|_| over(columns_area)).and_then(|q| run_at(q.x, drawn.x));
            let first = lefts.partition_point(|&x| x <= visible.left()).saturating_sub(1).min(runs);
            let end = lefts.partition_point(|&x| x < visible.right()).min(runs);
            let rows = tops.partition_point(|&y| y <= visible.top()).saturating_sub(1).min(settings.len())..tops.partition_point(|&y| y < visible.bottom()).min(settings.len());
            // The bands of the rows, then the runs' fills over them.
            for k in rows.clone() {
                if (k / 3) % 2 == 1 {
                    let band = Rect::from_min_max(egui::pos2(viewport.left(), all.top() + tops[k]), egui::pos2(viewport.right(), all.top() + tops[k + 1]));
                    ui.painter().rect_filled(band, 0.0, p.band);
                }
            }
            for i in first..end {
                let (id, cells) = &table.rows[i];
                let column = Rect::from_min_max(egui::pos2(all.left() + lefts[i], viewport.top()), egui::pos2(all.left() + lefts[i + 1], viewport.bottom()));
                if let Some(fill) = row_fill(&p, 0, selected.contains(id), hovered == Some(i)) {
                    ui.painter().rect_filled(column, 0.0, fill);
                }
                for k in rows.clone() {
                    let c = settings[k];
                    let rect = Rect::from_min_max(egui::pos2(column.left(), all.top() + tops[k]), egui::pos2(column.right(), all.top() + tops[k + 1]));
                    let color = if table.differs[c] { p.ink } else { p.pencil };
                    let cell = &cells[c];
                    let (text, color) = if cell.0 == Cell::Empty { (NOT_USED, p.pencil) } else { (cell.1.as_str(), color) };
                    if c == AIRFOIL_COLUMN && profiles {
                        // The profile centred over the name: the outline,
                        // not its box, which a thick one does not fill.
                        if let Some(airfoil) = file.and_then(|f| crate::profiles::airfoil_of(f, table.airfoils[i])) {
                            let outline = outlines.of(airfoil);
                            let [pw, ph] = size::PROFILE;
                            let left = rect.center().x - crate::profiles::width(&outline) / 2.0;
                            let profile = Rect::from_min_size(egui::pos2(left, rect.top() + size::CONTROL_GAP), egui::vec2(pw, ph));
                            let own = shown == Some(i) && !matches!(id, Row::Airfoil(_));
                            crate::profiles::paint(ui.painter(), profile, &outline, if own { p.ink } else { p.pencil });
                        }
                        ui.painter().text(egui::pos2(rect.center().x, rect.bottom() - ROW / 2.0), egui::Align2::CENTER_CENTER, text, font.clone(), color);
                    } else {
                        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, text, font.clone(), color);
                    }
                    name_cell(ui, &LOG, grid.with((id, c)), rect, viewport, cell);
                }
            }
            if let Some(i) = reveal.filter(|&i| i < runs) {
                let line = Rect::from_min_size(egui::pos2(all.left() + lefts[i], all.top() + visible.center().y), egui::vec2(lefts[i + 1] - lefts[i], 0.0));
                ui.scroll_to_rect(line, None);
            }
        });
        let offset = scrolled.state.clamped_offset();
        (self.explorer.grid.scrolled, self.explorer.grid.scrolled_across) = (offset.x, offset.y);
        self.explorer.drawn = Some(Drawn { table: table.clone(), columns: true, lefts: Some(lefts.clone()), at: offset.x, view: viewport.width() });
        let in_view = |i: usize| lefts[i] >= offset.x - 0.5 && lefts[i + 1] <= offset.x + viewport.width() + 0.5;
        let newest_in_view = newest.map_or(offset.x >= content.x - viewport.width() - 0.5, in_view);
        self.explorer.follow.drawn(true, offset.x, content.x, followed && reveal.is_none(), newest_in_view);
        // New runs seen (in view or left of it) leave the round button's
        // count.
        let seen = lefts[1..].partition_point(|&x| x <= offset.x + viewport.width() + 0.5);
        self.explorer.unseen.retain(|row, _| table.places.get(row).is_some_and(|&i| i >= seen));
        // A click anywhere in a run's column, its head too, picks it.
        let response = ui.interact(columns_area, grid.with("columns"), Sense::CLICK);
        if response.clicked() {
            clicked = response.interact_pointer_pos().and_then(|q| run_at(q.x, drawn.x)).map(|i| (i, ui.input(|i| i.modifiers)));
        }
        if response.double_clicked() {
            double = response.interact_pointer_pos().and_then(|q| run_at(q.x, drawn.x));
        }
        // A right-click on a run's column: the row menu.
        self.row_context_menu(&response, &|q: egui::Pos2| run_at(q.x, drawn.x).map(|i| table.order[i]), table);
        // The head row: the runs' numbers, the shown run's in bold under an
        // ink bar, each with its lamp; a folder (an airfoil, its run count
        // in pencil, or a search) with its chevron before its name, which
        // opens it to its runs, as columns after it.
        let painter = ui.painter().with_clip_rect(heads.intersect(ui.clip_rect()));
        let first = lefts.partition_point(|&x| x <= drawn.x).saturating_sub(1).min(runs);
        let end = lefts.partition_point(|&x| x < drawn.x + viewport.width()).min(runs);
        let mut toggle: Option<(Row, bool)> = None;
        // The chevron the folders' menu is asked for on.
        let mut menu = None;
        for i in first..end {
            let (id, cells) = &table.rows[i];
            let rect = Rect::from_min_max(egui::pos2(viewport.left() + lefts[i] - drawn.x, head.top()), egui::pos2(viewport.left() + lefts[i + 1] - drawn.x, head.bottom()));
            if self.projects.selected.contains(id) {
                painter.rect_filled(rect, 0.0, p.selected);
            } else if hovered == Some(i) {
                painter.rect_filled(rect, 0.0, p.raised);
            }
            if shown == Some(i) {
                painter.rect_filled(Rect::from_min_size(rect.min, egui::vec2(rect.width(), size::SHOWN_BAR)), 0.0, p.ink);
            }
            // The shown run's own column in bold; a folder it stands inside
            // wears the bar only.
            let airfoil_row = matches!(id, Row::Airfoil(_));
            let f = if shown == Some(i) && !airfoil_row { bold.clone() } else { font.clone() };
            let color = if airfoil_row { p.pencil } else { p.ink };
            let opens = match table.kinds[i] {
                RowKind::Search { open } => Some((open, true)),
                RowKind::Airfoil { open, runs: true } => Some((open, false)),
                _ => None,
            };
            match opens {
                Some((open, search)) => {
                    let galley = painter.layout_no_wrap(cells[RUN_COLUMN].1.clone(), f, color);
                    let group = size::ROW_CHEVRON + size::CONTROL_GAP + galley.size().x;
                    let left = (rect.center().x - group / 2.0).round();
                    let centre = egui::pos2(left + size::ROW_CHEVRON / 2.0, rect.center().y);
                    let hit = Rect::from_center_size(centre, egui::vec2(size::ROW_CHEVRON + size::CONTROL_GAP, HEAD)).intersect(heads);
                    let chevron = ui.interact(hit, grid.with(("open_column", id)), Sense::click());
                    let glyph = if open { Glyph::ChevronDown } else { Glyph::ChevronRight };
                    glyph.paint(&painter, centre, size::ROW_CHEVRON, if chevron.hovered() { p.ink } else { p.pencil });
                    if chevron.has_focus() {
                        let around = Rect::from_center_size(centre, egui::vec2(size::ROW_CHEVRON, HEAD - 2.0 * size::CONTROL_GAP)).intersect(hit);
                        painter.add(widgets::focus_border(&p, around, widgets::control_radius()));
                    }
                    let x = left + size::ROW_CHEVRON + size::CONTROL_GAP;
                    painter.galley(egui::pos2(x, rect.center().y - galley.size().y / 2.0), galley, color);
                    let tip = chevron_tip(open, search, if open { "Up" } else { "Down" });
                    if chevron.secondary_clicked() {
                        menu = Some(Some(*id));
                    }
                    if chevron.on_hover_text(tip).clicked() {
                        toggle = Some((*id, !open));
                    }
                }
                None => {
                    painter.text(rect.center(), egui::Align2::CENTER_CENTER, &cells[RUN_COLUMN].1, f, color);
                }
            }
            if let Some(lamp) = table.lamps[i] {
                let color = if lamp.alert() { p.alert } else { p.pencil };
                lamp.glyph().paint(&painter, egui::pos2(rect.left() + size::RUN_COLUMN_GAP / 2.0 + size::LAMP / 2.0, rect.center().y), size::LAMP, color);
            }
            name_cell(ui, &LOG, grid.with((id, RUN_COLUMN)), rect, heads, &cells[RUN_COLUMN]);
        }
        // The focus column: the same outline inside it.
        if let Some(i) = current.filter(|_| focused && *lefts.last().unwrap() > 0.0) {
            let rect = Rect::from_min_max(egui::pos2(viewport.left() + lefts[i] - drawn.x, head.top()), egui::pos2(viewport.left() + lefts[i + 1] - drawn.x, viewport.bottom()));
            ui.painter().with_clip_rect(columns_area.intersect(ui.clip_rect())).add(widgets::focus_border(&p, rect, egui::CornerRadius::ZERO));
        }
        // The corner: Only differences.
        let corner_rect = Rect::from_min_max(head.min, egui::pos2(viewport.left(), head.bottom()));
        let mut corner_ui = ui.new_child(egui::UiBuilder::new().max_rect(corner_rect.shrink2(egui::vec2(size::CELL_PADDING, 0.0))).layout(Layout::left_to_right(Align::Center)));
        corner_ui.set_clip_rect(corner_rect.intersect(ui.clip_rect()));
        let mut only = self.explorer.only_differences;
        let tip = i18n::s("runlog-only-differences-tip");
        if widgets::checkbox(&mut corner_ui, &p, &mut only, i18n::s("runlog-only-differences")).on_hover_text(tip).clicked() {
            self.set_only_differences(only);
        }
        let mut all = false;
        if table.has_chevrons {
            let centre = egui::pos2(corner_rect.right() - size::CELL_PADDING - size::ROW_CHEVRON / 2.0, corner_rect.center().y);
            all = self.all_airfoils_chevron(ui, &p, grid.with("open_all"), centre, corner_rect, table, &mut menu);
        }
        // The rows' names, as heads: a click sorts, the funnel filters.
        let names_rect = Rect::from_min_max(body.min, egui::pos2(viewport.left(), bottom));
        for (k, &c) in settings.iter().enumerate() {
            let rect = Rect::from_min_size(egui::pos2(body.left(), body.top() + tops[k] - drawn.y), egui::vec2(names, height(c)));
            if !rect.intersects(names_rect) {
                continue;
            }
            // The rows' band of three reaches across their names.
            if (k / 3) % 2 == 1 {
                ui.painter().with_clip_rect(names_rect.intersect(ui.clip_rect())).rect_filled(rect, 0.0, p.band);
            }
            let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(rect));
            cell.set_clip_rect(names_rect.intersect(ui.clip_rect()));
            let asked = self.explorer.grid.head_cell(&mut cell, &p, &mut self.store, c, true, false, 0.0, &[column_label(c).to_string()]);
            self.head_asked(asked);
        }
        let rule = egui::Stroke::new(1.0, p.rule);
        ui.painter().hline(head.x_range(), head.bottom() - 0.5, rule);
        ui.painter().vline(viewport.left() - 0.5, egui::Rangef::new(head.top(), bottom), rule);
        let tracks = [
            // Along the whole box, under the row names too (as in the rows).
            Rect::from_min_max(egui::pos2(body.left(), bottom), egui::pos2(viewport.right(), body.bottom())),
            Rect::from_min_max(egui::pos2(right, body.top()), egui::pos2(body.right(), bottom)),
        ];
        for (axis, sideways) in [(0, true), (1, false)] {
            if !bars[axis] {
                continue;
            }
            let (at, all, view) = if sideways { (offset.x, content.x, viewport.width()) } else { (offset.y, content.y, viewport.height()) };
            if let Some(to) = widgets::scroll_bar(ui, &p, grid.with(("bar", axis)), tracks[axis], at, all, view, sideways) {
                self.explorer.grid.scroll_to[axis] = Some(to);
                ui.ctx().request_repaint();
            }
        }
        // New runs to the right of the view, or a batch's newest run
        // scrolled away from: the round button at the middle of the right
        // edge.
        let away = newest.filter(|&i| self.explorer.follow.state == Following::Away && !in_view(i));
        let glyph = away.map(|i| if lefts[i] < offset.x { Glyph::ArrowLeft } else { Glyph::ArrowRight });
        self.new_runs_button(ui, &p, grid.with("follow"), viewport, true, glyph, (content.x - viewport.width()).max(0.0));
        self.folders_menu(ui, &p, grid.with("folders_menu"), menu);
        LOG.hold_focus(ui, clicked.is_some() || toggle.is_some() || all);
        if let Some((row, open)) = toggle {
            self.explorer.grid.current = Some(row);
            self.toggle_row(row, open, ui.input(|i| i.modifiers.command));
        } else {
            if let Some((i, modifiers)) = clicked {
                self.click_run(order[i], order, modifiers);
            }
            if let Some(i) = double {
                self.load_settings(order[i]);
            }
        }
        let after = (viewport.left() + content.x - drawn.x).clamp(viewport.left(), viewport.right());
        Rect::from_min_max(egui::pos2(after, viewport.top()), viewport.max)
    }

}

impl App {
    /// The values of a column among the rows the other filters let
    /// through, plus the excluded ones, each with how many of those rows
    /// hold it; blanks last, numbers first.
    pub(crate) fn column_values(&self, column: usize) -> Vec<Value> {
        let filters = &self.explorer.grid.filters;
        let others = self.explorer.grid.matcher(Some(column));
        let mut values = Values::of(column, filters);
        // The rows' cells as the log has them (`RowCells`).
        let mut made = self.explorer.row_cells.borrow_mut();
        made.keep_for_point();
        // Each with what the filter matches of it.
        let runs: Vec<(Cells, Cells, AirfoilKey)> = self
            .projects
            .runs()
            .iter()
            .map(|r| {
                let cells = self.run_row_cells(&mut made, r);
                (made.filtered(Row::Run(r.number), &cells), cells, r.airfoil)
            })
            .collect();
        let searches: Vec<(Cells, Cells, AirfoilKey)> = self
            .projects
            .searches()
            .iter()
            .filter_map(|s| {
                let cells = self.search_row_cells(&mut made, s)?;
                Some((made.filtered(Row::Search(s.number), &cells), cells, s.airfoil))
            })
            .collect();
        drop(made);
        for (filtered, cells, airfoil) in runs.into_iter().chain(searches) {
            values.offer(&cells, airfoil, others.matches(&filtered));
        }
        // An airfoil not fitted is a row of its name and alignment (not in
        // the Chart), which those columns filter (and no others do).
        if NOT_FITTED_COLUMNS.contains(&column) && self.explorer.grouped() {
            let fitted: HashSet<AirfoilKey> = self.projects.runs().iter().map(|r| r.airfoil).collect();
            for a in self.projects.airfoils().iter().filter(|a| !fitted.contains(&a.key)) {
                let make = || airfoil_cells(0, a.outline.display_name(), a.align, None);
                let cells = Rc::new(make());
                let filtered = english_cells(&cells, || Some(make())).unwrap_or_else(|| cells.clone());
                values.offer(&cells, a.key, others.matches_not_fitted(&filtered));
            }
        }
        values.sorted()
    }

    /// The drop-down of a column's filter, while it is open
    /// ([`Grid::show_popup`]).
    ///
    /// [`Grid::show_popup`]: crate::grid::Grid::show_popup
    pub(crate) fn column_popup(&mut self, ctx: &egui::Context) {
        let stamp = self.projects.stamp;
        if let Some(column) = self.explorer.grid.popup_asks(stamp) {
            let values = self.column_values(column);
            self.explorer.grid.popup_counted(stamp, values);
        }
        let file = self.projects.file.as_ref().filter(|_| self.explorer.profiles);
        let outlines = &mut self.explorer.outlines;
        if self.explorer.grid.show_popup(ctx, &self.palette, |airfoil| crate::profiles::airfoil_of(file?, airfoil).map(|a| outlines.of(a))) {
            self.filters_changed();
        }
    }
}

#[cfg(test)]
mod i18n_tests {
    use super::*;
    use crate::grid::{filtered_cells, head_lines, more_text, token_text};
    use crate::i18n::{Locale, ThreadLocale};

    fn rows(runs: u32, searches: u32, airfoils: u32) -> BTreeSet<Row> {
        let mut rows: BTreeSet<Row> = (0..runs).map(Row::Run).collect();
        rows.extend((0..searches).map(Row::Search));
        rows.extend((0..airfoils).map(|k| Row::Airfoil(AirfoilKey(k))));
        rows
    }

    #[test]
    fn the_english_texts_the_tests_find_are_the_messages() {
        let _en = ThreadLocale::new(Locale::En);
        for (id, text) in [
            ("runlog-no-project-hint", NO_PROJECT_HINT),
            ("runlog-no-match-hint", NO_MATCH_HINT),
            ("runlog-no-airfoil-match-hint", NO_AIRFOIL_MATCH_HINT),
            ("runlog-chart-empty-hint", CHART_EMPTY_HINT),
            ("runlog-sweep-chart-tip", SWEEP_CHART_TIP),
            ("runlog-no-attention", NO_ATTENTION),
            ("runlog-no-other-attention", NO_OTHER_ATTENTION),
            ("runlog-no-run-in-box", NO_RUN_IN_BOX),
            ("runlog-follow-tip", FOLLOW_TIP),
        ] {
            assert_eq!(i18n::t(id), text, "{id}");
        }
    }

    #[test]
    fn counts_of_rows_and_new_runs_are_whole_sentences() {
        let _en = ThreadLocale::new(Locale::En);
        assert_eq!(rows_words(&rows(3, 0, 0)), "3 runs");
        assert_eq!(rows_words(&rows(2, 1, 0)), "2 runs and 1 search");
        assert_eq!(rows_words(&rows(0, 1, 2)), "2 airfoils and 1 search");
        assert_eq!(rows_words(&rows(1, 2, 1)), "1 run, 1 airfoil and 2 searches");
        assert_eq!(rows_words(&BTreeSet::new()), "0 runs");
        let unseen = BTreeMap::from([(Row::Run(7), 1)]);
        assert_eq!(new_runs_text(&unseen, false), "1 new run below. Ctrl+End shows it");
        let unseen = BTreeMap::from([(Row::Run(7), 1), (Row::Airfoil(AirfoilKey(1)), 1600)]);
        assert_eq!(new_runs_text(&unseen, true), "1,601 new runs to the right, 1,600 of them in 1 airfoil. Ctrl+End shows them");

        let _de = ThreadLocale::new(Locale::De);
        assert_eq!(rows_words(&rows(2, 1, 0)), "2 Läufe und 1 Suche");
        assert_eq!(rows_words(&rows(1, 2, 1)), "1 Lauf, 1 Profil und 2 Suchen");
        assert_eq!(new_runs_text(&unseen, true), "1,601 neue Läufe weiter rechts, davon 1,600 in 1 Profil. Strg+Ende zeigt sie an");
        let unseen = BTreeMap::from([(Row::Airfoil(AirfoilKey(1)), 2), (Row::Airfoil(AirfoilKey(2)), 3)]);
        assert_eq!(new_runs_text(&unseen, false), "5 neue Läufe weiter unten, in 2 Profilen. Strg+Ende zeigt sie an");
        // The key's German name is the catalog's (`i18n-key-left`).
        assert_eq!(chevron_tip(true, false, "Left"), format!("Läufe dieses Profils ausblenden ({}), mit Strg die aller Profile", i18n::shortcut("Left")));
        assert_ne!(i18n::shortcut("Left"), "Left");
        assert_eq!(more_text(3), "3 weitere");
    }

    #[test]
    fn tokens_say_their_filter_in_the_language() {
        let all: BTreeSet<String> = ["3", "4", "5", "6", ""].map(String::from).into();
        let out: BTreeSet<String> = ["6", ""].map(String::from).into();
        let degree = crate::runs::column_named("Degree").unwrap();
        {
            let _en = ThreadLocale::new(Locale::En);
            assert_eq!(token_text(&LOG, degree, None, &out, &all), "Degree: not Not used, 6");
            assert_eq!(token_text(&LOG, degree, None, &all, &all), "Degree: none");
        }
        let _de = ThreadLocale::new(Locale::De);
        assert!(token_text(&LOG, degree, None, &out, &all).ends_with(": nicht Nicht verwendet, 6"));
        assert!(token_text(&LOG, degree, None, &all, &all).ends_with(": keine"));
    }

    #[test]
    fn columns_are_named_in_the_language_and_keep_their_english() {
        {
            let _en = ThreadLocale::new(Locale::En);
            for c in 0..COLUMNS.len() {
                assert_eq!(column_label(c), COLUMNS[c].name);
                assert_eq!(column_tip(c), COLUMNS[c].tooltip, "{}", COLUMNS[c].name);
            }
        }
        let _de = ThreadLocale::new(Locale::De);
        assert_eq!(column_label(RUN_COLUMN), "Lauf");
        assert_eq!(column_label(MAX_DEVIATION_COLUMN), "Maximale Abweichung");
        assert_eq!(head_lines(column_label(MAX_DEVIATION_COLUMN), &|t: &str| t.len() as f32).0, ["Maximale", "Abweichung"]);
        assert_eq!(crate::runs::caption(GROUPS[0].0), "Ergebnisse");
        let _p = ThreadLocale::pseudo();
        for line in head_lines(column_label(MAX_DEVIATION_COLUMN), &|t: &str| t.len() as f32).0 {
            assert!(!i18n::outside_markers(&line).chars().any(char::is_alphabetic), "{line}");
        }
    }

    #[test]
    fn a_filter_finds_a_row_by_its_english_words_too() {
        let converged = crate::runs::column_named("Converged").unwrap();
        let knots = crate::runs::column_named("Knots").unwrap();
        let make = |b: bool, knots_text: &str| {
            let mut cells = vec![(Cell::Empty, String::new()); COLUMNS.len()];
            cells[converged] = (Cell::Bool(b), i18n::t(if b { "core-cell-yes" } else { "core-cell-no" }));
            cells[knots] = (Cell::Text(knots_text.into()), knots_text.into());
            cells
        };
        let english = i18n::english(|| make(true, "Free"));
        let _de = ThreadLocale::new(Locale::De);
        let shown: Cells = Rc::new(make(true, "Frei"));
        let filtered = filtered_cells(&shown, english).expect("texts differ");
        assert_eq!(&filtered[..COLUMNS.len()], &shown[..], "the cells shown keep their places");
        let shows = |text: &str| crate::runs::Filters { text: text.into(), ..Default::default() }.matcher(None).shows(&filtered);
        for word in ["ja", "yes", "frei", "free", "=Free", "=frei"] {
            assert!(shows(word), "{word}");
        }
        for word in ["nein", "no", "!=free", "!=frei", "fixed"] {
            assert!(!shows(word), "{word}");
        }
        // A column's filter keeps to the texts shown.
        let mut filters = crate::runs::Filters::default();
        filters.excluded.insert(knots, ["Frei".to_string()].into());
        assert!(!filters.matcher(None).shows(&filtered));
        let english = i18n::english(|| make(true, "Free"));
        let _en = ThreadLocale::new(Locale::En);
        assert!(filtered_cells(&Rc::new(english.clone()), english).is_none(), "nothing differs in English");
    }

    #[test]
    fn the_log_texts_go_through_the_catalog() {
        let _p = ThreadLocale::pseudo();
        let unseen = BTreeMap::from([(Row::Run(7), 1), (Row::Search(2), 4), (Row::Airfoil(AirfoilKey(1)), 2)]);
        let texts = [
            rows_words(&rows(1, 2, 3)),
            new_runs_text(&unseen, false),
            new_runs_text(&unseen, true),
            chevron_tip(false, true, "Right"),
            more_text(2),
            Empty::Fit("e387".into()).text(),
            Empty::NoValues.text(),
        ];
        for text in texts {
            let left = i18n::outside_markers(&text).replace("e387", "");
            assert!(!left.chars().any(char::is_alphabetic), "{text:?} leaves {left:?}");
        }
    }
}
