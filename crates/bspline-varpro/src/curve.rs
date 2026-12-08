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
