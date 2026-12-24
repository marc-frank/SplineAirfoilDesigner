//! The run log: the runs of the project in a filterable table,
//! their details, and the comparison plot of the shown runs.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{self, Key, RichText, Sense, Ui};
use spline_airfoil_designer::formatting::{fixed, number, tab_row};
use spline_airfoil_designer::geometry::Cut;
use spline_airfoil_designer::models::{FitResult, IterationRecord, OptimizationConfig, SplineConfig, ToleranceMetric};
use spline_airfoil_designer::project::{AirfoilKey, AlignTo, Origin, ProjectAirfoil, ProjectFile, Run, Search};

use crate::app::App;
use crate::grid::Grid;
use crate::i18n;
use crate::runs::{compare, lamp_cell, row, search_attention, Cell, XAxis, COLUMNS, CONTROL_POINTS_COLUMN, LAMP_COLUMN, RMS_DEVIATION_COLUMN};
use crate::theme::{size, Palette};
use crate::widgets;

/// The project of the window.
#[derive(Default)]
pub struct Projects {
    /// Which project this is: a number no other project of the session
    /// has ([`Self::new`]). A save the browser answers later is booked to
    /// the project it was made of ([`App::save_answered`]).
    pub id: u64,
    pub file: Option<ProjectFile>,
    pub path: Option<PathBuf>,
    /// The browser's number of the latest save of the project that it
    /// wrote (0: none): a save that began earlier and is written after
    /// it does not make its file the project's.
    pub written: u64,
    /// The project's file as this window read it or last wrote it: a save
    /// over it asks first where something else wrote it since
    /// ([`App::save_project_then`]). The browser's web/fs.js keeps its own.
    pub seen: Option<spline_airfoil_designer::project::FileMark>,
    pub modified: bool,
    /// What each deletion took away, latest last.
    pub deleted: Vec<Deleted>,
    /// The selected rows of the run table.
    pub selected: BTreeSet<Row>,
    /// The airfoil on screen.
    pub current: Option<AirfoilKey>,
    /// The file each airfoil was read from in this session.
    pub sources: BTreeMap<AirfoilKey, String>,
    /// Set anew ([`Self::touch`]) with every change to the airfoils, runs
    /// and searches: what was made from them is out of date when it differs.
    pub stamp: u64,
    /// Set anew with [`Self::stamp`], and where only shapes the background
    /// measuring took came to the runs ([`Self::shapes_measured`]), which
    /// the list of the mixes shows and the log does not.
    pub shapes: u64,
    /// Set anew ([`Self::changed`]) with every change that makes the
    /// project unsaved. Unlike [`Self::stamp`], the measures the background
    /// measuring hands the project leave it, as they do not make the
    /// project unsaved: a close accepted on it asks nothing again while it
    /// is the same ([`App::left_behind`]), and a save leaves the project
    /// saved where it is the same as when the save began
    /// ([`crate::actions::Saving`]).
    pub change: u64,
}

/// A number no earlier call returned.
pub(crate) fn next_stamp() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// What one deletion took away, to restore: each item goes back to its
/// place by its number (an airfoil by its key), which no other takes.
#[derive(Default)]
pub struct Deleted {
    airfoils: Vec<Arc<ProjectAirfoil>>,
    runs: Vec<Arc<Run>>,
    searches: Vec<Arc<Search>>,
    /// The searches that stayed while the fit they ended on went, with that
    /// fit: (search, fit).
    ended_on: Vec<(u32, u32)>,
}

impl Deleted {
    /// What it took away, as the status of the deletion and that of its
    /// restoring say it: "naca0012 and its 2 runs" with airfoils
    /// ([`Removal::words`]), "3 runs and 1 tolerance search" without.
    fn words(&self) -> String {
        let (k, n) = (self.runs.len(), self.searches.len());
        let Some(first) = self.airfoils.first() else {
            let runs = (k > 0).then(|| i18n::tf("runlog-taken-runs", &[("runs", i18n::count(k))]));
            let searches = (n > 0).then(|| i18n::tf("runlog-removal-other-searches", &[("searches", i18n::count(n))]));
            return i18n::and_list(&[runs, searches].into_iter().flatten().collect::<Vec<_>>());
        };
        let airfoils: BTreeSet<AirfoilKey> = self.airfoils.iter().map(|a| a.key).collect();
        let own_runs = self.runs.iter().filter(|r| airfoils.contains(&r.airfoil)).count();
        let other_searches = self.searches.iter().filter(|s| !airfoils.contains(&s.airfoil)).count();
        let removal = Removal { airfoils: airfoils.into_iter().collect(), own_runs, other_runs: k - own_runs, other_searches, ..Removal::default() };
        removal.words(first.outline.display_name())
    }

    /// Edit > Restore's item for it, its access key marked ("Restore 3
    /// &deleted runs"), the name's own `&` doubled: one message a
    /// language, so the key falls on the right word. Without runs it says
    /// the airfoils, or the searches.
    pub(crate) fn restore_label(&self) -> String {
        match (self.runs.len(), &self.airfoils[..], self.searches.len()) {
            (0, [a], _) => i18n::tf("runlog-restore-airfoil-menu", &[("name", a.outline.display_name().replace('&', "&&").into())]),
            (0, [], n) if n > 0 => i18n::tf("runlog-restore-searches-menu", &[("searches", i18n::count(n))]),
            (0, [_, ..], _) => i18n::tf("runlog-restore-airfoils-menu", &[("airfoils", i18n::count(self.airfoils.len()))]),
            (k, ..) => i18n::tf("runlog-restore-runs-menu", &[("runs", i18n::count(k))]),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.airfoils.is_empty() && self.runs.is_empty() && self.searches.is_empty()
    }

    /// The runs it took away, to give them what was measured of them
    /// meanwhile ([`crate::measuring`]): restored, they have it.
    pub(crate) fn runs_mut(&mut self) -> impl Iterator<Item = &mut Arc<Run>> {
        self.runs.iter_mut()
    }

    /// Forgets the deleted fits of a search that is run again: they are of
    /// the search it replaces, as the fits that were not deleted are.
    pub(crate) fn forget_fits_of(&mut self, search: u32) {
        self.runs.retain(|r| r.search != Some(search));
        self.ended_on.retain(|&(s, _)| s != search);
    }

    /// Whether restoring it would bring back run `number`, or anything of
    /// airfoil `key` where one is given.
    pub(crate) fn holds(&self, key: Option<AirfoilKey>, number: u32) -> bool {
        self.runs.iter().any(|r| r.number == number || Some(r.airfoil) == key)
            || self.airfoils.iter().any(|a| Some(a.key) == key)
            || self.searches.iter().any(|s| Some(s.airfoil) == key)
    }

    /// Forgets the deleted runs and searches of airfoil `key`, whose
    /// outline was replaced (a mix changed): they were fitted to the outline
    /// that is gone, which restored they would claim as theirs.
    pub(crate) fn forget_runs_of(&mut self, key: AirfoilKey) {
        let gone: HashSet<u32> = self.runs.iter().filter(|r| r.airfoil == key).map(|r| r.number).collect();
        self.runs.retain(|r| r.airfoil != key);
        self.searches.retain(|s| s.airfoil != key);
        self.ended_on.retain(|(_, fit)| !gone.contains(fit));
    }
}

/// Where the project keeps a fit offered to it ([`App::add_run`],
/// [`App::add_search`]): the run a job ends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kept {
    /// As this run (a search: as the fit it ended on).
    Stored(u32),
    /// Not: a cancelled fit does not replace the finished run of the same
    /// settings, which the project keeps, this one (a search: the fit that
    /// finished search ended on).
    Finished(u32),
}

impl Kept {
    /// The run it is.
    pub(crate) fn run(self) -> u32 {
        match self {
            Kept::Stored(number) | Kept::Finished(number) => number,
        }
    }
}

/// A row of the run table: a run (a run of its own or a fit of a search),
/// or a tolerance search, by its number; or an airfoil, by its key, the
/// folder of its runs and searches in the Rows and the Columns views.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Row {
    Run(u32),
    Search(u32),
    Airfoil(AirfoilKey),
}

impl Row {
    /// The search of a search's row.
    pub fn search(self) -> Option<u32> {
        match self {
            Row::Search(number) => Some(number),
            Row::Run(_) | Row::Airfoil(_) => None,
        }
    }

    /// The airfoil of an airfoil's row.
    pub fn airfoil(self) -> Option<AirfoilKey> {
        match self {
            Row::Airfoil(key) => Some(key),
            Row::Run(_) | Row::Search(_) => None,
        }
    }
}

impl Projects {
    /// A project of its own, empty: New project, or one being opened.
    pub fn new() -> Self {
        Projects { id: next_stamp(), ..Default::default() }
    }

    /// Says that the airfoils, runs or searches changed.
    pub fn touch(&mut self) {
        self.stamp = next_stamp();
        self.shapes = self.stamp;
    }

    /// Says that runs got the shapes they lacked, and nothing else.
    pub fn shapes_measured(&mut self) {
        self.shapes = next_stamp();
    }

    /// Says that the airfoils, runs or searches changed in a way the
    /// project's file does not hold yet: the project is unsaved.
    pub fn changed(&mut self) {
        self.modified = true;
        self.change = next_stamp();
        self.touch();
    }

    /// [`Self::changed`] of runs or searches added, replaced, deleted,
    /// restored or aligned: keeps the selection to the rows the project
    /// still has, too. What plots them is made again apart
    /// ([`App::runs_redrawn`]).
    pub fn runs_changed(&mut self) {
        self.changed();
        let file = &self.file;
        self.selected.retain(|row| {
            file.as_ref().is_some_and(|f| match *row {
                Row::Run(n) => f.run(n).is_some(),
                Row::Search(n) => f.search(n).is_some(),
                Row::Airfoil(key) => f.airfoil(key).is_some(),
            })
        });
    }

    /// Forgets the deleted runs and searches of airfoil `key`: what they
    /// were fitted to is gone.
    pub(crate) fn forget_deleted_of(&mut self, key: AirfoilKey) {
        for batch in &mut self.deleted {
            batch.forget_runs_of(key);
        }
        self.deleted.retain(|d| !d.is_empty());
    }

    pub fn airfoils(&self) -> &[Arc<ProjectAirfoil>] {
        self.file.as_ref().map_or(&[], |f| &f.airfoils)
    }

    /// The name of an airfoil of the project, as the window shows it.
    pub fn airfoil_name(&self, key: AirfoilKey) -> &str {
        self.file.as_ref().and_then(|f| f.airfoil(key)).map_or("", |a| a.outline.display_name())
    }

    /// What a run's cells take of its airfoil `key`.
    pub fn of_row(&self, key: AirfoilKey) -> crate::runs::Of<'_> {
        crate::runs::Of::airfoil(self.file.as_ref().and_then(|f| f.airfoil(key)))
    }

    /// An airfoil of the project, as the project holds it.
    pub fn airfoil_arc(&self, key: AirfoilKey) -> Option<&Arc<ProjectAirfoil>> {
        self.file.as_ref()?.airfoil_arc(key)
    }

    /// A run of the project, as the project holds it.
    pub fn run_arc(&self, number: u32) -> Option<&Arc<Run>> {
        self.file.as_ref()?.run_arc(number)
    }

    /// The latest fit of an airfoil.
    pub fn last_run_of(&self, airfoil: AirfoilKey) -> Option<&Run> {
        self.fits().rev().map(|r| &**r).find(|r| r.airfoil == airfoil)
    }

    /// Whether a run or search fitted the airfoil on screen.
    pub fn of_current(&self, airfoil: AirfoilKey) -> bool {
        self.current == Some(airfoil)
    }

    /// The runs, by number: the fits and the stored mixes.
    pub fn runs(&self) -> &[Arc<Run>] {
        self.file.as_ref().map_or(&[], |f| &f.runs)
    }

    /// The runs Fitting lists, by number: those that were fitted.
    pub fn fits(&self) -> impl DoubleEndedIterator<Item = &Arc<Run>> {
        self.runs().iter().filter(|r| !r.is_mix())
    }

    /// The stored mixes, by number, which Mixing alone lists.
    pub fn mixes(&self) -> impl DoubleEndedIterator<Item = &Arc<Run>> {
        self.runs().iter().filter(|r| r.is_mix())
    }

    /// Whether anything was fitted.
    pub fn has_fits(&self) -> bool {
        self.fits().next().is_some()
    }

    /// The airfoils Fitting lists: all but those that are only a stored
    /// mix, whose outline is points of its curve.
    pub fn airfoils_to_fit(&self) -> Vec<&Arc<ProjectAirfoil>> {
        let mut only_mixes: HashSet<AirfoilKey> = self.mixes().map(|r| r.airfoil).collect();
        if !only_mixes.is_empty() {
            self.fits().map(|r| r.airfoil).chain(self.searches().iter().map(|s| s.airfoil)).for_each(|key| {
                only_mixes.remove(&key);
            });
        }
        self.airfoils().iter().filter(|a| !only_mixes.contains(&a.key)).collect()
    }

    /// The searches, by number.
    pub fn searches(&self) -> &[Arc<Search>] {
        self.file.as_ref().map_or(&[], |f| &f.searches)
    }

    pub fn run(&self, number: u32) -> Option<&Run> {
        self.file.as_ref()?.run(number)
    }

    pub fn search(&self, number: u32) -> Option<&Search> {
        self.file.as_ref()?.search(number)
    }

    /// The fit a search ended on; where that was deleted, its last.
    pub fn search_result(&self, search: &Search) -> Option<&Run> {
        self.search_result_arc(search).map(|r| &**r)
    }

    /// The same, as the project holds it.
    pub fn search_result_arc(&self, search: &Search) -> Option<&Arc<Run>> {
        let ended_on = search.ended_on.and_then(|n| self.run_arc(n)).filter(|r| r.search == Some(search.number));
        ended_on.or_else(|| self.fits().rfind(|r| r.search == Some(search.number)))
    }

    /// A search as a run: its settings, the fit it ended on (which
    /// converged or not, whether or not the search met its tolerance), and
    /// the search's own effort and whether it was cancelled. `reached`: the
    /// control points and the degree of that fit (its row) rather than those
    /// it started from (its settings); a search of Bézier sections changes
    /// both.
    pub fn search_as_run(&self, search: &Search, reached: bool) -> Option<Run> {
        let mut run = self.search_result(search)?.clone();
        let outcome = &search.outcome;
        run.spline_config = if reached { search.derived_fit_settings(&run.result).0 } else { search.spline_config.clone() };
        *run.options_mut()? = search.optimization_config.clone();
        run.timestamp = search.timestamp.clone();
        run.number = search.number;
        run.search = None;
        run.cut = search.cut.clone();
        let r = &mut run.result;
        r.num_evaluations = outcome.evaluations;
        r.elapsed_seconds = outcome.seconds;
        r.cancelled = outcome.cancelled;
        Some(run)
    }

    /// The file name, or `Unsaved project`; an empty one's `New project`.
    pub fn name(&self) -> String {
        let unnamed = if self.file.is_some() { "runlog-unsaved-project" } else { "actions-new-project" };
        self.path.as_deref().map_or_else(|| i18n::t(unnamed), crate::actions::file_name)
    }

    /// The project's file is of the format written now, whatever it was
    /// read from: a later Save does not ask before converting it.
    pub(crate) fn in_current_format(&mut self) {
        if let Some(file) = self.file.as_mut() {
            file.read_version = Some(spline_airfoil_designer::project::v3::FORMAT_VERSION.to_string());
        }
    }

    /// Its name, with "*" while it is unsaved.
    pub fn title(&self) -> String {
        format!("{}{}", self.name(), if self.modified { "*" } else { "" })
    }

    /// What it holds: "3 airfoils, 12 runs, 1 tolerance search, 2 mixes",
    /// the airfoils and the runs those Fitting lists.
    pub fn contents(&self) -> String {
        let (searches, mixes) = (self.searches().len(), self.mixes().count());
        let mut parts = vec![
            i18n::tf("runlog-rows-airfoils", &[("count", i18n::count(self.airfoils_to_fit().len()))]),
            i18n::tf("runlog-rows-runs", &[("count", i18n::count(self.fits().count()))]),
        ];
        parts.extend((searches > 0).then(|| i18n::tf("runlog-removal-other-searches", &[("searches", i18n::count(searches))])));
        parts.extend((mixes > 0).then(|| i18n::tf("mixing-mixes-count", &[("count", i18n::count(mixes))])));
        parts.join(", ")
    }

    /// The explorer's label.
    pub fn label(&self) -> String {
        match &self.file {
            None => i18n::t("runlog-no-project"),
            Some(_) => format!("{}\n{}", self.title(), self.contents()),
        }
    }
}

/// The max deviation a run measured, where it is a number.
fn measured_deviation(run: &Run) -> Option<f64> {
    run.result.report.as_ref().map(|r| r.max_deviation).filter(|d| d.is_finite())
}

/// The best of `runs` (by number): of those that finished and measured a
/// max deviation the smallest, the latest of equal ones; with none such,
/// the latest run.
pub(crate) fn best_run<'a>(runs: impl Iterator<Item = &'a Run>) -> Option<&'a Run> {
    let mut best: Option<(&Run, f64)> = None;
    let mut last = None;
    for r in runs {
        last = Some(r);
        if r.result.cancelled {
            continue;
        }
        if let Some(d) = measured_deviation(r) {
            if best.is_none_or(|(_, b)| d <= b) {
                best = Some((r, d));
            }
        }
    }
    best.map(|(r, _)| r).or(last)
}

/// Whether a run goes when the `selected` rows are deleted: its own row is
/// selected, or its search's (`searches`), or its airfoil's (`airfoils`).
/// A stored mix, which no row lists, stays.
fn goes(r: &Run, selected: &BTreeSet<Row>, searches: &BTreeSet<u32>, airfoils: &BTreeSet<AirfoilKey>) -> bool {
    !r.is_mix() && (selected.contains(&Row::Run(r.number)) || r.search.is_some_and(|s| searches.contains(&s)) || airfoils.contains(&r.airfoil))
}

/// What deleting rows with airfoil rows among them removes
/// ([`App::removal`]).
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Removal {
    pub airfoils: Vec<AirfoilKey>,
    /// The runs of those airfoils that go with their rows.
    pub own_runs: usize,
    /// Their other runs, which the filters hide: they go only with the
    /// airfoils.
    pub hidden_runs: usize,
    /// The runs of other airfoils, selected or of a search selected.
    pub other_runs: usize,
    /// The searches of other airfoils that go: selected, or left without
    /// fits.
    pub other_searches: usize,
}

/// The one run, or the one search with its fits and nothing else, that a
/// deletion takes, as its question, button and status name it
/// ([`App::only_one`]).
pub(crate) struct One {
    search: bool,
    number: u32,
    /// Its airfoil's name.
    name: String,
    /// The numbers of the runs that go.
    runs: Vec<u32>,
}

impl One {
    /// The message that fits: `run` for a run, `search` for a search.
    pub fn id(&self, run: &'static str, search: &'static str) -> &'static str {
        if self.search { search } else { run }
    }

    /// That message with the number, the airfoil's name, how many runs go
    /// and the first of their numbers.
    pub fn said(&self, run: &'static str, search: &'static str) -> String {
        let first = self.runs.first().copied().unwrap_or_default();
        i18n::tf(self.id(run, search), &[("number", self.number.into()), ("name", self.name.as_str().into()), ("runs", i18n::count(self.runs.len())), ("run", first.into())])
    }
}

impl Removal {
    /// What goes, said: "naca0012 and its 2 runs", "2 airfoils and their
    /// 9 runs", "naca0012 and its run, and 3 other runs and 1 tolerance
    /// search,", with `name` the one airfoil's. What a sentence removes
    /// ("Remove ... from the project?"): German has it in the accusative.
    pub fn words(&self, name: &str) -> String {
        let a = self.airfoils.len();
        let what = if a == 1 { name.to_string() } else { i18n::tf("runlog-removal-airfoils", &[("airfoils", i18n::count(a))]) };
        let what = match (self.own_runs, a) {
            (0, _) => what,
            (n, 1) => i18n::tf("runlog-removal-own-one", &[("what", what.into()), ("runs", i18n::count(n))]),
            (n, _) => i18n::tf("runlog-removal-own-many", &[("what", what.into()), ("runs", i18n::count(n))]),
        };
        let mut others = Vec::new();
        if self.other_runs > 0 {
            others.push(i18n::tf("runlog-removal-other-runs", &[("runs", i18n::count(self.other_runs))]));
        }
        if self.other_searches > 0 {
            others.push(i18n::tf("runlog-removal-other-searches", &[("searches", i18n::count(self.other_searches))]));
        }
        if others.is_empty() {
            return what;
        }
        i18n::tf("runlog-removal-and-others", &[("what", what.into()), ("others", i18n::and_all(&others).into())])
    }

    /// The runs that go either way: the airfoils' and the others.
    pub fn runs(&self) -> usize {
        self.own_runs + self.other_runs
    }

    /// The question before airfoils' rows are deleted, where runs go
    /// (`runs() > 0`), saying what each answer keeps: "Delete the 2 runs of
    /// naca0012 and keep the airfoil, or remove naca0012 from the project
    /// with its runs? 1 other run goes either way.", with `name` the one
    /// airfoil's. Where the filters hide runs of them it says that those
    /// that pass are deleted.
    pub fn question(&self, name: &str) -> String {
        let a = self.airfoils.len();
        if self.own_runs == 0 {
            // Airfoils not fitted, with runs of others.
            return match a {
                1 => i18n::tf("runlog-question-unfitted-one", &[("runs", i18n::count(self.other_runs)), ("name", name.into())]),
                _ => i18n::tf("runlog-question-unfitted-many", &[("runs", i18n::count(self.other_runs)), ("airfoils", i18n::count(a))]),
            };
        }
        let question = match a {
            1 => i18n::tf("runlog-question-one", &[("own", i18n::count(self.own_runs)), ("hidden", i18n::count(self.hidden_runs)), ("name", name.into())]),
            _ => i18n::tf("runlog-question-many", &[("own", i18n::count(self.own_runs)), ("hidden", i18n::count(self.hidden_runs)), ("airfoils", i18n::count(a))]),
        };
        let (runs, searches) = (self.other_runs, self.other_searches);
        let either = match (runs, searches) {
            (0, 0) => return question,
            (_, 0) => i18n::tf("runlog-either-runs", &[("runs", i18n::count(runs))]),
            (0, _) => i18n::tf("runlog-either-searches", &[("searches", i18n::count(searches))]),
            _ => i18n::tf("runlog-either-both", &[("runs", i18n::count(runs)), ("searches", i18n::count(searches))]),
        };
        format!("{question} {either}")
    }

    /// The question before rows with airfoils' rows among them are
    /// deleted, where no runs go: "Remove naca0012 from the project? Edit >
    /// Restore undoes this.", with `name` the one
    /// airfoil's.
    pub fn remove_prompt(&self, name: &str) -> String {
        i18n::tf("runlog-remove-prompt", &[("what", self.words(name).into())])
    }

    /// [`Self::question`], and how to undo either answer.
    pub fn delete_prompt(&self, name: &str) -> String {
        i18n::tf("runlog-delete-prompt", &[("question", self.question(name).into())])
    }
}

/// Inserts an item into a list ordered by `key`, at its place.
pub(crate) fn insert_by<T, K: Ord>(list: &mut Vec<T>, item: T, key: impl Fn(&T) -> K) {
    let at = list.partition_point(|x| key(x) < key(&item));
    list.insert(at, item);
}

/// What a table of points holds, its key (its scroll state's, and which
/// messages say it): the data's points or a fit's control points.
const POINTS: &str = "points";
const CONTROL_POINTS: &str = "control points";

/// A setting as the runs chart compares it: a number by its value, else
/// the text of its cell.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Setting<'a> {
    Number(u64),
    Text(std::borrow::Cow<'a, str>),
}

/// What makes runs a series along a setting: their airfoil (none along the
/// airfoil itself) and each other setting, none where it does not apply.
type SeriesKey<'a> = (Option<AirfoilKey>, Vec<Option<Setting<'a>>>);

/// The [`SeriesKey`] of `run`, whose cells are `cells`, along the column
/// `xc`. Along the type (G or C) the continuity is compared by its order,
/// as its text ("G3") says the type too.
fn series_key<'a>(run: &Run, cells: &'a [(Cell, String)], xc: usize) -> SeriesKey<'a> {
    let airfoil = crate::runs::AIRFOIL_COLUMN;
    let orders_only = COLUMNS[xc].name == "Type";
    let setting = |c: usize| {
        let (cell, text) = &cells[c];
        match cell.number() {
            _ if cell.is_none() => None,
            Some(value) => Some(Setting::Number(value.to_bits())),
            None if orders_only && COLUMNS[c].name == "Continuity" => Some(Setting::Text(text.replace(['G', 'C'], "").into())),
            None => Some(Setting::Text(text.as_str().into())),
        }
    };
    let settings = crate::runs::setting_columns().into_iter().filter(|&c| c != xc && c != airfoil).map(setting).collect();
    (Some(run.airfoil).filter(|_| xc != airfoil), settings)
}

/// The points whose keys are alike, each set in the order of the points. A
/// setting that does not apply to a run (the continuity of one section) is
/// alike with every value of it: such a run is of each series that has the
/// setting, and of one of its own only where there is none.
fn alike(points: Vec<(usize, SeriesKey)>) -> Vec<Vec<usize>> {
    let mut groups: std::collections::HashMap<SeriesKey, Vec<usize>> = std::collections::HashMap::new();
    for (i, key) in points {
        groups.entry(key).or_default().push(i);
    }
    // Which settings apply: a few patterns, one for each kind of run.
    let applies = |key: &SeriesKey| -> Vec<bool> { key.1.iter().map(Option::is_some).collect() };
    let patterns: std::collections::HashSet<Vec<bool>> = groups.keys().map(applies).collect();
    let (mut series, mut within) = (Vec::new(), std::collections::HashSet::new());
    for (key, own) in &groups {
        let of = applies(key);
        let mut members = own.clone();
        // The runs alike with these that have fewer settings.
        for fewer in patterns.iter().filter(|p| **p != of && p.iter().zip(&of).all(|(p, of)| *of || !p)) {
            let part: SeriesKey = (key.0, key.1.iter().zip(fewer).map(|(setting, applies)| setting.clone().filter(|_| *applies)).collect());
            if let Some((part, points)) = groups.get_key_value(&part) {
                members.extend(points);
                within.insert(part);
            }
        }
        members.sort_unstable();
        series.push((key, members));
    }
    series.into_iter().filter(|(key, _)| !within.contains(key)).map(|(_, members)| members).collect()
}

/// What a run's point in the runs chart says when it is hovered: "Run 12:
/// 2 × 30 control points, max deviation 8.71e-06", the control points as
/// the readout writes them ("13, 12" where the sections differ). `id`: the
/// message, which of a cancelled run or search says so.
pub(crate) fn point_words(id: &str, run: u32, counts: &[usize], quantity: &str, value: String) -> String {
    let counts = crate::sidebar::count_text(counts);
    i18n::tf(id, &[("run", run.into()), ("counts", counts.into()), ("quantity", quantity.into()), ("value", value.into())])
}

/// Decimals of a control point's coordinates in its table: as many as a
/// spline file is saved with.
const CONTROL_POINT_DECIMALS: usize = 12;

/// Tables of points under the same heads: a column of texts a head, a row
/// a point. One table, or one a section of the curve, each under its title.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct PointTable {
    pub heads: Vec<&'static str>,
    /// The tables: a title (none for the only one) and its rows.
    pub tables: Vec<(Option<String>, Vec<Vec<String>>)>,
    /// What the points are of, in a line above the table.
    pub about: String,
    /// What stands in the table's place while it has no rows.
    pub hint: &'static str,
    /// What its rows are called when they are counted.
    pub noun: &'static str,
}

/// The cells selected in the tables of points: the cell the selection
/// began at and the one it reaches to, each a line under the heads (a
/// title counts as one) and a column. All the cells between them, across
/// and down, are selected.
pub(crate) type PointSelection = ((usize, usize), (usize, usize));

impl PointTable {
    /// The lines under the heads, in the order drawn: a title (`None`), or
    /// a point's cells.
    fn lines(&self) -> Vec<Option<&[String]>> {
        self.tables.iter().flat_map(|(title, rows)| title.as_ref().map(|_| None).into_iter().chain(rows.iter().map(|row| Some(&row[..])))).collect()
    }

    /// The selected cells as text, and how many: a line a row, tab
    /// separated across, so they paste into a spreadsheet as cells.
    pub fn selected_text(&self, selection: PointSelection) -> (String, usize) {
        let ((a, b), (c, d)) = selection;
        let (rows, columns) = (a.min(c)..=a.max(c), b.min(d)..=b.max(d));
        let lines = self.lines();
        let picked: Vec<Vec<&str>> = rows
            .filter_map(|line| lines.get(line).copied().flatten())
            .map(|cells| columns.clone().filter_map(|k| cells.get(k).map(String::as_str)).collect())
            .collect();
        let count = picked.iter().map(Vec::len).sum();
        (picked.iter().map(tab_row).collect::<Vec<_>>().join("\n"), count)
    }

    /// Every cell.
    pub fn everything(&self) -> Option<PointSelection> {
        let lines = self.lines();
        let first = lines.iter().position(Option::is_some)?;
        Some(((first, 0), (lines.len() - 1, self.heads.len().saturating_sub(1))))
    }

    /// Points in all its tables.
    pub fn len(&self) -> usize {
        self.tables.iter().map(|(_, rows)| rows.len()).sum()
    }

    /// As text: a line a row under the heads, tab separated, so it pastes
    /// into a spreadsheet as cells; a table after the other, each under its
    /// title, an empty line between them.
    pub fn text(&self) -> String {
        let mut text = String::new();
        for (i, (title, rows)) in self.tables.iter().enumerate() {
            if i > 0 {
                text.push('\n');
            }
            if let Some(title) = title {
                text += title;
                text.push('\n');
            }
            text += &tab_row(&self.heads);
            text.push('\n');
            for row in rows {
                text += &tab_row(row);
                text.push('\n');
            }
        }
        text
    }
}

/// Where the runs plot's points are: each run's, and each search's fits'.
#[derive(Default)]
pub(crate) struct PointPlaces {
    runs: std::collections::HashMap<u32, usize>,
    searches: std::collections::HashMap<u32, Vec<usize>>,
}

/// View state of the run log.
pub struct ExplorerState {
    /// The log's table: its filters, sort, columns and selection.
    pub(crate) grid: Grid<Row>,
    /// The log shows the runs plot (its Chart view).
    pub chart: bool,
    /// The table of points last made, with what it was made of.
    point_table: Option<(u64, std::rc::Rc<PointTable>)>,
    /// The cells selected in it.
    pub(crate) point_selection: Option<PointSelection>,
    /// A line of the Points tab to scroll into view when it is next drawn
    /// (a point picked on the profile).
    pub(crate) points_scroll_to: Option<usize>,
    /// It has the keys (Ctrl+C, Ctrl+A): the last click was in it.
    pub(crate) points_have_keys: bool,
    /// The comparison plot's axes (column indices).
    /// The runs plot's axes: along x a column or the runs in the order of
    /// their y values, up y any column.
    pub x_axis: XAxis,
    pub y_column: usize,
    /// The runs of the plotted points (their numbers), in plot order, with
    /// their coordinates.
    pub(crate) points: Option<Vec<(u32, [f64; 2])>>,
    /// Where each run's point is among them.
    pub(crate) point_places: PointPlaces,
    /// Where the table of the report's Points tab was on the last frame.
    pub points_rect: egui::Rect,
    /// The Points table's line drawn with the probe's hover fill.
    pub points_probe: Option<usize>,
    /// The airfoils' profiles show in the log (Preferences > Runs > Profiles).
    pub(crate) profiles: bool,
    /// The profiles as drawn, by airfoil.
    pub(crate) outlines: crate::profiles::Profiles,
    /// The runs as last drawn, the row to keep in place now that folders
    /// open or close, and where the view is still to be scrolled to for it
    /// (`App::kept_offset`).
    pub(crate) drawn: Option<crate::log::Drawn>,
    pub(crate) hold: Option<Row>,
    pub(crate) settle: Option<f32>,
    /// The row of the compared run whose line is under the pointer on the
    /// profile.
    pub(crate) hovered_on_plot: Option<Row>,
    /// The folder whose chevron the folders' menu was opened on; None for
    /// the Run head's.
    pub(crate) menu_folder: Option<Row>,
    /// The tolerance searches shown open, their runs below them.
    pub expanded: BTreeSet<u32>,
    /// The airfoils shown open, their runs and searches after them.
    pub open_airfoils: BTreeSet<AirfoilKey>,
    /// While the filter field has the keys: the selection as the typing
    /// found it, and what the text typed so far left of it
    /// ([`App::filter_edited`]).
    pub(crate) typed_over: Option<(BTreeSet<Row>, BTreeSet<Row>)>,
    /// Each row's cells, made once (`log::RowCells`).
    pub(crate) row_cells: std::cell::RefCell<crate::log::RowCells>,
    /// The log's rows, as last made.
    pub(crate) table: Option<std::rc::Rc<crate::log::Table>>,
    /// New runs appended below the rows in view (in the Columns view, to
    /// the right of the columns), not seen yet, by the row that lists them
    /// (a closed row holds several): the round button at the foot counts
    /// them.
    pub(crate) unseen: std::collections::BTreeMap<Row, usize>,
    /// The run that came last while its project was in the log.
    pub(crate) arrived: Option<Row>,
    /// Following the runs a job of several fits adds (`log::Follow`).
    pub(crate) follow: crate::log::Follow,
}

/// The rows of the log that open to others, opened or closed all at once
/// ([`App::fold_all`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Folders {
    Airfoils,
    Searches,
}

impl ExplorerState {
    /// The explorer with its table as `grid` has it.
    pub fn new(grid: Grid<Row>) -> Self {
        ExplorerState {
            grid,
            chart: false,
            point_table: None,
            point_selection: None,
            points_scroll_to: None,
            points_have_keys: false,
            x_axis: XAxis::Column(CONTROL_POINTS_COLUMN),
            y_column: RMS_DEVIATION_COLUMN,
            points: None,
            point_places: PointPlaces::default(),
            points_rect: egui::Rect::NOTHING,
            points_probe: None,
            profiles: true,
            outlines: Default::default(),
            drawn: None,
            hold: None,
            settle: None,
            hovered_on_plot: None,
            menu_folder: None,
            expanded: BTreeSet::new(),
            open_airfoils: BTreeSet::new(),
            typed_over: None,
            table: None,
            row_cells: Default::default(),
            unseen: Default::default(),
            arrived: None,
            follow: Default::default(),
        }
    }
}

impl ExplorerState {
    /// Forgets the plotted points, so the next update redraws the runs.
    pub fn forget_points(&mut self) {
        self.points = None;
    }

    /// Closes every search and airfoil shown open, and forgets the rows
    /// selected as a filter was typed: they are named by numbers and keys of
    /// one project, which another project gives to others.
    pub fn forget_open_rows(&mut self) {
        self.expanded.clear();
        self.open_airfoils.clear();
        self.typed_over = None;
    }

    /// Whether the rows are grouped by airfoil, each airfoil a folder of
    /// its runs and searches: in the Rows and the Columns views (the Chart
    /// shows runs).
    pub fn grouped(&self) -> bool {
        !self.chart
    }

}

/// What a cell of the Points tab's tables adds to its text (a gap on each
/// side).
const CELL_EXTRA: f32 = 2.0 * size::CELL_PADDING;

/// What holds the keys of the Points tab's table: its current row.
pub(crate) fn points_focus() -> egui::Id {
    egui::Id::unique("points_focus")
}

/// Tables of points in their box: the plain tables' head, which stays in
/// view, and under it a row a point, its numbers in tabular digits and
/// right-aligned in columns as wide as their widest text; where there are
/// several tables, each under its title, a caption. Only the rows in view
/// are laid out, banded in threes from the first of each table, the row
/// under the pointer in the hover grey, as in the run table. A click
/// selects a cell and a Shift-click all the cells from the selection's
/// first to that one (in the selection grey); a click beside the columns
/// takes the whole row, and so do Enter and Space with the keys. The table
/// is one Tab stop, the row the selection ends in ([`points_focus`]), and a
/// click in a row gives it the keys: Up, Down, Page Up, Page Down, Home and
/// End move the selection by rows, Left and Right by cells, with Shift they
/// extend it. Returns whether the selection was edited (including clearing
/// it), the row under the pointer, and whether the keys came to the table
/// by Tab.
fn point_grid(ui: &mut Ui, p: &Palette, table: &PointTable, selection: &mut Option<PointSelection>, scroll_to: Option<usize>, probe: Option<usize>) -> (bool, Option<usize>, bool) {
    let mut clicked = false;
    let mut hovered = None;
    // The lines under the heads: a title, or a point.
    enum Line<'a> {
        Title(&'a str),
        /// Its place in its table, and its cells.
        Point(usize, &'a [String]),
    }
    let lines: Vec<Line> = table
        .tables
        .iter()
        .flat_map(|(title, rows)| title.as_deref().map(Line::Title).into_iter().chain(rows.iter().enumerate().map(|(k, row)| Line::Point(k, row))))
        .collect();
    let bold = crate::fonts::bold_id(crate::theme::typeface::BASE);
    let font = egui::FontId::proportional(crate::theme::typeface::BASE);
    // A column: its head, or its longest cell (digits are all as wide).
    let digit = crate::fonts::layout_width(ui, "0", &font);
    let widths: Vec<f32> = table
        .heads
        .iter()
        .enumerate()
        .map(|(c, head)| {
            let longest = table.tables.iter().flat_map(|(_, rows)| rows).map(|row| row[c].chars().count()).max().unwrap_or(0);
            (crate::fonts::layout_width(ui, head, &font).max(longest as f32 * digit) + CELL_EXTRA).ceil()
        })
        .collect();
    let rights: Vec<f32> = widths.iter().scan(0.0, |at, w| {
        *at += w;
        Some(*at - size::CELL_PADDING)
    }).collect();
    let full = ui.available_rect_before_wrap();
    let background = ui.interact(full, ui.scope_id().with(("points_background", table.noun)), Sense::CLICK);
    ui.spacing_mut().item_spacing.y = 0.0;
    let band = crate::plain_table::head_band(ui, p);
    for (head, right) in table.heads.iter().zip(&rights) {
        ui.painter().text(egui::pos2(band.left() + right, band.center().y), egui::Align2::RIGHT_CENTER, *head, font.clone(), p.ink);
    }
    // A row was clicked; the keys came to the table by Tab.
    let (mut picked, mut reached) = (false, false);
    let view = ui.available_height();
    let mut area = egui::ScrollArea::vertical().id_salt(("points", table.noun)).auto_shrink([false, false]);
    if let Some(line) = scroll_to {
        // The line in the middle of the view.
        area = area.vertical_scroll_offset((line as f32 * size::ROW_HEIGHT - (view - size::ROW_HEIGHT) / 2.0).max(0.0));
    }
    // The lines that are points, which the keys move among.
    let points: Vec<usize> = (0..lines.len()).filter(|&i| matches!(lines[i], Line::Point(..))).collect();
    let last_column = table.heads.len() - 1;
    let focus = points_focus();
    let scope = ui.scope_id().with(("points_row", table.noun));
    area.show_rows(ui, size::ROW_HEIGHT, lines.len(), |ui, range| {
        let (_, drawn) = ui.allocate_space(egui::vec2(ui.available_width(), range.len() as f32 * size::ROW_HEIGHT));
        let top = drawn.top() - range.start as f32 * size::ROW_HEIGHT;
        // The current row: where the selection ends, else the first in view.
        let in_view = points.partition_point(|&i| i < range.start).min(points.len().saturating_sub(1));
        let mut at = selection.map_or(in_view, |(_, (end, _))| points.partition_point(|&i| i < end));
        let mut moved = false;
        if ui.memory(|m| m.has_focus(focus)) {
            // Up and Down, a page, Home and End keep the columns selected
            // (the whole row where nothing is); Left and Right go to the
            // cell beside the last. Shift selects from where the selection
            // began.
            let extend = ui.input(|i| i.modifiers.shift);
            let mut to = crate::plain_table::row_keys(ui, at, selection.is_some(), points.len(), view).map(|k| {
                let (from, to) = selection.map_or((0, last_column), |((_, from), (_, to))| (from, to));
                (k, from, to)
            });
            let (left, right) = ui.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, Key::ArrowLeft), i.consume_key(egui::Modifiers::NONE, Key::ArrowRight)));
            if left || right {
                ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
                let column = match *selection {
                    Some((_, (_, c))) if left => c.saturating_sub(1),
                    Some((_, (_, c))) => (c + 1).min(last_column),
                    None => 0,
                };
                to = Some((at, column, column));
            }
            if let Some((k, from, column)) = to {
                (at, moved, clicked) = (k, true, true);
                let began = selection.filter(|_| extend).map_or((points[k], from), |(began, _)| began);
                *selection = Some((began, (points[k], column)));
            }
        }
        let current = points.get(at).copied();
        // Out of view, the current row is there for the keys alone.
        let hidden = current.filter(|i| !range.contains(i));
        let row_rect = |i: usize| egui::Rect::from_min_size(egui::pos2(drawn.left(), top + i as f32 * size::ROW_HEIGHT), egui::vec2(drawn.width(), size::ROW_HEIGHT));
        let place_of = |i: usize| if let Line::Point(place, _) = lines[i] { Some(place) } else { None };
        widgets::row_blocks(ui.painter(), range.clone(), lines.len(), |i| widgets::row_ground(row_rect(i)), |i| crate::grid::band(p, place_of(i)?));
        // The selected cells: a block of rows from one column to another.
        let chosen = *selection;
        let is_selected = |i: usize| chosen.is_some_and(|((a, _), (c, _))| (a.min(c)..=a.max(c)).contains(&i)) && place_of(i).is_some();
        let selected_ground = |i: usize| {
            let (from, to) = chosen.map_or((0, 0), |((_, b), (_, d))| (b.min(d), b.max(d).min(last_column)));
            let left = if from == 0 { 0.0 } else { rights[from - 1] + size::CELL_PADDING };
            let cells = egui::Rangef::new(drawn.left() + left, drawn.left() + rights[to] + size::CELL_PADDING);
            egui::Rect::from_x_y_ranges(cells, row_rect(i).y_range()).intersect(widgets::row_ground(row_rect(i)))
        };
        // Under it the fills of the probe's point and the one pointed at.
        let under = ui.painter().add(egui::Shape::Noop);
        let mut fills = vec![];
        widgets::row_blocks(ui.painter(), range.clone(), lines.len(), selected_ground, |i| is_selected(i).then_some(p.selected));
        for index in range.chain(hidden) {
            let rect = row_rect(index);
            // The current row holds the table's keys: its one Tab stop.
            let (id, sense) = if current == Some(index) { (focus, Sense::click()) } else { (scope.with(index), Sense::CLICK) };
            let response = ui.interact(rect, id, sense);
            let row = match lines[index] {
                Line::Point(_, row) => row,
                Line::Title(title) => {
                    // A caption in sentence case, at the foot of its line:
                    // it belongs to the rows under it.
                    let at = egui::pos2(rect.left() + size::CELL_PADDING, rect.bottom() - size::CONTROL_GAP);
                    let galley = ui.painter().layout_no_wrap(title.to_string(), bold.clone(), p.ink);
                    ui.painter().galley(at - egui::vec2(0.0, galley.size().y), galley, p.ink);
                    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, title));
                    continue;
                }
            };
            if response.hovered() {
                hovered = Some(index);
            }
            if response.hovered() || probe == Some(index) {
                fills.push(egui::Shape::rect_filled(widgets::row_ground(rect), widgets::control_radius(), p.hover));
            }
            // The column under the pointer; beside them all, the whole row.
            let cell_at = |x: f32| rights.iter().position(|right| x <= rect.left() + right + size::CELL_PADDING);
            if response.clicked() {
                clicked = true;
                // Enter and Space take the whole row.
                let by_pointer = response.clicked_by(egui::PointerButton::Primary);
                let at = response.interact_pointer_pos().filter(|_| by_pointer).and_then(|q| cell_at(q.x));
                let (from, to) = at.map_or((0, row.len() - 1), |k| (k, k));
                let extend = ui.input(|i| i.modifiers.shift);
                *selection = match (*selection, extend) {
                    (Some((began, _)), true) => Some((began, (index, to))),
                    _ => Some(((index, from), (index, to))),
                };
                picked = true;
            }
            for (cell, right) in row.iter().zip(&rights) {
                ui.painter().text(egui::pos2(rect.left() + right, rect.center().y), egui::Align2::RIGHT_CENTER, cell, font.clone(), p.ink);
            }
            // With the keys, the row's focus border, over the fill of its
            // selected cells.
            if response.has_focus() {
                ui.painter().add(widgets::focus_border(p, widgets::row_ground(rect), widgets::control_radius(), if is_selected(index) { p.selected } else { p.sheet }));
            }
            reached |= response.gained_focus();
            if response.has_focus() && (moved || response.gained_focus()) {
                ui.scroll_to_rect_animation(rect, None, egui::style::ScrollAnimation::none());
            }
            // Painted: the row's text for a screen reader.
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, row.join(" ")));
        }
        ui.painter().set(under, egui::Shape::Vec(fills));
    });
    // Once every row is drawn: the row that had the keys lets go of them
    // for a click on another.
    if picked {
        ui.memory_mut(|m| m.request_focus(focus));
    }
    if background.clicked() {
        *selection = None;
        clicked = true;
    }
    (clicked, hovered, reached)
}

impl App {
    /// The cells of a tolerance search's row: its settings, the fit it
    /// ended on, its effort; the Run column names it.
    pub(crate) fn search_cells(&self, search: &Search) -> Option<Vec<(Cell, String)>> {
        let run = self.projects.search_as_run(search, true)?;
        let mut cells = row(&run, self.projects.of_row(run.airfoil));
        // Sorted by its number: Search 2 before Search 10.
        let name = i18n::tf("runlog-search-name", &[("search", search.number.into())]);
        cells[0] = (Cell::Keyed(search.number.into(), name.clone()), name);
        cells[LAMP_COLUMN] = lamp_cell(search_attention(search));
        Some(cells)
    }

    /// The visible rows in table order, with their cells: the runs of their
    /// own and the tolerance searches, sorted; below an open search, its
    /// runs that pass the filters, sorted the same way. A search shows when
    /// it or one of its runs passes the filters.
    #[cfg(test)]
    pub(crate) fn visible_rows(&self) -> Vec<(Row, Vec<(Cell, String)>)> {
        self.build_rows().rows.into_iter().map(|(row, cells)| (row, cells.to_vec())).collect()
    }

    /// The same, the rows of runs and searches alone: the airfoils' rows,
    /// the folders they stand in, left out.
    #[cfg(test)]
    pub(crate) fn run_rows(&self) -> Vec<(Row, Vec<(Cell, String)>)> {
        self.visible_rows().into_iter().filter(|(row, _)| !matches!(row, Row::Airfoil(_))).collect()
    }

    /// The run of a row: a search's, the fit it ended on; an airfoil's, its
    /// best run ([`Self::best_run_of`]).
    pub fn run_of_row(&self, row: Row) -> Option<&Run> {
        match row {
            Row::Run(number) => self.projects.run(number),
            Row::Search(number) => self.projects.search_result(self.projects.search(number)?),
            Row::Airfoil(key) => self.best_run_of(key),
        }
    }

    /// The best of the runs of an airfoil that its row in the log sums up
    /// ([`best_run`], [`Self::summed_up`]): the one that keeps closest to
    /// its points, of the smallest max deviation. The fits of its searches
    /// count, as fits of the airfoil. What a click on that row shows.
    pub fn best_run_of(&self, airfoil: AirfoilKey) -> Option<&Run> {
        best_run(self.summed_up(airfoil).into_iter())
    }

    /// The runs of an airfoil that its row in the log sums up and stands
    /// for: those that pass the filters, and of a search whose own row
    /// passes the fit it ended on, which that row stands for. All of them
    /// without a filter.
    pub(crate) fn summed_up(&self, airfoil: AirfoilKey) -> Vec<&Run> {
        let runs = self.projects.fits().filter(|r| r.airfoil == airfoil);
        let grid = &self.explorer.grid;
        if !grid.filters.is_set() {
            return runs.map(|r| &**r).collect();
        }
        let matcher = grid.matcher(None);
        let mut made = self.explorer.row_cells.borrow_mut();
        made.keep_as_written();
        let ended_on: HashSet<u32> = (self.projects.searches().iter())
            .filter(|s| s.airfoil == airfoil)
            .filter(|s| self.search_row_cells(&mut made, s).is_some_and(|cells| matcher.shows(&cells)))
            .filter_map(|s| self.projects.search_result(s).map(|r| r.number))
            .collect();
        runs.filter(|r| {
            let cells = self.run_row_cells(&mut made, r);
            ended_on.contains(&r.number) || matcher.shows(&cells)
        })
        .map(|r| &**r)
        .collect()
    }

    /// Every run that passes the filters, the runs of searches open or not
    /// (what the runs plot shows), by number.
    fn filtered_runs(&self) -> Vec<(u32, crate::grid::Cells)> {
        let filters = self.explorer.grid.matcher(None);
        let mut made = self.explorer.row_cells.borrow_mut();
        made.keep_as_written();
        let mut rows: Vec<_> = Vec::new();
        for r in self.projects.fits() {
            let cells = self.run_row_cells(&mut made, r);
            if filters.shows(&cells) {
                rows.push((r.number, cells));
            }
        }
        drop(made);
        self.explorer.grid.sort_rows(&mut rows, |r| &r.1);
        rows
    }

    /// Opens or closes a search's row; closed, its fits leave the
    /// selection.
    pub fn toggle_search(&mut self, search: u32, open: bool) {
        if open {
            self.explorer.expanded.insert(search);
        } else {
            self.explorer.expanded.remove(&search);
            self.drop_unlisted();
        }
    }

    /// Opens or closes an airfoil's row; closed, its runs and searches
    /// leave the selection.
    pub fn toggle_airfoil(&mut self, airfoil: AirfoilKey, open: bool) {
        if open {
            self.explorer.open_airfoils.insert(airfoil);
        } else {
            self.explorer.open_airfoils.remove(&airfoil);
            self.drop_unlisted();
        }
    }

    /// Opens or closes every airfoil's row, or every search's, of the
    /// project. Searches opened, the airfoils that hold them open too, so
    /// the log lists them; a current row no longer listed, the one that
    /// holds it is current, and the selected rows no longer listed leave
    /// the selection.
    pub(crate) fn fold_all(&mut self, folders: Folders, open: bool) {
        match (folders, open) {
            (Folders::Airfoils, true) => self.explorer.open_airfoils = self.projects.airfoils().iter().map(|a| a.key).collect(),
            (Folders::Airfoils, false) => self.explorer.open_airfoils.clear(),
            (Folders::Searches, true) => {
                self.explorer.expanded = self.projects.searches().iter().map(|s| s.number).collect();
                self.explorer.open_airfoils.extend(self.projects.searches().iter().map(|s| s.airfoil));
            }
            (Folders::Searches, false) => self.explorer.expanded.clear(),
        }
        if open {
            return;
        }
        let (search, airfoil) = match self.explorer.grid.current {
            Some(Row::Run(n)) => self.projects.run(n).map_or((None, None), |r| (r.search, Some(r.airfoil))),
            Some(Row::Search(s)) => (None, self.projects.search(s).map(|s| s.airfoil)),
            _ => (None, None),
        };
        if let Some(key) = airfoil.filter(|key| !self.explorer.open_airfoils.contains(key)) {
            self.explorer.grid.current = Some(Row::Airfoil(key));
        } else if let Some(search) = search.filter(|s| !self.explorer.expanded.contains(s)) {
            self.explorer.grid.current = Some(Row::Search(search));
        }
        self.drop_unlisted();
    }

    /// Whether an airfoil with runs, or a search, is open; None where the
    /// project has none.
    pub(crate) fn any_open(&self, folders: Folders) -> Option<bool> {
        match folders {
            Folders::Airfoils => self.projects.has_fits().then(|| self.projects.fits().any(|r| self.explorer.open_airfoils.contains(&r.airfoil))),
            Folders::Searches => (!self.projects.searches().is_empty()).then(|| self.projects.searches().iter().any(|s| self.explorer.expanded.contains(&s.number))),
        }
    }

    /// Whether every airfoil with runs, or every search and the airfoil that
    /// holds it, is open: [`App::fold_all`] has none left to open.
    pub(crate) fn all_open(&self, folders: Folders) -> bool {
        let airfoil = |key: &AirfoilKey| self.explorer.open_airfoils.contains(key);
        match folders {
            Folders::Airfoils => self.projects.fits().all(|r| airfoil(&r.airfoil)),
            Folders::Searches => self.projects.searches().iter().all(|s| self.explorer.expanded.contains(&s.number) && airfoil(&s.airfoil)),
        }
    }

    /// Opens the rows `row` stands inside, so the log lists it: a fit's
    /// search, and the airfoil of a run or search.
    pub fn open_to(&mut self, row: Row) {
        let (search, airfoil) = match row {
            Row::Run(n) => self.projects.run(n).map_or((None, None), |r| (r.search, Some(r.airfoil))),
            Row::Search(s) => (None, self.projects.search(s).map(|s| s.airfoil)),
            Row::Airfoil(_) => (None, None),
        };
        if let Some(search) = search {
            self.toggle_search(search, true);
        }
        if let Some(airfoil) = airfoil {
            self.toggle_airfoil(airfoil, true);
        }
    }

    /// Adds a fit of an airfoil of the project as a run, fitted on `cut`,
    /// with the settings as they were set, and says where the project keeps
    /// it ([`Kept`]; none without a project). A fit of that airfoil, cut
    /// and settings again takes the earlier run's place, number and
    /// alignment ([`Run::same_fit`]); a cancelled fit does not replace a
    /// finished run. An error, the project unchanged, when the project has
    /// no number left to give. What the sheet shows is the caller's
    /// ([`App::show`]).
    #[allow(clippy::too_many_arguments)]
    pub fn add_run(
        &mut self,
        airfoil: AirfoilKey,
        config: &SplineConfig,
        opt: &OptimizationConfig,
        cut: Option<Cut>,
        fit: FitResult,
        history: Vec<IterationRecord>,
        replot: bool,
    ) -> spline_airfoil_designer::Result<Option<Kept>> {
        let _s = crate::perf::span("add_run");
        let Some(file) = self.projects.file.as_mut() else { return Ok(None) };
        let mut run = Run {
            number: 0,
            airfoil,
            search: None,
            timestamp: spline_airfoil_designer::project::now_iso(),
            spline_config: config.clone(),
            origin: Origin::Fit { options: opt.clone(), history },
            cut,
            result: fit,
            transform: None,
        };
        let existing = file.runs.iter().position(|r| r.same_fit(&run));
        if let Some(i) = existing.filter(|&i| run.result.cancelled && !file.runs[i].result.cancelled) {
            return Ok(Some(Kept::Finished(file.runs[i].number)));
        }
        run = file.aligned_as(existing.map(|i| &*file.runs[i]), run);
        match existing {
            Some(i) => {
                run.number = file.runs[i].number;
                file.runs[i] = Arc::new(run);
            }
            None => {
                // The largest number yet: the runs stay in their order.
                run.number = file.take_run_number()?;
                file.runs.push(Arc::new(run));
            }
        }
        let number = existing.map_or_else(|| file.runs.last().map_or(0, |r| r.number), |i| file.runs[i].number);
        // The log, following a job of several fits, follows it.
        self.explorer.follow.added(number);
        // The folder of the airfoil on screen opens to list it.
        if self.projects.of_current(airfoil) {
            self.toggle_airfoil(airfoil, true);
        }
        self.projects.runs_changed();
        if replot {
            self.runs_redrawn();
        }
        Ok(Some(Kept::Stored(number)))
    }

    /// Sets the sidebar to a run's settings, as they were set (one undo
    /// step).
    pub fn apply_run_settings(&mut self, run: &Run) {
        self.as_one_step(|app| app.settings.apply_run(run));
    }

    /// Sets the sidebar to the settings of `row` and shows its run. Where
    /// they cannot be loaded ([`Self::load_why_not`]) the status says why
    /// and nothing changes.
    pub(crate) fn load_settings(&mut self, row: Row) {
        if let Some(why) = self.load_why_not(row) {
            return self.set_status(why);
        }
        // A search's row: the tolerance settings it ran with.
        if let Some(search) = row.search().and_then(|s| self.projects.search(s)).cloned() {
            let Some(settings) = self.projects.search_as_run(&search, false) else { return };
            let result = self.projects.search_result(&search).cloned();
            self.apply_run_settings(&settings);
            if let Some(run) = result {
                self.show_run(&run);
            }
            let c = &search.spline_config;
            return self.set_status(i18n::tf(
                "runlog-loaded-search",
                &[
                    ("search", search.number.into()),
                    ("tolerance", number(search.tolerance(), ".3g").into()),
                    ("count", c.num_control_points.into()),
                    ("degree", c.degree.into()),
                    ("sections", c.num_sections.into()),
                ],
            ));
        }
        let Some(run) = self.run_of_row(row).cloned() else { return };
        self.apply_run_settings(&run);
        self.show_run(&run);
        self.set_status(i18n::tf(
            "runlog-loaded-run",
            &[
                ("run", run.number.into()),
                ("optimizer", run.method_name().into()),
                ("degree", run.spline_config.degree.into()),
                ("count", run.spline_config.num_control_points.into()),
                ("sections", run.spline_config.num_sections.into()),
            ],
        ));
    }

    /// What deleting the selected rows removes
    /// ([`Self::delete_selected_runs`]), counted before it does: the runs
    /// that airfoils' rows stand for, how many more those airfoils have,
    /// and the other runs and searches that go.
    pub(crate) fn removal(&self) -> Removal {
        let mut removal = self.removal_of(&self.projects.selected);
        let deleted = self.removal_of(&self.rows_to_delete());
        // The runs of other airfoils are the same in both.
        let own = deleted.runs() - removal.other_runs;
        removal.hidden_runs = removal.own_runs - own;
        removal.own_runs = own;
        removal
    }

    /// The selected rows, each airfoil's as the runs it stands for where
    /// the filters hide others of its runs ([`Self::summed_up`]).
    fn rows_to_delete(&self) -> BTreeSet<Row> {
        let mut rows = self.projects.selected.clone();
        for key in self.projects.selected.iter().filter_map(|row| row.airfoil()) {
            let runs = self.summed_up(key);
            if runs.len() < self.projects.fits().filter(|r| r.airfoil == key).count() {
                rows.remove(&Row::Airfoil(key));
                rows.extend(runs.iter().map(|r| Row::Run(r.number)));
            }
        }
        rows
    }

    /// What deleting `rows` removes: every run of an airfoil's row, the
    /// other runs and searches that go; the airfoils themselves only when
    /// asked to remove them ([`Self::delete_rows`]).
    pub(crate) fn removal_of(&self, rows: &BTreeSet<Row>) -> Removal {
        let (runs, searches) = self.taken(rows);
        let airfoils: BTreeSet<AirfoilKey> = rows.iter().filter_map(|row| row.airfoil()).collect();
        let own_runs = runs.iter().filter(|r| airfoils.contains(&r.airfoil)).count();
        let other_searches = searches.iter().filter(|s| !airfoils.contains(&s.airfoil)).count();
        Removal { airfoils: airfoils.into_iter().collect(), own_runs, other_runs: runs.len() - own_runs, other_searches, ..Removal::default() }
    }

    /// The runs and the searches that go when `rows` are deleted
    /// ([`Self::delete_rows`]).
    fn taken(&self, rows: &BTreeSet<Row>) -> (Vec<&Run>, Vec<&Search>) {
        let searches: BTreeSet<u32> = rows.iter().filter_map(|row| row.search()).collect();
        let airfoils: BTreeSet<AirfoilKey> = rows.iter().filter_map(|row| row.airfoil()).collect();
        let (gone, kept): (Vec<&Run>, Vec<&Run>) = self.projects.runs().iter().map(|r| &**r).partition(|r| goes(r, rows, &searches, &airfoils));
        let with_fits: HashSet<u32> = kept.iter().filter_map(|r| r.search).collect();
        let searches = self.projects.searches().iter().map(|s| &**s).filter(|s| !with_fits.contains(&s.number) || airfoils.contains(&s.airfoil));
        (gone, searches.collect())
    }

    /// The one run or search that goes when `rows` are deleted; None where
    /// more goes, or nothing.
    pub(crate) fn only_one(&self, rows: &BTreeSet<Row>) -> Option<One> {
        let (runs, searches) = self.taken(rows);
        let one = |search, number, airfoil| Some(One { search, number, name: self.projects.airfoil_name(airfoil).to_string(), runs: runs.iter().map(|r| r.number).collect() });
        match (&runs[..], &searches[..]) {
            ([run], []) => one(false, run.number, run.airfoil),
            (fits, [s]) if fits.iter().all(|r| r.search == Some(s.number)) => one(true, s.number, s.airfoil),
            _ => None,
        }
    }

    /// Deletes the selected runs, and the selected searches with their
    /// runs, and the runs a selected airfoil's row stands for (every run
    /// and search of it without a filter); the airfoil stays: runs never
    /// take their airfoil along. Edit > Restore deleted runs gives them
    /// back.
    pub fn delete_selected_runs(&mut self) {
        let rows = self.rows_to_delete();
        self.delete_rows(&rows, false);
    }

    /// Removes the selected airfoils from the project with their runs and
    /// searches, and the other runs and searches selected.
    pub fn remove_selected_airfoils(&mut self) {
        let rows = self.projects.selected.clone();
        self.delete_rows(&rows, true);
    }

    /// Removes the airfoil on screen from the project, with its runs and
    /// searches; Edit > Restore deleted runs brings them back.
    pub fn remove_current_airfoil(&mut self) {
        if let Some(key) = self.projects.current {
            self.delete_rows(&BTreeSet::from([Row::Airfoil(key)]), true);
        }
    }

    /// Deletes every run and search of the airfoil on screen, which stays.
    pub fn delete_runs_of_current_airfoil(&mut self) {
        if let Some(key) = self.projects.current {
            self.delete_rows(&BTreeSet::from([Row::Airfoil(key)]), false);
        }
    }

    /// Deletes the runs of `rows`, and their searches with their runs; an
    /// airfoil's row, every run and search of the airfoil. The airfoils go
    /// too only with `remove_airfoils`: an airfoil goes only where the
    /// user asked to remove it, and stays, with its points, when its last
    /// run goes; one that is a stored mix too stays as that. A search left without runs goes too; one that stays
    /// without the fit it ended on shows its last. One deletion, which
    /// Edit > Restore deleted runs gives back; the selection keeps what
    /// stays.
    pub(crate) fn delete_rows(&mut self, rows: &BTreeSet<Row>, remove_airfoils: bool) {
        let one = self.only_one(rows);
        let Some(file) = self.projects.file.as_mut() else { return };
        let searches: BTreeSet<u32> = rows.iter().filter_map(|row| row.search()).collect();
        let airfoils: BTreeSet<AirfoilKey> = rows.iter().filter_map(|row| row.airfoil()).collect();
        let mut removed = Deleted::default();
        if remove_airfoils {
            let mixes: HashSet<AirfoilKey> = file.runs.iter().filter(|r| r.is_mix()).map(|r| r.airfoil).collect();
            (removed.airfoils, file.airfoils) = std::mem::take(&mut file.airfoils).into_iter().partition(|a| airfoils.contains(&a.key) && !mixes.contains(&a.key));
        }
        (removed.runs, file.runs) = std::mem::take(&mut file.runs).into_iter().partition(|r| goes(r, rows, &searches, &airfoils));
        let with_fits: HashSet<u32> = file.runs.iter().filter_map(|r| r.search).collect();
        (removed.searches, file.searches) = std::mem::take(&mut file.searches)
            .into_iter()
            .partition(|s| !with_fits.contains(&s.number) || airfoils.contains(&s.airfoil));
        let gone: HashSet<u32> = removed.runs.iter().map(|r| r.number).collect();
        for search in &mut file.searches {
            if let Some(fit) = search.ended_on.filter(|f| gone.contains(f)) {
                Arc::make_mut(search).ended_on = None;
                removed.ended_on.push((search.number, fit));
            }
        }
        if removed.is_empty() {
            return;
        }
        let id = if removed.airfoils.is_empty() { "runlog-deleted" } else { "runlog-removed" };
        let said = match one {
            Some(one) if removed.airfoils.is_empty() => one.said("runlog-deleted-run", "runlog-deleted-search"),
            _ => i18n::tf(id, &[("what", removed.words().into())]),
        };
        self.projects.deleted.push(removed);
        self.projects.runs_changed();
        self.rows_taken_out();
        self.set_status(said);
    }

    /// What follows runs, and airfoils with them, taken out of the project
    /// (deleted, or a mix added taken back), and [`Projects::runs_changed`]:
    /// the run and the airfoil on screen let go where they went.
    pub(crate) fn rows_taken_out(&mut self) {
        // The airfoil that took the place of a removed one on screen (or
        // of one that is only a mix now), else the one before it, comes on
        // screen.
        let airfoils = self.projects.airfoils_to_fit();
        let next = self.projects.current.filter(|&c| airfoils.iter().all(|a| a.key != c)).map(|c| {
            let at = airfoils.partition_point(|x| x.key < c);
            airfoils.get(at).or(airfoils.last()).map(|x| x.key)
        });
        let gone = self.shown_run().is_some_and(|r| self.projects.run(r).is_none());
        match (next, self.projects.current) {
            // (A running fit keeps the screen.)
            _ if self.fitting() => self.show_later(),
            (Some(Some(key)), _) => self.switch_airfoil(key),
            (Some(None), _) => self.clear_airfoil(),
            // The shown run went and its airfoil stays: shown as the
            // airfoil is cut and aligned, not as that run placed it.
            (None, Some(key)) if gone => {
                self.show_airfoil(key);
            }
            (None, _) => {}
        }
        self.runs_redrawn();
    }

    /// Brings back what the latest deletion took away, each item to its
    /// place by its number, and selects what the log lists of it, the
    /// folders that hold it opened.
    pub fn restore_deleted_runs(&mut self) {
        let (Some(batch), Some(file)) = (self.projects.deleted.pop(), self.projects.file.as_mut()) else { return };
        // The comma that closes "naca0012 and its run, and 1 other run," in
        // the removal's sentence has nothing after it here.
        let status = i18n::tf("runlog-restored", &[("what", batch.words().trim_end_matches(',').into())]);
        self.projects.selected.clear();
        let airfoils: Vec<AirfoilKey> = batch.airfoils.iter().map(|a| a.key).collect();
        for airfoil in batch.airfoils {
            insert_by(&mut file.airfoils, airfoil, |a| a.key);
        }
        let searches: BTreeSet<u32> = batch.searches.iter().map(|s| s.number).collect();
        for search in batch.searches {
            self.projects.selected.insert(Row::Search(search.number));
            insert_by(&mut file.searches, search, |s| s.number);
        }
        for run in batch.runs {
            if !run.search.is_some_and(|s| searches.contains(&s)) {
                self.projects.selected.insert(Row::Run(run.number));
            }
            insert_by(&mut file.runs, run, |r| r.number);
        }
        // A search ends on its fit again.
        for (search, fit) in batch.ended_on {
            if let Ok(i) = file.searches.binary_search_by_key(&search, |s| s.number) {
                Arc::make_mut(&mut file.searches[i]).ended_on = Some(fit);
            }
        }
        self.projects.runs_changed();
        // The folders that hold what came back open, so that the log lists
        // it; a row the filters hide leaves the selection (19.17.3).
        let rows: Vec<Row> = self.projects.selected.iter().copied().collect();
        for row in rows {
            self.open_to(row);
        }
        self.drop_unlisted();
        self.runs_redrawn();
        match airfoils.first() {
            // A removed airfoil is back on screen.
            Some(&key) => self.switch_airfoil(key),
            None => self.show_restored(),
        }
        self.set_status(status);
    }

    /// Restored rows, selected where the log lists them, are shown as rows
    /// selected by a click are: the first of them in the log's order is its
    /// current row, in view; one run is shown, and of several the first
    /// where no run is.
    fn show_restored(&mut self) {
        let table = self.table();
        let first = table.order.iter().copied().find(|row| self.projects.selected.contains(row));
        if let Some(row) = first {
            self.explorer.grid.current = Some(row);
            self.explorer.grid.anchor = Some(row);
            self.explorer.grid.reveal = true;
        }
        self.on_selection_changed();
        if self.shown_run().is_none() && !self.fitting() {
            if let Some(run) = first.and_then(|row| self.run_of_row(row)).cloned() {
                self.show_run(&run);
                self.mark_selection();
            }
        }
    }

    /// Plots the runs anew: after a change of them
    /// ([`Projects::runs_changed`]; a batch of fits does it once for
    /// several), or of how the plot says them.
    pub(crate) fn runs_redrawn(&mut self) {
        self.explorer.forget_points();
        self.refresh_comparison();
    }

    /// Redraws the comparison plot from the visible runs.
    pub fn refresh_comparison(&mut self) {
        let _s = crate::perf::span("refresh_comparison");
        // While a sweep is on, or runs, the chart follows it.
        self.sweep_key = self.sweep_chart_key();
        if let Some(chart) = self.sweep_chart() {
            return self.draw_sweep_chart(chart);
        }
        let (x_axis, yc) = (self.explorer.x_axis, self.explorer.y_column);
        // Every run, also those of searches not open in the table.
        let rows_span = crate::perf::span("refresh.rows");
        let rows = self.filtered_runs();
        drop(rows_span);
        let points_span = crate::perf::span("refresh.points");
        // A run with nothing in a column plotted (not used, or not measured
        // yet) is left out: the rows plotted, their cells shared with the
        // log's.
        let x_column = match x_axis {
            XAxis::Column(c) => Some(c),
            XAxis::Sorted => None,
        };
        let rows: Vec<(u32, crate::grid::Cells)> = rows
            .into_iter()
            .filter(|(_, cells)| x_column.is_none_or(|c| !cells[c].0.is_none()) && !cells[yc].0.is_none())
            .collect();
        // A column's values along an axis: its numbers, or, where it holds
        // text (yes and no too), the place of each text in their list sorted
        // as the table sorts them (dates by their instant), with the texts
        // as the axis' labels.
        let along = |column: usize| -> (Vec<f64>, Option<Vec<(f64, String)>>) {
            let values = || rows.iter().map(|(_, cells)| &cells[column]);
            if values().all(|v| v.0.is_number()) {
                return (values().map(|v| v.0.number().unwrap()).collect(), None);
            }
            let mut texts: Vec<&(Cell, String)> = values().map(|v| (v.1.as_str(), v)).collect::<BTreeMap<_, _>>().into_values().collect();
            texts.sort_by(|a, b| compare(a, b));
            let labels: Vec<&str> = texts.iter().map(|v| v.1.as_str()).collect();
            let place: std::collections::HashMap<&str, usize> = labels.iter().enumerate().map(|(i, l)| (*l, i)).collect();
            let ticks = labels.iter().enumerate().map(|(i, l)| (i as f64, l.to_string())).collect();
            (values().map(|v| place[v.1.as_str()] as f64).collect(), Some(ticks))
        };
        let (ys, y_ticks) = along(yc);
        let (xs, ticks) = match x_column {
            Some(xc) => along(xc),
            // Sorted: each run's place among the y values, from 1; runs of
            // one value in the table's order.
            None => {
                let mut order: Vec<usize> = (0..ys.len()).collect();
                order.sort_by(|&a, &b| ys[a].total_cmp(&ys[b]));
                let mut place = vec![0.0; ys.len()];
                for (rank, &i) in order.iter().enumerate() {
                    place[i] = (rank + 1) as f64;
                }
                (place, None)
            }
        };
        // The rows in the order of their points, along x and then up.
        let mut order: Vec<usize> = (0..rows.len()).collect();
        order.sort_by(|&a, &b| xs[a].total_cmp(&xs[b]).then(ys[a].total_cmp(&ys[b])));
        let xy: Vec<(u32, [f64; 2])> = order.iter().map(|&i| (rows[i].0, [xs[i], ys[i]])).collect();
        drop(points_span);
        let labels_span = crate::perf::span("refresh.labels");
        let y_name = COLUMNS[yc].name;
        let c = &mut self.comparison;
        c.x_label = match x_axis {
            XAxis::Column(xc) => crate::log::column_label(xc).into(),
            XAxis::Sorted => i18n::tf("runlog-runs-sorted-by", &[("column", i18n::clause(crate::log::column_label(yc)).into())]),
        };
        c.y_label = crate::log::column_label(yc).into();
        let x_log = matches!(x_axis, XAxis::Column(xc) if COLUMNS[xc].log);
        c.log_x = x_log && ticks.is_none() && xy.iter().all(|p| p.1[0] > 0.0);
        c.log_y = COLUMNS[yc].log && y_ticks.is_none() && xy.iter().all(|p| p.1[1] > 0.0);
        // The runs' shared tolerance (of their search), where the y axis is
        // the metric it limits.
        let y = y_name;
        let projects = &self.projects;
        let tolerance_of = |number: u32| {
            let run = projects.run(number)?;
            match run.search.and_then(|s| projects.search(s)) {
                Some(search) => {
                    let o = &search.optimization_config;
                    o.tolerance.filter(|_| y == o.tolerance_metric.name())
                }
                None => run.options()?.tolerance.filter(|_| y == ToleranceMetric::MaxDeviation.name()),
            }
        };
        let tolerances: BTreeSet<u64> = xy.iter().map(|(number, _)| tolerance_of(*number).map_or(u64::MAX, f64::to_bits)).collect();
        c.tolerance = match tolerances.into_iter().collect::<Vec<_>>()[..] {
            [bits] if bits != u64::MAX => Some(f64::from_bits(bits)),
            _ => None,
        };
        // Each point's tooltip, said when it is hovered, the y value as the
        // log's cell writes it.
        let named = i18n::clause(crate::log::column_label(yc));
        // Each point's run as the project holds it.
        let runs: Vec<Option<&Run>> = xy.iter().map(|(number, _)| projects.run(*number)).collect();
        let cancelled: BTreeSet<usize> = runs.iter().enumerate().filter(|(_, r)| r.is_some_and(|r| r.result.cancelled)).map(|(i, _)| i).collect();
        let said: Vec<(u32, bool, crate::grid::Cells)> =
            order.iter().enumerate().map(|(i, &k)| (rows[k].0, cancelled.contains(&i), rows[k].1.clone())).collect();
        c.labels = crate::plots::Labels::new(said.len(), move |i| {
            let (number, cancelled, cells) = &said[i];
            let counts: &[usize] = match &cells[crate::runs::CONTROL_POINTS_COLUMN].0 {
                Cell::Counts(counts) => counts,
                _ => &[],
            };
            let id = if *cancelled { "runlog-chart-point-cancelled" } else { "runlog-chart-point" };
            point_words(id, *number, counts, &named, cells[yc].1.clone())
        });
        c.ticks = ticks;
        c.y_ticks = y_ticks;
        drop(labels_span);
        let set_span = crate::perf::span("refresh.set");
        // Added one after another by a job of several fits or as they are
        // measured, the points leave a view the user zoomed where it is.
        c.set(xy.iter().map(|p| p.1).collect(), None, self.explorer.follow.active() || self.measuring.is_some());
        // Runs that differ only in the setting along x are a series (a
        // sweep's), and the fits of a search are one: each is joined by a
        // line. Along a result nothing is, and the runs sorted are one line.
        // No line goes through a cancelled run.
        if x_axis == XAxis::Sorted {
            c.series = vec![(0..xy.len()).filter(|i| !cancelled.contains(i)).collect()];
        }
        if let Some(xc) = x_column.filter(|c| crate::runs::setting_columns().contains(c)) {
            let _series = crate::perf::span("refresh.series");
            let mut searches: std::collections::HashMap<u32, Vec<usize>> = std::collections::HashMap::new();
            let mut own: Vec<(usize, SeriesKey)> = Vec::new();
            for (i, &k) in order.iter().enumerate().filter(|(i, _)| !cancelled.contains(i)) {
                match runs[i].map(|r| (r, r.search)) {
                    Some((_, Some(search))) => searches.entry(search).or_default().push(i),
                    Some((run, None)) => own.push((i, series_key(run, &rows[k].1, xc))),
                    None => {}
                }
            }
            let mut series: Vec<Vec<usize>> = searches.into_values().chain(alike(own)).filter(|g| g.len() >= 2).collect();
            series.sort_unstable();
            c.series = series;
        }
        c.cancelled = cancelled;
        c.exceptions = runs.iter().enumerate().filter(|(_, r)| r.and_then(crate::runs::run_attention).is_some_and(|a| a.alert())).map(|(i, _)| i).collect();
        drop(set_span);
        let outlines_span = crate::perf::span("refresh.outlines");
        let profiles = self.explorer.profiles;
        c.airfoils = runs.iter().map(|r| r.and_then(|r| projects.airfoil_arc(r.airfoil)).filter(|_| profiles).cloned()).collect();
        drop(outlines_span);
        let _places = crate::perf::span("refresh.places");
        // Where each run's point is, and each search's fits': a change of
        // the selection or the shown run marks them without going through
        // every run.
        let mut places = PointPlaces::default();
        for (i, (number, _)) in xy.iter().enumerate() {
            places.runs.insert(*number, i);
            if let Some(search) = runs[i].and_then(|r| r.search) {
                places.searches.entry(search).or_default().push(i);
            }
        }
        self.explorer.points = Some(xy);
        self.explorer.point_places = places;
        self.mark_selection();
    }

    /// Marks the selected runs' points (a selected search's, its fits') and
    /// the shown run's: as many lookups as runs selected. Called wherever
    /// the selection or the shown run changes, so the convergence chart
    /// follows them here too ([`Self::chart_follows_selection`]).
    pub(crate) fn mark_selection(&mut self) {
        self.chart_follows_selection();
        if self.explorer.points.is_none() {
            return self.refresh_comparison();
        }
        let points = self.explorer.points.as_ref().unwrap();
        let places = &self.explorer.point_places;
        let mut marked: Vec<usize> = Vec::new();
        for row in &self.projects.selected {
            match row {
                Row::Run(number) => marked.extend(places.runs.get(number)),
                Row::Search(search) => marked.extend(places.searches.get(search).into_iter().flatten()),
                // The chart shows runs: an airfoil's row is the Rows' and
                // the Columns view's only.
                Row::Airfoil(_) => {}
            }
        }
        marked.sort_unstable();
        marked.dedup();
        self.comparison.marked = marked.into_iter().map(|i| points[i].1).collect();
        self.comparison.shown = self.shown_run().and_then(|number| places.runs.get(&number)).map(|&i| points[i].1);
    }

    /// A click on the `index`th point of the runs plot: selects its run as
    /// a plain click on its row does, and brings the row into view.
    pub fn click_plotted_run(&mut self, index: usize) {
        let Some(number) = self.explorer.points.as_ref().and_then(|p| p.get(index)).map(|(number, _)| *number) else { return };
        // Its search opens, to show the run.
        let row = Row::Run(number);
        self.open_to(row);
        self.click_run(row, &[row], egui::Modifiers::NONE);
        self.explorer.grid.reveal = true;
    }

    pub(crate) fn on_selection_changed(&mut self) {
        if self.projects.selected.len() == 1 {
            let row = *self.projects.selected.iter().next().unwrap();
            // A search shows the fit it ended on. While fitting the log
            // stays usable, but the fit holds the sheet.
            let run = self.run_of_row(row).cloned();
            match (run, row) {
                // An airfoil's row stands for the airfoil.
                (Some(run), _) => {
                    if !self.refused_while_fitting(if matches!(row, Row::Airfoil(_)) { "airfoil" } else { "run" }) {
                        self.show_run(&run);
                    }
                }
                // An airfoil without runs: its points, not fitted yet.
                (None, Row::Airfoil(key)) if !self.projects.of_current(key) || self.shown_run().is_some() => self.switch_airfoil(key),
                (None, _) => {}
            }
        }
        self.mark_selection();
    }

    /// The table of points of tab `tab`: the points the profile shows (a
    /// row's point is the one it rings), with the decimals of their file,
    /// scaled where they are aligned; or the control points of the fit on
    /// screen, a section after the other (a junction's point ends one and
    /// begins the next), none while a fit runs. Made when its points change,
    /// not on every frame.
    pub(crate) fn point_table(&mut self, tab: usize) -> std::rc::Rc<PointTable> {
        use std::hash::{Hash, Hasher};
        let mut of = std::collections::hash_map::DefaultHasher::new();
        (tab, spline_airfoil_designer::formatting::decimal_point(), i18n::active()).hash(&mut of);
        let bits = |points: &[spline_airfoil_designer::Vec2], of: &mut std::collections::hash_map::DefaultHasher| {
            points.len().hash(of);
            points.iter().for_each(|q| (q.x.to_bits(), q.y.to_bits()).hash(of));
        };
        let name = self.stored_outline().map(|a| a.display_name().to_string());
        name.hash(&mut of);
        let aligned = self.transform_on_screen().map(|t| if t.to == AlignTo::Curve { "curve" } else { "data" });
        aligned.hash(&mut of);
        let fitting = self.fitting();
        let fit = self.fit().filter(|_| !fitting);
        let decimals = self.plotted_decimals().unwrap_or(0);
        match (tab, fit) {
            (1, _) => (decimals, bits(self.main_plot.data(), &mut of)).hash(&mut of),
            (2, None) => fitting.hash(&mut of),
            (2, Some(f)) => (f.degree, f.section_control_points.iter().for_each(|s| bits(s, &mut of))).hash(&mut of),
            _ => {}
        }
        let key = of.finish();
        if let Some((_, table)) = self.explorer.point_table.as_ref().filter(|(k, _)| *k == key) {
            return table.clone();
        }
        // What the points are of: the airfoil's name, what they are, and
        // what they are aligned to.
        let named = |id: &str, args: &[(&str, i18n::FluentValue)]| {
            name.as_ref().map_or(String::new(), |n| {
                let mut args = args.to_vec();
                args.push(("name", n.as_str().into()));
                let about = i18n::tf(id, &args);
                match aligned {
                    Some(to) => i18n::tf("runlog-points-aligned", &[("about", about.into()), ("to", to.into())]),
                    None => about,
                }
            })
        };
        let table = match tab {
            1 => {
                let points = self.main_plot.data();
                let rows: Vec<Vec<String>> =
                    points.iter().enumerate().map(|(i, q)| vec![(i + 1).to_string(), fixed(q.x, decimals), fixed(q.y, decimals)]).collect();
                PointTable {
                    heads: vec![i18n::s("runlog-point-head"), "x", "y"],
                    tables: if rows.is_empty() { vec![] } else { vec![(None, rows)] },
                    about: if points.is_empty() { String::new() } else { named("runlog-points-about", &[("count", i18n::count(points.len()))]) },
                    hint: i18n::s("runlog-points-hint"),
                    noun: POINTS,
                }
            }
            _ => {
                let sections = fit.map_or(&[][..], |f| &f.section_control_points[..]);
                // A table a section, so that no row has to say which it is of.
                let tables = sections
                    .iter()
                    .enumerate()
                    .map(|(s, points)| {
                        let rows = points
                            .iter()
                            .enumerate()
                            .map(|(i, q)| vec![(i + 1).to_string(), fixed(q.x, CONTROL_POINT_DECIMALS), fixed(q.y, CONTROL_POINT_DECIMALS)])
                            .collect();
                        (Some(i18n::tf("runlog-points-section", &[("section", (s + 1).into())])), rows)
                    })
                    .collect();
                let counts: Vec<usize> = sections.iter().map(Vec::len).collect();
                let about = match fit {
                    Some(f) => named("runlog-control-points-about", &[("degree", f.degree.into()), ("counts", crate::sidebar::count_text(&counts).into())]),
                    None => String::new(),
                };
                let hint = i18n::s(if fitting { "runlog-control-points-fitting" } else { "runlog-control-points-hint" });
                PointTable { heads: vec![i18n::s("runlog-point-head"), "x", "y"], tables, about, hint, noun: CONTROL_POINTS }
            }
        };
        let table = std::rc::Rc::new(table);
        self.explorer.point_table = Some((key, table.clone()));
        // Other points: what was selected of the last ones is not of these.
        self.explorer.point_selection = None;
        table
    }

    /// Copies the table of points as text. True when it is copied.
    pub(crate) fn copy_points(&mut self, ctx: &egui::Context, table: &PointTable) -> bool {
        let id = if table.noun == POINTS { "runlog-copied-points" } else { "runlog-copied-control-points" };
        self.copied(ctx, table.text(), i18n::tf(id, &[("count", i18n::count(table.len()))]))
    }

    /// The report's Points tab: the choice of the data or the control
    /// points, a line saying what they are of, and their table down to the
    /// tab's end. Its copy icon is in the tab row (crate::report).
    pub(crate) fn points_view(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        ui.spacing_mut().item_spacing.y = size::CONTROL_GAP;
        let mut kind = self.point_kind;
        let kinds = crate::report::point_kinds();
        let items = [(0, kinds[0], i18n::s("runlog-points-data-tip")), (1, kinds[1], i18n::s("runlog-points-control-tip"))];
        if widgets::segmented(ui, &p, &mut kind, &items, ui.available_width()) {
            self.set_point_kind(kind);
        }
        let page = crate::motion::page(ui.ctx(), egui::Id::unique("points_page"), self.point_kind, self.point_kind as f32);
        page.show(ui, ui.available_rect_before_wrap(), p.sheet, |ui| self.points_of_kind(ui));
    }

    /// The points of the kind chosen.
    fn points_of_kind(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let table = self.point_table(self.point_kind + 1);
        if !table.about.is_empty() {
            ui.add(egui::Label::new(RichText::new(table.about.clone()).color(p.pencil)).truncate());
        }
        let height = ui.available_height().max(80.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover());
        self.explorer.points_rect = rect;
        let radius = widgets::menu_radius();
        ui.painter().rect_filled(rect, radius, p.sheet);
        if table.len() == 0 {
            crate::plots::centred_hint(ui, rect, rect, table.hint, p.pencil, size::INSET);
        } else {
            let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(1.0)));
            inside.set_clip_rect(rect.shrink(1.0));
            let scroll_to = self.explorer.points_scroll_to.take();
            // The data's rows are the probe's points, a line each.
            let data = self.point_kind == 0;
            let probe = self.probe.shown().filter(|_| data);
            self.explorer.points_probe = probe;
            let (clicked, hovered, reached) = point_grid(&mut inside, &p, &table, &mut self.explorer.point_selection, scroll_to, probe);
            if let Some(i) = hovered.filter(|_| data) {
                self.probe.hovered(i);
            }
            if clicked {
                // A control row or a blank click releases the data pin.
                // Shift-click and single-cell copy keep the grid's range.
                self.probe.pin = self.explorer.point_selection.filter(|_| data)
                    .map(|(_, (i, _))| (i, self.trace.station_of(i, &self.main_plot)));
                self.explorer.points_have_keys = self.explorer.point_selection.is_some();
                ui.ctx().request_repaint();
            }
            // Reached by Tab, it has Ctrl+A and Ctrl+C too.
            if reached {
                self.explorer.points_have_keys = true;
            }
        }
        ui.painter().rect_stroke(rect, radius, egui::Stroke::new(1.0, p.rule), egui::StrokeKind::Inside);
    }

    /// Picking a point gives the selection the clipboard even in a narrow
    /// window where the Points tab does not stand beside the profile.
    pub(crate) fn point_keys(&mut self, ui: &mut Ui) {
        if self.explorer.points_have_keys && !self.typing(ui.ctx()) && !self.modal_open() && !self.popover_open(ui.ctx()) {
            // Ctrl+A selects every cell, Ctrl+C copies the selected ones.
            if ui.input_mut(|i| i.consume_shortcut(&egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, Key::A))) {
                self.explorer.point_selection = self.point_table(self.point_kind + 1).everything();
                // The profile and trace may already have drawn this
                // frame: show the newly selected range there as well.
                ui.ctx().request_repaint();
            }
            let copy = ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy)));
            if copy {
                let table = self.point_table(self.point_kind + 1);
                let Some(selection) = self.explorer.point_selection else { return };
                let (text, count) = table.selected_text(selection);
                self.copied(ui.ctx(), text, i18n::tf("runlog-copied-values", &[("count", i18n::count(count))]));
            }
        }
    }

    /// Selects one run (or a search's row), as a plain click on it does:
    /// it shows in the plots, on its airfoil, and in the report column.
    pub fn select_run(&mut self, row: Row) {
        self.click_run(row, &[row], egui::Modifiers::NONE);
    }

    /// The first row of the run table that shows a run, and that run (a
    /// search's row: the fit it ended on; an airfoil's, its best run): an
    /// airfoil not fitted is passed over. None for a table without runs.
    pub(crate) fn first_row(&mut self) -> Option<(Row, Run)> {
        let table = self.table();
        table.order.iter().find_map(|&row| Some((row, self.run_of_row(row)?.clone())))
    }

    pub(crate) fn click_run(&mut self, row: Row, order: &[Row], modifiers: egui::Modifiers) {
        // (Which rows are open folders is the project's to say.)
        let onto: Vec<bool> = if modifiers.shift { (0..order.len()).map(|i| self.opens_onto(order, i)).collect() } else { vec![] };
        self.explorer.grid.click(&mut self.projects.selected, row, order, modifiers, |i| onto[i]);
        self.on_selection_changed();
    }

    /// Whether `order[i]` is the row of an open folder: the row after it
    /// is one of its own (a run or search of the airfoil, a fit of the
    /// search).
    fn opens_onto(&self, order: &[Row], i: usize) -> bool {
        let Some(&next) = order.get(i + 1) else { return false };
        match (order[i], next) {
            (Row::Airfoil(key), Row::Run(n)) => self.projects.run(n).is_some_and(|r| r.airfoil == key),
            (Row::Airfoil(key), Row::Search(s)) => self.projects.search(s).is_some_and(|s| s.airfoil == key),
            (Row::Search(s), Row::Run(n)) => self.projects.run(n).is_some_and(|r| r.search == Some(s)),
            _ => false,
        }
    }
}

#[cfg(test)]
mod i18n_tests {
    use super::*;
    use crate::i18n::{Locale, ThreadLocale};

    fn removal(airfoils: u32, own_runs: usize, other_runs: usize, other_searches: usize) -> Removal {
        Removal { airfoils: (0..airfoils).map(AirfoilKey).collect(), own_runs, other_runs, other_searches, ..Removal::default() }
    }

    #[test]
    fn removals_say_what_goes_in_whole_sentences() {
        {
            let _en = ThreadLocale::new(Locale::En);
            assert_eq!(removal(1, 2, 0, 0).words("naca0012"), "naca0012 and its 2 runs");
            assert_eq!(removal(2, 9, 0, 0).words("x"), "2 airfoils and their 9 runs");
            assert_eq!(removal(1, 1, 3, 1).words("naca0012"), "naca0012 and its run, and 3 other runs and 1 tolerance search,");
            assert_eq!(
                removal(1, 2, 1, 0).question("naca0012"),
                "Delete the 2 runs of naca0012 and keep the airfoil, or remove naca0012 from the project with its runs? 1 other run goes either way."
            );
            assert_eq!(
                removal(2, 0, 1, 0).question("x"),
                "Delete 1 run and keep the 2 airfoils, or remove the 2 airfoils from the project too?"
            );
            assert_eq!(
                removal(1, 1, 3, 2).question("e387"),
                "Delete the run of e387 and keep the airfoil, or remove e387 from the project with its run? 3 other runs and 2 tolerance searches go either way."
            );
            assert_eq!(removal(1, 1, 0, 1).question("e387"), "Delete the run of e387 and keep the airfoil, or remove e387 from the project with its run? 1 tolerance search goes either way.");
        }
        let _de = ThreadLocale::new(Locale::De);
        assert_eq!(removal(1, 1, 0, 0).question("e387"), "Den Lauf von e387 löschen und das Profil behalten oder e387 mit seinem Lauf aus dem Projekt entfernen?");
        assert_eq!(removal(1, 1, 3, 1).words("naca0012"), "naca0012 und seinen Lauf sowie 3 weitere Läufe und 1 Toleranzsuche");
        assert_eq!(
            removal(1, 2, 1, 0).question("naca0012"),
            "Die 2 Läufe von naca0012 löschen und das Profil behalten oder naca0012 mit seinen Läufen aus dem Projekt entfernen? 1 weiterer Lauf wird in beiden Fällen gelöscht."
        );
        assert_eq!(
            removal(1, 0, 0, 0).remove_prompt("e387"),
            "e387 aus dem Projekt entfernen? Bearbeiten > Wiederherstellen macht das rückgängig."
        );
        assert_eq!(
            removal(2, 0, 0, 1).remove_prompt("x"),
            "2 Profile sowie 1 Toleranzsuche aus dem Projekt entfernen? Bearbeiten > Wiederherstellen macht das rückgängig."
        );
    }

    #[test]
    fn deleted_runs_name_what_restoring_brings_back() {
        let three = Deleted::default();
        {
            let _en = ThreadLocale::new(Locale::En);
            assert_eq!(three.restore_label(), "Restore 0 &deleted runs");
        }
        let _de = ThreadLocale::new(Locale::De);
        assert_eq!(three.restore_label(), "0 &gelöschte Läufe wiederherstellen");
    }
}
