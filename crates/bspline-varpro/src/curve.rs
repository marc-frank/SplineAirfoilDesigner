//! Planar clamped B-spline curves.

use crate::basis::{basis_derivatives, find_span, num_control_points};
use crate::{Result, Vec2};

/// A planar B-spline `C(u) = Σ B_j(u) P_j` of degree `degree` on its knots.
#[derive(Debug, Clone, PartialEq)]
pub struct BSpline {
    pub degree: usize,
    pub knots: Vec<f64>,
    pub control_points: Vec<Vec2>,
}

impl BSpline {
    /// A curve; the knot count must be control points + degree + 1.
    pub fn new(degree: usize, knots: Vec<f64>, control_points: Vec<Vec2>) -> Result<Self> {
        if knots.len() != control_points.len() + degree + 1 || control_points.len() <= degree {
            crate::bail!("Knot vector length must be control points + degree + 1.");
        }
        // A NaN is in no order, so it is refused here too.
        if knots.iter().any(|k| k.is_nan()) || knots.windows(2).any(|w| w[1] < w[0]) {
            crate::bail!("Knot vector must be nondecreasing.");
        }
        Ok(BSpline { degree, knots, control_points })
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
        self.derivatives(u, order)[order]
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
        let p = self.degree;
        let mut span = find_span(&self.knots, p, u);
        if self.knots[span] == u && u > self.knots[p] {
            span = (p..span).rev().find(|&i| self.knots[i] < self.knots[i + 1]).unwrap_or(span);
        }
        self.derivatives_on(span, u, order)
    }

    fn derivatives_on(&self, span: usize, u: f64, order: usize) -> Vec<Vec2> {
        let p = self.degree;
        let ders = basis_derivatives(&self.knots, p, span, u, order);
        (0..=order).map(|k| ders[k].iter().enumerate().map(|(j, &b)| self.control_points[span - p + j] * b).sum()).collect()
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
        cross(d[1], d[2]) / d[1].norm().powi(3)
    }

    /// `κ` and `dκ/ds` at `u` (no guard).
    pub fn curvature_and_slope(&self, u: f64) -> (f64, f64) {
        let d = self.derivatives(u, 3);
        curvature_and_slope(d[1], d[2], d[3])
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

/// Signed curvature and its arc-length derivative from the first three
/// parametric derivatives: `κ = a/v³`, `dκ/ds = (b v² - 3ac)/v⁶`.
pub fn curvature_and_slope(d1: Vec2, d2: Vec2, d3: Vec2) -> (f64, f64) {
    let v2 = d1.norm_squared();
    let a = cross(d1, d2);
    let b = cross(d1, d3);
    let c = d1.dot(&d2);
    (a / v2.powf(1.5), (b * v2 - 3.0 * a * c) / (v2 * v2 * v2))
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
