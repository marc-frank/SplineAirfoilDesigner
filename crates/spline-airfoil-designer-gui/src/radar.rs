//! The radar chart of a mix's weights (docs/design-language.md, section 6,
//! "Radar chart"): one spoke an airfoil, spoke 0 at the top and the others
//! clockwise, each weight a point along its spoke. The weights are never
//! negative and sum to 1.
//!
//! The chart is warped radially, `r = w^p` with `p = ln 2 / ln n`, so the
//! equal share `1/n` stands at half the radius whatever `n` is (two spokes
//! are not warped). The weight polygon's edges are straight in the weights
//! and drawn warped, as the grid rings are; the centre handle is the
//! weights' centroid `(1/n) sum w_i d_i` (`d_i` the unit spokes), the
//! average of the polygon's corners, warped as a vertex is: it stands in
//! the middle for equal weights, and at half the radius for all the
//! weight on one spoke (`1/n` warps to one half). Inside the polygon a
//! mesh shows its shape: the polygon shrunk towards the centre handle to
//! a quarter, a half and three quarters, and the lines from the handle to
//! the corners, each cut to the polygon.
//!
//! The chart has no most spokes: where the labels at the spokes' ends
//! would meet, the lightest are left out (the one under the pointer, lit
//! from the list or with the keys is always shown).
//!
//! The weight math is pure functions here (set a weight, equal shares, the
//! weights for a centroid, adding and removing a spoke, the lock rule),
//! each keeping the weights at or above 0 with a sum of 1 to rounding.

use std::f64::consts::{LN_2, TAU};

use eframe::egui;
use spline_airfoil_designer::formatting::number;

use crate::theme::{nearest_on_segment, size, typeface, Line, Palette};
use crate::widgets::{self, Tip};

/// Weights (and sums of them) at or below this are none.
const TINY: f64 = 1e-12;

/// The warp's exponent for `n` spokes: `ln 2 / ln n`, so `(1/n)^p` is one
/// half; 1 for two spokes or fewer.
pub fn exponent(n: usize) -> f64 {
    if n <= 2 {
        1.0
    } else {
        LN_2 / (n as f64).ln()
    }
}

/// A weight's radius in the chart, 0 to 1: `w^p`.
pub fn warp(w: f64, p: f64) -> f64 {
    w.clamp(0.0, 1.0).powf(p)
}

/// The weight at radius `r` of the chart: the inverse of [`warp`].
pub fn unwarp(r: f64, p: f64) -> f64 {
    r.clamp(0.0, 1.0).powf(1.0 / p)
}

/// The unit direction of spoke `i` of `n` on the screen (x to the right,
/// y down): spoke 0 up, the others clockwise.
pub fn spoke(i: usize, n: usize) -> [f64; 2] {
    let angle = TAU * i as f64 / n.max(1) as f64;
    [angle.sin(), -angle.cos()]
}

/// A point of the weights' plane (a vertex `w d_i`, a centroid) at its
/// place in the chart's unit disc: its direction kept, its length warped.
pub fn warp_point(c: [f64; 2], p: f64) -> [f64; 2] {
    let r = c[0].hypot(c[1]);
    if r <= 0.0 {
        return [0.0, 0.0];
    }
    let k = warp(r, p) / r;
    [c[0] * k, c[1] * k]
}

/// The point of the weights' plane at a place `s` of the chart's unit
/// disc: the inverse of [`warp_point`] (a place outside the disc is taken
/// at its edge).
pub fn unwarp_point(s: [f64; 2], p: f64) -> [f64; 2] {
    let r = s[0].hypot(s[1]);
    if r <= 0.0 {
        return [0.0, 0.0];
    }
    let k = unwarp(r, p) / r;
    [s[0] * k, s[1] * k]
}

/// The weights' sum `sum w_i d_i` along their spokes.
fn spoke_sum(weights: &[f64]) -> [f64; 2] {
    let n = weights.len();
    weights.iter().enumerate().fold([0.0, 0.0], |c, (i, &w)| {
        let d = spoke(i, n);
        [c[0] + w * d[0], c[1] + w * d[1]]
    })
}

/// The weights' centroid `(1/n) sum w_i d_i`, the average of the
/// polygon's corners: the middle for equal weights, `1/n` along a spoke
/// for all the weight on it (half the radius, warped).
pub fn centroid(weights: &[f64]) -> [f64; 2] {
    let n = weights.len().max(1) as f64;
    let c = spoke_sum(weights);
    [c[0] / n, c[1] / n]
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

/// Whether any weight changed from `before`. Where none did but by
/// rounding, they are `before` again, to the last bit.
fn changed_from(weights: &mut [f64], before: &[f64]) -> bool {
    let changed = weights.iter().zip(before).any(|(a, b)| (a - b).abs() > TINY);
    if !changed {
        weights.copy_from_slice(before);
    }
    changed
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
    changed_from(weights, &before)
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
    changed_from(weights, &before)
}

/// Adds a spoke, unlocked: the new weight takes its share from the
/// unlocked weights only, `b/(m+1)` of what the locked leave (`b`) among
/// the `m` unlocked, which are scaled by `m/(m+1)` so their proportions
/// stay; the locked keep theirs, and where they hold everything the new
/// weight is 0. With none unlocked (a first spoke, or every one locked) the
/// new weight is `1/(n+1)` and all are scaled.
pub fn add(weights: &mut Vec<f64>, locked: &mut Vec<bool>) {
    let m = unlocked_count(locked);
    let budget = budget(weights, locked);
    if m == 0 {
        let n = weights.len() as f64;
        for w in weights.iter_mut() {
            *w *= n / (n + 1.0);
        }
        weights.push(1.0 / (n + 1.0));
    } else {
        let m = m as f64;
        for (w, _) in weights.iter_mut().zip(locked.iter()).filter(|(_, &l)| !l) {
            *w *= m / (m + 1.0);
        }
        weights.push(budget / (m + 1.0));
    }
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

/// How far the weights a centre handle's rest leads to may lie from the
/// weights as they are: far below the three decimals shown.
const SAME: f64 = 1e-6;

/// Moves the centre handle to `target`. From four spokes on many weights
/// have the same centroid, so the weights are always taken nearest one
/// `rest`, not nearest the last step's: the handle's place alone says
/// them, whatever way it came, and back in its old place it gives the old
/// weights back.
///
/// The rest is the caller's to keep between moves. It holds as long as it
/// leads to the weights as they are. Where it does not (a weight was set,
/// a spoke added), equal weights are the rest if they lead there, else the
/// weights as they are, so taking the handle never makes them jump.
/// Whether any weight changed.
pub fn move_centre(weights: &mut [f64], locked: &[bool], rest: &mut Vec<f64>, target: [f64; 2]) -> bool {
    let here = centroid(weights);
    let leads_here = |from: &[f64]| {
        let mut w = weights.to_vec();
        from.len() == w.len() && {
            solve_centroid(&mut w, locked, from, here);
            w.iter().zip(weights.iter()).all(|(a, b)| (a - b).abs() <= SAME)
        }
    };
    if !leads_here(rest) {
        let equal = vec![1.0 / weights.len().max(1) as f64; weights.len()];
        *rest = if leads_here(&equal) { equal } else { weights.to_vec() };
    }
    solve_centroid(weights, locked, rest, target)
}

/// The weights whose centroid is `target` nearest the weights `from` (the
/// Euclidean projection onto the weights of that centroid), the locked
/// ones kept as they are. A target the unlocked weights cannot reach is
/// taken at the nearest centroid they can. With fewer than two unlocked
/// weights nothing moves. Whether any weight changed.
fn solve_centroid(weights: &mut [f64], locked: &[bool], from: &[f64], target: [f64; 2]) -> bool {
    let n = weights.len();
    let free: Vec<usize> = (0..n).filter(|&i| !locked[i]).collect();
    let budget = budget(weights, locked);
    if free.len() < 2 || budget <= TINY || !(target[0].is_finite() && target[1].is_finite()) {
        return false;
    }
    let before = weights.to_vec();
    // In shares of the budget, and in sums along the spokes (n times the
    // centroid): what the unlocked weights must add to the locked.
    let held = spoke_sum(&(0..n).map(|i| if locked[i] { weights[i] } else { 0.0 }).collect::<Vec<_>>());
    let k = n as f64;
    let goal = [(k * target[0] - held[0]) / budget, (k * target[1] - held[1]) / budget];
    let tips: Vec<[f64; 2]> = free.iter().map(|&i| spoke(i, n)).collect();
    let start: Vec<f64> = free.iter().map(|&i| from[i] / budget).collect();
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
    changed_from(weights, &before)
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
/// ends when the centroid is met to rounding: the `m` shares lifted by
/// `mu` are rounded to about `(1 + |mu|) eps` each, and `D v` sums them.
fn project_with_centroid(tips: &[[f64; 2]], start: &[f64], goal: [f64; 2]) -> Vec<f64> {
    let m = tips.len();
    // The shares lifted by `mu`, before the projection.
    let lifted = |mu: [f64; 2]| -> Vec<f64> { (0..m).map(|i| start[i] + tips[i][0] * mu[0] + tips[i][1] * mu[1]).collect() };
    let shares_at = |mu: [f64; 2]| project_onto_simplex(&lifted(mu)).0;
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
        if size <= f64::EPSILON * m as f64 * (1.0 + mu[0].hypot(mu[1])) {
            break;
        }
        // D P D^T over the support S, P = I - 1 1^T / |S|. S holds the
        // shares above 0 and those within TINY of the threshold `tau` the
        // projection cuts at, which a step towards their spokes brings in.
        // At the start every weight at 0 stands at it; left out, two
        // weights above 0 would make the Hessian singular and Newton's
        // step some 1e11 long.
        let y = lifted(mu);
        let above: Vec<usize> = (0..m).filter(|&i| v[i] > 0.0).collect();
        let tau = (above.iter().map(|&i| y[i]).sum::<f64>() - 1.0) / above.len() as f64;
        let support: Vec<usize> = (0..m).filter(|&i| y[i] - tau >= -TINY).collect();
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
                // Near the answer, the centroid missed by less than 1e-7,
                // the dual's rise comes down to its rounding: there a step
                // that shrinks the centroid still missing is taken too.
                // Farther out only the dual decides: a step can shrink
                // what is missing and still lower the dual, and such steps
                // send the shares from one spoke to another.
                let left = missing(&w);
                if dual(next, &w) >= here + 1e-4 * t * slope || (size < 1e-7 && left[0].hypot(left[1]) < (1.0 - 1e-4 * t) * size) {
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

/// The grid rings, in weights.
pub const RINGS: [f64; 4] = [0.05, 0.25, 0.5, 1.0];
/// Those of two spokes, which are not warped: as far from one another.
pub const EVEN_RINGS: [f64; 4] = [0.25, 0.5, 0.75, 1.0];

/// Points along each edge of the polygon and of the rings, drawn warped.
const EDGE_SAMPLES: usize = 24;

/// What the chart says, in the window's language: the caller gives it, as
/// the chart looks up no texts of its own.
pub struct RadarTexts<'a> {
    /// Each spoke's handle, named for a screen reader ("Weight of NACA
    /// 2412"); a spoke without one is named by its airfoil.
    pub handle_names: &'a [String],
    /// The tooltip of a handle that moves.
    pub handle_tip: &'a str,
    /// The tooltip of a locked handle: why it does not move.
    pub locked_tip: &'a str,
    /// The centre handle's name for a screen reader, and its tooltip.
    pub centre_name: &'a str,
    pub centre_tip: &'a str,
}

/// The radar chart of a mix's weights: one spoke an airfoil, each weight
/// a handle along its spoke, the centroid a handle in the middle. Dragging a handle, or working it with the keys,
/// sets the weights in place; locked weights do not move.
pub struct RadarChart<'a> {
    pub id: egui::Id,
    /// The airfoils' names, one a spoke, shown at the spokes' ends.
    pub names: &'a [String],
    pub weights: &'a mut [f64],
    pub locked: &'a [bool],
    /// A spoke to show as under the pointer (its row in the list is).
    pub highlight: Option<usize>,
    pub texts: RadarTexts<'a>,
}

/// What the chart did this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadarResponse {
    /// The weights changed (a drag, a click on a spoke, a key).
    pub changed: bool,
    /// A handle was taken by the pointer this frame, is held, or was let go
    /// this frame: a drag's changes are one step to undo.
    pub drag_started: bool,
    pub dragging: bool,
    pub drag_stopped: bool,
    /// The spoke whose handle, track or label is under the pointer (or
    /// held), and whether the centre handle is.
    pub hovered: Option<usize>,
    pub centre_hovered: bool,
    /// Where the chart was laid out.
    pub rect: egui::Rect,
    /// What it drew there: the outer ring and the labels placed.
    pub drawn: egui::Rect,
}

/// A handle.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Target {
    Vertex(usize),
    Centre,
}

/// The id of a handle of the chart `chart`.
fn handle_id(chart: egui::Id, target: Target) -> egui::Id {
    match target {
        Target::Vertex(i) => chart.with(("handle", i)),
        Target::Centre => chart.with("centre"),
    }
}

/// What the pointer holds, kept from frame to frame.
#[derive(Debug, Clone, PartialEq)]
enum Grab {
    /// A handle, the pointer `offset` from its middle; of a weight's
    /// handle, the weights as they were when it began to move, which each
    /// place it is dragged to is set from.
    Held(Target, egui::Vec2, Option<Vec<f64>>),
    /// Pressed where handles lie on one another: the way the pointer
    /// first moves picks one of them.
    Pending { candidates: Vec<Target>, origin: egui::Pos2 },
    /// Pressed on spoke `i`'s track, off its handle, as the press took the
    /// keys from a field, or tapped there (the place of the tap, of which
    /// the next pass has no pointer): the handle goes to the pointer in the
    /// next pass, once the field has taken what was typed into it.
    Jump(usize, Option<egui::Pos2>),
}

impl Grab {
    /// What is left of it where only the handles `moves` takes can move:
    /// a handle held, or a track's, that does not move is let go; of
    /// handles pressed on one another, those that move stay.
    fn kept(self, moves: impl Fn(&Target) -> bool) -> Option<Grab> {
        match self {
            Grab::Held(target, ..) if !moves(&target) => None,
            Grab::Jump(i, _) if !moves(&Target::Vertex(i)) => None,
            Grab::Pending { candidates, origin } => {
                let candidates: Vec<Target> = candidates.into_iter().filter(|t| moves(t)).collect();
                (!candidates.is_empty()).then_some(Grab::Pending { candidates, origin })
            }
            grab => Some(grab),
        }
    }
}

/// A grab with the spokes it was taken on (their names), kept from frame
/// to frame: it holds only while the chart has these spokes.
#[derive(Debug, Clone, PartialEq)]
struct Hold {
    grab: Grab,
    spokes: Vec<String>,
}

/// The chart's disc on the screen for a frame.
struct Disc {
    center: egui::Pos2,
    radius: f32,
    n: usize,
    /// The warp's exponent ([`exponent`]).
    p: f64,
}

impl Disc {
    /// The grid rings, in weights.
    fn rings(&self) -> [f64; 4] {
        if self.n == 2 { EVEN_RINGS } else { RINGS }
    }

    /// The closed ring of weight `w` on every spoke, warped as the
    /// polygon's edges are; of two spokes, a circle.
    fn ring(&self, w: f64) -> Vec<egui::Pos2> {
        if self.n > 2 {
            return self.outline(&vec![w; self.n]);
        }
        let (r, m) = (warp(w, self.p), 4 * EDGE_SAMPLES);
        (0..=m).map(|k| spoke(k % m, m)).map(|d| self.at([d[0] * r, d[1] * r])).collect()
    }

    /// A place of the unit disc on the screen.
    fn at(&self, s: [f64; 2]) -> egui::Pos2 {
        self.center + egui::vec2(s[0] as f32, s[1] as f32) * self.radius
    }

    /// A point of the screen in the unit disc.
    fn unit(&self, pos: egui::Pos2) -> [f64; 2] {
        let v = (pos - self.center) / self.radius;
        [v.x as f64, v.y as f64]
    }

    /// Weight `w` on spoke `i`.
    fn vertex(&self, i: usize, w: f64) -> egui::Pos2 {
        let (d, r) = (spoke(i, self.n), warp(w, self.p));
        self.at([d[0] * r, d[1] * r])
    }

    /// The centre handle: the weights' centroid, warped.
    fn centre(&self, weights: &[f64]) -> egui::Pos2 {
        self.at(warp_point(centroid(weights), self.p))
    }

    /// The closed polygon through the weights on their spokes, each edge
    /// straight in the weights' plane and drawn warped. Three spokes or
    /// more: two make a line.
    fn outline(&self, weights: &[f64]) -> Vec<egui::Pos2> {
        let n = self.n;
        let corner = |i: usize| {
            let d = spoke(i % n, n);
            [d[0] * weights[i % n], d[1] * weights[i % n]]
        };
        let mut out = Vec::with_capacity(n * EDGE_SAMPLES + 1);
        for i in 0..n {
            let (a, b) = (corner(i), corner(i + 1));
            for k in 0..EDGE_SAMPLES {
                let t = k as f64 / EDGE_SAMPLES as f64;
                out.push(self.at(warp_point([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])], self.p)));
            }
        }
        out.push(out[0]);
        out
    }

    /// The weight spoke `i` would have at the screen point `pos`: its
    /// projection on the spoke, unwarped.
    fn weight_at(&self, i: usize, pos: egui::Pos2) -> f64 {
        let (d, s) = (spoke(i, self.n), self.unit(pos));
        unwarp((s[0] * d[0] + s[1] * d[1]).clamp(0.0, 1.0), self.p)
    }

    /// The distance from `pos` to spoke `i`, from the middle to its tip.
    fn off_spoke(&self, i: usize, pos: egui::Pos2) -> f32 {
        nearest_on_segment(pos, self.center, self.vertex(i, 1.0)).distance(pos)
    }
}

/// The labels' room above and below the disc: two lines.
const LABEL_HEIGHT: f32 = 2.0 * typeface::BASE_LINE;

/// The labels' room at the disc's sides: a weight's width twice over.
fn side_room(painter: &egui::Painter) -> f32 {
    2.0 * painter.layout_no_wrap(number(1.0, ".3f"), egui::FontId::proportional(typeface::BASE), egui::Color32::PLACEHOLDER).size().x
}

/// Where a spoke's label stands by its end, by the spoke's direction:
/// across (0 left of the spokes to the right, 1 right of those to the
/// left, 0.5 centred on those up and down) and up and down (1 above the
/// end, 0 under it, 0.5 beside it).
fn label_place(d: [f64; 2]) -> (f32, f32) {
    let (dx, dy) = (d[0] as f32, d[1] as f32);
    let across = if dx > 0.25 {
        0.0
    } else if dx < -0.25 {
        1.0
    } else {
        0.5
    };
    let up = if dy < -0.25 {
        1.0
    } else if dy > 0.25 {
        0.0
    } else {
        0.5
    };
    (across, up)
}

/// The least radius of the disc of three spokes or more, where the
/// height bounds it: two handles' squares.
pub const LEAST_RADIUS: f32 = 2.0 * size::RADAR_HIT;

/// The height of a chart of `n` spokes (three or more) as `(slope,
/// offset)` lines in the disc's radius `r`: its height at `r` is the
/// greatest `slope r + offset`. From the top of spoke 0's label (straight
/// up, nothing stands higher) down to the lowest of each spoke's label
/// and the outer ring (warped, so between two spokes it can reach below
/// their tips), whose handles stand out by half their size.
fn height_lines(n: usize) -> Vec<(f32, f32)> {
    let g = size::LABEL_GAP;
    let top = g + LABEL_HEIGHT;
    let mut lines: Vec<(f32, f32)> = (0..n)
        .map(|i| {
            let d = spoke(i, n);
            let dy = d[1] as f32;
            let (_, up) = label_place(d);
            (1.0 + dy, top + dy * g + (1.0 - up) * LABEL_HEIGHT)
        })
        .collect();
    let ring = Disc { center: egui::Pos2::ZERO, radius: 1.0, n, p: exponent(n) }.ring(1.0).iter().map(|q| q.y).fold(0.0, f32::max);
    lines.push((1.0 + ring, top + size::RADAR_HANDLE / 2.0));
    lines
}

/// The height a chart of `n` spokes (three or more) takes with a disc
/// of radius `r`.
fn height_at(n: usize, r: f32) -> f32 {
    height_lines(n).iter().map(|&(slope, offset)| slope * r + offset).fold(0.0, f32::max)
}

/// The largest radius a chart of `n` spokes (three or more) `height`
/// tall has room for.
fn radius_within(n: usize, height: f32) -> f32 {
    height_lines(n).iter().filter(|l| l.0 > 0.0).map(|&(slope, offset)| (height - offset) / slope).fold(f32::INFINITY, f32::min)
}

impl RadarChart<'_> {
    /// The height a chart of `n` spokes takes at `width`: where the width
    /// bounds its disc (three spokes or more), what that disc and its
    /// labels need, found from the spokes' directions (so an odd number,
    /// none of them straight down, leaves no empty room under it); else
    /// as tall as wide.
    pub fn height_for(ui: &egui::Ui, width: f32, n: usize) -> f32 {
        if n <= 2 {
            return width;
        }
        let radius = (width / 2.0 - side_room(ui.painter()) - size::LABEL_GAP).max(LEAST_RADIUS);
        height_at(n, radius).ceil().min(width)
    }

    /// The least height of a chart of `n` spokes: of its disc at
    /// [`LEAST_RADIUS`] and its labels.
    pub fn least_height(n: usize) -> f32 {
        if n <= 2 {
            return 2.0 * (LEAST_RADIUS + LABEL_HEIGHT + size::LABEL_GAP);
        }
        height_at(n, LEAST_RADIUS).ceil()
    }

    /// Whether `id` is a handle of the chart `chart` of `n` spokes.
    pub fn is_handle(chart: egui::Id, n: usize, id: egui::Id) -> bool {
        id == handle_id(chart, Target::Centre) || (0..n).any(|i| id == handle_id(chart, Target::Vertex(i)))
    }

    /// Lets go of what the chart `id` holds: the rest of the press moves no
    /// weight (a step of the mix taken while a handle was held).
    pub fn let_go(ctx: &egui::Context, id: egui::Id) {
        ctx.data_mut(|d| d.remove::<Hold>(id.with("grab")));
    }

    /// Lays the chart out in `size` and draws it in `p`: the disc as large
    /// as the labels at the spokes' ends leave it.
    pub fn show(self, ui: &mut egui::Ui, p: &Palette, size: egui::Vec2) -> RadarResponse {
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let mut out = RadarResponse {
            changed: false,
            drag_started: false,
            dragging: false,
            drag_stopped: false,
            hovered: None,
            centre_hovered: false,
            rect,
            drawn: egui::Rect::NOTHING,
        };
        let n = self.weights.len().min(self.names.len()).min(self.locked.len());
        if n == 0 {
            return out;
        }
        let (weights, locked) = (&mut self.weights[..n], &self.locked[..n]);
        let painter = ui.painter_at(rect);
        let warped = exponent(n);
        // Three spokes or more: as large as the width and the height let
        // it be, and what it takes of the height in the middle; spoke 0's
        // label the top of it.
        let disc = if n > 2 {
            let radius = radius_within(n, rect.height()).min(rect.width() / 2.0 - side_room(&painter) - size::LABEL_GAP).max(size::RADAR_HIT);
            let top = rect.top() + ((rect.height() - height_at(n, radius)) / 2.0).max(0.0);
            Disc { center: egui::pos2(rect.center().x, top + LABEL_HEIGHT + size::LABEL_GAP + radius), radius, n, p: warped }
        } else {
            let radius = rect.height() / 2.0 - LABEL_HEIGHT - size::LABEL_GAP;
            Disc { center: rect.center(), radius: radius.max(size::RADAR_HIT), n, p: warped }
        };
        let unlocked = locked.iter().filter(|&&l| !l).count();
        let moves = |i: usize| n >= 2 && !locked[i] && unlocked >= 2;
        let centre_moves = n >= 2 && unlocked >= 2;

        // The pointer: one surface takes the presses, and the handle under
        // it (the nearest; where several lie on one another, the way the
        // pointer first moves) is held.
        let chart = ui.interact(rect, self.id, egui::Sense::DRAG);
        let grab_id = self.id.with("grab");
        let handle_id = |target| handle_id(self.id, target);
        // The weights the centre handle leads back to (`move_centre`).
        let rest_id = self.id.with("rest");
        let mut rest: Vec<f64> = ui.data(|d| d.get_temp(rest_id)).unwrap_or_default();
        // A press holds a handle of the chart as it was pressed: where the
        // spokes changed since (the held one gone, another in its place,
        // one more or one fewer: the mix changed under the pointer), or the
        // handle no longer moves, it holds nothing.
        let spokes = &self.names[..n];
        let still = |t: &Target| match *t {
            Target::Vertex(i) => i < n && moves(i),
            Target::Centre => centre_moves,
        };
        let mut grab: Option<Grab> = ui.data(|d| d.get_temp::<Hold>(grab_id)).filter(|h| h.spokes == spokes).and_then(|h| h.grab.kept(still));
        let reach = size::RADAR_HIT / 2.0;
        // What is at a place, `among` some of the handles: those that move
        // for a press, all for what is under the pointer.
        type Among<'a> = &'a dyn Fn(&Target) -> bool;
        let handles_at = |weights: &[f64], pos: egui::Pos2, among: Among| {
            let mut hits: Vec<(Target, egui::Pos2, f32)> = Vec::new();
            if among(&Target::Centre) {
                let at = disc.centre(weights);
                hits.push((Target::Centre, at, (at - pos).length()));
            }
            for i in (0..n).filter(|&i| among(&Target::Vertex(i))) {
                let at = disc.vertex(i, weights[i]);
                hits.push((Target::Vertex(i), at, (at - pos).length()));
            }
            hits.retain(|h| h.2 <= reach);
            let nearest = hits.iter().map(|h| h.2).fold(f32::INFINITY, f32::min);
            // Handles within a point of the nearest are on one another.
            hits.retain(|h| h.2 <= nearest + 1.0);
            hits
        };
        // A press on a spoke's track, off its handle, takes the handle there.
        let track_at = |pos: egui::Pos2, among: Among| {
            if (pos - disc.center).length() <= reach {
                return None;
            }
            let near = (0..n).filter(|&i| among(&Target::Vertex(i))).map(|i| (i, disc.off_spoke(i, pos))).filter(|&(_, d)| d <= reach / 2.0);
            near.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
        };
        // A press and its release in one frame are no drag to the toolkit: a
        // tap, taken here as a drag that starts and stops at once, where it
        // was let go (the pointer may have moved on in a long frame).
        let released = |i: &egui::InputState| {
            i.events.iter().rev().find_map(|e| match *e {
                egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, .. } => Some(pos),
                _ => None,
            })
        };
        let mut tap = ui.input(|i| released(i).filter(|_| i.pointer.primary_pressed() && !i.pointer.primary_down()));
        tap = tap.filter(|_| chart.hovered() && !chart.dragged() && !chart.drag_stopped());
        let tapped = tap.is_some();
        let mut jumped = false;
        // A press on a track held back a pass (below) takes its handle now,
        // while the press lasts or as it ends.
        if let Some(Grab::Jump(i, at)) = grab {
            tap = tap.or(at);
            jumped = chart.dragged() || chart.drag_stopped() || at.is_some();
            grab = Some(Grab::Held(Target::Vertex(i), egui::Vec2::ZERO, None));
        }
        let pointer = chart.interact_pointer_pos().or(tap);
        let mut took = false;
        // Only the primary button takes a handle: another moves nothing.
        if chart.drag_started_by(egui::PointerButton::Primary) || tapped {
            if let Some(pos) = pointer {
                let hits = handles_at(weights, pos, &still);
                grab = match hits.as_slice() {
                    [] => track_at(pos, &still).map(|i| {
                        jumped = true;
                        Grab::Held(Target::Vertex(i), egui::Vec2::ZERO, None)
                    }),
                    [(target, at, _)] => Some(Grab::Held(*target, *at - pos, None)),
                    _ => Some(Grab::Pending { candidates: hits.iter().map(|h| h.0).collect(), origin: pos }),
                };
                out.drag_started = grab.is_some();
            }
            // A drag takes the keys from a control outside the chart, as a
            // click would. A field drawn after the chart takes a number
            // typed into it in this pass, and the chart moves no weight
            // before it has: a press on a track takes its handle there in
            // the next pass. So the drag goes on from the number typed, and
            // the field has nothing left to write over it.
            if out.drag_started {
                took = ui.memory_mut(|m| match m.focused().filter(|&id| !Self::is_handle(self.id, n, id)) {
                    Some(id) => {
                        m.surrender_focus(id);
                        true
                    }
                    None => false,
                });
            }
            // (By the pass of a tap, a click, the field may have given up the
            // keys already: a tap on a track always waits.)
            if let (true, Some(Grab::Held(Target::Vertex(i), ..))) = ((took || tapped) && jumped, &grab) {
                grab = Some(Grab::Jump(*i, tap));
                jumped = false;
                ui.ctx().request_repaint();
            }
        }
        if let (Some(Grab::Pending { candidates, origin }), Some(pos)) = (grab.clone(), pointer) {
            let moved = pos - origin;
            if moved.length() >= size::CONTROL_GAP {
                let way = moved.normalized();
                let along = |i: usize| {
                    let d = spoke(i, n);
                    way.x * d[0] as f32 + way.y * d[1] as f32
                };
                let spokes = candidates.iter().filter_map(|t| match *t {
                    Target::Vertex(i) => Some(i),
                    Target::Centre => None,
                });
                let best = spokes.max_by(|&a, &b| along(a).total_cmp(&along(b)));
                let centre = candidates.contains(&Target::Centre);
                let target = match best {
                    Some(i) if along(i) > std::f32::consts::FRAC_1_SQRT_2 || !centre => Target::Vertex(i),
                    _ => Target::Centre,
                };
                let at = match target {
                    Target::Vertex(i) => disc.vertex(i, weights[i]),
                    Target::Centre => disc.centre(weights),
                };
                grab = Some(Grab::Held(target, at - origin, None));
            }
        }
        if let (Some(Grab::Held(target, offset, from)), Some(pos)) = (grab.as_mut(), pointer) {
            // (Not in the pass the chart took the keys: the handle follows
            // the pointer from the next pass on.)
            if !took && (jumped || (chart.dragged() && chart.drag_delta() != egui::Vec2::ZERO)) {
                let to = pos + *offset;
                out.changed |= match *target {
                    // Set from the weights it began to move from (a number
                    // typed taken), the locked as they are: the others give
                    // way in the proportions they had then, also on the way
                    // back from the rim, where they held nothing.
                    Target::Vertex(i) => {
                        let from = from.get_or_insert_with(|| weights.to_vec());
                        let mut set: Vec<f64> = from.iter().zip(weights.iter()).zip(locked).map(|((&f, &w), &l)| if l { w } else { f }).collect();
                        set_weight(&mut set, locked, i, disc.weight_at(i, to));
                        let changed = set != *weights;
                        weights.copy_from_slice(&set);
                        changed
                    }
                    Target::Centre => move_centre(weights, locked, &mut rest, unwarp_point(disc.unit(to), warped)),
                };
            }
        }
        let taken = match &grab {
            Some(Grab::Held(target, ..)) => Some(*target),
            Some(Grab::Jump(i, _)) => Some(Target::Vertex(*i)),
            _ => None,
        };
        // Let go (or a drag the chart no longer sees): nothing is held, but
        // a tap held back a pass, which ends in the next.
        let waits = matches!(grab, Some(Grab::Jump(_, Some(_))));
        out.drag_stopped = (chart.drag_stopped() || tap.is_some()) && grab.is_some() && !waits;
        if !chart.dragged() && !waits {
            grab = None;
        }
        out.dragging = grab.is_some();
        ui.data_mut(|d| match grab.clone() {
            Some(grab) => {
                d.insert_temp(grab_id, Hold { grab, spokes: spokes.to_vec() });
            }
            None => d.remove::<Hold>(grab_id),
        });
        let held = taken.filter(|_| grab.is_some());
        // Under the pointer: the handle a press would take (the centre
        // where handles lie on one another), else a spoke's track; where a
        // press would take nothing, one that does not move.
        let hover_pos = chart.hover_pos().filter(|_| grab.is_none());
        let at_pointer = |among: Among| -> Option<(Target, bool)> {
            let pos = hover_pos?;
            let hits = handles_at(weights, pos, among);
            let handle = hits.iter().find(|h| h.0 == Target::Centre).or(hits.first()).map(|h| (h.0, true));
            handle.or_else(|| track_at(pos, among).map(|i| (Target::Vertex(i), false)))
        };
        let found = at_pointer(&still).or_else(|| at_pointer(&|_| n >= 2));
        let under = held.or(found.map(|(target, _)| target));
        // What a handle says: what it does, or why it does not move. Beside
        // the handle under the pointer, and to a screen reader always.
        let tip_of = |target: Target| match target {
            Target::Centre if centre_moves => self.texts.centre_tip,
            Target::Vertex(i) if moves(i) => self.texts.handle_tip,
            Target::Vertex(i) if locked[i] => self.texts.locked_tip,
            _ => "",
        };
        let over = found.filter(|(_, handle)| *handle).map(|(target, _)| target);
        let describe = |ui: &egui::Ui, handle: &egui::Response, target: Target| {
            ui.ctx().accesskit_node_builder(handle.id, |node| node.set_description(tip_of(target)));
            if over == Some(target) {
                handle.clone().tip(tip_of(target));
            }
        };

        // The keys: each handle that moves is a Tab stop, a slider for a
        // screen reader, in the spokes' order and then the centre.
        let arrows = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
        let pressed = |ui: &egui::Ui, key: egui::Key| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
        let mut focused = None;
        for i in 0..n {
            let at = disc.vertex(i, weights[i]);
            // One that does not move is a slider not available.
            let rect = egui::Rect::from_center_size(at, egui::Vec2::splat(size::RADAR_HIT));
            let handle = ui.add_enabled_ui(moves(i), |ui| ui.interact(rect, handle_id(Target::Vertex(i)), egui::Sense::FOCUSABLE)).inner;
            let name = self.texts.handle_names.get(i).unwrap_or(&self.names[i]).clone();
            let (value, enabled) = (weights[i], moves(i));
            handle.widget_info(move || egui::WidgetInfo::slider(enabled, value, &name));
            describe(ui, &handle, Target::Vertex(i));
            if !(enabled && handle.has_focus()) {
                continue;
            }
            focused = Some(Target::Vertex(i));
            ui.memory_mut(|m| m.set_focus_lock_filter(handle.id, arrows));
            let steps = [
                (egui::Key::ArrowUp, 0.01),
                (egui::Key::ArrowRight, 0.01),
                (egui::Key::ArrowDown, -0.01),
                (egui::Key::ArrowLeft, -0.01),
                (egui::Key::PageUp, 0.1),
                (egui::Key::PageDown, -0.1),
                (egui::Key::Home, -1.0),
                (egui::Key::End, 1.0),
            ];
            for (key, step) in steps {
                if pressed(ui, key) {
                    out.changed |= set_weight(weights, locked, i, weights[i] + step);
                }
            }
        }
        if n >= 2 {
            let at = disc.centre(weights);
            let rect = egui::Rect::from_center_size(at, egui::Vec2::splat(size::RADAR_HIT));
            let handle = ui.add_enabled_ui(centre_moves, |ui| ui.interact(rect, handle_id(Target::Centre), egui::Sense::FOCUSABLE)).inner;
            let s = warp_point(centroid(weights), warped);
            let (value, name) = (s[0].hypot(s[1]), self.texts.centre_name.to_string());
            handle.widget_info(move || egui::WidgetInfo::slider(centre_moves, value, &name));
            describe(ui, &handle, Target::Centre);
            if centre_moves && handle.has_focus() {
                focused = Some(Target::Centre);
                ui.memory_mut(|m| m.set_focus_lock_filter(handle.id, arrows));
                // The arrows move the handle a hundredth of the radius on
                // the screen, Page Up and Page Down a tenth up and down;
                // Home gives equal weights, the handle to the middle.
                let steps = [
                    (egui::Key::ArrowUp, [0.0, -0.01]),
                    (egui::Key::ArrowDown, [0.0, 0.01]),
                    (egui::Key::ArrowLeft, [-0.01, 0.0]),
                    (egui::Key::ArrowRight, [0.01, 0.0]),
                    (egui::Key::PageUp, [0.0, -0.1]),
                    (egui::Key::PageDown, [0.0, 0.1]),
                ];
                for (key, step) in steps {
                    if pressed(ui, key) {
                        let s = warp_point(centroid(weights), warped);
                        out.changed |= move_centre(weights, locked, &mut rest, unwarp_point([s[0] + step[0], s[1] + step[1]], warped));
                    }
                }
                if pressed(ui, egui::Key::Home) {
                    out.changed |= equalize(weights, locked);
                }
            }
        }
        // The handle the pointer holds has the keys, so that after the drag
        // the arrows move it on. (Here, and in the pass that lets it go too:
        // a handle drawn as a press or a click lies off it gives up the keys
        // it had, as one that came to a click on its track does.)
        if let Some(target) = taken {
            ui.memory_mut(|m| m.request_focus(handle_id(target)));
        }
        ui.data_mut(|d| d.insert_temp(rest_id, rest));

        // The labels at the spokes' ends: the name, cut to its room, over
        // the weight. One that would meet a label already placed is left
        // out: the spoke under the pointer, or lit from the list, is
        // placed first, then that of the handle with the keys, then the
        // heaviest first (equal ones in the spokes' order).
        let first = match under {
            Some(Target::Vertex(i)) => Some(i),
            _ => self.highlight.filter(|&i| i < n),
        };
        let mut labels: Vec<Option<Label>> = (0..n).map(|_| None).collect();
        let keyed = match focused {
            Some(Target::Vertex(i)) => Some(i),
            _ => None,
        };
        let mut order: Vec<usize> = (0..n).collect();
        let rank = |i| (Some(i) != first, Some(i) != keyed);
        order.sort_by(|&a, &b| rank(a).cmp(&rank(b)).then(weights[b].total_cmp(&weights[a])));
        for i in order {
            let label = Label::new(&painter, &disc, rect, p, &self.names[i], weights[i], i);
            let clear = label.rect.expand(size::CONTROL_GAP / 2.0);
            if labels.iter().flatten().all(|l| !l.rect.intersects(clear)) {
                labels[i] = Some(label);
            }
        }
        let label_under = hover_pos.and_then(|pos| labels.iter().position(|l| l.as_ref().is_some_and(|l| l.rect.contains(pos))));
        out.hovered = match under {
            Some(Target::Vertex(i)) => Some(i),
            _ => label_under,
        };
        out.centre_hovered = under == Some(Target::Centre);
        if under.is_some() || label_under.is_some() {
            let cursor = match (under.filter(still), grab.is_some()) {
                (Some(Target::Centre), _) => egui::CursorIcon::Move,
                (Some(_), true) => egui::CursorIcon::Grabbing,
                (Some(_), false) => egui::CursorIcon::Grab,
                (None, _) => egui::CursorIcon::Default,
            };
            ui.ctx().set_cursor_icon(cursor);
            // A track, or a label, says it at the pointer.
            let tip = match under {
                Some(target) => tip_of(target),
                // A name cut short is whole on hover.
                None => label_under.filter(|&i| labels[i].as_ref().is_some_and(|l| l.cut)).map_or("", |i| self.names[i].as_str()),
            };
            if !tip.is_empty() && over.is_none() && grab.is_none() {
                chart.on_hover_text_at_pointer(tip);
            }
        }
        // The spoke pointed at or lit from the list, and that of the handle
        // with the keys: the handles may lie on one another in the middle.
        let lit = [out.hovered.or(self.highlight).filter(|&i| i < n), keyed];

        // Back to front: the polygon's tone, its mesh, the rings and the
        // spokes, the polygon's outline, the rings' values, the handles,
        // the labels.
        let thin = |color| egui::Stroke::new(Line::Thin.width(), color);
        // With the keys, a handle's square shows the focus as a field does.
        let focus = |at: egui::Pos2| {
            let square = egui::Rect::from_center_size(at, egui::Vec2::splat(size::RADAR_HIT));
            painter.add(widgets::focus_border(p, square, widgets::control_radius(), p.frame));
        };
        if n > 2 {
            let outline = disc.outline(weights);
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(disc.center, p.sheet);
            for &q in &outline {
                mesh.colored_vertex(q, p.sheet);
            }
            for k in 1..outline.len() as u32 {
                mesh.add_triangle(0, k, k + 1);
            }
            painter.add(egui::Shape::mesh(mesh));
        }
        // The rings and the spokes are the chart's scale; the mesh stands
        // for no value, fainter and under them.
        // It is kept while the weights stay: every line of it is cut with
        // every edge of the polygon.
        let mesh_id = self.id.with("mesh");
        let kept: Option<std::sync::Arc<(Vec<f64>, Vec<Vec<[f64; 2]>>)>> = ui.data(|d| d.get_temp(mesh_id));
        let kept = kept.filter(|kept| kept.0 == *weights).unwrap_or_else(|| std::sync::Arc::new((weights.to_vec(), mesh(weights, warped))));
        ui.data_mut(|d| d.insert_temp(mesh_id, kept.clone()));
        for part in &kept.1 {
            Line::Thin.draw(&painter, &part.iter().map(|&s| disc.at(s)).collect::<Vec<_>>(), thin(p.grid));
        }
        if n >= 2 {
            for w in disc.rings() {
                Line::Thin.draw(&painter, &disc.ring(w), thin(p.rule));
            }
        }
        for i in 0..n {
            painter.line_segment([disc.center, disc.vertex(i, 1.0)], thin(p.rule));
        }
        for i in lit.into_iter().flatten() {
            painter.line_segment([disc.center, disc.vertex(i, 1.0)], thin(p.edge));
        }
        let ink = egui::Stroke::new(Line::Medium.width(), p.ink);
        if n > 2 {
            Line::Medium.draw(&painter, &disc.outline(weights), ink);
        } else {
            // One spoke: from the middle to its tip; two: a line through it.
            let other = if n == 1 { disc.center } else { disc.vertex(1, weights[1]) };
            painter.line_segment([disc.vertex(0, weights[0]), other], ink);
        }
        if n >= 2 {
            let outline = if n > 2 { disc.outline(weights) } else { vec![disc.vertex(0, weights[0]), disc.vertex(1, weights[1])] };
            let mut handles: Vec<(egui::Pos2, f32)> = (0..n).map(|i| (disc.vertex(i, weights[i]), size::RADAR_HANDLE / 2.0)).collect();
            handles.push((disc.centre(weights), size::RADAR_CENTRE / 2.0));
            let corners: Vec<[f64; 2]> = outline.iter().map(|&q| disc.unit(q)).collect();
            for v in ring_values(&painter, &disc, p, &outline, &handles) {
                // Its ground is what it stands on, the polygon's tone
                // inside the polygon.
                let inside = contains(&corners, disc.unit(v.halo.center()));
                painter.rect_filled(v.halo, 0.0, if inside { p.sheet } else { p.frame });
                painter.galley(v.halo.center() - v.text.mesh_bounds.center().to_vec2(), v.text, p.pencil);
            }
        }
        for (i, &w) in weights.iter().enumerate() {
            let at = disc.vertex(i, w);
            let active = under == Some(Target::Vertex(i)) || lit.contains(&Some(i));
            if moves(i) {
                let fill = if active { p.ink_hover } else { p.ink };
                painter.circle(at, size::RADAR_HANDLE / 2.0, fill, thin(p.sheet));
            } else {
                painter.circle(at, size::RADAR_LOCKED / 2.0, p.pencil, thin(p.sheet));
            }
            if focused == Some(Target::Vertex(i)) {
                focus(at);
            }
        }
        if n >= 2 {
            let at = disc.centre(weights);
            let (fill, stroke) = match (centre_moves, under == Some(Target::Centre)) {
                (false, _) => (p.sheet, p.pencil),
                (true, true) => (p.raised, p.ink_hover),
                (true, false) => (p.sheet, p.ink),
            };
            painter.circle(at, size::RADAR_CENTRE / 2.0, fill, egui::Stroke::new(Line::Medium.width(), stroke));
            if focused == Some(Target::Centre) {
                focus(at);
            }
        }
        out.drawn = egui::Rect::from_points(&disc.ring(1.0));
        for label in labels.into_iter().flatten() {
            out.drawn = out.drawn.union(label.rect);
            label.paint(&painter, p);
        }
        if out.changed {
            ui.ctx().request_repaint();
        }
        out
    }
}

/// The shares of the polygon's mesh: the polygon shrunk towards the
/// centroid by each of these, drawn as rings inside it.
pub const MESH_RINGS: [f64; 3] = [0.25, 0.5, 0.75];

/// The mesh inside the weight polygon (three spokes or more), in the
/// chart's unit disc: the polygon shrunk towards the centroid to each of
/// [`MESH_RINGS`] and the lines from the centroid to the corners, each
/// straight in the weights' plane, cut to the polygon and drawn warped
/// (with the exponent `p`) as the polygon's edges are. A polyline a part.
pub fn mesh(weights: &[f64], p: f64) -> Vec<Vec<[f64; 2]>> {
    let _s = crate::perf::span("mesh");
    let n = weights.len();
    if n < 3 {
        return vec![];
    }
    let corners: Vec<[f64; 2]> = (0..n).map(|i| spoke(i, n)).zip(weights).map(|(d, &w)| [d[0] * w, d[1] * w]).collect();
    let g = centroid(weights);
    let towards = |c: [f64; 2], a: f64| [g[0] + a * (c[0] - g[0]), g[1] + a * (c[1] - g[1])];
    let mut segments = Vec::with_capacity(n * (MESH_RINGS.len() + 1));
    for &a in &MESH_RINGS {
        for i in 0..n {
            segments.push((towards(corners[i], a), towards(corners[(i + 1) % n], a)));
        }
    }
    for &c in &corners {
        segments.push((g, c));
    }
    let mut parts = Vec::new();
    for (a, b) in segments {
        for (t0, t1) in inside_parts(a, b, &corners) {
            let steps = ((EDGE_SAMPLES as f64 * (t1 - t0)).ceil() as usize).max(1);
            let at = |t: f64| warp_point([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])], p);
            parts.push((0..=steps).map(|k| at(t0 + (t1 - t0) * k as f64 / steps as f64)).collect());
        }
    }
    parts
}

/// The stretches of the segment from `a` to `b` inside the polygon
/// `corners` (closed; the even-odd rule), as intervals of its parameter
/// from 0 at `a` to 1 at `b`, joined where they meet.
fn inside_parts(a: [f64; 2], b: [f64; 2], corners: &[[f64; 2]]) -> Vec<(f64, f64)> {
    let cross = |u: [f64; 2], v: [f64; 2]| u[0] * v[1] - u[1] * v[0];
    let d = [b[0] - a[0], b[1] - a[1]];
    let m = corners.len();
    let mut cuts = vec![0.0, 1.0];
    for k in 0..m {
        let (p, q) = (corners[k], corners[(k + 1) % m]);
        let e = [q[0] - p[0], q[1] - p[1]];
        let den = cross(d, e);
        if den.abs() <= TINY {
            continue;
        }
        let w = [p[0] - a[0], p[1] - a[1]];
        let (t, s) = (cross(w, e) / den, cross(w, d) / den);
        if t > 0.0 && t < 1.0 && (-TINY..=1.0 + TINY).contains(&s) {
            cuts.push(t);
        }
    }
    cuts.sort_by(f64::total_cmp);
    let mut parts: Vec<(f64, f64)> = Vec::new();
    for pair in cuts.windows(2) {
        let (t0, t1) = (pair[0], pair[1]);
        if t1 - t0 <= TINY {
            continue;
        }
        let mid = 0.5 * (t0 + t1);
        if !contains(corners, [a[0] + mid * d[0], a[1] + mid * d[1]]) {
            continue;
        }
        match parts.last_mut() {
            Some(last) if t0 - last.1 <= TINY => last.1 = t1,
            _ => parts.push((t0, t1)),
        }
    }
    parts
}

/// Whether `q` is inside the closed polygon `corners` (the even-odd rule).
fn contains(corners: &[[f64; 2]], q: [f64; 2]) -> bool {
    let m = corners.len();
    let mut inside = false;
    for k in 0..m {
        let (p, r) = (corners[k], corners[(k + 1) % m]);
        if (p[1] > q[1]) != (r[1] > q[1]) {
            let x = p[0] + (q[1] - p[1]) * (r[0] - p[0]) / (r[1] - p[1]);
            if q[0] < x {
                inside = !inside;
            }
        }
    }
    inside
}

/// A spoke's label: its name (cut to the room it has, with an ellipsis)
/// over its weight, on the far side of the spoke's end.
struct Label {
    name: std::sync::Arc<egui::Galley>,
    weight: std::sync::Arc<egui::Galley>,
    rect: egui::Rect,
    /// Where the lines stand in the rect: 0 left, 0.5 centred, 1 right.
    align: f32,
    /// The name is cut short.
    cut: bool,
}

impl Label {
    fn new(painter: &egui::Painter, disc: &Disc, room: egui::Rect, p: &Palette, name: &str, weight: f64, i: usize) -> Label {
        let n = disc.n;
        let d = spoke(i, n);
        let (dx, dy) = (d[0] as f32, d[1] as f32);
        let anchor = disc.center + egui::vec2(dx, dy) * (disc.radius + size::LABEL_GAP);
        // Left of the spokes to the right, right of those to the left,
        // centred on those up and down; above, beside or under the end.
        let (align, vertical) = label_place(d);
        // The room: to the chart's edge at the sides; centred, the width
        // between the next spokes' ends.
        let width = if align == 0.0 {
            room.right() - anchor.x
        } else if align == 1.0 {
            anchor.x - room.left()
        } else if n > 2 {
            // Where many spokes leave less than a name can be read in, a
            // name's least room: the labels it meets are left out.
            (2.0 * (disc.radius + size::LABEL_GAP) * (std::f32::consts::TAU / n as f32).sin().abs() - size::LABEL_GAP).max(size::RADAR_LABEL_MIN).min(room.width())
        } else {
            room.width()
        };
        let font = egui::FontId::proportional(typeface::BASE);
        let mut job = egui::text::LayoutJob::simple_singleline(name.to_string(), font.clone(), p.ink);
        job.wrap.max_width = width.max(0.0);
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        job.wrap.overflow_character = Some('…');
        let name = painter.layout_job(job);
        let weight = painter.layout_no_wrap(number(weight, ".3f"), font, p.pencil);
        let cut = name.elided;
        let size = egui::vec2(name.size().x.max(weight.size().x), 2.0 * typeface::BASE_LINE);
        let mut min = anchor - egui::vec2(align * size.x, vertical * size.y);
        min.x = min.x.clamp(room.left(), (room.right() - size.x).max(room.left()));
        Label { name, weight, rect: egui::Rect::from_min_size(min, size), align, cut }
    }

    fn paint(self, painter: &egui::Painter, p: &Palette) {
        let r = self.rect;
        let x = |w: f32| r.left() + self.align * (r.width() - w);
        let (name, weight) = (egui::pos2(x(self.name.size().x), r.top()), egui::pos2(x(self.weight.size().x), r.top() + typeface::BASE_LINE));
        painter.galley(name, self.name, p.ink);
        painter.galley(weight, self.weight, p.pencil);
    }
}

/// A ring's value: its text and where that stands.
struct RingValue {
    text: std::sync::Arc<egui::Galley>,
    /// Its ground: its digits and a point round them.
    halo: egui::Rect,
}

/// The rings' values, in Micro pencil: each centred on its own ring, all in
/// one direction from the middle: along the top spoke, or, where that has
/// room for none, along the next direction that has room for one, the other
/// spokes clockwise first, then halfway between two. The outer ring (1) is
/// the spokes' tips and has none. A value has room where its ground meets
/// no other ring, no value of a ring outside it and not the middle (where
/// the centre handle stands for equal weights), and it comes no nearer the
/// weight polygon's `outline` or one of the `handles` (centre, radius) than
/// the spokes' labels come to one another. In a small disc no direction may
/// have room: then the outermost of them stands alone, off the handles and
/// where its ground covers the fewest lines.
fn ring_values(painter: &egui::Painter, disc: &Disc, p: &Palette, outline: &[egui::Pos2], handles: &[(egui::Pos2, f32)]) -> Vec<RingValue> {
    let font = egui::FontId::proportional(typeface::MICRO);
    let middle = egui::Rect::from_center_size(disc.center, egui::Vec2::splat(size::RADAR_HIT));
    let apart = size::CONTROL_GAP / 2.0;
    let crossed = |line: &[egui::Pos2], rect: egui::Rect| line.windows(2).any(|ab| segment_meets(rect, ab[0], ab[1]));
    let rings = disc.rings().map(|w| disc.ring(w));
    let others = |k: usize, rect: egui::Rect| rings.iter().enumerate().filter(|&(j, ring)| j != k && crossed(ring, rect)).count();
    let off_handles = |rect: egui::Rect, by: f32| handles.iter().all(|&(at, r)| rect.distance_to_pos(at) > r + Line::Thin.width() + by);
    // The value of ring `k`, `half` half steps between spokes clockwise
    // from the top, with its digits' place.
    let value = |k: usize, half: usize| {
        let text = painter.layout_no_wrap(number(disc.rings()[k], "g"), font.clone(), p.pencil);
        let at = rings[k][half * (rings[k].len() - 1) / (2 * disc.n)];
        let digits = egui::Rect::from_center_size(at, text.mesh_bounds.size());
        (RingValue { text, halo: digits.expand(Line::Thin.width()) }, digits)
    };
    let outermost = rings.len() - 2;
    let along = |half: usize| {
        let mut values: Vec<RingValue> = Vec::new();
        for k in (0..=outermost).rev() {
            let (v, digits) = value(k, half);
            let room = !v.halo.intersects(middle)
                && values.iter().all(|o| !o.halo.intersects(v.halo))
                && off_handles(digits, apart)
                && others(k, v.halo) == 0
                && !crossed(outline, digits.expand(apart + Line::Medium.width() / 2.0));
            if room {
                values.push(v);
            }
        }
        values
    };
    let directions = || (0..disc.n).map(|i| 2 * i).chain((0..disc.n).map(|i| 2 * i + 1));
    directions().map(along).find(|values| !values.is_empty()).unwrap_or_else(|| {
        let alone = directions().map(|half| value(outermost, half)).filter(|(_, digits)| off_handles(*digits, 0.0));
        let covers = |v: &RingValue| others(outermost, v.halo) + usize::from(crossed(outline, v.halo));
        alone.map(|(v, _)| v).min_by_key(covers).into_iter().collect()
    })
}

/// Whether the segment from `a` to `b` meets `rect` (Liang and Barsky's
/// clipping: what is left of the segment inside each edge's side).
fn segment_meets(rect: egui::Rect, a: egui::Pos2, b: egui::Pos2) -> bool {
    let d = b - a;
    let (mut t0, mut t1) = (0.0_f32, 1.0_f32);
    for (q, r) in [(-d.x, a.x - rect.min.x), (d.x, rect.max.x - a.x), (-d.y, a.y - rect.min.y), (d.y, rect.max.y - a.y)] {
        if q == 0.0 {
            if r < 0.0 {
                return false;
            }
        } else {
            let t = r / q;
            if q < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
            if t0 > t1 {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;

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

        /// Weights with only `k` of the `n` above 0, on spokes drawn too.
        fn sparse(&mut self, n: usize, k: usize) -> Vec<f64> {
            let mut raw = vec![0.0; n];
            while raw.iter().filter(|&&w| w > 0.0).count() < k.min(n) {
                let i = ((self.next() * n as f64) as usize).min(n - 1);
                if raw[i] == 0.0 {
                    raw[i] = 0.05 + self.next();
                }
            }
            let sum: f64 = raw.iter().sum();
            raw.iter().map(|w| w / sum).collect()
        }
    }

    /// The most spokes the tests try: the chart has no most.
    const SPOKES: usize = 16;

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
        for n in 1..=SPOKES {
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
        assert_eq!((exponent(1), exponent(2)), (1.0, 1.0), "two spokes are not warped");
        for n in 2..=SPOKES {
            let p = exponent(n);
            assert!((warp(1.0 / n as f64, p) - 0.5).abs() < 1e-14, "n = {n}");
            assert_eq!(warp(0.0, p), 0.0);
            assert_eq!(warp(1.0, p), 1.0);
            for w in [0.0, 0.01, 0.05, 0.3, 0.77, 1.0] {
                assert!((unwarp(warp(w, p), p) - w).abs() < 1e-14, "n = {n}, w = {w}");
            }
        }
        // A point keeps its direction; its length is warped.
        let (c, p) = ([0.1, -0.2], exponent(5));
        let s = warp_point(c, p);
        assert!((s[0] / s[1] - c[0] / c[1]).abs() < 1e-14);
        assert!((s[0].hypot(s[1]) - warp(c[0].hypot(c[1]), p)).abs() < 1e-15);
        assert!(near(unwarp_point(s, p), c, 1e-15));
        assert_eq!(warp_point([0.0, 0.0], p), [0.0, 0.0]);
    }

    /// The centroid: the middle for equal weights, `1/n` along a spoke for
    /// all the weight on it, which is half the radius warped.
    #[test]
    fn the_centroid_of_the_weights() {
        for n in 2..=SPOKES {
            assert!(near(centroid(&vec![1.0 / n as f64; n]), [0.0, 0.0], 1e-15), "n = {n}");
            let mut one = vec![0.0; n];
            one[n - 1] = 1.0;
            let d = spoke(n - 1, n);
            assert!(near(centroid(&one), [d[0] / n as f64, d[1] / n as f64], 1e-15));
            let s = warp_point(centroid(&one), exponent(n));
            assert!((s[0].hypot(s[1]) - 0.5).abs() < 1e-14, "n = {n}: half the radius");
        }
        assert!(near(centroid(&[0.75, 0.25]), [0.0, -0.25], 1e-15), "two spokes: along the line");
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

    /// A weight set to what it is, or stepped past an end it stands at,
    /// changes no weight, to the last bit; so too the centre moved to
    /// where it is (review finding 171).
    #[test]
    fn nothing_to_change_changes_nothing() {
        let mut draw = Draw(0x1234_5678_9ABC_DEF1);
        for case in 0..20_000 {
            let mut w = draw.weights(4);
            let mut locked = vec![false; 4];
            locked[3] = case % 2 == 0;
            let i = case % 3;
            set_weight(&mut w, &locked, i, if case % 5 == 0 { draw.next() } else { 0.0 });
            let before = w.clone();
            assert!(!set_weight(&mut w, &locked, i, before[i]), "{before:?} to {w:?}");
            assert_eq!(w, before);
            if before[i] == 0.0 {
                assert!(!set_weight(&mut w, &locked, i, -0.01), "{before:?} to {w:?}");
                assert_eq!(w, before);
            }
            let (mut rest, here) = (Vec::new(), centroid(&w));
            assert!(!move_centre(&mut w, &locked, &mut rest, here), "{before:?} to {w:?}");
            assert_eq!(w, before);
        }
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
        // Equal shares with one locked: the share of what the lock leaves
        // is 1/n to rounding only, and equal already all the same.
        for n in 3..=SPOKES {
            let mut w = vec![1.0 / n as f64; n];
            let mut locked = vec![false; n];
            locked[0] = true;
            let before = w.clone();
            assert!(!equalize(&mut w, &locked), "{n} weights");
            assert_eq!(w, before, "untouched");
        }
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
        // A lock holds: the new weight takes a third of the unlocked half.
        let mut w = vec![0.5, 0.2, 0.3];
        let mut locked = vec![true, false, false];
        add(&mut w, &mut locked);
        assert_eq!(locked, [true, false, false, false]);
        assert_eq!(w[0], 0.5, "the locked weight stays: {w:?}");
        assert!((w[3] - 0.5 / 3.0).abs() < 1e-15, "{w:?}");
        assert!((w[2] / w[1] - 1.5).abs() < 1e-12, "the unlocked proportions stay: {w:?}");
        assert_weights(&w);
        // The locked weights hold everything: they keep it, and nothing is
        // left for the new one (review finding 166).
        for held in [vec![1.0, 0.0, 0.0], vec![0.0, 0.0, 1.0]] {
            let mut locked: Vec<bool> = held.iter().map(|&w| w == 1.0).collect();
            let mut w = held.clone();
            add(&mut w, &mut locked);
            assert_eq!(w, [held.as_slice(), &[0.0]].concat());
        }
        // Removing: the fourth's weight goes to the unlocked others.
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
    /// that keeps the centroid and the simplex comes closer). So also from
    /// weights with only two or three above 0, and for the centroid of
    /// weights all on one spoke or two: a corner of the reach, a point of
    /// a side of it or of a chord across it.
    #[test]
    fn the_weights_meet_a_reachable_centroid() {
        let mut draw = Draw(0x2545_F491_4F6C_DD1D);
        for n in 3..=SPOKES {
            for round in 0..70 {
                let mut locked = vec![false; n];
                if round % 3 == 1 {
                    locked[round % n] = true;
                }
                // From round 40 on, all but two or three at 0.
                let start = if round < 40 { draw.weights(n) } else { draw.sparse(n, 2 + round % 2) };
                // A centroid the unlocked weights can reach: of other
                // unlocked weights with the locked as they are.
                let mut other = draw.weights(n);
                if round % 4 == 0 {
                    // Some at 0, so the answer lies on a face.
                    other[(round + 1) % n] = 0.0;
                }
                if round >= 40 && round % 5 == 0 {
                    other = draw.sparse(n, 1 + round % 2);
                }
                for i in 0..n {
                    if locked[i] {
                        other[i] = start[i];
                    }
                }
                settle(&mut other, &locked);
                let goal = centroid(&other);
                let mut w = start.clone();
                solve_centroid(&mut w, &locked, &start, goal);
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
        // Two of four weights at 0, the handle taken right of the middle:
        // the weight moves onto the right-hand spoke from both of the
        // others, and not all of it onto one spoke.
        let mut w = vec![0.6, 0.0, 0.4, 0.0];
        move_centre(&mut w, &[false; 4], &mut Vec::new(), [0.14, -0.02]);
        assert!(w.iter().zip([0.26, 0.56, 0.18, 0.0]).all(|(a, b)| (a - b).abs() < 1e-12), "{w:?}");
        // Two of nine weights above 0, the handle taken out to the left.
        let mut w = vec![0.53, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.47, 0.0];
        move_centre(&mut w, &[false; 9], &mut Vec::new(), [-0.108, -0.0144]);
        assert!(near(centroid(&w), [-0.108, -0.0144], 1e-12), "{w:?}");
    }

    /// Whether the unlocked weights reach the centroid `target`, the locked
    /// as they are: inside the polygon of their tips ([`reach`]), as
    /// [`solve_centroid`] places it, three unlocked or more.
    fn in_reach(weights: &[f64], locked: &[bool], target: [f64; 2]) -> bool {
        let n = weights.len();
        let free: Vec<usize> = (0..n).filter(|&i| !locked[i]).collect();
        let held = spoke_sum(&(0..n).map(|i| if locked[i] { weights[i] } else { 0.0 }).collect::<Vec<_>>());
        let b = budget(weights, locked);
        let goal = [(n as f64 * target[0] - held[0]) / b, (n as f64 * target[1] - held[1]) / b];
        let tips: Vec<[f64; 2]> = free.iter().map(|&i| spoke(i, n)).collect();
        free.len() > 2 && reach(&tips, goal) == Reach::Inside
    }

    /// A centroid where the weights are already is no change; one outside
    /// the reach of the unlocked weights is met at the nearest point they
    /// reach; two unlocked weights meet a centroid on their line exactly.
    #[test]
    fn the_centroid_past_its_reach_and_on_a_line() {
        let mut w = vec![0.2, 0.3, 0.5];
        let still = w.clone();
        move_centre(&mut w, &[false; 3], &mut Vec::new(), centroid(&still));
        assert!(w.iter().zip(&still).all(|(a, b)| (a - b).abs() < 1e-12), "{w:?}");
        // Far up: all the weight on the top spoke.
        let mut w = vec![1.0 / 3.0; 3];
        move_centre(&mut w, &[false; 3], &mut Vec::new(), [0.0, -5.0]);
        assert_eq!(w, [1.0, 0.0, 0.0]);
        // Far to the right of a square: the edge between the right-hand
        // spokes, half each.
        let mut w = vec![0.25; 4];
        move_centre(&mut w, &[false; 4], &mut Vec::new(), [9.0, 0.0]);
        assert!((w[1] - 1.0).abs() < 1e-15, "{w:?}");
        let mut w = vec![0.25; 4];
        move_centre(&mut w, &[false; 4], &mut Vec::new(), [5.0, -5.0]);
        assert!((w[0] - 0.5).abs() < 1e-14 && (w[1] - 0.5).abs() < 1e-14, "{w:?}");
        assert_weights(&w);
        // Two spokes: the centroid is on their line.
        let mut w = vec![0.5, 0.5];
        move_centre(&mut w, &[false, false], &mut Vec::new(), [0.3, 0.25]);
        assert!((w[0] - 0.25).abs() < 1e-15 && (w[1] - 0.75).abs() < 1e-15, "{w:?}");
        // Locked: the rest moves within what the lock leaves.
        let mut w = vec![0.4, 0.2, 0.2, 0.2];
        let locked = [true, false, false, false];
        move_centre(&mut w, &locked, &mut Vec::new(), [0.0, 5.0]);
        assert_eq!(w[0], 0.4);
        assert!((w[2] - 0.6).abs() < 1e-15, "{w:?}");
        assert_weights(&w);
        // Fewer than two unlocked: nothing moves.
        let mut w = vec![0.4, 0.6];
        assert!(!move_centre(&mut w, &[true, false], &mut Vec::new(), [0.0, 1.0]));
    }

    /// The centre handle's place alone says the weights, for any number of
    /// spokes: led round the disc and out past its edge and back, it gives
    /// the weights back that it left, equal ones or ones set by hand, also
    /// ones with only two or three above 0, with a lock and in as many
    /// drags as it takes; and it never jumps. Each place the weights reach
    /// on the way is their centroid.
    #[test]
    fn the_centre_brings_the_weights_back() {
        let mut draw = Draw(0x9E37_79B9_7F4A_7C15);
        for n in 3..=SPOKES {
            for round in 0..18 {
                let mut locked = vec![false; n];
                locked[round % n] = round % 3 == 1 && n > 3;
                let start = if round >= 12 {
                    draw.sparse(n, 2 + round % 2)
                } else if round % 2 == 0 {
                    vec![1.0 / n as f64; n]
                } else {
                    draw.weights(n)
                };
                let home = centroid(&start);
                let (mut w, mut rest) = (start.clone(), Vec::new());
                let near_start = |w: &[f64]| w.iter().zip(&start).all(|(a, b)| (a - b).abs() < 1e-6);
                move_centre(&mut w, &locked, &mut rest, home);
                assert!(near_start(&w), "n = {n}, round {round}: a jump, {start:?} to {w:?}");
                for _ in 0..12 {
                    let at = [(draw.next() - 0.5) * 3.0 / n as f64, (draw.next() - 0.5) * 3.0 / n as f64];
                    move_centre(&mut w, &locked, &mut rest, at);
                    assert_weights(&w);
                    if in_reach(&w, &locked, at) {
                        assert!(near(centroid(&w), at, 1e-12), "n = {n}, round {round}: {:?} for {at:?}, {w:?}", centroid(&w));
                    }
                }
                move_centre(&mut w, &locked, &mut rest, home);
                assert!(near_start(&w), "n = {n}, round {round}: {start:?} came back as {w:?}");
            }
        }
        // All the weight on one spoke, however it came there: back in the
        // middle the weights are equal, also with no rest kept.
        let mut w = vec![1.0, 0.0, 0.0, 0.0];
        move_centre(&mut w, &[false; 4], &mut Vec::new(), [0.0, 0.0]);
        assert!(w.iter().all(|x| (x - 0.25).abs() < 1e-9), "{w:?}");
        // A weight set by hand since is the new rest.
        let (mut w, mut rest) = (vec![0.25; 4], Vec::new());
        move_centre(&mut w, &[false; 4], &mut rest, [0.05, 0.02]);
        set_weight(&mut w, &[false; 4], 0, 0.6);
        let set = w.clone();
        move_centre(&mut w, &[false; 4], &mut rest, [-0.2, 0.1]);
        move_centre(&mut w, &[false; 4], &mut rest, centroid(&set));
        assert!(w.iter().zip(&set).all(|(a, b)| (a - b).abs() < 1e-6), "{set:?} came back as {w:?}");
    }

    /// The centre handle moved from equal weights shifts them by a cosine
    /// of the angle to where it went, every weight above 0 as long as the
    /// shift is less than the equal share: the polygon moves as a whole
    /// and never collapses onto a few spokes through the middle.
    #[test]
    fn the_centre_moves_the_polygon_as_a_whole() {
        for n in 3..=SPOKES {
            let share = 1.0 / n as f64;
            for k in 0..8 {
                let phi = 0.4 + k as f64 * 0.7;
                // A shift of 0.9 of the share: the centroid half of it.
                let c = 0.45 * share;
                let mut w = vec![share; n];
                assert!(move_centre(&mut w, &vec![false; n], &mut Vec::new(), [c * phi.sin(), -c * phi.cos()]));
                for (i, &wi) in w.iter().enumerate() {
                    let theta = std::f64::consts::TAU * i as f64 / n as f64;
                    let expected = share + 2.0 * c * (theta - phi).cos();
                    assert!((wi - expected).abs() < 1e-12, "n = {n}, spoke {i}: {wi} for {expected}");
                    assert!(wi > 0.0);
                }
            }
        }
    }

    /// The mesh's stretches of a segment lie inside the polygon: a segment
    /// across a square is cut at its sides, one through a notch is cut in
    /// two, one outside has none.
    #[test]
    fn the_mesh_is_cut_to_the_polygon() {
        let square = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
        let parts = inside_parts([-2.0, 0.0], [2.0, 0.0], &square);
        assert_eq!(parts.len(), 1);
        assert!((parts[0].0 - 0.25).abs() < 1e-15 && (parts[0].1 - 0.75).abs() < 1e-15, "{parts:?}");
        assert!(inside_parts([-2.0, 3.0], [2.0, 3.0], &square).is_empty());
        // A notch down from the top edge to the middle.
        let notched = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [0.1, 1.0], [0.0, 0.0], [-0.1, 1.0], [-1.0, 1.0]];
        let parts = inside_parts([-1.0, 0.5], [1.0, 0.5], &notched);
        assert_eq!(parts.len(), 2, "{parts:?}");
        // Every point of the chart's mesh is in the polygon, for weights
        // with spokes at 0 (where the polygon passes through the middle).
        let mut draw = Draw(0x9E37_79B9_7F4A_7C15);
        for n in 3..=SPOKES {
            for round in 0..20 {
                let mut w = draw.weights(n);
                if round % 2 == 0 {
                    w[round % n] = 0.0;
                    w[(round + 2) % n] = 0.0;
                    settle(&mut w, &vec![false; n]);
                }
                let corners: Vec<[f64; 2]> = (0..n).map(|i| [spoke(i, n)[0] * w[i], spoke(i, n)[1] * w[i]]).collect();
                let p = exponent(n);
                for part in mesh(&w, p) {
                    for pair in part.windows(2) {
                        // Mid-sample, back in the weights' plane, nudged
                        // off a line along an edge.
                        let m = unwarp_point([0.5 * (pair[0][0] + pair[1][0]), 0.5 * (pair[0][1] + pair[1][1])], p);
                        let near_edge = (0..n).any(|k| {
                            let (a, b) = (corners[k], corners[(k + 1) % n]);
                            let e = [b[0] - a[0], b[1] - a[1]];
                            let l = e[0].hypot(e[1]);
                            l > 0.0 && ((m[0] - a[0]) * e[1] - (m[1] - a[1]) * e[0]).abs() / l < 1e-3
                        });
                        assert!(near_edge || contains(&corners, m), "n = {n}, round {round}: {m:?} outside");
                    }
                }
            }
        }
        // Equal weights: three rings and a line to each corner, whole.
        assert_eq!(mesh(&[0.2; 5], 1.0).len(), 4 * 5);
        assert!(mesh(&[0.5, 0.5], 1.0).is_empty());
    }

    /// The chart in a window of its own, as the Mixing view shows it.
    struct Mix {
        names: Vec<String>,
        handle_names: Vec<String>,
        weights: Vec<f64>,
        locked: Vec<bool>,
        dark: bool,
        focus_centre: bool,
        highlight: Option<usize>,
        /// Laid out as tall as [`RadarChart::height_for`] the width says.
        fitted: bool,
        /// Where the chart was laid out and what it drew, the last frame.
        laid: (egui::Rect, egui::Rect),
        /// What the frames so far said, each flag once seen.
        changed: bool,
        started: bool,
        dragging: bool,
        stopped: bool,
    }

    const NAMES: [&str; 12] = [
        "NACA 2412",
        "NACA 0012",
        "E387",
        "Clark Y",
        "S1223",
        "NACA 4415",
        "RG15",
        "A long name from the airfoil library",
        "SD7037",
        "MH32",
        "AG35",
        "FX 63-137",
    ];

    fn mix(weights: Vec<f64>, locked: Vec<bool>, dark: bool) -> Mix {
        let names: Vec<String> = NAMES[..weights.len()].iter().map(|s| s.to_string()).collect();
        let handle_names = names.iter().map(|n| format!("Weight of {n}")).collect();
        Mix { names, handle_names, weights, locked, dark, focus_centre: false, highlight: None, fitted: false, laid: (egui::Rect::NOTHING, egui::Rect::NOTHING), changed: false, started: false, dragging: false, stopped: false }
    }

    fn harness(state: Mix, size: [f32; 2]) -> Harness<'static, Mix> {
        let theme = if state.dark { egui::Theme::Dark } else { egui::Theme::Light };
        Harness::builder()
            .with_size(size)
            .with_theme(theme)
            .renderer(crate::ui_tests::renderer())
            .with_context_setup(|ctx| {
                crate::fonts::install(ctx);
                crate::theme::install(ctx, 0);
            })
            .build_ui_state(
                |ui, mix: &mut Mix| {
                    let p = Palette::new(mix.dark, 0);
                    ui.painter().rect_filled(ui.max_rect(), 0.0, p.frame);
                    let id = ui.make_persistent_id("radar");
                    if mix.focus_centre {
                        ui.memory_mut(|m| m.request_focus(id.with("centre")));
                    }
                    let texts = RadarTexts {
                        handle_names: &mix.handle_names,
                        handle_tip: "Drag along the spoke",
                        locked_tip: "Locked",
                        centre_name: "Centre of the mix",
                        centre_tip: "Drag to move the mix",
                    };
                    let mut size = ui.available_size();
                    if mix.fitted {
                        size.y = RadarChart::height_for(ui, size.x, mix.weights.len());
                    }
                    let chart = RadarChart { id, names: &mix.names, weights: &mut mix.weights, locked: &mix.locked, highlight: mix.highlight, texts };
                    let r = chart.show(ui, &p, size);
                    mix.laid = (r.rect, r.drawn);
                    mix.changed |= r.changed;
                    mix.started |= r.drag_started;
                    mix.dragging |= r.dragging;
                    mix.stopped |= r.drag_stopped;
                },
                state,
            )
    }

    /// Where a handle named `name` stands.
    fn handle(h: &Harness<'static, Mix>, name: &str) -> egui::Pos2 {
        h.get_by_label(name).rect().center()
    }

    /// Presses at `from`, moves by `by` in steps, and lets go.
    fn drag(h: &mut Harness<'static, Mix>, from: egui::Pos2, by: egui::Vec2) {
        h.hover_at(from);
        h.run_steps(2);
        h.drag_at(from);
        h.run_steps(2);
        for k in 1..=4 {
            h.hover_at(from + by * (k as f32 / 4.0));
            h.run_steps(1);
        }
        h.drop_at(from + by);
        h.run_steps(2);
    }

    /// The mesh is worked out again only for other weights: a frame in
    /// which none changed draws the one it has (review finding 437).
    #[test]
    fn the_mesh_is_kept_while_the_weights_stay() {
        let mut h = harness(mix(vec![0.4, 0.3, 0.2, 0.1], vec![false; 4], false), [480.0, 400.0]);
        h.run_steps(2);
        crate::perf::take();
        h.run_steps(5);
        assert_eq!(crate::perf::count("mesh"), 0, "with the weights as they were");
        h.state_mut().weights = vec![0.1, 0.2, 0.3, 0.4];
        h.run_steps(5);
        assert_eq!(crate::perf::count("mesh"), 1, "once for the new weights");
        h.state_mut().weights = vec![0.4, 0.4, 0.2];
        h.run_steps(5);
        assert_eq!(crate::perf::count("mesh"), 2, "and for one spoke fewer");
    }

    /// The spoke of the handle with the keys is drawn as a lit one, its
    /// label placed before the others', also where the handles lie on one
    /// another in the middle; beside it the spoke lit from the list stays
    /// lit, its label placed first. Review finding 408.
    #[test]
    fn the_spoke_of_the_handle_with_the_keys_is_lit() {
        let edge = Palette::new(false, 0).edge;
        // The spokes lit, by where their lines end, and the names drawn.
        let lit = |h: &Harness<'static, Mix>| -> Vec<egui::Pos2> {
            let spoke = |(s, _): &(&egui::Shape, egui::Rect)| match s {
                egui::Shape::LineSegment { points, stroke } if stroke.color == edge => Some(points[1]),
                _ => None,
            };
            crate::test_support::leaves(&h.output().shapes).iter().filter_map(spoke).collect()
        };
        let named = |h: &Harness<'static, Mix>, name: &str| crate::test_support::leaves(&h.output().shapes).iter().any(|(s, _)| matches!(s, egui::Shape::Text(t) if t.galley.text() == name));
        let mut h = harness(mix(vec![0.5, 0.5, 0.0, 0.0], vec![false; 4], false), [480.0, 400.0]);
        h.run_steps(2);
        assert!(lit(&h).is_empty());
        let mut ends = Vec::new();
        for i in 0..4 {
            h.get_by_label(&format!("Weight of {}", NAMES[i])).focus();
            h.run_steps(2);
            let [end] = lit(&h)[..] else { panic!("spoke {i}: {:?}", lit(&h)) };
            assert!(!ends.contains(&end), "spoke {i}: {end:?} after {ends:?}");
            ends.push(end);
        }
        h.state_mut().highlight = Some(1);
        h.run_steps(2);
        let both = lit(&h);
        assert!(both.len() == 2 && both.contains(&ends[1]) && both.contains(&ends[3]), "{both:?} of {ends:?}");
        // Too many spokes for every label: the lightest one's is there with
        // the keys.
        let n = NAMES.len();
        let mut weights = vec![1.0 / (n - 1) as f64; n];
        weights[1] = 0.0;
        let mut h = harness(mix(weights, vec![false; n], false), [300.0, 180.0]);
        h.run_steps(2);
        assert!(!named(&h, NAMES[1]), "left out");
        h.get_by_label(&format!("Weight of {}", NAMES[1])).focus();
        h.run_steps(2);
        assert!(named(&h, NAMES[1]), "with the keys");
    }

    fn forget(h: &mut Harness<'static, Mix>) {
        let m = h.state_mut();
        (m.changed, m.started, m.dragging, m.stopped) = (false, false, false, false);
    }

    /// Dragging a weight's handle out along its spoke raises it and the
    /// unlocked others give way; the centre handle moves the mix; a locked
    /// weight moves with neither, and its handle does not take the pointer.
    /// Every drag says when it starts, goes on and stops, and the weights
    /// keep their sum.
    #[test]
    fn handles_drag_the_weights() {
        let mut h = harness(mix(vec![0.4, 0.3, 0.2, 0.1], vec![false, false, true, false], false), [480.0, 400.0]);
        h.run_steps(2);
        let before = h.state().weights.clone();
        let top = handle(&h, "Weight of NACA 2412");
        drag(&mut h, top, egui::vec2(0.0, -30.0));
        let after = h.state().weights.clone();
        assert!(after[0] > before[0] + 0.05, "{before:?} to {after:?}");
        assert!(after[1] < before[1] && after[3] < before[3], "the others gave way: {after:?}");
        assert_eq!(after[2], 0.2, "locked");
        assert_weights(&after);
        let m = h.state();
        assert!(m.changed && m.started && m.dragging && m.stopped);

        forget(&mut h);
        let centre = handle(&h, "Centre of the mix");
        drag(&mut h, centre, egui::vec2(-40.0, 30.0));
        let moved = h.state().weights.clone();
        assert_ne!(moved, after);
        assert!(moved[3] > after[3], "toward the left-hand spoke: {moved:?}");
        assert_eq!(moved[2], 0.2, "locked");
        assert_weights(&moved);
        assert!(h.state().changed && h.state().stopped);

        forget(&mut h);
        let locked = handle(&h, "Weight of E387");
        drag(&mut h, locked, egui::vec2(0.0, 40.0));
        assert_eq!(h.state().weights, moved, "a locked handle does not move");
        assert!(!h.state().changed && !h.state().started);

        // A press on a spoke's track takes its handle there.
        forget(&mut h);
        let tip = handle(&h, "Weight of Clark Y");
        drag(&mut h, tip + egui::vec2(-12.0, 0.0), egui::vec2(-6.0, 0.0));
        assert!(h.state().weights[3] > moved[3], "{:?}", h.state().weights);
        assert_weights(&h.state().weights);
    }

    /// A press and a release that come in one frame on a spoke's track take
    /// its handle there in the next, as one drag that starts and stops; on a
    /// handle, on a locked spoke, off the spokes and with another button
    /// they move nothing (review finding 167).
    #[test]
    fn a_tap_within_a_frame_takes_the_handle() {
        let mut h = harness(mix(vec![0.4, 0.3, 0.2, 0.1], vec![false, false, true, false], false), [480.0, 400.0]);
        h.run_steps(2);
        // (The pointer moves on in the same frame.)
        let tap = |h: &mut Harness<'static, Mix>, pos: egui::Pos2, button| {
            forget(h);
            let press = |pressed| egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() };
            let on = egui::Event::PointerMoved(pos + egui::vec2(-15.0, 5.0));
            h.input_mut().events.extend([egui::Event::PointerMoved(pos), press(true), press(false), on]);
            h.step();
            let m = h.state();
            (m.changed, m.started, m.dragging, m.stopped)
        };
        let before = h.state().weights.clone();
        let (handle_at, centre) = (handle(&h, "Weight of Clark Y"), handle(&h, "Centre of the mix"));
        let track = handle_at + egui::vec2(-40.0, 0.0);
        use egui::PointerButton::{Primary, Secondary};
        assert_eq!(tap(&mut h, track, Secondary), (false, false, false, false));
        assert_eq!(tap(&mut h, track + egui::vec2(0.0, 60.0), Primary), (false, false, false, false), "off the spokes");
        let locked = handle(&h, "Weight of E387") + egui::vec2(0.0, 40.0);
        assert_eq!(tap(&mut h, locked, Primary), (false, false, false, false), "a locked spoke");
        assert_eq!(h.state().weights, before);
        assert!((handle_at - centre).length() > size::RADAR_HIT);
        assert_eq!(tap(&mut h, track, Primary), (false, true, true, false));
        forget(&mut h);
        h.step();
        let m = h.state();
        assert_eq!((m.changed, m.started, m.stopped), (true, false, true));
        let after = h.state().weights.clone();
        assert!(after[3] > before[3] && after[2] == before[2], "{before:?} to {after:?}");
        assert_weights(&after);
        h.run_steps(2);
        assert!((handle(&h, "Weight of Clark Y") - track).length() < 1.0, "the handle is where the tap was");
        assert!(h.get_by_label("Weight of Clark Y").is_focused(), "and has the keys");
        // On the handle: taken and let go where it is.
        assert_eq!(tap(&mut h, track, Primary), (false, true, false, true));
        assert_eq!(h.state().weights, after);
    }

    /// The centre handle of four airfoils, dragged up to one, to another
    /// and back to the middle in drags of their own, leaves equal weights
    /// as it found them.
    #[test]
    fn the_centre_dragged_back_leaves_equal_weights() {
        let mut h = harness(mix(vec![0.25; 4], vec![false; 4], false), [480.0, 400.0]);
        h.run_steps(2);
        let middle = handle(&h, "Centre of the mix");
        for by in [egui::vec2(0.0, -90.0), egui::vec2(90.0, 10.0), egui::vec2(-30.0, 60.0)] {
            let from = handle(&h, "Centre of the mix");
            drag(&mut h, from, middle + by - from);
            assert!(h.state().weights.iter().any(|w| (w - 0.25).abs() > 0.05), "{:?}", h.state().weights);
        }
        let from = handle(&h, "Centre of the mix");
        drag(&mut h, from, middle - from);
        assert!(h.state().weights.iter().all(|w| (w - 0.25).abs() < 2e-3), "{:?}", h.state().weights);
    }

    /// The centre handle taken where two of four weights are 0
    /// and dragged out a point at a time in 36 directions: wherever the
    /// weights reach (short of the rim by a fiftieth), the handle stays
    /// under the pointer, and no point of the drag throws the mix onto one
    /// airfoil.
    #[test]
    fn the_centre_follows_the_pointer_from_weights_at_0() {
        for start in [[0.6, 0.0, 0.4, 0.0], [0.7, 0.0, 0.3, 0.0]] {
            let mut h = harness(mix(start.to_vec(), vec![false; 4], false), [480.0, 400.0]);
            h.run_steps(2);
            // A weight of 0 stands in the middle of the disc, the
            // first weight `warp(w)` of its radius up the first spoke.
            let middle = handle(&h, "Weight of NACA 0012");
            let p = exponent(4);
            let radius = (handle(&h, "Weight of NACA 2412") - middle).length() / warp(start[0], p) as f32;
            for turn in 0..36 {
                h.state_mut().weights = start.to_vec();
                h.run_steps(2);
                let centre = handle(&h, "Centre of the mix");
                let angle = (turn as f32 * 10.0).to_radians();
                let way = egui::vec2(angle.sin(), -angle.cos());
                h.hover_at(centre);
                h.run_steps(1);
                h.drag_at(centre);
                h.run_steps(1);
                let mut last = start.to_vec();
                for k in 1..=50 {
                    let at = centre + way * k as f32;
                    h.hover_at(at);
                    h.run_steps(1);
                    let w = h.state().weights.clone();
                    let said = format!("from {start:?}, {} degrees, {k} points out: {last:?} to {w:?}", turn * 10);
                    let jump = w.iter().zip(&last).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
                    assert!(jump < 0.1, "{said}");
                    // The four weights reach the centroids of the
                    // square |x| + |y| <= 1/4.
                    let s = (at - middle) / radius;
                    let target = unwarp_point([s.x as f64, s.y as f64], p);
                    if target[0].abs() + target[1].abs() < 0.245 {
                        let off = (handle(&h, "Centre of the mix") - at).length();
                        assert!(off < 0.5, "{said}: the handle {off} from the pointer");
                    }
                    last = w;
                }
                h.drop_at(centre + way * 50.0);
                h.run_steps(2);
            }
        }
    }

    /// The texts drawn, as they stand there (one cut short ends in "…").
    fn drawn_texts(h: &Harness<'static, Mix>) -> Vec<String> {
        let text = |s: &egui::epaint::ClippedShape| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.rows.iter().flat_map(|r| r.glyphs.iter().map(|g| g.chr)).collect()),
            _ => None,
        };
        h.output().shapes.iter().filter_map(text).collect()
    }

    /// The rings' values name one ring each, for two, three and more
    /// spokes, in a disc of the least radius and in a large one, whatever
    /// the weights: each stands centred on its own ring, farther from every
    /// other ring than half its height and off the handles, and there is
    /// always one (review finding 289).
    #[test]
    fn every_ring_value_stands_on_its_own_ring() {
        let mut draw = Draw(0x2545_F491_4F6C_DD1D);
        for n in [2, 3, 4, 6, 12] {
            let mut cases = vec![vec![1.0 / n as f64; n]];
            for heavy in [0.95, 0.7, 0.6, 0.5, 0.25] {
                let mut w = vec![(1.0 - heavy) / (n - 1) as f64; n];
                w[0] = heavy;
                cases.push(w);
            }
            cases.extend((0..40).map(|k| if k % 2 == 0 { draw.weights(n) } else { draw.sparse(n, 1 + k % 3) }));
            // The window's margins take 16.
            for height in [RadarChart::least_height(n) + 16.0, 420.0] {
                let mut h = harness(mix(cases[0].clone(), vec![false; n], false), [480.0, height]);
                for w in &cases {
                    h.state_mut().weights = w.clone();
                    h.run_steps(2);
                    let p = exponent(n);
                    let handle = |i: usize| handle(&h, &format!("Weight of {}", NAMES[i]));
                    let way = |i: usize| egui::vec2(spoke(i, n)[0] as f32, spoke(i, n)[1] as f32);
                    // The disc, from two handles on their spokes.
                    let i = (0..n).max_by(|&a, &b| w[a].total_cmp(&w[b])).unwrap();
                    let j = (i + 1) % n;
                    let (ri, rj) = (warp(w[i], p) as f32, warp(w[j], p) as f32);
                    let radius = (handle(i) - handle(j)).length() / (way(i) * ri - way(j) * rj).length();
                    let disc = Disc { center: handle(i) - way(i) * ri * radius, radius, n, p };
                    let said = format!("{n} spokes, a disc of {radius}, {w:?}");
                    let mut values = 0;
                    for clipped in &h.output().shapes {
                        let egui::Shape::Text(t) = &clipped.shape else { continue };
                        let Some(&ring) = disc.rings()[..3].iter().find(|r| number(**r, "g") == t.galley.text()) else { continue };
                        let digits = t.galley.mesh_bounds.translate(t.pos.to_vec2());
                        let off = |w: f64| {
                            let line = disc.ring(w);
                            line.windows(2).map(|ab| nearest_on_segment(digits.center(), ab[0], ab[1]).distance(digits.center())).fold(f32::INFINITY, f32::min)
                        };
                        assert!(off(ring) < 1.0, "{said}: {ring} stands {} from its ring", off(ring));
                        for other in disc.rings().into_iter().filter(|o| *o != ring) {
                            assert!(off(other) > digits.height() / 2.0, "{said}: {ring} stands {} from the ring of {other}", off(other));
                        }
                        for k in 0..n {
                            let away = digits.distance_to_pos(disc.vertex(k, w[k]));
                            assert!(away > size::RADAR_HANDLE / 2.0, "{said}: {ring} stands on the handle of spoke {k}");
                        }
                        values += 1;
                    }
                    assert!(values > 0, "{said}: no ring has a value");
                }
            }
        }
    }

    /// The rings and the spokes, the chart's scale, stand out from the
    /// frame more than the mesh, which stands for no value, does from the
    /// polygon's tone, in light and dark (review finding 332).
    #[test]
    fn the_scale_is_stronger_than_the_mesh() {
        for dark in [false, true] {
            let p = Palette::new(dark, 0);
            let h = {
                let mut h = harness(mix(vec![0.2, 0.3, 0.5], vec![false; 3], dark), [480.0, 400.0]);
                h.run_steps(2);
                h
            };
            // How far the thin lines of a colour reach in all.
            let reach = |color: egui::Color32| {
                let mut lines = Vec::new();
                for clipped in &h.output().shapes {
                    match &clipped.shape {
                        egui::Shape::LineSegment { points, stroke } if stroke.color == color => lines.extend(points),
                        egui::Shape::Path(path) if path.stroke.color == egui::epaint::ColorMode::Solid(color) => lines.extend(&path.points),
                        _ => {}
                    }
                }
                egui::Rect::from_points(&lines).height()
            };
            assert!(reach(p.rule) > 200.0, "the rings and the spokes in the rule grey: {}", reach(p.rule));
            assert!(reach(p.grid) > 0.0 && reach(p.grid) < 0.8 * reach(p.rule), "only the mesh in the grid grey: {}", reach(p.grid));
            let step = |a: egui::Color32, b: egui::Color32| (i32::from(a.g()) - i32::from(b.g())).abs();
            assert!(step(p.rule, p.frame) > step(p.grid, p.sheet), "dark {dark}");
        }
    }

    /// With more spokes than labels have room, the heaviest airfoils are
    /// named, wherever their spokes are, and no name is cut to nothing
    /// but "…", also in a chart as narrow as the column.
    #[test]
    fn the_heaviest_of_many_are_named() {
        for n in [13, 40, 100] {
            for width in [310.0, 480.0] {
                for heavy in [0, 1, n / 4, n / 2, n - 1] {
                    let other = (heavy + n / 3) % n;
                    let mut weights = vec![0.3 / (n - 2) as f64; n];
                    (weights[heavy], weights[other]) = (0.4, 0.3);
                    let mut m = mix(vec![0.5, 0.5], vec![false; 2], false);
                    m.names = (0..n).map(|i| format!("{i:03} airfoil")).collect();
                    m.handle_names = m.names.iter().map(|n| format!("Weight of {n}")).collect();
                    (m.weights, m.locked) = (weights, vec![false; n]);
                    let mut h = harness(m, [width, 300.0]);
                    h.run_steps(2);
                    let texts = drawn_texts(&h);
                    let named = |i: usize| texts.iter().any(|t| t.starts_with(&format!("{i:03}")));
                    assert!(named(heavy) && named(other), "{n} spokes, {heavy} and {other} the heaviest: {texts:?}");
                    assert!(texts.iter().all(|t| !t.starts_with('…')), "{n} spokes: {texts:?}");
                }
            }
        }
    }

    /// Handles on one another (weights at 0 all stand in the middle) are
    /// told apart by the way the pointer first moves: out along a spoke
    /// takes that spoke's. A click on a spoke's track, off its handle,
    /// sets the weight there without a move.
    #[test]
    fn handles_on_one_another_follow_the_drag() {
        let mut h = harness(mix(vec![1.0, 0.0, 0.0], vec![false; 3], false), [480.0, 400.0]);
        h.run_steps(2);
        let middle = handle(&h, "Weight of NACA 0012");
        assert!((middle - handle(&h, "Weight of E387")).length() < 0.5, "both in the middle");
        let d = spoke(1, 3);
        drag(&mut h, middle, egui::vec2(d[0] as f32, d[1] as f32) * 40.0);
        let w = h.state().weights.clone();
        assert!(w[1] > 0.05 && w[2] == 0.0, "the second spoke's handle was taken: {w:?}");
        assert_weights(&w);
        // A click on the third spoke's track, a third of the way out.
        forget(&mut h);
        let tip = h.get_by_label("Weight of E387").rect().center();
        let out = tip + egui::vec2(spoke(2, 3)[0] as f32, spoke(2, 3)[1] as f32) * 60.0;
        h.hover_at(out);
        h.run_steps(2);
        h.drag_at(out);
        h.run_steps(2);
        h.drop_at(out);
        h.run_steps(2);
        let after = h.state().weights.clone();
        assert!(after[2] > 0.0, "{after:?}");
        let m = h.state();
        assert!(m.changed && m.started && m.stopped, "a click is a drag of no length");
        assert_weights(&after);
    }

    /// A press holds a handle of the chart as it was pressed: where the
    /// spokes change under it (the held one gone, another in its place,
    /// one more or one fewer) or the held handle no longer moves, the rest
    /// of the press holds nothing and moves no weight. So does a press on
    /// handles that lie on one another, made before the way the pointer
    /// moves told them apart (review finding 138).
    #[test]
    fn a_held_handle_whose_spoke_changes_is_let_go() {
        let press = |h: &mut Harness<'static, Mix>, at: egui::Pos2| {
            h.hover_at(at);
            h.run_steps(2);
            h.drag_at(at);
            h.run_steps(2);
            for k in 1..=2 {
                h.hover_at(at + egui::vec2(-3.0 * k as f32, -2.0 * k as f32));
                h.run_steps(1);
            }
        };
        let rest = |h: &mut Harness<'static, Mix>, at: egui::Pos2| {
            forget(h);
            let before = h.state().weights.clone();
            for k in 1..=4 {
                h.hover_at(at + egui::vec2(-20.0 * k as f32, -10.0 * k as f32));
                h.run_steps(1);
            }
            h.drop_at(at);
            h.run_steps(2);
            let m = h.state();
            assert!(!m.changed && !m.dragging && !m.stopped, "the rest of the press holds nothing");
            assert_eq!(m.weights, before);
        };
        // The last spoke's handle held, and its spoke gone.
        let mut h = harness(mix(vec![0.25; 4], vec![false; 4], false), [480.0, 400.0]);
        h.run_steps(2);
        let at = handle(&h, "Weight of Clark Y");
        press(&mut h, at);
        assert!(h.state().dragging);
        let m = h.state_mut();
        (m.names, m.handle_names, m.weights, m.locked) = (m.names[..3].to_vec(), m.handle_names[..3].to_vec(), vec![1.0 / 3.0; 3], vec![false; 3]);
        rest(&mut h, at);
        // Another airfoil in the held spoke's place.
        let mut h = harness(mix(vec![0.25; 4], vec![false; 4], false), [480.0, 400.0]);
        h.run_steps(2);
        let at = handle(&h, "Weight of Clark Y");
        press(&mut h, at);
        h.state_mut().names[3] = "S1223".into();
        rest(&mut h, at);
        // The held handle locked.
        let mut h = harness(mix(vec![0.25; 4], vec![false; 4], false), [480.0, 400.0]);
        h.run_steps(2);
        let at = handle(&h, "Weight of Clark Y");
        press(&mut h, at);
        h.state_mut().locked[3] = true;
        rest(&mut h, at);
        // Handles on one another in the middle, pressed before the way is
        // known, and the last spoke gone.
        let mut h = harness(mix(vec![1.0, 0.0, 0.0, 0.0], vec![false; 4], false), [480.0, 400.0]);
        h.run_steps(2);
        let middle = handle(&h, "Weight of NACA 0012");
        assert!((middle - handle(&h, "Weight of Clark Y")).length() < 0.5, "on one another");
        h.hover_at(middle);
        h.run_steps(2);
        h.drag_at(middle);
        h.run_steps(2);
        let m = h.state_mut();
        (m.names, m.handle_names, m.weights, m.locked) = (m.names[..3].to_vec(), m.handle_names[..3].to_vec(), vec![1.0, 0.0, 0.0], vec![false; 3]);
        let d = spoke(3, 4);
        rest(&mut h, middle + egui::vec2(d[0] as f32, d[1] as f32) * 4.0);
    }

    /// The handles are Tab stops in the spokes' order, the centre last,
    /// and the keys step them: arrows 0.01, Page Up and Down 0.1, Home and
    /// End to the ends; a locked handle is passed over.
    #[test]
    fn handles_take_the_keys() {
        let mut h = harness(mix(vec![0.4, 0.3, 0.2, 0.1], vec![false, false, true, false], false), [480.0, 400.0]);
        h.run_steps(2);
        let press = |h: &mut Harness<'static, Mix>, key| {
            h.key_press(key);
            h.run_steps(2);
        };
        press(&mut h, egui::Key::Tab);
        press(&mut h, egui::Key::ArrowUp);
        assert!((h.state().weights[0] - 0.41).abs() < 1e-12, "{:?}", h.state().weights);
        press(&mut h, egui::Key::PageDown);
        assert!((h.state().weights[0] - 0.31).abs() < 1e-12);
        press(&mut h, egui::Key::End);
        assert!((h.state().weights[0] - 0.8).abs() < 1e-12, "all that the lock leaves");
        press(&mut h, egui::Key::Home);
        assert_eq!(h.state().weights[0], 0.0);
        assert_weights(&h.state().weights);
        // The second, then the fourth: the locked third is no stop.
        press(&mut h, egui::Key::Tab);
        press(&mut h, egui::Key::Tab);
        press(&mut h, egui::Key::ArrowDown);
        let w = h.state().weights.clone();
        assert_eq!(w[2], 0.2);
        press(&mut h, egui::Key::Tab);
        press(&mut h, egui::Key::Home);
        let w = h.state().weights.clone();
        assert!((w[0] - w[1]).abs() < 1e-12 && (w[1] - w[3]).abs() < 1e-12 && w[2] == 0.2, "the centre's Home: equal weights {w:?}");
    }

    /// A chart as tall as [`RadarChart::height_for`] says is filled from
    /// its top to its bottom.
    #[test]
    fn a_chart_as_tall_as_its_width_says_is_filled() {
        // Three spokes or more, as wide as the mix column: the top label
        // at the top, the lowest label or ring at the bottom, whether a
        // spoke points straight down (an even number) or none does.
        for n in 3..=8 {
            let weights = vec![1.0 / n as f64; n];
            let mut state = mix(weights, vec![false; n], false);
            state.fitted = true;
            let mut h = harness(state, [300.0, 600.0]);
            h.run_steps(2);
            let (rect, drawn) = h.state().laid;
            assert!(rect.height() < 300.0, "n = {n}: bound by the width, {rect:?}");
            assert!((drawn.top() - rect.top()).abs() < 1.0, "n = {n}: the top label at the top: {drawn:?} in {rect:?}");
            assert!(drawn.bottom() <= rect.bottom() + 0.5 && rect.bottom() - drawn.bottom() < 1.5, "n = {n}: no room left under it: {drawn:?} in {rect:?}");
            assert!(drawn.left() >= rect.left() - 0.5 && drawn.right() <= rect.right() + 0.5, "n = {n}: {drawn:?} in {rect:?}");
        }
    }

    /// [`segment_meets`]: across, into, inside, beside and past a corner.
    #[test]
    fn a_segment_meets_a_rect() {
        let rect = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(10.0, 4.0));
        assert!(segment_meets(rect, egui::pos2(-5.0, 2.0), egui::pos2(15.0, 2.0)), "across it");
        assert!(segment_meets(rect, egui::pos2(5.0, -5.0), egui::pos2(5.0, 1.0)), "into it");
        assert!(segment_meets(rect, egui::pos2(2.0, 1.0), egui::pos2(3.0, 2.0)), "inside it");
        assert!(!segment_meets(rect, egui::pos2(-5.0, 6.0), egui::pos2(15.0, 5.0)), "under it");
        assert!(!segment_meets(rect, egui::pos2(9.0, -10.0), egui::pos2(20.0, 3.0)), "past its corner");
    }

    /// Screenshots of the chart in light and dark at 1, 2, 3, 5, 8 and 12
    /// spokes (one locked from 3), the keys on the centre at 5 and the
    /// pointer on a handle at 8, into `SPLINE_AIRFOIL_DESIGNER_SHOTS` where it names a folder.
    #[test]
    fn radar_shots() {
        let Some(dir) = std::env::var_os("SPLINE_AIRFOIL_DESIGNER_SHOTS").map(std::path::PathBuf::from) else { return };
        std::fs::create_dir_all(&dir).unwrap();
        let mut draw = Draw(0x1234_5678_9ABC_DEF1);
        for n in [1, 2, 3, 5, 8, 12] {
            let weights = draw.weights(n);
            let locked: Vec<bool> = (0..n).map(|i| n >= 3 && i == 2).collect();
            for dark in [false, true] {
                let mut h = harness(mix(weights.clone(), locked.clone(), dark), [440.0, 380.0]);
                h.state_mut().focus_centre = n == 5;
                h.run_steps(3);
                if n == 8 {
                    // The pointer on the second spoke's handle.
                    let at = handle(&h, "Weight of NACA 0012");
                    h.hover_at(at);
                    h.run_steps(3);
                }
                let image = h.render().expect("the chart renders");
                let mode = if dark { "dark" } else { "light" };
                image.save(dir.join(format!("radar_{n}_{mode}.png"))).unwrap();
            }
        }
    }

}
