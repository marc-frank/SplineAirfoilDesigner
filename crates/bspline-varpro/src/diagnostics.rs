//! Geometric quality measures: orthogonal deviation, curvature fairness and
//! junction continuity.

use crate::basis::{basis_derivatives, distinct, find_span, linspace, runs};
use crate::critical::{curvature_rate_order, extrema, Measure};
use crate::curve::{cross, curvature, curvature_and_slope};
use crate::constraints::end_derivative_coefficients;
use crate::curve::BSpline;
use crate::quadrature::{gauss_legendre, on_interval};
use crate::Vec2;
use std::collections::BinaryHeap;

/// Samples on every knot span of the domain (`per_span` each) and the end.
pub(crate) fn span_grid(curve: &BSpline, per_span: usize) -> Vec<f64> {
    grid_between(&breakpoints(curve), per_span)
}

/// The distinct knots of the domain of `curve`, its ends among them.
fn breakpoints(curve: &BSpline) -> Vec<f64> {
    distinct(&curve.knots[curve.degree..curve.knots.len() - curve.degree])
}

/// `per_span` samples from each of `breaks` to the next, and the last.
fn grid_between(breaks: &[f64], per_span: usize) -> Vec<f64> {
    let mut grid = Vec::with_capacity(per_span * breaks.len());
    for w in breaks.windows(2) {
        let piece = linspace(w[0], w[1], per_span + 1);
        grid.extend_from_slice(&piece[..per_span]);
    }
    grid.push(breaks[breaks.len() - 1]);
    grid
}

/// A curvature sample: the parameter, and whether the curve is taken from
/// the left there.
pub(crate) type Sample = (f64, bool);

/// The grid the curvature and its slope are sampled on: [`span_grid`], with
/// every interior breakpoint where one of them may jump sampled twice, its
/// left limit and then its right limit. A curve is C3 across a knot of
/// multiplicity m only when m <= degree - 3, so the slope may jump at a knot
/// of multiplicity degree - 2 or more (every knot of a cubic), and the
/// curvature from degree - 1 on (every knot of a quadratic). A jump is then
/// seen from both sides, as at a junction, whichever way the curve is
/// traversed; sampled once, from the right, an extremum at the knot was at
/// the knot going one way and a sample before it going the other, and the
/// larger slope of the two sides was seen one way only.
fn curvature_grid(curve: &BSpline, per_span: usize) -> Vec<Sample> {
    let p = curve.degree;
    let breaks: Vec<(f64, usize)> = runs(&curve.knots[p..curve.knots.len() - p]).collect();
    let mut grid = Vec::with_capacity((per_span + 1) * breaks.len());
    for (k, w) in breaks.windows(2).enumerate() {
        let ((start, multiplicity), (end, _)) = (w[0], w[1]);
        if k > 0 && multiplicity + 2 >= p {
            grid.push((start, true));
        }
        let piece = linspace(start, end, per_span + 1);
        grid.extend(piece[..per_span].iter().map(|&u| (u, false)));
    }
    grid.push((breaks[breaks.len() - 1].0, false));
    grid
}

/// The derivatives up to `order` at a sample, from its side.
fn derivatives_at(curve: &BSpline, (u, left): Sample, order: usize) -> Vec<Vec2> {
    match left {
        true => curve.left_derivatives(u, order),
        false => curve.derivatives(u, order),
    }
}

/// `κ` at a sample, from its side.
fn curvature_at(curve: &BSpline, sample: Sample) -> f64 {
    let d = derivatives_at(curve, sample, 2);
    curvature(d[1], d[2])
}

/// The largest length, on each knot span of `curve` that has a length (in
/// order, the spans of [`span_grid`]), of the control points of its
/// `order`-th derivative that act there: on the span the derivative is a
/// weighted mean of them (the B-spline basis is positive and sums to 1),
/// so it is nowhere longer. 0 where `order` exceeds the degree.
fn derivative_bounds(curve: &BSpline, order: usize) -> Vec<f64> {
    let (p, t) = (curve.degree, &curve.knots);
    let n = curve.control_points.len();
    let spans: Vec<usize> = (p..n).filter(|&k| t[k] < t[k + 1]).collect();
    if order > p {
        return vec![0.0; spans.len()];
    }
    let q = curve.derivative_points(order);
    // On span k the points k - p to k - order act.
    spans.iter().map(|&k| q[k - p..=k - order].iter().map(|v| v.norm()).fold(0.0, f64::max)).collect()
}

/// The point of the segment from `a` to `b` nearest `q`, as its share of
/// the way from `a` (0 where the segment has no length).
fn chord_share(a: Vec2, b: Vec2, q: Vec2) -> f64 {
    let chord = b - a;
    let length = chord.norm_squared();
    if length > 0.0 {
        ((q - a).dot(&chord) / length).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// An end of a piece of [`project`]'s search: its parameter, the curve's
/// point there and the first and second derivatives of the span the piece
/// lies in (from the left at the end of a span).
#[derive(Clone, Copy)]
struct Node {
    u: f64,
    at: Vec2,
    tangent: Vec2,
    second: Vec2,
}

impl Node {
    fn new(u: f64, d: &[Vec2]) -> Self {
        Node { u, at: d[0], tangent: d[1], second: d[2] }
    }
}

/// A piece of curve between two nodes inside the knot span `span` (in the
/// order of [`derivative_bounds`]), with a lower bound of its distance from
/// the point searched for. The queue of [`project`] takes the least first.
#[derive(Clone, Copy)]
struct Piece {
    bound: f64,
    span: usize,
    a: Node,
    b: Node,
}

impl PartialEq for Piece {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Piece {}

impl PartialOrd for Piece {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Piece {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        other.bound.total_cmp(&self.bound)
    }
}

/// A lower bound of the distance of `q` from the piece of curve from `a`
/// to `b`, `h` long in the parameter, by its chord: the curve stays within
/// `h²/8 · M₂` of the chord (`m` the bounds of the first four derivatives
/// on the span, [`derivative_bounds`]), so no point of the piece is nearer
/// than the chord less that.
fn chord_bound(q: Vec2, a: &Node, b: &Node, m: &[f64; 4]) -> f64 {
    let h = b.u - a.u;
    let share = chord_share(a.at, b.at, q);
    ((a.at + (b.at - a.at) * share - q).norm() - m[1] * h * h / 8.0).max(0.0)
}

/// A lower bound of the distance of `q` from the piece of curve from `a`
/// to `b`, `h` long in the parameter, by the cubic that has the squared
/// distance `f = |C - q|²` and its slope at both ends: `f` stays within
/// `h⁴/384 · max |f''''|` of it, with `f'''' = 2 (3 |C''|² + 4 C'·C''' +
/// (C - q)·C'''')`, the derivatives bounded by `m` and `|C - q|` at most
/// the larger end's distance plus `h²/8 · M₂`. Its error falls with `h⁴`,
/// the chord's with `h²`: it tells apart the pieces of a point about as
/// far from much of the curve as from its nearest point (near a centre of
/// its curvature), which the chord's bound alone tells apart only once
/// they are far shorter.
fn cubic_bound(q: Vec2, a: &Node, b: &Node, m: &[f64; 4]) -> f64 {
    let h = b.u - a.u;
    let (da, db) = (a.at - q, b.at - q);
    let reach = da.norm().max(db.norm()) + m[1] * h * h / 8.0;
    let fourth = 2.0 * (3.0 * m[1] * m[1] + 4.0 * m[0] * m[2] + reach * m[3]);
    let least = least_of_cubic(da.norm_squared(), 2.0 * h * da.dot(&a.tangent), db.norm_squared(), 2.0 * h * db.dot(&b.tangent));
    (least - fourth * h.powi(4) / 384.0).max(0.0).sqrt()
}

/// The least value on `[0, 1]` of the cubic with the values `f0`, `f1` and
/// the slopes `g0`, `g1` at 0 and 1: at an end, or where its slope
/// `g0 + 2 c2 t + 3 c3 t²` is 0 between them.
fn least_of_cubic(f0: f64, g0: f64, f1: f64, g1: f64) -> f64 {
    let c2 = 3.0 * (f1 - f0) - 2.0 * g0 - g1;
    let c3 = 2.0 * (f0 - f1) + g0 + g1;
    let mut least = f0.min(f1);
    let mut at = |t: f64| {
        if t > 0.0 && t < 1.0 {
            least = least.min(f0 + t * (g0 + t * (c2 + t * c3)));
        }
    };
    let (a, b, c) = (3.0 * c3, 2.0 * c2, g0);
    if a == 0.0 {
        if b != 0.0 {
            at(-c / b);
        }
    } else {
        let discriminant = b * b - 4.0 * a * c;
        if discriminant >= 0.0 {
            // The two roots without cancellation, s / a and c / s.
            let s = -0.5 * (b + discriminant.sqrt().copysign(b));
            at(s / a);
            if s != 0.0 {
                at(c / s);
            }
        }
    }
    least
}

/// Whether the squared distance `f` of `q` is convex on the piece from `a`
/// to `b`, so that it has one minimum there at most and its slope says on
/// which side. `f''/2 = |C'|² + (C - q)·C''` is positive on the whole
/// piece where the least speed `|C'|`, the chord's length over `h` less
/// `h/2 · M₂`, squared exceeds `M₂` times the largest `|C - q|`, the larger
/// end's distance plus `h²/8 · M₂`; or where it is positive at both ends
/// and their mean exceeds `h/2` times the bound `3 M₁ M₂ + M₃ |C - q|` of
/// its slope, as near every minimum that is not flat once the piece is
/// short enough.
fn convex(q: Vec2, a: &Node, b: &Node, m: &[f64; 4]) -> bool {
    let h = b.u - a.u;
    let speed = (b.at - a.at).norm() / h - m[1] * h / 2.0;
    let reach = (a.at - q).norm().max((b.at - q).norm()) + m[1] * h * h / 8.0;
    let half_second = |n: &Node| n.tangent.norm_squared() + (n.at - q).dot(&n.second);
    let (at_a, at_b) = (half_second(a), half_second(b));
    (speed > 0.0 && speed * speed > reach * m[1]) || (at_a > 0.0 && at_b > 0.0 && at_a + at_b > (3.0 * m[0] * m[1] + m[2] * reach) * h)
}

/// Closest curve parameter and orthogonal distance of every point: the
/// nearest point of the whole curve, its ends included, to within the
/// rounding of the coordinates.
///
/// The curve is sampled at 32 steps of every knot span. The samples, both
/// ends among them, are candidates, and so is the end of every span but
/// the last as the curve runs into it, at the largest parameter below its
/// knot: where the curve jumps at the knot (one of multiplicity p + 1)
/// that point is no sample. The pieces of curve between neighbouring
/// samples, the last of a span ending at its end so reached, are searched
/// in the order of a lower bound of their distance from the point, the
/// larger of [`chord_bound`] and [`cubic_bound`]. Where the squared
/// distance is convex on a piece ([`convex`]) it has one minimum there at
/// most, inside the piece only where it falls from the piece's start and
/// rises to its end (else the least is at an end, a candidate), and a
/// bracketed, safeguarded Newton iteration finds it ([`refine_foot`]);
/// any other piece, and one where the iteration runs out of steps, is
/// halved, its middle a candidate and its halves pieces of the search.
/// The search ends at the first piece whose bound is not below the
/// distance found less the rounding `(p + 2) ε (|q| + the longest control
/// point)`: none after it holds a point nearer than that. A curve sampled
/// anywhere as no number (a diverged fit) is at no distance that is a
/// number, and so is a point that is no number.
pub fn project(points: &[Vec2], curve: &BSpline) -> Vec<(f64, f64)> {
    project_between(points, curve, curve.domain())
}

/// [`project`] onto the stretch of the curve from the parameter `lo` to
/// `hi`, of which the knot spans are those of the curve cut at the two.
fn project_between(points: &[Vec2], curve: &BSpline, (lo, hi): (f64, f64)) -> Vec<(f64, f64)> {
    const PER_SPAN: usize = 32;
    let knots = breakpoints(curve);
    // The curve's span the stretch begins in.
    let first = knots.partition_point(|&t| t <= lo).saturating_sub(1);
    let mut breaks = vec![lo];
    breaks.extend(knots.into_iter().filter(|&t| lo < t && t < hi));
    breaks.extend((lo < hi).then_some(hi));
    let grid = grid_between(&breaks, PER_SPAN);
    let at: Vec<Vec<Vec2>> = grid.iter().map(|&u| curve.derivatives(u, 2)).collect();
    if at.iter().any(|d| d[0].x.is_nan() || d[0].y.is_nan()) {
        return vec![(grid[0], f64::NAN); points.len()];
    }
    let each: Vec<Vec<f64>> = (1..=4).map(|order| derivative_bounds(curve, order)).collect();
    let bounds: Vec<[f64; 4]> = (0..each[0].len()).map(|k| [each[0][k], each[1][k], each[2][k], each[3][k]]).collect();
    // The pieces between neighbouring samples, PER_SPAN to a span; the
    // last of a span ends with the derivatives from the left.
    let pieces: Vec<Piece> = (0..grid.len() - 1)
        .map(|j| {
            let end = grid[j + 1];
            let b = if (j + 1) % PER_SPAN == 0 { Node::new(end, &curve.left_derivatives(end, 2)) } else { Node::new(end, &at[j + 1]) };
            Piece { bound: 0.0, span: first + j / PER_SPAN, a: Node::new(grid[j], &at[j]), b }
        })
        .collect();
    // The end of every span but the last as the curve runs into it, where
    // the span's last piece ends. At the knot itself the curve is where the
    // next span starts, another point where it jumps there; at the largest
    // parameter below the knot it is that end to within the rounding of the
    // parameter.
    let ends: Vec<(f64, Vec2)> = (PER_SPAN..grid.len() - 1)
        .step_by(PER_SPAN)
        .map(|j| {
            let u = grid[j].next_down();
            (u, curve.point(u))
        })
        .collect();
    let longest = curve.control_points.iter().map(|p| p.norm()).fold(0.0, f64::max);
    let mut queue = BinaryHeap::new();
    points
        .iter()
        .map(|q| {
            // The nearest sample, the first of equal ones (a point that is
            // no number is at no distance that is one), or the end of a
            // span where it is nearer still.
            let mut best = (grid[0], (at[0][0] - q).norm_squared());
            let samples = grid.iter().zip(&at).map(|(&u, d)| (u, d[0]));
            for (u, point) in samples.skip(1).chain(ends.iter().copied()) {
                let d2 = (point - q).norm_squared();
                if d2 < best.1 {
                    best = (u, d2);
                }
            }
            // Whether a piece of a bound may hold a point nearer than the
            // nearest found, `(u, squared distance)`.
            let rounding = (curve.degree + 2) as f64 * f64::EPSILON * (q.norm() + longest);
            let open = |bound: f64, best: (f64, f64)| bound < best.1.sqrt() - rounding;
            queue.clear();
            for piece in &pieces {
                let m = &bounds[piece.span];
                let bound = chord_bound(*q, &piece.a, &piece.b, m);
                if open(bound, best) {
                    let bound = bound.max(cubic_bound(*q, &piece.a, &piece.b, m));
                    if open(bound, best) {
                        queue.push(Piece { bound, ..*piece });
                    }
                }
            }
            while let Some(Piece { bound, span, a, b }) = queue.pop() {
                if !open(bound, best) {
                    break;
                }
                let m = &bounds[span];
                if convex(*q, &a, &b, m) {
                    // The least at an end, which is a candidate.
                    if (a.at - q).dot(&a.tangent) >= 0.0 || (b.at - q).dot(&b.tangent) <= 0.0 {
                        continue;
                    }
                    let start = a.u + (b.u - a.u) * chord_share(a.at, b.at, *q);
                    let start = if start > a.u && start < b.u { start } else { 0.5 * (a.u + b.u) };
                    if refine_foot(curve, *q, (a.u, a.at), (b.u, b.at), start, m[1] / 8.0, &mut best) {
                        continue;
                    }
                }
                // Halved: its middle a candidate, its halves pieces.
                let u = 0.5 * (a.u + b.u);
                if !(u > a.u && u < b.u) {
                    continue;
                }
                let middle = Node::new(u, &curve.derivatives(u, 2));
                let d2 = (middle.at - q).norm_squared();
                if d2 < best.1 {
                    best = (u, d2);
                }
                for (a, b) in [(a, middle), (middle, b)] {
                    let bound = chord_bound(*q, &a, &b, m).max(cubic_bound(*q, &a, &b, m));
                    if open(bound, best) {
                        queue.push(Piece { bound, span, a, b });
                    }
                }
            }
            (best.0, best.1.sqrt())
        })
        .collect()
}

/// Bracketed Newton on the squared distance of `q` from `u` within the
/// bracket `[lo, hi]`, given with the curve's points there, inside a span
/// whose curve stays within `bend · h²` of the chord between any two of
/// its points `h` apart ([`chord_bound`]): every point it evaluates that
/// is nearer than `best`, `(u, squared distance)`, becomes it. Where the
/// squared distance is convex on the bracket ([`convex`]) the bracket
/// keeps its minimum, and true says that no point of the bracket is
/// nearer than `best`: what is left of it can hold none, or the step from
/// a point evaluated fell below the rounding of `u`. False: the steps ran
/// out first.
fn refine_foot(curve: &BSpline, q: Vec2, (mut lo, mut at_lo): (f64, Vec2), (mut hi, mut at_hi): (f64, Vec2), mut u: f64, bend: f64, best: &mut (f64, f64)) -> bool {
    for _ in 0..40 {
        let d = curve.derivatives(u, 2);
        let diff = d[0] - q;
        if diff.norm_squared() < best.1 {
            *best = (u, diff.norm_squared());
        }
        let g = diff.dot(&d[1]);
        let h = d[1].norm_squared() + diff.dot(&d[2]);
        if g > 0.0 {
            (hi, at_hi) = (u, d[0]);
        }
        if g < 0.0 {
            (lo, at_lo) = (u, d[0]);
        }
        let share = chord_share(at_lo, at_hi, q);
        let bound = ((at_lo + (at_hi - at_lo) * share - q).norm() - bend * (hi - lo).powi(2)).max(0.0);
        if bound * bound >= best.1 {
            return true;
        }
        let newton = u - g / h;
        let next = if h > 0.0 && newton > lo && newton < hi { newton } else { 0.5 * (lo + hi) };
        // `u` is an end of the bracket by now: a Newton step that leaves it
        // where it is has converged, and is not inside.
        let still = |to: f64| (to - u).abs() <= 1e-15 * (1.0 + u.abs());
        if still(next) || (h > 0.0 && still(newton)) {
            return true;
        }
        u = next;
    }
    false
}

/// Distance of every point to the nearest of several curves.
pub fn distance_to_curves(points: &[Vec2], curves: &[BSpline]) -> Vec<f64> {
    let mut best = vec![f64::INFINITY; points.len()];
    for curve in curves {
        for (b, (_, d)) in best.iter_mut().zip(project(points, curve)) {
            *b = b.min(d);
        }
    }
    best
}

/// The foot of every one of ordered `points` on a chain of `curves` fitted
/// to them, `(curve, parameter)`, in a way that keeps their order along the
/// chain: each point's nearest point of the chain ([`project`], the first
/// curve on ties), where those of the most points follow one another along
/// the chain as the points do (a longest run of them, not necessarily
/// adjacent, whose chain parameters never fall); a point whose nearest point
/// breaks that order, as one beside a thin trailing edge whose nearest point
/// lies on the other surface, has its foot at the nearest point of the
/// stretch between the feet of the ordered points before and after it (the
/// chain's ends where there are none). The foot of a point that is no
/// number, or on a curve that is none, says nothing.
pub fn ordered_feet(points: &[Vec2], curves: &[BSpline]) -> Vec<(usize, f64)> {
    if curves.is_empty() {
        return Vec::new();
    }
    let per_curve: Vec<Vec<(f64, f64)>> = curves.iter().map(|c| project(points, c)).collect();
    let foot: Vec<(usize, f64)> = (0..points.len())
        .map(|i| {
            let s = (0..curves.len()).fold(0, |b, s| if per_curve[s][i].1 < per_curve[b][i].1 { s } else { b });
            (s, per_curve[s][i].0)
        })
        .collect();
    let nearest: Vec<f64> = foot.iter().map(|&(s, u)| on_chain(curves, s, u)).collect();
    // A longest run of feet in order (patience sorting; one of them where
    // several are as long), each foot's predecessor in it kept.
    let mut tails: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = vec![None; points.len()];
    for (i, &t) in nearest.iter().enumerate() {
        if !t.is_finite() {
            continue;
        }
        let k = tails.partition_point(|&j| nearest[j] <= t);
        before[i] = k.checked_sub(1).map(|k| tails[k]);
        if k == tails.len() {
            tails.push(i);
        } else {
            tails[k] = i;
        }
    }
    let mut ordered = vec![false; points.len()];
    let mut at = tails.last().copied();
    while let Some(i) = at {
        ordered[i] = true;
        at = before[i];
    }
    (0..points.len())
        .map(|i| {
            if ordered[i] {
                return foot[i];
            }
            let last = curves.len() - 1;
            let lo = (0..i).rev().find(|&j| ordered[j]).map_or((0, curves[0].domain().0), |j| foot[j]);
            let hi = (i + 1..points.len()).find(|&j| ordered[j]).map_or((last, curves[last].domain().1), |j| foot[j]);
            nearest_between(points[i], curves, lo, hi)
        })
        .collect()
}

/// The parameter on a chain of `curves` of `u` on curve `s`: curve `s` runs
/// over `[s, s + 1]`.
fn on_chain(curves: &[BSpline], s: usize, u: f64) -> f64 {
    let (a, b) = curves[s].domain();
    s as f64 + (u - a) / (b - a)
}

/// The nearest point to `q`, `(curve, parameter)`, of the stretch of a
/// chain of `curves` from `lo` to `hi`, given alike, the first curve on
/// ties: [`project`]'s search on the part of each curve in the stretch.
fn nearest_between(q: Vec2, curves: &[BSpline], lo: (usize, f64), hi: (usize, f64)) -> (usize, f64) {
    let mut best = (lo, f64::INFINITY);
    for s in lo.0..=hi.0 {
        let (a, b) = curves[s].domain();
        let (u, distance) = project_between(&[q], &curves[s], (if s == lo.0 { lo.1 } else { a }, if s == hi.0 { hi.1 } else { b }))[0];
        if distance < best.1 {
            best = ((s, u), distance);
        }
    }
    best.0
}

/// The farthest a chain of curves fitted to ordered points runs back on
/// itself between two consecutive points: `(i, distance)`, the first of the
/// two points and how far, in the units of the curves; `None` where it runs
/// forward between every two, to rounding.
///
/// The stretch of the chain between two consecutive points is the one
/// between their feet, which keep the points' order ([`ordered_feet`]), so
/// a stretch never reaches past a thin trailing edge to the other surface.
/// Along it the chain should move along the chord from the one foot to the
/// other; where it moves against it, the fit has folded into an S or a
/// loop between the two points, which a distance measured at the points
/// does not see. How far it runs back is the largest drop of its position
/// along that chord below the farthest it had reached, on 64 samples a
/// knot span and the two feet. Below the rounding of the control points
/// (their count times the machine epsilon times the largest distance of
/// one from the origin) it is none.
pub fn run_back(points: &[Vec2], curves: &[BSpline]) -> Option<(usize, f64)> {
    let feet = ordered_feet(points, curves);
    if feet.len() < 2 {
        return None;
    }
    // The chain's samples, 64 a knot span of every curve, in order.
    let samples: Vec<(f64, Vec2)> = curves
        .iter()
        .enumerate()
        .flat_map(|(s, curve)| span_grid(curve, 64).into_iter().map(move |u| (on_chain(curves, s, u), curve.point(u))))
        .collect();
    let size = curves.iter().flat_map(|c| &c.control_points).map(|p| p.norm()).fold(0.0, f64::max);
    let count: usize = curves.iter().map(|c| c.control_points.len()).sum();
    let rounding = count as f64 * f64::EPSILON * size;
    let mut worst: Option<(usize, f64)> = None;
    for (i, pair) in feet.windows(2).enumerate() {
        let [(ta, a), (tb, b)] = [pair[0], pair[1]].map(|(s, u)| (on_chain(curves, s, u), curves[s].point(u)));
        let length = (b - a).norm();
        if !(tb > ta && length > 0.0) {
            continue;
        }
        let along = (b - a) / length;
        let first = samples.partition_point(|&(t, _)| t <= ta);
        let inside = samples[first..].iter().take_while(|&&(t, _)| t < tb).map(|&(_, p)| p);
        let (mut reached, mut back) = (0.0f64, 0.0f64);
        for p in inside.chain([b]) {
            let at = (p - a).dot(&along);
            reached = reached.max(at);
            back = back.max(reached - at);
        }
        if back > rounding && worst.is_none_or(|(_, w)| back > w) {
            worst = Some((i, back));
        }
    }
    worst
}

/// Curvature-comb quality of a chain of planar curves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fairness {
    /// Interior curvature extrema of the chain (wiggles in the comb),
    /// counted along it as [`curvature_extrema`] finds them.
    pub curvature_extrema: usize,
    /// `∫(dκ/ds)² ds` over the chain.
    pub roughness: f64,
    pub max_curvature_slope: f64,
    pub max_curvature: f64,
}

/// The curvature along a chain of curves, sampled once: the measures that
/// read it ([`Self::fairness`], [`Self::extrema`] and
/// [`Self::inflections`]) share its samples.
///
/// They are the curvature of every curve on a grid of 64 steps per knot span
/// (with both limits at a knot where it or its slope may jump) and wherever
/// between those samples it has a local extremum or the curve stops. An
/// extremum within the rounding of the curvature there is left out. Where
/// the curve stops the curvature is its limit there.
pub struct CurvatureProfile<'a> {
    curves: &'a [BSpline],
    /// Per curve its samples ([`curvature_grid`], [`extrema`]).
    grids: Vec<Vec<Sample>>,
    /// And κ at each.
    kappas: Vec<Vec<f64>>,
    /// The smallest reversal that counts as an extremum: a 1e-5 part of the
    /// largest curvature (of the largest number where that is infinite), or
    /// the largest rounding of the curvature at a sample of the grid
    /// ([`rounding_at`]) where that is more, as on a straight chain.
    threshold: f64,
    max_curvature: f64,
}

impl<'a> CurvatureProfile<'a> {
    pub fn of(curves: &'a [BSpline]) -> Self {
        const MIN_AMPLITUDE: f64 = 1e-5;
        let unit = control_point_rounding(curves, curves);
        let mut noise: f64 = 0.0;
        let (grids, kappas): (Vec<Vec<Sample>>, Vec<Vec<f64>>) = curves
            .iter()
            .map(|c| {
                let mut grid = curvature_grid(c, 64);
                noise = grid.iter().map(|&x| rounding_at(c, x, unit)[1]).filter(|r| r.is_finite()).fold(noise, f64::max);
                let own = control_point_rounding(std::slice::from_ref(c), curves);
                let stops = extrema(c, Measure::Speed).into_iter().filter(|&x| Stop::at(c, x, own).is_some());
                let turns = extrema(c, Measure::Curvature).into_iter().filter(|&x| curvature_at(c, x).abs() > rounding_at(c, x, own)[1]);
                let between: Vec<Sample> = stops.chain(turns).filter(|x| grid.binary_search_by(|g| g.0.total_cmp(&x.0)).is_err()).collect();
                grid.extend(between);
                grid.sort_by(|a, b| a.0.total_cmp(&b.0));
                grid.dedup();
                let kappa = grid.iter().map(|&x| Stop::at(c, x, own).map_or_else(|| curvature_at(c, x), |stop| stop.curvature)).collect();
                (grid, kappa)
            })
            .unzip();
        let max_curvature = kappas.iter().flatten().map(|k| k.abs()).fold(f64::NAN, f64::max);
        let threshold = (MIN_AMPLITUDE * max_curvature.min(f64::MAX)).max(noise);
        CurvatureProfile { curves, grids, kappas, threshold, max_curvature }
    }

    /// Fairness of a chain. Curvature reversals smaller than 1e-5 of the
    /// largest curvature, or than what rounding can make of the curvature of
    /// one of the samples ([`rounding_at`]), are not counted.
    /// The largest curvature and the largest slope of the curvature are those
    /// of the whole curve, not of samples: [`extrema`] finds every place
    /// between the ends of the knot spans where they can be. Where a curve
    /// stops ([`Stop`]) the values are the limits there: infinite at a cusp.
    /// Of a curve that is no number (a diverged fit) they are no numbers either.
    pub fn fairness(&self) -> Fairness {
        let curves = self.curves;
        let curvature_extrema = self.runs().iter().map(|run| count_turns(&run.1, self.threshold)).sum();
        let roughness = curves.iter().map(roughness).sum();
        let mut max_curvature_slope = f64::NAN;
        for (curve, grid) in curves.iter().zip(&self.grids) {
            let unit = control_point_rounding(std::slice::from_ref(curve), curves);
            let largest = grid.iter().copied().chain(extrema(curve, Measure::Slope)).map(|x| slope_size(curve, x, unit));
            max_curvature_slope = largest.fold(max_curvature_slope, f64::max);
        }
        Fairness { curvature_extrema, roughness, max_curvature_slope, max_curvature: self.max_curvature }
    }

    /// Where the curvature has the extrema [`Self::fairness`] counts: `(curve,
    /// parameter, κ)` of each. κ is the value the curvature turns from: at a
    /// knot where the curvature jumps, of the side the extremum is on, which
    /// the parameter alone does not say.
    ///
    /// A junction belongs to both curves, so the curvature is one sequence
    /// along the chain across every junction where the tangent is continuous
    /// (G1 and up, C1 and up), and a peak on the junction is an extremum like
    /// any other. Each curve's samples run to its end, so a junction is two
    /// samples at one point: equal curvature at G2 and up, the jump at G1. A
    /// corner (G0, C0), where the curvature does not go on, starts a new
    /// sequence, as the ends of the chain do.
    ///
    /// Each extremum is at the arc-length middle of the samples that hold it
    /// ([`turn_stretches`]), not at the first of them in travel order: where
    /// the curvature is level, as on a straight stretch between two bends of
    /// one sign, or level to within rounding noise, the first sample was at
    /// one end of the level going one way and at the other end going the
    /// other.
    pub fn extrema(&self) -> Vec<(usize, f64, f64)> {
        self.runs()
            .into_iter()
            .flat_map(|(at, kappa)| {
                let arc = Arc::new(self.curves, &at);
                let place = |(t, (first, last)): (usize, (usize, usize))| {
                    let (s, u) = arc.middle(first, last);
                    (s, u, kappa[t])
                };
                turns(&kappa, self.threshold).into_iter().zip(turn_stretches(&kappa, self.threshold)).map(place).collect::<Vec<_>>()
            })
            .collect()
    }

    /// Where the signed curvature changes sign along the chain (inflections):
    /// `(curve, parameter)` of each. A sign counts once `|κ|` exceeds the
    /// threshold of [`Self::fairness`], so rounding noise around a straight stretch
    /// is no inflection. Between two samples of opposite counted sign the
    /// curvature runs within the threshold of zero, where rounding can flip
    /// its raw sign many times, or is exactly zero, which has no sign; the
    /// inflection is the raw flip nearest the middle of that run by arc length,
    /// so that it is the same point whichever end the curve is traversed from.
    /// The zero is found by bisection between the samples of that flip, or is
    /// the middle of the exact zeros it crosses; a flip across a junction
    /// (curvature jumping through zero there) is placed at the start of the
    /// next curve.
    pub fn inflections(&self) -> Vec<(usize, f64)> {
        // The chain's samples in order: (curve, parameter, κ).
        let samples: Vec<(usize, f64, f64)> =
            self.grids.iter().zip(&self.kappas).enumerate().flat_map(|(s, (g, k))| g.iter().zip(k).map(move |(&(u, _), &k)| (s, u, k))).collect();
        let mut found = Vec::new();
        // The last sample whose sign counted, and that sign.
        let mut last: Option<(usize, f64)> = None;
        for (i, &(_, _, k)) in samples.iter().enumerate() {
            // Also a curvature that is no number (a diverged curve) has no sign.
            if k.is_nan() || k.abs() <= self.threshold {
                continue;
            }
            let sign = k.signum();
            if let Some((from, was)) = last {
                if sign != was {
                    found.push(middle_flip(self.curves, &samples[from..=i]));
                }
            }
            last = Some((i, sign));
        }
        found
    }

    /// The samples as the sequences extrema are counted on: `(curve,
    /// parameter)` and `κ` of each sample, curve after curve, a new sequence
    /// after each junction whose tangents turn (a corner).
    #[allow(clippy::type_complexity)]
    fn runs(&self) -> Vec<(Vec<(usize, f64)>, Vec<f64>)> {
        let corner: Vec<bool> = junctions(self.curves).iter().map(|j| !(j.tangent_angle <= TANGENT_CONTINUOUS)).collect();
        let mut runs: Vec<(Vec<(usize, f64)>, Vec<f64>)> = Vec::new();
        for (s, (grid, kappa)) in self.grids.iter().zip(&self.kappas).enumerate() {
            if s == 0 || corner[s - 1] {
                runs.push((Vec::new(), Vec::new()));
            }
            let (at, values) = runs.last_mut().unwrap();
            at.extend(grid.iter().map(|&(u, _)| (s, u)));
            values.extend_from_slice(kappa);
        }
        runs
    }
}

/// [`CurvatureProfile::fairness`] of `curves`.
pub fn fairness(curves: &[BSpline]) -> Fairness {
    CurvatureProfile::of(curves).fairness()
}

/// [`CurvatureProfile::extrema`] of `curves`.
pub fn curvature_extrema(curves: &[BSpline]) -> Vec<(usize, f64, f64)> {
    CurvatureProfile::of(curves).extrema()
}

/// [`CurvatureProfile::inflections`] of `curves`.
pub fn curvature_inflections(curves: &[BSpline]) -> Vec<(usize, f64)> {
    CurvatureProfile::of(curves).inflections()
}

/// `|dκ/ds|` at a sample of a curve whose control points are known to
/// `unit`, from its side: 0 where it is within its rounding
/// ([`rounding_at`]), and where the curve stops infinite or, bounded there,
/// left to the places beside it (0).
fn slope_size(curve: &BSpline, sample: Sample, unit: f64) -> f64 {
    if let Some(stop) = Stop::at(curve, sample, unit) {
        return if stop.unbounded_slope() { f64::INFINITY } else { 0.0 };
    }
    let d = derivatives_at(curve, sample, 3);
    let slope = curvature_and_slope(d[1], d[2], d[3]).1.abs();
    if slope <= rounding_at(curve, sample, unit)[2] { 0.0 } else { slope }
}

/// A place where a curve stops: its speed `|C'|` is within its rounding, so
/// it has no direction there. The curvature has a limit there all the same,
/// from the first derivative that is not zero, `C⁽ᵐ⁾`, and the first after
/// it in another direction, `C⁽ⁿ⁾`: `h` beside the stop the arc from it is
/// as `hᵐ` and `κ` as `hⁿ⁻²ᵐ`. `dκ/ds` is as `hʲ⁻ᵐ`, where `j` is `n - 2m`,
/// or, where that is 0 and the limit of `κ` neither zero nor infinite, the
/// first power by which `κ` departs from it.
struct Stop {
    m: usize,
    /// The power `j - m` of `h` that `dκ/ds` is as; `None` where the
    /// curvature is the same all along the span, as far as rounding tells.
    slope_power: Option<isize>,
    /// The limit of `κ` from the sample's side (from the right inside a
    /// span): infinite at a cusp (`m` = 2, `n` = 3).
    curvature: f64,
}

impl Stop {
    /// The stop of a curve whose control points are known to `unit` at a
    /// sample, from its side; `None` where it moves on, or is no number.
    fn at(curve: &BSpline, sample: Sample, unit: f64) -> Option<Stop> {
        let (d, e) = known_derivatives(curve, sample, 1, unit);
        if !(d[1].norm() <= e[1]) {
            return None;
        }
        let (d, e) = known_derivatives(curve, sample, curve.degree, unit);
        let size: Vec<f64> = d.iter().map(|v| v.norm()).collect();
        let m = (2..d.len()).find(|&k| size[k] > e[k]).unwrap_or(d.len());
        let n = (m + 1..d.len()).find(|&k| cross(d[m], d[k]).abs() > size[m] * e[k] + size[k] * e[m]);
        // Before the stop h is negative, and κ has the sign of hᵐ⁺ⁿ⁻³ there.
        let before = sample.1 || sample.0 == curve.domain().1;
        let limit = match n {
            Some(n) if n < 2 * m => f64::INFINITY.copysign(cross(d[m], d[n])),
            Some(n) if n == 2 * m => {
                let factorial = |k: usize| (1..=k).map(|i| i as f64).product::<f64>();
                (n - m) as f64 * factorial(m - 1).powi(2) / factorial(n - 1) * cross(d[m], d[n]) / size[m].powi(3)
            }
            _ => 0.0,
        };
        // N₁, over |C'|⁶ the slope, is as h to the power of its first
        // coefficient that is not zero.
        let slope_power = n.and_then(|n| match n == 2 * m {
            true => curvature_rate_order(&d, &e, m).map(|order| order as isize - 6 * (m as isize - 1)),
            false => Some(n as isize - 3 * m as isize),
        });
        let flips = before && n.is_some_and(|n| (m + n) % 2 == 0);
        Some(Stop { m, slope_power, curvature: if flips { -limit } else { limit } })
    }

    /// Whether `dκ/ds` grows without bound towards the stop.
    fn unbounded_slope(&self) -> bool {
        self.slope_power.is_some_and(|q| q < 0)
    }

    /// Whether `∫(dκ/ds)² ds` does: with `dκ/ds` as `h` to the power `q`,
    /// the integral of `h` to the power `2q + m - 1`.
    fn unbounded_roughness(&self) -> bool {
        self.slope_power.is_some_and(|q| 2 * q + self.m as isize <= 0)
    }
}

/// How closely [`roughness`] takes its integral: the sum of the error
/// estimates of its pieces within this share of the whole, or within the
/// rounding of the integrand ([`roughness_integrand`]) where that is more.
const ROUGHNESS_ACCURACY: f64 = 1e-10;

/// `∫(dκ/ds)² ds` over a curve, `(dκ/ds)² |C'|` integrated over its
/// parameter, to about [`ROUGHNESS_ACCURACY`] of itself, or to the rounding
/// of the integrand where that is more. Infinite where the integral is, as
/// for a curve with a cusp ([`Stop::unbounded_roughness`]).
///
/// Where the curve slows down, as at a nose its fit pulls tight, `κ` and
/// `dκ/ds` rise in a peak far narrower than a knot span, which a fixed
/// rule per span does not resolve: it can miss most of the integral, by
/// orders of magnitude. So every knot span is first cut where the speed
/// `|C'|` has an extremum ([`extrema`]), which puts each such peak on the
/// end of a piece. Then the 8-point Gauss rule of each piece
/// is compared with the rule on its two halves, and the piece whose two
/// differ most is halved, until all the differences together are within
/// the accuracy of the whole or within the rounding of the three rules of
/// every piece (or 10,000 halvings). On a straight stretch `dκ/ds` is rounding
/// alone, which no halving takes more closely: there it ends at once. A
/// curve that is no number gives no number.
pub fn roughness(curve: &BSpline) -> f64 {
    roughness_and_halvings(curve).0
}

/// [`roughness`] and how many halvings it took.
fn roughness_and_halvings(curve: &BSpline) -> (f64, usize) {
    const MOST_HALVINGS: usize = 10_000;
    let (nodes, weights) = gauss_legendre(8);
    // The rule on [a, b] and the bound of its rounding.
    let rule = |a: f64, b: f64| -> (f64, f64) {
        on_interval(&nodes, &weights, a, b).fold((0.0, 0.0), |(sum, rounding), (u, w)| {
            let (value, noise) = roughness_integrand(curve, u);
            (sum + w * value, rounding + w.abs() * noise)
        })
    };
    let piece = |a: f64, b: f64, whole: (f64, f64)| {
        let m = 0.5 * (a + b);
        let (left, right) = (rule(a, m), rule(m, b));
        RoughnessPiece { a, b, left: left.0, right: right.0, error: (left.0 + right.0 - whole.0).abs(), rounding: whole.1 + left.1 + right.1 }
    };
    let turns = extrema(curve, Measure::Speed);
    let unit = control_point_rounding(std::slice::from_ref(curve), std::slice::from_ref(curve));
    if turns.iter().any(|&x| Stop::at(curve, x, unit).is_some_and(|stop| stop.unbounded_roughness())) {
        return (f64::INFINITY, 0);
    }
    let mut cuts = breakpoints(curve);
    cuts.extend(turns.iter().map(|&(u, _)| u));
    cuts.sort_by(f64::total_cmp);
    let mut pieces: BinaryHeap<RoughnessPiece> = cuts.windows(2).filter(|c| c[1] > c[0]).map(|c| piece(c[0], c[1], rule(c[0], c[1]))).collect();
    // The sums of the pieces, kept as they change and taken again from the
    // pieces before the end, so that no rounding of the keeping decides it.
    let sums = |pieces: &BinaryHeap<RoughnessPiece>| {
        pieces.iter().fold((0.0, 0.0, 0.0), |(t, e, r), p| (t + p.left + p.right, e + p.error, r + p.rounding))
    };
    let within = |(total, errors, rounding): (f64, f64, f64)| !(errors > ROUGHNESS_ACCURACY * total.abs() + rounding);
    let (mut total, mut errors, mut rounding) = sums(&pieces);
    for halvings in 0..MOST_HALVINGS {
        if within((total, errors, rounding)) {
            let exact = sums(&pieces);
            if within(exact) {
                return (exact.0, halvings);
            }
            (total, errors, rounding) = exact;
        }
        let worst = pieces.pop().expect("a curve has a piece");
        let m = 0.5 * (worst.a + worst.b);
        if !(worst.a < m && m < worst.b) {
            // Halved to the rounding of the parameter: as close as it gets.
            pieces.push(worst);
            return (sums(&pieces).0, halvings);
        }
        let (left, right) = (piece(worst.a, m, (worst.left, 0.0)), piece(m, worst.b, (worst.right, 0.0)));
        total += left.left + left.right + right.left + right.right - worst.left - worst.right;
        errors += left.error + right.error - worst.error;
        rounding += left.rounding + right.rounding - worst.rounding;
        pieces.push(left);
        pieces.push(right);
    }
    (sums(&pieces).0, MOST_HALVINGS)
}

/// A piece of [`roughness`]'s integral: `[a, b]`, the rules on its two
/// halves, how far their sum is from the rule on the whole, and the bound
/// of the rounding of the three. Ordered by that error, the largest first
/// out of a heap.
struct RoughnessPiece {
    a: f64,
    b: f64,
    left: f64,
    right: f64,
    error: f64,
    rounding: f64,
}

impl PartialEq for RoughnessPiece {
    fn eq(&self, other: &Self) -> bool {
        self.error.total_cmp(&other.error).is_eq()
    }
}

impl Eq for RoughnessPiece {}

impl PartialOrd for RoughnessPiece {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for RoughnessPiece {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.error.total_cmp(&other.error)
    }
}

/// The integrand of [`roughness`] at `u`, `(dκ/ds)² |C'|`, and a bound of
/// its rounding. Each derivative `C^(k)` is a sum of basis derivatives
/// times control points, rounded within `r_k = c ε Σ |N_i^(k)| |P_i|`
/// (`c` = 64), which is far more than its own size where its terms cancel,
/// as on a straight stretch. `dκ/ds = (C'×C''' |C'|² - 3 (C'×C'')(C'·C''))
/// / |C'|⁶` is then within `δ`: each product of the numerator rounded by
/// the rounding of each factor times the sizes of the others and by `c ε`
/// of itself, over `|C'|⁶`, and `6 r₁ / |C'|` of itself for the
/// denominator. The integrand is within `(2 |dκ/ds| + δ) δ |C'|`.
fn roughness_integrand(curve: &BSpline, u: f64) -> (f64, f64) {
    const ROUNDING: f64 = 64.0 * f64::EPSILON;
    let p = curve.degree;
    let span = find_span(&curve.knots, p, u);
    let ders = basis_derivatives(&curve.knots, p, span, u, 3);
    let mut d = [Vec2::zeros(); 4];
    let mut terms = [0.0f64; 4];
    for k in 1..=3 {
        for (j, &b) in ders[k].iter().enumerate() {
            let point = curve.control_points[span - p + j];
            d[k] += point * b;
            terms[k] += (b * point.norm()).abs();
        }
    }
    let (_, slope) = curvature_and_slope(d[1], d[2], d[3]);
    let [_, m1, m2, m3] = d.map(|v| v.norm());
    let [_, r1, r2, r3] = terms.map(|t| ROUNDING * t);
    let numerator = m1 * m1 * (3.0 * r1 * m3 + m1 * r3) + 6.0 * m1 * m2 * (r1 * m2 + m1 * r2) + ROUNDING * (m1.powi(3) * m3 + 3.0 * m1 * m1 * m2 * m2);
    let noise = numerator / m1.powi(6) + 6.0 * slope.abs() * r1 / m1;
    (slope * slope * m1, (2.0 * slope.abs() + noise) * noise * m1)
}

/// The largest angle, in radians, between the tangents of two curves at a
/// junction where the tangent is continuous: the square root of the
/// machine epsilon, half the digits of a unit vector. The constraints of a
/// junction fitted with G1 or C1 and up hold to rounding, far below this; a
/// corner turns by degrees. The curves alone are measured, so a chain
/// drawn while it is fitted is counted as its report will be. A leading
/// edge on a junction, or on a knot inside a curve, that turns more than
/// this is sharp ([`crate::airfoil::leading_edge_radius`]).
pub(crate) const TANGENT_CONTINUOUS: f64 = 1.4901161193847656e-8;

/// The inflection of a run of samples whose first and last have opposite
/// counted signs: the raw sign flip nearest the middle of the run by arc
/// length (along the sampled points), bisected. The first raw flip in
/// travel order was the last one when traversed the other way.
///
/// An exact zero has no sign: rounding gives a straight stretch +0.0 one
/// way and a mix of +0.0 and -0.0 the other, so taking the sign of a zero
/// would put the flip at one end of the stretch in one direction only. A
/// flip is therefore a step between samples of opposite strict sign, or a
/// stretch of exact zeros between them, placed at its own middle.
///
/// How far a flip is from the middle is the difference of its distances
/// from the two ends, each summed from its own end, so that reversing the
/// run swaps the two sums and leaves the difference as it was. Two flips
/// equally near, one each side of the middle, are a tie that no order may
/// break: then the inflection is the middle of the run itself, where the
/// curvature is as close to zero as at either.
fn middle_flip(curves: &[BSpline], run: &[(usize, f64, f64)]) -> (usize, f64) {
    let at: Vec<(usize, f64)> = run.iter().map(|&(s, u, _)| (s, u)).collect();
    let arc = Arc::new(curves, &at);
    // Each flip as the first and last sample of what it crosses: the step
    // between two samples of opposite sign, or the zeros between them. A
    // curvature that is no number (a diverged curve) has no sign either.
    let signed: Vec<usize> = (0..run.len()).filter(|&i| run[i].2 != 0.0 && !run[i].2.is_nan()).collect();
    let flips: Vec<(usize, usize)> = signed
        .windows(2)
        .filter(|w| (run[w[0]].2 > 0.0) != (run[w[1]].2 > 0.0))
        .map(|w| if w[1] == w[0] + 1 { (w[0], w[1]) } else { (w[0] + 1, w[1] - 1) })
        .collect();
    let off = |&(lo, hi): &(usize, usize)| arc.off_middle(lo, hi);
    let nearest = flips.iter().map(off).fold(f64::INFINITY, f64::min);
    let tied: Vec<(usize, usize)> = flips.iter().copied().filter(|f| off(f) == nearest).collect();
    match tied[..] {
        [(lo, hi)] if hi == lo + 1 && run[lo].2 != 0.0 && run[hi].2 != 0.0 => {
            let ((sa, ua, ka), (sb, ub, _)) = (run[lo], run[hi]);
            match sa == sb {
                true => (sa, bisect_zero(&curves[sa], ua, ub, ka.signum())),
                false => (sb, ub),
            }
        }
        [(lo, hi)] => arc.middle(lo, hi),
        _ => arc.middle(0, run.len() - 1),
    }
}

/// Arc length along a sequence of curve samples `(curve, parameter)`, by
/// the chords between them, summed from both ends.
struct Arc<'a> {
    at: &'a [(usize, f64)],
    /// From the first sample to each sample.
    from_start: Vec<f64>,
    /// From each sample to the last.
    to_end: Vec<f64>,
}

impl<'a> Arc<'a> {
    fn new(curves: &[BSpline], at: &'a [(usize, f64)]) -> Self {
        let points: Vec<Vec2> = at.iter().map(|&(s, u)| curves[s].point(u)).collect();
        let step: Vec<f64> = points.windows(2).map(|w| (w[1] - w[0]).norm()).collect();
        let (mut from_start, mut to_end) = (vec![0.0; at.len()], vec![0.0; at.len()]);
        for k in 1..at.len() {
            from_start[k] = from_start[k - 1] + step[k - 1];
        }
        for k in (0..at.len().saturating_sub(1)).rev() {
            to_end[k] = to_end[k + 1] + step[k];
        }
        Arc { at, from_start, to_end }
    }

    /// How far the middle of the samples `lo..=hi` is from the middle of
    /// the whole sequence: the difference of its distances from the two
    /// ends (half the stretch is on either side: it cancels). Reversing the
    /// sequence swaps the two sums and leaves the difference as it was.
    fn off_middle(&self, lo: usize, hi: usize) -> f64 {
        (self.from_start[lo] - self.to_end[hi]).abs()
    }

    /// The point of the samples `lo..=hi` as far along them from `lo` as
    /// from `hi`: in the step where the distance from `lo` overtakes the
    /// distance to `hi`, at the share of the step where they meet (a step
    /// across a junction has no length: the junction).
    fn middle(&self, lo: usize, hi: usize) -> (usize, f64) {
        let from = |k: usize| self.from_start[k] - self.from_start[lo];
        let to = |k: usize| self.to_end[k] - self.to_end[hi];
        let Some(j) = (lo..hi).find(|&j| from(j + 1) >= to(j + 1)) else {
            return self.at[lo];
        };
        let ((sa, ua), (sb, ub)) = (self.at[j], self.at[j + 1]);
        let (before, after) = (to(j) - from(j), from(j + 1) - to(j + 1));
        match sa == sb && before + after > 0.0 {
            true => (sa, ua + (ub - ua) * before / (before + after)),
            false => (sb, ub),
        }
    }
}

/// The parameter in `[a, b]` where the curvature of `curve` leaves the sign
/// `sign` it has at `a`.
fn bisect_zero(curve: &BSpline, mut a: f64, mut b: f64, sign: f64) -> f64 {
    for _ in 0..60 {
        let m = 0.5 * (a + b);
        if curve.curvature(m) * sign > 0.0 {
            a = m;
        } else {
            b = m;
        }
    }
    0.5 * (a + b)
}

/// Interior extrema of a sequence, ignoring reversals smaller than `threshold`.
pub fn count_turns(values: &[f64], threshold: f64) -> usize {
    turns(values, threshold).len()
}

/// The indices of the interior extrema [`count_turns`] counts: each
/// reversal larger than `threshold`, at the value it turns from (the first
/// of equal ones).
pub fn turns(values: &[f64], threshold: f64) -> Vec<usize> {
    turns_and_kinds(values, threshold).into_iter().map(|(i, _)| i).collect()
}

/// The extrema of [`turns`] as the stretches of samples that hold them:
/// `(first, last)` of the samples next to each turn whose values are within
/// `threshold` of the value it turns from. A reversal smaller than the
/// threshold does not count, so those samples are as much the extremum as
/// the one with the extreme value; and equal extreme values are a tie that
/// the order of the samples may not break. Each stretch is therefore the
/// same whichever end the values are read from.
pub fn turn_stretches(values: &[f64], threshold: f64) -> Vec<(usize, usize)> {
    turns_and_kinds(values, threshold)
        .into_iter()
        .map(|(t, maximum)| {
            let held = |i: &usize| match maximum {
                true => values[t] - values[*i] <= threshold,
                false => values[*i] - values[t] <= threshold,
            };
            let first = (0..t).rev().take_while(held).last().unwrap_or(t);
            let last = (t + 1..values.len()).take_while(held).last().unwrap_or(t);
            (first, last)
        })
        .collect()
}

/// The turns and whether each is a maximum.
fn turns_and_kinds(values: &[f64], threshold: f64) -> Vec<(usize, bool)> {
    let mut turns = Vec::new();
    let mut direction = 0;
    let (mut lo, mut hi) = (values[0], values[0]);
    let (mut lo_at, mut hi_at) = (0, 0);
    for (i, &v) in values.iter().enumerate().skip(1) {
        match direction {
            0 => {
                if v - lo > threshold {
                    direction = 1;
                    (hi, hi_at) = (v, i);
                } else if hi - v > threshold {
                    direction = -1;
                    (lo, lo_at) = (v, i);
                } else {
                    if v < lo {
                        (lo, lo_at) = (v, i);
                    }
                    if v > hi {
                        (hi, hi_at) = (v, i);
                    }
                }
            }
            1 => {
                if v > hi {
                    (hi, hi_at) = (v, i);
                } else if hi - v > threshold {
                    turns.push((hi_at, true));
                    direction = -1;
                    (lo, lo_at) = (v, i);
                }
            }
            _ => {
                if v < lo {
                    (lo, lo_at) = (v, i);
                } else if v - lo > threshold {
                    turns.push((lo_at, false));
                    direction = 1;
                    (hi, hi_at) = (v, i);
                }
            }
        }
    }
    turns
}

/// Continuity measured where one curve ends and the next starts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JunctionMeasure {
    pub gap: f64,
    /// Angle between the unit tangents, radians.
    pub tangent_angle: f64,
    pub curvature_jump: f64,
    pub curvature_slope_jump: f64,
    /// The larger `|κ|` of the two sides.
    pub curvature: f64,
    /// The larger `|dκ/ds|` of the two sides.
    pub curvature_slope: f64,
}

/// The angle in radians between the directions of two tangents, from the
/// chord and the sum of the unit tangents (accurate also near 0 and π).
pub(crate) fn tangent_angle(a: Vec2, b: Vec2) -> f64 {
    let (ta, tb) = (a.normalize(), b.normalize());
    2.0 * (ta - tb).norm().atan2((ta + tb).norm())
}

/// How far apart the derivatives of two curves may be at their junction,
/// as a share of their size, to count as equal ([`parametric_order`]): the
/// rounding of control points solved and mixed, far below any difference
/// of a fit's making.
const SAME_DERIVATIVE: f64 = 1e-9;

/// The highest order `k`, 0 to 3, up to which the derivatives of `a` where
/// it ends and of `b` where it starts are equal: the parametric continuity
/// `C^k` the two have, whatever they were fitted or mixed with. A
/// derivative is measured against the size of the terms it is the sum of
/// (the control points next to the junction, from the junction).
pub fn parametric_order(a: &BSpline, b: &BSpline) -> usize {
    let (pa, pb) = (&a.control_points, &b.control_points);
    let (Some(&end), Some(&start)) = (pa.last(), pb.first()) else { return 0 };
    let sum = |coefficients: &[f64], points: &[Vec2], at: Vec2| {
        let terms = coefficients.iter().zip(points).map(|(c, p)| (p - at) * *c);
        terms.fold((Vec2::zeros(), 0.0), |(sum, size), t| (sum + t, size + t.norm()))
    };
    let equal = |r: usize| {
        let of = |c: &BSpline| end_derivative_coefficients(&c.knots, c.degree, r);
        let (Ok((ea, _)), Ok((_, sb))) = (of(a), of(b)) else { return false };
        let ((da, size_a), (db, size_b)) = (sum(&ea, &pa[pa.len() - r - 1..], end), sum(&sb, pb, start));
        (da - db).norm() <= SAME_DERIVATIVE * size_a.max(size_b)
    };
    (1..=a.degree.min(b.degree).min(3)).take_while(|&r| equal(r)).count()
}

/// One measure per junction of consecutive curves.
pub fn junctions(curves: &[BSpline]) -> Vec<JunctionMeasure> {
    curves
        .windows(2)
        .map(|w| {
            let (a, b) = (&w[0], &w[1]);
            let (ua, ub) = (a.knots[a.knots.len() - 1], b.knots[0]);
            let (da, db) = (a.derivatives(ua, 3), b.derivatives(ub, 3));
            let (ka, sa) = curvature_and_slope(da[1], da[2], da[3]);
            let (kb, sb) = curvature_and_slope(db[1], db[2], db[3]);
            JunctionMeasure {
                gap: (da[0] - db[0]).norm(),
                tangent_angle: tangent_angle(da[1], db[1]),
                curvature_jump: (ka - kb).abs(),
                curvature_slope_jump: (sa - sb).abs(),
                curvature: ka.abs().max(kb.abs()),
                curvature_slope: sa.abs().max(sb.abs()),
            }
        })
        .collect()
}

/// [`junctions`] with every gap, angle and jump that cannot be told from
/// zero in double precision ([`junction_rounding`]) given as 0: what to show
/// of them. A jump past its rounding, however small, keeps its value, and
/// one that is no number stays so.
pub fn resolved_junctions(curves: &[BSpline]) -> Vec<JunctionMeasure> {
    let resolved = |v: f64, rounding: f64| if v <= rounding { 0.0 } else { v };
    junctions(curves)
        .iter()
        .zip(junction_rounding(curves))
        .map(|(j, r)| JunctionMeasure {
            gap: resolved(j.gap, r[0]),
            tangent_angle: resolved(j.tangent_angle, r[1]),
            curvature_jump: resolved(j.curvature_jump, r[2]),
            curvature_slope_jump: resolved(j.curvature_slope_jump, r[3]),
            ..*j
        })
        .collect()
}

/// What each control point of `some` curves of the chain `curves` is known
/// to, `N ε M`: the control points were solved for, mixed and moved
/// together. `M` is the farthest control point of the chain from the origin
/// (the rounding of a point at the origin is that of the numbers it was
/// computed from), `N` the number of control points of `some`, the growth of
/// the backward error of a linear solve in as many unknowns (the `N ε` by
/// which a matrix's rank is judged), which also covers a mix's knot
/// insertions, fewer than `N`.
pub(crate) fn control_point_rounding(some: &[BSpline], curves: &[BSpline]) -> f64 {
    let count: usize = some.iter().map(|c| c.control_points.len()).sum();
    let size = curves.iter().flat_map(|c| &c.control_points).map(|p| p.norm()).fold(0.0, f64::max);
    count as f64 * f64::EPSILON * size
}

/// The derivatives of a curve up to `order` at a sample, from its side, and
/// what each is known to where the control points are known to `unit`: the
/// `r`-th is `Σ c_j P_j`, known to `unit Σ|c_j|`.
fn known_derivatives(curve: &BSpline, (u, left): Sample, order: usize, unit: f64) -> (Vec<Vec2>, Vec<f64>) {
    let span = if left { curve.left_span(u) } else { find_span(&curve.knots, curve.degree, u) };
    let basis = basis_derivatives(&curve.knots, curve.degree, span, u, order);
    let points = &curve.control_points[span - curve.degree..=span];
    (0..=order).map(|r| (points.iter().zip(&basis[r]).map(|(p, &c)| p * c).sum::<Vec2>(), unit * basis[r].iter().map(|c| c.abs()).sum::<f64>())).unzip()
}

/// How large rounding alone can make the change of the tangent's angle, of
/// `κ` and of `dκ/ds` of a curve at a sample, from its side, where the
/// control points are known to `unit`: to first order.
///
/// The `r`-th derivative is `Σ c_j P_j`, its coefficients of size
/// `p!/(p - r)!` over the knot spans there to the power `r`, so it is known
/// to `e_r = unit Σ|c_j|`. The angle, `κ` and `dκ/ds` then follow by their
/// derivatives with respect to `C'`, `C''` and `C'''`. So the bound scales
/// with the curve, and grows with the curvature, with the number of spans
/// and as the curve slows down (a sharp leading edge).
///
/// Where the speed `|C'|` itself is within its rounding the curve has no
/// direction, and the bounds are no numbers.
fn rounding_at(curve: &BSpline, sample: Sample, unit: f64) -> [f64; 3] {
    let (d, e) = known_derivatives(curve, sample, 3, unit);
    let (e1, e2, e3) = (e[1], e[2], e[3]);
    let v = d[1].norm();
    if v <= e1 {
        return [f64::NAN; 3];
    }
    // κ = a/v³ and dκ/ds = b/v⁴ - 3ac/v⁶, with a = C' × C'',
    // b = C' × C''' and c = C' · C''; a and c have the same error.
    let (a, b, c) = (cross(d[1], d[2]).abs(), cross(d[1], d[3]).abs(), d[1].dot(&d[2]).abs());
    let (ea, eb) = (d[2].norm() * e1 + v * e2, d[3].norm() * e1 + v * e3);
    [
        e1 / v,
        ea / v.powi(3) + 3.0 * a * e1 / v.powi(4),
        eb / v.powi(4) + 4.0 * b * e1 / v.powi(5) + 3.0 * (a + c) * ea / v.powi(6) + 18.0 * a * c * e1 / v.powi(7),
    ]
}

/// How large rounding alone can make the gap, the tangent angle and the
/// jumps of `κ` and `dκ/ds` of [`junctions`], in this order, where the
/// curves themselves join without a jump: what the control points of the
/// two are known to ([`control_point_rounding`]) makes of the gap, and both
/// sides' [`rounding_at`] added. Where a side has no direction the bounds
/// but the gap's are no numbers.
fn junction_rounding(curves: &[BSpline]) -> Vec<[f64; 4]> {
    curves
        .windows(2)
        .map(|w| {
            let unit = control_point_rounding(w, curves);
            let (a, b) = (&w[0], &w[1]);
            let (x, y) = (rounding_at(a, (a.knots[a.knots.len() - 1], false), unit), rounding_at(b, (b.knots[0], false), unit));
            [2.0 * unit, x[0] + y[0], x[1] + y[1], x[2] + y[2]]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What rounding leaves of a junction's measures is 0, and a jump past
    /// it keeps its value, however small, whatever the size of the curve,
    /// where it lies and how it is turned.
    #[test]
    fn a_measure_within_rounding_is_zero() {
        // One curve cut in two by knots inserted to the degree: the halves
        // join as smoothly as the curve runs, to rounding. Tight at the
        // cut, as a nose.
        let halves = |scale: f64, offset: Vec2, turn: f64| {
            let (sin, cos) = turn.sin_cos();
            let place = |x: f64, y: f64| Vec2::new(cos * x - sin * y, sin * x + cos * y) * scale + offset;
            let points = [(1.0, 0.0), (0.7, 0.08), (0.3, 0.12), (0.05, 0.07), (0.0, 0.02), (0.0, -0.01), (0.04, -0.05), (0.3, -0.08), (0.8, -0.03), (1.0, 0.0)];
            let mut whole = BSpline::new(5, crate::clamped_knots(5, &[0.21, 0.4, 0.63, 0.8]), points.iter().map(|&(x, y)| place(x, y)).collect()).unwrap();
            for _ in 0..5 {
                whole = whole.insert_knot(0.52).unwrap();
            }
            let at = whole.knots.iter().position(|&t| t == 0.52).unwrap();
            let a = BSpline::new(5, [&whole.knots[..at + 5], &[0.52]].concat(), whole.control_points[..at].to_vec()).unwrap();
            let b = BSpline::new(5, [&[0.52], &whole.knots[at..]].concat(), whole.control_points[at - 1..].to_vec()).unwrap();
            [a, b]
        };
        let measures = |j: &JunctionMeasure| [j.gap, j.tangent_angle, j.curvature_jump, j.curvature_slope_jump];
        for (scale, offset) in [(1.0, 0.0), (1e3, 0.0), (1e-3, 0.0), (1.0, 1e3), (1e-6, 0.0), (1e6, -1e7)] {
            let mut noisy = [false; 4];
            for k in 0..40 {
                let curves = halves(scale, Vec2::new(offset, -0.3 * offset), 0.1 * k as f64);
                let raw = measures(&junctions(&curves)[0]);
                let rounding = junction_rounding(&curves)[0];
                assert_eq!(measures(&resolved_junctions(&curves)[0]), [0.0; 4], "{scale} {offset} {k}: {raw:?} {rounding:?}");
                for i in 0..4 {
                    noisy[i] |= raw[i] > 0.0;
                }
                // A control point moved by a thousand times what it is known
                // to: the jump it makes is past the rounding, as measured.
                // The second point turns the tangent, the third bends κ.
                let unit = 0.5 * rounding[0];
                let along = curves[1].derivative(0.52, 1).normalize();
                let across = Vec2::new(-along.y, along.x);
                for (point, measure) in [(1, 1), (2, 2), (3, 3)] {
                    let mut moved = curves.clone();
                    moved[1].control_points[point] += 1000.0 * unit * across;
                    let (raw, shown) = (measures(&junctions(&moved)[0])[measure], measures(&resolved_junctions(&moved)[0])[measure]);
                    assert!(raw > 0.0 && shown == raw, "{scale} {offset} {k}: {measure} {raw:e} {shown:e} {rounding:?}");
                }
            }
            assert_eq!(noisy[1..], [true; 3], "the raw measures are no zeros: {scale} {offset}");
        }
        // A gap, a corner and a curve without a direction keep what they
        // measure: no number is no zero.
        let line = |p: [[f64; 2]; 3]| BSpline::uniform(2, p.iter().map(|q| Vec2::new(q[0], q[1])).collect()).unwrap();
        let (a, b) = (line([[0.0, 0.0], [0.5, 0.0], [1.0, 0.0]]), line([[1.0, 1e-13], [1.5, 0.5], [2.0, 1.0]]));
        let (raw, shown) = (junctions(&[a.clone(), b.clone()]), resolved_junctions(&[a.clone(), b]));
        assert_eq!((raw[0].gap, raw[0].tangent_angle), (shown[0].gap, shown[0].tangent_angle));
        assert!(raw[0].gap > 0.0 && raw[0].tangent_angle > 0.5);
        let stopped = line([[1.0, 0.0], [1.0, 0.0], [2.0, 1.0]]);
        assert!(resolved_junctions(&[a, stopped])[0].tangent_angle.is_nan());
    }


    /// A reflexed S-curve inflects once, where its curvature is zero, also
    /// when the sign change falls on a junction; a curve that never changes
    /// sign has none, in either direction of travel.
    #[test]
    fn curvature_inflections_are_the_sign_changes() {
        // An S: bends left, then right (a reflex).
        let s = |sign: f64| {
            let points: Vec<Vec2> =
                (0..9).map(|i| { let x = i as f64 / 8.0; Vec2::new(x, sign * 0.1 * (std::f64::consts::TAU * x).sin()) }).collect();
            BSpline::uniform(5, points).unwrap()
        };
        for curve in [s(1.0), s(-1.0)] {
            let found = curvature_inflections(&[curve.clone()]);
            assert_eq!(found.len(), 1, "{found:?}");
            let (_, u) = found[0];
            assert!(curve.curvature(u).abs() < 1e-8 * curve.curvature(0.25).abs().max(1.0), "{}", curve.curvature(u));
            assert!(curve.curvature(u - 0.05) * curve.curvature(u + 0.05) < 0.0);
            // Reversed, the same point.
            let reversed = curve.reversed();
            let back = curvature_inflections(&[reversed.clone()]);
            assert_eq!(back.len(), 1);
            assert!((reversed.point(back[0].1) - curve.point(u)).norm() < 1e-9);
        }
        // Two arcs meeting tangentially, bending right then left: the
        // curvature jumps through zero at the junction.
        let arc = |p: [[f64; 2]; 3]| BSpline::uniform(2, p.iter().map(|q| Vec2::new(q[0], q[1])).collect()).unwrap();
        let a = arc([[0.0, 0.0], [1.0, 1.0], [2.0, 1.0]]);
        let b = arc([[2.0, 1.0], [3.0, 1.0], [4.0, 2.0]]);
        let found = curvature_inflections(&[a, b.clone()]);
        assert_eq!(found, vec![(1, b.domain().0)]);
        // A plain arc-like bump bends one way only.
        let bump: Vec<Vec2> = (0..9).map(|i| { let x = i as f64 / 8.0; Vec2::new(x, 0.1 * (std::f64::consts::PI * x).sin()) }).collect();
        assert!(curvature_inflections(&[BSpline::uniform(5, bump).unwrap()]).is_empty());
        // A curve whose control points are no numbers (a diverged fit) has
        // no curvature with a sign: no inflections, beside a curve or alone.
        let diverged = BSpline::uniform(5, vec![Vec2::repeat(f64::NAN); 9]).unwrap();
        assert!(curvature_inflections(std::slice::from_ref(&diverged)).is_empty());
        assert_eq!(curvature_inflections(&[s(1.0), diverged]).len(), 1);
    }

    /// On a straight stretch the computed curvature is rounding noise whose
    /// sign flips at random, or exactly zero, +0.0 or -0.0. The inflection
    /// there is the flip nearest the middle of the stretch, in either
    /// direction of travel (the first flip in travel order was at the
    /// stretch's near end), and a zero has no sign.
    #[test]
    fn an_inflection_on_a_straight_stretch_is_at_its_middle() {
        // An S, point-symmetric about the origin: bends one way, runs
        // straight over four of its six spans, bends the other way. Tilted,
        // the straight spans' curvature is noise; along the axis it is
        // exactly zero (+0.0 forward, a mix of +0.0 and -0.0 reversed).
        for tilt in [0.3f64, 0.0, 1.0] {
            let (along, across) = (Vec2::new(tilt.cos(), tilt.sin()), Vec2::new(-tilt.sin(), tilt.cos()));
            let points: Vec<Vec2> =
                [(-4.0, -1.0), (-3.0, 0.0), (-2.0, 0.0), (-1.0, 0.0), (0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (3.0, 0.0), (4.0, 1.0)]
                    .iter()
                    .map(|&(t, h)| t * along + h * across)
                    .collect();
            let curve = BSpline::uniform(3, points).unwrap();
            let reversed = curve.reversed();
            let at = |c: &BSpline| -> Vec<Vec2> { curvature_inflections(&[c.clone()]).iter().map(|&(_, u)| c.point(u)).collect() };
            let (forward, backward) = (at(&curve), at(&reversed));
            assert_eq!((forward.len(), backward.len()), (1, 1), "tilt {tilt}: {forward:?} {backward:?}");
            // Within about a sample step (1/64 of a span, 0.016 long here) of
            // the middle, the origin, both ways. The first flip in travel
            // order was 2.08 off, at the near end of the straight spans; an
            // exact zero taken as a sign put it there too, forward.
            for p in [forward[0], backward[0]] {
                assert!(p.norm() < 0.05, "tilt {tilt}: {p:?}");
            }
        }
    }

    /// Of the raw flips of a run the one nearest its middle counts; two
    /// equally near, one each side, give the middle itself.
    #[test]
    fn the_flip_nearest_the_middle_of_the_run_counts() {
        let line = BSpline::uniform(1, vec![Vec2::new(0.0, 0.0), Vec2::new(5.0, 0.0)]).unwrap();
        let run = |kappa: &[f64]| -> Vec<(usize, f64, f64)> { kappa.iter().enumerate().map(|(i, &k)| (0, i as f64 / 5.0, k)).collect() };
        let e = 1e-20;
        // Flips after samples 0, 1 and 2: the one after 2, between 0.4 and
        // 0.6, is centred (the first in travel order was after 0).
        let (s, u) = middle_flip(&[line.clone()], &run(&[1.0, -e, e, -e, -e, -1.0]));
        assert!(s == 0 && (0.4..=0.6).contains(&u), "{u}");
        // Flips after samples 1 and 3, equally near: the middle, u = 0.5.
        assert_eq!(middle_flip(&[line.clone()], &run(&[1.0, e, -e, -e, e, -1.0])), (0, 0.5));
        // A zero has no sign, whether +0.0 or -0.0: the flip is the stretch
        // of zeros, samples 1 to 3, at its middle, u = 0.4 (taking the sign
        // of +0.0 put it after sample 3, of -0.0 after sample 1).
        for z in [0.0, -0.0] {
            let (s, u) = middle_flip(&[line.clone()], &run(&[1.0, z, z, z, -e, -1.0]));
            assert!(s == 0 && (u - 0.4).abs() < 1e-15, "{u}");
        }
        let (_, u) = middle_flip(&[line.clone()], &run(&[1.0, 0.0, -0.0, 0.0, -e, -1.0]));
        assert!((u - 0.4).abs() < 1e-15, "{u}");
        // Zeros between samples of one sign are no flip: the flip after
        // sample 3 counts.
        let (_, u) = middle_flip(&[line], &run(&[1.0, e, 0.0, e, -e, -1.0]));
        assert!((0.6..=0.8).contains(&u), "{u}");
    }

    /// The extrema found are the ones the fairness report counts, at the
    /// curvature's turns.
    #[test]
    fn curvature_extrema_are_where_the_report_counts_them() {
        // A wavy curve: its curvature turns several times.
        let points: Vec<Vec2> = (0..12).map(|i| Vec2::new(i as f64 / 11.0, if i % 3 == 0 { 0.05 } else { 0.0 })).collect();
        let curve = BSpline::uniform(5, points).unwrap();
        let curves = [curve.clone()];
        let found = curvature_extrema(&curves);
        assert!(found.len() >= 4, "{found:?}");
        assert_eq!(found.len(), fairness(&curves).curvature_extrema);
        let step = 1e-4;
        for &(s, u, kappa) in &found {
            assert_eq!(s, 0);
            assert!((kappa - curve.curvature(u)).abs() < 1e-4 * kappa.abs(), "{u}: {kappa}");
            // Not a monotone stretch: the curvature turns within a step of it.
            let k = |v: f64| curve.curvature(v.clamp(0.0, 1.0));
            let (before, at, after) = (k(u - 0.02), k(u), k(u + 0.02));
            assert!((at - before) * (after - at) <= step, "{u}: {before} {at} {after}");
        }
    }

    /// Where the curvature is level at its extremum, exactly or to within
    /// rounding, the extremum is the middle of the level, whichever end the
    /// curve is traversed from (the first sample of the level in travel
    /// order was at its near end).
    #[test]
    fn a_level_curvature_extremum_is_at_its_middle() {
        // A U, symmetric about the middle: bends, runs straight over four of
        // its six spans, bends the same way. Along an axis the straight
        // spans' curvature is exactly zero; tilted, it is noise.
        for tilt in [0.0f64, 0.3, 1.0] {
            let (along, across) = (Vec2::new(tilt.cos(), tilt.sin()), Vec2::new(-tilt.sin(), tilt.cos()));
            let points: Vec<Vec2> =
                [(-4.0, 1.0), (-3.0, 0.0), (-2.0, 0.0), (-1.0, 0.0), (0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (3.0, 0.0), (4.0, 1.0)]
                    .iter()
                    .map(|&(t, h)| t * along + h * across)
                    .collect();
            let curve = BSpline::uniform(3, points).unwrap();
            let reversed = curve.reversed();
            let at = |c: &BSpline| -> Vec<Vec2> { curvature_extrema(&[c.clone()]).iter().map(|&(_, u, _)| c.point(u)).collect() };
            let (forward, mut backward) = (at(&curve), at(&reversed));
            backward.reverse();
            // The peak of each bend and the minimum on the straight part.
            assert_eq!((forward.len(), backward.len()), (3, 3), "tilt {tilt}: {forward:?} {backward:?}");
            // The minimum was 2.08 from the middle, at the near end of the
            // straight part: 4.17 apart untilted, 0.056 tilted by 0.3.
            assert!(forward[1].norm() < 1e-12, "tilt {tilt}: {:?}", forward[1]);
            for (p, q) in forward.iter().zip(&backward) {
                assert!((p - q).norm() < 1e-10, "tilt {tilt}: {p:?} {q:?}");
            }
        }
    }

    /// Where the curvature may jump at a knot (every knot of a quadratic)
    /// both its limits are sampled, so the extrema at the knot are the same
    /// points whichever way the curve runs, each with the curvature of its
    /// own side.
    #[test]
    fn a_curvature_jump_at_a_knot_is_seen_from_both_sides() {
        // A quadratic spiral: legs shrinking by 0.7 and turning by 0.4. The
        // curvature rises to each knot and drops there.
        let mut spiral = vec![Vec2::zeros()];
        for i in 0..4 {
            let (length, angle) = (0.7f64.powi(i), 0.4 * i as f64);
            spiral.push(spiral[i as usize] + length * Vec2::new(angle.cos(), angle.sin()));
        }
        let curve = BSpline::uniform(2, spiral).unwrap();
        let knot = curve.knots[3];
        let found = curvature_extrema(&[curve.clone()]);
        // The peak at the knot's left limit, the dip at its right limit (a
        // sample before the knot when it was sampled once, from the right).
        let kappa = |d: Vec<Vec2>| (d[1].x * d[2].y - d[1].y * d[2].x) / d[1].norm().powi(3);
        let (left, right) = (kappa(curve.left_derivatives(knot, 2)), kappa(curve.derivatives(knot, 2)));
        assert!(left > 1.2 * right, "{left} {right}");
        for (&(s, u, k), limit) in found.iter().zip([left, right]) {
            assert_eq!((s, u), (0, knot), "{found:?}");
            assert!((k - limit).abs() < 1e-12 * limit, "{k} {limit}");
        }
        // An arch bumped unevenly, degree 2 to 5: the same extrema reversed.
        let arch: Vec<Vec2> = (0..15)
            .map(|i| {
                let a = std::f64::consts::PI * i as f64 / 14.0;
                Vec2::new(a.cos(), 0.3 * a.sin() * (1.0 + 0.1 * ((i * 7 % 5) as f64)))
            })
            .collect();
        for degree in 2..=5 {
            let curve = BSpline::uniform(degree, arch.clone()).unwrap();
            let back = curve.reversed();
            let forward: Vec<Vec2> = curvature_extrema(&[curve.clone()]).iter().map(|&(_, u, _)| curve.point(u)).collect();
            let mut backward: Vec<Vec2> = curvature_extrema(&[back.clone()]).iter().map(|&(_, u, _)| back.point(u)).collect();
            backward.reverse();
            assert_eq!(forward.len(), backward.len(), "degree {degree}");
            assert_eq!(fairness(&[curve.clone()]).curvature_extrema, fairness(&[back]).curvature_extrema);
            // Degree 2 was 3.6e-3 apart.
            for (p, q) in forward.iter().zip(&backward) {
                assert!((p - q).norm() < 1e-10, "degree {degree}: {p:?} {q:?}");
            }
        }
    }

    /// A turn is held by the samples within the threshold of its value,
    /// read the same from either end.
    #[test]
    fn a_turn_is_the_stretch_that_holds_it() {
        // The maximum 1.0 at samples 2 and 4, 0.9 between them: within the
        // threshold, one stretch, samples 1 to 5 (0.95 at 1 and 5).
        let values = [0.0, 0.95, 1.0, 0.9, 1.0, 0.95, 0.0];
        assert_eq!(turns(&values, 0.5), vec![2]);
        assert_eq!(turn_stretches(&values, 0.2), vec![(1, 5)]);
        let back: Vec<f64> = values.iter().rev().copied().collect();
        assert_eq!(turn_stretches(&back, 0.2), vec![(1, 5)]);
        // A minimum, held by one sample.
        assert_eq!(turn_stretches(&[1.0, 0.0, 1.0], 0.5), vec![(1, 1)]);
    }

    /// A peak of the curvature on a junction is counted, and found, as on
    /// one curve: a junction belongs to both sections. A corner there
    /// starts the count anew, as an end of the chain does.
    #[test]
    fn a_curvature_peak_on_a_junction_counts() {
        // A Bézier arch, its curvature peaking at the middle, and its two
        // halves (de Casteljau at 0.5): the same curve, joined with G∞.
        let arch: Vec<Vec2> = [(0.0, 0.0), (0.2, 1.0), (0.8, 1.0), (1.0, 0.0)].iter().map(|&(x, y)| Vec2::new(x, y)).collect();
        let mid = |a: Vec2, b: Vec2| 0.5 * (a + b);
        let (q0, q1, q2) = (mid(arch[0], arch[1]), mid(arch[1], arch[2]), mid(arch[2], arch[3]));
        let (r0, r1) = (mid(q0, q1), mid(q1, q2));
        let top = mid(r0, r1);
        let halves = [BSpline::uniform(3, vec![arch[0], q0, r0, top]).unwrap(), BSpline::uniform(3, vec![top, r1, q2, arch[3]]).unwrap()];
        let whole = [BSpline::uniform(3, arch.clone()).unwrap()];
        assert_eq!(fairness(&whole).curvature_extrema, 1);
        assert_eq!(fairness(&halves).curvature_extrema, 1);
        let found = curvature_extrema(&halves);
        assert_eq!(found.len(), 1);
        let (s, u, _) = found[0];
        assert!((halves[s].point(u) - top).norm() < 1e-15, "{found:?}");
        // Listed the other way round: the same.
        let back: Vec<BSpline> = halves.iter().rev().map(BSpline::reversed).collect();
        assert_eq!(fairness(&back).curvature_extrema, 1);
        let (s, u, _) = curvature_extrema(&back)[0];
        assert!((back[s].point(u) - top).norm() < 1e-15);
        // The second half turned about the junction by a degree: a corner,
        // where neither side's curvature runs on to a peak.
        let (sin, cos) = 1f64.to_radians().sin_cos();
        let turn = |p: Vec2| top + Vec2::new(cos * (p - top).x - sin * (p - top).y, sin * (p - top).x + cos * (p - top).y);
        let kinked = [halves[0].clone(), BSpline { control_points: halves[1].control_points.iter().map(|&p| turn(p)).collect(), ..halves[1].clone() }];
        assert!(junctions(&kinked)[0].tangent_angle > 1e-3);
        assert_eq!(fairness(&kinked).curvature_extrema, 0);
        assert!(curvature_extrema(&kinked).is_empty());
    }

    /// Beside a thin trailing edge a point of one side can be nearer to the
    /// other side's curve. Its foot is then taken where it keeps the points'
    /// order along the chain, on its own side, and the stretch between it and
    /// its neighbour's foot is short: a chain that runs forward everywhere
    /// does not run back. Measured between nearest points in the chain's
    /// order, that stretch ran round the whole nose, and the chain ran back
    /// by nearly its whole length.
    #[test]
    fn a_point_nearer_the_other_side_keeps_its_place_along_the_chain() {
        let upper = BSpline::uniform(1, vec![Vec2::new(1.0, 1e-4), Vec2::new(0.0, 0.0)]).unwrap();
        let lower = BSpline::uniform(1, vec![Vec2::new(0.0, 0.0), Vec2::new(1.0, -1e-4)]).unwrap();
        let curves = [upper, lower];
        let points = [
            Vec2::new(1.0, 1e-4),
            Vec2::new(0.5, 5e-5),
            Vec2::new(0.0, 0.0),
            Vec2::new(0.5, -5e-5),
            Vec2::new(0.9, -9e-5),
            // Above its own side, nearer the upper one.
            Vec2::new(0.99, 2e-5),
            Vec2::new(1.0, -1e-4),
        ];
        let nearest = project(&points[5..6], &curves[0])[0].1;
        assert!(nearest < project(&points[5..6], &curves[1])[0].1, "nearer the upper side");
        let feet = ordered_feet(&points, &curves);
        assert_eq!(feet.iter().map(|f| f.0).collect::<Vec<_>>(), [0, 0, 0, 1, 1, 1, 1]);
        let (s, u) = feet[5];
        assert!((curves[s].point(u).x - 0.99).abs() < 1e-6, "{u}");
        assert_eq!(run_back(&points, &curves), None);
        // A loop between two points is found, at the first of the two.
        let looped = BSpline::uniform(3, vec![Vec2::new(0.0, 0.0), Vec2::new(2.0, 1.0), Vec2::new(-1.0, 1.0), Vec2::new(1.0, 0.0)]).unwrap();
        let ends = [Vec2::new(0.0, 0.0), Vec2::new(1.0, 0.0)];
        let (i, back) = run_back(&ends, &[looped]).expect("it runs back");
        assert!(i == 0 && back > 0.1, "{i} {back}");
    }

    /// The nearest point of a stretch of a chain is the nearest of all of
    /// it, not beside the nearest sample alone: a leg run so fast that its
    /// samples lie farther from the point than those of the leg back above
    /// it, which is ten times as far. Outside the stretch nothing is taken.
    #[test]
    fn the_nearest_point_of_a_stretch_is_found() {
        let there = BSpline::uniform(1, vec![Vec2::new(0.0, 0.0), Vec2::new(3.2, 0.0)]).unwrap();
        let back = BSpline::uniform(1, vec![Vec2::new(3.2, 0.0), Vec2::new(3.2, 0.011), Vec2::new(1.5, 0.011)]).unwrap();
        let curves = [there, back];
        let q = Vec2::new(1.625, 0.001);
        let (s, u) = nearest_between(q, &curves, (0, 0.1), (1, 0.99));
        assert!(s == 0 && (curves[0].point(u) - Vec2::new(1.625, 0.0)).norm() < 1e-12, "{s} {u}");
        let (s, u) = nearest_between(q, &curves, (1, 0.2), (1, 1.0));
        assert!(s == 1 && (curves[1].point(u) - Vec2::new(1.625, 0.011)).norm() < 1e-12, "{s} {u}");
        // Cut short of the nearest point, the stretch's own end.
        assert_eq!(nearest_between(q, &curves, (0, 0.1), (0, 0.5)), (0, 0.5));
        assert_eq!(nearest_between(q, &curves, (0, 0.6), (0, 0.6)), (0, 0.6));
    }

    /// The roughness is the integral it names also where the curve nearly
    /// stops and its curvature peaks far inside a span: the cubic
    /// `x = u², y = u³ + εu`, `u` from -1 to 1, slows to `2ε` at `u = 0`,
    /// where `κ` is `2/ε²`. Against a sum of 8-point rules on pieces that
    /// halve towards the peak, 64 pieces between each two halvings; one
    /// rule over the span, as the roughness was taken, is off by orders of
    /// magnitude.
    #[test]
    fn the_roughness_is_its_integral_at_a_narrow_peak() {
        let (nodes, weights) = gauss_legendre(8);
        for epsilon in [1e-1, 1e-2, 1e-3] {
            let points = [(1.0, -1.0 - epsilon), (-1.0 / 3.0, 1.0 - epsilon / 3.0), (-1.0 / 3.0, -1.0 + epsilon / 3.0), (1.0, 1.0 + epsilon)];
            let cubic = BSpline::uniform(3, points.iter().map(|&(x, y)| Vec2::new(x, y)).collect()).unwrap();
            let integrand = |u: f64| {
                let (_, slope) = cubic.curvature_and_slope(u);
                slope * slope * cubic.derivative(u, 1).norm()
            };
            let mut reference = 0.0;
            for k in 1..=45 {
                let (near, far) = (0.5f64.powi(k + 1), 0.5f64.powi(k));
                for side in [-1.0, 1.0] {
                    for i in 0..64 {
                        let (a, b) = (near + (far - near) * i as f64 / 64.0, near + (far - near) * (i + 1) as f64 / 64.0);
                        reference += on_interval(&nodes, &weights, 0.5 + side * a, 0.5 + side * b).map(|(u, w)| w.abs() * integrand(u)).sum::<f64>();
                    }
                }
            }
            let exact = roughness(&cubic);
            assert!((exact - reference).abs() <= 1e-8 * reference, "ε {epsilon}: {exact:e} against {reference:e}");
            assert_eq!(fairness(&[cubic.clone()]).roughness, exact);
            let one_rule: f64 = on_interval(&nodes, &weights, 0.0, 1.0).map(|(u, w)| w * integrand(u)).sum();
            if epsilon <= 1e-2 {
                assert!(one_rule < 1e-2 * reference, "ε {epsilon}: one rule {one_rule:e}, {reference:e}");
            }
            // Listed the other way round, the same.
            let back = cubic.reversed();
            assert!((roughness(&back) - exact).abs() <= 1e-9 * exact);
        }
        // A curve that is no number has none that is a number.
        assert!(roughness(&BSpline::uniform(5, vec![Vec2::repeat(f64::NAN); 9]).unwrap()).is_nan());
    }

    /// On a straight curve `dκ/ds` is rounding alone, which no halving
    /// takes more closely than it is: the roughness is that rounding, taken
    /// with no halving at all, as one rule a span took it. Until the
    /// rounding of the integrand ended it, the halving went on to its
    /// 10,000, and the report of a fit with a straight section took about
    /// a second where it takes milliseconds: an inclined line of 6 control
    /// points, evenly spaced, and one of degree 5 whose 10 control points
    /// crowd towards one end, as a fitted straight section's do.
    #[test]
    fn a_straight_curve_s_roughness_is_its_rounding_at_once() {
        let even = BSpline::uniform(3, (0..6).map(|i| Vec2::new(i as f64 / 5.0, 0.3 * i as f64)).collect()).unwrap();
        let crowded = BSpline::uniform(5, (0..10).map(|i| (i as f64 / 9.0 * std::f64::consts::FRAC_PI_2).sin()).map(|x| Vec2::new(1.0 - x, 0.1 * (1.0 - x))).collect()).unwrap();
        for (name, line) in [("even", even), ("crowded", crowded)] {
            let (value, halvings) = roughness_and_halvings(&line);
            assert!(value < 1e-18 && halvings == 0, "{name}: {value:e} after {halvings} halvings");
            assert_eq!(roughness_and_halvings(&line.reversed()).1, 0, "{name} listed the other way round");
        }
    }

    #[test]
    fn projects_onto_a_line() {
        let line = BSpline::uniform(3, (0..6).map(|i| Vec2::new(i as f64 / 5.0, 0.0)).collect()).unwrap();
        let feet = project(&[Vec2::new(0.3, 0.2), Vec2::new(1.5, -1.0)], &line);
        assert!((line.point(feet[0].0) - Vec2::new(0.3, 0.0)).norm() < 1e-12);
        assert!((feet[0].1 - 0.2).abs() < 1e-12);
        assert_eq!(feet[1].0, 1.0);
        assert!((feet[1].1 - (0.25f64 + 1.0).sqrt()).abs() < 1e-12);
    }

    /// A sharp nose, a cubic that nearly stops at `u0`, between two of the
    /// curvature's samples: `(εd - d³, d²)` with `d = u - u0`, its
    /// curvature `2/ε²` at `u0` and half of that within some `ε/2`.
    fn sharp_nose(epsilon: f64, u0: f64) -> BSpline {
        // The power coefficients of x and y, then the Bezier points.
        let x = [u0.powi(3) - epsilon * u0, epsilon - 3.0 * u0 * u0, 3.0 * u0, -1.0];
        let y = [u0 * u0, -2.0 * u0, 1.0, 0.0];
        let bezier = |a: [f64; 4]| [a[0], a[0] + a[1] / 3.0, a[0] + 2.0 * a[1] / 3.0 + a[2] / 3.0, a[0] + a[1] + a[2] + a[3]];
        let (bx, by) = (bezier(x), bezier(y));
        BSpline::uniform(3, (0..4).map(|i| Vec2::new(bx[i], by[i])).collect()).unwrap()
    }

    /// The largest `|κ|` and `|dκ/ds|` of a curve on a dense grid, finest
    /// around `u0`.
    fn densely(curve: &BSpline, u0: f64) -> (f64, f64) {
        let coarse = (0..=64_000).map(|i| i as f64 / 64_000.0);
        let fine = (0..=400_000).map(|i| u0 + (i as f64 / 400_000.0 - 0.5) * 4e-4);
        coarse.chain(fine).map(|u| curve.curvature_and_slope(u)).fold((0.0, 0.0), |(k, s), (a, b)| (k.max(a.abs()), s.max(b.abs())))
    }

    /// A curvature peak narrower than a step of the samples is measured to
    /// its top, and its slope's peaks too: the largest sample was taken,
    /// 1.8e2 where 2.0e10 is true. The peak is an extremum where it is.
    #[test]
    fn a_curvature_peak_between_two_samples_is_measured_to_its_top() {
        let u0 = 0.5 + 0.3 / 64.0;
        let curve = sharp_nose(1e-5, u0);
        let (kappa, slope) = densely(&curve, u0);
        assert!((kappa - 2e10).abs() < 1e-3 * kappa, "{kappa:e}");
        for c in [curve.clone(), curve.reversed()] {
            let f = fairness(std::slice::from_ref(&c));
            assert!((f.max_curvature - kappa).abs() <= 1e-6 * kappa, "{:e} {kappa:e}", f.max_curvature);
            assert!((f.max_curvature_slope - slope).abs() <= 1e-6 * slope, "{:e} {slope:e}", f.max_curvature_slope);
        }
        let at: Vec<Vec2> = curvature_extrema(&[curve.clone()]).iter().map(|&(_, u, _)| curve.point(u)).collect();
        assert!(at.iter().any(|p| (p - curve.point(u0)).norm() < 1e-12), "{at:?}");
    }

    /// A knot span a few roundings of the parameter long, as free knots
    /// may leave one, is measured too: the peaks in it are refined as far
    /// as its parameters allow, and the measuring ends.
    #[test]
    fn a_knot_span_of_a_few_roundings_is_measured() {
        let points: Vec<Vec2> = (0..8).map(|i| i as f64 / 7.0).map(|t| Vec2::new(t, 0.1 * (9.0 * t).sin() + 0.3 * t * t)).collect();
        for gap in [1e-9, 1e-12, 1e-14] {
            let curve = BSpline::new(3, crate::clamped_knots(3, &[0.3, 0.5, 0.5 + gap, 0.7]), points.clone()).unwrap();
            for c in [curve.clone(), curve.reversed()] {
                let f = fairness(std::slice::from_ref(&c));
                let sampled = curvature_grid(&c, 64).iter().map(|&x| curvature_at(&c, x).abs()).fold(0.0, f64::max);
                assert!(f.max_curvature.is_finite() && f.max_curvature >= sampled, "{gap:e}: {f:?}");
                assert!(f.max_curvature_slope.is_finite() && f.roughness.is_finite(), "{gap:e}: {f:?}");
            }
        }
    }

    /// The distance of a point to the nearest of `samples` points evenly
    /// spaced in every knot span: an upper bound of its true distance.
    fn sampled_distance(curve: &BSpline, q: Vec2, samples: usize) -> f64 {
        span_grid(curve, samples).iter().map(|&u| (curve.point(u) - q).norm()).fold(f64::INFINITY, f64::min)
    }

    /// Beside an end where the curve first runs away from a point and then
    /// back past it, the nearest point is where it passes: the search
    /// stopped at the end, 3.0e-4 away, where 7.9e-7 is true.
    #[test]
    fn the_nearest_point_beside_an_end_is_found() {
        let points = [(0.0, 0.0), (-0.001, 0.0), (0.3, 0.0), (1.0, 0.1)].map(|(x, y)| Vec2::new(x, y));
        let curve = BSpline::uniform(3, points.to_vec()).unwrap();
        let q = Vec2::new(0.0003, 0.0);
        // 200,000 samples a span are 1.7e-7 apart there: within 1e-9 of
        // the distance.
        let sampled = sampled_distance(&curve, q, 200_000);
        let found: Vec<f64> = [curve.clone(), curve.reversed()]
            .iter()
            .map(|curve| {
                let (u, distance) = project(&[q], curve)[0];
                assert!(distance <= sampled && sampled - distance < 1e-9, "{distance:e} {sampled:e}");
                assert!(((curve.point(u) - q).norm() - distance).abs() < 1e-18);
                distance
            })
            .collect();
        // The same point, whichever end the curve runs from.
        assert!((found[0] - found[1]).abs() <= 1e-12 * found[0], "{found:?}");
    }

    /// At a corner of a polyline (degree 1) the nearest point may be on
    /// either side: it was searched only on the side the tangent after the
    /// corner pointed to, 0.01 away, where the other side is 0.004 away.
    #[test]
    fn the_nearest_point_beside_a_corner_is_found() {
        let corner = BSpline::uniform(1, vec![Vec2::new(0.0, 0.0), Vec2::new(1.0, 0.0), Vec2::new(1.0, 1.0)]).unwrap();
        let (u, distance) = project(&[Vec2::new(0.99, 0.004)], &corner)[0];
        assert!((distance - 0.004).abs() < 1e-15, "{distance}");
        assert!((corner.point(u) - Vec2::new(0.99, 0.0)).norm() < 1e-15);
        // On the other side, and across the corner from outside.
        let (_, distance) = project(&[Vec2::new(0.996, 0.01)], &corner)[0];
        assert!((distance - 0.004).abs() < 1e-15, "{distance}");
        let (u, distance) = project(&[Vec2::new(1.003, -0.004)], &corner)[0];
        assert!((distance - 0.005).abs() < 1e-15 && u == 0.5, "{u} {distance}");
    }

    /// Where a curve jumps at a knot (one of multiplicity p + 1) the
    /// nearest point may be the end of the span before it, which the curve
    /// runs into and no sample is. The search closed the piece that ends
    /// there as if that end were a candidate: beside the end (1, 0) of
    /// these curves' first span the point (1.001, 0) was at the distance
    /// of the last sample before the jump, 3.2e-2 at degree 1 and 3.1e-2
    /// at degree 3, where 1e-3 is true. Reversed, the end is the sample at
    /// the knot.
    #[test]
    fn the_nearest_point_beside_a_jump_is_found() {
        let points = |p: &[(f64, f64)]| p.iter().map(|&(x, y)| Vec2::new(x, y)).collect::<Vec<_>>();
        let polyline = BSpline::new(1, vec![0.0, 0.0, 0.5, 0.5, 1.0, 1.0], points(&[(0.0, 0.0), (1.0, 0.0), (5.0, 5.0), (6.0, 5.0)])).unwrap();
        let knots = [0.0, 0.5, 1.0].iter().flat_map(|&t| [t; 4]).collect();
        let cubic = BSpline::new(3, knots, points(&[(0.0, 0.0), (0.3, 0.1), (0.7, 0.1), (1.0, 0.0), (5.0, 5.0), (5.3, 5.1), (5.7, 5.1), (6.0, 5.0)])).unwrap();
        let q = Vec2::new(1.001, 0.0);
        let mut found = Vec::new();
        for curve in [polyline, cubic] {
            assert_eq!(curve.point(0.5), Vec2::new(5.0, 5.0));
            for c in [curve.clone(), curve.reversed()] {
                let (u, distance) = project(&[q], &c)[0];
                found.push((c.degree, u, distance, (c.point(u) - q).norm()));
            }
        }
        // Each the distance of the point at the parameter found.
        let right = |&(_, _, distance, at): &(usize, f64, f64, f64)| (distance - 0.001).abs() < 1e-15 && (at - distance).abs() <= 1e-15;
        assert!(found.iter().all(right), "{found:?}");
    }

    /// Beside a sharp nose between two samples the distance has a minimum
    /// on either side of the nose within one piece, and a search that
    /// followed the slope from one start found one of them: for 56 to 60
    /// of the 155 points here, each way along each nose, the farther, up
    /// to 19 times as far. Points in and around the loop of a nose that
    /// turns back on itself, and in and around a nose that does not, both
    /// ways along the curve, against a sampling of the nose 1e-7 apart in
    /// the parameter.
    #[test]
    fn the_nearest_point_beside_a_sharp_nose_is_found() {
        let u0 = 0.5 + 0.3 / 32.0;
        for epsilon in [1e-4, -1e-4] {
            let curve = sharp_nose(epsilon, u0);
            let mut points = Vec::new();
            // Between the nose's two sides at a height and beyond them:
            // the sides are (±(εd - d³), d²).
            for i in 1..=15 {
                let side = curve.point(u0 + 0.01 * i as f64 / 16.0);
                for share in [-2.0, -1.2, -0.95, -0.7, -0.3, 0.0, 0.1, 0.5, 0.9, 1.5] {
                    points.push(Vec2::new(share * side.x, side.y));
                }
            }
            // Below and beside its tip.
            points.extend([(0.0, -1e-6), (0.0, -1e-4), (1e-6, -1e-5), (-1e-6, 2e-8), (3e-7, 1e-9)].map(|(x, y)| Vec2::new(x, y)));
            let fine = (0..=400_000).map(|i| u0 + (i as f64 / 400_000.0 - 0.5) * 0.04);
            let grid: Vec<f64> = (0..=64_000).map(|i| i as f64 / 64_000.0).chain(fine).collect();
            let on = curve.points(&grid);
            for c in [curve.clone(), curve.reversed()] {
                for (q, (u, distance)) in points.iter().zip(project(&points, &c)) {
                    let sampled = on.iter().map(|p| (p - q).norm()).fold(f64::INFINITY, f64::min);
                    assert!(distance <= sampled + 1e-15, "{epsilon:e} {q:?}: {distance:e} {sampled:e}");
                    assert!(((c.point(u) - q).norm() - distance).abs() <= 1e-15, "{q:?}");
                }
            }
        }
    }

    /// A point about as far from much of a curve as from its nearest
    /// point, at the centre of a circle of 64 cubic spans, is measured, and
    /// the search ends.
    #[test]
    fn a_point_at_a_centre_of_the_curvature_is_measured() {
        let circle: Vec<Vec2> = (0..67).map(|i| i as f64 * std::f64::consts::TAU / 64.0).map(|t| Vec2::new(t.cos(), t.sin())).collect();
        let curve = BSpline::uniform(3, circle).unwrap();
        let points = [(0.0, 0.0), (1e-9, 0.0), (1e-3, -2e-3)].map(|(x, y)| Vec2::new(x, y));
        for (q, (u, distance)) in points.iter().zip(project(&points, &curve)) {
            let sampled = sampled_distance(&curve, *q, 20_000);
            assert!(distance <= sampled + 1e-15, "{q:?}: {distance:e} {sampled:e}");
            assert!(((curve.point(u) - q).norm() - distance).abs() <= 1e-15, "{q:?}");
        }
    }

    /// The distance found is the true one to within the rounding, never
    /// more than that of the nearest of a dense sampling of the curve, for
    /// curves of every degree, fast and slow ones, points on the curve,
    /// near it and far from it, and points as near to two places of it as
    /// to one.
    #[test]
    fn the_nearest_point_is_never_farther_than_a_dense_sampling() {
        let nose: Vec<Vec2> = [(1.0, 0.0), (0.6, 0.08), (0.2, 0.07), (0.01, 0.02), (0.0, 0.0), (0.01, -0.02), (0.3, -0.05), (0.7, -0.03), (1.0, 0.0)]
            .iter()
            .map(|&(x, y)| Vec2::new(x, y))
            .collect();
        let hook = [(0.0, 0.0), (-0.001, 0.0), (0.3, 0.0), (1.0, 0.1)].map(|(x, y)| Vec2::new(x, y)).to_vec();
        let mut curves = Vec::new();
        for degree in 1..=5 {
            curves.push(BSpline::uniform(degree, nose.clone()).unwrap());
        }
        curves.push(BSpline::uniform(3, hook).unwrap());
        // Uneven knots: one span short, one long.
        curves.push(BSpline::new(3, crate::clamped_knots(3, &[0.02, 0.05, 0.6, 0.62, 0.9]), nose.clone()).unwrap());
        let mut seed = 7u64;
        let mut random = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        for curve in &curves {
            let mut points: Vec<Vec2> = Vec::new();
            for _ in 0..60 {
                let on = curve.point(random());
                let spread = [0.0, 1e-6, 1e-3, 0.05, 0.5][points.len() % 5];
                points.push(on + Vec2::new(random() - 0.5, random() - 0.5) * spread);
            }
            // Between the two sides, and inside the nose.
            points.extend([(0.5, 0.0), (0.005, 0.0), (0.02, 0.0), (1.2, 0.0)].map(|(x, y)| Vec2::new(x, y)));
            for (q, (u, distance)) in points.iter().zip(project(&points, curve)) {
                let sampled = sampled_distance(curve, *q, 20_000);
                assert!(distance <= sampled + 1e-15, "degree {}: {q:?} {distance:e} {sampled:e}", curve.degree);
                assert!(((curve.point(u) - q).norm() - distance).abs() <= 1e-15, "{q:?}");
            }
        }
    }

    #[test]
    fn counts_turns() {
        assert_eq!(count_turns(&[0.0, 1.0, 0.0, 1.0, 0.0], 0.5), 3);
        assert_eq!(count_turns(&[0.0, 0.1, 0.0], 0.5), 0);
        // Each at the value it turns from.
        assert_eq!(turns(&[0.0, 1.0, 0.9, 1.2, 0.0, 0.2, 1.0], 0.5), vec![3, 4]);
    }

    /// The slope of the curvature jumps at every knot of a cubic. The larger
    /// of a knot's two limits is seen whichever way the curve runs: here
    /// 1.98149 before a knot, 1.93012 while that knot was sampled from its
    /// right alone.
    #[test]
    fn a_jump_of_the_curvature_slope_at_a_knot_is_seen_from_both_sides() {
        let points = [0.5, 1.5, 1.8, 0.4, 0.6, 1.2].iter().enumerate().map(|(i, &y)| Vec2::new(i as f64, y)).collect();
        let curve = BSpline::uniform(3, points).unwrap();
        let back = curve.reversed();
        let limit = |u: f64| {
            let d = curve.left_derivatives(u, 3);
            curvature_and_slope(d[1], d[2], d[3]).1.abs()
        };
        let largest = curve.knots[4..6].iter().map(|&u| limit(u)).fold(0.0, f64::max);
        let (one, other) = (fairness(&[curve.clone()]).max_curvature_slope, fairness(&[back]).max_curvature_slope);
        assert!((one - largest).abs() < 1e-9 && (other - largest).abs() < 1e-9, "{one} {other} {largest}");
    }

    /// A curve that is no number has no largest curvature and no largest
    /// slope of it: neither is minus infinity or 0, which would sort
    /// before every good fit.
    #[test]
    fn a_curve_that_is_no_number_has_no_largest_curvature() {
        let diverged = BSpline::uniform(5, vec![Vec2::new(f64::NAN, f64::NAN); 8]).unwrap();
        for curves in [vec![diverged.clone()], vec![diverged.clone(), diverged]] {
            let f = fairness(&curves);
            assert!(f.max_curvature.is_nan() && f.max_curvature_slope.is_nan() && f.roughness.is_nan(), "{f:?}");
            assert_eq!((f.curvature_extrema, curvature_inflections(&curves).len()), (0, 0));
            assert!(crate::airfoil::leading_edge_radius(&curves).is_nan(), "{}", crate::airfoil::leading_edge_radius(&curves));
        }
        // Of a straight line both are 0.
        let line = BSpline::uniform(2, vec![Vec2::zeros(), Vec2::new(1.0, 0.0), Vec2::new(2.0, 0.0)]).unwrap();
        let f = fairness(&[line]);
        assert_eq!((f.max_curvature, f.max_curvature_slope), (0.0, 0.0));
    }

    /// The curve of degree `p` with the power series `a` (of `p + 1` terms)
    /// around `at` in `[0, 1]`, on one knot span; `after` another with
    /// degree `p` knots at 0.5 between the two, the series then in the
    /// second span's share.
    fn from_series(a: &[Vec2], at: f64, after: bool) -> BSpline {
        let p = a.len() - 1;
        let choose = |n: usize, k: usize| (0..k).fold(1.0, |b, i| b * (n - i) as f64 / (i + 1) as f64);
        let power = |k: usize| -> Vec2 { (k..=p).map(|n| a[n] * (choose(n, k) * (-at).powi((n - k) as i32))).sum() };
        let points: Vec<Vec2> = (0..=p).map(|i| (0..=i).map(|k| power(k) * (choose(i, k) / choose(p, k))).sum()).collect();
        if !after {
            return BSpline::uniform(p, points).unwrap();
        }
        let first = (1..=p).rev().map(|i| i as f64).map(|i| points[0] - (points[1] - points[0]) * i + Vec2::new(0.0, 0.05 * i * i));
        BSpline::new(p, crate::clamped_knots(p, &vec![0.5; p]), first.chain(points.iter().copied()).collect()).unwrap()
    }

    /// The largest curvature and the largest slope of it are the curve's,
    /// and its extrema are all counted, wherever the curve almost stops:
    /// beside a knot of multiplicity `p`, inside a span or beside the end,
    /// also where the samples beside the spike show no peak of their own.
    /// Of these 60 curves of degree 3 to 7, eight had a largest curvature
    /// measured too small while only the samples' peaks were refined, one
    /// of them by a factor of 2.9e9.
    #[test]
    fn the_largest_curvature_is_the_curve_s_and_not_the_samples() {
        let mut seed = 12345u64;
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 11) as f64 / (1u64 << 52) as f64 - 1.0
        };
        for case in 0..60 {
            let p = 3 + case % 5;
            let slow = 10f64.powf(-1.0 - 2.5 * random().abs());
            let at = [0.004 * random().abs(), 0.5 + 0.4 * random(), 1.0 - 0.01 * random().abs()][case % 3];
            let mut series = vec![Vec2::new(random(), random()), Vec2::new(random(), random()) * slow];
            series.extend((2..=p).map(|_| Vec2::new(random(), random())));
            let curve = from_series(&series, at, true);
            // Densely: evenly, and ever closer to where it almost stops.
            let mut dense: Vec<f64> = (0..=20_000).map(|i| i as f64 / 20_000.0).collect();
            let centre = 0.5 + at / 2.0;
            for i in 0..=20_000 {
                let near = 1e-9 * 10f64.powf(9.0 * i as f64 / 20_000.0);
                dense.extend([centre - near, centre + near, centre + slow * (i as f64 / 5_000.0 - 2.0)]);
            }
            dense.retain(|u| (0.0..=1.0).contains(u));
            dense.sort_by(f64::total_cmp);
            let (kappa, slope): (Vec<f64>, Vec<f64>) = dense.iter().map(|&u| curve.curvature_and_slope(u)).unzip();
            let largest = |v: &[f64]| v.iter().map(|x| x.abs()).fold(0.0, f64::max);
            for c in [curve.clone(), curve.reversed()] {
                let f = fairness(std::slice::from_ref(&c));
                for (found, seen) in [(f.max_curvature, largest(&kappa)), (f.max_curvature_slope, largest(&slope))] {
                    assert!(found >= seen * (1.0 - 1e-7) && found <= seen * 1.05, "{case}: {found:e}, densely {seen:e}");
                }
                assert_eq!(f.curvature_extrema, count_turns(&kappa, 1e-5 * f.max_curvature), "{case}");
            }
        }
    }

    /// Where a curve stops its measures are their limits there. At a cusp,
    /// `(d², d³)`, they are infinite, and it is the one extremum of the
    /// curvature; `(d², d⁴)`, which turns back along a parabola, keeps the
    /// parabola's curvature of 2, with the other sign on the way back, so
    /// inside the curve it turns twice around one inflection and at an end
    /// not at all; a straight line that slows to a stop has none. On the
    /// samples a cusp gave whatever number was found beside it.
    #[test]
    fn a_curve_that_stops_has_its_limits_there() {
        let series = |last: usize, y: f64| -> Vec<Vec2> {
            let mut a = vec![Vec2::zeros(); last + 1];
            a[2].x = 1.0;
            a[last].y = y;
            a
        };
        for at in [0.0, 0.3, 0.5, 0.7731, 1.0] {
            let cusp = from_series(&series(3, 1.0), at, false);
            for c in [cusp.clone(), cusp.reversed()] {
                let f = fairness(std::slice::from_ref(&c));
                assert_eq!((f.max_curvature, f.max_curvature_slope, f.roughness), (f64::INFINITY, f64::INFINITY, f64::INFINITY), "{at}");
                // At an end of the chain it is no extremum.
                assert_eq!((f.curvature_extrema, curvature_inflections(&[c]).len()), (usize::from(at > 0.0 && at < 1.0), 0), "{at}");
            }
            // Near a stop the curvature's slope is lost in its rounding, and
            // the many pieces there are one place to look.
            let turning = from_series(&series(4, 1.0), at, false);
            for measure in [Measure::Speed, Measure::Curvature, Measure::Slope] {
                assert!(extrema(&turning, measure).len() < 20, "{at}");
            }
            let inside = usize::from(at > 0.0 && at < 1.0);
            for c in [turning.clone(), turning.reversed()] {
                let back = fairness(std::slice::from_ref(&c));
                assert!((back.max_curvature - 2.0).abs() < 1e-5 && back.max_curvature_slope < 4.0 && back.roughness < 5.0, "{at}: {back:?}");
                assert_eq!((back.curvature_extrema, curvature_inflections(&[c]).len()), (2 * inside, inside), "{at}");
            }
            let line = fairness(&[from_series(&series(3, 0.0), at, false)]);
            assert_eq!((line.max_curvature, line.max_curvature_slope, line.curvature_extrema), (0.0, 0.0, 0), "{at}");
        }
    }

    /// Where a curve stops with a curvature that is neither zero nor
    /// infinite, how the curvature departs from it decides the slope and the
    /// roughness: beside a stop of `(dᵐ, d²ᵐ + dʲ⁺²ᵐ)` the curvature departs
    /// as `dʲ`, so its slope has no bound for `j < m` and the roughness none
    /// for `2j <= m`. The parabola itself, at whatever speed it is run, has
    /// both bounded. The stops with `m = 3` are at an end of the curve, where
    /// three control points coincide: inside a span the place where the
    /// speed is least is known too roughly to tell `m = 3` from 2.
    #[test]
    fn a_curvature_that_departs_too_fast_from_its_limit_at_a_stop_has_no_bounded_slope() {
        let v = Vec2::new;
        let stops = |m: usize, last: usize| {
            let mut a = vec![Vec2::zeros(); last + 1];
            (a[m].x, a[2 * m].y) = (1.0, 1.0);
            a[last].y = 1.0;
            a
        };
        // x = d² + d³ and y = x².
        let parabola = vec![v(0.0, 0.0), v(0.0, 0.0), v(1.0, 0.0), v(1.0, 0.0), v(0.0, 1.0), v(0.0, 2.0), v(0.0, 1.0)];
        let (anywhere, at_an_end) = ([0.0, 0.3, 0.5, 0.7731, 1.0], [0.0]);
        for (series, places, slope, roughness) in [
            (stops(2, 5), &anywhere[..], false, false),
            (stops(2, 6), &anywhere, true, true),
            (stops(3, 7), &at_an_end, false, false),
            (stops(3, 8), &at_an_end, false, true),
            (stops(3, 9), &at_an_end, true, true),
            (parabola, &anywhere, true, true),
        ] {
            for &at in places {
                let curve = from_series(&series, at, false);
                for c in [curve.clone(), curve.reversed()] {
                    let f = fairness(&[c]);
                    let bounded = (f.max_curvature.is_finite(), f.max_curvature_slope.is_finite(), f.roughness.is_finite());
                    assert_eq!(bounded, (true, slope, roughness), "{series:?} at {at}: {f:?}");
                }
            }
        }
    }

    /// A curve far slower at one place than elsewhere on its knot span is
    /// known far better there than the largest numbers of the span say:
    /// neither a nearly straight curve, whose curvature elsewhere is about
    /// its rounding, nor one far from the origin that is slow beside a knot
    /// has its peaks taken for rounding. With one bound for all the
    /// coefficients of a piece they were: a largest curvature of 6.6 where
    /// 200 is reached, and a largest slope of 4.9e11 where 5.7e11 is.
    #[test]
    fn a_curve_far_slower_at_one_place_is_known_there() {
        let v = Vec2::new;
        let straight = from_series(&[v(0.3, 0.1), v(1e-6, 0.0), v(0.0, 1e-10), v(1.0, 3e-11), v(0.2, 7e-11)], 0.4131, false);
        let far = from_series(&[v(1e4, 0.0), v(0.0, 1.6e-3), v(1.1, 0.0)], -2e-4, true);
        for (curve, slow) in [(straight, 0.4131), (far, 0.5)] {
            // Ever closer to the slow place, from both sides.
            let near = (0..=40_000).map(|i| 0.4 * 10f64.powf(-9.0 * i as f64 / 40_000.0)).flat_map(|h| [slow - h, slow + h]);
            let (kappa, slope) = near.map(|u| curve.curvature_and_slope(u)).fold((0.0f64, 0.0f64), |(k, s), (a, b)| (k.max(a.abs()), s.max(b.abs())));
            for c in [curve.clone(), curve.reversed()] {
                let f = fairness(&[c]);
                assert!((f.max_curvature / kappa - 1.0).abs() < 1e-2 && (f.max_curvature_slope / slope - 1.0).abs() < 1e-2, "{f:?} {kappa:e} {slope:e}");
            }
        }
    }
}
