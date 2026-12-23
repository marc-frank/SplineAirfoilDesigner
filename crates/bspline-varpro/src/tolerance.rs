//! The tolerance search.
//!
//! It is a sequence of one kind of fit, the single optimization of
//! [`fit`](crate::fit()), whose unknowns include the interior knot positions
//! where the knots are free. Nothing runs between or after those fits. It
//! starts from the fewest control points the end conditions allow and, in
//! rounds, refines every section beyond the tolerance, refitting
//! warm-started: uniform knots take one control point more, free knots a
//! knot at each peak of the tied worst deviations, in the worst span that
//! can be split or the spans tied for it (neighbouring tied points are one
//! peak, so a span can take more than one). Once the tolerance is met it
//! removes the control points that are not needed, in rounds from one common
//! fit, so that no section goes first. A search that misses the tolerance
//! ends on the closest of its fits.
//!
//! A tie is a tie: deviations that agree to the fits' resolution (1e-4 of
//! their size, the square root of the fits' stopping tolerance) are equal,
//! and nothing picks one of them by its index. A symmetric outline then
//! gets a symmetric search, whichever end its points are listed from, as
//! far as its fits are symmetric. The search compares the fits it is given
//! and does not make them so: where rounding turns a fit of a symmetric
//! outline to one side (spec 8.11; G1 to G3 junctions at the search's weak
//! smoothing do), the search goes on from that lopsided fit, and which
//! surface ends with more control points follows the order of the points.
//! NACA 0012, 61 points a side, two sections, G3, uniform knots, 2e-6: the
//! warm-started fit at 9 and 9 control points is 6.79e-7 off the points on
//! the first-listed surface and 1.22e-6 on the other, and the search ends at
//! 7 and 9, the 9 on whichever surface was listed second.

use crate::basis::{clamped_knots, distinct, interior_knots, num_control_points, open_uniform_knots, open_uniform_sections};
use crate::chain::{chain_data, groups, Parameters};
use crate::constraints::minimum_control_points;
use crate::diagnostics::distance_to_curves;
use crate::fitting::{
    start_parameters, validate_sections, validate_settings, ChainOptions, FitResult, KnotPlacement, Setup, LM_TOLERANCE, MIN_KNOT_GAP,
};
use crate::linalg::median;
use crate::{Error, Observer, Result, Vec2, STOPPED};

/// Smallest knot span an insertion of free knots may create, however small
/// the minimum knot gap.
const MIN_SPAN: f64 = 1e-4;

/// The share of the larger of two deviations by which they may differ and
/// still be tied: the resolution of the fits that give them. A fit stops
/// when a step would lower its cost (the sum of squared residuals) by less
/// than [`LM_TOLERANCE`] of it, so its residuals, and the deviations with
/// them, are settled to about the square root of that share of their size.
/// Deviations closer than that are equal as far as the fits can tell. Of
/// mirror-image fits of a symmetric outline, which rounding sets on paths
/// that stop at slightly different places, the largest deviations differed
/// by up to 2.4e-5 of themselves; those of different sections or places, by
/// 3.4e-4 and more. A share of the data's size would not do: at a tight
/// tolerance it is a large share of the deviations.
fn tie() -> f64 {
    LM_TOLERANCE.sqrt()
}

/// Whether deviation `smaller` is tied with `larger`, for a relative `tie`.
fn tied(larger: f64, smaller: f64, tie: f64) -> bool {
    larger - smaller <= tie * larger
}

/// Distinct knots and, per span, the points in it. A point on a knot is in
/// both spans it bounds: it is as near the one as the other.
fn spans(knots: &[f64], u: &[f64]) -> (Vec<f64>, Vec<Vec<usize>>) {
    let breaks = distinct(knots);
    let members = breaks
        .windows(2)
        .enumerate()
        .map(|(i, w)| {
            let (first, last) = (i == 0, i + 2 == breaks.len());
            (0..u.len()).filter(|&k| (first || u[k] >= w[0]) && (last || u[k] <= w[1])).collect()
        })
        .collect();
    (breaks, members)
}

/// The new knots of one round in one section: knots in each span tied for
/// the worst deviation among those that can be split (at a place between
/// two of its points, `min_span` or more from its ends).
///
/// A tie is a tie: mirror-image spans of a symmetric outline both get
/// knots, where taking one would favour the end the points were listed
/// from. Within a span a knot goes to each worst point, and where several
/// tie, to each of them that is a peak of its own: neighbouring tied points
/// are one peak, whose knot is at their middle (on a symmetric span its
/// axis), while tied points with lower ones between them are apart, and a
/// knot at their middle would be at neither (the two ends of a symmetric
/// outline in one section). Each knot is kept a quarter of the span and
/// `min_span` from its ends, and knots closer than `min_span` are one, at
/// their middle. A peak whose knot would have all the span's points on one
/// side gets it at their median instead, kept `min_span` from the ends.
fn new_knots(knots: &[f64], u: &[f64], dev: &[f64], min_span: f64, tie: f64) -> Vec<f64> {
    let (breaks, members) = spans(knots, u);
    let mut new: Vec<(f64, Vec<f64>)> = Vec::new();
    for (i, inside) in members.iter().enumerate() {
        let worst = inside.iter().map(|&k| dev[k]).fold(f64::NEG_INFINITY, f64::max);
        let (a, b) = (breaks[i], breaks[i + 1]);
        if inside.len() < 2 || b - a < 2.0 * min_span {
            continue;
        }
        let mut points: Vec<(f64, f64)> = inside.iter().map(|&k| (u[k], dev[k])).collect();
        points.sort_by(|x, y| x.0.total_cmp(&y.0));
        let ts: Vec<f64> = points.iter().map(|p| p.0).collect();
        // The peaks: runs of neighbouring tied points, each at its middle.
        let mut peaks: Vec<Vec<f64>> = Vec::new();
        let mut previous_tied = false;
        for &(t, d) in &points {
            let tied = self::tied(worst, d, tie);
            match peaks.last_mut() {
                Some(run) if tied && previous_tied => run.push(t),
                _ if tied => peaks.push(vec![t]),
                _ => {}
            }
            previous_tied = tied;
        }
        // Kept `margin` from both ends (the middle of a span no wider than two).
        let kept = |v: f64, margin: f64| v.max(a + margin).min(b - margin);
        let split = |v: &f64| ts.iter().any(|t| t < v) && ts.iter().any(|t| t > v);
        let mut at: Vec<f64> = peaks
            .iter()
            .filter_map(|run| {
                let v = kept(run.iter().sum::<f64>() / run.len() as f64, min_span.max(0.25 * (b - a)));
                Some(v).filter(split).or_else(|| Some(kept(median(&ts), min_span)).filter(split))
            })
            .collect();
        at.sort_by(f64::total_cmp);
        let mut merged: Vec<Vec<f64>> = Vec::new();
        for v in at {
            match merged.last_mut() {
                Some(close) if v - close[close.len() - 1] < min_span => close.push(v),
                _ => merged.push(vec![v]),
            }
        }
        let span: Vec<f64> = merged.iter().map(|close| close.iter().sum::<f64>() / close.len() as f64).collect();
        if !span.is_empty() {
            new.push((worst, span));
        }
    }
    let worst = new.iter().map(|n| n.0).fold(f64::NEG_INFINITY, f64::max);
    new.into_iter().filter(|n| tied(worst, n.0, tie)).flat_map(|n| n.1).collect()
}

/// Whether a span holding a point beyond `tol` is too narrow to split at
/// `min_span`.
fn too_narrow(knots: &[f64], u: &[f64], dev: &[f64], tol: f64, min_span: f64) -> bool {
    let (breaks, members) = spans(knots, u);
    members.iter().enumerate().any(|(i, inside)| breaks[i + 1] - breaks[i] < 2.0 * min_span && inside.iter().any(|&k| dev[k] > tol))
}

/// The interior knots in groups, least useful first: a knot's use is the
/// largest deviation in its two adjacent spans, and knots whose use is tied
/// with the group's first are one group, removed together, so that of
/// mirror-image knots neither is kept by its index.
fn removal_groups(knots: &[f64], degree: usize, u: &[f64], dev: &[f64], tie: f64) -> Vec<Vec<f64>> {
    let (breaks, members) = spans(knots, u);
    let mut candidates: Vec<(f64, f64)> = distinct(interior_knots(knots, degree))
        .into_iter()
        .map(|k| {
            let i = breaks.partition_point(|&b| b < k);
            let near = members[i - 1].iter().chain(&members[i]).map(|&p| dev[p]).fold(0.0, f64::max);
            (near, k)
        })
        .collect();
    candidates.sort_by(|x, y| x.partial_cmp(y).unwrap());
    let mut out: Vec<(f64, Vec<f64>)> = Vec::new();
    for (near, k) in candidates {
        match out.last_mut() {
            Some((first, group)) if tied(near, *first, tie) => group.push(k),
            _ => out.push((near, vec![k])),
        }
    }
    out.into_iter().map(|(_, group)| group).collect()
}

/// The trials tied for the smallest deviation, taken out of `trials`.
fn take_best_tied(trials: &mut Vec<Trial>, tie: f64) -> Vec<Trial> {
    let best = trials.iter().map(|t| t.deviation).fold(f64::INFINITY, f64::min);
    let (tied, rest) = std::mem::take(trials).into_iter().partition(|t| tied(t.deviation, best, tie));
    *trials = rest;
    tied
}

fn max_deviation(data: &[Vec2], result: &FitResult) -> f64 {
    distance_to_curves(data, &result.curves()).into_iter().fold(f64::NEG_INFINITY, f64::max)
}

/// `knots` with the `new` interior values added.
fn with_knots(knots: &[f64], degree: usize, new: &[f64]) -> Vec<f64> {
    let mut interior = interior_knots(knots, degree).to_vec();
    interior.extend_from_slice(new);
    clamped_knots(degree, &interior)
}

/// `knots` without the interior entry nearest each of `old`.
fn without_knots(knots: &[f64], degree: usize, old: &[f64]) -> Vec<f64> {
    let mut inner = interior_knots(knots, degree).to_vec();
    for &k in old {
        let nearest = (0..inner.len()).fold(0, |b, i| if (inner[i] - k).abs() < (inner[b] - k).abs() { i } else { b });
        inner.remove(nearest);
    }
    clamped_knots(degree, &inner)
}

/// Settings of [`fit_to_tolerance`].
#[derive(Debug, Clone, PartialEq)]
pub struct ToleranceOptions {
    /// By default with a smoothing of 5e-16, ten thousand times weaker than
    /// a fixed-count fit's: the search is after the fewest control points.
    pub chain: ChainOptions,
    /// Start from this many control points per section (held between the
    /// fewest the end conditions allow and the section's upper limit)
    /// instead of the fewest.
    pub initial_control_points: Option<usize>,
    pub initial_parameters: Option<Parameters>,
    /// Upper limit of control points per section; one fewer than a
    /// section's points is its limit in any case.
    pub max_control_points: Option<usize>,
    /// With free knots: remove those that are not needed once the tolerance
    /// is met. (Uniform knots are lowered in any case.)
    pub remove_knots: bool,
    /// Residual evaluations per refit; `None` runs each until converged.
    pub max_nfev: Option<usize>,
    /// Maximum insertion rounds.
    pub max_iterations: usize,
    /// Free: insert knots where needed and make their positions unknowns of
    /// every refit, then remove the ones not needed. Uniform: keep evenly
    /// spaced knots and choose the count per section.
    pub knot_placement: KnotPlacement,
    /// Smallest spacing of free knots, as a fraction of a section: knots
    /// are neither inserted nor moved closer together.
    pub min_knot_gap: f64,
}

impl Default for ToleranceOptions {
    fn default() -> Self {
        ToleranceOptions {
            chain: ChainOptions { smoothing: 5e-16, ..ChainOptions::default() },
            initial_control_points: None,
            initial_parameters: None,
            max_control_points: None,
            remove_knots: true,
            max_nfev: None,
            max_iterations: 200,
            knot_placement: KnotPlacement::Free,
            min_knot_gap: MIN_KNOT_GAP,
        }
    }
}

/// One section's step down: its place, the knots the step gives it, and the
/// fit with them.
struct Trial {
    section: usize,
    knots: Vec<f64>,
    fit: FitResult,
    deviation: f64,
}

/// How one round of steps down ended.
enum Round {
    /// The observer stopped a fit of it.
    Stopped,
    /// The sections whose steps missed the tolerance, and, where one held,
    /// the fit kept with its deviation and the sections it lowers.
    Tried { missed: Vec<usize>, kept: Option<(FitResult, f64, Vec<usize>)> },
}

/// One round of steps down from the common fit `from`: each of `steps`, a
/// section and its knots with fewer control points, is fitted alone, and of
/// those within the tolerance the one of least deviation is kept, so no
/// section goes first and spends the others' share of the tolerance. Steps
/// tied with it (mirror-image sections) are taken together, in one refit.
/// If that misses the tolerance, it is a miss of every section in it, as
/// keeping one of them would favour a section by its place in the list, and
/// the best of the other steps is next.
fn step_down(
    setup: &Setup,
    from: &FitResult,
    steps: Vec<(usize, Vec<f64>)>,
    free: bool,
    tolerance: f64,
    observer: &mut dyn Observer,
) -> Result<Round> {
    let data = chain_data(setup.sections);
    let mut fit = |changed: &[(usize, Vec<f64>)]| -> Result<(FitResult, f64)> {
        let mut knots = from.knots.clone();
        for (s, k) in changed {
            knots[*s].clone_from(k);
        }
        let fit = setup.refit(knots, &from.parameters, Some(&from.theta), free, observer)?;
        let deviation = max_deviation(&data, &fit);
        Ok((fit, deviation))
    };
    let (mut missed, mut passed) = (Vec::new(), Vec::new());
    for step in steps {
        let (trial, deviation) = fit(std::slice::from_ref(&step))?;
        if trial.stopped {
            return Ok(Round::Stopped);
        }
        let (section, knots) = step;
        if deviation <= tolerance {
            passed.push(Trial { section, knots, fit: trial, deviation });
        } else {
            missed.push(section);
        }
    }
    while !passed.is_empty() {
        let mut best = take_best_tied(&mut passed, tie());
        let sections: Vec<usize> = best.iter().map(|t| t.section).collect();
        if best.len() == 1 {
            let Trial { fit, deviation, .. } = best.remove(0);
            return Ok(Round::Tried { missed, kept: Some((fit, deviation, sections)) });
        }
        let changed: Vec<(usize, Vec<f64>)> = best.into_iter().map(|t| (t.section, t.knots)).collect();
        let (joint, deviation) = fit(&changed)?;
        if joint.stopped {
            return Ok(Round::Stopped);
        }
        if deviation <= tolerance {
            return Ok(Round::Tried { missed, kept: Some((joint, deviation, sections)) });
        }
        missed.extend(sections);
    }
    Ok(Round::Tried { missed, kept: None })
}

/// Fits a chain with few control points so every point lies within
/// `tolerance` of it.
///
/// The observer's `step` sees every residual evaluation of every refit, its
/// `refit` the fit each round keeps, with its maximum deviation; either stops
/// the search. The result carries `max_deviation`; `success` is false when the
/// tolerance could not be met, or the search was stopped. A search that ends
/// before it has met the tolerance, for whatever reason, returns the closest
/// of its fits; one stopped later, the fit it had kept.
pub fn fit_to_tolerance(
    sections: &[Vec<Vec2>],
    tolerance: f64,
    degree: usize,
    options: &ToleranceOptions,
    observer: &mut dyn Observer,
) -> Result<FitResult> {
    if !tolerance.is_finite() || tolerance <= 0.0 {
        return Err(Error::Tolerance);
    }
    let chain = &options.chain;
    validate_settings(chain, options.max_nfev, options.min_knot_gap)?;
    if options.max_iterations < 1 {
        return Err(Error::MaxIterations);
    }
    validate_sections(sections)?;
    let uniform = options.knot_placement == KnotPlacement::Uniform;
    let num_sections = sections.len();
    let need = minimum_control_points(&chain.orders(num_sections)?, degree);
    let limits: Vec<usize> = sections.iter().map(|s| (s.len() - 1).min(options.max_control_points.unwrap_or(s.len()))).collect();
    // Name the section and the counts, so the user sees what to change.
    if let Some((s, (&n, &limit))) = need.iter().zip(&limits).enumerate().find(|(_, (n, l))| n > l) {
        let points = sections[s].len();
        if limit == points - 1 {
            return Err(Error::SectionTooShort { section: s + 1, points, count: n });
        }
        return Err(Error::SectionLimit { section: s + 1, count: n, limit });
    }
    let start_counts = need.iter().zip(&limits).map(|(&n, &limit)| options.initial_control_points.map_or(n, |c| c.clamp(n, limit)));
    let mut knots = open_uniform_sections(degree, start_counts)?;
    let mut u = start_parameters(options.initial_parameters.as_ref(), sections)?;
    let start_u = u.clone();
    let data = chain_data(sections);
    let mut theta: Option<Vec<f64>> = None;
    let min_span = MIN_SPAN.max(options.min_knot_gap);
    let setup = Setup { sections, degree, options: chain, max_nfev: options.max_nfev, min_knot_gap: options.min_knot_gap };

    let finish = |(mut result, deviation): (FitResult, f64), success: bool, message: String| {
        result.max_deviation = Some(deviation);
        result.success = success;
        result.stopped = message == STOPPED;
        result.message = message;
        Ok(result)
    };

    // The closest fit so far, and its largest deviation. There is no rule
    // that stops a search whose deviation stays level: it stays level for
    // many control points and then drops, so such a rule stopped searches
    // that would have met the tolerance.
    let mut closest: Option<(FitResult, f64)> = None;
    let mut rounds = 0;
    let missed = loop {
        if rounds == options.max_iterations {
            break Some("Tolerance not reached within max_iterations.".to_string());
        }
        rounds += 1;
        let mut fitted = setup.refit(knots.clone(), &u, theta.as_deref(), !uniform, observer)?;
        let mut deviation = max_deviation(&data, &fitted);
        let mut stopped = fitted.stopped;
        // A warm start that is no closer than the closest fit so far may be
        // held by its parameters: fit uniform knots from the start
        // parameters too and keep the closer one.
        if uniform && !stopped && closest.as_ref().is_some_and(|c| deviation >= c.1) && u != start_u {
            let fresh = setup.refit(knots.clone(), &start_u, None, false, observer)?;
            let fresh_deviation = max_deviation(&data, &fresh);
            stopped = fresh.stopped;
            if fresh_deviation < deviation {
                (fitted, deviation) = (fresh, fresh_deviation);
            }
        }
        stopped = stopped || observer.refit(&fitted, deviation);
        if closest.as_ref().is_none_or(|c| deviation < c.1) {
            closest = Some((fitted.clone(), deviation));
        }
        if stopped {
            break Some(STOPPED.to_string());
        }
        if deviation <= tolerance {
            break None;
        }
        let devs = distance_to_curves(&data, &fitted.curves());
        knots.clone_from(&fitted.knots);
        let mut inserted = false;
        let mut narrow = false;
        // The sections whose next step the limit holds back, each with the
        // control points the step takes and the limit.
        let mut limited: Vec<(usize, usize, usize)> = Vec::new();
        for (s, (rows, local)) in groups(&fitted.parameters, num_sections).into_iter().enumerate() {
            let dev: Vec<f64> = rows.iter().map(|&i| devs[i]).collect();
            if dev.iter().copied().fold(0.0, f64::max) <= tolerance {
                continue;
            }
            let count = num_control_points(&knots[s], degree);
            let room = limits[s] - count;
            // One control point a round, or with free knots a knot at each
            // peak of the tied worst deviations, in the worst span that can
            // be split or the spans tied for it (neighbouring tied points are
            // one peak, and a span can hold more than one). The tolerance
            // decides which sections are refined, not how: the rounds of one
            // section are the same at every tolerance until it is met. Tied
            // knots that do not all fit under the limit are not inserted, as
            // taking some would pick them by their place.
            let (step, refined) = if uniform {
                (1, open_uniform_knots(degree, count + 1)?)
            } else {
                let new = new_knots(&knots[s], &local, &dev, min_span, tie());
                narrow |= new.is_empty() && too_narrow(&knots[s], &local, &dev, tolerance, min_span);
                (new.len(), with_knots(&knots[s], degree, &new))
            };
            if step > room {
                limited.push((s, count + step, limits[s]));
            } else if step > 0 {
                knots[s] = refined;
                inserted = true;
            }
        }
        // Uniform knots are respaced every round, so only the parameters
        // carry over, the points' and the junctions' of one fit: those of
        // the closest fit so far, as a poor fit's parameters hold every later
        // fit near its poor shape.
        let next = if uniform { &closest.as_ref().expect("set above").0 } else { &fitted };
        u.clone_from(&next.parameters);
        theta = Some(next.theta.clone());
        if !inserted {
            // Name the setting that stopped the search, so the user sees what
            // to change: the limit of control points, which every section
            // held back reaches, or the knot spacing, down to which free knots
            // crowd where the curve is hard to fit.
            break Some(if !limited.is_empty() {
                let sections: Vec<String> =
                    limited.iter().map(|(s, n, limit)| format!("section {}: {n} of at most {limit}", s + 1)).collect();
                format!(
                    "Tolerance not reached: the next refinement takes more control points than the limit allows ({}).",
                    sections.join("; ")
                )
            } else if narrow && options.min_knot_gap > MIN_SPAN {
                format!(
                    "Tolerance not reached: the worst knot spans are as narrow as the knot spacing {} allows.",
                    crate::numfmt::general6(options.min_knot_gap)
                )
            } else {
                "Tolerance not reached: no knot span can be refined further.".into()
            });
        }
    };
    let mut kept = closest.expect("at least one round");
    if let Some(message) = missed {
        return finish(kept, false, message);
    }

    if uniform {
        // Fewer control points, in rounds ([`step_down`]). A section steps 1,
        // 2, 4, ... fewer while its steps are kept, then halves the gap to
        // the count that missed: a search that grew one at a time needs a
        // step or two; one that met the tolerance at a high start count gets
        // down in a few rounds instead of one per control point.
        let (mut low, mut step, mut halving) = (need.clone(), vec![1; num_sections], vec![false; num_sections]);
        loop {
            let counts = kept.0.num_control_points();
            let target = |s: usize, low: &[usize]| {
                if halving[s] { (low[s] + counts[s]) / 2 } else { counts[s].saturating_sub(step[s]).max(low[s]) }
            };
            let targets: Vec<usize> = (0..num_sections).map(|s| target(s, &low)).collect();
            let steps = (0..num_sections)
                .filter(|&s| counts[s] > low[s])
                .map(|s| Ok((s, open_uniform_knots(degree, targets[s])?)))
                .collect::<Result<Vec<_>>>()?;
            if steps.is_empty() {
                break;
            }
            let Round::Tried { missed, kept: lowered } = step_down(&setup, &kept.0, steps, false, tolerance, observer)? else {
                return finish(kept, false, STOPPED.into());
            };
            for s in missed {
                (low[s], halving[s]) = (targets[s] + 1, true);
            }
            let Some((result, deviation, sections)) = lowered else { continue };
            for s in sections {
                step[s] *= 2;
            }
            kept = (result, deviation);
            if observer.refit(&kept.0, kept.1) {
                return finish(kept, false, STOPPED.into());
            }
        }
    } else if options.remove_knots {
        // Fewer knots, in rounds ([`step_down`]): every section offers its
        // least useful knots (a tied group together). Where none of them can
        // go, every section offers its next ones, until a step holds or no
        // knot is left to try.
        let mut rank = 0;
        loop {
            let devs = distance_to_curves(&data, &kept.0.curves());
            let counts = kept.0.num_control_points();
            let steps: Vec<(usize, Vec<f64>)> = groups(&kept.0.parameters, num_sections)
                .into_iter()
                .enumerate()
                .filter_map(|(s, (rows, local))| {
                    let dev: Vec<f64> = rows.iter().map(|&i| devs[i]).collect();
                    let knots = &kept.0.knots[s];
                    let spare = counts[s].saturating_sub(need[s]);
                    let mut offers = removal_groups(knots, degree, &local, &dev, tie()).into_iter().filter(|g| g.len() <= spare);
                    offers.nth(rank).map(|group| (s, without_knots(knots, degree, &group)))
                })
                .collect();
            if steps.is_empty() {
                break;
            }
            let Round::Tried { kept: lowered, .. } = step_down(&setup, &kept.0, steps, true, tolerance, observer)? else {
                return finish(kept, false, STOPPED.into());
            };
            let Some((result, deviation, _)) = lowered else {
                rank += 1;
                continue;
            };
            rank = 0;
            kept = (result, deviation);
            if observer.refit(&kept.0, kept.1) {
                return finish(kept, false, STOPPED.into());
            }
        }
    }
    finish(kept, true, format!("Within tolerance {}.", crate::numfmt::general6(tolerance)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bad span too narrow to split leaves the knot to the worst span that
    /// can be split.
    #[test]
    fn a_span_too_narrow_to_split_is_passed_over() {
        let knots = clamped_knots(3, &[0.5, 0.625]);
        let u = [0.1, 0.25, 0.4, 0.55, 0.5625, 0.6, 0.7, 0.9];
        let dev = [0.0, 0.2, 0.0, 0.0, 0.5, 0.0, 0.1, 0.0];
        assert_eq!(new_knots(&knots, &u, &dev, 0.07, 1e-12), vec![0.25]);
        // In a span as wide as two of the smallest there is one place.
        assert_eq!(new_knots(&knots, &u, &dev, 0.0625, 1e-12), vec![0.5625]);
    }

    /// A knot is moved to the smallest spacing from a span's end, not left
    /// out, unless that leaves all the span's points on one side of it.
    #[test]
    fn a_knot_near_an_end_keeps_the_spacing_from_it() {
        let knots = clamped_knots(3, &[0.12]);
        let dev = [0.0, 0.5, 0.0, 0.0];
        // A quarter of the span [0, 0.12] is 0.03, closer than 0.05.
        assert_eq!(new_knots(&knots, &[0.005, 0.01, 0.08, 0.9], &dev, 0.05, 1e-12), vec![0.05]);
        // The points lie in the last sixth of the span: between them there
        // is no place 0.05 from its end, but one 0.01 from it.
        let u = [0.1, 0.105, 0.115, 0.9];
        assert_eq!(new_knots(&knots, &u, &[0.0, 0.5, 0.0, 0.0], 0.01, 1e-12), vec![0.105]);
        assert_eq!(new_knots(&knots, &u, &[0.0, 0.5, 0.0, 0.0], 0.05, 1e-12), Vec::<f64>::new());
    }

    #[test]
    fn knots_go_to_the_worst_span() {
        let knots = open_uniform_knots(3, 5).unwrap();
        let u = [0.1, 0.2, 0.3, 0.6, 0.7, 0.9];
        let dev = [0.0, 0.0, 0.0, 0.5, 0.2, 0.0];
        assert_eq!(new_knots(&knots, &u, &dev, MIN_SPAN, 1e-12), vec![0.625]);
    }

    /// Mirror-image spans tied for the worst deviation each get a knot: a
    /// difference within the tie does not break it.
    #[test]
    fn tied_spans_each_get_a_knot() {
        let knots = clamped_knots(3, &[0.5]);
        let u = [0.1, 0.2, 0.3, 0.7, 0.8, 0.9];
        let dev = [0.0, 0.5, 0.0, 0.0, 0.5 + 1e-13, 0.0];
        assert_eq!(new_knots(&knots, &u, &dev, MIN_SPAN, 1e-12), vec![0.2, 0.8]);
        // Beyond the tie the worse span alone gets one.
        assert_eq!(new_knots(&knots, &u, &dev, MIN_SPAN, 1e-14), vec![0.8]);
    }

    /// A tie is a share of the deviations, the fits' resolution, not a
    /// share of the data's size: at a tight tolerance deviations of
    /// different places a few 1e-10 apart are not tied (with a tie of 1e-9
    /// of the size they were, 5% apart), while mirror-image trials, which
    /// differ by where their fits stopped, are.
    #[test]
    fn a_tie_is_a_share_of_the_deviation() {
        let tie = tie();
        // Two spans' worst deviations at 1e-8, 5.3e-10 apart: one knot, in
        // the worse span.
        let knots = clamped_knots(3, &[0.5]);
        let u = [0.1, 0.2, 0.3, 0.7, 0.8, 0.9];
        let dev = [0.0, 1.0063e-8, 0.0, 0.0, 1.0596e-8, 0.0];
        assert_eq!(new_knots(&knots, &u, &dev, MIN_SPAN, tie), vec![0.8]);
        // Two neighbouring points 3e-10 apart at 1e-8 are not one peak.
        let u = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9];
        let dev = [0.0, 0.0, 0.0, 1.0e-8, 1.03e-8, 0.0, 0.0, 0.0, 0.0];
        assert_eq!(new_knots(&clamped_knots(3, &[]), &u, &dev, MIN_SPAN, tie), vec![0.5]);
        // Trials of different sections 7.2e-10 apart at 2.1e-6 (3.4e-4 of
        // it) are not tied; mirror-image trials 3.3e-11 apart (2.4e-5) are.
        assert!(!tied(2.10922e-6, 2.10850e-6, tie));
        assert!(tied(1.391813457e-6, 1.391780343e-6, tie));
        // Removal: knots whose spans' worst deviations are 2.4e-10 apart at
        // 2.4e-7 are two groups.
        let knots = clamped_knots(3, &[0.25, 0.75]);
        let u = [0.1, 0.5, 0.9];
        let dev = [2.44494e-7, 0.0, 2.44732e-7];
        assert_eq!(removal_groups(&knots, 3, &u, &dev, tie), vec![vec![0.25], vec![0.75]]);
    }

    /// Neighbouring tied points are one peak, its knot at their middle; tied
    /// points with a lower one between them are two peaks, a knot each.
    #[test]
    fn tied_points_get_a_knot_per_peak() {
        let knots = clamped_knots(3, &[]);
        let u = [0.0, 0.2, 0.4, 0.45, 0.55, 0.6, 0.8, 1.0];
        let middle = [0.0, 0.1, 0.2, 0.5, 0.5, 0.2, 0.1, 0.0];
        assert_eq!(new_knots(&knots, &u, &middle, MIN_SPAN, 1e-12), vec![0.5]);
        let ends = [0.0, 0.5, 0.2, 0.1, 0.1, 0.2, 0.5, 0.0];
        assert_eq!(new_knots(&knots, &u, &ends, MIN_SPAN, 1e-12), vec![0.25, 0.75]);
        // Peaks closer than the smallest span are one knot, at their middle.
        let close = [0.0, 0.1, 0.5, 0.2, 0.2, 0.5, 0.1, 0.0];
        assert_eq!(new_knots(&knots, &u, &close, MIN_SPAN, 1e-12), vec![0.4, 0.6]);
        assert_eq!(new_knots(&knots, &u, &close, 0.25, 1e-12), vec![0.5]);
    }

    /// A point on a knot is in both spans the knot bounds.
    #[test]
    fn a_point_on_a_knot_is_in_both_spans() {
        let knots = clamped_knots(3, &[0.5]);
        let (_, members) = spans(&knots, &[0.0, 0.25, 0.5, 0.75, 1.0]);
        assert_eq!(members, vec![vec![0, 1, 2], vec![2, 3, 4]]);
        // Its deviation is that of both: both spans get a knot.
        let dev = [0.0, 0.1, 0.5, 0.1, 0.0];
        assert_eq!(new_knots(&knots, &[0.0, 0.25, 0.5, 0.75, 1.0], &dev, MIN_SPAN, 1e-12), vec![0.375, 0.625]);
    }

    /// Knots whose spans' worst deviations tie are removed together, the
    /// least useful first.
    #[test]
    fn tied_knots_are_removed_together() {
        let knots = clamped_knots(3, &[0.25, 0.5, 0.75]);
        let u = [0.1, 0.3, 0.45, 0.55, 0.7, 0.9];
        let dev = [0.4, 0.1, 0.1, 0.1, 0.1, 0.4 + 1e-13];
        assert_eq!(removal_groups(&knots, 3, &u, &dev, 1e-12), vec![vec![0.5], vec![0.25, 0.75]]);
        assert_eq!(removal_groups(&knots, 3, &u, &dev, 1e-14), vec![vec![0.5], vec![0.25], vec![0.75]]);
    }

    #[test]
    fn too_few_points_name_the_section_and_the_counts() {
        let arc = |n: usize, from: f64| -> Vec<Vec2> {
            (0..n).map(|i| Vec2::new((from + i as f64 / 10.0).cos(), (from + i as f64 / 10.0).sin())).collect()
        };
        let first = arc(30, 0.0);
        let second = arc(4, first.len() as f64 / 10.0 - 0.1);
        let sections = [first, second];
        let options = ToleranceOptions::default();
        let error = fit_to_tolerance(&sections, 1e-4, 5, &options, &mut crate::Silent).unwrap_err().to_string();
        assert!(error.starts_with("Section 2 has 4 points, too few for its end conditions: they need "), "{error}");
        let limited = ToleranceOptions { max_control_points: Some(5), ..Default::default() };
        let error = fit_to_tolerance(&sections[..1], 1e-4, 5, &limited, &mut crate::Silent).unwrap_err().to_string();
        assert!(error.starts_with("Section 1 needs "), "{error}");
        assert!(error.ends_with("more than the limit of 5."), "{error}");
    }

    /// A search the limit of control points stops says so, with the
    /// sections it holds back. (It said no knot span could be refined
    /// further.) One section holding both surfaces of NACA 0012, free
    /// knots, 1e-4: its two ends tie and take a knot each, 8 control points
    /// where the limit is 7; two sections, uniform knots, G3, 1e-5: both
    /// take an eighth.
    #[test]
    fn a_search_the_limit_stops_names_it() {
        let points: Vec<Vec2> = crate::airfoil::Naca4::new("0012", true).unwrap().rounded(61, 6);
        let g3 = crate::Continuity::All(crate::Junction { order: 3, geometric: true });
        for (sections, continuity, knot_placement, tolerance, limited) in [
            (vec![points.clone()], crate::Continuity::Each(vec![]), KnotPlacement::Free, 1e-4, "section 1: 8 of at most 7"),
            (
                vec![points[..61].to_vec(), points[60..].to_vec()],
                g3,
                KnotPlacement::Uniform,
                1e-5,
                "section 1: 8 of at most 7; section 2: 8 of at most 7",
            ),
        ] {
            let chain = ChainOptions { continuity, ..ToleranceOptions::default().chain };
            let options = ToleranceOptions { chain, knot_placement, max_control_points: Some(7), ..Default::default() };
            let result = fit_to_tolerance(&sections, tolerance, 5, &options, &mut crate::Silent).unwrap();
            assert!(!result.success);
            assert_eq!(
                result.message,
                format!("Tolerance not reached: the next refinement takes more control points than the limit allows ({limited}).")
            );
        }
    }

    /// A NACA 4-digit outline, its points rounded to 1e-6, cut at the nose.
    fn naca(code: &str, per_side: usize) -> Vec<Vec<Vec2>> {
        let points = crate::airfoil::Naca4::new(code, true).unwrap().rounded(per_side, 6);
        vec![points[..per_side].to_vec(), points[per_side - 1..].to_vec()]
    }

    /// A quarter circle with alternating noise of 1e-3: no smooth curve gets
    /// within 1e-4 of every point.
    fn noisy_quarter_circle() -> Vec<Vec<Vec2>> {
        let noisy = |i: usize| {
            let a = std::f64::consts::FRAC_PI_2 * i as f64 / 200.0;
            let r = 1.0 + if i % 2 == 0 { 1e-3 } else { -1e-3 };
            Vec2::new(r * a.cos(), r * a.sin())
        };
        vec![(0..201).map(noisy).collect()]
    }

    /// Uniform knots and geometric junctions of `order`, at the search's
    /// default smoothing.
    fn uniform(order: usize) -> ToleranceOptions {
        let continuity = crate::Continuity::All(crate::Junction { order, geometric: true });
        let chain = ChainOptions { continuity, ..ToleranceOptions::default().chain };
        ToleranceOptions { chain, knot_placement: KnotPlacement::Uniform, ..Default::default() }
    }

    /// The counts and largest deviation of every finished refit; stops the
    /// search at refit `stop_at`, or at the first evaluation after it.
    #[derive(Default)]
    struct Refits {
        seen: Vec<(Vec<usize>, f64)>,
        stop_at: Option<usize>,
        within: bool,
    }

    impl Refits {
        fn closest(&self) -> f64 {
            self.seen.iter().map(|r| r.1).fold(f64::INFINITY, f64::min)
        }
    }

    impl Observer for Refits {
        fn step(&mut self, _: &crate::Progress) -> bool {
            self.within && self.stop_at.is_some_and(|n| self.seen.len() >= n)
        }

        fn refit(&mut self, result: &FitResult, deviation: f64) -> bool {
            self.seen.push((result.num_control_points(), deviation));
            !self.within && self.stop_at.is_some_and(|n| self.seen.len() >= n)
        }
    }

    /// Whatever ends a search that misses (its rounds, the limit of control
    /// points), it ends on the closest of its fits, not on the last.
    #[test]
    fn a_search_that_misses_ends_with_its_closest_fit() {
        for (max_iterations, max_control_points, message) in [
            (15, None, "Tolerance not reached within max_iterations."),
            (
                200,
                Some(15),
                "Tolerance not reached: the next refinement takes more control points than the limit allows (section 1: 16 of at most 15).",
            ),
        ] {
            let options =
                ToleranceOptions { knot_placement: KnotPlacement::Uniform, max_iterations, max_control_points, ..Default::default() };
            let mut refits = Refits::default();
            let result = fit_to_tolerance(&noisy_quarter_circle(), 1e-4, 3, &options, &mut refits).unwrap();
            assert!(!result.success);
            assert_eq!(result.message, message);
            assert!(refits.seen.last().unwrap().1 > refits.closest(), "the last fit is not the closest: {:?}", refits.seen);
            assert_eq!(result.max_deviation, Some(refits.closest()));
            assert_eq!(Some(max_deviation(&chain_data(&noisy_quarter_circle()), &result)), result.max_deviation);
        }
    }

    /// A search stopped on its way up, by a refit or within one, ends on the
    /// closest of its finished fits, or nearer.
    #[test]
    fn a_stopped_search_ends_with_its_closest_fit() {
        let options = ToleranceOptions { knot_placement: KnotPlacement::Uniform, ..Default::default() };
        for (stop_at, within) in [(0, true), (1, false), (1, true), (12, false), (12, true)] {
            let mut refits = Refits { stop_at: Some(stop_at), within, ..Default::default() };
            let result = fit_to_tolerance(&noisy_quarter_circle(), 1e-4, 3, &options, &mut refits).unwrap();
            assert!(result.stopped && !result.success && result.message == STOPPED, "{stop_at}, {within}: {}", result.message);
            assert_eq!(refits.seen.len(), stop_at);
            assert!(result.max_deviation.unwrap() <= refits.closest(), "{stop_at}, {within}: {:?} of {:?}", result.max_deviation, refits.seen);
        }
    }

    /// A search stopped on its way down keeps the last fit it had accepted,
    /// which is within the tolerance.
    #[test]
    fn a_search_stopped_on_its_way_down_keeps_the_fit_it_had() {
        for knot_placement in [KnotPlacement::Uniform, KnotPlacement::Free] {
            let options = ToleranceOptions { knot_placement, initial_control_points: Some(12), ..uniform(2) };
            let sections = naca("2412", 41);
            for within in [false, true] {
                let mut refits = Refits { stop_at: Some(if within { 1 } else { 2 }), within, ..Default::default() };
                let result = fit_to_tolerance(&sections, 1e-4, 5, &options, &mut refits).unwrap();
                assert!(result.stopped && !result.success, "{knot_placement:?}, {within}: {}", result.message);
                let (counts, deviation) = refits.seen.last().unwrap();
                assert_eq!((&result.num_control_points(), result.max_deviation), (counts, Some(*deviation)));
                assert!(*deviation <= 1e-4);
            }
        }
    }

    /// Mirror-image sections whose joint step down misses the tolerance try
    /// a smaller one, as a single section does: from 10 control points each
    /// section steps to 9, the joint step of two to 7 misses, and 8 is tried
    /// next. (The search ended at 9 and 9.)
    #[test]
    fn a_missed_joint_step_halves_the_step() {
        let sections = naca("0012", 61);
        for initial_control_points in [None, Some(10)] {
            let options = ToleranceOptions { initial_control_points, ..uniform(3) };
            let result = fit_to_tolerance(&sections, 1e-5, 5, &options, &mut crate::Silent).unwrap();
            assert!(result.success, "{}", result.message);
            assert_eq!(result.num_control_points(), [8, 8], "from {initial_control_points:?}");
        }
    }

    /// Without `remove_knots` a search with free knots ends on the first fit
    /// within the tolerance; with it, it goes on to fewer control points.
    #[test]
    fn knots_are_removed_only_when_asked() {
        let sections = naca("2412", 41);
        let ends = [false, true].map(|remove_knots| {
            let options =
                ToleranceOptions { knot_placement: KnotPlacement::Free, initial_control_points: Some(12), remove_knots, ..uniform(2) };
            let mut refits = Refits::default();
            let result = fit_to_tolerance(&sections, 1e-4, 5, &options, &mut refits).unwrap();
            assert!(result.success, "{}", result.message);
            assert_eq!(refits.seen[0].0, [12, 12]);
            assert!(refits.seen[0].1 <= 1e-4);
            (refits.seen.len(), result.num_control_points().iter().sum::<usize>())
        });
        assert_eq!(ends[0], (1, 24));
        assert!(ends[1].0 > 1 && ends[1].1 < 24, "{ends:?}");
    }

    /// A start count is held between the fewest control points the end
    /// conditions allow and the limit.
    #[test]
    fn a_start_count_stays_within_the_limits() {
        let sections = naca("2412", 81);
        for (start, limit, first) in [(15, 10, 10), (1, 10, 6), (8, 10, 8)] {
            let options =
                ToleranceOptions { initial_control_points: Some(start), max_control_points: Some(limit), ..uniform(2) };
            let mut refits = Refits::default();
            let result = fit_to_tolerance(&sections, 1e-6, 5, &options, &mut refits).unwrap();
            assert!(!result.success);
            assert_eq!(refits.seen[0].0, [first, first], "from {start}");
            assert!(refits.seen.iter().all(|r| r.0.iter().all(|&n| n <= limit)), "from {start}: {:?}", refits.seen);
        }
        // Without a limit of its own, a section's points are its limit.
        let few = naca("2412", 9);
        let options = ToleranceOptions { initial_control_points: Some(30), max_iterations: 1, ..uniform(2) };
        let mut refits = Refits::default();
        fit_to_tolerance(&few, 1e-9, 5, &options, &mut refits).unwrap();
        assert_eq!(refits.seen[0].0, [8, 8]);
    }

    /// Free knots go on where a bad span is too narrow to split or a knot's
    /// place is too near a span's end. (Both searches ended with 7 and 7
    /// control points, 5.98e-5 and 4.55e-5 off the points: "no knot span can
    /// be refined further".)
    #[test]
    fn free_knots_are_inserted_while_a_span_can_be_split() {
        for code in ["2412", "4415"] {
            let options = ToleranceOptions { knot_placement: KnotPlacement::Free, min_knot_gap: 0.2, ..uniform(2) };
            let result = fit_to_tolerance(&naca(code, 21), 3e-5, 5, &options, &mut crate::Silent).unwrap();
            assert!(result.success, "{code}: {:?}, {}", result.max_deviation, result.message);
        }
    }

    /// A joint step that misses the tolerance is a miss of every section in
    /// it, and the best of the other steps that hold is kept.
    #[test]
    fn a_missed_joint_step_leaves_the_other_steps() {
        let sections = naca("0012", 41);
        let options = uniform(1);
        let setup = Setup { sections: &sections, degree: 5, options: &options.chain, max_nfev: None, min_knot_gap: 0.05 };
        let u = crate::chain::initial_chain_parameters(&sections);
        let from = setup.refit(vec![open_uniform_knots(5, 9).unwrap(); 2], &u, None, false, &mut crate::Silent).unwrap();
        // The deviation after a step alone, or after both sections' steps.
        let step = |s: usize, knot: f64| (s, clamped_knots(5, &[knot]));
        let deviation = |steps: &[(usize, Vec<f64>)]| {
            let mut knots = from.knots.clone();
            for (s, k) in steps {
                knots[*s].clone_from(k);
            }
            let fit = setup.refit(knots, &from.parameters, Some(&from.theta), false, &mut crate::Silent).unwrap();
            max_deviation(&chain_data(&sections), &fit)
        };
        // Mirror-image steps, tied, whose joint step is farther off the
        // points than another step alone.
        let (first, second, other) = (step(0, 0.6), step(1, 0.4), step(0, 0.49));
        let (alone, joint) = (deviation(std::slice::from_ref(&other)), deviation(&[first.clone(), second.clone()]));
        assert!(deviation(std::slice::from_ref(&first)) < alone && alone < joint);
        let tolerance = 0.5 * (alone + joint);
        let steps = vec![first, second, other.clone()];
        let round = step_down(&setup, &from, steps, false, tolerance, &mut crate::Silent).unwrap();
        let Round::Tried { missed, kept: Some((fit, kept, sections)) } = round else { panic!("a step holds") };
        assert_eq!((missed, sections, kept), (vec![0, 1], vec![0], alone));
        assert_eq!(fit.knots[0], other.1);
    }

    /// The search refuses the settings `fit` refuses, in the same words.
    #[test]
    fn the_search_checks_the_settings_as_fit_does() {
        let sections = naca("2412", 21);
        let chain = |smoothing: f64, regularization: f64| ChainOptions { smoothing, regularization, ..Default::default() };
        for (chain, max_nfev, min_knot_gap) in [
            (chain(-1.0, 1e-12), None, 0.05),
            (chain(f64::INFINITY, 1e-12), None, 0.05),
            (chain(0.0, -1.0), None, 0.05),
            (chain(0.0, f64::NAN), None, 0.05),
            (chain(0.0, 1e-12), Some(0), 0.05),
            (chain(0.0, 1e-12), None, -0.1),
        ] {
            let options = crate::FitOptions { chain: chain.clone(), max_nfev, min_knot_gap, ..Default::default() };
            let refused = crate::fit(&sections, &[8, 8], 5, &options, &mut crate::Silent).unwrap_err();
            let options = ToleranceOptions { chain, max_nfev, min_knot_gap, ..Default::default() };
            assert_eq!(fit_to_tolerance(&sections, 1e-4, 5, &options, &mut crate::Silent).unwrap_err(), refused);
        }
    }

    /// The control-point counts of every refit.
    struct Counts(Vec<usize>);

    impl Observer for Counts {
        fn refit(&mut self, result: &FitResult, _: f64) -> bool {
            self.0.push(result.num_control_points().iter().sum());
            false
        }
    }

    #[test]
    fn the_search_adds_one_control_point_a_round_whatever_the_tolerance() {
        let points = crate::airfoil::Naca4::new("2412", true).unwrap().points(60);
        let options = ToleranceOptions { knot_placement: KnotPlacement::Uniform, ..Default::default() };
        let mut ends = Vec::new();
        for tolerance in [1e-3, 3e-4, 1e-4] {
            let mut counts = Counts(Vec::new());
            let result = fit_to_tolerance(std::slice::from_ref(&points), tolerance, 5, &options, &mut counts).unwrap();
            assert!(result.success, "{tolerance}: {}", result.message);
            // Up one at a time until the tolerance is met, then down.
            let top = counts.0.iter().position(|&c| c == *counts.0.iter().max().unwrap()).unwrap();
            assert!(counts.0[..=top].windows(2).all(|w| w[1] == w[0] + 1), "{tolerance}: {:?}", counts.0);
            ends.push((counts.0[..=top].to_vec(), result.num_control_points()[0]));
        }
        // With one section the fits on the way up do not depend on the
        // tolerance, only where they stop: a tighter one goes on from where
        // a looser one stopped. (With several it also decides which of them
        // are refined.)
        for pair in ends.windows(2) {
            let ((loose, loose_end), (tight, tight_end)) = (&pair[0], &pair[1]);
            assert_eq!(loose[..], tight[..loose.len()]);
            assert!(loose_end <= tight_end, "{loose_end} > {tight_end}");
        }
    }

    #[test]
    fn a_span_narrower_than_twice_the_spacing_is_too_narrow() {
        let knots = clamped_knots(3, &[0.5, 0.515]);
        let u = [0.1, 0.505, 0.51, 0.9];
        // The worst point is in [0.5, 0.515], 0.015 wide: too narrow at 0.01.
        let dev = [0.0, 0.5, 0.2, 0.0];
        assert!(too_narrow(&knots, &u, &dev, 0.1, 0.01));
        assert!(!too_narrow(&knots, &u, &dev, 0.1, 0.005));
        // Within the tolerance it does not matter how narrow the span is.
        assert!(!too_narrow(&knots, &u, &dev, 0.6, 0.01));
    }
}
