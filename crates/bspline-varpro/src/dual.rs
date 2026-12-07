//! Numbers carrying one derivative, so that the basis functions give their
//! exact derivatives with respect to a knot.

use std::ops::{Add, Div, Mul, Neg, Sub};

/// What the basis algorithms compute with: `f64`, or a [`Dual`] to carry
/// a derivative through them.
pub(crate) trait Real:
    Copy + From<f64> + Add<Output = Self> + Sub<Output = Self> + Mul<Output = Self> + Div<Output = Self> + Neg<Output = Self>
{
    fn sqrt(self) -> Self;
}

impl Real for f64 {
    fn sqrt(self) -> f64 {
        f64::sqrt(self)
    }
}

/// `v + d ε` with `ε² = 0`: a value and its derivative in one direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Dual {
    pub v: f64,
    pub d: f64,
}

impl Dual {
    /// The variable itself: derivative 1.
    pub fn variable(v: f64) -> Dual {
        Dual { v, d: 1.0 }
    }
}

impl From<f64> for Dual {
    fn from(v: f64) -> Dual {
        Dual { v, d: 0.0 }
    }
}

impl Add for Dual {
    type Output = Dual;
    fn add(self, o: Dual) -> Dual {
        Dual { v: self.v + o.v, d: self.d + o.d }
    }
}

impl Sub for Dual {
    type Output = Dual;
    fn sub(self, o: Dual) -> Dual {
        Dual { v: self.v - o.v, d: self.d - o.d }
    }
}

impl Mul for Dual {
    type Output = Dual;
    fn mul(self, o: Dual) -> Dual {
        Dual { v: self.v * o.v, d: self.d * o.v + self.v * o.d }
    }
}

impl Div for Dual {
    type Output = Dual;
    fn div(self, o: Dual) -> Dual {
        let v = self.v / o.v;
        Dual { v, d: (self.d - v * o.d) / o.v }
    }
}

impl Neg for Dual {
    type Output = Dual;
    fn neg(self) -> Dual {
        Dual { v: -self.v, d: -self.d }
    }
}

impl Real for Dual {
    fn sqrt(self) -> Dual {
        let v = self.v.sqrt();
        Dual { v, d: if v > 0.0 { self.d / (2.0 * v) } else { 0.0 } }
    }
}

/// `values` as constants, with the one at `variable` the variable.
pub(crate) fn seeded(values: &[f64], variable: usize) -> Vec<Dual> {
    values.iter().enumerate().map(|(i, &v)| if i == variable { Dual::variable(v) } else { Dual::from(v) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carries_the_derivative() {
        let x = Dual::variable(3.0);
        let f = (x * x + Dual::from(1.0)) / (x - Dual::from(1.0));
        // (x² + 1) / (x - 1): derivative (x² - 2x - 1) / (x - 1)² = 2 / 4 at 3.
        assert_eq!(f.v, 5.0);
        assert!((f.d - 0.5).abs() < 1e-15);
        let r = (x * Dual::from(3.0)).sqrt();
        assert_eq!(r.v, 3.0);
        assert!((r.d - 0.5).abs() < 1e-15);
    }
}
