//! Variable projection fits through `bspline-varpro`: a fixed number of
//! control points per section, or the fewest within a tolerance.
//!
//! A tolerance search is a series of fixed-count fits, each exactly the fit
//! a single run with that count makes (fresh, from the same start), so any
//! of them can be reproduced as a run of its own. Its tolerance, and every
//! error and deviation it reports, is in chords of the airfoil
//! ([`crate::geometry::ChordFrame`]); the fits run in the units of its
//! points.

use web_time::Instant;

use bspline_varpro::chain::{chain_data, chain_deviations, evaluate_chain};
use bspline_varpro::{ChainOptions, Continuity, FitOptions, FitResult, Observer, Progress};

use super::{ended_search, stopped_search, Chain, Monitor, RawResult, SearchEnd, SearchFit, Update, UpdateKind};
use crate::geometry::{AirfoilData, ChordFrame};
use crate::models::{OptimizationConfig, SplineConfig};
use crate::{bail, Result, Vec2};

const REGULARIZATION: f64 = 1e-12;
/// The most fits of one search. There is no rule that stops a search whose
/// deviation stays level: fresh fits stay level for many counts and then
/// drop (Darkstar tip at 1e-5: about 3e-5 from 19 to 57 control points,
/// within the tolerance at 64; measured at smoothing 1e-7 of the earlier
/// weight, which divided the bending by the trace of its matrix, so a
/// different smoothing of the present kind at every count: about 6.5e-16 of
/// it at 25 control points of 161 points), so any such rule stopped
/// searches that would have met it. Esc cancels one that takes too long.
const MAX_FITS: usize = 200;

/// Forwards library progress to an application monitor, counting
/// evaluations.
struct Relay<'a> {
    monitor: &'a mut dyn Monitor,
    degree: usize,
    evaluations: usize,
    /// Of the chain being fitted, where it has points that are not the
    /// airfoil's: its data, and which of them are the airfoil's.
    added: Option<(Vec<Vec2>, Vec<bool>)>,
    /// The airfoil's chord, which errors are given in.
    frame: ChordFrame,
}

impl Observer for Relay<'_> {
    fn step(&mut self, progress: &Progress) -> bool {
        self.evaluations += 1;
        // The RMS error as the run reports it, of the airfoil's own points,
        // in chords.
        let error = self.frame.per_chord(match &self.added {
            None => progress.rms,
            Some((data, own)) => {
                let curves: Vec<bspline_varpro::BSpline> = progress
                    .control_points
                    .iter()
                    .zip(progress.knots)
                    .map(|(c, k)| bspline_varpro::BSpline { degree: self.degree, knots: k.clone(), control_points: c.clone() })
                    .collect();
                let squared: Vec<f64> = data.iter().zip(progress.parameters).map(|(d, &u)| (evaluate_chain(&curves, u, 0) - d).norm_squared()).collect();
                own_rms(own, &squared)
            }
        });
        self.monitor.update(&Update {
            kind: UpdateKind::Evaluation,
            control_points: progress.control_points,
            knots: progress.knots,
            degree: self.degree,
            error,
            evaluations: self.evaluations,
            fit: None,
        })
    }
}

/// The RMS of the squared distances of the airfoil's own points.
fn own_rms(own: &[bool], squared: &[f64]) -> f64 {
    let mine: Vec<f64> = squared.iter().zip(own).filter(|(_, own)| **own).map(|(v, _)| *v).collect();
    (mine.iter().sum::<f64>() / mine.len() as f64).sqrt()
}

impl Relay<'_> {
    /// Watches fits of `chain`.
    fn of(&mut self, chain: &Chain) {
        self.added = chain.added();
        self.frame = chain.frame;
    }

    /// Reports a finished fit of a search whole, with its deviation in
    /// chords; true asks the search to stop.
    fn refit(&mut self, fit: &SearchFit) -> bool {
        self.monitor.update(&Update {
            kind: UpdateKind::Refit,
            control_points: &fit.raw.section_control_points,
            knots: fit.raw.section_knots.as_deref().unwrap_or_default(),
            degree: fit.raw.degree,
            error: fit.deviation,
            evaluations: self.evaluations,
            fit: Some(fit),
        })
    }
}

fn chain_options(chain: &Chain, options: &OptimizationConfig, smoothing: f64) -> ChainOptions {
    ChainOptions {
        continuity: Continuity::Each(chain.junctions.clone()),
        fix_junctions: !options.optimize_le_position,
        fix_ends: true,
        smoothing,
        regularization: REGULARIZATION,
    }
}

/// A fixed-count fit as a run: judged by its RMS error, of the airfoil's
/// own points, in chords.
fn raw(chain: &Chain, result: FitResult, evaluations: usize) -> RawResult {
    let rms = chain.frame.per_chord(chain.rms(result.rms_error, || {
        let (data, curves) = (chain_data(&chain.sections), result.curves());
        data.iter().zip(&result.parameters).map(|(d, &u)| (evaluate_chain(&curves, u, 0) - d).norm_squared()).collect()
    }));
    RawResult {
        error: rms,
        rms_error: rms,
        iterations: evaluations.max(result.nfev),
        evaluations,
        success: result.success,
        message: result.message,
        section_control_points: result.control_points,
        degree: result.degree,
        section_knots: Some(result.knots),
        seconds: None,
        earlier: vec![],
        search: None,
    }
}

/// The options of a fixed-count fit.
fn fit_options(chain: &Chain, options: &OptimizationConfig) -> FitOptions {
    FitOptions {
        chain: chain_options(chain, options, options.smoothing_weight),
        knot_placement: options.knot_placement,
        min_knot_gap: options.min_knot_gap,
        ..FitOptions::default()
    }
}

pub fn fit(config: &SplineConfig, options: &OptimizationConfig, chain: &Chain, monitor: &mut dyn Monitor) -> Result<RawResult> {
    let mut relay = Relay { monitor, degree: config.degree, evaluations: 0, added: None, frame: chain.frame };
    relay.of(chain);
    let Some(tolerance) = options.tolerance else {
        let fit_options = fit_options(chain, options);
        let counts = chain.counts(config.num_control_points);
        let result = bspline_varpro::fit(&chain.sections, &counts, config.degree, &fit_options, &mut relay)?;
        let evaluations = relay.evaluations;
        return Ok(raw(chain, result, evaluations));
    };
    search(config, options, tolerance, chain, &mut relay)
}

/// A fit of a search: finished, or the one it was stopped in.
struct Fitted {
    fit: SearchFit,
    /// Where the data point farthest from the curve is along the chord
    /// (x/c).
    worst: f64,
    /// How far the curve runs back on itself between two neighbouring
    /// points at most, in chords (0 where it runs forward), and where along
    /// the chord the first of the two is (x/c; [`crate::analysis::run_back`]).
    run_back: f64,
    back_at: f64,
    stopped: bool,
}

impl Fitted {
    /// Whether it meets `tolerance`: its deviation within it, and its curve
    /// running back on itself by no more than it. A smaller run-back is the
    /// report's caution, no reason to refuse the fit.
    fn meets(&self, tolerance: f64) -> bool {
        self.fit.deviation <= tolerance && self.run_back <= tolerance
    }

    /// By how much it misses a tolerance at least: the larger of its
    /// deviation and its run-back.
    fn miss(&self) -> f64 {
        self.fit.deviation.max(self.run_back)
    }
}

/// The fixed-count fit of `count` control points a section, as a fit of a
/// search: with the tolerance's metric of its deviations (in chords), and
/// timed from the search's start.
fn one_fit(chain: &Chain, degree: usize, count: usize, options: &OptimizationConfig, relay: &mut Relay, began: Instant) -> Result<Fitted> {
    relay.degree = degree;
    relay.of(chain);
    let before = relay.evaluations;
    let data = chain.own(&chain_data(&chain.sections));
    let result = bspline_varpro::fit(&chain.sections, &chain.counts(count), degree, &fit_options(chain, options), relay)?;
    let deviations: Vec<f64> = chain_deviations(&data, &result.curves()).into_iter().map(|d| chain.frame.per_chord(d)).collect();
    let worst = (0..deviations.len()).fold(0, |b, i| if deviations[i] > deviations[b] { i } else { b });
    let max_deviation = deviations.get(worst).copied().unwrap_or(0.0);
    let deviation = options.tolerance_metric.of(&deviations);
    let back = crate::analysis::run_back(&data, &result.curves());
    let cut_short = result.stopped;
    let mut raw = raw(chain, result, relay.evaluations - before);
    raw.seconds = Some(began.elapsed().as_secs_f64());
    let fit = SearchFit { raw, count, deviation, max_deviation };
    // A fit cut short is not reported as finished.
    let stopped = cut_short || relay.refit(&fit);
    let worst = data.get(worst).map_or(f64::NAN, |&p| chain.frame.along(p));
    let (run_back, back_at) = back.map_or((0.0, f64::NAN), |(i, distance)| (distance, chain.frame.along(data[i])));
    Ok(Fitted { fit, worst, run_back, back_at, stopped })
}

/// The fewest control points (the same count for every section; a section
/// at a corner takes of it what its points determine) whose fixed-count fit
/// keeps every point within `tolerance` (in chords) and runs back on itself
/// by no more than it between two neighbouring points, at the settings'
/// degree.
fn search(
    config: &SplineConfig,
    options: &OptimizationConfig,
    tolerance: f64,
    chain: &Chain,
    relay: &mut Relay,
) -> Result<RawResult> {
    if !tolerance.is_finite() || tolerance <= 0.0 {
        bail!("{}", crate::i18n::t("core-search-tolerance-positive"));
    }
    // Name the section and the counts, so the user sees what to change.
    if let Some((s, points, n)) = chain.too_short() {
        bail!(
            "{}",
            crate::i18n::tf(
                "core-search-section-too-short",
                &[
                    ("section", crate::formatting::whole((s + 1) as u64)),
                    ("points", crate::formatting::whole(points as u64)),
                    ("count", crate::formatting::whole(n as u64)),
                    ("least", crate::formatting::whole((n + 1) as u64))
                ]
            )
        );
    }
    let (low, limit) = (chain.fewest(), chain.most());
    let began = Instant::now();
    search_counts(low, limit, config.num_control_points, tolerance, relay, began, |count, relay| {
        one_fit(chain, config.degree, count, options, relay, began)
    })
}

/// The tolerance search for Bezier sections: the fewest control points, and
/// with them the lowest degree, whose Bezier fit keeps every point within
/// the tolerance. A fit of `count` control points a section has the degree
/// `count - 1`, and its own chain: what the end conditions need and what a
/// section's points determine are of the degree. The counts it can try are
/// those from the fewest on for which every section takes exactly the
/// count.
pub fn bezier_search(config: &SplineConfig, options: &OptimizationConfig, airfoil: &AirfoilData, monitor: &mut dyn Monitor) -> Result<RawResult> {
    let tolerance = options.tolerance.unwrap_or(0.0);
    if !tolerance.is_finite() || tolerance <= 0.0 {
        bail!("{}", crate::i18n::t("core-search-tolerance-positive"));
    }
    let at = |count: usize| -> Option<Chain> {
        let bezier = SplineConfig { degree: count.checked_sub(1)?, num_control_points: count, ..config.clone() }.validated().ok()?;
        let chain = Chain::new(&bezier, options, airfoil).ok()?;
        let fits = chain.too_short().is_none() && chain.fewest() <= count && count <= chain.most() && chain.counts(count).iter().all(|&n| n == count);
        fits.then_some(chain)
    };
    // Of the sections as the chain fits them: with an inserted junction's
    // point, which they end on.
    let most = airfoil.joined_sections().iter().map(Vec::len).max().unwrap_or(0);
    let Some(low) = (2..=most).find(|&count| at(count).is_some()) else {
        bail!("{}", crate::i18n::t("core-search-bezier-too-few"));
    };
    let limit = (low..=most).take_while(|&count| at(count).is_some()).last().unwrap_or(low);
    let mut relay = Relay { monitor, degree: config.degree, evaluations: 0, added: None, frame: airfoil.chord_frame() };
    let began = Instant::now();
    search_counts(low, limit, config.num_control_points, tolerance, &mut relay, began, |count, relay| {
        let chain = at(count).expect("a count between the fewest and the most");
        one_fit(&chain, count - 1, count, options, relay, began)
    })
}

/// The search over the counts `low..=limit`. From a start count whose fit
/// keeps within the tolerance, one fewer at a time while the fits do, and
/// it ends on the fewest whose fit meets the tolerance ([`Fitted::meets`]):
/// a curve that runs back on itself by more than the tolerance takes fewer
/// control points, not more. From one whose fit misses it, or where no
/// count down to there meets it, one more at a time from the start count
/// until a fit meets it. `one` makes the fit of a count.
fn search_counts(
    low: usize,
    limit: usize,
    start: usize,
    tolerance: f64,
    relay: &mut Relay,
    began: Instant,
    mut one: impl FnMut(usize, &mut Relay) -> Result<Fitted>,
) -> Result<RawResult> {
    let start = start.clamp(low, limit);
    let mut fits: Vec<Fitted> = Vec::new();
    // Stopped: the fit it was in is the last of `fits`.
    let stopped = |mut fits: Vec<Fitted>, relay: &Relay| {
        let partial = fits.pop().map(|f| f.fit);
        let finished = fits.into_iter().map(|f| f.fit).collect();
        Ok(stopped_search(finished, partial, tolerance, relay.evaluations, began.elapsed().as_secs_f64()).expect("the fit it was stopped in"))
    };
    // The fit that misses the tolerance least, of those made.
    let closest = |fits: &[Fitted]| (0..fits.len()).fold(0, |b, i| if fits[i].miss() < fits[b].miss() { i } else { b });

    // The fit the search ends on, with whether it met the tolerance and why
    // (the message kept in English, as a project file stores it).
    let (chosen, met, end) = 'search: {
        let first = one(start, relay)?;
        let (first_within, first_met, first_stopped) = (first.fit.deviation <= tolerance, first.meets(tolerance), first.stopped);
        fits.push(first);
        if first_stopped {
            return stopped(fits, relay);
        }
        let within = SearchEnd::Within { tolerance: bspline_varpro::numfmt::general6(tolerance) };
        let mut best = first_met.then_some(0);
        if first_within {
            // Fewer while the deviations keep within the tolerance.
            for count in (low..start).rev() {
                let fit = one(count, relay)?;
                let (inside, ok, stopped_here) = (fit.fit.deviation <= tolerance, fit.meets(tolerance), fit.stopped);
                fits.push(fit);
                if stopped_here {
                    return stopped(fits, relay);
                }
                if !inside {
                    break;
                }
                if ok {
                    best = Some(fits.len() - 1);
                }
            }
        }
        if let Some(best) = best {
            break 'search (best, true, within.clone());
        }
        // Where the closest fit misses: by its run-back where that is the
        // larger miss, else where it is farthest from the data; its control
        // points per section ("13, 12" where a section at a corner takes
        // fewer).
        let near = |f: &Fitted| {
            let counts: Vec<usize> = f.fit.raw.section_control_points.iter().map(Vec::len).collect();
            let back = (f.run_back > f.fit.deviation).then(|| crate::formatting::number(f.run_back, ".2e"));
            let x = if back.is_some() { f.back_at } else { f.worst };
            (crate::formatting::section_counts(&counts), format!("{x:.3}"), back)
        };
        for count in start + 1..=limit {
            if fits.len() >= MAX_FITS {
                let (counts, x, back) = near(&fits[closest(&fits)]);
                break 'search (closest(&fits), false, SearchEnd::FitsUsed { fits: MAX_FITS, counts, x, back });
            }
            let fit = one(count, relay)?;
            let (met, stopped_here) = (fit.meets(tolerance), fit.stopped);
            fits.push(fit);
            if stopped_here {
                return stopped(fits, relay);
            }
            if met {
                break 'search (fits.len() - 1, true, within.clone());
            }
        }
        let index = closest(&fits);
        let (counts, x, back) = near(&fits[index]);
        (index, false, SearchEnd::AtLimit { limit, counts, x, back })
    };
    let fits = fits.into_iter().map(|f| f.fit).collect();
    Ok(ended_search(fits, chosen, met, end.stored(), relay.evaluations, began.elapsed().as_secs_f64()))
}
