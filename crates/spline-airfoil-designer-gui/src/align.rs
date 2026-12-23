//! Aligning the project's airfoils and runs, all of them or the selected
//! ones: as read (Original), to the chord of their points (Data), or to
//! the chord of each run's own curve (Curve). Nothing stored moves
//! ([`spline_airfoil_designer::project::ProjectFile::align`]): an alignment
//! is what an airfoil and its runs are shown, measured and exported on, so
//! any of the three can be chosen again at any time.
//!
//! The log's Align icon opens a popover with the three-way choice for all
//! airfoils and for the selection; Edit and the row menu have the same, and
//! in Mixing the mark of an airfoil off unit chord, for that airfoil.

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use eframe::egui::{self, Ui};
use spline_airfoil_designer::geometry::{Chord, Outline};
use spline_airfoil_designer::io::scaled_precision;
use spline_airfoil_designer::project::{AirfoilKey, AlignTo, Aligned, ProjectAirfoil, Transform};

use crate::app::{Act, App};
use crate::explorer::Row;
use crate::i18n;
use crate::menu::Menu;
use crate::mixing::Mode;
use crate::theme::{size, Glyph, Palette};
use crate::widgets;

/// What can be aligned to, as the choices list it.
const CHOICES: [Option<AlignTo>; 3] = [None, Some(AlignTo::Data), Some(AlignTo::Curve)];

/// What an alignment is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Every airfoil with all its runs.
    All,
    /// The selected rows of the view on screen (`App::selected_on_screen`):
    /// an airfoil with all its runs, a search's fits, a run alone; in Mixing
    /// the selected mixes' runs.
    Selected,
    /// A row alone, or the selection where the row is in it (the row menu).
    Row(Row),
    /// An airfoil with all its runs, whatever is selected (the mark of an
    /// airfoil mixed off unit chord).
    Airfoil(AirfoilKey),
}

/// A choice's tooltip.
fn tip(to: Option<AlignTo>) -> &'static str {
    i18n::s(match to {
        None => "actions-align-original-tip",
        Some(AlignTo::Data) => "actions-align-data-tip",
        Some(AlignTo::Curve) => "actions-align-curve-tip",
    })
}

impl App {
    /// The outline the window is about, as the project holds it, however it
    /// is shown: of the airfoil the plots show ([`Self::plotted`]). What a
    /// fit is of.
    pub(crate) fn stored_outline(&self) -> Option<&Outline> {
        Some(&self.projects.file.as_ref()?.airfoil(self.plotted()?)?.outline)
    }

    /// The decimals of the file of the outline the window is about, however
    /// it is shown.
    pub(crate) fn file_decimals(&self) -> i32 {
        self.stored_outline().map_or(0, |o| o.precision)
    }

    /// The decimals the points the plots show are written with: those of
    /// the airfoil's file, scaled with the points where it is aligned.
    pub(crate) fn plotted_decimals(&self) -> Option<usize> {
        let precision = match self.running.as_ref().and_then(|r| r.of_several()) {
            Some((key, o)) => self.chord_while_fitting(Some(key)).map_or(o.precision, |c| scaled_precision(o.precision, 1.0 / c.length())),
            None => self.airfoil()?.outline.precision,
        };
        Some(precision.clamp(0, 16) as usize)
    }

    /// The airfoil the plots show: while several are fitted the one being
    /// fitted, else the one on screen.
    pub(crate) fn plotted(&self) -> Option<AirfoilKey> {
        self.running.as_ref().and_then(|r| r.of_several()).map_or(self.projects.current, |(key, _)| Some(key))
    }

    /// The chord airfoil `key` is shown on while a fit of it runs: as it
    /// is shown without a run.
    pub(crate) fn chord_while_fitting(&self, key: Option<AirfoilKey>) -> Option<Chord> {
        self.projects.file.as_ref()?.airfoil(key?)?.chord()
    }

    /// The transform what is on screen is shown on: the shown run's, else
    /// (none is shown, or a fit runs) the airfoil's, which is on the chord
    /// of its points. None: as read.
    pub(crate) fn transform_on_screen(&self) -> Option<Transform> {
        match self.shown().filter(|_| !self.fitting()) {
            Some(run) => run.transform,
            None => self.chord_while_fitting(self.plotted()).map(|chord| Transform { to: AlignTo::Data, chord }),
        }
    }

    /// The chord of [`Self::transform_on_screen`].
    pub(crate) fn chord_on_screen(&self) -> Option<Chord> {
        self.transform_on_screen().map(|t| t.chord)
    }

    /// The airfoils All aligns: in Fitting those it lists, in Mixing, whose
    /// mixes are aligned as their sources are, every one of the project.
    fn all_airfoils(&self) -> Vec<&Arc<ProjectAirfoil>> {
        match self.mode {
            Mode::Fitting => self.projects.airfoils_to_fit(),
            Mode::Mixing => self.projects.airfoils().iter().collect(),
        }
    }

    /// The airfoils (each with all its runs) and the runs alone that
    /// `scope` names.
    fn to_align(&self, scope: Scope) -> (BTreeSet<AirfoilKey>, BTreeSet<u32>) {
        let alone;
        let on_screen: BTreeSet<Row>;
        let selected = &self.projects.selected;
        let rows = match scope {
            Scope::All => return (self.all_airfoils().iter().map(|a| a.key).collect(), BTreeSet::new()),
            Scope::Airfoil(key) => return (BTreeSet::from([key]), BTreeSet::new()),
            Scope::Row(row) if !selected.contains(&row) => {
                alone = BTreeSet::from([row]);
                &alone
            }
            Scope::Row(_) => selected,
            Scope::Selected => {
                on_screen = self.selected_on_screen().into_iter().collect();
                &on_screen
            }
        };
        let searches: HashSet<u32> = rows.iter().filter_map(|r| r.search()).collect();
        let mut runs: BTreeSet<u32> = rows.iter().filter_map(|r| if let Row::Run(n) = r { Some(*n) } else { None }).collect();
        if !searches.is_empty() {
            runs.extend(self.projects.runs().iter().filter(|r| r.search.is_some_and(|s| searches.contains(&s))).map(|r| r.number));
        }
        (rows.iter().filter_map(|r| r.airfoil()).collect(), runs)
    }

    /// Why `scope` cannot be aligned now: a fit runs, there is no airfoil,
    /// or nothing is selected.
    pub(crate) fn align_why_not(&self, scope: Scope) -> Option<&'static str> {
        if self.fitting() {
            Some(crate::app::busy())
        } else if self.projects.airfoils().is_empty() {
            Some(crate::app::no_project())
        } else if scope == Scope::Selected && self.selected_on_screen().is_empty() {
            Some(i18n::s(if self.mode == Mode::Mixing { "mixing-select-mixes-first" } else { "actions-align-select-first" }))
        } else {
            None
        }
    }

    /// The alignment everything `scope` names has; None where they differ,
    /// or it names nothing.
    pub(crate) fn alignment_of(&self, scope: Scope) -> Option<Option<AlignTo>> {
        let (airfoils, runs) = self.to_align(scope);
        let own = self.projects.airfoils().iter().filter(|a| airfoils.contains(&a.key)).map(|a| a.align);
        let of_runs = self.projects.runs().iter().filter(|r| airfoils.contains(&r.airfoil) || runs.contains(&r.number)).map(|r| r.aligned_to());
        let mut all = own.chain(of_runs);
        let first = all.next()?;
        all.all(|to| to == first).then_some(first)
    }

    /// Aligns what `scope` names to `to`, or reverts it (None), and says
    /// how much it was. Not a settings change: undo does not take it back,
    /// choosing Original does.
    pub fn align(&mut self, scope: Scope, to: Option<AlignTo>) {
        self.refresh_on_screen();
        if let Some(why) = self.align_why_not(scope) {
            return self.set_status(why);
        }
        let (airfoils, runs) = self.to_align(scope);
        let Some(done) = self.align_these(&airfoils, &runs, to) else { return };
        let what: Vec<String> = [(done.airfoils, "runlog-rows-airfoils"), (done.runs, "runlog-rows-runs")]
            .into_iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, id)| i18n::tf(id, &[("count", i18n::count(n))]))
            .collect();
        let key = match to {
            None => "original",
            Some(AlignTo::Data) => "data",
            Some(AlignTo::Curve) => "curve",
        };
        let without = ("count", i18n::count(done.without_chord));
        if what.is_empty() {
            return self.set_status(i18n::tf("actions-align-none", &[without]));
        }
        let mut status = i18n::tf("actions-aligned", &[("what", i18n::and_list(&what).into()), ("to", key.into())]);
        if done.without_chord > 0 {
            status = i18n::tf("actions-aligned-some", &[("status", status.into()), without]);
        }
        self.set_status(status);
    }

    /// Aligns airfoils with all their runs, and runs alone; what is on
    /// screen follows. None without a project.
    fn align_these(&mut self, airfoils: &BTreeSet<AirfoilKey>, runs: &BTreeSet<u32>, to: Option<AlignTo>) -> Option<Aligned> {
        let done = self.projects.file.as_mut()?.align(airfoils, runs, to);
        if !done.changed() {
            return Some(done);
        }
        self.projects.runs_changed();
        match (self.shown().cloned(), self.projects.current) {
            (Some(run), _) => {
                if done.changed_runs.binary_search(&run.number).is_ok() {
                    self.show_run(&run);
                }
            }
            (None, Some(key)) if done.changed_airfoils.contains(&key) => {
                self.show_airfoil(key);
            }
            _ => {}
        }
        self.runs_redrawn();
        Some(done)
    }

    /// Aligns airfoils just loaded to their data, with the runs of those
    /// the project held already; one that is aligned already, to its curve
    /// too, keeps its alignment.
    pub(crate) fn align_loaded(&mut self, keys: &[AirfoilKey]) {
        let Some(file) = self.projects.file.as_mut() else { return };
        let original: BTreeSet<AirfoilKey> = keys.iter().copied().filter(|&k| file.airfoil(k).is_some_and(|a| a.align.is_none())).collect();
        if file.align(&original, &BTreeSet::new(), Some(AlignTo::Data)).changed() {
            self.projects.runs_changed();
        }
    }

    /// Align to curve (the report's offer) of the shown run alone. The
    /// message log also says where its curve was.
    pub fn align_shown_to_curve(&mut self) {
        self.align_shown(Some(AlignTo::Curve));
    }

    /// Revert (the report of an aligned run): the shown run alone, shown as
    /// fitted again.
    pub fn revert_shown(&mut self) {
        self.align_shown(None);
    }

    fn align_shown(&mut self, to: Option<AlignTo>) {
        if self.fitting() {
            return self.set_status(crate::app::busy());
        }
        let Some(number) = self.shown_run() else { return };
        let Some(done) = self.align_these(&BTreeSet::new(), &BTreeSet::from([number]), to) else { return };
        if !done.changed() {
            return;
        }
        let run = [("run", number.to_string().into())];
        match self.projects.run(number).and_then(|r| r.transform) {
            Some(t) => {
                self.messages.add(&crate::report::aligned_words(number, &t.chord), crate::messages::Kind::Ordinary);
                self.status = i18n::tf("actions-run-aligned", &run);
                self.status_kind = crate::messages::Kind::Ordinary;
            }
            None => self.set_status(i18n::tf("actions-run-reverted", &run)),
        }
    }

    /// The log's Align icon and the popover it opens: the three-way choice
    /// for all airfoils and for the selection, each showing what all of
    /// them have (none chosen where they differ).
    pub(crate) fn align_button(&mut self, ui: &mut Ui, p: &Palette) {
        let why = self.align_why_not(Scope::All);
        let icon = widgets::named_icon_button(ui, p, Glyph::Align, why.is_none(), i18n::s("actions-align-name"), why.unwrap_or(i18n::s("actions-align-icon-tip")));
        if why.is_some() {
            egui::Popup::close_id(ui.ctx(), egui::Popup::default_response_id(&icon));
            return;
        }
        let frame = widgets::popover_frame(ui.style(), size::INSET);
        let mut chosen = None;
        egui::Popup::from_toggle_button_response(&icon).frame(frame).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.spacing_mut().item_spacing.y = size::CONTROL_GAP;
            let labels = CHOICES.map(AlignTo::label);
            let cell = labels.iter().map(|l| widgets::segmented_by_labels_width(ui, &[*l])).fold(0.0, f32::max);
            let width = (3.0 * cell).max(size::ALIGN_POPOVER);
            ui.set_width(width);
            widgets::caption(ui, p, i18n::s("actions-align-title"));
            let items = [0, 1, 2].map(|k| (Some(CHOICES[k]), labels[k], tip(CHOICES[k])));
            for (scope, label) in [(Scope::All, self.align_all_label()), (Scope::Selected, self.align_selected_label())] {
                let why_not = self.align_why_not(scope);
                ui.label(egui::RichText::new(&label).color(if why_not.is_none() { p.ink } else { p.disabled }));
                let mut value = self.alignment_of(scope);
                ui.push_id(scope == Scope::All, |ui| {
                    ui.add_enabled_ui(why_not.is_none(), |ui| {
                        if widgets::named_by(ui, &label, |ui| widgets::segmented_why(ui, p, &mut value, &items, width, why_not.unwrap_or_default())) {
                            chosen = value.map(|to| (scope, to));
                        }
                    });
                });
                ui.add_space(size::CONTROL_GAP);
            }
            widgets::muted(ui, p, i18n::s("actions-align-note"));
        });
        if let Some((scope, to)) = chosen {
            self.align_requested = Some((scope, to));
        }
    }

    /// "All 12,000 airfoils", over the popover's first choice.
    fn align_all_label(&self) -> String {
        i18n::tf("actions-align-all", &[("count", i18n::count(self.all_airfoils().len()))])
    }

    /// "Selected: 3 airfoils", over its second.
    fn align_selected_label(&self) -> String {
        let rows: BTreeSet<Row> = self.selected_on_screen().into_iter().collect();
        if rows.is_empty() {
            i18n::t("actions-align-nothing-selected")
        } else {
            i18n::tf("actions-align-selected", &[("rows", crate::log::rows_words(&rows).into())])
        }
    }

    /// Edit > Align: the three-way choice for all airfoils and, under it,
    /// for the selection, each under what it is for, as in the popover.
    pub(crate) fn align_edit_menu(&self) -> Menu<Act> {
        let all = ["actions-align-menu-original", "actions-align-menu-data", "actions-align-menu-curve"];
        let selected = ["actions-align-menu-selected-original", "actions-align-menu-selected-data", "actions-align-menu-selected-curve"];
        let menu = self.align_items(Menu::new().heading(self.align_all_label()), Scope::All, all).rule();
        let menu = menu.heading(self.align_selected_label()).why_not(self.align_why_not(Scope::Selected));
        self.align_items(menu, Scope::Selected, selected)
    }

    /// Align in the menu of the log's row `row`.
    pub(crate) fn align_row_menu(&self, row: Row) -> Menu<Act> {
        self.align_menu(Scope::Row(row))
    }

    /// The three choices for `scope`, as a menu.
    pub(crate) fn align_menu(&self, scope: Scope) -> Menu<Act> {
        self.align_items(Menu::new(), scope, ["actions-align-menu-original", "actions-align-menu-data", "actions-align-menu-curve"])
    }

    /// `menu` with the three choices for `scope`, the one all of it has
    /// checked.
    fn align_items(&self, menu: Menu<Act>, scope: Scope, items: [&'static str; 3]) -> Menu<Act> {
        let (now, why_not) = (self.alignment_of(scope), self.align_why_not(scope));
        CHOICES.into_iter().zip(items).fold(menu, |menu, (to, item)| menu.act(i18n::s(item), "", move |app, _| app.align_requested = Some((scope, to))).check(now == Some(to)).why_not(why_not))
    }
}
