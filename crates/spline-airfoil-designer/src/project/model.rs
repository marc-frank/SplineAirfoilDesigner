//! The project as the application keeps it from format 3 on: flat lists of
//! airfoils, runs and searches, each run and search with the cut it was
//! fitted on and its settings as they were set.
//!
//! The file nests (an airfoil holds its runs and searches, a search its
//! fits); the model stays flat, its runs and searches ordered by number, so
//! that a table, a deletion or the last run is a walk over one list. A
//! number is a run's or search's id: given once from `next_run` or
//! `next_search` and never again. An airfoil is known by a key that lives
//! as long as the session: 1, 2, ... in the order a file lists them, then
//! from `next_key`.
//!
//! The lists hold their items behind an [`Arc`], so that the writer's
//! snapshot of a project is a copy of pointers; an edit replaces an item or
//! changes it through [`Arc::make_mut`].

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use super::{now_iso, platform};
use crate::geometry::{AirfoilData, Chord, Cut, Outline};
use crate::mixing::mix_options;
use crate::models::{same_fit_settings, FitResult, IterationRecord, Junction, OptimizationConfig, SplineConfig, ToleranceMetric};
use crate::optimize::fitted_junctions;
use crate::{Error, Result};

/// An airfoil of the project for as long as the session lasts. Nothing in
/// a file names an airfoil: it holds its runs and searches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AirfoilKey(pub u32);

/// What an airfoil or a run is aligned to: its chord is put on (0, 0) to
/// (1, 0), level and 1 long, by one similarity ([`Chord::place`]). Not
/// aligned (Original) is `None` wherever an alignment is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AlignTo {
    /// The chord of the airfoil's points ([`Chord::of`]).
    Data,
    /// The chord of the run's own fitted curve ([`Run::curve_chord`]).
    Curve,
}

impl AlignTo {
    /// Its name in the active language, as the run table's Alignment
    /// column and the window's choices say it; of none, "Original".
    pub fn label(to: Option<AlignTo>) -> &'static str {
        crate::i18n::s(match to {
            None => "core-cell-align-original",
            Some(AlignTo::Data) => "core-cell-align-data",
            Some(AlignTo::Curve) => "core-cell-align-curve",
        })
    }
}

/// The similarity an aligned run is shown on: what it is aligned to, and
/// that chord in the units of the airfoil's points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    pub to: AlignTo,
    pub chord: Chord,
}

/// An airfoil of a project: its outline, uncut. Each run keeps the cut it
/// was fitted on.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectAirfoil {
    pub key: AirfoilKey,
    /// Its points as they were read, whatever it is aligned to: a fit is
    /// always of these.
    pub outline: Outline,
    /// What its new runs are aligned to, and the airfoil itself while no
    /// run of it is shown ([`Self::chord`]). None: Original, as read.
    pub align: Option<AlignTo>,
}

impl ProjectAirfoil {
    /// An airfoil that is not aligned.
    pub fn new(key: AirfoilKey, outline: Outline) -> Self {
        ProjectAirfoil { key, outline, align: None }
    }

    /// The chord the airfoil is shown on while no run of it is: its
    /// points' where it is aligned, to its curve too, which it does not
    /// have yet. None: as read.
    pub fn chord(&self) -> Option<Chord> {
        self.align.and_then(|_| Chord::of(&self.outline.coordinates))
    }
}

/// What [`ProjectFile::align`] did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Aligned {
    /// The airfoils and the runs asked for that have the alignment now,
    /// those that had it already among them.
    pub airfoils: usize,
    pub runs: usize,
    /// The airfoils and runs left as they were: their points or their
    /// curve have no chord.
    pub without_chord: usize,
    /// The numbers of the runs, ascending, and the keys of the airfoils
    /// that changed.
    pub changed_runs: Vec<u32>,
    pub changed_airfoils: Vec<AirfoilKey>,
}

impl Aligned {
    pub fn changed(&self) -> bool {
        !(self.changed_runs.is_empty() && self.changed_airfoils.is_empty())
    }
}

/// How a run got its curve.
#[derive(Debug, Clone, PartialEq)]
pub enum Origin {
    /// An optimizer fitted it to its airfoil's points.
    Fit {
        /// The settings as they were set.
        options: OptimizationConfig,
        history: Vec<IterationRecord>,
    },
    /// It is a mix of other airfoils' fits ([`crate::mixing`]): the exact
    /// mix, which no optimizer fitted, so it has no settings of one and no
    /// history. What it was mixed of, a source a fit, by its number where
    /// known, with its airfoil's name, its weight and its lock, so that the
    /// mix can be adjusted later ([`crate::mixing::resolve_sources`]).
    Mix(Vec<MixSource>),
}

/// A curve of an airfoil of the project: a run of its own, fitted or mixed
/// ([`Origin`]), or a fit of a tolerance search.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    /// Its id: unique among the runs and fits of the project, never given
    /// again.
    pub number: u32,
    pub airfoil: AirfoilKey,
    /// The number of the search it is a fit of.
    pub search: Option<u32>,
    /// A fit's is its search's.
    pub timestamp: String,
    /// The settings as they were set, not as fitted: the continuity of
    /// each junction is [`Run::fitted_continuity`]. Of a mix, what its
    /// curve is ([`crate::mixing::mix_config`]).
    pub spline_config: SplineConfig,
    pub origin: Origin,
    /// The cut of the outline it was fitted on; None where an older file
    /// does not tell. A fit's is its search's.
    pub cut: Option<Cut>,
    /// The curve as fitted, in the units and place of the airfoil's
    /// points, whatever its transform.
    pub result: FitResult,
    /// What the run is aligned to ([`ProjectFile::align`]): the chord of
    /// the airfoil's points, or of its own curve ([`Self::curve_chord`]),
    /// in the units of the airfoil's points, on which the run is shown and
    /// measured ([`Self::shown_result`], [`ProjectFile::sections_of`]):
    /// its curve and its data mapped by the one similarity that puts that
    /// chord's nose on (0, 0) and its trailing edge on (1, 0)
    /// ([`Chord::place`]). The airfoil's points and the curve as stored
    /// stay as they are, so clearing it reverts the run exactly. None:
    /// shown as fitted.
    pub transform: Option<Transform>,
}

/// A fit a mix was made of: the run by its number, its airfoil's name,
/// its weight and whether its weight was locked.
///
/// The number is a reference: run numbers are never given again, so it
/// names that run as long as the project holds it (a fit run again with
/// the same settings keeps the number, 19.16.4, and the reference follows
/// it). Deleting the run leaves the reference as it is, naming no run:
/// the source is gone, and a file saved then leaves it out. The name is a
/// copy, what the airfoil was called when it was mixed: by it a source
/// whose run is gone finds its airfoil's newest fit again.
#[derive(Debug, Clone, PartialEq)]
pub struct MixSource {
    /// The number of the run or fit mixed; None where not known (a mix
    /// read from a file of format 3, or one whose run was gone when its
    /// file was saved).
    pub run: Option<u32>,
    /// What the airfoil was called ([`Outline::display_name`]).
    pub name: String,
    /// Its weight in the mix: at least 0, the weights of a mix adding up
    /// to 1.
    pub weight: f64,
    /// Its weight was locked: adjusting the mix keeps it.
    pub locked: bool,
}

impl MixSource {
    /// Whether it is the same source in a mix as `other`: the same run,
    /// airfoil name and weight. The lock is not compared: it says how the
    /// mix is adjusted, not what it is.
    pub fn same_source(&self, other: &MixSource) -> bool {
        self.run == other.run && self.name == other.name && self.weight == other.weight
    }
}

/// Whether two mixes are of the same sources ([`MixSource::same_source`])
/// in the same order.
fn same_mix(a: &[MixSource], b: &[MixSource]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(s, t)| s.same_source(t))
}

/// How a tolerance search ended, as it measured it.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchOutcomeStored {
    /// Control points per section of the fit it ended on.
    pub control_points: usize,
    /// That fit's largest orthogonal deviation.
    pub max_deviation: f64,
    /// That fit's value of the tolerance's metric; None in a search of an
    /// older file.
    pub deviation: Option<f64>,
    pub met: bool,
    pub cancelled: bool,
    /// Fits it ran: at least as many as it keeps (the batch conversion of
    /// earlier versions kept one).
    pub fits: usize,
    pub evaluations: usize,
    pub seconds: f64,
    pub message: String,
}

/// A tolerance search. Its fits are runs that name it.
#[derive(Debug, Clone, PartialEq)]
pub struct Search {
    /// Its id among the searches, never given again.
    pub number: u32,
    pub airfoil: AirfoilKey,
    pub timestamp: String,
    /// The settings as they were set: `num_control_points` is the start
    /// count, `degree` the start degree.
    pub spline_config: SplineConfig,
    /// With the tolerance.
    pub optimization_config: OptimizationConfig,
    /// The cut its fits were fitted on; None where an older file does not
    /// tell.
    pub cut: Option<Cut>,
    pub outcome: SearchOutcomeStored,
    /// The number of the fit it ended on; None once that fit is deleted
    /// (the window then shows its last fit).
    pub ended_on: Option<u32>,
}

/// Airfoils, their runs and their tolerance searches.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectFile {
    pub created: String,
    /// Stamped by every save, as are `app` and `platform`.
    pub saved: String,
    /// The version of the application that saved it last.
    pub app: String,
    /// The platform it was saved on last: `Windows`, `Darwin`, `Linux` or
    /// `Web`.
    pub platform: String,
    /// The format version of the file it was read from; None for a project
    /// made in the session.
    pub read_version: Option<String>,
    /// The number the next run takes ([`Self::take_run_number`]).
    pub next_run: u32,
    pub next_search: u32,
    /// By key, ascending.
    pub airfoils: Vec<Arc<ProjectAirfoil>>,
    /// Runs and fits, by number, ascending.
    pub runs: Vec<Arc<Run>>,
    /// By number, ascending.
    pub searches: Vec<Arc<Search>>,
    /// The key the next airfoil takes.
    pub next_key: u32,
}

/// A project read from a file, with what was changed on the way.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedProject {
    pub project: ProjectFile,
    pub warnings: Vec<String>,
}

impl Default for ProjectFile {
    /// An empty project of now.
    fn default() -> Self {
        let now = now_iso();
        ProjectFile {
            created: now.clone(),
            saved: now,
            app: crate::VERSION.into(),
            platform: platform(),
            read_version: None,
            next_run: 1,
            next_search: 1,
            airfoils: vec![],
            runs: vec![],
            searches: vec![],
            next_key: 1,
        }
    }
}

impl ProjectFile {
    /// The run or fit of a number.
    pub fn run(&self, number: u32) -> Option<&Run> {
        self.run_arc(number).map(|r| &**r)
    }

    /// The run or fit of a number, as the project holds it.
    pub fn run_arc(&self, number: u32) -> Option<&Arc<Run>> {
        self.runs.binary_search_by_key(&number, |r| r.number).ok().map(|i| &self.runs[i])
    }

    /// The search of a number.
    pub fn search(&self, number: u32) -> Option<&Search> {
        self.searches.binary_search_by_key(&number, |s| s.number).ok().map(|i| &*self.searches[i])
    }

    pub fn airfoil(&self, key: AirfoilKey) -> Option<&ProjectAirfoil> {
        self.airfoil_arc(key).map(|a| &**a)
    }

    /// The airfoil of a key, as the project holds it.
    pub fn airfoil_arc(&self, key: AirfoilKey) -> Option<&Arc<ProjectAirfoil>> {
        self.airfoils.binary_search_by_key(&key, |a| a.key).ok().map(|i| &self.airfoils[i])
    }

    /// Adds an outline and returns its key; one the project holds already
    /// (the same points and names) keeps its key and is not added again.
    /// The decimals are not compared: they are how the points were read, and
    /// a file read again by a reader that counts them otherwise (trailing
    /// zeros) is the same airfoil, which keeps the decimals it was fitted
    /// with.
    pub fn add_airfoil(&mut self, outline: Outline) -> AirfoilKey {
        match self.held_airfoil(&outline) {
            Some(key) => key,
            None => self.push_airfoil(outline),
        }
    }

    /// The key of the airfoil of the same points and names as `outline`
    /// ([`Self::add_airfoil`]), if the project holds one: the airfoil an
    /// outline added (or a mix stored, [`Self::add_mix`]) goes to.
    pub fn held_airfoil(&self, outline: &Outline) -> Option<AirfoilKey> {
        let same = |a: &Outline| a.coordinates == outline.coordinates && a.filename == outline.filename && a.name == outline.name;
        self.airfoils.iter().find(|a| same(&a.outline)).map(|a| a.key)
    }

    /// Adds outlines as [`Self::add_airfoil`] adds each, in their order,
    /// and returns their keys: one the project holds already, or one given
    /// before it among them, is not added again. Each is looked up by its
    /// points and names at once, not compared with every airfoil.
    pub fn add_airfoils(&mut self, outlines: impl IntoIterator<Item = Outline>) -> Vec<AirfoilKey> {
        // Equal points have equal bits, but for the sign of a zero.
        let hash = |o: &Outline| {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (&o.filename, &o.name, o.coordinates.len()).hash(&mut h);
            for p in &o.coordinates {
                ((p.x + 0.0).to_bits(), (p.y + 0.0).to_bits()).hash(&mut h);
            }
            h.finish()
        };
        let mut held: HashMap<u64, Vec<usize>> = HashMap::new();
        for (i, a) in self.airfoils.iter().enumerate() {
            held.entry(hash(&a.outline)).or_default().push(i);
        }
        let same = |a: &Outline, b: &Outline| a.coordinates == b.coordinates && a.filename == b.filename && a.name == b.name;
        outlines
            .into_iter()
            .map(|outline| {
                let h = hash(&outline);
                let found = held.get(&h).and_then(|at| at.iter().find(|&&i| same(&self.airfoils[i].outline, &outline)));
                if let Some(&i) = found {
                    return self.airfoils[i].key;
                }
                held.entry(h).or_default().push(self.airfoils.len());
                self.push_airfoil(outline)
            })
            .collect()
    }

    /// Adds an outline under a new key.
    fn push_airfoil(&mut self, outline: Outline) -> AirfoilKey {
        let key = AirfoilKey(self.next_key);
        self.next_key += 1;
        self.airfoils.push(Arc::new(ProjectAirfoil::new(key, outline)));
        key
    }

    /// The number of a new run or fit. It is not given again, even when the
    /// run is deleted, as the file keeps the counter. A file may hold the
    /// largest counter there is, which gives no number after it: then there
    /// is none to give.
    pub fn take_run_number(&mut self) -> Result<u32> {
        let number = self.next_run;
        self.next_run = number.checked_add(1).ok_or_else(|| Error::new(crate::i18n::t("core-project-no-run-number")))?;
        Ok(number)
    }

    /// The number of a new search, not given again; as for a run, there may
    /// be none left.
    pub fn take_search_number(&mut self) -> Result<u32> {
        let number = self.next_search;
        self.next_search = number.checked_add(1).ok_or_else(|| Error::new(crate::i18n::t("core-project-no-search-number")))?;
        Ok(number)
    }

    /// The transform that aligns `run` to `to`: None where `to` is none,
    /// where the chord asked for does not exist (points or a curve of no
    /// length), or where the project does not hold the run's airfoil.
    pub fn transform_for(&self, run: &Run, to: Option<AlignTo>) -> Option<Transform> {
        let to = to?;
        let chord = match to {
            AlignTo::Data => Chord::of(&self.airfoil(run.airfoil)?.outline.coordinates),
            AlignTo::Curve => run.curve_chord(),
        }?;
        Some(Transform { to, chord })
    }

    /// `run`, a new run, aligned as `earlier` is, the run whose place it
    /// takes; without one, as its airfoil is ([`ProjectAirfoil::align`]).
    pub fn aligned_as(&self, earlier: Option<&Run>, run: Run) -> Run {
        let to = match earlier {
            Some(earlier) => earlier.aligned_to(),
            None => self.airfoil(run.airfoil).and_then(|a| a.align),
        };
        Run { transform: self.transform_for(&run, to), ..run }
    }

    /// Aligns `airfoils`, each with every run and fit it has, and the runs
    /// and fits of the numbers `runs`, those alone, to `to`; with none,
    /// reverts them to Original. Only what they are shown and measured on
    /// changes: the airfoils' points and the curves as stored stay, so
    /// reverting gives them back exactly, and aligning again gives the
    /// same. An airfoil or run without the chord asked for stays as it
    /// was. A run that changes is a new item (its number kept).
    pub fn align(&mut self, airfoils: &BTreeSet<AirfoilKey>, runs: &BTreeSet<u32>, to: Option<AlignTo>) -> Aligned {
        let mut done = Aligned::default();
        // The chord of each airfoil's points, found once for its runs.
        let mut chords: HashMap<AirfoilKey, Option<Chord>> = HashMap::new();
        let mut of_runs: BTreeSet<AirfoilKey> = airfoils.clone();
        if to == Some(AlignTo::Data) {
            of_runs.extend(runs.iter().filter_map(|&n| Some(self.run(n)?.airfoil)));
        }
        for a in self.airfoils.iter_mut().filter(|a| of_runs.contains(&a.key)) {
            let chord = to.and_then(|_| Chord::of(&a.outline.coordinates));
            chords.insert(a.key, chord);
            if !airfoils.contains(&a.key) {
                continue;
            }
            if to.is_some() && chord.is_none() {
                done.without_chord += 1;
                continue;
            }
            done.airfoils += 1;
            if a.align != to {
                *a = Arc::new(ProjectAirfoil { align: to, ..ProjectAirfoil::clone(a) });
                done.changed_airfoils.push(a.key);
            }
        }
        let mut asked: Vec<&mut Arc<Run>> = self.runs.iter_mut().filter(|r| airfoils.contains(&r.airfoil) || runs.contains(&r.number)).collect();
        let own: Vec<Option<Chord>> = match to {
            None => vec![None; asked.len()],
            Some(AlignTo::Data) => asked.iter().map(|r| chords.get(&r.airfoil).copied().flatten()).collect(),
            // A nose takes 0.1 ms to find, and a library has thousands.
            Some(AlignTo::Curve) => crate::batch::on_threads(&asked, 100, |r| r.curve_chord()),
        };
        for (r, chord) in asked.iter_mut().zip(own) {
            let transform = to.zip(chord).map(|(to, chord)| Transform { to, chord });
            if to.is_some() && transform.is_none() {
                done.without_chord += 1;
                continue;
            }
            done.runs += 1;
            if r.transform != transform {
                **r = Arc::new(Run { transform, ..Run::clone(r) });
                done.changed_runs.push(r.number);
            }
        }
        done
    }

    /// Adds a mix stored as an airfoil of its own
    /// ([`crate::mixing::stored_mix`]): its outline (a new airfoil, or the
    /// one of the same points and names the project holds) and its run,
    /// which takes the next number. A mix added again is not added twice:
    /// by the rule of every run (19.16.4, [`Run::same_fit`]), a run of
    /// that airfoil that is the same mix (the same sources and weights, on
    /// the same cut and settings, which the same outline gives) takes the
    /// new run in its place and keeps its number and alignment. Returns
    /// the airfoil's key and the run's number; an error, the project
    /// unchanged, where there is no number left to give.
    pub fn add_mix(&mut self, outline: Outline, run: Run) -> Result<(AirfoilKey, u32)> {
        let held = self.held_airfoil(&outline);
        let run = Run { airfoil: held.unwrap_or(AirfoilKey(0)), search: None, ..run };
        if let Some(i) = self.held_mix_at(&outline, &run) {
            let number = self.runs[i].number;
            self.runs[i] = Arc::new(self.aligned_as(Some(&self.runs[i]), Run { number, ..run }));
            return Ok((self.runs[i].airfoil, number));
        }
        let number = self.take_run_number()?;
        let key = self.add_airfoil(outline);
        self.runs.push(Arc::new(self.aligned_as(None, Run { number, airfoil: key, ..run })));
        Ok((key, number))
    }

    /// The run that is the stored mix of `outline` and `run` already, if
    /// the project holds one: [`Self::add_mix`] would add nothing.
    pub fn held_mix(&self, outline: &Outline, run: &Run) -> Option<u32> {
        self.held_mix_at(outline, run).map(|i| self.runs[i].number)
    }

    fn held_mix_at(&self, outline: &Outline, run: &Run) -> Option<usize> {
        let run = Run { airfoil: self.held_airfoil(outline)?, search: None, ..run.clone() };
        self.runs.iter().position(|r| r.same_fit(&run))
    }

    /// Why mix run `number` cannot be updated in place to `outline` and a
    /// mix of `sources` ([`Self::replace_mix`]); None where it can. It
    /// cannot where the project no longer holds it, where it is no mix,
    /// where `outline` has other points than its airfoil's and the airfoil
    /// has runs or searches besides it (they were fitted to the points the
    /// update replaces, which would no longer be theirs; a new name or a
    /// lock, which keep the points, keeps them), or where one of `sources`
    /// is the run itself or made of it ([`Self::is_made_of`]: a mix is made
    /// of fits that are there before it). Of mixes that an older version
    /// made of each other, a new name or a lock is still taken, which
    /// changes neither the points nor what is mixed. The reason, in the
    /// active language, is worded to follow a colon.
    pub fn mix_update_refusal(&self, number: u32, outline: &Outline, sources: &[MixSource]) -> Option<String> {
        let Some(run) = self.run(number) else {
            return Some(crate::i18n::tf("core-mix-update-gone", &[("run", number.into())]));
        };
        let Some(stored) = run.sources().filter(|_| run.search.is_none()) else {
            return Some(crate::i18n::tf("core-mix-update-not-mix", &[("run", number.into())]));
        };
        let Some(airfoil) = self.airfoil(run.airfoil) else {
            return Some(crate::i18n::clause(&crate::i18n::tf("core-project-run-airfoil-missing", &[("run", number.into())])));
        };
        let others = self.runs_of(run.airfoil).any(|r| r.number != number) || self.searches.iter().any(|s| s.airfoil == run.airfoil);
        let other_points = airfoil.outline.coordinates != outline.coordinates;
        if others && other_points {
            return Some(crate::i18n::tf("core-mix-update-other-runs", &[("airfoil", airfoil.outline.display_name().into())]));
        }
        let changed = other_points || !same_mix(stored, sources);
        if changed && sources.iter().filter_map(|s| s.run).any(|n| self.is_made_of(n, number)) {
            return Some(crate::i18n::t("core-mix-update-own-source"));
        }
        None
    }

    /// Whether run `number` is `mix` or a mix made of it, by its own sources
    /// or by theirs, as far as the project holds them.
    pub fn is_made_of(&self, number: u32, mix: u32) -> bool {
        let (mut ahead, mut seen) = (vec![number], HashSet::new());
        while let Some(n) = ahead.pop() {
            if n == mix {
                return true;
            }
            if seen.insert(n) {
                ahead.extend(self.run(n).and_then(Run::sources).unwrap_or_default().iter().filter_map(|s| s.run));
            }
        }
        false
    }

    /// Updates mix run `number` in place (Update mix): its airfoil's
    /// outline becomes `outline` and the run becomes `run` (a stored mix,
    /// [`crate::mixing::stored_mix`]), the airfoil keeping its key and the
    /// run its number, so that what names them (the selection, another
    /// mix made of this one) names the update. Refused, the project
    /// unchanged, where [`Self::mix_update_refusal`] gives a reason, and
    /// for a run that is no mix. Returns the airfoil's key.
    pub fn replace_mix(&mut self, number: u32, outline: Outline, run: Run) -> Result<AirfoilKey> {
        let Some(sources) = run.sources() else {
            return Err(Error::new(crate::i18n::tf("core-mix-update-not-mix", &[("run", number.into())])));
        };
        if let Some(reason) = self.mix_update_refusal(number, &outline, sources) {
            return Err(Error::new(reason));
        }
        let at = self.runs.binary_search_by_key(&number, |r| r.number).map_err(|_| Error::new(crate::i18n::tf("core-mix-update-gone", &[("run", number.into())])))?;
        let key = self.runs[at].airfoil;
        let a = self.airfoils.binary_search_by_key(&key, |a| a.key).map_err(|_| Error::new(crate::i18n::tf("core-project-run-airfoil-missing", &[("run", number.into())])))?;
        self.airfoils[a] = Arc::new(ProjectAirfoil { outline, ..ProjectAirfoil::clone(&self.airfoils[a]) });
        // Aligned as they were, on the new outline and curve.
        self.runs[at] = Arc::new(self.aligned_as(Some(&self.runs[at]), Run { number, airfoil: key, search: None, ..run }));
        Ok(key)
    }

    /// The runs of an airfoil, the fits of its searches among them, by
    /// number.
    pub fn runs_of(&self, key: AirfoilKey) -> impl Iterator<Item = &Run> + '_ {
        self.runs.iter().map(|r| &**r).filter(move |r| r.airfoil == key)
    }

    /// The fits of a search, by number.
    pub fn fits_of(&self, search: u32) -> impl Iterator<Item = &Run> + '_ {
        self.runs.iter().map(|r| &**r).filter(move |r| r.search == Some(search))
    }

    /// The airfoil a run fitted ([`Self::fitted_sections_of`]); of a
    /// transformed run ([`Run::transform`]) mapped by its transform, as its
    /// curve is shown ([`Run::shown_result`]).
    pub fn sections_of(&self, run: &Run) -> Result<AirfoilData> {
        let cut = self.fitted_sections_of(run)?;
        Ok(match &run.transform {
            Some(t) => cut.transformed(&t.chord),
            None => cut,
        })
    }

    /// The tolerance a run's report is measured against, and what it
    /// limits: its search's of a fit of one, else its own. A mix has none.
    pub fn tolerance_of(&self, run: &Run) -> (Option<f64>, ToleranceMetric) {
        run.tolerance_in(run.search.and_then(|s| self.search(s)))
    }

    /// The airfoil a run fitted, cut as it was for the fit, whatever the
    /// run's transform: at the run's own cut, which is never placed again;
    /// for a run of an older file whose cut is not known, as its settings
    /// cut it.
    pub fn fitted_sections_of(&self, run: &Run) -> Result<AirfoilData> {
        let airfoil = self
            .airfoil(run.airfoil)
            .ok_or_else(|| Error::new(crate::i18n::tf("core-project-run-airfoil-missing", &[("run", run.number.into())])))?;
        match &run.cut {
            Some(cut) => airfoil.outline.with_cut(cut, run.spline_config.split()),
            None => airfoil.outline.cut(run.spline_config.split()),
        }
    }
}

impl Run {
    /// The settings its optimizer fitted it with; None of a mix.
    pub fn options(&self) -> Option<&OptimizationConfig> {
        match &self.origin {
            Origin::Fit { options, .. } => Some(options),
            Origin::Mix(_) => None,
        }
    }

    /// What [`ProjectFile::tolerance_of`] gives this run, where its search
    /// (None: a run of its own) is at hand.
    pub(super) fn tolerance_in(&self, search: Option<&Search>) -> (Option<f64>, ToleranceMetric) {
        let options = search.map(|s| &s.optimization_config).or(self.options());
        options.map_or_else(Default::default, |o| (o.tolerance, o.tolerance_metric))
    }

    pub fn options_mut(&mut self) -> Option<&mut OptimizationConfig> {
        match &mut self.origin {
            Origin::Fit { options, .. } => Some(options),
            Origin::Mix(_) => None,
        }
    }

    /// The evaluations of its fit; none of a mix.
    pub fn history(&self) -> &[IterationRecord] {
        match &self.origin {
            Origin::Fit { history, .. } => history,
            Origin::Mix(_) => &[],
        }
    }

    /// What it was mixed of; None of a fit.
    pub fn sources(&self) -> Option<&[MixSource]> {
        match &self.origin {
            Origin::Fit { .. } => None,
            Origin::Mix(sources) => Some(sources),
        }
    }

    pub fn sources_mut(&mut self) -> Option<&mut Vec<MixSource>> {
        match &mut self.origin {
            Origin::Fit { .. } => None,
            Origin::Mix(sources) => Some(sources),
        }
    }

    /// Its curve as it is shown, measured and exported: mapped by its
    /// transform ([`Self::transform`]) where it has one (its control
    /// points; knots, errors and report stay, a similarity keeping every
    /// measure in chords), else as fitted.
    pub fn shown_result(&self) -> std::borrow::Cow<'_, FitResult> {
        match &self.transform {
            None => std::borrow::Cow::Borrowed(&self.result),
            Some(t) => {
                let mut shown = self.result.clone();
                shown.place(|p| t.chord.place(p));
                std::borrow::Cow::Owned(shown)
            }
        }
    }

    /// The chord of its curve as fitted ([`Chord::of_curves`]): what
    /// [`AlignTo::Curve`] puts it on. None for a curve without one.
    pub fn curve_chord(&self) -> Option<Chord> {
        Chord::of_curves(&self.result.curves())
    }

    /// The continuity of each junction of its curve, from the start of the
    /// outline on: what the fit gave it on its cut
    /// ([`fitted_junctions`]), or of a mix what its curve has there; G0 (C0)
    /// at a corner. Of a run whose cut is not known, what its settings give
    /// the junctions they place.
    pub fn fitted_continuity(&self) -> Vec<Junction> {
        match (&self.cut, self.options()) {
            (Some(cut), Some(options)) => fitted_junctions(&self.spline_config, options, &cut.seams),
            (Some(cut), None) => self.spline_config.seam_specs(&cut.seams),
            (None, _) => self.spline_config.junction_specs(),
        }
    }

    /// [`Self::fitted_continuity`] where it has a label for each junction
    /// of the curve, which is what the run table, the report (the Curve
    /// group's continuity and the Junctions group) and a spline file show;
    /// None for a run whose cut is not known and whose settings
    /// place another number of junctions than its curve has, which says
    /// nothing rather than something wrong.
    pub fn curve_continuity(&self) -> Option<Vec<Junction>> {
        let labels = self.fitted_continuity();
        (labels.len() + 1 == self.result.section_control_points.len()).then_some(labels)
    }

    /// The one continuity set for every junction, corners aside; none where
    /// theirs were set apart ([`crate::optimize::one_continuity`]).
    pub fn one_continuity(&self) -> Option<Junction> {
        self.options().map_or_else(|| self.spline_config.one_continuity(), |options| crate::optimize::one_continuity(&self.spline_config, options))
    }

    /// The continuity set, as its label, corners aside
    /// ([`crate::optimize::continuity_set`]).
    pub fn continuity_set(&self) -> String {
        self.options().map_or_else(|| self.spline_config.continuity_set(), |options| crate::optimize::continuity_set(&self.spline_config, options))
    }

    /// What it is aligned to; None: Original, shown as fitted.
    pub fn aligned_to(&self) -> Option<AlignTo> {
        self.transform.map(|t| t.to)
    }

    /// Whether it is a mix of other airfoils' fits ([`Origin::Mix`]).
    pub fn is_mix(&self) -> bool {
        matches!(self.origin, Origin::Mix(_))
    }

    /// How its curve was made, as the run table and its info name it: the
    /// optimizer's name, or of a mix, which no optimizer fitted, "Mix" in
    /// the active language.
    pub fn method_name(&self) -> &'static str {
        match &self.origin {
            Origin::Mix(_) => crate::i18n::s("core-method-mix"),
            Origin::Fit { options, .. } => options.optimizer.display_name(),
        }
    }

    /// Whether `fit`, a new run of its own, is this run fitted again, and
    /// takes its place and number (19.16.4): both runs of their own, of the
    /// same airfoil and cut, with settings that fit the same ([`Fitted`]);
    /// with a tolerance, also with as many control points per section. A
    /// mix is the same as a mix of the same sources and weights only
    /// ([`MixSource::same_source`]), by the settings the file says it has
    /// ([`mix_options`]): a fit never takes a mix's place, nor a mix a
    /// fit's.
    pub fn same_fit(&self, fit: &Run) -> bool {
        if self.search.is_some() || fit.search.is_some() {
            return false;
        }
        match (&self.origin, &fit.origin) {
            (Origin::Fit { options: a, .. }, Origin::Fit { options: b, .. }) => {
                same_fit(self.fitted(a), fit.fitted(b)) && (a.tolerance.is_none() || self.result.section_counts() == fit.result.section_counts())
            }
            (Origin::Mix(a), Origin::Mix(b)) => same_mix(a, b) && same_fit(self.fitted(&mix_options(&self.result)), fit.fitted(&mix_options(&fit.result))),
            _ => false,
        }
    }

    fn fitted<'a>(&'a self, options: &'a OptimizationConfig) -> Fitted<'a> {
        Fitted { airfoil: self.airfoil, cut: self.cut.as_ref(), config: &self.spline_config, options }
    }
}

impl Search {
    pub fn tolerance(&self) -> f64 {
        self.optimization_config.tolerance.unwrap_or(f64::NAN)
    }

    /// The settings of a fit of the search that has curve `fit`: the
    /// search's, with the control points per section and the degree of
    /// the curve and without the tolerance. A fit whose settings are these
    /// is written without them.
    pub fn derived_fit_settings(&self, fit: &FitResult) -> (SplineConfig, OptimizationConfig) {
        let config = SplineConfig {
            num_control_points: fit.section_control_points.iter().map(Vec::len).max().unwrap_or(0),
            degree: fit.degree,
            ..self.spline_config.clone()
        };
        (config, OptimizationConfig { tolerance: None, ..self.optimization_config.clone() })
    }

    /// Whether `search`, a new search, is this one run again and takes its
    /// place and number: of the same airfoil and cut, with settings that fit
    /// the same ([`Fitted`]).
    pub fn same_fit(&self, search: &Search) -> bool {
        same_fit(self.fitted(), search.fitted())
    }

    fn fitted(&self) -> Fitted<'_> {
        Fitted { airfoil: self.airfoil, cut: self.cut.as_ref(), config: &self.spline_config, options: &self.optimization_config }
    }
}

/// What a fit was made of: the airfoil, its cut and the settings.
struct Fitted<'a> {
    airfoil: AirfoilKey,
    cut: Option<&'a Cut>,
    config: &'a SplineConfig,
    options: &'a OptimizationConfig,
}

/// The rule by which a new run or search replaces an earlier one: the same
/// airfoil and cut, and the same settings as far as they can change the
/// fit on that cut ([`same_fit_settings`]: as the optimizer reads them, the
/// junction positions only where the cut has a junction, the continuity by
/// the junctions as fitted).
fn same_fit(a: Fitted, b: Fitted) -> bool {
    a.airfoil == b.airfoil
        && a.cut == b.cut
        && same_fit_settings((a.config, a.options), (b.config, b.options), a.cut.map(|cut| cut.seams.as_slice()))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use bspline_varpro::KnotPlacement;
    use crate::geometry::{Place, Seam};
    use crate::models::{OptimizerType, Parameterization};
    use crate::Vec2;

    /// A NACA 0012 of 21 points, 11 a side.
    pub(crate) fn naca0012() -> Outline {
        let points = bspline_varpro::airfoil::Naca4::new("0012", true).unwrap().points(11);
        Outline { coordinates: points, filename: "naca0012".into(), name: "NACA 0012".into(), precision: 6 }
    }

    /// A curve of two sections of degree 3, four control points each, on
    /// open uniform knots.
    pub(crate) fn curve() -> FitResult {
        let points = vec![
            vec![Vec2::new(1.0, 0.0), Vec2::new(0.6, 0.07), Vec2::new(0.1, 0.06), Vec2::new(0.0, 0.0)],
            vec![Vec2::new(0.0, 0.0), Vec2::new(0.1, -0.06), Vec2::new(0.6, -0.07), Vec2::new(1.0, 0.0)],
        ];
        FitResult {
            section_knots: bspline_varpro::open_uniform_sections(3, points.iter().map(Vec::len)).unwrap(),
            section_control_points: points,
            degree: 3,
            final_error: 1.5e-7,
            num_evaluations: 4,
            elapsed_seconds: 0.25,
            converged: true,
            cancelled: false,
            report: None,
            rms_error: 1.5e-7,
            message: String::new(),
        }
    }

    /// A run of its own on the NACA 0012 cut at point 5.
    pub(crate) fn run(number: u32, airfoil: AirfoilKey) -> Run {
        Run {
            number,
            airfoil,
            search: None,
            timestamp: "2026-12-07T10:13:02.114502+01:00".into(),
            spline_config: SplineConfig { degree: 3, num_control_points: 4, continuity: Junction::G3, ..SplineConfig::default() },
            origin: Origin::Fit {
                options: OptimizationConfig::default(),
                history: vec![IterationRecord { iteration: 1, error: 0.5, elapsed_seconds: 0.01 }],
            },
            cut: Some(Cut::on_points(vec![5], vec![Seam { corner: false, layout: Some(0) }])),
            result: curve(),
            transform: None,
        }
    }

    /// The settings of a fit.
    fn options(run: &mut Run) -> &mut OptimizationConfig {
        run.options_mut().expect("a fit")
    }

    /// A search of a tolerance on the same cut.
    pub(crate) fn search(number: u32, airfoil: AirfoilKey) -> Search {
        let template = run(0, airfoil);
        Search {
            number,
            airfoil,
            timestamp: "2026-12-07T10:41:19.448170+01:00".into(),
            spline_config: template.spline_config,
            optimization_config: OptimizationConfig {
                tolerance: Some(1e-4),
                knot_placement: KnotPlacement::Free,
                ..OptimizationConfig::default()
            },
            cut: template.cut,
            outcome: SearchOutcomeStored {
                control_points: 4,
                max_deviation: 9e-5,
                deviation: Some(9e-5),
                met: true,
                cancelled: false,
                fits: 1,
                evaluations: 4,
                seconds: 0.25,
                message: "Within tolerance 0.0001.".into(),
            },
            ended_on: None,
        }
    }

    /// A search's fit: of its airfoil, date and cut, with the settings it
    /// gives the curve.
    pub(crate) fn fit_of(s: &Search, number: u32, result: FitResult) -> Run {
        let (spline_config, options) = s.derived_fit_settings(&result);
        Run {
            number,
            airfoil: s.airfoil,
            search: Some(s.number),
            timestamp: s.timestamp.clone(),
            spline_config,
            origin: Origin::Fit { options, history: vec![] },
            cut: s.cut.clone(),
            result,
            transform: None,
        }
    }

    /// The project of the outline, a run of its own and a search of one
    /// fit, which it ended on.
    pub(crate) fn project() -> ProjectFile {
        let mut p = ProjectFile::default();
        let key = p.add_airfoil(naca0012());
        let number = p.take_run_number().unwrap();
        p.runs.push(Arc::new(run(number, key)));
        let mut s = search(p.take_search_number().unwrap(), key);
        let fit = fit_of(&s, p.take_run_number().unwrap(), curve());
        s.ended_on = Some(fit.number);
        p.runs.push(Arc::new(fit));
        p.searches.push(Arc::new(s));
        p
    }

    /// Airfoils are added once; numbers are taken once; runs and searches
    /// are found by number, and the runs of an airfoil and the fits of a
    /// search by theirs.
    #[test]
    fn numbers_and_keys_are_given_once() {
        let mut p = project();
        assert_eq!((p.next_run, p.next_search, p.next_key), (3, 2, 2));
        let first = p.airfoils[0].key;
        assert_eq!(p.add_airfoil(naca0012()), first, "the same outline");
        // Read again with other decimals: the same airfoil, which keeps its own.
        let recounted = Outline { precision: naca0012().precision - 2, ..naca0012() };
        assert_eq!(p.add_airfoil(recounted.clone()), first, "the same points and names");
        assert_eq!(p.airfoil(first).unwrap().outline, naca0012());
        let other = Outline { name: "NACA 0012 again".into(), ..naca0012() };
        let second = p.add_airfoil(other.clone());
        assert_eq!(second, AirfoilKey(2));
        assert_eq!(p.airfoil(second).unwrap().outline, other);
        assert!(p.airfoil(AirfoilKey(3)).is_none());
        // Several at once: each as alone, one given twice among them once.
        // The nose at (-0, 0): the same points.
        let mut zero = naca0012();
        let nose = zero.coordinates.iter().position(|q| q.x == 0.0 && q.y == 0.0).expect("the nose is (0, 0)");
        zero.coordinates[nose].x = -0.0;
        let third = Outline { filename: "third".into(), ..naca0012() };
        let keys = p.add_airfoils([naca0012(), third.clone(), other.clone(), third.clone(), recounted.clone(), zero]);
        assert_eq!(keys, [first, AirfoilKey(3), second, AirfoilKey(3), first, first]);
        assert_eq!(p.airfoils.len(), 3);
        assert_eq!(p.airfoil(AirfoilKey(3)).unwrap().outline, third);
        // A deleted run's number is not given again.
        p.runs.pop();
        assert_eq!(p.take_run_number().unwrap(), 3);
        // The largest counter gives no number: the next would not be below
        // it. The counter stays as it was.
        let mut full = ProjectFile { next_run: u32::MAX, next_search: u32::MAX, ..project() };
        assert_eq!(full.take_run_number().unwrap_err().0, "The project has no number left to give a new run.");
        assert_eq!(full.take_search_number().unwrap_err().0, "The project has no number left to give a new search.");
        assert_eq!((full.next_run, full.next_search), (u32::MAX, u32::MAX));
        full.next_run = u32::MAX - 1;
        assert_eq!(full.take_run_number().unwrap(), u32::MAX - 1);
        assert!(full.take_run_number().is_err());
        assert_eq!(p.run(1).unwrap().number, 1);
        assert!(p.run(2).is_none());
        assert_eq!(p.search(1).unwrap().ended_on, Some(2));
        let mut p = project();
        p.runs.push(Arc::new(run(p.next_run, AirfoilKey(9))));
        p.next_run += 1;
        let numbers = |runs: Vec<&Run>| runs.iter().map(|r| r.number).collect::<Vec<_>>();
        assert_eq!(numbers(p.runs_of(first).collect()), [1, 2]);
        assert_eq!(numbers(p.fits_of(1).collect()), [2]);
        assert!(p.fits_of(2).next().is_none());
    }

    /// A run is cut where its cut says, whatever its settings would cut
    /// now; a run whose cut is not known is cut as its settings say.
    #[test]
    fn a_run_is_drawn_on_its_own_sections() {
        let p = project();
        let mut r = p.runs[0].as_ref().clone();
        assert_eq!(p.sections_of(&r).unwrap().cut.junctions, [Place::Point(5)]);
        r.cut = Some(Cut::on_points(vec![3], vec![Seam { corner: false, layout: Some(0) }]));
        let cut = p.sections_of(&r).unwrap();
        assert_eq!((cut.cut.junctions.clone(), cut.sections[0].len()), (vec![Place::Point(3)], 4));
        r.cut = None;
        assert_eq!(p.sections_of(&r).unwrap(), naca0012().cut(r.spline_config.split()).unwrap());
        r.airfoil = AirfoilKey(7);
        assert_eq!(p.sections_of(&r).unwrap_err().0, "Run 1: its airfoil is not in the project.");
    }

    /// The continuity of each junction is the one fitted on the run's cut:
    /// G0 at a corner for VarPro, C{order} (C0 at a corner) for Direct LSQ;
    /// the settings' without a cut.
    #[test]
    fn a_run_has_the_continuity_it_was_fitted_with() {
        let mut r = run(1, AirfoilKey(1));
        assert_eq!(r.fitted_continuity(), [Junction::G3]);
        r.cut.as_mut().unwrap().seams[0].corner = true;
        assert_eq!(r.fitted_continuity(), [Junction::G0]);
        options(&mut r).optimizer = OptimizerType::DirectLsq;
        assert_eq!(r.fitted_continuity(), [Junction::C0]);
        r.cut.as_mut().unwrap().seams[0].corner = false;
        r.spline_config.continuity = Junction::G2;
        assert_eq!(r.fitted_continuity(), [Junction::C2]);
        r.cut = None;
        assert_eq!(r.fitted_continuity(), [Junction::G2]);
        // What is shown of the curve: a label a junction of it. Settings of
        // three sections, of a run whose cut is not known, do not count the
        // one junction of its curve of two.
        assert_eq!(r.curve_continuity(), Some(vec![Junction::G2]));
        r.spline_config.num_sections = 3;
        assert_eq!((r.fitted_continuity().len(), r.curve_continuity()), (2, None));
    }

    /// A fit's settings are its search's with the count and degree of its
    /// curve and no tolerance, as a search gives them to its fits.
    #[test]
    fn a_fit_has_the_settings_its_search_gives_it() {
        let s = search(1, AirfoilKey(1));
        let mut fit = curve();
        fit.section_control_points[1].push(Vec2::new(1.0, 0.01));
        fit.degree = 2;
        let (config, options) = s.derived_fit_settings(&fit);
        // As fitting.rs builds them for every fit it keeps.
        let mut built = s.spline_config.clone();
        built.num_control_points = fit.section_control_points.iter().map(Vec::len).max().unwrap_or(0);
        built.degree = fit.degree;
        assert_eq!(config, built);
        assert_eq!(options, OptimizationConfig { tolerance: None, ..s.optimization_config.clone() });
        assert_eq!((config.num_control_points, config.degree, options.tolerance), (5, 2, None));
    }

    /// A new fit replaces an earlier one of the same airfoil, cut and
    /// settings; settings that cannot change the fit do not keep them apart.
    #[test]
    fn a_fit_again_replaces_the_earlier_one() {
        let a = run(1, AirfoilKey(1));
        let same = |change: &dyn Fn(&mut Run)| {
            let mut b = run(2, AirfoilKey(1));
            change(&mut b);
            a.same_fit(&b)
        };
        assert!(same(&|_| {}));
        assert!(!same(&|b| b.airfoil = AirfoilKey(2)));
        assert!(!same(&|b| b.cut = None));
        assert!(!same(&|b| b.cut.as_mut().unwrap().junctions = vec![Place::Point(4)]));
        assert!(!same(&|b| b.spline_config.num_control_points = 5));
        assert!(!same(&|b| options(b).smoothing_weight = 0.0));
        assert!(!same(&|b| b.search = Some(1)), "a fit of a search is replaced with its search");
        // Without free knots their gap, without a tolerance its metric and
        // Bezier, change nothing.
        assert!(same(&|b| options(b).min_knot_gap = 0.3));
        assert!(same(&|b| options(b).tolerance_metric = ToleranceMetric::RmsDeviation));
        assert!(same(&|b| b.spline_config.bezier = true));
        // Nor does G0 at corners where the cut is the same.
        assert!(same(&|b| b.spline_config.split_at_corners ^= true));
        // At a corner, G3 and G2 are both G0.
        let mut corner = a.clone();
        corner.cut.as_mut().unwrap().seams[0].corner = true;
        let mut g2 = corner.clone();
        g2.spline_config.continuity = Junction::G2;
        assert!(corner.same_fit(&g2));
        assert!(!same(&|b| b.spline_config.continuity = Junction::G2));
        // One section has no junction: its continuity changes nothing.
        let mut one = a.clone();
        one.spline_config.num_sections = 1;
        one.cut = Some(Cut::on_points(vec![], vec![]));
        let mut c1 = one.clone();
        c1.spline_config.continuity = Junction::C1;
        assert!(one.same_fit(&c1));
        // Nor whether the junction positions were to be fitted, which
        // count where the cut has a junction.
        let mut free = one.clone();
        options(&mut free).optimize_le_position = true;
        assert!(one.same_fit(&free));
        assert!(!same(&|b| options(b).optimize_le_position = true));
        // Nor does a setting the optimizer does not read: VarPro LM's
        // parameterization, ...
        assert!(same(&|b| options(b).parameterization = Parameterization::ArcLength));
        // ... Direct LSQ's smoothing weight, knots and type of continuity
        // (it joins with C of the order set, C0 on a corner); its
        // parameterization counts.
        let mut lsq = a.clone();
        options(&mut lsq).optimizer = OptimizerType::DirectLsq;
        let same_lsq = |change: &dyn Fn(&mut Run)| {
            let mut b = Run { number: 2, ..lsq.clone() };
            change(&mut b);
            lsq.same_fit(&b)
        };
        assert!(same_lsq(&|b| options(b).smoothing_weight = 0.0));
        assert!(same_lsq(&|b| (options(b).knot_placement, options(b).min_knot_gap) = (KnotPlacement::Free, 0.3)));
        assert!(same_lsq(&|b| b.spline_config.continuity = Junction::C3));
        assert!(!same_lsq(&|b| options(b).parameterization = Parameterization::ArcLength));
        assert!(!same_lsq(&|b| b.spline_config.continuity = Junction::G2));
        // With a tolerance: the metric counts, and so do the counts found.
        let mut t = a.clone();
        options(&mut t).tolerance = Some(1e-4);
        let mut u = t.clone();
        assert!(t.same_fit(&u));
        options(&mut u).tolerance_metric = ToleranceMetric::RmsDeviation;
        assert!(!t.same_fit(&u));
        let mut more = t.clone();
        more.result.section_control_points[0].push(Vec2::new(0.0, 0.0));
        assert!(!t.same_fit(&more));
        // Searches by the same rule.
        let s = search(1, AirfoilKey(1));
        let mut again = search(2, AirfoilKey(1));
        again.outcome.met = false;
        assert!(s.same_fit(&again));
        again.optimization_config.min_knot_gap = 0.3;
        assert!(!s.same_fit(&again), "free knots");
    }

    /// A run aligned to the chord of its own curve: shown,
    /// its curve's nose is on (0, 0) and its trailing edge on (1, 0) to
    /// 1e-12, and every point of the curve is mapped as the plane is; its
    /// data go with it (an inserted junction too), so the deviations in
    /// chords hold to 1e-12 and the decimals scale (3 in millimetres at a
    /// chord of 250 are 5). The airfoil's points, the stored curve and the
    /// other runs (another of the same airfoil, a fit of its search) stay
    /// as they were; transforming again sets the same transform, and
    /// reverting gives the run back exactly.
    #[test]
    fn a_run_is_normalized_and_aligned_on_its_own_curve() {
        use crate::analysis::fit_report;
        use crate::geometry::{Chord, Place};
        use crate::optimize::{run_optimization, Unmonitored};
        let round = |v: f64, d: i32| (v * 10f64.powi(d)).round_ties_even() / 10f64.powi(d);
        let (sin, cos) = 0.2f64.sin_cos();
        let unit = bspline_varpro::airfoil::Naca4::new("4415", true).unwrap().points(41);
        let mm: Vec<Vec2> = unit
            .iter()
            .map(|q| Vec2::new(40.0, -12.0) + 250.0 * Vec2::new(cos * q.x - sin * q.y, sin * q.x + cos * q.y))
            .map(|p| p.map(|v| round(v, 3)))
            .collect();
        let outline = Outline { coordinates: mm.clone(), filename: "naca4415_mm".into(), name: "NACA 4415".into(), precision: 3 };
        let mut project = ProjectFile::default();
        let key = project.add_airfoil(outline.clone());
        // Cut between two points: the junction is inserted.
        let inserted = Vec2::new(0.5 * (mm[20].x + mm[21].x), 0.5 * (mm[20].y + mm[21].y));
        let cut = Cut { junctions: vec![Place::Inserted { after: 20, point: inserted }], seams: vec![Seam { corner: false, layout: Some(0) }] };
        let config = SplineConfig { num_control_points: 12, ..SplineConfig::default() };
        let airfoil = outline.with_cut(&cut, config.split()).unwrap();
        let options = OptimizationConfig::default();
        let raw = run_optimization(&config, &options, &airfoil, &mut Unmonitored).unwrap();
        let mut fit = raw.fit_result(0.0);
        fit.report = Some(fit_report(&airfoil.sections, &fit, Some(3), None));
        let fitted = Run { cut: Some(cut.clone()), spline_config: config.clone(), result: fit.clone(), ..run(1, key) };
        project.runs.push(Arc::new(fitted.clone()));
        project.runs.push(Arc::new(Run { cut: Some(cut), spline_config: config, result: fit.clone(), ..run(2, key) }));
        let mut s = search(1, key);
        s.cut = fitted.cut.clone();
        project.runs.push(Arc::new(fit_of(&s, 3, fit.clone())));
        project.searches.push(Arc::new(s));
        let before = project.clone();
        let one = BTreeSet::from([1]);
        let none = BTreeSet::new();
        let done = project.align(&none, &one, Some(AlignTo::Curve));
        assert_eq!(done, Aligned { runs: 1, changed_runs: vec![1], ..Aligned::default() });
        let chord = Chord::of_curves(&fit.curves()).unwrap();
        let run1 = project.run(1).unwrap().clone();
        assert_eq!(run1.transform, Some(Transform { to: AlignTo::Curve, chord }));
        // Nothing else changed: the stored curve, the airfoil's points,
        // the other runs.
        assert_eq!(run1.result, fit);
        assert_eq!(project.airfoils, before.airfoils);
        assert_eq!(project.runs[1..], before.runs[1..]);
        assert_eq!(project.searches, before.searches);
        // The curve shown: its chord from (0, 0) to (1, 0).
        let shown = run1.shown_result().into_owned();
        let on = Chord::of_curves(&shown.curves()).unwrap();
        assert!(on.leading.norm() < 1e-12 && (on.trailing - Vec2::new(1.0, 0.0)).norm() < 1e-12, "{on:?}");
        // Every point of the curve mapped as the plane is.
        for (old, new) in fit.curves().iter().zip(&shown.curves()) {
            assert_eq!(old.knots, new.knots);
            for k in 0..=40 {
                let u = f64::from(k) / 40.0;
                assert!((new.point(u) - chord.place(old.point(u))).norm() < 1e-12, "{u}");
            }
        }
        // The data with it, the inserted junction too; the decimals scale.
        let sections = project.sections_of(&run1).unwrap();
        assert!(sections.outline.coordinates.iter().zip(&mm).all(|(p, q)| *p == chord.place(*q)));
        assert_eq!(sections.cut.junctions, [Place::Inserted { after: 20, point: chord.place(inserted) }]);
        assert_eq!(sections.outline.precision, 5);
        assert_eq!(project.sections_of(project.run(2).unwrap()).unwrap().outline.coordinates, mm, "another run of the airfoil stays");
        // The deviations in chords hold, measured on the run's own frame.
        let again = fit_report(&sections.sections, &shown, Some(sections.outline.precision), None);
        let measured = fit.report.as_ref().unwrap();
        assert!((again.max_deviation - measured.max_deviation).abs() < 1e-12, "{} {}", again.max_deviation, measured.max_deviation);
        assert!((again.rms_deviation - measured.rms_deviation).abs() < 1e-12);
        assert_eq!(again.worst_point, measured.worst_point);
        // Again: the same transform, and nothing that changed.
        let again = project.align(&none, &one, Some(AlignTo::Curve));
        assert_eq!((again.runs, again.changed()), (1, false));
        assert_eq!(project.run(1).unwrap(), &run1);
        // Reverted: the run as it was, exactly.
        assert_eq!(project.align(&none, &one, None).changed_runs, [1]);
        assert_eq!(project, before);
        assert!(!project.align(&none, &one, None).changed());
        assert_eq!(project.align(&none, &BTreeSet::from([9]), Some(AlignTo::Curve)), Aligned::default());

        // The airfoil with all it has, to the chord of its points.
        let all = BTreeSet::from([key]);
        let done = project.align(&all, &BTreeSet::new(), Some(AlignTo::Data));
        assert_eq!((done.airfoils, done.runs, done.changed_runs), (1, 3, vec![1, 2, 3]));
        let of_data = Chord::of(&mm).unwrap();
        assert!(project.runs.iter().all(|r| r.transform == Some(Transform { to: AlignTo::Data, chord: of_data })));
        let a = project.airfoil(key).unwrap();
        assert_eq!((a.align, a.chord()), (Some(AlignTo::Data), Some(of_data)));
        assert_eq!(a.outline, outline, "its points stay");
        let on = Chord::of(&project.sections_of(project.run(2).unwrap()).unwrap().outline.coordinates).unwrap();
        assert!(on.leading.norm() < 1e-12 && (on.trailing - Vec2::new(1.0, 0.0)).norm() < 1e-12, "{on:?}");
        // A new run is aligned as its airfoil is, whatever the others are.
        project.align(&none, &BTreeSet::from([1, 2, 3]), None);
        let new = Run { transform: None, ..project.run(2).unwrap().clone() };
        assert_eq!(project.aligned_as(None, new.clone()).aligned_to(), Some(AlignTo::Data));
        // One that takes a run's place, as that run is.
        assert_eq!(project.aligned_as(project.run(2), new.clone()), new);
        project.align(&all, &BTreeSet::new(), Some(AlignTo::Curve));
        assert_eq!(project.airfoil(key).unwrap().chord(), Some(of_data), "without a run, on its points");
        assert_eq!(project.aligned_as(None, new.clone()).transform, Some(Transform { to: AlignTo::Curve, chord }));
        project.align(&all, &BTreeSet::new(), None);
        assert_eq!(project, before);
        assert_eq!(project.aligned_as(None, new.clone()), new);
        assert_eq!(project.aligned_as(Some(&run1), new.clone()).transform, Some(Transform { to: AlignTo::Curve, chord }));
    }

    /// What has no chord stays as it was, and is counted.
    #[test]
    fn an_airfoil_without_a_chord_is_not_aligned() {
        let mut p = project();
        let flat = Outline { coordinates: vec![Vec2::new(1.0, 1.0); 5], filename: "point".into(), name: "Point".into(), precision: 1 };
        let key = p.add_airfoil(flat);
        let first = p.airfoils[0].key;
        for to in [AlignTo::Data, AlignTo::Curve] {
            let done = p.align(&BTreeSet::from([first, key]), &BTreeSet::new(), Some(to));
            assert_eq!((done.airfoils, done.runs, done.without_chord), (1, 2, 1), "{to:?}");
            assert_eq!(p.airfoil(key).unwrap().align, None);
            assert_eq!(p.airfoil(first).unwrap().align, Some(to));
        }
    }

    /// Many runs, whose chords threads find, each get their own.
    #[test]
    fn every_one_of_many_runs_is_aligned_on_its_own_curve() {
        let mut p = project();
        let first = p.runs[0].clone();
        for k in 0..450u32 {
            let mut run = Run { number: 1000 + k, transform: None, ..Run::clone(&first) };
            let shift = Vec2::new(0.0, f64::from(k));
            run.result.section_control_points.iter_mut().flatten().for_each(|q| *q += shift);
            p.runs.push(Arc::new(run));
        }
        let all = p.airfoils.iter().map(|a| a.key).collect();
        let done = p.align(&all, &BTreeSet::new(), Some(AlignTo::Curve));
        assert_eq!(done.runs, p.runs.len());
        for run in &p.runs {
            assert_eq!(run.transform, run.curve_chord().map(|chord| Transform { to: AlignTo::Curve, chord }), "run {}", run.number);
        }
    }

    /// A fit is of the points as read, and an alignment only shows it
    /// elsewhere: the fit of an airfoil in millimetres, turned, aligned to
    /// its data is the fit of the points aligned first.
    #[test]
    fn an_aligned_fit_is_the_fit_of_aligned_points() {
        use crate::optimize::{run_optimization, Unmonitored};
        let (sin, cos) = 0.2f64.sin_cos();
        let unit = bspline_varpro::airfoil::Naca4::new("4415", true).unwrap().points(41);
        let mm: Vec<Vec2> = unit.iter().map(|q| Vec2::new(40.0, -12.0) + 250.0 * Vec2::new(cos * q.x - sin * q.y, sin * q.x + cos * q.y)).collect();
        let outline = Outline { coordinates: mm, filename: "mm".into(), name: "mm".into(), precision: 6 };
        let chord = Chord::of(&outline.coordinates).unwrap();
        let config = SplineConfig { num_control_points: 10, ..SplineConfig::default() };
        let cut = outline.cut(config.split()).unwrap();
        let aligned = cut.transformed(&chord);
        for optimizer in [OptimizerType::VarPro, OptimizerType::DirectLsq] {
            let options = OptimizationConfig { optimizer, ..OptimizationConfig::default() };
            let fitted = |airfoil: &AirfoilData| run_optimization(&config, &options, airfoil, &mut Unmonitored).unwrap().fit_result(0.0);
            let (of_mm, of_unit) = (fitted(&cut), fitted(&aligned));
            for (a, b) in of_mm.section_control_points.iter().flatten().zip(of_unit.section_control_points.iter().flatten()) {
                let off = (chord.place(*a) - *b).norm();
                assert!(off < 1e-5, "{optimizer:?}: {off:e}");
            }
        }
    }
}
