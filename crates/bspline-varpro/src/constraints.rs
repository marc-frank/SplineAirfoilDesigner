//! Linear equality constraints `C(θ) P = d` on stacked control points.
//!
//! A chain of clamped sections is joined at junctions. Where section `a`
//! ends and section `b` starts, the end points coincide and derivatives up
//! to the junction order are linked. Geometric continuity `G^k` lets the
//! curves agree after a local reparameterization; parametric continuity
//! `C^k` is the special case below with `α` the ratio of the sections'
//! parameter intervals and `b = c = 0`. Neither section is the reference: both are
//! reparameterized towards each other by the same amounts, the ending one
//! with `φ' = α^-½`, `φ'' = -b/2`, `φ''' = -c/2` and the starting one with
//! `φ' = α^½`, `φ'' = b/2`, `φ''' = c/2`:
//!
//! ```text
//! G1:  α^-½ C_a'                              = α^½ C_b'
//! G2:  α^-1 C_a''  - b/2 C_a'                 = α   C_b''  + b/2 C_b'
//! G3:  α^-3/2 C_a''' - 3b/2 α^-½ C_a'' - c/2 C_a' = α^3/2 C_b''' + 3b/2 α^½ C_b'' + c/2 C_b'
//! ```
//!
//! These are the junctions of `C_a' = α C_b'`, `C_a'' = α² C_b'' + β C_b'`,
//! `C_a''' = α³ C_b''' + 3αβ C_b'' + γ C_b'` with `β = b α(1+α)/2` and
//! `γ = 3bαβ/2 + c (1+α) α^3/2 / 2`. Written this way, listing the points
//! from the other end only swaps the sections and turns `(ln α, b, c)` into
//! `(-ln α, b, -c)`: a fit does not depend on the direction of its points,
//! and a symmetric outline gets a symmetric curve (`α = 1`, `c = 0`)
//! without being asked to.
//!
//! Each section runs over `u ∈ [0, 1]`, but its points take an interval
//! `T_s = Σ |ΔD|^e` of the parameterization they are given (exponent `e`,
//! [`parameter_measure`]: 0.5 centripetal, 1 chord length), and the
//! sections' intervals differ. A parametric join is the one of a single
//! curve over that parameter, cut where the sections meet:
//! `C_a^(r)(1) / T_a^r = C_b^(r)(0) / T_b^r`, the rows above with
//! `α = ρ = T_a / T_b` fixed, `ρ^-r/2 C_a^(r) = ρ^r/2 C_b^(r)`. Equating
//! the derivatives themselves would ask the section of the shorter interval
//! to cross the join as fast per unit of `u` as the other: where the cut
//! falls, not the curve, would shape the join. The intervals are those of
//! the data's own parameterization, not their lengths: with centripetal
//! parameters the points imply the speed ratio `T_a / T_b`, and a length
//! ratio would ask the join for another. Reversing the points turns `ρ`
//! into `1/ρ` and the rows into themselves, and sections of equal
//! intervals still get equal derivatives.
//!
//! `C` is linear in the control points for any shape parameters, so the fit stays separable per
//! coordinate. `α` is kept within a factor [`ALPHA_RANGE`] of the interval
//! between 1 (equal derivatives) and the ratio `ρ` (the parametric join):
//! `ln α = m + h·tanh(a/h)`. Unbounded, `α` could collapse to 0 and make the
//! join degenerate (any curvature satisfies "G2" at zero speed).

use std::fmt;
use std::str::FromStr;

use nalgebra::DMatrix;

use crate::basis::{derivatives_of, find_span, num_control_points, parameter_measure};
use crate::chain::shared_junctions;
use crate::dual::{seeded, Real};
use crate::{bail, Error, Result, Vec2};

/// Factor by which a geometric junction's speed ratio may leave `[1, ratio]`.
pub const ALPHA_RANGE: f64 = 10.0;

/// Continuity where one section ends and the next begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Junction {
    /// Derivative order linked across the junction (0-3).
    pub order: usize,
    /// Geometric `G^k` (true) or parametric `C^k` (false).
    pub geometric: bool,
    /// Pin the junction to the data point its sections share. Sections
    /// that share no point have no point to pin it to: their junction is
    /// fitted either way.
    pub fixed: bool,
}

impl Junction {
    pub fn new(order: usize, geometric: bool, fixed: bool) -> Result<Self> {
        if order > 3 {
            bail!("Continuity order must be between 0 and 3.");
        }
        Ok(Junction { order, geometric, fixed })
    }

    /// `G2`, `C1`, ...
    pub fn label(&self) -> String {
        self.to_string()
    }
}

impl fmt::Display for Junction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", if self.geometric { 'G' } else { 'C' }, self.order)
    }
}

impl FromStr for Junction {
    type Err = Error;

    /// `"G2"` (geometric) or `"C1"` (parametric), case-insensitive; fixed.
    fn from_str(spec: &str) -> Result<Self> {
        let mut chars = spec.chars();
        match (chars.next().map(|c| c.to_ascii_uppercase()), chars.next(), chars.next()) {
            (Some(kind @ ('C' | 'G')), Some(digit), None) if digit.is_ascii_digit() => {
                Junction::new(digit.to_digit(10).unwrap() as usize, kind == 'G', true)
            }
            _ => bail!("Invalid continuity {spec:?}; use e.g. 'G2' or 'C1'."),
        }
    }
}

/// Conditions at the start or end of the whole chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct End {
    /// Interpolate the first / last data point.
    pub fixed: bool,
}

impl Default for End {
    fn default() -> Self {
        End { fixed: true }
    }
}

/// Fewest control points per section so that the end conditions of a
/// section do not overlap: `max(p + 1, order_left + order_right + 2)`.
pub fn minimum_control_points(junction_orders: &[usize], degree: usize) -> Vec<usize> {
    let mut orders = vec![0];
    orders.extend_from_slice(junction_orders);
    orders.push(0);
    orders.windows(2).map(|w| (degree + 1).max(w[0] + w[1] + 2)).collect()
}

/// Coefficients `(end, start)` with `C^(r)(1) = end · P[-r-1:]` and
/// `C^(r)(0) = start · P[:r+1]` of a clamped curve.
pub fn end_derivative_coefficients(knots: &[f64], degree: usize, order: usize) -> Result<(Vec<f64>, Vec<f64>)> {
    if order == 0 {
        return Ok((vec![1.0], vec![1.0]));
    }
    if order > degree {
        bail!("Derivative order {order} exceeds the spline degree {degree}.");
    }
    Ok(end_coefficients_of(knots, knots, degree, order))
}

/// The derivatives of [`end_derivative_coefficients`] (order 1 or more)
/// with respect to `knots[knot]`, exact.
pub(crate) fn end_coefficient_derivatives(knots: &[f64], degree: usize, order: usize, knot: usize) -> (Vec<f64>, Vec<f64>) {
    let (end, start) = end_coefficients_of(&seeded(knots, knot), knots, degree, order);
    (end.iter().map(|c| c.d).collect(), start.iter().map(|c| c.d).collect())
}

/// [`end_derivative_coefficients`] in any [`Real`] (`values` the knots as
/// numbers, for the spans).
fn end_coefficients_of<T: Real>(knots: &[T], values: &[f64], degree: usize, order: usize) -> (Vec<T>, Vec<T>) {
    let p = degree;
    let w = p + 1;
    let n = num_control_points(values, p);
    let end_span = find_span(values, p, values[values.len() - 1]);
    let end = derivatives_of(knots, p, end_span, knots[knots.len() - 1], order);
    let start_span = find_span(values, p, values[0]);
    let start = derivatives_of(knots, p, start_span, knots[0], order);
    // Basis j of a span is control point span - p + j.
    let end_coef = (n - order - 1..n).map(|i| end[order * w + i + p - end_span]).collect();
    let start_coef = (0..=order).map(|i| start[order * w + i + p - start_span]).collect();
    (end_coef, start_coef)
}

/// `(centre, half width)` of the allowed `ln α` for an interval ratio.
fn alpha_range(ratio: f64) -> (f64, f64) {
    let log_range = ALPHA_RANGE.ln();
    let low = ratio.ln().min(0.0) - log_range;
    let high = ratio.ln().max(0.0) + log_range;
    (0.5 * (low + high), 0.5 * (high - low))
}

/// `(α, dα/da)` of a junction's speed-ratio parameter.
fn alpha(a: f64, ratio: f64) -> (f64, f64) {
    let (centre, half) = alpha_range(ratio);
    let x = (a / half).tanh();
    let alpha = (centre + half * x).exp();
    (alpha, alpha * (1.0 - x * x))
}

/// Inverse of [`alpha`], clipped just inside the allowed range.
fn alpha_parameter(alpha: f64, ratio: f64) -> f64 {
    let (centre, half) = alpha_range(ratio);
    half * ((alpha.ln() - centre) / half).clamp(-0.999, 0.999).atanh()
}

/// Which shape parameter a slot of `θ` holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    Alpha,
    Beta,
    Gamma,
}

/// `C(θ)`, `d` and the derivatives `∂C/∂θ_i` (`d` does not depend on `θ`).
#[derive(Debug, Clone)]
pub struct Constraints {
    pub c: DMatrix<f64>,
    pub d: DMatrix<f64>,
    pub dc: Vec<DMatrix<f64>>,
}

/// Builds the junction and end constraints of a section chain.
///
/// `θ` holds, for each geometric junction of order `k >= 1` in order, the
/// `α` parameter, then `b` (`k >= 2`) and `c` (`k = 3`).
#[derive(Debug, Clone)]
pub struct ChainConstraints {
    degree: usize,
    junctions: Vec<Junction>,
    start: End,
    end: End,
    offsets: Vec<usize>,
    /// First and last data point of every section.
    ends: Vec<(Vec2, Vec2)>,
    /// Whether each junction's sections share its point.
    shared: Vec<bool>,
    /// Parameter interval of every section's points (positive).
    measures: Vec<f64>,
    /// `(end, start)` derivative coefficients per section and order 0..=3.
    coefficients: Vec<Vec<(Vec<f64>, Vec<f64>)>>,
    slots: Vec<(usize, Shape)>,
}

impl ChainConstraints {
    /// The constraints of sections whose points are parameterized with
    /// exponent `parameterization` ([`centripetal_parameters`]: 0.5
    /// centripetal, 1 chord length), which sets each section's interval.
    /// A section whose points all coincide is an error.
    ///
    /// [`centripetal_parameters`]: crate::centripetal_parameters
    pub fn new(
        sections: &[Vec<Vec2>],
        knots: &[Vec<f64>],
        degree: usize,
        junctions: Vec<Junction>,
        start: End,
        end: End,
        parameterization: f64,
    ) -> Result<Self> {
        if junctions.len() + 1 != sections.len() {
            bail!("Need one junction per pair of consecutive sections.");
        }
        for (j, junction) in junctions.iter().enumerate() {
            if junction.order > degree {
                bail!("Junction {j}: continuity order exceeds the degree.");
            }
        }
        let counts: Vec<usize> = knots.iter().map(|k| num_control_points(k, degree)).collect();
        let orders: Vec<usize> = junctions.iter().map(|j| j.order).collect();
        for (s, (&n, need)) in counts.iter().zip(minimum_control_points(&orders, degree)).enumerate() {
            if n < need {
                bail!("Section {s} needs at least {need} control points for its end conditions.");
            }
        }
        let mut offsets = vec![0];
        for n in &counts {
            offsets.push(offsets.last().unwrap() + n);
        }
        let coefficients = knots
            .iter()
            .map(|k| (0..=degree.min(3)).map(|r| end_derivative_coefficients(k, degree, r)).collect::<Result<_>>())
            .collect::<Result<_>>()?;
        // A section whose points all coincide takes no interval of the
        // parameter: as part of one curve it would be a point, which no
        // junction of order 1 or more can join, and its weights would divide
        // by zero. There is nothing of it to fit.
        let measures: Vec<f64> = sections.iter().map(|s| parameter_measure(s, parameterization)).collect();
        if let Some(s) = measures.iter().position(|&m| m == 0.0) {
            bail!("Section {s} has no length: its points all coincide.");
        }
        let slots = junctions
            .iter()
            .enumerate()
            .filter(|(_, jn)| jn.geometric)
            .flat_map(|(j, jn)| [Shape::Alpha, Shape::Beta, Shape::Gamma].into_iter().take(jn.order).map(move |s| (j, s)))
            .collect();
        Ok(ChainConstraints {
            degree,
            junctions,
            start,
            end,
            offsets,
            ends: sections.iter().map(|s| (s[0], s[s.len() - 1])).collect(),
            shared: shared_junctions(sections),
            measures,
            coefficients,
            slots,
        })
    }

    pub fn junctions(&self) -> &[Junction] {
        &self.junctions
    }

    pub fn num_params(&self) -> usize {
        self.slots.len()
    }

    /// The parameter interval `Σ |ΔD|^e` of every section's points: fixed
    /// by the data, whatever the fit does.
    pub fn measures(&self) -> &[f64] {
        &self.measures
    }

    fn ratio(&self, junction: usize) -> f64 {
        self.measures[junction] / self.measures[junction + 1]
    }

    /// Start values: each `α` at its sections' interval ratio, `b = c = 0`.
    pub fn initial_params(&self) -> Vec<f64> {
        self.slots
            .iter()
            .map(|&(j, shape)| if shape == Shape::Alpha { alpha_parameter(self.ratio(j), self.ratio(j)) } else { 0.0 })
            .collect()
    }

    /// `ln(α/ratio)` per `α` slot and its derivative `(dα/da)/α` with
    /// respect to that slot: `(slot index, value, derivative)`.
    pub fn alpha_deviations(&self, theta: &[f64]) -> Vec<(usize, f64, f64)> {
        self.slots
            .iter()
            .enumerate()
            .filter(|(_, (_, shape))| *shape == Shape::Alpha)
            .map(|(i, &(j, _))| {
                let ratio = self.ratio(j);
                let (alpha, dalpha) = alpha(theta[i], ratio);
                (i, (alpha / ratio).ln(), dalpha / alpha)
            })
            .collect()
    }

    pub fn num_alpha(&self) -> usize {
        self.slots.iter().filter(|(_, s)| *s == Shape::Alpha).count()
    }

    /// `(α, b, c)` per junction: `(ρ, 0, 0)` for parametric joins, with
    /// `ρ` the interval ratio of their sections, and `(1, 0, 0)` for order 0.
    pub fn shape_values(&self, theta: &[f64]) -> Vec<[f64; 3]> {
        let mut values: Vec<[f64; 3]> = self
            .junctions
            .iter()
            .enumerate()
            .map(|(j, jn)| [if jn.order > 0 && !jn.geometric { self.ratio(j) } else { 1.0 }, 0.0, 0.0])
            .collect();
        for (i, &(j, shape)) in self.slots.iter().enumerate() {
            match shape {
                Shape::Alpha => values[j][0] = alpha(theta[i], self.ratio(j)).0,
                Shape::Beta => values[j][1] = theta[i],
                Shape::Gamma => values[j][2] = theta[i],
            }
        }
        values
    }

    fn slot(&self, junction: usize, shape: Shape) -> Option<usize> {
        self.slots.iter().position(|&s| s == (junction, shape))
    }

    /// Row with the order-`r` end (`at_end`) or start coefficients of a
    /// section, from a table like [`Self::coefficients`].
    fn place(&self, table: &[Vec<(Vec<f64>, Vec<f64>)>], row: &mut [f64], section: usize, order: usize, at_end: bool, scale: f64) {
        let (end, start) = &table[section][order];
        if at_end {
            let stop = self.offsets[section + 1];
            for (k, c) in end.iter().enumerate() {
                row[stop - order - 1 + k] += scale * c;
            }
        } else {
            let first = self.offsets[section];
            for (k, c) in start.iter().enumerate() {
                row[first + k] += scale * c;
            }
        }
    }

    /// `C(θ)`, `d` and `∂C/∂θ`.
    pub fn build(&self, theta: &[f64]) -> Constraints {
        self.assemble(theta, &self.coefficients)
    }

    /// `∂C/∂t` for the knot `knots[knot]` of section `section` (the knot
    /// vector the constraints were built on), exact. `C` is linear in the
    /// sections' end-derivative coefficients, so it is `C` assembled from
    /// their derivatives; `d` does not depend on the knots.
    pub(crate) fn knot_derivative(&self, theta: &[f64], knots: &[f64], section: usize, knot: usize) -> Option<DMatrix<f64>> {
        let zeros = |orders: &Vec<(Vec<f64>, Vec<f64>)>| orders.iter().map(|(e, s)| (vec![0.0; e.len()], vec![0.0; s.len()])).collect();
        let mut table: Vec<Vec<(Vec<f64>, Vec<f64>)>> = self.coefficients.iter().map(zeros).collect();
        let mut any = false;
        for order in 1..self.coefficients[section].len() {
            let derivative = end_coefficient_derivatives(knots, self.degree, order, knot);
            any |= derivative.0.iter().chain(&derivative.1).any(|&v| v != 0.0);
            table[section][order] = derivative;
        }
        any.then(|| self.assemble(theta, &table).c)
    }

    /// `C(θ)`, `d` and `∂C/∂θ` from a table of end-derivative coefficients.
    fn assemble(&self, theta: &[f64], table: &[Vec<(Vec<f64>, Vec<f64>)>]) -> Constraints {
        let total = *self.offsets.last().unwrap();
        let mut rows: Vec<Vec<f64>> = Vec::new();
        let mut values: Vec<Vec2> = Vec::new();
        let mut derivatives: Vec<Vec<(usize, Vec<f64>)>> = Vec::new();
        let new_row = || vec![0.0; total];
        let mut add = |row: Vec<f64>, value: Vec2, drow: Vec<(usize, Vec<f64>)>| {
            rows.push(row);
            values.push(value);
            derivatives.push(drow);
        };
        let last = self.ends.len() - 1;
        if self.start.fixed {
            let mut row = new_row();
            self.place(table, &mut row, 0, 0, false, 1.0);
            add(row, self.ends[0].0, vec![]);
        }
        if self.end.fixed {
            let mut row = new_row();
            self.place(table, &mut row, last, 0, true, 1.0);
            add(row, self.ends[last].1, vec![]);
        }
        for (j, jn) in self.junctions.iter().enumerate() {
            let (a, b) = (j, j + 1);
            let mut row = new_row();
            self.place(table, &mut row, a, 0, true, 1.0);
            self.place(table, &mut row, b, 0, false, -1.0);
            add(row, Vec2::zeros(), vec![]);
            // Pinned to the point both sections hold. Between sections that
            // share no point, the last point of one or the first of the other
            // would make that section the reference: there is none to pin to.
            if jn.fixed && self.shared[j] {
                let mut row = new_row();
                self.place(table, &mut row, a, 0, true, 1.0);
                add(row, self.ends[a].1, vec![]);
            }
            if jn.order == 0 {
                continue;
            }
            let (ia, ib, ig) = (self.slot(j, Shape::Alpha), self.slot(j, Shape::Beta), self.slot(j, Shape::Gamma));
            // A parametric join has no slot: its α is the interval ratio, the
            // join of one curve over the data's parameter.
            let (al, dal) = ia.map_or((self.ratio(j), 0.0), |i| alpha(theta[i], self.ratio(j)));
            let be = ib.map_or(0.0, |i| theta[i]);
            let ga = ig.map_or(0.0, |i| theta[i]);
            let start_row = |order: usize| {
                let mut row = new_row();
                self.place(table, &mut row, b, order, false, 1.0);
                row
            };
            let end_row = |order: usize| {
                let mut row = new_row();
                self.place(table, &mut row, a, order, true, 1.0);
                row
            };
            let combine = |base: Vec<f64>, terms: &[(f64, &Vec<f64>)]| -> Vec<f64> {
                let mut row = base;
                for (scale, other) in terms {
                    for (r, o) in row.iter_mut().zip(other.iter()) {
                        *r += scale * o;
                    }
                }
                row
            };
            // Each side reparameterized towards the other: p = α^-½ on the
            // ending section, q = α^½ on the starting one; w = d ln α / da.
            let (p, q, w) = (al.powf(-0.5), al.sqrt(), dal / al);
            let (e1, s1) = (end_row(1), start_row(1));
            let (e2, s2) = if jn.order >= 2 { (end_row(2), start_row(2)) } else { (vec![], vec![]) };
            let (e3, s3) = if jn.order >= 3 { (end_row(3), start_row(3)) } else { (vec![], vec![]) };
            let sum = |terms: &[(f64, &Vec<f64>)]| combine(new_row(), terms);

            let row = sum(&[(p, &e1), (-q, &s1)]);
            let drow = ia.map(|i| vec![(i, sum(&[(-0.5 * p * w, &e1), (-0.5 * q * w, &s1)]))]).unwrap_or_default();
            add(row, Vec2::zeros(), drow);
            if jn.order >= 2 {
                let row = sum(&[(p * p, &e2), (-q * q, &s2), (-0.5 * be, &e1), (-0.5 * be, &s1)]);
                let drow = match (ia, ib) {
                    (Some(ia), Some(ib)) => {
                        vec![(ia, sum(&[(-p * p * w, &e2), (-q * q * w, &s2)])), (ib, sum(&[(-0.5, &e1), (-0.5, &s1)]))]
                    }
                    _ => vec![],
                };
                add(row, Vec2::zeros(), drow);
            }
            if jn.order >= 3 {
                let row = sum(&[
                    (p * p * p, &e3),
                    (-q * q * q, &s3),
                    (-1.5 * be * p, &e2),
                    (-1.5 * be * q, &s2),
                    (-0.5 * ga, &e1),
                    (-0.5 * ga, &s1),
                ]);
                let drow = match (ia, ib, ig) {
                    (Some(ia), Some(ib), Some(ig)) => vec![
                        (
                            ia,
                            sum(&[
                                (-1.5 * p * p * p * w, &e3),
                                (-1.5 * q * q * q * w, &s3),
                                (0.75 * be * p * w, &e2),
                                (-0.75 * be * q * w, &s2),
                            ]),
                        ),
                        (ib, sum(&[(-1.5 * p, &e2), (-1.5 * q, &s2)])),
                        (ig, sum(&[(-0.5, &e1), (-0.5, &s1)])),
                    ],
                    _ => vec![],
                };
                add(row, Vec2::zeros(), drow);
            }
        }
        let c = DMatrix::from_fn(rows.len(), total, |r, k| rows[r][k]);
        let d = DMatrix::from_fn(values.len(), 2, |r, k| values[r][k]);
        let dc = (0..self.num_params())
            .map(|i| {
                let mut m = DMatrix::zeros(rows.len(), total);
                for (r, drow) in derivatives.iter().enumerate() {
                    for (slot, values) in drow {
                        if *slot == i {
                            m.row_mut(r).copy_from_slice(values);
                        }
                    }
                }
                m
            })
            .collect();
        Constraints { c, d, dc }
    }

    /// The stacked control-point offsets of the sections.
    pub fn offsets(&self) -> &[usize] {
        &self.offsets
    }

    pub fn degree(&self) -> usize {
        self.degree
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{open_uniform_knots, BSpline, CENTRIPETAL};

    #[test]
    fn coefficients_reproduce_end_derivatives() {
        let t = crate::clamped_knots(5, &[0.1, 0.3, 0.3, 0.7]);
        let n = t.len() - 6;
        let p: Vec<Vec2> = (0..n).map(|i| Vec2::new(i as f64, ((i * i) % 7) as f64)).collect();
        let curve = BSpline::new(5, t.clone(), p.clone()).unwrap();
        for r in 0..=3 {
            let (end, start) = end_derivative_coefficients(&t, 5, r).unwrap();
            let e: Vec2 = end.iter().enumerate().map(|(k, c)| p[n - r - 1 + k] * *c).sum();
            let s: Vec2 = start.iter().enumerate().map(|(k, c)| p[k] * *c).sum();
            assert!((e - curve.derivative(1.0, r)).norm() < 1e-9 * (1.0 + e.norm()));
            assert!((s - curve.derivative(0.0, r)).norm() < 1e-9 * (1.0 + s.norm()));
        }
    }

    #[test]
    fn parsing_and_minimums() {
        let j: Junction = "g2".parse().unwrap();
        assert_eq!(j.label(), "G2");
        assert!("X2".parse::<Junction>().is_err());
        assert_eq!(minimum_control_points(&[3], 5), vec![6, 6]);
        assert_eq!(minimum_control_points(&[3, 3], 1), vec![5, 8, 5]);
        assert_eq!(minimum_control_points(&[], 2), vec![3]);
    }

    /// Listed from the other end, the same control points meet the same
    /// junction with `(a, b, c)` as `(-a, b, -c)`: neither section is the
    /// reference.
    #[test]
    fn a_geometric_junction_has_no_direction() {
        let first: Vec<Vec2> = (0..10).map(|i| Vec2::new(1.0 - i as f64 / 9.0, 0.1 * (i as f64).sin())).collect();
        let mut second: Vec<Vec2> = (0..14).map(|i| Vec2::new(i as f64 / 13.0, -0.05 * (i as f64).cos())).collect();
        second[0] = first[9];
        let backwards = |s: &[Vec2]| s.iter().rev().copied().collect::<Vec<_>>();
        let knots = vec![open_uniform_knots(5, 9).unwrap(); 2];
        let junction = vec![Junction::new(3, true, false).unwrap()];
        let free = End { fixed: false };
        let forward = ChainConstraints::new(&[first.clone(), second.clone()], &knots, 5, junction.clone(), free, free, CENTRIPETAL).unwrap();
        let reverse = ChainConstraints::new(&[backwards(&second), backwards(&first)], &knots, 5, junction, free, free, CENTRIPETAL).unwrap();
        let control: Vec<f64> = (0..18).map(|i| ((i * i * 7 + 3) % 11) as f64 - 0.37 * i as f64).collect();
        let listed_back: Vec<f64> = control.iter().rev().copied().collect();
        let (a, b, c) = (0.3, -0.2, 0.15);
        let one = forward.build(&[a, b, c]).c * DMatrix::from_column_slice(18, 1, &control);
        let other = reverse.build(&[-a, b, -c]).c * DMatrix::from_column_slice(18, 1, &listed_back);
        // Rows: the common point, then orders 1 to 3 (the even order turns its sign).
        assert_eq!(one.nrows(), 4);
        for (row, sign) in [(0, -1.0), (1, 1.0), (2, -1.0), (3, 1.0)] {
            assert!((one[(row, 0)] - sign * other[(row, 0)]).abs() < 1e-9 * (1.0 + one[(row, 0)].abs()), "row {row}: {} {}", one[(row, 0)], other[(row, 0)]);
        }
    }

    /// Points along the x axis from `x0`, `count` of them `step` apart: a
    /// section whose interval in exponent `e` is `(count - 1) * step^e`.
    fn line(x0: f64, count: usize, step: f64) -> Vec<Vec2> {
        (0..count).map(|i| Vec2::new(x0 + i as f64 * step, 0.0)).collect()
    }

    /// Control points of one degree-5 Bézier curve cut at `t` (de
    /// Casteljau): the pieces over `[0, t]` and `[t, 1]`, each on `[0, 1]`.
    fn cut_bezier(control: &[Vec2], t: f64) -> (Vec<Vec2>, Vec<Vec2>) {
        let mut rows = vec![control.to_vec()];
        while rows.last().unwrap().len() > 1 {
            let last = rows.last().unwrap();
            rows.push(last.windows(2).map(|w| w[0] * (1.0 - t) + w[1] * t).collect());
        }
        let first = rows.iter().map(|r| r[0]).collect();
        let second = rows.iter().rev().map(|r| r[r.len() - 1]).collect();
        (first, second)
    }

    /// A parametric join is that of one curve over the data's parameter: a
    /// Bézier curve cut at `t` meets every row of C3 exactly when the
    /// sections' intervals in the points' parameterization are as `t` to
    /// `1 - t`, centripetal or chord length, and not when they are measured
    /// in the other one.
    #[test]
    fn a_parametric_junction_is_one_curve_cut_by_its_parameter() {
        let curve: Vec<Vec2> = (0..6).map(|i| Vec2::new(i as f64, ((i * i * 3) % 5) as f64 - 1.7)).collect();
        let knots = vec![open_uniform_knots(5, 6).unwrap(); 2];
        let junction = vec![Junction::new(3, false, false).unwrap()];
        let free = End { fixed: false };
        // Ten steps of a section whose interval in exponent `e` is `m`.
        let step = |m: f64, e: f64| (m / 10.0).powf(1.0 / e);
        let residual = |t: f64, measures: (f64, f64), e: f64, built: f64| {
            let (a, b) = cut_bezier(&curve, t);
            let (first, second) = (step(measures.0, e), step(measures.1, e));
            let sections = [line(0.0, 11, first), line(10.0 * first, 11, second)];
            let chain = ChainConstraints::new(&sections, &knots, 5, junction.clone(), free, free, built).unwrap();
            let rows = chain.build(&[]);
            let p = DMatrix::from_fn(12, 2, |i, k| if i < 6 { a[i][k] } else { b[i - 6][k] });
            (rows.c * p).abs().max()
        };
        for (e, other) in [(CENTRIPETAL, 1.0), (1.0, CENTRIPETAL)] {
            assert!(residual(0.3, (0.3, 0.7), e, e) < 1e-12, "{e}: {:e}", residual(0.3, (0.3, 0.7), e, e));
            assert!(residual(0.8, (2.4, 0.6), e, e) < 1e-12, "{e}: {:e}", residual(0.8, (2.4, 0.6), e, e));
            assert!(residual(0.5, (1.0, 1.0), e, e) < 1e-12);
            // Cut at another place than the intervals say, the rows see the kink.
            assert!(residual(0.3, (0.5, 0.5), e, e) > 1e-2);
            // Measured in the other parameterization, the intervals are not the cut's.
            assert!(residual(0.3, (0.3, 0.7), e, other) > 1e-2, "{e}: {:e}", residual(0.3, (0.3, 0.7), e, other));
        }
    }

    /// A parametric junction between sections of intervals `T_a`, `T_b`
    /// asks `ρ^-r/2 C_a^(r)(1) = ρ^r/2 C_b^(r)(0)`, `ρ = T_a / T_b`, not
    /// equal derivatives; listed from the other end it asks the same of the
    /// same control points; between sections of equal intervals it equates
    /// the derivatives.
    #[test]
    fn a_parametric_junction_has_no_direction() {
        let first: Vec<Vec2> = (0..10).map(|i| Vec2::new(1.0 - i as f64 / 9.0, 0.1 * (i as f64).sin())).collect();
        let mut second: Vec<Vec2> = (0..14).map(|i| Vec2::new(1.7 * i as f64 / 13.0, -0.05 * (i as f64).cos())).collect();
        second[0] = first[9];
        let backwards = |s: &[Vec2]| s.iter().rev().copied().collect::<Vec<_>>();
        let knots = vec![open_uniform_knots(5, 9).unwrap(); 2];
        let control: Vec<f64> = (0..18).map(|i| ((i * i * 7 + 3) % 11) as f64 - 0.37 * i as f64).collect();
        let listed_back: Vec<f64> = control.iter().rev().copied().collect();
        let free = End { fixed: false };
        // The row of order `r` with the end and start coefficients scaled.
        let scaled = |r: usize, end_scale: f64, start_scale: f64| {
            let (end, start) = end_derivative_coefficients(&knots[0], 5, r).unwrap();
            let mut row = vec![0.0; 18];
            end.iter().enumerate().for_each(|(k, c)| row[9 - r - 1 + k] += end_scale * c);
            start.iter().enumerate().for_each(|(k, c)| row[9 + k] -= start_scale * c);
            row
        };
        let rho = parameter_measure(&first, CENTRIPETAL) / parameter_measure(&second, CENTRIPETAL);
        assert!((rho - 1.0).abs() > 0.3, "{rho}");
        for order in 1..=3 {
            let junction = vec![Junction::new(order, false, false).unwrap()];
            let forward = ChainConstraints::new(&[first.clone(), second.clone()], &knots, 5, junction.clone(), free, free, CENTRIPETAL).unwrap();
            let rows = forward.build(&[]).c;
            for r in 1..=order {
                let (want, plain) = (scaled(r, rho.powf(-0.5 * r as f64), rho.powf(0.5 * r as f64)), scaled(r, 1.0, 1.0));
                let biggest = plain.iter().fold(0.0f64, |m, v| m.max(v.abs()));
                assert!(rows.row(r).iter().zip(&want).all(|(a, b)| (a - b).abs() < 1e-12 * biggest), "C{order} order {r}");
                assert!(rows.row(r).iter().zip(&plain).any(|(a, b)| (a - b).abs() > 0.1 * biggest), "C{order} order {r}: equal derivatives");
            }
            let reverse = ChainConstraints::new(&[backwards(&second), backwards(&first)], &knots, 5, junction.clone(), free, free, CENTRIPETAL).unwrap();
            let one = forward.build(&[]).c * DMatrix::from_column_slice(18, 1, &control);
            let other = reverse.build(&[]).c * DMatrix::from_column_slice(18, 1, &listed_back);
            assert_eq!(one.nrows(), order + 1);
            for row in 0..=order {
                let sign = if row % 2 == 0 { -1.0 } else { 1.0 };
                assert!((one[(row, 0)] - sign * other[(row, 0)]).abs() < 1e-10 * (1.0 + one[(row, 0)].abs()), "C{order} row {row}");
            }
            // Of equal intervals, the rows are the derivatives' differences.
            let even = [line(0.0, 10, 0.1), line(0.9, 10, 0.1)];
            let rows = ChainConstraints::new(&even, &knots, 5, junction, free, free, CENTRIPETAL).unwrap().build(&[]).c;
            for r in 1..=order {
                let plain = scaled(r, 1.0, 1.0);
                assert!(rows.row(r).iter().zip(&plain).all(|(a, b)| (a - b).abs() < 1e-12 * (1.0 + b.abs())), "C{order} order {r}");
            }
        }
    }

    /// A section whose points all coincide is refused at any scale: it
    /// takes no interval of the parameter. (It was given the interval 1,
    /// a length of the data's unit, so its weights changed with the scale.)
    #[test]
    fn a_section_without_length_is_an_error() {
        let first = line(0.0, 10, 0.1);
        let second = line(0.9, 10, 0.1);
        let knots = vec![open_uniform_knots(5, 9).unwrap(); 3];
        let junctions = vec![Junction::new(2, false, true).unwrap(); 2];
        for scale in [1.0, 1000.0] {
            let sections: Vec<Vec<Vec2>> = [first.clone(), vec![first[9]; 2], second.clone()]
                .iter()
                .map(|s| s.iter().map(|p| p * scale).collect())
                .collect();
            let error = ChainConstraints::new(&sections, &knots, 5, junctions.clone(), End::default(), End::default(), CENTRIPETAL);
            assert_eq!(error.unwrap_err().to_string(), "Section 1 has no length: its points all coincide.");
        }
    }

    /// A pinned junction holds the point its sections share; sections that
    /// share none leave it to the fit rather than pin it to either one's end.
    #[test]
    fn only_a_shared_point_pins_a_junction() {
        let first: Vec<Vec2> = (0..10).map(|i| Vec2::new(1.0 - i as f64 / 9.0, 0.1 * (i as f64).sin())).collect();
        let mut second: Vec<Vec2> = (0..14).map(|i| Vec2::new(i as f64 / 13.0, -0.05 * (i as f64).cos())).collect();
        let knots = vec![open_uniform_knots(5, 9).unwrap(); 2];
        let pinned = vec![Junction::new(1, true, true).unwrap()];
        let free = End { fixed: false };
        let rows = |sections: &[Vec<Vec2>]| ChainConstraints::new(sections, &knots, 5, pinned.clone(), free, free, CENTRIPETAL).unwrap().build(&[0.0]);
        let apart = rows(&[first.clone(), second.clone()]);
        // The common point and the order-1 row.
        assert_eq!(apart.c.nrows(), 2);
        second[0] = first[9];
        let shared = rows(&[first.clone(), second]);
        assert_eq!(shared.c.nrows(), 3);
        assert_eq!((shared.d[(1, 0)], shared.d[(1, 1)]), (first[9].x, first[9].y));
    }

    #[test]
    fn theta_derivatives_match_finite_differences() {
        let sections = vec![
            (0..10).map(|i| Vec2::new(1.0 - i as f64 / 9.0, 0.1 * (i as f64).sin())).collect::<Vec<_>>(),
            (0..14).map(|i| Vec2::new(i as f64 / 13.0, -0.05 * (i as f64).cos())).collect(),
        ];
        let mut sections = sections;
        sections[1][0] = sections[0][9];
        let knots = vec![open_uniform_knots(5, 9).unwrap(); 2];
        let chain =
            ChainConstraints::new(&sections, &knots, 5, vec![Junction::new(3, true, true).unwrap()], End::default(), End::default(), CENTRIPETAL)
                .unwrap();
        let theta = vec![0.3, -0.2, 0.15];
        let base = chain.build(&theta);
        for i in 0..3 {
            let mut t = theta.clone();
            t[i] += 1e-7;
            let fd = (chain.build(&t).c - &base.c) / 1e-7;
            let scale = base.dc[i].abs().max().max(1.0);
            assert!((fd - &base.dc[i]).abs().max() < 1e-5 * scale, "slot {i}");
        }
    }
}
