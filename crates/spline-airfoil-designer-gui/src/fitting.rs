//! Fits, parameter sweeps and the fits of several airfoils (Fit all, Fit
//! the selected airfoils), driven by the window: each fit runs on a
//! worker; the window starts the next one when it ends.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;
use web_time::Instant;

use spline_airfoil_designer::analysis::{deviation_text, tolerance_text};
use spline_airfoil_designer::formatting::{format_duration, number};
use spline_airfoil_designer::geometry::{AirfoilData, Chord, Outline, Seam};
use spline_airfoil_designer::models::{junctions_text, same_fit_settings, FitResult, IterationRecord, Junction, OptimizationConfig, SplineConfig, ToleranceMetric};
use spline_airfoil_designer::optimize::{fitted_junctions, SearchEnd};
use spline_airfoil_designer::project::{AirfoilKey, Origin, Run, Search, SearchOutcomeStored};
use spline_airfoil_designer::BSpline;

use crate::app::{App, Show};
use crate::explorer::{Kept, Row};
use crate::job::{FitJob, Live, Outcome};
use crate::i18n::{self, clause, count};
use crate::messages::Kind;
use crate::settings::{combination_configs, sweep_axes, sweep_x_axis, Axis, AxisValue, Combination};
use crate::theme::Glyph;

/// A sweep in progress.
pub struct Sweep {
    combos: Vec<Vec<(Axis, AxisValue)>>,
    index: usize,
    x_axis: Axis,
    base: SplineConfig,
    opt: OptimizationConfig,
    /// The fits that finished: their combination, their fit, and the run
    /// the project keeps it as.
    results: Vec<(Combination, FitResult, Option<u32>)>,
    left_out: Vec<Combination>,
    shortfalls: Shortfalls,
    /// The combinations whose fit failed.
    failed: Vec<Combination>,
    cancelled: bool,
    /// The run the fit that was cancelled left: the one it was stored as,
    /// or the finished run kept in its place.
    cancelled_run: Option<u32>,
    started: Instant,
    /// The number of the first message said after it started: its
    /// failures are the errors from it on.
    first_message: u64,
}

/// Fit all airfoils, or the selected ones, in progress (spec 19.18): each
/// airfoil in the log's order fitted with the sidebar's settings as Fit
/// spline fits the airfoil on screen, the whole sweep where one is on.
pub struct Airfoils {
    keys: Vec<AirfoilKey>,
    /// The airfoil being fitted, by its place in `keys`, and its step.
    index: usize,
    step: usize,
    /// One combination a step: a sweep's, or one without values.
    combos: Vec<Combination>,
    /// How many combinations its sweep leaves out, of each airfoil.
    left_out: usize,
    base: SplineConfig,
    opt: OptimizationConfig,
    /// Auto is checked: each airfoil gets its own automatic tolerance.
    auto: bool,
    /// The airfoil being fitted, as the project holds it, and its
    /// settings (its own automatic tolerance).
    current: Option<(Outline, OptimizationConfig)>,
    /// A step of it failed.
    failed_here: bool,
    /// The steps finished, those that failed too.
    steps_done: usize,
    /// The fits kept as runs or searches.
    kept: usize,
    /// The airfoils whose every step was fitted, and those a step of which
    /// failed.
    fitted: usize,
    failed: usize,
    shortfalls: Shortfalls,
    cancelled: bool,
    /// The lowest RMS deviation of the fits of the airfoil on screen, and
    /// the run it shows (a search's, the fit it ended on).
    best_shown: Option<(f64, u32)>,
    /// The run a cancelled fit of the airfoil on screen left: the one it
    /// was stored as, or the finished run kept in its place.
    cancelled_shown: Option<u32>,
    /// The airfoil of the latest fit kept.
    last: Option<AirfoilKey>,
    started: Instant,
    /// The number of the first message said after it started.
    first_message: u64,
}

impl Airfoils {
    /// Whether it sweeps: each airfoil gets several fits.
    fn sweeping(&self) -> bool {
        self.combos.len() > 1 || self.combos.first().is_some_and(|c| !c.is_empty())
    }

    /// Its steps: each airfoil's fits.
    fn steps(&self) -> usize {
        self.keys.len() * self.combos.len()
    }

    /// The name of the airfoil being fitted.
    fn name(&self) -> &str {
        self.current.as_ref().map_or("", |(o, _)| o.display_name())
    }
}

/// What runs in the background.
pub enum Running {
    Fit(FitJob),
    Sweep(FitJob, Box<Sweep>),
    Airfoils(FitJob, Box<Airfoils>),
}

impl Running {
    fn job(&mut self) -> &mut FitJob {
        match self {
            Running::Fit(j) | Running::Sweep(j, _) | Running::Airfoils(j, _) => j,
        }
    }

    /// The settings of the fit running now (of a sweep's, its step's base).
    pub fn configs(&self) -> (&SplineConfig, &OptimizationConfig) {
        match self {
            Running::Fit(j) | Running::Sweep(j, _) | Running::Airfoils(j, _) => (&j.config, &j.options),
        }
    }

    /// The junctions of the fit running now, in chain order: the
    /// continuity each is fitted with, and whether it is a corner.
    pub fn junctions(&self) -> Vec<(Junction, bool)> {
        let (Running::Fit(j) | Running::Sweep(j, _) | Running::Airfoils(j, _)) = self;
        let labels = fitted_junctions(&j.config, &j.options, &j.cut.seams);
        labels.into_iter().enumerate().map(|(k, l)| (l, j.cut.seams.get(k).is_some_and(|s| s.corner))).collect()
    }

    /// `outline`, that of the airfoil being fitted, cut as the fit running
    /// now has it.
    pub fn cut(&self, outline: &Outline) -> Option<AirfoilData> {
        let (Running::Fit(j) | Running::Sweep(j, _) | Running::Airfoils(j, _)) = self;
        outline.with_cut(&j.cut, j.config.split()).ok()
    }

    pub fn live(&self) -> Arc<Live> {
        match self {
            Running::Fit(j) | Running::Sweep(j, _) | Running::Airfoils(j, _) => j.live.clone(),
        }
    }

    /// How far the job is, for the Fit area: a fit's evaluations, the
    /// fit a search is on, or the finished fits of a sweep or of several
    /// airfoils.
    pub fn progress(&self) -> Progress {
        let live = self.live();
        match self {
            Running::Fit(j) if j.options.tolerance.is_some() => Progress::Search { fit: live.refits().len() + 1 },
            Running::Fit(_) => Progress::Fit { evaluations: live.evaluations() },
            Running::Sweep(_, sweep) => Progress::Steps { done: sweep.index, of: sweep.combos.len() },
            Running::Airfoils(_, all) => Progress::Steps { done: all.steps_done, of: all.steps() },
        }
    }

    /// What a sweep fits now: "degree 5, 12 control points"; of a sweep
    /// of each airfoil too.
    pub fn step_label(&self) -> Option<String> {
        match self {
            Running::Sweep(_, sweep) => sweep.combos.get(sweep.index).map(|c| sweep_words(c)),
            Running::Airfoils(_, all) if all.sweeping() => all.combos.get(all.step).map(|c| sweep_words(c)),
            _ => None,
        }
    }

    /// The airfoil being fitted of several, its place among them (from 1)
    /// and their count.
    pub fn airfoil_label(&self) -> Option<(String, usize, usize)> {
        match self {
            Running::Airfoils(_, all) => Some((all.name().to_string(), all.index + 1, all.keys.len())),
            _ => None,
        }
    }

    /// Of the fits of several airfoils, the airfoil being fitted: the one
    /// the plots show, not the one on screen before the job.
    pub fn of_several(&self) -> Option<(AirfoilKey, &Outline)> {
        match self {
            Running::Airfoils(_, all) => Some((*all.keys.get(all.index)?, &all.current.as_ref()?.0)),
            _ => None,
        }
    }

    /// The lowest RMS deviation of a sweep's fits so far.
    pub fn lowest_so_far(&self) -> Option<f64> {
        match self {
            Running::Sweep(_, sweep) => sweep.best().map(|(_, fit, _)| fit.rms_deviation()),
            _ => None,
        }
    }

    pub fn cancel(&self) {
        self.live().cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// The question before cancelling a job of several fits: its title
    /// (the accept button's label too) and its sentence, how many of its
    /// fits are kept, not those that failed, and that cancelling keeps
    /// them. None for a single fit, which Cancel stops at once.
    pub fn cancel_question(&self) -> Option<(&'static str, String)> {
        // With a sweep of several airfoils the runs are counted, else the
        // airfoils.
        let (title, some, none, done, total) = match self {
            Running::Fit(j) if j.options.tolerance.is_some() => {
                let made = self.live().refits().len();
                ("fitting-cancel-search", "fitting-cancel-search-question", "fitting-cancel-search-none", made, made)
            }
            Running::Fit(_) => return None,
            Running::Sweep(_, sweep) => {
                ("fitting-cancel-sweep", "fitting-cancel-sweep-question", "fitting-cancel-sweep-none", sweep.results.len(), sweep.combos.len())
            }
            Running::Airfoils(_, all) if all.sweeping() => {
                ("fitting-cancel-fitting", "fitting-cancel-airfoil-runs-question", "fitting-cancel-airfoil-runs-none", all.kept, all.steps())
            }
            Running::Airfoils(_, all) => {
                ("fitting-cancel-fitting", "fitting-cancel-airfoils-question", "fitting-cancel-airfoils-none", all.fitted, all.keys.len())
            }
        };
        Some((i18n::s(title), i18n::tf(if done == 0 { none } else { some }, &[("done", count(done)), ("count", count(total))])))
    }
}

impl Sweep {
    /// The fit with the lowest RMS deviation so far (the first of equals),
    /// with its combination and its run.
    fn best(&self) -> Option<&(Combination, FitResult, Option<u32>)> {
        self.results.iter().fold(None::<&(Combination, FitResult, Option<u32>)>, |b, r| match b {
            Some(b) if b.1.rms_deviation() <= r.1.rms_deviation() => Some(b),
            _ => Some(r),
        })
    }

    /// What the chart shows of it.
    fn chart(&self) -> SweepChart {
        SweepChart {
            base: self.base.clone(),
            opt: self.opt.clone(),
            x_axis: self.x_axis,
            planned: self.combos.clone(),
            left_out: self.left_out.clone(),
            made: self.results.iter().map(|(c, ..)| c.clone()).collect(),
            failed: self.failed.clone(),
        }
    }
}

/// A sweep as the runs chart draws it: its settings, the axis along x,
/// the fits it makes and the combinations it leaves out, and the
/// combinations whose fit finished (their runs are the project's: one
/// deleted is not made any more) and whose fit failed (the message log says
/// why).
#[derive(Clone)]
pub struct SweepChart {
    base: SplineConfig,
    opt: OptimizationConfig,
    x_axis: Axis,
    planned: Vec<Combination>,
    left_out: Vec<Combination>,
    made: Vec<Combination>,
    failed: Vec<Combination>,
}

/// A run in the sweep's chart: its values of the swept settings, in the
/// sweep's order, and its point.
pub(crate) struct SweepPoint {
    combo: Combination,
    pub(crate) at: [f64; 2],
    /// Its number (of a search, the fit it ended on) and the control
    /// points of its sections.
    run: u32,
    counts: Vec<usize>,
    /// It was cancelled, or it stands for a search that was.
    cancelled: bool,
}

/// The values of a sweep's combination, to find it among the sweep's
/// others, which have the same axes.
fn value_key<'a>(combo: impl IntoIterator<Item = &'a (Axis, AxisValue)>) -> Vec<u64> {
    // (Adding 0 makes one zero of the two that are equal.)
    combo.into_iter().map(|(_, v)| (v.as_f64() + 0.0).to_bits()).collect()
}

/// How far a running job is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// A single fit, with the evaluations it took so far.
    Fit { evaluations: usize },
    /// A tolerance search, on its `fit`th fit.
    Search { fit: usize },
    /// A sweep, or the fits of several airfoils: `done` of `of` fits
    /// finished.
    Steps { done: usize, of: usize },
}

/// Curves fitted to an airfoil's points as they show on `chord` (None: as
/// they are).
fn placed_curves(mut curves: Vec<BSpline>, chord: Option<&Chord>) -> Vec<BSpline> {
    if let Some(chord) = chord {
        for p in curves.iter_mut().flat_map(|c| &mut c.control_points) {
            *p = chord.place(*p);
        }
    }
    curves
}

/// The curves of a step of a running fit. A step whose control points and
/// knots are not those of curves of its degree has none: nothing is drawn
/// of it, where evaluating such a curve would end the app.
fn preview_curves(preview: &crate::job::Preview) -> Vec<BSpline> {
    let curves: Vec<BSpline> = preview
        .control_points
        .iter()
        .zip(&preview.knots)
        .filter_map(|(c, k)| BSpline::new(preview.degree, k.clone(), c.clone()).ok())
        .collect();
    if curves.len() == preview.control_points.len() && preview.knots.len() == preview.control_points.len() {
        curves
    } else {
        Vec::new()
    }
}

/// What the user should look at in a fit that finished, as its lamp says
/// it: a search missed its tolerance, or the solver did not converge.
fn shortfall(outcome: &Outcome, options: &OptimizationConfig) -> Option<Glyph> {
    match outcome.raw.search.as_ref().filter(|_| options.tolerance.is_some()) {
        Some(search) => (!search.met).then_some(Glyph::LampMissed),
        None => (!outcome.raw.success).then_some(Glyph::LampNotConverged),
    }
}

/// The finished fits of a job of several with a [`shortfall`].
#[derive(Clone, Copy, Default)]
struct Shortfalls {
    missed: usize,
    unconverged: usize,
}

impl Shortfalls {
    fn add(&mut self, outcome: &Outcome, options: &OptimizationConfig) {
        match shortfall(outcome, options) {
            Some(Glyph::LampMissed) => self.missed += 1,
            Some(_) => self.unconverged += 1,
            None => {}
        }
    }

    /// Its part of the job's end: ", 2 missed the tolerance, 1 did not
    /// converge"; with `runs`, where the end counts airfoils, ", 2 runs
    /// missed the tolerance". Empty without one.
    fn words(self, runs: bool) -> String {
        let of = if runs { "runs" } else { "fits" };
        [("fitting-several-missed", self.missed), ("fitting-several-unconverged", self.unconverged)]
            .into_iter()
            .filter(|(_, n)| *n > 0)
            .map(|(id, n)| format!(", {}", i18n::tf(id, &[("of", of.into()), ("count", count(n))])))
            .collect()
    }

    /// The kind of message the job's end is, as a single fit's
    /// ([`fitted_words`]).
    fn kind(self) -> Kind {
        match self {
            Shortfalls { missed: 1.., .. } => Kind::Problem(Glyph::LampMissed),
            Shortfalls { unconverged: 1.., .. } => Kind::Problem(Glyph::LampNotConverged),
            _ => Kind::Ordinary,
        }
    }
}

/// How a fit ended, in its own words, and what kind of message that is:
/// "Fitted e387: 2 × 11 control points, max deviation 8.24e-06, missed
/// 2e-06, in 6 ms" (a problem, after the missed lamp); "Cancelled e387
/// after 31 evaluations".
pub(crate) fn fitted_words(name: &str, outcome: &Outcome, options: &OptimizationConfig) -> (String, Kind) {
    let search = outcome.raw.search.as_ref();
    if outcome.cancelled {
        let evaluations = search.map_or(outcome.raw.evaluations, |s| s.evaluations);
        return (i18n::tf("fitting-fit-cancelled-after", &[("name", name.into()), ("count", count(evaluations))]), Kind::Ordinary);
    }
    let fit = &outcome.fit;
    let counts = crate::sidebar::count_text(&fit.section_counts());
    let max = fit.report.as_ref().map(|r| r.max_deviation).or(search.map(|s| s.max_deviation));
    let rms = options.tolerance.is_some() && options.tolerance_metric == ToleranceMetric::RmsDeviation;
    // A search that met no tolerance because its fit runs back on itself
    // names that, as the deviation may be within the tolerance.
    let back = search
        .filter(|s| !s.met && SearchEnd::parse(&s.message).is_some_and(|end| end.runs_back()))
        .and(fit.report.as_ref())
        .and_then(|r| r.run_back.flatten());
    let (metric, reached) = if let Some((_, distance)) = back {
        ("back", Some(distance))
    } else if rms {
        ("rms", Some(fit.rms_deviation()))
    } else {
        (if max.is_some() { "max" } else { "none" }, max)
    };
    let deviation = reached.map(|d| deviation_text(d, options.tolerance)).unwrap_or_default();
    let shortfall = shortfall(outcome, options);
    let check = match shortfall {
        Some(Glyph::LampMissed) => "missed",
        Some(_) => "unconverged",
        None if options.tolerance.is_some() && search.is_some() => "within",
        None => "none",
    };
    let tolerance = options.tolerance.map(|t| tolerance_text(t, reached.unwrap_or_default())).unwrap_or_default();
    let args = [
        ("name", name.into()),
        ("counts", counts.into()),
        ("metric", metric.into()),
        ("deviation", deviation.into()),
        ("check", check.into()),
        ("tolerance", tolerance.into()),
        ("duration", format_duration(outcome.elapsed).into()),
    ];
    (i18n::tf("fitting-fitted", &args), shortfall.map_or(Kind::Ordinary, Kind::Problem))
}

/// Why the settings cannot be fitted, in the settings column's words
/// (the library's own words of a rule the column already keeps are not
/// for the user): "G3 needs degree 3 or more. Raise the degree, or choose
/// G2 or lower."
#[cfg(test)]
pub fn settings_words(error: &str) -> String {
    settings_words_in(error, error)
}

/// [`settings_words`] of the library's error as it says it in English
/// (`english`, whose words are read) and in the active language (`local`,
/// said where no rule of the column is found).
fn settings_words_in(english: &str, local: &str) -> String {
    let error = english;
    let number_after = |text: &str, from: &str| text.split(from).nth(1).and_then(|t| t.split(|c: char| !c.is_ascii_digit()).next()).and_then(|n| n.parse::<usize>().ok());
    if error.starts_with("num_sections must be") {
        return i18n::t("fitting-settings-sections");
    }
    if error.starts_with("tolerance must be positive") {
        return i18n::t("fitting-settings-tolerance");
    }
    if error.starts_with("min_knot_gap must be") {
        return i18n::tf("fitting-settings-knot-spacing", &[("most", number(0.5, "g").into())]);
    }
    if let (Some(spec), Some(least)) = (error.split(' ').next(), number_after(error, "requires degree >= ")) {
        // A continuity, or a junction's, above what the degree joins.
        let order = spec.get(1..).and_then(|d| d.parse::<usize>().ok()).unwrap_or(least);
        let lower = spec.chars().next().map(|c| format!("{c}{}", order.saturating_sub(1))).unwrap_or_default();
        let args = [("spec", spec.into()), ("least", least.to_string().into()), ("lower", lower.into())];
        return i18n::tf("fitting-settings-degree", &args);
    }
    if error.starts_with("A Bezier curve of degree") {
        if let (Some(degree), Some(count)) = (number_after(error, "degree "), number_after(error, "got ")) {
            let args = [("degree", degree.to_string().into()), ("points", (degree + 1).to_string().into()), ("count", count.to_string().into())];
            return i18n::tf("fitting-settings-bezier", &args);
        }
    }
    i18n::tf("fitting-settings-other", &[("reason", clause(local).into())])
}

/// Why the settings of the column cannot be fitted ([`settings_words`]),
/// `local` the error the settings gave in the active language: the
/// library's words are read as it says them in English.
pub(crate) fn settings_error_words(settings: &crate::settings::Settings, local: &str) -> String {
    let english = i18n::english(|| settings.spline_config().err().or_else(|| settings.optimization_config().err()));
    settings_words_in(english.as_ref().map_or(local, |e| e.0.as_str()), local)
}

/// Why `outline` cannot be cut as the settings cut it: "naca2412 has 9
/// points, too few for 10 sections. Lower Sections to 8 or fewer." Of a
/// sweep's step after its combination (`combo`; empty without a sweep).
/// `error` is the core's, said where fewer sections would not help.
fn cut_error_words(outline: &Outline, split: spline_airfoil_designer::geometry::Split, combo: &[(Axis, AxisValue)], error: &str) -> String {
    let (points, most) = (outline.coordinates.len(), outline.most_sections());
    let words = if (1..split.sections).contains(&most) {
        let id = if points <= split.sections { "fitting-cut-too-few" } else { "fitting-cut-too-few-side" };
        let args = [
            ("name", outline.display_name().into()),
            ("points", i18n::count(points)),
            ("sections", split.sections.to_string().into()),
            ("most", most.to_string().into()),
        ];
        i18n::tf(id, &args)
    } else {
        i18n::tf("fitting-cut-failed", &[("name", outline.display_name().into()), ("reason", clause(error).into())])
    };
    if combo.is_empty() {
        return words;
    }
    i18n::tf("fitting-step-failed", &[("what", sweep_words(combo).into()), ("reason", words.into())])
}

/// A sweep's combination in words, as the fit settings name it: "degree
/// 5, 30 control points".
fn sweep_words(combo: &[(Axis, AxisValue)]) -> String {
    let word = |(axis, value): &(Axis, AxisValue)| {
        // A whole value as a number (German chooses its plural by it),
        // shown as the label shows it; a weight as its label.
        let value = match value {
            AxisValue::Int(i) => i18n::FluentValue::from(*i),
            AxisValue::Float(_) => value.label().into(),
        };
        let id = match axis {
            Axis::Degree => "fitting-combo-degree",
            Axis::ControlPoints => "fitting-combo-control-points",
            Axis::Sections => "fitting-combo-sections",
            Axis::Smoothing => "fitting-combo-smoothing",
        };
        i18n::tf(id, &[("value", value)])
    };
    combo.iter().map(word).collect::<Vec<_>>().join(", ")
}

/// A step of a job that failed, for the message log: what it fitted (a
/// combination, an airfoil's name), then why.
fn step_failed(what: &str, error: &str) -> String {
    i18n::tf("fitting-step-failed", &[("what", what.into()), ("reason", clause(error).into())])
}

/// What a tolerance limits, as the runs plot's axis names it.
fn metric_name(metric: ToleranceMetric) -> String {
    match metric {
        ToleranceMetric::MaxDeviation => i18n::t("fitting-axis-max-deviation"),
        ToleranceMetric::RmsDeviation => i18n::t("fitting-axis-rms-deviation"),
    }
}

impl App {
    /// The airfoils being fitted: of a job over several airfoils those it
    /// fits, of every other the airfoil on screen.
    pub(crate) fn fitted_now(&self) -> &[AirfoilKey] {
        match &self.running {
            Some(Running::Airfoils(_, all)) => &all.keys,
            _ if self.fitting() => self.projects.current.as_slice(),
            _ => &[],
        }
    }

    /// Whether airfoil `key` is being fitted ([`Self::fitted_now`]).
    pub(crate) fn being_fitted(&self, key: AirfoilKey) -> bool {
        self.fitted_now().contains(&key)
    }

    /// What a job's end says of its failures, which it logged from message
    /// `first` on: that the message log lists them, or how many of their
    /// lines it still keeps (it keeps the session's last 200 messages).
    fn failures_words(&self, first: u64) -> String {
        match self.messages.kept_since(first, Kind::Error) {
            (_, true) => i18n::t("fitting-failures-listed"),
            (0, false) => i18n::t("fitting-failures-gone"),
            (kept, false) => i18n::tf("fitting-failures-last", &[("count", count(kept))]),
        }
    }

    /// One continuity label per junction of a curve fitted with `config`
    /// and `options`, as the fit joins them ([`fitted_junctions`]: Direct
    /// LSQ with C continuity): at the junctions the next fit has (a corner
    /// of the data is G0, C0) when it is cut as `config` cuts it, else at
    /// the junctions of the layout.
    pub fn junction_labels(&self, config: &SplineConfig, options: &OptimizationConfig) -> Vec<Junction> {
        match self.next_cut().as_ref().and_then(|c| c.airfoil.as_ref()) {
            Some(a) if a.split == config.split() => fitted_junctions(config, options, &a.cut.seams),
            _ => {
                let layout: Vec<Seam> = (0..config.num_sections.saturating_sub(1)).map(|k| Seam { corner: false, layout: Some(k) }).collect();
                fitted_junctions(config, options, &layout)
            }
        }
    }

    /// The sidebar's settings, with an automatic tolerance updated first.
    fn configs(&mut self) -> spline_airfoil_designer::Result<(SplineConfig, OptimizationConfig)> {
        let config = self.settings.spline_config()?;
        if self.settings.tolerance_mode() {
            self.quiet = true;
            self.update_auto_tolerance();
            self.accept_settings_quietly();
        }
        Ok((config, self.settings.optimization_config()?))
    }

    /// The Fit spline button. The split belongs to the fit: the outline is
    /// cut for the section count and the corners setting here, not when
    /// they change, and anew, not where the run on screen was cut. The run
    /// keeps the cut; the project, the outline.
    pub fn on_fit(&mut self) {
        let Some(shown) = self.airfoil() else {
            return self.set_status(i18n::s("fitting-open-airfoil-first"));
        };
        if let Some(why) = self.settings.sweep_too_many() {
            return self.set_status(why);
        }
        // The airfoil's points as the project holds them, not as its
        // alignment shows them; so is the automatic tolerance, of their
        // decimals.
        let outline = self.stored_outline().cloned().unwrap_or_else(|| shown.outline.clone());
        let (config, opt) = match self.configs() {
            Ok(c) => c,
            Err(e) => return self.fail(settings_error_words(&self.settings, &e.0)),
        };
        let airfoil = match outline.cut(config.split()) {
            Ok(a) => a,
            Err(e) => return self.fail(cut_error_words(&outline, config.split(), &[], &e.0)),
        };
        self.show_to_fit(airfoil.clone());
        if self.settings.sweeping() {
            return self.start_sweep(config, opt);
        }
        // The status line announces the fit in its own words for a frame,
        // then the fit starts; its progress is the Fit area's.
        // Every junction as it will be joined: a corner of the data with G0
        // (C0), every junction of a Direct LSQ fit with C continuity. One
        // section has none to join, and the words name no continuity.
        let specs = fitted_junctions(&config, &opt, &airfoil.cut.seams);
        let joined = !specs.is_empty();
        let mut args = vec![("name", airfoil.outline.display_name().into()), ("degree", config.degree.to_string().into())];
        if joined {
            args.push(("mode", junctions_text(&specs, ", ").into()));
        }
        let id = match opt.tolerance {
            Some(t) => {
                args.push(("tolerance", number(t, ".3g").into()));
                if joined { "fitting-start-tolerance" } else { "fitting-start-tolerance-one" }
            }
            None => {
                // The control points each section gets: a section at a
                // corner takes of the count what its points determine ("25, 12").
                let counts = spline_airfoil_designer::optimize::fitted_counts(&config, &opt, &airfoil).unwrap_or_else(|_| vec![config.num_control_points; config.num_sections.max(1)]);
                args.push(("counts", crate::sidebar::count_text(&counts).into()));
                if joined { "fitting-start-count" } else { "fitting-start-count-one" }
            }
        };
        self.set_status(i18n::tf(id, &args));
        self.preparing = Some(Box::new((config, opt, airfoil)));
    }

    /// Starts the fit `on_fit` prepared.
    fn start_fit(&mut self, (config, opt, airfoil): (SplineConfig, OptimizationConfig, AirfoilData)) {
        self.show_job_starting();
        let live = Live::new(airfoil.outline.display_name(), self.live_mode);
        let job = FitJob::start(config, opt, airfoil, live);
        self.running = Some(Running::Fit(job));
    }

    /// The refits of the running tolerance search in the runs plot, against
    /// the tolerance's metric (`y`). The `first` drawn fit the range to
    /// them; after that a view the user moved stays.
    fn show_live_refits(&mut self, refits: &[crate::job::Refit], tolerance: f64, y: &str, first: bool) {
        let mut points: Vec<[f64; 2]> = refits.iter().map(crate::job::Refit::point).collect();
        let latest = *points.last().expect("at least one refit");
        points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        let c = &mut self.comparison;
        c.x_label = i18n::t("fitting-axis-control-points");
        c.y_label = y.into();
        c.log_x = false;
        c.log_y = points.iter().all(|p| p[1] > 0.0) && tolerance > 0.0;
        c.ticks = None;
        c.y_ticks = None;
        c.tolerance = Some(tolerance);
        c.labels.clear();
        let one_each = points.windows(2).all(|w| w[0][0] != w[1][0]);
        c.set(points, None, !first);
        if one_each {
            c.series = vec![(0..refits.len()).collect()];
        }
        c.marked = vec![latest];
        self.explorer.forget_points();
    }

    /// Follows the running job: live drawing, and its end.
    pub fn tick_job(&mut self, ctx: &eframe::egui::Context) {
        if let Some(prepared) = self.preparing.take() {
            self.start_fit(*prepared);
            ctx.request_repaint();
            return;
        }
        let mode = self.live_mode;
        // The airfoil being fitted, on the chord its data are shown on.
        let chord = self.chord_while_fitting(self.plotted());
        let Some(running) = self.running.as_mut() else { return };
        let job = running.job();
        let tolerance = job.options.tolerance;
        let metric = job.options.tolerance_metric;
        let preview = job.tick(ctx, mode);
        let history = {
            let _s = crate::perf::span("tick_job.history");
            job.live.history()
        };
        if let Some(p) = preview {
            let _s = crate::perf::span("tick_job.preview");
            self.show_preview(placed_curves(preview_curves(&p), chord.as_ref()), history);
        }
        // A tolerance search draws its refits in the runs plot as they
        // finish, the latest marked, with the tolerance line; at its end the
        // plot goes back to the project's runs.
        if let (Some(Running::Fit(job)), Some(tolerance)) = (self.running.as_mut(), tolerance) {
            let refits = job.live.refits();
            if refits.len() != job.shown_refits {
                let first = std::mem::replace(&mut job.shown_refits, refits.len()) == 0;
                self.show_live_refits(&refits, tolerance, &metric_name(metric), first);
            }
        }
        if !self.running.as_mut().unwrap().job().finished() {
            return;
        }
        let _s = crate::perf::span("finish_step");
        match self.running.take().unwrap() {
            Running::Fit(mut job) => self.finish_fit(&mut job),
            Running::Sweep(mut job, sweep) => self.finish_sweep_step(&mut job, sweep),
            Running::Airfoils(mut job, all) => self.finish_airfoil_step(&mut job, all),
        }
    }

    /// Stores a tolerance search of an airfoil of the project: its settings
    /// as they were set, the cut it was fitted on, its outcome, and its
    /// fits, each a run of its own count (as that run made alone) with the
    /// loss history of its own fit; where the project keeps it ([`Kept`]:
    /// the fit it ended on; none without a project or a search). That
    /// airfoil's search of the same cut and settings ([`Search::same_fit`])
    /// is replaced, its number kept, and of its fits the number and the
    /// alignment by the new fit of the same degree and control points, as a
    /// run fitted again keeps its own: a mix of one still names it. A
    /// cancelled search does not replace a finished one. An error, the
    /// project unchanged, when the project has no number left to give. What
    /// the sheet shows is the caller's ([`App::show`]).
    fn add_search(
        &mut self,
        airfoil: AirfoilKey,
        job: &FitJob,
        outcome: &Outcome,
        history: &[IterationRecord],
        replot: bool,
    ) -> spline_airfoil_designer::Result<Option<Kept>> {
        let _s = crate::perf::span("add_search");
        let (Some(found), Some(file)) = (outcome.raw.search.clone(), self.projects.file.as_mut()) else { return Ok(None) };
        let mut search = Search {
            number: 0,
            airfoil,
            timestamp: spline_airfoil_designer::project::now_iso(),
            spline_config: job.config.clone(),
            optimization_config: job.options.clone(),
            cut: Some(job.cut.clone()),
            outcome: SearchOutcomeStored {
                control_points: found.count,
                max_deviation: found.max_deviation,
                deviation: Some(found.deviation),
                met: found.met && !outcome.cancelled,
                cancelled: outcome.cancelled,
                fits: found.fits,
                evaluations: found.evaluations,
                seconds: found.seconds,
                message: found.message,
            },
            ended_on: None,
        };
        let existing = file.searches.iter().position(|s| s.same_fit(&search));
        if let Some(i) = existing.filter(|&i| outcome.cancelled && !file.searches[i].outcome.cancelled) {
            let kept = self.projects.search_result(&self.projects.searches()[i]).map(|r| Kept::Finished(r.number));
            return Ok(kept);
        }
        // The fits in the order they ran, each with the seconds at its end.
        let mut fits: Vec<(f64, FitResult, bool)> = outcome
            .raw
            .earlier
            .iter()
            .zip(&outcome.earlier)
            .map(|(raw, fit)| (raw.seconds.unwrap_or(0.0), fit.clone(), false))
            .collect();
        fits.push((outcome.raw.seconds.unwrap_or(outcome.elapsed), outcome.fit.clone(), true));
        fits.sort_by(|a, b| a.0.total_cmp(&b.0));
        // The fit of the search it replaces that each takes the place of,
        // each of those once.
        let mut held: Vec<Arc<Run>> = existing.map_or_else(Vec::new, |i| file.runs.iter().filter(|r| r.search == Some(file.searches[i].number)).cloned().collect());
        let earlier: Vec<Option<Arc<Run>>> = fits
            .iter()
            .map(|(_, fit, _)| {
                let at = held.iter().position(|r| r.result.degree == fit.degree && r.result.section_counts() == fit.section_counts())?;
                Some(held.remove(at))
            })
            .collect();
        // The numbers first: a project without enough of them to give stays
        // as it was.
        let counters = (file.next_run, file.next_search);
        let numbers = earlier.iter().map(|r| r.as_ref().map_or_else(|| file.take_run_number(), |r| Ok(r.number))).collect::<spline_airfoil_designer::Result<Vec<u32>>>().and_then(|numbers| {
            let number = match existing {
                Some(i) => file.searches[i].number,
                None => file.take_search_number()?,
            };
            Ok((numbers, number))
        });
        let (numbers, number) = match numbers {
            Ok(numbers) => numbers,
            Err(e) => {
                (file.next_run, file.next_search) = counters;
                return Err(e);
            }
        };
        search.number = number;
        // The fits of the search it replaces go, and so do those deleted:
        // restored, they would be fits of a search that is no more.
        let mut stood_for: Option<Arc<Run>> = None;
        if let Some(i) = existing {
            let replaced: Vec<Arc<Run>>;
            (replaced, file.runs) = std::mem::take(&mut file.runs).into_iter().partition(|r| r.search == Some(number));
            let ended_on = file.searches[i].ended_on;
            stood_for = replaced.iter().find(|r| Some(r.number) == ended_on).or(replaced.last()).cloned();
            for deleted in &mut self.projects.deleted {
                deleted.forget_fits_of(number);
            }
            self.projects.deleted.retain(|d| !d.is_empty());
        }
        let last = numbers.last().copied();
        let mut since = 0.0;
        // One record per evaluation, the fits' in the order they ran.
        let mut records = history.iter().copied();
        for (((seconds, mut fit, ended_on), run), earlier) in fits.into_iter().zip(numbers).zip(earlier) {
            // Counted and timed from its own start, as the run alone.
            let own: Vec<IterationRecord> = records
                .by_ref()
                .take(fit.num_evaluations)
                .enumerate()
                .map(|(i, r)| IterationRecord { iteration: i + 1, elapsed_seconds: (r.elapsed_seconds - since).max(0.0), ..r })
                .collect();
            // As the run of its own count would have taken.
            fit.elapsed_seconds = seconds - since;
            since = seconds;
            if ended_on {
                search.ended_on = Some(run);
            }
            // Its count and degree (a Bezier search's fits each have their
            // own); the search's date and cut.
            let (spline_config, options) = search.derived_fit_settings(&fit);
            let fit = Run {
                number: run,
                airfoil,
                search: Some(number),
                timestamp: search.timestamp.clone(),
                spline_config,
                origin: Origin::Fit { options, history: own },
                cut: search.cut.clone(),
                result: fit,
                transform: None,
            };
            // Aligned as the fit whose place it takes, else as the fit the
            // replaced search's row stood for.
            let fit = file.aligned_as(earlier.as_ref().or(stood_for.as_ref()).map(|r| &**r), fit);
            crate::explorer::insert_by(&mut file.runs, Arc::new(fit), |r| r.number);
        }
        // The log, following a job of several fits, follows its last fit.
        if let Some(last) = last {
            self.explorer.follow.added(last);
        }
        let ended_on = search.ended_on;
        match existing {
            Some(i) => file.searches[i] = Arc::new(search),
            None => file.searches.push(Arc::new(search)),
        }
        // The folder of the airfoil on screen opens to list the search
        // (closed, standing for the fit it ended on).
        if self.projects.of_current(airfoil) {
            self.toggle_airfoil(airfoil, true);
        }
        self.projects.runs_changed();
        if replot {
            self.runs_redrawn();
        }
        Ok(ended_on.map(Kept::Stored))
    }

    /// A fit ended: the sheet shows the run it was stored as, or the
    /// finished run the project keeps in its place; a fit the project could
    /// not keep, under no run's name; what was shown before where it made
    /// nothing; a failure.
    fn finish_fit(&mut self, job: &mut FitJob) {
        let log = job.live.log();
        let stopped = job.live.cancelled();
        match job.join() {
            // Cancelled before its first step: nothing to keep, no failure.
            Err(_) if stopped => {
                self.set_status(i18n::tf("fitting-cancelled-before-step", &[("name", job.name.as_str().into())]));
                self.show_before();
                self.runs_redrawn();
            }
            Err(e) => {
                eprintln!("The fit failed: {e}");
                self.fail(i18n::tf("fitting-fit-failed", &[("reason", clause(&e.to_string()).into())]));
                self.show(Show::Failed(e.to_string(), log.history().collect()));
                // The runs plot may show the search's refits.
                self.runs_redrawn();
            }
            Ok(outcome) => {
                let history: Vec<IterationRecord> =
                    log.history().map(|(i, t, e)| IterationRecord { iteration: i, error: e, elapsed_seconds: t }).collect();
                // A fit is of the airfoil on screen, which the project holds.
                let added = match self.projects.current {
                    Some(airfoil) if outcome.raw.search.is_some() => self.add_search(airfoil, job, &outcome, &history, true),
                    Some(airfoil) => {
                        self.add_run(airfoil, &job.config, &job.options, Some(job.cut.clone()), outcome.fit.clone(), history, true)
                    }
                    None => Ok(None),
                };
                if !matches!(added, Ok(Some(Kept::Stored(_)))) {
                    // Not added, so not replotted: the runs plot may show the search's refits.
                    self.runs_redrawn();
                }
                match added.as_ref().ok().copied().flatten() {
                    Some(kept) => self.show_kept(Some(kept.run())),
                    None => {
                        self.show(Show::Fit(&outcome.fit, None, log.history().collect()));
                    }
                }
                let specs = fitted_junctions(&job.config, &job.options, &job.cut.seams);
                let continuity = if specs.is_empty() {
                    "none".to_string()
                } else if specs.iter().all(|s| *s == specs[0]) {
                    specs[0].to_string()
                } else {
                    junctions_text(&specs, "/")
                };
                match log.save(job.options.optimizer.value(), &format!("continuity={continuity}, degree={}", job.config.degree)) {
                    Ok(Some(path)) => println!("Log saved: {}", path.display()),
                    Ok(None) => {}
                    Err(e) => println!("Failed to save optimizer log: {e}"),
                }
                let name = job.name.clone();
                let (text, kind) = fitted_words(&name, &outcome, &job.options);
                match added {
                    Ok(Some(Kept::Stored(_)) | None) => self.say_kind(text, kind),
                    Ok(Some(Kept::Finished(_))) => {
                        let id = if outcome.raw.search.is_some() { "fitting-kept-search" } else { "fitting-kept-run" };
                        self.say_kind(i18n::tf(id, &[("text", text.into())]), kind);
                    }
                    // Fitted, but not kept.
                    Err(e) => self.fail(i18n::tf("fitting-not-kept", &[("text", text.into()), ("reason", clause(&e.0).into())])),
                }
                if !outcome.cancelled {
                    crate::chime::completion();
                }
            }
        }
    }

    // -----------------------------------------------------------------
    // Sweeps

    fn start_sweep(&mut self, base: SplineConfig, opt: OptimizationConfig) {
        let axes = sweep_axes(&self.settings);
        let names: Vec<Axis> = axes.iter().map(|(a, _)| *a).collect();
        let x_axis = sweep_x_axis(&axes).unwrap();
        let (combos, left_out) = crate::settings::sweep_fits(&base, &opt, &axes);
        self.show_job_starting();
        let names_text: Vec<&str> = names.iter().map(|a| a.in_sentence()).collect();
        let name = self.airfoil().map(|a| a.outline.display_name()).unwrap_or_default();
        let args = [("count", count(combos.len())), ("name", name.into()), ("axes", i18n::and_all(&names_text).into())];
        self.set_status(i18n::tf("fitting-sweep-start", &args));
        let first_message = self.messages.next_number();
        let sweep = Sweep {
            combos,
            index: 0,
            x_axis,
            base,
            opt,
            results: vec![],
            left_out,
            shortfalls: Shortfalls::default(),
            failed: vec![],
            cancelled: false,
            cancelled_run: None,
            started: Instant::now(),
            first_message,
        };
        // The chart shows the sweep's plan whole; the log and the chart
        // follow the runs it adds.
        self.draw_sweep_chart(sweep.chart());
        self.explorer.follow.start();
        self.next_sweep_step(Box::new(sweep));
    }

    /// Starts the sweep's next fit, or ends the sweep where none is left or
    /// it was cancelled. A step whose airfoil cannot be cut as its settings
    /// cut it fails, said in the message log; the chart is drawn once for
    /// all the steps passed over so.
    fn next_sweep_step(&mut self, mut sweep: Box<Sweep>) {
        // Of the points the project holds, however they are shown.
        let outline = self.stored_outline().cloned().or_else(|| self.airfoil().map(|a| a.outline.clone()));
        let failed = sweep.failed.len();
        let mut next = None;
        while let (false, Some(outline), Some(combo)) = (sweep.cancelled, &outline, sweep.combos.get(sweep.index)) {
            let (config, opt) = combination_configs(&sweep.base, &sweep.opt, combo);
            match outline.cut(config.split()) {
                Ok(airfoil) => {
                    next = Some((config, opt, airfoil));
                    break;
                }
                Err(e) => {
                    self.log_error(cut_error_words(outline, config.split(), combo, &e.0));
                    sweep.failed.push(combo.clone());
                    sweep.index += 1;
                }
            }
        }
        if sweep.failed.len() > failed {
            self.draw_sweep_chart(sweep.chart());
        }
        let Some((config, opt, airfoil)) = next else { return self.finish_sweep(*sweep) };
        let live = Live::new(airfoil.outline.display_name(), self.live_mode);
        let job = FitJob::start(config, opt, airfoil, live);
        self.running = Some(Running::Sweep(job, sweep));
    }

    fn finish_sweep_step(&mut self, job: &mut FitJob, mut sweep: Box<Sweep>) {
        let log = job.live.log();
        let combo = sweep.combos[sweep.index].clone();
        sweep.index += 1;
        // Cancel ends the sweep with the fit that runs, whenever in that
        // fit it came: also when the fit had just ended, or had not made
        // its first step (the fit itself then does not say it was cancelled).
        let stopped = job.live.cancelled();
        match job.join() {
            Err(_) if stopped => {}
            Err(e) => {
                eprintln!("Sweep fit failed: {e}");
                self.log_error(step_failed(&sweep_words(&combo), &e.to_string()));
                sweep.failed.push(combo);
                self.draw_sweep_chart(sweep.chart());
            }
            Ok(outcome) => {
                let history: Vec<IterationRecord> =
                    log.history().map(|(i, t, e)| IterationRecord { iteration: i, error: e, elapsed_seconds: t }).collect();
                let added = match self.projects.current {
                    Some(airfoil) if outcome.raw.search.is_some() => self.add_search(airfoil, job, &outcome, &history, false),
                    Some(airfoil) => {
                        self.add_run(airfoil, &job.config, &job.options, Some(job.cut.clone()), outcome.fit.clone(), history, false)
                    }
                    None => Ok(None),
                };
                match added {
                    Err(e) => {
                        // Fitted, but not kept.
                        self.log_error(step_failed(&sweep_words(&combo), &e.0));
                        sweep.failed.push(combo);
                        self.draw_sweep_chart(sweep.chart());
                    }
                    Ok(kept) if outcome.cancelled => {
                        sweep.cancelled = true;
                        sweep.cancelled_run = kept.map(Kept::run);
                    }
                    Ok(kept) => {
                        let run = kept.map(Kept::run);
                        sweep.shortfalls.add(&outcome, &job.options);
                        sweep.results.push((combo, outcome.fit.clone(), run));
                        // On its own cut, and on the data as the sweep shows
                        // them: each run's own alignment waits for its end.
                        if let Some(Ok(cut)) = self.stored_outline().map(|o| o.with_cut(&job.cut, job.config.split())) {
                            self.show_to_fit(cut);
                        }
                        self.show(Show::Fit(&outcome.fit, run, log.history().collect()));
                        self.draw_sweep_chart(sweep.chart());
                    }
                }
            }
        }
        sweep.cancelled |= stopped;
        self.next_sweep_step(sweep);
    }

    /// The sweep the runs chart follows: the one running, else the one
    /// switched on in the settings (its plan, before Fit). None while
    /// another fit runs, or with no sweep or nothing to fit.
    pub(crate) fn sweep_chart(&self) -> Option<SweepChart> {
        if let Some(Running::Sweep(_, sweep)) = &self.running {
            return Some(sweep.chart());
        }
        if self.fitting() {
            return None;
        }
        // A sweep that ended still on (cancelled, or none of its fits
        // succeeded) keeps what it made until its settings change.
        let settings = self.sweep_settings()?;
        if let Some((_, chart)) = self.kept_sweep.as_ref().filter(|(k, _)| *k == settings) {
            return Some(chart.clone());
        }
        let (base, opt) = (self.settings.spline_config().ok()?, self.settings.optimization_config().ok()?);
        let axes = sweep_axes(&self.settings);
        let x_axis = sweep_x_axis(&axes)?;
        let (planned, left_out) = crate::settings::sweep_fits(&base, &opt, &axes);
        Some(SweepChart { base, opt, x_axis, planned, left_out, made: vec![], failed: vec![] })
    }

    /// What the sweep chart is drawn from, to redraw it when it changes:
    /// None when the chart shows the runs' columns.
    pub(crate) fn sweep_chart_key(&self) -> Option<String> {
        if let Some(Running::Sweep(..)) = &self.running {
            return Some("running".into());
        }
        if self.fitting() {
            return None;
        }
        Some(format!("{} {}", self.sweep_settings()?, self.projects.stamp))
    }

    /// The sweep switched on in the settings, for the airfoil on screen:
    /// None with no sweep, one of too many combinations or nothing to fit.
    fn sweep_settings(&self) -> Option<String> {
        let s = &self.settings;
        if !s.sweeping() || self.airfoil().is_none() || s.sweep_too_many().is_some() {
            return None;
        }
        let (c, o) = (s.spline_config().ok(), s.optimization_config().ok());
        let ranges = [&s.degree, &s.control_points, &s.sections].map(|sweep| (sweep.active, sweep.range()));
        let smoothing = s.smoothing.active.then_some((s.smoothing.value, s.smoothing.end, s.smoothing.step));
        Some(format!("{ranges:?} {smoothing:?} {c:?} {o:?} {:?}", self.projects.current))
    }

    /// The sweep in the runs chart, on its own axes: RMS deviation (on a
    /// log axis) against the swept setting with the most values. Every
    /// project run of the sweep's settings is a point, so earlier sweeps
    /// over other ranges show beside it; along the bottom its plan, the
    /// best of its fits so far ringed in ink.
    pub(crate) fn draw_sweep_chart(&mut self, chart: SweepChart) {
        let _s = crate::perf::span("draw_sweep_chart");
        let swept: Vec<Axis> = chart.planned.iter().chain(&chart.left_out).next().map(|c| c.iter().map(|(a, _)| *a).collect()).unwrap_or_default();
        let runs = self.sweep_series(&chart.base, &chart.opt, &swept, chart.x_axis);
        let points: Vec<[f64; 2]> = runs.iter().map(|r| r.at).collect();
        // A line for each value of the settings swept beside the one along
        // x, none through a cancelled run or search.
        let mut series: Vec<Vec<usize>> = Vec::new();
        let mut line_of: HashMap<Vec<u64>, usize> = HashMap::new();
        for i in (0..runs.len()).filter(|&i| !runs[i].cancelled) {
            let others = value_key(runs[i].combo.iter().filter(|(a, _)| *a != chart.x_axis));
            let line = *line_of.entry(others).or_insert_with(|| {
                series.push(Vec::new());
                series.len() - 1
            });
            series[line].push(i);
        }
        // The sweep's own runs, in its order, as far as the project holds
        // them; the best is the first of the lowest.
        let finished: HashMap<Vec<u64>, &SweepPoint> = runs.iter().filter(|r| !r.cancelled).map(|r| (value_key(&r.combo), r)).collect();
        let made: Vec<&SweepPoint> = chart.made.iter().filter_map(|c| finished.get(&value_key(c)).copied()).collect();
        let best = made.iter().map(|r| r.at).reduce(|best, at| if best[1] <= at[1] { best } else { at });
        let x_of = |combo: &[(Axis, AxisValue)]| combo.iter().find(|(a, _)| *a == chart.x_axis).map_or(0.0, |(_, v)| v.as_f64());
        let done: HashSet<Vec<u64>> = chart.failed.iter().chain(made.iter().map(|r| &r.combo)).map(|c| value_key(c)).collect();
        // Every combination by its value along x: whether it is fitted, else
        // left out.
        let mut along: Vec<(f64, bool, &Combination)> =
            chart.planned.iter().map(|c| (x_of(c), true, c)).chain(chart.left_out.iter().map(|c| (x_of(c), false, c))).collect();
        along.sort_by(|a, b| a.0.total_cmp(&b.0));
        // A value along x is done when every fit there is, and left out
        // where it has none; and what each says: its fits to come or made,
        // or why it is left out.
        let (mut planned, mut left_out, mut said) = (Vec::new(), Vec::new(), Vec::new());
        for at in along.chunk_by(|a, b| a.0 == b.0) {
            let (x, _, combo) = at[0];
            let fits = at.iter().filter(|c| c.1).count();
            let to_come = at.iter().filter(|c| c.1 && !done.contains(&value_key(c.2))).count();
            match fits {
                0 => left_out.push(x),
                _ => planned.push((x, to_come == 0)),
            }
            let Some(value) = combo.iter().find(|(a, _)| *a == chart.x_axis).map(|(_, v)| v.label()) else { continue };
            let (id, number) = match (fits, to_come) {
                (0, _) => ("fitting-plan-left-out", 0),
                (made, 0) => ("fitting-plan-made", made),
                _ => ("fitting-plan-to-come", to_come),
            };
            // Too low a degree is the reason whatever the count is.
            let refused = |c: &Combination| combination_configs(&chart.base, &chart.opt, c).0.validated().is_err();
            let mut degrees = at.iter().filter(|c| !c.1).map(|c| refused(c.2));
            let first = degrees.next();
            let why = if first.is_some_and(|first| degrees.any(|d| d != first)) { "either" } else if first == Some(true) { "degree" } else { "count" };
            let what = if chart.opt.tolerance.is_some() { "searches" } else { "fits" };
            let args = [("setting", chart.x_axis.name().into()), ("value", value.into()), ("count", i18n::count(number)), ("what", what.into()), ("why", why.into())];
            said.push((x, i18n::tf(id, &args)));
        }
        let plan = crate::plots::SweepPlan { planned, left_out, said, best, x_column: chart.x_axis.column() };
        let profile = self.projects.current.filter(|_| self.explorer.profiles).and_then(|key| self.projects.airfoil_arc(key)).cloned();
        let c = &mut self.comparison;
        c.x_label = chart.x_axis.name().into();
        c.y_label = i18n::t("fitting-axis-rms-deviation");
        c.log_x = false;
        c.log_y = points.iter().all(|p| p[1] > 0.0);
        c.ticks = None;
        c.y_ticks = None;
        c.tolerance = None;
        c.set(points, Some(plan), self.explorer.follow.active());
        c.series = series;
        c.cancelled = runs.iter().enumerate().filter(|(_, r)| r.cancelled).map(|(i, _)| i).collect();
        c.airfoils = vec![profile; runs.len()];
        let named = crate::i18n::clause(&c.y_label);
        let cancelled = if chart.opt.tolerance.is_some() { "runlog-chart-point-search-cancelled" } else { "runlog-chart-point-cancelled" };
        // As the log's cell writes it.
        let value = |rms: f64| crate::runs::COLUMNS[crate::runs::RMS_DEVIATION_COLUMN].text(&crate::runs::Cell::Float(rms));
        c.labels = crate::plots::Labels::new(runs.len(), move |i| {
            let r = &runs[i];
            crate::explorer::point_words(if r.cancelled { cancelled } else { "runlog-chart-point" }, r.run, &r.counts, &named, value(r.at[1]))
        });
        c.marked.clear();
        self.explorer.forget_points();
    }

    /// The runs of the airfoil on screen that a step of this sweep would fit
    /// again, each at its value of `axis` and its RMS deviation, sorted by
    /// their points; of runs at the same
    /// swept values the latest counts. A run is a point where the sweep's
    /// settings with the run's own values of the swept settings, as a step
    /// is made of them ([`combination_configs`]: with Bézier the count
    /// follows the degree), are the run's by the rule by which a fit takes
    /// an earlier one's place ([`same_fit_settings`]: as the optimizer reads
    /// them; on the run's own cut, the junction positions only where it has
    /// a junction, the continuity as fitted). Where G0 at corners is another
    /// for the run than for the step, the step's cut must be the run's too:
    /// it is where no junction is on a corner. A tolerance sweep compares
    /// searches (each as its settings and the fit it ended on), so a search
    /// within another tolerance or metric is none of its points. A mix was
    /// not fitted with any settings, so it is no point of a sweep.
    pub(crate) fn sweep_series(&self, base: &SplineConfig, opt: &OptimizationConfig, swept: &[Axis], axis: Axis) -> Vec<SweepPoint> {
        let setting = |run: &Run, options: &OptimizationConfig, a: Axis| match a {
            Axis::ControlPoints => AxisValue::Int(run.spline_config.num_control_points),
            Axis::Degree => AxisValue::Int(run.spline_config.degree),
            Axis::Sections => AxisValue::Int(run.spline_config.num_sections),
            Axis::Smoothing => AxisValue::Float(options.smoothing_weight),
        };
        let mut points: HashMap<Vec<u64>, SweepPoint> = HashMap::new();
        // A tolerance sweep compares searches (each as its settings and the
        // fit it ended on); a fixed-count sweep, runs.
        let searches: Vec<(u32, Run)>;
        let candidates: Vec<(u32, &Run)> = if opt.tolerance.is_some() {
            let p = &self.projects;
            searches = p.searches().iter().filter_map(|s| Some((p.search_result(s)?.number, p.search_as_run(s, false)?))).collect();
            searches.iter().map(|(number, run)| (*number, run)).collect()
        } else {
            self.projects.runs().iter().map(|r| (r.number, &**r)).collect()
        };
        for (number, run) in candidates.into_iter().filter(|(_, r)| self.projects.of_current(r.airfoil)) {
            let Some(options) = run.options() else { continue };
            let combo: Combination = swept.iter().map(|&a| (a, setting(run, options, a))).collect();
            let (step, step_opt) = combination_configs(base, opt, &combo);
            let seams = run.cut.as_ref().map(|cut| cut.seams.as_slice());
            let same_cut = || {
                step.split_at_corners == run.spline_config.split_at_corners
                    || self.stored_outline().and_then(|o| o.cut(step.split()).ok()).is_some_and(|a| Some(&a.cut) == run.cut.as_ref())
            };
            if !same_fit_settings((&step, &step_opt), (&run.spline_config, options), seams) || !same_cut() {
                continue;
            }
            let at = [setting(run, options, axis).as_f64(), run.result.rms_deviation()];
            let point = SweepPoint { combo, at, run: number, counts: run.result.section_counts(), cancelled: run.result.cancelled };
            points.insert(value_key(&point.combo), point);
        }
        let mut points: Vec<SweepPoint> = points.into_values().collect();
        points.sort_by(|a, b| a.at[0].total_cmp(&b.at[0]).then(a.at[1].total_cmp(&b.at[1])).then(a.run.cmp(&b.run)));
        points
    }

    /// The sweep's end, in its own words: "Fitted 23 runs in 3.80 s, 2
    /// missed the tolerance. Lowest RMS deviation 5.49e-07 at degree 5, 30
    /// control points, now in the fit settings." The fits that failed are in
    /// the message log.
    fn finish_sweep(&mut self, sweep: Sweep) {
        let duration = format_duration(sweep.started.elapsed().as_secs_f64());
        let best = sweep.best().cloned();
        let runs = count(sweep.results.len());
        let mut status = match &best {
            Some((combo, fit, run)) => {
                if !sweep.cancelled {
                    self.apply_best(combo);
                }
                // The run on screen is the best fit's, not the last step's,
                // on the cut it was fitted on, with its own history: what is
                // saved or exported of it takes its settings.
                match run.and_then(|n| self.projects.run(n)).cloned() {
                    Some(run) => self.show_run(&run),
                    None => {
                        self.show(Show::Fit(fit, None, Vec::new()));
                    }
                }
                let args = [
                    ("count", runs),
                    ("duration", duration.into()),
                    ("shortfalls", sweep.shortfalls.words(false).into()),
                    ("rms", number(fit.rms_deviation(), ".2e").into()),
                    ("combo", sweep_words(combo).into()),
                ];
                i18n::tf(if sweep.cancelled { "fitting-sweep-cancelled-best" } else { "fitting-sweep-done-best" }, &args)
            }
            None => {
                // The run a fit cancelled before any finished was stored as
                // (or the finished run kept in its place), else what was
                // shown before.
                self.show_kept(sweep.cancelled_run);
                i18n::t(if sweep.cancelled { "fitting-sweep-cancelled-none" } else { "fitting-sweep-none" })
            }
        };
        if !sweep.left_out.is_empty() {
            status = i18n::followed_by(&status, &i18n::tf("fitting-sweep-left-out", &[("count", count(sweep.left_out.len()))]));
        }
        if !sweep.failed.is_empty() {
            let failed = i18n::tf("fitting-sweep-failed", &[("count", count(sweep.failed.len()))]);
            status = i18n::followed_by(&status, &format!("{failed} {}", self.failures_words(sweep.first_message)));
            self.fail_after_logged(status);
        } else {
            self.say_kind(status, sweep.shortfalls.kind());
            if !sweep.cancelled && best.is_some() {
                crate::chime::completion();
            }
        }
        // Still on (cancelled, or no fit succeeded): the chart keeps what
        // the sweep made while its settings stay.
        self.kept_sweep = self.sweep_settings().map(|k| (k, sweep.chart()));
        self.explorer.follow.end();
    }

    /// Sets the swept settings to the best values; sweeps stop. One undo
    /// step returns to the sweep.
    fn apply_best(&mut self, combo: &[(Axis, AxisValue)]) {
        self.as_one_step(|app| app.set_best(combo));
    }

    fn set_best(&mut self, combo: &[(Axis, AxisValue)]) {
        self.settings.stop_sweeps();
        for axis in [Axis::Sections, Axis::Degree, Axis::ControlPoints, Axis::Smoothing] {
            if let Some((_, v)) = combo.iter().find(|(a, _)| *a == axis) {
                match (axis, v) {
                    (Axis::Sections, AxisValue::Int(i)) => {
                        // As the step was fitted (`combination_configs`):
                        // of another section count, every junction with
                        // Continuity.
                        if self.settings.sections.value.value != *i {
                            self.settings.per_junction.clear();
                        }
                        self.settings.sections.value.set(*i);
                    }
                    (Axis::Degree, AxisValue::Int(i)) => self.settings.degree.value.set(*i),
                    (Axis::ControlPoints, AxisValue::Int(i)) => self.settings.control_points.value.set(*i),
                    (Axis::Smoothing, AxisValue::Float(f)) => self.settings.smoothing.value = *f,
                    _ => {}
                }
            }
        }
    }

    // -----------------------------------------------------------------
    // Fit all airfoils, Fit the selected airfoils (spec 19.18)

    /// The airfoils of the project in the order the log lists their
    /// folders (as the Rows and the Columns views sort them, also while
    /// the Chart shows runs); those the filters hide after them, in the
    /// project's order.
    pub(crate) fn airfoils_in_log_order(&mut self) -> Vec<AirfoilKey> {
        let chart = std::mem::replace(&mut self.explorer.chart, false);
        let mut order: Vec<AirfoilKey> = self.build_rows().rows.iter().filter_map(|(row, _)| row.airfoil()).collect();
        self.explorer.chart = chart;
        let listed: HashSet<AirfoilKey> = order.iter().copied().collect();
        order.extend(self.projects.airfoils().iter().map(|a| a.key).filter(|k| !listed.contains(k)));
        order
    }

    /// The airfoils of the selected rows, each once: a run's and a
    /// search's airfoil, an airfoil's row itself.
    pub(crate) fn selected_airfoils(&self) -> BTreeSet<AirfoilKey> {
        let p = &self.projects;
        p.selected
            .iter()
            .filter_map(|row| match *row {
                Row::Run(n) => p.run(n).map(|r| r.airfoil),
                Row::Search(s) => p.search(s).map(|s| s.airfoil),
                Row::Airfoil(key) => Some(key),
            })
            .collect()
    }

    /// The airfoils that are only a stored mix: each has runs, every one a
    /// mix, and no search. Fit all airfoils leaves them out (spec 19.18):
    /// their outline is points of their mix's curve.
    fn only_mixes(&self) -> HashSet<AirfoilKey> {
        let mut fitted: HashSet<AirfoilKey> = self.projects.searches().iter().map(|s| s.airfoil).collect();
        let mut mixes = HashSet::new();
        for run in self.projects.runs() {
            if run.is_mix() {
                mixes.insert(run.airfoil);
            } else {
                fitted.insert(run.airfoil);
            }
        }
        mixes.retain(|k| !fitted.contains(k));
        mixes
    }

    /// How many airfoils Fit all fits: those of the project that are not
    /// only a mix.
    fn fit_all_count(&self) -> usize {
        self.projects.airfoils().len().saturating_sub(self.only_mixes().len())
    }

    /// Why neither Fit all nor Fit the selected airfoils can start now: in
    /// Mixing, which shows neither the settings they fit with nor the log's
    /// selection, they are Fitting's alone; a fit runs, there is no project,
    /// it holds one airfoil (Fit spline fits that), or the sweep has too
    /// many combinations.
    fn fit_many_why_not(&self) -> Option<&'static str> {
        if self.mode == crate::mixing::Mode::Mixing {
            return Some(i18n::s("menu-fitting-only"));
        }
        if self.fitting() {
            return Some(crate::app::busy());
        }
        match self.projects.airfoils().len() {
            0 => Some(crate::app::no_project()),
            1 => Some(i18n::s("fitting-one-airfoil")),
            _ => self.settings.sweep_too_many(),
        }
    }

    /// Why Fit all cannot start now: as [`Self::fit_many_why_not`], or the
    /// project holds one airfoil or none besides the mixes Fit all leaves
    /// out.
    pub(crate) fn fit_all_why_not(&self) -> Option<&'static str> {
        self.fit_many_why_not().or_else(|| match self.fit_all_count() {
            0 => Some(i18n::s("fitting-only-mixes")),
            1 => Some(i18n::s("fitting-one-besides-mixes")),
            _ => None,
        })
    }

    /// Why Fit the selected airfoils cannot start now: as
    /// [`Self::fit_many_why_not`], or nothing is selected. A mix's airfoil
    /// selected is fitted, as Fit spline fits it.
    pub(crate) fn fit_selected_why_not(&self) -> Option<&'static str> {
        self.fit_many_why_not().or_else(|| self.projects.selected.is_empty().then(|| i18n::s("fitting-select-first")))
    }

    /// Fit all's menu item: "Fit all 3 airfoils" (the access key marked),
    /// counting the airfoils it fits.
    pub(crate) fn fit_all_label(&self) -> String {
        match self.fit_all_count() {
            n @ 2.. => i18n::tf("fitting-fit-all-count", &[("count", count(n))]),
            _ => i18n::t("fitting-fit-all"),
        }
    }

    /// Fit the selected airfoils' menu item: "Fit the 2 selected airfoils".
    pub(crate) fn fit_selected_label(&self) -> String {
        match self.selected_airfoils().len() {
            0 => i18n::t("fitting-fit-selected"),
            1 => i18n::t("fitting-fit-selected-one"),
            k => i18n::tf("fitting-fit-selected-count", &[("count", count(k))]),
        }
    }

    /// Fit all (`selected` false; it leaves out the airfoils that are only a
    /// mix) or Fit the selected airfoils: one job over the airfoils in the
    /// log's order, each fitted with the sidebar's
    /// settings as Fit spline would fit it on screen (cut by the Sections
    /// value, its automatic tolerance from its own points where Auto is
    /// checked), each result added as Fit spline adds it; with a sweep on,
    /// each airfoil gets the whole sweep. The airfoil being fitted shows in
    /// the plots with the live preview; the log follows the runs.
    pub fn fit_airfoils(&mut self, selected: bool) {
        let why_not = if selected { self.fit_selected_why_not() } else { self.fit_all_why_not() };
        if let Some(why) = why_not {
            return self.set_status(why);
        }
        let (base, opt) = match (self.settings.spline_config(), self.settings.optimization_config()) {
            (Ok(c), Ok(o)) => (c, o),
            (Err(e), _) | (_, Err(e)) => return self.fail(settings_error_words(&self.settings, &e.0)),
        };
        let mut keys = self.airfoils_in_log_order();
        if selected {
            let chosen = self.selected_airfoils();
            keys.retain(|k| chosen.contains(k));
        } else {
            let mixes = self.only_mixes();
            keys.retain(|k| !mixes.contains(k));
        }
        let (combos, left_out) = if self.settings.sweeping() {
            let (combos, left_out) = crate::settings::sweep_fits(&base, &opt, &sweep_axes(&self.settings));
            if combos.is_empty() {
                return self.fail(i18n::s("fitting-sweep-too-few"));
            }
            (combos, left_out.len())
        } else {
            (vec![Vec::new()], 0)
        };
        let all = Airfoils {
            keys,
            index: 0,
            step: 0,
            combos,
            left_out,
            base,
            opt,
            auto: self.settings.auto_tolerance,
            current: None,
            failed_here: false,
            steps_done: 0,
            kept: 0,
            fitted: 0,
            failed: 0,
            shortfalls: Shortfalls::default(),
            cancelled: false,
            best_shown: None,
            cancelled_shown: None,
            last: None,
            started: Instant::now(),
            first_message: self.messages.next_number(),
        };
        // The log follows the runs it adds, and so does the chart.
        self.explorer.follow.start();
        self.comparison.view.autoscale();
        self.next_airfoil_step(Box::new(all));
    }

    /// Starts the next fit of the job: the next step of the airfoil being
    /// fitted, else the first of the next airfoil; its end where none is
    /// left or it was cancelled. A step whose airfoil cannot be cut as its
    /// settings cut it fails, said in the message log.
    fn next_airfoil_step(&mut self, mut all: Box<Airfoils>) {
        loop {
            if all.cancelled || all.index >= all.keys.len() {
                return self.finish_airfoils(*all);
            }
            if all.current.is_none() {
                let key = all.keys[all.index];
                let Some(outline) = self.projects.file.as_ref().and_then(|f| f.airfoil(key)).map(|a| a.outline.clone()) else {
                    // Not in the project any more: nothing to fit.
                    all.steps_done += all.combos.len();
                    all.index += 1;
                    continue;
                };
                let args = [
                    ("place", i18n::count(all.index + 1)),
                    ("total", i18n::count(all.keys.len())),
                    ("name", outline.display_name().into()),
                ];
                self.show_progress(i18n::tf("fitting-airfoil-progress", &args));
                let mut opt = all.opt.clone();
                if all.auto {
                    // The settings column shows it, with a fixed count too.
                    self.quiet = true;
                    self.set_auto_tolerance(crate::actions::auto_tolerance_of(&outline.coordinates, outline.precision));
                    self.accept_settings_quietly();
                    opt.tolerance = opt.tolerance.map(|_| self.settings.tolerance);
                }
                // Shown as it is aligned, fitted as the project holds it.
                match self.chord_while_fitting(Some(key)) {
                    Some(chord) => self.main_plot.set_data(&outline.coordinates.iter().map(|p| chord.place(*p)).collect::<Vec<_>>()),
                    None => self.main_plot.set_data(&outline.coordinates),
                }
                self.show_job_starting();
                (all.current, all.step, all.failed_here) = (Some((outline, opt)), 0, false);
            }
            if all.step >= all.combos.len() {
                if all.failed_here {
                    all.failed += 1;
                } else {
                    all.fitted += 1;
                }
                all.current = None;
                all.index += 1;
                continue;
            }
            let (outline, opt) = all.current.as_ref().expect("an airfoil being fitted");
            let combo = &all.combos[all.step];
            let (config, opt) = combination_configs(&all.base, opt, combo);
            match outline.cut(config.split()) {
                Ok(airfoil) => {
                    let live = Live::new(airfoil.outline.display_name(), self.live_mode);
                    let job = FitJob::start(config, opt, airfoil, live);
                    self.running = Some(Running::Airfoils(job, all));
                    return;
                }
                Err(e) => {
                    self.log_error(cut_error_words(outline, config.split(), combo, &e.0));
                    all.failed_here = true;
                    all.step += 1;
                    all.steps_done += 1;
                }
            }
        }
    }

    /// A fit of the job ended: its run (or search) is added to its airfoil
    /// as Fit spline adds one, and the next starts. A cancelled fit is kept
    /// as Fit spline keeps one, and ends the job.
    fn finish_airfoil_step(&mut self, job: &mut FitJob, mut all: Box<Airfoils>) {
        let log = job.live.log();
        let key = all.keys[all.index];
        let name = all.name().to_string();
        let combo = all.combos[all.step].clone();
        all.step += 1;
        all.steps_done += 1;
        let what = if all.sweeping() { i18n::tf("fitting-airfoil-step", &[("name", name.into()), ("combo", sweep_words(&combo).into())]) } else { name };
        // Cancel ends the job with the fit that runs, whenever in that fit
        // it came.
        let stopped = job.live.cancelled();
        match job.join() {
            Err(_) if stopped => {}
            Err(e) => {
                eprintln!("The fit of {what} failed: {e}");
                all.failed_here = true;
                self.log_error(step_failed(&what, &e.to_string()));
            }
            Ok(outcome) => {
                let history: Vec<IterationRecord> =
                    log.history().map(|(i, t, e)| IterationRecord { iteration: i, error: e, elapsed_seconds: t }).collect();
                let added = if outcome.raw.search.is_some() {
                    self.add_search(key, job, &outcome, &history, false)
                } else {
                    self.add_run(key, &job.config, &job.options, Some(job.cut.clone()), outcome.fit.clone(), history, false)
                };
                match added {
                    // Fitted, but not kept.
                    Err(e) => {
                        all.failed_here = true;
                        self.log_error(step_failed(&what, &e.0));
                    }
                    Ok(kept) if outcome.cancelled => {
                        if self.projects.of_current(key) {
                            all.cancelled_shown = kept.map(Kept::run);
                        }
                    }
                    Ok(kept) => {
                        all.kept += 1;
                        all.last = Some(key);
                        all.shortfalls.add(&outcome, &job.options);
                        let chord = self.chord_while_fitting(Some(key));
                        self.show_finished_step(placed_curves(outcome.fit.curves(), chord.as_ref()), log.history().collect());
                        // The airfoil on screen shows its best fit at the end.
                        let rms = outcome.fit.rms_deviation();
                        let run = kept.map(Kept::run).filter(|_| self.projects.of_current(key));
                        if let Some(run) = run.filter(|_| all.best_shown.is_none_or(|(best, _)| rms < best)) {
                            all.best_shown = Some((rms, run));
                        }
                    }
                }
                all.cancelled |= outcome.cancelled;
                // The chart, where the log shows it, takes in each run as it
                // comes (its range following unless the user moved it); else
                // the runs are plotted once, at the end.
                if self.explorer.chart {
                    self.runs_redrawn();
                }
            }
        }
        all.cancelled |= stopped;
        self.next_airfoil_step(all);
    }

    /// The job's end, in its own words: "Fitted 3 airfoils in 1.20 s",
    /// "Fitted 2 airfoils in 1.20 s, 1 missed the tolerance (1 failed). The
    /// message log lists them.", "Cancelled after 0.80 s: 1 of 3 airfoils
    /// fitted"; then what the sweep left out. The airfoil that was on screen
    /// shows again, with its new run (with a sweep, its best).
    fn finish_airfoils(&mut self, mut all: Airfoils) {
        // Cancelled in an airfoil a step of which had failed: it failed too.
        all.failed += usize::from(all.current.is_some() && all.failed_here);
        let duration = format_duration(all.started.elapsed().as_secs_f64());
        let failed = if all.failed > 0 { format!(" {}", i18n::tf("fitting-airfoils-failed", &[("count", count(all.failed))])) } else { String::new() };
        let args = [
            ("done", count(all.fitted)),
            ("count", count(if all.cancelled { all.keys.len() } else { all.fitted })),
            ("duration", duration.into()),
            ("shortfalls", all.shortfalls.words(all.sweeping()).into()),
            ("failed", failed.into()),
        ];
        let mut said = vec![i18n::tf(if all.cancelled { "fitting-airfoils-cancelled" } else { "fitting-airfoils-done" }, &args)];
        if all.failed > 0 {
            said.push(self.failures_words(all.first_message));
        }
        if all.left_out > 0 {
            said.push(i18n::tf("fitting-sweep-left-out", &[("count", count(all.left_out))]));
        }
        let first = said.remove(0);
        let status = if said.is_empty() { first } else { i18n::followed_by(&first, &said.join(" ")) };
        if all.failed > 0 {
            self.fail_after_logged(status);
        } else {
            self.say_kind(status, all.shortfalls.kind());
            if !all.cancelled {
                crate::chime::completion();
            }
        }
        // The runs it added show in the runs plot.
        self.runs_redrawn();
        match self.airfoil() {
            // Its best new run, else the run a cancel left of it, else what
            // was shown before.
            Some(_) => self.show_kept(all.best_shown.map(|(_, run)| run).or(all.cancelled_shown)),
            // None was: the last one fitted shows.
            None => match all.last.and_then(|key| self.projects.last_run_of(key).cloned()) {
                Some(run) => self.show_run(&run),
                None => self.clear_airfoil(),
            },
        }
        // Auto's tolerance is that of the airfoil on screen again.
        if all.auto {
            self.quiet = true;
            self.update_auto_tolerance();
            self.accept_settings_quietly();
        }
        self.explorer.follow.end();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The library's words of a rule the settings column keeps reach the
    /// user as the column says them.
    #[test]
    fn settings_errors_are_said_in_the_columns_words() {
        assert_eq!(settings_words("G3 continuity requires degree >= 3, got 2"), "G3 needs degree 3 or more. Raise the degree, or choose G2 or lower.");
        assert_eq!(settings_words("C2 continuity requires degree >= 2"), "C2 needs degree 2 or more. Raise the degree, or choose C1 or lower.");
        assert_eq!(settings_words("num_sections must be >= 1, got 0"), "Sections must be 1 or more");
        assert_eq!(settings_words("tolerance must be positive, got 0"), "The tolerance must be above 0. Type a value such as 1e-5, or check Auto.");
        assert_eq!(settings_words("min_knot_gap must be between 0 and 0.5, got 0.7"), "Knot spacing must be between 0 and 0.5 of a section");
        assert_eq!(settings_words("A Bezier curve of degree 5 has 6 control points, got 8"), "A Bézier section of degree 5 has 6 control points, not 8");
        assert_eq!(settings_words("Something else"), "These settings cannot be fitted: something else");
        assert_eq!(cut_error_words(&wedge(), 10.into(), &[], ""), "naca2412 has 9 points, too few for 10 sections. Lower Sections to 8 or fewer.");
        assert_eq!(
            cut_error_words(&Outline { coordinates: Vec::new(), ..wedge() }, 1.into(), &[], "No points"),
            "Cannot cut naca2412 into its sections: no points",
            "fewer sections would not help"
        );
    }

    /// Nine points, four on each side of the nose.
    fn wedge() -> Outline {
        let coordinates = (-4..=4).map(|i: i32| spline_airfoil_designer::Vec2::new(0.25 * f64::from(i.abs()), -0.02 * f64::from(i))).collect();
        Outline { coordinates, filename: "naca2412".into(), name: "naca2412".into(), precision: 6 }
    }

    /// German says them in its own sentences, reads the library's words in
    /// English, and keeps the capitals of nouns after a colon.
    #[test]
    fn settings_errors_are_said_in_german() {
        let _de = i18n::ThreadLocale::new(i18n::Locale::De);
        assert_eq!(
            settings_words("G3 continuity requires degree >= 3, got 2"),
            "G3 erfordert mindestens Grad 3. Den Grad erhöhen oder G2 oder niedriger wählen."
        );
        assert_eq!(settings_words_in("Something else", "Etwas anderes"), "Mit diesen Einstellungen ist keine Anpassung möglich: Etwas anderes");
        assert_eq!(
            cut_error_words(&wedge(), 10.into(), &[], ""),
            "naca2412 hat 9 Punkte, zu wenige für 10 Abschnitte. „Abschnitte“ auf höchstens 8 verringern."
        );
        let combo = [(Axis::Degree, AxisValue::Int(5)), (Axis::Sections, AxisValue::Int(1)), (Axis::ControlPoints, AxisValue::Int(12))];
        assert_eq!(sweep_words(&combo), "Grad 5, 1 Abschnitt, 12 Kontrollpunkte");
        assert_eq!(step_failed("Grad 5", "Zu wenige Punkte"), "Grad 5: Zu wenige Punkte");
        assert_eq!(metric_name(ToleranceMetric::MaxDeviation), "Maximale Abweichung");
    }

    /// How a fit ended reads as one sentence in either language, whatever
    /// it measured and however it ended.
    #[test]
    fn a_fits_end_reads_whole_in_both_languages() {
        let said = |metric: &str, check: &str| {
            let args = [
                ("name", "e387".into()),
                ("counts", "2 × 11".into()),
                ("metric", metric.to_string().into()),
                ("deviation", "8.24e-06".into()),
                ("check", check.to_string().into()),
                ("tolerance", "2e-06".into()),
                ("duration", "6 ms".into()),
            ];
            i18n::tf("fitting-fitted", &args)
        };
        assert_eq!(said("max", "missed"), "Fitted e387: 2 × 11 control points, max deviation 8.24e-06, missed 2e-06, in 6 ms");
        assert_eq!(said("rms", "within"), "Fitted e387: 2 × 11 control points, RMS deviation 8.24e-06, within 2e-06, in 6 ms");
        assert_eq!(said("none", "none"), "Fitted e387: 2 × 11 control points, in 6 ms");
        assert_eq!(said("max", "unconverged"), "Fitted e387: 2 × 11 control points, max deviation 8.24e-06, not converged, in 6 ms");
        let _de = i18n::ThreadLocale::new(i18n::Locale::De);
        assert_eq!(said("max", "missed"), "e387 angepasst: 2 × 11 Kontrollpunkte, maximale Abweichung 8.24e-06, 2e-06 verfehlt, in 6 ms");
        assert_eq!(said("rms", "within"), "e387 angepasst: 2 × 11 Kontrollpunkte, RMS-Abweichung 8.24e-06, innerhalb von 2e-06, in 6 ms");
        assert_eq!(said("none", "none"), "e387 angepasst: 2 × 11 Kontrollpunkte, in 6 ms");
        assert_eq!(said("none", "unconverged"), "e387 angepasst: 2 × 11 Kontrollpunkte, nicht konvergiert, in 6 ms");
    }

    /// What fits of a job fell short of reads in either language, and its
    /// kind is the worse one's. Review finding 612.
    #[test]
    fn the_shortfalls_of_several_fits_are_counted() {
        let both = Shortfalls { missed: 2, unconverged: 1 };
        assert_eq!(both.words(false), ", 2 missed the tolerance, 1 did not converge");
        assert_eq!(both.words(true), ", 2 runs missed the tolerance, 1 run did not converge");
        assert_eq!((Shortfalls::default().words(true), Shortfalls::default().kind()), (String::new(), Kind::Ordinary));
        assert_eq!(both.kind(), Kind::Problem(Glyph::LampMissed));
        assert_eq!(Shortfalls { missed: 0, ..both }.kind(), Kind::Problem(Glyph::LampNotConverged));
        let _de = i18n::ThreadLocale::new(i18n::Locale::De);
        assert_eq!(both.words(false), ", 2 verfehlten die Toleranz, 1 konvergierte nicht");
        assert_eq!(both.words(true), ", 2 Läufe verfehlten die Toleranz, 1 Lauf konvergierte nicht");
    }

    /// A combination and a failed step in English.
    #[test]
    fn sweep_words_in_english() {
        let combo = [(Axis::Degree, AxisValue::Int(5)), (Axis::Sections, AxisValue::Int(1)), (Axis::Smoothing, AxisValue::Float(1e-7))];
        assert_eq!(sweep_words(&combo), "degree 5, 1 section, smoothing 1e-07");
        assert_eq!(step_failed("degree 5", "Too few points"), "degree 5: too few points");
    }

    /// Every text of these words goes through the catalog: in the
    /// pseudo-locale nothing but data and separators is left outside the
    /// markers.
    #[test]
    fn fitting_words_are_all_in_the_catalog() {
        let _pseudo = i18n::ThreadLocale::pseudo();
        let combo = [(Axis::Degree, AxisValue::Int(5)), (Axis::ControlPoints, AxisValue::Int(12)), (Axis::Smoothing, AxisValue::Float(1e-7))];
        let texts = [
            settings_words("num_sections must be >= 1, got 0"),
            settings_words("tolerance must be positive, got 0"),
            settings_words("min_knot_gap must be between 0 and 0.5, got 0.7"),
            settings_words("G3 continuity requires degree >= 3, got 2"),
            settings_words("A Bezier curve of degree 5 has 6 control points, got 8"),
            settings_words("Something else"),
            cut_error_words(&wedge(), 10.into(), &combo, ""),
            cut_error_words(&Outline { coordinates: Vec::new(), ..wedge() }, 1.into(), &[], "Something else"),
            Shortfalls { missed: 2, unconverged: 1 }.words(true),
            sweep_words(&combo),
            step_failed("e387", "No coordinates"),
            metric_name(ToleranceMetric::RmsDeviation),
        ];
        for text in texts {
            let outside = i18n::outside_markers(&text);
            assert!(!outside.chars().any(char::is_alphabetic), "{text:?} leaves {outside:?}");
        }
    }
}
