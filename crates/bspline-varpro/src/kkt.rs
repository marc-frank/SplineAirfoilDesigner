//! Equality-constrained least squares through the KKT system.

use nalgebra::{DMatrix, Dyn, LU};

use crate::linalg::pinv;

/// Singular values below this fraction of the largest count as zero in the
/// null-space solve: of the equilibrated constraints, and of the problem
/// on their null space.
const RCOND: f64 = 1e-12;

/// The factored KKT matrix `[[A + reg·I, Cᵀ], [C, 0]]` for repeated solves.
///
/// Every constraint row is scaled to unit norm first, and its right-hand
/// side with it. The rows of a high continuity order have entries of the
/// order of `(n - p)^r` (4.5e7 for G3 at 80 control points), where the rest
/// of the matrix is of order 1, so the unscaled matrix's condition number
/// told nothing about the problem (NACA 2412, two sections, G3: 5.5e7 at 25
/// control points and 3.0e9 at 60, against 1.3e2 and 1.8e2 with the rows
/// scaled) and its LU pivots could fail the regularity test while the
/// problem was regular. Scaling a row changes neither the solution nor the
/// constraint it states, only its multiplier, which is scaled back before
/// it is returned.
///
/// A (nearly) singular matrix is solved on the null space of the
/// constraints instead: the control points that meet them (in least squares
/// if they conflict) at the smallest norm, and among those that minimize
/// `xᵀ(A + reg·I)x - 2bᵀx` the one of the smallest norm. The callers solve
/// for the control points' offsets from the data centroid, so this is the
/// offset nearest the centroid and does not depend on where the data lie.
/// (The pseudo-inverse of the whole matrix, used before, minimized the
/// norm of the control points and the multipliers together, which weighed
/// the points against quantities of another unit.)
pub struct KktSolver {
    num_controls: usize,
    /// The norm each constraint row was divided by (1 for a zero row).
    scales: Vec<f64>,
    method: Method,
}

enum Method {
    Lu(LU<f64, Dyn, Dyn>),
    /// `x = xb·b + xd·d` and `μ = mb·b + md·d`, for the scaled `d` and `μ`.
    NullSpace { xb: DMatrix<f64>, xd: DMatrix<f64>, mb: DMatrix<f64>, md: DMatrix<f64> },
}

impl KktSolver {
    pub fn new(a: &DMatrix<f64>, c: &DMatrix<f64>, regularization: f64) -> Self {
        let n = a.nrows();
        let (k, scales) = assemble(a, c, regularization);
        let size = k.nrows();
        let lu = k.lu();
        let pivots: Vec<f64> = lu.u().diagonal().iter().map(|v| v.abs()).collect();
        let largest = pivots.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let smallest = pivots.iter().copied().fold(f64::INFINITY, f64::min);
        let (largest, smallest) = if pivots.is_empty() { (1.0, 1.0) } else { (largest, smallest) };
        let regular = pivots.iter().all(|p| p.is_finite()) && smallest > size as f64 * f64::EPSILON * largest;
        let method = if regular { Method::Lu(lu) } else { null_space(a, c, &scales, regularization) };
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
            Method::NullSpace { xb, xd, mb, md } => (xb * rhs + xd * &scaled, mb * rhs + md * &scaled),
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

/// The KKT matrix with every constraint row scaled to unit norm, and the
/// norms.
fn assemble(a: &DMatrix<f64>, c: &DMatrix<f64>, regularization: f64) -> (DMatrix<f64>, Vec<f64>) {
    let n = a.nrows();
    let (c, scales) = equilibrated(c);
    let size = n + c.nrows();
    let mut k = DMatrix::zeros(size, size);
    k.view_mut((0, 0), (n, n)).copy_from(a);
    for i in 0..n {
        k[(i, i)] += regularization;
    }
    k.view_mut((0, n), (n, c.nrows())).copy_from(&c.transpose());
    k.view_mut((n, 0), c.shape()).copy_from(&c);
    (k, scales)
}

/// The constraint rows scaled to unit norm, and the norms (1 for a zero row,
/// which no scale makes a constraint).
fn equilibrated(c: &DMatrix<f64>) -> (DMatrix<f64>, Vec<f64>) {
    let scales: Vec<f64> = c.row_iter().map(|row| row.norm()).map(|norm| if norm > 0.0 { norm } else { 1.0 }).collect();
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
/// least-squares solution of `Cᵀμ = b - (A + reg·I)x`.
fn null_space(a: &DMatrix<f64>, c: &DMatrix<f64>, scales: &[f64], regularization: f64) -> Method {
    let n = a.nrows();
    let rows = c.nrows();
    let mut scaled = c.clone();
    for (mut row, scale) in scaled.row_iter_mut().zip(scales) {
        row /= *scale;
    }
    // Padded to at least n rows, so that the SVD gives all n right singular
    // vectors, the null space's among them.
    let mut padded = DMatrix::zeros(rows.max(n), n);
    padded.view_mut((0, 0), (rows, n)).copy_from(&scaled);
    let (c_pinv, z) = if n == 0 {
        (DMatrix::zeros(0, rows), DMatrix::zeros(0, 0))
    } else {
        let svd = padded.svd(true, true);
        let (u, v_t) = (svd.u.unwrap(), svd.v_t.unwrap());
        let cutoff = RCOND * svd.singular_values.max();
        let mut c_pinv = DMatrix::zeros(n, rows);
        let mut null = Vec::new();
        for (k, &sigma) in svd.singular_values.iter().enumerate() {
            if sigma > cutoff {
                c_pinv += (v_t.row(k).transpose() / sigma) * u.view((0, k), (rows, 1)).transpose();
            } else {
                null.push(v_t.row(k).transpose());
            }
        }
        let z = if null.is_empty() { DMatrix::zeros(n, 0) } else { DMatrix::from_columns(&null) };
        (c_pinv, z)
    };
    let mut a = a.clone();
    for i in 0..n {
        a[(i, i)] += regularization;
    }
    let reduced = pinv(&(z.transpose() * &a * &z), RCOND);
    let xb = &z * reduced * z.transpose();
    let xd = &c_pinv - &xb * &a * &c_pinv;
    let ct_pinv = c_pinv.transpose();
    let mb = &ct_pinv * (DMatrix::identity(n, n) - &a * &xb);
    let md = -(&ct_pinv * &a * &xd);
    Method::NullSpace { xb, xd, mb, md }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::airfoil::Naca4;
    use crate::basis::SparseRows;
    use crate::chain::{initial_chain_parameters, locate};
    use crate::constraints::{ChainConstraints, End, Junction};
    use crate::{open_uniform_knots, Vec2, CENTRIPETAL};

    /// NACA 2412, 81 points a side cut at the nose, `n` control points a
    /// section, G3: the normal matrix and the junction's constraint rows.
    fn nose_g3(n: usize) -> (DMatrix<f64>, DMatrix<f64>, DMatrix<f64>, DMatrix<f64>) {
        let points: Vec<Vec2> =
            Naca4::new("2412", true).unwrap().points(81).iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect();
        let sections = vec![points[..=80].to_vec(), points[80..].to_vec()];
        let knots: Vec<Vec<f64>> = sections.iter().map(|_| open_uniform_knots(5, n).unwrap()).collect();
        let junctions = vec![Junction::new(3, true, true).unwrap()];
        let chain = ChainConstraints::new(&sections, &knots, 5, junctions, End::default(), End::default(), CENTRIPETAL).unwrap();
        let constraints = chain.build(&chain.initial_params());
        let u = initial_chain_parameters(&sections);
        let basis = SparseRows::new(&u, &knots, &[0, n, 2 * n], 5, 0, |v| locate(v, 2));
        let data = crate::chain::chain_data(&sections);
        let rhs = basis.tr_mul(&DMatrix::from_fn(data.len(), 2, |i, k| data[i][k]));
        (basis.gram(), constraints.c, constraints.d, rhs)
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
            let (a, c, _, _) = nose_g3(n);
            let (k, _) = assemble(&a, &c, 1e-12);
            assert!(condition(&k) < 1e3, "{n} control points: condition {:e}", condition(&k));
        }
    }

    /// The multipliers returned are those of the rows as given: `Ax + Cᵀμ = b`
    /// and `Cx = d` hold to rounding, by the LU and by the null-space solve.
    #[test]
    fn multipliers_are_of_the_unscaled_rows() {
        let (a, c, d, rhs) = nose_g3(25);
        let lu = KktSolver::new(&a, &c, 1e-12);
        assert!(matches!(lu.method, Method::Lu(_)));
        let scales = equilibrated(&c).1;
        let null = KktSolver { num_controls: a.nrows(), method: null_space(&a, &c, &scales, 1e-12), scales };
        for solver in [lu, null] {
            let (x, mu) = solver.solve_full(&rhs, Some(&d));
            let stationary = (&a * &x + DMatrix::identity(a.nrows(), a.nrows()) * 1e-12 * &x + c.transpose() * &mu - &rhs).amax();
            let feasible = (&c * &x - &d).component_div(&DMatrix::from_fn(d.nrows(), 2, |i, _| c.row(i).norm())).amax();
            assert!(stationary < 1e-10 * rhs.amax(), "stationarity {stationary:e}");
            assert!(feasible < 1e-12, "feasibility {feasible:e}");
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
        let solver = KktSolver::new(&a, &c, 0.0);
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
