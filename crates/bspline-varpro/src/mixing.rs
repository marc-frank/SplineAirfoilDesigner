//! Mixing chains of B-spline sections by weights.
//!
//! Chains of the same number of sections, every section of one degree, are
//! mixed section by section: the mix of section `k` is the weighted sum of
//! the chains' sections `k`, `M(u) = Σ w_i C_i(u)` at every parameter `u`.
//! Its control points are the weighted sums of theirs once the sections are
//! written on one knot vector: the union of their knots ([`knot_union`]),
//! into which each section's missing knots are inserted ([`BSpline::refine`],
//! which does not change the curve). The mix is therefore exact, and may
//! have more control points than any chain. Sections of equal knots (open
//! uniform knots of one count) need no insertion. The degree is not raised:
//! it must be the same.
//!
//! The junctions of the mix join as every chain's do where the chains share
//! the continuity in the same terms. Parametric continuity is such: chains
//! joined `C^k` (equal derivatives) make a mix joined `C^k`, as a
//! derivative of the sum is the sum of the derivatives. Geometric
//! continuity is not: of `G^k` chains only the shared junction point (G0)
//! is sure, more only where they agree on it (equal tangent directions and
//! speed ratios, and so on). The mix is not refitted;
//! [`crate::diagnostics::parametric_order`] says what it has.

use crate::curve::BSpline;
use crate::{bail, Result};

/// Knot values of one section closer than this, as a share of the length
/// of its parameter domain, are one value ([`knot_union`]): the rounding of
/// knots that were computed apart.
pub const KNOT_SNAP: f64 = 1e-12;

/// How far the weights may add up to other than 1 before they are refused.
pub const WEIGHT_SUM_TOLERANCE: f64 = 1e-9;

/// The weights checked and scaled to add up to 1 exactly, as far as
/// rounding goes: each finite and at least 0, at least one, and their sum
/// within [`WEIGHT_SUM_TOLERANCE`] of 1.
pub fn mix_weights(weights: &[f64]) -> Result<Vec<f64>> {
    let sum: f64 = weights.iter().sum();
    if weights.is_empty() || weights.iter().any(|w| !(w.is_finite() && *w >= 0.0)) || (sum - 1.0).abs() > WEIGHT_SUM_TOLERANCE {
        bail!("Weights must be finite and nonnegative, and add up to 1.");
    }
    Ok(weights.iter().map(|w| w / sum).collect())
}

/// The union of knot vectors as multisets: each value with the largest
/// multiplicity any of them has it with, in order. Values of different
/// vectors closer than `tolerance` to the first of a group are that
/// group's one value: the group's first (smallest), but the last group's
/// last (largest), so that the ends stay where they are. Two values of one
/// vector are never made one (they are its own knots, not rounding of
/// another's): a knot within `tolerance` of an end, or of another knot of
/// its vector, stays a knot of its own. [`snap_knots`] puts a vector on
/// these values.
pub fn knot_union(vectors: &[&[f64]], tolerance: f64) -> Vec<f64> {
    let groups = groups(vectors, tolerance);
    let mut union = Vec::new();
    for (value, members) in &groups {
        let most = vectors.iter().map(|v| v.iter().filter(|t| members.iter().any(|m| m == *t)).count()).max().unwrap_or(0);
        union.extend(std::iter::repeat_n(*value, most));
    }
    union
}

/// `knots` with every value replaced by the value of its group among
/// `vectors` ([`knot_union`]); `knots` must be one of them.
pub fn snap_knots(knots: &[f64], vectors: &[&[f64]], tolerance: f64) -> Vec<f64> {
    let groups = groups(vectors, tolerance);
    knots.iter().map(|t| groups.iter().find(|(_, members)| members.contains(t)).map_or(*t, |(value, _)| *value)).collect()
}

/// The distinct values of the vectors in groups closer than `tolerance` to
/// the group's first, no two of a group in one vector: each group's value
/// and members.
fn groups(vectors: &[&[f64]], tolerance: f64) -> Vec<(f64, Vec<f64>)> {
    let mut values: Vec<f64> = vectors.iter().flat_map(|v| v.iter().copied()).collect();
    values.sort_by(f64::total_cmp);
    values.dedup();
    let mut groups: Vec<(f64, Vec<f64>)> = Vec::new();
    for v in values {
        match groups.last_mut() {
            Some((first, members))
                if v - *first <= tolerance && !vectors.iter().any(|k| k.contains(&v) && members.iter().any(|m| k.contains(m))) =>
            {
                members.push(v)
            }
            _ => groups.push((v, vec![v])),
        }
    }
    if let Some((value, members)) = groups.last_mut() {
        *value = *members.last().expect("a group has a member");
    }
    groups
}

/// The weighted mix of chains of sections: section `k` of the mix is
/// `Σ w_i C_ik(u)`, exactly, on the union of the knots of the sections
/// `k` of the chains of positive weight ([`knot_union`], values within
/// [`KNOT_SNAP`] of the domain's length one value). A chain of weight 0
/// adds nothing, not even knots: the mix of weights `(1, 0)` is the first
/// chain. The weights are checked and scaled as [`mix_weights`] does.
///
/// Every chain must have the same number of sections, at least one, every
/// section the same degree, and the sections `k` the same parameter
/// domain (within [`KNOT_SNAP`]).
pub fn mix<C: AsRef<[BSpline]>>(chains: &[C], weights: &[f64]) -> Result<Vec<BSpline>> {
    if chains.is_empty() {
        bail!("Need at least one chain to mix.");
    }
    if weights.len() != chains.len() {
        bail!("Need one weight per chain.");
    }
    let weights = mix_weights(weights)?;
    let sections = chains[0].as_ref().len();
    if sections == 0 || chains.iter().any(|c| c.as_ref().len() != sections) {
        bail!("Every chain needs the same number of sections, at least one.");
    }
    let degree = chains[0].as_ref()[0].degree;
    if chains.iter().flat_map(|c| c.as_ref()).any(|s| s.degree != degree) {
        bail!("Every section needs the same degree.");
    }
    // Only chains of positive weight: the mix is theirs.
    let mixed: Vec<(&[BSpline], f64)> = chains.iter().map(|c| c.as_ref()).zip(weights).filter(|(_, w)| *w > 0.0).collect();
    (0..sections)
        .map(|k| {
            let curves: Vec<&BSpline> = mixed.iter().map(|(c, _)| &c[k]).collect();
            let vectors: Vec<&[f64]> = curves.iter().map(|c| c.knots.as_slice()).collect();
            let length = curves.iter().map(|c| c.domain().1 - c.domain().0).fold(0.0, f64::max);
            let tolerance = KNOT_SNAP * length;
            let union = knot_union(&vectors, tolerance);
            let on_union: Vec<BSpline> = curves
                .iter()
                .map(|c| {
                    let snapped = BSpline::new(degree, snap_knots(&c.knots, &vectors, tolerance), c.control_points.clone())?;
                    if snapped.domain() != curves_domain(&union, degree) {
                        bail!("Section {} does not have the same parameter domain in every chain.", k + 1);
                    }
                    snapped.refine(&union)
                })
                .collect::<Result<_>>()?;
            let count = on_union[0].control_points.len();
            let control_points =
                (0..count).map(|j| on_union.iter().zip(&mixed).map(|(c, (_, w))| c.control_points[j] * *w).sum()).collect();
            BSpline::new(degree, union, control_points)
        })
        .collect()
}

/// The domain of a curve of `degree` on `knots`.
fn curves_domain(knots: &[f64], degree: usize) -> (f64, f64) {
    (knots[degree], knots[knots.len() - degree - 1])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{clamped_knots, open_uniform_knots, Vec2};

    fn curve(degree: usize, interior: &[f64], seed: f64) -> BSpline {
        let knots = clamped_knots(degree, interior);
        let n = knots.len() - degree - 1;
        let points = (0..n).map(|i| Vec2::new(i as f64 / (n - 1) as f64, (seed * (i as f64 + 1.0)).sin() * 0.1)).collect();
        BSpline::new(degree, knots, points).unwrap()
    }

    fn parameters() -> impl Iterator<Item = f64> {
        (0..=1000).map(|i| i as f64 / 1000.0)
    }

    /// The mix is the weighted sum of the chains at every parameter, on
    /// the union of their knots: knots one chain has and the other not are
    /// inserted, a knot both have is there as often as either has it.
    #[test]
    fn the_mix_is_the_weighted_sum_of_the_curves() {
        let a = vec![curve(3, &[0.2, 0.5, 0.5, 0.7], 0.7), curve(3, &[0.4], 1.3)];
        let b = vec![curve(3, &[0.3, 0.5, 0.9], 2.1), curve(3, &[0.1, 0.4, 0.6], 0.4)];
        let weights = [0.3, 0.7];
        let mixed = mix(&[a.clone(), b.clone()], &weights).unwrap();
        assert_eq!(mixed[0].knots, clamped_knots(3, &[0.2, 0.3, 0.5, 0.5, 0.7, 0.9]));
        assert_eq!(mixed[1].knots, clamped_knots(3, &[0.1, 0.4, 0.6]));
        for k in 0..2 {
            let worst = parameters().map(|u| (mixed[k].point(u) - (a[k].point(u) * 0.3 + b[k].point(u) * 0.7)).norm()).fold(0.0, f64::max);
            assert!(worst < 1e-12, "section {k}: {worst:e}");
        }
    }

    /// Open uniform knots of one count are one knot vector: nothing is
    /// inserted, and the control points are the weighted sums of theirs.
    #[test]
    fn equal_knots_need_no_insertion() {
        let knots = open_uniform_knots(5, 10).unwrap();
        let chain = |seed: f64| {
            vec![BSpline::new(5, knots.clone(), (0..10).map(|i| Vec2::new(i as f64, (seed * i as f64).cos())).collect()).unwrap()]
        };
        let (a, b, c) = (chain(0.3), chain(0.9), chain(1.7));
        let mixed = mix(&[&a[..], &b[..], &c[..]], &[0.2, 0.3, 0.5]).unwrap();
        assert_eq!(mixed[0].knots, knots);
        for j in 0..10 {
            let sum = a[0].control_points[j] * 0.2 + b[0].control_points[j] * 0.3 + c[0].control_points[j] * 0.5;
            assert!((mixed[0].control_points[j] - sum).norm() < 1e-15);
        }
    }

    /// A chain of weight 0 adds nothing, not even its knots: the mix of
    /// weights (1, 0) is the first chain as it is.
    #[test]
    fn a_chain_of_weight_zero_adds_nothing() {
        let a = vec![curve(4, &[0.25, 0.6], 0.5)];
        let b = vec![curve(4, &[0.1, 0.2, 0.8], 1.5)];
        assert_eq!(mix(&[a.clone(), b], &[1.0, 0.0]).unwrap(), a);
    }

    /// Knots within rounding of each other are one knot: the mix does not
    /// get two knots an ulp apart.
    #[test]
    fn knots_within_rounding_are_one() {
        let a = vec![curve(3, &[0.3, 1.0 / 3.0], 0.5)];
        let b = vec![curve(3, &[0.3 + 1e-14, 1.0 / 3.0 - 2e-16], 1.5)];
        let mixed = mix(&[a.clone(), b.clone()], &[0.5, 0.5]).unwrap();
        assert_eq!(mixed[0].knots, clamped_knots(3, &[0.3, 1.0 / 3.0 - 2e-16]));
        let worst = parameters().map(|u| (mixed[0].point(u) - (a[0].point(u) + b[0].point(u)) * 0.5).norm()).fold(0.0, f64::max);
        assert!(worst < 1e-12, "{worst:e}");
        // The ends stay the ends.
        let union = knot_union(&[&[0.0, 0.0, 1.0, 1.0], &[1e-15, 1e-15, 1.0 - 1e-15, 1.0 - 1e-15]], 1e-12);
        assert_eq!(union, [0.0, 0.0, 1.0, 1.0]);
    }

    /// A vector's own knots are never made one, however close: a knot
    /// within rounding of an end, or of another knot of its curve, stays
    /// one of its own, and the curve mixes, with itself too.
    #[test]
    fn knots_of_one_curve_stay_apart() {
        let union = knot_union(&[&[0.0, 0.0, 1e-13, 1.0, 1.0], &[0.0, 0.0, 1.0, 1.0]], 1e-12);
        assert_eq!(union, [0.0, 0.0, 1e-13, 1.0, 1.0]);
        let b = vec![curve(3, &[0.5], 1.5)];
        for interior in [vec![1e-13, 0.5], vec![0.5, 1.0 - 1e-13], vec![0.5, 0.5 + 5e-13]] {
            let a = vec![curve(3, &interior, 0.5)];
            assert_eq!(mix(&[&a[..]], &[1.0]).unwrap(), a, "{interior:?}");
            let mixed = mix(&[a.clone(), b.clone()], &[0.5, 0.5]).unwrap();
            assert_eq!(mixed[0].knots, a[0].knots, "{interior:?}");
            let worst = parameters().map(|u| (mixed[0].point(u) - (a[0].point(u) + b[0].point(u)) * 0.5).norm()).fold(0.0, f64::max);
            assert!(worst < 1e-12, "{interior:?}: {worst:e}");
        }
    }

    /// The weights must be weights: finite, at least 0 and adding up to 1
    /// (to 1e-9; then scaled to add up to 1). The chains must match.
    #[test]
    fn what_cannot_be_mixed_is_refused() {
        let weights = "Weights must be finite and nonnegative, and add up to 1.";
        for w in [vec![0.5, 0.6], vec![1.5, -0.5], vec![f64::NAN, 1.0], vec![f64::INFINITY, 0.0], vec![]] {
            assert_eq!(mix_weights(&w).unwrap_err().0, weights, "{w:?}");
        }
        let scaled = mix_weights(&[0.25, 0.75 + 5e-10]).unwrap();
        assert!((scaled.iter().sum::<f64>() - 1.0).abs() < 1e-15 && scaled[0] < 0.25);
        let a = vec![curve(3, &[0.5], 0.5)];
        let two = vec![curve(3, &[0.5], 0.5), curve(3, &[], 0.5)];
        let quartic = vec![curve(4, &[0.5], 0.5)];
        let none: [Vec<BSpline>; 0] = [];
        assert_eq!(mix(&none, &[]).unwrap_err().0, "Need at least one chain to mix.");
        assert_eq!(mix(&[a.clone(), a.clone()], &[1.0]).unwrap_err().0, "Need one weight per chain.");
        assert_eq!(mix(&[a.clone(), a.clone()], &[0.7, 0.7]).unwrap_err().0, weights);
        assert_eq!(mix(&[a.clone(), two], &[0.5, 0.5]).unwrap_err().0, "Every chain needs the same number of sections, at least one.");
        assert_eq!(mix(&[a.clone(), quartic], &[0.5, 0.5]).unwrap_err().0, "Every section needs the same degree.");
        let mut longer = a.clone();
        longer[0].knots.iter_mut().for_each(|t| *t *= 2.0);
        assert_eq!(mix(&[a, longer], &[0.5, 0.5]).unwrap_err().0, "Section 1 does not have the same parameter domain in every chain.");
    }
}
