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
//! A stored mix can be adjusted (Runs > Adjust mix): its sources, weights
//! and locks come back into the view, and Update mix stores the mix over
//! it in place. Every change of the mix the user makes is a step of the
//! mix's own undo history ([`MixState`]'s), which Edit > Undo and Redo
//! take in Mixing.
//!
//! This module holds the state, its rules and the mix column; the sheet is
//! in [`crate::mix_sheet`].

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{self, Rect, Sense, Ui, Vec2};
use spline_airfoil_designer::analysis::jump_text;
use spline_airfoil_designer::formatting::number;
use spline_airfoil_designer::geometry::AirfoilData;
use spline_airfoil_designer::mixing::{self as core, MixGroup, SourceFit};
use spline_airfoil_designer::models::FitResult;
use spline_airfoil_designer::project::{AirfoilKey, MixSource, Run, StoreStep};
use spline_airfoil_designer::BSpline;
use web_time::Instant;

use crate::app::App;
use crate::explorer::Row;
use crate::history::History;
use crate::i18n;
use crate::radar;
use crate::theme::{size, typeface, Glyph, Palette, SettingsGrid};
use crate::widgets;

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
    /// Its weight and lock as the user set them. The mix takes them
    /// settled ([`App::mix_weights`]): the weights of the airfoils that
    /// have a fit of the group brought to a sum of 1, two of them
    /// unlocked; one without a fit keeps its own, left out. So looking at
    /// another group, which leaves other airfoils out, changes nothing.
    pub weight: f64,
    pub locked: bool,
    /// The run a stored mix being adjusted named for it, which is gone:
    /// its newest fit of the group is mixed in its place, and a notice
    /// says so until another fit is chosen or the mix is stored.
    pub gone: Option<u32>,
}

/// A stored mix being adjusted (Runs > Adjust mix): its run and airfoil,
/// which Update mix replaces in place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Adjusting {
    pub run: u32,
    pub airfoil: AirfoilKey,
}

/// How a mix that would be lost with the project is kept
/// ([`App::mix_to_keep`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KeepMix {
    /// Added as an airfoil of its own (Add to project).
    Add,
    /// Stored over the stored mix being adjusted, this run (Update mix).
    Update(u32),
}

/// The mix as the project last held it: added, updated, or opened with
/// Adjust mix. While the project holds that stored mix and the user
/// changed nothing since, there is nothing of theirs to lose, also where
/// the mix is another now: a source fitted again, or one gone, whose
/// airfoil's newest fit is mixed in its place.
struct Kept {
    /// The stored mix: its run, its sources and its airfoil's name.
    run: u32,
    sources: Option<Vec<MixSource>>,
    airfoil: String,
    /// What the user had set then.
    mix: Snapshot,
    name: String,
}

/// What a step of the mix's undo history keeps.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    chosen: Vec<Chosen>,
    group: Option<MixGroup>,
    adjusting: Option<Adjusting>,
    missing: Vec<MixSource>,
    /// Which mix it is ([`MixState::names`]): a new one with each Adjust
    /// mix and Mix selected airfoils, so a step put back has its name.
    named: usize,
    /// How many of [`MixState::stores`] were taken: the step from a state
    /// to one of another count is the mix stored between them.
    stored: usize,
}

/// The mix's undo history: a step each change the user makes (a drag of
/// the chart one step), the program's changes (an airfoil gone from the
/// project, the weights settled) taken into the current step quietly.
pub struct MixHistory(History<Snapshot>);

impl Default for MixHistory {
    fn default() -> Self {
        MixHistory(History::new(Snapshot::default()))
    }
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
pub struct MixState {
    pub chosen: Vec<Chosen>,
    /// The group the user chose; none, or one no fit has any more: the
    /// group with the most airfoils ([`App::mix_group`]).
    pub group: Option<MixGroup>,
    /// The stored mix being adjusted, if one is.
    pub adjusting: Option<Adjusting>,
    /// The sources of the stored mix being adjusted whose airfoil the
    /// project no longer holds: listed, left out of the mix.
    pub missing: Vec<MixSource>,
    /// The undo history of the mix.
    pub history: MixHistory,
    /// The Add airfoil list's search.
    pub search: String,
    /// The name the user typed for the mix; empty, the name blended from
    /// its airfoils' names ([`App::mix_name`]). Not a step of the mix's
    /// history (the field has its own), but a mix's own: Adjust mix and
    /// Mix selected airfoils start another mix, with its name, and a step
    /// of the history put back brings back the name of its mix.
    pub name: String,
    /// The mix whose name [`Self::name`] is (a step's `named`).
    named: usize,
    /// The names of the other mixes of the history, by their `named`
    /// (the current one's is [`Self::name`]).
    names: Vec<String>,
    /// The mixes stored in the project (Add to project, Update mix) by
    /// steps of the history, in their order, to take back and again.
    stores: Vec<StoreStep>,
    /// How many of them the mix as it is has behind it (a step's `stored`).
    stored: usize,
    /// The chosen airfoil whose row, spoke or source line is under the
    /// pointer (as last drawn): its row has the hover fill, its spoke and
    /// its source on the plot show in ink.
    pub hovered: Option<usize>,
    /// The chosen airfoil under the pointer this frame, as the column, the
    /// sheet and the table find it ([`Self::hovered`] next frame).
    pub(crate) hover_now: Option<usize>,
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
    /// This frame's drag of the chart ([`Gesture`]).
    pub gesture: Gesture,
    /// The mix changed this frame by a step of its own: an airfoil added
    /// or removed, a lock, equal weights, a fit or the group chosen, a
    /// weight typed. A drag of the chart is [`Self::gesture`].
    pub changed: bool,
    /// The profile of the mix: the Fitting view's profile, its own view,
    /// the mix as its curve and the fits mixed as its compared lines.
    pub plot: crate::plots::MainPlot,
    /// What the plot shows: the mix's key, the sources' as drawn (with
    /// the density they were sampled at and their names), and the
    /// sources' key the view was fitted to.
    plotted: (u64, u64, u64),
    /// Where the mix column was on the last frame.
    pub column_rect: Option<Rect>,
    /// The height the chart may take in the mix column: what the column
    /// leaves beside its other groups (as of the last frame), so it does
    /// not scroll while the chart can be smaller.
    chart_room: Option<f32>,
    /// Where the chart was laid out and what it drew there, the last
    /// frame (the tests read it).
    pub chart_rects: Option<(Rect, Rect)>,
    index: Option<Index>,
    live: Option<Live>,
    /// The shapes measured of the fits mixed ([`App::mixed_shape`]), by
    /// run, each with the curves on their chord it was measured of (a run
    /// fitted again under its number may have others).
    shapes: HashMap<u32, (Vec<BSpline>, Shape)>,
    /// Why Update mix is refused, as of a stamp, the run adjusted, the
    /// sources and the language ([`App::update_why_not`]).
    refusal: Option<(Refusal, Option<String>)>,
    /// What Add to project would store the mix as, for a stamp, the mix's
    /// name and its key ([`App::mix_place`]).
    place: Option<((u64, String, u64), (String, Option<u32>))>,
    /// The mix as the project last held it.
    kept: Option<Kept>,
    /// How the mix is kept ([`App::mix_to_keep`]), for a stamp, the mix,
    /// its name and whether a fit ran.
    keep: Option<((u64, Snapshot, String, bool), Option<KeepMix>)>,
    /// The rows of the Add airfoil list for a search: the project's stamp,
    /// the search and the group they were found for, and the airfoils'
    /// places in the project.
    pub(crate) found: Option<(u64, String, Option<MixGroup>, Vec<usize>)>,
}

impl Default for MixState {
    fn default() -> Self {
        MixState {
            chosen: vec![],
            group: None,
            adjusting: None,
            missing: vec![],
            history: MixHistory::default(),
            search: String::new(),
            name: String::new(),
            named: 0,
            names: vec![String::new()],
            stores: vec![],
            stored: 0,
            hovered: None,
            hover_now: None,
            lit_spoke: None,
            add_button: None,
            add_from_invitation: false,
            add_anchor: None,
            gesture: Gesture::default(),
            changed: false,
            plot: crate::plots::MainPlot::of_sources("mix_plot"),
            plotted: (0, 0, 0),
            column_rect: None,
            chart_room: None,
            chart_rects: None,
            index: None,
            live: None,
            shapes: HashMap::new(),
            refusal: None,
            place: None,
            kept: None,
            keep: None,
            found: None,
        }
    }
}

/// What Update mix's refusal was found for: the project's stamp, the run
/// adjusted, the sources mixed and the language it is said in.
type Refusal = (u64, u32, Vec<MixSource>, spline_airfoil_designer::i18n::Locale);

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
        type Aged = (MixGroup, u32, (Option<i64>, bool, u32));
        let mut fits: HashMap<AirfoilKey, Vec<Aged>> = HashMap::new();
        if let Some(file) = projects.file.as_ref() {
            for run in &file.runs {
                fits.entry(run.airfoil).or_default().push((MixGroup::of(&run.result), run.number, core::age(run, file)));
            }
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

/// What the table says of a fit mixed, in chords (none where it cannot
/// be measured): its max thickness and max camber with where they are,
/// and its leading-edge radius (0: sharp).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Shape {
    pub thickness: Option<(f64, f64)>,
    pub camber: Option<(f64, f64)>,
    pub radius: Option<f64>,
}

/// The mix of the chosen airfoils' fits.
pub struct Mix {
    /// The mixed fit ([`core::mix`]).
    pub fit: FitResult,
    pub curves: Vec<BSpline>,
    /// The fits mixed, each as it lies in the project
    /// ([`core::as_it_lies`]), in the order of the mix.
    pub sources: Vec<Vec<BSpline>>,
    /// A number no other `sources` had: the plot samples them again only
    /// when it changes.
    pub sources_key: u64,
    /// The runs mixed, as the project held them.
    pub runs: Vec<Arc<Run>>,
    pub facts: Facts,
    /// Whether each fit mixed lies in the project neither on unit chord
    /// nor aligned ([`off_unit_chord`]).
    pub off_chord: Vec<bool>,
    /// Whether each fit mixed is joined so that the mix keeps it
    /// ([`core::keeps_continuity`]).
    pub keeps: Vec<bool>,
    /// A number no other mix had: the plot shows it anew only when it
    /// changes.
    pub key: u64,
}

/// The points a section of the mix is sampled at for its chord line.
const OUTLINE_SAMPLES: usize = 200;

/// A number no earlier call returned, for [`Mix::sources_key`] and
/// [`Mix::key`].
fn next_sources_key() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Whether two runs have the same curve in the same place: a run fitted
/// again under its number (the same settings) may have another, and one
/// aligned lies elsewhere.
fn same_curve(a: &Run, b: &Run) -> bool {
    a.transform == b.transform
        && a.result.section_control_points == b.result.section_control_points
        && a.result.section_knots == b.result.section_knots
}

/// What the column's Mix group says of the mix.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facts {
    /// Max thickness and camber with where they are, in chords.
    pub thickness: Option<(f64, f64)>,
    pub camber: Option<(f64, f64)>,
    /// The leading edge's radius in chords; 0, a sharp one.
    pub leading_edge_radius: Option<f64>,
    /// The continuity the mix has at its junctions
    /// ([`core::continuity_of`]), one where all have it; none with one
    /// section.
    pub continuity: Vec<String>,
    /// The largest tangent angle at a junction, in degrees, and the
    /// largest jump of the curvature, times the chord, 0 where rounding is
    /// all there is ([`diagnostics::resolved_junctions`], as the report's);
    /// none with one section.
    ///
    /// [`diagnostics::resolved_junctions`]: spline_airfoil_designer::bspline_varpro::diagnostics::resolved_junctions
    pub tangent_angle: Option<f64>,
    pub curvature_jump: Option<f64>,
}

/// The length of the chord of `curves`, which lie as the project has them
/// (1 without a chord): what makes a measure of theirs one in chords.
fn chord_length(curves: &[BSpline]) -> f64 {
    spline_airfoil_designer::geometry::Chord::of_curves(curves).map_or(1.0, |c| c.length())
}

impl Facts {
    pub fn of(curves: &[BSpline]) -> Facts {
        use spline_airfoil_designer::bspline_varpro::{airfoil, diagnostics};
        let shape = airfoil::thickness_and_camber(curves).ok();
        let chord = chord_length(curves);
        let radius = airfoil::leading_edge_radius(curves) / chord;
        let junctions = diagnostics::resolved_junctions(curves);
        let largest = |f: fn(&diagnostics::JunctionMeasure) -> f64| junctions.iter().map(f).filter(|v| v.is_finite()).reduce(f64::max);
        let mut continuity = core::continuity_of(curves);
        if continuity.iter().all(|c| *c == continuity[0]) {
            continuity.truncate(1);
        }
        Facts {
            continuity,
            thickness: shape.as_ref().map(|s| (s.max_thickness, s.max_thickness_x)),
            camber: shape.as_ref().map(|s| (s.max_camber, s.max_camber_x)),
            leading_edge_radius: Some(radius).filter(|r| r.is_finite()),
            tangent_angle: largest(|j| j.tangent_angle.to_degrees()),
            curvature_jump: largest(|j| j.curvature_jump).map(|jump| jump * chord),
        }
    }
}

/// The shape of `run`, whose curves as they lie are `placed`. The
/// thickness and the camber are its report's where it has them (they are
/// along the chord wherever the curves lie, and take the longest to
/// measure), else measured.
fn shape_of(run: &Run, placed: &[BSpline]) -> Shape {
    use spline_airfoil_designer::{analysis::airfoil_shape, bspline_varpro::airfoil::leading_edge_radius};
    let shape = run.result.report.as_ref().and_then(|r| r.shape).or_else(|| airfoil_shape(placed));
    Shape {
        thickness: shape.map(|s| (s.max_thickness, s.max_thickness_x)),
        camber: shape.map(|s| (s.max_camber, s.max_camber_x)),
        radius: Some(leading_edge_radius(placed) / chord_length(placed)).filter(|r| r.is_finite()),
    }
}

/// The shape of `run`, kept in `shapes` while it has the same curves; none
/// where it is not measured yet and no time is `left` this frame.
fn measured(shapes: &mut HashMap<u32, (Vec<BSpline>, Shape)>, run: &Run, placed: &[BSpline], left: &mut Duration) -> Option<Shape> {
    if let Some((of, shape)) = shapes.get(&run.number) {
        if of == placed {
            return Some(*shape);
        }
    }
    if left.is_zero() {
        return None;
    }
    let start = Instant::now();
    let shape = shape_of(run, placed);
    *left = left.saturating_sub(start.elapsed());
    shapes.insert(run.number, (placed.to_vec(), shape));
    Some(shape)
}

/// Whether `run` is of an airfoil whose points lie off unit chord (the
/// rule the profile's axes say x/c by, [`ChordFrame::at_unit_chord`]), and
/// is not aligned either: the mix takes it as it lies, so it must be
/// aligned to mix with airfoils at unit chord.
fn off_unit_chord(file: &spline_airfoil_designer::project::ProjectFile, run: &Run) -> bool {
    use spline_airfoil_designer::geometry::ChordFrame;
    run.transform.is_none() && file.airfoil(run.airfoil).is_some_and(|a| !ChordFrame::at_unit_chord(&a.outline.coordinates))
}

/// A leading-edge radius in chords, in `format`; 0 is a sharp one.
pub(crate) fn radius_text(radius: f64, format: &str) -> String {
    if radius == 0.0 {
        i18n::t("mixing-radius-sharp")
    } else {
        number(radius, format)
    }
}

/// The weights and locks the mix takes of the airfoils at `active`
/// (places in `chosen`, the airfoils mixed): theirs brought to the rules,
/// a sum of 1 ([`radar::settle`]) and at least two unlocked where there
/// are two (where fewer would be, all are unlocked; one alone is
/// unlocked). Settled in a copy: what the user set stays as it is while
/// airfoils are left out, and comes back with them.
fn weights_of(chosen: &[Chosen], active: &[usize]) -> (Vec<f64>, Vec<bool>) {
    let mut w: Vec<f64> = active.iter().map(|&i| chosen[i].weight).collect();
    let mut l: Vec<bool> = active.iter().map(|&i| chosen[i].locked).collect();
    if l.len() >= 2 && l.iter().filter(|x| !**x).count() < 2 {
        l.iter_mut().for_each(|x| *x = false);
    } else if l.len() == 1 {
        l[0] = false;
    }
    let sum: f64 = w.iter().sum();
    if !w.is_empty() && ((sum - 1.0).abs() > 1e-12 || w.iter().any(|v| !v.is_finite() || *v < 0.0)) {
        radar::settle(&mut w, &l);
    }
    (w, l)
}

/// Writes `weights` and `locked` back to the airfoils at `active`.
fn write_back(chosen: &mut [Chosen], active: &[usize], weights: &[f64], locked: &[bool]) {
    for (k, &i) in active.iter().enumerate() {
        chosen[i].weight = weights[k];
        chosen[i].locked = locked[k];
    }
}

/// A step of the mix from `from` to `to` in words, as Edit > Undo and Redo
/// name it: an airfoil added or removed, a stored mix opened, the
/// airfoils mixed, the group, a fit, a lock, the weights.
fn mix_step_words(from: &Snapshot, to: &Snapshot) -> String {
    let keys = |s: &Snapshot| s.chosen.iter().map(|c| c.airfoil).collect::<Vec<_>>();
    let (a, b) = (keys(from), keys(to));
    if to.named != from.named && b.is_empty() && to.missing.is_empty() {
        return i18n::t("mixing-step-new");
    }
    let name = |s: &Snapshot, key: AirfoilKey| s.chosen.iter().find(|c| c.airfoil == key).map(|c| c.name.clone()).unwrap_or_default();
    if a != b {
        let added: Vec<AirfoilKey> = b.iter().copied().filter(|k| !a.contains(k)).collect();
        let removed: Vec<AirfoilKey> = a.iter().copied().filter(|k| !b.contains(k)).collect();
        return match (added.as_slice(), removed.as_slice()) {
            ([one], []) => i18n::tf("mixing-step-add", &[("name", name(to, *one).into())]),
            ([], [one]) => i18n::tf("mixing-step-remove", &[("name", name(from, *one).into())]),
            ([], several) if !several.is_empty() => i18n::tf("mixing-step-remove-several", &[("count", several.len().into())]),
            // The same airfoils in another order, or others: mixed anew.
            _ => match to.adjusting.filter(|_| to.adjusting != from.adjusting) {
                Some(adjusting) => i18n::tf("mixing-step-adjust", &[("run", adjusting.run.into())]),
                None => i18n::t("mixing-step-airfoils"),
            },
        };
    }
    if to.adjusting != from.adjusting {
        return match to.adjusting {
            Some(adjusting) => i18n::tf("mixing-step-adjust", &[("run", adjusting.run.into())]),
            None => i18n::t("mixing-step-stop-adjusting"),
        };
    }
    if to.group != from.group {
        return i18n::t("mixing-step-group");
    }
    if to.missing.len() < from.missing.len() {
        return i18n::tf("mixing-step-remove-several", &[("count", (from.missing.len() - to.missing.len()).into())]);
    }
    let pairs = || from.chosen.iter().zip(&to.chosen);
    if let Some((_, c)) = pairs().find(|(x, y)| x.run != y.run) {
        return i18n::tf("mixing-step-fit", &[("name", c.name.as_str().into())]);
    }
    if let Some((_, c)) = pairs().find(|(x, y)| x.locked != y.locked) {
        let id = if c.locked { "mixing-step-lock" } else { "mixing-step-unlock" };
        return i18n::tf(id, &[("name", c.name.as_str().into())]);
    }
    if pairs().any(|(x, y)| x.weight != y.weight) {
        return i18n::t("mixing-step-weights");
    }
    // The same airfoils mixed again as another mix (its name anew).
    if to.named != from.named {
        return match to.adjusting {
            Some(adjusting) => i18n::tf("mixing-step-adjust", &[("run", adjusting.run.into())]),
            None => i18n::t("mixing-step-airfoils"),
        };
    }
    String::new()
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
    /// (the newest of the group takes their place), a stored mix adjusted
    /// that is gone no longer adjusted (with the notes of what it named).
    pub fn refresh_mix(&mut self) {
        let stamp = self.projects.stamp;
        if self.mix.index.as_ref().is_none_or(|i| i.stamp != stamp) {
            self.mix.index = Some(Index::of(&self.projects));
            let projects = &self.projects;
            let held = |c: &Chosen| projects.airfoil_arc(c.airfoil).is_some_and(|a| a.outline.display_name() == c.name);
            let up_to_date = |chosen: &mut Vec<Chosen>| {
                chosen.retain(held);
                for c in chosen {
                    if c.run.is_some_and(|n| projects.run_arc(n).is_none_or(|r| r.airfoil != c.airfoil)) {
                        c.run = None;
                    }
                }
            };
            let before = self.mix.chosen.len();
            up_to_date(&mut self.mix.chosen);
            if self.mix.chosen.len() != before {
                self.mix.hovered = None;
            }
            // What the program changes is no change of the user's.
            if let Some(kept) = &mut self.mix.kept {
                up_to_date(&mut kept.mix.chosen);
            }
            // The stored mix being adjusted, deleted or refitted, is no
            // longer one to update, nor what it named to note.
            if let Some(a) = self.mix.adjusting {
                if projects.run_arc(a.run).is_none_or(|r| !r.is_mix() || r.airfoil != a.airfoil) {
                    self.end_adjusting();
                }
            }
        }
    }

    /// Nothing is adjusted any more: the stored mix's sources whose
    /// airfoil is gone, and the notes of its fits gone, go with it.
    fn end_adjusting(&mut self) {
        self.mix.adjusting = None;
        self.mix.missing.clear();
        for c in &mut self.mix.chosen {
            c.gone = None;
        }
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

    /// The airfoils mixed ([`Self::mix_active`]: their places and fits),
    /// each with the weight and lock the mix takes: the user's settled
    /// ([`weights_of`]), which the chart and the rows show.
    pub fn mix_weights(&self) -> Vec<(usize, u32, f64, bool)> {
        let active = self.mix_active();
        let places: Vec<usize> = active.iter().map(|&(i, _)| i).collect();
        let (w, l) = weights_of(&self.mix.chosen, &places);
        active.into_iter().zip(w.into_iter().zip(l)).map(|((i, n), (w, l))| (i, n, w, l)).collect()
    }

    /// The chosen airfoils without a fit of the group, left out of the mix.
    pub fn mix_unfitted(&self) -> Vec<usize> {
        (0..self.mix.chosen.len()).filter(|&i| self.mix_fit(i).is_none()).collect()
    }

    /// The current mix: its fit, the sources as they lie, the facts.
    /// Computed again only when its runs or weights change. None without
    /// an airfoil to mix; the error where the fits do not mix.
    pub fn current_mix(&mut self) -> Option<Result<&Mix, &str>> {
        let mixed = self.mix_weights();
        if mixed.is_empty() {
            self.mix.live = None;
            return None;
        }
        let stamp = self.projects.stamp;
        let from: Vec<(u32, u64)> = mixed.iter().map(|&(_, n, w, _)| (n, w.to_bits())).collect();
        if self.mix.live.as_ref().is_none_or(|l| l.stamp != stamp || l.from != from) {
            let _s = crate::perf::span("mix");
            let runs: Vec<Arc<Run>> = mixed.iter().filter_map(|&(_, n, _, _)| self.projects.run_arc(n).cloned()).collect();
            let off_chord = match self.projects.file.as_ref() {
                Some(file) => runs.iter().map(|r| off_unit_chord(file, r)).collect(),
                None => vec![],
            };
            let mix = if runs.len() != mixed.len() {
                Err(String::new())
            } else {
                // The sources' curves are kept while the same curves are
                // mixed in the same places: a run fitted again under its
                // number, or aligned, is another.
                let same = |m: &Mix| m.runs.len() == runs.len() && m.runs.iter().zip(&runs).all(|(a, b)| Arc::ptr_eq(a, b) || same_curve(a, b));
                let kept = self.mix.live.take().and_then(|l| l.mix.ok()).filter(same).map(|m| (m.sources, m.sources_key));
                let (sources, sources_key) = match kept {
                    Some(kept) => kept,
                    None => (runs.iter().map(|r| core::as_it_lies(r)).collect::<Vec<_>>(), next_sources_key()),
                };
                let weights: Vec<f64> = mixed.iter().map(|m| m.2).collect();
                let keeps = runs.iter().map(|r| core::keeps_continuity(r)).collect();
                core::mix_chains(&sources, &weights).map(|fit| {
                    let curves = fit.curves();
                    let facts = Facts::of(&curves);
                    Mix { fit, curves, sources, sources_key, runs, facts, off_chord, keeps, key: next_sources_key() }
                })
                .map_err(|e| e.to_string())
            };
            self.mix.live = Some(Live { stamp, from, mix });
        }
        self.mix.live.as_ref().map(|l| l.mix.as_ref().map_err(String::as_str))
    }

    /// The shape of fit `k` of the current mix. It is
    /// measured once, and only while the time `left` this frame is not
    /// used up (a fit takes some 15 ms, so the fits of a large mix would
    /// hold the window for seconds); none, not measured yet.
    pub(crate) fn mixed_shape(&mut self, k: usize, left: &mut Duration) -> Option<Shape> {
        let MixState { live, shapes, .. } = &mut self.mix;
        let mix = live.as_ref()?.mix.as_ref().ok()?;
        let (run, placed) = (mix.runs.get(k)?, mix.sources.get(k)?);
        measured(shapes, run, placed, left)
    }

    /// The shape of `run`, a stored mix, as [`Self::mixed_shape`] measures.
    pub(crate) fn run_shape(&mut self, run: &Run, left: &mut Duration) -> Option<Shape> {
        measured(&mut self.mix.shapes, run, &core::as_it_lies(run), left)
    }

    /// Puts the current mix on its profile: the mix as its curve, the
    /// chord line from its outline, the fits mixed as its compared lines
    /// (each named by its airfoil); only what changed is drawn anew, and
    /// other fits mixed refit the view. The display choices are the
    /// Fitting profile's.
    pub(crate) fn plot_mix(&mut self) {
        self.mix.plot.take_display(&self.main_plot);
        self.current_mix();
        let active = self.mix_active();
        let names: Vec<String> = active.iter().map(|&(i, _)| self.mix.chosen[i].name.clone()).collect();
        let tips: Vec<String> = active
            .iter()
            .zip(&names)
            .map(|(&(i, n), name)| {
                let fit = self.fit_items(i).into_iter().find(|(m, _)| *m == n).map(|(_, t)| t).unwrap_or_default();
                i18n::tf("mixing-source-tip", &[("name", name.as_str().into()), ("fit", fit.into())])
            })
            .collect();
        let MixState { live, plot, plotted, .. } = &mut self.mix;
        let Some(m) = live.as_ref().and_then(|l| l.mix.as_ref().ok()) else {
            if *plotted != (0, 0, 0) {
                *plotted = (0, 0, 0);
                plot.clear_items();
                plot.compared = Default::default();
                plot.set_chord_of(&[]);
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
        if plotted.0 != m.key {
            plot.show_curves(m.curves.clone(), false);
            let outline: Vec<_> = m.curves.iter().flat_map(|c| c.points(&spline_airfoil_designer::bspline_varpro::basis::linspace(0.0, 1.0, OUTLINE_SAMPLES))).collect();
            plot.set_chord_of(&outline);
        }
        if plotted.1 != sources {
            let compared: Vec<crate::plots::ComparedRun> = m
                .sources
                .iter()
                .zip(names.iter().zip(&tips))
                .map(|(s, (name, tip))| crate::plots::ComparedRun::of(name.clone(), tip.clone(), s.clone(), &[], density))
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

    /// The name the mix's airfoils blend into by their weights
    /// ([`core::blend_name`]): empty without an airfoil mixed.
    pub fn blended_mix_name(&self) -> String {
        let mixed = self.mix_weights();
        let names: Vec<&str> = mixed.iter().map(|m| self.mix.chosen[m.0].name.as_str()).collect();
        let weights: Vec<f64> = mixed.iter().map(|m| m.2).collect();
        core::blend_name(&names, &weights)
    }

    /// The name of the mix: the one the user typed, else the one its
    /// airfoils' names blend into by their weights; "New mix" without
    /// either.
    pub fn mix_name(&self) -> String {
        let typed = self.mix.name.trim();
        if !typed.is_empty() {
            return typed.to_string();
        }
        let blended = self.blended_mix_name();
        if blended.is_empty() {
            i18n::t("mixing-title-empty")
        } else {
            blended
        }
    }

    /// What the mix is made of, as the title's tooltip says it: "naca2412
    /// 0.60, naca0012 0.40" (the airfoils mixed with their weights).
    pub fn mix_composition(&self) -> String {
        self.mix_weights()
            .iter()
            .map(|&(i, _, weight, _)| i18n::tf("mixing-composition-part", &[("name", self.mix.chosen[i].name.as_str().into()), ("weight", number(weight, ".2f").into())]))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Why Add to project is not available: a fit running, no project,
    /// fewer than two airfoils with a fit of the group, or a mix that
    /// failed.
    pub fn mix_why_not(&mut self) -> Option<String> {
        if self.fitting() {
            return Some(crate::app::busy().to_string());
        }
        self.no_mix_why()
    }

    /// Why there is no mix to store ([`Self::mix_why_not`]), a running fit
    /// aside.
    fn no_mix_why(&mut self) -> Option<String> {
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

    /// The mix's sources as a stored mix names them: the airfoils mixed,
    /// each with its run, name, weight and lock.
    pub fn mix_sources(&self) -> Vec<MixSource> {
        self.mix_weights()
            .into_iter()
            .map(|(i, run, weight, locked)| MixSource { run: Some(run), name: self.mix.chosen[i].name.clone(), weight, locked })
            .collect()
    }

    /// The names the mix may have as an airfoil of the project, the first
    /// that is free its own: [`Self::mix_name`], then numbered ("... (2)").
    fn mix_airfoil_names(&self) -> impl Iterator<Item = String> {
        let base = self.mix_name();
        let numbered = base.clone();
        std::iter::once(base).chain((2..).map(move |k: usize| i18n::tf("mixing-name-numbered", &[("name", numbered.as_str().into()), ("count", k.into())])))
    }

    /// Whether an airfoil of the project but `except` has the name.
    fn airfoil_name_taken(&self, name: &str, except: Option<AirfoilKey>) -> bool {
        self.projects.airfoils().iter().any(|a| Some(a.key) != except && a.outline.display_name() == name)
    }

    /// The name Update mix stores the mix under: `airfoil` is the one it
    /// replaces, whose name it may keep; every other airfoil of a name
    /// takes it, as replacing stores over no other.
    fn mix_update_name(&self, airfoil: AirfoilKey) -> String {
        self.mix_airfoil_names().find(|name| !self.airfoil_name_taken(name, Some(airfoil))).unwrap_or_default()
    }

    /// What Add to project stores the mix as: its name, and the run that
    /// is this mix already, if the project holds it under that name
    /// ([`ProjectFile::held_mix`](spline_airfoil_designer::project::ProjectFile::held_mix):
    /// the same sources, weights and outline, 13.7). An airfoil that has
    /// the name takes it unless it is the one the mix would be stored over,
    /// the one of the same points. Found again only when the project, the
    /// mix or its name changes.
    fn mix_place(&mut self) -> (String, Option<u32>) {
        let base = self.mix_name();
        let mix = match self.current_mix() {
            Some(Ok(mix)) => mix.key,
            _ => return (base, None),
        };
        let key = (self.projects.stamp, base, mix);
        if let Some((k, place)) = &self.mix.place {
            if *k == key {
                return place.clone();
            }
        }
        let mut stored = None;
        let mut place = (key.1.clone(), None);
        for name in self.mix_airfoil_names() {
            place = (name, None);
            if !self.airfoil_name_taken(&place.0, None) {
                break;
            }
            // The same mix but for its name under each of them.
            if stored.is_none() {
                stored = self.stored_mix(&key.1).ok();
            }
            let (Some((outline, run)), Some(file)) = (stored.as_mut(), self.projects.file.as_ref()) else { break };
            outline.name = place.0.clone();
            if file.held_airfoil(outline).is_some() {
                place.1 = file.held_mix(outline, run);
                break;
            }
        }
        self.mix.place = Some((key, place.clone()));
        place
    }

    /// The run of the project that is this mix already: the stored mix
    /// being adjusted while nothing of it is changed (its locks and its
    /// name too), or the one Add to project would add again.
    pub fn mix_in_project(&mut self) -> Option<u32> {
        let unchanged = self.mix.adjusting.filter(|&a| self.mix_unchanged(a));
        unchanged.map(|a| a.run).or_else(|| self.mix_place().1)
    }

    /// Whether the mix is the stored one being adjusted as the project has
    /// it, so Update mix would change nothing.
    fn mix_unchanged(&mut self, adjusting: Adjusting) -> bool {
        let sources = self.mix_sources();
        let Some(run) = self.projects.run_arc(adjusting.run).cloned() else { return false };
        if run.mix.as_ref() != Some(&sources) || self.mix_update_name(adjusting.airfoil) != self.projects.airfoil_name(adjusting.airfoil) {
            return false;
        }
        // A source fitted again under its number mixes into another curve.
        matches!(self.current_mix(), Some(Ok(mix)) if mix.fit.section_control_points == run.result.section_control_points && mix.fit.section_knots == run.result.section_knots)
    }

    /// The stored mix the sheet shows: the one being adjusted, else the one
    /// the mix is already.
    pub(crate) fn mix_shown(&mut self) -> Option<u32> {
        if let Some(a) = self.mix.adjusting {
            return Some(a.run);
        }
        if self.no_mix_why().is_some() {
            return None;
        }
        self.mix_in_project()
    }

    /// "In the project as run 7, naca2412".
    fn in_project_words(&self, number: u32) -> String {
        let name = self.projects.run(number).map(|r| self.projects.airfoil_name(r.airfoil).to_string()).unwrap_or_default();
        i18n::tf("mixing-in-project", &[("run", number.into()), ("name", name.into())])
    }

    /// Why Add to project (Add as new airfoil) is not available: there is
    /// no mix to store ([`Self::mix_why_not`]), or the project holds it
    /// already.
    pub fn add_why_not(&mut self) -> Option<String> {
        self.mix_why_not().or_else(|| self.mix_place().1.map(|n| self.in_project_words(n)))
    }

    /// Show in project: run `number`, the mix as the project holds it, in
    /// Fitting, its row selected and in view in the log, which is shown
    /// where it was hidden; filters that hide the row are cleared.
    pub fn show_in_project(&mut self, number: u32) {
        if self.fitting() {
            return self.set_status(crate::app::busy());
        }
        let row = crate::explorer::Row::Run(number);
        self.set_mode(Mode::Fitting);
        self.set_explorer_visible(true);
        self.open_to(row);
        if !self.table().order.contains(&row) {
            self.clear_filters();
        }
        self.select_run(row);
        self.explorer.reveal = true;
    }

    /// The mix as Add to project or Update mix stores it ([`core::stored_mix`]),
    /// named `name`.
    fn stored_mix(&mut self, name: &str) -> Result<(spline_airfoil_designer::geometry::Outline, spline_airfoil_designer::project::Run), String> {
        let sources = self.mix_sources();
        match self.current_mix() {
            Some(Ok(mix)) => {
                let fit = mix.fit.clone();
                core::stored_mix(&fit, sources, name, core::OUTLINE_POINTS_PER_SIDE).map_err(|e| e.to_string())
            }
            Some(Err(e)) => Err(e.to_string()),
            None => Err(i18n::t("mixing-needs-two")),
        }
    }

    /// Add to project (Add as new airfoil while a stored mix is being
    /// adjusted): stores the mix as an airfoil of the project, its outline
    /// sampled from the mixed spline, with the mix as its run
    /// ([`core::stored_mix`]); the window stays in Mixing, and a stored
    /// mix being adjusted stays the one Update mix replaces.
    pub fn add_mix_to_project(&mut self) {
        if let Some(why) = self.mix_why_not() {
            self.fail(why);
            return;
        }
        self.store_new_mix();
    }

    /// Adds the mix to the project; whether the project holds it then.
    fn store_new_mix(&mut self) -> bool {
        let (name, held) = self.mix_place();
        if let Some(number) = held {
            self.set_status(self.in_project_words(number));
            return true;
        }
        let added = self.stored_mix(&name).and_then(|(outline, run)| match self.projects.file.as_mut() {
            Some(file) => StoreStep::add(file, outline, run).map_err(|e| e.to_string()),
            None => Err(i18n::t("mixing-why-no-project")),
        });
        match added {
            Ok(step) => {
                let number = step.place().1;
                self.mix_stored(step);
                self.set_status(i18n::tf("mixing-status-added", &[("name", name.into()), ("run", number.into())]));
                true
            }
            Err(e) => {
                self.fail(i18n::tf("mixing-status-failed", &[("error", e.into())]));
                false
            }
        }
    }

    /// Why Update mix is not available: there is no mix to store
    /// ([`Self::mix_why_not`]), the stored mix is this one already, or the
    /// core's reason it cannot be replaced in place (its airfoil has other
    /// runs, 13.7); none while no stored mix is adjusted.
    pub fn update_why_not(&mut self) -> Option<String> {
        let adjusting = self.mix.adjusting?;
        if let Some(why) = self.mix_why_not() {
            return Some(why);
        }
        if self.mix_unchanged(adjusting) {
            return Some(self.in_project_words(adjusting.run));
        }
        self.update_refusal(adjusting)
    }

    /// The core's reason the stored mix cannot be replaced in place.
    fn update_refusal(&mut self, adjusting: Adjusting) -> Option<String> {
        // Found again only when the project, the mix or the language
        // changes: it looks at every run of the project.
        let key: Refusal = (self.projects.stamp, adjusting.run, self.mix_sources(), spline_airfoil_designer::i18n::active());
        if let Some((k, why)) = &self.mix.refusal {
            if *k == key {
                return why.clone();
            }
        }
        let why = self.projects.file.as_ref().and_then(|f| f.mix_update_refusal(key.1, &key.2));
        self.mix.refusal = Some((key, why.clone()));
        why
    }

    /// Update mix: stores the mix over the stored mix being adjusted, its
    /// airfoil's outline and its run replaced in place, keeping the
    /// airfoil and the run's number ([`spline_airfoil_designer::project::ProjectFile::replace_mix`]).
    pub fn update_mix(&mut self) {
        let Some(adjusting) = self.mix.adjusting else { return };
        if self.mix_why_not().is_none() && self.mix_unchanged(adjusting) {
            return self.set_status(self.in_project_words(adjusting.run));
        }
        if let Some(why) = self.update_why_not() {
            self.fail(why);
            return;
        }
        self.store_over(adjusting);
    }

    /// Stores the mix over the stored mix `adjusting`; whether it did.
    fn store_over(&mut self, adjusting: Adjusting) -> bool {
        let name = self.mix_update_name(adjusting.airfoil);
        let updated = self.stored_mix(&name).and_then(|(outline, run)| match self.projects.file.as_mut() {
            Some(file) => StoreStep::update(file, adjusting.run, outline, run).map_err(|e| e.to_string()),
            None => Err(i18n::t("mixing-why-no-project")),
        });
        match updated {
            Ok(step) => {
                let key = step.place().0;
                // What was deleted of the airfoil was fitted to the outline
                // replaced: restored, it would claim the new one.
                for batch in &mut self.projects.deleted {
                    batch.forget_runs_of(key);
                }
                self.projects.deleted.retain(|d| !d.is_empty());
                self.mix_stored(step);
                self.set_status(i18n::tf("mixing-status-updated", &[("name", name.into()), ("run", adjusting.run.into())]));
                true
            }
            Err(e) => {
                self.fail(i18n::tf("mixing-status-not-updated", &[("error", e.into())]));
                false
            }
        }
    }

    /// How the mix is kept where it would be lost with the project (the
    /// window closed, another project opened, a new one): there is a mix
    /// to store, the user made or changed it ([`Kept`]), and the project
    /// does not hold it as it is. A stored mix being adjusted is updated,
    /// its locks too; where it cannot be, or another stored mix is this one
    /// already, as Update mix and Add to project tell it. While a fit runs,
    /// which closing cancels, the mix is added: the stored mix's airfoil
    /// may be the one being fitted. Found again only when the project, the
    /// mix or its name changes, so the browser may ask each frame.
    pub fn mix_to_keep(&mut self) -> Option<KeepMix> {
        if self.projects.file.is_none() || self.mix.chosen.len() < 2 {
            return None;
        }
        self.refresh_mix();
        let fitting = self.fitting();
        if let Some(((stamp, mix, name, fitted), keep)) = &self.mix.keep {
            if *stamp == self.projects.stamp && *fitted == fitting && *name == self.mix.name && self.is_mix(mix) && mix.named == self.mix.named {
                return *keep;
            }
        }
        let keep = self.find_mix_to_keep(fitting);
        self.mix.keep = Some(((self.projects.stamp, self.mix_snapshot(), self.mix.name.clone(), fitting), keep));
        keep
    }

    fn find_mix_to_keep(&mut self, fitting: bool) -> Option<KeepMix> {
        if self.no_mix_why().is_some() || self.mix_untouched() {
            return None;
        }
        let held = self.mix_place().1;
        if let Some(adjusting) = self.mix.adjusting {
            if self.mix_unchanged(adjusting) {
                return None;
            }
            // A lock changed is no other mix to add, but one to update.
            if !fitting && held.is_none_or(|n| n == adjusting.run) && self.update_refusal(adjusting).is_none() {
                return Some(KeepMix::Update(adjusting.run));
            }
        }
        held.is_none().then_some(KeepMix::Add)
    }

    /// The name [`Self::keep_mix`] stores the mix under.
    pub(crate) fn kept_mix_name(&mut self, keep: KeepMix) -> String {
        match (keep, self.mix.adjusting) {
            (KeepMix::Update(_), Some(adjusting)) => self.mix_update_name(adjusting.airfoil),
            _ => self.mix_place().0,
        }
    }

    /// Keeps the mix that would be lost ([`Self::mix_to_keep`]) in the
    /// project; false where that failed, with the error said.
    pub(crate) fn keep_mix(&mut self) -> bool {
        match (self.mix_to_keep(), self.mix.adjusting) {
            (None, _) => true,
            (Some(KeepMix::Update(_)), Some(adjusting)) => self.store_over(adjusting),
            (Some(_), _) => self.store_new_mix(),
        }
    }

    /// Whether the mix is `mix` as the user set it: the airfoils with
    /// their fits, weights and locks, the group and the stored mix
    /// adjusted.
    fn is_mix(&self, mix: &Snapshot) -> bool {
        let set = |c: &Chosen| (c.airfoil, c.run, c.weight.to_bits(), c.locked);
        self.mix.adjusting == mix.adjusting && self.mix.group == mix.group && self.mix.chosen.iter().map(set).eq(mix.chosen.iter().map(set))
    }

    /// Whether the user changed nothing of the mix since the project held
    /// it ([`Kept`]), and it holds that stored mix still.
    fn mix_untouched(&self) -> bool {
        let Some(kept) = &self.mix.kept else { return false };
        let held = self.projects.run_arc(kept.run).is_some_and(|r| r.mix == kept.sources && self.projects.airfoil_name(r.airfoil) == kept.airfoil);
        held && self.mix.name.trim() == kept.name.trim() && self.is_mix(&kept.mix)
    }

    /// The project holds the mix as stored mix `number` from now on
    /// ([`Kept`]).
    fn mix_is_kept(&mut self, number: u32) {
        let Some(run) = self.projects.run_arc(number).cloned() else { return };
        let airfoil = self.projects.airfoil_name(run.airfoil).to_string();
        self.mix.keep = None;
        self.mix.kept = Some(Kept { run: number, sources: run.mix.clone(), airfoil, mix: self.mix_snapshot(), name: self.mix.name.clone() });
    }

    /// What follows a mix stored in the project: the window follows it
    /// ([`Self::mix_run_put`]), and the notes of the mix adjusted are let
    /// go: what it names now is what was stored. One step of the mix's
    /// history, which takes it out of the project again.
    fn mix_stored(&mut self, step: StoreStep) {
        let (key, number) = step.place();
        self.mix_step(|app| {
            app.mix_run_put(key, number);
            for c in &mut app.mix.chosen {
                c.gone = None;
            }
            app.mix.missing.clear();
            app.refresh_mix();
            // Those taken back are gone with the steps after this state.
            app.mix.stores.truncate(app.mix.stored);
            app.mix.stores.push(step);
            app.mix.stored += 1;
        });
        self.mix_is_kept(number);
    }

    /// What follows a mix put in the project as run `number` of airfoil
    /// `key`, as a fit added ([`App::add_run`]): the project modified, the
    /// log following the run, the selection kept to what the project
    /// holds, the run shown again where its airfoil is on screen (its
    /// outline may be new).
    fn mix_run_put(&mut self, key: AirfoilKey, number: u32) {
        self.projects.modified = true;
        self.projects.touch();
        self.explorer.follow.added(number);
        self.retain_selection();
        // (A running fit keeps the screen.)
        if self.projects.of_current(key) && !self.fitting() {
            if let Some(run) = self.projects.run(number).cloned() {
                self.show_run(&run);
            }
        }
        self.explorer.forget_points();
        self.refresh_comparison();
    }

    /// The run Runs > Adjust mix opens: the selected row's (one row
    /// selected) where it is a mix, else the shown run where it is one.
    pub fn mix_run_target(&self) -> Option<u32> {
        let mut selected = self.projects.selected.iter();
        let row = match (selected.next(), selected.next()) {
            (Some(&row), None) => Some(row),
            _ => None,
        };
        let of_row = row.and_then(|r| self.projects.run_of_row(r)).filter(|r| r.is_mix() && r.search.is_none());
        of_row.or_else(|| self.projects.shown().filter(|r| r.is_mix())).map(|r| r.number)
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

    /// Adjust mix: opens stored mix `number` in Mixing, its sources,
    /// weights and locks restored ([`core::resolve_sources`]): a source
    /// whose run is gone takes its airfoil's newest fit of the group (the
    /// notice says so); one whose airfoil is gone is listed, missing, left
    /// out of the mix. Update mix then replaces it in place. One step of
    /// the mix's history.
    pub fn adjust_mix(&mut self, number: u32) {
        let Some(file) = self.projects.file.as_ref() else { return };
        let Some(run) = file.run(number).filter(|r| r.is_mix()).cloned() else {
            return self.set_status(i18n::tf("mixing-not-a-mix", &[("run", number.into())]));
        };
        let sources = run.mix.clone().unwrap_or_default();
        let resolved = core::resolve_sources(file, &run);
        let mut chosen: Vec<Chosen> = Vec::new();
        let mut missing = Vec::new();
        for (source, fit) in sources.iter().zip(resolved) {
            let (airfoil, run, gone) = match fit {
                SourceFit::Run(n) => (file.run(n).map(|r| r.airfoil), Some(n), None),
                SourceFit::Fallback(n) => (file.run(n).map(|r| r.airfoil), None, source.run),
                SourceFit::NoFit(key) => (Some(key), None, None),
                SourceFit::Missing => (None, None, None),
            };
            let Some(airfoil) = airfoil.and_then(|k| file.airfoil(k)) else {
                missing.push(source.clone());
                continue;
            };
            if chosen.iter().any(|c| c.airfoil == airfoil.key) {
                continue;
            }
            let name = airfoil.outline.display_name().to_string();
            chosen.push(Chosen { airfoil: airfoil.key, name, run, weight: source.weight, locked: source.locked, gone });
        }
        let name = file.airfoil(run.airfoil).map(|a| a.outline.display_name().to_string()).unwrap_or_default();
        let lost = self.mix_to_keep().is_some();
        self.mix_step(|app| {
            app.mix.chosen = chosen;
            app.mix.missing = missing;
            app.mix.group = Some(MixGroup::of(&run.result));
            app.mix.adjusting = Some(Adjusting { run: number, airfoil: run.airfoil });
            app.mix.hovered = None;
            // Another mix, its name the user's until they change it: the
            // stored mix's.
            app.another_mix(name.clone());
            app.refresh_mix();
        });
        self.mix_is_kept(number);
        self.set_mode(Mode::Mixing);
        // One the project does not hold was let go: how to get it back.
        let said = if lost { "mixing-status-adjusting-undo" } else { "mixing-status-adjusting" };
        self.set_status(i18n::tf(said, &[("name", name.into()), ("run", number.into())]));
    }

    /// Stop adjusting: the mix stays, as a new one (Add to project adds it
    /// as an airfoil of its own). One step of the mix's history.
    pub fn stop_adjusting(&mut self) {
        if self.mix.adjusting.is_some() {
            self.mix_step(Self::end_adjusting);
        }
    }

    /// Why Mix selected airfoils is not available: nothing selected, or
    /// none of the selected airfoils has a fit.
    pub fn mix_selected_why_not(&mut self) -> Option<String> {
        if self.projects.selected.is_empty() {
            return Some(i18n::t("mixing-select-first"));
        }
        self.refresh_mix();
        let fitted = self.selected_airfoils().into_iter().any(|key| self.mix_index().is_some_and(|i| i.fits.contains_key(&key)));
        (!fitted).then(|| i18n::t("mixing-selected-no-fits"))
    }

    /// Mix selected airfoils: a new mix of the selected rows' airfoils, in
    /// Mixing. The group mixed is the one the most of them have a fit of
    /// (a selected run's airfoil counting its selected runs' groups only),
    /// ties going to the group of the most airfoils of the project. Of
    /// more than 12, those with a fit of the group are taken first, in the
    /// log's order, then the others in theirs; the mix lists them in the
    /// log's order. Each mixes its newest selected run of the group, else
    /// its newest fit of it. Equal weights. One step of the mix's history.
    pub fn mix_selected_airfoils(&mut self) {
        if let Some(why) = self.mix_selected_why_not() {
            return self.set_status(why);
        }
        let selected = self.selected_airfoils();
        let airfoils: Vec<AirfoilKey> = self.airfoils_in_log_order().into_iter().filter(|k| selected.contains(k)).collect();
        // The selected runs (a search's: the fit it ended on) of each
        // airfoil, newest first: found once, however many are selected.
        let mut runs: HashMap<AirfoilKey, Vec<&Run>> = HashMap::new();
        for r in self.projects.selected.iter().filter(|r| !matches!(r, Row::Airfoil(_))).filter_map(|&r| self.projects.run_of_row(r)) {
            runs.entry(r.airfoil).or_default().push(r);
        }
        if let Some(file) = self.projects.file.as_ref() {
            for list in runs.values_mut() {
                list.sort_by_key(|r| std::cmp::Reverse(core::age(r, file)));
            }
        }
        let index = self.mix_index();
        let groups: Vec<Vec<MixGroup>> = airfoils
            .iter()
            .map(|key| {
                let mut own: Vec<MixGroup> = match runs.get(key) {
                    Some(list) => list.iter().map(|r| MixGroup::of(&r.result)).collect(),
                    None => index.and_then(|i| i.fits.get(key)).into_iter().flatten().map(|(g, _)| *g).collect(),
                };
                own.sort();
                own.dedup();
                own
            })
            .collect();
        let mut counts: HashMap<MixGroup, usize> = HashMap::new();
        for g in groups.iter().flatten() {
            *counts.entry(*g).or_default() += 1;
        }
        // The most; the first of them in the project's order.
        let best = counts.values().copied().max().unwrap_or(0);
        let group = self.mix_groups().into_iter().map(|(g, _)| g).find(|g| counts.get(g) == Some(&best));
        // Every one, in the log's order.
        let places: Vec<usize> = (0..airfoils.len()).collect();
        let weight = 1.0 / places.len().max(1) as f64;
        let chosen: Vec<Chosen> = places
            .iter()
            .map(|&k| {
                let key = airfoils[k];
                let run = runs.get(&key).and_then(|list| list.iter().find(|r| Some(MixGroup::of(&r.result)) == group)).map(|r| r.number);
                Chosen { airfoil: key, name: self.projects.airfoil_name(key).to_string(), run, weight, locked: false, gone: None }
            })
            .collect();
        drop(runs);
        let count = chosen.len();
        self.mix_step(|app| {
            app.mix.chosen = chosen;
            app.mix.missing.clear();
            app.mix.adjusting = None;
            app.mix.group = group;
            app.mix.hovered = None;
            // A new mix: its name is blended again.
            app.another_mix(String::new());
            app.refresh_mix();
        });
        self.set_mode(Mode::Mixing);
        self.set_status(i18n::tf("mixing-status-mixing", &[("count", count.into())]));
    }

    /// New mix: lets the mix go and starts another with no airfoils, its
    /// name blended again; the group stays. One step of the mix's history,
    /// so Undo brings the mix back, which the status line says of one the
    /// project does not hold.
    pub fn new_mix(&mut self) {
        let lost = self.mix_to_keep().is_some();
        self.mix_step(|app| {
            app.mix.chosen.clear();
            app.mix.missing.clear();
            app.mix.adjusting = None;
            app.mix.hovered = None;
            app.another_mix(String::new());
            app.refresh_mix();
        });
        self.set_status(i18n::t(if lost { "mixing-status-new-undo" } else { "mixing-status-new" }));
    }

    /// The mix as the File menu's exports write it in Mixing: the stored
    /// mix's fit and outline (as Add to project would store them, named
    /// by the mix) and its junctions' continuity; why not, where there is
    /// no mix to write.
    pub(crate) fn mix_export(&mut self) -> Result<(FitResult, AirfoilData, Option<Vec<String>>), String> {
        if let Some(why) = self.mix_why_not() {
            return Err(why);
        }
        let name = self.mix_name();
        let (outline, run) = self.stored_mix(&name)?;
        let cut = run.cut.as_ref().ok_or_else(|| i18n::t("mixing-needs-two"))?;
        let airfoil = outline.with_cut(cut, run.spline_config.split()).map_err(|e| e.to_string())?;
        let continuity = run.curve_continuity();
        Ok((run.result, airfoil, continuity))
    }

    /// The mix as a step of its history keeps it.
    fn mix_snapshot(&self) -> Snapshot {
        let m = &self.mix;
        Snapshot { chosen: m.chosen.clone(), group: m.group, adjusting: m.adjusting, missing: m.missing.clone(), named: m.named, stored: m.stored }
    }

    /// Starts another mix (Adjust mix, Mix selected airfoils, New mix) named
    /// `name`: the name of the one before is kept for its steps.
    fn another_mix(&mut self, name: String) {
        let m = &mut self.mix;
        m.names[m.named] = std::mem::replace(&mut m.name, name);
        m.named = m.names.len();
        m.names.push(String::new());
    }

    /// Makes mix `named` (a step's) the current one, with its name.
    fn name_of_mix(&mut self, named: usize) {
        let m = &mut self.mix;
        if named != m.named && named < m.names.len() {
            m.names[m.named] = std::mem::take(&mut m.name);
            m.name = std::mem::take(&mut m.names[named]);
            m.named = named;
        }
    }

    /// Another project opened, or a new one: the mix, its name and its
    /// history, with the mixes stored, were of the project before, and are
    /// let go (the group stays chosen for the session). A project opened
    /// again has airfoils and runs of the same keys and numbers, so a mix
    /// left here would be taken for one of its own, and Update mix store
    /// over its run.
    pub(crate) fn forget_mix(&mut self) {
        let m = &mut self.mix;
        (m.chosen, m.missing, m.adjusting, m.kept, m.hovered) = (vec![], vec![], None, None, None);
        (m.name, m.named, m.names) = (String::new(), 0, vec![String::new()]);
        (m.stores, m.stored) = (vec![], 0);
        self.mix.history = MixHistory(History::new(self.mix_snapshot()));
    }

    /// Takes the mix as it is now into the history's current step, as no
    /// step of its own: what the program changed since the last step.
    pub(crate) fn mix_quietly(&mut self) {
        let now = self.mix_snapshot();
        self.mix.history.0.restored(now);
    }

    /// Takes the mix as it is now as a step of the history, where it
    /// changed since the last.
    pub(crate) fn mix_step_taken(&mut self) {
        let now = self.mix_snapshot();
        let h = &mut self.mix.history.0;
        h.on_change(now.clone(), false, Instant::now());
        h.commit(&now);
    }

    /// Makes `change` one step of the mix's history: what the program
    /// changed before it is not part of the step.
    pub(crate) fn mix_step<R>(&mut self, change: impl FnOnce(&mut Self) -> R) -> R {
        self.mix_quietly();
        let r = change(self);
        self.mix_step_taken();
        r
    }

    pub fn mix_can_undo(&self) -> bool {
        self.mix.history.0.can_undo()
    }

    pub fn mix_can_redo(&self) -> bool {
        self.mix.history.0.can_redo()
    }

    /// The mix stored that the step from `from` to `to` takes back or
    /// again, its place in [`MixState::stores`]; none for a step of the
    /// mix itself.
    fn store_between(&self, (from, to): (&Snapshot, &Snapshot)) -> Option<usize> {
        (from.stored != to.stored).then(|| from.stored.min(to.stored)).filter(|&i| i < self.mix.stores.len())
    }

    /// The mix stored that Undo would take out of the project.
    pub(crate) fn mix_undo_stored(&self) -> Option<usize> {
        let history = &self.mix.history.0;
        history.undo_step(history.current()).and_then(|step| self.store_between(step))
    }

    /// The mix stored that Redo would put in the project again.
    pub(crate) fn mix_redo_stored(&self) -> Option<usize> {
        self.mix.history.0.redo_step().and_then(|step| self.store_between(step))
    }

    /// Edit > Undo in Mixing: the mix as it was before its last step; a
    /// mix stored in the project is taken back there
    /// ([`Self::take_stored`]).
    pub fn mix_undo(&mut self) {
        let stored = self.mix_undo_stored();
        if stored.is_some() && self.fitting() {
            return self.set_status(crate::app::busy());
        }
        let now = self.mix_snapshot();
        if let Some(state) = self.mix.history.0.undo(&now) {
            if let Some(i) = stored {
                self.take_stored(i, true);
            }
            self.restore_mix(state);
        }
    }

    /// Edit > Redo in Mixing.
    pub fn mix_redo(&mut self) {
        let stored = self.mix_redo_stored();
        if stored.is_some() && self.fitting() {
            return self.set_status(crate::app::busy());
        }
        let now = self.mix_snapshot();
        if let Some(state) = self.mix.history.0.redo(&now) {
            if let Some(i) = stored {
                self.take_stored(i, false);
            }
            self.restore_mix(state);
        }
    }

    /// Takes mix `i` stored in the project back (`back`) or again, and
    /// says so. Where the project changed so that it cannot
    /// ([`StoreStep::refusal`]), or runs deleted from the mix's airfoil
    /// can still be restored to it, the project stays as it is and the
    /// status line says why: the step is passed, so the steps before it
    /// stay within reach.
    fn take_stored(&mut self, i: usize, back: bool) {
        let (Some(step), Some(file)) = (self.mix.stores.get_mut(i), self.projects.file.as_mut()) else { return };
        let (key, number) = step.place();
        let deleted = || {
            let airfoil = step.changes_airfoil().then_some(key);
            let held = self.projects.deleted.iter().any(|d| d.holds(airfoil, number));
            held.then(|| i18n::tf("mixing-step-deleted", &[("name", step.name().into())]))
        };
        if let Some(reason) = step.refusal(file, back).or_else(deleted) {
            let id = if back { "mixing-status-not-undone" } else { "mixing-status-not-redone" };
            return self.fail(i18n::tf(id, &[("error", reason.into())]));
        }
        if let Err(e) = step.take(file, back) {
            return self.fail(e.to_string());
        }
        let id = match (step.name_before(), back) {
            (None, true) => "mixing-status-add-undone",
            (None, false) => "mixing-status-added",
            (Some(_), true) => "mixing-status-update-undone",
            (Some(_), false) => "mixing-status-updated",
        };
        let name = step.name_before().filter(|_| back).unwrap_or(step.name());
        let status = i18n::tf(id, &[("name", name.into()), ("run", number.into())]);
        if self.projects.run(number).is_some() {
            self.mix_run_put(key, number);
        } else {
            self.rows_taken_out();
        }
        self.set_status(status);
    }

    /// Puts a step of the history back, brought up to date with the
    /// project (an airfoil it names may be gone since).
    fn restore_mix(&mut self, state: Snapshot) {
        let Snapshot { chosen, group, adjusting, missing, named, stored } = state;
        (self.mix.chosen, self.mix.group, self.mix.adjusting, self.mix.missing) = (chosen, group, adjusting, missing);
        self.name_of_mix(named);
        self.mix.stored = stored;
        self.mix.hovered = None;
        self.mix.index = None;
        self.refresh_mix();
        self.mix_quietly();
    }

    /// A step of the history from `from` to `to` in words: a mix stored in
    /// the project, else what changed of the mix ([`mix_step_words`]).
    fn step_of_mix_words(&self, from: &Snapshot, to: &Snapshot) -> String {
        match self.store_between((from, to)).map(|i| &self.mix.stores[i]) {
            None => mix_step_words(from, to),
            Some(step) if step.name_before().is_some() => i18n::tf("mixing-step-update", &[("run", step.place().1.into())]),
            Some(step) => i18n::tf("mixing-step-store", &[("name", step.name().into())]),
        }
    }

    /// Edit > Undo in Mixing as it names its step: "Undo removing
    /// naca0012"; "Undo" where there is none. The step is the one taken
    /// back, as recorded: what the program changed since (an airfoil gone
    /// from the project) is no part of it, and undo does not bring it back.
    pub fn mix_undo_text(&self) -> String {
        let history = &self.mix.history.0;
        let step = history.undo_step(history.current()).map(|(from, to)| self.step_of_mix_words(to, from)).unwrap_or_default();
        if step.is_empty() {
            i18n::t("window-undo")
        } else {
            i18n::tf("window-undo-step", &[("step", step.into())])
        }
    }

    /// Edit > Redo in Mixing as it names its step.
    pub fn mix_redo_text(&self) -> String {
        let step = self.mix.history.0.redo_step().map(|(from, to)| self.step_of_mix_words(from, to)).unwrap_or_default();
        if step.is_empty() {
            i18n::t("window-redo")
        } else {
            i18n::tf("window-redo-step", &[("step", step.into())])
        }
    }

    /// Why an airfoil cannot be added to the mix: it is in it already, or
    /// it has no fit of the group.
    pub fn mix_add_refusal(&self, airfoil: AirfoilKey) -> Option<String> {
        if self.mix.chosen.iter().any(|c| c.airfoil == airfoil) {
            return Some(i18n::t("mixing-popup-chosen"));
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
        if self.mix.chosen.iter().any(|c| c.airfoil == airfoil) {
            return false;
        }
        let Some(a) = self.projects.airfoil_arc(airfoil) else { return false };
        let name = a.outline.display_name().to_string();
        self.mix_step(|app| {
            let active: Vec<usize> = app.mix_active().into_iter().map(|(i, _)| i).collect();
            let fitted = !app.mix_fits_of(airfoil).is_empty();
            let (mut w, mut l) = weights_of(&app.mix.chosen, &active);
            let weight = if fitted {
                radar::add(&mut w, &mut l);
                write_back(&mut app.mix.chosen, &active, &w, &l);
                w[w.len() - 1]
            } else {
                1.0 / (active.len() + 1) as f64
            };
            app.mix.chosen.push(Chosen { airfoil, name, run: None, weight, locked: false, gone: None });
            app.mix.changed = true;
            app.refresh_mix();
        });
        true
    }

    /// Takes chosen airfoil `i` out of the mix: its weight goes to the
    /// unlocked others ([`radar::remove`]).
    pub fn remove_chosen(&mut self, i: usize) {
        if i >= self.mix.chosen.len() {
            return;
        }
        self.mix_step(|app| {
            let active: Vec<usize> = app.mix_active().into_iter().map(|(k, _)| k).collect();
            if let Some(k) = active.iter().position(|&a| a == i) {
                let (mut w, mut l) = weights_of(&app.mix.chosen, &active);
                radar::remove(&mut w, &mut l, k);
                let rest: Vec<usize> = active.iter().copied().filter(|&a| a != i).collect();
                write_back(&mut app.mix.chosen, &rest, &w, &l);
            }
            app.mix.chosen.remove(i);
            app.mix.hovered = None;
            app.mix.changed = true;
            app.end_emptied_adjusting();
            app.refresh_mix();
        });
    }

    /// Takes source `k` of the stored mix being adjusted, whose airfoil is
    /// gone, off the list.
    pub fn remove_missing(&mut self, k: usize) {
        if k < self.mix.missing.len() {
            self.mix_step(|app| {
                app.mix.missing.remove(k);
                app.mix.changed = true;
                app.end_emptied_adjusting();
            });
        }
    }

    /// Remove them: takes the airfoils without a fit of the group out, and
    /// the sources of a stored mix whose airfoils are gone.
    pub fn remove_unfitted(&mut self) {
        let unfitted = self.mix_unfitted();
        if unfitted.is_empty() && self.mix.missing.is_empty() {
            return;
        }
        self.mix_step(|app| {
            let mut k = 0;
            app.mix.chosen.retain(|_| {
                k += 1;
                !unfitted.contains(&(k - 1))
            });
            app.mix.missing.clear();
            app.mix.hovered = None;
            app.mix.changed = true;
            app.end_emptied_adjusting();
            app.refresh_mix();
        });
    }

    /// A stored mix whose every airfoil was taken off the list is no
    /// longer adjusted.
    fn end_emptied_adjusting(&mut self) {
        if self.mix.chosen.is_empty() && self.mix.missing.is_empty() {
            self.end_adjusting();
        }
    }

    /// Equal weights: the unlocked airfoils mixed get equal shares of what
    /// the locked leave ([`radar::equalize`]).
    pub fn equal_mix_weights(&mut self) -> bool {
        self.mix_step(|app| {
            let active: Vec<usize> = app.mix_active().into_iter().map(|(i, _)| i).collect();
            let (mut w, l) = weights_of(&app.mix.chosen, &active);
            let changed = radar::equalize(&mut w, &l);
            write_back(&mut app.mix.chosen, &active, &w, &l);
            app.mix.changed |= changed;
            changed
        })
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
        self.mix_step(|app| {
            let (mut w, l) = weights_of(&app.mix.chosen, &active);
            let changed = radar::set_weight(&mut w, &l, k, value);
            write_back(&mut app.mix.chosen, &active, &w, &l);
            app.mix.changed |= changed;
            changed
        })
    }

    /// Locks or unlocks the weight of chosen airfoil `i`; refused where
    /// fewer than two weights would stay unlocked ([`radar::set_locked`]).
    pub fn set_mix_locked(&mut self, i: usize, on: bool) -> bool {
        let active: Vec<usize> = self.mix_active().into_iter().map(|(k, _)| k).collect();
        let Some(k) = active.iter().position(|&a| a == i) else { return false };
        self.mix_step(|app| {
            let (w, mut l) = weights_of(&app.mix.chosen, &active);
            let changed = radar::set_locked(&mut l, k, on);
            write_back(&mut app.mix.chosen, &active, &w, &l);
            app.mix.changed |= changed;
            changed
        })
    }

    /// Mixes fit `run` of chosen airfoil `i`: none, its newest of the group.
    /// The notice of a run gone is let go for it: the fit is chosen.
    pub fn set_mix_run(&mut self, i: usize, run: Option<u32>) {
        self.mix_step(|app| {
            if let Some(c) = app.mix.chosen.get_mut(i) {
                if c.run != run || c.gone.is_some() {
                    c.run = run;
                    c.gone = None;
                    app.mix.changed = true;
                }
            }
            app.refresh_mix();
        });
    }

    /// Mixes the fits of `group`, remembered for the session.
    pub fn set_mix_group(&mut self, group: MixGroup) {
        self.mix_step(|app| {
            if app.mix_group() != Some(group) {
                app.mix.changed = true;
            }
            app.mix.group = Some(group);
            app.refresh_mix();
        });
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
            // The chart takes what the other groups leave of the column's
            // height (not less than its least), so the column scrolls only
            // where the window is too short for that.
            let free = ui.available_rect_before_wrap().height();
            let mut chart = 0.0;
            widgets::scroll_in_the_inset(ui);
            let scrolled = egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                self.mix_spline_group(ui);
                widgets::rule(ui, &p);
                chart = self.mix_weights_group(ui);
                widgets::rule(ui, &p);
                self.mix_airfoils_group(ui);
                widgets::rule(ui, &p);
                self.mix_facts_group(ui);
            });
            let room = free - (scrolled.content_size.y - chart);
            if self.mix.chart_room.is_none_or(|r| (r - room).abs() > 0.5) {
                self.mix.chart_room = Some(room);
                ui.ctx().request_discard("the mix chart's room changed");
            }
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

    /// The state line: "3 airfoils, degree 3, 2 sections"; while a stored
    /// mix is adjusted, "Adjusting run 7: 3 airfoils, ...".
    pub fn mix_state_line(&self) -> String {
        let Some(group) = self.mix_group() else { return i18n::t("mixing-state-no-fits") };
        let n = self.mix_active().len();
        if self.mix.chosen.is_empty() {
            return i18n::t("mixing-state-empty");
        }
        let line = self.group_words("mixing-state", group, &[("airfoils", n.into())]);
        match self.mix.adjusting {
            Some(a) => i18n::tf("mixing-state-adjusting", &[("run", a.run.into()), ("state", line.into())]),
            None => line,
        }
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
    pub(crate) fn mix_group_head(ui: &mut Ui, p: &Palette, name: &str) -> crate::theme::GridRow {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::BAR_HEIGHT), Sense::hover());
        let row = SettingsGrid::of(ui.ctx()).row(rect.shrink2(Vec2::new(size::INSET, 0.0)));
        ui.painter().text(row.label.left_center(), egui::Align2::LEFT_CENTER, name, crate::fonts::bold_id(typeface::BASE), p.ink);
        row
    }

    /// A row of the mix column `height` tall: its label in the label
    /// column beside the control's first line, saying `tip` on hover.
    fn mix_row(ui: &mut Ui, p: &Palette, label: &str, tip: &str, height: f32) -> crate::theme::GridRow {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
        let row = SettingsGrid::of(ui.ctx()).row(rect.shrink2(Vec2::new(size::INSET, 0.0)));
        let band = row.label.with_max_y(row.label.top() + size::CONTROL_HEIGHT);
        ui.painter().text(band.left_center(), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(typeface::BASE), p.ink);
        if !tip.is_empty() {
            ui.interact(band, ui.make_persistent_id(("mix_label", label)), Sense::hover()).on_hover_text(tip);
        }
        row
    }

    /// The first group: the group of fits mixed ("Degree 3, 2 sections",
    /// in the list with "14 airfoils") and the mix's name, blended from
    /// its airfoils' names by weight (the field's hint) until one is typed.
    fn mix_spline_group(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        ui.add_space(size::INSET);
        let row = Self::mix_row(ui, &p, i18n::s("mixing-label-spline"), "", size::CONTROL_HEIGHT);
        let groups = self.mix_groups();
        let items: Vec<String> = groups.iter().map(|&(g, _)| self.group_words("mixing-group", g, &[])).collect();
        let counts: Vec<String> = groups.iter().map(|&(_, n)| i18n::tf("mixing-group-airfoils", &[("airfoils", n.into())])).collect();
        let notes: Vec<&str> = counts.iter().map(String::as_str).collect();
        let current = self.mix_group();
        let mut selected = groups.iter().position(|(g, _)| Some(*g) == current).unwrap_or(0);
        let none = [i18n::s("mixing-group-none")];
        let refs: Vec<&str> = if items.is_empty() { none.to_vec() } else { items.iter().map(String::as_str).collect() };
        let enabled = !groups.is_empty();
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
        // The name: not a step of the mix's history (the field keeps its
        // own while it has the keys).
        let tip = i18n::t("mixing-name-tip");
        let row = Self::mix_row(ui, &p, i18n::s("mixing-label-name"), &tip, size::CONTROL_HEIGHT);
        let hint = self.blended_mix_name();
        let mut name = self.mix.name.clone();
        let field = crate::sidebar::place(ui, row.control, "mix_name", |ui| widgets::text_field(ui, &p, "mix_name", &mut name, row.control.width(), &hint, 0));
        let label = i18n::s("mixing-label-name");
        // Named "Name" for a screen reader, not by its hint.
        field.widget_info(|| {
            let mut info = egui::WidgetInfo::text_edit(true, "", &name, &hint);
            info.label = Some(label.to_string());
            info
        });
        field.on_hover_text(&tip);
        if name != self.mix.name {
            self.mix.name = name;
        }
        ui.add_space(size::INSET);
    }

    /// The Weights group: its head with Equal weights at the top right,
    /// then the radar chart across the column, as tall as its disc and
    /// labels need at that width, or as the column has room for (not
    /// less than its least). The chart's height.
    fn mix_weights_group(&mut self, ui: &mut Ui) -> f32 {
        let p = self.palette.clone();
        let head = Self::mix_group_head(ui, &p, i18n::s("mixing-label-weights"));
        let why = self.equal_why_not();
        let tip = why.clone().unwrap_or_else(|| i18n::t("mixing-equal-tip"));
        if crate::sidebar::place(ui, head.slot, "mix_equal", |ui| widgets::named_icon_button(ui, &p, Glyph::Equal, why.is_none(), i18n::s("mixing-equal"), &tip)).clicked() {
            self.equal_mix_weights();
        }
        let width = head.slot.right() - head.label.left();
        let n = self.mix_weights().len();
        let height = if n < 2 {
            3.0 * size::CONTROL_HEIGHT
        } else {
            let room = self.mix.chart_room.unwrap_or(f32::INFINITY).floor();
            crate::radar::RadarChart::height_for(ui, width, n).min(room).max(crate::radar::RadarChart::least_height(n))
        };
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
        let chart = Rect::from_x_y_ranges(head.label.left()..=head.slot.right(), rect.y_range());
        self.mix_chart(ui, chart);
        ui.add_space(size::INSET);
        height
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
            rows.push((i18n::t("plots-fact-leading-edge-radius"), radius_text(r, ".6g")));
        }
        if !facts.continuity.is_empty() {
            rows.push((i18n::t("plots-fact-continuity"), facts.continuity.join(", ")));
        }
        if let Some(a) = facts.tangent_angle {
            rows.push((i18n::t("mixing-fact-tangent-angle"), jump_text(a, ".2e") + "°"));
        }
        if let Some(j) = facts.curvature_jump {
            rows.push((i18n::t("mixing-fact-curvature-jump"), jump_text(j, ".2e")));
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
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &label));
            // The value: a label of the toolkit's, so it can be selected
            // and copied, at the right of the control column.
            let room = Rect::from_x_y_ranges(left..=right, rect.y_range());
            let mut cell = ui.new_child(egui::UiBuilder::new().id_salt(("mix_fact", &label)).max_rect(room).layout(egui::Layout::right_to_left(egui::Align::Center)));
            cell.add(egui::Label::new(egui::RichText::new(&value).font(base.clone()).color(p.ink)).selectable(true).extend());
        }
        ui.add_space(size::INSET);
    }

    /// The column's bottom area: what the primary button does, or why it
    /// is not available, then the button, the column's last control: Add
    /// to project, or while a stored mix is adjusted, Add as new airfoil
    /// and under it Update mix.
    fn mix_area(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        ui.spacing_mut().item_spacing.y = 0.0;
        let reach = ui.available_width() - size::CONTROL_GAP - size::CONTROL_HEIGHT;
        let add_why = self.add_why_not();
        let adjusting = self.mix.adjusting;
        let stored = if self.mix_why_not().is_none() { self.mix_in_project() } else { None };
        let (why, plan) = match adjusting {
            Some(a) => {
                let why = self.update_why_not();
                let plan = why.clone().unwrap_or_else(|| i18n::tf("mixing-plan-update", &[("run", a.run.into())]));
                (why, plan)
            }
            None => (add_why.clone(), add_why.clone().unwrap_or_else(|| i18n::t("mixing-plan"))),
        };
        match stored {
            // The mix is in the project: said in ink after a check, where
            // the click that added it was.
            Some(number) => {
                let words = self.in_project_words(number);
                let indent = size::CHECK_BOX + size::CONTROL_GAP;
                let galley = crate::sidebar::wrapped(ui, &words, reach - indent, size::PLAN_LINES, p.ink);
                let line = galley.rows.first().map_or(typeface::MICRO_LINE, |r| r.height());
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
                    let (mark, _) = ui.allocate_exact_size(Vec2::new(size::CHECK_BOX, line), Sense::hover());
                    Glyph::Check.paint(ui.painter(), mark.center(), size::CHECK_BOX, p.ink);
                    ui.add(egui::Label::new(galley).selectable(false)).on_hover_text(&words);
                });
            }
            None => {
                let galley = crate::sidebar::wrapped(ui, &plan, reach, size::PLAN_LINES, p.pencil);
                ui.add(egui::Label::new(galley).selectable(false)).on_hover_text(&plan);
            }
        }
        ui.add_space(size::CELL_PADDING);
        if let Some(number) = stored {
            let show = widgets::push_button_sized(ui, &p, true, i18n::s("mixing-show-in-project"), reach);
            if show.on_hover_text(i18n::tf("mixing-show-in-project-tip", &[("run", number.into())])).clicked() {
                self.show_in_project(number);
            }
            ui.add_space(size::CONTROL_GAP);
        }
        let Some(a) = adjusting else {
            let tip = why.clone().unwrap_or_else(|| i18n::t("mixing-add-to-project-tip"));
            let response = widgets::primary_button(ui, &p, i18n::s("mixing-add-to-project"), reach, why.is_none());
            if response.on_hover_text(tip).clicked() {
                self.add_mix_to_project();
            }
            return;
        };
        let add_tip = add_why.clone().unwrap_or_else(|| i18n::tf("mixing-add-as-new-tip", &[("run", a.run.into())]));
        let add = widgets::push_button_sized(ui, &p, add_why.is_none(), i18n::s("mixing-add-as-new"), reach);
        let add = match &add_why {
            Some(w) => add.on_disabled_hover_text(w),
            None => add.on_hover_text(add_tip),
        };
        if add.clicked() {
            self.add_mix_to_project();
        }
        ui.add_space(size::CONTROL_GAP);
        let tip = why.clone().unwrap_or_else(|| i18n::tf("mixing-update-tip", &[("run", a.run.into())]));
        let response = widgets::primary_button(ui, &p, i18n::s("mixing-update"), reach, why.is_none());
        if response.on_hover_text(tip).clicked() {
            self.update_mix();
        }
    }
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
            assert_eq!(group("mixing-why-fewer", 1, &[]), "Choose two airfoils or more with a fit of degree 5 and 1 section");
            assert_eq!(group("mixing-popup-no-fit", 1, &[]), "No fit with degree 5 and 1 section");
            assert_eq!(group("mixing-unfitted-row", 2, &[]), "No fit with degree 5 and 2 sections: left out of the mix");
            assert_eq!(group("mixing-unfitted", 1, &unfitted), "1 of 3 airfoils has no fit with degree 5 and 1 section: naca4415");
            let two = [("n", 2.into()), ("m", 3.into()), ("names", "a, b".into())];
            assert_eq!(group("mixing-unfitted", 2, &two), "2 of 3 airfoils have no fit with degree 5 and 2 sections: a, b");
            assert_eq!(i18n::tf("mixing-missing-notice", &[("n", 1.into()), ("names", "naca0012".into())]), "naca0012 is no longer in the project: left out of the mix");
        });
        with_locale(Locale::De, || {
            assert_eq!(group("mixing-why-fewer", 1, &[]), "Zwei oder mehr Profile mit einer Anpassung vom Grad 5 mit 1 Abschnitt wählen");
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

    /// The weights mixed add up to 1 and keep two unlocked; the one left
    /// keeps the whole. They are settled in a copy: the user's weights and
    /// locks stay, and come back whole with the airfoils left out.
    #[test]
    fn the_weights_mixed_are_settled() {
        let chosen = |w: f64, locked: bool| Chosen { airfoil: AirfoilKey(0), name: String::new(), run: None, weight: w, locked, gone: None };
        let c = vec![chosen(0.5, true), chosen(0.3, false), chosen(0.2, false)];
        // The third is left out: with one unlocked left the lock goes, and
        // the two share the whole in their proportions.
        let (w, l) = weights_of(&c, &[0, 1]);
        assert_eq!(l, [false, false]);
        assert!((w[0] - 0.625).abs() < 1e-15 && (w[0] + w[1] - 1.0).abs() < 1e-15, "{w:?}");
        assert_eq!(weights_of(&c, &[2]), (vec![1.0], vec![false]));
        // All three mixed again: as the user set them.
        assert_eq!(weights_of(&c, &[0, 1, 2]), (vec![0.5, 0.3, 0.2], vec![true, false, false]));
        assert_eq!((c[0].weight, c[0].locked), (0.5, true));
    }
}
