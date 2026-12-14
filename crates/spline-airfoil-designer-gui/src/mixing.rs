//! The Mixing view (specification 19.25): the window's second mode beside
//! Fitting. The fits of several airfoils of one [`MixGroup`] (degree and
//! number of sections) are mixed by weights set on a radar chart
//! ([`crate::radar`]) into one exact spline
//! ([`spline_airfoil_designer::mixing::mix`]), which Add to project stores
//! as an airfoil of its own with the mix as its run.
//!
//! The mix of the session is [`MixState`] on [`App`]: the airfoils chosen,
//! the fit of each the user picked (none: its newest of the group), the
//! weights and locks, the group. It is not saved in the project; a stored
//! mix is. What the project's runs say of the groups is indexed once per
//! change of the project ([`Projects::stamp`](crate::explorer::Projects)),
//! so a project of thousands of airfoils stays fast; the mix itself is
//! computed again only when its runs or weights change.
//!
//! This module holds the state, its rules and the mix column; the sheet is
//! in [`crate::mix_sheet`].

use std::collections::HashMap;

use eframe::egui::{self, Rect, Sense, Ui, Vec2};
use spline_airfoil_designer::formatting::number;
use spline_airfoil_designer::mixing::{self as core, MixGroup};
use spline_airfoil_designer::models::FitResult;
use spline_airfoil_designer::project::{AirfoilKey, MixSource};
use spline_airfoil_designer::BSpline;

use crate::app::App;
use crate::i18n;
use crate::radar;
use crate::theme::{size, typeface, Glyph, Palette, SettingsGrid};
use crate::widgets;

/// The most airfoils a mix holds: the radar chart's spokes.
pub const MAX_AIRFOILS: usize = radar::MAX_SPOKES;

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

/// An airfoil chosen for the mix.
#[derive(Debug, Clone, PartialEq)]
pub struct Chosen {
    pub airfoil: AirfoilKey,
    /// Its name when it was chosen: a key of another project (one opened
    /// since) is another airfoil, which the mix lets go.
    pub name: String,
    /// The fit the user picked; none: its newest of the group, whichever
    /// that is now.
    pub run: Option<u32>,
    /// Its weight. The weights of the airfoils that have a fit of the
    /// group add up to 1; one without keeps its own, left out.
    pub weight: f64,
    pub locked: bool,
}

/// A change of the weights by the pointer or the keys this frame: a drag
/// of the chart is one change from its start to its end (for undo).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Gesture {
    /// A handle of the chart was taken this frame.
    pub started: bool,
    /// A handle is held.
    pub ongoing: bool,
    /// The handle was let go this frame.
    pub ended: bool,
}

/// The mix of the session.
#[derive(Default)]
pub struct MixState {
    pub chosen: Vec<Chosen>,
    /// The group the user chose; none, or one no fit has any more: the
    /// group with the most airfoils ([`App::mix_group`]).
    pub group: Option<MixGroup>,
    /// The Add airfoil list's search.
    pub search: String,
    /// The chosen airfoil whose row or spoke is under the pointer (as last
    /// drawn): its spoke and its source on the plot show in ink.
    pub hovered: Option<usize>,
    /// This frame's drag of the chart ([`Gesture`]).
    pub gesture: Gesture,
    /// The mix changed this frame by a step of its own: an airfoil added
    /// or removed, a lock, equal weights, a fit or the group chosen, a
    /// weight typed. A drag of the chart is [`Self::gesture`].
    pub changed: bool,
    /// The profile of the mix.
    pub plot: crate::plots::MixPlot,
    /// Where the mix column was on the last frame.
    pub column_rect: Option<Rect>,
    index: Option<Index>,
    live: Option<Live>,
    /// The rows of the Add airfoil list for a search: the project's stamp,
    /// the search and the group they were found for, and the airfoils'
    /// places in the project.
    pub(crate) found: Option<(u64, String, Option<MixGroup>, Vec<usize>)>,
}

/// What the project's runs say of the groups, as of a stamp.
struct Index {
    stamp: u64,
    /// The groups, each with how many airfoils have a fit of it: most
    /// first, then by degree and sections.
    groups: Vec<(MixGroup, usize)>,
    /// Each airfoil's fits, newest first: their group and number.
    fits: HashMap<AirfoilKey, Vec<(MixGroup, u32)>>,
}

impl Index {
    fn of(projects: &crate::explorer::Projects) -> Index {
        /// A fit: its group, number and age.
        type Aged = (MixGroup, u32, (Option<i64>, u32));
        let mut fits: HashMap<AirfoilKey, Vec<Aged>> = HashMap::new();
        for run in projects.runs() {
            fits.entry(run.airfoil).or_default().push((MixGroup::of(&run.result), run.number, core::age(run)));
        }
        let mut counts: HashMap<MixGroup, usize> = HashMap::new();
        let fits: HashMap<AirfoilKey, Vec<(MixGroup, u32)>> = fits
            .into_iter()
            .map(|(key, mut runs)| {
                runs.sort_by_key(|r| std::cmp::Reverse(r.2));
                let mut seen: Vec<MixGroup> = runs.iter().map(|r| r.0).collect();
                seen.sort();
                seen.dedup();
                for g in seen {
                    *counts.entry(g).or_default() += 1;
                }
                (key, runs.into_iter().map(|(g, n, _)| (g, n)).collect())
            })
            .collect();
        let mut groups: Vec<(MixGroup, usize)> = counts.into_iter().collect();
        groups.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        Index { stamp: projects.stamp, groups, fits }
    }

    /// The fits of `airfoil` in `group`, newest first.
    fn fits_of(&self, airfoil: AirfoilKey, group: MixGroup) -> impl Iterator<Item = u32> + '_ {
        self.fits.get(&airfoil).into_iter().flatten().filter(move |(g, _)| *g == group).map(|(_, n)| *n)
    }
}

/// The mix as last computed, and what it was computed from.
struct Live {
    stamp: u64,
    /// The runs mixed and the bits of their weights.
    from: Vec<(u32, u64)>,
    mix: Result<Mix, String>,
}

/// The mix of the chosen airfoils' fits.
pub struct Mix {
    /// The mixed fit, on unit chord ([`core::mix`]).
    pub fit: FitResult,
    pub curves: Vec<BSpline>,
    /// The fits mixed, each on its own chord, in the order of the mix.
    pub sources: Vec<Vec<BSpline>>,
    /// The runs mixed.
    pub runs: Vec<u32>,
    pub facts: Facts,
}

/// What the column's Mix group says of the mix.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facts {
    /// Max thickness and camber with where they are, in chords.
    pub thickness: Option<(f64, f64)>,
    pub camber: Option<(f64, f64)>,
    pub leading_edge_radius: Option<f64>,
    /// The largest tangent angle at a junction, in degrees, and the
    /// largest jump of the curvature; none with one section.
    pub tangent_angle: Option<f64>,
    pub curvature_jump: Option<f64>,
}

impl Facts {
    pub fn of(curves: &[BSpline]) -> Facts {
        use spline_airfoil_designer::bspline_varpro::{airfoil, diagnostics};
        let shape = airfoil::thickness_and_camber(curves).ok();
        let radius = airfoil::leading_edge_radius(curves);
        let junctions = diagnostics::junctions(curves);
        let largest = |f: fn(&diagnostics::JunctionMeasure) -> f64| junctions.iter().map(f).filter(|v| v.is_finite()).reduce(f64::max);
        Facts {
            thickness: shape.as_ref().map(|s| (s.max_thickness, s.max_thickness_x)),
            camber: shape.as_ref().map(|s| (s.max_camber, s.max_camber_x)),
            leading_edge_radius: Some(radius).filter(|r| r.is_finite() && *r > 0.0),
            tangent_angle: largest(|j| j.tangent_angle.to_degrees()),
            curvature_jump: largest(|j| j.curvature_jump),
        }
    }
}

/// The weights and locks of the airfoils at `active` (places in `chosen`).
fn weights_of(chosen: &[Chosen], active: &[usize]) -> (Vec<f64>, Vec<bool>) {
    (active.iter().map(|&i| chosen[i].weight).collect(), active.iter().map(|&i| chosen[i].locked).collect())
}

/// Writes `weights` and `locked` back to the airfoils at `active`.
fn write_back(chosen: &mut [Chosen], active: &[usize], weights: &[f64], locked: &[bool]) {
    for (k, &i) in active.iter().enumerate() {
        chosen[i].weight = weights[k];
        chosen[i].locked = locked[k];
    }
}

/// The weights of the airfoils mixed brought back to the rules: a sum of
/// 1 ([`radar::settle`]), at least two unlocked where there are two.
fn settle_weights(chosen: &mut [Chosen], active: &[usize]) {
    if active.is_empty() {
        return;
    }
    let (mut w, mut l) = weights_of(chosen, active);
    if l.len() >= 2 && l.iter().filter(|x| !**x).count() < 2 {
        l.iter_mut().for_each(|x| *x = false);
    } else if l.len() == 1 {
        l[0] = false;
    }
    let sum: f64 = w.iter().sum();
    if (sum - 1.0).abs() > 1e-12 || w.iter().any(|v| !v.is_finite() || *v < 0.0) {
        radar::settle(&mut w, &l);
    }
    write_back(chosen, active, &w, &l);
}

impl App {
    /// Switches the window's mode; kept between sessions.
    pub fn set_mode(&mut self, mode: Mode) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        self.store.set_string("panels/mode", mode.value());
        if mode == Mode::Mixing {
            // The settings column's fields are not on screen.
            self.sidebar_rect = Rect::NOTHING;
            self.refresh_mix();
        } else {
            self.mix.column_rect = None;
        }
    }

    /// Brings the mix up to date with the project: the index of its fits
    /// once per change, airfoils gone from it let go, fits gone forgotten
    /// (the newest of the group takes their place), the weights of the
    /// airfoils mixed adding up to 1.
    pub fn refresh_mix(&mut self) {
        let stamp = self.projects.stamp;
        if self.mix.index.as_ref().is_none_or(|i| i.stamp != stamp) {
            self.mix.index = Some(Index::of(&self.projects));
            let projects = &self.projects;
            let held = |c: &Chosen| projects.airfoil_arc(c.airfoil).is_some_and(|a| a.outline.display_name() == c.name);
            let before = self.mix.chosen.len();
            self.mix.chosen.retain(held);
            if self.mix.chosen.len() != before {
                self.mix.hovered = None;
            }
            for c in &mut self.mix.chosen {
                if c.run.is_some_and(|n| projects.run_arc(n).is_none_or(|r| r.airfoil != c.airfoil)) {
                    c.run = None;
                }
            }
        }
        let active: Vec<usize> = self.mix_active().into_iter().map(|(i, _)| i).collect();
        settle_weights(&mut self.mix.chosen, &active);
    }

    fn mix_index(&self) -> Option<&Index> {
        self.mix.index.as_ref().filter(|i| i.stamp == self.projects.stamp)
    }

    /// The groups the project's fits make, each with how many airfoils
    /// have a fit of it, most first.
    pub fn mix_groups(&self) -> Vec<(MixGroup, usize)> {
        self.mix_index().map(|i| i.groups.clone()).unwrap_or_default()
    }

    /// The group mixed: the one the user chose while the project has fits
    /// of it, else the one with the most airfoils.
    pub fn mix_group(&self) -> Option<MixGroup> {
        let index = self.mix_index()?;
        self.mix.group.filter(|g| index.groups.iter().any(|(h, _)| h == g)).or(index.groups.first().map(|(g, _)| *g))
    }

    /// The fits of `airfoil` in the group mixed, newest first.
    pub fn mix_fits_of(&self, airfoil: AirfoilKey) -> Vec<u32> {
        match (self.mix_index(), self.mix_group()) {
            (Some(index), Some(group)) => index.fits_of(airfoil, group).collect(),
            _ => vec![],
        }
    }

    /// The fit the mix takes of chosen airfoil `i`: the one picked where it
    /// is still of the group, else its newest of the group; none without.
    pub fn mix_fit(&self, i: usize) -> Option<u32> {
        let c = self.mix.chosen.get(i)?;
        let fits = self.mix_fits_of(c.airfoil);
        c.run.filter(|n| fits.contains(n)).or(fits.first().copied())
    }

    /// The chosen airfoils that have a fit of the group, each with the fit
    /// mixed: the mix's sources, in their order.
    pub fn mix_active(&self) -> Vec<(usize, u32)> {
        (0..self.mix.chosen.len()).filter_map(|i| self.mix_fit(i).map(|n| (i, n))).collect()
    }

    /// The chosen airfoils without a fit of the group, left out of the mix.
    pub fn mix_unfitted(&self) -> Vec<usize> {
        (0..self.mix.chosen.len()).filter(|&i| self.mix_fit(i).is_none()).collect()
    }

    /// The current mix: its fit, the sources on their chords, the facts.
    /// Computed again only when its runs or weights change. None without
    /// an airfoil to mix; the error where the fits do not mix.
    pub fn current_mix(&mut self) -> Option<Result<&Mix, &str>> {
        let active = self.mix_active();
        if active.is_empty() {
            self.mix.live = None;
            return None;
        }
        let stamp = self.projects.stamp;
        let from: Vec<(u32, u64)> = active.iter().map(|&(i, n)| (n, self.mix.chosen[i].weight.to_bits())).collect();
        if self.mix.live.as_ref().is_none_or(|l| l.stamp != stamp || l.from != from) {
            let _s = crate::perf::span("mix");
            let runs: Vec<&spline_airfoil_designer::project::Run> = active.iter().filter_map(|&(_, n)| self.projects.run(n)).collect();
            let mix = if runs.len() != active.len() {
                Err(String::new())
            } else {
                // The sources' curves on their chords are kept while the
                // same runs are mixed.
                let numbers: Vec<u32> = active.iter().map(|&(_, n)| n).collect();
                let kept = self.mix.live.take().and_then(|l| l.mix.ok()).filter(|m| m.runs == numbers).map(|m| m.sources);
                let sources = match kept {
                    Some(s) => Ok(s),
                    None => runs.iter().map(|r| core::on_own_chord(&r.result.curves())).collect::<spline_airfoil_designer::Result<Vec<_>>>(),
                };
                let pairs: Vec<(&FitResult, f64)> = runs.iter().zip(&active).map(|(r, &(i, _))| (&r.result, self.mix.chosen[i].weight)).collect();
                sources.and_then(|sources| {
                    let fit = core::mix(&pairs)?;
                    let curves = fit.curves();
                    let facts = Facts::of(&curves);
                    Ok(Mix { fit, curves, sources, runs: numbers, facts })
                })
                .map_err(|e| e.to_string())
            };
            self.mix.live = Some(Live { stamp, from, mix });
        }
        self.mix.live.as_ref().map(|l| l.mix.as_ref().map_err(String::as_str))
    }

    /// Puts the current mix on its plot; only what changed is sampled
    /// again.
    pub(crate) fn plot_mix(&mut self, density: usize) {
        self.current_mix();
        let MixState { live, plot, .. } = &mut self.mix;
        match live.as_ref().map(|l| &l.mix) {
            Some(Ok(m)) => plot.set(&m.runs, &m.sources, &m.curves, density),
            _ => plot.clear(),
        }
    }

    /// The name of the mix: "Mix of NACA 2412 0.60, NACA 0012 0.40" (the
    /// airfoils mixed with their weights).
    pub fn mix_name(&self) -> String {
        let parts: Vec<String> = self
            .mix_active()
            .iter()
            .map(|&(i, _)| {
                let c = &self.mix.chosen[i];
                i18n::tf("mixing-name-part", &[("name", c.name.as_str().into()), ("weight", number(c.weight, ".2f").into())])
            })
            .collect();
        if parts.is_empty() {
            return i18n::t("mixing-title-empty");
        }
        i18n::tf("mixing-name", &[("list", parts.join(", ").into())])
    }

    /// Why Add to project is not available: a fit running, no project,
    /// fewer than two airfoils with a fit of the group, or a mix that
    /// failed.
    pub fn mix_why_not(&mut self) -> Option<String> {
        if self.fitting() {
            return Some(crate::app::busy().to_string());
        }
        if self.projects.file.is_none() {
            return Some(i18n::t("mixing-why-no-project"));
        }
        let Some(group) = self.mix_group() else { return Some(i18n::t("mixing-why-no-fits")) };
        if self.mix_active().len() < 2 {
            return Some(self.group_words("mixing-why-fewer", group, &[]));
        }
        match self.current_mix() {
            Some(Ok(_)) => None,
            Some(Err(e)) => Some(i18n::tf("mixing-why-failed", &[("error", e.into())])),
            None => Some(self.group_words("mixing-why-fewer", group, &[])),
        }
    }

    /// The message `id` of a group, with its degree and sections and
    /// `more`.
    pub(crate) fn group_words(&self, id: &str, group: MixGroup, more: &[(&str, i18n::FluentValue)]) -> String {
        let mut args: Vec<(&str, i18n::FluentValue)> = vec![("degree", group.degree.into()), ("sections", group.sections.into())];
        args.extend(more.iter().cloned());
        i18n::tf(id, &args)
    }

    /// Add to project: stores the mix as an airfoil of the project, its
    /// outline sampled from the mixed spline, with the mix as its run
    /// ([`core::stored_mix`]); the window stays in Mixing. The primary
    /// button's action.
    pub fn add_mix_to_project(&mut self) {
        if let Some(why) = self.mix_why_not() {
            self.fail(why);
            return;
        }
        let name = self.mix_name();
        let sources: Vec<MixSource> = self
            .mix_active()
            .iter()
            .map(|&(i, run)| {
                let c = &self.mix.chosen[i];
                MixSource { run: Some(run), name: c.name.clone(), weight: c.weight, locked: c.locked }
            })
            .collect();
        let Some(Ok(mix)) = self.current_mix() else { return };
        let fit = mix.fit.clone();
        let stored = core::stored_mix(&fit, sources, &name, core::OUTLINE_POINTS_PER_SIDE);
        let added = stored.and_then(|(outline, run)| match self.projects.file.as_mut() {
            Some(file) => file.add_mix(outline, run),
            None => Err(spline_airfoil_designer::Error::new(i18n::t("mixing-why-no-project"))),
        });
        match added {
            Ok((_, number)) => {
                self.projects.modified = true;
                self.projects.touch();
                self.explorer.follow.added(number);
                self.retain_selection();
                self.set_status(i18n::tf("mixing-status-added", &[("name", name.into()), ("run", number.into())]));
            }
            Err(e) => self.fail(i18n::tf("mixing-status-failed", &[("error", e.to_string().into())])),
        }
    }

    /// Why an airfoil cannot be added to the mix: the mix is full, it is
    /// in it already, or it has no fit of the group.
    pub fn mix_add_refusal(&self, airfoil: AirfoilKey) -> Option<String> {
        if self.mix.chosen.iter().any(|c| c.airfoil == airfoil) {
            return Some(i18n::t("mixing-popup-chosen"));
        }
        if self.mix.chosen.len() >= MAX_AIRFOILS {
            return Some(i18n::tf("mixing-add-limit", &[("count", MAX_AIRFOILS.into())]));
        }
        match self.mix_group() {
            Some(group) if self.mix_fits_of(airfoil).is_empty() => Some(self.group_words("mixing-popup-no-fit", group, &[])),
            None => Some(i18n::t("mixing-why-no-fits")),
            Some(_) => None,
        }
    }

    /// Adds `airfoil` to the mix, its newest fit of the group mixed: its
    /// weight is taken from the unlocked weights only ([`radar::add`]).
    /// One without a fit of the group joins left out of the mix.
    pub fn choose_airfoil(&mut self, airfoil: AirfoilKey) -> bool {
        if self.mix.chosen.len() >= MAX_AIRFOILS || self.mix.chosen.iter().any(|c| c.airfoil == airfoil) {
            return false;
        }
        let Some(a) = self.projects.airfoil_arc(airfoil) else { return false };
        let name = a.outline.display_name().to_string();
        let active: Vec<usize> = self.mix_active().into_iter().map(|(i, _)| i).collect();
        let fitted = !self.mix_fits_of(airfoil).is_empty();
        let (mut w, mut l) = weights_of(&self.mix.chosen, &active);
        let weight = if fitted {
            radar::add(&mut w, &mut l);
            write_back(&mut self.mix.chosen, &active, &w, &l);
            w[w.len() - 1]
        } else {
            1.0 / (active.len() + 1) as f64
        };
        self.mix.chosen.push(Chosen { airfoil, name, run: None, weight, locked: false });
        self.mix.changed = true;
        self.refresh_mix();
        true
    }

    /// Takes chosen airfoil `i` out of the mix: its weight goes to the
    /// unlocked others ([`radar::remove`]).
    pub fn remove_chosen(&mut self, i: usize) {
        if i >= self.mix.chosen.len() {
            return;
        }
        let active: Vec<usize> = self.mix_active().into_iter().map(|(k, _)| k).collect();
        if let Some(k) = active.iter().position(|&a| a == i) {
            let (mut w, mut l) = weights_of(&self.mix.chosen, &active);
            radar::remove(&mut w, &mut l, k);
            let rest: Vec<usize> = active.iter().copied().filter(|&a| a != i).collect();
            write_back(&mut self.mix.chosen, &rest, &w, &l);
        }
        self.mix.chosen.remove(i);
        self.mix.hovered = None;
        self.mix.changed = true;
        self.refresh_mix();
    }

    /// Remove them: takes the airfoils without a fit of the group out.
    pub fn remove_unfitted(&mut self) {
        let unfitted = self.mix_unfitted();
        if unfitted.is_empty() {
            return;
        }
        let mut k = 0;
        self.mix.chosen.retain(|_| {
            k += 1;
            !unfitted.contains(&(k - 1))
        });
        self.mix.hovered = None;
        self.mix.changed = true;
        self.refresh_mix();
    }

    /// Equal weights: the unlocked airfoils mixed get equal shares of what
    /// the locked leave ([`radar::equalize`]).
    pub fn equal_mix_weights(&mut self) -> bool {
        let active: Vec<usize> = self.mix_active().into_iter().map(|(i, _)| i).collect();
        let (mut w, l) = weights_of(&self.mix.chosen, &active);
        let changed = radar::equalize(&mut w, &l);
        write_back(&mut self.mix.chosen, &active, &w, &l);
        self.mix.changed |= changed;
        changed
    }

    /// Why Equal weights has nothing to do, where it has not.
    pub fn equal_why_not(&self) -> Option<String> {
        let active: Vec<usize> = self.mix_active().into_iter().map(|(i, _)| i).collect();
        if active.len() < 2 {
            return Some(i18n::t("mixing-needs-two"));
        }
        let (mut w, l) = weights_of(&self.mix.chosen, &active);
        (!radar::equalize(&mut w, &l)).then(|| i18n::t("mixing-equal-done"))
    }

    /// Sets the weight of chosen airfoil `i`, the other unlocked weights
    /// making room ([`radar::set_weight`]).
    pub fn set_mix_weight(&mut self, i: usize, value: f64) -> bool {
        let active: Vec<usize> = self.mix_active().into_iter().map(|(k, _)| k).collect();
        let Some(k) = active.iter().position(|&a| a == i) else { return false };
        let (mut w, l) = weights_of(&self.mix.chosen, &active);
        let changed = radar::set_weight(&mut w, &l, k, value);
        write_back(&mut self.mix.chosen, &active, &w, &l);
        self.mix.changed |= changed;
        changed
    }

    /// Locks or unlocks the weight of chosen airfoil `i`; refused where
    /// fewer than two weights would stay unlocked ([`radar::set_locked`]).
    pub fn set_mix_locked(&mut self, i: usize, on: bool) -> bool {
        let active: Vec<usize> = self.mix_active().into_iter().map(|(k, _)| k).collect();
        let Some(k) = active.iter().position(|&a| a == i) else { return false };
        let (w, mut l) = weights_of(&self.mix.chosen, &active);
        let changed = radar::set_locked(&mut l, k, on);
        write_back(&mut self.mix.chosen, &active, &w, &l);
        self.mix.changed |= changed;
        changed
    }

    /// Why the weight of chosen airfoil `i` cannot be locked, where it
    /// cannot (an unlocked weight of too few).
    pub fn lock_why_not(&self, i: usize) -> Option<String> {
        let active: Vec<usize> = self.mix_active().into_iter().map(|(k, _)| k).collect();
        let Some(k) = active.iter().position(|&a| a == i) else {
            return self.mix_group().map(|g| self.group_words("mixing-unfitted-row", g, &[]));
        };
        let (_, l) = weights_of(&self.mix.chosen, &active);
        (!l[k] && !radar::may_lock(&l, k)).then(|| i18n::t("mixing-lock-refused"))
    }

    /// Mixes fit `run` of chosen airfoil `i`: none, its newest of the group.
    pub fn set_mix_run(&mut self, i: usize, run: Option<u32>) {
        if let Some(c) = self.mix.chosen.get_mut(i) {
            if c.run != run {
                c.run = run;
                self.mix.changed = true;
            }
        }
        self.refresh_mix();
    }

    /// Mixes the fits of `group`, remembered for the session.
    pub fn set_mix_group(&mut self, group: MixGroup) {
        if self.mix_group() != Some(group) {
            self.mix.changed = true;
        }
        self.mix.group = Some(group);
        self.refresh_mix();
    }

    /// The tabs that switch the mode, in `rect` (the label column of the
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

    /// The mix column: its head (the mode's tabs and the state line), the
    /// group mixed and what is measured of the mix (they scroll), and
    /// under them Add to project, the column's last control.
    pub fn mix_column(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let grid = SettingsGrid::of(ui.ctx());
        let (least, most) = (grid.sidebar_min(), grid.sidebar_max());
        let mut panel = egui::Panel::left("sidebar")
            .resizable(true)
            .default_size((self.store.float("panels/sidebar_width", f64::from(least)) as f32).clamp(least, most))
            .min_size(least)
            .max_size(most)
            .frame(egui::Frame::new().fill(p.frame));
        if std::mem::take(&mut self.reset_sidebar) {
            panel = panel.exact_size(least);
        }
        let shown = panel.show(ui, |ui| {
            let head = size::BAR_HEIGHT + size::CONTROL_GAP + size::STATE_LINES as f32 * typeface::MICRO_LINE + 2.0;
            let head = egui::Panel::top("mix_head")
                .exact_size(head)
                .frame(egui::Frame::new().fill(p.frame).inner_margin(egui::Margin::symmetric(size::INSET as i8, 0)))
                .show(ui, |ui| self.mix_head(ui));
            let r = head.response.rect;
            ui.painter().hline(r.x_range(), r.bottom() - 0.5, egui::Stroke::new(1.0, p.rule));
            let margin = egui::Margin { left: 12, right: 12, top: 9, bottom: 8 };
            let area = egui::Panel::bottom("mix_area").frame(egui::Frame::new().fill(p.frame).inner_margin(margin)).show(ui, |ui| {
                self.mix_area(ui);
                ui.min_rect().height()
            });
            // The area takes the height of its content (a reason of two
            // lines) on the frame it changes, as the Fit area does.
            let content = egui::Id::unique("mix_area_content");
            let last = ui.ctx().data(|d| d.get_temp::<f32>(content));
            if last.is_some_and(|h| (h - area.inner).abs() > 0.5) {
                ui.ctx().request_discard("the mix area's height changed");
            }
            ui.ctx().data_mut(|d| d.insert_temp(content, area.inner));
            let top = area.response.rect;
            ui.painter().hline(top.x_range(), top.top(), egui::Stroke::new(1.0, p.rule));
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                self.mix_spline_group(ui);
                widgets::rule(ui, &p);
                self.mix_facts_group(ui);
            });
        });
        let rect = shown.response.rect;
        self.mix.column_rect = Some(rect);
        self.sidebar_rect = Rect::NOTHING;
        self.remember_width(ui.ctx(), "panels/sidebar_width", rect.width());
        if widgets::edge_double_clicked(ui.ctx(), rect, rect.right()) {
            self.reset_sidebar = true;
            ui.ctx().request_repaint();
        }
    }

    /// The state line: "3 airfoils, degree 3, 2 sections".
    pub fn mix_state_line(&self) -> String {
        let Some(group) = self.mix_group() else { return i18n::t("mixing-state-no-fits") };
        let n = self.mix_active().len();
        if self.mix.chosen.is_empty() {
            return i18n::t("mixing-state-empty");
        }
        self.group_words("mixing-state", group, &[("airfoils", n.into())])
    }

    /// The column's head: the tabs, the button that hides the column in
    /// the slot, and the state line under them.
    fn mix_head(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let grid = SettingsGrid::of(ui.ctx());
        ui.spacing_mut().item_spacing.y = 0.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::BAR_HEIGHT), Sense::hover());
        let row = grid.row(rect);
        self.mode_tabs(ui, Rect::from_x_y_ranges(row.label.left()..=row.control.right(), rect.y_range()));
        if crate::sidebar::place(ui, row.slot, "hide_mix_column", |ui| widgets::flat_icon_button(ui, &p, Glyph::ChevronLeft, i18n::s("window-hide-sidebar"))).clicked() {
            self.set_sidebar_visible(false);
        }
        ui.add_space(size::CONTROL_GAP);
        let line = self.mix_state_line();
        let reach = row.control.right() - row.label.left();
        let galley = crate::sidebar::wrapped(ui, &line, reach, size::STATE_LINES, p.pencil);
        ui.add(egui::Label::new(galley).selectable(false)).on_hover_text(&line);
    }

    /// A group's head in the mix column: its name in Base Bold.
    fn mix_group_head(ui: &mut Ui, p: &Palette, name: &str) -> crate::theme::GridRow {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::BAR_HEIGHT), Sense::hover());
        let row = SettingsGrid::of(ui.ctx()).row(rect.shrink2(Vec2::new(size::INSET, 0.0)));
        ui.painter().text(row.label.left_center(), egui::Align2::LEFT_CENTER, name, crate::fonts::bold_id(typeface::BASE), p.ink);
        row
    }

    /// The Spline group: the group of fits mixed, "Degree 3, 2 sections,
    /// 14 airfoils".
    fn mix_spline_group(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let head = Self::mix_group_head(ui, &p, i18n::s("mixing-label-spline"));
        let groups = self.mix_groups();
        let items: Vec<String> = groups.iter().map(|&(g, n)| self.group_words("mixing-group", g, &[("airfoils", n.into())])).collect();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::CONTROL_HEIGHT), Sense::hover());
        let control = Rect::from_x_y_ranges(head.label.left()..=head.control.right(), rect.y_range());
        let current = self.mix_group();
        let mut selected = groups.iter().position(|(g, _)| Some(*g) == current).unwrap_or(0);
        let none = [i18n::s("mixing-group-none")];
        let refs: Vec<&str> = if items.is_empty() { none.to_vec() } else { items.iter().map(String::as_str).collect() };
        let enabled = !groups.is_empty();
        let changed = crate::sidebar::place(ui, control, "mix_group", |ui| {
            ui.add_enabled_ui(enabled, |ui| {
                widgets::named_combo(ui, &p, "mix_group", i18n::s("mixing-group-name"), &mut selected, &refs, control.width(), i18n::s("mixing-group-tip"))
            })
            .inner
        });
        if changed {
            if let Some(&(g, _)) = groups.get(selected) {
                self.set_mix_group(g);
            }
        }
        ui.add_space(size::INSET);
    }

    /// The Mix group: what is measured of the mix.
    fn mix_facts_group(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let head = Self::mix_group_head(ui, &p, i18n::s("mixing-label-mix"));
        let facts = match self.current_mix() {
            Some(Ok(mix)) => Some(mix.facts.clone()),
            _ => None,
        };
        let Some(facts) = facts else {
            let galley = crate::sidebar::wrapped(ui, i18n::s("mixing-facts-none"), head.control.right() - head.label.left(), 2, p.pencil);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), galley.size().y), Sense::hover());
            ui.painter().galley(egui::pos2(head.label.left(), rect.top()), galley, p.pencil);
            ui.add_space(size::INSET);
            return;
        };
        let at_chord = |v: f64, x: f64| i18n::tf("plots-at-chord", &[("value", number(100.0 * v, ".1f").into()), ("x", number(100.0 * x, ".1f").into())]);
        let mut rows: Vec<(String, String)> = Vec::new();
        if let Some((t, x)) = facts.thickness {
            rows.push((i18n::t("plots-fact-max-thickness"), at_chord(t, x)));
        }
        if let Some((c, x)) = facts.camber {
            rows.push((i18n::t("plots-fact-max-camber"), at_chord(c, x)));
        }
        if let Some(r) = facts.leading_edge_radius {
            rows.push((i18n::t("plots-fact-leading-edge-radius"), number(r, ".6g")));
        }
        if let Some(a) = facts.tangent_angle {
            rows.push((i18n::t("mixing-fact-tangent-angle"), number(a, ".2e") + "°"));
        }
        if let Some(j) = facts.curvature_jump {
            rows.push((i18n::t("mixing-fact-curvature-jump"), number(j, ".2e")));
        }
        let base = egui::FontId::proportional(typeface::BASE);
        for (label, value) in rows {
            let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::ROW_HEIGHT), Sense::hover());
            let left = head.label.left();
            let right = head.control.right();
            let value_width = crate::fonts::layout_width(ui, &value, &base);
            let mut job = egui::text::LayoutJob::simple_singleline(label.clone(), base.clone(), p.pencil);
            job.wrap = egui::text::TextWrapping::truncate_at_width((right - left - value_width - size::LABEL_GAP).max(0.0));
            let galley = ui.painter().layout_job(job);
            ui.painter().galley(egui::pos2(left, rect.center().y - galley.size().y / 2.0), galley, p.pencil);
            ui.painter().text(egui::pos2(right, rect.center().y), egui::Align2::RIGHT_CENTER, &value, base.clone(), p.ink);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{label} {value}")));
        }
        ui.add_space(size::INSET);
    }

    /// The column's bottom area: what Add to project does, or why it is
    /// not available, then the button, the column's last control.
    fn mix_area(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        ui.spacing_mut().item_spacing.y = 0.0;
        let reach = ui.available_width() - size::CONTROL_GAP - size::CONTROL_HEIGHT;
        let why = self.mix_why_not();
        let plan = match &why {
            Some(why) => why.clone(),
            None => i18n::t("mixing-plan"),
        };
        let galley = crate::sidebar::wrapped(ui, &plan, reach, size::PLAN_LINES, p.pencil);
        ui.add(egui::Label::new(galley).selectable(false)).on_hover_text(&plan);
        ui.add_space(size::CELL_PADDING);
        let tip = why.clone().unwrap_or_else(|| i18n::t("mixing-add-to-project-tip"));
        let response = widgets::primary_button(ui, &p, i18n::s("mixing-add-to-project"), reach, why.is_none());
        if response.on_hover_text(tip).clicked() {
            self.add_mix_to_project();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The mode is kept by its name; anything else is Fitting.
    #[test]
    fn the_mode_is_kept_by_name() {
        for mode in Mode::ALL {
            assert_eq!(Mode::from_value(mode.value()), mode);
        }
        assert_eq!(Mode::from_value(""), Mode::Fitting);
    }

    /// The weights of the airfoils mixed add up to 1 and keep two
    /// unlocked; the one left keeps the whole.
    #[test]
    fn the_weights_mixed_are_settled() {
        let chosen = |w: f64, locked: bool| Chosen { airfoil: AirfoilKey(0), name: String::new(), run: None, weight: w, locked };
        let mut c = vec![chosen(0.5, true), chosen(0.2, false), chosen(0.3, false)];
        // The third is left out: the second takes what the lock leaves,
        // and with one unlocked left the lock goes.
        settle_weights(&mut c, &[0, 1]);
        assert_eq!((c[0].locked, c[1].locked), (false, false));
        assert!((c[0].weight + c[1].weight - 1.0).abs() < 1e-15, "{c:?}");
        assert_eq!(c[2].weight, 0.3, "the one left out keeps its weight");
        settle_weights(&mut c, &[2]);
        assert_eq!(c[2].weight, 1.0);
    }
}
