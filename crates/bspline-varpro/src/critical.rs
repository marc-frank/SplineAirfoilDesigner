//! Every place where the speed, the curvature or the curvature's slope of a
//! curve has a local extremum, found from the polynomials of its knot spans
//! and not from samples.

use crate::curve::curvature_and_slope;
use crate::curve::BSpline;
use crate::diagnostics::{control_point_rounding, Sample};
use crate::Vec2;

/// A measure along a curve.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Measure {
    /// `|C'|`
    Speed,
    /// `κ`
    Curvature,
    /// `dκ/ds`
    Slope,
}

impl Measure {
    /// The order up to which [`Self::rate`] reads the derivatives.
    fn order(self) -> usize {
        match self {
            Measure::Speed => 2,
            Measure::Curvature => 3,
            Measure::Slope => 4,
        }
    }

    /// The polynomial with the sign of the measure's derivative, from the
    /// components of `C'`, `C''`, ... on a piece of a knot span: `c = C'·C''`,
    /// and `N₁` and `N₂` of [`crate::curve::curvature_and_derivatives`],
    /// whose formulas these are.
    fn rate(self, d: &[[Poly; 2]]) -> Poly {
        let dot = |a: usize, b: usize| d[a - 1][0].times(&d[b - 1][0]).plus(1.0, d[a - 1][1].times(&d[b - 1][1]));
        let cross = |a: usize, b: usize| d[a - 1][0].times(&d[b - 1][1]).plus(-1.0, d[a - 1][1].times(&d[b - 1][0]));
        let c = dot(1, 2);
        if self == Measure::Speed {
            return c;
        }
        let (w, n, dn) = (dot(1, 1), cross(1, 2), cross(1, 3));
        let n1 = dn.times(&w).plus(-3.0, c.times(&n));
        if self == Measure::Curvature {
            return n1;
        }
        let ddn = cross(2, 3).plus(1.0, cross(1, 4));
        let dc = dot(2, 2).plus(1.0, dot(1, 3));
        let dn1 = ddn.times(&w).plus(-1.0, c.times(&dn)).plus(-3.0, dc.times(&n));
        dn1.times(&w).plus(-6.0, c.times(&n1))
    }

    /// The sign of the measure's derivative at `u`.
    fn rises(self, curve: &BSpline, u: f64) -> f64 {
        match self {
            Measure::Speed => {
                let d = curve.derivatives(u, 2);
                d[1].dot(&d[2])
            }
            Measure::Curvature => {
                let d = curve.derivatives(u, 3);
                curvature_and_slope(d[1], d[2], d[3]).1
            }
            Measure::Slope => curve.curvature_and_derivatives(u)[2],
        }
    }
}

/// Where `measure` has its local extrema along `curve`, in order: every
/// one inside a knot span, and ends of spans and pieces where it may have
/// one. None is missed where the measure's derivative stands out from what
/// the rounding of the control points ([`control_point_rounding`]) makes
/// of it.
///
/// On a knot span the derivative of each measure has the sign of a
/// polynomial ([`Measure::rate`]), whose zeros these are. A polynomial has
/// at most as many zeros on a piece as its Bernstein coefficients there
/// change sign, and one where they do so once (Descartes' rule). So a
/// piece without a change holds none, one with a single change holds one,
/// at an end whose coefficient is within its rounding or else found by
/// bisection, and any other is halved. The coefficients come from those of
/// `C'`, `C''`, ... on the piece itself, so near a place where the curve
/// almost stops they are as exact as the curve is there. One within
/// its rounding counts as either sign; pieces that are rounding all along
/// ([`Poly::is_rounding`]) have no extremum to be told from it, and the two
/// ends of a row of them stand for it.
pub(crate) fn extrema(curve: &BSpline, measure: Measure) -> Vec<Sample> {
    let (p, t) = (curve.degree, &curve.knots);
    let unit = control_point_rounding(std::slice::from_ref(curve), std::slice::from_ref(curve));
    let points: Vec<_> = (1..=measure.order()).map(|r| curve.derivative_points(r)).collect();
    let mut found: Vec<Sample> = Vec::new();
    for k in (p..curve.control_points.len()).filter(|&k| t[k] < t[k + 1]) {
        // What the control points of each derivative are known to.
        let mut error = unit;
        let mut pieces = vec![Piece { a: t[k], b: t[k + 1], derivatives: Vec::new() }];
        for (r, q) in (1..).zip(&points) {
            if r > p {
                pieces[0].derivatives.push(([vec![0.0], vec![0.0]], 0.0));
                continue;
            }
            let width = (k - p..=k - r).map(|i| t[i + p + 1] - t[i + r]).fold(f64::INFINITY, f64::min);
            error *= 2.0 * (p - r + 1) as f64 / width;
            let component = |c: usize| bezier(&q[k - p..=k - r].iter().map(|v| v[c]).collect::<Vec<_>>(), t, k);
            pieces[0].derivatives.push(([component(0), component(1)], error));
        }
        // Where the last piece of rounding ended.
        let mut rounding_to = None;
        while let Some(piece) = pieces.pop() {
            let (a, b) = (piece.a, piece.b);
            let (start, end) = ((a, false), (b, b == t[k + 1]));
            let rate = measure.rate(&piece.polynomials());
            let signs = rate.signs();
            let m = 0.5 * (a + b);
            match most_changes(&signs) {
                0 => {}
                _ if rate.is_rounding() => {
                    // It goes on with the piece before where that is one too.
                    match rounding_to == Some(a) {
                        true => found.truncate(found.len() - 1),
                        false => found.push(start),
                    }
                    found.push(end);
                    rounding_to = Some(b);
                }
                1 if signs[0] == 0.0 => found.push(start),
                1 if signs[signs.len() - 1] == 0.0 => found.push(end),
                1 => found.push((change(curve, measure, a, b, signs[0]), false)),
                _ if a < m && m < b => {
                    let (left, right) = piece.halves(m);
                    pieces.extend([right, left]);
                }
                _ => found.extend([start, end]),
            }
        }
    }
    found.dedup();
    found
}

/// The first power of `h` whose coefficient in `N₁`
/// ([`crate::curve::curvature_and_derivatives`]) is not within its rounding,
/// `h` beside a place where a curve has the derivatives `d` (`C` to
/// `C⁽ᵖ⁾`), each known to its `e`, those from `C'` to before the `m`-th
/// zero; `None` where every one is within it. In powers of `h` a product's
/// coefficients are the products' sums, as those of a [`Poly`] are.
pub(crate) fn curvature_rate_order(d: &[Vec2], e: &[f64], m: usize) -> Option<usize> {
    // C⁽ʳ⁾ beside the place, all of one length, so that no sum raises one.
    let series = |r: usize| {
        let (mut x, mut y) = (Vec::new(), Vec::new());
        let mut error = Vec::new();
        let mut factorial = 1.0;
        for i in 0..d.len() - 1 {
            factorial *= i.max(1) as f64;
            let (v, known) = if (m..d.len()).contains(&(r + i)) { (d[r + i], e[r + i]) } else { (Vec2::zeros(), 0.0) };
            x.push(v.x / factorial);
            y.push(v.y / factorial);
            error.push(known / factorial);
        }
        [Poly { scaled: x, error: error.clone() }, Poly { scaled: y, error }]
    };
    let rate = Measure::Curvature.rate(&[series(1), series(2), series(3)]);
    rate.signs().iter().position(|&s| s != 0.0)
}

/// Where in `[a, b]`, a piece of a knot span, the derivative of `measure`
/// leaves the sign it has at `a`, to the last digit of the parameter.
fn change(curve: &BSpline, measure: Measure, mut a: f64, mut b: f64, sign: f64) -> f64 {
    loop {
        let m = 0.5 * (a + b);
        if !(a < m && m < b) {
            return m;
        }
        match measure.rises(curve, m) * sign > 0.0 {
            true => a = m,
            false => b = m,
        }
    }
}

/// How often a sequence of signs changes at most, 0 standing for either.
fn most_changes(signs: &[f64]) -> usize {
    let (mut changes, mut last) = (0, 0.0);
    for &s in signs {
        // The other sign than the one before is the choice of most changes.
        let next = if s == 0.0 { -last } else { s };
        if s == 0.0 || next == -last {
            changes += 1;
        }
        last = next;
    }
    changes
}

/// The Bernstein coefficients on knot span `k` of a spline given by its
/// coefficients `q` that act there, one more than its degree `n`: the
/// blossom at `n - i` times the span's start and `i` times its end.
fn bezier(q: &[f64], t: &[f64], k: usize) -> Vec<f64> {
    let n = q.len() - 1;
    (0..=n)
        .map(|i| {
            let mut d = q.to_vec();
            for r in 1..=n {
                let x = if r <= i { t[k + 1] } else { t[k] };
                for j in (r..=n).rev() {
                    let (lo, hi) = (t[j + k - n], t[j + k + 1 - r]);
                    let share = (x - lo) / (hi - lo);
                    d[j] = (1.0 - share) * d[j - 1] + share * d[j];
                }
            }
            d[n]
        })
        .collect()
}

/// A piece `[a, b]` of a knot span: the Bernstein coefficients of the
/// components of `C'`, `C''`, ... there, each derivative with what its
/// coefficients are known to.
struct Piece {
    a: f64,
    b: f64,
    derivatives: Vec<([Vec<f64>; 2], f64)>,
}

impl Piece {
    fn polynomials(&self) -> Vec<[Poly; 2]> {
        self.derivatives.iter().map(|([x, y], error)| [Poly::new(x, *error), Poly::new(y, *error)]).collect()
    }

    /// The two halves, by de Casteljau's algorithm, which meet at `m`.
    fn halves(self, m: f64) -> (Piece, Piece) {
        let mut left = Piece { a: self.a, b: m, derivatives: Vec::new() };
        let mut right = Piece { a: m, b: self.b, derivatives: Vec::new() };
        for (mut second, error) in self.derivatives {
            let first = second.each_mut().map(|c| {
                (0..c.len())
                    .map(|r| {
                        let start = c[0];
                        for i in 0..c.len() - 1 - r {
                            c[i] = 0.5 * (c[i] + c[i + 1]);
                        }
                        start
                    })
                    .collect()
            });
            left.derivatives.push((first, error));
            right.derivatives.push((second, error));
        }
        (left, right)
    }
}

/// `C(n, i)` for `i` from 0 to `n`.
fn binomials(n: usize) -> impl Iterator<Item = f64> {
    (0..=n).scan(1.0, move |b, i| {
        let now = *b;
        *b = now * (n - i) as f64 / (i + 1) as f64;
        Some(now)
    })
}

/// A polynomial on a piece by its Bernstein coefficients, each times its
/// binomial (so written, a product's are the products' sums), and how far
/// each is at most from its true value, times the same. The first and the
/// last coefficient are the values at the piece's ends, known about as
/// well as the curve is there, however much larger the others are.
struct Poly {
    scaled: Vec<f64>,
    error: Vec<f64>,
}

impl Poly {
    fn new(coefficients: &[f64], error: f64) -> Self {
        let size = coefficients.iter().map(|c| c.abs()).fold(0.0, f64::max);
        // Halving a piece rounds its coefficients, at most some 50 times.
        let error = error + 64.0 * f64::EPSILON * size;
        let scaled = coefficients.iter().zip(binomials(coefficients.len() - 1)).map(|(c, b)| c * b).collect();
        Poly { scaled, error: binomials(coefficients.len() - 1).map(|b| error * b).collect() }
    }

    fn times(&self, other: &Poly) -> Poly {
        let count = self.scaled.len() + other.scaled.len() - 1;
        let (mut scaled, mut error) = (vec![0.0; count], vec![0.0; count]);
        let rounding = count as f64 * f64::EPSILON;
        for (i, (a, e)) in self.scaled.iter().zip(&self.error).enumerate() {
            for (j, (b, f)) in other.scaled.iter().zip(&other.error).enumerate() {
                scaled[i + j] += a * b;
                error[i + j] += a.abs() * f + e * (b.abs() + f) + rounding * (a * b).abs();
            }
        }
        Poly { scaled, error }
    }

    /// `self + factor · other`, the one of lower degree raised to the other's.
    fn plus(self, factor: f64, other: Poly) -> Poly {
        let raised = |low: Poly, by: usize| if by > 0 { low.times(&Poly { scaled: binomials(by).collect(), error: vec![0.0; by + 1] }) } else { low };
        let (n, m) = (self.scaled.len(), other.scaled.len());
        let (a, b) = (raised(self, m.saturating_sub(n)), raised(other, n.saturating_sub(m)));
        let both = || a.scaled.iter().zip(&b.scaled).map(|(x, y)| (*x, factor * y));
        let error = both().zip(a.error.iter().zip(&b.error)).map(|((x, y), (e, f))| e + factor.abs() * f + 2.0 * f64::EPSILON * (x.abs() + y.abs())).collect();
        Poly { scaled: both().map(|(x, y)| x + y).collect(), error }
    }

    /// Whether the piece is rounding all along: no coefficient is above 4
    /// times its error, and no error above 4 times another. (More than once:
    /// where the values are about as large as the error they pass it at
    /// every other coefficient, on however short a piece. And where the
    /// errors differ more, a shorter piece where the curve is slower may
    /// know what this one does not.)
    fn is_rounding(&self) -> bool {
        let errors = || self.error.iter().zip(binomials(self.error.len() - 1)).map(|(e, b)| e / b);
        let (least, most) = (errors().fold(f64::INFINITY, f64::min), errors().fold(0.0, f64::max));
        let uneven = most.is_finite() && most > 4.0 * least;
        !uneven && self.scaled.iter().zip(&self.error).all(|(c, e)| !(c.abs() > 4.0 * e))
    }

    /// The sign of each coefficient, 0 where it is within its error or no
    /// number.
    fn signs(&self) -> Vec<f64> {
        self.scaled.iter().zip(&self.error).map(|(c, e)| if c.abs() > *e { c.signum() } else { 0.0 }).collect()
    }
}
