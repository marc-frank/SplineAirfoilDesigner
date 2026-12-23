//! The projects open beside one another, each a tab of the window's bar
//! (`title_bar.rs`). The window works on one of them, the project shown,
//! which [`App`] holds itself; what the others are waits in an [`Aside`]
//! each. Showing another puts the one shown aside, empties the window as a
//! new project does ([`App::reset_project`]) and takes the other up as it
//! was left. A fit belongs to the project shown: the tabs stay while it
//! runs.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use spline_airfoil_designer::project::AirfoilKey;

use super::App;
use crate::actions::{file_name, same_file};
use crate::explorer::{Projects, Row};
use crate::fitting::SweepChart;
use crate::history::History;
use crate::i18n::{self, tf};
use crate::mix::Mix;
use crate::mix_list::MixRow;
use crate::runs::Filters;
use crate::settings::Values;

/// An open project that is not shown: the project, and what the window
/// had of it as it was left.
struct Aside {
    projects: Projects,
    mix: Mix,
    /// The settings column's fields and their undo history.
    values: Values,
    history: History<Values>,
    /// The run on the sheet, by its number.
    shown: Option<u32>,
    kept_sweep: Option<(String, SweepChart)>,
    /// The log's filters, its current row and the folders open in it; the
    /// filters and the selected rows of the list of the mixes.
    filters: Filters,
    row: Option<Row>,
    expanded: BTreeSet<u32>,
    open_airfoils: BTreeSet<AirfoilKey>,
    mix_filters: Filters,
    mix_rows: BTreeSet<MixRow>,
}

/// The projects not shown, in the order of their tabs: those left and
/// those right of the one shown.
#[derive(Default)]
pub struct Tabs {
    before: Vec<Aside>,
    after: Vec<Aside>,
}

impl Tabs {
    fn asides(&self) -> impl Iterator<Item = &Aside> {
        self.before.iter().chain(&self.after)
    }

    fn asides_mut(&mut self) -> impl Iterator<Item = &mut Aside> {
        self.before.iter_mut().chain(&mut self.after)
    }
}

/// A project as it was left: which it is, its changes (their mark,
/// [`Projects::change`], set anew with each of them and not by the measures
/// the background measuring hands it) and the name typed for its mix.
pub(crate) type Left = (u64, u64, String);

impl Aside {
    /// Whether closing it would lose changes. (A name typed for its mix
    /// was taken as it was put aside.)
    fn unsaved(&self) -> bool {
        self.projects.file.is_some() && self.projects.modified
    }

    fn left(&self) -> Left {
        (self.projects.id, self.projects.change, self.mix.name.clone())
    }
}

/// What a click in the bar's tabs asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TabAct {
    /// Shows the project of this number ([`Projects::id`]).
    Show(u64),
    /// Closes it.
    Close(u64),
}

impl App {
    /// The open projects in the order of their tabs.
    pub(crate) fn open_projects(&self) -> impl Iterator<Item = &Projects> {
        let (before, after) = (self.tabs.before.iter(), self.tabs.after.iter());
        before.map(|a| &a.projects).chain([&self.projects]).chain(after.map(|a| &a.projects))
    }

    /// Whether more than one project is open.
    pub(crate) fn several_projects(&self) -> bool {
        self.tabs.asides().next().is_some()
    }

    /// The open project of number `id`; none, one closed since.
    pub(crate) fn project_mut(&mut self, id: u64) -> Option<&mut Projects> {
        [&mut self.projects].into_iter().chain(self.tabs.asides_mut().map(|a| &mut a.projects)).find(|p| p.id == id)
    }

    /// The number of the open project whose file is `path`.
    pub(crate) fn project_of_file(&self, path: &Path) -> Option<u64> {
        self.open_projects().find(|p| p.path.as_deref().is_some_and(|own| same_file(own, path))).map(|p| p.id)
    }

    /// Whether a project that is not shown has changes to lose.
    pub(crate) fn unsaved_aside(&self) -> bool {
        self.tabs.asides().any(Aside::unsaved)
    }

    /// What a close of the window leaves behind, a project each.
    pub(crate) fn left_behind(&self) -> Vec<Left> {
        self.tabs.asides().map(Aside::left).chain([self.left_shown()]).collect()
    }

    fn left_shown(&self) -> Left {
        (self.projects.id, self.projects.change, self.mix.name.clone())
    }

    /// The file `path` is the project shown's from now on: a project of
    /// another tab that had it has none any more, and is unsaved.
    pub(crate) fn take_file(&mut self, id: u64, path: &Path) {
        let asides = self.tabs.asides_mut().map(|a| &mut a.projects);
        for other in [&mut self.projects].into_iter().chain(asides).filter(|p| p.id != id) {
            if other.path.as_deref().is_some_and(|own| same_file(own, path)) {
                (other.path, other.seen) = (None, None);
                other.changed();
            }
        }
    }

    /// Puts the project shown aside: the window is left empty.
    fn put_aside(&mut self) -> Aside {
        // As a click elsewhere: a handle of the chart held lets go, a name
        // typed is taken.
        self.settle_mix();
        let values = self.settings.values();
        self.history.commit(&values);
        let shown = self.shown_run();
        let mut projects = Projects::new();
        std::mem::swap(&mut projects, &mut self.projects);
        let (log, mixes) = (&mut self.explorer, &mut self.mix_view);
        let aside = Aside {
            projects,
            mix: std::mem::take(&mut self.mix),
            history: std::mem::replace(&mut self.history, History::new(values.clone())),
            values,
            shown,
            kept_sweep: self.kept_sweep.take(),
            filters: std::mem::take(&mut log.grid.filters),
            row: log.grid.current.take(),
            expanded: std::mem::take(&mut log.expanded),
            open_airfoils: std::mem::take(&mut log.open_airfoils),
            mix_filters: std::mem::take(&mut mixes.grid.filters),
            mix_rows: std::mem::take(&mut mixes.selected),
        };
        self.reset_project();
        aside
    }

    /// Takes up a project put aside, in the window left empty.
    fn take_up(&mut self, aside: Aside) {
        let current = aside.projects.current;
        (self.projects, self.mix, self.kept_sweep) = (aside.projects, aside.mix, aside.kept_sweep);
        let log = &mut self.explorer;
        (log.grid.filters, log.grid.current, log.grid.anchor, log.grid.reveal) = (aside.filters, aside.row, aside.row, true);
        (log.expanded, log.open_airfoils) = (aside.expanded, aside.open_airfoils);
        (self.mix_view.grid.filters, self.mix_view.selected) = (aside.mix_filters, aside.mix_rows);
        // The airfoil is cut by the settings; showing it settles them with
        // what follows from it, and they are then as they were left.
        self.settings.restore(&aside.values);
        if let Some(key) = current {
            self.show_airfoil(key);
        }
        if let Some(run) = aside.shown.and_then(|n| self.projects.run(n)).cloned() {
            self.show_run(&run);
        }
        self.restore(&aside.values);
        self.history = aside.history;
        self.start_measuring();
        self.runs_redrawn();
    }

    /// Shows the open project of number `id` in place of the one shown;
    /// false where it does not (a fit runs, or it was closed since).
    pub(crate) fn show_project(&mut self, id: u64) -> bool {
        if id == self.projects.id {
            return true;
        }
        let Some(k) = self.open_projects().position(|p| p.id == id) else { return false };
        if self.refused_while_fitting("tab") {
            return false;
        }
        let shown = self.put_aside();
        let Tabs { mut before, after } = std::mem::take(&mut self.tabs);
        before.push(shown);
        before.extend(after);
        let after = before.split_off(k + 1);
        let next = before.pop();
        self.tabs = Tabs { before, after };
        if let Some(next) = next {
            self.take_up(next);
        }
        true
    }

    /// Shows the project of the tab after the one shown (`forward`) or
    /// before it, round at the ends.
    pub(crate) fn show_next_project(&mut self, forward: bool) {
        let ids: Vec<u64> = self.open_projects().map(|p| p.id).collect();
        let step = if forward { 1 } else { ids.len() - 1 };
        self.show_project(ids[(self.tabs.before.len() + step) % ids.len()]);
    }

    /// An empty project to open or begin one in: the one shown where it is
    /// empty, else a new last tab, the settings as they are.
    pub(crate) fn begin_project(&mut self) {
        if self.projects.file.is_none() {
            return self.reset_project();
        }
        let shown = self.put_aside();
        self.tabs.before.push(shown);
        let right = std::mem::take(&mut self.tabs.after);
        self.tabs.before.extend(right);
    }

    /// Closes the open project of number `id`: where changes would be lost
    /// it is shown and asked about. The project right of it shows then,
    /// else the one left of it, else an empty one.
    pub(crate) fn close_project(&mut self, id: u64) {
        // (What is left aside has nothing to ask about.)
        let saving = self.saved_later.iter().any(|later| later.project == id);
        let closed = [&mut self.tabs.before, &mut self.tabs.after].into_iter().find_map(|side| {
            let k = side.iter().position(|a| a.projects.id == id && !a.unsaved() && !saving)?;
            Some(side.remove(k).projects.path)
        });
        if let Some(path) = closed {
            return self.say_closed(path);
        }
        if !self.show_project(id) || self.refused_while_fitting("tab") {
            return;
        }
        if !self.confirm_discard(i18n::s("actions-close-project-cancelled"), move |app| app.close_project(id)) {
            return;
        }
        let path = self.projects.path.take();
        self.reset_project();
        let next = if self.tabs.after.is_empty() { self.tabs.before.pop() } else { Some(self.tabs.after.remove(0)) };
        if let Some(next) = next {
            self.take_up(next);
        }
        self.say_closed(path);
    }

    /// The status line says that the project of the file `path` is closed.
    fn say_closed(&mut self, path: Option<PathBuf>) {
        self.set_status(match path {
            Some(path) => tf("actions-closed-project", &[("name", file_name(&path).into())]),
            None => i18n::t("actions-closed-unnamed"),
        });
    }

    /// Whether the app may close as far as the open projects go: each that
    /// has something to lose is shown and asked about
    /// ([`Self::confirm_discard`]), the one shown first; then `retry` comes
    /// back here with what the user agreed to lose, `given_up`. A fit that
    /// runs, which closing cancels, is cancelled where another project is
    /// to be shown.
    pub(crate) fn confirm_leaving(&mut self, cancelled: &str, given_up: Vec<Left>, retry: impl FnOnce(&mut App, Vec<Left>) + 'static) -> bool {
        let asks = |left: &Left, unsaved: bool| (unsaved || self.saved_later.iter().any(|later| later.project == left.0)) && !given_up.contains(left);
        let shown = asks(&self.left_shown(), self.has_unsaved());
        let other = self.tabs.asides().find(|a| asks(&a.left(), a.unsaved())).map(|a| a.projects.id);
        if !shown {
            let Some(id) = other else { return true };
            self.leave_fit();
            self.show_project(id);
        }
        self.confirm_discard(cancelled, move |app| {
            let mut given_up = given_up;
            if std::mem::take(&mut app.discard_confirmed) {
                given_up.push(app.left_shown());
            }
            retry(app, given_up);
        })
    }

    /// Does what a click in the tabs asked for.
    pub(crate) fn tab_act(&mut self, act: TabAct) {
        match act {
            TabAct::Show(id) => {
                self.show_project(id);
            }
            TabAct::Close(id) => self.close_project(id),
        }
    }
}
