//! Equality-constrained least squares through the KKT system.

use nalgebra::{DMatrix, Dyn, LU};

use crate::linalg::CompleteOrthogonal;

/// Pivots below this fraction of the largest count as zero in the
/// null-space solve's rank-revealing factorizations: of the equilibrated
/// constraints, and of the problem on their null space.
const RCOND: f64 = 1e-12;

/// The factored KKT matrix `[[H, Cᵀ], [C, 0]]` for repeated solves, `H` the
/// problem's normal matrix, its ridge included.
///
/// Every constraint row is scaled first, to the size of `H` (its largest
/// diagonal entry), and its right-hand side with it. The rows of a high
/// continuity order have entries of the order of `(n - p)^r` (4.5e7 for G3
/// at 80 control points), those of `H` are of order 1 without smoothing and
/// grow with the smoothing, the points and the control points (2e7 at a
/// smoothing of 1e-3 and 60 control points a section). Side by side
/// unscaled, or with the rows of `C` scaled to 1, the two made pivots of
/// very different sizes, which failed the regularity test while the problem
/// was regular. Scaling a row changes neither the solution nor the
/// constraint it states, only its multiplier, which is scaled back before
/// it is returned.
///
/// A (nearly) singular matrix is solved on the null space of the
/// constraints instead: the control points that meet them (in least squares
/// if they conflict) at the smallest norm, and among those that minimize
/// `xᵀHx - 2bᵀx` the one of the smallest norm. The callers solve
/// for the control points' offsets from the data centroid, so this is the
/// offset nearest the centroid and does not depend on where the data lie.
/// The pseudo-inverse of the whole unscaled matrix, used before, gives the
/// same control points where the constraints are consistent: with
/// `H` positive semidefinite, the null space of the matrix is the
/// control points that `H` and `C` both leave free times the
/// multipliers that `Cᵀ` leaves free, so the norm of the multipliers does
/// not pull on the control points. It differs only where the constraints
/// conflict, trading their residual against the data's. Its fault was the
/// scale: its cutoff, `1e-12` of the largest singular value, was set by the
/// largest constraint row, as was the regularity test.
pub struct KktSolver {
    num_controls: usize,
    /// What each constraint row was divided by (1 for a zero row).
    scales: Vec<f64>,
    method: Method,
}

enum Method {
    Lu(LU<f64, Dyn, Dyn>),
    /// `x = C⁺d + Z M⁺ Zᵀ(b - H C⁺d)` and `μ = (C⁺)ᵀ(b - H x)`, for the
    /// scaled `C` and `d` and `M = ZᵀHZ`.
    NullSpace { h: DMatrix<f64>, c_pinv: DMatrix<f64>, z: DMatrix<f64>, reduced: Box<CompleteOrthogonal> },
}

impl KktSolver {
    pub fn new(h: DMatrix<f64>, c: &DMatrix<f64>) -> Self {
        let (c, scales) = equilibrated(c, h.diagonal().amax());
        let k = assemble(&h, &c);
        let (n, size) = (h.nrows(), k.nrows());
        let lu = k.lu();
        let pivots: Vec<f64> = lu.u().diagonal().iter().map(|v| v.abs()).collect();
        let largest = pivots.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let smallest = pivots.iter().copied().fold(f64::INFINITY, f64::min);
        let (largest, smallest) = if pivots.is_empty() { (1.0, 1.0) } else { (largest, smallest) };
        let regular = pivots.iter().all(|p| p.is_finite()) && smallest > size as f64 * f64::EPSILON * largest;
        let method = if regular { Method::Lu(lu) } else { null_space(h, &c) };
        KktSolver { num_controls: n, scales, method }
    }

    /// Solves `K [x; μ] = [rhs; d]` (`d = None` means zeros) for every column
    /// of `rhs`; returns `(x, μ)`, the multipliers of the rows as given.
    pub fn solve_full(&self, rhs: &DMatrix<f64>, d: Option<&DMatrix<f64>>) -> (DMatrix<f64>, DMatrix<f64>) {
        let (n, rows, columns) = (self.num_controls, self.scales.len(), rhs.ncols());
        let mut scaled = DMatrix::zeros(rows, columns);
        if let Some(d) = d {
            scaled.copy_from(d);
            for (mut row, scale) in scaled.row_iter_mut().zip(&self.scales) {
                row /= *scale;
            }
        }
        let (x, mut mu) = match &self.method {
            Method::Lu(lu) => {
                let mut full = DMatrix::zeros(n + rows, columns);
                full.view_mut((0, 0), rhs.shape()).copy_from(rhs);
                full.view_mut((n, 0), scaled.shape()).copy_from(&scaled);
                let solution = lu.solve(&full).unwrap_or_else(|| DMatrix::from_element(n + rows, columns, f64::NAN));
                (solution.rows(0, n).into_owned(), solution.rows(n, rows).into_owned())
            }
            Method::NullSpace { h, c_pinv, z, reduced } => {
                let start = c_pinv * &scaled;
                let x = &start + z * reduced.solve(&(z.transpose() * (rhs - h * &start)));
                let mu = c_pinv.transpose() * (rhs - h * &x);
                (x, mu)
            }
        };
        // The scaled row `C_i / s_i` carries the multiplier `s_i μ_i`.
        for (mut row, scale) in mu.row_iter_mut().zip(&self.scales) {
            row /= *scale;
        }
        (x, mu)
    }

    /// The control-point block of [`solve_full`](Self::solve_full).
    pub fn solve(&self, rhs: &DMatrix<f64>, d: Option<&DMatrix<f64>>) -> DMatrix<f64> {
        self.solve_full(rhs, d).0
    }
}

/// The KKT matrix of `h` and the scaled constraint rows `c`.
fn assemble(h: &DMatrix<f64>, c: &DMatrix<f64>) -> DMatrix<f64> {
    let n = h.nrows();
    let size = n + c.nrows();
    let mut k = DMatrix::zeros(size, size);
    k.view_mut((0, 0), (n, n)).copy_from(h);
    k.view_mut((0, n), (n, c.nrows())).copy_from(&c.transpose());
    k.view_mut((n, 0), c.shape()).copy_from(c);
    k
}

/// The constraint rows scaled to the norm `size` (1 where it is 0), and
/// what each was divided by (1 for a zero row, which no scale makes a
/// constraint).
fn equilibrated(c: &DMatrix<f64>, size: f64) -> (DMatrix<f64>, Vec<f64>) {
    let size = if size > 0.0 { size } else { 1.0 };
    let scales: Vec<f64> = c.row_iter().map(|row| row.norm() / size).map(|scale| if scale > 0.0 { scale } else { 1.0 }).collect();
    let mut c = c.clone();
    for (mut row, scale) in c.row_iter_mut().zip(&scales) {
        row /= *scale;
    }
    (c, scales)
}

/// The solve on the null space of the scaled constraints `C`: with `C⁺` their
/// pseudo-inverse and `Z` an orthonormal basis of their null space,
/// `x = C⁺d + Z y` with `y` the minimum-norm minimizer of the problem on
/// `Z`. `C⁺d` lies in the row space of `C`, orthogonal to `Z`, so `x` has
/// the smallest norm of all the solutions. The multipliers are the
/// least-squares solution of `Cᵀμ = b - Hx`.
///
/// Both factorizations are complete orthogonal decompositions (Householder
/// QR with column pivoting), and `y` is solved through the factors, not
/// through an explicit pseudo-inverse. nalgebra's SVD, used here before,
/// returned a wrong factorization without an error on the matrices this
/// path exists for, with many exactly zero singular values: the degree-1
/// fit of NACA 2412 (21 points a side, two sections of 30 control points)
/// gave `|USVᵀ - M| = 1.7e-2` for `M = ZᵀAZ`, a solution whose projected
/// gradient was 8e-4, and control points 1.6e-3 apart for the points moved
/// or listed the other way; now 3e-16, and 1e-10 and 2e-15 apart.
fn null_space(h: DMatrix<f64>, c: &DMatrix<f64>) -> Method {
    let constraints = CompleteOrthogonal::new(c, RCOND);
    let (c_pinv, z) = (constraints.pinv(), constraints.null());
    let reduced = Box::new(CompleteOrthogonal::new(&(z.transpose() * &h * &z), RCOND));
    Method::NullSpace { h, c_pinv, z, reduced }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::airfoil::Naca4;
    use crate::basis::{energy_rows, SparseRows};
    use crate::chain::{initial_chain_parameters, locate};
    use crate::constraints::{ChainConstraints, Junction};
    use crate::{open_uniform_knots, Vec2, CENTRIPETAL};

    /// NACA 2412, 81 points a side cut at the nose, `n` control points a
    /// section, G3, with a bending of weight `smoothing`: the normal matrix
    /// (its ridge 1e-12 included), the junction's constraint rows with
    /// their values, and the right-hand side.
    fn nose_g3(n: usize, smoothing: f64) -> (DMatrix<f64>, DMatrix<f64>, DMatrix<f64>, DMatrix<f64>) {
        let points: Vec<Vec2> =
            Naca4::new("2412", true).unwrap().points(81).iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect();
        let sections = vec![points[..=80].to_vec(), points[80..].to_vec()];
        let knots: Vec<Vec<f64>> = sections.iter().map(|_| open_uniform_knots(5, n).unwrap()).collect();
        let junctions = vec![Junction::new(3, true).unwrap()];
        let chain = ChainConstraints::new(&sections, &knots, 5, junctions, true, true, CENTRIPETAL).unwrap();
        let constraints = chain.build(&chain.initial_params());
        let u = initial_chain_parameters(&sections);
        let basis = SparseRows::new(&u, &knots, &[0, n, 2 * n], 5, 0, |v| locate(v, 2));
        let data = crate::chain::chain_data(&sections);
        let rhs = basis.tr_mul(&DMatrix::from_fn(data.len(), 2, |i, k| data[i][k]));
        let mut h = basis.gram() + DMatrix::identity(2 * n, 2 * n) * 1e-12;
        for (s, knots) in knots.iter().enumerate() {
            // Each section takes half of the chain's parameter: (T/T_s)³ = 8.
            let mut block = h.view_mut((s * n, s * n), (n, n));
            block += energy_rows(knots, 5, 2).gram() * (8.0 * data.len() as f64 * smoothing);
        }
        (h, constraints.c, constraints.d, rhs)
    }

    fn condition(k: &DMatrix<f64>) -> f64 {
        let sigma = k.clone().svd(false, false).singular_values;
        sigma.max() / sigma.min()
    }

    /// With its rows scaled the KKT matrix is as well conditioned as the
    /// problem: of order 1e2 at 25 and at 60 control points a section, G3,
    /// where the unscaled matrix's 5e7 and 3e9 grew with the constraint
    /// rows' entries.
    #[test]
    fn scaled_rows_keep_the_kkt_matrix_well_conditioned() {
        for n in [25, 60] {
            let (h, c, _, _) = nose_g3(n, 0.0);
            let k = assemble(&h, &equilibrated(&c, h.diagonal().amax()).0);
            assert!(condition(&k) < 1e3, "{n} control points: condition {:e}", condition(&k));
        }
    }

    /// Strong smoothing leaves the system regular, and it is solved by the
    /// LU. (With the constraint rows scaled to 1 beside the larger bending
    /// the test of the pivots took the system for a singular one from a
    /// smoothing of 3e-4 on.)
    #[test]
    fn strong_smoothing_is_no_singular_system() {
        for smoothing in [1e-9, 1e-5, 3e-4, 1e-3, 1.0] {
            let (h, c, d, rhs) = nose_g3(60, smoothing);
            let solver = KktSolver::new(h.clone(), &c);
            assert!(matches!(solver.method, Method::Lu(_)), "smoothing {smoothing:e}");
            let (x, mu) = solver.solve_full(&rhs, Some(&d));
            let stationary = (&h * &x + c.transpose() * &mu - &rhs).amax();
            let feasible = (&c * &x - &d).component_div(&DMatrix::from_fn(d.nrows(), 2, |i, _| c.row(i).norm())).amax();
            assert!(stationary < 1e-12 * h.amax().max(rhs.amax()), "smoothing {smoothing:e}: stationarity {stationary:e}");
            assert!(feasible < 1e-12, "smoothing {smoothing:e}: feasibility {feasible:e}");
        }
    }

    /// The multipliers returned are those of the rows as given: `Hx + Cᵀμ = b`
    /// and `Cx = d` hold to rounding, by the LU and by the null-space solve.
    #[test]
    fn multipliers_are_of_the_unscaled_rows() {
        let (h, c, d, rhs) = nose_g3(25, 0.0);
        let lu = KktSolver::new(h.clone(), &c);
        assert!(matches!(lu.method, Method::Lu(_)));
        let (scaled, scales) = equilibrated(&c, h.diagonal().amax());
        let null = KktSolver { num_controls: h.nrows(), method: null_space(h.clone(), &scaled), scales };
        for solver in [lu, null] {
            let (x, mu) = solver.solve_full(&rhs, Some(&d));
            let stationary = (&h * &x + c.transpose() * &mu - &rhs).amax();
            let feasible = (&c * &x - &d).component_div(&DMatrix::from_fn(d.nrows(), 2, |i, _| c.row(i).norm())).amax();
            assert!(stationary < 1e-10 * rhs.amax(), "stationarity {stationary:e}");
            assert!(feasible < 1e-12, "feasibility {feasible:e}");
        }
    }

    /// The degree-1 least-squares system of NACA 2412 (`per_side` points a
    /// side, cut at `cuts`, `n` control points a section, C0, junctions
    /// fixed or free), moved by `shift`, listed forwards or reversed, for
    /// the offsets from the data centroid as Direct LSQ solves it, without
    /// a fairing: the control points that no point reaches have zero rows
    /// and columns in `A`, so the system is singular.
    fn degree_one(per_side: usize, cuts: &[usize], n: usize, fixed: bool, shift: Vec2, reversed: bool) -> [DMatrix<f64>; 4] {
        let mut points: Vec<Vec2> =
            Naca4::new("2412", true).unwrap().points(per_side).iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6) + shift).collect();
        if reversed {
            points.reverse();
        }
        let mut ends = vec![0];
        ends.extend(cuts);
        ends.push(points.len() - 1);
        let sections: Vec<Vec<Vec2>> = ends.windows(2).map(|w| points[w[0]..=w[1]].to_vec()).collect();
        let s = sections.len();
        let knots: Vec<Vec<f64>> = sections.iter().map(|_| open_uniform_knots(1, n).unwrap()).collect();
        let junctions = vec![Junction::new(0, false).unwrap(); s - 1];
        let chain = ChainConstraints::new(&sections, &knots, 1, junctions, fixed, true, CENTRIPETAL).unwrap();
        let constraints = chain.build(&chain.initial_params());
        let u = initial_chain_parameters(&sections);
        let offsets: Vec<usize> = (0..=s).map(|i| i * n).collect();
        let basis = SparseRows::new(&u, &knots, &offsets, 1, 0, |v| locate(v, s));
        let data = crate::chain::chain_data(&sections);
        let center = data.iter().sum::<Vec2>() / data.len() as f64;
        let centered = DMatrix::from_fn(data.len(), 2, |i, k| data[i][k] - center[k]);
        let d = &constraints.d - &constraints.c * DMatrix::from_fn(s * n, 2, |_, k| center[k]);
        [basis.gram(), constraints.c, d, basis.tr_mul(&centered)]
    }

    /// A realistic singular system is solved accurately: the degree-1 fit of
    /// NACA 2412 with more control points than points (21 a side, two
    /// sections of 30, the junction free; 81 a side, four sections of 60,
    /// the junctions fixed), where 18 and 80 directions of `ZᵀAZ` are zero.
    /// The solution is a minimizer (`Ax + Cᵀμ = b` and `Cx = d` to
    /// rounding), it leaves the control points that nothing reaches at the
    /// centroid, and the points listed the other way or moved give the same
    /// control points to what the problem's conditioning leaves of the
    /// input's rounding. nalgebra's SVD, used before, came back wrong without
    /// an error on these matrices (`|USVᵀ - M|` 1.7e-2 and 2.2e-3): the
    /// fits were no minimizers (projected gradients 8.0e-4 and 3.4e-6) and
    /// moved by 1.6e-3 with the listing.
    ///
    /// The second system is ill-conditioned of itself: a control point that
    /// its points barely reach has a pivot 8e-9 of the largest, so the
    /// rounding of the parameters (`A` 3.7e-9 apart for the points moved by
    /// 1e5, 1e-16 reversed) moves it by 3.6e-8 moved and 7.8e-10 reversed;
    /// the first agrees to 9.5e-11 moved and 2.4e-15 reversed.
    #[test]
    fn a_singular_degree_one_fit_is_a_minimizer_in_any_listing() {
        for (per_side, cuts, n, fixed, moved_within, reversed_within) in
            [(21, vec![20], 30, false, 1e-9, 1e-13), (81, vec![40, 80, 120], 60, true, 1e-6, 1e-8)]
        {
            let solved = |shift: Vec2, reversed: bool| {
                let [a, c, d, b] = degree_one(per_side, &cuts, n, fixed, shift, reversed);
                let solver = KktSolver::new(a.clone(), &c);
                assert!(matches!(solver.method, Method::NullSpace { .. }));
                let (x, mu) = solver.solve_full(&b, Some(&d));
                let stationary = (&a * &x + c.transpose() * &mu - &b).amax();
                let feasible = (&c * &x - &d).amax();
                assert!(stationary < 1e-14, "{per_side} a side: stationarity {stationary:e}");
                assert!(feasible < 1e-14, "{per_side} a side: feasibility {feasible:e}");
                for i in 0..a.nrows() {
                    if a.row(i).amax() == 0.0 && c.column(i).amax() == 0.0 {
                        assert!(x.row(i).amax() < 1e-14, "{per_side} a side: free control point {i} at {}", x.row(i));
                    }
                }
                if reversed {
                    DMatrix::from_fn(x.nrows(), 2, |i, k| x[(x.nrows() - 1 - i, k)])
                } else {
                    x
                }
            };
            let here = solved(Vec2::zeros(), false);
            let moved = (&here - solved(Vec2::new(1e5, -1e5), false)).amax();
            let reversed = (&here - solved(Vec2::zeros(), true)).amax();
            assert!(moved < moved_within, "{per_side} a side: moved {moved:e}");
            assert!(reversed < reversed_within, "{per_side} a side: reversed {reversed:e}");
        }
    }

    /// A singular system is solved at the smallest norm of the control
    /// points alone: a free control point no data or constraint reaches is
    /// zero, whatever the multipliers, and a repeated constraint row (at
    /// another scale) changes nothing.
    #[test]
    fn a_singular_system_takes_the_smallest_control_points() {
        // Three control points: x0 + x1 = 2 by the data, x0 - x1 = 0 by a
        // constraint given twice, x2 free.
        let a = DMatrix::from_row_slice(3, 3, &[1.0, 1.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0]);
        let c = DMatrix::from_row_slice(2, 3, &[1.0, -1.0, 0.0, 1e6, -1e6, 0.0]);
        let solver = KktSolver::new(a, &c);
        assert!(matches!(solver.method, Method::NullSpace { .. }));
        let b = DMatrix::from_column_slice(3, 1, &[2.0, 2.0, 0.0]);
        let (x, mu) = solver.solve_full(&b, None);
        for (got, want) in x.iter().zip([1.0, 1.0, 0.0]) {
            assert!((got - want).abs() < 1e-14, "{x}");
        }
        // The data leave nothing for the constraint to hold back.
        assert!(mu.amax() < 1e-14, "{mu}");
    }
}
