//! Free knots and the tolerance search.
//!
//! Every procedure here is a sequence of one kind of fit: the single
//! optimization of [`solve_problem`](crate::fitting) or, with free knots,
//! of [`solve_free_knots`], whose unknowns include the interior knot
//! positions. Nothing runs between or after those fits. The tolerance search
//! starts from the fewest control points the end conditions allow and, in
//! rounds, refines every section beyond the tolerance, refitting
//! warm-started: uniform knots take one control point more, free knots a
//! knot at each peak of the tied worst deviations, in the worst span or the
//! spans tied for it (neighbouring tied points are one peak, so a span can
//! take more than one). Once the tolerance is met it removes the control
//! points that are not needed, in rounds from one common fit, so that no
//! section goes first.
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
//! warm-started fit at 9 and 9 control points is 1.22e-6 off the points on
//! the first-listed surface and 6.79e-7 on the other, so the search ends at
//! 9 and 7, the 9 on whichever surface was listed first.

use nalgebra::{DMatrix, DVector};

use crate::basis::{clamped_knots, distinct, interior_knots, num_control_points, open_uniform_knots};
use crate::chain::{chain_data, chain_deviations, groups, Parameters};
use crate::constraints::minimum_control_points;
use crate::fitting::{
    reduced_jacobian, reduced_normal_equations, result_from_problem, solve_problem, start_parameters, validate_min_knot_gap,
    validate_sections, ChainOptions, FitResult, KnotPlacement, LM_TOLERANCE, MIN_KNOT_GAP,
};
use crate::lm::{levenberg_marquardt, Model, Stopped};
use crate::problem::VarProProblem;
use crate::reparam::{inverse_softplus, sigmoid, softplus, Blocks};
use crate::{bail, Observer, Progress, Result, Vec2, STOPPED};

/// Smallest knot span an insertion of uniform knots may create.
const MIN_SPAN: f64 = 1e-4;

/// What every fit of one procedure shares: the data, degree, constraints,
/// budget and the knot setting.
#[derive(Clone, Copy)]
pub(crate) struct Setup<'a> {
    pub sections: &'a [Vec<Vec2>],
    pub degree: usize,
    pub options: &'a ChainOptions,
    /// Residual evaluations per fit.
    pub max_nfev: Option<usize>,
    /// Smallest spacing of free knots, as a fraction of a section.
    pub min_knot_gap: f64,
}

impl Setup<'_> {
    /// The one fit every procedure repeats: from `(u, θ)` (the problem's
    /// initial θ when `None` or of another length), with `free` knots among
    /// the unknowns or the knots kept.
    pub(crate) fn refit(
        &self,
        knots: Vec<Vec<f64>>,
        u: &[f64],
        theta: Option<&[f64]>,
        free: bool,
        observer: &mut dyn Observer,
    ) -> Result<FitResult> {
        let problem = self.options.problem(self.sections, knots.clone(), self.degree)?;
        let theta = theta.filter(|t| t.len() == problem.num_params()).map_or_else(|| problem.theta.clone(), <[f64]>::to_vec);
        if free {
            solve_free_knots(self.sections, knots, self.degree, self.options, u, &theta, self.max_nfev, self.min_knot_gap, observer)
        } else {
            Ok(solve_problem(&problem, u, &theta, self.max_nfev, observer))
        }
    }
}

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
/// the worst deviation among those holding a point beyond `tol` that can be
/// split (two points or more, no new span closer than `min_span`).
///
/// A tie is a tie: mirror-image spans of a symmetric outline both get
/// knots, where taking one would favour the end the points were listed
/// from. Within a span a knot goes to each worst point, and where several
/// tie, to each of them that is a peak of its own: neighbouring tied points
/// are one peak, whose knot is at their middle (on a symmetric span its
/// axis), while tied points with lower ones between them are apart, and a
/// knot at their middle would be at neither (the two ends of a symmetric
/// outline in one section). Each knot is kept a quarter of the span from its
/// ends and between two of its points, and knots closer than `min_span`
/// are one, at their middle.
fn new_knots(knots: &[f64], u: &[f64], dev: &[f64], tol: f64, min_span: f64, tie: f64) -> Vec<f64> {
    let (breaks, members) = spans(knots, u);
    let mut new: Vec<(f64, Vec<f64>)> = Vec::new();
    for (i, inside) in members.iter().enumerate() {
        let worst = inside.iter().map(|&k| dev[k]).fold(f64::NEG_INFINITY, f64::max);
        if worst <= tol {
            continue;
        }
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
        let mut at: Vec<f64> = peaks
            .iter()
            .map(|run| {
                let v = (run.iter().sum::<f64>() / run.len() as f64).clamp(a + 0.25 * (b - a), b - 0.25 * (b - a));
                if ts.iter().any(|&t| t < v) && ts.iter().any(|&t| t > v) {
                    v
                } else {
                    median(&ts)
                }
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
        let span: Vec<f64> = merged
            .iter()
            .map(|close| close.iter().sum::<f64>() / close.len() as f64)
            .filter(|&v| v - a >= min_span && b - v >= min_span)
            .collect();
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

/// The trials, of those given as `(deviation, trial)`, tied for the
/// smallest deviation.
fn best_tied<T>(trials: Vec<(f64, T)>, tie: f64) -> Vec<T> {
    let best = trials.iter().map(|t| t.0).fold(f64::INFINITY, f64::min);
    trials.into_iter().filter(|t| tied(t.0, best, tie)).map(|t| t.1).collect()
}

fn median(values: &[f64]) -> f64 {
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        0.5 * (v[n / 2 - 1] + v[n / 2])
    }
}

fn max_deviation(data: &[Vec2], result: &FitResult) -> f64 {
    chain_deviations(data, &result.curves()).into_iter().fold(f64::NEG_INFINITY, f64::max)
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

/// Gaps of `[0, interior, 1]`.
fn gaps(interior: &[f64]) -> Vec<f64> {
    let mut points = vec![0.0];
    points.extend_from_slice(interior);
    points.push(1.0);
    points.windows(2).map(|w| w[1] - w[0]).collect()
}

/// The interior knots of a chain as unconstrained unknowns.
///
/// Knots stay ordered with a minimum spacing through a normalized softplus
/// gap parameterization: gap `i` of a section is `floor_i + (1 - Σfloor)
/// softplus(ξ_i) / Σsoftplus(ξ)`, so the floor holds in the knots. A
/// span's floor is the section's closest spacing of the data parameters (or
/// the minimum knot gap, if larger), or just under the span's starting
/// length if that is shorter: knots packed closer than any two points leave
/// spans without data where the curve can wobble unseen. Sections with a
/// repeated interior knot keep their knots.
struct KnotGaps {
    degree: usize,
    /// Per section: the gap floors, or `None` for a section that keeps its knots.
    floors: Vec<Option<Vec<f64>>>,
    fixed: Vec<Vec<f64>>,
}

impl KnotGaps {
    fn new(sections: &[Vec<Vec2>], knots: &[Vec<f64>], degree: usize, parameters: &[f64], min_knot_gap: f64) -> Self {
        let floors = groups(parameters, sections.len())
            .into_iter()
            .zip(knots)
            .map(|((_, local), k)| {
                let inner = interior_knots(k, degree);
                if inner.is_empty() || !inner.windows(2).all(|w| w[1] > w[0]) {
                    return None;
                }
                let mut ts = vec![0.0];
                ts.extend(local);
                ts.push(1.0);
                ts.sort_by(f64::total_cmp);
                ts.dedup();
                let closest = ts.windows(2).map(|w| w[1] - w[0]).fold(f64::INFINITY, f64::min);
                let floor: Vec<f64> = gaps(inner).iter().map(|g| closest.max(min_knot_gap).min(0.999 * g)).collect();
                let factor = (0.5 / floor.iter().sum::<f64>()).min(1.0);
                Some(floor.into_iter().map(|f| f * factor).collect())
            })
            .collect();
        KnotGaps { degree, floors, fixed: knots.to_vec() }
    }

    /// Number of unknowns.
    fn count(&self) -> usize {
        self.floors.iter().flatten().map(Vec::len).sum()
    }

    /// The unknowns of the starting knots.
    fn start(&self) -> Vec<f64> {
        let mut xi = Vec::new();
        for (k, floor) in self.fixed.iter().zip(&self.floors) {
            if let Some(floor) = floor {
                for (gap, f) in gaps(interior_knots(k, self.degree)).iter().zip(floor) {
                    xi.push(inverse_softplus((gap - f).max(1e-12)));
                }
            }
        }
        xi
    }

    /// The knot vectors of unknowns `xi`.
    fn knots(&self, xi: &[f64]) -> Vec<Vec<f64>> {
        let mut offset = 0;
        self.floors
            .iter()
            .zip(&self.fixed)
            .map(|(floor, fixed)| match floor {
                None => fixed.clone(),
                Some(floor) => {
                    let free: Vec<f64> = (0..floor.len()).map(|i| softplus(xi[offset + i])).collect();
                    offset += floor.len();
                    let (free_sum, floor_sum) = (free.iter().sum::<f64>(), floor.iter().sum::<f64>());
                    let mut sum = 0.0;
                    let interior: Vec<f64> = floor[..floor.len() - 1]
                        .iter()
                        .zip(&free)
                        .map(|(f, s)| {
                            sum += f + (1.0 - floor_sum) * s / free_sum;
                            sum
                        })
                        .collect();
                    clamped_knots(self.degree, &interior)
                }
            })
            .collect()
    }

    /// `∂t/∂ξ`: the interior knots of the free sections (rows, section after
    /// section) by the unknowns. With `s_j = softplus(ξ_j)`, `S = Σ s`,
    /// `F = Σ floor` and knot `i` the sum of the gaps up to it,
    /// `∂t_i/∂ξ_l = (1 - F) σ(ξ_l) ([l ≤ i] / S - Σ_{j≤i} s_j / S²)`.
    fn derivatives(&self, xi: &[f64]) -> DMatrix<f64> {
        let rows: usize = self.floors.iter().flatten().map(|f| f.len() - 1).sum();
        let mut out = DMatrix::zeros(rows, xi.len());
        let (mut row, mut offset) = (0, 0);
        for floor in self.floors.iter().flatten() {
            let x = &xi[offset..offset + floor.len()];
            let free: Vec<f64> = x.iter().map(|&v| softplus(v)).collect();
            let (free_sum, room) = (free.iter().sum::<f64>(), 1.0 - floor.iter().sum::<f64>());
            let mut before = 0.0;
            for i in 0..floor.len() - 1 {
                before += free[i];
                for (l, &v) in x.iter().enumerate() {
                    let share = if l <= i { 1.0 / free_sum } else { 0.0 };
                    out[(row + i, offset + l)] = room * sigmoid(v) * (share - before / (free_sum * free_sum));
                }
            }
            row += floor.len() - 1;
            offset += floor.len();
        }
        out
    }
}

/// The reduced residual over `[η, θ, ξ]` with knot gaps `ξ`.
struct FreeKnots<'a> {
    sections: &'a [Vec<Vec2>],
    options: &'a ChainOptions,
    gaps: KnotGaps,
    blocks: Blocks,
    n_eta: usize,
    n_theta: usize,
    cached: Option<(Vec<f64>, VarProProblem)>,
    observer: &'a mut dyn Observer,
    nfev: usize,
    /// Lowest-cost point evaluated: the result if the observer stops the fit.
    best: Option<(f64, DVector<f64>)>,
}

impl FreeKnots<'_> {
    fn split<'x>(&self, x: &'x DVector<f64>) -> (&'x [f64], &'x [f64], &'x [f64]) {
        let s = x.as_slice();
        (&s[..self.n_eta], &s[self.n_eta..self.n_eta + self.n_theta], &s[self.n_eta + self.n_theta..])
    }

    fn build(&self, xi: &[f64]) -> Result<VarProProblem> {
        self.options.problem(self.sections, self.gaps.knots(xi), self.gaps.degree)
    }

    /// `∂r/∂ξ`, exact: the problem's [`knot_jacobian`] times `∂t/∂ξ`.
    ///
    /// [`knot_jacobian`]: VarProProblem::knot_jacobian
    fn knot_columns(&mut self, x: &DVector<f64>) -> DMatrix<f64> {
        let (eta, theta, xi) = self.split(x);
        let (theta, xi) = (theta.to_vec(), xi.to_vec());
        let u = self.blocks.parameters(eta);
        let free: Vec<bool> = self.gaps.floors.iter().map(Option::is_some).collect();
        let chain = self.gaps.derivatives(&xi);
        self.problem(&xi).knot_jacobian(&u, &theta, &free) * chain
    }

    fn problem(&mut self, xi: &[f64]) -> &VarProProblem {
        if self.cached.as_ref().is_none_or(|(k, _)| k != xi) {
            let problem = self.build(xi).expect("knots of the gap parameterization are valid");
            self.cached = Some((xi.to_vec(), problem));
        }
        &self.cached.as_ref().unwrap().1
    }
}

impl Model for FreeKnots<'_> {
    fn residual(&mut self, x: &DVector<f64>) -> Result<DVector<f64>, Stopped> {
        let (eta, theta, xi) = self.split(x);
        let (eta, theta, xi) = (eta.to_vec(), theta.to_vec(), xi.to_vec());
        let u = self.blocks.parameters(&eta);
        let problem = self.problem(&xi);
        let (r, p, rms) = problem.residual(&u, &theta);
        let control_points = problem.split_control_points(&p);
        let knots = problem.knots.clone();
        self.nfev += 1;
        let cost = r.norm_squared();
        if self.best.as_ref().is_none_or(|(c, _)| cost < *c) {
            self.best = Some((cost, x.clone()));
        }
        if self.observer.step(&Progress { control_points: &control_points, rms, knots: &knots, parameters: &u }) {
            return Err(Stopped);
        }
        Ok(r)
    }

    fn jacobian(&mut self, x: &DVector<f64>) -> Result<DMatrix<f64>, Stopped> {
        let (eta, theta, xi) = self.split(x);
        let (eta, theta, xi) = (eta.to_vec(), theta.to_vec(), xi.to_vec());
        let knots = self.knot_columns(x);
        let exact = reduced_jacobian(self.problem(&xi), &eta, &theta);
        let mut j = DMatrix::zeros(exact.nrows(), x.len());
        j.view_mut((0, 0), exact.shape()).copy_from(&exact);
        j.columns_mut(self.n_eta + self.n_theta, xi.len()).copy_from(&knots);
        Ok(j)
    }

    fn normal_equations(&mut self, x: &DVector<f64>, r: &DVector<f64>) -> Result<(DMatrix<f64>, DVector<f64>), Stopped> {
        let (eta, theta, xi) = self.split(x);
        let (eta, theta, xi) = (eta.to_vec(), theta.to_vec(), xi.to_vec());
        let knots = self.knot_columns(x);
        Ok(reduced_normal_equations(self.problem(&xi), &eta, &theta, r, Some(&knots)))
    }
}

/// Levenberg-Marquardt with the interior knots among the unknowns.
///
/// The same solve as the fixed-knot fit, from the same start, with the knot
/// positions (at fixed counts) optimized together with the data parameters
/// and the junction shape parameters: one loop from the first step to
/// convergence. Every column of the Jacobian is exact, the knots' too
/// ([`VarProProblem::knot_jacobian`]). A chain without a movable knot is
/// solved with its knots kept.
#[allow(clippy::too_many_arguments)]
pub fn solve_free_knots(
    sections: &[Vec<Vec2>],
    knots: Vec<Vec<f64>>,
    degree: usize,
    options: &ChainOptions,
    u0: &[f64],
    theta0: &[f64],
    max_nfev: Option<usize>,
    min_knot_gap: f64,
    observer: &mut dyn Observer,
) -> Result<FitResult> {
    let gaps = KnotGaps::new(sections, &knots, degree, u0, min_knot_gap);
    if gaps.count() == 0 {
        let problem = options.problem(sections, knots, degree)?;
        return Ok(solve_problem(&problem, u0, theta0, max_nfev, observer));
    }
    let blocks = Blocks::new(sections);
    let eta0 = blocks.eta(u0);
    let n_eta = eta0.len();
    let x0 = DVector::from_iterator(n_eta + theta0.len() + gaps.count(), eta0.into_iter().chain(theta0.iter().copied()).chain(gaps.start()));
    let mut model =
        FreeKnots { sections, options, gaps, blocks, n_eta, n_theta: theta0.len(), cached: None, observer, nfev: 0, best: None };
    let (x, success, message, stopped) = match levenberg_marquardt(&mut model, x0, max_nfev, LM_TOLERANCE) {
        Ok(s) => (s.x, s.status.success(), s.status.message(), false),
        Err(Stopped) => (model.best.clone().unwrap().1, false, STOPPED, true),
    };
    let (eta, theta, xi) = model.split(&x);
    let problem = model.build(xi)?;
    let u = model.blocks.parameters(eta);
    let result = result_from_problem(&problem, &u, theta, model.nfev, success, message);
    Ok(if stopped { result.stop() } else { result })
}

/// Settings of [`fit_to_tolerance`].
#[derive(Debug, Clone, PartialEq)]
pub struct ToleranceOptions {
    /// By default with a smoothing of 5e-16, ten thousand times weaker than
    /// a fixed-count fit's: the search is after the fewest control points.
    pub chain: ChainOptions,
    /// Start from this many control points per section (raised to the
    /// fewest the end conditions allow) instead of the fewest.
    pub initial_control_points: Option<usize>,
    pub initial_parameters: Option<Parameters>,
    /// Upper limit of control points per section.
    pub max_control_points: Option<usize>,
    /// Remove knots that are not needed once the tolerance is met.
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

/// Wraps an observer and remembers whether a step asked to stop.
struct Steps<'a> {
    inner: &'a mut dyn Observer,
    stopped: bool,
}

impl Observer for Steps<'_> {
    fn step(&mut self, progress: &Progress) -> bool {
        let stop = self.inner.step(progress);
        self.stopped |= stop;
        stop
    }
}

/// Fits a chain with few control points so every point lies within
/// `tolerance` of it.
///
/// The observer's `step` sees every residual evaluation of every refit, its
/// `refit` every finished refit with its maximum deviation; either stops the
/// search. The result carries `max_deviation`; `success` is false when the
/// tolerance could not be met.
pub fn fit_to_tolerance(
    sections: &[Vec<Vec2>],
    tolerance: f64,
    degree: usize,
    options: &ToleranceOptions,
    observer: &mut dyn Observer,
) -> Result<FitResult> {
    if !tolerance.is_finite() || tolerance <= 0.0 {
        bail!("Tolerance must be positive.");
    }
    validate_min_knot_gap(options.min_knot_gap)?;
    if options.max_iterations < 1 {
        bail!("max_iterations must be at least 1.");
    }
    validate_sections(sections)?;
    let chain = &options.chain;
    let uniform = options.knot_placement == KnotPlacement::Uniform;
    let num_sections = sections.len();
    let need = minimum_control_points(&chain.orders(num_sections)?, degree);
    let mut knots: Vec<Vec<f64>> =
        need.iter().map(|&n| open_uniform_knots(degree, options.initial_control_points.map_or(n, |c| c.max(n)))).collect::<Result<_>>()?;
    let limits: Vec<usize> = sections.iter().map(|s| (s.len() - 1).min(options.max_control_points.unwrap_or(s.len()))).collect();
    // Name the section and the counts, so the user sees what to change.
    if let Some((s, (&n, &limit))) = need.iter().zip(&limits).enumerate().find(|(_, (n, l))| n > l) {
        let points = sections[s].len();
        if limit == points - 1 {
            bail!(
                "Section {} has {points} points, too few for its end conditions: they need {n} control points, so at least {} points.",
                s + 1,
                n + 1
            );
        }
        bail!("Section {} needs {n} control points for its end conditions, more than the limit of {limit}.", s + 1);
    }
    let mut u = start_parameters(options.initial_parameters.as_ref(), sections)?;
    let start_u = u.clone();
    let data = chain_data(sections);
    let tie = tie();
    let mut theta: Option<Vec<f64>> = None;
    let min_span = if uniform { MIN_SPAN } else { MIN_SPAN.max(options.min_knot_gap) };
    let setup = Setup { sections, degree, options: chain, max_nfev: options.max_nfev, min_knot_gap: options.min_knot_gap };
    let mut steps = Steps { inner: observer, stopped: false };

    let finish = |mut result: FitResult, deviation: f64, success: bool, message: String| {
        result.max_deviation = Some(deviation);
        result.success = success;
        result.stopped = message == STOPPED;
        result.message = message;
        Ok(result)
    };
    let stopped = |result: FitResult, deviation: f64| finish(result, deviation, false, STOPPED.to_string());
    let done = |result: FitResult, deviation: f64| {
        finish(result, deviation, true, format!("Within tolerance {}.", crate::numfmt::general6(tolerance)))
    };

    let mut met = None;
    // The closest fit so far: its largest deviation and the fit. There is
    // no rule that stops a search whose deviation stays level: it stays
    // level for many control points and then drops, so such a rule stopped
    // searches that would have met the tolerance.
    let mut closest: Option<(f64, FitResult)> = None;
    for _ in 0..options.max_iterations {
        let mut fitted = setup.refit(knots.clone(), &u, theta.as_deref(), !uniform, &mut steps)?;
        let mut devs = chain_deviations(&data, &fitted.curves());
        let mut deviation = devs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        // A warm start that is no closer than the closest fit so far may be
        // held by its parameters: fit uniform knots from the start
        // parameters too and keep the closer one.
        if uniform && !fitted.stopped && closest.as_ref().is_some_and(|c| deviation >= c.0) && u != start_u {
            let fresh = setup.refit(knots.clone(), &start_u, None, false, &mut steps)?;
            let fresh_devs = chain_deviations(&data, &fresh.curves());
            let fresh_deviation = fresh_devs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            if fresh.stopped || fresh_deviation < deviation {
                (fitted, devs, deviation) = (fresh, fresh_devs, fresh_deviation);
            }
        }
        u = fitted.parameters.clone();
        theta = Some(fitted.theta.clone());
        knots = fitted.knots.clone();
        if fitted.stopped || steps.inner.refit(&fitted, deviation) {
            return stopped(fitted, deviation);
        }
        if deviation <= tolerance {
            met = Some((fitted, deviation));
            break;
        }
        if closest.as_ref().is_none_or(|c| deviation < c.0) {
            closest = Some((deviation, fitted.clone()));
        }
        let mut inserted = false;
        let mut narrow = false;
        // The sections whose next step the limit holds back, each with the
        // control points the step takes and the limit.
        let mut limited: Vec<(usize, usize, usize)> = Vec::new();
        for (s, (rows, local)) in groups(&u, num_sections).into_iter().enumerate() {
            let dev: Vec<f64> = rows.iter().map(|&i| devs[i]).collect();
            if dev.iter().copied().fold(0.0, f64::max) <= tolerance {
                continue;
            }
            let count = num_control_points(&knots[s], degree);
            let room = limits[s] as i64 - count as i64;
            // One control point a round, or with free knots a knot at each
            // peak of the tied worst deviations, in the worst span or the
            // spans tied for it (neighbouring tied points are one peak, and a
            // span can hold more than one): the fits then do not depend on
            // the tolerance, which only says where the search stops, so a
            // looser tolerance never ends with more control points than a
            // tighter one. Tied knots that do not all fit under the limit are
            // not inserted, as taking some would pick them by their place.
            let new = new_knots(&knots[s], &local, &dev, tolerance, min_span, tie);
            narrow |= room > 0 && new.is_empty() && too_narrow(&knots[s], &local, &dev, tolerance, min_span);
            let step = if uniform { 1 } else { new.len() };
            if step > 0 && step as i64 > room {
                limited.push((s, count + step, limits[s]));
            }
            if uniform && room > 0 {
                knots[s] = open_uniform_knots(degree, count + 1)?;
                inserted = true;
            } else if !uniform && !new.is_empty() && new.len() as i64 <= room {
                knots[s] = with_knots(&knots[s], degree, &new);
                inserted = true;
            }
        }
        // Uniform knots are respaced every round, so only the parameters
        // carry over: take those of the closest fit so far, as a poor fit's
        // parameters hold every later fit near its poor shape.
        if uniform {
            u.clone_from(&closest.as_ref().expect("set above").1.parameters);
        }
        if !inserted {
            // Name the setting that stopped the search, so the user sees what
            // to change: the limit of control points, which every section
            // held back reaches, or the knot spacing, down to which free knots
            // crowd where the curve is hard to fit.
            let message = if !limited.is_empty() {
                let sections: Vec<String> =
                    limited.iter().map(|(s, n, limit)| format!("section {}: {n} of at most {limit}", s + 1)).collect();
                format!(
                    "Tolerance not reached: the next refinement takes more control points than the limit allows ({}).",
                    sections.join("; ")
                )
            } else if !uniform && narrow && options.min_knot_gap > MIN_SPAN {
                format!(
                    "Tolerance not reached: the worst knot spans are as narrow as the knot spacing {} allows.",
                    crate::numfmt::general6(options.min_knot_gap)
                )
            } else {
                "Tolerance not reached: no knot span can be refined further.".into()
            };
            return finish(fitted, deviation, false, message);
        }
    }
    let Some((mut result, mut deviation)) = met else {
        // The rounds ran out: the closest fit.
        let (deviation, result) = closest.expect("at least one round");
        return finish(result, deviation, false, "Tolerance not reached within max_iterations.".into());
    };

    if uniform {
        // Fewer control points, in rounds from one common fit: every section
        // tries a step down from it and the trial of least deviation within
        // the tolerance is kept, so no section goes first and spends the
        // others' share of the tolerance. Trials tied with it (mirror-image
        // sections) are taken together, in one refit; if that misses the
        // tolerance the search ends there, as keeping one of them would
        // favour a section by its place in the list. A section steps 1, 2,
        // 4, ... fewer while its trials hold, then halves the gap to the
        // count that failed: a search that grew one at a time needs a step or
        // two; one that met the tolerance at a high start count gets down in
        // a few rounds instead of one per control point.
        let (mut low, mut step, mut halving) = (need.clone(), vec![1; num_sections], vec![false; num_sections]);
        loop {
            let counts = result.num_control_points();
            let active: Vec<usize> = (0..num_sections).filter(|&s| counts[s] > low[s]).collect();
            if active.is_empty() {
                break;
            }
            let mut passed = Vec::new();
            for s in active {
                let target = if halving[s] { (low[s] + counts[s]) / 2 } else { counts[s].saturating_sub(step[s]).max(low[s]) };
                let mut trial_knots = result.knots.clone();
                trial_knots[s] = open_uniform_knots(degree, target)?;
                let trial = setup.refit(trial_knots, &result.parameters, Some(&result.theta), false, &mut steps)?;
                if trial.stopped {
                    return stopped(result, deviation);
                }
                let trial_deviation = max_deviation(&data, &trial);
                if trial_deviation > tolerance {
                    (low[s], halving[s]) = (target + 1, true);
                } else {
                    passed.push((trial_deviation, (s, target, trial, trial_deviation)));
                }
            }
            let mut kept = best_tied(passed, tie);
            let moved: Vec<usize> = kept.iter().map(|k| k.0).collect();
            let (trial, trial_deviation) = match kept.len() {
                0 => continue,
                1 => kept.pop().map(|(_, _, trial, d)| (trial, d)).expect("one trial"),
                _ => {
                    let mut joint_knots = result.knots.clone();
                    for &(s, target, ..) in &kept {
                        joint_knots[s] = open_uniform_knots(degree, target)?;
                    }
                    let joint = setup.refit(joint_knots, &result.parameters, Some(&result.theta), false, &mut steps)?;
                    if joint.stopped {
                        return stopped(result, deviation);
                    }
                    let joint_deviation = max_deviation(&data, &joint);
                    if joint_deviation > tolerance {
                        break;
                    }
                    (joint, joint_deviation)
                }
            };
            for s in moved {
                if !halving[s] {
                    step[s] *= 2;
                }
            }
            result = trial;
            deviation = trial_deviation;
            if steps.inner.refit(&result, deviation) {
                return stopped(result, deviation);
            }
        }
        return done(result, deviation);
    }
    if options.remove_knots {
        // Fewer knots, in rounds from one common fit as with uniform knots:
        // every section offers its least useful knots (a tied group
        // together), the trial of least deviation within the tolerance is
        // kept, trials tied with it are taken together, and if that misses
        // the tolerance the search ends there. Where no section's least
        // useful knots can go, every section offers its next ones, until a
        // trial holds or no knot is left to try.
        'rounds: loop {
            let devs = chain_deviations(&data, &result.curves());
            let counts = result.num_control_points();
            let offers: Vec<Vec<Vec<f64>>> = groups(&result.parameters, num_sections)
                .into_iter()
                .enumerate()
                .map(|(s, (rows, local))| {
                    let dev: Vec<f64> = rows.iter().map(|&i| devs[i]).collect();
                    let spare = counts[s].saturating_sub(need[s]);
                    removal_groups(&result.knots[s], degree, &local, &dev, tie).into_iter().filter(|g| g.len() <= spare).collect()
                })
                .collect();
            let mut passed = Vec::new();
            for rank in 0.. {
                let offered: Vec<(usize, &Vec<f64>)> = offers.iter().enumerate().filter_map(|(s, o)| o.get(rank).map(|g| (s, g))).collect();
                if offered.is_empty() {
                    break 'rounds;
                }
                for (s, group) in offered {
                    let mut trial_knots = result.knots.clone();
                    trial_knots[s] = without_knots(&result.knots[s], degree, group);
                    let trial = setup.refit(trial_knots, &result.parameters, Some(&result.theta), true, &mut steps)?;
                    if trial.stopped {
                        return stopped(result, deviation);
                    }
                    let trial_deviation = max_deviation(&data, &trial);
                    if trial_deviation <= tolerance {
                        passed.push((trial_deviation, (s, group, trial, trial_deviation)));
                    }
                }
                if !passed.is_empty() {
                    break;
                }
            }
            let mut kept = best_tied(passed, tie);
            (result, deviation) = if kept.len() == 1 {
                kept.pop().map(|(_, _, trial, d)| (trial, d)).expect("one trial")
            } else {
                let mut joint_knots = result.knots.clone();
                for &(s, group, ..) in &kept {
                    joint_knots[s] = without_knots(&result.knots[s], degree, group);
                }
                let joint = setup.refit(joint_knots, &result.parameters, Some(&result.theta), true, &mut steps)?;
                if joint.stopped {
                    return stopped(result, deviation);
                }
                let joint_deviation = max_deviation(&data, &joint);
                if joint_deviation > tolerance {
                    break;
                }
                (joint, joint_deviation)
            };
            if steps.inner.refit(&result, deviation) {
                return stopped(result, deviation);
            }
        }
    }
    done(result, deviation)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knots_go_to_the_worst_span() {
        let knots = open_uniform_knots(3, 5).unwrap();
        let u = [0.1, 0.2, 0.3, 0.6, 0.7, 0.9];
        let dev = [0.0, 0.0, 0.0, 0.5, 0.2, 0.0];
        assert_eq!(new_knots(&knots, &u, &dev, 0.1, MIN_SPAN, 1e-12), vec![0.625]);
    }

    /// Mirror-image spans tied for the worst deviation each get a knot: a
    /// difference within the tie does not break it.
    #[test]
    fn tied_spans_each_get_a_knot() {
        let knots = clamped_knots(3, &[0.5]);
        let u = [0.1, 0.2, 0.3, 0.7, 0.8, 0.9];
        let dev = [0.0, 0.5, 0.0, 0.0, 0.5 + 1e-13, 0.0];
        assert_eq!(new_knots(&knots, &u, &dev, 0.1, MIN_SPAN, 1e-12), vec![0.2, 0.8]);
        // Beyond the tie the worse span alone gets one.
        assert_eq!(new_knots(&knots, &u, &dev, 0.1, MIN_SPAN, 1e-14), vec![0.8]);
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
        assert_eq!(new_knots(&knots, &u, &dev, 1e-9, MIN_SPAN, tie), vec![0.8]);
        // Two neighbouring points 3e-10 apart at 1e-8 are not one peak.
        let u = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9];
        let dev = [0.0, 0.0, 0.0, 1.0e-8, 1.03e-8, 0.0, 0.0, 0.0, 0.0];
        assert_eq!(new_knots(&clamped_knots(3, &[]), &u, &dev, 1e-9, MIN_SPAN, tie), vec![0.5]);
        // Trials of different sections 7.2e-10 apart at 2.1e-6 (3.4e-4 of
        // it) are not tied; mirror-image trials 3.3e-11 apart (2.4e-5) are.
        assert_eq!(best_tied(vec![(2.10922e-6, 2), (2.10850e-6, 0)], tie), [0]);
        assert_eq!(best_tied(vec![(1.391813457e-6, 2), (1.391780343e-6, 0)], tie), [2, 0]);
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
        assert_eq!(new_knots(&knots, &u, &middle, 0.1, MIN_SPAN, 1e-12), vec![0.5]);
        let ends = [0.0, 0.5, 0.2, 0.1, 0.1, 0.2, 0.5, 0.0];
        assert_eq!(new_knots(&knots, &u, &ends, 0.1, MIN_SPAN, 1e-12), vec![0.25, 0.75]);
        // Peaks closer than the smallest span are one knot, at their middle.
        let close = [0.0, 0.1, 0.5, 0.2, 0.2, 0.5, 0.1, 0.0];
        assert_eq!(new_knots(&knots, &u, &close, 0.1, MIN_SPAN, 1e-12), vec![0.4, 0.6]);
        assert_eq!(new_knots(&knots, &u, &close, 0.1, 0.25, 1e-12), vec![0.5]);
    }

    /// A point on a knot is in both spans the knot bounds.
    #[test]
    fn a_point_on_a_knot_is_in_both_spans() {
        let knots = clamped_knots(3, &[0.5]);
        let (_, members) = spans(&knots, &[0.0, 0.25, 0.5, 0.75, 1.0]);
        assert_eq!(members, vec![vec![0, 1, 2], vec![2, 3, 4]]);
        // Its deviation is that of both: both spans get a knot.
        let dev = [0.0, 0.1, 0.5, 0.1, 0.0];
        assert_eq!(new_knots(&knots, &[0.0, 0.25, 0.5, 0.75, 1.0], &dev, 0.2, MIN_SPAN, 1e-12), vec![0.375, 0.625]);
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
    fn free_knot_normal_equations_match_the_dense_jacobian() {
        let points = crate::airfoil::Naca4::new("2412", true).unwrap().points(21);
        let sections = vec![points[..21].to_vec(), points[20..].to_vec()];
        let options = ChainOptions {
            continuity: crate::Continuity::All(crate::Junction { order: 3, geometric: true, fixed: true }),
            ..Default::default()
        };
        let knots = vec![open_uniform_knots(5, 9).unwrap(); 2];
        let mut u = crate::chain::initial_chain_parameters(&sections);
        u[5] += 0.02;
        let gaps = KnotGaps::new(&sections, &knots, 5, &u, 0.05);
        let theta = [0.2, 0.1, -0.05];
        let mut xi = gaps.start();
        xi[1] += 0.1;
        let blocks = Blocks::new(&sections);
        let eta = blocks.eta(&u);
        let n_eta = eta.len();
        let x = DVector::from_iterator(n_eta + 3 + xi.len(), eta.into_iter().chain(theta).chain(xi.iter().copied()));
        let mut silent = crate::Silent;
        let mut model = FreeKnots {
            sections: &sections,
            options: &options,
            gaps,
            blocks,
            n_eta,
            n_theta: 3,
            cached: None,
            observer: &mut silent,
            nfev: 0,
            best: None,
        };
        let r = model.residual(&x).unwrap();
        let j = model.jacobian(&x).unwrap();
        let (a, g) = model.normal_equations(&x, &r).unwrap();
        let expected = j.transpose() * &j;
        assert!((&a - &expected).amax() <= 1e-10 * expected.amax(), "JᵀJ {}", (&a - &expected).amax());
        let expected = j.transpose() * &r;
        assert!((&g - &expected).amax() <= 1e-10 * expected.amax(), "Jᵀr {}", (&g - &expected).amax());
    }

    /// The knot columns of a free-knot step are the derivatives of its
    /// residual in the gap unknowns, through the knots (`∂t/∂ξ`) and the
    /// solve; a section with a repeated knot keeps its knots and has none.
    #[test]
    fn free_knot_columns_match_finite_differences() {
        let points = crate::airfoil::Naca4::new("2412", true).unwrap().points(21);
        let sections = vec![points[..21].to_vec(), points[20..].to_vec()];
        let options = ChainOptions {
            continuity: crate::Continuity::All(crate::Junction { order: 3, geometric: true, fixed: true }),
            ..Default::default()
        };
        let knots = vec![open_uniform_knots(5, 9).unwrap(), clamped_knots(5, &[0.3, 0.3, 0.7])];
        let mut u = crate::chain::initial_chain_parameters(&sections);
        u[5] += 0.02;
        let gaps = KnotGaps::new(&sections, &knots, 5, &u, 0.05);
        assert!(gaps.floors[1].is_none());
        let mut xi = gaps.start();
        xi[1] += 0.1;
        xi[3] -= 0.2;
        let blocks = Blocks::new(&sections);
        let eta = blocks.eta(&u);
        let n_eta = eta.len();
        let x = DVector::from_iterator(n_eta + 3 + xi.len(), eta.into_iter().chain([0.2, 0.1, -0.05]).chain(xi.iter().copied()));
        let mut silent = crate::Silent;
        let mut model = FreeKnots {
            sections: &sections,
            options: &options,
            gaps,
            blocks,
            n_eta,
            n_theta: 3,
            cached: None,
            observer: &mut silent,
            nfev: 0,
            best: None,
        };
        let j = model.jacobian(&x).unwrap();
        for i in 0..xi.len() {
            let column = n_eta + 3 + i;
            let h = 1e-5;
            let mut shifted = |by: f64| {
                let mut y = x.clone();
                y[column] += by;
                model.residual(&y).unwrap()
            };
            let fd = (shifted(h) - shifted(-h)) / (2.0 * h);
            let err = (&fd - j.column(column)).amax();
            assert!(err < 1e-6 * j.column(column).amax(), "gap {i}: {err:e} of {:e}", j.column(column).amax());
        }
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
        let points: Vec<Vec2> = crate::airfoil::Naca4::new("0012", true)
            .unwrap()
            .points(61)
            .iter()
            .map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6))
            .collect();
        let g3 = crate::Continuity::All(crate::Junction { order: 3, geometric: true, fixed: true });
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

    #[test]
    fn a_search_that_misses_ends_with_its_closest_fit() {
        // A quarter circle with alternating noise of 1e-3: no smooth curve
        // gets within 1e-4 of every point. The search runs all its rounds
        // and ends on the closest fit.
        let points: Vec<Vec2> = (0..201)
            .map(|i| {
                let a = std::f64::consts::FRAC_PI_2 * i as f64 / 200.0;
                let r = 1.0 + if i % 2 == 0 { 1e-3 } else { -1e-3 };
                Vec2::new(r * a.cos(), r * a.sin())
            })
            .collect();
        let options = ToleranceOptions { knot_placement: KnotPlacement::Uniform, max_iterations: 15, ..Default::default() };
        let mut counts = Counts(Vec::new());
        let result = fit_to_tolerance(&[points], 1e-4, 3, &options, &mut counts).unwrap();
        assert!(!result.success);
        assert_eq!(result.message, "Tolerance not reached within max_iterations.");
        assert_eq!(counts.0.len(), 15, "every round ran: {:?}", counts.0);
        assert!(result.max_deviation.unwrap() > 9e-4);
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
        // The fits do not depend on the tolerance, only where they stop: a
        // tighter one goes on from where a looser one stopped.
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

    #[test]
    fn knot_gaps_reproduce_their_start_and_keep_the_floor() {
        let pts: Vec<Vec2> = (0..41).map(|i| Vec2::new(i as f64 / 40.0, (i as f64 / 6.0).sin())).collect();
        let knots = vec![clamped_knots(3, &[0.2, 0.5, 0.52, 0.9])];
        let u = crate::chain::initial_chain_parameters(std::slice::from_ref(&pts));
        let gaps = KnotGaps::new(std::slice::from_ref(&pts), &knots, 3, &u, 0.05);
        let start = gaps.knots(&gaps.start());
        for (a, b) in start[0].iter().zip(&knots[0]) {
            assert!((a - b).abs() < 1e-12);
        }
        let squeezed = gaps.knots(&[-30.0, -30.0, 30.0, -30.0, -30.0]);
        let inner = interior_knots(&squeezed[0], 3);
        let floor = gaps.floors[0].as_ref().unwrap();
        for (g, f) in self::gaps(inner).iter().zip(floor) {
            assert!(g + 1e-12 >= *f);
        }
    }
}
