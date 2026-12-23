//! What the sheet shows: nothing, an airfoil, a run of the project, a fit
//! the project did not keep, or a fit that failed. One value ([`Show`]),
//! put on the sheet by [`App::show`] alone (what a change of the project
//! made of it while a job keeps the sheet, [`App::show_later`] notes for the
//! job's end), which also places the airfoil
//! (cut and aligned as the run shown was fitted and is aligned, else as the
//! airfoil is) and fills the convergence chart with the history of what is
//! shown: the curve drawn, the number of its run, the airfoil's placement
//! and the chart change together. These and the failure are private fields
//! of [`App`] that this module alone writes; the others read them. Every
//! job ends here: on the run it stored, else on the finished run the
//! project keeps in its place, else on what was shown before.

use spline_airfoil_designer::geometry::AirfoilData;
use spline_airfoil_designer::analysis::Report;
use spline_airfoil_designer::models::FitResult;
use spline_airfoil_designer::project::{AirfoilKey, Run};

use eframe::egui;

use crate::app::App;
use crate::plots::LossPlot;
use crate::theme::Palette;

/// A record of the convergence chart: evaluation, seconds, error.
pub(crate) type Record = (usize, f64, f64);

/// What [`App::show`] puts on the sheet.
pub(crate) enum Show<'a> {
    /// No airfoil: the window as at its start.
    Nothing,
    /// An airfoil of the project without a fit, cut as the next fit will
    /// cut it (in one section where the settings cannot cut it), on the
    /// chord it is aligned to.
    Airfoil(AirfoilKey),
    /// A run of the project, on its airfoil cut into the run's own sections
    /// and placed as the run is aligned ([`spline_airfoil_designer::project::ProjectFile::sections_of`]),
    /// its curve mapped by the run's transform ([`Run::shown_result`]), so
    /// everything drawn, measured, exported or copied of it is; with the
    /// history its report gives ([`App::history_of`]).
    Run(&'a Run),
    /// A fit just made of the airfoil on screen, drawn as the airfoil is
    /// aligned, with the history of its job: a step of a running sweep,
    /// named as the run the project kept it as (each run's own alignment
    /// waits for the sweep's end), or a fit the project did not keep (no
    /// run).
    Fit(&'a FitResult, Option<u32>, Vec<Record>),
    /// A fit that failed: its error and the history of its job, without a
    /// curve, until another run is shown or a fit starts. No run is shown
    /// meanwhile, so nothing acts on the one shown before (Export, Save,
    /// the state line, the log's mark).
    Failed(String, Vec<Record>),
}

impl App {
    /// The airfoil on screen, cut and placed for what the sheet shows.
    pub fn airfoil(&self) -> Option<&AirfoilData> {
        self.airfoil.as_ref()
    }

    /// The airfoil on screen, for a test to change.
    #[cfg(test)]
    pub fn airfoil_mut(&mut self) -> Option<&mut AirfoilData> {
        self.airfoil.as_mut()
    }

    /// The convergence chart.
    pub fn loss(&self) -> &LossPlot {
        &self.loss
    }

    /// The convergence chart, for a test to set its axes and view.
    #[cfg(test)]
    pub fn loss_mut(&mut self) -> &mut LossPlot {
        &mut self.loss
    }

    /// Draws the convergence chart in `ui`.
    pub(crate) fn draw_loss(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let hint = crate::i18n::s(if self.fitting() { "plots-loss-hint-fitting" } else { "plots-loss-hint-none" });
        self.loss.show(ui, p, self.zoom_ms, hint);
    }

    /// Sets what the convergence chart has along x and its log scales (as
    /// [`LossPlot`] numbers them), the whole history in view.
    pub(crate) fn set_loss_axes(&mut self, x_axis: usize, log_mode: usize) {
        (self.loss.x_axis, self.loss.log_mode) = (x_axis, log_mode);
        self.loss.view.follow = true;
    }

    /// The curve on the sheet.
    pub fn fit(&self) -> Option<&FitResult> {
        self.fit.as_ref()
    }

    /// The run on the sheet, by its number.
    pub fn shown_run(&self) -> Option<u32> {
        self.shown_run
    }

    /// The run on the sheet, as the project holds it.
    pub fn shown(&self) -> Option<&Run> {
        self.shown_run.and_then(|number| self.projects.run(number))
    }

    /// The failure the sheet shows; none while a fit runs.
    pub fn fit_failed(&self) -> Option<&str> {
        self.failed.as_deref().filter(|_| !self.fitting())
    }

    /// Keeps the report measured of the curve on the sheet with it.
    pub(crate) fn keep_report(&mut self, report: Report) {
        if let Some(fit) = self.fit.as_mut() {
            fit.report = Some(report);
        }
    }

    /// The curve on the sheet, for a test to change.
    #[cfg(test)]
    pub fn fit_mut(&mut self) -> Option<&mut FitResult> {
        self.fit.as_mut()
    }

    /// Puts `what` on the sheet, with the airfoil placed for it and its
    /// history in the convergence chart. False where an airfoil cannot be
    /// shown (the project does not hold it, or it cannot be cut): then
    /// nothing changes.
    pub(crate) fn show(&mut self, what: Show<'_>) -> bool {
        match what {
            Show::Nothing => {
                self.airfoil = None;
                self.projects.current = None;
                self.main_plot.set_data(&[]);
                (self.fit, self.shown_run, self.failed) = (None, None, None);
                self.loss.reset();
            }
            Show::Airfoil(key) => {
                let Some(held) = self.projects.airfoil_arc(key).cloned() else { return false };
                let Ok(cut) = self.cut_by_settings(&held.outline).or_else(|_| held.outline.cut(1)) else { return false };
                let airfoil = held.chord().map_or_else(|| cut.clone(), |chord| cut.transformed(&chord));
                self.projects.current = Some(key);
                (self.fit, self.shown_run, self.failed) = (None, None, None);
                self.quiet = true;
                self.settings.sections.value.set_max(airfoil.outline.coordinates.len().saturating_sub(1).clamp(1, crate::settings::LARGEST_COUNT));
                self.main_plot.set_data(&airfoil.outline.coordinates);
                self.loss.reset();
                self.airfoil = Some(airfoil);
                self.update_auto_tolerance();
                self.accept_settings_quietly();
            }
            Show::Run(run) => {
                if !self.projects.of_current(run.airfoil) && !self.show(Show::Airfoil(run.airfoil)) {
                    return false;
                }
                // An airfoil the run's settings cannot cut stays as it is.
                if let Some(sections) = self.projects.file.as_ref().and_then(|f| f.sections_of(run).ok()) {
                    self.airfoil = Some(sections);
                }
                self.draw_airfoil();
                (self.fit, self.shown_run, self.failed) = (Some(run.shown_result().into_owned()), Some(run.number), None);
                self.loss.set_data(self.history_of(run));
                self.show_current_fit();
            }
            Show::Fit(fit, run, history) => {
                let mut placed = fit.clone();
                if let Some(chord) = self.chord_while_fitting(self.projects.current) {
                    placed.place(|p| chord.place(p));
                }
                self.draw_airfoil();
                (self.fit, self.shown_run, self.failed) = (Some(placed), run, None);
                self.loss.set_data(history);
                self.show_current_fit();
            }
            Show::Failed(error, history) => {
                (self.fit, self.shown_run, self.failed) = (None, None, Some(error));
                self.draw_airfoil();
                self.show_current_fit();
                self.loss.set_data(history);
            }
        }
        true
    }

    /// Puts an airfoil of the project on screen without a fit ([`Show::Airfoil`]);
    /// false when the project does not hold it.
    pub fn show_airfoil(&mut self, key: AirfoilKey) -> bool {
        self.show(Show::Airfoil(key))
    }

    /// Shows a run of the project ([`Show::Run`]).
    pub fn show_run(&mut self, run: &Run) {
        self.show(Show::Run(run));
    }

    /// Has what the end of a job over other airfoils shows again
    /// ([`Self::show_before`]) follow a change of the project, the job
    /// keeping the sheet until then: `run` of the airfoil on screen, else
    /// what is on screen as far as the project still holds it.
    pub(crate) fn show_later(&mut self, run: Option<&Run>) {
        if let Some(run) = run {
            if let Some(sections) = self.projects.file.as_ref().and_then(|f| f.sections_of(run).ok()) {
                self.airfoil = Some(sections);
            }
            (self.fit, self.shown_run, self.failed) = (Some(run.shown_result().into_owned()), Some(run.number), None);
            return;
        }
        if self.projects.current.is_some_and(|key| self.projects.airfoil_arc(key).is_none()) {
            (self.airfoil, self.projects.current) = (None, None);
            (self.fit, self.shown_run, self.failed) = (None, None, None);
        } else if self.shown_run.is_some() && self.shown().is_none() {
            (self.fit, self.shown_run, self.failed) = (None, None, None);
        }
    }

    /// No airfoil on screen: the window as at its start.
    pub fn clear_airfoil(&mut self) {
        self.show(Show::Nothing);
    }

    /// What a job that made nothing to show leaves on the sheet: the run
    /// shown before, where the project still holds it; else the fit shown
    /// before that the project did not keep, drawn again; else the airfoil
    /// on screen without a fit (a failure shown before ended with the job).
    pub(crate) fn show_before(&mut self) {
        if let Some(run) = self.shown().cloned() {
            self.show(Show::Run(&run));
        } else if self.fit.is_some() {
            self.shown_run = None;
            self.draw_airfoil();
            self.show_current_fit();
        } else if let Some(key) = self.projects.current {
            self.show(Show::Airfoil(key));
        } else {
            self.show(Show::Nothing);
        }
    }

    /// Ends a job on run `number` where the project holds it: the run the
    /// job stored, or the finished run the project keeps in its place;
    /// else on what was shown before ([`Self::show_before`]).
    pub(crate) fn show_kept(&mut self, number: Option<u32>) {
        match number.and_then(|n| self.projects.run(n)).cloned() {
            Some(run) => self.show_run(&run),
            None => self.show_before(),
        }
    }

    /// The fits of search `n` the project holds, by number: the order they
    /// ran in, but that a fit of the search run again has the number of the
    /// fit it took the place of.
    pub(crate) fn fits_of_search(&self, n: u32) -> impl Iterator<Item = &Run> {
        self.projects.file.iter().flat_map(move |file| file.fits_of(n))
    }

    /// The history the convergence chart shows with `run` shown: of what
    /// the report's Solver group, which holds the chart, gives. That is the
    /// run's own; where the report is of a search ([`Self::reported_run`]:
    /// its row alone selected and `run` the fit that row stands for, the
    /// group then giving the number, the evaluations and the time of the
    /// search's fits the project holds), the histories of those fits one
    /// after the other.
    pub(crate) fn history_of(&self, run: &Run) -> Vec<Record> {
        let Some((Some(search), _)) = self.reported_run() else {
            return run.history().iter().map(|r| (r.iteration, r.elapsed_seconds, r.error)).collect();
        };
        let mut joined: Vec<Record> = Vec::new();
        let mut seconds = 0.0;
        // Each counted and timed from its own start.
        for fit in self.fits_of_search(search) {
            let at = joined.len();
            joined.extend(fit.history().iter().enumerate().map(|(i, r)| (at + i + 1, seconds + r.elapsed_seconds, r.error)));
            seconds += fit.result.elapsed_seconds;
        }
        joined
    }

    /// The chart follows the selection, as the report does, where no run
    /// is shown anew: with a search's row alone selected and the fit that
    /// row stands for shown, the histories of the search's fits, else the
    /// run shown has its own ([`Self::history_of`]); a running job keeps
    /// its own. [`Self::mark_selection`], which follows every change of the
    /// selection, calls it.
    pub(crate) fn chart_follows_selection(&mut self) {
        if self.fitting() {
            return;
        }
        if let Some(history) = self.shown().map(|run| self.history_of(run)) {
            self.loss.set_data(history);
        }
    }

    /// Puts the airfoil on screen as `cut`, a cut of its points as the
    /// project holds them, for a job that fits it: as the airfoil is
    /// aligned, whatever the run on screen before was. The job holds the
    /// sheet until it ends on a value of its own ([`Self::show`]).
    pub(crate) fn show_to_fit(&mut self, cut: AirfoilData) {
        let placed = match self.chord_while_fitting(self.projects.current) {
            Some(chord) => cut.transformed(&chord),
            None => cut,
        };
        if self.main_plot.data() != placed.outline.coordinates.as_slice() {
            self.main_plot.set_data(&placed.outline.coordinates);
        }
        self.airfoil = Some(placed);
    }

    /// A job starts on an airfoil: the profile's curve and the chart are
    /// empty until a step of it is drawn or a fit finishes. A further fit of
    /// that airfoil leaves what is there until then too.
    pub(crate) fn show_job_starting(&mut self) {
        self.main_plot.clear_items();
        self.loss.reset();
    }

    /// The running job's latest curves and history.
    pub(crate) fn show_preview(&mut self, curves: Vec<spline_airfoil_designer::BSpline>, history: Vec<Record>) {
        self.main_plot.show_live_curves(curves);
        self.loss.set_data(history);
    }

    /// A finished fit of a job over several airfoils: its curves, as the
    /// airfoil is shown, and its history.
    pub(crate) fn show_finished_step(&mut self, curves: Vec<spline_airfoil_designer::BSpline>, history: Vec<Record>) {
        self.main_plot.show_curves(curves, false);
        self.loss.set_data(history);
    }

    /// The airfoil on screen is the one the profile draws (a job over
    /// several airfoils draws the one it fits).
    fn draw_airfoil(&mut self) {
        if let Some(a) = &self.airfoil {
            if self.main_plot.data() != a.outline.coordinates.as_slice() {
                self.main_plot.set_data(&a.outline.coordinates);
            }
        }
    }

    /// Draws the curve on the sheet (or none) on the airfoil.
    pub fn show_current_fit(&mut self) {
        match &self.fit {
            // A cancelled run's curve is the step it ended on: long-dashed.
            Some(fit) => self.main_plot.show_curves(fit.curves(), fit.cancelled),
            None => self.main_plot.clear_items(),
        }
    }
}
