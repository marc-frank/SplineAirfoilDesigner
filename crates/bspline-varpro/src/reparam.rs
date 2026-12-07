//! Monotone softplus reparameterization of the chain parameters.
//!
//! Every section has its own block of unknowns ([`Blocks`]): the parameters
//! of its points from its start `s` to its end `s + 1` are cumulative sums
//! of `softplus(η)` scaled to end there, so any unconstrained `η` gives
//! strictly increasing parameters with fixed ends. A point on a junction
//! (shared by both sections) is the end of one section and the start of
//! the next: its parameter is the integer, not an unknown, and no point
//! crosses it.

use std::ops::Range;

use nalgebra::DMatrix;

use crate::chain::shared_junctions;
use crate::Vec2;

/// `η` beyond which the gap is held constant (its derivative is zero there).
pub const ETA_LIMIT: f64 = 700.0;

/// Smallest gap [`t_to_eta`] passes on, relative to the mean gap.
pub const MIN_RELATIVE_GAP: f64 = 1e-3;

/// Numerically stable `ln(1 + eˣ)`.
pub fn softplus(x: f64) -> f64 {
    if x > 20.0 {
        x
    } else {
        x.clamp(-ETA_LIMIT, 20.0).exp().ln_1p()
    }
}

/// Numerically stable `1 / (1 + e⁻ˣ)`, the derivative of softplus.
pub fn sigmoid(x: f64) -> f64 {
    let e = (-x.abs()).exp();
    if x >= 0.0 {
        1.0 / (1.0 + e)
    } else {
        e / (1.0 + e)
    }
}

/// `ln(eʸ - 1)` for `y > 0` (`y` floored at 1e-15).
pub fn inverse_softplus(y: f64) -> f64 {
    let y = y.max(1e-15);
    if y > 20.0 {
        y
    } else {
        y.clamp(1e-15, 20.0).exp_m1().ln()
    }
}

/// `η` (one shorter than `u`) reproducing the chain parameters.
///
/// Gaps below [`MIN_RELATIVE_GAP`] times the mean gap are widened: a gap's
/// derivative with respect to its `η` is about the gap itself, so a collapsed
/// gap would otherwise stay collapsed in every warm-started fit.
pub fn t_to_eta(u: &[f64]) -> Vec<f64> {
    let gaps: Vec<f64> = u.windows(2).map(|w| w[1] - w[0]).collect();
    let floor = if gaps.is_empty() { 1e-15 } else { (MIN_RELATIVE_GAP * gaps.iter().sum::<f64>() / gaps.len() as f64).max(1e-15) };
    gaps.iter().map(|&g| inverse_softplus(g.max(floor))).collect()
}

fn sanitize(eta: f64) -> f64 {
    if eta.is_nan() {
        0.0
    } else {
        eta.clamp(-ETA_LIMIT, ETA_LIMIT)
    }
}

/// Chain parameters from 0 to `span` for an `η` vector.
pub fn eta_to_t(eta: &[f64], span: f64) -> Vec<f64> {
    let mut cumsum = Vec::with_capacity(eta.len());
    let mut total = 0.0;
    for &e in eta {
        total += softplus(sanitize(e));
        cumsum.push(total);
    }
    let mut u = Vec::with_capacity(eta.len() + 1);
    u.push(0.0);
    u.extend(cumsum.iter().map(|c| span * c / total));
    u
}

/// `slope_j = S·sigmoid(η_j)/Σsoftplus(η)` (0 where `|η_j|` exceeds
/// [`ETA_LIMIT`]), so that `∂u_k/∂η_j = slope_j·([j < k] - u_k/S)`.
pub fn eta_slopes(eta: &[f64], span: f64) -> Vec<f64> {
    let total: f64 = eta.iter().map(|&e| softplus(sanitize(e))).sum();
    eta.iter()
        .map(|&e| {
            let inside = e.is_nan() || e.abs() <= ETA_LIMIT;
            if inside {
                span * sigmoid(sanitize(e)) / total
            } else {
                0.0
            }
        })
        .collect()
}

/// `∂u/∂η`, shape `(N, N - 1)`.
pub fn eta_jacobian(eta: &[f64], u: &[f64], span: f64) -> DMatrix<f64> {
    let slope = eta_slopes(eta, span);
    DMatrix::from_fn(u.len(), eta.len(), |k, j| slope[j] * (f64::from(u8::from(j < k)) - u[k] / span))
}

/// `J ∂u/∂η` without forming `∂u/∂η`: column `j` is
/// `slope_j (Σ_{k>j} J_k - J u / S)`.
pub fn apply_eta_jacobian(j: &DMatrix<f64>, eta: &[f64], u: &[f64], span: f64) -> DMatrix<f64> {
    let slope = eta_slopes(eta, span);
    let weighted = j * nalgebra::DVector::from_iterator(u.len(), u.iter().map(|v| v / span));
    let mut out = DMatrix::zeros(j.nrows(), eta.len());
    let mut tail = nalgebra::DVector::zeros(j.nrows());
    for c in (0..eta.len()).rev() {
        tail += j.column(c + 1);
        let mut column = out.column_mut(c);
        column.copy_from(&tail);
        column.axpy(-slope[c], &weighted, slope[c]);
    }
    out
}

/// `(∂u/∂η)ᵀ V` without forming `∂u/∂η`: entry `(j, c)` is
/// `slope_j (Σ_{k>j} V_kc - uᵀV_c / S)`, a running sum up each column.
pub fn apply_eta_jacobian_transpose(v: &DMatrix<f64>, eta: &[f64], u: &[f64], span: f64) -> DMatrix<f64> {
    let slope = eta_slopes(eta, span);
    let n = eta.len();
    let mut out = DMatrix::zeros(n, v.ncols());
    let rows = v.nrows();
    for (column, target) in v.as_slice().chunks_exact(rows.max(1)).zip(out.as_mut_slice().chunks_exact_mut(n.max(1))) {
        let weighted: f64 = column.iter().zip(u).map(|(a, b)| a * b).sum::<f64>() / span;
        let mut tail = 0.0;
        for j in (0..n).rev() {
            tail += column[j + 1];
            target[j] = slope[j] * (tail - weighted);
        }
    }
    out
}

/// `(∂u/∂η)ᵀ M ∂u/∂η` without forming `∂u/∂η`.
pub fn eta_congruence(m: &DMatrix<f64>, eta: &[f64], u: &[f64], span: f64) -> DMatrix<f64> {
    apply_eta_jacobian_transpose(&apply_eta_jacobian(m, eta, u, span), eta, u, span)
}

/// The points of one section in the chain's data.
#[derive(Debug, Clone, PartialEq)]
struct Block {
    /// Chain indices of the section's points.
    points: Range<usize>,
    /// Chain indices of the points strictly inside the section: all but a
    /// first point on its start and a last point on its end.
    inner: Range<usize>,
    /// First unknown of the section.
    offset: usize,
}

impl Block {
    /// Unknowns: one gap more than inner points (none without any).
    fn num_eta(&self) -> usize {
        if self.inner.is_empty() {
            0
        } else {
            self.inner.len() + 1
        }
    }
}

/// The chain parameters of the data points as unknowns `η`, one block of
/// softplus gaps per section.
///
/// Section `s` runs from `u = s` to `s + 1`. A point on one of those ends
/// (the start or end of the chain, or a junction point the two sections
/// share) has that integer as its parameter: it belongs to both sections
/// at a junction, and neither section's derivative moves it. The points
/// strictly inside follow from the section's own gaps, normalized to the
/// section, so no point crosses a junction and no section's parameters
/// depend on another's. Where sections share no point, the section's end
/// is not a data point and its last gap ends there.
#[derive(Debug, Clone, PartialEq)]
pub struct Blocks {
    blocks: Vec<Block>,
    num_points: usize,
}

impl Blocks {
    pub fn new(sections: &[Vec<Vec2>]) -> Self {
        let shared = shared_junctions(sections);
        let last = sections.len() - 1;
        let (mut first, mut offset) = (0, 0);
        let mut blocks = Vec::with_capacity(sections.len());
        for (s, section) in sections.iter().enumerate() {
            let on_start = s == 0 || shared[s - 1];
            let on_end = s == last || shared[s];
            let points = first..first + section.len();
            let inner = points.start + usize::from(on_start)..(points.end - usize::from(on_end)).max(points.start + usize::from(on_start));
            let block = Block { points: points.clone(), inner, offset };
            offset += block.num_eta();
            first = points.end - usize::from(s < last && shared[s]);
            blocks.push(block);
        }
        let num_points = blocks.last().map_or(0, |b| b.points.end);
        Blocks { blocks, num_points }
    }

    /// Number of unknowns.
    pub fn num_eta(&self) -> usize {
        self.blocks.iter().map(Block::num_eta).sum()
    }

    /// Section `s`'s unknowns and its positions from 0 to 1: its start, its
    /// inner points, its end.
    fn local(&self, s: usize, eta: &[f64]) -> (Vec<f64>, Vec<f64>) {
        let block = &self.blocks[s];
        let eta = eta[block.offset..block.offset + block.num_eta()].to_vec();
        let t = eta_to_t(&eta, 1.0);
        (eta, t)
    }

    /// Chain parameters of the data points.
    pub fn parameters(&self, eta: &[f64]) -> Vec<f64> {
        let mut u = vec![0.0; self.num_points];
        for (s, block) in self.blocks.iter().enumerate() {
            let (start, end) = (s as f64, (s + 1) as f64);
            if block.inner.start > block.points.start {
                u[block.points.start] = start;
            }
            if block.inner.end < block.points.end {
                u[block.points.end - 1] = end;
            }
            if !block.inner.is_empty() {
                let (_, t) = self.local(s, eta);
                for (value, t) in u[block.inner.clone()].iter_mut().zip(&t[1..]) {
                    *value = start + t;
                }
            }
        }
        u
    }

    /// The unknowns of chain parameters (see [`t_to_eta`]).
    pub fn eta(&self, u: &[f64]) -> Vec<f64> {
        let mut eta = Vec::with_capacity(self.num_eta());
        for (s, block) in self.blocks.iter().enumerate().filter(|(_, b)| !b.inner.is_empty()) {
            let mut t = vec![0.0];
            t.extend(u[block.inner.clone()].iter().map(|v| (v - s as f64).clamp(0.0, 1.0)));
            t.push(1.0);
            eta.extend(t_to_eta(&t));
        }
        eta
    }

    /// Whether chain parameters keep every point in its section (to the
    /// tolerance of `close`) and a point on a section's end at its integer.
    pub fn holds(&self, u: &[f64], close: impl Fn(f64, f64) -> bool) -> bool {
        u.len() == self.num_points
            && self.blocks.iter().enumerate().all(|(s, block)| {
                let (start, end) = (s as f64, (s + 1) as f64);
                let inside = |v: f64| (v >= start || close(v, start)) && (v <= end || close(v, end));
                u[block.points.clone()].iter().all(|&v| inside(v))
                    && (block.inner.start == block.points.start || close(u[block.points.start], start))
                    && (block.inner.end == block.points.end || close(u[block.points.end - 1], end))
            })
    }

    /// `J ∂u/∂η` for `J` with one column per point: the columns of points on
    /// a section's end are not read, as their parameters are no unknowns.
    pub fn apply(&self, j: &DMatrix<f64>, eta: &[f64]) -> DMatrix<f64> {
        let mut out = DMatrix::zeros(j.nrows(), self.num_eta());
        for (s, block) in self.blocks.iter().enumerate().filter(|(_, b)| !b.inner.is_empty()) {
            let (eta, t) = self.local(s, eta);
            let mut columns = DMatrix::zeros(j.nrows(), t.len());
            columns.columns_mut(1, block.inner.len()).copy_from(&j.columns(block.inner.start, block.inner.len()));
            out.columns_mut(block.offset, eta.len()).copy_from(&apply_eta_jacobian(&columns, &eta, &t, 1.0));
        }
        out
    }

    /// `(∂u/∂η)ᵀ V` for `V` with one row per point (rows of points on a
    /// section's end are not read).
    pub fn apply_transpose(&self, v: &DMatrix<f64>, eta: &[f64]) -> DMatrix<f64> {
        let mut out = DMatrix::zeros(self.num_eta(), v.ncols());
        for (s, block) in self.blocks.iter().enumerate().filter(|(_, b)| !b.inner.is_empty()) {
            let (eta, t) = self.local(s, eta);
            let mut rows = DMatrix::zeros(t.len(), v.ncols());
            rows.rows_mut(1, block.inner.len()).copy_from(&v.rows(block.inner.start, block.inner.len()));
            out.rows_mut(block.offset, eta.len()).copy_from(&apply_eta_jacobian_transpose(&rows, &eta, &t, 1.0));
        }
        out
    }

    /// `(∂u/∂η)ᵀ M ∂u/∂η` for `M` with one row and column per point.
    pub fn congruence(&self, m: &DMatrix<f64>, eta: &[f64]) -> DMatrix<f64> {
        self.apply_transpose(&self.apply(m, eta), eta)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structured_transpose_and_congruence_match() {
        let eta = [0.3, -1.2, 2.0, 0.1];
        let u = eta_to_t(&eta, 2.0);
        let e = eta_jacobian(&eta, &u, 2.0);
        let v = DMatrix::from_fn(5, 3, |r, c| (r * 3 + c) as f64 * 0.1 - 0.4);
        assert!((apply_eta_jacobian_transpose(&v, &eta, &u, 2.0) - e.transpose() * &v).amax() < 1e-14);
        let m = DMatrix::from_fn(5, 5, |r, c| ((r + 1) * (c + 1)) as f64 * 0.1 + if r == c { 1.0 } else { 0.0 });
        assert!((eta_congruence(&m, &eta, &u, 2.0) - e.transpose() * &m * &e).amax() < 1e-13);
    }

    /// Three sections: the first two share their junction point, the last
    /// two do not; the last section has a single point inside.
    fn three_sections() -> Vec<Vec<Vec2>> {
        let arc = |from: usize, to: usize| (from..=to).map(|i| Vec2::new((i as f64 * 0.3).cos(), (i as f64 * 0.3).sin())).collect::<Vec<_>>();
        vec![arc(0, 6), arc(6, 10), arc(11, 13)]
    }

    #[test]
    fn a_junction_point_is_at_its_integer_and_no_unknown() {
        let sections = three_sections();
        let blocks = Blocks::new(&sections);
        // 7 + 5 + 3 points, the junction point once; unknowns: 5 + 1 inner
        // points and their gaps, then 4 + 1 (the last point of the middle
        // section is inside it), then 2 + 1.
        assert_eq!(blocks.num_points, 14);
        assert_eq!(blocks.num_eta(), 6 + 5 + 3);
        let u = crate::chain::initial_chain_parameters(&sections);
        let back = blocks.parameters(&blocks.eta(&u));
        for (a, b) in u.iter().zip(&back) {
            assert!((a - b).abs() < 1e-14, "{u:?} {back:?}");
        }
        let eta: Vec<f64> = (0..blocks.num_eta()).map(|i| ((i * 7) % 5) as f64 - 2.0).collect();
        let u = blocks.parameters(&eta);
        assert_eq!((u[0], u[6], u[13]), (0.0, 1.0, 3.0));
        assert!(u[1..6].iter().all(|&v| v > 0.0 && v < 1.0));
        assert!(u[7..11].iter().all(|&v| v > 1.0 && v < 2.0));
        assert!(u[11..13].iter().all(|&v| v > 2.0 && v < 3.0));
        assert!(blocks.holds(&u, |a, b| a == b));
    }

    #[test]
    fn block_products_match_finite_differences() {
        let sections = three_sections();
        let blocks = Blocks::new(&sections);
        let eta: Vec<f64> = (0..blocks.num_eta()).map(|i| ((i * 7) % 5) as f64 * 0.4 - 0.8).collect();
        let u = blocks.parameters(&eta);
        let h = 1e-7;
        let e = DMatrix::from_fn(u.len(), eta.len(), |k, j| {
            let mut moved = eta.clone();
            moved[j] += h;
            (blocks.parameters(&moved)[k] - u[k]) / h
        });
        // Whatever the rows or columns of the points on an integer hold is
        // not read: their parameters are no unknowns.
        let on_integer = [0, 6, 13];
        let poison = |m: &DMatrix<f64>, rows: bool, columns: bool| {
            let mut m = m.clone();
            for k in on_integer {
                if rows {
                    m.row_mut(k).fill(f64::NAN);
                }
                if columns {
                    m.column_mut(k).fill(f64::NAN);
                }
            }
            m
        };
        assert!(on_integer.iter().all(|&k| e.row(k).amax() == 0.0));
        let n = u.len();
        let j = DMatrix::from_fn(3, n, |r, c| ((r + 1) * (c + 2) % 7) as f64 * 0.1 - 0.3);
        assert!((blocks.apply(&poison(&j, false, true), &eta) - &j * &e).amax() < 1e-6);
        let v = j.transpose();
        assert!((blocks.apply_transpose(&poison(&v, true, false), &eta) - e.transpose() * &v).amax() < 1e-6);
        let m = DMatrix::from_fn(n, n, |r, c| ((r + 1) * (c + 1) % 5) as f64 * 0.1 + if r == c { 1.0 } else { 0.0 });
        assert!((blocks.congruence(&poison(&m, true, true), &eta) - e.transpose() * &m * &e).amax() < 1e-6);
    }

    #[test]
    fn round_trip() {
        let u = [0.0, 0.1, 0.35, 0.9, 1.4, 2.0];
        let back = eta_to_t(&t_to_eta(&u), 2.0);
        for (a, b) in u.iter().zip(&back) {
            assert!((a - b).abs() < 1e-14);
        }
        assert_eq!(back[5], 2.0);
    }

    #[test]
    fn structured_product_matches() {
        let eta = [0.3, -1.2, 2.0, 0.1];
        let u = eta_to_t(&eta, 2.0);
        let j = DMatrix::from_fn(3, 5, |r, c| (r * 5 + c) as f64 * 0.1 - 0.4);
        let direct = &j * eta_jacobian(&eta, &u, 2.0);
        assert!((apply_eta_jacobian(&j, &eta, &u, 2.0) - direct).abs().max() < 1e-14);
    }

    #[test]
    fn jacobian_matches_finite_differences() {
        let eta = [0.3, -1.2, 2.0, 0.1];
        let u = eta_to_t(&eta, 3.0);
        let j = eta_jacobian(&eta, &u, 3.0);
        for c in 0..eta.len() {
            let mut e = eta;
            e[c] += 1e-7;
            let up = eta_to_t(&e, 3.0);
            for r in 0..u.len() {
                assert!(((up[r] - u[r]) / 1e-7 - j[(r, c)]).abs() < 1e-6);
            }
        }
    }
}
