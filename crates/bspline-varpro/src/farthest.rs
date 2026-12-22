//! What the search for the place of an outline farthest from a point shares
//! between the smoothest curve through points
//! ([`farthest_place`](crate::corners::farthest_place)) and a chain of
//! fitted curves ([`leading_edge`](crate::airfoil::leading_edge)): a top of
//! the distance refined between two samples, and the crossing with the ray
//! between tops that tie.

use crate::curve::cross;
use crate::Vec2;

/// A curve in pieces run one after the other, each over its own parameter.
pub(crate) trait Outline {
    fn point(&self, piece: usize, u: f64) -> Vec2;

    /// Half the derivative of the squared distance from `from`, which grows
    /// where it is positive.
    fn slope(&self, piece: usize, u: f64, from: Vec2) -> f64;

    /// The parameters a piece is sampled at, from its start to its end.
    fn samples(&self, piece: usize) -> Vec<f64>;

    /// The parameter halfway between two; `None` where they are neighbours.
    fn halfway(&self, lo: f64, hi: f64) -> Option<f64>;
}

/// A place on an [`Outline`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct Spot {
    pub piece: usize,
    pub parameter: f64,
    pub point: Vec2,
}

/// Where `f`, positive at `lo` or not (`positive`) and the other way at
/// `hi`, changes its sign: bisected to a zero, or to two neighbouring
/// parameters, of which the one that ranks higher (both alike: the first
/// with their mean point, so that neither end is preferred).
fn sign_change(outline: &impl Outline, piece: usize, (mut lo, mut hi): (f64, f64), positive: bool, f: impl Fn(f64) -> f64, rank: impl Fn(f64) -> f64) -> Spot {
    let at = |parameter: f64| Spot { piece, parameter, point: outline.point(piece, parameter) };
    while let Some(mid) = outline.halfway(lo, hi) {
        let value = f(mid);
        if value == 0.0 {
            return at(mid);
        }
        if (value > 0.0) == positive {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let (a, b) = (rank(lo), rank(hi));
    if a > b {
        at(lo)
    } else if b > a {
        at(hi)
    } else {
        Spot { point: (at(lo).point + at(hi).point) * 0.5, ..at(lo) }
    }
}

/// The top of the distance from `from` on a piece between `lo`, where it
/// grows, and `hi`, where it falls: of the last two parameters the farther.
pub(crate) fn climb(outline: &impl Outline, piece: usize, lo: f64, hi: f64, from: Vec2) -> Spot {
    let distance = |u: f64| (outline.point(piece, u) - from).norm_squared();
    sign_change(outline, piece, (lo, hi), true, |u| outline.slope(piece, u, from), distance)
}

/// Where the outline between the tops `a` and `z` (in order along it)
/// crosses the ray from `from` through their middle, the farthest such
/// place; lengths closer than `tie` are equal. `None` where there is no ray
/// (the middle is `from`), no crossing in front of `from`, or several as far
/// at different points (which only rounding can make: a ray has one point at
/// each distance), as no order may pick one.
pub(crate) fn crossing(outline: &impl Outline, from: Vec2, a: Spot, z: Spot, tie: f64) -> Option<Spot> {
    let toward = (a.point + z.point) * 0.5 - from;
    if toward.norm() <= tie {
        return None;
    }
    // The side of the ray a place is on, by sign.
    let side = |piece: usize, u: f64| cross(toward, outline.point(piece, u) - from);
    let mut found: Vec<Spot> = Vec::new();
    // The end of the piece before, and its side.
    let mut before: Option<(Spot, f64)> = None;
    for piece in a.piece..=z.piece {
        let mut us = outline.samples(piece);
        if piece == a.piece {
            us.retain(|&u| u > a.parameter);
            us.insert(0, a.parameter);
        }
        if piece == z.piece {
            us.retain(|&u| u < z.parameter);
            us.push(z.parameter);
        }
        let sides: Vec<f64> = us.iter().map(|&u| side(piece, u)).collect();
        let at = |i: usize| Spot { piece, parameter: us[i], point: outline.point(piece, us[i]) };
        // Between two pieces that do not meet, on either side of the ray.
        if let Some((end, f)) = before {
            if f * sides[0] < 0.0 {
                found.push(Spot { point: (end.point + at(0).point) * 0.5, ..end });
            }
        }
        for (i, &f) in sides.iter().enumerate() {
            if f == 0.0 {
                found.push(at(i));
            }
            if i + 1 < us.len() && f * sides[i + 1] < 0.0 {
                found.push(sign_change(outline, piece, (us[i], us[i + 1]), f > 0.0, |u| side(piece, u), |u| -side(piece, u).abs()));
            }
        }
        before = Some((at(us.len() - 1), sides[us.len() - 1]));
    }
    // On the ray, not behind `from`.
    found.retain(|s| (s.point - from).dot(&toward) > 0.0);
    let far = |s: &Spot| (s.point - from).norm();
    let best = found.iter().map(far).fold(f64::NEG_INFINITY, f64::max);
    found.retain(|s| far(s) >= best - tie);
    // The farthest of what is one point to rounding.
    let one = found.iter().copied().reduce(|p, q| if far(&q) > far(&p) { q } else { p })?;
    found.iter().all(|s| (s.point - one.point).norm() <= tie).then_some(one)
}
