//! Knot vectors, basis matrices, bending energy and initial data parameters.
//!
//! Every knot vector is clamped on `[0, 1]`: `p + 1` zeros, the interior
//! knots, `p + 1` ones. On an interior knot the basis of the span to the
//! right is used; at the domain end the last span.

use nalgebra::DMatrix;

use crate::dual::Real;
use crate::quadrature::gauss_legendre;
use crate::{bail, Result, Vec2};

/// Clamped knots with `n - p - 1` evenly spaced interior knots `i / m`,
/// `m = n - p`, mirror-exact: `1 - t` of the vector read backwards is the
/// vector bit for bit.
///
/// The upper half is `i / m` correctly rounded and each knot of the lower
/// half is `1 - ` its mirror image. A value in `[0.5, 1]` subtracted from 1
/// is exact (Sterbenz), so each pair sums to 1 exactly and the reflection
/// maps the vector onto itself both ways. Computing the lower half first
/// and the upper as `1 - t` would not: `1 - t` of a lower knot is rounded,
/// and `1 -` that again is not the knot. A reversed curve on these knots is
/// therefore the same knot vector, and a symmetric fit has no knot that
/// differs from its mirror image by an ulp.
pub fn open_uniform_knots(degree: usize, num_control_points: usize) -> Result<Vec<f64>> {
    if degree < 1 {
        bail!("Degree must be at least 1, got {degree}.");
    }
    if num_control_points <= degree {
        bail!("Number of control points ({num_control_points}) must be greater than degree ({degree}).");
    }
    let m = num_control_points - degree;
    let interior: Vec<f64> = (1..m)
        .map(|i| match 2 * i >= m {
            true => i as f64 / m as f64,
            false => 1.0 - (m - i) as f64 / m as f64,
        })
        .collect();
    Ok(clamped_knots(degree, &interior))
}

/// Clamped knots around the given interior values (sorted).
pub fn clamped_knots(degree: usize, interior: &[f64]) -> Vec<f64> {
    let mut sorted = interior.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mut knots = vec![0.0; degree + 1];
    knots.extend(sorted);
    knots.extend(std::iter::repeat_n(1.0, degree + 1));
    knots
}

/// The interior knots of a clamped knot vector.
pub fn interior_knots(knots: &[f64], degree: usize) -> &[f64] {
    &knots[degree + 1..knots.len() - degree - 1]
}

/// Number of control points of a knot vector.
pub fn num_control_points(knots: &[f64], degree: usize) -> usize {
    knots.len() - degree - 1
}

/// Checks a clamped knot vector on `[0, 1]`.
pub fn validate_knots(knots: &[f64], degree: usize) -> Result<()> {
    let p = degree;
    if knots.len() < 2 * (p + 1) || knots.iter().any(|k| !k.is_finite()) {
        bail!("Knot vector needs at least {} finite values.", 2 * (p + 1));
    }
    if knots.windows(2).any(|w| w[1] < w[0]) {
        bail!("Knot vector must be nondecreasing.");
    }
    if knots[..=p].iter().any(|&k| k != 0.0) || knots[knots.len() - p - 1..].iter().any(|&k| k != 1.0) {
        bail!("Knot vector must be clamped on [0, 1] (degree + 1 zeros and ones).");
    }
    let inner = interior_knots(knots, p);
    if let (Some(&first), Some(&last)) = (inner.first(), inner.last()) {
        if first <= 0.0 || last >= 1.0 {
            bail!("Interior knots must lie strictly inside (0, 1).");
        }
        if runs(inner).any(|(_, count)| count > p) {
            bail!("Interior knot multiplicity must not exceed the degree.");
        }
    }
    Ok(())
}

/// Runs of equal values of a sorted slice as `(value, count)`. A NaN, equal
/// to nothing, is a run of its own.
pub fn runs(values: &[f64]) -> impl Iterator<Item = (f64, usize)> + '_ {
    let mut i = 0;
    std::iter::from_fn(move || {
        let &value = values.get(i)?;
        let count = values[i..].iter().take_while(|&&v| v == value).count().max(1);
        i += count;
        Some((value, count))
    })
}

/// Distinct values of a sorted slice.
pub fn distinct(values: &[f64]) -> Vec<f64> {
    runs(values).map(|(v, _)| v).collect()
}

/// Index `i` of the knot span `[t_i, t_{i+1})` holding `u` (the last
/// nonempty span at the domain end and beyond; the first before it).
pub fn find_span(knots: &[f64], degree: usize, u: f64) -> usize {
    let n = knots.len() - degree - 1;
    if u >= knots[n] {
        return (degree..n).rev().find(|&i| knots[i] < knots[i + 1]).unwrap_or(n - 1);
    }
    if u <= knots[degree] {
        return (degree..n).find(|&i| knots[i] < knots[i + 1]).unwrap_or(degree);
    }
    // largest i in [p, n) with t_i <= u
    let (mut low, mut high) = (degree, n);
    while high - low > 1 {
        let mid = (low + high) / 2;
        if knots[mid] <= u {
            low = mid;
        } else {
            high = mid;
        }
    }
    low
}

/// Values and derivatives of the `p + 1` basis functions that are nonzero on
/// a span: `ders[k][j]` is the `k`-th derivative of `B_{span - p + j}`.
#[derive(Debug, Clone)]
pub struct BasisDerivatives {
    width: usize,
    values: Vec<f64>,
}

impl std::ops::Index<usize> for BasisDerivatives {
    type Output = [f64];

    fn index(&self, order: usize) -> &[f64] {
        &self.values[order * self.width..(order + 1) * self.width]
    }
}

/// Values and derivatives up to `order` of the basis functions nonzero on
/// span `span` (Piegl & Tiller A2.3). Orders above `p` are zero.
pub fn basis_derivatives(knots: &[f64], degree: usize, span: usize, u: f64, order: usize) -> BasisDerivatives {
    BasisDerivatives { width: degree + 1, values: derivatives_of(knots, degree, span, u, order) }
}

/// [`basis_derivatives`] in any [`Real`], flat (`order + 1` rows of
/// `p + 1`): with [`Dual`](crate::dual::Dual) knots, the exact derivatives
/// of the basis with respect to a knot. Reads `knots[span - p + 1..=span + p]`.
pub(crate) fn derivatives_of<T: Real>(knots: &[T], degree: usize, span: usize, u: T, order: usize) -> Vec<T> {
    let p = degree;
    let w = p + 1;
    let zero = T::from(0.0);
    // ndu[j][r] at j * w + r: basis values (upper triangle) and knot differences.
    let mut ndu = vec![zero; w * w];
    let mut left = vec![zero; w];
    let mut right = vec![zero; w];
    ndu[0] = T::from(1.0);
    for j in 1..=p {
        left[j] = u - knots[span + 1 - j];
        right[j] = knots[span + j] - u;
        let mut saved = zero;
        for r in 0..j {
            ndu[j * w + r] = right[r + 1] + left[j - r];
            let temp = ndu[r * w + j - 1] / ndu[j * w + r];
            ndu[r * w + j] = saved + right[r + 1] * temp;
            saved = left[j - r] * temp;
        }
        ndu[j * w + j] = saved;
    }
    let mut ders = vec![zero; (order + 1) * w];
    for j in 0..=p {
        ders[j] = ndu[j * w + p];
    }
    let top = order.min(p);
    let mut a = vec![zero; 2 * w];
    for r in 0..=p {
        let (mut s1, mut s2) = (0usize, w);
        a[0] = T::from(1.0);
        for k in 1..=top {
            let mut d = zero;
            let rk = r as isize - k as isize;
            let pk = p - k;
            if r >= k {
                a[s2] = a[s1] / ndu[(pk + 1) * w + rk as usize];
                d = a[s2] * ndu[rk as usize * w + pk];
            }
            let j1 = if rk >= -1 { 1 } else { (-rk) as usize };
            let j2 = if (r as isize - 1) <= pk as isize { k - 1 } else { p - r };
            for j in j1..=j2 {
                let idx = (rk + j as isize) as usize;
                a[s2 + j] = (a[s1 + j] - a[s1 + j - 1]) / ndu[(pk + 1) * w + idx];
                d = d + a[s2 + j] * ndu[idx * w + pk];
            }
            if r <= pk {
                a[s2 + k] = -a[s1 + k - 1] / ndu[(pk + 1) * w + r];
                d = d + a[s2 + k] * ndu[r * w + pk];
            }
            ders[k * w + r] = d;
            std::mem::swap(&mut s1, &mut s2);
        }
    }
    let mut factor = p as f64;
    for k in 1..=top {
        ders[k * w..(k + 1) * w].iter_mut().for_each(|v| *v = *v * T::from(factor));
        factor *= (p - k) as f64;
    }
    ders
}

/// Dense matrix of the `order`-th derivatives: `N[i, j] = B_j^(order)(clip(u_i, 0, 1))`.
pub fn basis_matrix(u: &[f64], knots: &[f64], degree: usize, order: usize) -> DMatrix<f64> {
    SparseRows::new(u, &[knots.to_vec()], &[0, num_control_points(knots, degree)], degree, order, |v| (0, v)).to_dense()
}

/// A basis matrix stored by rows: each row has its `p + 1` possibly nonzero
/// entries starting at a column.
#[derive(Debug, Clone)]
pub struct SparseRows {
    columns: usize,
    width: usize,
    starts: Vec<usize>,
    values: Vec<f64>,
}

impl SparseRows {
    /// Rows of the `order`-th derivative basis of a chain of sections whose
    /// columns start at `offsets`; `locate` maps a parameter to its section
    /// and local parameter (clipped to `[0, 1]`).
    pub fn new(
        u: &[f64],
        knots: &[Vec<f64>],
        offsets: &[usize],
        degree: usize,
        order: usize,
        locate: impl Fn(f64) -> (usize, f64),
    ) -> Self {
        let width = degree + 1;
        let mut starts = Vec::with_capacity(u.len());
        let mut values = Vec::with_capacity(u.len() * width);
        for &value in u {
            let (s, local) = locate(value);
            let local = local.clamp(0.0, 1.0);
            let span = find_span(&knots[s], degree, local);
            starts.push(offsets[s] + span - degree);
            if order > degree {
                values.extend(std::iter::repeat_n(0.0, width));
            } else {
                values.extend_from_slice(&basis_derivatives(&knots[s], degree, span, local, order)[order]);
            }
        }
        SparseRows { columns: offsets[offsets.len() - 1], width, starts, values }
    }

    pub fn nrows(&self) -> usize {
        self.starts.len()
    }

    /// Start column and values of row `i`.
    pub fn row(&self, i: usize) -> (usize, &[f64]) {
        (self.starts[i], &self.values[i * self.width..(i + 1) * self.width])
    }

    pub fn to_dense(&self) -> DMatrix<f64> {
        let mut m = DMatrix::zeros(self.nrows(), self.columns);
        for i in 0..self.nrows() {
            let (start, values) = self.row(i);
            for (c, v) in values.iter().enumerate() {
                m[(i, start + c)] = *v;
            }
        }
        m
    }

    /// `N X`.
    pub fn mul(&self, x: &DMatrix<f64>) -> DMatrix<f64> {
        let mut out = DMatrix::zeros(self.nrows(), x.ncols());
        for i in 0..self.nrows() {
            let (start, values) = self.row(i);
            for k in 0..x.ncols() {
                out[(i, k)] = values.iter().enumerate().map(|(c, v)| v * x[(start + c, k)]).sum();
            }
        }
        out
    }

    /// `Nᵀ X`.
    pub fn tr_mul(&self, x: &DMatrix<f64>) -> DMatrix<f64> {
        let mut out = DMatrix::zeros(self.columns, x.ncols());
        for i in 0..self.nrows() {
            let (start, values) = self.row(i);
            for k in 0..x.ncols() {
                let xi = x[(i, k)];
                for (c, v) in values.iter().enumerate() {
                    out[(start + c, k)] += v * xi;
                }
            }
        }
        out
    }

    /// `NᵀN`.
    pub fn gram(&self) -> DMatrix<f64> {
        let mut out = DMatrix::zeros(self.columns, self.columns);
        for i in 0..self.nrows() {
            let (start, values) = self.row(i);
            for (a, va) in values.iter().enumerate() {
                for (b, vb) in values.iter().enumerate() {
                    out[(start + a, start + b)] += va * vb;
                }
            }
        }
        out
    }
}

/// Gram matrix `S_ij = ∫₀¹ B_i''(u) B_j''(u) du`, so that `PᵀSP` is the
/// curve's parametric bending `∫|C''(u)|² du`: a property of the curve,
/// the same for the same curve written on other knots. (It was scaled to
/// trace `n`; the trace grows like `Σ 1/h³` as a knot span `h` shrinks, so
/// free knots could lower the penalty of an unchanged curve by packing.)
/// It is `RᵀR` of the [`bending_rows`].
pub fn bending_energy_matrix(knots: &[f64], degree: usize) -> DMatrix<f64> {
    bending_rows(knots, degree).gram()
}

/// The rows `√w_q B''(u_q)` of the bending energy's quadrature, one per
/// node `u_q` (weight `w_q`) of a Gauss rule on every nonempty knot span,
/// so that `RᵀR` is the [`bending_energy_matrix`] and `|R P|²` the bending
/// `∫|C''(u)|² du` of the curve.
///
/// As the square root of the penalty these rows have no preferred end: the
/// rows of a reversed knot vector are the rows reversed (to rounding). A
/// Cholesky factor is triangular in the order of the control points, and
/// the factor of the reversed matrix is not the reversed factor; only `RᵀR`
/// enters a fit on fixed knots, but with free knots the root's derivative
/// in the knots does, so reversed points ran another model. The rows are
/// also smooth in the knots (basis, nodes and weights alike), where an
/// eigen-root's derivative is singular wherever the energy is.
pub fn bending_rows(knots: &[f64], degree: usize) -> SparseRows {
    let n = num_control_points(knots, degree);
    let width = degree + 1;
    let (mut starts, mut values) = (Vec::new(), Vec::new());
    if degree >= 2 {
        let (nodes, weights) = bending_rule(degree);
        for span in nonempty_spans(knots, degree) {
            let rows = span_bending_rows(knots, degree, span, &nodes, &weights);
            starts.extend(std::iter::repeat_n(span - degree, nodes.len()));
            values.extend(rows);
        }
    }
    SparseRows { columns: n, width, starts, values }
}

/// The rows `√w_q B'(u_q)` of the stretching energy `∫|C'(u)|² du`, one per
/// node of a Gauss rule on every nonempty knot span, so that `|R P|²` is
/// the energy of the curve. The integrand is a polynomial of degree
/// `2 (p - 1)` on every span, which a rule of `p` points integrates
/// exactly. It is the fairing of a curve of degree 1, which has no bending
/// to measure: its least value puts control points that nothing else
/// decides on the line between their neighbours, evenly in the parameter.
/// Like [`bending_rows`], the rows have no preferred end.
pub fn stretching_rows(knots: &[f64], degree: usize) -> SparseRows {
    let n = num_control_points(knots, degree);
    let width = degree + 1;
    let (mut starts, mut values) = (Vec::new(), Vec::new());
    if degree >= 1 {
        let (nodes, weights) = gauss_legendre(degree);
        for span in nonempty_spans(knots, degree) {
            let (a, b) = (knots[span], knots[span + 1]);
            let (mid, half) = (0.5 * (a + b), 0.5 * (b - a));
            for (&x, &w) in nodes.iter().zip(&weights) {
                let root = (half * w).sqrt();
                let ders = derivatives_of(knots, degree, span, mid + half * x, 1);
                starts.push(span - degree);
                values.extend(ders[width..2 * width].iter().map(|&v| root * v));
            }
        }
    }
    SparseRows { columns: n, width, starts, values }
}

/// The Gauss rule of the bending energy. The integrand is a polynomial of
/// degree 2 (p - 2) on every span, which a rule of p - 1 points integrates
/// exactly; 8 points do up to degree 9, and are kept there. With 8 points
/// at any degree, the matrix of a Bezier section of a high degree had rank
/// 8 and weighed most of its control points' ways to bend as nothing.
pub(crate) fn bending_rule(degree: usize) -> (Vec<f64>, Vec<f64>) {
    gauss_legendre(8.max(degree.saturating_sub(1)))
}

/// The spans `[t_i, t_{i+1})` of a knot vector that are not empty.
pub(crate) fn nonempty_spans(knots: &[f64], degree: usize) -> impl Iterator<Item = usize> + '_ {
    (degree..num_control_points(knots, degree)).filter(|&i| knots[i + 1] - knots[i] >= 1e-14)
}

/// The bending rows of span `span`, `p + 1` values a node: in [`Real`], so
/// that with [`Dual`](crate::dual::Dual) knots they carry their exact
/// derivative with respect to a knot, through the basis, the nodes and the
/// weights alike.
pub(crate) fn span_bending_rows<T: Real>(knots: &[T], degree: usize, span: usize, nodes: &[f64], weights: &[f64]) -> Vec<T> {
    let width = degree + 1;
    let (a, b) = (knots[span], knots[span + 1]);
    // The rule is mapped to the span as `on_interval` maps it.
    let mid = T::from(0.5) * (a + b);
    let half = T::from(0.5) * (b - a);
    let mut rows = Vec::with_capacity(nodes.len() * width);
    for (&x, &w) in nodes.iter().zip(weights) {
        let u = mid + half * T::from(x);
        let root = (half * T::from(w)).sqrt();
        let ders = derivatives_of(knots, degree, span, u, 2);
        rows.extend(ders[2 * width..3 * width].iter().map(|&v| root * v));
    }
    rows
}

/// Exponent of the centripetal parameterization, the one VarPro fits start
/// from.
pub const CENTRIPETAL: f64 = 0.5;

/// The measure `Σ |ΔD|^alpha` of an ordered polyline in the
/// parameterization of exponent `alpha` ([`centripetal_parameters`]): the
/// parameter interval the polyline's points take, before it is normalized
/// to `[0, 1]`.
pub fn parameter_measure(points: &[Vec2], alpha: f64) -> f64 {
    points.windows(2).map(|w| (w[1] - w[0]).norm().powf(alpha)).sum()
}

/// Monotone parameters in `[0, 1]` of an ordered polyline: `alpha` 0.5 is
/// centripetal, 1 chord length, 0 uniform. Coincident points fall back to
/// uniform spacing.
pub fn centripetal_parameters(points: &[Vec2], alpha: f64) -> Vec<f64> {
    if points.len() < 2 {
        return vec![0.0; points.len()];
    }
    let mut t = Vec::with_capacity(points.len());
    let mut total = 0.0;
    t.push(0.0);
    for w in points.windows(2) {
        total += (w[1] - w[0]).norm().powf(alpha);
        t.push(total);
    }
    if total <= 0.0 {
        return linspace(0.0, 1.0, points.len());
    }
    t.iter().map(|v| v / total).collect()
}

/// `n` evenly spaced values from `a` to `b` (NumPy `linspace`).
pub fn linspace(a: f64, b: f64, n: usize) -> Vec<f64> {
    match n {
        0 => vec![],
        1 => vec![a],
        _ => {
            let step = (b - a) / (n - 1) as f64;
            let mut v: Vec<f64> = (0..n).map(|i| a + i as f64 * step).collect();
            v[n - 1] = b;
            v
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quadrature::on_interval;

    #[test]
    fn open_uniform() {
        assert_eq!(open_uniform_knots(3, 5).unwrap(), vec![0., 0., 0., 0., 0.5, 1., 1., 1., 1.]);
        assert_eq!(open_uniform_knots(3, 3).unwrap_err().0, "Number of control points (3) must be greater than degree (3).");
    }

    /// Reversing the parameter maps uniform knots onto themselves bit for
    /// bit, and every knot is within half an ulp of 1 of `i / m`. (With
    /// `i * (1 / m)`, 191 of the counts m = 1 to 199 were off by an ulp.)
    #[test]
    fn open_uniform_knots_are_mirror_exact() {
        for degree in 1..=7 {
            for n in degree + 1..degree + 200 {
                let t = open_uniform_knots(degree, n).unwrap();
                let mirrored: Vec<u64> = t.iter().rev().map(|k| (1.0 - k).to_bits()).collect();
                assert_eq!(mirrored, t.iter().map(|k| k.to_bits()).collect::<Vec<_>>(), "degree {degree}, {n} control points");
                let m = n - degree;
                for (i, &k) in t[degree..=degree + m].iter().enumerate() {
                    assert!((k - i as f64 / m as f64).abs() <= f64::EPSILON / 4.0, "{k} for {i} / {m}");
                }
            }
        }
    }

    #[test]
    fn basis_partition_of_unity_and_derivatives() {
        let t = clamped_knots(4, &[0.2, 0.5, 0.5, 0.8]);
        let u = linspace(0.0, 1.0, 41);
        let n = basis_matrix(&u, &t, 4, 0);
        for i in 0..u.len() {
            assert!((n.row(i).sum() - 1.0).abs() < 1e-14);
        }
        let d = basis_matrix(&u, &t, 4, 1);
        let h = 1e-6;
        let up: Vec<f64> = u.iter().map(|x| (x + h).min(1.0)).collect();
        let dn: Vec<f64> = u.iter().map(|x| (x - h).max(0.0)).collect();
        let (np, nm) = (basis_matrix(&up, &t, 4, 0), basis_matrix(&dn, &t, 4, 0));
        for i in 1..u.len() - 1 {
            if [0.2, 0.5, 0.8].iter().any(|k| (u[i] - k).abs() < 1e-9) {
                continue;
            }
            for j in 0..n.ncols() {
                let fd = (np[(i, j)] - nm[(i, j)]) / (up[i] - dn[i]);
                assert!((fd - d[(i, j)]).abs() < 1e-5, "{i} {j}");
            }
        }
        assert!(basis_matrix(&u, &t, 4, 5).iter().all(|&v| v == 0.0));
    }

    /// A NaN ends the run before it and is one of its own, so that the
    /// runs of any slice end.
    #[test]
    fn runs_of_equal_values() {
        let runs = |v: &[f64]| runs(v).map(|(x, n)| (x.to_bits(), n)).collect::<Vec<_>>();
        let bits = |v: &[(f64, usize)]| v.iter().map(|&(x, n)| (x.to_bits(), n)).collect::<Vec<_>>();
        assert_eq!(runs(&[0.2, 0.5, 0.5, 0.8]), bits(&[(0.2, 1), (0.5, 2), (0.8, 1)]));
        assert_eq!(runs(&[0.5, f64::NAN, f64::NAN, 0.7]), bits(&[(0.5, 1), (f64::NAN, 1), (f64::NAN, 1), (0.7, 1)]));
        assert_eq!(distinct(&[f64::NAN]).len(), 1);
    }

    #[test]
    fn validation_messages() {
        assert_eq!(validate_knots(&[0., 0., 1., 0.5], 1).unwrap_err().0, "Knot vector must be nondecreasing.");
        assert_eq!(
            validate_knots(&[0., 0., 0.5, 0.5, 0.5, 1., 1.], 1).unwrap_err().0,
            "Interior knot multiplicity must not exceed the degree."
        );
        assert!(validate_knots(&open_uniform_knots(5, 25).unwrap(), 5).is_ok());
    }

    /// The matrix is the integral itself at any degree, not a rule's
    /// estimate of it. (A rule of 8 points is exact up to degree 9; at
    /// degree 20 its matrix had rank 8 and entries off by several percent.)
    #[test]
    fn bending_energy_is_exact_at_any_degree() {
        for degree in [5, 9, 10, 20, 30] {
            let n = degree + 1;
            let t = open_uniform_knots(degree, n).unwrap();
            let s = bending_energy_matrix(&t, degree);
            // Exact: a rule of more points gives the same matrix.
            let (nodes, weights) = gauss_legendre(2 * degree);
            let mut finer = DMatrix::zeros(n, n);
            for (u, weight) in on_interval(&nodes, &weights, 0.0, 1.0) {
                let span = find_span(&t, degree, u);
                let d2 = &basis_derivatives(&t, degree, span, u, 2)[2];
                for (i, &bi) in d2.iter().enumerate() {
                    for (j, &bj) in d2.iter().enumerate() {
                        finer[(span - degree + i, span - degree + j)] += weight * bi * bj;
                    }
                }
            }
            let off = (&s - &finer).abs().max() / finer.abs().max();
            assert!(off < 1e-9, "degree {degree}: off by {off:.2e}");
        }
    }

    /// `P` written on the knots with `u` inserted (Boehm): the same curve.
    fn insert_knot(knots: &[f64], degree: usize, points: &[Vec2], u: f64) -> (Vec<f64>, Vec<Vec2>) {
        let k = find_span(knots, degree, u);
        let mut refined = Vec::with_capacity(points.len() + 1);
        for i in 0..=points.len() {
            refined.push(if i + degree <= k {
                points[i]
            } else if i > k {
                points[i - 1]
            } else {
                let a = (u - knots[i]) / (knots[i + degree] - knots[i]);
                points[i - 1] * (1.0 - a) + points[i] * a
            });
        }
        let mut t = knots.to_vec();
        t.insert(k + 1, u);
        (t, refined)
    }

    fn bending(knots: &[f64], degree: usize, points: &[Vec2]) -> f64 {
        let s = bending_energy_matrix(knots, degree);
        let p = DMatrix::from_fn(points.len(), 2, |i, k| points[i][k]);
        (p.transpose() * s * p).trace()
    }

    /// The bending is the curve's: written on refined knots (here packed
    /// towards one end, where the old trace scaling weighed it 0.3 to 1.7
    /// times as much) the same curve has the same bending.
    #[test]
    fn the_same_curve_on_other_knots_bends_the_same() {
        let t = open_uniform_knots(5, 12).unwrap();
        let points: Vec<Vec2> = (0..12).map(|i| Vec2::new(i as f64 / 11.0, 0.1 * (2.5 * i as f64).sin() + 0.02 * (i * i) as f64)).collect();
        let s = bending_energy_matrix(&t, 5);
        assert!((&s - s.transpose()).abs().max() < 1e-12 * s.abs().max());
        let before = bending(&t, 5, &points);
        let original = crate::BSpline::new(5, t.clone(), points.clone()).unwrap();
        let (mut knots, mut refined) = (t, points);
        for u in [0.01, 0.02, 0.03, 0.05, 0.08, 0.5, 0.51] {
            (knots, refined) = insert_knot(&knots, 5, &refined, u);
        }
        let curve = crate::BSpline::new(5, knots.clone(), refined.clone()).unwrap();
        assert!((0..=100).all(|i| (curve.point(i as f64 / 100.0) - original.point(i as f64 / 100.0)).norm() < 1e-13));
        let after = bending(&knots, 5, &refined);
        assert!((after - before).abs() < 1e-10 * before, "{before} {after}");
    }

    /// The stretching rows measure `∫|C'(u)|² du` exactly: a line run at a
    /// steady speed over `[0, 1]` (its control points at the Greville
    /// abscissae) has stretching 1 at every degree, on uniform and uneven
    /// knots, and with its own knots reversed the rows are the same.
    #[test]
    fn stretching_rows_measure_the_first_derivative() {
        for degree in 1..=5 {
            for knots in [open_uniform_knots(degree, degree + 6).unwrap(), {
                let mut k = vec![0.0; degree + 1];
                k.extend([0.1, 0.15, 0.5, 0.9]);
                k.extend(vec![1.0; degree + 1]);
                k
            }] {
                let n = num_control_points(&knots, degree);
                let line = DMatrix::from_fn(n, 1, |i, _| knots[i + 1..=i + degree].iter().sum::<f64>() / degree as f64);
                let energy = stretching_rows(&knots, degree).mul(&line).norm_squared();
                assert!((energy - 1.0).abs() < 1e-13, "degree {degree}: {energy}");
                let reversed: Vec<f64> = knots.iter().rev().map(|t| 1.0 - t).collect();
                let (forward, backward) = (stretching_rows(&knots, degree).gram(), stretching_rows(&reversed, degree).gram());
                let flipped = DMatrix::from_fn(n, n, |i, j| backward[(n - 1 - i, n - 1 - j)]);
                assert!((forward - flipped).amax() < 1e-12, "degree {degree}");
            }
        }
    }
}
