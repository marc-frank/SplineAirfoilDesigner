//! Variable projection fits through `bspline-varpro`: a fixed number of
//! control points per section, or a search for a number that keeps a tolerance.
//!
//! A tolerance search is a series of fixed-count fits, each exactly the fit
//! a single run with that count makes (fresh, from the same start), so any
//! of them can be reproduced as a run of its own. Its tolerance, and every
//! error and deviation it reports, is in chords of the airfoil
//! ([`crate::geometry::ChordFrame`]); the fits run in the units of its
//! points.

use web_time::Instant;

use bspline_varpro::chain::chain_data;
use bspline_varpro::diagnostics::distance_to_curves;
use bspline_varpro::{BSpline, ChainOptions, Continuity, FitOptions, FitResult, Observer, Progress};

use super::{closest, ended_search, stopped_search, Chain, ClosestFit, Monitor, RawResult, SearchEnd, SearchFit, Update, UpdateKind};
use crate::geometry::AirfoilData;
use crate::models::{OptimizationConfig, SplineConfig};
use crate::{bail, Result};

/// The most fits of one search's way up, its start's counted; its way down
/// ends by itself. No rule stops a search whose
/// deviation stays level: fresh fits stay level for many counts and then
/// drop (Darkstar tip at 1e-5: about 3e-5 from 19 to 57 control points,
/// within the tolerance at 64; measured at smoothing 1e-7 of the earlier
/// weight, which divided the bending by the trace of its matrix, so a
/// different smoothing of the present kind at every count: about 6.5e-16 of
/// it at 25 control points of 161 points), so any such rule stopped
/// searches that would have met it. Esc cancels one that takes too long.
const MAX_FITS: usize = 200;

/// Forwards the progress of fits to an application monitor, counting
/// evaluations.
struct Relay<'a> {
    monitor: &'a mut dyn Monitor,
    evaluations: usize,
}

impl Relay<'_> {
    /// Reports a finished fit of a search whole, with its deviation in
    /// chords; true asks the search to stop.
    fn refit(&mut self, fit: &SearchFit) -> bool {
        self.monitor.update(&Update {
            kind: UpdateKind::Refit,
            control_points: &fit.raw.section_control_points,
            knots: &fit.raw.section_knots,
            degree: fit.raw.degree,
            error: fit.deviation,
            evaluations: self.evaluations,
            fit: Some(fit),
        })
    }
}

/// Watches one fit of `chain` for a [`Relay`].
struct Steps<'a, 'b> {
    relay: &'a mut Relay<'b>,
    chain: &'a Chain,
    degree: usize,
}

impl Observer for Steps<'_, '_> {
    fn step(&mut self, progress: &Progress) -> bool {
        self.relay.evaluations += 1;
        self.relay.monitor.update(&Update {
            kind: UpdateKind::Evaluation,
            control_points: progress.control_points,
            knots: progress.knots,
            degree: self.degree,
            // As the run reports it.
            error: self.chain.rms(progress.rms, progress.parameters, || BSpline::chain(self.degree, progress.knots, progress.control_points)),
            evaluations: self.relay.evaluations,
            fit: None,
        })
    }
}

/// The library's settings of the chain, whichever method solves it.
pub(super) fn chain_options(chain: &Chain, options: &OptimizationConfig, smoothing: f64) -> ChainOptions {
    ChainOptions {
        continuity: Continuity::Each(chain.junctions.clone()),
        fix_junctions: !options.optimize_le_position,
        fix_ends: true,
        smoothing,
        ..ChainOptions::default()
    }
}

/// A fixed-count fit as a run: judged by its RMS error, of the airfoil's
/// own points, in chords.
pub(super) fn raw(chain: &Chain, result: FitResult, evaluations: usize) -> RawResult {
    RawResult {
        error: chain.rms(result.rms_error, &result.parameters, || result.curves()),
        evaluations,
        success: result.success,
        stopped: result.stopped,
        message: result.message,
        section_control_points: result.control_points,
        degree: result.degree,
        section_knots: result.knots,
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
    let mut relay = Relay { monitor, evaluations: 0 };
    match options.tolerance {
        None => fixed_fit(chain, config.degree, config.num_control_points, options, &mut relay),
        Some(tolerance) => search(config, options, tolerance, chain, &mut relay),
    }
}

/// The fixed-count fit of `count` control points a section.
fn fixed_fit(chain: &Chain, degree: usize, count: usize, options: &OptimizationConfig, relay: &mut Relay) -> Result<RawResult> {
    let before = relay.evaluations;
    let mut steps = Steps { relay, chain, degree };
    let result = bspline_varpro::fit(&chain.sections, &chain.counts_to_fit(count)?, degree, &fit_options(chain, options), &mut steps)?;
    Ok(raw(chain, result, relay.evaluations - before))
}

/// A fit of a search: finished, or the one it was stopped in.
struct Fitted {
    fit: SearchFit,
    /// Where the data point farthest from the curve is along the chord
    /// (x/c).
    worst: f64,
    /// Where the first of the two points is between which the curve runs
    /// back on itself farthest ([`SearchFit::run_back`]; x/c).
    back_at: f64,
    /// The search was asked to stop: in this fit, or at its report.
    stopped: bool,
}

/// The fixed-count fit of `count` control points a section, as a fit of a
/// search: with the tolerance's metric of its deviations (in chords), and
/// timed from the search's start.
fn one_fit(chain: &Chain, degree: usize, count: usize, options: &OptimizationConfig, relay: &mut Relay, began: Instant) -> Result<Fitted> {
    let mut raw = fixed_fit(chain, degree, count, options, relay)?;
    let data = chain.own(&chain_data(&chain.sections));
    let curves = BSpline::chain(raw.degree, &raw.section_knots, &raw.section_control_points);
    let deviations: Vec<f64> = distance_to_curves(&data, &curves).into_iter().map(|d| chain.frame.per_chord(d)).collect();
    let worst = (0..deviations.len()).fold(0, |b, i| if deviations[i] > deviations[b] { i } else { b });
    let max_deviation = deviations.get(worst).copied().unwrap_or(0.0);
    let deviation = options.tolerance_metric.of(&deviations);
    let back = crate::analysis::run_back(&data, &curves);
    raw.seconds = Some(began.elapsed().as_secs_f64());
    let (run_back, back_at) = back.map_or((0.0, f64::NAN), |(i, distance)| (distance, chain.frame.along(data[i])));
    let fit = SearchFit { raw, count, deviation, max_deviation, run_back };
    // A fit cut short is not reported as finished.
    let stopped = fit.raw.stopped || relay.refit(&fit);
    let worst = data.get(worst).map_or(f64::NAN, |&p| chain.frame.along(p));
    Ok(Fitted { fit, worst, back_at, stopped })
}

/// A number of control points (the same count for every section; a section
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
                    ("points", crate::i18n::count(points)),
                    ("count", crate::i18n::count(n)),
                    ("least", crate::i18n::count(n + 1))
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

/// The tolerance search for Bezier sections: a number of control points, and
/// with it a degree, whose Bezier fit keeps every point within the
/// tolerance. A fit of `count` control points a section has the degree
/// `count - 1`, and its own chain: what the end conditions need and what a
/// section's points determine are of the degree. Every section takes the
/// count: a section at a corner with too few points for it is fitted to
/// points added to its own ([`Chain`]). The counts it can try are those from
/// the fewest on that the end conditions allow and that are fewer than the
/// points of every section without a corner, and of the longest section.
pub fn bezier_search(config: &SplineConfig, options: &OptimizationConfig, airfoil: &AirfoilData, monitor: &mut dyn Monitor) -> Result<RawResult> {
    let tolerance = options.tolerance.unwrap_or(0.0);
    if !tolerance.is_finite() || tolerance <= 0.0 {
        bail!("{}", crate::i18n::t("core-search-tolerance-positive"));
    }
    let at = |count: usize| -> Option<Chain> {
        let bezier = SplineConfig { degree: count.checked_sub(1)?, num_control_points: count, ..config.clone() }.validated().ok()?;
        let chain = Chain::new(&bezier, options, airfoil).ok()?;
        (chain.too_short().is_none() && chain.fewest() <= count).then_some(chain)
    };
    // One fewer than the points of the longest section, as the chain fits
    // it: with an inserted junction's point, which it ends on.
    let most = airfoil.joined_sections().iter().map(Vec::len).max().unwrap_or(0).saturating_sub(1);
    let Some(low) = (2..=most).find(|&count| at(count).is_some()) else {
        bail!("{}", crate::i18n::t("core-search-bezier-too-few"));
    };
    let limit = (low..=most).take_while(|&count| at(count).is_some()).last().unwrap_or(low);
    let mut relay = Relay { monitor, evaluations: 0 };
    let began = Instant::now();
    search_counts(low, limit, config.num_control_points, tolerance, &mut relay, began, |count, relay| {
        let chain = at(count).expect("a count between the fewest and the most");
        one_fit(&chain, count - 1, count, options, relay, began)
    })
}

/// The search over the counts `low..=limit`. From a start count whose fit
/// keeps within the tolerance, one fewer at a time while the fits do, and
/// it ends on the fewest whose fit meets the tolerance ([`SearchFit::meets`]):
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
    // Stopped: the last of `fits` is the fit it was cut short in, or was
    // finished and answered with the stop.
    let stopped = |mut fits: Vec<Fitted>, relay: &Relay| {
        let partial = if fits.last().is_some_and(|f| f.fit.raw.stopped) { fits.pop().map(|f| f.fit) } else { None };
        let finished = fits.into_iter().map(|f| f.fit).collect();
        Ok(stopped_search(finished, partial, tolerance, relay.evaluations, began.elapsed().as_secs_f64()).expect("a fit, finished or not"))
    };

    // The fit the search ends on, with whether it met the tolerance and why
    // (the message kept in English, as a project file stores it).
    let (chosen, met, end) = 'search: {
        let first = one(start, relay)?;
        let (first_within, first_met, first_stopped) = (first.fit.deviation <= tolerance, first.fit.meets(tolerance), first.stopped);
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
                let (inside, ok, stopped_here) = (fit.fit.deviation <= tolerance, fit.fit.meets(tolerance), fit.stopped);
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
            let back = (f.fit.run_back > f.fit.deviation).then(|| crate::formatting::format_spec(f.fit.run_back, ".2e"));
            let x = if back.is_some() { f.back_at } else { f.worst };
            Some(ClosestFit { counts: crate::formatting::section_counts(&counts), x: format!("{x:.3}"), back })
        };
        for count in start + 1..=limit {
            if count >= start + MAX_FITS {
                let index = closest(fits.iter().map(|f| &f.fit));
                break 'search (index, false, SearchEnd::FitsUsed { fits: fits.len(), closest: near(&fits[index]) });
            }
            let fit = one(count, relay)?;
            let (met, stopped_here) = (fit.fit.meets(tolerance), fit.stopped);
            fits.push(fit);
            if stopped_here {
                return stopped(fits, relay);
            }
            if met {
                break 'search (fits.len() - 1, true, within.clone());
            }
        }
        let index = closest(fits.iter().map(|f| &f.fit));
        (index, false, SearchEnd::AtLimit { limit, closest: near(&fits[index]) })
    };
    let fits = fits.into_iter().map(|f| f.fit).collect();
    Ok(ended_search(fits, chosen, met, end.stored(), relay.evaluations, began.elapsed().as_secs_f64()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::optimize::{SearchOutcome, Unmonitored};
    use crate::Vec2;

    const TOLERANCE: f64 = 1e-3;

    /// A made-up fit of `count` control points.
    fn made(count: usize, deviation: f64, run_back: f64) -> Fitted {
        let raw = RawResult {
            section_control_points: vec![vec![Vec2::zeros(); count]],
            degree: 3,
            section_knots: vec![vec![]],
            error: deviation,
            evaluations: 1,
            success: true,
            stopped: false,
            message: String::new(),
            seconds: None,
            earlier: vec![],
            search: None,
        };
        Fitted { fit: SearchFit { raw, count, deviation, max_deviation: deviation, run_back }, worst: 0.25, back_at: 0.75, stopped: false }
    }

    /// Stopped part way through the fit.
    fn cut_short(mut fit: Fitted) -> Fitted {
        fit.fit.raw.stopped = true;
        Fitted { stopped: true, ..fit }
    }

    /// Finished, and answered with the stop when it was reported.
    fn stopped_at_its_report(fit: Fitted) -> Fitted {
        Fitted { stopped: true, ..fit }
    }

    /// The search from 10 control points over `low..=1000` whose fits
    /// `fit` makes up: its result, how it ended, and the counts it tried.
    fn searched(low: usize, fit: impl Fn(usize) -> Fitted) -> (RawResult, SearchOutcome, Vec<usize>) {
        searched_from(10, low, fit)
    }

    /// [`searched`] from `start` control points.
    fn searched_from(start: usize, low: usize, fit: impl Fn(usize) -> Fitted) -> (RawResult, SearchOutcome, Vec<usize>) {
        let mut relay = Relay { monitor: &mut Unmonitored, evaluations: 0 };
        let mut tried = vec![];
        let result = search_counts(low, 1000, start, TOLERANCE, &mut relay, Instant::now(), |count, relay| {
            relay.evaluations += 1;
            tried.push(count);
            Ok(fit(count))
        })
        .unwrap();
        let outcome = result.search.clone().unwrap();
        // The result is the fit the outcome tells of, and every fit the
        // search counts is there.
        assert_eq!(result.section_control_points[0].len(), outcome.count);
        assert_eq!((result.earlier.len() + 1, outcome.evaluations), (outcome.fits, tried.len()));
        (result, outcome, tried)
    }

    fn end(outcome: &SearchOutcome) -> SearchEnd {
        SearchEnd::parse(&outcome.message).unwrap()
    }

    /// A search stopped in its first fit keeps that fit, which met nothing,
    /// whatever its deviation when it was cut short; stopped at the fit's
    /// report, the fit is finished and judged.
    #[test]
    fn a_search_stopped_in_its_first_fit_keeps_it() {
        let (result, outcome, tried) = searched(4, |count| cut_short(made(count, 1e-9, 0.0)));
        assert_eq!((outcome.count, outcome.met, outcome.fits, end(&outcome)), (10, false, 1, SearchEnd::Stopped));
        assert!(result.stopped && tried == [10]);
        for (deviation, met) in [(1e-9, true), (1e-2, false)] {
            let (result, outcome, tried) = searched(4, |count| stopped_at_its_report(made(count, deviation, 0.0)));
            assert_eq!((outcome.count, outcome.met, outcome.fits, end(&outcome)), (10, met, 1, SearchEnd::Stopped));
            assert!(!result.stopped && tried == [10]);
        }
    }

    /// A search stopped while it lowers the count ends on the fewest
    /// control points that met the tolerance; the fit it was cut short in
    /// is dropped, one finished at the stop counts.
    #[test]
    fn a_search_stopped_on_its_way_down_ends_on_the_fewest_that_met() {
        let within = |count| made(count, 1e-4, 0.0);
        let (result, outcome, tried) = searched(4, |count| if count == 7 { cut_short(within(count)) } else { within(count) });
        assert_eq!((outcome.count, outcome.met, outcome.fits, end(&outcome)), (8, true, 3, SearchEnd::Stopped));
        assert!(!result.stopped && tried == [10, 9, 8, 7]);
        let (_, outcome, tried) = searched(4, |count| if count == 7 { stopped_at_its_report(within(count)) } else { within(count) });
        assert_eq!((outcome.count, outcome.met, outcome.fits, end(&outcome)), (7, true, 4, SearchEnd::Stopped));
        assert_eq!(tried, [10, 9, 8, 7]);
    }

    /// A search stopped while it raises the count ends on the closest fit
    /// it finished, or on the one that met the tolerance at the stop; the
    /// fit it was cut short in is dropped.
    #[test]
    fn a_search_stopped_on_its_way_up_ends_on_the_closest() {
        let fit = |count: usize| made(count, [5e-3, 3e-3, 4e-3, 1e-4][count - 10], 0.0);
        let (result, outcome, tried) = searched(4, |count| if count == 13 { cut_short(fit(count)) } else { fit(count) });
        assert_eq!((outcome.count, outcome.met, outcome.fits, end(&outcome)), (11, false, 3, SearchEnd::Stopped));
        assert!(!result.stopped && tried == [10, 11, 12, 13]);
        let (_, outcome, tried) = searched(4, |count| if count == 13 { stopped_at_its_report(fit(count)) } else { fit(count) });
        assert_eq!((outcome.count, outcome.met, outcome.fits, end(&outcome)), (13, true, 4, SearchEnd::Stopped));
        assert_eq!(tried, [10, 11, 12, 13]);
    }

    /// A search ends after 200 fits up from its start, the start's counted,
    /// on the closest of all its fits. It says how many fits it made, those
    /// of its way down among them, and by what and where the closest misses.
    #[test]
    fn a_search_ends_after_200_fits_up_from_its_start() {
        let used = |fits: usize, counts: &str, x: &str, back: Option<&str>| SearchEnd::FitsUsed { fits, closest: Some(ClosestFit { counts: counts.into(), x: x.into(), back: back.map(str::to_string) }) };
        let (result, outcome, tried) = searched(4, |count| made(count, if count == 57 { 2e-3 } else { 5e-3 }, 0.0));
        assert_eq!((outcome.count, outcome.met, outcome.fits, end(&outcome)), (57, false, 200, used(200, "57", "0.250", None)));
        assert!(!result.stopped && tried == (10..=209).collect::<Vec<_>>());
        // Within the tolerance, but every curve runs back on itself.
        let (_, outcome, tried) = searched(8, |count| made(count, 1e-4, if count == 57 { 2e-3 } else { 5e-3 }));
        assert_eq!((outcome.count, outcome.met, outcome.fits, end(&outcome)), (57, false, 202, used(202, "57", "0.750", Some("2.00e-03"))));
        assert_eq!(tried, [10, 9, 8].into_iter().chain(11..=209).collect::<Vec<_>>());
        // A way down of more than 200 fits takes none from the way up.
        let (_, outcome, tried) = searched_from(250, 8, |count| made(count, 1e-4, if count <= 250 { 5e-3 } else { 0.0 }));
        assert_eq!((outcome.count, outcome.met, outcome.fits), (251, true, 244));
        assert_eq!(tried, (8..=250).rev().chain([251]).collect::<Vec<_>>());
        let (_, outcome, tried) = searched_from(250, 8, |count| made(count, 1e-4, 5e-3));
        assert_eq!((outcome.met, outcome.fits, tried.last()), (false, 442, Some(&449)));
        assert!(matches!(end(&outcome), SearchEnd::FitsUsed { fits: 442, .. }));
    }
}
