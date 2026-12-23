//! The Mixing view (specification 19.25): the window's second mode beside
//! Fitting. The fits of several airfoils of one [`MixGroup`] (degree and
//! number of sections) are mixed by weights set on a radar chart
//! ([`crate::radar`]) into one exact spline
//! ([`spline_airfoil_designer::mixing::mix`]).
//!
//! What the mix is and its rules are in [`crate::mix`], which draws nothing.
//! This module holds what the view keeps of it, runs the rules and does what
//! follows them in the window ([`App::change_mix`]), and draws the mix
//! column; the sheet is in [`crate::mix_sheet`], the list of the mixes in
//! [`crate::mix_list`].

use std::collections::{BTreeSet, HashMap};

use eframe::egui::{self, Rect, Sense, Ui, Vec2};
use spline_airfoil_designer::analysis::{jump_text, junction_texts};
use spline_airfoil_designer::bspline_varpro::basis::linspace;
use spline_airfoil_designer::bspline_varpro::diagnostics::JunctionMeasure;
use spline_airfoil_designer::formatting::{fixed, number, one_line};
use spline_airfoil_designer::geometry::AirfoilData;
use spline_airfoil_designer::mixing::MixGroup;
use spline_airfoil_designer::models::{junctions_text, Junction};
use spline_airfoil_designer::project::{AirfoilKey, Run};

use crate::app::App;
use crate::explorer::Row;
use crate::grid::Grid;
use crate::i18n;
use crate::mix::{busy_why, group_words, Entry, Mix, Mixed, Shape, Work};
use crate::mix_list::MixRow;
use crate::theme::{size, typeface, Glyph, Palette, SettingsGrid};
use crate::widgets::{self, Tip};

/// The window's mode: fitting splines to airfoils, or mixing their fits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Fitting,
    Mixing,
}

impl Mode {
    pub const ALL: [Mode; 2] = [Mode::Fitting, Mode::Mixing];

    /// As kept in the settings file (`panels/mode`).
    pub fn value(self) -> &'static str {
        match self {
            Mode::Fitting => "fitting",
            Mode::Mixing => "mixing",
        }
    }

    pub fn from_value(value: &str) -> Mode {
        if value == "mixing" {
            Mode::Mixing
        } else {
            Mode::Fitting
        }
    }

    /// The tab's name in the column's head.
    pub fn tab(self) -> &'static str {
        i18n::s(match self {
            Mode::Fitting => "mixing-mode-fitting",
            Mode::Mixing => "mixing-mode-mixing",
        })
    }

    /// View > Fitting, View > Mixing, with the access key marked.
    pub fn menu_item(self) -> &'static str {
        i18n::s(match self {
            Mode::Fitting => "mixing-menu-fitting",
            Mode::Mixing => "mixing-menu-mixing",
        })
    }
}

/// What the Mixing view shows of the mix ([`Mix`]) and keeps between its
/// frames: the table of the mixes, the plots, the chart and the lists.
pub struct MixView {
    /// The list of the mixes ([`crate::mix_list`]): its table and the
    /// selected rows.
    pub grid: Grid<MixRow>,
    pub selected: BTreeSet<MixRow>,
    /// The mix the sheet showed as the list was asked for last: another one
    /// is selected there and scrolls into view.
    pub(crate) row_shown: Option<MixRow>,
    /// The list as made last, and the cells of its rows.
    pub(crate) list: Option<std::rc::Rc<crate::mix_list::MixList>>,
    pub(crate) cells: crate::mix_list::MixCells,
    /// The chosen airfoil whose row, spoke or source line is under the
    /// pointer (as last drawn): its row has the hover fill, its spoke and
    /// its source on the plot show in ink.
    pub hovered: Option<AirfoilKey>,
    /// The chosen airfoil under the pointer this frame, as the column, the
    /// sheet and the table find it ([`Self::hovered`] next frame).
    pub(crate) hover_now: Option<AirfoilKey>,
    /// The spoke the chart drew lit on the last frame (the tests read it).
    pub lit_spoke: Option<usize>,
    /// The column's Add airfoil button of this frame, for the list it opens.
    pub(crate) add_button: Option<egui::Response>,
    /// The Add airfoil list was opened by the invitation's button, not
    /// the column's: it stays under the one that opened it.
    pub(crate) add_from_invitation: bool,
    /// Where the button that showed the Add airfoil list last was: the
    /// list stays there while open when neither button is on screen.
    pub(crate) add_anchor: Option<Rect>,
    /// The profile of the mix: the Fitting view's profile, its own view,
    /// the mix as its curve and the fits mixed as its compared lines.
    pub plot: crate::plots::MainPlot,
    /// What the plot shows: the mix's key, the sources' as drawn (with
    /// the density they were sampled at and their names), and the
    /// sources' key the view was fitted to.
    plotted: (u64, u64, u64),
    /// The trace under it, with a view of its own (what it shows and how
    /// tall is Fitting's too), and the probe the two share.
    pub trace: crate::trace::Trace,
    pub probe: crate::trace::Probe,
    /// The height the chart may take in the mix column: what the column
    /// leaves beside its other groups (as of the last frame, to half a
    /// point), so it does not scroll while the chart can be smaller.
    chart_room: Option<f32>,
    /// The height the mix column's rows left of its view; below 0 where
    /// they scroll.
    #[cfg(test)]
    pub spare: f32,
    /// Where the chart was laid out and what it drew there, the last
    /// frame (the tests read it).
    pub chart_rects: Option<(Rect, Rect)>,
    pub(crate) smooth: Option<Smooth>,
    /// The rows of the Add airfoil list for a search: the project's stamp,
    /// the search and the group they were found for, and the airfoils'
    /// places in the project.
    pub(crate) found: Option<(u64, String, Option<MixGroup>, Vec<usize>)>,
    /// The mix was let go with its project ([`App::forget_mix`]): what was
    /// typed into a number field and not taken, a weight field's or any
    /// other's, goes too, before the next frame draws a field
    /// ([`widgets::forget_edits`]).
    pub(crate) forget_typed: bool,
}

impl MixView {
    /// The list of the mixes with its table as `grid` has it.
    pub fn new(grid: Grid<MixRow>) -> Self {
        MixView {
            grid,
            selected: BTreeSet::new(),
            row_shown: None,
            list: None,
            cells: Default::default(),
            hovered: None,
            hover_now: None,
            lit_spoke: None,
            add_button: None,
            add_from_invitation: false,
            add_anchor: None,
            plot: crate::plots::MainPlot::of_sources("mix_plot"),
            plotted: (0, 0, 0),
            trace: Default::default(),
            probe: Default::default(),
            chart_room: None,
            #[cfg(test)]
            spare: 0.0,
            chart_rects: None,
            smooth: None,
            found: None,
            forget_typed: false,
        }
    }
}

/// The fits [`App::smooth_fits`] found last, by airfoil, and what for: the
/// project's stamp, the entry the mix is of, the group and the airfoils
/// whose fits are not smooth.
pub(crate) struct Smooth {
    pub of: (u64, Option<Entry>, Option<MixGroup>, Vec<AirfoilKey>),
    pub fits: Vec<(AirfoilKey, u32)>,
}

/// The points a section of the mix is sampled at for its outline: its
/// chord line, the probe's places and the trace's.
const OUTLINE_SAMPLES: usize = 200;

/// A leading-edge radius in chords, in `format`; 0 is a sharp one.
pub(crate) fn radius_text(radius: f64, format: &str) -> String {
    if radius == 0.0 {
        i18n::t("mixing-radius-sharp")
    } else {
        number(radius, format)
    }
}

/// A largest thickness or camber `value` at `x`, both in chords, in percent:
/// "12.0% at 30.0% chord", the value with `decimals` decimals. A camber of 0, a symmetric
/// airfoil's, is nowhere on the chord: "0.0%".
pub(crate) fn share_at_chord(value: f64, x: f64, decimals: usize) -> String {
    let share = fixed(100.0 * value, decimals).into();
    if value == 0.0 {
        return i18n::tf("dialogs-percent", &[("percent", share)]);
    }
    i18n::tf("plots-at-chord", &[("value", share), ("x", fixed(100.0 * x, 1).into())])
}

/// What a mix is made of, each airfoil with its weight as it is typed, to
/// three decimals: "naca2412 0.600", "naca0012 0.400". In the title's
/// tooltip, the list and the report.
pub(crate) fn made_of<'a>(parts: impl IntoIterator<Item = (&'a str, f64)>) -> Vec<String> {
    parts.into_iter().map(|(name, weight)| i18n::tf("mixing-composition-part", &[("name", name.into()), ("weight", number(weight, ".3f").into())])).collect()
}

impl App {
    /// Switches the window's mode; kept between sessions.
    pub fn set_mode(&mut self, mode: Mode) {
        if self.mode == mode {
            return;
        }
        self.settle_mix();
        self.explorer.grid.close_popup();
        self.mix_view.grid.close_popup();
        // The log's rows follow the filter of a drop-down this click left.
        if self.explorer.grid.closed_by_press.take().is_some() {
            self.filters_changed();
        }
        self.mode = mode;
        self.store.set_string("panels/mode", mode.value());
        if mode == Mode::Mixing {
            self.refresh_mix();
        }
    }

    /// Runs `change` of the mix ([`crate::mix`]) and then all that follows
    /// what it did to the project: the airfoil, the run and the rows on
    /// screen of the mixes that went ([`Self::rows_taken_out`]); of those
    /// put there, the log following the last of them, as a fit added
    /// ([`App::add_run`]), and the last of the airfoil on screen shown again
    /// (its outline may be new), and what they lack of their measures taken;
    /// the comparison drawn again; and the status line.
    pub(crate) fn change_mix<R>(&mut self, change: impl FnOnce(&mut Mix, &mut Work) -> R) -> R {
        let fitted = self.fitted_now().to_vec();
        let mut work = Work::new(&mut self.projects, fitted);
        let r = change(&mut self.mix, &mut work);
        let Work { places, said, .. } = work;
        let (put, out): (Vec<_>, Vec<_>) = places.into_iter().partition(|&(_, number)| self.projects.run(number).is_some());
        if !out.is_empty() {
            self.rows_taken_out();
        }
        if !put.is_empty() {
            put.iter().for_each(|&(_, number)| self.explorer.follow.added(number));
            let shown = put.iter().rev().find(|&&(key, _)| self.projects.of_current(key));
            if let Some(run) = shown.and_then(|&(_, number)| self.projects.run(number)).cloned() {
                if !self.fitting() {
                    self.show_run(&run);
                } else if !self.being_fitted(run.airfoil) {
                    // (A running fit keeps the screen.)
                    self.show_later(Some(&run));
                }
            }
            // One taken back may lack measures that the runs of the project
            // got while it was out of it.
            if put.iter().filter_map(|&(_, number)| self.projects.run(number)).any(|run| Shape::of_run(run).is_none()) {
                self.start_measuring();
            }
            self.runs_redrawn();
        }
        for words in said {
            match words {
                Ok(words) => self.set_status(words),
                Err(why) => self.fail(why),
            }
        }
        r
    }

    /// Brings the mix up to date with the project ([`Mix::refresh`]).
    pub fn refresh_mix(&mut self) {
        self.mix.refresh(&self.projects);
    }

    /// [`Mix::groups`].
    pub fn mix_groups(&self) -> Vec<(MixGroup, usize)> {
        self.mix.groups(&self.projects)
    }

    /// [`Mix::group_mixed`].
    pub fn mix_group(&self) -> Option<MixGroup> {
        self.mix.group_mixed(&self.projects)
    }

    /// [`Mix::fits_of`].
    pub fn mix_fits_of(&self, airfoil: AirfoilKey) -> Vec<u32> {
        self.mix.fits_of(&self.projects, airfoil)
    }

    /// [`Mix::active`].
    pub fn mix_active(&self) -> Vec<(usize, u32)> {
        self.mix.active(&self.projects)
    }

    /// [`Mix::weights`].
    pub fn mix_weights(&self) -> Vec<(usize, u32, f64, bool)> {
        self.mix.weights(&self.projects)
    }

    /// [`Mix::unfitted`].
    pub fn mix_unfitted(&self) -> Vec<usize> {
        self.mix.unfitted(&self.projects)
    }

    /// [`Mix::mixed`].
    pub fn current_mix(&mut self) -> Option<Result<&Mixed, &str>> {
        self.mix.mixed(&self.projects)
    }

    /// [`Mix::blended_name`].
    pub fn blended_mix_name(&self) -> String {
        self.mix.blended_name(&self.projects)
    }

    /// [`Mix::full_name`].
    pub fn mix_name(&self) -> String {
        self.mix.full_name(&self.projects)
    }

    /// [`Mix::add_refusal`].
    pub fn mix_add_refusal(&self, airfoil: AirfoilKey) -> Option<String> {
        self.mix.add_refusal(&self.projects, airfoil)
    }

    /// [`Mix::settle`].
    pub fn settle_mix(&mut self) {
        self.change_mix(Mix::settle);
    }

    /// [`Mix::take_name`].
    pub fn take_name(&mut self) {
        self.change_mix(Mix::take_name);
    }

    /// [`Mix::update`].
    pub fn update_mix(&mut self) {
        self.change_mix(Mix::update);
    }

    /// [`Mix::duplicate`].
    pub fn duplicate_mix(&mut self, number: u32) {
        self.change_mix(|mix, work| mix.duplicate(work, number));
    }

    /// [`Mix::begin`].
    pub fn new_mix(&mut self) {
        self.change_mix(Mix::begin);
    }

    /// Edit > Undo in Mixing ([`Mix::take_step`]).
    pub fn mix_undo(&mut self) {
        self.change_mix(|mix, work| mix.take_step(work, true));
    }

    /// Edit > Redo in Mixing.
    pub fn mix_redo(&mut self) {
        self.change_mix(|mix, work| mix.take_step(work, false));
    }

    /// [`Mix::choose`].
    pub fn choose_airfoil(&mut self, airfoil: AirfoilKey) -> bool {
        self.change_mix(|mix, work| mix.choose(work, airfoil))
    }

    /// [`Mix::remove`].
    pub fn remove_chosen(&mut self, i: usize) {
        self.change_mix(|mix, work| mix.remove(work, i));
    }

    /// [`Mix::equal_weights`].
    pub fn equal_mix_weights(&mut self) -> bool {
        self.change_mix(Mix::equal_weights)
    }

    /// [`Mix::set_weight`].
    pub fn set_mix_weight(&mut self, i: usize, value: f64) -> bool {
        self.change_mix(|mix, work| mix.set_weight(work, i, value))
    }

    /// [`Mix::set_locked`].
    pub fn set_mix_locked(&mut self, i: usize, on: bool) -> bool {
        self.change_mix(|mix, work| mix.set_locked(work, i, on))
    }

    /// [`Mix::set_runs`].
    pub fn set_mix_runs(&mut self, fits: &[(usize, u32)]) {
        self.change_mix(|mix, work| mix.set_runs(work, fits));
    }

    /// [`Mix::set_group`].
    pub fn set_mix_group(&mut self, group: MixGroup) {
        self.change_mix(|mix, work| mix.set_group(work, group));
    }

    /// Puts the current mix on its profile: the mix as its curve, the
    /// chord line from its outline, the fits mixed as its compared lines
    /// (each named by its airfoil); only what changed is drawn anew, and
    /// other fits mixed refit the view. The display choices are the
    /// Fitting profile's.
    pub(crate) fn plot_mix(&mut self) {
        self.mix_view.plot.take_display(&self.main_plot);
        self.current_mix();
        let active = self.mix_active();
        let names: Vec<String> = active.iter().map(|&(i, _)| self.mix.chosen[i].name.clone()).collect();
        let tips: Vec<String> = active
            .iter()
            .zip(&names)
            .map(|(&(_, n), name)| {
                let fit = self.fit_text(n).unwrap_or_default();
                i18n::tf("mixing-source-tip", &[("name", name.as_str().into()), ("fit", fit.into())])
            })
            .collect();
        let MixView { plot, plotted, .. } = &mut self.mix_view;
        let Some(m) = self.mix.last_mixed() else {
            if *plotted != (0, 0, 0) {
                *plotted = (0, 0, 0);
                plot.show_outline(vec![], &[]);
                plot.compared = Default::default();
            }
            return;
        };
        let density = plot.curve_density;
        let sources = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (m.sources_key, density, &tips).hash(&mut h);
            h.finish()
        };
        let at = linspace(0.0, 1.0, OUTLINE_SAMPLES);
        if plotted.0 != m.key {
            plot.show_outline(m.curves.clone(), &at);
        }
        if plotted.1 != sources {
            let compared: Vec<crate::plots::ComparedRun> = m
                .sources
                .iter()
                .zip(names.iter().zip(&tips))
                .map(|(s, (name, tip))| crate::plots::ComparedRun::source(name.clone(), tip.clone(), s.clone(), &at, density))
                .collect();
            // Other fits mixed: the view fits them (the mix lies among
            // them), unless the user zoomed or panned.
            if plotted.2 != m.sources_key {
                let extent: Vec<_> = compared.iter().flat_map(|c| c.sampled.iter().flatten().copied()).collect();
                plot.fit_view_to(&extent);
            }
            plot.compared = std::rc::Rc::new(compared);
        }
        *plotted = (m.key, sources, m.sources_key);
    }

    /// Each junction's chip of the mix on the plot: its continuity; where
    /// it is and what it measures as its tooltip.
    pub(crate) fn mix_junctions(&self) -> Vec<crate::plots::JunctionChip> {
        let Some(m) = self.mix.last_mixed() else { return vec![] };
        let joints = &m.facts.joints;
        let chip = |(k, (label, j)): (usize, &(Junction, JunctionMeasure))| {
            let at = crate::report::place_of_junction(self.mix_view.plot.data(), joints.len() + 1, k, (k + 1) * (OUTLINE_SAMPLES - 1));
            let measured = junction_texts(j.gap, j.tangent_angle.to_degrees(), j.curvature_jump, j.curvature_slope_jump);
            crate::plots::JunctionChip::new(&at, &label.to_string(), m.corners.get(k) == Some(&true), Some(&measured), true, None)
        };
        joints.iter().enumerate().map(chip).collect()
    }

    /// What the mix is made of, the airfoils mixed with their weights:
    /// "naca2412 0.600", "naca0012 0.400".
    pub fn mix_composition(&self) -> Vec<String> {
        made_of(self.mix_weights().iter().map(|&(i, _, weight, _)| (self.mix.chosen[i].name.as_str(), weight)))
    }

    /// Why the mix cannot be exported: a fit running, no project, fewer
    /// than two airfoils with a fit of the group, a mix that failed, or an
    /// entry the mix is another than (the exports write the run, which
    /// Update mix makes the mix again).
    pub fn mix_why_not(&mut self) -> Option<String> {
        if self.fitting() {
            return Some(crate::app::busy().to_string());
        }
        if let Some(why) = self.mix.why_none(&self.projects) {
            return Some(why);
        }
        // (An export takes a name typed first.)
        let entry = self.mix.entry?;
        (!self.mix.holds_shown(&self.projects, entry)).then(|| i18n::tf("mixing-export-update", &[("run", entry.run.into())]))
    }

    /// "In the project as run 7, naca2412".
    fn in_project_words(&self, number: u32) -> String {
        let name = self.projects.run(number).map(|r| self.projects.airfoil_name(r.airfoil).to_string()).unwrap_or_default();
        i18n::tf("mixing-in-project", &[("run", number.into()), ("name", name.into())])
    }

    /// Why Show in project is not available: a fit that runs has Fitting's
    /// sheet.
    pub(crate) fn show_in_project_why_not(&self) -> Option<&'static str> {
        self.fitting().then(crate::app::busy)
    }

    /// Show in project: run `number`, the mix as the project holds it, in
    /// Fitting, its row selected and in view in the log, which is shown
    /// where it was hidden; filters that hide the row are cleared.
    pub fn show_in_project(&mut self, number: u32) {
        if let Some(why) = self.show_in_project_why_not() {
            return self.set_status(why);
        }
        let row = crate::explorer::Row::Run(number);
        self.set_mode(Mode::Fitting);
        self.set_explorer_visible(true);
        self.open_to(row);
        if !self.table().order.contains(&row) {
            self.clear_filters();
        }
        self.select_run(row);
        self.explorer.grid.reveal = true;
    }

    /// The run Runs > Adjust mix opens, an item of Fitting: the selected
    /// row's (one row selected) where it is a mix, else the shown run where
    /// it is one.
    pub fn mix_run_target(&self) -> Option<u32> {
        let mut selected = self.projects.selected.iter();
        let row = match (selected.next(), selected.next()) {
            (Some(&row), None) => Some(row),
            _ => None,
        };
        let of_row = row.and_then(|r| self.run_of_row(r)).filter(|r| r.is_mix() && r.search.is_none());
        of_row.or_else(|| self.shown().filter(|r| r.is_mix())).map(|r| r.number)
    }

    /// The project's stored mixes, newest first: the run of each and its
    /// airfoil's name.
    pub fn stored_mixes(&self) -> Vec<(u32, String)> {
        self.projects.runs().iter().rev().filter(|r| r.is_mix()).map(|r| (r.number, self.projects.airfoil_name(r.airfoil).to_string())).collect()
    }

    /// Why Adjust mix is not available: no mix run selected or shown.
    pub fn adjust_why_not(&self) -> Option<String> {
        self.mix_run_target().is_none().then(|| i18n::t("mixing-adjust-why"))
    }

    /// Adjust mix: opens stored mix `number` in Mixing, to be changed in
    /// place ([`Mix::open`]).
    pub fn adjust_mix(&mut self, number: u32) {
        if !self.projects.run(number).is_some_and(Run::is_mix) {
            return self.set_status(i18n::tf("mixing-not-a-mix", &[("run", number.into())]));
        }
        self.change_mix(|mix, work| mix.open(work, number));
        self.set_mode(Mode::Mixing);
        let name = self.mix.entry.map(|e| self.projects.airfoil_name(e.airfoil).to_string()).unwrap_or_default();
        self.set_status(i18n::tf("mixing-status-adjusting", &[("name", name.into()), ("run", number.into())]));
    }

    /// Why stored mix `number` can neither be deleted nor updated now.
    pub(crate) fn delete_mix_why_not(&self, number: u32) -> Option<String> {
        busy_why(&self.projects, self.fitted_now(), number)
    }

    /// Delete mix: [`Self::delete_mixes`] of the one mix `number`.
    #[cfg(test)]
    pub fn delete_mix(&mut self, number: u32) {
        self.delete_mixes(&[number], false);
    }

    /// Takes the stored mixes `numbers` out of the project ([`Mix::delete`]);
    /// with `draft` the draft on the sheet is let go too. Where the one on
    /// the sheet goes, the one under it in the list is opened (of the last,
    /// the one over it: [`App::mix_after`]), or an empty draft. Not asked
    /// about: Undo takes it back.
    pub(crate) fn delete_mixes(&mut self, numbers: &[u32], draft: bool) {
        if let Some(why) = numbers.iter().find_map(|&n| self.delete_mix_why_not(n)) {
            return self.fail(why);
        }
        let open = match self.mix.entry {
            Some(e) => numbers.contains(&e.run),
            None => draft,
        };
        let next = if open { self.mix_after(numbers) } else { None };
        match next {
            Some(number) if numbers.is_empty() => self.adjust_mix(number),
            None if numbers.is_empty() && draft => self.new_mix(),
            _ if numbers.is_empty() => {}
            next => self.change_mix(|mix, work| mix.delete(work, numbers, open, next)),
        }
    }

    /// Why Mix selected airfoils, an item of Fitting, is not available:
    /// nothing selected, or none of the selected airfoils has a fit.
    pub fn mix_selected_why_not(&mut self) -> Option<String> {
        if self.projects.selected.is_empty() {
            return Some(i18n::t("mixing-select-first"));
        }
        self.refresh_mix();
        let fitted = self.selected_airfoils().into_iter().any(|key| self.mix.is_fitted(&self.projects, key));
        (!fitted).then(|| i18n::t("mixing-selected-no-fits"))
    }

    /// Mix selected airfoils: a new mix of the selected rows' airfoils, in
    /// Mixing, in the log's order ([`Mix::begin_with`]): of an airfoil with
    /// selected runs (a search's: the fit it ended on) only those count.
    pub fn mix_selected_airfoils(&mut self) {
        if let Some(why) = self.mix_selected_why_not() {
            return self.set_status(why);
        }
        let selected = self.selected_airfoils();
        let mut runs: HashMap<AirfoilKey, Vec<u32>> = HashMap::new();
        for r in self.projects.selected.iter().filter(|r| !matches!(r, Row::Airfoil(_))).filter_map(|&r| self.run_of_row(r)) {
            runs.entry(r.airfoil).or_default().push(r.number);
        }
        let in_order = self.airfoils_in_log_order().into_iter().filter(|k| selected.contains(k));
        let airfoils: Vec<(AirfoilKey, Vec<u32>)> = in_order.map(|k| (k, runs.remove(&k).unwrap_or_default())).collect();
        self.change_mix(|mix, work| mix.begin_with(work, &airfoils));
        self.set_mode(Mode::Mixing);
        self.set_status(i18n::tf("mixing-status-mixing", &[("count", i18n::count(airfoils.len()))]));
    }

    /// Why New mix is not available: a draft is a new mix already.
    pub(crate) fn new_mix_why_not(&self) -> Option<&'static str> {
        self.mix.entry.is_none().then(|| i18n::s("mixing-new-why"))
    }

    /// The mix as the File menu's exports write it in Mixing
    /// ([`Mix::export`]), a name typed taken first. Why not, where there is
    /// no mix to write or the entry is another.
    pub(crate) fn mix_export(&mut self) -> Result<(Run, AirfoilData), String> {
        self.settle_mix();
        match self.mix_why_not() {
            Some(why) => Err(why),
            None => self.mix.export(&self.projects),
        }
    }

    /// Another project opened, or a new one: the mix was of the project
    /// before, and is let go ([`Mix::forget`]), with what the view shows of
    /// it. A project opened again has airfoils and runs of the same keys and
    /// numbers, so a mix left here would be taken for one of its own.
    pub(crate) fn forget_mix(&mut self) {
        self.mix.forget();
        let v = &mut self.mix_view;
        (v.list, v.cells, v.row_shown) = (None, Default::default(), None);
        v.probe = Default::default();
        v.grid.close_popup();
        v.forget_typed = true;
    }

    /// The tabs that switch the mode, in `rect` (from the left of the
    /// column's top row): Fitting and Mixing.
    pub(crate) fn mode_tabs(&mut self, ui: &mut Ui, rect: Rect) {
        let p = self.palette.clone();
        let names: Vec<&str> = Mode::ALL.iter().map(|m| m.tab()).collect();
        let mut current = Mode::ALL.iter().position(|m| *m == self.mode).unwrap_or(0);
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt("mode_tabs").max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
        if widgets::caption_tabs(&mut child, &p, &mut current, &names) {
            self.set_mode(Mode::ALL[current]);
        }
    }

    /// The mix column: its state line, the group mixed and what is measured
    /// of the mix (they scroll), and under them where the project holds the
    /// mix.
    pub fn mix_column(&mut self, ui: &mut Ui) {
        let line = self.mix_state_line();
        let shown = self.left_column(ui, &line, |_, _, _| None::<()>, Self::mix_area, |app, ui| {
            let p = app.palette.clone();
            app.mix_spline_group(ui);
            widgets::rule(ui, &p);
            let weights = app.mix_weights_group(ui);
            widgets::rule(ui, &p);
            app.mix_airfoils_group(ui);
            widgets::rule(ui, &p);
            app.mix_facts_group(ui);
            weights
        });
        let (chart, equal) = shown.body;
        // Equal weights clicked: now that the weight fields have taken
        // what was typed into them, so none writes it back over the
        // equal weights (the frame drawn next, at once, shows them).
        if equal {
            self.equal_mix_weights();
        }
        // A button of the area below, drawn before the fields, alike:
        // the mix stored or shown has the weight typed; while a field
        // cannot read what was typed, the button does nothing.
        match shown.area.filter(|_| !self.holds_unreadable_weight(ui.ctx())) {
            Some(AreaAction::Store) => self.update_mix(),
            Some(AreaAction::Show(run)) => self.show_in_project(run),
            None => {}
        }
        if equal || shown.area.is_some() {
            ui.ctx().request_repaint();
        }
        #[cfg(test)]
        {
            self.mix_view.spare = shown.spare;
        }
        // The chart takes what the other groups leave of the column's
        // height, so the column scrolls only where that is less than the
        // chart's least.
        let room = shown.spare + chart;
        if self.mix_view.chart_room.is_none_or(|r| (r - room).abs() > 0.5) {
            self.mix_view.chart_room = Some(room);
            ui.ctx().request_discard("the mix chart's room changed");
        }
    }

    /// The state line: "3 airfoils, degree 3, 2 sections".
    pub fn mix_state_line(&self) -> String {
        let Some(group) = self.mix_group() else { return i18n::t("mixing-state-no-fits") };
        let n = self.mix_active().len();
        if self.mix.chosen.is_empty() {
            return i18n::t("mixing-state-empty");
        }
        group_words("mixing-state", group, &[("airfoils", i18n::count(n))])
    }

    /// A group's head in the mix column: its name in Base Bold.
    pub(crate) fn mix_group_head(ui: &mut Ui, p: &Palette, name: &str) -> crate::theme::GridRow {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::BAR_HEIGHT), Sense::hover());
        let row = SettingsGrid::of(ui.ctx()).row(rect.shrink2(Vec2::new(size::INSET, 0.0)));
        ui.painter().text(row.label.left_center(), egui::Align2::LEFT_CENTER, name, crate::fonts::bold_id(typeface::BASE), p.ink);
        row
    }

    /// A row of the mix column with `label`, in the disabled grey unless
    /// `enabled` ([`crate::column::settings_row`]).
    fn mix_row(ui: &mut Ui, p: &Palette, label: &str, enabled: bool, tip: &str) -> crate::theme::GridRow {
        crate::column::settings_row(ui, p, &SettingsGrid::of(ui.ctx()), size::INSET, label, enabled, tip, size::CONTROL_HEIGHT)
    }

    /// The first group: the group of fits mixed ("Degree 3, 2 sections",
    /// in the list with "14 airfoils") and the mix's name, blended from
    /// its airfoils' names by weight (the field's hint) until one is typed.
    fn mix_spline_group(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        ui.add_space(size::INSET);
        let groups = self.mix_groups();
        let enabled = !groups.is_empty();
        let row = Self::mix_row(ui, &p, i18n::s("mixing-group-name"), enabled, "");
        let items: Vec<String> = groups.iter().map(|&(g, _)| group_words("mixing-group", g, &[])).collect();
        let counts: Vec<String> = groups.iter().map(|&(_, n)| i18n::tf("mixing-group-airfoils", &[("airfoils", i18n::count(n))])).collect();
        let notes: Vec<&str> = counts.iter().map(String::as_str).collect();
        let current = self.mix_group();
        let mut selected = groups.iter().position(|(g, _)| Some(*g) == current).unwrap_or(0);
        let none = [i18n::s("mixing-group-none")];
        let refs: Vec<&str> = if items.is_empty() { none.to_vec() } else { items.iter().map(String::as_str).collect() };
        let changed = crate::sidebar::place(ui, row.control, "mix_group", |ui| {
            ui.add_enabled_ui(enabled, |ui| {
                widgets::noted_combo(ui, &p, "mix_group", i18n::s("mixing-group-name"), &mut selected, &refs, &notes, row.control.width(), i18n::s("mixing-group-tip"))
            })
            .inner
        });
        if changed {
            if let Some(&(g, _)) = groups.get(selected) {
                self.set_mix_group(g);
            }
        }
        ui.add_space(size::CONTROL_GAP);
        // The name: a step of the mix's history once the field lets go of
        // the keys.
        let tip = i18n::t("mixing-name-tip");
        let row = Self::mix_row(ui, &p, i18n::s("mixing-label-name"), true, &tip);
        let hint = self.blended_mix_name();
        let mut name = self.mix.name.clone();
        let field = crate::sidebar::place(ui, row.control, "mix_name", |ui| {
            widgets::named_by(ui, i18n::s("mixing-label-name"), |ui| widgets::text_field(ui, &p, "mix_name", &mut name, row.control.width(), &hint))
        });
        let typing = field.has_focus();
        // Undo in the field takes back what is typed from here on; the names
        // before are steps of the mix's history, and of other mixes'.
        widgets::undo_from_here(ui, &field);
        field.on_hover_text(&tip);
        if name != self.mix.name {
            self.mix.name = one_line(&name);
        }
        if !typing {
            self.take_name();
        }
        ui.add_space(size::INSET);
    }

    /// The Weights group: its head with Equal weights at the top right,
    /// then the radar chart across the column, as tall as its disc and
    /// labels need at that width, or as the column has room for; where that
    /// is less than its least the column scrolls, and the chart gives up
    /// nothing. The chart's height, and whether Equal weights was clicked
    /// ([`Self::mix_column`] makes them equal once the rows are drawn).
    fn mix_weights_group(&mut self, ui: &mut Ui) -> (f32, bool) {
        let p = self.palette.clone();
        let head = Self::mix_group_head(ui, &p, i18n::s("mixing-label-weights"));
        let why = self.mix.equal_why_not(&self.projects);
        let tip = why.clone().unwrap_or_else(|| i18n::t("mixing-equal-tip"));
        let equal = crate::sidebar::place(ui, head.slot, "mix_equal", |ui| widgets::named_icon_button(ui, &p, Glyph::Equal, why.is_none(), i18n::s("mixing-equal"), &tip)).clicked();
        // The top spoke's name is the chart's, not a caption of the head.
        ui.add_space(size::LABEL_GAP);
        let width = head.slot.right() - head.label.left();
        let n = self.mix_weights().len();
        let height = if n < 2 {
            3.0 * size::CONTROL_HEIGHT
        } else {
            let full = crate::radar::RadarChart::height_for(ui, width, n);
            // A point less than the room, which is known to half a point:
            // the content is never a fraction taller than its view.
            let room = (self.mix_view.chart_room.unwrap_or(f32::INFINITY) - 1.0).floor();
            if room < crate::radar::RadarChart::least_height(n) { full } else { full.min(room) }
        };
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
        let chart = Rect::from_x_y_ranges(head.label.left()..=head.slot.right(), rect.y_range());
        self.mix_chart(ui, chart);
        ui.add_space(size::INSET);
        (height, equal)
    }

    /// The Mix group: what is measured of the mix; else why the fits do not
    /// mix, or that two airfoils are needed. Of an empty mix nothing: the
    /// sheet's invitation asks for airfoils.
    fn mix_facts_group(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let head = Self::mix_group_head(ui, &p, i18n::s("mixing-label-mix"));
        let facts = match self.current_mix() {
            Some(Ok(mix)) if mix.runs.len() >= 2 => Some(mix.facts.clone()),
            _ => None,
        };
        let Some(facts) = facts else {
            if self.mix.is_empty() {
                return;
            }
            let note = self.mix.why_failed(&self.projects).unwrap_or_else(|| i18n::t("mixing-facts-none"));
            let galley = crate::sidebar::wrapped(ui, &note, head.control.right() - head.label.left(), size::PLAN_LINES, p.pencil);
            let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), galley.size().y), Sense::hover());
            ui.painter().galley(egui::pos2(head.label.left(), rect.top()), galley, p.pencil);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &note));
            ui.add_space(size::INSET);
            return;
        };
        // Each a label, its value, and what the label says on hover.
        let mut rows: Vec<(String, String, &str)> = Vec::new();
        if let Some(m) = facts.shape.maxima {
            rows.push((i18n::t("plots-fact-max-thickness"), share_at_chord(m.max_thickness, m.max_thickness_x, 1), ""));
            rows.push((i18n::t("plots-fact-max-camber"), share_at_chord(m.max_camber, m.max_camber_x, 1), ""));
        }
        if let Some(r) = facts.shape.radius {
            rows.push((i18n::t("plots-fact-leading-edge-radius"), radius_text(r, ".6g"), ""));
        }
        if !facts.continuity.is_empty() {
            rows.push((i18n::t("core-column-per-junction"), junctions_text(&facts.continuity, ", "), i18n::s("core-column-per-junction-tip")));
        }
        if let Some(a) = facts.tangent_angle {
            rows.push((i18n::t("mixing-fact-tangent-angle"), jump_text(a, ".2e") + "°", ""));
        }
        if let Some(j) = facts.curvature_jump {
            rows.push((i18n::t("mixing-fact-curvature-jump"), jump_text(j, ".2e"), ""));
        }
        let base = egui::FontId::proportional(typeface::BASE);
        for (label, value, tip) in rows {
            let (rect, mut response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::ROW_HEIGHT), Sense::hover());
            let left = head.label.left();
            let right = head.control.right();
            let value_width = crate::fonts::layout_width(ui, &value, &base);
            if widgets::line_in(ui.painter(), rect.with_min_x(left).left_center(), right - left - value_width - size::LABEL_GAP, &label, base.clone(), p.pencil).elided {
                response = response.on_hover_text(&label);
            }
            if !tip.is_empty() {
                response = response.on_hover_text(tip);
            }
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &label));
            // The value: a label of the toolkit's, so it can be selected
            // and copied, at the right of the control column.
            let room = Rect::from_x_y_ranges(left..=right, rect.y_range());
            let mut cell = ui.new_child(egui::UiBuilder::new().id_salt(("mix_fact", &label)).max_rect(room).layout(egui::Layout::right_to_left(egui::Align::Center)));
            cell.add(egui::Label::new(egui::RichText::new(&value).font(base.clone()).color(p.ink)).selectable(true).extend());
        }
        ui.add_space(size::INSET);
    }

    /// The column's bottom area: where the project holds the mix, after a
    /// check, and Show in project; of a draft with an airfoil, what it lacks
    /// to be a mix; of an entry whose fits do not mix, why.
    /// Where the mix is another than its entry by what changed in the
    /// project (a source fitted again, or gone) or by another group looked
    /// at, or has none, a button stores it as it is now. What a button
    /// clicked asks for.
    fn mix_area(&mut self, ui: &mut Ui) -> Option<AreaAction> {
        let p = self.palette.clone();
        ui.spacing_mut().item_spacing.y = 0.0;
        let reach = ui.available_width() - size::CONTROL_GAP - size::CONTROL_HEIGHT;
        let why = self.mix.why_none(&self.projects);
        let entry = self.mix.entry;
        let held = self.mix.entry_shown(&self.projects);
        if let Some(e) = held {
            let words = self.in_project_words(e.run);
            let indent = size::CHECK_BOX + size::CONTROL_GAP;
            let galley = crate::sidebar::wrapped(ui, &words, reach - indent, size::PLAN_LINES, p.ink);
            let line = galley.rows.first().map_or(typeface::MICRO_LINE, |r| r.height());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
                let (mark, _) = ui.allocate_exact_size(Vec2::new(size::CHECK_BOX, line), Sense::hover());
                Glyph::Check.paint(ui.painter(), mark.center(), size::CHECK_BOX, p.ink);
                ui.add(egui::Label::new(galley).selectable(false));
            });
        } else if !self.mix.is_empty() {
            let words = match (entry, &why) {
                (Some(e), Some(_)) => self.mix.why_failed(&self.projects).unwrap_or_else(|| i18n::tf("mixing-plan-kept", &[("run", e.run.into())])),
                (Some(e), None) => i18n::tf("mixing-plan-update", &[("run", e.run.into())]),
                (None, Some(why)) => why.clone(),
                (None, None) => i18n::t("mixing-plan"),
            };
            let galley = crate::sidebar::wrapped(ui, &words, reach, size::PLAN_LINES, p.pencil);
            ui.add(egui::Label::new(galley).selectable(false));
        }
        ui.add_space(size::CELL_PADDING);
        let mut asked = None;
        if held.is_none() && why.is_none() {
            let (label, tip) = match entry {
                Some(e) => (i18n::s("mixing-update"), i18n::tf("mixing-update-tip", &[("run", e.run.into())])),
                None => (i18n::s("mixing-add-to-project"), i18n::t("mixing-add-to-project-tip")),
            };
            if widgets::push_button_sized(ui, &p, true, label, reach).on_hover_text(tip).clicked() {
                asked = Some(AreaAction::Store);
            }
            if entry.is_some() {
                ui.add_space(size::STACKED_BUTTONS);
            }
        }
        if let Some(e) = entry {
            let why = self.show_in_project_why_not();
            let show = widgets::push_button_sized(ui, &p, why.is_none(), i18n::s("mixing-show-in-project"), reach);
            let tip = why.map_or_else(|| i18n::tf("mixing-show-in-project-tip", &[("run", e.run.into())]), str::to_string);
            if show.tip(&tip).clicked() {
                asked = Some(AreaAction::Show(e.run));
            }
        }
        asked
    }
}

/// What a button of the mix column's bottom area asks for: the mix stored
/// as it is now (Add to project, Update mix), or the run that holds it
/// shown (Show in project). Done after the column's weight fields are
/// drawn, so the mix has the weight typed into one.
#[derive(Debug, Clone, Copy)]
enum AreaAction {
    Store,
    Show(u32),
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A count says its noun in the number it takes, in both languages: one
    /// section is a valid group, one airfoil without a fit a valid notice.
    #[test]
    fn counts_agree_with_their_nouns() {
        use spline_airfoil_designer::i18n::{with_locale, Locale};
        let group = |id: &str, sections: usize, more: &[(&str, i18n::FluentValue)]| {
            let mut args: Vec<(&str, i18n::FluentValue)> = vec![("degree", 5.into()), ("sections", sections.into())];
            args.extend(more.iter().cloned());
            i18n::tf(id, &args)
        };
        let unfitted = [("n", 1.into()), ("m", 3.into()), ("names", "naca4415".into())];
        with_locale(Locale::En, || {
            assert_eq!(group("mixing-why-fewer", 1, &[]), "Choose two airfoils or more with a fit of degree 5 and 1 section: their mix is in the project at once");
            assert_eq!(group("mixing-popup-no-fit", 1, &[]), "No fit with degree 5 and 1 section");
            assert_eq!(group("mixing-unfitted-row", 2, &[]), "No fit with degree 5 and 2 sections: left out of the mix");
            assert_eq!(group("mixing-unfitted", 1, &unfitted), "1 of 3 airfoils has no fit with degree 5 and 1 section: naca4415");
            let two = [("n", 2.into()), ("m", 3.into()), ("names", "a, b".into())];
            assert_eq!(group("mixing-unfitted", 2, &two), "2 of 3 airfoils have no fit with degree 5 and 2 sections: a, b");
            assert_eq!(i18n::tf("mixing-missing-notice", &[("n", 1.into()), ("names", "naca0012".into())]), "naca0012 is no longer in the project: left out of the mix");
        });
        with_locale(Locale::De, || {
            assert_eq!(group("mixing-why-fewer", 1, &[]), "Zwei oder mehr Profile mit einer Anpassung vom Grad 5 mit 1 Abschnitt wählen: Die Mischung ist sofort im Projekt");
            assert_eq!(group("mixing-unfitted", 1, &unfitted), "1 von 3 Profilen hat keine Anpassung vom Grad 5 mit 1 Abschnitt: naca4415");
            assert_eq!(group("mixing-popup-no-fit", 3, &[]), "Keine Anpassung vom Grad 5 mit 3 Abschnitten");
        });
    }

    /// The mode is kept by its name; anything else is Fitting.
    #[test]
    fn the_mode_is_kept_by_name() {
        for mode in Mode::ALL {
            assert_eq!(Mode::from_value(mode.value()), mode);
        }
        assert_eq!(Mode::from_value(""), Mode::Fitting);
    }

}
