//! Variable projection formulation of constrained B-spline curve fitting.
//!
//! For data `D`, parameters `u` and control points `P`, the problem
//!
//! ```text
//! min ‖N(u)P - D‖² + (P - c)ᵀ(mλS + reg·I)(P - c)   s.t.  C(θ)P = d
//! ```
//!
//! is linear in `P`. `S` is the chain's parametric bending
//! ([`fairing_weights`]), the same for the same curve whatever its knots,
//! and the smoothing `λ` weighs it against the mean squared distance of
//! the `m` points. The ridge pulls towards the data centroid `c`, so a fit
//! does not change when the data move.
//! Variable projection (Golub & Pereyra 1973) eliminates `P` by solving
//! the KKT system for every `(u, θ)`, leaving a reduced problem in the
//! outer variables whose residual `[N(u) P* - D ; R(P* - c)]`
//! (`RᵀR = mλS + reg·I`) equals the inner objective. `R` is the energy's
//! own quadrature, its second-derivative samples ([`bending_rows`]), and
//! `S` is built from the same rows.
//!
//! The exact Jacobian with respect to `u` has a direct term (moving `u_j`
//! moves point `j` along the curve) and a coupling term through `∂P*/∂u_j`,
//! found by differentiating the KKT system; `u_j` only affects row `j` of
//! `N`, so all sensitivities come from one batched solve. The Jacobian with
//! respect to the knots ([`VarProProblem::knot_jacobian`]) is exact too:
//! the derivatives of the basis, the penalty rows and the constraints in a
//! knot, passed through the same differentiated KKT system.

use std::cell::RefCell;

use nalgebra::{DMatrix, DVector};

use crate::basis::{
    bending_rows, bending_rule, derivatives_of, find_span, nonempty_spans, num_control_points, span_bending_rows, stretching_rows,
    validate_knots, SparseRows,
};
use crate::chain::{chain_data, chain_parameters, locate};
use crate::constraints::{ChainConstraints, Constraints, End, Junction};
use crate::dual::{seeded, Dual};
use crate::kkt::KktSolver;
use crate::linalg::{matrix_to_points, points_to_matrix};
use crate::reparam::Blocks;
use crate::{bail, centripetal_parameters, Result, Vec2};

/// Weight of the pull of each geometric junction's speed ratio towards its
/// natural value, relative to the smoothing weight: the weakest that keeps
/// `α` clear of its range limits. Like the penalty it is weighed by the
/// point count, so that it is against the mean squared distance too.
pub const ALPHA_PULL: f64 = 30.0;

/// Weight, relative to the data extent, of the rows that keep the curve's
/// speed between consecutive points from jumping between neighbouring pairs.
pub const SPEED_PULL: f64 = 1e-3;

/// Change of log speed from one pair of points to the next, beyond its
/// change in the parameters the points' spacing gives, that costs nothing.
pub const SPEED_SLACK: f64 = 1.0;

/// The fairing of a chain, its energy of the derivative of `order`: the
/// bending of order 2, or the stretching of order 1.
///
/// The bending is given as rows `R_b`, section `s`'s [`bending_rows`] times
/// `(T/T_s)^{3/2}` at its control points, so that `R_bᵀR_b = Σ_s (T/T_s)³
/// S_s` (block diagonal), with `S_s` the
/// [`bending_energy_matrix`](crate::basis::bending_energy_matrix) of section
/// `s`, `T_s` the interval its points take in their parameterization
/// ([`ChainConstraints::measures`]) and `T` their sum.
///
/// `PᵀSP = ∫₀¹ |C''(τ)|² dτ` is the bending of the chain as one curve over
/// a parameter `τ` that gives each section the share `T_s / T` of
/// `[0, 1]`: the same for the same curve on any knots and at any
/// control-point count, scaled with the data like the squared distances it
/// is weighed against (so the smoothing weight has no unit), and the same
/// for the same curve cut at any point whose parameter is its share of the
/// measure, as every point's is when a fit starts. The weights are the
/// data's, so nothing the fit moves changes them.
///
/// The penalty is parametric: it measures how the curve is run as well as
/// its shape, and is `L³ ∫κ² ds` (`L` the curve's length) only for a curve
/// run at a steady speed. VarPro moves the points' parameters, and the
/// curve's speed with them; a fitted airfoil is far from steady at its
/// nose, where much of the penalty is the change of speed, and the same
/// curve cut at a point whose fitted parameter has left its share of the
/// measure has another penalty. (NACA 2412, two sections of 25, G2: the
/// default smoothing lowers the penalty 45 times from that of the fit
/// without smoothing, the geometric bending the same to five digits; the
/// same G3 curve cut also at point 70, fitted at `u = 0.836` of its section
/// where the measure puts 0.918, has 2.3 times the penalty.)
///
/// The stretching `∫₀¹ |C'(τ)|² dτ` is over the same parameter `τ`: section
/// `s`'s [`stretching_rows`] times `(T/T_s)^{1/2}`, in the units of the
/// bending (the squared distances'). It is the fairing of a chain of degree
/// 1, whose bending is zero.
fn fairing_weights(measures: &[f64], knots: &[Vec<f64>], degree: usize, order: i32) -> DMatrix<f64> {
    let rows = if order == 1 { stretching_rows } else { bending_rows };
    let sections: Vec<SparseRows> = knots.iter().map(|k| rows(k, degree)).collect();
    chain_rows(&sections, &section_scales(measures, order), knots, degree)
}

/// The sections' rows times their scales, side by side in the chain's
/// control points.
fn chain_rows(sections: &[SparseRows], scales: &[f64], knots: &[Vec<f64>], degree: usize) -> DMatrix<f64> {
    let total: usize = knots.iter().map(|k| num_control_points(k, degree)).sum();
    let mut out = DMatrix::zeros(sections.iter().map(SparseRows::nrows).sum(), total);
    let (mut row, mut column) = (0, 0);
    for ((rows, scale), k) in sections.iter().zip(scales).zip(knots) {
        for i in 0..rows.nrows() {
            let (start, values) = rows.row(i);
            for (c, v) in values.iter().enumerate() {
                out[(row + i, column + start + c)] = scale * v;
            }
        }
        row += rows.nrows();
        column += num_control_points(k, degree);
    }
    out
}

/// `(T/T_s)^{order - 1/2}` per section: the root of its weight in the
/// chain for an energy of the derivative of that order.
fn section_scales(measures: &[f64], order: i32) -> Vec<f64> {
    let chain: f64 = measures.iter().sum();
    measures.iter().map(|&measure| (chain / measure).powi(2 * order - 1).sqrt()).collect()
}

/// Everything solved at one `(u, θ)`.
struct Solution {
    u: Vec<f64>,
    theta: Vec<f64>,
    n: SparseRows,
    p: DMatrix<f64>,
    mu: DMatrix<f64>,
    kkt: KktSolver,
    constraints: Constraints,
}

/// `∂r/∂u` in factored form: column `j`'s data rows of coordinate `k` are
/// `N H w` plus `tangent[(j, k)]` in row `2j + k`, its penalty rows `R H w`
/// (`H` kept, `R H` formed only for the dense Jacobian),
/// with `w = weights(k, j)` placed from control `first[j]` on; the active
/// speed rows are `(row, i, a, b)`: `a`, `-(a + b)`, `b` in columns `i..i+3`.
struct PointJacobian {
    nh: DMatrix<f64>,
    h: DMatrix<f64>,
    tangent: DMatrix<f64>,
    first: Vec<usize>,
    /// Weights per coordinate, `width` per point (zero-padded).
    weights: [Vec<f64>; 2],
    width: usize,
    speed: Vec<(usize, usize, f64, f64)>,
}

impl PointJacobian {
    fn weights(&self, k: usize, j: usize) -> &[f64] {
        &self.weights[k][j * self.width..(j + 1) * self.width]
    }
}

/// Reduced residual and exact Jacobians as functions of the chain
/// parameters `u` and the junction shape parameters `θ`.
pub struct VarProProblem {
    pub sections: Vec<Vec<Vec2>>,
    pub data: Vec<Vec2>,
    pub knots: Vec<Vec<f64>>,
    pub degree: usize,
    pub constraints: ChainConstraints,
    /// The unknowns of the data parameters, one block per section.
    pub blocks: Blocks,
    /// Initial shape parameters.
    pub theta: Vec<f64>,
    data_matrix: DMatrix<f64>,
    offsets: Vec<usize>,
    regularization: f64,
    /// `mλS`, from the penalty rows.
    fairing_energy: Option<DMatrix<f64>>,
    /// `R`: the weighted fairing rows, then `√reg·I`.
    penalty_root: DMatrix<f64>,
    /// `RᵀR = mλS + reg·I`.
    penalty_gram: DMatrix<f64>,
    /// Per section, the factor of its bending rows in `R`,
    /// `√(mλ) (T/T_s)^{3/2}`, and the row they start at.
    bending_scales: Vec<f64>,
    bending_starts: Vec<usize>,
    center: Vec2,
    alpha_pull: f64,
    num_pull_rows: usize,
    speed_pull: f64,
    speed_pairs: Vec<usize>,
    log_chords: Vec<f64>,
    /// The parameters the points' spacing gives, which a fit starts from.
    reference: Vec<f64>,
    speed_reference: Vec<f64>,
    cache: RefCell<Option<Solution>>,
}

/// Rows of the residual: data, penalty, α pull, speed.
#[derive(Debug, Clone, Copy)]
struct Layout {
    data: usize,
    penalty: usize,
    pull: usize,
    speed: usize,
}

impl VarProProblem {
    /// A problem on one knot vector per section, for points parameterized
    /// with exponent `parameterization` ([`centripetal_parameters`]).
    /// `fairing` is the order of its energy ([`fairing_weights`]) and the
    /// smoothing `λ`; [`knot_jacobian`](Self::knot_jacobian) knows the
    /// bending alone, order 2.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        sections: &[Vec<Vec2>],
        knots: Vec<Vec<f64>>,
        degree: usize,
        junctions: Vec<Junction>,
        ends: (End, End),
        parameterization: f64,
        fairing: (i32, f64),
        regularization: f64,
    ) -> Result<Self> {
        let (order, smoothing) = fairing;
        let num_sections = sections.len();
        if knots.len() != num_sections {
            bail!("Need one knot vector per section.");
        }
        for k in &knots {
            validate_knots(k, degree)?;
        }
        let data = chain_data(sections);
        let mut offsets = vec![0];
        for k in &knots {
            offsets.push(offsets.last().unwrap() + num_control_points(k, degree));
        }
        let total = *offsets.last().unwrap();
        let constraints = ChainConstraints::new(sections, &knots, degree, junctions, ends.0, ends.1, parameterization)?;
        let theta = constraints.initial_params();

        // The data term is a sum over the points and the penalty one term,
        // so the penalty is weighed by the point count: the smoothing is
        // against the mean squared distance, and more points of the same
        // outline do not turn it down.
        let weight = smoothing * data.len() as f64;
        // The penalty's root is its quadrature, for the bending
        // `√(mλ (T/T_s)³ w_q) B''(u_q)` at every node of every span, then
        // `√reg·I`, and `mλS` is built from the same rows.
        let rows = (smoothing > 0.0).then(|| fairing_weights(constraints.measures(), &knots, degree, order) * weight.sqrt());
        let fairing_energy = rows.as_ref().map(|rows| rows.transpose() * rows);
        let fairing_rows = rows.as_ref().map_or(0, DMatrix::nrows);
        let ridge = if regularization > 0.0 { total } else { 0 };
        let mut penalty_root = DMatrix::zeros(fairing_rows + ridge, total);
        if let Some(rows) = &rows {
            penalty_root.rows_mut(0, fairing_rows).copy_from(rows);
        }
        for i in 0..ridge {
            penalty_root[(fairing_rows + i, i)] = regularization.sqrt();
        }
        let bending_scales: Vec<f64> = if smoothing > 0.0 {
            section_scales(constraints.measures(), 2).iter().map(|f| f * weight.sqrt()).collect()
        } else {
            vec![0.0; num_sections]
        };
        let mut bending_starts = vec![0];
        if smoothing > 0.0 {
            for k in &knots {
                let rows = if degree >= 2 { nonempty_spans(k, degree).count() * bending_rule(degree).0.len() } else { 0 };
                bending_starts.push(bending_starts.last().unwrap() + rows);
            }
        }
        let center = data.iter().sum::<Vec2>() / data.len() as f64;

        // With smoothing a geometric junction can lower the bending energy by
        // changing α alone, running it to the end of its range; a weak pull of
        // ln(α/ratio) towards 0, weighed like the bending energy, keeps it inside.
        let spread = data.iter().map(|p| (p - center).norm_squared()).sum::<f64>() / data.len() as f64;
        let alpha_pull = if smoothing > 0.0 { (weight * ALPHA_PULL * spread).sqrt() } else { 0.0 };
        let num_pull_rows = if alpha_pull > 0.0 { constraints.num_alpha() } else { 0 };

        // The data residual only sees the curve at the points, so a converged fit
        // can open one parameter gap into a bulge between two neighbours. Rows on
        // the change of log speed (gap over chord) beyond its change in the
        // parameters of the points' spacing and beyond SPEED_SLACK rule such bulges out.
        // Coincident points and pairs across a junction are left out.
        let chords: Vec<f64> = data.windows(2).map(|w| (w[1] - w[0]).norm()).collect();
        let largest = chords.iter().copied().fold(0.0, f64::max);
        let moving: Vec<bool> = chords.iter().map(|&c| c > 1e-12 * largest.max(1e-300)).collect();
        let local: Vec<Vec<f64>> = sections.iter().map(|s| centripetal_parameters(s, parameterization)).collect();
        let reference = chain_parameters(&local, sections);
        // A gap belongs to the section that holds both its points (a shared
        // junction point is in both); the step between sections that share
        // no point belongs to neither.
        let gap_section: Vec<Option<usize>> = reference
            .windows(2)
            .map(|w| {
                let s = w[0].floor().min(num_sections as f64 - 1.0);
                (w[1] <= s + 1.0).then_some(s as usize)
            })
            .collect();
        let speed_pairs: Vec<usize> = (0..chords.len().saturating_sub(1))
            .filter(|&i| moving[i] && moving[i + 1] && gap_section[i].is_some() && gap_section[i] == gap_section[i + 1])
            .collect();
        let log_chords = chords.iter().zip(&moving).map(|(c, &m)| if m { c.ln() } else { 0.0 }).collect();
        let speed_pull = SPEED_PULL * spread.sqrt();

        let mut problem = VarProProblem {
            blocks: Blocks::new(sections),
            sections: sections.to_vec(),
            data_matrix: points_to_matrix(&data),
            data,
            knots,
            degree,
            constraints,
            theta,
            offsets,
            regularization,
            fairing_energy,
            penalty_gram: penalty_root.transpose() * &penalty_root,
            penalty_root,
            bending_scales,
            bending_starts,
            center,
            alpha_pull,
            num_pull_rows,
            speed_pull,
            speed_pairs,
            log_chords,
            speed_reference: vec![],
            reference,
            cache: RefCell::new(None),
        };
        problem.speed_reference = problem.speed_change(&problem.reference).0;
        Ok(problem)
    }

    pub fn num_sections(&self) -> usize {
        self.sections.len()
    }

    pub fn num_points(&self) -> usize {
        self.data.len()
    }

    pub fn num_params(&self) -> usize {
        self.constraints.num_params()
    }

    pub fn total_controls(&self) -> usize {
        *self.offsets.last().unwrap()
    }

    fn num_speed_rows(&self) -> usize {
        if self.speed_pull > 0.0 {
            self.speed_pairs.len()
        } else {
            0
        }
    }

    fn layout(&self) -> Layout {
        Layout {
            data: 2 * self.num_points(),
            penalty: 2 * self.penalty_root.nrows(),
            pull: self.num_pull_rows,
            speed: self.num_speed_rows(),
        }
    }

    /// Length of the residual vector.
    pub fn num_residuals(&self) -> usize {
        let l = self.layout();
        l.data + l.penalty + l.pull + l.speed
    }

    /// The chain parameters the points' spacing gives, per section.
    pub fn initial_parameters(&self) -> Vec<f64> {
        self.reference.clone()
    }

    /// Per-section slices of stacked control points.
    pub fn split_control_points(&self, p: &DMatrix<f64>) -> Vec<Vec<Vec2>> {
        self.offsets.windows(2).map(|w| matrix_to_points(&p.rows(w[0], w[1] - w[0]).into_owned())).collect()
    }

    /// The `(points, controls)` basis (or derivative) matrix of the chain.
    fn block_matrix(&self, u: &[f64], order: usize) -> SparseRows {
        let s = self.num_sections();
        SparseRows::new(u, &self.knots, &self.offsets, self.degree, order, |v| locate(v, s))
    }

    /// Solves the KKT system at `(u, θ)` unless that is the cached point.
    fn solve(&self, u: &[f64], theta: &[f64]) -> std::cell::Ref<'_, Solution> {
        let fresh = self.cache.borrow().as_ref().is_some_and(|s| s.u == u && s.theta == theta);
        if !fresh {
            let n = self.block_matrix(u, 0);
            let mut a = n.gram();
            if let Some(s) = &self.fairing_energy {
                a += s;
            }
            let constraints = self.constraints.build(theta);
            let kkt = KktSolver::new(&a, &constraints.c, self.regularization);
            // Solved for the offset from the centroid, so a singular system's
            // minimum-norm solution does not depend on where the data lie.
            let total = self.total_controls();
            let center = DMatrix::from_fn(total, 2, |_, k| self.center[k]);
            let centered = DMatrix::from_fn(self.num_points(), 2, |i, k| self.data[i][k] - self.center[k]);
            let rhs = n.tr_mul(&centered);
            let d = &constraints.d - &constraints.c * &center;
            let (offset, mu) = kkt.solve_full(&rhs, Some(&d));
            let p = offset + center;
            *self.cache.borrow_mut() = Some(Solution { u: u.to_vec(), theta: theta.to_vec(), n, p, mu, kkt, constraints });
        }
        std::cell::Ref::map(self.cache.borrow(), |s| s.as_ref().unwrap())
    }

    /// Optimal stacked control points `P*(u, θ)`, shape `(T, 2)`.
    pub fn control_points(&self, u: &[f64], theta: &[f64]) -> DMatrix<f64> {
        self.solve(u, theta).p.clone()
    }

    /// Change of log speed per speed pair, and the gaps.
    fn speed_change(&self, u: &[f64]) -> (Vec<f64>, Vec<f64>) {
        let gaps: Vec<f64> = u.windows(2).map(|w| (w[1] - w[0]).max(1e-300)).collect();
        let log_speed: Vec<f64> = gaps.iter().zip(&self.log_chords).map(|(g, c)| g.ln() - c).collect();
        let change = self.speed_pairs.iter().map(|&i| log_speed[i + 1] - log_speed[i]).collect();
        (change, gaps)
    }

    /// Residual: data rows `N P - D` and penalty rows `R(P - c)` (point-major),
    /// then the `α` pull rows and the speed rows. Also returns the stacked
    /// control points and the RMS of the data residual.
    pub fn residual(&self, u: &[f64], theta: &[f64]) -> (DVector<f64>, DMatrix<f64>, f64) {
        let solution = self.solve(u, theta);
        let layout = self.layout();
        let mut r = DVector::zeros(self.num_residuals());
        let fitted = solution.n.mul(&solution.p);
        let mut sum = 0.0;
        for i in 0..self.num_points() {
            for k in 0..2 {
                let value = fitted[(i, k)] - self.data_matrix[(i, k)];
                r[2 * i + k] = value;
                sum += value * value;
            }
        }
        let center = DMatrix::from_fn(self.total_controls(), 2, |_, k| self.center[k]);
        let penalty = &self.penalty_root * (&solution.p - center);
        for i in 0..penalty.nrows() {
            for k in 0..2 {
                r[layout.data + 2 * i + k] = penalty[(i, k)];
            }
        }
        let mut row = layout.data + layout.penalty;
        if layout.pull > 0 {
            for (_, value, _) in self.constraints.alpha_deviations(theta) {
                r[row] = self.alpha_pull * value;
                row += 1;
            }
        }
        if layout.speed > 0 {
            let (change, _) = self.speed_change(u);
            for (c, reference) in change.iter().zip(&self.speed_reference) {
                let excess = c - reference;
                if excess.abs() > SPEED_SLACK {
                    r[row] = self.speed_pull * (excess - excess.signum() * SPEED_SLACK);
                }
                row += 1;
            }
        }
        let rms = (sum / self.num_points() as f64).sqrt();
        (r, solution.p.clone(), rms)
    }

    /// Data and penalty rows of `∂r/∂x` for control-point sensitivities
    /// `dP[k]` (one `(T, m)` matrix per coordinate); the other rows are zero.
    fn stack(&self, n: &SparseRows, dp: [DMatrix<f64>; 2]) -> DMatrix<f64> {
        let layout = self.layout();
        let columns = dp[0].ncols();
        let mut j = DMatrix::zeros(self.num_residuals(), columns);
        for (k, dpk) in dp.iter().enumerate() {
            let penalty = &self.penalty_root * dpk;
            for col in 0..columns {
                let source = dpk.column(col);
                let source = source.as_slice();
                let mut target = j.column_mut(col);
                for i in 0..self.num_points() {
                    let (start, values) = n.row(i);
                    target[2 * i + k] = values.iter().zip(&source[start..start + values.len()]).map(|(a, b)| a * b).sum();
                }
                for i in 0..penalty.nrows() {
                    target[layout.data + 2 * i + k] = penalty[(i, col)];
                }
            }
        }
        j
    }

    /// Exact `∂r/∂u`, shape `(residuals, N)`.
    ///
    /// A point exactly on a junction (an integer `u`) is evaluated on the
    /// section that starts there, so its column is the derivative from the
    /// right. No fit uses it: such a point's parameter is its integer, not
    /// an unknown ([`Blocks`]).
    pub fn jacobian(&self, u: &[f64], theta: &[f64]) -> DMatrix<f64> {
        let f = self.point_jacobian(u, theta);
        let layout = self.layout();
        let rows = self.num_residuals();
        let mut jac = DMatrix::zeros(rows, self.num_points());
        let rh = &self.penalty_root * &f.h;
        let (points, penalties) = (f.nh.nrows(), rh.nrows());
        let (nh, rh) = (f.nh.as_slice(), rh.as_slice());
        for (j, column) in jac.as_mut_slice().chunks_exact_mut(rows).enumerate() {
            let (data, rest) = column.split_at_mut(layout.data);
            let penalty = &mut rest[..layout.penalty];
            for k in 0..2 {
                for (c, &w) in f.weights(k, j).iter().enumerate() {
                    let control = f.first[j] + c;
                    let source = &nh[control * points..(control + 1) * points];
                    for (target, value) in data.iter_mut().skip(k).step_by(2).zip(source) {
                        *target += w * value;
                    }
                    let source = &rh[control * penalties..(control + 1) * penalties];
                    for (target, value) in penalty.iter_mut().skip(k).step_by(2).zip(source) {
                        *target += w * value;
                    }
                }
                data[2 * j + k] += f.tangent[(j, k)];
            }
        }
        for &(row, i, a, b) in &f.speed {
            jac[(row, i)] += a;
            jac[(row, i + 1)] -= a + b;
            jac[(row, i + 2)] += b;
        }
        jac
    }

    /// `∂r/∂u` in factored form.
    ///
    /// `dP_jk = H (dN_jᵀ M_jk - N_jᵀ Tg_jk)`, with `H` the control block of
    /// `K⁻¹`. The right-hand side is nonzero only on point `j`'s knot span,
    /// so the data and penalty rows of column `j` combine a few columns of
    /// `N H` and `R H` instead of solving and multiplying out a dense column.
    fn point_jacobian(&self, u: &[f64], theta: &[f64]) -> PointJacobian {
        let solution = self.solve(u, theta);
        let dn = self.block_matrix(u, 1);
        let n = &solution.n;
        let tangent = dn.mul(&solution.p);
        let misfit = &self.data_matrix - n.mul(&solution.p);
        let total = self.total_controls();
        let h = solution.kkt.solve(&DMatrix::identity(total, total), None);
        let nh = n.mul(&h);
        let points = self.num_points();
        let span = |j: usize| {
            let ((d_start, d_values), (n_start, n_values)) = (dn.row(j), n.row(j));
            (d_start.min(n_start), (d_start + d_values.len()).max(n_start + n_values.len()))
        };
        let width = (0..points).map(|j| span(j).1 - span(j).0).max().unwrap_or(0);
        // Every point's weights start where `width` of them still fit.
        let first: Vec<usize> = (0..points).map(|j| span(j).0.min(total - width)).collect();
        let mut weights = [vec![0.0; points * width], vec![0.0; points * width]];
        for j in 0..points {
            let (d_start, d_values) = dn.row(j);
            let (n_start, n_values) = n.row(j);
            for (k, weights) in weights.iter_mut().enumerate() {
                let w = &mut weights[j * width..(j + 1) * width];
                for (c, v) in d_values.iter().enumerate() {
                    w[d_start - first[j] + c] += v * misfit[(j, k)];
                }
                for (c, v) in n_values.iter().enumerate() {
                    w[n_start - first[j] + c] -= v * tangent[(j, k)];
                }
            }
        }
        let layout = self.layout();
        let mut speed = Vec::new();
        if layout.speed > 0 {
            let first_row = layout.data + layout.penalty + layout.pull;
            let (change, gaps) = self.speed_change(u);
            for (row, (&i, (c, reference))) in self.speed_pairs.iter().zip(change.iter().zip(&self.speed_reference)).enumerate() {
                if (c - reference).abs() > SPEED_SLACK {
                    speed.push((first_row + row, i, self.speed_pull / gaps[i], self.speed_pull / gaps[i + 1]));
                }
            }
        }
        PointJacobian { nh, h, tangent, first, weights, width, speed }
    }

    /// `(J_uᵀ J_u, J_uᵀ X)` for `J_u = ∂r/∂u` without forming `J_u`: its
    /// data and penalty rows are `[N H; R H] W_k` plus the tangents on the
    /// diagonal, so `J_uᵀ J_u` needs only `G = (N H)ᵀ N H + Hᵀ (RᵀR) H` and
    /// the few weights of each column. `R` has a row for every quadrature
    /// node, several times as many as control points: it enters through
    /// `RᵀR` and `Rᵀ X`, never as `R H`. `X` has one row per residual.
    pub fn normal_equations(&self, u: &[f64], theta: &[f64], x: &DMatrix<f64>) -> (DMatrix<f64>, DMatrix<f64>) {
        let f = self.point_jacobian(u, theta);
        let layout = self.layout();
        let points = self.num_points();
        let g = f.nh.transpose() * &f.nh + f.h.transpose() * (&self.penalty_gram * &f.h);
        let total = g.nrows();
        // Ŵ = [W_0; W_1], the weights as dense (2T, N) columns: T is small,
        // so dense products beat sparse loops over the N² pairs.
        let mut w = DMatrix::zeros(2 * total, points);
        for j in 0..points {
            for k in 0..2 {
                w.view_mut((k * total + f.first[j], j), (f.width, 1)).copy_from_slice(f.weights(k, j));
            }
        }
        // Y = diag(G, G) Ŵ / 2 + [diag(t_0) N H, diag(t_1) N H]ᵀ, so that
        // J_uᵀ J_u - diag(t_0² + t_1²) = ŴᵀY + (ŴᵀY)ᵀ.
        let mut y = DMatrix::zeros(2 * total, points);
        for k in 0..2 {
            let mut block = y.rows_mut(k * total, total);
            block.gemm(0.5, &g, &w.rows(k * total, total), 0.0);
            for j in 0..points {
                block.column_mut(j).axpy(f.tangent[(j, k)], &f.nh.row(j).transpose(), 1.0);
            }
        }
        let half = w.transpose() * y;
        let mut normal = &half + half.transpose();
        for j in 0..points {
            normal[(j, j)] += f.tangent[(j, 0)].powi(2) + f.tangent[(j, 1)].powi(2);
        }
        // J_uᵀ X = Σ_k W_kᵀ ((N H)ᵀ X_data,k + (R H)ᵀ X_penalty,k) + t_k ⊙ X_data,k.
        let mut picked = DMatrix::zeros(2 * total, x.ncols());
        let mut cross = DMatrix::zeros(points, x.ncols());
        for k in 0..2 {
            let data = DMatrix::from_fn(points, x.ncols(), |i, c| x[(2 * i + k, c)]);
            let penalty = DMatrix::from_fn(self.penalty_root.nrows(), x.ncols(), |i, c| x[(layout.data + 2 * i + k, c)]);
            let penalty = self.penalty_root.transpose() * penalty;
            picked.rows_mut(k * total, total).copy_from(&(f.nh.transpose() * &data + f.h.transpose() * penalty));
            for j in 0..points {
                cross.row_mut(j).zip_apply(&data.row(j), |c, d| *c += f.tangent[(j, k)] * d);
            }
        }
        cross += w.transpose() * picked;
        for &(row, i, a, b) in &f.speed {
            let entries = [(i, a), (i + 1, -(a + b)), (i + 2, b)];
            for &(p, vp) in &entries {
                for &(q, vq) in &entries {
                    normal[(p, q)] += vp * vq;
                }
                for col in 0..x.ncols() {
                    cross[(p, col)] += vp * x[(row, col)];
                }
            }
        }
        (normal, cross)
    }

    /// Exact `∂r/∂θ`, shape `(residuals, num_params)`.
    pub fn parameter_jacobian(&self, u: &[f64], theta: &[f64]) -> DMatrix<f64> {
        let m = self.num_params();
        if m == 0 {
            return DMatrix::zeros(self.num_residuals(), 0);
        }
        let solution = self.solve(u, theta);
        let total = self.total_controls();
        let rows = solution.constraints.c.nrows();
        let dp = [0, 1].map(|k| {
            let mut rhs = DMatrix::zeros(total, m);
            let mut d_rhs = DMatrix::zeros(rows, m);
            for (i, dc) in solution.constraints.dc.iter().enumerate() {
                rhs.set_column(i, &(-(dc.transpose() * solution.mu.column(k))));
                d_rhs.set_column(i, &(-(dc * solution.p.column(k))));
            }
            solution.kkt.solve(&rhs, Some(&d_rhs))
        });
        let mut jac = self.stack(&solution.n, dp);
        let layout = self.layout();
        if layout.pull > 0 {
            let first = layout.data + layout.penalty;
            for (row, (slot, _, derivative)) in self.constraints.alpha_deviations(theta).into_iter().enumerate() {
                jac[(first + row, slot)] = self.alpha_pull * derivative;
            }
        }
        jac
    }

    /// Exact `∂r/∂t` for the interior knots of the sections marked `free`,
    /// section after section in knot order, shape `(residuals, knots)`.
    ///
    /// A knot moves the basis rows of the points near it (`dN`), the
    /// penalty rows of the spans near it (`dR`, through the basis, the
    /// quadrature nodes and their weights) and, near a section's ends, its
    /// end-derivative coefficients (`dC`). With `X = P - c` and misfit
    /// `M = D - N P` the control points move by the solution of the
    /// differentiated KKT system, the one of the `u` and `θ` columns:
    ///
    /// ```text
    /// K [dP; dμ] = [dNᵀM - Nᵀ dN P - dRᵀ R X - Rᵀ dR X - dCᵀμ ; -dC P]
    /// ```
    ///
    /// and the data and penalty rows by `dN P + N dP` and `dR X + R dP`;
    /// the junction pull and speed rows do not depend on the knots. (They
    /// were forward differences of fresh solves, each step taken in the
    /// direction the points run, with a rounding noise that was not the
    /// same for mirror-image knots.)
    pub fn knot_jacobian(&self, u: &[f64], theta: &[f64], free: &[bool]) -> DMatrix<f64> {
        let p = self.degree;
        let width = p + 1;
        let sections = self.num_sections();
        // Column of each free section's first interior knot (index p + 1).
        let mut first_column = vec![None; sections];
        let mut columns = 0;
        for s in 0..sections {
            if free.get(s).copied().unwrap_or(false) {
                first_column[s] = Some(columns);
                columns += num_control_points(&self.knots[s], p) - p - 1;
            }
        }
        let rows = self.num_residuals();
        if columns == 0 {
            return DMatrix::zeros(rows, 0);
        }
        let column_of = |s: usize, knot: usize| first_column[s].map(|c| c + knot - p - 1);
        // Interior knots `knot` of section `s` that the span `span` depends on.
        let near = |s: usize, span: usize| {
            let n = num_control_points(&self.knots[s], p);
            (span + 1).saturating_sub(p).max(p + 1)..=(span + p).min(n - 1)
        };

        let solution = self.solve(u, theta);
        let total = self.total_controls();
        let x = DMatrix::from_fn(total, 2, |i, k| solution.p[(i, k)] - self.center[k]);
        let misfit = &self.data_matrix - solution.n.mul(&solution.p);
        let rx = &self.penalty_root * &x;
        // (row, first control, derivatives) per column.
        type Entries = Vec<Vec<(usize, usize, Vec<f64>)>>;
        let mut dn: Entries = vec![Vec::new(); columns];
        for (j, &value) in u.iter().enumerate() {
            let (s, local) = locate(value, sections);
            if first_column[s].is_none() {
                continue;
            }
            let local = local.clamp(0.0, 1.0);
            let span = find_span(&self.knots[s], p, local);
            for knot in near(s, span) {
                let ders = derivatives_of(&seeded(&self.knots[s], knot), p, span, Dual::from(local), 0);
                let values: Vec<f64> = ders[..width].iter().map(|v| v.d).collect();
                dn[column_of(s, knot).unwrap()].push((j, self.offsets[s] + span - p, values));
            }
        }
        let mut dr: Entries = vec![Vec::new(); columns];
        if self.fairing_energy.is_some() && p >= 2 {
            let (nodes, weights) = bending_rule(p);
            for s in (0..sections).filter(|&s| first_column[s].is_some()) {
                let scale = self.bending_scales[s];
                let mut row = self.bending_starts[s];
                for span in nonempty_spans(&self.knots[s], p) {
                    for knot in near(s, span) {
                        let rows = span_bending_rows(&seeded(&self.knots[s], knot), p, span, &nodes, &weights);
                        let column = column_of(s, knot).unwrap();
                        for (q, chunk) in rows.chunks_exact(width).enumerate() {
                            dr[column].push((row + q, self.offsets[s] + span - p, chunk.iter().map(|v| scale * v.d).collect()));
                        }
                    }
                    row += nodes.len();
                }
            }
        }
        let mut dc: Vec<Option<DMatrix<f64>>> = vec![None; columns];
        for s in (0..sections).filter(|&s| first_column[s].is_some()) {
            for knot in p + 1..num_control_points(&self.knots[s], p) {
                dc[column_of(s, knot).unwrap()] = self.constraints.knot_derivative(theta, &self.knots[s], s, knot);
            }
        }

        // The right-hand sides, and dN P and dR X for the rows.
        let constraint_rows = solution.constraints.c.nrows();
        let mut rhs = [DMatrix::zeros(total, columns), DMatrix::zeros(total, columns)];
        let mut d_rhs = [DMatrix::zeros(constraint_rows, columns), DMatrix::zeros(constraint_rows, columns)];
        let mut jac = DMatrix::zeros(rows, columns);
        let layout = self.layout();
        for column in 0..columns {
            for (k, (rhs, d_rhs)) in rhs.iter_mut().zip(d_rhs.iter_mut()).enumerate() {
                let mut target = rhs.column_mut(column);
                for (j, start, values) in &dn[column] {
                    let moved: f64 = values.iter().enumerate().map(|(c, v)| v * solution.p[(start + c, k)]).sum();
                    jac[(2 * j + k, column)] += moved;
                    for (c, v) in values.iter().enumerate() {
                        target[start + c] += v * misfit[(*j, k)];
                    }
                    let (n_start, n_values) = solution.n.row(*j);
                    for (c, v) in n_values.iter().enumerate() {
                        target[n_start + c] -= v * moved;
                    }
                }
                for (row, start, values) in &dr[column] {
                    let moved: f64 = values.iter().enumerate().map(|(c, v)| v * x[(start + c, k)]).sum();
                    jac[(layout.data + 2 * row + k, column)] += moved;
                    for (c, v) in values.iter().enumerate() {
                        target[start + c] -= v * rx[(*row, k)];
                    }
                    target.axpy(-moved, &self.penalty_root.row(*row).transpose(), 1.0);
                }
                if let Some(dc) = &dc[column] {
                    target.axpy(-1.0, &(dc.transpose() * solution.mu.column(k)), 1.0);
                    d_rhs.set_column(column, &(-(dc * solution.p.column(k))));
                }
            }
        }
        for k in 0..2 {
            let dp = solution.kkt.solve(&rhs[k], Some(&d_rhs[k]));
            let moved = solution.n.mul(&dp);
            let penalty = &self.penalty_root * &dp;
            for column in 0..columns {
                for i in 0..self.num_points() {
                    jac[(2 * i + k, column)] += moved[(i, column)];
                }
                for i in 0..penalty.nrows() {
                    jac[(layout.data + 2 * i + k, column)] += penalty[(i, column)];
                }
            }
        }
        jac
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::airfoil::Naca4;
    use crate::{open_uniform_knots, CENTRIPETAL};

    fn sections() -> Vec<Vec<Vec2>> {
        let points = Naca4::new("2412", true).unwrap().points(21);
        vec![points[..21].to_vec(), points[20..].to_vec()]
    }

    #[test]
    fn jacobians_match_finite_differences() {
        let sections = sections();
        let knots = vec![open_uniform_knots(5, 9).unwrap(); 2];
        let junction = Junction::new(3, true, true).unwrap();
        let problem = VarProProblem::new(&sections, knots, 5, vec![junction], (End::default(), End::default()), CENTRIPETAL, (2, 1e-3), 1e-12).unwrap();
        let mut u = problem.initial_parameters();
        // move off the centripetal start so the speed rows are active somewhere
        u[5] += 0.02;
        let theta = vec![0.2, 0.1, -0.05];
        let (r0, _, _) = problem.residual(&u, &theta);
        let ju = problem.jacobian(&u, &theta);
        for j in [3, 5, 20, 30] {
            let mut v = u.clone();
            let h = 1e-7;
            v[j] += h;
            let fd = (problem.residual(&v, &theta).0 - &r0) / h;
            let err = (fd - ju.column(j)).abs().max();
            assert!(err < 1e-5 * (1.0 + ju.column(j).abs().max()), "u column {j}: {err}");
        }
        let jt = problem.parameter_jacobian(&u, &theta);
        for j in 0..3 {
            let mut t = theta.clone();
            let h = 1e-7;
            t[j] += h;
            let fd = (problem.residual(&u, &t).0 - &r0) / h;
            let err = (fd - jt.column(j)).abs().max();
            assert!(err < 1e-5 * (1.0 + jt.column(j).abs().max()), "theta column {j}: {err}");
        }
    }

    /// The knot columns are the derivatives of the residual: of the basis
    /// rows, the penalty rows (basis, nodes and weights) and the junction
    /// rows of a G3 chain, through the solve.
    #[test]
    fn knot_jacobian_matches_finite_differences() {
        let sections = sections();
        let knots = vec![crate::clamped_knots(5, &[0.15, 0.3, 0.55, 0.8]), crate::clamped_knots(5, &[0.1, 0.35, 0.5, 0.75])];
        let (g3, ends) = (vec![Junction::new(3, true, true).unwrap()], (End::default(), End::default()));
        let problem = |knots: Vec<Vec<f64>>| VarProProblem::new(&sections, knots, 5, g3.clone(), ends, CENTRIPETAL, (2, 1e-9), 1e-12).unwrap();
        let base = problem(knots.clone());
        let mut u = base.initial_parameters();
        u[5] += 0.02;
        let theta = vec![0.2, 0.1, -0.05];
        let jac = base.knot_jacobian(&u, &theta, &[true, true]);
        assert_eq!(jac.ncols(), 8);
        // Only the second section's knots.
        assert!((base.knot_jacobian(&u, &theta, &[false, true]) - jac.columns(4, 4)).amax() < 1e-14 * jac.amax());
        for column in 0..8 {
            let (s, k) = (column / 4, 6 + column % 4);
            // Central differences of fresh solves: at 1e-7 their rounding
            // is 4e-6 of a column, at 1e-5 under 1e-7.
            let h = 1e-5;
            let shifted = |by: f64| {
                let mut moved = knots.clone();
                moved[s][k] += by;
                problem(moved).residual(&u, &theta).0
            };
            let fd = (shifted(h) - shifted(-h)) / (2.0 * h);
            let err = (&fd - jac.column(column)).amax();
            assert!(err < 1e-6 * jac.column(column).amax(), "knot {k} of section {s}: {err:e} of {:e}", jac.column(column).amax());
        }
    }

    /// The penalty rows and the knot columns have no preferred end: the
    /// problem of the points listed backwards, on the mirrored knots, has
    /// the same residual with its rows reversed and the same knot columns
    /// with their signs turned, to rounding. (With the Cholesky root of the
    /// penalty the knot columns of the two listings were different models.)
    #[test]
    fn reversed_points_give_the_reversed_knot_jacobian() {
        let forward = sections();
        let backward: Vec<Vec<Vec2>> = forward.iter().rev().map(|s| s.iter().rev().copied().collect()).collect();
        let knots = vec![crate::clamped_knots(5, &[0.15, 0.3, 0.55, 0.8]), crate::clamped_knots(5, &[0.1, 0.35, 0.5, 0.75])];
        let mirrored: Vec<Vec<f64>> = knots.iter().rev().map(|k| k.iter().rev().map(|t| 1.0 - t).collect()).collect();
        let (g3, ends) = (vec![Junction::new(3, true, true).unwrap()], (End::default(), End::default()));
        let problem =
            |sections: &[Vec<Vec2>], knots: Vec<Vec<f64>>| VarProProblem::new(sections, knots, 5, g3.clone(), ends, CENTRIPETAL, (2, 1e-9), 1e-12).unwrap();
        let (one, other) = (problem(&forward, knots), problem(&backward, mirrored));
        let mut u = one.initial_parameters();
        u[5] += 0.02;
        u[30] -= 0.01;
        let v: Vec<f64> = u.iter().rev().map(|t| 2.0 - t).collect();
        let (theta, phi) = (vec![0.2, 0.1, -0.05], vec![-0.2, 0.1, 0.05]);
        let layout = one.layout();
        let bending = one.bending_starts[2];
        // Row of the reversed problem that holds a row of the forward one.
        let mirror = |row: usize| {
            if row < layout.data {
                layout.data - 2 + 2 * (row % 2) - row
            } else if row < layout.data + layout.penalty {
                let (i, k) = ((row - layout.data) / 2, (row - layout.data) % 2);
                let j = if i < bending { bending - 1 - i } else { bending + layout.penalty / 2 - 1 - i };
                layout.data + 2 * j + k
            } else {
                row
            }
        };
        let (r, s) = (one.residual(&u, &theta).0, other.residual(&v, &phi).0);
        let rows = layout.data + layout.penalty;
        let off = (0..rows).map(|i| (r[i] - s[mirror(i)]).abs()).fold(0.0, f64::max);
        assert!(off < 1e-11 * r.amax(), "residual {off:e}");
        let (a, b) = (one.knot_jacobian(&u, &theta, &[true, true]), other.knot_jacobian(&v, &phi, &[true, true]));
        for column in 0..8 {
            let partner = 7 - column;
            let off = (0..a.nrows()).map(|i| (a[(i, column)] + b[(mirror(i), partner)]).abs()).fold(0.0, f64::max);
            assert!(off < 1e-10 * a.column(column).amax(), "knot column {column}: {off:e} of {:e}", a.column(column).amax());
        }
    }

    /// `(P - c)ᵀ λS (P - c)` of a problem without ridge.
    fn penalty(problem: &VarProProblem, p: &DMatrix<f64>) -> f64 {
        let center = DMatrix::from_fn(p.nrows(), 2, |_, k| problem.center[k]);
        (&problem.penalty_root * (p - center)).norm_squared()
    }

    /// The penalty is the curve's: the same curve written on refined knots
    /// (here packed towards the nose, where the trace scaling once weighed
    /// an unchanged curve less) has the same penalty, and data moved and
    /// scaled with the curve scale it like the squared distances.
    #[test]
    fn the_penalty_measures_the_curve() {
        let sections = sections();
        let problem = |sections: &[Vec<Vec2>], knots: Vec<Vec<f64>>| {
            VarProProblem::new(sections, knots, 5, vec![Junction::new(2, true, true).unwrap()], (End::default(), End::default()), CENTRIPETAL, (2, 1e-9), 0.0)
                .unwrap()
        };
        let uniform = vec![open_uniform_knots(5, 9).unwrap(); 2];
        let one = problem(&sections, uniform.clone());
        let u = one.initial_parameters();
        let p = one.control_points(&u, &one.theta);
        let base = penalty(&one, &p);
        assert!(base > 0.0);
        // Knots inserted where the upper section ends and the lower starts,
        // each by Boehm's rule (the curve unchanged to rounding).
        let refine = |knots: &[f64], points: &[Vec2], at: &[f64]| {
            let (mut t, mut q) = (knots.to_vec(), points.to_vec());
            for &x in at {
                let k = crate::basis::find_span(&t, 5, x);
                q = (0..=q.len())
                    .map(|i| {
                        if i + 5 <= k {
                            q[i]
                        } else if i > k {
                            q[i - 1]
                        } else {
                            let a = (x - t[i]) / (t[i + 5] - t[i]);
                            q[i - 1] * (1.0 - a) + q[i] * a
                        }
                    })
                    .collect();
                t.insert(k + 1, x);
            }
            (t, q)
        };
        let split = one.split_control_points(&p);
        let (t0, q0) = refine(&uniform[0], &split[0], &[0.9, 0.95, 0.97]);
        let (t1, q1) = refine(&uniform[1], &split[1], &[0.01, 0.03, 0.05, 0.07]);
        let refined = problem(&sections, vec![t0, t1]);
        let stacked = points_to_matrix(&[q0, q1].concat());
        let again = penalty(&refined, &stacked);
        assert!((again - base).abs() < 1e-9 * base, "{base} {again}");
        // Moved and scaled: the penalty scales like a squared distance.
        let (scale, shift) = (37.5, Vec2::new(-1e3, 250.0));
        let moved: Vec<Vec<Vec2>> = sections.iter().map(|s| s.iter().map(|q| q * scale + shift).collect()).collect();
        let other = problem(&moved, uniform);
        let p_moved = p.map_with_location(|_, k, v| v * scale + shift[k]);
        let again = penalty(&other, &p_moved);
        assert!((again - scale * scale * base).abs() < 1e-9 * scale * scale * base, "{base} {again}");
    }

    /// The penalty is that of the chain as one curve over the data's
    /// parameter: a Bézier curve fitted as one section, and the same curve
    /// cut where a data point's centripetal parameter puts it and fitted as
    /// two, bend the same, at any data point.
    #[test]
    fn the_same_curve_cut_at_a_point_bends_the_same() {
        let points: Vec<Vec2> =
            (0..21).map(|i| (i as f64 / 20.0).powf(1.6) * 2.5).map(|a: f64| Vec2::new(a.cos(), 0.3 * a.sin() + 0.1 * a)).collect();
        let curve: Vec<Vec2> = (0..6).map(|i| Vec2::new(i as f64 * 0.2, ((i * i * 3) % 5) as f64 * 0.1 - 0.17)).collect();
        let bezier = open_uniform_knots(5, 6).unwrap();
        let problem = |sections: &[Vec<Vec2>]| {
            let junctions = vec![Junction::new(0, false, true).unwrap(); sections.len() - 1];
            VarProProblem::new(sections, vec![bezier.clone(); sections.len()], 5, junctions, (End::default(), End::default()), CENTRIPETAL, (2, 1e-9), 0.0)
                .unwrap()
        };
        let whole = penalty(&problem(std::slice::from_ref(&points)), &points_to_matrix(&curve));
        assert!(whole > 0.0);
        let t = centripetal_parameters(&points, CENTRIPETAL);
        for j in [3, 10, 17] {
            // De Casteljau at the point's parameter: the pieces over [0, t] and [t, 1].
            let mut rows = vec![curve.clone()];
            while rows.last().unwrap().len() > 1 {
                let last = rows.last().unwrap();
                rows.push(last.windows(2).map(|w| w[0] * (1.0 - t[j]) + w[1] * t[j]).collect());
            }
            let first: Vec<Vec2> = rows.iter().map(|r| r[0]).collect();
            let second: Vec<Vec2> = rows.iter().rev().map(|r| r[r.len() - 1]).collect();
            let cut = problem(&[points[..=j].to_vec(), points[j..].to_vec()]);
            let again = penalty(&cut, &points_to_matrix(&[first, second].concat()));
            assert!((again - whole).abs() < 1e-10 * whole, "cut at {j}: {whole:e} {again:e}");
        }
    }

    #[test]
    #[ignore = "timing; cargo test --release -p bspline-varpro normal_equations_timing -- --ignored --nocapture"]
    fn normal_equations_timing() {
        // One section of 259 points and 40 controls, the size of a tolerance
        // fit of a finely sampled airfoil.
        let points = Naca4::new("2412", true).unwrap().points(130);
        let knots = vec![open_uniform_knots(5, 40).unwrap()];
        let problem = VarProProblem::new(&[points], knots, 5, vec![], (End::default(), End::default()), CENTRIPETAL, (2, 1e-3), 1e-12).unwrap();
        let u = problem.initial_parameters();
        let r = problem.residual(&u, &[]).0;
        let x = DMatrix::from_column_slice(r.len(), 1, r.as_slice());
        let repeats = 200;
        let start = web_time::Instant::now();
        for _ in 0..repeats {
            std::hint::black_box(problem.normal_equations(&u, &[], &x));
        }
        println!("normal equations {:.3} ms", start.elapsed().as_secs_f64() * 1e3 / repeats as f64);
        let start = web_time::Instant::now();
        for _ in 0..repeats {
            std::hint::black_box(problem.point_jacobian(&u, &[]));
        }
        println!("point jacobian {:.3} ms", start.elapsed().as_secs_f64() * 1e3 / repeats as f64);
        let start = web_time::Instant::now();
        for i in 0..repeats {
            let mut v = u.clone();
            v[1 + i % 200] += 1e-12;
            std::hint::black_box(problem.residual(&v, &[]));
        }
        println!("residual (fresh solve) {:.3} ms", start.elapsed().as_secs_f64() * 1e3 / repeats as f64);
    }

    #[test]
    fn normal_equations_match_the_dense_jacobian() {
        let sections = sections();
        let knots = vec![open_uniform_knots(5, 9).unwrap(); 2];
        let junction = Junction::new(3, true, true).unwrap();
        let problem = VarProProblem::new(&sections, knots, 5, vec![junction], (End::default(), End::default()), CENTRIPETAL, (2, 1e-3), 1e-12).unwrap();
        let mut u = problem.initial_parameters();
        u[5] += 0.02;
        u[30] -= 0.03;
        let theta = vec![0.2, 0.1, -0.05];
        let (r, _, _) = problem.residual(&u, &theta);
        let jt = problem.parameter_jacobian(&u, &theta);
        let mut x = DMatrix::zeros(r.len(), 1 + jt.ncols());
        x.set_column(0, &r);
        x.view_mut((0, 1), jt.shape()).copy_from(&jt);
        let ju = problem.jacobian(&u, &theta);
        assert!(problem.speed_pull > 0.0 && ju.rows(r.len() - problem.num_speed_rows(), problem.num_speed_rows()).amax() > 0.0);
        let (normal, cross) = problem.normal_equations(&u, &theta, &x);
        let expected = ju.transpose() * &ju;
        assert!((&normal - &expected).amax() <= 1e-10 * expected.amax(), "JᵀJ {}", (&normal - &expected).amax());
        let expected = ju.transpose() * &x;
        assert!((&cross - &expected).amax() <= 1e-10 * expected.amax(), "JᵀX {}", (&cross - &expected).amax());
    }
}
