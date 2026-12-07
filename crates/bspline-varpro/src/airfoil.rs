//! Airfoil helpers: default tolerances, leading and trailing edge, thickness
//! and camber, resampling, and analytic NACA 4-digit sections.
//!
//! Coordinates are in Selig order: upper trailing edge, over the leading
//! edge, to the lower trailing edge.

use std::f64::consts::PI;

use nalgebra::DMatrix;

use crate::basis::linspace;
use crate::chain::largest_extent;
use crate::curve::{cross, BSpline};
use crate::diagnostics::{tangent_angle, TANGENT_CONTINUOUS};
use crate::linalg::pinv;
use crate::{bail, Result, Vec2};

/// Analytic NACA 4-digit section parameterized by `σ = √x`, which makes the
/// thickness polynomial and the surfaces analytic at the leading edge.
#[derive(Debug, Clone, PartialEq)]
pub struct Naca4 {
    m: f64,
    p: f64,
    t: f64,
    a4: f64,
}

impl Naca4 {
    /// `closed_te` selects the modified coefficient (-0.1036) for a sharp
    /// trailing edge, otherwise the original (-0.1015).
    pub fn new(code: &str, closed_te: bool) -> Result<Self> {
        if code.chars().count() != 4 || !code.chars().all(|c| c.is_ascii_digit()) {
            bail!("NACA 4-digit code must have four digits.");
        }
        let digit = |i: usize| (code.as_bytes()[i] - b'0') as f64;
        Ok(Naca4 {
            m: digit(0) / 100.0,
            p: digit(1) / 10.0,
            t: code[2..].parse::<f64>().unwrap() / 100.0,
            a4: if closed_te { -0.1036 } else { -0.1015 },
        })
    }

    fn thickness(&self, sigma: f64) -> f64 {
        let x = sigma * sigma;
        5.0 * self.t * (0.2969 * sigma - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3) + self.a4 * x.powi(4))
    }

    fn camber(&self, x: f64) -> (f64, f64) {
        let (m, p) = (self.m, self.p);
        if m == 0.0 || p == 0.0 {
            return (0.0, 0.0);
        }
        if x < p {
            (m / (p * p) * (2.0 * p * x - x * x), 2.0 * m / (p * p) * (p - x))
        } else {
            let q = (1.0 - p) * (1.0 - p);
            (m / q * ((1.0 - 2.0 * p) + 2.0 * p * x - x * x), 2.0 * m / q * (p - x))
        }
    }

    /// Point on the upper or lower surface at `σ = √x`.
    pub fn surface(&self, sigma: f64, upper: bool) -> Vec2 {
        let x = sigma * sigma;
        let yt = self.thickness(sigma) * if upper { 1.0 } else { -1.0 };
        let (yc, slope) = self.camber(x);
        let theta = slope.atan();
        Vec2::new(x - yt * theta.sin(), yc + yt * theta.cos())
    }

    /// Selig-ordered points, cosine spaced toward both edges: the upper
    /// surface from the trailing edge, then the lower (`2n - 1` points).
    pub fn points(&self, n_per_side: usize) -> Vec<Vec2> {
        let sigma: Vec<f64> = linspace(0.0, PI, n_per_side).iter().map(|b| (b / 2.0).sin()).collect();
        let upper = sigma.iter().rev().map(|&s| self.surface(s, true));
        // Without the leading edge again (no point, no surface: none).
        let lower = sigma.iter().skip(1).map(|&s| self.surface(s, false));
        upper.chain(lower).collect()
    }
}

/// Decimals the coordinates were rounded to (0..=10), or `None`.
pub fn decimal_places(points: &[Vec2]) -> Option<i32> {
    let values: Vec<f64> = points.iter().flat_map(|p| [p.x, p.y]).collect();
    let scale = values.iter().fold(1.0f64, |m, v| m.max(v.abs()));
    (0..=10).find(|&d| {
        let factor = 10f64.powi(d);
        values.iter().all(|v| (v - (v * factor).round_ties_even() / factor).abs() <= 1e-12 * scale)
    })
}

/// Robust estimate of the normal noise of ordered points: a degree-6
/// polynomial is fitted in a local frame to every window of 9 points and the
/// leverage-corrected residual at the window centre kept; the median
/// absolute residual ignores the few windows the polynomial cannot follow.
pub fn noise_level(points: &[Vec2]) -> f64 {
    const WINDOW: usize = 9;
    const DEGREE: usize = 6;
    let half = WINDOW / 2;
    if points.len() < WINDOW {
        return 0.0;
    }
    let mut residuals = Vec::new();
    for w in points.windows(WINDOW) {
        let chord = w[WINDOW - 1] - w[0];
        let length = chord.norm();
        if length <= 0.0 {
            continue;
        }
        let e = chord / length;
        let n = Vec2::new(-e.y, e.x);
        let center = w[half];
        let x: Vec<f64> = w.iter().map(|p| (p - center).dot(&e) / length).collect();
        let y: Vec<f64> = w.iter().map(|p| (p - center).dot(&n)).collect();
        if !x.windows(2).all(|p| p[1] > p[0]) {
            continue;
        }
        let v = DMatrix::from_fn(WINDOW, DEGREE + 1, |i, j| x[i].powi(j as i32));
        let hat = &v * pinv(&v, 1e-15);
        let fitted: f64 = (0..WINDOW).map(|k| hat[(half, k)] * y[k]).sum();
        let leverage = (1.0 - hat[(half, half)]).max(1e-12);
        residuals.push(((y[half] - fitted) / leverage.sqrt()).abs());
    }
    if residuals.is_empty() {
        return 0.0;
    }
    residuals.sort_by(f64::total_cmp);
    let n = residuals.len();
    let median = if n % 2 == 1 { residuals[n / 2] } else { 0.5 * (residuals[n / 2 - 1] + residuals[n / 2]) };
    1.4826 * median
}

/// Largest orthogonal error rounding alone can cause (0 for unrounded data).
pub fn precision_floor(points: &[Vec2]) -> f64 {
    decimal_places(points).map_or(0.0, |d| 0.5 * 2f64.sqrt() * 10f64.powi(-d))
}

/// A tolerance a fit can meet without chasing rounding or noise: the
/// largest of one unit in the last decimal of rounded data, the expected
/// maximum of the estimated noise (unless rounding explains it) and 1e-6
/// times the chord. `decimals` overrides the detected decimal places.
pub fn default_tolerance(points: &[Vec2], decimals: Option<i32>) -> f64 {
    let mut tol = 1e-6 * largest_extent(points);
    let sigma = noise_level(points);
    if let Some(d) = decimals.or_else(|| decimal_places(points)) {
        let unit = 10f64.powi(-d);
        tol = tol.max(unit);
        if sigma <= 3.0 * unit / 12f64.sqrt() {
            return tol;
        }
    }
    let expected_max = (2.0 * (points.len().max(2) as f64).ln()).sqrt() + 0.5;
    tol.max(expected_max * sigma)
}

fn chain_start(curves: &[BSpline]) -> Vec2 {
    curves[0].start()
}

fn chain_end(curves: &[BSpline]) -> Vec2 {
    curves[curves.len() - 1].end()
}

/// Where the leading edge of a chain is: the point farthest from the
/// trailing-edge midpoint.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LeadingEdge {
    /// The curve it is on; on a junction, the curve that ends there.
    pub section: usize,
    /// Its parameter on that curve; on a junction, the curve's end.
    pub parameter: f64,
    pub point: Vec2,
    /// The junction it is on, if it is on one: `k` is the junction where
    /// curve `k` ends and curve `k + 1` starts.
    pub junction: Option<usize>,
}

/// The chain point farthest from the trailing-edge midpoint.
///
/// The chain is one curve here: a junction belongs to both curves, so a
/// leading edge on or beside one is found from both sides of it, whichever
/// curve is listed first. Every curve is sampled at 2001 parameters from end
/// to end, and the farthest sample is refined to where the distance stops
/// growing: the zero of its derivative `(C - te)·C'`, bisected between the
/// sample and the neighbour toward which the distance grows. The zero is
/// found to rounding, where the flat top of the distance itself would place
/// it only to about the square root of the machine epsilon, and so to the
/// same point whichever end the chain is listed from. When the farthest
/// sample is a junction, the derivative on each side says where the top is:
/// if the distance grows up to the junction from both sides (a corner, as
/// of a sharp nose, or a smooth top exactly there), the leading edge is the
/// junction, whose point is the middle of the two curves' ends (one point
/// where they meet); otherwise the top is on the side where the distance
/// grows away from the junction. A top refined to within rounding of a
/// junction (1e-12 of its curve's domain) is on the junction: where a
/// smooth top lies exactly there, the derivative is zero at the junction,
/// its sign is rounding, and the refinement lands a few units in the last
/// place to one side or the other.
pub fn leading_edge(curves: &[BSpline]) -> LeadingEdge {
    const SAMPLES: usize = 2001;
    let last = SAMPLES - 1;
    let te = 0.5 * (chain_start(curves) + chain_end(curves));
    let distance = |s: usize, u: f64| (curves[s].point(u) - te).norm();
    // Half the derivative of the squared distance along curve `s`.
    let slope = |s: usize, u: f64| {
        let d = curves[s].derivatives(u, 1);
        (d[0] - te).dot(&d[1])
    };
    // The top of the distance between parameters `lo`, where it grows, and
    // `hi`, where it does not; the end it grows to when it does not turn.
    let climb = |s: usize, lo: f64, hi: f64| -> f64 {
        if slope(s, hi) > 0.0 {
            return hi;
        }
        // Not growing at `lo` (also a NaN): no top inside.
        let grows = slope(s, lo) > 0.0;
        if !grows {
            return lo;
        }
        let (mut a, mut b) = (lo, hi);
        loop {
            let m = 0.5 * (a + b);
            if !(a < m && m < b) {
                break;
            }
            if slope(s, m) > 0.0 {
                a = m;
            } else {
                b = m;
            }
        }
        if distance(s, a) >= distance(s, b) {
            a
        } else {
            b
        }
    };
    let grids: Vec<Vec<f64>> = curves
        .iter()
        .map(|c| {
            let (lo, hi) = c.domain();
            linspace(lo, hi, SAMPLES)
        })
        .collect();
    let mut best = (f64::NEG_INFINITY, 0, 0);
    for (s, grid) in grids.iter().enumerate() {
        for (j, &u) in grid.iter().enumerate() {
            let d = distance(s, u);
            if d > best.0 {
                best = (d, s, j);
            }
        }
    }
    let (_, s, j) = best;
    let junction = match j {
        0 if s > 0 => Some(s - 1),
        _ if j == last && s + 1 < curves.len() => Some(s),
        _ => None,
    };
    let (s, v) = match junction {
        None => {
            let (grid, g) = (&grids[s], slope(s, grids[s][j]));
            match j {
                _ if g > 0.0 && j < last => (s, climb(s, grid[j], grid[j + 1])),
                _ if g < 0.0 && j > 0 => (s, climb(s, grid[j - 1], grid[j])),
                _ => (s, grid[j]),
            }
        }
        Some(k) => {
            let (end, start) = (curves[k].domain().1, curves[k + 1].domain().0);
            // The distance grows toward the junction along the curve
            // ending there, and away from it along the one starting there.
            let grows_to_end = slope(k, end) >= 0.0;
            let falls_from_start = slope(k + 1, start) <= 0.0;
            let mut sides = Vec::new();
            if !grows_to_end {
                sides.push((k, climb(k, grids[k][last - 1], end)));
            }
            if !falls_from_start {
                sides.push((k + 1, climb(k + 1, start, grids[k + 1][1])));
            }
            sides.into_iter().fold((k, end), |b, c| if distance(c.0, c.1) > distance(b.0, b.1) { c } else { b })
        }
    };
    on_chain(curves, s, v)
}

/// Parameters closer than this fraction of a curve's domain are the same
/// parameter: where the distance is level on a junction, rounding decides
/// the sign of its derivative there and the top's refinement stops a few
/// units in the last place beside the junction, on either side.
const ROUNDING: f64 = 1e-12;

/// The leading edge at parameter `v` of curve `s`, put on the junction
/// when `v` is, to within rounding, an end that another curve continues
/// from, and on a knot inside the curve when it is, to within rounding,
/// that knot.
fn on_chain(curves: &[BSpline], s: usize, v: f64) -> LeadingEdge {
    let (lo, hi) = curves[s].domain();
    let near = ROUNDING * (hi - lo);
    let junction = if v >= hi - near && s + 1 < curves.len() {
        Some(s)
    } else if v <= lo + near && s > 0 {
        Some(s - 1)
    } else {
        None
    };
    match junction {
        Some(k) => {
            let end = curves[k].domain().1;
            let point = 0.5 * (curves[k].point(end) + curves[k + 1].start());
            LeadingEdge { section: k, parameter: end, point, junction }
        }
        None => {
            // A corner at a knot is a top the bisection brackets by the two
            // floats beside the knot, so it may stop on either.
            let knot = curves[s].knots.iter().copied().find(|&t| lo < t && t < hi && (v - t).abs() <= near);
            let v = knot.unwrap_or(v);
            LeadingEdge { section: s, parameter: v, point: curves[s].point(v), junction: None }
        }
    }
}

/// Radius of curvature at the leading edge (infinite for zero curvature).
///
/// Where pieces meet, on a junction or on a knot inside a curve, the point
/// belongs to both pieces: where their tangents turn (a corner, such as a
/// sharp nose, or a vertex of a polyline) the leading edge is sharp and its
/// radius 0; where the tangent goes on, the radius is the smaller of the
/// two sides' (they differ where only the tangent is continuous, G1 or C1,
/// and agree from G2 and C2 up). So neither the order the curves are listed
/// in nor the side the point is read from decides it.
pub fn leading_edge_radius(curves: &[BSpline]) -> f64 {
    let le = leading_edge(curves);
    let (s, u) = (le.section, le.parameter);
    let curvature = |d: &[Vec2]| cross(d[1], d[2]).abs() / d[1].norm().powi(3);
    let (lo, hi) = curves[s].domain();
    let sides = match le.junction {
        Some(k) => Some((curves[k].derivatives(curves[k].domain().1, 2), curves[k + 1].derivatives(curves[k + 1].domain().0, 2))),
        None if lo < u && u < hi && curves[s].knots.contains(&u) => Some((curves[s].left_derivatives(u, 2), curves[s].derivatives(u, 2))),
        None => None,
    };
    let kappa = match sides {
        None => curvature(&curves[s].derivatives(u, 2)),
        Some((before, after)) => {
            // A NaN angle is no continuous tangent either.
            let tangent_goes_on = tangent_angle(before[1], after[1]) <= TANGENT_CONTINUOUS;
            if !tangent_goes_on {
                return 0.0;
            }
            curvature(&before).max(curvature(&after))
        }
    };
    if kappa > 0.0 {
        1.0 / kappa
    } else {
        f64::INFINITY
    }
}

/// Arc-length table `(u, s)` of a curve on 4096 samples and its knots
/// (trapezoid rule).
///
/// The knots are samples too, and each step takes its speeds from inside
/// the step: at a knot where the speed jumps (a vertex of a degree-1
/// curve), the step before it the limit from the left, the step after it
/// the one from the right. A step across such a knot averaged the speeds
/// of two spans, and where rounding put a sample just before one knot and
/// just after its mirror image, a mirror-symmetric curve had arc lengths,
/// and so resampled points, that were not.
fn arc_table(curve: &BSpline) -> (Vec<f64>, Vec<f64>) {
    let (lo, hi) = curve.domain();
    let mut u = linspace(lo, hi, 4096);
    u.extend(curve.knots.iter().copied().filter(|&t| lo < t && t < hi));
    u.sort_by(f64::total_cmp);
    u.dedup();
    let speed: Vec<f64> = u.iter().map(|&v| curve.derivative(v, 1).norm()).collect();
    let mut s = vec![0.0];
    for i in 1..u.len() {
        let end = if curve.knots.contains(&u[i]) { curve.left_derivatives(u[i], 1)[1].norm() } else { speed[i] };
        s.push(s[i - 1] + 0.5 * (end + speed[i - 1]) * (u[i] - u[i - 1]));
    }
    (u, s)
}

/// Linear interpolation of `(xs, ys)` at `x`, constant beyond the ends.
pub(crate) fn interp(x: f64, xs: &[f64], ys: &[f64]) -> f64 {
    let n = xs.len();
    if x <= xs[0] {
        return ys[0];
    }
    if x >= xs[n - 1] {
        return ys[n - 1];
    }
    let i = xs.partition_point(|&v| v <= x) - 1;
    let (x0, x1) = (xs[i], xs[i + 1]);
    if x1 == x0 {
        return ys[i];
    }
    ys[i] + (x - x0) / (x1 - x0) * (ys[i + 1] - ys[i])
}

/// `0.5(1 - cos(linspace(0, π, n)))`: cosine spacing on `[0, 1]`.
pub fn cosine_spacing(n: usize) -> Vec<f64> {
    linspace(0.0, PI, n).iter().map(|b| 0.5 * (1.0 - b.cos())).collect()
}

/// Selig-ordered points on a fitted airfoil, `n_per_side` per side of the
/// geometric leading edge (shared), cosine spaced in arc length so they
/// cluster at both edges.
pub fn resample(curves: &[BSpline], n_per_side: usize) -> Result<Vec<Vec2>> {
    if n_per_side < 2 {
        bail!("Need at least two points per side.");
    }
    // Chain table; sections repeat their boundary arc length, so a bracket
    // never spans two sections.
    let (mut sections, mut us, mut ss) = (Vec::new(), Vec::new(), Vec::new());
    let mut offset = 0.0;
    for (i, curve) in curves.iter().enumerate() {
        let (u, s) = arc_table(curve);
        sections.extend(std::iter::repeat_n(i, u.len()));
        us.extend_from_slice(&u);
        let total = s[s.len() - 1];
        ss.extend(s.iter().map(|v| v + offset));
        offset += total;
    }
    let LeadingEdge { section: i, parameter: u_le, point: p_le, .. } = leading_edge(curves);
    let rows: Vec<usize> = (0..sections.len()).filter(|&k| sections[k] == i).collect();
    let row_u: Vec<f64> = rows.iter().map(|&k| us[k]).collect();
    let row_s: Vec<f64> = rows.iter().map(|&k| ss[k]).collect();
    let s_le = interp(u_le, &row_u, &row_s);
    let total = ss[ss.len() - 1];
    let f = cosine_spacing(n_per_side);
    let targets = f.iter().map(|v| v * s_le).chain(f[1..].iter().map(|v| s_le + v * (total - s_le)));
    let last = ss.len() - 2;
    let mut out: Vec<Vec2> = targets
        .map(|value| {
            let idx = (ss.partition_point(|&s| s <= value) as isize - 1).clamp(0, last as isize) as usize;
            let ds = ss[idx + 1] - ss[idx];
            let frac = if ds > 0.0 { ((value - ss[idx]) / ds).clamp(0.0, 1.0) } else { 0.0 };
            curves[sections[idx]].point(us[idx] + frac * (us[idx + 1] - us[idx]))
        })
        .collect();
    out[n_per_side - 1] = p_le;
    out[0] = chain_start(curves);
    let n = out.len();
    out[n - 1] = chain_end(curves);
    Ok(out)
}

/// Thickness and camber of a fitted airfoil (fractions of the chord).
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    /// Chordwise stations (cosine spaced) of the distributions.
    pub stations: Vec<f64>,
    pub thickness: Vec<f64>,
    pub camber: Vec<f64>,
    pub chord: f64,
    pub max_thickness: f64,
    pub max_thickness_x: f64,
    /// The camber of largest magnitude, with its sign.
    pub max_camber: f64,
    pub max_camber_x: f64,
}

/// `(x, y)` of the largest `|y|`, refined by a parabola through its neighbours.
///
/// The parabola is written from the middle point, `y1 + B t + A t²` with
/// `t = x - x1`: in the coefficients of `x` itself its value at the top is
/// the difference of terms some 1e7 times larger (`x²` times a step of 1e-4
/// over the cube of the step), which left rounding of 1e-10 in the peak.
fn peak(x: &[f64], y: &[f64]) -> (f64, f64) {
    let j = (0..y.len()).fold(0, |b, k| if y[k].abs() > y[b].abs() { k } else { b });
    if j > 0 && j + 1 < y.len() {
        let (d0, d2) = (x[j - 1] - x[j], x[j + 1] - x[j]);
        let (s0, s2) = ((y[j - 1] - y[j]) / d0, (y[j + 1] - y[j]) / d2);
        let a = (s0 - s2) / (d0 - d2);
        let b = s0 - a * d0;
        if a != 0.0 {
            let t = -b / (2.0 * a);
            if d0 <= t && t <= d2 {
                return (x[j] + t, y[j] + 0.5 * b * t);
            }
        }
    }
    (x[j], y[j])
}

/// Thickness and camber along the chord line, as XFOIL measures them: the
/// leading edge is [`leading_edge`], the point farthest from the
/// trailing-edge midpoint, and the chord the line from it to that midpoint.
/// The airfoil is moved, turned and scaled so the chord runs from (0, 0) to
/// (1, 0), split into its two surfaces at the leading edge, and the surfaces
/// are compared at the same x. So the measures are those of the shape: the
/// same however the airfoil is placed, turned or scaled, and whichever end
/// its points are listed from.
pub fn thickness_and_camber(curves: &[BSpline]) -> Result<Shape> {
    const SAMPLES: usize = 4000;
    const STATIONS: usize = 201;
    let LeadingEdge { section, parameter: u_le, point: le, .. } = leading_edge(curves);
    let start = curves[0].domain().0;
    let end = curves[curves.len() - 1].domain().1;
    if (section == 0 && u_le <= start) || (section == curves.len() - 1 && u_le >= end) {
        bail!("Leading edge found at an end; expected an airfoil (TE -> LE -> TE).");
    }
    let te = 0.5 * (chain_start(curves) + chain_end(curves));
    let chord = (te - le).norm();
    let has_chord = chord > 0.0;
    if !has_chord {
        bail!("The leading edge is at the trailing edge; expected an airfoil (TE -> LE -> TE).");
    }
    // The chord's direction: x along it, y a quarter turn counterclockwise.
    let along = (te - le) / chord;
    // The leading edge is the resampled points' middle one, exactly.
    let pts = resample(curves, SAMPLES)?;
    let front = SAMPLES - 1;
    let local: Vec<Vec2> = pts
        .iter()
        .map(|p| {
            let d = p - le;
            Vec2::new(d.dot(&along), cross(along, d)) / chord
        })
        .collect();
    let (mut upper, mut lower) = (&local[..=front], &local[front..]);
    let n = local.len();
    let area: f64 = (0..n).map(|i| local[i].x * local[(i + 1) % n].y - local[i].y * local[(i + 1) % n].x).sum();
    if area < 0.0 {
        std::mem::swap(&mut upper, &mut lower);
    }
    let sorted = |side: &[Vec2]| {
        let mut s = side.to_vec();
        s.sort_by(|a, b| a.x.total_cmp(&b.x));
        (s.iter().map(|p| p.x).collect::<Vec<_>>(), s.iter().map(|p| p.y).collect::<Vec<_>>())
    };
    let (ux, uy) = sorted(upper);
    let (lx, ly) = sorted(lower);
    let distributions = |xs: &[f64]| -> (Vec<f64>, Vec<f64>) {
        xs.iter()
            .map(|&x| {
                let (yu, yl) = (interp(x, &ux, &uy), interp(x, &lx, &ly));
                (yu - yl, 0.5 * (yu + yl))
            })
            .unzip()
    };
    let fine = cosine_spacing(4 * SAMPLES);
    let (fine_thickness, fine_camber) = distributions(&fine);
    let (max_thickness_x, max_thickness) = peak(&fine, &fine_thickness);
    let (max_camber_x, max_camber) = peak(&fine, &fine_camber);
    let stations = cosine_spacing(STATIONS);
    let (thickness, camber) = distributions(&stations);
    Ok(Shape { stations, thickness, camber, chord, max_thickness, max_thickness_x, max_camber, max_camber_x })
}

/// Straight segment closing a blunt trailing edge (lower TE to upper TE),
/// of the airfoil's degree; `None` for a sharp trailing edge.
pub fn trailing_edge_segment(curves: &[BSpline]) -> Option<BSpline> {
    let start = chain_end(curves);
    let end = chain_start(curves);
    if (end - start).norm() <= 1e-12 * start.x.abs().max(start.y.abs()).max(1.0) {
        return None;
    }
    let k = curves[0].degree;
    let mut knots = vec![0.0; k + 1];
    knots.extend(std::iter::repeat_n(1.0, k + 1));
    let control_points = (0..=k).map(|i| start + (end - start) * (i as f64 / k as f64)).collect();
    Some(BSpline { degree: k, knots, control_points })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn naca_points_and_tolerance() {
        let pts: Vec<Vec2> =
            Naca4::new("2412", true).unwrap().points(81).iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect();
        assert_eq!(pts.len(), 161);
        assert_eq!(pts[80], Vec2::new(0.0, 0.0));
        assert_eq!(decimal_places(&pts), Some(6));
        assert_eq!(default_tolerance(&pts, Some(6)), 1e-6);
        assert!(Naca4::new("24x2", true).is_err());
    }

    fn bezier(points: [(f64, f64); 4]) -> BSpline {
        BSpline::uniform(3, points.iter().map(|&(x, y)| Vec2::new(x, y)).collect()).unwrap()
    }

    /// The arc-length table is exact on a polyline, whose speed is constant
    /// on each span and jumps at every knot, so on a mirror-symmetric one it
    /// is mirror-symmetric. A step across a knot averaged two spans' speeds:
    /// the table was up to 3.8e-4 off here.
    #[test]
    fn the_arc_length_table_is_exact_on_a_polyline() {
        let corners: Vec<Vec2> = [(1.0, 0.0), (0.3, 0.08), (0.02, 0.04), (0.02, -0.04), (0.3, -0.08), (1.0, 0.0)].iter().map(|&(x, y)| Vec2::new(x, y)).collect();
        let polyline = BSpline::uniform(1, corners.clone()).unwrap();
        // The length up to `u`, leg by leg.
        let knots = &polyline.knots[1..polyline.knots.len() - 1];
        let exact = |u: f64| -> f64 {
            (0..corners.len() - 1)
                .map(|i| {
                    let part = ((u - knots[i]) / (knots[i + 1] - knots[i])).clamp(0.0, 1.0);
                    part * (corners[i + 1] - corners[i]).norm()
                })
                .sum()
        };
        let (u, s) = arc_table(&polyline);
        let total = s[s.len() - 1];
        assert!((total - exact(1.0)).abs() < 1e-11, "{total} {}", total - exact(1.0));
        for (&u, &s) in u.iter().zip(&s) {
            assert!((s - exact(u)).abs() < 1e-11, "{u}: {s} {}", exact(u));
        }
    }

    /// The chain listed from its other end.
    fn reversed(curves: &[BSpline]) -> Vec<BSpline> {
        curves
            .iter()
            .rev()
            .map(|c| BSpline { knots: c.knots.iter().rev().map(|t| 1.0 - t).collect(), control_points: c.control_points.iter().rev().copied().collect(), ..c.clone() })
            .collect()
    }

    /// A leading edge on a junction is the junction's whichever curve is
    /// listed first: sharp (radius 0) where the tangents turn, the smaller
    /// radius of the two sides where only the tangent goes on (G1).
    #[test]
    fn a_leading_edge_on_a_junction_belongs_to_both_sides() {
        // Upper and lower surfaces meeting at the origin, the trailing-edge
        // midpoint at (1, 0): the nose is the farthest point.
        let upper = bezier([(1.0, 0.1), (0.3, 0.12), (0.0, 0.05), (0.0, 0.0)]);
        let smooth = bezier([(0.0, 0.0), (0.0, -0.03), (0.3, -0.1), (1.0, -0.1)]);
        let sharp = bezier([(0.0, 0.0), (0.02, -0.05), (0.3, -0.1), (1.0, -0.1)]);
        let upper_sharp = bezier([(1.0, 0.1), (0.3, 0.12), (0.02, 0.05), (0.0, 0.0)]);
        // G1: the tangent goes on, the curvature jumps from 80 to 222.2.
        let g1 = [upper.clone(), smooth];
        assert!((g1[0].curvature(1.0).abs() - 80.0).abs() < 1e-9 && (g1[1].curvature(0.0).abs() - 2000.0 / 9.0).abs() < 1e-9);
        for chain in [g1.to_vec(), reversed(&g1)] {
            let le = leading_edge(&chain);
            assert_eq!((le.junction, le.point), (Some(0), Vec2::zeros()));
            assert!((leading_edge_radius(&chain) - 0.0045).abs() < 1e-15, "{}", leading_edge_radius(&chain));
        }
        // A corner, of one side or both: sharp.
        for pair in [[upper.clone(), sharp.clone()], [upper_sharp.clone(), sharp], [upper_sharp, bezier([(0.0, 0.0), (0.0, -0.03), (0.3, -0.1), (1.0, -0.1)])]] {
            for chain in [pair.to_vec(), reversed(&pair)] {
                let le = leading_edge(&chain);
                assert_eq!((le.junction, le.point), (Some(0), Vec2::zeros()));
                assert_eq!(leading_edge_radius(&chain), 0.0);
            }
        }
    }

    /// The chain turned by `degrees`, scaled by `scale` and moved by `shift`.
    fn placed(curves: &[BSpline], degrees: f64, scale: f64, shift: Vec2) -> Vec<BSpline> {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let at = |p: Vec2| Vec2::new(cos * p.x - sin * p.y, sin * p.x + cos * p.y) * scale + shift;
        curves.iter().map(|c| BSpline { control_points: c.control_points.iter().map(|&p| at(p)).collect(), ..c.clone() }).collect()
    }

    /// A smooth top exactly on a G1 junction is on the junction however
    /// the chain is placed: the derivative of the distance is zero there,
    /// and rounding put the refined top an ulp or two to one side, where
    /// the radius was that side's, the larger one (1/80), in 45 of 3600
    /// placements one way round and 109 the other.
    #[test]
    fn a_top_within_rounding_of_a_junction_is_on_it() {
        let g1 = [
            bezier([(1.0, 0.1), (0.3, 0.12), (0.0, 0.05), (0.0, 0.0)]),
            bezier([(0.0, 0.0), (0.0, -0.03), (0.3, -0.1), (1.0, -0.1)]),
        ];
        let (scale, shift) = (3.7, Vec2::new(0.3, -2.0));
        // Every degree, and tenths where the old refinement missed.
        let tenths = [575, 577, 579, 584, 602, 615, 644, 645];
        for degrees in (0..360).map(f64::from).chain(tenths.map(|t| f64::from(t) / 10.0)) {
            let chain = placed(&g1, degrees, scale, shift);
            for chain in [chain.clone(), reversed(&chain)] {
                let le = leading_edge(&chain);
                assert_eq!(le.junction, Some(0), "{degrees}: {le:?}");
                assert!((le.point - shift).norm() < 1e-14, "{degrees}: {le:?}");
                let radius = leading_edge_radius(&chain) / scale;
                assert!((radius - 0.0045).abs() < 1e-12, "{degrees}: {radius}");
            }
        }
    }

    /// A leading edge on a knot inside a curve belongs to both of its
    /// spans, as one on a junction does: sharp on a vertex of a polyline or
    /// a corner of a cubic (a knot of full multiplicity), the smaller
    /// radius where only the tangent goes on. The polyline's vertex gave
    /// an infinite radius, the zero curvature of one span.
    #[test]
    fn a_leading_edge_on_a_knot_belongs_to_both_spans() {
        let points = |p: &[(f64, f64)]| p.iter().map(|&(x, y)| Vec2::new(x, y)).collect::<Vec<_>>();
        let polyline = BSpline::uniform(1, points(&[(1.0, 0.1), (0.3, 0.08), (0.0, 0.0), (0.3, -0.07), (1.0, -0.1)])).unwrap();
        // The two Beziers of the junction test above as one cubic with a
        // triple knot: G1 (curvatures 80 and 222.2), or a corner.
        let joined = |upper_x: f64| {
            let knots = vec![0.0, 0.0, 0.0, 0.0, 0.5, 0.5, 0.5, 1.0, 1.0, 1.0, 1.0];
            BSpline::new(3, knots, points(&[(1.0, 0.1), (0.3, 0.12), (upper_x, 0.05), (0.0, 0.0), (0.0, -0.03), (0.3, -0.1), (1.0, -0.1)])).unwrap()
        };
        let (scale, shift) = (3.7, Vec2::new(0.3, -2.0));
        for (curve, radius) in [(polyline, 0.0), (joined(0.0), 0.0045), (joined(0.02), 0.0)] {
            for degrees in [0.0, 57.5, 68.0, 123.4, 250.0] {
                let chain = placed(&[curve.clone()], degrees, scale, shift);
                for chain in [chain.clone(), reversed(&chain)] {
                    let le = leading_edge(&chain);
                    assert!((le.point - shift).norm() < 1e-14, "{degrees}: {le:?}");
                    let measured = leading_edge_radius(&chain) / scale;
                    assert!((measured - radius).abs() < 1e-12, "{degrees}: {measured} {le:?}");
                }
            }
        }
    }

    /// A leading edge beside a junction is found across it, at the same
    /// point and radius as on the curve in one piece, from either end.
    #[test]
    fn a_leading_edge_beside_a_junction_is_found_across_it() {
        let whole = bezier([(1.0, 0.1), (-0.3, 0.1), (-0.3, -0.1), (1.0, -0.1)]);
        let top = whole.point(0.5);
        assert!((top - Vec2::new(0.025, 0.0)).norm() < 1e-15);
        let radius = 1.0 / whole.curvature(0.5).abs();
        assert!((leading_edge(&[whole.clone()]).point - top).norm() < 1e-12);
        // Cut (de Casteljau) 1e-7 before and after the top (at 0.5 of the
        // whole), well inside one sample spacing (2.5e-4 of the whole): the
        // farthest sample is then the junction,
        // and the top is just past it on one side or the other. A search
        // kept to the curve whose end is the farthest sample stops at the
        // junction, 3e-8 from the top.
        for at in [0.5 - 1e-7, 0.5 + 1e-7] {
            let p = whole.control_points.clone();
            let lerp = |a: Vec2, b: Vec2| a + (b - a) * at;
            let (q0, q1, q2) = (lerp(p[0], p[1]), lerp(p[1], p[2]), lerp(p[2], p[3]));
            let (r0, r1) = (lerp(q0, q1), lerp(q1, q2));
            let cut = lerp(r0, r1);
            let pieces = [
                BSpline::uniform(3, vec![p[0], q0, r0, cut]).unwrap(),
                BSpline::uniform(3, vec![cut, r1, q2, p[3]]).unwrap(),
            ];
            for chain in [pieces.to_vec(), reversed(&pieces)] {
                let le = leading_edge(&chain);
                assert_eq!(le.junction, None);
                assert!((le.point - top).norm() < 1e-12, "{at}: {:?}", le.point);
                assert!((leading_edge_radius(&chain) - radius).abs() < 1e-12 * radius, "{at}");
            }
        }
    }

    /// Thickness and camber are of the shape, along its chord: the same
    /// when the airfoil is turned, moved, scaled or listed the other way.
    #[test]
    fn thickness_and_camber_are_along_the_chord() {
        let turned = |curves: &[BSpline], degrees: f64| -> Vec<BSpline> {
            let (sin, cos) = degrees.to_radians().sin_cos();
            let at = |p: Vec2| Vec2::new(cos * p.x - sin * p.y, sin * p.x + cos * p.y) * 2.5 + Vec2::new(3.0, -1.0);
            curves.iter().map(|c| BSpline { control_points: c.control_points.iter().map(|&p| at(p)).collect(), ..c.clone() }).collect()
        };
        let summary = |curves: &[BSpline]| {
            let s = thickness_and_camber(curves).unwrap();
            [s.max_thickness, s.max_thickness_x, s.max_camber, s.max_camber_x]
        };
        // Symmetric: no camber, however it is turned.
        let symmetric = [
            bezier([(1.0, 0.0), (0.6, 0.1), (0.0, 0.08), (0.0, 0.0)]),
            bezier([(0.0, 0.0), (0.0, -0.08), (0.6, -0.1), (1.0, 0.0)]),
        ];
        let flat = summary(&symmetric);
        assert!(flat[0] > 0.1 && flat[2].abs() < 1e-15, "{flat:?}");
        // Cambered.
        let cambered = [
            bezier([(1.0, 0.0), (0.6, 0.16), (0.0, 0.1), (0.0, 0.0)]),
            bezier([(0.0, 0.0), (0.0, -0.04), (0.6, -0.02), (1.0, 0.0)]),
        ];
        let reference = summary(&cambered);
        assert!(reference[2] > 0.03, "{reference:?}");
        for degrees in [0.0, 1.0, -1.0, 3.0, -3.0] {
            for chain in [turned(&symmetric, degrees), reversed(&turned(&symmetric, degrees))] {
                let m = summary(&chain);
                assert!((m[0] - flat[0]).abs() < 1e-10 && (m[1] - flat[1]).abs() < 1e-10 && m[2].abs() < 1e-10, "{degrees}: {m:?} {flat:?}");
            }
            for chain in [turned(&cambered, degrees), reversed(&turned(&cambered, degrees))] {
                let m = summary(&chain);
                assert!(m.iter().zip(&reference).all(|(a, b)| (a - b).abs() < 1e-10), "{degrees}: {m:?} {reference:?}");
            }
        }
    }
}
