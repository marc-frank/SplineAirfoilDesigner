//! The radar chart of a mix's weights (docs/design-language.md, section 6,
//! "Radar chart"): one spoke an airfoil, spoke 0 at the top and the others
//! clockwise, each weight a point along its spoke. The weights are never
//! negative and sum to 1.
//!
//! The chart is warped radially, `r = w^p` with `p = ln 2 / ln n`, so the
//! equal share `1/n` stands at half the radius whatever `n` is (two spokes
//! are not warped). The weight polygon's edges are straight in the weights
//! and drawn warped, as the grid rings are; the centre handle is the
//! weights' centroid `sum w_i d_i` (`d_i` the unit spokes), warped as a
//! vertex is, so it moves inside the outer ring and stands in the middle
//! for equal weights.
//!
//! The weight math is pure functions here (set a weight, equal shares, the
//! weights for a centroid, adding and removing a spoke, the lock rule),
//! each keeping the weights at or above 0 with a sum of 1 to rounding.

#![allow(dead_code)] // The Mixing view (the next stage) is its caller.

use std::f64::consts::{LN_2, TAU};

/// The most spokes the chart draws: the most airfoils a mix holds.
pub const MAX_SPOKES: usize = 12;

/// Weights (and sums of them) at or below this are none.
const TINY: f64 = 1e-12;

/// The warp's exponent for `n` spokes: `ln 2 / ln n`, so `(1/n)^p` is
/// one half; 1 for two spokes or fewer.
pub fn exponent(n: usize) -> f64 {
    if n <= 2 {
        1.0
    } else {
        LN_2 / (n as f64).ln()
    }
}

/// A weight's radius in the chart, 0 to 1: `w^p`.
pub fn warp(w: f64, n: usize) -> f64 {
    w.clamp(0.0, 1.0).powf(exponent(n))
}

/// The weight at radius `r` of the chart: the inverse of [`warp`].
pub fn unwarp(r: f64, n: usize) -> f64 {
    r.clamp(0.0, 1.0).powf(1.0 / exponent(n))
}

/// The unit direction of spoke `i` of `n` on the screen (x to the right,
/// y down): spoke 0 up, the others clockwise.
pub fn spoke(i: usize, n: usize) -> [f64; 2] {
    let angle = TAU * i as f64 / n.max(1) as f64;
    [angle.sin(), -angle.cos()]
}

/// A point of the weights' plane (a vertex `w d_i`, a centroid) at its
/// place in the chart's unit disc: its direction kept, its length warped.
pub fn warp_point(c: [f64; 2], n: usize) -> [f64; 2] {
    let r = c[0].hypot(c[1]);
    if r <= 0.0 {
        return [0.0, 0.0];
    }
    let k = warp(r, n) / r;
    [c[0] * k, c[1] * k]
}

/// The point of the weights' plane at a place `s` of the chart's unit
/// disc: the inverse of [`warp_point`] (a place outside the disc is taken
/// at its edge).
pub fn unwarp_point(s: [f64; 2], n: usize) -> [f64; 2] {
    let r = s[0].hypot(s[1]);
    if r <= 0.0 {
        return [0.0, 0.0];
    }
    let k = unwarp(r, n) / r;
    [s[0] * k, s[1] * k]
}

/// The weights' centroid `sum w_i d_i`: the middle for equal weights, the
/// tip of a spoke for all the weight on it.
pub fn centroid(weights: &[f64]) -> [f64; 2] {
    let n = weights.len();
    weights.iter().enumerate().fold([0.0, 0.0], |c, (i, &w)| {
        let d = spoke(i, n);
        [c[0] + w * d[0], c[1] + w * d[1]]
    })
}

/// How many weights are not locked.
fn unlocked_count(locked: &[bool]) -> usize {
    locked.iter().filter(|&&l| !l).count()
}

/// What the locked weights leave the others: 1 less their sum.
pub fn budget(weights: &[f64], locked: &[bool]) -> f64 {
    let held: f64 = weights.iter().zip(locked).filter(|(_, &l)| l).map(|(w, _)| w).sum();
    (1.0 - held).max(0.0)
}

/// Whether weight `i` may be locked: the lock rule keeps at least two
/// weights unlocked, since a weight moves only against another. Unlocking
/// is always allowed.
pub fn may_lock(locked: &[bool], i: usize) -> bool {
    !locked[i] && unlocked_count(locked) > 2
}

/// Locks or unlocks weight `i`; refused (false) where locking would leave
/// fewer than two weights unlocked ([`may_lock`]).
pub fn set_locked(locked: &mut [bool], i: usize, on: bool) -> bool {
    if on == locked[i] || (on && !may_lock(locked, i)) {
        return false;
    }
    locked[i] = on;
    true
}

/// Brings the weights back to a sum of 1 by the unlocked ones: no weight
/// below 0 (nor not a number), the unlocked scaled to what the locked
/// leave them (shared equally where they hold none), the rounding left
/// over given to the largest unlocked weight. With every weight locked
/// (or the locked over 1), all of them are scaled.
pub fn settle(weights: &mut [f64], locked: &[bool]) {
    let n = weights.len();
    if n == 0 {
        return;
    }
    for w in weights.iter_mut() {
        if !w.is_finite() || *w < 0.0 {
            *w = 0.0;
        }
    }
    let held: f64 = (0..n).filter(|&i| locked[i]).map(|i| weights[i]).sum();
    let free: Vec<usize> = (0..n).filter(|&i| !locked[i]).collect();
    let (scaled, share): (Vec<usize>, f64) = if free.is_empty() || held > 1.0 { ((0..n).collect(), 1.0) } else { (free, 1.0 - held) };
    let sum: f64 = scaled.iter().map(|&i| weights[i]).sum();
    for &i in &scaled {
        weights[i] = if sum > TINY { weights[i] * share / sum } else { share / scaled.len() as f64 };
    }
    // The rounding left: onto the largest, which it cannot take below 0.
    let left = 1.0 - weights.iter().sum::<f64>();
    if let Some(&k) = scaled.iter().max_by(|&&a, &&b| weights[a].total_cmp(&weights[b])) {
        weights[k] = (weights[k] + left).max(0.0);
    }
}

/// Sets weight `i` to `value` (held to what the locked leave) and shares
/// the rest among the other unlocked weights in their proportions, or
/// equally where they hold none. A locked weight, or one with no other
/// unlocked weight to move against, is not set. Whether any weight
/// changed.
pub fn set_weight(weights: &mut [f64], locked: &[bool], i: usize, value: f64) -> bool {
    let n = weights.len();
    let others: Vec<usize> = (0..n).filter(|&j| j != i && !locked[j]).collect();
    if i >= n || locked[i] || others.is_empty() || !value.is_finite() {
        return false;
    }
    let before = weights.to_vec();
    let budget = budget(weights, locked);
    let value = value.clamp(0.0, budget);
    let rest = budget - value;
    let sum: f64 = others.iter().map(|&j| weights[j]).sum();
    for &j in &others {
        weights[j] = if sum > TINY { weights[j] * rest / sum } else { rest / others.len() as f64 };
    }
    weights[i] = value;
    settle(weights, locked);
    weights != before.as_slice()
}

/// Gives the unlocked weights equal shares of what the locked leave.
/// Whether any weight changed.
pub fn equalize(weights: &mut [f64], locked: &[bool]) -> bool {
    let m = unlocked_count(locked);
    if m == 0 {
        return false;
    }
    let before = weights.to_vec();
    let share = budget(weights, locked) / m as f64;
    for (w, _) in weights.iter_mut().zip(locked).filter(|(_, &l)| !l) {
        *w = share;
    }
    settle(weights, locked);
    weights != before.as_slice()
}

/// Adds a spoke: the new weight is `1/(n+1)` and every other is scaled by
/// `n/(n+1)`, so their proportions stay; the new one is unlocked.
pub fn add(weights: &mut Vec<f64>, locked: &mut Vec<bool>) {
    let n = weights.len() as f64;
    for w in weights.iter_mut() {
        *w *= n / (n + 1.0);
    }
    weights.push(1.0 / (n + 1.0));
    locked.push(false);
    settle(weights, locked);
}

/// Removes spoke `i`: its weight goes to the unlocked others in their
/// proportions (equally where they hold none). Where fewer than two
/// weights would stay unlocked, every lock is let go, as the lock rule
/// asks.
pub fn remove(weights: &mut Vec<f64>, locked: &mut Vec<bool>, i: usize) {
    if i >= weights.len() {
        return;
    }
    weights.remove(i);
    locked.remove(i);
    settle(weights, locked);
    if unlocked_count(locked) < 2 {
        locked.iter_mut().for_each(|l| *l = false);
    }
}

/// The weights whose centroid is `target` nearest the weights as they are
/// (the Euclidean projection onto the weights of that centroid), the
/// locked ones kept: the centre handle's drag. A target the unlocked
/// weights cannot reach is taken at the nearest centroid they can. With
/// fewer than two unlocked weights nothing moves. Whether any weight
/// changed.
pub fn solve_centroid(weights: &mut [f64], locked: &[bool], target: [f64; 2]) -> bool {
    let n = weights.len();
    let free: Vec<usize> = (0..n).filter(|&i| !locked[i]).collect();
    let budget = budget(weights, locked);
    if free.len() < 2 || budget <= TINY || !(target[0].is_finite() && target[1].is_finite()) {
        return false;
    }
    let before = weights.to_vec();
    // In shares of the budget: the unlocked weights' own centroid.
    let held = centroid(&(0..n).map(|i| if locked[i] { weights[i] } else { 0.0 }).collect::<Vec<_>>());
    let goal = [(target[0] - held[0]) / budget, (target[1] - held[1]) / budget];
    let tips: Vec<[f64; 2]> = free.iter().map(|&i| spoke(i, n)).collect();
    let start: Vec<f64> = free.iter().map(|&i| weights[i] / budget).collect();
    let shares = match reach(&tips, goal) {
        Reach::Inside => project_with_centroid(&tips, &start, goal),
        Reach::Edge(a, b, s) => {
            let mut v = vec![0.0; tips.len()];
            v[a] += 1.0 - s;
            v[b] += s;
            v
        }
    };
    for (&i, v) in free.iter().zip(&shares) {
        weights[i] = v * budget;
    }
    settle(weights, locked);
    weights != before.as_slice()
}

/// Where a centroid lies against the polygon of the tips (in their order
/// round the circle).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Reach {
    /// Inside or on it.
    Inside,
    /// Outside: the nearest point of the polygon is `(1 - s) a + s b` on
    /// its edge from tip `a` to tip `b`.
    Edge(usize, usize, f64),
}

/// Where `goal` lies against the convex polygon of `tips` (at least two,
/// distinct points of the unit circle in their order round it): inside,
/// or outside with its nearest point. Two tips make a segment.
fn reach(tips: &[[f64; 2]], goal: [f64; 2]) -> Reach {
    let m = tips.len();
    let edges: Vec<(usize, usize)> = if m == 2 { vec![(0, 1)] } else { (0..m).map(|a| (a, (a + 1) % m)).collect() };
    let cross = |a: [f64; 2], b: [f64; 2], q: [f64; 2]| (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]);
    if m > 2 {
        // The tips go clockwise on the screen, so the inside is where
        // every edge turns the same way; a hair outside counts as on it.
        let orientation = (0..m).map(|a| cross([0.0, 0.0], tips[a], tips[(a + 1) % m])).sum::<f64>().signum();
        if edges.iter().all(|&(a, b)| orientation * cross(tips[a], tips[b], goal) >= -TINY) {
            return Reach::Inside;
        }
    }
    let mut best = (f64::INFINITY, Reach::Inside);
    for &(a, b) in &edges {
        let (p, q) = (tips[a], tips[b]);
        let along = [q[0] - p[0], q[1] - p[1]];
        let s = (((goal[0] - p[0]) * along[0] + (goal[1] - p[1]) * along[1]) / (along[0].powi(2) + along[1].powi(2))).clamp(0.0, 1.0);
        let at = [p[0] + s * along[0], p[1] + s * along[1]];
        let distance = (goal[0] - at[0]).hypot(goal[1] - at[1]);
        if distance < best.0 {
            best = (distance, Reach::Edge(a, b, s));
        }
    }
    // Two tips are a segment: a goal on it is met there exactly.
    best.1
}

/// The Euclidean projection of `y` onto the simplex (each share at or
/// above 0, their sum 1), and the number of shares it keeps above 0.
fn project_onto_simplex(y: &[f64]) -> (Vec<f64>, usize) {
    let mut sorted = y.to_vec();
    sorted.sort_by(|a, b| b.total_cmp(a));
    let (mut sum, mut tau, mut kept) = (0.0, 0.0, 1);
    for (k, &u) in sorted.iter().enumerate() {
        sum += u;
        let t = (sum - 1.0) / (k + 1) as f64;
        if u - t > 0.0 {
            (tau, kept) = (t, k + 1);
        }
    }
    (y.iter().map(|&v| (v - tau).max(0.0)).collect(), kept)
}

/// The shares (on the simplex) whose centroid over `tips` is `goal`
/// nearest `start`: the projection of `start` onto the simplex's points of
/// that centroid, for a goal inside the tips' polygon and at least three
/// tips.
///
/// The constraint is two-dimensional, so its dual is a concave function of
/// a point `mu` of the plane, maximised by Newton's method: for each `mu`
/// the shares are the projection of `start + D^T mu` onto the simplex, and
/// the dual's gradient is `goal - D v`, the centroid still missing. Each
/// step solves with the projection's Jacobian on its support (the
/// generalized Hessian `D P D^T`), backtracking until the dual rises; it
/// ends when the centroid is met to rounding.
fn project_with_centroid(tips: &[[f64; 2]], start: &[f64], goal: [f64; 2]) -> Vec<f64> {
    let m = tips.len();
    let shares_at = |mu: [f64; 2]| {
        let y: Vec<f64> = (0..m).map(|i| start[i] + tips[i][0] * mu[0] + tips[i][1] * mu[1]).collect();
        project_onto_simplex(&y).0
    };
    let missing = |v: &[f64]| {
        let c = (0..m).fold([0.0, 0.0], |c, i| [c[0] + v[i] * tips[i][0], c[1] + v[i] * tips[i][1]]);
        [goal[0] - c[0], goal[1] - c[1]]
    };
    // The dual: the Lagrangian at its minimising shares.
    let dual = |mu: [f64; 2], v: &[f64]| {
        let r = missing(v);
        0.5 * v.iter().zip(start).map(|(a, b)| (a - b).powi(2)).sum::<f64>() + mu[0] * r[0] + mu[1] * r[1]
    };
    let mut mu = [0.0, 0.0];
    let mut v = shares_at(mu);
    for _ in 0..200 {
        let r = missing(&v);
        let size = r[0].hypot(r[1]);
        if size <= 1e-15 {
            break;
        }
        // D P D^T over the support S, P = I - 1 1^T / |S|.
        let support: Vec<usize> = (0..m).filter(|&i| v[i] > 0.0).collect();
        let k = support.len() as f64;
        let mean = support.iter().fold([0.0, 0.0], |c, &i| [c[0] + tips[i][0] / k, c[1] + tips[i][1] / k]);
        let mut h = [[0.0; 2]; 2];
        for &i in &support {
            let d = [tips[i][0] - mean[0], tips[i][1] - mean[1]];
            for a in 0..2 {
                for b in 0..2 {
                    h[a][b] += d[a] * d[b];
                }
            }
        }
        let ridge = 1e-12 * (1.0 + h[0][0] + h[1][1]);
        h[0][0] += ridge;
        h[1][1] += ridge;
        let det = h[0][0] * h[1][1] - h[0][1] * h[1][0];
        let newton = [(h[1][1] * r[0] - h[0][1] * r[1]) / det, (h[0][0] * r[1] - h[1][0] * r[0]) / det];
        let here = dual(mu, &v);
        let mut stepped = false;
        // Newton's step, halved until the dual rises; else the gradient's
        // step 1/L, L = m bounding the Hessian (every tip is a unit), which
        // always does.
        for direction in [newton, [r[0] / m as f64, r[1] / m as f64]] {
            let slope = direction[0] * r[0] + direction[1] * r[1];
            let mut t = 1.0;
            while t > 1e-12 {
                let next = [mu[0] + t * direction[0], mu[1] + t * direction[1]];
                let w = shares_at(next);
                // Near the answer the dual's rise is below its rounding:
                // a step that shrinks the centroid still missing is taken.
                let left = missing(&w);
                if dual(next, &w) >= here + 1e-4 * t * slope || left[0].hypot(left[1]) < (1.0 - 1e-4 * t) * size {
                    (mu, v, stepped) = (next, w, true);
                    break;
                }
                t *= 0.5;
            }
            if stepped {
                break;
            }
        }
        if !stepped {
            break;
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Weights from a small generator: reproducible without a crate.
    struct Draw(u64);

    impl Draw {
        fn next(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }

        fn weights(&mut self, n: usize) -> Vec<f64> {
            let raw: Vec<f64> = (0..n).map(|_| self.next()).collect();
            let sum: f64 = raw.iter().sum();
            raw.iter().map(|w| w / sum).collect()
        }
    }

    fn sum(weights: &[f64]) -> f64 {
        weights.iter().sum()
    }

    /// Every weight at or above 0 and their sum 1 to rounding.
    fn assert_weights(weights: &[f64]) {
        assert!(weights.iter().all(|&w| w >= 0.0 && w.is_finite()), "{weights:?}");
        assert!((sum(weights) - 1.0).abs() <= 1e-12, "sum {} of {weights:?}", sum(weights));
    }

    fn near(a: [f64; 2], b: [f64; 2], tolerance: f64) -> bool {
        (a[0] - b[0]).hypot(a[1] - b[1]) <= tolerance
    }

    /// Spoke 0 points up and the others go clockwise on the screen (y
    /// down), each a unit.
    #[test]
    fn spokes_start_at_the_top_and_go_clockwise() {
        assert!(near(spoke(0, 4), [0.0, -1.0], 1e-15));
        assert!(near(spoke(1, 4), [1.0, 0.0], 1e-15), "the second to the right");
        assert!(near(spoke(2, 4), [0.0, 1.0], 1e-15));
        assert!(near(spoke(3, 4), [-1.0, 0.0], 1e-15));
        assert!(near(spoke(1, 2), [0.0, 1.0], 1e-15), "two spokes: up and down");
        for n in 1..=MAX_SPOKES {
            for i in 0..n {
                let d = spoke(i, n);
                assert!((d[0].hypot(d[1]) - 1.0).abs() < 1e-15);
            }
        }
    }

    /// The warp puts the equal share at half the radius for any count; two
    /// spokes (and one) are not warped; unwarp undoes it.
    #[test]
    fn the_equal_share_stands_at_half_the_radius() {
        assert_eq!(exponent(1), 1.0);
        assert_eq!(exponent(2), 1.0);
        for n in 2..=MAX_SPOKES {
            assert!((warp(1.0 / n as f64, n) - 0.5).abs() < 1e-14, "n = {n}");
            assert_eq!(warp(0.0, n), 0.0);
            assert_eq!(warp(1.0, n), 1.0);
            for w in [0.0, 0.01, 0.05, 0.3, 0.77, 1.0] {
                assert!((unwarp(warp(w, n), n) - w).abs() < 1e-14, "n = {n}, w = {w}");
            }
        }
        assert_eq!(warp(0.3, 2), 0.3, "two spokes are not warped");
        assert_eq!(warp(0.3, 1), 0.3);
        // A point keeps its direction; its length is warped.
        let c = [0.1, -0.2];
        let s = warp_point(c, 5);
        assert!((s[0] / s[1] - c[0] / c[1]).abs() < 1e-14);
        assert!((s[0].hypot(s[1]) - warp(c[0].hypot(c[1]), 5)).abs() < 1e-15);
        assert!(near(unwarp_point(s, 5), c, 1e-15));
        assert_eq!(warp_point([0.0, 0.0], 5), [0.0, 0.0]);
    }

    /// The centroid: the middle for equal weights, a spoke's tip for all
    /// the weight on it.
    #[test]
    fn the_centroid_of_the_weights() {
        for n in 2..=MAX_SPOKES {
            assert!(near(centroid(&vec![1.0 / n as f64; n]), [0.0, 0.0], 1e-15), "n = {n}");
            let mut one = vec![0.0; n];
            one[n - 1] = 1.0;
            assert!(near(centroid(&one), spoke(n - 1, n), 1e-15));
        }
        assert!(near(centroid(&[0.75, 0.25]), [0.0, -0.5], 1e-15), "two spokes: along the line");
    }

    /// Setting a weight shares the rest among the unlocked others in their
    /// proportions; locked weights stay; where the others hold nothing they
    /// share equally; a value past what the locked leave is held to it.
    #[test]
    fn setting_a_weight_rebalances_the_unlocked_others() {
        let mut w = vec![0.4, 0.3, 0.2, 0.1];
        let locked = [false, false, true, false];
        assert!(set_weight(&mut w, &locked, 0, 0.6));
        assert_weights(&w);
        assert_eq!(w[0], 0.6);
        assert_eq!(w[2], 0.2, "locked");
        // 0.2 left for the second and fourth, 3 : 1.
        assert!((w[1] - 0.15).abs() < 1e-15 && (w[3] - 0.05).abs() < 1e-15, "{w:?}");
        // Past the budget: held to it, the others at 0.
        assert!(set_weight(&mut w, &locked, 1, 2.0));
        assert_weights(&w);
        assert!((w[1] - 0.8).abs() < 1e-15 && w[0] == 0.0 && w[3] == 0.0 && w[2] == 0.2, "{w:?}");
        // The others hold nothing: they share equally.
        assert!(set_weight(&mut w, &locked, 1, 0.4));
        assert!((w[0] - 0.2).abs() < 1e-15 && (w[3] - 0.2).abs() < 1e-15, "{w:?}");
        assert_weights(&w);
        // A locked weight, or one with no unlocked other, is not set.
        assert!(!set_weight(&mut w, &locked, 2, 0.5));
        assert!(!set_weight(&mut w, &[false, true, true, true], 0, 0.5));
        // Below 0: held at 0.
        assert!(set_weight(&mut w, &locked, 0, -1.0));
        assert_eq!(w[0], 0.0);
        assert_weights(&w);
    }

    /// Many settings in a row keep the sum at 1 without drift.
    #[test]
    fn the_sum_does_not_drift() {
        let mut draw = Draw(0x9E37_79B9_7F4A_7C15);
        let mut w = draw.weights(7);
        let locked = [false, true, false, false, true, false, false];
        let held = (w[1], w[4]);
        for step in 0..10_000 {
            let i = [0, 2, 3, 5, 6][step % 5];
            set_weight(&mut w, &locked, i, draw.next() * 0.5);
            assert_weights(&w);
        }
        assert_eq!((w[1], w[4]), held, "the locked weights never moved");
    }

    /// Equal weights: the unlocked share what the locked leave.
    #[test]
    fn equal_weights_share_what_the_locked_leave() {
        let mut w = vec![0.5, 0.1, 0.3, 0.1];
        assert!(equalize(&mut w, &[true, false, false, false]));
        assert_eq!(w[0], 0.5);
        for &x in &w[1..] {
            assert!((x - 0.5 / 3.0).abs() < 1e-15);
        }
        assert_weights(&w);
        assert!(!equalize(&mut w, &[true, false, false, false]), "already equal");
        let mut w = vec![0.2, 0.8];
        equalize(&mut w, &[false, false]);
        assert_eq!(w, [0.5, 0.5]);
    }

    /// The lock rule: at least two weights stay unlocked.
    #[test]
    fn locking_leaves_two_unlocked() {
        let mut locked = vec![false, false, false];
        assert!(may_lock(&locked, 0));
        assert!(set_locked(&mut locked, 0, true));
        assert!(!may_lock(&locked, 1), "it would leave one");
        assert!(!set_locked(&mut locked, 1, true));
        assert_eq!(locked, [true, false, false]);
        assert!(!may_lock(&locked, 0), "locked already");
        assert!(set_locked(&mut locked, 0, false), "unlocking is always allowed");
        let mut two = vec![false, false];
        assert!(!set_locked(&mut two, 0, true), "two weights: neither locks");
    }

    /// Adding a spoke gives it 1/(n+1) and keeps the others' proportions;
    /// removing one renormalizes, its weight going to the unlocked; where
    /// all that is left holds nothing, the weights are equal.
    #[test]
    fn adding_and_removing_spokes() {
        let (mut w, mut locked) = (Vec::new(), Vec::new());
        add(&mut w, &mut locked);
        assert_eq!((w.clone(), locked.clone()), (vec![1.0], vec![false]));
        add(&mut w, &mut locked);
        assert_eq!(w, [0.5, 0.5]);
        set_weight(&mut w, &locked, 0, 0.8);
        add(&mut w, &mut locked);
        assert!((w[2] - 1.0 / 3.0).abs() < 1e-15);
        assert!((w[0] / w[1] - 4.0).abs() < 1e-12, "the proportions stay: {w:?}");
        assert_weights(&w);
        // Removing: the third's weight goes to the unlocked second.
        let mut w = vec![0.5, 0.2, 0.3];
        let mut locked = vec![true, false, false];
        add(&mut w, &mut locked);
        assert_eq!(locked, [true, false, false, false]);
        let mut w2 = vec![0.5, 0.2, 0.2, 0.1];
        let mut l2 = vec![true, false, false, false];
        remove(&mut w2, &mut l2, 3);
        assert_eq!(w2[0], 0.5, "the lock holds");
        assert!((w2[1] - 0.25).abs() < 1e-15 && (w2[2] - 0.25).abs() < 1e-15, "{w2:?}");
        assert_weights(&w2);
        // Fewer than two unlocked left: the locks are let go.
        remove(&mut w2, &mut l2, 2);
        assert_eq!(l2, [false, false]);
        assert_eq!(w2, [0.5, 0.5]);
        // All that is left holds nothing: equal weights.
        let mut w3 = vec![0.0, 0.0, 1.0];
        let mut l3 = vec![false; 3];
        remove(&mut w3, &mut l3, 2);
        assert_eq!(w3, [0.5, 0.5]);
        remove(&mut w3, &mut l3, 0);
        assert_eq!(w3, [1.0]);
        remove(&mut w3, &mut l3, 0);
        assert!(w3.is_empty() && l3.is_empty());
    }

    /// The projection onto the simplex: the nearest shares that are at or
    /// above 0 and sum to 1.
    #[test]
    fn projection_onto_the_simplex() {
        let (v, kept) = project_onto_simplex(&[0.5, 0.3, 0.2]);
        assert_eq!((v, kept), (vec![0.5, 0.3, 0.2], 3));
        let (v, kept) = project_onto_simplex(&[2.0, 0.0, -1.0]);
        assert_eq!((v, kept), (vec![1.0, 0.0, 0.0], 1));
        let (v, _) = project_onto_simplex(&[0.6, 0.6, 0.0]);
        assert_eq!(v, [0.5, 0.5, 0.0]);
    }

    /// The centre handle: every centroid the unlocked weights can reach is
    /// met (to 1e-12), the sum stays 1, the locked weights stay, and the
    /// weights are the nearest that meet it (no step along a direction
    /// that keeps the centroid and the simplex comes closer).
    #[test]
    fn the_weights_meet_a_reachable_centroid() {
        let mut draw = Draw(0x2545_F491_4F6C_DD1D);
        for n in 3..=MAX_SPOKES {
            for round in 0..40 {
                let mut locked = vec![false; n];
                if round % 3 == 1 {
                    locked[round % n] = true;
                }
                let start = draw.weights(n);
                // A centroid the unlocked weights can reach: of other
                // unlocked weights with the locked as they are.
                let mut other = draw.weights(n);
                if round % 4 == 0 {
                    // Some at 0, so the answer lies on a face.
                    other[(round + 1) % n] = 0.0;
                }
                for i in 0..n {
                    if locked[i] {
                        other[i] = start[i];
                    }
                }
                settle(&mut other, &locked);
                let goal = centroid(&other);
                let mut w = start.clone();
                solve_centroid(&mut w, &locked, goal);
                assert_weights(&w);
                assert!(near(centroid(&w), goal, 1e-12), "n = {n}, round {round}: {:?} for {goal:?}", centroid(&w));
                for i in 0..n {
                    if locked[i] {
                        assert_eq!(w[i], start[i]);
                    }
                }
                // Nearest: no feasible move along the null space of the
                // centroid and the sum brings it closer to the start.
                let distance = |v: &[f64]| v.iter().zip(&start).map(|(a, b)| (a - b).powi(2)).sum::<f64>();
                let free: Vec<usize> = (0..n).filter(|&i| !locked[i]).collect();
                for _ in 0..30 {
                    let mut dir = vec![0.0; n];
                    // A random combination of four unlocked spokes whose
                    // centroid and sum are zero: solve for three of them.
                    let pick: Vec<usize> = (0..4).map(|k| free[(k * 3 + round) % free.len()]).collect();
                    if pick.iter().collect::<std::collections::BTreeSet<_>>().len() < 4 {
                        continue;
                    }
                    let a = draw.next() - 0.5;
                    let rows: Vec<[f64; 3]> = pick.iter().map(|&i| [spoke(i, n)[0], spoke(i, n)[1], 1.0]).collect();
                    // a * rows[3] + x0 rows[0] + x1 rows[1] + x2 rows[2] = 0.
                    let m = [[rows[0][0], rows[1][0], rows[2][0]], [rows[0][1], rows[1][1], rows[2][1]], [1.0, 1.0, 1.0]];
                    let rhs = [-a * rows[3][0], -a * rows[3][1], -a];
                    let det = |m: [[f64; 3]; 3]| {
                        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
                            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
                    };
                    let d = det(m);
                    for (k, &i) in pick.iter().take(3).enumerate() {
                        let mut mk = m;
                        for r in 0..3 {
                            mk[r][k] = rhs[r];
                        }
                        dir[i] = det(mk) / d;
                    }
                    dir[pick[3]] = a;
                    for t in [1e-3, 1e-5] {
                        let moved: Vec<f64> = w.iter().zip(&dir).map(|(x, d)| x + t * d).collect();
                        if moved.iter().all(|&x| x >= 0.0) {
                            assert!(distance(&moved) >= distance(&w) - 1e-12, "n = {n}, round {round}: a nearer answer");
                        }
                    }
                }
            }
        }
    }

    /// A centroid where the weights are already is no change; one outside
    /// the reach of the unlocked weights is met at the nearest point they
    /// reach; two unlocked weights meet a centroid on their line exactly.
    #[test]
    fn the_centroid_past_its_reach_and_on_a_line() {
        let mut w = vec![0.2, 0.3, 0.5];
        let still = w.clone();
        solve_centroid(&mut w, &[false; 3], centroid(&still));
        assert!(w.iter().zip(&still).all(|(a, b)| (a - b).abs() < 1e-12), "{w:?}");
        // Far up: all the weight on the top spoke.
        let mut w = vec![1.0 / 3.0; 3];
        solve_centroid(&mut w, &[false; 3], [0.0, -5.0]);
        assert_eq!(w, [1.0, 0.0, 0.0]);
        // Far to the right of a square: the edge between the right-hand
        // spokes, half each.
        let mut w = vec![0.25; 4];
        solve_centroid(&mut w, &[false; 4], [9.0, 0.0]);
        assert!((w[1] - 1.0).abs() < 1e-15, "{w:?}");
        let mut w = vec![0.25; 4];
        solve_centroid(&mut w, &[false; 4], [5.0, -5.0]);
        assert!((w[0] - 0.5).abs() < 1e-15 && (w[1] - 0.5).abs() < 1e-15, "{w:?}");
        assert_weights(&w);
        // Two spokes: the centroid is on their line.
        let mut w = vec![0.5, 0.5];
        solve_centroid(&mut w, &[false, false], [0.3, 0.5]);
        assert!((w[0] - 0.25).abs() < 1e-15 && (w[1] - 0.75).abs() < 1e-15, "{w:?}");
        // Locked: the rest moves within what the lock leaves.
        let mut w = vec![0.4, 0.2, 0.2, 0.2];
        let locked = [true, false, false, false];
        solve_centroid(&mut w, &locked, [0.0, 5.0]);
        assert_eq!(w[0], 0.4);
        assert!((w[2] - 0.6).abs() < 1e-15, "{w:?}");
        assert_weights(&w);
        // Fewer than two unlocked: nothing moves.
        let mut w = vec![0.4, 0.6];
        assert!(!solve_centroid(&mut w, &[true, false], [0.0, 1.0]));
    }
}
