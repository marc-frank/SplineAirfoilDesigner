//! Fitting chains of B-splines by Levenberg-Marquardt variable projection.

use nalgebra::{DMatrix, DVector};

use crate::basis::{open_uniform_sections, CENTRIPETAL};
use crate::chain::{initial_chain_parameters, validate_chain_parameters, Parameters};
use crate::constraints::Junction;
use crate::lm::{levenberg_marquardt, Model, Status};
use crate::problem::VarProProblem;
use crate::reparam::KnotGaps;
use crate::{BSpline, Error, Observer, Progress, Result, Vec2};

/// Convergence tolerance (ftol, xtol and gtol) of every fit, for the work
/// of the free-knot tolerance search: a tighter one changes neither its
/// counts nor its deviations (to 1e-4 of them) but takes more residual
/// evaluations (NACA 2412, G2, the search's smoothing 5e-16, exact knot
/// columns, to 1e-5: 3429 at 1e-8, 4505 at 1e-10, 6634 at 1e-12; to 3e-6:
/// 4633, 11509 and 29732). A fixed-count fit takes an evaluation or two
/// more at 1e-10 or 1e-12 for the same curve. (It was loosened from 1e-10
/// for a junction whose β grew without limit in a valley without a
/// minimum; the symmetric junction parameters have no such valley, and that
/// fit ends in 28, 29 or 31 evaluations at the three, at the default
/// smoothing. Should one reappear, bound the junction parameters rather
/// than loosen this for every fit.)
pub const LM_TOLERANCE: f64 = 1e-8;

/// Default smallest spacing of free knots, as a fraction of a section.
pub const MIN_KNOT_GAP: f64 = 0.05;

/// Continuity at the junctions: one for all, or one per junction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Continuity {
    All(Junction),
    Each(Vec<Junction>),
}

/// Constraint and penalty settings shared by every fit of one chain.
#[derive(Debug, Clone, PartialEq)]
pub struct ChainOptions {
    pub continuity: Continuity,
    /// Pin each junction to the data point its sections share (else it is
    /// fitted). Sections that share no point have none to pin the junction
    /// to: it is fitted either way. (Pinning it to the last point of the one
    /// or the first of the other would make that section the reference; an
    /// error would make this default fail for every such chain.)
    pub fix_junctions: bool,
    /// Interpolate the first and last point of the chain.
    pub fix_ends: bool,
    /// Weight of the bending penalty against the mean squared distance of
    /// the points (0 disables it), so more points of the same outline do
    /// not turn it down. The penalty is the parametric bending of the chain
    /// as one curve, `Σ_s (T/T_s)³ ∫|C_s''|² du` with `T_s` the interval of
    /// section `s`'s points in their centripetal parameterization and `T`
    /// the chain's. The weight has no unit and means the same at any scale,
    /// knots and control-point count, and for any cut that is in step with
    /// the points' parameters. It is `L³ ∫κ² ds` only for a curve run at a
    /// steady speed: the fit moves the parameters, and the penalty measures
    /// the change of the curve's speed as well as its bending.
    pub smoothing: f64,
    /// Ridge towards the data centroid that keeps the solve well posed.
    pub regularization: f64,
}

impl Default for ChainOptions {
    fn default() -> Self {
        ChainOptions {
            continuity: Continuity::All(Junction::G1),
            fix_junctions: true,
            fix_ends: true,
            smoothing: 5e-12,
            regularization: 1e-12,
        }
    }
}

impl ChainOptions {
    /// One junction per junction of a chain of `num_sections` sections.
    pub fn junctions(&self, num_sections: usize) -> Result<Vec<Junction>> {
        let count = num_sections - 1;
        Ok(match &self.continuity {
            Continuity::All(j) => vec![*j; count],
            Continuity::Each(list) => {
                if list.len() != count {
                    return Err(Error::ContinuityEntries { expected: count, got: list.len() });
                }
                list.clone()
            }
        })
    }

    /// Junction orders of the chain.
    pub fn orders(&self, num_sections: usize) -> Result<Vec<usize>> {
        Ok(self.junctions(num_sections)?.iter().map(|j| j.order).collect())
    }

    /// The problem of a fit that starts from centripetal parameters, its
    /// smoothing the weight of the bending.
    pub fn problem(&self, sections: &[Vec<Vec2>], knots: Vec<Vec<f64>>, degree: usize) -> Result<VarProProblem> {
        self.problem_of(sections, knots, degree, CENTRIPETAL, 2)
    }

    /// The problem of points parameterized with exponent `parameterization`,
    /// the smoothing the weight of the energy of the derivative of `order`.
    fn problem_of(&self, sections: &[Vec<Vec2>], knots: Vec<Vec<f64>>, degree: usize, parameterization: f64, order: usize) -> Result<VarProProblem> {
        let (junctions, fairing) = (self.junctions(sections.len())?, (order, self.smoothing));
        VarProProblem::new(sections, knots, degree, junctions, self.fix_junctions, self.fix_ends, parameterization, fairing, self.regularization)
    }
}

/// Where knots go when a fit grows or settles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KnotPlacement {
    /// Evenly spaced in the curve parameter.
    #[default]
    Uniform,
    /// Moved to where they reduce the error most.
    Free,
}

/// Fitted curve sections.
#[derive(Debug, Clone)]
pub struct FitResult {
    /// Control points of every section.
    pub control_points: Vec<Vec<Vec2>>,
    /// Chain parameter of every data point, in `[0, S]`: a point of section
    /// `s` in `[s, s + 1]`, a shared junction point at its integer.
    pub parameters: Vec<f64>,
    /// Knot vector of every section.
    pub knots: Vec<Vec<f64>>,
    pub degree: usize,
    /// RMS distance of the data to their curve points (no penalty).
    pub rms_error: f64,
    /// Residual evaluations.
    pub nfev: usize,
    /// Whether the solver met a convergence test (or the tolerance search its tolerance).
    pub success: bool,
    pub message: String,
    /// Whether an observer stopped the fit.
    pub stopped: bool,
    /// Junction shape parameters. The tolerance search starts a fit from
    /// those of one before it; [`fit`] takes none.
    pub theta: Vec<f64>,
    /// Largest orthogonal distance of a point to the chain, where measured.
    pub max_deviation: Option<f64>,
}

impl FitResult {
    pub fn num_control_points(&self) -> Vec<usize> {
        self.control_points.iter().map(Vec::len).collect()
    }

    /// One curve per section.
    pub fn curves(&self) -> Vec<BSpline> {
        BSpline::chain(self.degree, &self.knots, &self.control_points)
    }
}

/// Settings of [`fit`].
#[derive(Debug, Clone, PartialEq)]
pub struct FitOptions {
    pub chain: ChainOptions,
    /// Starting data parameters; centripetal per section by default.
    pub initial_parameters: Option<Parameters>,
    /// Residual evaluations per solve; `None` runs until converged.
    pub max_nfev: Option<usize>,
    pub knot_placement: KnotPlacement,
    /// Smallest spacing of free knots, as a fraction of a section (0 to 0.5).
    pub min_knot_gap: f64,
}

impl Default for FitOptions {
    fn default() -> Self {
        FitOptions {
            chain: ChainOptions::default(),
            initial_parameters: None,
            max_nfev: None,
            knot_placement: KnotPlacement::default(),
            min_knot_gap: MIN_KNOT_GAP,
        }
    }
}

/// Every section has at least two finite points.
pub(crate) fn validate_sections(sections: &[Vec<Vec2>]) -> Result<()> {
    if sections.is_empty() || sections.iter().any(|s| s.len() < 2 || s.iter().any(|p| !p.iter().all(|v| v.is_finite()))) {
        return Err(Error::SectionPoints);
    }
    Ok(())
}

/// Checks the weights of a chain's smoothing and regularization.
fn validate_weights(options: &ChainOptions) -> Result<()> {
    if !options.smoothing.is_finite() || options.smoothing < 0.0 {
        return Err(Error::Smoothing);
    }
    if !options.regularization.is_finite() || options.regularization < 0.0 {
        return Err(Error::Regularization);
    }
    Ok(())
}

/// Checks the settings [`fit`] and the tolerance search share.
pub(crate) fn validate_settings(chain: &ChainOptions, max_nfev: Option<usize>, min_knot_gap: f64) -> Result<()> {
    validate_weights(chain)?;
    if max_nfev == Some(0) {
        return Err(Error::MaxNfev);
    }
    if !(0.0..=0.5).contains(&min_knot_gap) {
        return Err(Error::MinKnotGap);
    }
    Ok(())
}

/// Starting chain parameters: the given ones, or centripetal per section.
pub(crate) fn start_parameters(given: Option<&Parameters>, sections: &[Vec<Vec2>]) -> Result<Vec<f64>> {
    match given {
        Some(p) => validate_chain_parameters(p, sections),
        None => Ok(initial_chain_parameters(sections)),
    }
}

/// Least-squares fit of a chain of clamped B-splines to ordered points.
///
/// Control points and the curve parameter of every point are optimized
/// jointly: the control points are eliminated by variable projection and the
/// parameters, the shape parameters of geometric junctions and, with free
/// knots, the interior knot positions are solved by one Levenberg-Marquardt
/// loop with the exact reduced Jacobian. A point's parameter slides along
/// its section, staying strictly increasing; a point the sections share is
/// their junction, at the integer between them.
///
/// `counts` holds the control points of every section. The observer sees
/// every residual evaluation and can stop the fit; the result then holds the
/// best state evaluated so far.
pub fn fit(
    sections: &[Vec<Vec2>],
    counts: &[usize],
    degree: usize,
    options: &FitOptions,
    observer: &mut dyn Observer,
) -> Result<FitResult> {
    let chain = &options.chain;
    let knots = uniform_knots(sections, counts, degree)?;
    validate_settings(chain, options.max_nfev, options.min_knot_gap)?;
    let u0 = start_parameters(options.initial_parameters.as_ref(), sections)?;
    let setup = Setup { sections, degree, options: chain, max_nfev: options.max_nfev, min_knot_gap: options.min_knot_gap };
    setup.refit(knots, &u0, None, options.knot_placement == KnotPlacement::Free, observer)
}

/// Least-squares fit of a chain at the parameters the points' spacing gives:
/// `|ΔD|^parameterization` between neighbours, section by section (0.5
/// centripetal, 1 chord length), which stay as they are.
///
/// It is one linear solve on uniform knots, the solve [`fit`] makes at every
/// evaluation, so there is nothing to iterate or to stop. Geometric
/// junctions keep the shape parameters a fit starts from. The smoothing
/// weighs the bending as in [`fit`], and of a chain of degree 1, which does
/// not bend, the stretching.
pub fn fit_at_spacing(
    sections: &[Vec<Vec2>],
    counts: &[usize],
    degree: usize,
    parameterization: f64,
    options: &ChainOptions,
) -> Result<FitResult> {
    let knots = uniform_knots(sections, counts, degree)?;
    validate_weights(options)?;
    if !parameterization.is_finite() || parameterization < 0.0 {
        return Err(Error::ParameterizationExponent);
    }
    let problem = options.problem_of(sections, knots, degree, parameterization, if degree == 1 { 1 } else { 2 })?;
    Ok(evaluated(&problem, problem.initial_parameters(), &problem.theta))
}

/// The uniform knots of a fit of `counts` control points, its data and
/// counts checked.
fn uniform_knots(sections: &[Vec<Vec2>], counts: &[usize], degree: usize) -> Result<Vec<Vec<f64>>> {
    validate_sections(sections)?;
    if counts.len() != sections.len() {
        return Err(Error::CountPerSection);
    }
    if counts.iter().any(|&n| n < degree + 1) {
        return Err(Error::CountTooLow);
    }
    open_uniform_sections(degree, counts.iter().copied())
}

/// The fit at `(u, θ)`, solved for in one evaluation.
fn evaluated(problem: &VarProProblem, u: Vec<f64>, theta: &[f64]) -> FitResult {
    let (_, p, rms) = problem.residual(&u, theta);
    FitResult {
        control_points: problem.split_control_points(&p),
        parameters: u,
        knots: problem.knots.clone(),
        degree: problem.degree,
        rms_error: rms,
        nfev: 1,
        success: true,
        message: String::new(),
        stopped: false,
        theta: theta.to_vec(),
        max_deviation: None,
    }
}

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
    /// The one fit every procedure repeats, one Levenberg-Marquardt loop
    /// from `(u, θ)` (the problem's initial θ when `None` or of another
    /// length), with `free` knots among the unknowns or the knots kept.
    pub(crate) fn refit(
        &self,
        knots: Vec<Vec<f64>>,
        u: &[f64],
        theta: Option<&[f64]>,
        free: bool,
        observer: &mut dyn Observer,
    ) -> Result<FitResult> {
        let mut model = Reduced::new(*self, knots, u, free, observer)?;
        let theta = theta.filter(|t| t.len() == model.problem.num_params()).unwrap_or(&model.problem.theta);
        let x0 = DVector::from_vec([&model.problem.blocks.eta(u), theta, &model.xi].concat());
        let solution = levenberg_marquardt(&mut model, x0, self.max_nfev, LM_TOLERANCE);
        let (eta, theta) = model.at(&solution.x);
        Ok(FitResult {
            nfev: solution.nfev,
            success: solution.status.success(),
            message: solution.status.message().to_string(),
            stopped: solution.status == Status::Stopped,
            ..evaluated(&model.problem, model.problem.blocks.parameters(eta), theta)
        })
    }
}

/// The reduced residual of a chain over `x = [η, θ, ξ]`: the unknowns of the
/// data parameters, the junction shape parameters and the gap unknowns of
/// the free knots ([`KnotGaps`]; none where the knots are kept).
struct Reduced<'a> {
    setup: Setup<'a>,
    gaps: KnotGaps,
    /// The problem on the knots of `xi`.
    problem: VarProProblem,
    xi: Vec<f64>,
    observer: &'a mut dyn Observer,
}

impl<'a> Reduced<'a> {
    /// The model on `knots`, with `free` ones spaced for the parameters `u`.
    fn new(setup: Setup<'a>, knots: Vec<Vec<f64>>, u: &[f64], free: bool, observer: &'a mut dyn Observer) -> Result<Self> {
        let gaps = KnotGaps::new(knots, setup.degree, u, setup.min_knot_gap, free);
        let xi = gaps.start();
        let problem = setup.options.problem(setup.sections, gaps.knots(&xi), setup.degree)?;
        Ok(Reduced { setup, gaps, problem, xi, observer })
    }

    /// `(η, θ)` of `x`, with the problem on the knots of its `ξ`.
    fn at<'x>(&mut self, x: &'x DVector<f64>) -> (&'x [f64], &'x [f64]) {
        let (eta, rest) = x.as_slice().split_at(self.problem.blocks.num_eta());
        let (theta, xi) = rest.split_at(self.problem.num_params());
        if xi != self.xi {
            self.problem = self
                .setup
                .options
                .problem(self.setup.sections, self.gaps.knots(xi), self.setup.degree)
                .expect("knots of the gap parameterization are valid");
            self.xi = xi.to_vec();
        }
        (eta, theta)
    }

    /// `[∂r/∂θ | ∂r/∂ξ]`, exact: the knots' part is the problem's
    /// [`knot_jacobian`](VarProProblem::knot_jacobian) times `∂t/∂ξ`.
    fn shape_jacobian(&self, eta: &[f64], theta: &[f64]) -> DMatrix<f64> {
        let u = self.problem.blocks.parameters(eta);
        let knots = self.problem.knot_jacobian(&u, theta, &self.gaps.free()) * self.gaps.derivatives(&self.xi);
        beside(&self.problem.parameter_jacobian(&u, theta), &knots)
    }
}

impl Model for Reduced<'_> {
    fn residual(&mut self, x: &DVector<f64>) -> (DVector<f64>, bool) {
        let (eta, theta) = self.at(x);
        let u = self.problem.blocks.parameters(eta);
        let (r, p, rms) = self.problem.residual(&u, theta);
        let control_points = self.problem.split_control_points(&p);
        let progress = Progress { control_points: &control_points, rms, knots: &self.problem.knots, parameters: &u };
        (r, self.observer.step(&progress))
    }

    fn jacobian(&mut self, x: &DVector<f64>) -> DMatrix<f64> {
        let (eta, theta) = self.at(x);
        reduced_jacobian(&self.problem, eta, theta, &self.shape_jacobian(eta, theta))
    }

    fn normal_equations(&mut self, x: &DVector<f64>, r: &DVector<f64>) -> (DMatrix<f64>, DVector<f64>) {
        let (eta, theta) = self.at(x);
        reduced_normal_equations(&self.problem, eta, theta, r, &self.shape_jacobian(eta, theta))
    }
}

/// `[a | b]`.
fn beside(a: &DMatrix<f64>, b: &DMatrix<f64>) -> DMatrix<f64> {
    let mut both = DMatrix::zeros(a.nrows(), a.ncols() + b.ncols());
    both.columns_mut(0, a.ncols()).copy_from(a);
    both.columns_mut(a.ncols(), b.ncols()).copy_from(b);
    both
}

/// `(JᵀJ, Jᵀr)` of the reduced residual with respect to `η` and the
/// unknowns whose dense columns `jt` holds, the `η` block from the
/// structure of `∂r/∂u` (`J` is never formed: it is most of the cost of a
/// step when there are many points).
fn reduced_normal_equations(
    problem: &VarProProblem,
    eta: &[f64],
    theta: &[f64],
    r: &DVector<f64>,
    jt: &DMatrix<f64>,
) -> (DMatrix<f64>, DVector<f64>) {
    let blocks = &problem.blocks;
    let u = blocks.parameters(eta);
    let (n, m) = (eta.len(), jt.ncols());
    let mut x = DMatrix::zeros(r.len(), 1 + m);
    x.set_column(0, r);
    x.view_mut((0, 1), jt.shape()).copy_from(jt);
    let (normal, cross) = problem.normal_equations(&u, theta, &x);
    let cross = blocks.apply_transpose(&cross, eta);
    let mut a = DMatrix::zeros(n + m, n + m);
    a.view_mut((0, 0), (n, n)).copy_from(&blocks.congruence(&normal, eta));
    let eta_theta = cross.columns(1, m);
    a.view_mut((0, n), (n, m)).copy_from(&eta_theta);
    a.view_mut((n, 0), (m, n)).copy_from(&eta_theta.transpose());
    a.view_mut((n, n), (m, m)).copy_from(&(jt.transpose() * jt));
    let mut g = DVector::zeros(n + m);
    g.rows_mut(0, n).copy_from(&cross.column(0));
    g.rows_mut(n, m).copy_from(&(jt.transpose() * r));
    (a, g)
}

/// Jacobian of the reduced residual with respect to `η` and the unknowns
/// whose columns `jt` holds.
fn reduced_jacobian(problem: &VarProProblem, eta: &[f64], theta: &[f64], jt: &DMatrix<f64>) -> DMatrix<f64> {
    let u = problem.blocks.parameters(eta);
    beside(&problem.blocks.apply(&problem.jacobian(&u, theta), eta), jt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_uniform_knots;
    use crate::airfoil::Naca4;

    #[test]
    #[ignore = "timing; cargo test --release -p bspline-varpro reduced_normal_equations_timing -- --ignored --nocapture"]
    fn reduced_normal_equations_timing() {
        // Two sections of 130 points and 25 controls, G3: a free-knot step has
        // 40 knot columns besides θ.
        let points = Naca4::new("2412", true).unwrap().points(130);
        let sections = vec![points[..130].to_vec(), points[129..].to_vec()];
        let options =
            ChainOptions { continuity: Continuity::All(Junction { order: 3, geometric: true }), ..Default::default() };
        let problem = options.problem(&sections, vec![open_uniform_knots(5, 25).unwrap(); 2], 5).unwrap();
        let u = problem.initial_parameters();
        let eta = problem.blocks.eta(&u);
        let theta = problem.theta.clone();
        let r = problem.residual(&problem.blocks.parameters(&eta), &theta).0;
        let jt = problem.parameter_jacobian(&problem.blocks.parameters(&eta), &theta);
        let knots = DMatrix::from_fn(r.len(), 40, |i, j| ((i * 7 + j * 3) % 11) as f64 * 1e-3);
        for (name, jt) in [("without knot columns", &jt), ("with 40 knot columns", &beside(&jt, &knots))] {
            let start = std::time::Instant::now();
            for _ in 0..100 {
                std::hint::black_box(reduced_normal_equations(&problem, &eta, &theta, &r, jt));
            }
            println!("{name}: {:.3} ms", start.elapsed().as_secs_f64() * 10.0);
        }
        let u = problem.blocks.parameters(&eta);
        let x = DMatrix::from_column_slice(r.len(), 1, r.as_slice());
        let time = |name: &str, f: &dyn Fn()| {
            let start = std::time::Instant::now();
            for _ in 0..100 {
                f();
            }
            println!("  {name}: {:.3} ms", start.elapsed().as_secs_f64() * 10.0);
        };
        time("parameter_jacobian", &|| drop(std::hint::black_box(problem.parameter_jacobian(&u, &theta))));
        time("problem.normal_equations", &|| drop(std::hint::black_box(problem.normal_equations(&u, &theta, &x))));
        let (normal, _) = problem.normal_equations(&u, &theta, &x);
        time("blocks.congruence", &|| drop(std::hint::black_box(problem.blocks.congruence(&normal, &eta))));
    }

    /// NACA 2412 with 81 points a side rounded to six decimals, in two
    /// sections at the nose.
    fn naca2412_rounded() -> Vec<Vec<Vec2>> {
        let points = Naca4::new("2412", true).unwrap().rounded(81, 6);
        vec![points[..81].to_vec(), points[80..].to_vec()]
    }

    /// Without smoothing and with nearly as many control points as points
    /// the structured normal equations are rounding error alone, and no
    /// damping makes them positive definite: the fit goes on with the
    /// normal equations of the dense Jacobian. It ended at its start after
    /// 2 evaluations, RMS 1.54e-6, and said it had converged; now 10
    /// evaluations take it below 1e-7 (it converges after some 3400, as
    /// fits without smoothing on nearly as many control points as points
    /// do).
    #[test]
    fn a_fit_goes_on_where_the_structured_normal_equations_fail() {
        let chain = ChainOptions {
            continuity: Continuity::All(Junction { order: 3, geometric: false }),
            smoothing: 0.0,
            ..Default::default()
        };
        let options = FitOptions { chain, max_nfev: Some(10), ..Default::default() };
        let r = fit(&naca2412_rounded(), &[75, 75], 5, &options, &mut crate::Silent).unwrap();
        assert!(r.nfev == 10 && r.rms_error < 1e-7, "{} {:e} {}", r.nfev, r.rms_error, r.message);
    }

    /// A Bezier fit of degree 20, whose structured normal equations lose
    /// their digits too: it crept on them, raising the damping at every
    /// step that failed, and ended after 984 evaluations; with the dense
    /// Jacobian's it ends after 21, at the same RMS to three digits.
    #[test]
    fn a_bezier_fit_of_degree_20_ends_as_with_the_dense_jacobian() {
        let chain = ChainOptions { continuity: Continuity::All(Junction { order: 3, geometric: false }), ..Default::default() };
        let options = FitOptions { chain, ..Default::default() };
        let r = fit(&naca2412_rounded(), &[21, 21], 20, &options, &mut crate::Silent).unwrap();
        assert!(r.success && r.nfev < 40, "{} {:e} {}", r.nfev, r.rms_error, r.message);
        assert!((r.rms_error - 3.76e-6).abs() < 0.01e-6, "{:e}", r.rms_error);
    }

    fn g3() -> ChainOptions {
        ChainOptions { continuity: Continuity::All(Junction { order: 3, geometric: true }), ..Default::default() }
    }

    /// NACA 2412, 21 points a side in two sections.
    fn naca2412_in_two() -> Vec<Vec<Vec2>> {
        let points = Naca4::new("2412", true).unwrap().points(21);
        vec![points[..21].to_vec(), points[20..].to_vec()]
    }

    /// The model of degree 5 on `knots` and a point `[η, θ, ξ]` off its start, the gap
    /// unknowns moved by `moves`.
    fn off_start<'a>(
        sections: &'a [Vec<Vec2>],
        options: &'a ChainOptions,
        knots: Vec<Vec<f64>>,
        free: bool,
        moves: &[(usize, f64)],
        observer: &'a mut crate::Silent,
    ) -> (Reduced<'a>, DVector<f64>) {
        let mut u = initial_chain_parameters(sections);
        u[5] += 0.02;
        let setup = Setup { sections, degree: 5, options, max_nfev: None, min_knot_gap: 0.05 };
        let model = Reduced::new(setup, knots, &u, free, observer).unwrap();
        let mut xi = model.xi.clone();
        for &(i, by) in moves {
            xi[i] += by;
        }
        let x = DVector::from_vec([model.problem.blocks.eta(&u), vec![0.2, 0.1, -0.05], xi].concat());
        (model, x)
    }

    /// With the knots kept and with free knots.
    #[test]
    fn reduced_normal_equations_match_the_dense_jacobian() {
        let (sections, options) = (naca2412_in_two(), g3());
        let knots = vec![open_uniform_knots(5, 9).unwrap(); 2];
        for (free, moves) in [(false, vec![]), (true, vec![(1, 0.1)])] {
            let mut silent = crate::Silent;
            let (mut model, x) = off_start(&sections, &options, knots.clone(), free, &moves, &mut silent);
            assert_eq!(model.xi.len(), if free { 8 } else { 0 });
            let r = model.residual(&x).0;
            let j = model.jacobian(&x);
            assert_eq!(j.shape(), (r.len(), x.len()));
            let (a, g) = model.normal_equations(&x, &r);
            let expected = j.transpose() * &j;
            assert!((&a - &expected).amax() <= 1e-10 * expected.amax(), "free {free}: JᵀJ {}", (&a - &expected).amax());
            let expected = j.transpose() * &r;
            assert!((&g - &expected).amax() <= 1e-10 * expected.amax(), "free {free}: Jᵀr {}", (&g - &expected).amax());
        }
    }

    /// The knot columns of a free-knot step are the derivatives of its
    /// residual in the gap unknowns, through the knots (`∂t/∂ξ`) and the
    /// solve; a section with a repeated knot keeps its knots and has none.
    #[test]
    fn free_knot_columns_match_finite_differences() {
        let (sections, options) = (naca2412_in_two(), g3());
        let knots = vec![open_uniform_knots(5, 9).unwrap(), crate::clamped_knots(5, &[0.3, 0.3, 0.7])];
        let mut silent = crate::Silent;
        let (mut model, x) = off_start(&sections, &options, knots, true, &[(1, 0.1), (3, -0.2)], &mut silent);
        assert_eq!((model.gaps.free(), model.xi.len()), (vec![true, false], 4));
        let j = model.jacobian(&x);
        for column in x.len() - 4..x.len() {
            let h = 1e-5;
            let mut shifted = |by: f64| {
                let mut y = x.clone();
                y[column] += by;
                model.residual(&y).0
            };
            let fd = (shifted(h) - shifted(-h)) / (2.0 * h);
            let err = (&fd - j.column(column)).amax();
            assert!(err < 1e-6 * j.column(column).amax(), "column {column}: {err:e} of {:e}", j.column(column).amax());
        }
    }

    /// A section whose points all coincide is an error of the fit, whether
    /// its knots are kept or free.
    #[test]
    fn a_section_of_one_place_is_an_error_with_free_knots_too() {
        let mut sections = naca2412_in_two();
        sections[1] = vec![sections[1][0]; 21];
        for knot_placement in [KnotPlacement::Uniform, KnotPlacement::Free] {
            let options = FitOptions { knot_placement, ..Default::default() };
            let error = fit(&sections, &[9, 9], 5, &options, &mut crate::Silent).unwrap_err();
            assert_eq!(error.to_string(), "Section 2 has no length: its points all coincide.");
        }
    }

    /// The parameters a caller gives are where the fit starts, as one array
    /// of the chain or one per section.
    #[test]
    fn a_fit_starts_from_the_parameters_given_in_either_form() {
        let sections = naca2412_in_two();
        let run = |initial_parameters: Option<Parameters>, max_nfev| {
            fit(&sections, &[9, 10], 5, &FitOptions { initial_parameters, max_nfev, ..Default::default() }, &mut crate::Silent)
        };
        let forms = |exponent: f64| {
            let local: Vec<Vec<f64>> = sections.iter().map(|s| crate::centripetal_parameters(s, exponent)).collect();
            [Parameters::Chain(crate::chain::chain_parameters(&local, &sections)), Parameters::Sections(local)]
        };
        let apart = |a: &FitResult, b: &FitResult| a.parameters.iter().zip(&b.parameters).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
        // One evaluation leaves the parameters where they start.
        let default = run(None, Some(1)).unwrap();
        for given in forms(CENTRIPETAL) {
            assert!(apart(&run(Some(given), Some(1)).unwrap(), &default) < 1e-12);
        }
        let [chain, local] = forms(1.0);
        let Parameters::Chain(chord) = &chain else { unreachable!() };
        let first = run(Some(chain.clone()), Some(1)).unwrap();
        assert!(first.parameters.iter().zip(chord).all(|(a, b)| (a - b).abs() < 1e-12));
        assert!(apart(&first, &default) > 1e-2);
        // Both forms of one start end on the same fit, a better one.
        let (a, b) = (run(Some(chain), None).unwrap(), run(Some(local), None).unwrap());
        assert_eq!((a.nfev, a.rms_error, &a.parameters), (b.nfev, b.rms_error, &b.parameters));
        assert!(a.success && a.rms_error < 0.1 * first.rms_error, "{} {}", a.rms_error, first.rms_error);
        for (wrong, message) in [
            (Parameters::Chain(vec![0.0, 2.0]), "Chain parameters need one value per point"),
            (Parameters::Sections(vec![vec![0.0, 1.0]; 2]), "Parameters must match each section"),
        ] {
            assert!(run(Some(wrong), None).unwrap_err().to_string().starts_with(message));
        }
    }

    /// A fit at the points' spacing is the solve of a fit's first
    /// evaluation, which starts from the centripetal parameters.
    #[test]
    fn a_fit_at_the_spacing_is_the_first_evaluation_of_a_fit() {
        let sections = naca2412_in_two();
        for (order, geometric, fixed) in [(0, false, true), (2, false, true), (3, false, false), (3, true, true)] {
            let continuity = Continuity::All(Junction { order, geometric });
            let chain = ChainOptions { continuity, fix_junctions: fixed, ..Default::default() };
            let one = fit_at_spacing(&sections, &[9, 10], 5, CENTRIPETAL, &chain).unwrap();
            assert_eq!((one.nfev, one.success, one.stopped, one.message.as_str(), one.num_control_points()), (1, true, false, "", vec![9, 10]));
            let first = fit(&sections, &[9, 10], 5, &FitOptions { chain, max_nfev: Some(1), ..Default::default() }, &mut crate::Silent).unwrap();
            let apart = one.control_points.iter().flatten().zip(first.control_points.iter().flatten()).map(|(a, b)| (a - b).norm()).fold(0.0, f64::max);
            assert!(apart < 1e-9, "order {order}, geometric {geometric}: {apart:e}");
            assert!((one.rms_error - first.rms_error).abs() < 1e-9 * first.rms_error);
        }
    }

    /// Its parameters are those of the exponent given, and an exponent that
    /// gives none is an error.
    #[test]
    fn a_fit_at_the_spacing_takes_the_exponent_given() {
        let sections = naca2412_in_two();
        let at = |exponent: f64| fit_at_spacing(&sections, &[9, 9], 5, exponent, &ChainOptions::default());
        let chords = crate::centripetal_parameters(&sections[1], 1.0);
        for (u, t) in at(1.0).unwrap().parameters[20..].iter().zip(&chords) {
            assert!((u - 1.0 - t).abs() < 1e-12);
        }
        for exponent in [f64::NAN, f64::INFINITY, -0.5] {
            assert_eq!(at(exponent).unwrap_err().to_string(), "Parameterization exponent must be finite and nonnegative.");
        }
    }

    /// A fit its observer stops at the k-th evaluation is the fit with a
    /// budget of k evaluations, which ends at the last step taken: the state
    /// of lowest cost so far, not the last one tried, with uniform and with
    /// free knots.
    #[test]
    fn a_stopped_fit_is_the_best_of_its_evaluations() {
        /// Stops at evaluation `at`; the parameters tried last.
        struct StopAt {
            at: usize,
            seen: usize,
            last: Vec<f64>,
        }
        impl Observer for StopAt {
            fn step(&mut self, progress: &Progress) -> bool {
                self.seen += 1;
                self.last = progress.parameters.to_vec();
                self.seen == self.at
            }
        }
        let sections = naca2412_in_two();
        for knot_placement in [KnotPlacement::Uniform, KnotPlacement::Free] {
            let options = |max_nfev| FitOptions { chain: g3(), knot_placement, max_nfev, ..Default::default() };
            let mut worse = 0;
            for at in 1..=12 {
                let mut stop = StopAt { at, seen: 0, last: vec![] };
                let stopped = fit(&sections, &[10, 10], 5, &options(None), &mut stop).unwrap();
                let budget = fit(&sections, &[10, 10], 5, &options(Some(at)), &mut crate::Silent).unwrap();
                assert_eq!((stopped.stopped, stopped.success, stopped.message.as_str(), stopped.nfev), (true, false, crate::STOPPED, at));
                assert!(!budget.stopped && budget.nfev == at);
                assert_eq!((&stopped.control_points, &stopped.parameters), (&budget.control_points, &budget.parameters), "{knot_placement:?}, {at}");
                assert_eq!((&stopped.knots, &stopped.theta), (&budget.knots, &budget.theta), "{knot_placement:?}, {at}");
                worse += usize::from(stopped.parameters != stop.last);
            }
            assert!(worse > 0, "{knot_placement:?}: every step tried was taken");
        }
    }
}
