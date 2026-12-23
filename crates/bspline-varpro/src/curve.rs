//! Planar clamped B-spline curves.

use crate::basis::{find_span, num_control_points, with_derivatives};
use crate::{Result, Vec2};

/// A planar B-spline `C(u) = Σ B_j(u) P_j` of degree `degree` on its knots.
#[derive(Debug, Clone, PartialEq)]
pub struct BSpline {
    pub degree: usize,
    pub knots: Vec<f64>,
    pub control_points: Vec<Vec2>,
}

impl BSpline {
    /// A curve; the knot count must be control points + degree + 1. The
    /// knots may be on any domain, clamped or not
    /// ([`crate::validate_knots`] is the check of a fit's).
    pub fn new(degree: usize, knots: Vec<f64>, control_points: Vec<Vec2>) -> Result<Self> {
        if control_points.len() <= degree {
            crate::bail!("Number of control points ({}) must be greater than degree ({degree}).", control_points.len());
        }
        if knots.len() != control_points.len() + degree + 1 {
            crate::bail!("Knot vector length must be control points + degree + 1.");
        }
        // A NaN is in no order, so it is refused here too.
        if knots.iter().any(|k| k.is_nan()) || knots.windows(2).any(|w| w[1] < w[0]) {
            crate::bail!("Knot vector must be nondecreasing.");
        }
        Ok(BSpline { degree, knots, control_points })
    }

    /// The curves of a chain, one per section, of the knots and control
    /// points of a fit (taken as they are, not checked).
    pub fn chain(degree: usize, knots: &[Vec<f64>], control_points: &[Vec<Vec2>]) -> Vec<BSpline> {
        knots.iter().zip(control_points).map(|(k, p)| BSpline { degree, knots: k.clone(), control_points: p.clone() }).collect()
    }

    /// A curve on open uniform knots.
    pub fn uniform(degree: usize, control_points: Vec<Vec2>) -> Result<Self> {
        let knots = crate::open_uniform_knots(degree, control_points.len())?;
        Self::new(degree, knots, control_points)
    }

    /// The parameter domain `(t[p], t[-p-1])`.
    pub fn domain(&self) -> (f64, f64) {
        let p = self.degree;
        (self.knots[p], self.knots[self.knots.len() - p - 1])
    }

    pub fn start(&self) -> Vec2 {
        self.point(self.domain().0)
    }

    pub fn end(&self) -> Vec2 {
        self.point(self.domain().1)
    }

    /// `C(u)`; outside the domain the end polynomials extend the curve.
    pub fn point(&self, u: f64) -> Vec2 {
        self.derivative(u, 0)
    }

    /// The `order`-th derivative `C^(order)(u)` (zero above the degree).
    pub fn derivative(&self, u: f64, order: usize) -> Vec2 {
        let (p, span) = (self.degree, find_span(&self.knots, self.degree, u));
        with_derivatives(&self.knots, p, span, u, order, |basis| self.combined(span, &basis[order * (p + 1)..]))
    }

    /// `[C(u), C'(u), ..., C^(order)(u)]`.
    pub fn derivatives(&self, u: f64, order: usize) -> Vec<Vec2> {
        self.derivatives_on(find_span(&self.knots, self.degree, u), u, order)
    }

    /// [`derivatives`](Self::derivatives) from the left: at an interior
    /// breakpoint, the limits of the span that ends there rather than of
    /// the one that starts there (they differ where the knot's multiplicity
    /// lets the derivative jump). Elsewhere the same.
    pub fn left_derivatives(&self, u: f64, order: usize) -> Vec<Vec2> {
        self.derivatives_on(self.left_span(u), u, order)
    }

    /// The knot span that ends at `u` where `u` is an interior breakpoint,
    /// elsewhere the one that holds it.
    pub(crate) fn left_span(&self, u: f64) -> usize {
        let p = self.degree;
        let mut span = find_span(&self.knots, p, u);
        if self.knots[span] == u && u > self.knots[p] {
            span = (p..span).rev().find(|&i| self.knots[i] < self.knots[i + 1]).unwrap_or(span);
        }
        span
    }

    fn derivatives_on(&self, span: usize, u: f64, order: usize) -> Vec<Vec2> {
        with_derivatives(&self.knots, self.degree, span, u, order, |basis| basis.chunks_exact(self.degree + 1).map(|b| self.combined(span, b)).collect())
    }

    /// The control points `Q_i` of the `order`-th derivative, none above the
    /// degree: from those of the derivative before,
    /// `(p - r + 1) (Q_{i+1} - Q_i) / (t_{i+p+1} - t_{i+r})`, 0 where the
    /// basis function they weigh has no span. On span `k` those from
    /// `k - p` to `k - order` act.
    pub(crate) fn derivative_points(&self, order: usize) -> Vec<Vec2> {
        let (p, t) = (self.degree, &self.knots);
        if order > p {
            return Vec::new();
        }
        let mut q = self.control_points.clone();
        for r in 1..=order {
            q = (0..q.len() - 1)
                .map(|i| {
                    let width = t[i + p + 1] - t[i + r];
                    if width > 0.0 {
                        (q[i + 1] - q[i]) * ((p - r + 1) as f64 / width)
                    } else {
                        Vec2::zeros()
                    }
                })
                .collect();
        }
        q
    }

    /// The control points of knot span `span` by the values of its basis
    /// functions, or of one derivative of theirs.
    fn combined(&self, span: usize, basis: &[f64]) -> Vec2 {
        basis.iter().zip(&self.control_points[span - self.degree..=span]).map(|(&b, c)| c * b).sum()
    }

    pub fn points(&self, u: &[f64]) -> Vec<Vec2> {
        u.iter().map(|&v| self.point(v)).collect()
    }

    pub fn num_control_points(&self) -> usize {
        num_control_points(&self.knots, self.degree)
    }

    /// Signed curvature `κ = (C' × C'') / |C'|³` (no guard: a zero speed gives inf/NaN).
    pub fn curvature(&self, u: f64) -> f64 {
        let d = self.derivatives(u, 2);
        curvature(d[1], d[2])
    }

    /// `κ` and `dκ/ds` at `u` (no guard).
    pub fn curvature_and_slope(&self, u: f64) -> (f64, f64) {
        let d = self.derivatives(u, 3);
        curvature_and_slope(d[1], d[2], d[3])
    }

    /// `[κ, dκ/ds, d²κ/ds², d³κ/ds³]` at `u` (no guard), exact from the
    /// derivatives up to the fifth ([`curvature_and_derivatives`]). At an
    /// interior knot where one of them jumps, it is the value of the span
    /// that starts there, as [`derivatives`](Self::derivatives) takes it.
    pub fn curvature_and_derivatives(&self, u: f64) -> [f64; 4] {
        curvature_and_derivatives(&self.derivatives(u, 5))
    }

    /// The same curve run the other way, on the same domain `[a, b]`:
    /// `C'(u) = C(a + b - u)`, its control points in reverse order and its
    /// knots `a + b - t` in reverse order (the ends exactly `a` and `b`).
    pub fn reversed(&self) -> BSpline {
        let (a, b) = self.domain();
        let flip = |t: f64| if t == a { b } else if t == b { a } else { a + b - t };
        BSpline {
            degree: self.degree,
            knots: self.knots.iter().rev().map(|&t| flip(t)).collect(),
            control_points: self.control_points.iter().rev().copied().collect(),
        }
    }

    /// The same curve with the knot `u` inserted once (Boehm): one control
    /// point more, and every point of the curve where it was, to rounding.
    /// The `degree` control points around `u` are replaced by `degree + 1`
    /// on the lines between them, `Q_i = (1 - a_i) P_{i-1} + a_i P_i` with
    /// `a_i = (u - t_i) / (t_{i+p} - t_i)`; the others stay. `u` must lie
    /// strictly inside the domain and be a knot at most `degree` times once
    /// inserted.
    pub fn insert_knot(&self, u: f64) -> Result<BSpline> {
        let p = self.degree;
        let (lo, hi) = self.domain();
        // A NaN is not inside either.
        if !(lo < u && u < hi) {
            crate::bail!("A knot to insert must lie strictly inside the curve's domain.");
        }
        if self.knots.iter().filter(|&&t| t == u).count() >= p {
            crate::bail!("Interior knot multiplicity must not exceed the degree.");
        }
        // t_k <= u < t_{k+1}
        let k = find_span(&self.knots, p, u);
        let (t, points) = (&self.knots, &self.control_points);
        let control_points = (0..=points.len())
            .map(|i| {
                if i + p <= k {
                    points[i]
                } else if i > k {
                    points[i - 1]
                } else {
                    let a = (u - t[i]) / (t[i + p] - t[i]);
                    points[i - 1] * (1.0 - a) + points[i] * a
                }
            })
            .collect();
        let mut knots = t.clone();
        knots.insert(k + 1, u);
        Ok(BSpline { degree: p, knots, control_points })
    }

    /// The same curve written on `knots`, a refinement of its own: every
    /// knot of the curve is among them (as often as the curve has it), and
    /// each other one is inserted ([`Self::insert_knot`]), so the curve
    /// does not change, to rounding. The knots it comes back with are
    /// `knots`, value for value.
    pub fn refine(&self, knots: &[f64]) -> Result<BSpline> {
        if knots.iter().any(|k| k.is_nan()) || knots.windows(2).any(|w| w[1] < w[0]) {
            crate::bail!("Knot vector must be nondecreasing.");
        }
        // Both sorted: walk them together; what the curve lacks is inserted.
        let (mut extra, mut own) = (Vec::new(), self.knots.iter().peekable());
        for &k in knots {
            match own.peek() {
                Some(&&t) if t == k => {
                    own.next();
                }
                Some(&&t) if t < k => break,
                _ => extra.push(k),
            }
        }
        if own.next().is_some() {
            crate::bail!("The knots to refine to must hold every knot of the curve.");
        }
        let mut curve = self.clone();
        for u in extra {
            curve = curve.insert_knot(u)?;
        }
        Ok(curve)
    }
}

/// `a.x b.y - a.y b.x`.
pub fn cross(a: Vec2, b: Vec2) -> f64 {
    a.x * b.y - a.y * b.x
}

/// The unit normal to the right of a curve that runs along `tangent`: out of
/// the shape a counterclockwise outline encloses. Zero where the tangent has
/// no direction (a curve that stands still, or no number).
pub fn right_normal(tangent: Vec2) -> Vec2 {
    let speed = tangent.norm();
    if speed > 0.0 {
        Vec2::new(tangent.y, -tangent.x) / speed
    } else {
        Vec2::zeros()
    }
}

/// Signed curvature from the first two parametric derivatives,
/// `κ = (C' × C'') / |C'|³` (no guard: a zero speed gives inf/NaN).
pub fn curvature(d1: Vec2, d2: Vec2) -> f64 {
    cross(d1, d2) / d1.norm().powi(3)
}

/// Signed curvature ([`curvature`]) and its arc-length derivative from the
/// first three parametric derivatives: `dκ/ds = (b v² - 3ac)/v⁶`, with
/// `a = C' × C''`, `b = C' × C'''` and `c = C'·C''`.
pub fn curvature_and_slope(d1: Vec2, d2: Vec2, d3: Vec2) -> (f64, f64) {
    let v2 = d1.norm_squared();
    let a = cross(d1, d2);
    let b = cross(d1, d3);
    let c = d1.dot(&d2);
    (curvature(d1, d2), (b * v2 - 3.0 * a * c) / (v2 * v2 * v2))
}

/// Signed curvature and its first three derivatives along the arc,
/// `[κ, dκ/ds, d²κ/ds², d³κ/ds³]` (no guard), from `d = [C, C', ..., C⁽⁵⁾]`
/// at one parameter, as [`BSpline::derivatives`] gives them to order 5
/// (`C` itself is not read).
///
/// With `w = |C'|²`, `c = C'·C''` and `'` the derivative by the parameter,
/// `κ = N₀ / w^(3/2)` for `N₀ = C' × C''`. As `d/ds = w^(-1/2) d/du` and
/// `w' = 2c`, the `n`-th derivative along the arc is `N_n / w^(3(n+1)/2)`
/// with `N_(n+1) = N_n' w - 3(n+1) c N_n`; `N₁ = (C' × C''') w - 3 c N₀`
/// is the numerator of [`curvature_and_slope`].
pub fn curvature_and_derivatives(d: &[Vec2]) -> [f64; 4] {
    let (d1, d2, d3, d4, d5) = (d[1], d[2], d[3], d[4], d[5]);
    let w = d1.norm_squared();
    // N₀ and c with their derivatives by the parameter.
    let n0 = [cross(d1, d2), cross(d1, d3), cross(d2, d3) + cross(d1, d4), 2.0 * cross(d2, d4) + cross(d1, d5)];
    let c = [d1.dot(&d2), d2.dot(&d2) + d1.dot(&d3), 3.0 * d2.dot(&d3) + d1.dot(&d4)];
    // N₁ and its first two derivatives, N₂ and its first, then N₃.
    let n1 = [
        n0[1] * w - 3.0 * c[0] * n0[0],
        n0[2] * w - c[0] * n0[1] - 3.0 * c[1] * n0[0],
        n0[3] * w + c[0] * n0[2] - 4.0 * c[1] * n0[1] - 3.0 * c[2] * n0[0],
    ];
    let n2 = [n1[1] * w - 6.0 * c[0] * n1[0], n1[2] * w - 4.0 * c[0] * n1[1] - 6.0 * c[1] * n1[0]];
    let n3 = n2[1] * w - 9.0 * c[0] * n2[0];
    [curvature(d1, d2), n1[0] / w.powi(3), n2[0] / w.powf(4.5), n3 / w.powi(6)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quarter_circle_like_curve() {
        let p = vec![Vec2::new(0.0, 0.0), Vec2::new(1.0, 1.0), Vec2::new(2.0, 0.0)];
        let c = BSpline::uniform(2, p).unwrap();
        assert_eq!(c.start(), Vec2::new(0.0, 0.0));
        assert_eq!(c.end(), Vec2::new(2.0, 0.0));
        assert!((c.point(0.5) - Vec2::new(1.0, 0.5)).norm() < 1e-15);
        assert!((c.derivative(0.0, 1) - Vec2::new(2.0, 2.0)).norm() < 1e-14);
        assert!((c.derivative(0.3, 2) - Vec2::new(0.0, -4.0)).norm() < 1e-13);
        assert_eq!(c.derivative(0.3, 3), Vec2::zeros());
    }

    /// A tangent of any length has a unit normal to its right, and one
    /// without a direction none.
    #[test]
    fn the_right_normal_of_a_tangent() {
        for speed in [1e-100, 1e-13, 1.0, 1e100] {
            assert_eq!(right_normal(Vec2::new(0.0, speed)), Vec2::new(1.0, 0.0), "{speed:e}");
        }
        for none in [Vec2::zeros(), Vec2::new(f64::NAN, 1.0)] {
            assert_eq!(right_normal(none), Vec2::zeros());
        }
    }

    /// From the left, a breakpoint is the end of the span before it: the
    /// second derivative of a quadratic jumps there. Elsewhere, and at the
    /// domain's ends, it is the same as from the right.
    #[test]
    fn derivatives_from_the_left() {
        let p = vec![Vec2::new(0.0, 0.0), Vec2::new(1.0, 1.0), Vec2::new(2.0, 0.0), Vec2::new(3.0, 1.0)];
        let c = BSpline::uniform(2, p).unwrap();
        // Knots 0 0 0 0.5 1 1 1: the second derivative is constant on each
        // span, (-4, -12) on the first and (4, 12) on the second.
        assert!((c.left_derivatives(0.5, 2)[2] - c.derivative(0.25, 2)).norm() < 1e-12);
        assert!((c.derivatives(0.5, 2)[2] - c.derivative(0.75, 2)).norm() < 1e-12);
        assert!((c.derivative(0.25, 2) - Vec2::new(-4.0, -12.0)).norm() < 1e-12);
        for (a, b) in c.left_derivatives(0.5, 1).iter().zip(c.derivatives(0.5, 1)) {
            assert!((a - b).norm() < 1e-12);
        }
        for u in [0.0, 0.3, 1.0] {
            assert_eq!(c.left_derivatives(u, 2), c.derivatives(u, 2));
        }
    }

    /// The parabola y = x²/2 has `κ = (1+x²)^(-3/2)`, `dκ/ds = -3x/(1+x²)³`,
    /// `d²κ/ds² = (15x² - 3)/(1+x²)^(9/2)` and `d³κ/ds³ = (57x - 105x³)/(1+x²)⁶`.
    /// So do its curves: a quadratic, `x = 2u - 1`, without a derivative
    /// above the second, and one of degree 6 that runs along it at an
    /// uneven pace, `x = -1 + 2u + u²/2 - u³/2`, whose derivatives up to
    /// the fifth all count.
    #[test]
    fn curvature_and_its_derivatives_on_a_parabola() {
        // The Bernstein coefficients of degree n of a polynomial given by
        // its coefficients of 1, u, u², ...
        let choose = |n: usize, k: usize| (0..k).fold(1.0, |acc, i| acc * (n - i) as f64 / (i + 1) as f64);
        let bernstein = |power: &[f64], n: usize| -> Vec<f64> {
            (0..=n).map(|j| (0..=j.min(power.len() - 1)).map(|k| choose(j, k) / choose(n, k) * power[k]).sum()).collect()
        };
        let polynomial = |a: &[f64], u: f64| a.iter().rev().fold(0.0, |acc, c| acc * u + c);
        let x = [-1.0, 2.0, 0.5, -0.5];
        let mut y = [0.0; 7];
        for (i, a) in x.iter().enumerate() {
            for (j, b) in x.iter().enumerate() {
                y[i + j] += 0.5 * a * b;
            }
        }
        let points = bernstein(&x, 6).into_iter().zip(bernstein(&y, 6)).map(|(x, y)| Vec2::new(x, y)).collect();
        let sextic = BSpline::uniform(6, points).unwrap();
        let quadratic = BSpline::uniform(2, vec![Vec2::new(-1.0, 0.5), Vec2::new(0.0, -0.5), Vec2::new(1.0, 0.5)]).unwrap();
        let check = |curve: &BSpline, x_at: &dyn Fn(f64) -> f64| {
            for i in 0..=20 {
                let u = i as f64 / 20.0;
                let x = x_at(u);
                assert!((curve.point(u) - Vec2::new(x, 0.5 * x * x)).norm() < 1e-12, "on the parabola");
                let q = 1.0 + x * x;
                let want =
                    [q.powf(-1.5), -3.0 * x / q.powi(3), (15.0 * x * x - 3.0) / q.powf(4.5), (57.0 * x - 105.0 * x.powi(3)) / q.powi(6)];
                for (k, (got, want)) in curve.curvature_and_derivatives(u).into_iter().zip(want).enumerate() {
                    assert!((got - want).abs() < 1e-10, "degree {}, order {k} at x {x}: {got} against {want}", curve.degree);
                }
            }
        };
        check(&quadratic, &|u| 2.0 * u - 1.0);
        check(&sextic, &|u| polynomial(&x, u));
    }

    /// Each derivative along the arc is that of the one before, and the
    /// first two are [`curvature_and_slope`]'s: on the quintic on uneven
    /// knots, inside its spans, the central difference of each by the
    /// parameter, over the speed, is the next.
    #[test]
    fn each_derivative_along_the_arc_is_that_of_the_one_before() {
        let curve = uneven();
        let h = 1e-5;
        for u in [0.05, 0.22, 0.47, 0.61, 0.76, 0.95] {
            let here = curve.curvature_and_derivatives(u);
            let (before, after) = (curve.curvature_and_derivatives(u - h), curve.curvature_and_derivatives(u + h));
            let speed = curve.derivative(u, 1).norm();
            let (kappa, slope) = curve.curvature_and_slope(u);
            assert!((kappa - here[0]).abs() <= 1e-12 * kappa.abs().max(1.0) && (slope - here[1]).abs() <= 1e-12 * slope.abs().max(1.0));
            for n in 0..3 {
                let (difference, next) = ((after[n] - before[n]) / (2.0 * h * speed), here[n + 1]);
                assert!((difference - next).abs() <= 1e-6 * next.abs().max(1.0), "order {} at {u}: {difference} against {next}", n + 1);
            }
        }
    }

    /// At an interior knot the derivatives along the arc that jump there
    /// are those of the span that starts there: on a cubic, whose third
    /// derivative jumps at each knot, dκ/ds to d³κ/ds³ at a knot are their
    /// limits from the right, not those from the left; κ is the same from
    /// both.
    #[test]
    fn at_a_knot_the_derivatives_along_the_arc_are_those_after_it() {
        let points = (0..7).map(|i| Vec2::new(i as f64 / 6.0, 0.1 * (2.5 * i as f64).sin())).collect();
        let curve = BSpline::uniform(3, points).unwrap();
        assert_eq!(curve.knots[5], 0.5);
        let at = curve.curvature_and_derivatives(0.5);
        let right = curve.curvature_and_derivatives(0.5 + 1e-9);
        let left = curvature_and_derivatives(&curve.left_derivatives(0.5, 5));
        assert!((at[0] - left[0]).abs() < 1e-12 * at[0].abs().max(1.0));
        for n in 1..4 {
            let size = at[n].abs().max(left[n].abs());
            assert!((at[n] - right[n]).abs() < 1e-6 * size, "order {n}: {} against {} from the right", at[n], right[n]);
            assert!((at[n] - left[n]).abs() > 1e-2 * size, "order {n}: {} against {} from the left", at[n], left[n]);
        }
    }

    /// A quintic on uneven knots with a double knot.
    fn uneven() -> BSpline {
        let knots = crate::clamped_knots(5, &[0.1, 0.35, 0.35, 0.6, 0.62, 0.9]);
        let points = (0..12).map(|i| Vec2::new(i as f64 / 11.0, 0.1 * (2.5 * i as f64).sin() + 0.02 * (i * i) as f64)).collect();
        BSpline::new(5, knots, points).unwrap()
    }

    /// The largest distance between two curves at 2001 parameters.
    fn distance(a: &BSpline, b: &BSpline) -> f64 {
        (0..=2000).map(|i| (a.point(i as f64 / 2000.0) - b.point(i as f64 / 2000.0)).norm()).fold(0.0, f64::max)
    }

    /// A knot inserted, or many (refinement), leave the curve where it
    /// was, its derivatives too; the knots are those asked for, a knot
    /// already there inserted again included.
    #[test]
    fn inserting_knots_keeps_the_curve() {
        let curve = uneven();
        let once = curve.insert_knot(0.35).unwrap();
        assert_eq!(once.knots, crate::clamped_knots(5, &[0.1, 0.35, 0.35, 0.35, 0.6, 0.62, 0.9]));
        assert_eq!(once.control_points.len(), 13);
        assert!(distance(&curve, &once) < 1e-12);
        let knots = crate::clamped_knots(5, &[0.01, 0.1, 0.1, 0.2, 0.35, 0.35, 0.5, 0.6, 0.61, 0.62, 0.9, 0.99]);
        let refined = curve.refine(&knots).unwrap();
        assert_eq!(refined.knots, knots);
        assert!(distance(&curve, &refined) < 1e-12, "{:e}", distance(&curve, &refined));
        for u in [0.05, 0.3, 0.77] {
            for (a, b) in curve.derivatives(u, 3).iter().zip(refined.derivatives(u, 3)) {
                assert!((a - b).norm() < 1e-9 * a.norm().max(1.0));
            }
        }
        // Its own knots: the curve as it is.
        assert_eq!(curve.refine(&curve.knots).unwrap(), curve);
    }

    /// Reversed, a curve runs the other way through the same points, its
    /// ends exactly swapped; twice, it is itself to rounding.
    #[test]
    fn a_reversed_curve_runs_the_other_way() {
        let curve = uneven();
        let back = curve.reversed();
        assert_eq!((back.domain(), back.start(), back.end()), (curve.domain(), curve.end(), curve.start()));
        assert!((0..=1000).all(|i| (back.point(i as f64 / 1000.0) - curve.point(1.0 - i as f64 / 1000.0)).norm() < 1e-12));
        assert!(distance(&back.reversed(), &curve) < 1e-12);
    }

    /// A knot outside the domain, or one more than the degree allows, is
    /// not inserted; knots without every knot of the curve are no
    /// refinement of it.
    #[test]
    fn what_cannot_be_inserted_is_refused() {
        let curve = uneven();
        let inside = "A knot to insert must lie strictly inside the curve's domain.";
        for u in [0.0, 1.0, -0.5, 1.5, f64::NAN] {
            assert_eq!(curve.insert_knot(u).unwrap_err().0, inside, "{u}");
        }
        let mut c = curve.clone();
        for _ in 0..3 {
            c = c.insert_knot(0.35).unwrap();
        }
        assert_eq!(c.insert_knot(0.35).unwrap_err().0, "Interior knot multiplicity must not exceed the degree.");
        let without = crate::clamped_knots(5, &[0.1, 0.35, 0.6, 0.62, 0.9]);
        assert_eq!(curve.refine(&without).unwrap_err().0, "The knots to refine to must hold every knot of the curve.");
        let mut unordered = curve.knots.clone();
        unordered.swap(6, 9);
        assert_eq!(curve.refine(&unordered).unwrap_err().0, "Knot vector must be nondecreasing.");
        let mut beyond = curve.knots.clone();
        beyond.push(1.0);
        assert_eq!(curve.refine(&beyond).unwrap_err().0, inside);
    }

    /// Knots out of order, or a NaN among them anywhere, are no knot vector.
    #[test]
    fn knots_are_in_order() {
        let p = vec![Vec2::new(0.0, 0.0), Vec2::new(1.0, 1.0), Vec2::new(2.0, 0.0)];
        for knots in [[0.0, 0.0, 0.0, 1.0, 0.9, 1.0], [0.0, 0.0, 0.0, f64::NAN, 1.0, 1.0], [f64::NAN, 0.0, 0.0, 1.0, 1.0, 1.0]] {
            assert_eq!(BSpline::new(2, knots.to_vec(), p.clone()).unwrap_err().0, "Knot vector must be nondecreasing.", "{knots:?}");
        }
        assert!(BSpline::new(2, vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0], p).is_ok());
    }
}
