//! Dense linear algebra helpers on top of nalgebra.

use nalgebra::{DMatrix, DVector};

use crate::Vec2;

/// Moore-Penrose pseudo-inverse with singular values below
/// `rcond · σ_max` treated as zero.
pub fn pinv(a: &DMatrix<f64>, rcond: f64) -> DMatrix<f64> {
    let (m, n) = a.shape();
    if m == 0 || n == 0 {
        return DMatrix::zeros(n, m);
    }
    let svd = a.clone().svd(true, true);
    let (u, v_t) = (svd.u.unwrap(), svd.v_t.unwrap());
    let cutoff = rcond * svd.singular_values.max();
    let mut result = DMatrix::zeros(n, m);
    for (k, &sigma) in svd.singular_values.iter().enumerate() {
        if sigma > cutoff {
            result += (v_t.row(k).transpose() / sigma) * u.column(k).transpose();
        }
    }
    result
}

/// Minimum-norm least-squares solution of `A X = B` (LAPACK `gelsd` with
/// the default cutoff `eps · max(m, n) · σ_max`).
pub fn lstsq(a: &DMatrix<f64>, b: &DMatrix<f64>) -> DMatrix<f64> {
    let rcond = f64::EPSILON * a.nrows().max(a.ncols()) as f64;
    pinv(a, rcond) * b
}

/// Rows of points as an `(n, 2)` matrix.
pub fn points_to_matrix(points: &[Vec2]) -> DMatrix<f64> {
    DMatrix::from_fn(points.len(), 2, |i, k| points[i][k])
}

/// Rows of an `(n, 2)` matrix as points.
pub fn matrix_to_points(m: &DMatrix<f64>) -> Vec<Vec2> {
    m.row_iter().map(|r| Vec2::new(r[0], r[1])).collect()
}

/// A complete orthogonal decomposition of an `m × n` matrix, `A Π = Q R`
/// by Householder reflections with column pivoting, then `R₁ᵀ = Q₂ T` for
/// the `r` rows of `R` above the rank cutoff: `A = Q₁ Tᵀ Q₂ᵀ Πᵀ` with `T`
/// triangular and regular.
///
/// It gives the pseudo-inverse and the null space of a matrix of low rank
/// from orthogonal steps whose rank decision is the size of the pivots
/// alone. nalgebra's SVD, which [`pinv`] uses, can return a wrong
/// factorization without an error on a matrix with many exactly zero
/// singular values (the degree-1 least-squares system of NACA 2412 with
/// more control points than points: `|USVᵀ - M| = 1.7e-2` for a matrix of
/// order 1).
pub(crate) struct CompleteOrthogonal {
    /// `A Π = Q₁ R`.
    first: Householder,
    /// `T`, upper triangular, `r × r`.
    t: DMatrix<f64>,
    /// `Q₂`, `n × n`.
    q2: DMatrix<f64>,
}

impl CompleteOrthogonal {
    /// Pivots `|R_kk|` at or below `rcond · |R_00|` count as zero.
    pub fn new(a: &DMatrix<f64>, rcond: f64) -> Self {
        let first = Householder::new(a.clone(), true, rcond);
        let r = first.rank;
        // `R₁ᵀ`, `n × r`, of full column rank.
        let second = Householder::new(first.r.rows(0, r).transpose(), false, 0.0);
        let t = second.r.view((0, 0), (r, r)).upper_triangle();
        CompleteOrthogonal { first, t, q2: second.q() }
    }

    /// The minimum-norm least-squares solution `A⁺B`, applied through the
    /// factors (an explicit pseudo-inverse times `B` is not backward stable:
    /// its residual grows with the condition number).
    pub fn solve(&self, b: &DMatrix<f64>) -> DMatrix<f64> {
        let r = self.first.rank;
        let n = self.q2.nrows();
        let mut c = b.clone();
        self.first.apply_transpose(&mut c);
        let mut w = c.rows(0, r).into_owned();
        if r > 0 {
            assert!(self.t.transpose().solve_lower_triangular_mut(&mut w), "a pivot above the cutoff is zero");
        }
        let y = self.q2.columns(0, r) * w;
        let mut x = DMatrix::zeros(n, b.ncols());
        for (j, &column) in self.first.perm.iter().enumerate() {
            x.row_mut(column).copy_from(&y.row(j));
        }
        x
    }

    /// The pseudo-inverse `Π Q₂ T⁻ᵀ Q₁ᵀ`, `n × m`.
    pub fn pinv(&self) -> DMatrix<f64> {
        self.solve(&DMatrix::identity(self.first.r.nrows(), self.first.r.nrows()))
    }

    /// An orthonormal basis of the null space, `Π Q₂` beyond the rank,
    /// `n × (n - r)`.
    pub fn null(&self) -> DMatrix<f64> {
        let (r, n) = (self.first.rank, self.q2.nrows());
        let mut null = DMatrix::zeros(n, n - r);
        for (j, &column) in self.first.perm.iter().enumerate() {
            null.row_mut(column).copy_from(&self.q2.view((j, r), (1, n - r)));
        }
        null
    }
}

/// `A Π = Q R` by Householder reflections, `Q = H₀ H₁ ⋯`, the columns
/// pivoted (the largest remaining column first) or not.
struct Householder {
    /// The reflection vectors, `H_k = I - 2 v vᵀ / vᵀv`, zero above `k`.
    vectors: Vec<DVector<f64>>,
    /// `R`: zero below the diagonal, and in the rows from `rank` on.
    r: DMatrix<f64>,
    /// Column `j` of `A Π` is column `perm[j]` of `A`.
    perm: Vec<usize>,
    /// With pivoting, the rows of `R` whose pivot is above `rcond` times
    /// the first; without, `min(m, n)`.
    rank: usize,
}

impl Householder {
    fn new(mut a: DMatrix<f64>, pivot: bool, rcond: f64) -> Self {
        let (m, n) = a.shape();
        let mut perm: Vec<usize> = (0..n).collect();
        let mut vectors = Vec::new();
        let mut top = 0.0;
        let mut rank = m.min(n);
        for k in 0..m.min(n) {
            if pivot {
                // The norms are taken afresh at every step, not updated,
                // so that no cancellation hides a column. Which of two
                // equal columns goes first changes only the rounding.
                let norm = |j: usize| a.view((k, j), (m - k, 1)).norm();
                let (best, largest) = (k..n).map(|j| (j, norm(j))).fold((k, -1.0), |b, c| if c.1 > b.1 { c } else { b });
                if k == 0 {
                    top = largest;
                }
                if largest <= rcond * top || largest == 0.0 {
                    rank = k;
                    break;
                }
                a.swap_columns(k, best);
                perm.swap(k, best);
            }
            let x = a.view((k, k), (m - k, 1)).clone_owned();
            let norm = x.norm();
            let mut v = DVector::zeros(m);
            if norm > 0.0 {
                let alpha = if x[0] >= 0.0 { -norm } else { norm };
                v.rows_mut(k, m - k).copy_from(&x.column(0));
                v[k] -= alpha;
                reflect(&v, &mut a.view_mut((0, k), (m, n - k)));
                // Exactly what the reflection makes of the column.
                a[(k, k)] = alpha;
                a.view_mut((k + 1, k), (m - k - 1, 1)).fill(0.0);
            }
            vectors.push(v);
        }
        a.view_mut((rank, 0), (m - rank, n)).fill(0.0);
        Householder { vectors, r: a, perm, rank }
    }

    /// `B ← Qᵀ B`.
    fn apply_transpose(&self, b: &mut DMatrix<f64>) {
        let columns = b.ncols();
        for v in &self.vectors {
            reflect(v, &mut b.view_mut((0, 0), (b.nrows(), columns)));
        }
    }

    /// `Q`, `m × m`.
    fn q(&self) -> DMatrix<f64> {
        let m = self.r.nrows();
        let mut qt = DMatrix::identity(m, m);
        self.apply_transpose(&mut qt);
        qt.transpose()
    }
}

/// `B ← (I - 2 v vᵀ / vᵀv) B`; nothing for `v = 0`.
fn reflect(v: &DVector<f64>, b: &mut nalgebra::DMatrixViewMut<f64>) {
    let size = v.norm_squared();
    if size == 0.0 {
        return;
    }
    let w = b.tr_mul(v) * (2.0 / size);
    b.ger(-1.0, v, &w, 1.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The decomposition gives the Moore-Penrose pseudo-inverse and an
    /// orthonormal null space of a matrix of low rank, wide or tall.
    #[test]
    fn complete_orthogonal_gives_the_pseudo_inverse_and_null_space() {
        // Rank 2: the third row is the sum of the first two, a zero column.
        let a = DMatrix::from_row_slice(3, 4, &[1.0, 2.0, 0.0, 3.0, -1.0, 0.5, 0.0, 2.0, 0.0, 2.5, 0.0, 5.0]);
        for a in [a.clone(), a.transpose()] {
            let cod = CompleteOrthogonal::new(&a, 1e-12);
            let p = &cod.pinv();
            assert!((&a * p * &a - &a).amax() < 1e-14);
            assert!((p * &a * p - p).amax() < 1e-14);
            assert!((&a * p - (&a * p).transpose()).amax() < 1e-14);
            assert!((p * &a - (p * &a).transpose()).amax() < 1e-14);
            let null = cod.null();
            assert_eq!(null.ncols(), a.ncols() - 2);
            assert!((&a * &null).amax() < 1e-14);
            assert!((null.transpose() * &null - DMatrix::identity(null.ncols(), null.ncols())).amax() < 1e-14);
        }
    }
}
