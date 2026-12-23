//! The Mixing view (specification 19.25): the window's second mode beside
//! Fitting. The fits of several airfoils of one [`MixGroup`] (degree and
//! number of sections) are mixed by weights set on a radar chart
//! ([`crate::radar`]) into one exact spline
//! ([`spline_airfoil_designer::mixing::mix`]).
//!
//! The mix on the sheet is an entry of the project's list of mixes: as
//! soon as two airfoils mix it is stored as an airfoil of its own with the
//! mix as its run. A change the user makes of what it mixes or how is
//! stored over both while two airfoils or more mix ([`App::mix_change`]),
//! a new name or a lock is written into them as stored, and another spline
//! group is only looked at; where they cannot be updated in place, the
//! change makes a new entry ([`App::store_mix`]). New mix starts the next
//! entry. Until two airfoils mix it is a draft, of which the project holds
//! nothing.
//!
//! The mix on the sheet is [`MixState`] on [`App`]: the airfoils chosen,
//! the fit of each, the weights and locks, the group, its name and its
//! [`Entry`]. What the project's runs say of the groups is indexed once per
//! change of the project ([`Projects::stamp`](crate::explorer::Projects)),
//! so a project of thousands of airfoils stays fast; the mix itself is
//! computed again only when its runs or weights change. What changes in the
//! project outside Mixing (a source fitted again, or gone) changes no
//! stored mix: the column says that the mix differs, and Update mix stores
//! it.
//!
//! Every change of the mix the user makes is a step of the mix's own undo
//! history ([`MixState`]'s), with what it stored in the project or deleted
//! from it, which Edit > Undo and Redo take in Mixing.
//!
//! This module holds the state, its rules and the mix column; the sheet is
//! in [`crate::mix_sheet`], the list of the mixes in [`crate::mix_list`].

use std::collections::{BTreeSet, HashMap};
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use eframe::egui::{self, Rect, Sense, Ui, Vec2};
use spline_airfoil_designer::analysis::{jump_text, junction_texts};
use spline_airfoil_designer::bspline_varpro::basis::linspace;
use spline_airfoil_designer::bspline_varpro::diagnostics::JunctionMeasure;
use spline_airfoil_designer::formatting::{number, one_line};
use spline_airfoil_designer::geometry::{AirfoilData, ChordFrame, Outline};
use spline_airfoil_designer::mixing::{self as core, MixGroup, SourceFit};
use spline_airfoil_designer::models::{junctions_text, FitResult, Junction};
use spline_airfoil_designer::project::{now_iso, AirfoilKey, MixSource, Run, StoreKind, StoreStep};
use spline_airfoil_designer::BSpline;
use web_time::Instant;

use crate::app::App;
use crate::explorer::Row;
use crate::grid::Grid;
use crate::history::History;
use crate::i18n;
use crate::mix_list::MixRow;
use crate::radar;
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

/// The key of a source whose airfoil is gone: a project gives its first
/// airfoil the key 1.
const NO_AIRFOIL: AirfoilKey = AirfoilKey(0);

/// An airfoil chosen for the mix.
#[derive(Debug, Clone, PartialEq)]
pub struct Chosen {
    pub airfoil: AirfoilKey,
    /// Its name when it was chosen: a key of another project (one opened
    /// since) is another airfoil, which the mix lets go.
    pub name: String,
    /// The fit mixed: the one the user picked, or that was mixed when the
    /// mix was stored; none: its newest of the group, whichever that is now.
    pub run: Option<u32>,
    /// Its weight and lock as the user set them. The mix takes them
    /// settled ([`App::mix_weights`]): the weights of the airfoils that
    /// have a fit of the group brought to a sum of 1, two of them
    /// unlocked; one without a fit keeps its own, left out. So looking at
    /// another group, which leaves other airfoils out, changes nothing.
    pub weight: f64,
    pub locked: bool,
    /// The source of the stored mix it is, as the project holds it; none in
    /// a draft, and for an airfoil the mix was not stored with.
    pub source: Option<MixSource>,
}

impl Chosen {
    /// Whether the fit the stored mix was made of is gone: its airfoil's
    /// newest of the group, where it has one, is mixed in its place, and a
    /// notice says so until a fit is chosen, the mix is stored, or the fit
    /// is back.
    pub fn fit_gone(&self) -> bool {
        self.run.is_none() && self.source.is_some()
    }
}

/// The mix on the sheet as the project holds it: its run and its airfoil,
/// which a change of the mix updates in place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Entry {
    pub run: u32,
    pub airfoil: AirfoilKey,
}

/// What a step of the user's changed of a mix, which decides what of a
/// stored mix is stored with it ([`App::store_mix`]) and names the step
/// ([`mix_step_words`]). A draft that mixes is stored whole after any of
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Changed {
    /// What it mixes or how: an airfoil or a weight; and Update mix. The
    /// mix is stored as it is now.
    Mix,
    /// The fit mixed of an airfoil (of several, the first's), stored as
    /// [`Self::Mix`] is.
    Fit(AirfoilKey),
    /// Its name, which says what it is called, not what it is: written
    /// into the run as stored, whose curve stays.
    Name,
    /// The weight of an airfoil locked (true) or unlocked, which says how
    /// the mix is adjusted, not what it is: written into the run as stored,
    /// whose curve stays, where the run's own weights allow it.
    Lock(AirfoilKey, bool),
    /// The group looked at: nothing of a stored mix is stored.
    Group,
}

/// What a step of the mix's undo history keeps.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    chosen: Vec<Chosen>,
    group: Option<MixGroup>,
    entry: Option<Entry>,
    missing: Vec<Chosen>,
    name: String,
    /// Which mix it is: another one with each mix opened, duplicated or
    /// begun.
    named: usize,
    /// Whether the mix came on the sheet by Duplicate mix.
    duplicated: bool,
    /// How many of [`MixState::stores`] were taken: the step from a state
    /// to one of another count takes those between them.
    stored: usize,
    /// The last change of the user's ([`MixState::last`]): a step with
    /// another than the state before it made that change.
    last: Option<(usize, Changed)>,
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
    /// The mix as the project holds it; none, a draft it does not hold yet.
    pub entry: Option<Entry>,
    /// The sources of the stored mix whose airfoil the project no longer
    /// holds: listed without one, left out of the mix.
    pub missing: Vec<Chosen>,
    /// The undo history of the mix.
    pub history: MixHistory,
    /// The name the user typed for the mix; empty, the name blended from
    /// its airfoils' names ([`App::mix_name`]). Typed, it is a step of the
    /// history once the field lets go of the keys ([`App::take_name`]).
    pub name: String,
    /// Which mix it is (a step's `named`), and how many there were.
    named: usize,
    mixes: usize,
    /// Whether it came on the sheet by Duplicate mix.
    duplicated: bool,
    /// What the steps of the history stored in the project or deleted from
    /// it, in their order, to take back and again; none, of steps the
    /// history no longer holds.
    stores: Vec<Option<StoreStep>>,
    /// How many of them the mix as it is has behind it (a step's `stored`).
    stored: usize,
    /// The user's last change of a mix and its count
    /// ([`App::store_changed`]); none before the first.
    last: Option<(usize, Changed)>,
    /// The draft was none to mix on the last frame, though its airfoils are
    /// chosen: their fits are to come ([`App::store_draft`]).
    waits: bool,
    /// The chart was dragged on the last frame: what it changes is stored
    /// when it is let go.
    pub(crate) dragging: bool,
    /// Undo or redo ended a drag of the chart ([`App::end_drag`]): the
    /// chart lets go of its handle when it is drawn next, and the rest of
    /// the press moves nothing.
    pub(crate) let_go: bool,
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
    index: Option<Index>,
    live: Option<Live>,
    pub(crate) smooth: Option<Smooth>,
    /// The shapes measured of the fits mixed ([`App::mixed_shape`]), by
    /// run, each with the curves on their chord it was measured of (a run
    /// fitted again under its number may have others).
    shapes: HashMap<u32, (Vec<BSpline>, Shape)>,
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

impl MixState {
    /// An empty mix, the list of the mixes with its table as `grid` has it.
    pub fn new(grid: Grid<MixRow>) -> Self {
        MixState {
            chosen: vec![],
            group: None,
            entry: None,
            missing: vec![],
            history: MixHistory::default(),
            name: String::new(),
            named: 0,
            mixes: 0,
            duplicated: false,
            stores: vec![],
            stored: 0,
            last: None,
            waits: false,
            dragging: false,
            let_go: false,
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
            gesture: Gesture::default(),
            changed: false,
            plot: crate::plots::MainPlot::of_sources("mix_plot"),
            plotted: (0, 0, 0),
            trace: Default::default(),
            probe: Default::default(),
            chart_room: None,
            #[cfg(test)]
            spare: 0.0,
            chart_rects: None,
            index: None,
            live: None,
            smooth: None,
            shapes: HashMap::new(),
            found: None,
            forget_typed: false,
        }
    }
}

/// A store taken back or again ([`App::take_stored`]): the airfoil and the
/// run of its mix, what it was, and of one added or deleted where the mix
/// went, in words.
struct Taken {
    place: (AirfoilKey, u32),
    kind: StoreKind,
    words: Option<String>,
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
        type Aged = (MixGroup, u32, core::Age);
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

/// The fits [`App::smooth_fits`] found last, by airfoil, and what for: the
/// project's stamp, the entry the mix is of, the group and the airfoils
/// whose fits are not smooth.
pub(crate) struct Smooth {
    pub of: (u64, Option<Entry>, Option<MixGroup>, Vec<AirfoilKey>),
    pub fits: Vec<(AirfoilKey, u32)>,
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
    /// Whether each junction is a corner of the airfoils mixed
    /// ([`core::mixed_corners`]).
    pub corners: Vec<bool>,
    /// A number no other mix had: the plot shows it anew only when it
    /// changes.
    pub key: u64,
}

/// The points a section of the mix is sampled at for its outline: its
/// chord line, the probe's places and the trace's.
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
    pub continuity: Vec<Junction>,
    /// The largest tangent angle at a junction, in degrees, and the
    /// largest jump of the curvature, times the chord, 0 where rounding is
    /// all there is ([`diagnostics::resolved_junctions`], as the report's);
    /// none with one section.
    ///
    /// [`diagnostics::resolved_junctions`]: spline_airfoil_designer::bspline_varpro::diagnostics::resolved_junctions
    pub tangent_angle: Option<f64>,
    pub curvature_jump: Option<f64>,
    /// Each junction's continuity and measures, in chords, in order.
    pub joints: Vec<(Junction, JunctionMeasure)>,
}

impl Facts {
    pub fn of(curves: &[BSpline]) -> Facts {
        use spline_airfoil_designer::bspline_varpro::{airfoil, diagnostics};
        let shape = airfoil::thickness_and_camber(curves).ok();
        let chord = ChordFrame::of_curves(curves);
        let radius = chord.per_chord(airfoil::leading_edge_radius(curves));
        let junctions = diagnostics::resolved_junctions(curves);
        let largest = |f: fn(&diagnostics::JunctionMeasure) -> f64| junctions.iter().map(f).filter(|v| v.is_finite()).reduce(f64::max);
        let mut continuity = core::continuity_of(curves);
        let in_chords = |j: &JunctionMeasure| JunctionMeasure {
            gap: chord.per_chord(j.gap),
            curvature_jump: j.curvature_jump * chord.curvature_factor(0),
            curvature_slope_jump: j.curvature_slope_jump * chord.curvature_factor(1),
            curvature: j.curvature * chord.curvature_factor(0),
            curvature_slope: j.curvature_slope * chord.curvature_factor(1),
            ..*j
        };
        let joints = continuity.iter().copied().zip(junctions.iter().map(in_chords)).collect();
        if continuity.iter().all(|c| *c == continuity[0]) {
            continuity.truncate(1);
        }
        Facts {
            continuity,
            thickness: shape.as_ref().map(|s| (s.max_thickness, s.max_thickness_x)),
            camber: shape.as_ref().map(|s| (s.max_camber, s.max_camber_x)),
            leading_edge_radius: Some(radius).filter(|r| r.is_finite()),
            tangent_angle: largest(|j| j.tangent_angle.to_degrees()),
            curvature_jump: largest(|j| j.curvature_jump).map(|jump| jump * chord.curvature_factor(0)),
            joints,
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
        radius: Some(ChordFrame::of_curves(placed).per_chord(leading_edge_radius(placed))).filter(|r| r.is_finite()),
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

/// A largest thickness or camber `value` at `x`, both in chords, in percent:
/// "12.0% at 30.0% chord", the value in `format`. A camber of 0, a symmetric
/// airfoil's, is nowhere on the chord: "0.0%".
pub(crate) fn share_at_chord(value: f64, x: f64, format: &str) -> String {
    let share = number(100.0 * value, format).into();
    if value == 0.0 {
        return i18n::tf("dialogs-percent", &[("percent", share)]);
    }
    i18n::tf("plots-at-chord", &[("value", share), ("x", number(100.0 * x, ".1f").into())])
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

/// What a mix is made of, each airfoil with its weight as it is typed, to
/// three decimals: "naca2412 0.600", "naca0012 0.400". In the title's
/// tooltip, the list and the report.
pub(crate) fn made_of<'a>(parts: impl IntoIterator<Item = (&'a str, f64)>) -> Vec<String> {
    parts.into_iter().map(|(name, weight)| i18n::tf("mixing-composition-part", &[("name", name.into()), ("weight", number(weight, ".3f").into())])).collect()
}

/// `name` without the number it has ("Root" of "Root (2)").
fn unnumbered(name: &str) -> &str {
    let numbered = i18n::tf("mixing-name-numbered", &[("name", "\u{1}".into()), ("count", "\u{2}".into())]);
    let base = || {
        let (before, rest) = numbered.split_once('\u{1}')?;
        let (between, after) = rest.split_once('\u{2}')?;
        let (base, number) = name.strip_prefix(before)?.strip_suffix(after)?.rsplit_once(between)?;
        (!base.is_empty() && number.parse::<usize>().is_ok_and(|n| n >= 2)).then_some(base)
    };
    base().unwrap_or(name)
}

/// Whether two names are the same but for their numbers.
fn same_unnumbered(a: &str, b: &str) -> bool {
    unnumbered(a) == unnumbered(b)
}

/// The name the names of a stored mix's `sources` blend into by their
/// weights ([`core::blend_name`]).
fn blended(sources: &[MixSource]) -> String {
    let names: Vec<&str> = sources.iter().map(|s| s.name.as_str()).collect();
    let weights: Vec<f64> = sources.iter().map(|s| s.weight).collect();
    core::blend_name(&names, &weights)
}

/// The places of `chosen` among a stored mix's `sources`
/// ([`Chosen::source`]): each source is one airfoil's.
fn source_places<'a>(chosen: impl IntoIterator<Item = &'a Chosen>, sources: &[MixSource]) -> Vec<Option<usize>> {
    let mut used = vec![false; sources.len()];
    let place = |c: &Chosen| {
        let source = c.source.as_ref()?;
        let k = (0..sources.len()).find(|&k| !used[k] && sources[k].same_source(source))?;
        used[k] = true;
        Some(k)
    };
    chosen.into_iter().map(place).collect()
}

/// Whether the step from `from` to `to` did no more than open a stored mix.
fn opens(from: &Snapshot, to: &Snapshot) -> bool {
    to.named != from.named && to.stored == from.stored && to.entry.is_some()
}

/// A step of the mix from `from` to `to` in words, as Edit > Undo and Redo
/// name it, `added` where it stored a mix as a new one: another mix begun,
/// opened or made, or what the user changed ([`Changed`]), of
/// [`Changed::Mix`] the airfoils or the weights. Not what the program
/// settles with it: storing the mix also names the fits, the group and the
/// name it is stored with. Empty where the step made no such change.
fn mix_step_words(from: &Snapshot, to: &Snapshot, added: bool) -> String {
    let several = |count: usize| i18n::tf("mixing-step-remove-several", &[("count", count.into())]);
    if to.named != from.named {
        return match (added, to.entry) {
            _ if to.chosen.is_empty() && to.missing.is_empty() => i18n::t("mixing-step-new"),
            (false, Some(entry)) => i18n::tf("mixing-step-adjust", &[("run", entry.run.into())]),
            _ if to.duplicated => i18n::t("mixing-step-duplicate"),
            _ => i18n::t("mixing-step-airfoils"),
        };
    }
    let name = |s: &Snapshot, key: AirfoilKey| s.chosen.iter().find(|c| c.airfoil == key).map(|c| c.name.clone()).unwrap_or_default();
    let keys = |s: &Snapshot| s.chosen.iter().map(|c| c.airfoil).collect::<Vec<_>>();
    let (a, b) = (keys(from), keys(to));
    if a != b {
        let new: Vec<AirfoilKey> = b.iter().copied().filter(|k| !a.contains(k)).collect();
        let removed: Vec<AirfoilKey> = a.iter().copied().filter(|k| !b.contains(k)).collect();
        return match (new.as_slice(), removed.as_slice()) {
            ([one], []) => i18n::tf("mixing-step-add", &[("name", name(to, *one).into())]),
            ([], [one]) => i18n::tf("mixing-step-remove", &[("name", name(from, *one).into())]),
            ([], all) if !all.is_empty() => several(all.len()),
            _ => i18n::t("mixing-step-airfoils"),
        };
    }
    match to.last.filter(|_| to.last != from.last).map(|(_, changed)| changed) {
        Some(Changed::Group) => i18n::t("mixing-step-group"),
        Some(Changed::Fit(key)) => i18n::tf("mixing-step-fit", &[("name", name(to, key).into())]),
        Some(Changed::Lock(key, on)) => i18n::tf(if on { "mixing-step-lock" } else { "mixing-step-unlock" }, &[("name", name(to, key).into())]),
        Some(Changed::Name) => i18n::t("mixing-step-name"),
        Some(Changed::Mix) if from.chosen.iter().zip(&to.chosen).any(|(x, y)| (x.weight, x.locked) != (y.weight, y.locked)) => i18n::t("mixing-step-weights"),
        Some(Changed::Mix) | None => String::new(),
    }
}

impl App {
    /// Switches the window's mode; kept between sessions.
    pub fn set_mode(&mut self, mode: Mode) {
        if self.mode == mode {
            return;
        }
        self.settle_mix();
        self.explorer.grid.close_popup();
        self.mix.grid.close_popup();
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

    /// Brings the mix up to date with the project: the index of its fits
    /// once per change. The airfoils gone from it are let go (of a stored
    /// mix: listed, missing) and the fits gone give way to their airfoil's
    /// newest of the group. Where the sources of a stored mix are is then
    /// asked as when it is opened ([`core::resolve_sources`]): a fit that is
    /// back is mixed again, and a missing source whose airfoil is found is
    /// back in its place. A stored mix that is gone leaves an empty draft,
    /// as no step of the history.
    pub fn refresh_mix(&mut self) {
        let stamp = self.projects.stamp;
        if self.mix.index.as_ref().is_some_and(|i| i.stamp == stamp) {
            return;
        }
        self.mix.index = Some(Index::of(&self.projects));
        if self.mix.entry.is_some_and(|e| !self.holds_mix(e)) {
            self.empty_mix();
            return self.mix_quietly();
        }
        let projects = &self.projects;
        let (chosen, missing) = (&mut self.mix.chosen, &mut self.mix.missing);
        let before: Vec<AirfoilKey> = chosen.iter().map(|c| c.airfoil).collect();
        chosen.retain_mut(|c| {
            c.run = c.run.filter(|&n| projects.run(n).is_some_and(|r| r.airfoil == c.airfoil));
            match projects.airfoil_arc(c.airfoil) {
                Some(airfoil) => c.name = airfoil.outline.display_name().to_string(),
                None if c.source.is_some() => missing.push(Chosen { airfoil: NO_AIRFOIL, ..c.clone() }),
                None => {}
            }
            projects.airfoil_arc(c.airfoil).is_some()
        });
        if let Some((file, run)) = projects.file.as_ref().zip(self.mix.entry.and_then(|e| projects.run(e.run))) {
            let found = core::resolve_sources(file, run);
            // The airfoil of source `k`, and the run it names where that is held.
            let at = |k: usize| match found[k] {
                SourceFit::Run(n) => file.run(n).map(|r| (r.airfoil, Some(n))),
                SourceFit::Fallback(n) => file.run(n).map(|r| (r.airfoil, None)),
                SourceFit::NoFit(key) => Some((key, None)),
                SourceFit::Missing => None,
            };
            let mut places = source_places(chosen.iter().chain(&*missing), run.mix.as_deref().unwrap_or_default());
            let mut of_missing = places.split_off(chosen.len()).into_iter();
            for (i, place) in places.iter().enumerate().filter(|&(i, _)| chosen[i].fit_gone()).collect::<Vec<_>>() {
                let Some((airfoil, Some(n))) = place.and_then(at) else { continue };
                // (Another airfoil of its name may stand in for its own.)
                if airfoil == chosen[i].airfoil || chosen.iter().all(|c| c.airfoil != airfoil) {
                    let c = &mut chosen[i];
                    (c.airfoil, c.name, c.run) = (airfoil, projects.airfoil_name(airfoil).to_string(), Some(n));
                }
            }
            missing.retain(|c| {
                let place = of_missing.next().flatten();
                let Some((airfoil, run)) = place.and_then(at) else { return true };
                if chosen.iter().any(|c| c.airfoil == airfoil) {
                    // A second fit of one airfoil is left out.
                    return run.is_none();
                }
                let i = places.iter().position(|p| *p > place).unwrap_or(chosen.len());
                places.insert(i, place);
                chosen.insert(i, Chosen { airfoil, name: projects.airfoil_name(airfoil).to_string(), run, ..c.clone() });
                false
            });
        }
        if !chosen.iter().map(|c| c.airfoil).eq(before) {
            self.mix.hovered = None;
        }
    }

    /// Whether the project holds stored mix `entry`.
    fn holds_mix(&self, entry: Entry) -> bool {
        self.projects.run_arc(entry.run).is_some_and(|r| r.is_mix() && r.airfoil == entry.airfoil)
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
    /// is still of the group, else its newest of the group that is not made
    /// of the mix itself; none without.
    pub fn mix_fit(&self, i: usize) -> Option<u32> {
        self.fit_in(self.mix.chosen.get(i)?, self.mix_group()?)
    }

    /// [`Self::mix_fit`] of `c` in `group`.
    fn fit_in(&self, c: &Chosen, group: MixGroup) -> Option<u32> {
        let index = self.mix_index()?;
        let picked = c.run.filter(|&n| index.fits_of(c.airfoil, group).any(|m| m == n));
        picked.or_else(|| index.fits_of(c.airfoil, group).find(|&n| self.may_mix(n)))
    }

    /// Whether the mix can take run `number`: not one made of the mix as
    /// the project holds it ([`ProjectFile::is_made_of`]).
    ///
    /// [`ProjectFile::is_made_of`]: spline_airfoil_designer::project::ProjectFile::is_made_of
    pub(crate) fn may_mix(&self, number: u32) -> bool {
        let file = self.projects.file.as_ref();
        !file.zip(self.mix.entry).is_some_and(|(file, entry)| file.is_made_of(number, entry.run))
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
    /// Computed again only when the curves mixed or their weights change:
    /// after another change of the project it is the same mix (its key and
    /// all), of the runs as the project holds them now. None without an
    /// airfoil to mix; the error where the fits do not mix.
    pub fn current_mix(&mut self) -> Option<Result<&Mix, &str>> {
        let mixed = self.mix_weights();
        if mixed.is_empty() {
            self.mix.live = None;
            return None;
        }
        let stamp = self.projects.stamp;
        let from: Vec<(u32, u64)> = mixed.iter().map(|&(_, n, w, _)| (n, w.to_bits())).collect();
        if self.mix.live.as_ref().is_none_or(|l| l.stamp != stamp || l.from != from) {
            let runs: Vec<Arc<Run>> = mixed.iter().filter_map(|&(_, n, _, _)| self.projects.run_arc(n).cloned()).collect();
            let off_chord = match self.projects.file.as_ref() {
                Some(file) => runs.iter().map(|r| off_unit_chord(file, r)).collect(),
                None => vec![],
            };
            let keeps = runs.iter().map(|r| core::keeps_continuity(r)).collect();
            let corners = core::mixed_corners(&runs.iter().map(|r| &**r).zip(mixed.iter().map(|m| m.2)).collect::<Vec<_>>());
            // The mix as last computed, while the same curves are mixed in
            // the same places: a run fitted again under its number, or
            // aligned, is another.
            let same = |m: &Mix| m.runs.len() == runs.len() && m.runs.iter().zip(&runs).all(|(a, b)| Arc::ptr_eq(a, b) || same_curve(a, b));
            let kept = self.mix.live.take().and_then(|l| Some((l.from, l.mix.ok().filter(same)?)));
            let mix = match kept {
                _ if runs.len() != mixed.len() => Err(String::new()),
                Some((was, m)) if was.iter().map(|f| f.1).eq(from.iter().map(|f| f.1)) => Ok(Mix { runs, off_chord, keeps, corners, ..m }),
                kept => {
                    let _s = crate::perf::span("mix");
                    // With other weights its sources stay.
                    let (sources, sources_key) = match kept {
                        Some((_, m)) => (m.sources, m.sources_key),
                        None => (runs.iter().map(|r| core::as_it_lies(r)).collect::<Vec<_>>(), next_sources_key()),
                    };
                    let weights: Vec<f64> = mixed.iter().map(|m| m.2).collect();
                    core::mix_chains(&sources, &weights).map(|fit| {
                        let curves = fit.curves();
                        let facts = Facts::of(&curves);
                        Mix { fit, curves, sources, sources_key, runs, facts, off_chord, keeps, corners, key: next_sources_key() }
                    })
                    .map_err(|e| e.to_string())
                }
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
            .map(|(&(_, n), name)| {
                let fit = self.fit_text(n).unwrap_or_default();
                i18n::tf("mixing-source-tip", &[("name", name.as_str().into()), ("fit", fit.into())])
            })
            .collect();
        let MixState { live, plot, plotted, .. } = &mut self.mix;
        let Some(m) = live.as_ref().and_then(|l| l.mix.as_ref().ok()) else {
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
        let Some(m) = self.mix.live.as_ref().and_then(|l| l.mix.as_ref().ok()) else { return vec![] };
        let joints = &m.facts.joints;
        let chip = |(k, (label, j)): (usize, &(Junction, JunctionMeasure))| {
            let at = crate::report::place_of_junction(self.mix.plot.data(), joints.len() + 1, k, (k + 1) * (OUTLINE_SAMPLES - 1));
            let measured = junction_texts(j.gap, j.tangent_angle.to_degrees(), j.curvature_jump, j.curvature_slope_jump);
            crate::plots::JunctionChip::new(&at, &label.to_string(), m.corners.get(k) == Some(&true), Some(&measured), true, None)
        };
        joints.iter().enumerate().map(chip).collect()
    }

    /// The name the mix's airfoils blend into by their weights
    /// ([`core::blend_name`]): empty without an airfoil mixed.
    pub fn blended_mix_name(&self) -> String {
        let mixed = self.mix_weights();
        let names: Vec<&str> = mixed.iter().map(|m| self.mix.chosen[m.0].name.as_str()).collect();
        let weights: Vec<f64> = mixed.iter().map(|m| m.2).collect();
        core::blend_name(&names, &weights)
    }

    /// The name the mix has of itself: the one the user typed, else the one
    /// its airfoils' names blend into by their weights; "New mix" without
    /// either.
    fn mix_base_name(&self) -> String {
        self.base_name(|| self.blended_mix_name())
    }

    /// The name stored mix `run` has of itself: the one the user typed,
    /// else the one the names of its sources blend into by their weights
    /// as stored. Of a mix on the sheet that is its run, that is
    /// [`Self::mix_base_name`].
    fn run_base_name(&self, run: &Run) -> String {
        self.base_name(|| blended(run.mix.as_deref().unwrap_or_default()))
    }

    /// The one the user typed, else `blended`; "New mix" without either.
    fn base_name(&self, blended: impl FnOnce() -> String) -> String {
        let typed = self.mix.name.trim();
        if !typed.is_empty() {
            return typed.to_string();
        }
        let blended = blended();
        if blended.is_empty() {
            i18n::t("mixing-title-empty")
        } else {
            blended
        }
    }

    /// The name of the mix as the project has it, or would: numbered where
    /// another airfoil has its name.
    pub fn mix_name(&self) -> String {
        match self.mix.entry {
            Some(entry) if self.mix_active().len() >= 2 => self.mix_entry_name(entry.airfoil),
            Some(entry) => self.projects.airfoil_name(entry.airfoil).to_string(),
            None => self.mix_base_name(),
        }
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
        if let Some(why) = self.no_mix_why() {
            return Some(why);
        }
        // (An export takes a name typed first.)
        let entry = self.mix.entry?;
        (!self.holds_mix_shown(entry)).then(|| i18n::tf("mixing-export-update", &[("run", entry.run.into())]))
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
            Some(Err(_)) => self.mix_failed(),
            None => Some(self.group_words("mixing-why-fewer", group, &[])),
        }
    }

    /// Why the fits chosen do not mix, where they do not.
    fn mix_failed(&mut self) -> Option<String> {
        match self.current_mix() {
            Some(Err(e)) => Some(i18n::tf("mixing-why-failed", &[("error", i18n::clause(e).into())])),
            _ => None,
        }
    }

    /// That a mix needs two airfoils, and with one mixed to add another.
    pub(crate) fn needs_two(&self) -> &'static str {
        i18n::s(if self.mix_active().len() == 1 { "mixing-needs-another" } else { "mixing-needs-two" })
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

    /// A name no airfoil of the project but `except` has: the mix's own
    /// ([`Self::mix_base_name`]), else it numbered ("... (2)").
    fn free_mix_name(&self, except: Option<AirfoilKey>) -> String {
        self.free_name(&self.mix_base_name(), except)
    }

    /// A name no airfoil of the project but `except` has: `name`, else it
    /// with the first free number ("... (2)") in place of its own.
    pub(crate) fn free_name(&self, name: &str, except: Option<AirfoilKey>) -> String {
        let taken = |name: &str| self.projects.airfoils().iter().any(|a| Some(a.key) != except && a.outline.display_name() == name);
        if !taken(name) {
            return name.to_string();
        }
        let base = unnumbered(name);
        let numbered = |k: usize| i18n::tf("mixing-name-numbered", &[("name", base.into()), ("count", k.into())]);
        (2..).map(numbered).find(|name| !taken(name)).unwrap_or_default()
    }

    /// The name the stored mix of `airfoil` is updated under. A blended
    /// name keeps the number it has, also where the name without it is free
    /// again.
    fn mix_entry_name(&self, airfoil: AirfoilKey) -> String {
        self.entry_name(airfoil, &self.mix_base_name())
    }

    /// [`Self::mix_entry_name`] of a mix whose own name is `base`. The name
    /// it has stays where it is that one, or, blended, that one but for the
    /// number: also where another airfoil has got it since.
    fn entry_name(&self, airfoil: AirfoilKey, base: &str) -> String {
        let now = self.projects.airfoil_name(airfoil);
        if now == base || self.mix.name.trim().is_empty() && same_unnumbered(base, now) {
            return now.to_string();
        }
        self.free_name(base, Some(airfoil))
    }

    /// The run of the project that is this mix as it is now; none for a
    /// draft, and where the mix differs from its entry.
    #[cfg(test)]
    pub fn mix_in_project(&mut self) -> Option<u32> {
        self.mix.entry.filter(|&e| self.mix_unchanged(e)).map(|e| e.run)
    }

    /// Whether the project holds the mix on the sheet as `entry`, what is
    /// being changed aside: a drag is stored when it ends, a name typed when
    /// its field lets go of the keys.
    fn holds_mix_shown(&mut self, entry: Entry) -> bool {
        self.mix.dragging || if self.name_pending() { self.mix_unchanged_but_name(entry) } else { self.mix_unchanged(entry) }
    }

    /// The entry of the mix on the sheet where its run is what the sheet
    /// shows ([`Self::holds_mix_shown`]): what the title row and the
    /// column's foot say of it. None for a draft, a mix that differs, and
    /// one that cannot be made of what is left of it.
    pub(crate) fn entry_shown(&mut self) -> Option<Entry> {
        self.mix.entry.filter(|&e| self.no_mix_why().is_none() && self.holds_mix_shown(e))
    }

    /// Whether the mix is its entry as the project has it: its sources,
    /// weights and locks, its name, and its curve (a source fitted again
    /// under its number, or aligned, mixes into another).
    fn mix_unchanged(&mut self, entry: Entry) -> bool {
        self.mix_entry_name(entry.airfoil) == self.projects.airfoil_name(entry.airfoil) && self.mix_unchanged_but_name(entry)
    }

    /// [`Self::mix_unchanged`] but for the name: its sources, weights and
    /// locks, and its curve.
    fn mix_unchanged_but_name(&mut self, entry: Entry) -> bool {
        let sources = self.mix_sources();
        let Some(run) = self.projects.run_arc(entry.run).cloned() else { return false };
        if run.mix.as_ref() != Some(&sources) {
            return false;
        }
        matches!(self.current_mix(), Some(Ok(mix)) if mix.fit.section_control_points == run.result.section_control_points && mix.fit.section_knots == run.result.section_knots)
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

    /// The mix as the project stores it ([`core::stored_mix`]), named
    /// `name`.
    fn stored_mix(&mut self, name: &str) -> Result<(Outline, Run), String> {
        let sources = self.mix_sources();
        match self.current_mix() {
            Some(Ok(mix)) => core::stored_mix(&mix.fit, sources, name, core::OUTLINE_POINTS_PER_SIDE, &mix.corners).map_err(|e| e.to_string()),
            Some(Err(e)) => Err(e.to_string()),
            None => Err(self.needs_two().to_string()),
        }
    }

    /// Why stored mix `entry` cannot be updated in place to `outline` and
    /// `run`: its airfoil is being fitted, or the core's reason (it has
    /// other runs, fitted to the points `outline` would replace, 13.7).
    fn entry_refusal(&self, entry: Entry, outline: &Outline, run: &Run) -> Option<String> {
        if let Some(why) = self.delete_mix_why_not(entry.run) {
            return Some(why);
        }
        let sources = run.mix.as_deref().unwrap_or_default();
        self.projects.file.as_ref().and_then(|f| f.mix_update_refusal(entry.run, outline, sources))
    }

    /// Stored mix `entry` as the project holds it, with the name or the
    /// lock the step being taken (`changed`) set: its curve, outline
    /// points, weights, other locks, the fits it names and its date as they
    /// are. Both are the run's own, whatever the sheet shows (another
    /// group, what the project changed under it, no mix): an emptied name
    /// is the one the run's sources blend into by their weights as stored,
    /// numbered as [`Self::mix_entry_name`] numbers it, and a weight is
    /// locked only where at least two of the run's weights stay unlocked
    /// ([`radar::set_locked`]). None where that is what the project holds
    /// (a lock of an airfoil the run does not name, or that its weights
    /// refuse).
    fn labelled_entry(&self, entry: Entry, changed: Changed) -> Option<(Outline, Run)> {
        let file = self.projects.file.as_ref()?;
        let (held, mut run) = (file.airfoil(entry.airfoil)?, file.run(entry.run)?.clone());
        let mut outline = held.outline.clone();
        match changed {
            Changed::Name => outline.name = self.entry_name(entry.airfoil, &self.run_base_name(&run)),
            Changed::Lock(airfoil, on) => {
                let sources = run.mix.as_mut()?;
                let i = self.mix.chosen.iter().position(|c| c.airfoil == airfoil)?;
                let k = source_places(&self.mix.chosen, sources)[i]?;
                let mut locked: Vec<bool> = sources.iter().map(|s| s.locked).collect();
                if radar::set_locked(&mut locked, k, on) {
                    sources[k].locked = on;
                }
            }
            Changed::Mix | Changed::Fit(_) | Changed::Group => return None,
        }
        let same = outline == held.outline && file.run(entry.run).is_some_and(|r| *r == run);
        (!same).then_some((outline, run))
    }

    /// Stores the mix in the project where there is one and the project has
    /// not got it as it is, after a step that `changed` it: over its entry,
    /// its airfoil and run keeping their numbers, or as a new entry, for a
    /// draft and where the entry cannot be updated in place. Of an entry, a
    /// group looked at stores nothing, and a name or a lock is written into
    /// the run as stored ([`Self::labelled_entry`]), also where the sheet
    /// has no mix to store (fewer than two airfoils to mix, fits that do not
    /// mix): a stored mix changes its curve only by a change of what it
    /// mixes or how, and by Update mix. What it did; none, nothing. Part of
    /// the step of the history it is called in ([`Self::mix_change`]).
    fn store_mix(&mut self, changed: Changed) -> Option<StoreKind> {
        let entry = self.mix.entry;
        let labelled = match (entry, changed) {
            (Some(_), Changed::Group) => return None,
            (Some(e), Changed::Name | Changed::Lock(..)) => Some(self.labelled_entry(e, changed)?),
            _ => None,
        };
        if labelled.is_none() && (self.no_mix_why().is_some() || entry.is_some_and(|e| self.mix_unchanged(e))) {
            return None;
        }
        let kept = labelled.is_some();
        let made = match labelled {
            Some(made) => Ok(made),
            None => {
                let name = entry.map_or_else(|| self.free_mix_name(None), |e| self.mix_entry_name(e.airfoil));
                self.stored_mix(&name)
            }
        };
        let (mut outline, run) = match made {
            Ok(made) => made,
            Err(e) => {
                let id = if entry.is_some() { "mixing-status-not-updated" } else { "mixing-status-failed" };
                self.fail(i18n::tf(id, &[("error", i18n::clause(&e).into())]));
                return None;
            }
        };
        let refused = entry.and_then(|e| self.entry_refusal(e, &outline, &run).map(|why| (e.run, why)));
        let over = entry.filter(|_| refused.is_none());
        if entry.is_some() && over.is_none() {
            // A copy: of the run as stored where it is labelled.
            outline.name = if kept { self.free_name(&self.run_base_name(&run), None) } else { self.free_mix_name(None) };
        }
        let name = outline.name.clone();
        let sources = run.mix.clone().unwrap_or_default();
        let file = self.projects.file.as_mut()?;
        let stored = match over {
            Some(entry) => StoreStep::update(file, entry.run, outline, run),
            None => StoreStep::add(file, outline, run),
        };
        let step = match stored {
            Ok(step) => step,
            Err(e) => {
                let id = if over.is_some() { "mixing-status-not-updated" } else { "mixing-status-failed" };
                self.fail(i18n::tf(id, &[("error", i18n::clause(&e.to_string()).into())]));
                return None;
            }
        };
        let ((key, number), kind, replaced) = (step.place(), step.kind(), step.replaces_points());
        if kept {
            let places = source_places(&self.mix.chosen, &sources);
            for (c, k) in self.mix.chosen.iter_mut().zip(places) {
                c.source = k.map(|k| sources[k].clone()).or(c.source.take());
            }
        } else {
            // The mix names the fits it was stored of: a newer one made
            // since is no change of it.
            let active = self.mix_active();
            self.mix.group = self.mix_group();
            let m = &mut self.mix;
            m.chosen.iter_mut().for_each(|c| c.source = None);
            for ((i, n), source) in active.into_iter().zip(sources) {
                (m.chosen[i].run, m.chosen[i].source) = (Some(n), Some(source));
            }
            m.missing.clear();
        }
        let m = &mut self.mix;
        if !m.name.trim().is_empty() {
            m.name = name.clone();
        }
        m.entry = Some(Entry { run: number, airfoil: key });
        self.store_taken(step);
        if over.is_some() && replaced {
            // What was deleted of the airfoil was fitted to the points
            // replaced: restored, it would claim the new ones.
            self.forget_deleted_of(key);
        }
        self.mix_runs_put(&[(key, number)]);
        self.refresh_mix();
        let (name, run) = (("name", name.into()), ("run", number.into()));
        match refused {
            Some((old, why)) => self.set_status(i18n::tf("mixing-status-added-instead", &[name, run, ("old", old.into()), ("error", why.into())])),
            None if over.is_none() => self.set_status(i18n::tf("mixing-status-added", &[name, run])),
            None => {}
        }
        Some(kind)
    }

    /// `step` of the project is of the step of the history being taken;
    /// those taken back before it are gone.
    fn store_taken(&mut self, step: StoreStep) {
        self.mix.stores.truncate(self.mix.stored);
        self.mix.stores.push(Some(step));
        self.mix.stored += 1;
    }

    /// Forgets the deleted runs and searches of airfoil `key`: what they
    /// were fitted to is gone.
    fn forget_deleted_of(&mut self, key: AirfoilKey) {
        for batch in &mut self.projects.deleted {
            batch.forget_runs_of(key);
        }
        self.projects.deleted.retain(|d| !d.is_empty());
    }

    /// Update mix, and Add to project of a mix that has no entry (taken
    /// back, or not stored before): stores the mix as it is, where the
    /// project or undo made it another than its entry. One step of the
    /// mix's history.
    pub fn update_mix(&mut self) {
        if let Some(why) = self.no_mix_why() {
            return self.fail(why);
        }
        self.settle_mix();
        self.mix_quietly();
        let kind = self.store_mix(Changed::Mix);
        self.mix_step_taken();
        if let (Some(StoreKind::Updated), Some(entry)) = (kind, self.mix.entry) {
            let name = self.projects.airfoil_name(entry.airfoil).to_string();
            self.set_status(i18n::tf("mixing-status-updated", &[("name", name.into()), ("run", entry.run.into())]));
        }
    }

    /// Stores a draft that became a mix by what changed in the project (an
    /// airfoil chosen before it had a fit): part of the step that chose it.
    /// One that was a mix already is not stored by itself: undo took it out
    /// of the project, or storing it failed.
    pub(crate) fn store_draft(&mut self) {
        let m = &self.mix;
        let draft = m.entry.is_none() && m.chosen.len() >= 2;
        let waits = draft && self.no_mix_why().is_some();
        let waited = std::mem::replace(&mut self.mix.waits, waits);
        if draft && waited && !waits && !self.mix.history.0.can_redo() {
            self.store_mix(Changed::Mix);
            self.mix_quietly();
        }
    }

    /// What follows mixes put in the project at `places`, each the airfoil
    /// and the number of its run, as a fit added ([`App::add_run`]): the
    /// project modified, the log following the last of them, the selection
    /// kept to what the project holds, and the last of the airfoil on
    /// screen shown again (its outline may be new).
    fn mix_runs_put(&mut self, places: &[(AirfoilKey, u32)]) {
        self.projects.changed();
        places.iter().for_each(|&(_, number)| self.explorer.follow.added(number));
        self.retain_selection();
        let shown = places.iter().rev().find(|&&(key, _)| self.projects.of_current(key));
        if let Some(run) = shown.and_then(|&(_, number)| self.projects.run(number)).cloned() {
            if !self.fitting() {
                self.show_run(&run);
            } else if !self.being_fitted(run.airfoil) {
                // (A running fit keeps the screen.)
                self.show_later(Some(&run));
            }
        }
        self.explorer.forget_points();
        self.refresh_comparison();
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
    /// place. One step of the mix's history, with the mixes opened just
    /// before it and not changed: looking through the list with the keys is
    /// one step, which Undo takes back to where it began. The mix on the
    /// sheet already is none, where the project holds it as it is or
    /// opening it again changes nothing.
    pub fn adjust_mix(&mut self, number: u32) {
        if !self.projects.run(number).is_some_and(Run::is_mix) {
            return self.set_status(i18n::tf("mixing-not-a-mix", &[("run", number.into())]));
        }
        self.settle_mix();
        self.refresh_mix();
        let shown = self.mix.entry.filter(|e| e.run == number);
        if shown.is_none_or(|e| !self.mix_unchanged(e)) {
            let history = &self.mix.history.0;
            let opened = history.undo_step(history.current()).is_some_and(|(to, from)| opens(from, to));
            let recorded = history.current().clone();
            let before = (self.mix.named, self.mix.duplicated);
            self.mix_step(|app| {
                app.load_mix(number);
                let another = std::mem::replace(&mut app.mix.named, before.0);
                let was = std::mem::replace(&mut app.mix.duplicated, before.1);
                if shown.is_none() || app.mix_snapshot() != *app.mix.history.0.current() {
                    (app.mix.named, app.mix.duplicated) = (another, was);
                }
            });
            if self.mix.named == before.0 {
                // No step: the last one stays as recorded, which names it.
                self.mix.history.0.restored(recorded);
            } else if opened {
                self.mix.history.0.join_last();
            }
        }
        self.set_mode(Mode::Mixing);
        let name = self.mix.entry.map(|e| self.projects.airfoil_name(e.airfoil).to_string()).unwrap_or_default();
        self.set_status(i18n::tf("mixing-status-adjusting", &[("name", name.into()), ("run", number.into())]));
    }

    /// Puts stored mix `number` on the sheet, its sources, weights and
    /// locks restored: its sources are listed as missing, of which
    /// [`Self::refresh_mix`] finds those that the project holds. A source
    /// whose run is gone takes its airfoil's newest fit of the group (the
    /// notice says so); one whose airfoil is gone stays missing, left out of
    /// the mix.
    fn load_mix(&mut self, number: u32) {
        let Some(run) = self.projects.run_arc(number).filter(|r| r.is_mix()).cloned() else { return };
        let sources = run.mix.as_deref().unwrap_or_default();
        self.empty_mix();
        let missing = |s: &MixSource| Chosen { airfoil: NO_AIRFOIL, name: s.name.clone(), run: None, weight: s.weight, locked: s.locked, source: Some(s.clone()) };
        self.mix.missing = sources.iter().map(missing).collect();
        self.mix.group = Some(MixGroup::of(&run.result));
        self.mix.entry = Some(Entry { run: number, airfoil: run.airfoil });
        self.mix.index = None;
        self.refresh_mix();
        // A name blended of the sources as stored goes on blending; another
        // is the user's.
        let name = self.projects.airfoil_name(run.airfoil);
        if !same_unnumbered(&blended(sources), name) {
            self.mix.name = name.to_string();
        }
    }

    /// Duplicate mix: a copy of stored mix `number`, its outline and run as
    /// the project stores them (its curve, whatever became of its sources
    /// since), the run dated now and unaligned, added as a new entry of its
    /// own under its name numbered, and opened on the sheet. One step of the
    /// mix's history, after the step of a name being typed, which is taken
    /// first: the copy is named from the name the first has then.
    pub fn duplicate_mix(&mut self, number: u32) {
        self.settle_mix();
        let Some(file) = self.projects.file.as_ref() else { return };
        let Some(run) = file.run(number).filter(|r| r.is_mix()) else { return };
        let Some(outline) = file.airfoil(run.airfoil).map(|a| a.outline.clone()) else { return };
        let name = self.free_name(outline.display_name(), None);
        let outline = Outline { name: name.clone(), filename: String::new(), ..outline };
        let copy = Run { timestamp: now_iso(), transform: None, ..run.clone() };
        self.mix_step(|app| {
            let Some(file) = app.projects.file.as_mut() else { return };
            match StoreStep::add(file, outline, copy) {
                Ok(step) => {
                    let (key, copy) = step.place();
                    app.store_taken(step);
                    app.mix_runs_put(&[(key, copy)]);
                    app.load_mix(copy);
                    app.mix.duplicated = true;
                    app.set_status(i18n::tf("mixing-status-added", &[("name", name.into()), ("run", copy.into())]));
                }
                Err(e) => app.fail(i18n::tf("mixing-status-failed", &[("error", i18n::clause(&e.to_string()).into())])),
            }
        });
    }

    /// Why stored mix `number` can neither be deleted nor updated now: its
    /// airfoil is being fitted.
    pub(crate) fn delete_mix_why_not(&self, number: u32) -> Option<String> {
        let airfoil = self.projects.run(number)?.airfoil;
        self.being_fitted(airfoil).then(|| i18n::tf("mixing-being-fitted", &[("name", self.projects.airfoil_name(airfoil).into())]))
    }

    /// Delete mix: [`Self::delete_mixes`] of the one mix `number`.
    #[cfg(test)]
    pub fn delete_mix(&mut self, number: u32) {
        self.delete_mixes(&[number], false);
    }

    /// Takes the stored mixes `numbers` out of the project, and their
    /// airfoils where the project has nothing else of them; with `draft`
    /// the draft on the sheet is let go too. Where the one on the sheet
    /// goes, the one under it in the list is opened (of the last, the one
    /// over it: [`App::mix_after`]), or an empty draft. Not asked about: one
    /// step of the mix's history, which Undo takes back, as the status line
    /// says.
    pub(crate) fn delete_mixes(&mut self, numbers: &[u32], draft: bool) {
        if let Some(why) = numbers.iter().find_map(|&n| self.delete_mix_why_not(n)) {
            return self.fail(why);
        }
        let open = match self.mix.entry {
            Some(e) => numbers.contains(&e.run),
            None => draft,
        };
        let next = if open { self.mix_after(numbers) } else { None };
        if numbers.is_empty() {
            return match next {
                Some(number) => self.adjust_mix(number),
                None if draft => self.new_mix(),
                None => {}
            };
        }
        let deleted = self.mix_step(|app| {
            let mut deleted = Vec::new();
            for &number in numbers {
                let Some(file) = app.projects.file.as_mut() else { break };
                match StoreStep::delete(file, number) {
                    Ok(step) => {
                        if step.changes_airfoil() {
                            app.forget_deleted_of(step.place().0);
                        }
                        deleted.push((number, step.name().to_string()));
                        app.store_taken(step);
                    }
                    Err(e) => app.fail(e.to_string()),
                }
            }
            if !deleted.is_empty() {
                app.rows_taken_out();
                match next {
                    Some(next) if open => app.load_mix(next),
                    _ if open => app.empty_mix(),
                    _ => {}
                }
                app.refresh_mix();
            }
            deleted
        });
        if deleted.len() == numbers.len() {
            let (number, name) = &deleted[0];
            self.set_status(match deleted.len() {
                1 => i18n::tf("mixing-status-deleted", &[("name", name.as_str().into()), ("run", (*number).into())]),
                count => i18n::tf("mixing-status-deleted-several", &[("count", count.into())]),
            });
        }
    }

    /// Why Mix selected airfoils, an item of Fitting, is not available:
    /// nothing selected, or none of the selected airfoils has a fit.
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
    /// its newest fit of it. Equal weights. One step of the mix's history,
    /// which stores the mix as a new entry.
    pub fn mix_selected_airfoils(&mut self) {
        if let Some(why) = self.mix_selected_why_not() {
            return self.set_status(why);
        }
        let selected = self.selected_airfoils();
        let airfoils: Vec<AirfoilKey> = self.airfoils_in_log_order().into_iter().filter(|k| selected.contains(k)).collect();
        // The selected runs (a search's: the fit it ended on) of each
        // airfoil, newest first: found once, however many are selected.
        let mut runs: HashMap<AirfoilKey, Vec<&Run>> = HashMap::new();
        for r in self.projects.selected.iter().filter(|r| !matches!(r, Row::Airfoil(_))).filter_map(|&r| self.run_of_row(r)) {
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
                Chosen { airfoil: key, name: self.projects.airfoil_name(key).to_string(), run, weight, locked: false, source: None }
            })
            .collect();
        drop(runs);
        let count = chosen.len();
        self.mix_step(|app| {
            app.empty_mix();
            app.mix.chosen = chosen;
            app.mix.group = group;
            app.refresh_mix();
            app.store_mix(Changed::Mix);
        });
        self.set_mode(Mode::Mixing);
        self.set_status(i18n::tf("mixing-status-mixing", &[("count", count.into())]));
    }

    /// Why New mix is not available: a draft is a new mix already.
    pub(crate) fn new_mix_why_not(&self) -> Option<&'static str> {
        self.mix.entry.is_none().then(|| i18n::s("mixing-new-why"))
    }

    /// New mix: another entry of the list, empty until airfoils are added;
    /// the one before stays in the project as it is. The group stays. One
    /// step of the mix's history.
    pub fn new_mix(&mut self) {
        if !self.mix_is_empty() || !self.mix.name.trim().is_empty() {
            self.mix_step(Self::empty_mix);
        }
        self.set_status(i18n::t("mixing-status-new"));
    }

    /// Whether the mix is an empty draft.
    pub(crate) fn mix_is_empty(&self) -> bool {
        self.mix.entry.is_none() && self.mix.chosen.is_empty() && self.mix.missing.is_empty()
    }

    /// Puts an empty draft on the sheet, its name blended again; the group
    /// stays.
    fn empty_mix(&mut self) {
        let m = &mut self.mix;
        m.chosen.clear();
        m.missing.clear();
        m.name.clear();
        (m.entry, m.hovered, m.duplicated) = (None, None, false);
        m.mixes += 1;
        m.named = m.mixes;
    }

    /// The mix as the File menu's exports write it in Mixing, a name typed
    /// taken first: of an entry its run, as the project stores it and
    /// Fitting writes it (aligned where it is aligned); of a draft the fit
    /// and outline the project would store, named by the mix. Why not, where
    /// there is no mix to write or the entry is another.
    pub(crate) fn mix_export(&mut self) -> Result<(Run, AirfoilData), String> {
        self.settle_mix();
        if let Some(why) = self.mix_why_not() {
            return Err(why);
        }
        let file = self.projects.file.as_ref();
        if let Some((file, run)) = file.zip(self.mix.entry).and_then(|(f, e)| f.run(e.run).map(|r| (f, r))) {
            let airfoil = file.sections_of(run).map_err(|e| e.to_string())?;
            return Ok((run.clone(), airfoil));
        }
        let name = self.mix_name();
        let (outline, run) = self.stored_mix(&name)?;
        let cut = run.cut.as_ref().ok_or_else(|| self.needs_two().to_string())?;
        let airfoil = outline.with_cut(cut, run.spline_config.split()).map_err(|e| e.to_string())?;
        Ok((run, airfoil))
    }

    /// The mix as a step of its history keeps it.
    fn mix_snapshot(&self) -> Snapshot {
        let m = &self.mix;
        let (chosen, missing, name) = (m.chosen.clone(), m.missing.clone(), m.name.trim().to_string());
        Snapshot { chosen, group: m.group, entry: m.entry, missing, name, named: m.named, duplicated: m.duplicated, stored: m.stored, last: m.last }
    }

    /// Another project opened, or a new one: the mix, its name and its
    /// history, with what it stored, were of the project before, and are
    /// let go (the group stays chosen for the session). A project opened
    /// again has airfoils and runs of the same keys and numbers, so a mix
    /// left here would be taken for one of its own.
    pub(crate) fn forget_mix(&mut self) {
        self.empty_mix();
        (self.mix.stores, self.mix.stored, self.mix.waits) = (vec![], 0, false);
        (self.mix.list, self.mix.cells, self.mix.row_shown) = (None, Default::default(), None);
        self.mix.probe = Default::default();
        self.mix.grid.close_popup();
        self.mix.history = MixHistory(History::new(self.mix_snapshot()));
        self.mix.forget_typed = true;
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
        // What no step of the history can take back any more is let go.
        let oldest = h.oldest().stored;
        self.mix.stores.iter_mut().take(oldest).rev().take_while(|s| s.is_some()).for_each(|s| *s = None);
    }

    /// Makes `change` one step of the mix's history: what the program
    /// changed before it is not part of the step. For what opens, begins or
    /// deletes a mix; a change of the mix itself is [`Self::mix_change`].
    pub(crate) fn mix_step<R>(&mut self, change: impl FnOnce(&mut Self) -> R) -> R {
        self.settle_mix();
        self.one_step(change)
    }

    /// The step of [`Self::mix_step`] and [`Self::mix_change`], once each has
    /// settled or taken what was pending.
    fn one_step<R>(&mut self, change: impl FnOnce(&mut Self) -> R) -> R {
        self.mix_quietly();
        let r = change(self);
        self.mix_step_taken();
        r
    }

    /// Makes `change` of the mix one step of its history, stored in the
    /// project with it as what it `changed` says ([`Self::store_mix`]). A
    /// drag of the chart goes on: a number typed and not entered is taken
    /// as the press on a handle takes the keys from its field.
    pub(crate) fn mix_change<R>(&mut self, changed: Changed, change: impl FnOnce(&mut Self) -> R) -> R {
        self.take_name();
        self.one_step(|app| {
            let r = change(app);
            app.store_changed(changed);
            r
        })
    }

    /// Notes and stores what the step being taken `changed`, where the mix
    /// is another than the history's last step.
    pub(crate) fn store_changed(&mut self, changed: Changed) {
        if self.mix_snapshot() != *self.mix.history.0.current() {
            self.mix.last = Some((self.mix.last.map_or(1, |(n, _)| n + 1), changed));
            self.store_mix(changed);
        }
    }

    /// Whether a name typed is not taken yet ([`Self::take_name`]).
    pub(crate) fn name_pending(&self) -> bool {
        self.mix.name.trim() != self.mix.history.0.current().name
    }

    /// Takes the name typed as a step of the mix's history, stored in the
    /// project: when the field lets go of the keys, and before any other
    /// step or a save. The mix is brought up to date with the project first:
    /// a change of it may have let the mix go, and its name with it.
    pub(crate) fn take_name(&mut self) {
        if !self.name_pending() {
            return;
        }
        self.refresh_mix();
        if !self.name_pending() {
            return;
        }
        let before = self.mix.history.0.current().name.clone();
        let typed = std::mem::replace(&mut self.mix.name, before);
        self.mix_quietly();
        self.mix.name = typed;
        self.store_changed(Changed::Name);
        self.mix_step_taken();
    }

    /// Ends a drag of the chart that runs as its end would (a step of its
    /// own where it changed the weights, stored in the project) and has the
    /// chart let go of its handle.
    pub(crate) fn end_drag(&mut self) {
        if !std::mem::take(&mut self.mix.dragging) {
            return;
        }
        self.mix.let_go = true;
        self.store_changed(Changed::Mix);
        self.mix_step_taken();
    }

    /// Settles what is pending in the mix: a drag of the chart held ends as
    /// its end would ([`Self::end_drag`]) and a name typed is taken
    /// ([`Self::take_name`]), each a step where it changed the mix. Before
    /// undo or redo moves through the history, so that Undo takes back such
    /// a drag, not the step before it; before another mix is opened, begun,
    /// stored or exported and the project is saved; and before the column
    /// goes with the chart, which alone notices that the button is let go.
    pub(crate) fn settle_mix(&mut self) {
        self.end_drag();
        self.take_name();
    }

    pub fn mix_can_undo(&self) -> bool {
        self.mix.history.0.can_undo()
    }

    pub fn mix_can_redo(&self) -> bool {
        self.mix.history.0.can_redo()
    }

    /// What the step from `from` to `to` stored or deleted, its places in
    /// [`MixState::stores`]; empty for a step of the mix itself.
    fn stores_between(&self, from: &Snapshot, to: &Snapshot) -> Range<usize> {
        let end = from.stored.max(to.stored).min(self.mix.stores.len());
        from.stored.min(to.stored).min(end)..end
    }

    /// Why the stores at `range` cannot be taken back or again now: an
    /// airfoil they change is being fitted.
    fn stores_busy(&self, range: Range<usize>) -> Option<&'static str> {
        let busy = self.mix.stores[range].iter().flatten().any(|s| self.being_fitted(s.place().0));
        busy.then(crate::app::busy)
    }

    /// Why Undo waits for the fit that runs.
    pub(crate) fn mix_undo_busy(&self) -> Option<&'static str> {
        let history = &self.mix.history.0;
        history.undo_step(history.current()).and_then(|(from, to)| self.stores_busy(self.stores_between(from, to)))
    }

    /// Why Redo waits for the fit that runs.
    pub(crate) fn mix_redo_busy(&self) -> Option<&'static str> {
        self.mix.history.0.redo_step().and_then(|(from, to)| self.stores_busy(self.stores_between(from, to)))
    }

    /// Edit > Undo in Mixing: the mix as it was before its last step, and
    /// the project with it ([`Self::take_stored`]).
    pub fn mix_undo(&mut self) {
        self.settle_mix();
        if let Some(busy) = self.mix_undo_busy() {
            return self.set_status(busy);
        }
        let now = self.mix_snapshot();
        let from = self.mix.history.0.current().clone();
        if let Some(state) = self.mix.history.0.undo(&now) {
            self.take_stores(self.stores_between(&from, &state), true);
            self.restore_mix(state);
        }
    }

    /// Edit > Redo in Mixing.
    pub fn mix_redo(&mut self) {
        self.settle_mix();
        if let Some(busy) = self.mix_redo_busy() {
            return self.set_status(busy);
        }
        let now = self.mix_snapshot();
        let from = self.mix.history.0.current().clone();
        if let Some(state) = self.mix.history.0.redo(&now) {
            self.take_stores(self.stores_between(&from, &state), false);
            self.restore_mix(state);
        }
    }

    /// Takes the stores at `range` back (`back`, the last first) or again;
    /// the status line says of a mix added or deleted where it went, of
    /// several deleted how many, and why one could not be. What follows a
    /// change of the project is done after them all, not for each.
    fn take_stores(&mut self, range: Range<usize>, back: bool) {
        let stores: Vec<usize> = if back { range.rev().collect() } else { range.collect() };
        let (mut said, mut deleted, mut failed) = (None, 0, None);
        let mut places = Vec::new();
        for i in stores {
            match self.take_stored(i, back) {
                Ok(Some(Taken { place, kind, words })) => {
                    places.push(place);
                    deleted += usize::from(kind == StoreKind::Deleted);
                    said = words.or(said);
                }
                Ok(None) => {}
                Err(why) => failed = failed.or(Some(why)),
            }
        }
        let (put, out): (Vec<_>, Vec<_>) = places.into_iter().partition(|&(_, number)| self.projects.run(number).is_some());
        if !out.is_empty() {
            self.rows_taken_out();
        }
        if !put.is_empty() {
            self.mix_runs_put(&put);
        }
        match (failed, said) {
            (Some(why), _) => self.fail(why),
            (None, Some(_)) if deleted >= 2 => {
                let id = if back { "mixing-status-delete-several-undone" } else { "mixing-status-deleted-several" };
                self.set_status(i18n::tf(id, &[("count", deleted.into())]));
            }
            (None, Some(words)) => self.set_status(words),
            (None, None) => {}
        }
    }

    /// Takes what a step stored or deleted ([`MixState::stores`]) back
    /// (`back`) or again, in the project alone: what follows is for the
    /// caller ([`Self::take_stores`]). Where the project changed so that it
    /// cannot ([`StoreStep::refusal`]), or runs deleted from the mix's
    /// airfoil can still be restored to it and the step would put other
    /// points under them, the project stays as it is, and why:
    /// the step is passed, so the steps before it stay within reach.
    fn take_stored(&mut self, i: usize, back: bool) -> Result<Option<Taken>, String> {
        let (Some(Some(step)), Some(file)) = (self.mix.stores.get_mut(i), self.projects.file.as_mut()) else { return Ok(None) };
        let (key, number) = step.place();
        let deleted = || {
            let airfoil = step.replaces_points().then_some(key);
            let held = self.projects.deleted.iter().any(|d| d.holds(airfoil, number));
            held.then(|| i18n::tf("mixing-step-deleted", &[("name", step.name().into())]))
        };
        if let Some(reason) = step.refusal(file, back).or_else(deleted) {
            let id = if back { "mixing-status-not-undone" } else { "mixing-status-not-redone" };
            return Err(i18n::tf(id, &[("error", reason.into())]));
        }
        step.take(file, back).map_err(|e| e.to_string())?;
        let kind = step.kind();
        let said = match (kind, back) {
            (StoreKind::Added, true) => Some("mixing-status-add-undone"),
            (StoreKind::Added, false) => Some("mixing-status-added"),
            (StoreKind::Deleted, true) => Some("mixing-status-delete-undone"),
            (StoreKind::Deleted, false) => Some("mixing-status-deleted"),
            (StoreKind::Updated, _) => None,
        };
        let words = said.map(|id| i18n::tf(id, &[("name", step.name().into()), ("run", number.into())]));
        Ok(Some(Taken { place: (key, number), kind, words }))
    }

    /// Puts a step of the history back, brought up to date with the
    /// project: an airfoil it names may be gone since, and where its entry
    /// is, the mix is a draft.
    fn restore_mix(&mut self, state: Snapshot) {
        let Snapshot { chosen, group, entry, missing, name, named, duplicated, stored, last } = state;
        let m = &mut self.mix;
        (m.chosen, m.group, m.entry, m.missing) = (chosen, group, entry, missing);
        (m.name, m.named, m.duplicated) = (name, named, duplicated);
        (m.stored, m.last) = (stored, last);
        (m.hovered, m.index, m.waits) = (None, None, false);
        if entry.is_some_and(|e| !self.holds_mix(e)) {
            self.mix.entry = None;
            self.mix.missing.clear();
            self.mix.chosen.iter_mut().for_each(|c| c.source = None);
        }
        self.refresh_mix();
        self.mix_quietly();
    }

    /// A step of the history from `from` to `to` in words: a mix deleted,
    /// else what changed of the mix ([`mix_step_words`]), else the mix
    /// stored as it was.
    fn step_of_mix_words(&self, from: &Snapshot, to: &Snapshot) -> String {
        let stores: Vec<&StoreStep> = self.mix.stores[self.stores_between(from, to)].iter().flatten().collect();
        let deleted: Vec<_> = stores.iter().filter(|s| s.kind() == StoreKind::Deleted).collect();
        match deleted.as_slice() {
            [] => {}
            [step] => return i18n::tf("mixing-step-delete", &[("name", step.name().into())]),
            several => return i18n::tf("mixing-step-delete-several", &[("count", several.len().into())]),
        }
        let words = mix_step_words(from, to, stores.iter().any(|s| s.kind() == StoreKind::Added));
        match stores.last() {
            _ if !words.is_empty() => words,
            Some(step) if step.kind() == StoreKind::Added => i18n::tf("mixing-step-store", &[("name", step.name().into())]),
            Some(step) => i18n::tf("mixing-step-update", &[("run", step.place().1.into())]),
            // A source gone taken off a mix that is none without it.
            None if to.missing.len() < from.missing.len() => i18n::tf("mixing-step-remove-several", &[("count", (from.missing.len() - to.missing.len()).into())]),
            None => words,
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
            i18n::tf("window-undo-step", &[("step", step.replace('&', "&&").into())])
        }
    }

    /// Edit > Redo in Mixing as it names its step.
    pub fn mix_redo_text(&self) -> String {
        let step = self.mix.history.0.redo_step().map(|(from, to)| self.step_of_mix_words(from, to)).unwrap_or_default();
        if step.is_empty() {
            i18n::t("window-redo")
        } else {
            i18n::tf("window-redo-step", &[("step", step.replace('&', "&&").into())])
        }
    }

    /// Whether `airfoil` is the mix's own, or has no fits of the group but
    /// ones made of the mix ([`Self::may_mix`]).
    fn made_of_the_mix(&self, airfoil: AirfoilKey) -> bool {
        let fits = self.mix_fits_of(airfoil);
        self.mix.entry.is_some_and(|e| e.airfoil == airfoil) || (!fits.is_empty() && !fits.into_iter().any(|n| self.may_mix(n)))
    }

    /// Why an airfoil cannot be added to the mix: it is in it already, it is
    /// the mix itself or made of it, or it has no fit of the group.
    pub fn mix_add_refusal(&self, airfoil: AirfoilKey) -> Option<String> {
        if self.mix.entry.is_some_and(|e| e.airfoil == airfoil) {
            return Some(i18n::t("mixing-popup-itself"));
        }
        if self.mix.chosen.iter().any(|c| c.airfoil == airfoil) {
            return Some(i18n::t("mixing-popup-chosen"));
        }
        match self.mix_group() {
            Some(group) if self.mix_fits_of(airfoil).is_empty() => Some(self.group_words("mixing-popup-no-fit", group, &[])),
            Some(_) if self.made_of_the_mix(airfoil) => Some(i18n::t("mixing-popup-made-of-it")),
            None => Some(i18n::t("mixing-why-no-fits")),
            Some(_) => None,
        }
    }

    /// Adds `airfoil` to the mix, its newest fit of the group mixed: its
    /// weight is taken from the unlocked weights only ([`radar::add`]).
    /// One without a fit of the group joins left out of the mix.
    pub fn choose_airfoil(&mut self, airfoil: AirfoilKey) -> bool {
        if self.mix.chosen.iter().any(|c| c.airfoil == airfoil) || self.made_of_the_mix(airfoil) {
            return false;
        }
        let Some(a) = self.projects.airfoil_arc(airfoil) else { return false };
        let name = a.outline.display_name().to_string();
        self.mix_change(Changed::Mix, |app| {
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
            app.mix.chosen.push(Chosen { airfoil, name, run: None, weight, locked: false, source: None });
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
        self.mix_change(Changed::Mix, |app| {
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
            app.end_emptied_mix();
            app.refresh_mix();
        });
    }

    /// Takes source `k` of the stored mix, whose airfoil is gone, off the
    /// list.
    pub fn remove_missing(&mut self, k: usize) {
        if k < self.mix.missing.len() {
            self.mix_change(Changed::Mix, |app| {
                app.mix.missing.remove(k);
                app.mix.changed = true;
                app.end_emptied_mix();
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
        self.mix_change(Changed::Mix, |app| {
            let mut k = 0;
            app.mix.chosen.retain(|_| {
                k += 1;
                !unfitted.contains(&(k - 1))
            });
            app.mix.missing.clear();
            app.mix.hovered = None;
            app.mix.changed = true;
            app.end_emptied_mix();
            app.refresh_mix();
        });
    }

    /// A mix whose every airfoil was taken off the list is an empty draft:
    /// its entry stays in the project as it was.
    fn end_emptied_mix(&mut self) {
        if self.mix.chosen.is_empty() && self.mix.missing.is_empty() {
            self.mix.entry = None;
            self.mix.name.clear();
        }
    }

    /// Equal weights: the unlocked airfoils mixed get equal shares of what
    /// the locked leave ([`radar::equalize`]).
    pub fn equal_mix_weights(&mut self) -> bool {
        self.mix_change(Changed::Mix, |app| {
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
            return Some(self.needs_two().to_string());
        }
        let (mut w, l) = weights_of(&self.mix.chosen, &active);
        (!radar::equalize(&mut w, &l)).then(|| i18n::t("mixing-equal-done"))
    }

    /// Sets the weight of chosen airfoil `i`, the other unlocked weights
    /// making room ([`radar::set_weight`]).
    pub fn set_mix_weight(&mut self, i: usize, value: f64) -> bool {
        let active: Vec<usize> = self.mix_active().into_iter().map(|(k, _)| k).collect();
        let Some(k) = active.iter().position(|&a| a == i) else { return false };
        self.mix_change(Changed::Mix, |app| {
            let (mut w, l) = weights_of(&app.mix.chosen, &active);
            let changed = radar::set_weight(&mut w, &l, k, value);
            write_back(&mut app.mix.chosen, &active, &w, &l);
            app.mix.changed |= changed;
            changed
        })
    }

    /// The mix's own group: that of an entry's run, of a draft the group
    /// mixed.
    fn own_group(&self) -> Option<MixGroup> {
        let run = self.mix.entry.and_then(|e| self.projects.run_arc(e.run));
        run.map(|r| MixGroup::of(&r.result)).or_else(|| self.mix_group())
    }

    /// The locks of the airfoils mixed that the lock rule counts, in their
    /// order: in the mix's own group those it shows; while another is
    /// looked at those set, also where that group releases them all, as too
    /// few would stay unlocked ([`weights_of`]).
    pub(crate) fn locks_counted(&self) -> Vec<bool> {
        let own = self.own_group() == self.mix_group();
        self.mix_weights().into_iter().map(|(i, _, _, shown)| if own { shown } else { self.mix.chosen[i].locked }).collect()
    }

    /// Locks or unlocks the weight of chosen airfoil `i`. The weights the
    /// mix has in its own group stay, whichever group is looked at: they are
    /// set as that group settles them, so the lock holds there what it
    /// shows, also where an airfoil left out has a share of the weights set.
    /// Refused, nothing changed, where fewer than two weights would stay
    /// unlocked ([`radar::set_locked`]).
    pub fn set_mix_locked(&mut self, i: usize, on: bool) -> bool {
        let active: Vec<usize> = self.mix_active().into_iter().map(|(k, _)| k).collect();
        let Some(k) = active.iter().position(|&a| a == i) else { return false };
        let mut locks = self.locks_counted();
        if !radar::set_locked(&mut locks, k, on) {
            return false;
        }
        let group = self.own_group();
        let fitted = |c: &Chosen| group.is_some_and(|g| self.fit_in(c, g).is_some());
        let own: Vec<usize> = (0..self.mix.chosen.len()).filter(|&k| fitted(&self.mix.chosen[k])).collect();
        self.mix_change(Changed::Lock(self.mix.chosen[i].airfoil, on), |app| {
            let chosen = &mut app.mix.chosen;
            let (weights, _) = weights_of(chosen, &own);
            own.into_iter().zip(weights).for_each(|(k, w)| chosen[k].weight = w);
            active.into_iter().zip(locks).for_each(|(k, l)| chosen[k].locked = l);
            app.mix.changed = true;
        });
        true
    }

    /// Mixes fit `run` of each chosen airfoil `i` of `fits`.
    pub fn set_mix_runs(&mut self, fits: &[(usize, u32)]) {
        let differs = |&&(i, run): &&(usize, u32)| self.mix.chosen.get(i).is_some_and(|c| c.run != Some(run));
        let Some(&(first, _)) = fits.iter().find(differs) else { return };
        self.mix_change(Changed::Fit(self.mix.chosen[first].airfoil), |app| {
            for &(i, run) in fits {
                if let Some(c) = app.mix.chosen.get_mut(i).filter(|c| c.run != Some(run)) {
                    c.run = Some(run);
                    app.mix.changed = true;
                }
            }
        });
    }

    /// Mixes the fits of `group`, remembered for the session. A step of the
    /// mix's history that stores nothing of a stored mix: its run stays as
    /// it was, the column offers Update mix where the mix of `group` differs
    /// from it, and the fits picked stay picked for when its group is back.
    pub fn set_mix_group(&mut self, group: MixGroup) {
        self.mix_change(Changed::Group, |app| {
            if app.mix_group() != Some(group) {
                app.mix.changed = true;
            }
            app.mix.group = Some(group);
            app.refresh_mix();
        });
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
            self.mix.spare = shown.spare;
        }
        // The chart takes what the other groups leave of the column's
        // height, so the column scrolls only where that is less than the
        // chart's least.
        let room = shown.spare + chart;
        if self.mix.chart_room.is_none_or(|r| (r - room).abs() > 0.5) {
            self.mix.chart_room = Some(room);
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
        self.group_words("mixing-state", group, &[("airfoils", n.into())])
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
        let items: Vec<String> = groups.iter().map(|&(g, _)| self.group_words("mixing-group", g, &[])).collect();
        let counts: Vec<String> = groups.iter().map(|&(_, n)| i18n::tf("mixing-group-airfoils", &[("airfoils", n.into())])).collect();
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
        let field = crate::sidebar::place(ui, row.control, "mix_name", |ui| widgets::text_field(ui, &p, "mix_name", &mut name, row.control.width(), &hint));
        let label = i18n::s("mixing-label-name");
        // Named "Name" for a screen reader, not by its hint.
        field.widget_info(|| {
            let mut info = egui::WidgetInfo::text_edit(true, "", &name, &hint);
            info.label = Some(label.to_string());
            info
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
        let why = self.equal_why_not();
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
            let room = (self.mix.chart_room.unwrap_or(f32::INFINITY) - 1.0).floor();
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
            if self.mix_is_empty() {
                return;
            }
            let note = self.mix_failed().unwrap_or_else(|| i18n::t("mixing-facts-none"));
            let galley = crate::sidebar::wrapped(ui, &note, head.control.right() - head.label.left(), size::PLAN_LINES, p.pencil);
            let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), galley.size().y), Sense::hover());
            ui.painter().galley(egui::pos2(head.label.left(), rect.top()), galley, p.pencil);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &note));
            ui.add_space(size::INSET);
            return;
        };
        let mut rows: Vec<(String, String)> = Vec::new();
        if let Some((t, x)) = facts.thickness {
            rows.push((i18n::t("plots-fact-max-thickness"), share_at_chord(t, x, ".1f")));
        }
        if let Some((c, x)) = facts.camber {
            rows.push((i18n::t("plots-fact-max-camber"), share_at_chord(c, x, ".1f")));
        }
        if let Some(r) = facts.leading_edge_radius {
            rows.push((i18n::t("plots-fact-leading-edge-radius"), radius_text(r, ".6g")));
        }
        if !facts.continuity.is_empty() {
            rows.push((i18n::t("plots-fact-continuity"), junctions_text(&facts.continuity, ", ")));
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
        let why = self.no_mix_why();
        let entry = self.mix.entry;
        let held = self.entry_shown();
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
        } else if !self.mix_is_empty() {
            let words = match (entry, &why) {
                (Some(e), Some(_)) => self.mix_failed().unwrap_or_else(|| i18n::tf("mixing-plan-kept", &[("run", e.run.into())])),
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

    /// A name is told from its numbered ones, and they from others.
    #[test]
    fn a_numbered_name_is_of_its_base() {
        use spline_airfoil_designer::i18n::{with_locale, Locale};
        for locale in [Locale::En, Locale::De] {
            with_locale(locale, || {
                for (name, of) in [("naca", true), ("naca (2)", true), ("naca (13)", true), ("naca (1)", false), ("naca (x)", false), ("nacae (2)", false), ("nac", false)] {
                    assert_eq!(same_unnumbered("naca", name), of, "{name}");
                }
                assert!(!same_unnumbered("", "naca") && !same_unnumbered("", " (2)"));
                assert_eq!(unnumbered("naca (2) (3)"), "naca (2)");
            });
        }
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
        let chosen = |w: f64, locked: bool| Chosen { airfoil: AirfoilKey(0), name: String::new(), run: None, weight: w, locked, source: None };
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
