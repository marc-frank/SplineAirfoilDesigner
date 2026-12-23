//! The mix of the session and its rules (specification 19.25), without the
//! window: every rule takes the project and says what it did, and nothing
//! here draws.
//!
//! The mix is an entry of the project's list of mixes: as soon as two
//! airfoils mix it is stored as an airfoil of its own with the mix as its
//! run. A change the user makes of what it mixes or how is stored over both
//! while two airfoils or more mix ([`Mix::change`]), a new name or a lock is
//! written into them as stored, and another spline group is only looked at;
//! where they cannot be updated in place, the change makes a new entry
//! ([`Mix::store`]). New mix starts the next entry. Until two airfoils mix
//! it is a draft, of which the project holds nothing.
//!
//! What the project's runs say of the groups is indexed once per change of
//! the project ([`Projects::stamp`]), so a project of thousands of airfoils
//! stays fast; the mix itself is computed again only when its runs or
//! weights change. What changes in the project outside Mixing (a source
//! fitted again, or gone) changes no stored mix: the column says that the
//! mix differs, and Update mix stores it.
//!
//! Every change of the mix the user makes is a step of the mix's own undo
//! history, with what it stored in the project or deleted from it, which
//! Edit > Undo and Redo take in Mixing ([`Mix::take_step`]).
//!
//! A rule that changes the project is given a [`Work`], in which it notes
//! the runs it put there or took out and what to say. The window calls it by
//! [`App::change_mix`], the one place that then brings the log, the plots,
//! the comparison and the status line in step.
//!
//! [`App::change_mix`]: crate::app::App::change_mix

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use spline_airfoil_designer::analysis::{airfoil_shape, ShapeReport};
use spline_airfoil_designer::bspline_varpro::airfoil::leading_edge_radius;
use spline_airfoil_designer::bspline_varpro::diagnostics::{self, JunctionMeasure};
use spline_airfoil_designer::geometry::{AirfoilData, ChordFrame, Outline};
use spline_airfoil_designer::mixing::{self as core, MixGroup, SourceFit};
use spline_airfoil_designer::models::{FitResult, Junction};
use spline_airfoil_designer::project::{now_iso, AirfoilKey, MixSource, Run, StoreKind, StoreStep};
use spline_airfoil_designer::BSpline;
use web_time::Instant;

use crate::explorer::{next_stamp, Projects};
use crate::history::{step_taken, step_text, History};
use crate::i18n;
use crate::radar;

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
    /// settled ([`Mix::weights`]): the weights of the airfoils that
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
/// stored mix is stored with it ([`Mix::store`]) and names the step
/// ([`mix_step_words`]). A draft that mixes is stored whole after any of
/// them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Changed {
    /// The weights; and Update mix. The mix is stored as it is now.
    Mix,
    /// An airfoil added, stored as [`Self::Mix`] is.
    Added(AirfoilKey),
    /// The airfoils of these names taken off the list, those the project
    /// no longer holds too: stored as [`Self::Mix`] is.
    Removed(Vec<String>),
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
    /// How many of [`Mix::stores`] were taken: the step from a state
    /// to one of another count takes those between them.
    stored: usize,
    /// The last change of the user's ([`Mix::last`]): a step with
    /// another than the state before it made that change.
    last: Option<(usize, Changed)>,
}

/// The mix of the session: what is mixed and how, where the project holds
/// it, and its undo history. What the window shows of it is
/// [`crate::mixing::MixView`]'s.
pub struct Mix {
    pub chosen: Vec<Chosen>,
    /// The group the user chose; none, or one no fit has any more: another
    /// ([`Mix::group_mixed`]).
    pub group: Option<MixGroup>,
    /// The mix as the project holds it; none, a draft it does not hold yet.
    pub entry: Option<Entry>,
    /// The sources of the stored mix whose airfoil the project no longer
    /// holds: listed without one, left out of the mix.
    pub missing: Vec<Chosen>,
    /// The undo history of the mix: a step each change the user makes (a
    /// drag of the chart one step), the program's changes (an airfoil gone
    /// from the project, the weights settled) taken into the current step
    /// quietly.
    history: History<Snapshot>,
    /// The name the user typed for the mix; empty, the name blended from
    /// its airfoils' names ([`Mix::full_name`]). Typed, it is a step of the
    /// history once the field lets go of the keys ([`Mix::take_name`]).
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
    /// ([`Mix::store_changed`]); none before the first.
    last: Option<(usize, Changed)>,
    /// The draft was none to mix on the last frame, though its airfoils are
    /// chosen: their fits are to come ([`Mix::store_draft`]).
    waits: bool,
    /// The chart was dragged on the last frame: what it changes is stored
    /// when it is let go.
    pub dragging: bool,
    /// Undo or redo ended a drag of the chart ([`Mix::end_drag`]): the
    /// chart lets go of its handle when it is drawn next, and the rest of
    /// the press moves nothing.
    pub let_go: bool,
    index: Option<Index>,
    live: Option<Live>,
}

impl Default for Mix {
    /// An empty draft.
    fn default() -> Self {
        Mix {
            chosen: vec![],
            group: None,
            entry: None,
            missing: vec![],
            history: History::new(Snapshot::default()),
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
            index: None,
            live: None,
        }
    }
}

/// A store taken back or again ([`Mix::take_stored`]): the airfoil and the
/// run of its mix, what it was, and of one added or deleted where the mix
/// went, in words.
struct Taken {
    place: (AirfoilKey, u32),
    kind: StoreKind,
    words: Option<String>,
}

/// What a rule changes with the mix, and what it says of it: the window
/// takes both up once the rule is done ([`App::change_mix`]).
///
/// [`App::change_mix`]: crate::app::App::change_mix
pub struct Work<'a> {
    pub projects: &'a mut Projects,
    /// The airfoils being fitted, whose mixes stay as they are.
    pub fitted: Vec<AirfoilKey>,
    /// The runs of the mixes put in the project or taken out of it, each
    /// with its airfoil, in their order.
    pub places: Vec<(AirfoilKey, u32)>,
    /// What the status line says, in its order; an error, what failed.
    pub said: Vec<Result<String, String>>,
}

impl<'a> Work<'a> {
    pub fn new(projects: &'a mut Projects, fitted: Vec<AirfoilKey>) -> Self {
        Work { projects, fitted, places: vec![], said: vec![] }
    }

    fn say(&mut self, words: impl Into<String>) {
        self.said.push(Ok(words.into()));
    }

    fn fail(&mut self, words: impl Into<String>) {
        self.said.push(Err(words.into()));
    }

    /// Notes that the runs at `places` were put in the project or taken
    /// out of it.
    fn changed(&mut self, places: &[(AirfoilKey, u32)]) {
        if !places.is_empty() {
            self.projects.runs_changed();
            self.places.extend_from_slice(places);
        }
    }
}

/// Why stored mix `number` can neither be deleted nor updated now: its
/// airfoil is one of those being `fitted`.
pub fn busy_why(projects: &Projects, fitted: &[AirfoilKey], number: u32) -> Option<String> {
    let airfoil = projects.run(number)?.airfoil;
    fitted.contains(&airfoil).then(|| i18n::tf("mixing-being-fitted", &[("name", projects.airfoil_name(airfoil).into())]))
}

/// The message `id` of a group, with its degree, sections and continuity
/// (`any`; of one section, which has none, the text says none) and `more`.
pub fn group_words(id: &str, group: MixGroup, more: &[(&str, i18n::FluentValue)]) -> String {
    let mut args: Vec<(&str, i18n::FluentValue)> = vec![("degree", group.degree.into()), ("sections", group.sections.into())];
    args.push(("continuity", group.continuity.map_or_else(|| "any".to_string(), |one| one.to_string()).into()));
    args.extend(more.iter().cloned());
    i18n::tf(id, &args)
}

/// What the project's runs say of the groups, as of a stamp.
struct Index {
    stamp: u64,
    /// The groups, each with how many airfoils have a fit of it: most
    /// first, then by degree and sections, C before G and the higher order
    /// first. Those of any continuity that hold several others come last.
    groups: Vec<(MixGroup, usize)>,
    /// Each airfoil's fits, newest first: their narrowest group and number.
    fits: HashMap<AirfoilKey, Vec<(MixGroup, u32)>>,
}

impl Index {
    fn of(projects: &Projects) -> Index {
        /// A fit: its group, number and age.
        type Aged = (MixGroup, u32, core::Age);
        let mut fits: HashMap<AirfoilKey, Vec<Aged>> = HashMap::new();
        if let Some(file) = projects.file.as_ref() {
            for run in &file.runs {
                fits.entry(run.airfoil).or_default().push((MixGroup::of(run), run.number, core::age(run, file)));
            }
        }
        let mut counts: HashMap<MixGroup, usize> = HashMap::new();
        // Those that are some fit's narrowest.
        let mut narrow: HashSet<MixGroup> = HashSet::new();
        let fits: HashMap<AirfoilKey, Vec<(MixGroup, u32)>> = fits
            .into_iter()
            .map(|(key, mut runs)| {
                runs.sort_by_key(|r| std::cmp::Reverse(r.2));
                let own: HashSet<MixGroup> = runs.iter().map(|r| r.0).collect();
                let any: HashSet<MixGroup> = own.iter().map(|g| g.any()).collect();
                for &g in own.union(&any) {
                    *counts.entry(g).or_default() += 1;
                }
                narrow.extend(own);
                (key, runs.into_iter().map(|(g, n, _)| (g, n)).collect())
            })
            .collect();
        let several = |g: MixGroup| narrow.iter().filter(|n| g.holds(**n)).count() > 1;
        let mut groups: Vec<(MixGroup, usize)> = counts.into_iter().filter(|&(g, _)| narrow.contains(&g) || several(g)).collect();
        groups.sort_by_cached_key(|&(g, n)| (several(g), Reverse(n), g.degree, g.sections, g.continuity.map(|c| (c.geometric, Reverse(c.order)))));
        Index { stamp: projects.stamp, groups, fits }
    }

    /// The fits of `airfoil` in `group`, newest first.
    fn fits_of(&self, airfoil: AirfoilKey, group: MixGroup) -> impl Iterator<Item = u32> + '_ {
        self.fits.get(&airfoil).into_iter().flatten().filter(move |(g, _)| group.holds(*g)).map(|(_, n)| *n)
    }

    /// `group` where the project has it, else the first of its groups whose
    /// fits mix with that one's.
    fn listed(&self, group: MixGroup) -> Option<MixGroup> {
        let find = |of: &dyn Fn(MixGroup) -> bool| self.groups.iter().map(|(g, _)| *g).find(|g| of(*g));
        find(&|g| g == group).or_else(|| find(&|g| g.any() == group.any()))
    }
}

/// The mix as last computed, and what it was computed from.
struct Live {
    stamp: u64,
    /// The runs mixed and the bits of their weights.
    from: Vec<(u32, u64)>,
    mix: Result<Mixed, String>,
}

/// The measures of a mix or of a fit mixed, in chords (none where it cannot
/// be measured): its max thickness and max camber with where they are, and
/// its leading-edge radius (0: sharp).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Shape {
    pub maxima: Option<ShapeReport>,
    pub radius: Option<f64>,
}

impl Shape {
    /// Those `run`'s report holds; none while it lacks some, which the
    /// background measuring gives it ([`crate::measuring`]).
    pub fn of_run(run: &Run) -> Option<Shape> {
        let report = run.result.report.as_ref().filter(|r| !r.lacks_curvature() && !r.lacks_shape())?;
        Some(Shape { maxima: report.shape, radius: report.fairness.as_ref().and_then(|f| f.leading_edge_radius) })
    }

    /// Measured of `curves`: the mix on the sheet is no run while its
    /// weights are dragged.
    fn of_curves(curves: &[BSpline], chord: &ChordFrame) -> Shape {
        let radius = chord.per_chord(leading_edge_radius(curves));
        Shape { maxima: airfoil_shape(curves), radius: Some(radius).filter(|r| r.is_finite()) }
    }
}

/// The mix of the chosen airfoils' fits.
pub struct Mixed {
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
    pub shape: Shape,
    /// The continuity the mix has at its junctions
    /// ([`core::continuity_of`]), one where all have it; none with one
    /// section.
    pub continuity: Vec<Junction>,
    /// The largest tangent angle at a junction, in degrees, and the
    /// largest jump of the curvature, times the chord, 0 where rounding is
    /// all there is ([`diagnostics::resolved_junctions`], as the report's);
    /// none with one section.
    pub tangent_angle: Option<f64>,
    pub curvature_jump: Option<f64>,
    /// Each junction's continuity and measures, in chords, in order.
    pub joints: Vec<(Junction, JunctionMeasure)>,
}

impl Facts {
    pub fn of(curves: &[BSpline]) -> Facts {
        let chord = ChordFrame::of_curves(curves);
        let junctions: Vec<JunctionMeasure> = diagnostics::resolved_junctions(curves).iter().map(|j| chord.junction(j)).collect();
        let largest = |f: fn(&JunctionMeasure) -> f64| junctions.iter().map(f).filter(|v| v.is_finite()).reduce(f64::max);
        let mut continuity = core::continuity_of(curves);
        let joints = continuity.iter().copied().zip(junctions.iter().copied()).collect();
        if continuity.iter().all(|c| *c == continuity[0]) {
            continuity.truncate(1);
        }
        Facts {
            continuity,
            shape: Shape::of_curves(curves, &chord),
            tangent_angle: largest(|j| j.tangent_angle.to_degrees()),
            curvature_jump: largest(|j| j.curvature_jump),
            joints,
        }
    }
}

/// Whether `run` is of an airfoil whose points lie off unit chord (the
/// rule the profile's axes say x/c by, [`ChordFrame::at_unit_chord`]), and
/// is not aligned either: the mix takes it as it lies, so it must be
/// aligned to mix with airfoils at unit chord.
fn off_unit_chord(file: &spline_airfoil_designer::project::ProjectFile, run: &Run) -> bool {
    run.transform.is_none() && file.airfoil(run.airfoil).is_some_and(|a| !ChordFrame::at_unit_chord(&a.outline.coordinates))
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
/// opened or made, or what the user changed ([`Changed`]), not what the
/// program settles with it: storing the mix also names the fits, the group
/// and the name it is stored with, and lets go of the sources gone. Empty
/// where the step made no such change.
fn mix_step_words(from: &Snapshot, to: &Snapshot, added: bool) -> String {
    if to.named != from.named {
        return match (added, to.entry) {
            _ if to.chosen.is_empty() && to.missing.is_empty() => i18n::t("mixing-step-new"),
            (false, Some(entry)) => i18n::tf("mixing-step-adjust", &[("run", entry.run.into())]),
            _ if to.duplicated => i18n::t("mixing-step-duplicate"),
            _ => i18n::t("mixing-step-airfoils"),
        };
    }
    let Some((_, changed)) = to.last.as_ref().filter(|_| to.last != from.last) else { return String::new() };
    let of = |id: &str, name: &str| i18n::tf(id, &[("name", name.into())]);
    let name = |key: &AirfoilKey| to.chosen.iter().find(|c| c.airfoil == *key).map(|c| c.name.as_str()).unwrap_or_default();
    match changed {
        Changed::Mix => i18n::t("mixing-step-weights"),
        Changed::Added(key) => of("mixing-step-add", name(key)),
        Changed::Removed(names) => match names.as_slice() {
            [one] => of("mixing-step-remove", one),
            several => i18n::tf("mixing-step-remove-several", &[("count", i18n::count(several.len()))]),
        },
        Changed::Group => i18n::t("mixing-step-group"),
        Changed::Fit(key) => of("mixing-step-fit", name(key)),
        Changed::Lock(key, on) => of(if *on { "mixing-step-lock" } else { "mixing-step-unlock" }, name(key)),
        Changed::Name => i18n::t("mixing-step-name"),
    }
}

/// A name no airfoil of the project but `except` has: `name`, else it with
/// the first free number ("... (2)") in place of its own.
pub fn free_name(projects: &Projects, name: &str, except: Option<AirfoilKey>) -> String {
    let taken = |name: &str| projects.airfoils().iter().any(|a| Some(a.key) != except && a.outline.display_name() == name);
    if !taken(name) {
        return name.to_string();
    }
    let base = unnumbered(name);
    let numbered = |k: usize| i18n::tf("mixing-name-numbered", &[("name", base.into()), ("count", k.into())]);
    (2..).map(numbered).find(|name| !taken(name)).unwrap_or_default()
}

/// Why stored mix `entry` cannot be updated in place to `outline` and `run`:
/// its airfoil is being fitted, or the core's reason (it has other runs,
/// fitted to the points `outline` would replace, 13.7).
fn entry_refusal(work: &Work, entry: Entry, outline: &Outline, run: &Run) -> Option<String> {
    let sources = run.sources().unwrap_or_default();
    let of_core = || work.projects.file.as_ref().and_then(|f| f.mix_update_refusal(entry.run, outline, sources));
    busy_why(work.projects, &work.fitted, entry.run).or_else(of_core)
}

impl Mix {
    /// Brings the mix up to date with the project: the index of its fits
    /// once per change. The airfoils gone from it are let go (of a stored
    /// mix: listed, missing) and the fits gone give way to their airfoil's
    /// newest of the group. Where the sources of a stored mix are is then
    /// asked as when it is opened ([`core::resolve_sources`]): a fit that is
    /// back is mixed again, and a missing source whose airfoil is found is
    /// back in its place. A stored mix that is gone leaves an empty draft,
    /// as no step of the history.
    pub fn refresh(&mut self, projects: &Projects) {
        let stamp = projects.stamp;
        if self.index.as_ref().is_some_and(|i| i.stamp == stamp) {
            return;
        }
        self.index = Some(Index::of(projects));
        if self.entry.is_some_and(|e| !self.holds(projects, e)) {
            self.empty();
            return self.quietly();
        }
        let (chosen, missing) = (&mut self.chosen, &mut self.missing);
        chosen.retain_mut(|c| {
            c.run = c.run.filter(|&n| projects.run(n).is_some_and(|r| r.airfoil == c.airfoil));
            match projects.airfoil_arc(c.airfoil) {
                Some(airfoil) => c.name = airfoil.outline.display_name().to_string(),
                None if c.source.is_some() => missing.push(Chosen { airfoil: NO_AIRFOIL, ..c.clone() }),
                None => {}
            }
            projects.airfoil_arc(c.airfoil).is_some()
        });
        if let Some((file, run)) = projects.file.as_ref().zip(self.entry.and_then(|e| projects.run(e.run))) {
            let found = core::resolve_sources(file, run);
            // The airfoil of source `k`, and the run it names where that is held.
            let at = |k: usize| match found[k] {
                SourceFit::Run(n) => file.run(n).map(|r| (r.airfoil, Some(n))),
                SourceFit::Fallback(n) => file.run(n).map(|r| (r.airfoil, None)),
                SourceFit::NoFit(key) => Some((key, None)),
                SourceFit::Missing => None,
            };
            let mut places = source_places(chosen.iter().chain(&*missing), run.sources().unwrap_or_default());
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
    }

    /// Whether the project holds stored mix `entry`.
    fn holds(&self, projects: &Projects, entry: Entry) -> bool {
        projects.run_arc(entry.run).is_some_and(|r| r.is_mix() && r.airfoil == entry.airfoil)
    }

    fn indexed(&self, projects: &Projects) -> Option<&Index> {
        self.index.as_ref().filter(|i| i.stamp == projects.stamp)
    }

    /// Whether `airfoil` has a fit of any group.
    pub fn is_fitted(&self, projects: &Projects, airfoil: AirfoilKey) -> bool {
        self.indexed(projects).is_some_and(|i| i.fits.contains_key(&airfoil))
    }

    /// The groups the project's fits make, each with how many airfoils
    /// have a fit of it, most first.
    pub fn groups(&self, projects: &Projects) -> Vec<(MixGroup, usize)> {
        self.indexed(projects).map(|i| i.groups.clone()).unwrap_or_default()
    }

    /// The group mixed: the one the user chose while the project has fits
    /// of it, else one of its degree and sections, else the one with the
    /// most airfoils.
    pub fn group_mixed(&self, projects: &Projects) -> Option<MixGroup> {
        let index = self.indexed(projects)?;
        self.group.and_then(|g| index.listed(g)).or(index.groups.first().map(|(g, _)| *g))
    }

    /// The fits of `airfoil` in the group mixed, newest first.
    pub fn fits_of(&self, projects: &Projects, airfoil: AirfoilKey) -> Vec<u32> {
        match (self.indexed(projects), self.group_mixed(projects)) {
            (Some(index), Some(group)) => index.fits_of(airfoil, group).collect(),
            _ => vec![],
        }
    }

    /// The fits of `airfoil` that mix with those of the group mixed,
    /// whatever their continuity, newest first.
    pub fn mixable(&self, projects: &Projects, airfoil: AirfoilKey) -> Vec<u32> {
        match (self.indexed(projects), self.group_mixed(projects)) {
            (Some(index), Some(group)) => index.fits_of(airfoil, group.any()).collect(),
            _ => vec![],
        }
    }

    /// The fit the mix takes of chosen airfoil `i`: the one picked where it
    /// is still of the group, else its newest of the group that is not made
    /// of the mix itself; none without.
    pub fn fit_of(&self, projects: &Projects, i: usize) -> Option<u32> {
        self.fit_in(projects, self.chosen.get(i)?, self.group_mixed(projects)?)
    }

    /// [`Self::fit_of`] of `c` in `group`.
    fn fit_in(&self, projects: &Projects, c: &Chosen, group: MixGroup) -> Option<u32> {
        let index = self.indexed(projects)?;
        let picked = c.run.filter(|&n| index.fits_of(c.airfoil, group).any(|m| m == n));
        picked.or_else(|| index.fits_of(c.airfoil, group).find(|&n| self.may_mix(projects, n)))
    }

    /// Whether the mix can take run `number`: not one made of the mix as
    /// the project holds it ([`ProjectFile::is_made_of`]).
    ///
    /// [`ProjectFile::is_made_of`]: spline_airfoil_designer::project::ProjectFile::is_made_of
    pub fn may_mix(&self, projects: &Projects, number: u32) -> bool {
        let file = projects.file.as_ref();
        !file.zip(self.entry).is_some_and(|(file, entry)| file.is_made_of(number, entry.run))
    }

    /// The chosen airfoils that have a fit of the group, each with the fit
    /// mixed: the mix's sources, in their order.
    pub fn active(&self, projects: &Projects) -> Vec<(usize, u32)> {
        (0..self.chosen.len()).filter_map(|i| self.fit_of(projects, i).map(|n| (i, n))).collect()
    }

    /// The airfoils mixed ([`Self::active`]: their places and fits),
    /// each with the weight and lock the mix takes: the user's settled
    /// ([`weights_of`]), which the chart and the rows show.
    pub fn weights(&self, projects: &Projects) -> Vec<(usize, u32, f64, bool)> {
        let active = self.active(projects);
        let places: Vec<usize> = active.iter().map(|&(i, _)| i).collect();
        let (w, l) = weights_of(&self.chosen, &places);
        active.into_iter().zip(w.into_iter().zip(l)).map(|((i, n), (w, l))| (i, n, w, l)).collect()
    }

    /// The chosen airfoils without a fit of the group, left out of the mix.
    pub fn unfitted(&self, projects: &Projects) -> Vec<usize> {
        (0..self.chosen.len()).filter(|&i| self.fit_of(projects, i).is_none()).collect()
    }

    /// The current mix: its fit, the sources as they lie, the facts.
    /// Computed again only when the curves mixed or their weights change:
    /// after another change of the project it is the same mix (its key and
    /// all), of the runs as the project holds them now. None without an
    /// airfoil to mix; the error where the fits do not mix.
    pub fn mixed(&mut self, projects: &Projects) -> Option<Result<&Mixed, &str>> {
        let mixed = self.weights(projects);
        if mixed.is_empty() {
            self.live = None;
            return None;
        }
        let stamp = projects.stamp;
        let from: Vec<(u32, u64)> = mixed.iter().map(|&(_, n, w, _)| (n, w.to_bits())).collect();
        if self.live.as_ref().is_none_or(|l| l.stamp != stamp || l.from != from) {
            let runs: Vec<Arc<Run>> = mixed.iter().filter_map(|&(_, n, _, _)| projects.run_arc(n).cloned()).collect();
            let off_chord = match projects.file.as_ref() {
                Some(file) => runs.iter().map(|r| off_unit_chord(file, r)).collect(),
                None => vec![],
            };
            let keeps = runs.iter().map(|r| core::keeps_continuity(r)).collect();
            let corners = core::mixed_corners(&runs.iter().map(|r| &**r).zip(mixed.iter().map(|m| m.2)).collect::<Vec<_>>());
            // The mix as last computed, while the same curves are mixed in
            // the same places: a run fitted again under its number, or
            // aligned, is another.
            let same = |m: &Mixed| m.runs.len() == runs.len() && m.runs.iter().zip(&runs).all(|(a, b)| Arc::ptr_eq(a, b) || same_curve(a, b));
            let kept = self.live.take().and_then(|l| Some((l.from, l.mix.ok().filter(same)?)));
            let mix = match kept {
                _ if runs.len() != mixed.len() => Err(String::new()),
                Some((was, m)) if was.iter().map(|f| f.1).eq(from.iter().map(|f| f.1)) => Ok(Mixed { runs, off_chord, keeps, corners, ..m }),
                kept => {
                    let _s = crate::perf::span("mix");
                    // With other weights its sources stay.
                    let (sources, sources_key) = match kept {
                        Some((_, m)) => (m.sources, m.sources_key),
                        None => (runs.iter().map(|r| core::as_it_lies(r)).collect::<Vec<_>>(), next_stamp()),
                    };
                    let weights: Vec<f64> = mixed.iter().map(|m| m.2).collect();
                    core::mix_chains(&sources, &weights).map(|fit| {
                        let curves = fit.curves();
                        let facts = Facts::of(&curves);
                        Mixed { fit, curves, sources, sources_key, runs, facts, off_chord, keeps, corners, key: next_stamp() }
                    })
                    .map_err(|e| e.to_string())
                }
            };
            self.live = Some(Live { stamp, from, mix });
        }
        self.live.as_ref().map(|l| l.mix.as_ref().map_err(String::as_str))
    }

    /// The mix as last computed ([`Self::mixed`]), where the fits mix.
    pub fn last_mixed(&self) -> Option<&Mixed> {
        self.live.as_ref().and_then(|l| l.mix.as_ref().ok())
    }

    /// The name the mix's airfoils blend into by their weights
    /// ([`core::blend_name`]): empty without an airfoil mixed.
    pub fn blended_name(&self, projects: &Projects) -> String {
        let mixed = self.weights(projects);
        let names: Vec<&str> = mixed.iter().map(|m| self.chosen[m.0].name.as_str()).collect();
        let weights: Vec<f64> = mixed.iter().map(|m| m.2).collect();
        core::blend_name(&names, &weights)
    }

    /// The name the mix has of itself: the one the user typed, else the one
    /// its airfoils' names blend into by their weights; "New mix" without
    /// either.
    fn base_name(&self, projects: &Projects) -> String {
        self.typed_or(|| self.blended_name(projects))
    }

    /// The name stored mix `run` has of itself: the one the user typed,
    /// else the one the names of its sources blend into by their weights
    /// as stored. Of a mix on the sheet that is its run, that is
    /// [`Self::base_name`].
    fn run_base_name(&self, run: &Run) -> String {
        self.typed_or(|| blended(run.sources().unwrap_or_default()))
    }

    /// The one the user typed, else `blended`; "New mix" without either.
    fn typed_or(&self, blended: impl FnOnce() -> String) -> String {
        let typed = self.name.trim();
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
    pub fn full_name(&self, projects: &Projects) -> String {
        match self.entry {
            Some(entry) if self.active(projects).len() >= 2 => self.entry_name(projects, entry.airfoil),
            Some(entry) => projects.airfoil_name(entry.airfoil).to_string(),
            None => self.base_name(projects),
        }
    }

    /// The group mixed, or why there is none: no project, or none of its
    /// fits.
    pub fn group_or_why(&self, projects: &Projects) -> Result<MixGroup, String> {
        if projects.file.is_none() {
            return Err(i18n::t("mixing-why-no-project"));
        }
        self.group_mixed(projects).ok_or_else(|| i18n::t("mixing-why-no-fits"))
    }

    /// Why there is no mix to store; a running fit is no reason here, as it is
    /// for the exports ([`App::mix_why_not`]).
    ///
    /// [`App::mix_why_not`]: crate::app::App::mix_why_not
    pub fn why_none(&mut self, projects: &Projects) -> Option<String> {
        let group = match self.group_or_why(projects) {
            Ok(group) => group,
            Err(why) => return Some(why),
        };
        if self.active(projects).len() < 2 {
            return Some(group_words("mixing-why-fewer", group, &[]));
        }
        match self.mixed(projects) {
            Some(Ok(_)) => None,
            Some(Err(_)) => self.why_failed(projects),
            None => Some(group_words("mixing-why-fewer", group, &[])),
        }
    }

    /// Why the fits chosen do not mix, where they do not.
    pub fn why_failed(&mut self, projects: &Projects) -> Option<String> {
        match self.mixed(projects) {
            Some(Err(e)) => Some(i18n::tf("mixing-why-failed", &[("error", i18n::clause(e).into())])),
            _ => None,
        }
    }

    /// That a mix needs two airfoils, and with one mixed to add another.
    pub fn needs_two(&self, projects: &Projects) -> &'static str {
        i18n::s(if self.active(projects).len() == 1 { "mixing-needs-another" } else { "mixing-needs-two" })
    }

    /// The mix's sources as a stored mix names them: the airfoils mixed,
    /// each with its run, name, weight and lock.
    pub fn sources(&self, projects: &Projects) -> Vec<MixSource> {
        self.weights(projects)
            .into_iter()
            .map(|(i, run, weight, locked)| MixSource { run: Some(run), name: self.chosen[i].name.clone(), weight, locked })
            .collect()
    }

    /// A name no airfoil of the project but `except` has: the mix's own
    /// ([`Self::base_name`]), else it numbered ("... (2)").
    fn free_base_name(&self, projects: &Projects, except: Option<AirfoilKey>) -> String {
        free_name(projects, &self.base_name(projects), except)
    }

    /// The name the stored mix of `airfoil` is updated under. A blended
    /// name keeps the number it has, also where the name without it is free
    /// again.
    fn entry_name(&self, projects: &Projects, airfoil: AirfoilKey) -> String {
        self.entry_name_of(projects, airfoil, &self.base_name(projects))
    }

    /// [`Self::entry_name_of`] of a mix whose own name is `base`. The name
    /// it has stays where it is that one, or, blended, that one but for the
    /// number: also where another airfoil has got it since.
    fn entry_name_of(&self, projects: &Projects, airfoil: AirfoilKey, base: &str) -> String {
        let now = projects.airfoil_name(airfoil);
        if now == base || self.name.trim().is_empty() && same_unnumbered(base, now) {
            return now.to_string();
        }
        free_name(projects, base, Some(airfoil))
    }

    /// The run of the project that is this mix as it is now; none for a
    /// draft, and where the mix differs from its entry.
    #[cfg(test)]
    pub fn in_project(&mut self, projects: &Projects) -> Option<u32> {
        self.entry.filter(|&e| self.unchanged(projects, e)).map(|e| e.run)
    }

    /// Whether the project holds the mix on the sheet as `entry`, what is
    /// being changed aside: a drag is stored when it ends, a name typed when
    /// its field lets go of the keys.
    pub fn holds_shown(&mut self, projects: &Projects, entry: Entry) -> bool {
        self.dragging || if self.name_pending() { self.unchanged_but_name(projects, entry) } else { self.unchanged(projects, entry) }
    }

    /// The entry of the mix on the sheet where its run is what the sheet
    /// shows ([`Self::holds_shown`]): what the title row and the
    /// column's foot say of it. None for a draft, a mix that differs, and
    /// one that cannot be made of what is left of it.
    pub fn entry_shown(&mut self, projects: &Projects) -> Option<Entry> {
        self.entry.filter(|&e| self.why_none(projects).is_none() && self.holds_shown(projects, e))
    }

    /// Whether the mix is its entry as the project has it: its sources,
    /// weights and locks, its name, and its curve (a source fitted again
    /// under its number, or aligned, mixes into another).
    fn unchanged(&mut self, projects: &Projects, entry: Entry) -> bool {
        self.entry_name(projects, entry.airfoil) == projects.airfoil_name(entry.airfoil) && self.unchanged_but_name(projects, entry)
    }

    /// [`Self::unchanged`] but for the name: its sources, weights and
    /// locks, and its curve.
    fn unchanged_but_name(&mut self, projects: &Projects, entry: Entry) -> bool {
        let sources = self.sources(projects);
        let Some(run) = projects.run_arc(entry.run).cloned() else { return false };
        if run.sources() != Some(&sources[..]) {
            return false;
        }
        matches!(self.mixed(projects), Some(Ok(mix)) if mix.fit.section_control_points == run.result.section_control_points && mix.fit.section_knots == run.result.section_knots)
    }

    /// The mix as the project stores it ([`core::stored_mix`]), named
    /// `name`.
    fn to_store(&mut self, projects: &Projects, name: &str) -> Result<(Outline, Run), String> {
        let sources = self.sources(projects);
        match self.mixed(projects) {
            Some(Ok(mix)) => core::stored_mix(&mix.fit, sources, name, core::OUTLINE_POINTS_PER_SIDE, &mix.corners).map_err(|e| e.to_string()),
            Some(Err(e)) => Err(e.to_string()),
            None => Err(self.needs_two(projects).to_string()),
        }
    }

    /// The mix as the File menu's exports write it: of an entry its run, as
    /// the project stores it and Fitting writes it (aligned where it is
    /// aligned); of a draft the fit and outline the project would store,
    /// named by the mix.
    pub fn export(&mut self, projects: &Projects) -> Result<(Run, AirfoilData), String> {
        let file = projects.file.as_ref();
        if let Some((file, run)) = file.zip(self.entry).and_then(|(f, e)| f.run(e.run).map(|r| (f, r))) {
            let airfoil = file.sections_of(run).map_err(|e| e.to_string())?;
            return Ok((run.clone(), airfoil));
        }
        let name = self.full_name(projects);
        let (outline, run) = self.to_store(projects, &name)?;
        let cut = run.cut.as_ref().ok_or_else(|| self.needs_two(projects).to_string())?;
        let airfoil = outline.with_cut(cut, run.spline_config.split()).map_err(|e| e.to_string())?;
        Ok((run, airfoil))
    }

    /// Stored mix `entry` as the project holds it, with the name or the
    /// lock the step being taken (`changed`) set: its curve, outline
    /// points, weights, other locks, the fits it names and its date as they
    /// are. Both are the run's own, whatever the sheet shows (another
    /// group, what the project changed under it, no mix): an emptied name
    /// is the one the run's sources blend into by their weights as stored,
    /// numbered as [`Self::entry_name_of`] numbers it, and a weight is
    /// locked only where at least two of the run's weights stay unlocked
    /// ([`radar::set_locked`]). None where that is what the project holds
    /// (a lock of an airfoil the run does not name, or that its weights
    /// refuse).
    fn labelled_entry(&self, projects: &Projects, entry: Entry, changed: &Changed) -> Option<(Outline, Run)> {
        let file = projects.file.as_ref()?;
        let (held, mut run) = (file.airfoil(entry.airfoil)?, file.run(entry.run)?.clone());
        let mut outline = held.outline.clone();
        match changed {
            Changed::Name => outline.name = self.entry_name_of(projects, entry.airfoil, &self.run_base_name(&run)),
            &Changed::Lock(airfoil, on) => {
                let sources = run.sources_mut()?;
                let i = self.chosen.iter().position(|c| c.airfoil == airfoil)?;
                let k = source_places(&self.chosen, sources)[i]?;
                let mut locked: Vec<bool> = sources.iter().map(|s| s.locked).collect();
                if radar::set_locked(&mut locked, k, on) {
                    sources[k].locked = on;
                }
            }
            Changed::Mix | Changed::Added(_) | Changed::Removed(_) | Changed::Fit(_) | Changed::Group => return None,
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
    /// the step of the history it is called in ([`Self::change`]).
    fn store(&mut self, work: &mut Work, changed: &Changed) -> Option<StoreKind> {
        let entry = self.entry;
        let labelled = match (entry, changed) {
            (Some(_), Changed::Group) => return None,
            (Some(e), Changed::Name | Changed::Lock(..)) => Some(self.labelled_entry(work.projects, e, changed)?),
            _ => None,
        };
        if labelled.is_none() && (self.why_none(work.projects).is_some() || entry.is_some_and(|e| self.unchanged(work.projects, e))) {
            return None;
        }
        let kept = labelled.is_some();
        let made = match labelled {
            Some(made) => Ok(made),
            None => {
                let name = entry.map_or_else(|| self.free_base_name(work.projects, None), |e| self.entry_name(work.projects, e.airfoil));
                self.to_store(work.projects, &name)
            }
        };
        let (mut outline, run) = match made {
            Ok(made) => made,
            Err(e) => {
                let id = if entry.is_some() { "mixing-status-not-updated" } else { "mixing-status-failed" };
                work.fail(i18n::tf(id, &[("error", i18n::clause(&e).into())]));
                return None;
            }
        };
        let refused = entry.and_then(|e| entry_refusal(work, e, &outline, &run).map(|why| (e.run, why)));
        let over = entry.filter(|_| refused.is_none());
        if entry.is_some() && over.is_none() {
            // A copy: of the run as stored where it is labelled.
            outline.name = if kept { free_name(work.projects, &self.run_base_name(&run), None) } else { self.free_base_name(work.projects, None) };
        }
        let name = outline.name.clone();
        let sources = run.sources().unwrap_or_default().to_vec();
        let file = work.projects.file.as_mut()?;
        let stored = match over {
            Some(entry) => StoreStep::update(file, entry.run, outline, run),
            None => StoreStep::add(file, outline, run),
        };
        let step = match stored {
            Ok(step) => step,
            Err(e) => {
                let id = if over.is_some() { "mixing-status-not-updated" } else { "mixing-status-failed" };
                work.fail(i18n::tf(id, &[("error", i18n::clause(&e.to_string()).into())]));
                return None;
            }
        };
        let ((key, number), kind, replaced) = (step.place(), step.kind(), step.replaces_points());
        if kept {
            let places = source_places(&self.chosen, &sources);
            for (c, k) in self.chosen.iter_mut().zip(places) {
                c.source = k.map(|k| sources[k].clone()).or(c.source.take());
            }
        } else {
            // The mix names the fits it was stored of: a newer one made
            // since is no change of it.
            let active = self.active(work.projects);
            self.group = self.group_mixed(work.projects);
            let m = &mut *self;
            m.chosen.iter_mut().for_each(|c| c.source = None);
            for ((i, n), source) in active.into_iter().zip(sources) {
                (m.chosen[i].run, m.chosen[i].source) = (Some(n), Some(source));
            }
            m.missing.clear();
        }
        let m = &mut *self;
        if !m.name.trim().is_empty() {
            m.name = name.clone();
        }
        m.entry = Some(Entry { run: number, airfoil: key });
        self.store_taken(step);
        if over.is_some() && replaced {
            // What was deleted of the airfoil was fitted to the points
            // replaced: restored, it would claim the new ones.
            work.projects.forget_deleted_of(key);
        }
        work.changed(&[(key, number)]);
        self.refresh(work.projects);
        let (name, run) = (("name", name.into()), ("run", number.into()));
        match refused {
            Some((old, why)) => work.say(i18n::tf("mixing-status-added-instead", &[name, run, ("old", old.into()), ("error", why.into())])),
            None if over.is_none() => work.say(i18n::tf("mixing-status-added", &[name, run])),
            None => {}
        }
        Some(kind)
    }

    /// `step` of the project is of the step of the history being taken;
    /// those taken back before it are gone.
    fn store_taken(&mut self, step: StoreStep) {
        self.stores.truncate(self.stored);
        self.stores.push(Some(step));
        self.stored += 1;
    }

    /// Update mix, and Add to project of a mix that has no entry (taken
    /// back, or not stored before): stores the mix as it is, where the
    /// project or undo made it another than its entry. One step of the
    /// mix's history.
    pub fn update(&mut self, work: &mut Work) {
        if let Some(why) = self.why_none(work.projects) {
            return work.say(why);
        }
        self.settle(work);
        self.quietly();
        let kind = self.store(work, &Changed::Mix);
        self.step_taken();
        if kind == Some(StoreKind::Updated) {
            self.say_updated(work);
        }
    }

    /// Says that the entry was updated, under which name.
    fn say_updated(&self, work: &mut Work) {
        if let Some(entry) = self.entry {
            let name = work.projects.airfoil_name(entry.airfoil).to_string();
            work.say(i18n::tf("mixing-status-updated", &[("name", name.into()), ("run", entry.run.into())]));
        }
    }

    /// Stores a draft that became a mix by what changed in the project (an
    /// airfoil chosen before it had a fit): part of the step that chose it.
    /// One that was a mix already is not stored by itself: undo took it out
    /// of the project, or storing it failed.
    pub fn store_draft(&mut self, work: &mut Work) {
        let m = &*self;
        let draft = m.entry.is_none() && m.chosen.len() >= 2;
        let waits = draft && self.why_none(work.projects).is_some();
        let waited = std::mem::replace(&mut self.waits, waits);
        if draft && waited && !waits && !self.history.can_redo() {
            self.store(work, &Changed::Mix);
            self.quietly();
        }
    }

    /// Adjust mix: opens stored mix `number` in Mixing, to be changed in
    /// place. One step of the mix's history, with the mixes opened just
    /// before it and not changed: looking through the list with the keys is
    /// one step, which Undo takes back to where it began. The mix on the
    /// sheet already is none, where the project holds it as it is or
    /// opening it again changes nothing.
    pub fn open(&mut self, work: &mut Work, number: u32) {
        self.settle(work);
        self.refresh(work.projects);
        let shown = self.entry.filter(|e| e.run == number);
        if shown.is_none_or(|e| !self.unchanged(work.projects, e)) {
            let history = &self.history;
            let opened = history.undo_step(history.current()).is_some_and(|(to, from)| opens(from, to));
            let recorded = history.current().clone();
            let before = (self.named, self.duplicated);
            self.step(work, |mix, work| {
                mix.load(work.projects, number);
                let another = std::mem::replace(&mut mix.named, before.0);
                let was = std::mem::replace(&mut mix.duplicated, before.1);
                if shown.is_none() || mix.snapshot() != *mix.history.current() {
                    (mix.named, mix.duplicated) = (another, was);
                }
            });
            if self.named == before.0 {
                // No step: the last one stays as recorded, which names it.
                self.history.restored(recorded);
            } else if opened {
                self.history.join_last();
            }
        }
    }

    /// Puts stored mix `number` on the sheet, its sources, weights and
    /// locks restored: its sources are listed as missing, of which
    /// [`Self::refresh`] finds those that the project holds. A source
    /// whose run is gone takes its airfoil's newest fit of the group (the
    /// notice says so); one whose airfoil is gone stays missing, left out of
    /// the mix.
    fn load(&mut self, projects: &Projects, number: u32) {
        let Some(run) = projects.run_arc(number).filter(|r| r.is_mix()).cloned() else { return };
        let sources = run.sources().unwrap_or_default();
        self.empty();
        let missing = |s: &MixSource| Chosen { airfoil: NO_AIRFOIL, name: s.name.clone(), run: None, weight: s.weight, locked: s.locked, source: Some(s.clone()) };
        self.missing = sources.iter().map(missing).collect();
        self.group = projects.file.as_ref().map(|file| MixGroup::of_sources(file, &run));
        self.entry = Some(Entry { run: number, airfoil: run.airfoil });
        self.index = None;
        self.refresh(projects);
        // A name blended of the sources as stored goes on blending; another
        // is the user's.
        let name = projects.airfoil_name(run.airfoil);
        if !same_unnumbered(&blended(sources), name) {
            self.name = name.to_string();
        }
    }

    /// Duplicate mix: a copy of stored mix `number`, its outline and run as
    /// the project stores them (its curve, whatever became of its sources
    /// since), the run dated now and unaligned, added as a new entry of its
    /// own under its name numbered, and opened on the sheet. One step of the
    /// mix's history, after the step of a name being typed, which is taken
    /// first: the copy is named from the name the first has then.
    pub fn duplicate(&mut self, work: &mut Work, number: u32) {
        self.settle(work);
        let Some(file) = work.projects.file.as_ref() else { return };
        let Some(run) = file.run(number).filter(|r| r.is_mix()) else { return };
        let Some(outline) = file.airfoil(run.airfoil).map(|a| a.outline.clone()) else { return };
        let name = free_name(work.projects, outline.display_name(), None);
        let outline = Outline { name: name.clone(), filename: String::new(), ..outline };
        let copy = Run { timestamp: now_iso(), transform: None, ..run.clone() };
        self.step(work, |mix, work| {
            let Some(file) = work.projects.file.as_mut() else { return };
            match StoreStep::add(file, outline, copy) {
                Ok(step) => {
                    let (key, copy) = step.place();
                    mix.store_taken(step);
                    work.changed(&[(key, copy)]);
                    mix.load(work.projects, copy);
                    mix.duplicated = true;
                    work.say(i18n::tf("mixing-status-added", &[("name", name.into()), ("run", copy.into())]));
                }
                Err(e) => work.fail(i18n::tf("mixing-status-failed", &[("error", i18n::clause(&e.to_string()).into())])),
            }
        });
    }

    /// Delete mix: takes the stored mixes `numbers` out of the project, and
    /// their airfoils where the project has nothing else of them. With
    /// `open` the mix on the sheet goes with them, and `next` is opened in
    /// its place, else an empty draft is. One step of the mix's history,
    /// which Undo takes back, as the status line says.
    pub fn delete(&mut self, work: &mut Work, numbers: &[u32], open: bool, next: Option<u32>) {
        let deleted = self.step(work, |mix, work| {
            let (mut deleted, mut places) = (Vec::new(), Vec::new());
            for &number in numbers {
                let Some(file) = work.projects.file.as_mut() else { break };
                match StoreStep::delete(file, number) {
                    Ok(step) => {
                        if step.changes_airfoil() {
                            work.projects.forget_deleted_of(step.place().0);
                        }
                        deleted.push((number, step.name().to_string()));
                        places.push(step.place());
                        mix.store_taken(step);
                    }
                    Err(e) => work.fail(e.to_string()),
                }
            }
            if !deleted.is_empty() {
                work.changed(&places);
                match next {
                    Some(next) if open => mix.load(work.projects, next),
                    _ if open => mix.empty(),
                    _ => {}
                }
                mix.refresh(work.projects);
            }
            deleted
        });
        if deleted.len() == numbers.len() {
            work.say(match deleted.as_slice() {
                [(number, name)] => i18n::tf("mixing-status-deleted", &[("name", name.as_str().into()), ("run", (*number).into())]),
                several => i18n::tf("mixing-status-deleted-several", &[("count", i18n::count(several.len()))]),
            });
        }
    }

    /// A new mix of `airfoils`, each with its runs to choose from (none: any
    /// of its fits), in their order. The group mixed is the one the most of
    /// them have a fit of, ties going to the group of the most airfoils of
    /// the project. Each mixes its newest run of the group. Equal weights.
    /// One step of the mix's history, which stores the mix as a new entry;
    /// what is said counts the airfoils it mixes, and those left out as they
    /// have no fit of the group.
    pub fn begin_with(&mut self, work: &mut Work, airfoils: &[(AirfoilKey, Vec<u32>)]) {
        self.refresh(work.projects);
        let Some(index) = self.indexed(work.projects) else { return };
        // The fits to choose from of each airfoil, newest first.
        let of = |(key, runs): &(AirfoilKey, Vec<u32>)| -> Vec<(MixGroup, u32)> {
            index.fits.get(key).into_iter().flatten().filter(|(_, n)| runs.is_empty() || runs.contains(n)).copied().collect()
        };
        let fits: Vec<Vec<(MixGroup, u32)>> = airfoils.iter().map(of).collect();
        let count = |g: MixGroup| fits.iter().filter(|own| own.iter().any(|f| g.holds(f.0))).count();
        let counts: Vec<(MixGroup, usize)> = index.groups.iter().map(|&(g, _)| (g, count(g))).collect();
        let most = counts.iter().map(|c| c.1).max();
        // The first of them in the project's order.
        let group = counts.into_iter().find(|&(_, n)| Some(n) == most && n > 0).map(|(g, _)| g);
        let weight = 1.0 / airfoils.len().max(1) as f64;
        let chosen: Vec<Chosen> = airfoils
            .iter()
            .zip(&fits)
            .map(|((key, runs), own)| {
                let run = own.iter().find(|f| !runs.is_empty() && group.is_some_and(|g| g.holds(f.0))).map(|f| f.1);
                Chosen { airfoil: *key, name: work.projects.airfoil_name(*key).to_string(), run, weight, locked: false, source: None }
            })
            .collect();
        self.step(work, |mix, work| {
            mix.empty();
            (mix.chosen, mix.group) = (chosen, group);
            mix.refresh(work.projects);
            mix.store(work, &Changed::Mix);
        });
        // Why it was not stored stays on the status line.
        if work.said.iter().any(Result::is_err) {
            return;
        }
        let mixed = self.active(work.projects).len();
        let count = ("count", i18n::count(mixed));
        work.say(match (self.chosen.len() - mixed, group) {
            (rest, Some(group)) if rest > 0 => group_words("mixing-status-mixing-some", group, &[count, ("rest", i18n::count(rest))]),
            _ => i18n::tf("mixing-status-mixing", &[count]),
        });
    }

    /// New mix: another entry of the list, empty until airfoils are added;
    /// the one before stays in the project as it is. The group stays. One
    /// step of the mix's history.
    pub fn begin(&mut self, work: &mut Work) {
        if !self.is_empty() || !self.name.trim().is_empty() {
            self.step(work, |mix, _| mix.empty());
        }
        work.say(i18n::t("mixing-status-new"));
    }

    /// Whether the mix is an empty draft.
    pub fn is_empty(&self) -> bool {
        self.entry.is_none() && self.chosen.is_empty() && self.missing.is_empty()
    }

    /// Puts an empty draft on the sheet, its name blended again; the group
    /// stays.
    fn empty(&mut self) {
        let m = self;
        m.chosen.clear();
        m.missing.clear();
        m.name.clear();
        (m.entry, m.duplicated) = (None, false);
        m.mixes += 1;
        m.named = m.mixes;
    }

    /// The mix as a step of its history keeps it.
    fn snapshot(&self) -> Snapshot {
        let m = self;
        let (chosen, missing, name) = (m.chosen.clone(), m.missing.clone(), m.name.trim().to_string());
        Snapshot { chosen, group: m.group, entry: m.entry, missing, name, named: m.named, duplicated: m.duplicated, stored: m.stored, last: m.last.clone() }
    }

    /// Lets the mix go with its project: its name and its history, with what
    /// it stored, too. The group stays chosen for the session.
    pub fn forget(&mut self) {
        self.empty();
        (self.stores, self.stored, self.waits) = (vec![], 0, false);
        self.history = History::new(self.snapshot());
    }

    /// Takes the mix as it is now into the history's current step, as no
    /// step of its own: what the program changed since the last step.
    fn quietly(&mut self) {
        let now = self.snapshot();
        self.history.restored(now);
    }

    /// How many of the stores made for steps of the history are held, and
    /// how many were made (the tests read it).
    #[cfg(test)]
    pub fn stores_held(&self) -> (usize, usize) {
        (self.stores.iter().flatten().count(), self.stores.len())
    }

    /// Takes the mix as it is now as a step of the history, where it
    /// changed since the last.
    fn step_taken(&mut self) {
        let now = self.snapshot();
        let h = &mut self.history;
        h.on_change(now.clone(), false, Instant::now());
        h.commit(&now);
        // What no step of the history can take back any more is let go.
        let oldest = h.oldest().stored;
        self.stores.iter_mut().take(oldest).rev().take_while(|s| s.is_some()).for_each(|s| *s = None);
    }

    /// Makes `change` one step of the mix's history: what the program
    /// changed before it is not part of the step. For what opens, begins or
    /// deletes a mix; a change of the mix itself is [`Self::change`].
    fn step<R>(&mut self, work: &mut Work, change: impl FnOnce(&mut Self, &mut Work) -> R) -> R {
        self.settle(work);
        self.one_step(work, change)
    }

    /// The step of [`Self::step`] and [`Self::change`], once each has
    /// settled or taken what was pending.
    fn one_step<R>(&mut self, work: &mut Work, change: impl FnOnce(&mut Self, &mut Work) -> R) -> R {
        self.quietly();
        let r = change(self, work);
        self.step_taken();
        r
    }

    /// Makes `change` of the mix one step of its history, stored in the
    /// project with it as what it `changed` says ([`Self::store`]). A
    /// drag of the chart goes on: a number typed and not entered is taken
    /// as the press on a handle takes the keys from its field.
    fn change<R>(&mut self, work: &mut Work, changed: Changed, change: impl FnOnce(&mut Self, &mut Work) -> R) -> R {
        self.take_name(work);
        self.one_step(work, |mix, work| {
            let r = change(mix, work);
            mix.store_changed(work, changed);
            r
        })
    }

    /// Notes and stores what the step being taken `changed`, where the mix
    /// is another than the history's last step.
    pub fn store_changed(&mut self, work: &mut Work, changed: Changed) {
        if self.snapshot() != *self.history.current() {
            let name = |mix: &Self, work: &Work| mix.entry.map(|e| work.projects.airfoil_name(e.airfoil).to_string());
            let before = name(self, work);
            // The name follows what is mixed: stored over an entry of
            // another name, the status line says which the mix is now.
            if self.store(work, &changed) == Some(StoreKind::Updated) && name(self, work) != before {
                self.say_updated(work);
            }
            self.last = Some((self.last.as_ref().map_or(1, |(n, _)| n + 1), changed));
        }
    }

    /// Whether a name typed is not taken yet ([`Self::take_name`]).
    pub fn name_pending(&self) -> bool {
        self.name.trim() != self.history.current().name
    }

    /// Takes the name typed as a step of the mix's history, stored in the
    /// project: when the field lets go of the keys, and before any other
    /// step or a save. The mix is brought up to date with the project first:
    /// a change of it may have let the mix go, and its name with it.
    pub fn take_name(&mut self, work: &mut Work) {
        if !self.name_pending() {
            return;
        }
        self.refresh(work.projects);
        if !self.name_pending() {
            return;
        }
        let before = self.history.current().name.clone();
        let typed = std::mem::replace(&mut self.name, before);
        self.quietly();
        self.name = typed;
        self.store_changed(work, Changed::Name);
        self.step_taken();
    }

    /// What the chart did this frame: the weights and locks it gives the
    /// airfoils at `places`, where it `moved` them. A drag is one step of
    /// the mix's history, from where it `begins` to where it `ends`, where
    /// it is stored; a key on a handle does both.
    pub fn chart_moved(&mut self, work: &mut Work, places: &[usize], moved: Option<(&[f64], &[bool])>, begins: bool, ends: bool) {
        if begins {
            self.take_name(work);
            self.quietly();
        }
        if let Some((weights, locked)) = moved {
            write_back(&mut self.chosen, places, weights, locked);
        }
        if ends {
            self.store_changed(work, Changed::Mix);
            self.step_taken();
        }
    }

    /// Ends a drag of the chart that runs as its end would (a step of its
    /// own where it changed the weights, stored in the project) and has the
    /// chart let go of its handle.
    fn end_drag(&mut self, work: &mut Work) {
        if !std::mem::take(&mut self.dragging) {
            return;
        }
        self.let_go = true;
        self.store_changed(work, Changed::Mix);
        self.step_taken();
    }

    /// Settles what is pending in the mix: a drag of the chart held ends as
    /// its end would ([`Self::end_drag`]) and a name typed is taken
    /// ([`Self::take_name`]), each a step where it changed the mix. Before
    /// undo or redo moves through the history, so that Undo takes back such
    /// a drag, not the step before it; before another mix is opened, begun,
    /// stored or exported and the project is saved; and before the column
    /// goes with the chart, which alone notices that the button is let go.
    pub fn settle(&mut self, work: &mut Work) {
        self.end_drag(work);
        self.take_name(work);
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// What the step from `from` to `to` stored or deleted, its places in
    /// [`Self::stores`]; empty for a step of the mix itself.
    fn stores_between(&self, from: &Snapshot, to: &Snapshot) -> Range<usize> {
        let end = from.stored.max(to.stored).min(self.stores.len());
        from.stored.min(to.stored).min(end)..end
    }

    /// Why Undo (`back`) or Redo waits for the fit that runs: an airfoil
    /// whose stored mix the step changes is one of those being `fitted`.
    pub fn step_busy(&self, fitted: &[AirfoilKey], back: bool) -> Option<&'static str> {
        let history = &self.history;
        let (from, to) = if back { history.undo_step(history.current()) } else { history.redo_step() }?;
        let busy = self.stores[self.stores_between(from, to)].iter().flatten().any(|s| fitted.contains(&s.place().0));
        busy.then(crate::app::busy)
    }

    /// Edit > Undo (`back`) and Redo in Mixing: the mix as it was before its
    /// last step, or after the next, and the project with it
    /// ([`Self::take_stored`]).
    pub fn take_step(&mut self, work: &mut Work, back: bool) {
        self.settle(work);
        if let Some(busy) = self.step_busy(&work.fitted, back) {
            return work.say(busy);
        }
        let (now, step) = (self.snapshot(), self.next_step(back));
        let from = self.history.current().clone();
        let to = if back { self.history.undo(&now) } else { self.history.redo(&now) };
        if let Some(state) = to {
            if !self.take_stores(work, self.stores_between(&from, &state), back) {
                work.say(step_taken(back, &step));
            }
            self.restore(work.projects, state);
        }
    }

    /// Takes the stores at `range` back (`back`, the last first) or again;
    /// the status line says of a mix added or deleted where it went, of
    /// several deleted how many, and why one could not be. Whether it said
    /// anything.
    fn take_stores(&mut self, work: &mut Work, range: Range<usize>, back: bool) -> bool {
        let stores: Vec<usize> = if back { range.rev().collect() } else { range.collect() };
        let (mut said, mut deleted, mut failed) = (None, 0, None);
        let mut places = Vec::new();
        for i in stores {
            match self.take_stored(work, i, back) {
                Ok(Some(Taken { place, kind, words })) => {
                    places.push(place);
                    deleted += usize::from(kind == StoreKind::Deleted);
                    said = words.or(said);
                }
                Ok(None) => {}
                Err(why) => failed = failed.or(Some(why)),
            }
        }
        work.changed(&places);
        match (failed, said) {
            (Some(why), _) => work.fail(why),
            (None, Some(_)) if deleted >= 2 => {
                let id = if back { "mixing-status-delete-several-undone" } else { "mixing-status-deleted-several" };
                work.say(i18n::tf(id, &[("count", i18n::count(deleted))]));
            }
            (None, Some(words)) => work.say(words),
            (None, None) => return false,
        }
        true
    }

    /// Takes what a step stored or deleted ([`Self::stores`]) back
    /// (`back`) or again, in the project alone: what follows is for the
    /// caller ([`Self::take_stores`]). Where the project changed so that it
    /// cannot ([`StoreStep::refusal`]), or runs deleted from the mix's
    /// airfoil can still be restored to it and the step would put other
    /// points under them, the project stays as it is, and why:
    /// the step is passed, so the steps before it stay within reach.
    fn take_stored(&mut self, work: &mut Work, i: usize, back: bool) -> Result<Option<Taken>, String> {
        let (Some(Some(step)), Some(file)) = (self.stores.get_mut(i), work.projects.file.as_mut()) else { return Ok(None) };
        let (key, number) = step.place();
        let deleted = || {
            let airfoil = step.replaces_points().then_some(key);
            let held = work.projects.deleted.iter().any(|d| d.holds(airfoil, number));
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
    fn restore(&mut self, projects: &Projects, state: Snapshot) {
        let Snapshot { chosen, group, entry, missing, name, named, duplicated, stored, last } = state;
        let m = &mut *self;
        (m.chosen, m.group, m.entry, m.missing) = (chosen, group, entry, missing);
        (m.name, m.named, m.duplicated) = (name, named, duplicated);
        (m.stored, m.last) = (stored, last);
        (m.index, m.waits) = (None, false);
        if entry.is_some_and(|e| !self.holds(projects, e)) {
            self.entry = None;
            self.missing.clear();
            self.chosen.iter_mut().for_each(|c| c.source = None);
        }
        self.refresh(projects);
        self.quietly();
    }

    /// A step of the history from `from` to `to` in words: a mix deleted,
    /// else what changed of the mix ([`mix_step_words`]), else the mix
    /// stored as it was.
    fn step_words(&self, from: &Snapshot, to: &Snapshot) -> String {
        let stores: Vec<&StoreStep> = self.stores[self.stores_between(from, to)].iter().flatten().collect();
        let deleted: Vec<_> = stores.iter().filter(|s| s.kind() == StoreKind::Deleted).collect();
        match deleted.as_slice() {
            [] => {}
            [step] => return i18n::tf("mixing-step-delete", &[("name", step.name().into())]),
            several => return i18n::tf("mixing-step-delete-several", &[("count", i18n::count(several.len()))]),
        }
        let words = mix_step_words(from, to, stores.iter().any(|s| s.kind() == StoreKind::Added));
        match stores.last() {
            _ if !words.is_empty() => words,
            Some(step) if step.kind() == StoreKind::Added => i18n::tf("mixing-step-store", &[("name", step.name().into())]),
            Some(step) => i18n::tf("mixing-step-update", &[("run", step.place().1.into())]),
            None => words,
        }
    }

    /// The step Undo (`back`) or Redo takes, in words; empty where there is
    /// none. As recorded: what the program changed since (an airfoil gone
    /// from the project) is no part of it, and undo does not bring it back.
    fn next_step(&self, back: bool) -> String {
        let history = &self.history;
        let step = if back { history.undo_step(history.current()).map(|(from, to)| (to, from)) } else { history.redo_step() };
        step.map(|(from, to)| self.step_words(from, to)).unwrap_or_default()
    }

    /// Edit > Undo in Mixing as it names its step: "Undo remove
    /// naca0012"; "Undo" where there is none.
    pub fn undo_text(&self) -> String {
        step_text(true, &self.next_step(true))
    }

    /// Edit > Redo in Mixing as it names its step.
    pub fn redo_text(&self) -> String {
        step_text(false, &self.next_step(false))
    }

    /// Whether `airfoil` is the mix's own, or has no fits of the group but
    /// ones made of the mix ([`Self::may_mix`]).
    fn made_of_the_mix(&self, projects: &Projects, airfoil: AirfoilKey) -> bool {
        let fits = self.fits_of(projects, airfoil);
        self.entry.is_some_and(|e| e.airfoil == airfoil) || (!fits.is_empty() && !fits.into_iter().any(|n| self.may_mix(projects, n)))
    }

    /// Why an airfoil cannot be added to the mix: it is in it already, it is
    /// the mix itself or made of it, or it has no fit of the group.
    pub fn add_refusal(&self, projects: &Projects, airfoil: AirfoilKey) -> Option<String> {
        if self.entry.is_some_and(|e| e.airfoil == airfoil) {
            return Some(i18n::t("mixing-popup-itself"));
        }
        if self.chosen.iter().any(|c| c.airfoil == airfoil) {
            return Some(i18n::t("mixing-popup-chosen"));
        }
        match self.group_mixed(projects) {
            Some(group) if self.fits_of(projects, airfoil).is_empty() => Some(group_words("mixing-popup-no-fit", group, &[])),
            Some(_) if self.made_of_the_mix(projects, airfoil) => Some(i18n::t("mixing-popup-made-of-it")),
            None => Some(i18n::t("mixing-why-no-fits")),
            Some(_) => None,
        }
    }

    /// Adds `airfoil` to the mix, its newest fit of the group mixed: its
    /// weight is taken from the unlocked weights only ([`radar::add`]).
    /// One without a fit of the group joins left out of the mix.
    pub fn choose(&mut self, work: &mut Work, airfoil: AirfoilKey) -> bool {
        if self.chosen.iter().any(|c| c.airfoil == airfoil) || self.made_of_the_mix(work.projects, airfoil) {
            return false;
        }
        let Some(a) = work.projects.airfoil_arc(airfoil) else { return false };
        let name = a.outline.display_name().to_string();
        self.change(work, Changed::Added(airfoil), |mix, work| {
            let active: Vec<usize> = mix.active(work.projects).into_iter().map(|(i, _)| i).collect();
            let fitted = !mix.fits_of(work.projects, airfoil).is_empty();
            let (mut w, mut l) = weights_of(&mix.chosen, &active);
            let weight = if fitted {
                radar::add(&mut w, &mut l);
                write_back(&mut mix.chosen, &active, &w, &l);
                w[w.len() - 1]
            } else {
                1.0 / (active.len() + 1) as f64
            };
            mix.chosen.push(Chosen { airfoil, name, run: None, weight, locked: false, source: None });
            mix.refresh(work.projects);
        });
        true
    }

    /// Takes chosen airfoil `i` out of the mix: its weight goes to the
    /// unlocked others ([`radar::remove`]).
    pub fn remove(&mut self, work: &mut Work, i: usize) {
        if i >= self.chosen.len() {
            return;
        }
        let removed = Changed::Removed(vec![self.chosen[i].name.clone()]);
        self.change(work, removed, |mix, work| {
            let active: Vec<usize> = mix.active(work.projects).into_iter().map(|(k, _)| k).collect();
            if let Some(k) = active.iter().position(|&a| a == i) {
                let (mut w, mut l) = weights_of(&mix.chosen, &active);
                radar::remove(&mut w, &mut l, k);
                let rest: Vec<usize> = active.iter().copied().filter(|&a| a != i).collect();
                write_back(&mut mix.chosen, &rest, &w, &l);
            }
            mix.chosen.remove(i);
            mix.end_emptied();
            mix.refresh(work.projects);
        });
    }

    /// Takes source `k` of the stored mix, whose airfoil is gone, off the
    /// list.
    pub fn remove_missing(&mut self, work: &mut Work, k: usize) {
        if let Some(source) = self.missing.get(k) {
            let removed = Changed::Removed(vec![source.name.clone()]);
            self.change(work, removed, |mix, _| {
                mix.missing.remove(k);
                mix.end_emptied();
            });
        }
    }

    /// Remove them: takes the airfoils without a fit of the group out, and
    /// the sources of a stored mix whose airfoils are gone.
    pub fn remove_unfitted(&mut self, work: &mut Work) {
        let unfitted = self.unfitted(work.projects);
        if unfitted.is_empty() && self.missing.is_empty() {
            return;
        }
        let removed = unfitted.iter().map(|&i| &self.chosen[i]).chain(&self.missing).map(|c| c.name.clone()).collect();
        self.change(work, Changed::Removed(removed), |mix, work| {
            let mut k = 0;
            mix.chosen.retain(|_| {
                k += 1;
                !unfitted.contains(&(k - 1))
            });
            mix.missing.clear();
            mix.end_emptied();
            mix.refresh(work.projects);
        });
    }

    /// A mix whose every airfoil was taken off the list is an empty draft:
    /// its entry stays in the project as it was.
    fn end_emptied(&mut self) {
        if self.chosen.is_empty() && self.missing.is_empty() {
            self.entry = None;
            self.name.clear();
        }
    }

    /// Equal weights: the unlocked airfoils mixed get equal shares of what
    /// the locked leave ([`radar::equalize`]).
    pub fn equal_weights(&mut self, work: &mut Work) -> bool {
        self.change(work, Changed::Mix, |mix, work| {
            let active: Vec<usize> = mix.active(work.projects).into_iter().map(|(i, _)| i).collect();
            let (mut w, l) = weights_of(&mix.chosen, &active);
            let changed = radar::equalize(&mut w, &l);
            write_back(&mut mix.chosen, &active, &w, &l);
            changed
        })
    }

    /// Why Equal weights has nothing to do, where it has not.
    pub fn equal_why_not(&self, projects: &Projects) -> Option<String> {
        let active: Vec<usize> = self.active(projects).into_iter().map(|(i, _)| i).collect();
        if active.len() < 2 {
            return Some(self.needs_two(projects).to_string());
        }
        let (mut w, l) = weights_of(&self.chosen, &active);
        (!radar::equalize(&mut w, &l)).then(|| i18n::t("mixing-equal-done"))
    }

    /// Sets the weight of chosen airfoil `i`, the other unlocked weights
    /// making room ([`radar::set_weight`]).
    pub fn set_weight(&mut self, work: &mut Work, i: usize, value: f64) -> bool {
        let active: Vec<usize> = self.active(work.projects).into_iter().map(|(k, _)| k).collect();
        let Some(k) = active.iter().position(|&a| a == i) else { return false };
        self.change(work, Changed::Mix, |mix, _| {
            let (mut w, l) = weights_of(&mix.chosen, &active);
            let changed = radar::set_weight(&mut w, &l, k, value);
            write_back(&mut mix.chosen, &active, &w, &l);
            changed
        })
    }

    /// The mix's own group: that of an entry's sources, of a draft the
    /// group mixed.
    fn own_group(&self, projects: &Projects) -> Option<MixGroup> {
        let stored = || Some(MixGroup::of_sources(projects.file.as_ref()?, projects.run(self.entry?.run)?));
        stored().and_then(|g| self.indexed(projects)?.listed(g)).or_else(|| self.group_mixed(projects))
    }

    /// The locks of the airfoils mixed that the lock rule counts, in their
    /// order: in the mix's own group those it shows; while another is
    /// looked at those set, also where that group releases them all, as too
    /// few would stay unlocked ([`weights_of`]).
    pub fn locks_counted(&self, projects: &Projects) -> Vec<bool> {
        let own = self.own_group(projects) == self.group_mixed(projects);
        self.weights(projects).into_iter().map(|(i, _, _, shown)| if own { shown } else { self.chosen[i].locked }).collect()
    }

    /// Locks or unlocks the weight of chosen airfoil `i`. The weights the
    /// mix has in its own group stay, whichever group is looked at: they are
    /// set as that group settles them, so the lock holds there what it
    /// shows, also where an airfoil left out has a share of the weights set.
    /// Refused, nothing changed, where fewer than two weights would stay
    /// unlocked ([`radar::set_locked`]).
    pub fn set_locked(&mut self, work: &mut Work, i: usize, on: bool) -> bool {
        let active: Vec<usize> = self.active(work.projects).into_iter().map(|(k, _)| k).collect();
        let Some(k) = active.iter().position(|&a| a == i) else { return false };
        let mut locks = self.locks_counted(work.projects);
        if !radar::set_locked(&mut locks, k, on) {
            return false;
        }
        let group = self.own_group(work.projects);
        let fitted = |c: &Chosen| group.is_some_and(|g| self.fit_in(work.projects, c, g).is_some());
        let own: Vec<usize> = (0..self.chosen.len()).filter(|&k| fitted(&self.chosen[k])).collect();
        self.change(work, Changed::Lock(self.chosen[i].airfoil, on), |mix, _| {
            let chosen = &mut mix.chosen;
            let (weights, _) = weights_of(chosen, &own);
            own.into_iter().zip(weights).for_each(|(k, w)| chosen[k].weight = w);
            active.into_iter().zip(locks).for_each(|(k, l)| chosen[k].locked = l);
        });
        true
    }

    /// Mixes fit `run` of each chosen airfoil `i` of `fits`: where one is
    /// not of the group mixed, the group is then the narrowest that holds
    /// all fits mixed, and the other airfoils keep the fits they are mixed
    /// with (their newest of that group may be another).
    pub fn set_runs(&mut self, work: &mut Work, fits: &[(usize, u32)]) {
        let differs = |&&(i, run): &&(usize, u32)| self.chosen.get(i).is_some_and(|c| c.run != Some(run));
        let Some(&(first, _)) = fits.iter().find(differs) else { return };
        let mut mixed: BTreeMap<usize, u32> = self.active(work.projects).into_iter().collect();
        mixed.extend(fits.iter().copied());
        let all = MixGroup::holding(mixed.values().filter_map(|&n| work.projects.run(n)).map(MixGroup::of));
        let shown = self.group_mixed(work.projects);
        let group = shown.filter(|g| all.is_some_and(|all| g.holds(all))).or(all);
        let fits: Vec<(usize, u32)> = if group == shown { fits.to_vec() } else { mixed.into_iter().collect() };
        self.change(work, Changed::Fit(self.chosen[first].airfoil), |mix, _| {
            mix.group = group;
            for (i, run) in fits {
                if let Some(c) = mix.chosen.get_mut(i).filter(|c| c.run != Some(run)) {
                    c.run = Some(run);
                }
            }
        });
    }

    /// Mixes the fits of `group`, remembered for the session. A step of the
    /// mix's history that stores nothing of a stored mix: its run stays as
    /// it was, the column offers Update mix where the mix of `group` differs
    /// from it, and the fits picked stay picked for when its group is back.
    pub fn set_group(&mut self, work: &mut Work, group: MixGroup) {
        self.change(work, Changed::Group, |mix, work| {
            mix.group = Some(group);
            mix.refresh(work.projects);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// A project of the NACA airfoils `codes`, each with a fit of every
    /// degree of `degrees` (runs numbered in that order).
    fn project(codes: &[&str], degrees: &[usize]) -> Projects {
        use spline_airfoil_designer::bspline_varpro::airfoil::Naca4;
        use spline_airfoil_designer::models::{OptimizationConfig, SplineConfig};
        use spline_airfoil_designer::optimize::{run_optimization, Unmonitored};
        let mut file = spline_airfoil_designer::project::ProjectFile::default();
        for code in codes {
            let data = AirfoilData::new(Naca4::new(code, true).unwrap().points(41), 2, "", code, 6).unwrap();
            for &degree in degrees {
                let config = SplineConfig { degree, num_control_points: 8, continuity: Junction::G2, ..SplineConfig::default() };
                let fit = run_optimization(&config, &OptimizationConfig::default(), &data, &mut Unmonitored).unwrap().fit_result(0.0);
                let sources = vec![MixSource { run: None, name: code.to_string(), weight: 1.0, locked: false }];
                let (outline, run) = core::stored_mix(&fit, sources, code, 41, &[]).unwrap();
                let held = file.airfoils.iter().find(|a| a.outline.display_name() == *code).map(|a| a.key);
                let airfoil = held.unwrap_or_else(|| file.add_airfoil(outline));
                let number = file.next_run;
                let origin = spline_airfoil_designer::project::Origin::Fit { options: OptimizationConfig::default(), history: vec![] };
                file.runs.push(Arc::new(Run { number, airfoil, origin, spline_config: config, ..run }));
                file.next_run += 1;
            }
        }
        let mut projects = Projects::new();
        projects.file = Some(file);
        projects.touch();
        projects
    }

    /// The airfoils of `projects`.
    fn keys(projects: &Projects) -> Vec<AirfoilKey> {
        projects.airfoils().iter().map(|a| a.key).collect()
    }

    /// The weights run `number` of `projects` was stored with.
    fn stored(projects: &Projects, number: u32) -> Vec<f64> {
        projects.run(number).unwrap().sources().unwrap().iter().map(|s| (s.weight * 1e9).round() / 1e9).collect()
    }

    /// The mix by its rules alone, no window: two airfoils chosen are a mix
    /// of the project, a weight changes its run in place, and Undo and Redo
    /// take the steps and the project with them. Each rule says which run it
    /// changed and what to say of it.
    #[test]
    fn a_mix_is_stored_changed_and_taken_back_without_a_window() {
        let mut projects = project(&["2412", "0012"], &[3]);
        let keys = keys(&projects);
        let mut mix = Mix::default();
        mix.refresh(&projects);
        let mut work = Work::new(&mut projects, vec![]);
        assert!(mix.choose(&mut work, keys[0]));
        assert!(mix.entry.is_none() && work.places.is_empty() && work.said.is_empty(), "one airfoil is a draft");
        assert!(mix.choose(&mut work, keys[1]));
        let entry = mix.entry.expect("two are a mix of the project");
        assert_eq!(work.places, [(entry.airfoil, entry.run)]);
        assert!(matches!(work.said.as_slice(), [Ok(_)]), "{:?}", work.said);
        assert!(work.projects.modified);
        assert_eq!(stored(work.projects, entry.run), [0.5, 0.5]);

        assert!(mix.set_weight(&mut work, 0, 0.7));
        assert_eq!(mix.entry, Some(entry), "changed in place");
        assert_eq!(stored(work.projects, entry.run), [0.7, 0.3]);
        assert_eq!(mix.in_project(work.projects), Some(entry.run));

        mix.take_step(&mut work, true);
        assert_eq!(stored(work.projects, entry.run), [0.5, 0.5]);
        mix.take_step(&mut work, true);
        assert!(mix.entry.is_none() && work.projects.run(entry.run).is_none(), "taken out of the project");
        assert_eq!(mix.chosen.iter().map(|c| c.airfoil).collect::<Vec<_>>(), keys[..1]);
        mix.take_step(&mut work, false);
        mix.take_step(&mut work, false);
        assert_eq!((mix.entry, stored(work.projects, entry.run)), (Some(entry), vec![0.7, 0.3]));
        assert!(!mix.can_redo() && work.said.iter().all(Result::is_ok), "{:?}", work.said);
        // Undo and Redo say what they took, once each: where a mix went, of
        // the rest the step (review finding 620).
        mix.take_step(&mut work, true);
        assert_eq!(work.said.last(), Some(&Ok("Undone: weights".to_string())));
        let said = work.said.len();
        mix.take_step(&mut work, true);
        assert!(work.said.last().unwrap().as_ref().unwrap().starts_with("Took mix "), "{:?}", work.said);
        mix.take_step(&mut work, false);
        assert!(work.said.last().unwrap().as_ref().unwrap().starts_with("Added "), "{:?}", work.said);
        mix.take_step(&mut work, false);
        assert_eq!(work.said.last(), Some(&Ok("Redone: weights".to_string())));
        assert_eq!(work.said.len(), said + 3);
    }

    /// Undo names the group looked at and the fit picked, also of a draft
    /// that had none of its own before (review finding 618), and airfoils
    /// taken off by their names.
    #[test]
    fn undo_names_what_was_chosen_and_removed_in_a_draft() {
        let mut projects = project(&["2412", "0012"], &[3, 4]);
        let keys = keys(&projects);
        let mut mix = Mix::default();
        mix.refresh(&projects);
        let mut work = Work::new(&mut projects, vec![]);
        assert!(mix.choose(&mut work, keys[0]) && mix.group.is_none());
        let other = mix.groups(work.projects)[1].0;
        mix.set_group(&mut work, other);
        assert_eq!(mix.undo_text(), "&Undo spline group");
        assert!(mix.chosen[0].run.is_none());
        let fit = mix.fits_of(work.projects, keys[0])[0];
        mix.set_runs(&mut work, &[(0, fit)]);
        assert_eq!(mix.undo_text(), "&Undo fit of 2412");
        mix.remove(&mut work, 0);
        assert_eq!(mix.undo_text(), "&Undo remove 2412");
    }

    /// A drag of the chart is one step, stored where it ends; one held as
    /// Undo is asked for ends there, so Undo takes back the drag.
    #[test]
    fn a_drag_is_one_step_without_a_window() {
        let mut projects = project(&["2412", "0012"], &[3]);
        let keys = keys(&projects);
        let mut mix = Mix::default();
        mix.refresh(&projects);
        let mut work = Work::new(&mut projects, vec![]);
        keys.iter().for_each(|&key| assert!(mix.choose(&mut work, key)));
        let run = mix.entry.unwrap().run;
        let free = [false, false];
        mix.chart_moved(&mut work, &[0, 1], Some((&[0.6, 0.4], &free)), true, false);
        mix.dragging = true;
        mix.chart_moved(&mut work, &[0, 1], Some((&[0.8, 0.2], &free)), false, false);
        assert_eq!(stored(work.projects, run), [0.5, 0.5], "not stored while it is dragged");
        mix.take_step(&mut work, true);
        assert!(mix.let_go && !mix.dragging);
        assert_eq!((mix.chosen[0].weight, stored(work.projects, run)), (0.5, vec![0.5, 0.5]));
        mix.take_step(&mut work, false);
        assert_eq!((mix.chosen[0].weight, stored(work.projects, run)), (0.8, vec![0.8, 0.2]));
    }

    /// A stored mix whose airfoil is being fitted stays as it is: a change
    /// makes another entry, and Undo waits, saying why.
    #[test]
    fn a_mix_being_fitted_stays_without_a_window() {
        let mut projects = project(&["2412", "0012"], &[3]);
        let keys = keys(&projects);
        let mut mix = Mix::default();
        mix.refresh(&projects);
        let mut work = Work::new(&mut projects, vec![]);
        keys.iter().for_each(|&key| assert!(mix.choose(&mut work, key)));
        let first = mix.entry.unwrap();
        let mut work = Work::new(&mut projects, vec![first.airfoil]);
        mix.take_step(&mut work, true);
        assert_eq!((mix.entry, work.places.len()), (Some(first), 0), "Undo waits");
        assert_eq!(work.said, [Ok(crate::app::busy().to_string())]);
        assert!(mix.set_weight(&mut work, 0, 0.7));
        let second = mix.entry.unwrap();
        assert_ne!(second.run, first.run);
        assert_eq!((stored(work.projects, first.run), stored(work.projects, second.run)), (vec![0.5, 0.5], vec![0.7, 0.3]));
    }

    /// The C3 and the G3 fits of two sections are groups of their own, and
    /// after them that of both. Each mixes its own fits; a stored mix opens
    /// in the group of its fits, though the curve of one of G3 fits is
    /// joined with G0; and a fit of another continuity picked widens the
    /// group to that of any. A group whose fits are gone gives way to
    /// another of its degree and sections.
    #[test]
    fn each_continuity_is_a_group_of_its_own() {
        let mut projects = project(&["2412", "0012"], &[3, 5, 5]);
        // Runs 1 to 3 are the first airfoil's, 4 to 6 the second's: of
        // degree 5 the first G3, the second C3, which is newer.
        let set = |projects: &mut Projects, number: u32, continuity| {
            let run = projects.file.as_mut().unwrap().runs.iter_mut().find(|r| r.number == number).unwrap();
            Arc::make_mut(run).spline_config.continuity = continuity;
            projects.touch();
        };
        for (number, continuity) in [(2, Junction::G3), (3, Junction::C3), (5, Junction::G3), (6, Junction::C3)] {
            set(&mut projects, number, continuity);
        }
        let group = |degree, continuity| MixGroup { degree, sections: 2, continuity };
        let (c3, g3, any) = (group(5, Some(Junction::C3)), group(5, Some(Junction::G3)), group(5, None));
        let mut mix = Mix::default();
        mix.refresh(&projects);
        // (Of degree 3 there is one continuity: no group of any.)
        assert_eq!(mix.groups(&projects), [(group(3, Some(Junction::G2)), 2), (c3, 2), (g3, 2), (any, 2)]);
        let words = |g| group_words("mixing-group", g, &[]);
        assert_eq!([c3, g3, any].map(words), ["Degree 5, 2 sections, C3", "Degree 5, 2 sections, G3", "Degree 5, 2 sections, any"]);
        assert_eq!(words(MixGroup { sections: 1, ..any }), "Degree 5, 1 section");

        let mut work = Work::new(&mut projects, vec![]);
        mix.set_group(&mut work, g3);
        for key in keys(work.projects) {
            assert!(mix.choose(&mut work, key));
        }
        assert_eq!(mix.active(work.projects), [(0, 2), (1, 5)]);
        let stored = mix.entry.unwrap().run;
        mix.set_group(&mut work, c3);
        assert_eq!(mix.active(work.projects), [(0, 3), (1, 6)]);
        mix.begin(&mut work);
        mix.open(&mut work, stored);
        assert_eq!((mix.group_mixed(work.projects), mix.active(work.projects)), (Some(g3), vec![(0, 2), (1, 5)]));
        mix.set_runs(&mut work, &[(0, 3)]);
        assert_eq!((mix.group_mixed(work.projects), mix.active(work.projects)), (Some(any), vec![(0, 3), (1, 5)]));
        mix.begin(&mut work);
        mix.open(&mut work, stored);
        assert_eq!((mix.group_mixed(work.projects), mix.active(work.projects)), (Some(any), vec![(0, 3), (1, 5)]));
        mix.set_runs(&mut work, &[(0, 2)]);
        mix.set_group(&mut work, g3);

        set(&mut projects, 2, Junction::C3);
        set(&mut projects, 5, Junction::C3);
        mix.refresh(&projects);
        assert_eq!(mix.group_mixed(&projects), Some(c3));
    }

    /// A new mix of several airfoils is of the group the most of them have a
    /// fit of, of an airfoil with runs to choose from those alone counting.
    #[test]
    fn a_new_mix_is_of_the_group_the_most_have() {
        let mut projects = project(&["2412", "0012", "4415"], &[3, 4]);
        let keys = keys(&projects);
        let group = |degree| Some(MixGroup { degree, sections: 2, continuity: Some(Junction::G2) });
        // Runs 2 and 4 are the fits of degree 4 of the first two.
        for (runs, degree, fits) in [([vec![], vec![], vec![]], 3, [1, 3, 5]), ([vec![2], vec![4], vec![]], 4, [2, 4, 6])] {
            let mut mix = Mix::default();
            let mut work = Work::new(&mut projects, vec![]);
            let airfoils: Vec<_> = keys.iter().copied().zip(runs).collect();
            mix.begin_with(&mut work, &airfoils);
            assert_eq!(work.said.last(), Some(&Ok("Mixing 3 airfoils".to_string())));
            assert_eq!(mix.group_mixed(&projects), group(degree));
            assert_eq!(mix.active(&projects), [(0, fits[0]), (1, fits[1]), (2, fits[2])]);
            assert!(mix.entry.is_some());
        }
    }
}
