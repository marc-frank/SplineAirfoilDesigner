//! Monotone softplus reparameterization of the chain parameters.
//!
//! Every section has its own block of unknowns ([`Blocks`]): the parameters
//! of its points from its start `s` to its end `s + 1` are cumulative sums
//! of `softplus(η)` scaled to end there, so any unconstrained `η` gives
//! strictly increasing parameters with fixed ends. A point on a junction
//! (shared by both sections) is the end of one section and the start of
//! the next: its parameter is the integer, not an unknown, and no point
//! crosses it. Free knots are unknowns of the same kind (`KnotGaps`).

use std::ops::Range;

use nalgebra::DMatrix;

use crate::basis::{clamped_knots, interior_knots};
use crate::chain::{groups, shared_junctions};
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
/// the minimum knot gap, if larger, but at most what gives all the spans
/// half of the section together), or just under the span's starting length
/// if that is shorter: knots packed closer than any two points leave
/// spans without data where the curve can wobble unseen. Sections with a
/// repeated interior knot keep their knots, and so do all sections of a fit
/// that keeps its knots: it has no knot unknowns.
pub(crate) struct KnotGaps {
    degree: usize,
    /// Per section: the gap floors, or `None` for a section that keeps its knots.
    floors: Vec<Option<Vec<f64>>>,
    fixed: Vec<Vec<f64>>,
}

impl KnotGaps {
    /// The gaps of `knots`, with `free` knots for points at chain
    /// `parameters`, else all kept.
    pub fn new(knots: Vec<Vec<f64>>, degree: usize, parameters: &[f64], min_knot_gap: f64, free: bool) -> Self {
        let floors = groups(parameters, knots.len())
            .into_iter()
            .zip(&knots)
            .map(|((_, local), k)| {
                let inner = interior_knots(k, degree);
                if !free || inner.is_empty() || !inner.windows(2).all(|w| w[1] > w[0]) {
                    return None;
                }
                let mut ts = vec![0.0];
                ts.extend(local);
                ts.push(1.0);
                ts.sort_by(f64::total_cmp);
                ts.dedup();
                let closest = ts.windows(2).map(|w| w[1] - w[0]).fold(f64::INFINITY, f64::min);
                let floor = closest.max(min_knot_gap).min(0.5 / (inner.len() + 1) as f64);
                Some(gaps(inner).iter().map(|g| floor.min(0.999 * g)).collect())
            })
            .collect();
        KnotGaps { degree, floors, fixed: knots }
    }

    /// Which sections have knots among the unknowns.
    pub fn free(&self) -> Vec<bool> {
        self.floors.iter().map(Option::is_some).collect()
    }

    /// The unknowns of the starting knots.
    pub fn start(&self) -> Vec<f64> {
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

    /// The knot vectors of unknowns `xi`: each knot is the sum of the floors
    /// up to it plus its place among the room they leave ([`eta_to_t`]).
    pub fn knots(&self, xi: &[f64]) -> Vec<Vec<f64>> {
        let mut offset = 0;
        self.floors
            .iter()
            .zip(&self.fixed)
            .map(|(floor, fixed)| match floor {
                None => fixed.clone(),
                Some(floor) => {
                    let t = eta_to_t(&xi[offset..offset + floor.len()], room(floor));
                    offset += floor.len();
                    let mut below = 0.0;
                    let interior: Vec<f64> = floor[..floor.len() - 1]
                        .iter()
                        .zip(&t[1..])
                        .map(|(f, t)| {
                            below += f;
                            below + t
                        })
                        .collect();
                    clamped_knots(self.degree, &interior)
                }
            })
            .collect()
    }

    /// `∂t/∂ξ`: the interior knots of the free sections (rows, section after
    /// section) by the unknowns, each section's block the inner rows of its
    /// [`eta_jacobian`].
    pub fn derivatives(&self, xi: &[f64]) -> DMatrix<f64> {
        let rows: usize = self.floors.iter().flatten().map(|f| f.len() - 1).sum();
        let mut out = DMatrix::zeros(rows, xi.len());
        let (mut row, mut offset) = (0, 0);
        for floor in self.floors.iter().flatten() {
            let (gaps, room) = (floor.len(), room(floor));
            let x = &xi[offset..offset + gaps];
            let block = eta_jacobian(x, &eta_to_t(x, room), room);
            out.view_mut((row, offset), (gaps - 1, gaps)).copy_from(&block.rows(1, gaps - 1));
            row += gaps - 1;
            offset += gaps;
        }
        out
    }
}

/// What a section's gap floors leave to share out.
fn room(floor: &[f64]) -> f64 {
    1.0 - floor.iter().sum::<f64>()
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

    /// A span at the smallest width a fit allows keeps it in the next fit,
    /// also where the widths of all spans would add up to more than half the
    /// section.
    #[test]
    fn the_smallest_span_does_not_shrink_from_fit_to_fit() {
        let points: Vec<Vec2> = (0..101).map(|i| Vec2::new(i as f64 / 100.0, (i as f64 / 16.0).sin())).collect();
        let sections = std::slice::from_ref(&points);
        let u = crate::chain::initial_chain_parameters(sections);
        let mut knots = vec![crate::open_uniform_knots(3, 19).unwrap()]; // 16 spans
        let mut narrowest = Vec::new();
        for _ in 0..4 {
            let gaps = KnotGaps::new(knots, 3, &u, 0.05, true);
            // The first span squeezed to its floor.
            let mut xi = vec![1.0; 16];
            xi[0] = -40.0;
            knots = gaps.knots(&xi);
            narrowest.push(self::gaps(interior_knots(&knots[0], 3))[0]);
        }
        assert!(narrowest.iter().all(|w| (w / (0.5 / 16.0) - 1.0).abs() < 0.01), "{narrowest:?}");
    }

    #[test]
    fn knot_gaps_reproduce_their_start_and_keep_the_floor() {
        let pts: Vec<Vec2> = (0..41).map(|i| Vec2::new(i as f64 / 40.0, (i as f64 / 6.0).sin())).collect();
        let knots = vec![clamped_knots(3, &[0.2, 0.5, 0.52, 0.9])];
        let u = crate::chain::initial_chain_parameters(std::slice::from_ref(&pts));
        let gaps = KnotGaps::new(knots.clone(), 3, &u, 0.05, true);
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

    /// Gap unknowns of any size, or no number, give valid knots at least
    /// their floors apart, as the unknowns of the data parameters give
    /// increasing parameters.
    #[test]
    fn knot_gaps_take_any_unknowns() {
        let pts: Vec<Vec2> = (0..41).map(|i| Vec2::new(i as f64 / 40.0, (i as f64 / 6.0).sin())).collect();
        let u = crate::chain::initial_chain_parameters(std::slice::from_ref(&pts));
        let gaps = KnotGaps::new(vec![clamped_knots(3, &[0.2, 0.5, 0.52, 0.9])], 3, &u, 0.05, true);
        let floor = gaps.floors[0].as_ref().unwrap();
        for wild in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::MAX] {
            let xi = [wild, 0.0, wild, 1.0, wild];
            let knots = gaps.knots(&xi);
            crate::validate_knots(&knots[0], 3).unwrap();
            assert!(self::gaps(interior_knots(&knots[0], 3)).iter().zip(floor).all(|(g, f)| g + 1e-12 >= *f), "{wild}: {knots:?}");
            assert!(gaps.derivatives(&xi).iter().all(|v| v.is_finite()), "{wild}");
        }
    }
}
