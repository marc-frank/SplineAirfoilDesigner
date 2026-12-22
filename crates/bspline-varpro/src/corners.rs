//! Corners of a point sequence, read from the points alone.
//!
//! A corner is a point where the points turn far more than at the points
//! beside it. Two sections joined there with G0 follow it, where one smooth
//! curve squeezes the turn into a curvature spike. [`split_at_corners`] cuts
//! any ordered points into such sections. A section between two corners can
//! have very few points; [`smoothest_through`] gives the points a fit of it
//! needs.

use crate::airfoil::{outline_size, precision_floor, ROUNDING};
use crate::chain::{largest_extent, one_point};
use crate::Vec2;

/// A corner in the data: the points turn at one point far more than at the
/// points beside it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner {
    /// Index of the point.
    pub index: usize,
    /// How far the points turn there, in degrees.
    pub turn: f64,
    /// Its neighbours are too far apart to tell a corner from a tight bend.
    pub sparse: bool,
}

/// The points turn at least this much at a corner (degrees)...
pub const CORNER_TURN: f64 = 20.0;
/// ...and this many times as much as at either neighbour.
pub const CORNER_RATIO: f64 = 6.0;
/// Neighbours farther from the point than this (as a fraction of the size
/// of the points, [`outline_size`]: their chord, which does not change when
/// they are turned, or the largest extent of points without one) are too
/// sparse to tell a corner from a rounded bend, unless the corner is
/// sharp...
pub const SPARSE_CORNER_SPACING: f64 = 0.01;
/// ...its sides, extended, meet within this many point spacings of it.
/// Round noses sampled sparsely enough to pass the turn test meet 1.3 or
/// more spacings ahead of the nose point; sharp noses and cut-off noses in
/// a 12,407-file airfoil library meet within 0.5.
pub const SHARP_CORNER_MEET: f64 = 0.5;

/// The corners of ordered points (not within two points of the ends: a
/// corner is read from two points on each side), before any fit. A point
/// written several times in a row is one point, whose index is that of its
/// first copy (as in [`farthest_place`]): the step between two copies has
/// no direction to read a turn from.
///
/// Rounded coordinates count for what they can show: the turn at a point
/// less what rounding alone can make of it, against the turns beside it
/// plus the same. The thresholds were chosen on 1,724 airfoils: at a
/// corner, a smooth curve through it peaks in curvature 5 to 200 times
/// higher than two sections joined there with G0. Of 12,407 airfoil files
/// 1,010 have a clear corner: at the nose in all but one airfoil, which has
/// a ridge on its lower side.
///
/// `decimals` are the places the coordinates were rounded to; without them
/// they are read from the points ([`precision_floor`]), which points turned
/// or scaled after they were rounded no longer show.
pub fn corners(points: &[Vec2], decimals: Option<i32>) -> Vec<Corner> {
    let first_copies: Vec<usize> = (0..points.len()).filter(|&i| i == 0 || points[i] != points[i - 1]).collect();
    let points: Vec<Vec2> = first_copies.iter().map(|&i| points[i]).collect();
    let n = points.len();
    if n < 7 {
        return vec![];
    }
    let size = outline_size(&points);
    let floor = precision_floor(&points, decimals);
    let turn = |i: usize| {
        let (u, v) = (points[i] - points[i - 1], points[i + 1] - points[i]);
        cross(u, v).atan2(u.dot(&v)).abs().to_degrees()
    };
    // How much rounding alone can change the turn at a point: the tilt it
    // can give each of the two segments.
    let doubt = |i: usize| {
        let tilt = |a: Vec2, b: Vec2| (2.0 * floor).atan2((b - a).norm()).to_degrees();
        tilt(points[i - 1], points[i]) + tilt(points[i], points[i + 1])
    };
    (2..n - 2)
        .filter_map(|i| {
            // The least the point turns, the most its neighbours may.
            let at = turn(i) - doubt(i);
            let beside = (turn(i - 1) + doubt(i - 1)).max(turn(i + 1) + doubt(i + 1));
            (at >= CORNER_TURN && at >= CORNER_RATIO * beside).then(|| {
                let spacing = (points[i] - points[i - 1]).norm().max((points[i + 1] - points[i]).norm());
                let sharp = sides_meet(&points, i) <= SHARP_CORNER_MEET * spacing;
                Corner { index: first_copies[i], turn: turn(i), sparse: spacing > SPARSE_CORNER_SPACING * size && !sharp }
            })
        })
        .collect()
}

fn cross(u: Vec2, v: Vec2) -> f64 {
    u.x * v.y - u.y * v.x
}

/// How far from point `i` the lines through the two points before it and
/// the two after it meet (not a finite number when they are parallel).
fn sides_meet(points: &[Vec2], i: usize) -> f64 {
    let (a, r) = (points[i - 1], points[i - 1] - points[i - 2]);
    let (b, s) = (points[i + 1], points[i + 1] - points[i + 2]);
    (a + cross(b - a, s) / cross(r, s) * r - points[i]).norm()
}

/// Indices of the corners sections can be joined at: the ones the points
/// show clearly (`decimals` as [`corners`] takes them).
pub fn clear_corners(points: &[Vec2], decimals: Option<i32>) -> Vec<usize> {
    corners(points, decimals).iter().filter(|c| !c.sparse).map(|c| c.index).collect()
}

/// Sections of ordered points cut at `places` (in order, inside the
/// points): a junction on a point ends one section and starts the next on
/// it; an inserted junction ends one section on the point before it and
/// starts the next on the point after it, so they share no point. The
/// sections hold the points alone; a fit joins them at an inserted point
/// as at a shared one.
pub fn split_at(points: &[Vec2], places: &[Place]) -> Vec<Vec<Vec2>> {
    // No points, no sections (and no last point to end one at).
    if points.is_empty() {
        return Vec::new();
    }
    let mut sections = Vec::with_capacity(places.len() + 1);
    let mut start = 0;
    for place in places {
        let (end, next) = match *place {
            Place::Point(j) => (j, j),
            Place::Inserted { after, .. } => (after, after + 1),
        };
        sections.push(points[start..=end].to_vec());
        start = next;
    }
    sections.push(points[start..].to_vec());
    sections
}

/// Ordered points cut into sections at their clear corners, to be joined
/// there with G0: the sections and the corner indices. One section without
/// corners. `decimals` as [`corners`] takes them.
pub fn split_at_corners(points: &[Vec2], decimals: Option<i32>) -> (Vec<Vec<Vec2>>, Vec<usize>) {
    let at = clear_corners(points, decimals);
    (split_at(points, &at.iter().map(|&i| Place::Point(i)).collect::<Vec<_>>()), at)
}

/// At least `count` points on the smoothest curve through `points`, the
/// given points among them ([`Smoothest`]; through two points, the straight
/// line). A section with fewer points than it has control points is fitted
/// to these, so that its own points, and not a penalty, decide every control
/// point. The added points go where the spacing is widest, one to each gap
/// of the widest spacing at once: gaps that tie get a point each, so `count`
/// is a lower bound and points listed the other way round get the same
/// points. Points that are `count` or more already, or fewer than two, are
/// returned as they are.
pub fn smoothest_through(points: &[Vec2], count: usize) -> Vec<Vec2> {
    let m = points.len();
    if m < 2 || count <= m {
        return points.to_vec();
    }
    let h = gaps(points);
    // Each round adds a point to every gap of the widest spacing left. A
    // tie is a tie: given to the first gap, it would depend on which end
    // the points are listed from. The spacings of the reversed or mirrored
    // points are the same numbers, so exact ties are the ones to keep.
    let mut added = vec![0usize; m - 1];
    let spacing = |added: &[usize], g: usize| h[g] / (added[g] + 1) as f64;
    while m + added.iter().sum::<usize>() < count {
        let widest = (0..m - 1).map(|g| spacing(&added, g)).fold(0.0, f64::max);
        let mut tied: Vec<usize> = (0..m - 1).filter(|&g| spacing(&added, g) == widest).collect();
        // Spacings that are all NaN compare with nothing: all of them tie,
        // so that the rounds end.
        if tied.is_empty() {
            tied = (0..m - 1).collect();
        }
        for g in tied {
            added[g] += 1;
        }
    }
    let curve = Smoothest::new(points);
    let mut out = Vec::with_capacity(count);
    for g in 0..m - 1 {
        out.push(points[g]);
        out.extend((1..=added[g]).map(|q| curve.at(g, q as f64 / (added[g] + 1) as f64)));
    }
    out.push(points[m - 1]);
    out
}

/// The chord lengths between consecutive points.
fn gaps(points: &[Vec2]) -> Vec<f64> {
    points.windows(2).map(|w| (w[1] - w[0]).norm()).collect()
}

/// Second derivatives at the points of the natural cubic spline through
/// them over their chord lengths `h`: zero at both ends, the others from
/// the spline's tridiagonal system, solved from the first point on. All
/// zero (the polyline) where two consecutive points coincide.
fn natural_second(points: &[Vec2], h: &[f64]) -> Vec<Vec2> {
    let m = points.len();
    let mut second = vec![Vec2::zeros(); m];
    if m > 2 && h.iter().all(|&v| v > 0.0) {
        let k = m - 2;
        let mut diagonal: Vec<f64> = (0..k).map(|j| 2.0 * (h[j] + h[j + 1])).collect();
        let mut right: Vec<Vec2> =
            (0..k).map(|j| 6.0 * ((points[j + 2] - points[j + 1]) / h[j + 1] - (points[j + 1] - points[j]) / h[j])).collect();
        for j in 1..k {
            let w = h[j] / diagonal[j - 1];
            diagonal[j] -= w * h[j];
            let before = right[j - 1];
            right[j] -= w * before;
        }
        for j in (0..k).rev() {
            let after = second[j + 2];
            second[j + 1] = (right[j] - h[j + 1] * after) / diagonal[j];
        }
    }
    second
}

/// Where a place on ordered points is: on one of them, or on a point
/// inserted between two of them on the smoothest curve through them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// On the point of this index.
    Point(usize),
    /// On `point`, none of the given points, between the points of index
    /// `after` and `after + 1`.
    Inserted { after: usize, point: Vec2 },
}

impl Place {
    /// Its order along the points: twice a point's index, one more than
    /// that of the point an inserted point follows. Places in order along
    /// the points have increasing orders.
    pub fn order(&self) -> usize {
        match *self {
            Place::Point(i) => 2 * i,
            Place::Inserted { after, .. } => 2 * after + 1,
        }
    }

    /// The point it is on, of `points`.
    pub fn point(&self, points: &[Vec2]) -> Vec2 {
        match *self {
            Place::Point(i) => points[i],
            Place::Inserted { point, .. } => point,
        }
    }

    /// The place of these points listed the other way round, of `n` points.
    pub fn reversed(&self, n: usize) -> Place {
        match *self {
            Place::Point(i) => Place::Point(n - 1 - i),
            Place::Inserted { after, point } => Place::Inserted { after: n - 2 - after, point },
        }
    }
}

/// The smoothest curve through ordered points: the natural cubic spline over
/// their chord lengths, the same bit for bit whichever end the points are
/// listed from, and the mirror image of itself for mirrored points. Its
/// second derivatives are the mean of the spline's solved from either end;
/// a piece is evaluated at a parameter `b` of its gap (0 at its first
/// point, 1 at its next) by a formula whose terms are those of the reversed
/// piece at `1 - b`, in another order of the same sums. That is exact where
/// `1 - b` is: at binary fractions of the gap (`k / 2^m`, `m` at most 52),
/// the parameters a place is looked for at; at others (the thirds
/// [`smoothest_through`] may take) the two listings agree to rounding.
struct Smoothest<'a> {
    points: &'a [Vec2],
    /// `h² / 6` of every gap.
    scale: Vec<f64>,
    second: Vec<Vec2>,
}

/// Samples of a gap of [`Smoothest`] where its tops are looked for.
const GAP_SAMPLES: usize = 32;
/// The bisections of a gap stop at this width: binary fractions of 52 bits.
const GAP_RESOLUTION: f64 = 1.0 / (1u64 << 52) as f64;

impl<'a> Smoothest<'a> {
    fn new(points: &'a [Vec2]) -> Self {
        let h = gaps(points);
        let forward = natural_second(points, &h);
        let back: Vec<Vec2> = points.iter().rev().copied().collect();
        let mut backward = natural_second(&back, &gaps(&back));
        backward.reverse();
        let second = forward.iter().zip(&backward).map(|(a, b)| (a + b) * 0.5).collect();
        Smoothest { points, scale: h.iter().map(|v| v * v / 6.0).collect(), second }
    }

    /// The point at parameter `b` of gap `g`.
    fn at(&self, g: usize, b: f64) -> Vec2 {
        let a = 1.0 - b;
        let (p, q, m, n) = (self.points[g], self.points[g + 1], self.second[g], self.second[g + 1]);
        (p * a + q * b) + (m * (a * a * a - a) + n * (b * b * b - b)) * self.scale[g]
    }

    /// The derivative by `b` at parameter `b` of gap `g`.
    fn tangent(&self, g: usize, b: f64) -> Vec2 {
        let a = 1.0 - b;
        let (p, q, m, n) = (self.points[g], self.points[g + 1], self.second[g], self.second[g + 1]);
        (q - p) + (n * (3.0 * b * b - 1.0) - m * (3.0 * a * a - 1.0)) * self.scale[g]
    }

    /// Half the derivative of the squared distance from `from`, which grows
    /// where it is positive.
    fn slope(&self, g: usize, b: f64, from: Vec2) -> f64 {
        (self.at(g, b) - from).dot(&self.tangent(g, b))
    }

    /// The top of the distance from `from` in gap `g` between `lo`, where
    /// it grows, and `hi`, where it falls: bisected to a zero of its
    /// derivative, or to two neighbouring parameters, of which the farther
    /// (both as far: their mean).
    fn climb(&self, g: usize, lo: f64, hi: f64, from: Vec2) -> (f64, Vec2) {
        let (mut lo, mut hi) = (lo, hi);
        while hi - lo > GAP_RESOLUTION {
            let mid = 0.5 * (lo + hi);
            let s = self.slope(g, mid, from);
            if s == 0.0 {
                return (mid, self.at(g, mid));
            }
            if s > 0.0 {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let (p, q) = (self.at(g, lo), self.at(g, hi));
        let (dp, dq) = ((p - from).norm_squared(), (q - from).norm_squared());
        if dp > dq {
            (lo, p)
        } else if dq > dp {
            (hi, q)
        } else {
            (lo, (p + q) * 0.5)
        }
    }
}

/// The samples of gaps `first..=last` (each gap's parameters `k / 32`, a
/// point the gaps share once): `(gap, parameter)`.
fn gap_samples(first: usize, last: usize) -> Vec<(usize, f64)> {
    let mut samples = vec![(first, 0.0)];
    for g in first..=last {
        samples.extend((1..=GAP_SAMPLES).map(|k| (g, k as f64 / GAP_SAMPLES as f64)));
    }
    samples
}

/// The stretch of the curve between samples `j` and `j + 1` of
/// [`gap_samples`]: the gap of the later and the parameters in it (a sample
/// in the gap before is its end, the start of this one).
fn gap_between(samples: &[(usize, f64)], j: usize) -> (usize, f64, f64) {
    let ((g, b), (h, c)) = (samples[j], samples[j + 1]);
    (h, if g == h { b } else { 0.0 }, c)
}

/// The length within which lengths measured on `points` are the same: 1e-12
/// of the largest distance of a point from the origin, as for the leading
/// edge of curves ([`crate::airfoil::leading_edge`]). The rounding of points
/// that were turned, scaled or moved is some 1e-16 of it.
pub fn rounding(points: &[Vec2]) -> f64 {
    ROUNDING * points.iter().map(|p| p.norm()).fold(0.0, f64::max)
}

/// The place of ordered points farthest from `from`; `None` without points.
///
/// Where one point is farthest, it is that point. Where several are as far
/// to rounding ([`rounding`]; a symmetric outline without a nose point has
/// two mirror-image nose points as far from its trailing edge), the points
/// cannot say which is farther, and a tie is never broken by the order they
/// are listed in: the place is on the smoothest curve through them
/// ([`Smoothest`]) between the first and the last of them, its point
/// farthest from `from`. That is a point inserted between two of the given
/// points, or one of them where the curve is farthest there (to rounding).
/// Where the curve too has several tops as far, the place is where the curve between
/// the first and the last of them crosses the ray from `from` through their
/// middle (on a symmetric outline its axis), the farthest such point.
/// Points that tie because they coincide and follow each other (one point
/// listed twice) are one point: the place is the first. Where the curve
/// tells no place between the tied points (copies of one point with others
/// between them; as far on opposite sides of `from`, as an outline whose
/// farthest points are its own ends, so that no ray leads between them; a
/// ray the curve crosses only behind `from`; crossings as far at different
/// points), the place is the middle of the first and the last tied point in
/// their order ([`middle_place`]), which no listing order picks. The middle
/// of copies apart that is no farther than the ends of the points is no
/// leading edge: then the place is the copy nearest the middle of them all.
/// No place is inserted between two points that are one to rounding
/// ([`one_point`]), as sections that end and start on them share a point:
/// it is the first of the two.
///
/// The place is the same, with the same point bit for bit, whichever end the
/// points are listed from, and is mirrored with them (of points that are one
/// it is the first listed, the same to rounding).
pub fn farthest_place(points: &[Vec2], from: Vec2) -> Option<Place> {
    let tie = rounding(points).max(ROUNDING * from.norm());
    let same = |p: Vec2, q: Vec2| (p - q).norm() <= tie;
    let distance: Vec<f64> = points.iter().map(|p| (p - from).norm()).collect();
    let best = distance.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let tied: Vec<usize> = (0..points.len()).filter(|&i| distance[i] >= best - tie).collect();
    if points.is_empty() {
        return None;
    }
    // No distance is a number: the first point.
    let (Some(&first), Some(&last)) = (tied.first(), tied.last()) else {
        return Some(Place::Point(0));
    };
    let curve = Smoothest::new(points);
    let extent = largest_extent(points);
    let middle = || middle_place(points, &curve, first, last, extent);
    if tied.iter().all(|&i| same(points[i], points[first])) {
        if last - first + 1 == tied.len() {
            return Some(Place::Point(first));
        }
        // Copies with more than the nose between them (a whole surface, of
        // points out of order) have no farthest place in their middle: then
        // the copy nearest the middle of all the points, unless two are.
        let ends = distance[0].max(distance[points.len() - 1]);
        let off = |i: usize| (2 * i).abs_diff(points.len() - 1);
        let nearest = tied.iter().map(|&i| off(i)).min();
        let copies: Vec<usize> = tied.iter().copied().filter(|&i| Some(off(i)) == nearest).collect();
        return Some(match (middle(), copies.as_slice()) {
            (place, &[copy]) if !((place.point(points) - from).norm() > ends) => Place::Point(copy),
            (place, _) => place,
        });
    }
    let samples = gap_samples(first, last - 1);
    let far = |s: &(usize, f64)| (curve.at(s.0, s.1) - from).norm_squared();
    let d: Vec<f64> = samples.iter().map(far).collect();
    // The slope at a sample; on a point between two gaps, of the mean of
    // their tangents there, so that neither gap reads it.
    let slope = |j: usize| {
        let (g, b) = samples[j];
        if b == 1.0 && j + 1 < samples.len() {
            let tangent = (curve.tangent(g, 1.0) + curve.tangent(g + 1, 0.0)) * 0.5;
            (curve.at(g, 1.0) - from).dot(&tangent)
        } else {
            curve.slope(g, b, from)
        }
    };
    // Every sample at least as far as its neighbours, refined to the top
    // of the curve beside it.
    let mut tops: Vec<(usize, f64, Vec2)> = Vec::new();
    for j in 0..samples.len() {
        let before = if j > 0 { d[j - 1] } else { f64::NEG_INFINITY };
        let after = if j + 1 < samples.len() { d[j + 1] } else { f64::NEG_INFINITY };
        if !(d[j] >= before && d[j] >= after) {
            continue;
        }
        let s = slope(j);
        let toward = if s > 0.0 && j + 1 < samples.len() {
            Some(gap_between(&samples, j))
        } else if s < 0.0 && j > 0 {
            Some(gap_between(&samples, j - 1))
        } else {
            None
        };
        tops.push(match toward {
            Some((g, lo, hi)) => {
                let (b, p) = curve.climb(g, lo, hi, from);
                (g, b, p)
            }
            None => (samples[j].0, samples[j].1, curve.at(samples[j].0, samples[j].1)),
        });
    }
    let far_point = |p: &Vec2| (p - from).norm();
    let top_distance = tops.iter().map(|t| far_point(&t.2)).fold(f64::NEG_INFINITY, f64::max);
    tops.retain(|t| far_point(&t.2) >= top_distance - tie);
    // One top, refined from the samples on both sides of it.
    if tops.iter().all(|t| same(t.2, tops[0].2)) {
        tops.retain(|t| far_point(&t.2) == top_distance);
    }
    tops.dedup_by(|a, b| a.2 == b.2);
    let place_of = |g: usize, p: Vec2| -> Place {
        if same(p, points[g]) || one_point(points[g], points[g + 1], extent) {
            Place::Point(g)
        } else if same(p, points[g + 1]) {
            Place::Point(g + 1)
        } else {
            Place::Inserted { after: g, point: p }
        }
    };
    match tops.as_slice() {
        [] => Some(middle()),
        [one] => Some(place_of(one.0, one.2)),
        [a, .., z] => Some(crossing(&curve, from, tie, *a, *z).map_or_else(middle, |(g, p)| place_of(g, p))),
    }
}

/// The place in the middle of points `first` and `last` in their order: the
/// point halfway between them, or, where that is between two points, the
/// smoothest curve's point halfway along their gap (the first of the two
/// where they are one point, [`one_point`], the same to rounding listed the
/// other way round). Listed the other way round
/// it is the same place, with the same point bit for bit: the place of tied
/// points where the curve tells none, so that no listing order picks one of
/// them.
fn middle_place(points: &[Vec2], curve: &Smoothest, first: usize, last: usize, extent: f64) -> Place {
    let (half, odd) = ((first + last) / 2, (first + last) % 2 == 1);
    if !odd || one_point(points[half], points[half + 1], extent) {
        Place::Point(half)
    } else {
        Place::Inserted { after: half, point: curve.at(half, 0.5) }
    }
}

/// Where the smoothest curve between the tops `a` and `z` (in order along
/// it: gap, parameter, point) crosses the ray from `from` through their
/// middle, the farthest such point; `None` where there is no ray (the
/// middle is `from`, within `tie`), no crossing in front of `from`, or several as far at
/// different points (which only rounding can make: a ray has one point at
/// each distance), as no order may pick one.
fn crossing(curve: &Smoothest, from: Vec2, tie: f64, a: (usize, f64, Vec2), z: (usize, f64, Vec2)) -> Option<(usize, Vec2)> {
    let toward = (a.2 + z.2) * 0.5 - from;
    if toward.norm() <= tie {
        return None;
    }
    let side = |g: usize, b: f64| cross(toward, curve.at(g, b) - from);
    let mut samples: Vec<(usize, f64)> = vec![(a.0, a.1)];
    samples.extend(gap_samples(a.0, z.0).into_iter().filter(|&(g, b)| (g, b) > (a.0, a.1) && (g, b) < (z.0, z.1)));
    samples.push((z.0, z.1));
    let mut found: Vec<(usize, Vec2)> = Vec::new();
    for j in 0..samples.len() {
        let (g, b) = samples[j];
        let f = side(g, b);
        if f == 0.0 {
            found.push((g, curve.at(g, b)));
        }
        if j + 1 == samples.len() {
            continue;
        }
        let (g, lo, hi) = gap_between(&samples, j);
        let (fl, fh) = (side(g, lo), side(g, hi));
        if !(fl * fh < 0.0) {
            continue;
        }
        let (mut lo, mut hi) = (lo, hi);
        let mut zero = None;
        while hi - lo > GAP_RESOLUTION {
            let mid = 0.5 * (lo + hi);
            let fm = side(g, mid);
            if fm == 0.0 {
                zero = Some(curve.at(g, mid));
                break;
            }
            if (fm > 0.0) == (fl > 0.0) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let point = zero.unwrap_or_else(|| {
            let (p, q) = (curve.at(g, lo), curve.at(g, hi));
            let (sp, sq) = (side(g, lo).abs(), side(g, hi).abs());
            if sp < sq {
                p
            } else if sq < sp {
                q
            } else {
                (p + q) * 0.5
            }
        });
        found.push((g, point));
    }
    // On the ray, not behind `from`.
    found.retain(|(_, p)| (p - from).dot(&toward) > 0.0);
    let far = |p: &Vec2| (p - from).norm_squared();
    let best = found.iter().map(|f| far(&f.1)).fold(f64::NEG_INFINITY, f64::max);
    found.retain(|f| far(&f.1) == best);
    match found.as_slice() {
        [one, rest @ ..] if rest.iter().all(|f| f.1 == one.1) => Some(*one),
        _ => None,
    }
}

/// The point halfway in parameter between points `after` and `after + 1` on
/// the smoothest curve through ordered points ([`Smoothest`]): a junction
/// placed by arc length whose two nearest points are exactly as near. The
/// same bit for bit whichever end the points are listed from.
pub fn smoothest_between(points: &[Vec2], after: usize) -> Vec2 {
    Smoothest::new(points).at(after, 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nothing to cut, to draw or to merge is no section, no point and an
    /// error, not the end of the program (which a caller from Python sees
    /// as a panic).
    #[test]
    fn nothing_gives_nothing() {
        assert!(split_at(&[], &[]).is_empty());
        assert_eq!(split_at_corners(&[], None), (vec![], vec![]));
        let naca = crate::airfoil::Naca4::new("2412", true).unwrap();
        assert!(naca.points(0).is_empty());
        assert_eq!(naca.points(1).len(), 1);
        assert_eq!(crate::export::merge_curves(&[]).unwrap_err().to_string(), "There are no sections to merge.");
    }
    use crate::airfoil::Naca4;

    /// A wedge outline: straight sides meeting at the nose, `step` apart in x,
    /// with a flap-like kink at x = `kink` on the lower side when given.
    fn wedge(step: f64, kink: Option<f64>) -> Vec<Vec2> {
        let xs: Vec<f64> = (0..=(1.0 / step).round() as usize).map(|i| 1.0 - i as f64 * step).collect();
        let half = |x: f64| 0.1 * x.min(1.0 - x) + 0.02 * x;
        let lower = |x: f64| -half(x) - kink.map_or(0.0, |k| 0.5 * (x - k).max(0.0));
        xs.iter().map(|&x| Vec2::new(x, half(x))).chain(xs.iter().rev().skip(1).map(|&x| Vec2::new(x, lower(x)))).collect()
    }

    fn points(xy: &[[f64; 2]]) -> Vec<Vec2> {
        xy.iter().map(|p| Vec2::new(p[0], p[1])).collect()
    }

    /// Corners are found wherever the points bend at one point; NACA
    /// outlines have none however finely sampled. Sparse points show a
    /// sharp nose clearly, but not a thin round one.
    #[test]
    fn corners_are_found_anywhere() {
        let at = |pts: &[Vec2]| corners(pts, None).iter().map(|c| (pts[c.index].x, c.sparse)).collect::<Vec<_>>();
        assert_eq!(at(&wedge(0.005, None)), [(0.0, false)]);
        assert_eq!(at(&wedge(0.05, None)), [(0.0, false)]);
        let stations = [0.0, 0.025, 0.05, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0];
        let naca = Naca4::new("0006", true).unwrap();
        let upper = stations.iter().rev().map(|x: &f64| naca.surface(x.sqrt(), true));
        let sparse_round: Vec<Vec2> = upper.chain(stations[1..].iter().map(|x| naca.surface(x.sqrt(), false))).collect();
        assert_eq!(at(&sparse_round), [(0.0, true)]);
        // The same nose with two straight tails of 5, whose ends are the
        // points farthest from their midpoint: no chord, so its spacing is
        // measured against the largest extent, 10, and the nose is clear.
        let (first, last) = (sparse_round[0], *sparse_round.last().unwrap());
        let mut tailed: Vec<Vec2> = (1..=100).rev().map(|k| first + Vec2::new(0.0, 0.05 * k as f64)).collect();
        tailed.extend(&sparse_round);
        tailed.extend((1..=100).map(|k| last - Vec2::new(0.0, 0.05 * k as f64)));
        assert_eq!(crate::airfoil::Chord::of(&tailed), None);
        let nose = corners(&tailed, None).into_iter().find(|c| tailed[c.index] == Vec2::zeros()).unwrap();
        assert!(!nose.sparse);
        // A nose cut off straight (rc0864c): a corner at each end of the cut.
        let cut = points(&[
            [0.09887, 0.03383],
            [0.08010, 0.03099],
            [0.07386, 0.02993],
            [0.05744, 0.02689],
            [0.04891, 0.02506],
            [0.03808, 0.02245],
            [0.02391, 0.01830],
            [0.01152, 0.01308],
            [0.01016, 0.01245],
            [0.00034, 0.00700],
            [0.0, 0.0],
            [0.00034, -0.00585],
            [0.01016, -0.00975],
            [0.01348, -0.01088],
            [0.02609, -0.01424],
            [0.03808, -0.01666],
            [0.05109, -0.01836],
        ]);
        assert_eq!(at(&cut), [(0.00034, false), (0.00034, false)]);
        // A round nose written with three decimals (mh34): its sharpest
        // bends are within what rounding can make of them; the same points,
        // not recognisably rounded, show two corners.
        let rounded = points(&[
            [0.101, 0.040],
            [0.073, 0.035],
            [0.050, 0.029],
            [0.031, 0.023],
            [0.016, 0.016],
            [0.006, 0.009],
            [0.001, 0.003],
            [0.0, 0.001],
            [0.0, 0.0],
            [0.0, -0.001],
            [0.001, -0.002],
            [0.002, -0.003],
            [0.006, -0.007],
            [0.017, -0.011],
            [0.033, -0.016],
            [0.054, -0.020],
            [0.080, -0.024],
            [0.110, -0.026],
            [0.144, -0.029],
        ]);
        assert_eq!(at(&rounded), []);
        let unrounded: Vec<Vec2> = rounded.iter().map(|p| p * std::f64::consts::PI).collect();
        assert_eq!(corners(&unrounded, None).iter().map(|c| c.index).collect::<Vec<_>>(), [9, 12]);
        // Turned after it was rounded, the points show no decimals of their
        // own; given those of the data as written, the rounding counts as
        // it does on the level points.
        let (sin, cos) = 0.3f64.sin_cos();
        let turned: Vec<Vec2> = rounded.iter().map(|p| Vec2::new(cos * p.x - sin * p.y, sin * p.x + cos * p.y)).collect();
        assert_eq!(corners(&turned, None).iter().map(|c| c.index).collect::<Vec<_>>(), [9, 12]);
        assert_eq!(corners(&turned, Some(3)), []);
        assert_eq!(corners(&rounded, Some(3)), corners(&rounded, None));
        let kinked = wedge(0.005, Some(0.75));
        let found = at(&kinked);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!((found[0].0 - 0.0).abs() < 1e-12 && (found[1].0 - 0.75).abs() < 1e-9, "{found:?}");
        for n in [21, 81, 201] {
            assert!(corners(&Naca4::new("2412", true).unwrap().points(n), None).is_empty(), "{n} points per side");
        }
    }

    /// The corner test knows no chord line: the same corners whichever way
    /// the points run, turned or scaled.
    #[test]
    fn corners_are_those_of_any_curve() {
        let kinked = wedge(0.005, Some(0.75));
        let found = clear_corners(&kinked, None);
        let n = kinked.len();
        let reversed: Vec<Vec2> = kinked.iter().rev().copied().collect();
        assert_eq!(clear_corners(&reversed, None), found.iter().rev().map(|i| n - 1 - i).collect::<Vec<_>>());
        let (sin, cos) = 1.1f64.sin_cos();
        let turned: Vec<Vec2> =
            kinked.iter().map(|p| Vec2::new(250.0 * (cos * p.x - sin * p.y), 250.0 * (sin * p.x + cos * p.y) + 40.0)).collect();
        assert_eq!(clear_corners(&turned, None), found);
        // Points far apart for their size, where only the lines through the
        // sides tell a sharp corner, in units so small that the area two
        // steps span is below 1e-20: no limit in the units of the points.
        let coarse = wedge(0.05, None);
        let tiny: Vec<Vec2> = coarse.iter().map(|p| p * 0.5f64.powi(32)).collect();
        assert_eq!(clear_corners(&coarse, None), [20]);
        assert_eq!(clear_corners(&tiny, None), [20]);
        // Cut there, every section starts where the one before ends.
        let (sections, at) = split_at_corners(&kinked, None);
        assert_eq!((sections.len(), &at), (3, &found));
        assert_eq!(sections.iter().map(Vec::len).sum::<usize>(), n + 2);
        assert!(sections.windows(2).all(|w| w[0].last() == w[1].first()));
        // No corners: one section.
        let smooth = Naca4::new("2412", true).unwrap().points(41);
        assert_eq!(split_at_corners(&smooth, None).0, [smooth.clone()]);
    }

    /// A point written several times in a row is one point: the corners are
    /// those of the points without the copies, each at the first copy of
    /// its point, whichever way the points run, rounded or not. (Unrounded and
    /// in Selig order, a round nose listed twice was a corner of 180 degrees;
    /// rounded, a sharp nose listed twice was none.)
    #[test]
    fn a_point_listed_twice_is_one_point() {
        let rounded = |pts: &[Vec2]| -> Vec<Vec2> { pts.iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect() };
        let round = Naca4::new("0012", true).unwrap().points(81);
        let kinked = wedge(0.005, Some(0.75));
        for (points, expected) in [(&round, 0), (&kinked, 2)] {
            for points in [points.clone(), rounded(points), reversed(points), rounded(&reversed(points))] {
                let once = corners(&points, None);
                assert_eq!(once.len(), expected);
                // Every point twice, and the nose alone up to four times.
                let twice: Vec<Vec2> = points.iter().flat_map(|&p| [p, p]).collect();
                let doubled: Vec<Corner> = once.iter().map(|c| Corner { index: 2 * c.index, ..*c }).collect();
                assert_eq!(corners(&twice, None), doubled);
                let nose = points.len() / 2;
                for copies in 1..4 {
                    let mut more = points.clone();
                    more.splice(nose..nose, vec![points[nose]; copies]);
                    let moved = |i: usize| if i > nose { i + copies } else { i };
                    let expected: Vec<Corner> = once.iter().map(|c| Corner { index: moved(c.index), ..*c }).collect();
                    assert_eq!(corners(&more, None), expected);
                }
            }
        }
    }

    /// The points a section of very few points is fitted to: its own, with
    /// more on the smoothest curve through them where they are farthest
    /// apart.
    #[test]
    fn few_points_get_company_on_their_smoothest_curve() {
        // Two points: the straight line, evenly.
        let ends = points(&[[0.0, 0.0], [1.0, 2.0]]);
        let line = smoothest_through(&ends, 5);
        assert_eq!(line.len(), 5);
        for (i, p) in line.iter().enumerate() {
            assert!((p - Vec2::new(0.25 * i as f64, 0.5 * i as f64)).norm() < 1e-15, "{p:?}");
        }
        // Three in a line, unevenly spaced: all on the line, the widest gap
        // filled first.
        let three = points(&[[0.0, 0.0], [1.0, 1.0], [5.0, 5.0]]);
        let filled = smoothest_through(&three, 6);
        assert_eq!(filled.len(), 6);
        assert!(filled.iter().all(|p| (p.x - p.y).abs() < 1e-12), "{filled:?}");
        assert!(filled.windows(2).all(|w| w[1].x > w[0].x), "{filled:?}");
        assert_eq!(filled.iter().filter(|p| p.x > 1.0 && p.x < 5.0).count(), 3);
        assert!(three.iter().all(|p| filled.contains(p)));
        // Four on a quarter circle: the added points stay near the arc,
        // less than half as far from it as the straight lines between the
        // points (the ends of a natural spline are flat, so not on it).
        let arc: Vec<Vec2> = (0..4).map(|i| (i as f64 * std::f64::consts::FRAC_PI_6).sin_cos()).map(|(s, c)| Vec2::new(c, s)).collect();
        let round = smoothest_through(&arc, 7);
        assert_eq!(round.len(), 7);
        assert!(arc.iter().all(|p| round.contains(p)));
        let off = round.iter().map(|p| (p.norm() - 1.0).abs()).fold(0.0, f64::max);
        let chords_off = 1.0 - (0.5 * std::f64::consts::FRAC_PI_6).cos();
        assert!(off > 0.0 && off < 0.5 * chords_off, "{off} {chords_off}");
        // Enough already, or nothing to go by: unchanged.
        assert_eq!(smoothest_through(&three, 3), three);
        assert_eq!(smoothest_through(&three[..1], 4), three[..1]);
    }

    /// Gaps of the same spacing get a point each, in either listing order:
    /// `count` is a lower bound. (Five evenly spaced points brought to
    /// seven gave their two points to the first two gaps, and to the last
    /// two when listed the other way round.)
    #[test]
    fn tied_gaps_get_a_point_each() {
        let added = |given: &[Vec2], out: &[Vec2]| -> Vec<usize> {
            let at: Vec<usize> = given.iter().map(|p| out.iter().position(|q| q == p).unwrap()).collect();
            at.windows(2).map(|w| w[1] - w[0] - 1).collect()
        };
        let curved: Vec<Vec2> = (0..5).map(|i| i as f64 * 0.25).map(|x| Vec2::new(x, x * x)).collect();
        let even: Vec<Vec2> = (0..5).map(|i| Vec2::new(i as f64, 0.0)).collect();
        let three = points(&[[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]]);
        for (given, count, expected) in [(&even, 7, vec![1, 1, 1, 1]), (&three, 6, vec![2, 2])] {
            let out = smoothest_through(given, count);
            assert_eq!(added(given, &out), expected);
            assert_eq!(out.len(), given.len() + expected.iter().sum::<usize>());
        }
        // Listed the other way round: the same points, the other way round.
        for (given, count) in [(&curved, 9), (&curved, 12), (&even, 7)] {
            let out = smoothest_through(given, count);
            let back: Vec<Vec2> = given.iter().rev().copied().collect();
            let mut out_back = smoothest_through(&back, count);
            out_back.reverse();
            assert!(out.len() >= count);
            assert_eq!(out.len(), out_back.len());
            assert_eq!(added(given, &out), added(given, &out_back));
            let apart = out.iter().zip(&out_back).map(|(a, b)| (a - b).norm()).fold(0.0, f64::max);
            assert!(apart < 1e-14, "{apart:e}");
        }
        // Spacings that compare with nothing still end.
        assert_eq!(smoothest_through(&points(&[[0.0, 0.0], [f64::NAN, 0.0]]), 4).len(), 4);
    }

    /// The added points are on the one smoothest curve through the points,
    /// which has no first end: halfway along a gap it is the same point bit
    /// for bit whichever end the points are listed from.
    #[test]
    fn added_points_are_those_of_the_smoothest_curve_either_way() {
        let nose = Naca4::new("2412", true).unwrap().points(9);
        let count = 2 * nose.len() - 3;
        let out = smoothest_through(&nose, count);
        let back = reversed(&smoothest_through(&reversed(&nose), count));
        assert_eq!((out.len(), back.len()), (count, count));
        let mut halfway = 0;
        for (g, w) in nose.windows(2).enumerate() {
            let (i, j) = (out.iter().position(|p| *p == w[0]).unwrap(), out.iter().position(|p| *p == w[1]).unwrap());
            if j == i + 2 {
                assert_eq!(out[i + 1], smoothest_between(&nose, g), "gap {g}");
                assert_eq!(back[i + 1], out[i + 1], "gap {g}");
                halfway += 1;
            }
        }
        assert!(halfway > 5, "{halfway}");
    }

    fn reversed(points: &[Vec2]) -> Vec<Vec2> {
        points.iter().rev().copied().collect()
    }

    fn mirrored(points: &[Vec2]) -> Vec<Vec2> {
        points.iter().map(|p| Vec2::new(p.x, -p.y)).collect()
    }

    fn trailing_edge(points: &[Vec2]) -> Vec2 {
        0.5 * (points[0] + points[points.len() - 1])
    }

    /// One farthest point is the place. Two exactly as far are a tie that
    /// no index breaks: the place is a point inserted between them on the
    /// smoothest curve through the points, its farthest. On a symmetric
    /// outline without a nose point that is on the axis, bit for bit, and
    /// listed the other way round it is the same point.
    #[test]
    fn a_tie_for_the_farthest_point_is_a_point_between() {
        let with_nose = Naca4::new("0012", true).unwrap().points(81);
        assert_eq!(farthest_place(&with_nose, trailing_edge(&with_nose)), Some(Place::Point(80)));
        let mut without = with_nose.clone();
        without.remove(80);
        let te = trailing_edge(&without);
        assert_eq!((without[79] - te).norm_squared(), (without[80] - te).norm_squared());
        let Some(Place::Inserted { after: 79, point }) = farthest_place(&without, te) else { panic!("{:?}", farthest_place(&without, te)) };
        // On the axis, ahead of the two points, and short of the true nose
        // (x 0) by less than the two points are.
        assert_eq!(point.y, 0.0);
        assert!(point.x < without[79].x && point.x > -without[79].x, "{point:?} {:?}", without[79]);
        // The other way round, and mirrored: the same point.
        assert_eq!(farthest_place(&reversed(&without), te), Some(Place::Inserted { after: 79, point }));
        assert_eq!(farthest_place(&mirrored(&without), Vec2::new(te.x, -te.y)), Some(Place::Inserted { after: 79, point: Vec2::new(point.x, -point.y) }));
        // A tie of two points that are no mirror images: between them, the
        // same bit for bit either way round, mirrored with the points.
        let lopsided = points(&[[10.0, 1.0], [5.0, 4.0], [0.0, 5.0], [-1.0, -2.0], [5.0, -4.0], [10.0, -1.0]]);
        let te = trailing_edge(&lopsided);
        let Some(Place::Inserted { after: 2, point }) = farthest_place(&lopsided, te) else { panic!("{:?}", farthest_place(&lopsided, te)) };
        assert!((point - te).norm_squared() > 125.0, "{point:?}");
        assert_eq!(farthest_place(&reversed(&lopsided), te), Some(Place::Inserted { after: 2, point }));
        assert_eq!(farthest_place(&mirrored(&lopsided), Vec2::new(te.x, -te.y)), Some(Place::Inserted { after: 2, point: Vec2::new(point.x, -point.y) }));
        // A point listed twice is one point: the first.
        let mut twice = with_nose.clone();
        twice.insert(80, with_nose[80]);
        assert_eq!(farthest_place(&twice, trailing_edge(&twice)), Some(Place::Point(80)));
        // So are two a rounding error apart, as a generator writes the nose
        // at the angles +π and -π: no place lies between them.
        for y in [7.3e-18, -7.3e-18, 1e-13] {
            let mut rounded = twice.clone();
            (rounded[80].y, rounded[81].y) = (y, -y);
            assert_eq!((rounded[80] - te).norm_squared(), (rounded[81] - te).norm_squared());
            assert_eq!(farthest_place(&rounded, te), Some(Place::Point(80)), "{y}");
        }
        // Nor is the middle of a tie between two such points: it is the
        // first of them.
        let middle = points(&[[0.0, 0.0], [0.5, 0.3], [0.5, 0.3 + 1e-15], [1.0, 0.0]]);
        assert_eq!(farthest_place(&middle, trailing_edge(&middle)), Some(Place::Point(1)));
        // Farthest points as far on either side of where the distance is
        // taken from have no ray between them: the middle of the two, the
        // same place listed either way (it was the first point, which
        // listed the other way round is the last).
        let ends = points(&[[0.0, 0.0], [0.5, 0.3], [0.8, 0.2], [0.6, -0.2], [1.0, 0.0]]);
        assert_eq!(farthest_place(&ends, trailing_edge(&ends)), Some(Place::Point(2)));
        assert_eq!(farthest_place(&reversed(&ends), trailing_edge(&ends)), Some(Place::Point(2)));
        let even: Vec<Vec2> = [&ends[..2], &[Vec2::new(0.7, 0.25)], &ends[2..]].concat();
        let Some(Place::Inserted { after: 2, point }) = farthest_place(&even, trailing_edge(&even)) else { panic!("{:?}", farthest_place(&even, trailing_edge(&even))) };
        assert_eq!(farthest_place(&reversed(&even), trailing_edge(&even)), Some(Place::Inserted { after: 2, point }));
        // Two points as far whose curve crosses the ray between them only
        // behind where the distance is taken from: the middle of the two,
        // not the first listed (point 1 one way, 4 the other).
        let behind = points(&[[10.0, 1.0], [4.0, -8.0], [12.28, -4.10], [12.35, 3.67], [4.0, 8.0], [10.0, -1.0]]);
        let te = trailing_edge(&behind);
        assert_eq!((behind[1] - te).norm_squared(), (behind[4] - te).norm_squared());
        let Some(Place::Inserted { after: 2, point }) = farthest_place(&behind, te) else { panic!("{:?}", farthest_place(&behind, te)) };
        assert_eq!(farthest_place(&reversed(&behind), te), Some(Place::Inserted { after: 2, point }));
        assert_eq!(farthest_place(&[], Vec2::zeros()), None);
    }

    /// Where the curve too has two tops as far, the place is where it
    /// crosses the ray through their middle: a nose with a notch, whose
    /// two points either side of the notch tie, is placed in the notch.
    #[test]
    fn tied_tops_meet_on_the_ray_between_them() {
        let notched = points(&[[1.0, 0.1], [0.5, 0.3], [0.0, 0.2], [0.05, 0.0], [0.0, -0.2], [0.5, -0.3], [1.0, -0.1]]);
        let te = trailing_edge(&notched);
        assert_eq!(farthest_place(&notched, te), Some(Place::Point(3)));
        assert_eq!(farthest_place(&reversed(&notched), te), Some(Place::Point(3)));
        // Without a point in the notch: a point inserted there, on the axis.
        let open: Vec<Vec2> = notched.iter().copied().filter(|p| p.y != 0.0).collect();
        let Some(Place::Inserted { after: 2, point }) = farthest_place(&open, te) else { panic!("{:?}", farthest_place(&open, te)) };
        assert_eq!(point.y, 0.0);
    }

    /// The point between two points that tie for an arc-length junction:
    /// halfway in parameter on the smoothest curve, the same either way.
    #[test]
    fn the_point_between_is_the_same_either_way() {
        let naca = Naca4::new("2412", true).unwrap().points(41);
        let n = naca.len();
        for after in [0, 10, 39, 40, n - 2] {
            let p = smoothest_between(&naca, after);
            assert_eq!(smoothest_between(&reversed(&naca), n - 2 - after), p, "{after}");
            assert!((p - 0.5 * (naca[after] + naca[after + 1])).norm() < (naca[after + 1] - naca[after]).norm(), "{after}");
        }
    }

    /// A tie is one to the rounding of the coordinates, so points that were
    /// turned, scaled or moved have the place they had before: a symmetric
    /// outline without a nose point its point on the axis, one with a notch
    /// at the nose the point in the notch, ends as far as each other the
    /// middle of the two. (Equal to the last bit, two mirror-image points
    /// tied only as long as nothing had rounded them apart, and the place
    /// was then one of the two.)
    #[test]
    fn a_tie_survives_a_transform() {
        let naca = |code: &str, n: usize| {
            let mut points: Vec<Vec2> = Naca4::new(code, true).unwrap().points(n).iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect();
            points.remove(n - 1);
            points
        };
        let notched = points(&[[1.0, 0.1], [0.5, 0.3], [0.0, 0.2], [0.05, 0.0], [0.0, -0.2], [0.5, -0.3], [1.0, -0.1]]);
        let open: Vec<Vec2> = notched.iter().copied().filter(|p| p.y != 0.0).collect();
        let ends = points(&[[0.0, 0.0], [0.5, 0.3], [0.8, 0.2], [0.6, -0.2], [1.0, 0.0]]);
        for (k, outline) in [naca("0012", 21), naca("0012", 81), naca("0006", 41), notched, open, ends].into_iter().enumerate() {
            let place = farthest_place(&outline, trailing_edge(&outline)).unwrap();
            for step in 0..200 {
                let (sin, cos) = (0.0314 * step as f64).sin_cos();
                let (scale, shift) = ([1.0, 1.0 / 3.0, 254.0][step % 3], [Vec2::zeros(), Vec2::new(-3.0, 1.7)][step % 2]);
                let at = |p: Vec2| scale * Vec2::new(cos * p.x - sin * p.y, sin * p.x + cos * p.y) + shift;
                let moved: Vec<Vec2> = outline.iter().map(|&p| at(p)).collect();
                for (points, expected) in [(moved.clone(), place), (reversed(&moved), place.reversed(outline.len()))] {
                    let found = farthest_place(&points, trailing_edge(&points)).unwrap();
                    assert_eq!(found.order(), expected.order(), "outline {k}, step {step}: {found:?} for {expected:?}");
                    let off = (found.point(&points) - at(place.point(&outline))).norm();
                    assert!(off < 1e-10 * scale, "outline {k}, step {step}: {off:e}");
                }
            }
        }
    }

    /// Copies of the farthest point with another point between them are two
    /// places in the list: the place is the one in the middle of them, the
    /// same listed either way (eh3012-uiuc's nose; it was the copy listed
    /// first). Copies that follow each other are one point, the first.
    #[test]
    fn copies_of_the_farthest_point_apart_meet_in_the_middle() {
        let apart = points(&[[1.0, 0.0], [0.0005, 0.00328], [0.0, 0.00095], [0.0, 0.0], [0.0, 0.00095], [0.0005, -0.0024], [1.0, 0.0]]);
        let te = trailing_edge(&apart);
        assert_eq!(farthest_place(&apart, te), Some(Place::Point(3)));
        assert_eq!(farthest_place(&reversed(&apart), te), Some(Place::Point(3)));
        // The upper and the lower surface each listed from the nose: the
        // middle of the two copies of it would lie on the upper surface.
        let surfaces = points(&[[0.1, 0.1], [0.0, 0.0], [0.3, 0.06], [0.6, 0.04], [1.0, 0.0], [0.0, 0.0], [0.3, -0.06], [0.6, -0.04], [1.0, 0.0]]);
        let te = trailing_edge(&surfaces);
        assert_eq!(farthest_place(&surfaces, te), Some(Place::Point(5)));
        assert_eq!(farthest_place(&reversed(&surfaces), te), Some(Place::Point(3)));
        let te = trailing_edge(&apart);
        let together = [&apart[..3], &[apart[2]], &apart[5..]].concat();
        assert_eq!(farthest_place(&together, te), Some(Place::Point(2)));
        assert_eq!(farthest_place(&reversed(&together), te), Some(Place::Point(2)));
    }
}
