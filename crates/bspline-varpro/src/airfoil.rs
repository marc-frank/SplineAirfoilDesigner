//! Airfoil helpers: default tolerances, leading and trailing edge, thickness
//! and camber, resampling, and analytic NACA 4-digit and 5-digit sections.
//!
//! Coordinates are in Selig order: upper trailing edge, over the leading
//! edge, to the lower trailing edge.

use std::f64::consts::PI;

use nalgebra::DMatrix;

use crate::basis::linspace;
use crate::chain::{largest_extent, locate};
use crate::corners::farthest_place;
use crate::curve::{cross, BSpline};
use crate::diagnostics::{span_grid, tangent_angle, TANGENT_CONTINUOUS};
use crate::farthest::{climb, crossing, Outline, Spot};
use crate::linalg::{median, CompleteOrthogonal};
use crate::{Error, Result, Vec2};

/// Analytic NACA section of the 4-digit or the 5-digit series, parameterized
/// by `σ = √x`, which makes the thickness polynomial (one for both series) and
/// the surfaces analytic at the leading edge.
#[derive(Debug, Clone, PartialEq)]
pub struct Naca {
    line: CamberLine,
    t: f64,
    a4: f64,
}

/// The camber line of a [`Naca`] section.
#[derive(Debug, Clone, Copy, PartialEq)]
enum CamberLine {
    Straight,
    /// 4-digit: two parabolas that meet at the largest camber `m`, at `p`.
    Four { m: f64, p: f64 },
    /// 5-digit: a cubic up to `r`, where its curvature has fallen to 0, and a
    /// straight line behind it, or with `ratio` (`k2/k1`) above 0 a second
    /// cubic that turns the line up (reflexed: no pitching moment about the
    /// quarter chord).
    Five { r: f64, k1: f64, ratio: f64 },
}

/// `r`, `k1` (for a design lift coefficient of 0.3) and `k2/k1` of the camber
/// lines 210 to 250 and the reflexed 221 to 251, as NACA published them
/// (Report 537; Ladson and others, NASA TM 4741), by their second and third
/// digits.
const FIVE_DIGIT_LINES: [(&str, f64, f64, f64); 9] = [
    ("10", 0.0580, 361.4, 0.0),
    ("20", 0.1260, 51.64, 0.0),
    ("30", 0.2025, 15.957, 0.0),
    ("40", 0.2900, 6.643, 0.0),
    ("50", 0.3910, 3.230, 0.0),
    ("21", 0.1300, 51.990, 0.000764),
    ("31", 0.2170, 15.793, 0.00677),
    ("41", 0.3180, 6.520, 0.0303),
    ("51", 0.4410, 3.191, 0.1355),
];

impl Naca {
    /// The section `code` names, of four digits (camber, its position,
    /// thickness) or five (design lift coefficient in steps of 0.15, position
    /// of the largest camber in twentieths of the chord, 1 for a reflexed
    /// camber line, thickness). `closed_te` selects the modified coefficient
    /// (-0.1036) for a sharp trailing edge, otherwise the original (-0.1015).
    pub fn new(code: &str, closed_te: bool) -> Result<Self> {
        if !matches!(code.len(), 4 | 5) || !code.chars().all(|c| c.is_ascii_digit()) {
            return Err(Error::NacaDigits);
        }
        let digit = |i: usize| (code.as_bytes()[i] - b'0') as f64;
        let (line, thickness) = code.split_at(code.len() - 2);
        let line = if line.len() == 2 {
            let (m, p) = (digit(0) / 100.0, digit(1) / 10.0);
            if m == 0.0 || p == 0.0 { CamberLine::Straight } else { CamberLine::Four { m, p } }
        } else {
            let &(_, r, k1, ratio) = FIVE_DIGIT_LINES.iter().find(|l| l.0 == &line[1..]).ok_or(Error::NacaCamberLine)?;
            // The line is as high as the lift coefficient it is made for.
            let k1 = k1 * digit(0) / 2.0;
            if k1 == 0.0 { CamberLine::Straight } else { CamberLine::Five { r, k1, ratio } }
        };
        Ok(Naca { line, t: thickness.parse::<f64>().unwrap() / 100.0, a4: if closed_te { -0.1036 } else { -0.1015 } })
    }

    fn thickness(&self, sigma: f64) -> f64 {
        let x = sigma * sigma;
        5.0 * self.t * (0.2969 * sigma - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3) + self.a4 * x.powi(4))
    }

    /// The camber line's height and slope at `x`.
    fn camber(&self, x: f64) -> (f64, f64) {
        match self.line {
            CamberLine::Straight => (0.0, 0.0),
            CamberLine::Four { m, p } if x < p => (m / (p * p) * (2.0 * p * x - x * x), 2.0 * m / (p * p) * (p - x)),
            CamberLine::Four { m, p } => {
                let q = (1.0 - p) * (1.0 - p);
                (m / q * ((1.0 - 2.0 * p) + 2.0 * p * x - x * x), 2.0 * m / q * (p - x))
            }
            CamberLine::Five { r, k1, ratio } => {
                // The cubic's share of the curvature on this side of `r`.
                let share = if x < r { 1.0 } else { ratio };
                let fall = ratio * (1.0 - r).powi(3) + r.powi(3);
                (k1 / 6.0 * (share * (x - r).powi(3) - fall * x + r.powi(3)), k1 / 6.0 * (3.0 * share * (x - r).powi(2) - fall))
            }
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

    /// [`Self::points`] with their coordinates rounded to `decimals`, a tie
    /// to the even digit.
    pub fn rounded(&self, n_per_side: usize, decimals: i32) -> Vec<Vec2> {
        let factor = 10f64.powi(decimals);
        self.points(n_per_side).iter().map(|p| p.map(|v| (v * factor).round_ties_even() / factor)).collect()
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

/// Robust measure of the normal noise of ordered points: a degree-6
/// polynomial is fitted in a local frame to every window of 9 points and the
/// leverage-corrected residual at the window centre kept; the median
/// absolute residual ignores the few windows the polynomial cannot follow.
/// Where it does not quite follow the curve in most windows, as with few
/// points, the measure holds its remainder besides the noise, which
/// [`noise_share`] tells apart.
pub fn noise_level(points: &[Vec2]) -> f64 {
    robust_sigma(&window_residuals(points))
}

/// [`noise_level`] of the points taken every `step`-th one: the residuals
/// of the windows of the `step` interleaved runs (from the first point,
/// from the second, ...) together, so it is the same whichever end the
/// points are listed from. `None` where no run has a window: too few
/// points, or windows that take in so much of an outline that its points
/// no longer run one way along their chord.
fn noise_level_every(points: &[Vec2], step: usize) -> Option<f64> {
    let mut residuals = Vec::new();
    for first in 0..step {
        let run: Vec<Vec2> = points.iter().skip(first).step_by(step).copied().collect();
        residuals.extend(window_residuals(&run));
    }
    (!residuals.is_empty()).then(|| robust_sigma(&residuals))
}

/// How many times the measure of every point the measure of every other
/// point must be to count as remainder where the measure of every third
/// point cannot tell ([`noise_share`]). Among few windows a median scatters
/// widely: NACA 0012 with 21 points a side and normal noise of 1e-3, nearly
/// all of its measure, has a measure every other point more than twice it
/// in 12 of 40 outlines, and one that grows less is not told from noise.
/// The measure of an exact outline grows at least 2.8 times (NACA 0006,
/// 0012, 2412, 4424 and 6409 with 16, 18 and 20 to 23 points a side,
/// rounded to 6 decimals).
const NOISE_GROWTH: f64 = 2.0;

/// The power of the spacing that the remainder of [`noise_level`]'s
/// polynomial grows with while the polynomial follows the curve: one more
/// than its degree, 6.
const REMAINDER_ORDER: i32 = 7;

/// The noise of ordered points: the share of [`noise_level`] that does not
/// grow with their spacing. Noise is the same however far apart the points
/// are, while the remainder of the measure's polynomial, where it does not
/// quite follow the curve, grows with the spacing: 2⁷ = 128 times where it
/// doubles, as long as the polynomial follows the curve. Noise and
/// remainder add in squares, so what the measure of every other point
/// gains over the measure of every point is the remainder's growth, and
/// the remainder in the measure of every point is that gain over 2¹⁴ - 1,
/// taken out of it. Where the measure of every third point has no window,
/// or grows from that of every other point faster than a remainder does
/// ((3/2)⁷ ≈ 17 times), the points are too few for the polynomial to follow
/// their curve, and their remainder may grow far less. A measure of every
/// third point that grows less does not show that it follows: of eight
/// exact NACA outlines with 24 to 42 points a side, 66 of 152 grow 8 to 75
/// times from every point to every other point, not 2⁷, and 81 to 99.8 % of
/// their measure is taken for noise. Where the points are too few by that
/// sign, a measure every other point at least
/// [`NOISE_GROWTH`] times the measure of every point is remainder, and none
/// of it is taken for noise (0); one that grows less may have grown by the
/// scatter of a median of few windows alone, and is taken as above. A
/// measure that does not grow is all noise. Where the points are too few
/// for a window every other point, nothing is taken for noise.
pub fn noise_share(points: &[Vec2]) -> f64 {
    let (Some(sigma), Some(spaced)) = (noise_level_every(points, 1), noise_level_every(points, 2)) else { return 0.0 };
    let gain = spaced * spaced - sigma * sigma;
    if gain <= 0.0 {
        return sigma;
    }
    let follows = noise_level_every(points, 3).is_some_and(|wide| wide <= 1.5f64.powi(REMAINDER_ORDER) * spaced);
    if !follows && spaced >= NOISE_GROWTH * sigma {
        return 0.0;
    }
    let remainder = gain / (4f64.powi(REMAINDER_ORDER) - 1.0);
    (sigma * sigma - remainder).max(0.0).sqrt()
}

/// 1.4826 times the median of the absolute residuals: the standard
/// deviation of normal noise; 0 without residuals.
fn robust_sigma(residuals: &[f64]) -> f64 {
    if residuals.is_empty() {
        0.0
    } else {
        1.4826 * median(residuals)
    }
}

/// The leverage-corrected absolute residual at the centre of every window
/// of 9 points [`noise_level`] takes.
fn window_residuals(points: &[Vec2]) -> Vec<f64> {
    const WINDOW: usize = 9;
    const DEGREE: usize = 6;
    let half = WINDOW / 2;
    let mut residuals = Vec::new();
    if points.len() < WINDOW {
        return residuals;
    }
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
        // The polynomials fitted to the points and to 1 at the centre alone:
        // at the centre, where x is 0, their constant terms.
        let sides = DMatrix::from_fn(WINDOW, 2, |i, k| if k == 0 { y[i] } else { f64::from(i == half) });
        let polynomials = CompleteOrthogonal::new(&v, 1e-15).solve(&sides);
        let (fitted, hat) = (polynomials[(0, 0)], polynomials[(0, 1)]);
        let leverage = (1.0 - hat).max(1e-12);
        residuals.push(((y[half] - fitted) / leverage.sqrt()).abs());
    }
    residuals
}

/// Largest orthogonal error rounding alone can cause (0 for unrounded data):
/// of coordinates rounded to `decimals` places, or, without them, to the
/// places read from the points ([`decimal_places`]). Points that were turned
/// or scaled after they were rounded show no decimals of their own: give
/// those of the data as written, scaled with them.
pub fn precision_floor(points: &[Vec2], decimals: Option<i32>) -> f64 {
    decimals.or_else(|| decimal_places(points)).map_or(0.0, |d| 0.5 * 2f64.sqrt() * 10f64.powi(-d))
}

/// The chord of an outline in Selig order: from its leading edge, the place
/// farthest from the trailing-edge midpoint (the midpoint of the first and
/// last point), to that midpoint. Where two points tie for the farthest,
/// the leading edge is between them on the smoothest curve through the
/// points ([`farthest_place`]), as the outline is cut at its nose. It turns,
/// moves and scales with the points, so lengths measured in chords and
/// places along it do not depend on where the outline lies, how large it is
/// or which way it points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Chord {
    pub leading: Vec2,
    pub trailing: Vec2,
}

impl Chord {
    /// The chord of `points`; `None` without points, where the leading
    /// edge is not a finite point, and where no point is farther from the
    /// trailing-edge midpoint than the ends are (within rounding, 1e-12 of
    /// their distance): an open curve whose ends are its farthest points
    /// (an arc, an S) has no leading edge apart from its trailing edge.
    pub fn of(points: &[Vec2]) -> Option<Chord> {
        let (first, last) = (points.first()?, points.last()?);
        let trailing = (first + last) * 0.5;
        Chord::ahead_of(farthest_place(points, trailing)?.point(points), trailing, *first)
    }

    /// The chord from `leading` to `trailing`, where that is a finite length
    /// and longer than from the outline's end `end` (by more than 1e-12 of it).
    fn ahead_of(leading: Vec2, trailing: Vec2, end: Vec2) -> Option<Chord> {
        let length = (trailing - leading).norm();
        let ends = (end - trailing).norm();
        (length > ends * (1.0 + 1e-12) && length.is_finite()).then_some(Chord { leading, trailing })
    }

    /// Its length: from the leading edge to the trailing-edge midpoint.
    pub fn length(&self) -> f64 {
        (self.trailing - self.leading).norm()
    }

    /// The unit vector from the leading edge toward the trailing edge.
    pub fn direction(&self) -> Vec2 {
        (self.trailing - self.leading) / self.length()
    }

    /// Where `point` is along the chord, in chords from the leading edge: 0
    /// at the leading edge, 1 at the trailing edge (x/c).
    pub fn along(&self, point: Vec2) -> f64 {
        (point - self.leading).dot(&self.direction()) / self.length()
    }

    /// How far `point` is to the left of the chord looking from the leading
    /// edge toward the trailing edge, in chords (y/c, up on an outline whose
    /// trailing edge is to the right).
    pub fn across(&self, point: Vec2) -> f64 {
        cross(self.direction(), point - self.leading) / self.length()
    }

    /// The chord of fitted curves, a chain in Selig order: from its leading
    /// edge on the curve, the chain point farthest from the trailing-edge
    /// midpoint (the midpoint of the chain's two ends), found to rounding
    /// ([`leading_edge`]), to that midpoint. `None` without curves, and
    /// where no chain point is farther from that midpoint than the ends are
    /// (within 1e-12 of their distance), as [`Chord::of`].
    pub fn of_curves(curves: &[BSpline]) -> Option<Chord> {
        if curves.is_empty() {
            return None;
        }
        let farthest = farthest(curves);
        nose(curves, &farthest).map(|le| Chord { leading: le.point, trailing: farthest.te })
    }

    /// Where `point` goes when the chord is placed from (0, 0) to (1, 0):
    /// `(along, across)`, the map of the plane that turns about the leading
    /// edge, moves it to (0, 0) and scales by one over the length. A
    /// similarity, so a B-spline is placed by placing its control points
    /// (its knots stay), and lengths in chords do not change.
    pub fn place(&self, point: Vec2) -> Vec2 {
        Vec2::new(self.along(point), self.across(point))
    }
}

/// The size of ordered points that the default tolerance's Size rule and
/// the corner test's sparse spacing scale with: the length of their chord
/// ([`Chord`]), which does not change when they are turned, or, for points
/// without one (an arc, an S: open curves whose ends are their farthest
/// points from their midpoint), their largest extent along x or y.
pub fn outline_size(points: &[Vec2]) -> f64 {
    Chord::of(points).map_or_else(|| largest_extent(points), |c| c.length())
}

/// A tolerance a fit can meet without chasing rounding or noise: the
/// largest of one unit in the last decimal of rounded data, the expected
/// maximum of the estimated noise (the share of the noise measure that does
/// not grow with the spacing of the points, [`noise_share`], unless
/// rounding explains it) and 1e-6 times the size of the points
/// ([`outline_size`]: the chord, or the largest extent of points without
/// one). `decimals` overrides the detected decimal places, which points
/// rotated or scaled after they were rounded no longer show.
pub fn default_tolerance(points: &[Vec2], decimals: Option<i32>) -> f64 {
    default_tolerance_and_source(points, decimals).0
}

/// Which of [`default_tolerance`]'s three rules set its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToleranceSource {
    /// 1e-6 times the airfoil's chord ([`outline_size`]).
    Size,
    /// One unit in the last decimal of the rounded data, to three figures.
    Decimals,
    /// The expected maximum of the estimated noise of the points.
    Noise,
}

/// [`default_tolerance`] and the rule that set it: the largest of the
/// three. Where the last decimal and the size give the same value to three
/// figures (a chord a little longer than 1), it is the decimal's, the
/// reason a reader of the file can see.
pub fn default_tolerance_and_source(points: &[Vec2], decimals: Option<i32>) -> (f64, ToleranceSource) {
    let mut tol = (1e-6 * outline_size(points), ToleranceSource::Size);
    let sigma = noise_share(points);
    if let Some(d) = decimals.or_else(|| decimal_places(points)) {
        let unit = 10f64.powi(-d);
        let figures = |v: f64| format!("{v:.2e}");
        if unit > tol.0 || figures(unit) == figures(tol.0) {
            tol = (unit.max(tol.0), ToleranceSource::Decimals);
        }
        if sigma <= 3.0 * unit / 12f64.sqrt() {
            return tol;
        }
    }
    let expected_max = (2.0 * (points.len().max(2) as f64).ln()).sqrt() + 0.5;
    if expected_max * sigma > tol.0 {
        tol = (expected_max * sigma, ToleranceSource::Noise);
    }
    tol
}

fn chain_start(curves: &[BSpline]) -> Vec2 {
    curves[0].start()
}

fn chain_end(curves: &[BSpline]) -> Vec2 {
    curves[curves.len() - 1].end()
}

/// Where the leading edge of a chain is: the point farthest from the
/// trailing-edge midpoint, or where several tie for it, the point between
/// them ([`leading_edge`]).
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
/// to end, and every sample farther than its neighbours (a junction's two
/// samples are one) is refined to where the distance stops growing: the
/// zero of its derivative `(C - te)·C'`, bisected between the sample and the
/// neighbour toward which the distance grows. The zero is found to
/// rounding, where the flat top of the distance itself would place it only
/// to about the square root of the machine epsilon, and so to the same
/// point whichever end the chain is listed from. When the sample is a
/// junction, the derivative on each side says where the top is: if the
/// distance grows up to the junction from both sides (a corner, as of a
/// sharp nose, or a smooth top exactly there), the top is the junction,
/// whose point is the middle of the two curves' ends (one point where they
/// meet); otherwise it is on each side where the distance grows away from
/// the junction. A top refined to within rounding of a junction (1e-12 of
/// its curve's domain) is on the junction: where a smooth top lies exactly
/// there, the derivative is zero at the junction, its sign is rounding, and
/// the refinement lands a few units in the last place to one side or the
/// other. The same holds for a knot inside a curve.
///
/// The leading edge is the farthest of the refined tops, and every top as
/// far to within rounding (1e-12 of the size of the coordinates) is as much
/// the leading edge: a tie is never broken by the order the points are
/// listed in. Where the tied tops are one point (found on a junction and
/// beside it), it is that point, the junction if one of them is. Where they
/// are apart, as the two mirror-image tops of a symmetric outline whose
/// nose is flat or bulges out on both sides of its middle, the leading edge
/// is where the curve between the first and the last of them crosses the
/// ray from the trailing-edge midpoint through their middle (the farthest
/// such point): on a symmetric outline its axis, so the chord is the axis
/// and the outline has no camber, listed either way. Where the curve tells
/// no such place (it crosses the ray only behind that midpoint, or the
/// middle is the midpoint, as of an arc whose farthest points are its ends),
/// the leading edge is halfway between them in the chain's parameter, as
/// [`farthest_place`] takes the middle of tied points.
pub fn leading_edge(curves: &[BSpline]) -> LeadingEdge {
    leading_of(curves, &farthest(curves))
}

/// [`leading_edge`] from the tops of the distance.
fn leading_of(curves: &[BSpline], Farthest { tops, te, tie }: &Farthest) -> LeadingEdge {
    let (first, last) = (tops[0], tops[tops.len() - 1]);
    if (last.point - first.point).norm() <= *tie {
        return tops.iter().copied().find(|t| t.junction.is_some()).unwrap_or(first);
    }
    let spot = |t: LeadingEdge| Spot { piece: t.section, parameter: t.parameter, point: t.point };
    if let Some(s) = crossing(&Chain(curves), *te, spot(first), spot(last), *tie) {
        return on_chain(curves, s.piece, s.parameter);
    }
    let along = |t: LeadingEdge| {
        let (lo, hi) = curves[t.section].domain();
        t.section as f64 + (t.parameter - lo) / (hi - lo)
    };
    let (section, share) = locate(0.5 * (along(first) + along(last)), curves.len());
    let (lo, hi) = curves[section].domain();
    on_chain(curves, section, lo + share * (hi - lo))
}

/// The leading edge of a chain that has one apart from its trailing edge
/// ([`Chord::ahead_of`]): what has a chord ([`Chord::of_curves`]). `None` of
/// an open curve whose ends are its farthest points, as a mean line or one
/// surface.
fn nose(curves: &[BSpline], farthest: &Farthest) -> Option<LeadingEdge> {
    let le = leading_of(curves, farthest);
    Chord::ahead_of(le.point, farthest.te, chain_start(curves)).map(|_| le)
}

/// Fitted curves as one [`Outline`], a curve a piece, sampled at
/// [`SAMPLES`] parameters and bisected to neighbouring numbers.
struct Chain<'a>(&'a [BSpline]);

impl Outline for Chain<'_> {
    fn point(&self, s: usize, u: f64) -> Vec2 {
        self.0[s].point(u)
    }

    fn slope(&self, s: usize, u: f64, from: Vec2) -> f64 {
        let d = self.0[s].derivatives(u, 1);
        (d[0] - from).dot(&d[1])
    }

    fn samples(&self, s: usize) -> Vec<f64> {
        let (lo, hi) = self.0[s].domain();
        linspace(lo, hi, SAMPLES)
    }

    fn halfway(&self, lo: f64, hi: f64) -> Option<f64> {
        Some(0.5 * (lo + hi)).filter(|m| lo < *m && *m < hi)
    }
}

/// Samples of each curve the leading edge is looked for on
/// ([`far_samples`] leaves out those that cannot be it).
const SAMPLES: usize = 2001;

/// The tops of the distance from the trailing-edge midpoint that tie for
/// the farthest ([`leading_edge`]).
struct Farthest {
    /// In chain order, at least one.
    tops: Vec<LeadingEdge>,
    /// The trailing-edge midpoint.
    te: Vec2,
    /// Lengths closer than this are equal.
    tie: f64,
}

fn farthest(curves: &[BSpline]) -> Farthest {
    farthest_among(curves, false)
}

/// [`farthest`], looking at every sample with `all`.
fn farthest_among(curves: &[BSpline], all: bool) -> Farthest {
    let last = SAMPLES - 1;
    let n = curves.len();
    let te = 0.5 * (chain_start(curves) + chain_end(curves));
    let distance = |s: usize, u: f64| (curves[s].point(u) - te).norm();
    let chain = Chain(curves);
    let slope = |s: usize, u: f64| chain.slope(s, u, te);
    // The top of the distance between parameters `lo`, where it grows, and
    // `hi`, where it does not; the end it grows to when it does not turn.
    let top = |s: usize, lo: f64, hi: f64| -> f64 {
        if slope(s, hi) > 0.0 {
            return hi;
        }
        // Not growing at `lo` (also a NaN): no top inside.
        let grows = slope(s, lo) > 0.0;
        if grows { climb(&chain, s, lo, hi, te).parameter } else { lo }
    };
    let grids: Vec<Vec<f64>> = (0..n).map(|s| chain.samples(s)).collect();
    let d = far_samples(curves, &grids, distance, all);
    let mut tops = Vec::new();
    for s in 0..n {
        // A junction is one node, read at the end of the curve ending there.
        for j in usize::from(s > 0)..SAMPLES {
            let on_junction = j == last && s + 1 < n;
            let here = if on_junction { d[s][j].max(d[s + 1][0]) } else { d[s][j] };
            let before = if j > 0 { d[s][j - 1] } else { f64::NEG_INFINITY };
            let after = match j {
                _ if j < last => d[s][j + 1],
                _ if on_junction => d[s + 1][1],
                _ => f64::NEG_INFINITY,
            };
            if here == f64::NEG_INFINITY || !(here >= before && here >= after) {
                continue;
            }
            if on_junction {
                let (end, start) = (curves[s].domain().1, curves[s + 1].domain().0);
                // The distance grows toward the junction along the curve
                // ending there, and away from it along the one starting
                // there.
                let grows_to_end = slope(s, end) >= 0.0;
                let falls_from_start = slope(s + 1, start) <= 0.0;
                if grows_to_end && falls_from_start {
                    tops.push(on_chain(curves, s, end));
                }
                if !grows_to_end {
                    tops.push(on_chain(curves, s, top(s, grids[s][last - 1], end)));
                }
                if !falls_from_start {
                    tops.push(on_chain(curves, s + 1, top(s + 1, start, grids[s + 1][1])));
                }
            } else {
                let (grid, g) = (&grids[s], slope(s, grids[s][j]));
                let v = match j {
                    _ if g > 0.0 && j < last => top(s, grid[j], grid[j + 1]),
                    _ if g < 0.0 && j > 0 => top(s, grid[j - 1], grid[j]),
                    _ => grid[j],
                };
                tops.push(on_chain(curves, s, v));
            }
        }
    }
    // Distances that are NaN have no top.
    if tops.is_empty() {
        tops.push(on_chain(curves, 0, grids[0][0]));
    }
    let tie = ROUNDING * size(curves, te);
    let far = |t: &LeadingEdge| (t.point - te).norm();
    let best = tops.iter().map(far).fold(f64::NEG_INFINITY, f64::max);
    tops.retain(|t| far(t) >= best - tie);
    if tops.is_empty() {
        tops.push(on_chain(curves, 0, grids[0][0]));
    }
    tops.sort_by(|a, b| a.section.cmp(&b.section).then(a.parameter.total_cmp(&b.parameter)));
    tops.dedup_by(|a, b| a.section == b.section && a.parameter == b.parameter);
    Farthest { tops, te, tie }
}

/// Samples of a curve between two that [`far_samples`] always takes.
const COARSE: usize = 20;

/// The distances at the samples `grids` of the curves, and minus infinity
/// at those that cannot be near the farthest point of the chain: between
/// two samples the distance is at most the middle of theirs and half of
/// what the curve runs at its greatest speed, which is at most its largest
/// derivative control point. A stretch that stays below the farthest of
/// every twentieth sample holds no top that counts, so it is not sampled:
/// of an airfoil all but the nose. `all` samples everything.
fn far_samples(curves: &[BSpline], grids: &[Vec<f64>], distance: impl Fn(usize, f64) -> f64, all: bool) -> Vec<Vec<f64>> {
    let coarse: Vec<Vec<f64>> = grids.iter().enumerate().map(|(s, grid)| grid.iter().step_by(COARSE).map(|&u| distance(s, u)).collect()).collect();
    let best = coarse.iter().flatten().copied().fold(f64::NEG_INFINITY, f64::max);
    // The farthest top is as far as the farthest sample, to the rounding of
    // a distance (the slack is well over it and the tie) and, where two
    // sections do not meet, to the gap between them: their junction is its
    // middle.
    let gap = curves.windows(2).map(|w| (w[1].start() - w[0].end()).norm()).fold(0.0, f64::max);
    let floor = best - gap - 1e-6 * size(curves, Vec2::zeros());
    let mut d: Vec<Vec<f64>> = grids.iter().map(|grid| vec![f64::NEG_INFINITY; grid.len()]).collect();
    let speeds: Vec<f64> = curves.iter().map(greatest_speed).collect();
    // Nothing is left out of a chain that may jump, whose farthest sample
    // need not be beside a top, nor of one with a place that is no number.
    let all = all || !floor.is_finite() || speeds.iter().any(|v| !v.is_finite());
    for ((s, grid), speed) in grids.iter().enumerate().zip(speeds) {
        for (i, ends) in coarse[s].windows(2).enumerate() {
            let (a, b) = (i * COARSE, (i + 1) * COARSE);
            let most = 0.5 * (ends[0] + ends[1] + speed * (grid[b] - grid[a]));
            if !all && most < floor {
                continue;
            }
            for (at, &u) in d[s][a..=b].iter_mut().zip(&grid[a..=b]) {
                *at = distance(s, u);
            }
        }
    }
    d
}

/// A bound of the speed of a curve over its domain: the largest of the
/// control points of its derivative, infinite where the curve may jump (a
/// knot as often as the degree and once more).
fn greatest_speed(curve: &BSpline) -> f64 {
    let p = curve.degree;
    let speeds = curve.control_points.windows(2).enumerate().map(|(i, q)| p as f64 * (q[1] - q[0]).norm() / (curve.knots[i + p + 1] - curve.knots[i + 1]));
    speeds.fold(0.0, |m, v| if v <= m { m } else if v.is_nan() { f64::INFINITY } else { v })
}

/// The size of the coordinates, which their rounding is a fraction of:
/// the largest distance of a control point or `te` from the origin.
fn size(curves: &[BSpline], te: Vec2) -> f64 {
    curves.iter().flat_map(|c| &c.control_points).fold(te.norm(), |m, p| m.max(p.norm()))
}

/// Lengths and parameters closer than this fraction of their size (the
/// coordinates', the curve's domain) are the same: rounding of the
/// evaluation is some 1e-16 of it, the fit of a mirror-symmetric set of
/// points is mirror-exact to some 1e-14, and a real difference between
/// two tops is many orders larger. Where the distance is level on a
/// junction, rounding decides the sign of its derivative there and the
/// top's refinement stops a few units in the last place beside the
/// junction, on either side.
pub(crate) const ROUNDING: f64 = 1e-12;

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

/// Radius of curvature at the leading edge (infinite for zero curvature, not
/// a number where the curvature is none and for a chain without a leading
/// edge, one without a chord: [`Chord::of_curves`]).
///
/// Where pieces meet, on a junction or on a knot inside a curve, the point
/// belongs to both pieces: where their tangents turn (a corner, such as a
/// sharp nose, or a vertex of a polyline) the leading edge is sharp and its
/// radius 0; where the tangent goes on, the radius is the smaller of the
/// two sides' (they differ where only the tangent is continuous, G1 or C1,
/// and agree from G2 and C2 up). So neither the order the curves are listed
/// in nor the side the point is read from decides it. Where several tops
/// tie for the farthest ([`leading_edge`]), each is as much the leading
/// edge, and the radius is the smallest of theirs: a flat nose between two
/// corners is sharp.
pub fn leading_edge_radius(curves: &[BSpline]) -> f64 {
    let farthest = farthest(curves);
    if nose(curves, &farthest).is_none() {
        return f64::NAN;
    }
    // The smallest, and NaN if one is.
    farthest.tops.iter().map(|top| radius_at(curves, top)).fold(f64::INFINITY, |m, r| if r.is_nan() || r < m { r } else { m })
}

/// The radius of curvature of the chain at `top` ([`leading_edge_radius`]).
fn radius_at(curves: &[BSpline], top: &LeadingEdge) -> f64 {
    let (s, u) = (top.section, top.parameter);
    let curvature = |d: &[Vec2]| crate::curve::curvature(d[1], d[2]).abs();
    let (lo, hi) = curves[s].domain();
    let sides = match top.junction {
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
    // Infinite for zero curvature, NaN for one that is no number.
    1.0 / kappa
}

/// The integrals of `rate` along a curve, from its start to each of `samples`
/// evenly spaced parameters and its knots (trapezoid rule): those parameters,
/// and per component of the rate its integral up to each. `rate` is given
/// the point and the derivatives up to `order`.
///
/// The knots are samples too, and each step takes its rates from inside
/// the step: at a knot where the rate jumps (the speed at a vertex of a
/// degree-1 curve), the step before it the limit from the left, the step
/// after it the one from the right. A step across such a knot averaged the
/// speeds of two spans, and where rounding put a sample just before one knot
/// and just after its mirror image, a mirror-symmetric curve had arc lengths,
/// and so resampled points, that were not.
pub fn cumulative<const N: usize>(curve: &BSpline, samples: usize, order: usize, rate: impl Fn(&[Vec2]) -> [f64; N]) -> (Vec<f64>, [Vec<f64>; N]) {
    let (lo, hi) = curve.domain();
    let mut u = linspace(lo, hi, samples);
    u.extend(curve.knots.iter().copied().filter(|&t| lo < t && t < hi));
    u.sort_by(f64::total_cmp);
    u.dedup();
    let mut sums: [Vec<f64>; N] = std::array::from_fn(|_| vec![0.0]);
    let mut start = rate(&curve.derivatives(u[0], order));
    for i in 1..u.len() {
        let next = rate(&curve.derivatives(u[i], order));
        let end = if curve.knots.contains(&u[i]) { rate(&curve.left_derivatives(u[i], order)) } else { next };
        for (c, sum) in sums.iter_mut().enumerate() {
            sum.push(sum[i - 1] + 0.5 * (end[c] + start[c]) * (u[i] - u[i - 1]));
        }
        start = next;
    }
    (u, sums)
}

/// The arc length along a curve, tabled on 4096 samples and its knots
/// ([`cumulative`]).
#[derive(Debug, Clone, PartialEq)]
pub struct ArcTable {
    /// Parameters, increasing over the curve's domain.
    u: Vec<f64>,
    /// The arc length from the curve's start to each.
    s: Vec<f64>,
}

impl ArcTable {
    pub fn of(curve: &BSpline) -> Self {
        let (u, [s]) = cumulative(curve, 4096, 1, |d| [d[1].norm()]);
        ArcTable { u, s }
    }

    /// The length of the whole curve (not a number where a point is not).
    pub fn length(&self) -> f64 {
        self.s[self.s.len() - 1]
    }

    /// The arc length from the curve's start to parameter `u`.
    pub fn at(&self, u: f64) -> f64 {
        interp(u, &self.u, &self.s)
    }

    /// The parameter at arc length `s` from the curve's start.
    pub fn parameter(&self, s: f64) -> f64 {
        interp(s, &self.s, &self.u)
    }

    /// Parameters of `n` points evenly spaced along the arc, or evenly in
    /// the parameter on a curve that does not move or has a point that is
    /// not a number (a diverged fit's).
    pub fn evenly(&self, n: usize) -> Vec<f64> {
        let length = self.length();
        if length.is_finite() && length > 0.0 {
            linspace(0.0, length, n).into_iter().map(|s| self.parameter(s)).collect()
        } else {
            linspace(self.u[0], self.u[self.u.len() - 1], n)
        }
    }
}

/// Linear interpolation of `(xs, ys)` at `x`, constant beyond the ends; the
/// first of `ys` where `x` is not a number.
pub fn interp(x: f64, xs: &[f64], ys: &[f64]) -> f64 {
    let n = xs.len();
    if x.is_nan() || n < 2 || x <= xs[0] {
        return ys[0];
    }
    if x >= xs[n - 1] {
        return ys[n - 1];
    }
    // Within 0..n-1 also where `xs` is not ordered (not a number in it).
    let i = xs.partition_point(|&v| v <= x).saturating_sub(1).min(n - 2);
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
/// cluster at both edges. A chain without a leading edge (without a chord,
/// [`Chord::of_curves`]: a mean line, one surface) has no sides: as many
/// points are cosine spaced over its whole length.
pub fn resample(curves: &[BSpline], n_per_side: usize) -> Result<Vec<Vec2>> {
    Ok(sample(curves, n_per_side, false)?.0)
}

/// [`resample`] with every junction of the chain among the points: the
/// point where curve `k` ends and curve `k + 1` starts, exactly, at its
/// place in the order, besides the cosine-spaced points (a junction that is
/// the leading edge, or one of them, is that point). Returns the points and
/// the index of each junction among them, increasing. So an outline sampled
/// from a chain can be cut where the chain's sections meet.
pub fn resample_with_junctions(curves: &[BSpline], n_per_side: usize) -> Result<(Vec<Vec2>, Vec<usize>)> {
    sample(curves, n_per_side, true)
}

fn sample(curves: &[BSpline], n_per_side: usize, with_junctions: bool) -> Result<(Vec<Vec2>, Vec<usize>)> {
    if n_per_side < 2 {
        return Err(Error::PointsPerSide);
    }
    let tables: Vec<ArcTable> = curves.iter().map(ArcTable::of).collect();
    // The arc length along the chain where each curve starts, and at its end.
    let mut starts = vec![0.0];
    for (k, table) in tables.iter().enumerate() {
        starts.push(starts[k] + table.length());
    }
    let ends = &starts[1..];
    let total = ends[ends.len() - 1];
    let nose = nose(curves, &farthest(curves));
    // The arc length of every point.
    let place: Vec<f64> = match nose {
        Some(le) => {
            let s_le = starts[le.section] + tables[le.section].at(le.parameter);
            let f = cosine_spacing(n_per_side);
            f.iter().map(|v| v * s_le).chain(f[1..].iter().map(|v| s_le + v * (total - s_le))).collect()
        }
        None => cosine_spacing(2 * n_per_side - 1).iter().map(|v| v * total).collect(),
    };
    let at = |value: f64| {
        let k = ends.partition_point(|&end| end <= value).min(curves.len() - 1);
        curves[k].point(tables[k].parameter(value - starts[k]))
    };
    let mut out: Vec<Vec2> = place.iter().map(|&v| at(v)).collect();
    if let Some(le) = nose {
        out[n_per_side - 1] = le.point;
    }
    out[0] = chain_start(curves);
    let n = out.len();
    out[n - 1] = chain_end(curves);
    if !with_junctions || curves.len() < 2 {
        return Ok((out, vec![]));
    }
    // Merge the junctions in by arc length. One at the place of a point
    // (within rounding of the length) is that point; else it goes in
    // between, before the points that are farther along.
    let same = 1e-12 * total;
    let mut merged = Vec::with_capacity(n + curves.len());
    let mut junctions = Vec::with_capacity(curves.len() - 1);
    let mut next = 0;
    for (k, &s) in ends[..curves.len() - 1].iter().enumerate() {
        while next < n && place[next] < s - same {
            merged.push(out[next]);
            next += 1;
        }
        // The ends of the chain stay its ends.
        let on = next < n && (place[next] - s).abs() <= same && next != 0 && next != n - 1;
        junctions.push(merged.len());
        merged.push(curves[k].end());
        if on {
            next += 1;
        }
    }
    merged.extend_from_slice(&out[next..]);
    Ok((merged, junctions))
}

/// +1 when the points run counterclockwise (the right-hand normal points
/// out of the shape they enclose; an airfoil listed in Selig order, from
/// the trailing edge over the upper side), else -1.
///
/// Points that enclose no area to within rounding, as a straight line or a
/// point-symmetric S, have no turning sense: rounding gives the sum one
/// sign or the other, often the same both ways round. They count as
/// counterclockwise when they run from left to right (from bottom to top
/// when they run straight up or down), so listed the other way they turn
/// round, as the right-hand normal does. The area is taken about the first
/// point, so that it is that of the shape wherever it lies; rounding is
/// 1e-12 of the product of the shape's size and how far its points lie from
/// the origin, which the rounding of their coordinates grows with.
pub fn orientation(points: &[Vec2]) -> f64 {
    let (Some(&first), Some(&last)) = (points.first(), points.last()) else { return 1.0 };
    let n = points.len();
    let area: f64 = (0..n).map(|i| cross(points[i] - first, points[(i + 1) % n] - first)).sum();
    let farthest = |from: Vec2| points.iter().fold(0.0, |m: f64, p| m.max((p - from).norm()));
    let (size, reach) = (farthest(first), farthest(Vec2::zeros()));
    let sign = |v: f64| if v < 0.0 { -1.0 } else { 1.0 };
    if area.abs() > 1e-12 * size * reach.max(size) {
        return sign(area);
    }
    let run = last - first;
    sign(if run.x.abs() > 1e-12 * reach.max(size) { run.x } else { run.y })
}

/// The chain listed counterclockwise, as Selig order lists an airfoil:
/// from the trailing edge along the upper side, over the leading edge and
/// back along the lower side. A chain that runs clockwise (from the
/// trailing edge along the lower side) is reversed: its curves in reverse
/// order, each run the other way ([`BSpline::reversed`]), so that curve
/// `k` of airfoils listed either way is the same part of their outlines.
/// One that runs counterclockwise is as it is. The sense is that of the
/// polygon of 64 steps a curve, equal in parameter, closed by a straight
/// trailing edge ([`orientation`]): a chain that encloses no area is listed
/// from left to right.
pub fn counterclockwise(curves: &[BSpline]) -> Vec<BSpline> {
    let points: Vec<Vec2> = curves
        .iter()
        .flat_map(|c| {
            let (a, b) = c.domain();
            (0..=64).map(move |i| c.point(a + (b - a) * i as f64 / 64.0))
        })
        .collect();
    if orientation(&points) < 0.0 {
        curves.iter().rev().map(BSpline::reversed).collect()
    } else {
        curves.to_vec()
    }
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

/// The largest `|y|`: its index, and the first and the last of the values
/// beside it that are as large to within rounding ([`peak`]).
fn top(y: &[f64]) -> (usize, usize, usize) {
    let j = (0..y.len()).fold(0, |b, k| if y[k].abs() > y[b].abs() { k } else { b });
    let level = |k: usize| y[k].abs() >= y[j].abs() - ROUNDING;
    let (mut first, mut last) = (j, j);
    while first > 0 && level(first - 1) {
        first -= 1;
    }
    while last + 1 < y.len() && level(last + 1) {
        last += 1;
    }
    (j, first, last)
}

/// `(x, y)` of the largest `|y|`, refined by a parabola through its neighbours.
///
/// The parabola is written from the middle point, `y1 + B t + A t²` with
/// `t = x - x1`: in the coefficients of `x` itself its value at the top is
/// the difference of terms some 1e7 times larger (`x²` times a step of 1e-4
/// over the cube of the step), which left rounding of 1e-10 in the peak.
///
/// The values are fractions of the chord. Every sample next to the largest
/// whose `|y|` is within rounding of it (1e-12) is as much the peak, and
/// where there are several, the peak is at the middle of that level rather
/// than at the first of them in order of x. A peak within rounding of zero,
/// as the camber of a symmetric airfoil, is zero and has no sign, and its
/// level is the whole chord, so it is at the middle: the largest rounding
/// noise placed it, and its sign, where it happened to be largest.
fn peak(x: &[f64], y: &[f64]) -> (f64, f64) {
    let (j, first, last) = top(y);
    if first < last {
        let value = if y[j].abs() <= ROUNDING { 0.0 } else { y[j] };
        return (0.5 * (x[first] + x[last]), value);
    }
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
/// The airfoil is placed so the chord runs from (0, 0) to (1, 0)
/// ([`Chord::place`]), split into its two surfaces at the leading edge, and
/// the surfaces are compared at the same x. So the measures are those of
/// the shape: the same however the airfoil is placed, turned or scaled, and
/// whichever end its points are listed from.
///
/// A surface as a function of x is what is seen of it from the trailing
/// edge: at each x its last crossing, from the leading edge on, of the
/// station. Where a surface runs across the chord (a flat nose, whose points
/// have x = 0 but for rounding) or back toward the leading edge (a nose that
/// bulges on both sides of its middle), the stretch before is hidden. The
/// crossing is told by 32 samples of every knot span, and found on the
/// curve between the two samples beside it.
pub fn thickness_and_camber(curves: &[BSpline]) -> Result<Shape> {
    const STATIONS: usize = 201;
    let farthest = (!curves.is_empty()).then(|| farthest(curves));
    let Some((le, te, tie)) = farthest.and_then(|f| nose(curves, &f).map(|le| (le, f.te, f.tie))) else {
        return Err(Error::NoseAtEnd);
    };
    let chord = Chord { leading: le.point, trailing: te };
    // What the leading edge's tops tie within: the corners of a flat nose
    // are as far apart along the chord as rounding left them.
    let level = tie / chord.length();
    let curves: Vec<BSpline> =
        curves.iter().map(|c| BSpline { control_points: c.control_points.iter().map(|&p| chord.place(p)).collect(), ..c.clone() }).collect();
    let nose = (le.section, le.parameter, Vec2::zeros());
    let samples: Vec<(usize, f64, Vec2)> =
        curves.iter().enumerate().flat_map(|(s, c)| span_grid(c, 32).into_iter().map(move |u| (s, u, c.point(u)))).collect();
    // The two surfaces, each from the leading edge to the trailing edge.
    let (before, after) = samples.split_at(samples.partition_point(|&(s, u, _)| (s, u) < (nose.0, nose.1)));
    let mut sides = [Side::new(&curves, level, [nose].into_iter().chain(before.iter().rev().copied())), Side::new(&curves, level, [nose].into_iter().chain(after.iter().copied()))];
    if orientation(&samples.iter().map(|&(_, _, at)| at).collect::<Vec<_>>()) < 0.0 {
        sides.swap(0, 1);
    }
    let distributions = |xs: &[f64]| -> (Vec<f64>, Vec<f64>) {
        xs.iter()
            .map(|&x| {
                let (yu, yl) = (sides[0].at(x), sides[1].at(x));
                (yu - yl, 0.5 * (yu + yl))
            })
            .unzip()
    };
    let stations = cosine_spacing(STATIONS);
    let (thickness, camber) = distributions(&stations);
    // The peak of the stations, and twice again of 21 stations around it.
    let largest = |of: &dyn Fn(&[f64]) -> Vec<f64>, values: &[f64]| {
        let (mut x, mut y) = (stations.clone(), values.to_vec());
        for _ in 0..2 {
            let (_, first, last) = top(&y);
            x = linspace(x[first.saturating_sub(1)], x[(last + 1).min(x.len() - 1)], 21);
            y = of(&x);
        }
        peak(&x, &y)
    };
    let (max_thickness_x, max_thickness) = largest(&|x| distributions(x).0, &thickness);
    let (max_camber_x, max_camber) = largest(&|x| distributions(x).1, &camber);
    Ok(Shape { stations, thickness, camber, chord: chord.length(), max_thickness, max_thickness_x, max_camber, max_camber_x })
}

/// A surface of an airfoil whose chord runs from (0, 0) to (1, 0), as seen
/// from the trailing edge ([`thickness_and_camber`]).
struct Side<'a> {
    curves: &'a [BSpline],
    /// Samples from the leading edge to the trailing edge: the curve, the
    /// parameter and the point.
    samples: Vec<(usize, f64, Vec2)>,
    /// The least x from each sample on.
    least: Vec<f64>,
    /// Places along the chord closer than this are the same.
    level: f64,
}

impl<'a> Side<'a> {
    fn new(curves: &'a [BSpline], level: f64, samples: impl Iterator<Item = (usize, f64, Vec2)>) -> Self {
        let samples: Vec<_> = samples.collect();
        let mut least: Vec<f64> = samples.iter().map(|(_, _, at)| at.x).collect();
        for i in (1..least.len()).rev() {
            least[i - 1] = least[i - 1].min(least[i]);
        }
        Side { curves, samples, least, level }
    }

    /// The surface's y at `x`, beyond its ends that of the end.
    fn at(&self, x: f64) -> f64 {
        // The last sample that is not past `x`: all after it are.
        let i = self.least.partition_point(|&v| v <= x + self.level).saturating_sub(1);
        let (s, a, from) = self.samples[i];
        let Some(&(next, b, to)) = self.samples.get(i + 1) else { return from.y };
        if x - from.x <= self.level {
            return from.y;
        }
        let share = (x - from.x) / (to.x - from.x);
        // From one curve to the next: they meet there, or are taken to by a
        // straight line.
        if next != s {
            return from.y + share * (to.y - from.y);
        }
        // Newton's steps within the bracket, else its middle. `before` is on
        // the leading edge's side of the crossing, `after` past it.
        let (mut before, mut after, mut u) = (a, b, a + share * (b - a));
        loop {
            let d = self.curves[s].derivatives(u, 1);
            if d[0].x <= x {
                before = u;
            } else {
                after = u;
            }
            let newton = u + (x - d[0].x) / d[1].x;
            let inside = before.min(after) < newton && newton < before.max(after);
            let to = if inside { newton } else { 0.5 * (before + after) };
            // Newton's error after a step is some square of the step: past
            // this one it is rounding, in `y` along the tangent too.
            let small = |to: f64| (to - u).abs() <= 1e-8 * (b - a).abs();
            if small(newton) || small(to) {
                let to = if small(newton) { newton } else { to };
                return d[0].y + d[1].y * (to - u);
            }
            u = to;
        }
    }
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
        let pts: Vec<Vec2> = Naca::new("2412", true).unwrap().rounded(81, 6);
        assert_eq!(pts.len(), 161);
        assert_eq!(pts[80], Vec2::new(0.0, 0.0));
        assert_eq!(decimal_places(&pts), Some(6));
        assert_eq!(default_tolerance(&pts, Some(6)), 1e-6);
        assert!(Naca::new("24x2", true).is_err());
    }

    /// NACA 23012 is the airfoil NACA published: its ordinates (percent of
    /// the chord) in Report 824, computed by hand and given to two decimals.
    #[test]
    fn naca_23012_has_its_published_ordinates() {
        let published = [
            (1.25, 2.67, -1.23),
            (2.5, 3.61, -1.71),
            (5.0, 4.91, -2.26),
            (7.5, 5.80, -2.61),
            (10.0, 6.43, -2.92),
            (15.0, 7.19, -3.50),
            (20.0, 7.50, -3.97),
            (25.0, 7.60, -4.28),
            (30.0, 7.55, -4.46),
            (40.0, 7.14, -4.48),
            (50.0, 6.41, -4.17),
            (60.0, 5.47, -3.67),
            (70.0, 4.36, -3.00),
            (80.0, 3.08, -2.16),
            (90.0, 1.68, -1.23),
            (95.0, 0.92, -0.70),
        ];
        let points = Naca::new("23012", false).unwrap().points(2001);
        let at = |side: &[Vec2], x: f64| {
            let k = side.partition_point(|p| p.x < x).max(1);
            let (a, b) = (side[k - 1], side[k]);
            a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x)
        };
        let upper: Vec<Vec2> = points[..=2000].iter().rev().copied().collect();
        for (x, up, low) in published {
            let (u, l) = (100.0 * at(&upper, x / 100.0), 100.0 * at(&points[2000..], x / 100.0));
            assert!((u - up).abs() < 0.035 && (l - low).abs() < 0.035, "{x}: {u:.3} for {up}, {l:.3} for {low}");
        }
    }

    /// Every camber line of the 5-digit series does what its digits say: its
    /// largest camber is at the second digit's twentieth of the chord, its
    /// design lift coefficient (thin airfoil theory) 0.15 times the first
    /// digit, and a reflexed one has no moment about the quarter chord. It
    /// starts and ends on the chord, and is smooth where its parts meet.
    #[test]
    fn the_five_digit_camber_lines_do_what_they_are_named_for() {
        for (digits, r, _, ratio) in FIVE_DIGIT_LINES {
            for first in [2, 4] {
                let naca = Naca::new(&format!("{first}{digits}12"), true).unwrap();
                let code = format!("{first}{digits}");
                assert!(naca.camber(0.0).0.abs() < 1e-12 && naca.camber(1.0).0.abs() < 1e-12, "{code}");
                let (before, after) = (naca.camber(r - 1e-9), naca.camber(r));
                assert!((before.0 - after.0).abs() < 1e-8 && (before.1 - after.1).abs() < 1e-7, "{code}");
                let highest = (0..=10_000).map(|i| i as f64 / 10_000.0).max_by(|a, b| naca.camber(*a).0.total_cmp(&naca.camber(*b).0)).unwrap();
                let position = f64::from(digits.as_bytes()[0] - b'0') / 20.0;
                assert!((highest - position).abs() < 2e-3, "{code}: {highest}");
                // Glauert's coefficients: x = (1 - cos θ)/2, by the midpoint rule.
                let n = 20_000;
                let (mut a1, mut a2) = (0.0, 0.0);
                for i in 0..n {
                    let theta = PI * (i as f64 + 0.5) / n as f64;
                    let slope = naca.camber((1.0 - theta.cos()) / 2.0).1;
                    a1 += 2.0 * slope * theta.cos() / n as f64;
                    a2 += 2.0 * slope * (2.0 * theta).cos() / n as f64;
                }
                // At the ideal angle of attack (no load at the nose), of A1 alone.
                let (lift, moment) = (PI * a1, PI / 4.0 * (a2 - a1));
                // Within the 3 % the published `k1` of the line 210 is off.
                assert!((lift / (0.15 * f64::from(first)) - 1.0).abs() < 0.03, "{code}: {lift}");
                if ratio > 0.0 {
                    assert!(moment.abs() < 1e-3 * f64::from(first), "{code}: {moment}");
                }
            }
        }
        for code in ["26012", "20012", "21112", "23212", "123", "230123"] {
            assert!(Naca::new(code, true).is_err(), "{code}");
        }
        assert_eq!(Naca::new("03012", true).unwrap().points(41), Naca::new("0012", true).unwrap().points(41));
    }

    /// The rule that set an automatic tolerance: the last decimal (also
    /// where the size gives as much to three figures), the size of unrounded points, or the
    /// noise of points that scatter more than their rounding explains.
    #[test]
    fn the_tolerance_says_where_it_comes_from() {
        let airfoil = Naca::new("2412", true).unwrap();
        let (naca, rounded, coarse) = (airfoil.points(81), airfoil.rounded(81, 6), airfoil.rounded(81, 4));
        assert_eq!(default_tolerance_and_source(&rounded, Some(6)), (1e-6, ToleranceSource::Decimals));
        assert_eq!(default_tolerance_and_source(&coarse, Some(4)).1, ToleranceSource::Decimals);
        // Thickness lengthens the chord a little, and the size's tolerance;
        // that is no other reason. Two percent are.
        for code in ["4415", "4424"] {
            let points = Naca::new(code, true).unwrap().rounded(81, 6);
            let size = 1e-6 * outline_size(&points);
            assert!(size > 1e-6, "{code}: {size:e}");
            assert_eq!(default_tolerance_and_source(&points, Some(6)), (size, ToleranceSource::Decimals), "{code}");
        }
        let longer: Vec<Vec2> = rounded.iter().map(|p| (p * 1.02).map(|v| (v * 1e6).round() / 1e6)).collect();
        assert_eq!(default_tolerance_and_source(&longer, Some(6)).1, ToleranceSource::Size);
        let scaled: Vec<Vec2> = naca.iter().map(|p| p * 50.0).collect();
        assert_eq!(default_tolerance_and_source(&scaled, None).1, ToleranceSource::Size);
        // Every other point pushed out by 1e-3 of the chord.
        let noisy: Vec<Vec2> = rounded.iter().enumerate().map(|(i, p)| if i % 2 == 1 { p + Vec2::new(0.0, 1e-3) } else { *p }).collect();
        let (tolerance, source) = default_tolerance_and_source(&noisy, Some(6));
        assert_eq!(source, ToleranceSource::Noise);
        for points in [&rounded, &coarse, &scaled, &noisy] {
            assert_eq!(default_tolerance_and_source(points, Some(6)).0, default_tolerance(points, Some(6)));
        }
        assert!(tolerance > 1e-4);
        // The size is the chord, the same however the outline is turned.
        let (sin, cos) = 0.7f64.sin_cos();
        let turned: Vec<Vec2> = scaled.iter().map(|p| Vec2::new(cos * p.x - sin * p.y + 3.0, sin * p.x + cos * p.y - 8.0)).collect();
        for points in [&scaled, &turned] {
            let (tolerance, source) = default_tolerance_and_source(points, None);
            assert_eq!(source, ToleranceSource::Size);
            assert!((tolerance - 5e-5).abs() < 1e-18, "{tolerance}");
        }
        // Points without a chord (an arc of radius 250 over 120 degrees,
        // whose ends are its farthest points from their midpoint) have the
        // size of their largest extent, 250·√3.
        let arc: Vec<Vec2> = linspace(-PI / 3.0, PI / 3.0, 121).iter().map(|t| Vec2::new(250.0 * t.sin(), 250.0 * t.cos())).collect();
        assert_eq!(Chord::of(&arc), None);
        assert_eq!(outline_size(&arc), largest_extent(&arc));
        assert!((outline_size(&arc) - 250.0 * 3f64.sqrt()).abs() < 1e-12);
        assert_eq!(default_tolerance_and_source(&arc, Some(12)), (1e-6 * largest_extent(&arc), ToleranceSource::Size));
        assert_eq!(outline_size(&scaled), Chord::of(&scaled).unwrap().length());
    }

    /// Noise is the share of the noise measure that does not grow with the
    /// spacing of the points; what grows is the remainder of the measure's
    /// polynomial. Exact points, too few for the polynomial to follow their
    /// curve, keep only the remainder: the last decimal (or the size) sets
    /// the tolerance. NACA 4424 with 18 points a side, exact to 6 decimals,
    /// had 4.08e-4 (Noise), with 41 3.6e-6. Normal noise of 3e-6 to 1e-4,
    /// with 41 to 121 points a side, keeps a tolerance of the noise: within
    /// 0.5 to 2.5 times the expected maximum of the noise itself. So does
    /// noise of 3e-4 and 1e-3 on NACA 0012 and 2412 with 16 to 21 points a
    /// side, too few for a window every third point, wherever the measure
    /// every other point grows less than twice (99 of these 240 outlines),
    /// within 0.4 to 4 times: there the growth may be the scatter of a
    /// median of few windows, and it was taken for remainder whatever its
    /// size.
    #[test]
    fn a_remainder_that_grows_with_the_spacing_is_no_noise() {
        let naca = |code: &str, per_side: usize| -> Vec<Vec2> {
            Naca::new(code, true).unwrap().rounded(per_side, 6)
        };
        for per_side in [18, 25, 41, 81, 161] {
            let points = naca("4424", per_side);
            // The last decimal, or the size where the chord is longer than 1.
            let (tolerance, source) = default_tolerance_and_source(&points, Some(6));
            assert!(
                source != ToleranceSource::Noise && tolerance == 1e-6f64.max(1e-6 * outline_size(&points)),
                "{per_side}: {tolerance:e} {source:?}, {:e} of {:e}",
                noise_share(&points),
                noise_level(&points)
            );
        }
        // Normal noise across the outline, as a scan leaves (a fixed
        // sequence of pseudo-random numbers, Box-Muller).
        let mut seed = 11u64;
        let mut uniform = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 11) as f64 + 0.5) / (1u64 << 53) as f64
        };
        let cases = [("4424", 41), ("4424", 61), ("4424", 81), ("2412", 41), ("2412", 81), ("0012", 61), ("0012", 121)];
        for (code, per_side) in cases {
            for noise in [3e-6, 1e-5, 3e-5, 1e-4] {
                let exact = naca(code, per_side);
                let scanned: Vec<Vec2> = exact
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        let normal = (-2.0 * uniform().ln()).sqrt() * (std::f64::consts::TAU * uniform()).cos();
                        // Across the outline: along y, away from the ends.
                        if i == 0 || i + 1 == exact.len() { *p } else { p + Vec2::new(0.0, noise * normal) }
                    })
                    .map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6))
                    .collect();
                let (tolerance, source) = default_tolerance_and_source(&scanned, Some(6));
                let expected = ((2.0 * (scanned.len() as f64).ln()).sqrt() + 0.5) * noise;
                assert!(
                    source == ToleranceSource::Noise && (0.5..2.5).contains(&(tolerance / expected)),
                    "{code} {per_side} {noise:e}: {tolerance:e} {source:?}, {:.2} of the noise's",
                    tolerance / expected
                );
            }
        }
        // Coarse outlines with noise: where the third spacing cannot tell,
        // a measure every other point less than twice the measure is noise.
        let (mut kept, mut outlines) = (0, 0);
        for (code, per_side) in [("0012", 16), ("0012", 18), ("0012", 21), ("2412", 16), ("2412", 18), ("2412", 21)] {
            for noise in [3e-4, 1e-3] {
                for _ in 0..20 {
                    let exact = naca(code, per_side);
                    let scanned: Vec<Vec2> = exact
                        .iter()
                        .enumerate()
                        .map(|(i, p)| {
                            let normal = (-2.0 * uniform().ln()).sqrt() * (std::f64::consts::TAU * uniform()).cos();
                            if i == 0 || i + 1 == exact.len() { *p } else { p + Vec2::new(0.0, noise * normal) }
                        })
                        .map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6))
                        .collect();
                    assert_eq!(noise_level_every(&scanned, 3), None, "{code} {per_side}: no window every third point");
                    let (sigma, spaced) = (noise_level_every(&scanned, 1).unwrap(), noise_level_every(&scanned, 2).unwrap());
                    let (tolerance, source) = default_tolerance_and_source(&scanned, Some(6));
                    let expected = ((2.0 * (scanned.len() as f64).ln()).sqrt() + 0.5) * noise;
                    outlines += 1;
                    if spaced < NOISE_GROWTH * sigma {
                        kept += 1;
                        // Among few windows the measure scatters more: 0.54
                        // to 3.14 times here.
                        assert!(
                            source == ToleranceSource::Noise && (0.4..4.0).contains(&(tolerance / expected)),
                            "{code} {per_side} {noise:e}: {tolerance:e} {source:?}, {:.2} of the noise's, grown {:.2} times",
                            tolerance / expected,
                            spaced / sigma
                        );
                    } else {
                        // The last decimal, or the size where the chord is longer than 1.
                        assert!(source != ToleranceSource::Noise && tolerance == 1e-6f64.max(1e-6 * outline_size(&scanned)), "{code} {per_side} {noise:e}: {tolerance:e} {source:?}");
                    }
                }
            }
        }
        assert!(3 * kept >= outlines, "{kept} of {outlines} kept their noise");
        // Listed from the other end, the same measure, to rounding.
        let points = naca("2412", 41);
        let back: Vec<Vec2> = points.iter().rev().copied().collect();
        for step in [1, 2, 3] {
            let (forward, backward) = (noise_level_every(&points, step).unwrap(), noise_level_every(&back, step).unwrap());
            assert!((forward - backward).abs() <= 1e-9 * forward, "{step}: {forward:e} {backward:e}");
        }
    }

    /// The chord runs from the point farthest from the trailing-edge
    /// midpoint to that midpoint, and places along it are in chords: the
    /// same on an outline moved, scaled and turned.
    #[test]
    fn the_chord_turns_with_the_outline() {
        let naca = Naca::new("2412", false).unwrap().points(41);
        let chord = Chord::of(&naca).unwrap();
        assert_eq!(chord.leading, Vec2::new(0.0, 0.0));
        assert!((chord.trailing - Vec2::new(1.0, 0.0)).norm() < 1e-15 && (chord.length() - 1.0).abs() < 1e-15);
        let (sin, cos) = (-2.3f64).sin_cos();
        let moved: Vec<Vec2> = naca.iter().map(|p| Vec2::new(cos * p.x - sin * p.y + 40.0, sin * p.x + cos * p.y + 7.0) * 120.0).collect();
        let other = Chord::of(&moved).unwrap();
        assert!((other.length() - 120.0).abs() < 1e-11);
        for (p, q) in naca.iter().zip(&moved) {
            assert!((chord.along(*p) - other.along(*q)).abs() < 1e-13 && (chord.across(*p) - other.across(*q)).abs() < 1e-13);
        }
        assert!((other.along(other.trailing) - 1.0).abs() < 1e-15 && other.along(other.leading) == 0.0);
        assert_eq!((Chord::of(&[]), Chord::of(&[Vec2::new(1.0, 2.0)])), (None, None));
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
        let table = ArcTable::of(&polyline);
        let total = table.length();
        assert!((total - exact(1.0)).abs() < 1e-11, "{total} {}", total - exact(1.0));
        for (&u, &s) in table.u.iter().zip(&table.s) {
            assert!((s - exact(u)).abs() < 1e-11, "{u}: {s} {}", exact(u));
            assert!((table.at(u) - s).abs() < 1e-11 && (table.parameter(s) - u).abs() < 1e-11, "{u}: {s}");
        }
        // Evenly along the arc.
        for (i, u) in table.evenly(8).into_iter().enumerate() {
            assert!((exact(u) - total * i as f64 / 7.0).abs() < 1e-11, "{i}: {u}");
        }
    }

    /// A curve that does not move, or has a point that is not a number, has
    /// no arc length to space points by: they are even in the parameter.
    #[test]
    fn points_of_a_curve_without_a_length_are_even_in_the_parameter() {
        let still = BSpline::uniform(3, vec![Vec2::zeros(); 4]).unwrap();
        let mut broken = bezier([(1.0, 0.1), (0.8, 0.11), (0.6, 0.1), (0.4, 0.09)]);
        broken.control_points[1].x = f64::NAN;
        for curve in [still, broken] {
            let table = ArcTable::of(&curve);
            assert_eq!(table.evenly(5), linspace(0.0, 1.0, 5), "{}", table.length());
            assert!((0..5).all(|i| table.at(i as f64 / 4.0).is_nan() || table.at(i as f64 / 4.0) == 0.0));
        }
    }

    /// The resampled points with every junction among them: one on the
    /// leading edge is that point, one elsewhere comes in between at its
    /// place; the other points are those of [`resample`].
    #[test]
    fn junctions_are_among_the_resampled_points() {
        let chain = [
            bezier([(1.0, 0.1), (0.8, 0.11), (0.6, 0.1), (0.4, 0.09)]),
            bezier([(0.4, 0.09), (0.2, 0.08), (0.0, 0.05), (0.0, 0.0)]),
            bezier([(0.0, 0.0), (0.0, -0.03), (0.3, -0.1), (1.0, -0.1)]),
        ];
        let n = 41;
        let plain = resample(&chain, n).unwrap();
        let (points, junctions) = resample_with_junctions(&chain, n).unwrap();
        assert_eq!(leading_edge(&chain).junction, Some(1));
        assert_eq!(points.len(), 2 * n);
        assert_eq!(junctions.len(), 2);
        assert_eq!(junctions[1], n);
        assert!(junctions[0] > 0 && junctions[0] < junctions[1]);
        assert_eq!(points[junctions[0]], Vec2::new(0.4, 0.09));
        assert_eq!(points[junctions[1]], Vec2::zeros());
        let others: Vec<Vec2> = points.iter().enumerate().filter(|&(i, _)| i != junctions[0]).map(|(_, p)| *p).collect();
        assert_eq!(others, plain);
        // In order along the upper side.
        assert!(points[..=junctions[1]].windows(2).all(|w| w[1].x < w[0].x));
        // One curve has no junction.
        assert_eq!(resample_with_junctions(&chain[2..], n).unwrap(), (resample(&chain[2..], n).unwrap(), vec![]));
    }

    /// The chain listed from its other end.
    fn reversed(curves: &[BSpline]) -> Vec<BSpline> {
        curves.iter().rev().map(BSpline::reversed).collect()
    }

    /// A chain listed clockwise is listed counterclockwise, curve `k` the
    /// same part of the outline as in Selig order; one in Selig order, as
    /// it is, wherever it lies and however it is turned.
    #[test]
    fn a_chain_is_listed_counterclockwise() {
        let chain = [
            bezier([(1.0, 0.1), (0.8, 0.11), (0.6, 0.1), (0.4, 0.09)]),
            bezier([(0.4, 0.09), (0.2, 0.08), (0.0, 0.05), (0.0, 0.0)]),
            bezier([(0.0, 0.0), (0.0, -0.03), (0.3, -0.1), (1.0, -0.1)]),
        ];
        for degrees in [0.0, 90.0, 180.0, -135.0] {
            let placed = placed(&chain, degrees, 250.0, Vec2::new(4000.0, -300.0));
            assert_eq!(counterclockwise(&placed), placed, "{degrees}");
            let back = counterclockwise(&reversed(&placed));
            assert_eq!(back.len(), 3);
            for (a, b) in back.iter().zip(&placed) {
                assert_eq!(a.knots, b.knots);
                assert!((0..=100).all(|i| (a.point(i as f64 / 100.0) - b.point(i as f64 / 100.0)).norm() < 1e-9), "{degrees}");
            }
        }
        assert!(counterclockwise(&[]).is_empty());
    }

    /// A chain that encloses no area, as a point-symmetric S, is listed
    /// from left to right whichever end it is given from, so that curve `k`
    /// is the same part of it, and its shape is the same (review finding 149).
    #[test]
    fn a_chain_without_area_is_listed_from_left_to_right() {
        let s = [bezier([(0.0, 0.0), (0.3, 0.04), (0.7, -0.04), (1.0, 0.0)])];
        for degrees in [0.0, 30.0, -60.0] {
            let placed = placed(&s, degrees, 3.0, Vec2::new(20.0, -7.0));
            for listed in [counterclockwise(&placed), counterclockwise(&reversed(&placed))] {
                assert!((listed[0].point(0.0) - placed[0].point(0.0)).norm() < 1e-9, "{degrees}");
            }
        }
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
                let chain = placed(std::slice::from_ref(&curve), degrees, scale, shift);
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
        assert!((leading_edge(std::slice::from_ref(&whole)).point - top).norm() < 1e-12);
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

    /// The chord of curves runs from their farthest point, on the curve, to
    /// the midpoint of their ends; placing their control points on it puts
    /// the curve's nose on (0, 0) and its trailing edge on (1, 0) to the
    /// rounding of f64, wherever the curves lay, and maps every point of
    /// the curve as it maps a point of the plane (the knots stay).
    #[test]
    fn curves_are_placed_on_their_own_chord() {
        for code in ["0012", "4415", "4424"] {
            let unit = Naca::new(code, true).unwrap().points(21);
            let (sin, cos) = 0.3f64.sin_cos();
            for (scale, shift) in [(1.0, Vec2::new(0.0, 0.0)), (250.0, Vec2::new(30.0, -12.0)), (0.01, Vec2::new(-0.5, 0.2))] {
                let moved: Vec<Vec2> = unit.iter().map(|q| shift + scale * Vec2::new(cos * q.x - sin * q.y, sin * q.x + cos * q.y)).collect();
                let half = moved.len() / 2;
                let curves = [BSpline::uniform(5, moved[..=half].to_vec()).unwrap(), BSpline::uniform(5, moved[half..].to_vec()).unwrap()];
                let chord = Chord::of_curves(&curves).unwrap();
                assert_eq!(chord.leading, leading_edge(&curves).point);
                let placed: Vec<BSpline> =
                    curves.iter().map(|c| BSpline { control_points: c.control_points.iter().map(|&p| chord.place(p)).collect(), ..c.clone() }).collect();
                let on = Chord::of_curves(&placed).unwrap();
                assert!(on.leading.norm() < 1e-12 && (on.trailing - Vec2::new(1.0, 0.0)).norm() < 1e-12, "{code} {scale}: {on:?}");
                for (c, p) in curves.iter().zip(&placed) {
                    for k in 0..=50 {
                        let u = f64::from(k) / 50.0;
                        assert!((p.point(u) - chord.place(c.point(u))).norm() < 1e-13, "{code} {scale} {u}");
                    }
                }
            }
        }
        assert_eq!(Chord::of_curves(&[]), None);
    }

    /// Two tops equally far from the trailing edge, as on a symmetric
    /// outline whose nose bulges on both sides of its middle or is flat,
    /// are both the leading edge: it is where the outline crosses the line
    /// through their middle, its axis, so the outline has no camber and the
    /// radius is the smaller of theirs, however it is placed and listed.
    /// The first-listed top was the leading edge, and the chord leaned
    /// toward it: camber -4.97 % one way round and +4.97 % the other on
    /// the flat nose.
    #[test]
    fn tied_tops_are_both_the_leading_edge() {
        let points = |p: &[(f64, f64)]| p.iter().map(|&(x, y)| Vec2::new(x, y)).collect::<Vec<_>>();
        // A G0 nose that bulges out on both sides of the junction.
        let bulging = vec![
            bezier([(1.0, 0.0), (0.5, 0.1), (-0.05, 0.04), (0.0, 0.0)]),
            bezier([(0.0, 0.0), (-0.05, -0.04), (0.5, -0.1), (1.0, 0.0)]),
        ];
        // A flat nose between two corners: three Beziers.
        let third = 1.0 / 3.0;
        let flat = vec![
            bezier([(1.0, 0.0), (0.6, 0.06), (0.2, 0.05), (0.0, 0.05)]),
            bezier([(0.0, 0.05), (0.0, 0.05 * third), (0.0, -0.05 * third), (0.0, -0.05)]),
            bezier([(0.0, -0.05), (0.2, -0.05), (0.6, -0.06), (1.0, 0.0)]),
        ];
        // A polyline whose nose is a flat segment between two vertices.
        let polyline = vec![BSpline::uniform(1, points(&[(1.0, 0.0), (0.3, 0.08), (0.02, 0.04), (0.02, -0.04), (0.3, -0.08), (1.0, 0.0)])).unwrap()];
        let le_point = [Vec2::zeros(), Vec2::zeros(), Vec2::new(0.02, 0.0)];
        for (i, outline) in [bulging, flat, polyline].into_iter().enumerate() {
            let tops = farthest(&outline).tops;
            assert_eq!(tops.len(), 2, "{i}: {tops:?}");
            let radius = radius_at(&outline, &tops[0]).min(radius_at(&outline, &tops[1]));
            let thickness = thickness_and_camber(&outline).unwrap().max_thickness;
            for degrees in [0.0, 1.0, -3.0, 57.5, 200.0] {
                let (scale, shift) = (2.5, Vec2::new(3.0, -1.0));
                let chain = placed(&outline, degrees, scale, shift);
                let on_axis = placed(&[BSpline::uniform(1, vec![le_point[i], le_point[i]]).unwrap()], degrees, scale, shift)[0].start();
                for chain in [chain.clone(), reversed(&chain)] {
                    let le = leading_edge(&chain);
                    assert!((le.point - on_axis).norm() < 1e-14, "{i} {degrees}: {le:?}");
                    assert!((leading_edge_radius(&chain) / scale - radius).abs() < 1e-12, "{i} {degrees}");
                    let shape = thickness_and_camber(&chain).unwrap();
                    assert!(shape.max_camber.abs() < 1e-10, "{i} {degrees}: {shape:?}");
                    assert!((shape.max_thickness - thickness).abs() < 1e-10, "{i} {degrees}: {shape:?}");
                }
            }
        }
    }

    /// A flat nose that rounding has tilted, as a fit of degree 1 leaves it,
    /// is flat all the same: the station at the leading edge reads both of
    /// its corners, so a symmetric outline has no camber there. (Read as
    /// tilted, the corner past the leading edge was missed on its side.)
    #[test]
    fn a_nose_flat_to_within_rounding_is_flat() {
        let corners = [(1.0, 0.0), (0.3, 0.08), (0.02 + 1e-14, 0.04), (0.02 - 1e-14, -0.04), (0.3, -0.08), (1.0, 0.0)];
        let polyline = vec![BSpline::uniform(1, corners.iter().map(|&(x, y)| Vec2::new(x, y)).collect()).unwrap()];
        for chain in [polyline.clone(), reversed(&polyline)] {
            let shape = thickness_and_camber(&chain).unwrap();
            assert!((shape.thickness[0] - 0.08 / 0.98).abs() < 1e-10 && shape.camber[0].abs() < 1e-10, "{shape:?}");
            assert!(shape.max_camber.abs() < 1e-10, "{shape:?}");
        }
    }

    /// Leaving out the stretches that cannot be the nose changes nothing:
    /// the tops are those of every sample, to the last bit, of chains of
    /// one to four sections of any degree, knots and shape, also with
    /// jumps, sections that do not meet and control points in one place, far
    /// from the origin, and of
    /// coordinates that are no numbers. Of an airfoil most is left out.
    #[test]
    fn the_tops_are_those_of_every_sample() {
        let mut state = 7u64;
        let mut random = || {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (state >> 33) as f64 / (1u64 << 31) as f64
        };
        let same = |curves: &[BSpline], what: &str| {
            let (some, all) = (farthest_among(curves, false), farthest_among(curves, true));
            assert_eq!(format!("{:?}", some.tops), format!("{:?}", all.tops), "{what}");
        };
        for case in 0..4000 {
            let mut at = Vec2::new(1.0, 0.0);
            let curves: Vec<BSpline> = (0..1 + case % 4)
                .map(|_| {
                    let degree = 1 + (random() * 6.0) as usize;
                    let n = degree + 1 + (random() * 8.0) as usize;
                    let mut inner: Vec<f64> = (0..n - degree - 1).map(|_| random()).collect();
                    // Knots met several times over, up to a jump.
                    if case % 5 == 0 {
                        inner.iter_mut().for_each(|k| *k = (*k * 2.0).round_ties_even() / 2.0);
                        inner.iter_mut().for_each(|k| *k = k.clamp(0.25, 0.75));
                    }
                    inner.sort_by(f64::total_cmp);
                    let knots = [vec![0.0; degree + 1], inner, vec![1.0; degree + 1]].concat();
                    let mut points: Vec<Vec2> = (0..n).map(|_| Vec2::new(random(), 0.4 * random() - 0.2)).collect();
                    points[0] = at;
                    if case % 7 == 0 {
                        points[1] = points[0];
                    }
                    if case % 13 == 0 {
                        points[0] += Vec2::new(0.1 * random(), 0.1 * random());
                    }
                    if case % 11 == 0 {
                        points.iter_mut().for_each(|q| *q += Vec2::new(1e7, -3e7));
                    }
                    at = points[n - 1];
                    BSpline::new(degree, knots, points).unwrap()
                })
                .collect();
            same(&curves, &format!("case {case}"));
        }
        for bad in [f64::NAN, f64::INFINITY] {
            same(&[BSpline::uniform(2, vec![Vec2::new(1.0, 0.0), Vec2::new(0.0, bad), Vec2::new(0.0, 0.1), Vec2::new(1.0, 0.1)]).unwrap()], "no number");
        }
        let nose = vec![
            bezier([(1.0, 0.0), (0.5, 0.1), (0.0, 0.08), (0.0, 0.0)]),
            bezier([(0.0, 0.0), (0.0, -0.05), (0.5, -0.05), (1.0, 0.0)]),
        ];
        same(&nose, "an airfoil");
        let grids = vec![linspace(0.0, 1.0, SAMPLES); 2];
        let taken = std::cell::Cell::new(0);
        far_samples(&nose, &grids, |s, u| { taken.set(taken.get() + 1); (nose[s].point(u) - nose[0].start()).norm() }, false);
        assert!(taken.get() < SAMPLES, "{} of {}", taken.get(), 2 * SAMPLES);
    }

    /// Two tops as far whose curve gives no place between them, as it
    /// crosses the ray through their middle only behind the trailing edge
    /// or there is no ray: the leading edge is halfway between them along
    /// the chain, as [`farthest_place`] has it for points, and the order the
    /// points are listed in does not decide it.
    #[test]
    fn tied_tops_without_a_crossing_meet_in_the_middle() {
        let polyline = |points: &[(f64, f64)]| BSpline::uniform(1, points.iter().map(|&(x, y)| Vec2::new(x, y)).collect()).unwrap();
        // From (10, 0) the points (4, -8) and (4, 8) are farthest, and the
        // line between them passes to the right of it.
        let behind = polyline(&[(10.0, 1.0), (4.0, -8.0), (12.28, -4.10), (12.35, 3.67), (4.0, 8.0), (10.0, -1.0)]);
        // An arch, whose ends are its farthest points.
        let arch = polyline(&[(0.0, 0.0), (0.2, 0.3), (0.7, 0.3), (1.0, 0.0)]);
        for curve in [behind, arch] {
            let middle = curve.point(0.5);
            for chain in [vec![curve.clone()], reversed(&[curve.clone()])] {
                let le = leading_edge(&chain);
                assert_eq!((le.section, le.parameter), (0, 0.5));
                assert!((le.point - middle).norm() < 1e-14, "{:?} {middle:?}", le.point);
            }
        }
        // Cut in two, the middle of the chain is its junction.
        let halves = [polyline(&[(0.0, 0.0), (0.2, 0.3), (0.5, 0.3)]), polyline(&[(0.5, 0.3), (0.8, 0.3), (1.0, 0.0)])];
        assert_eq!(leading_edge(&halves).junction, Some(0));
        // Such a curve is no airfoil.
        assert_eq!(Chord::of_curves(&halves), None);
        assert_eq!(thickness_and_camber(&halves).unwrap_err().to_string(), "Leading edge found at an end; expected an airfoil (TE -> LE -> TE).");
    }

    /// A level peak is at the middle of the level, and a camber within
    /// rounding of zero is zero, at mid-chord, however a symmetric airfoil
    /// is placed: the largest rounding noise placed it, and gave it a sign,
    /// where it happened to be largest (1.8e-15 at 4.4e-8 of a NACA 0012
    /// fit, -1.8e-15 at 0.0135 when turned by 10°).
    #[test]
    fn a_level_peak_is_at_the_middle_of_the_level() {
        let x: Vec<f64> = (0..9).map(f64::from).collect();
        assert_eq!(peak(&x, &[0.0, 1.0, 2.0, 3.0, 3.0, 3.0, 3.0, 2.0, 1.0]), (4.5, 3.0));
        assert_eq!(peak(&x, &[0.0, -1.0, -2.0, -3.0, -3.0, -3.0, -3.0, -2.0, -1.0]), (4.5, -3.0));
        assert_eq!(peak(&x, &[0.0, 1e-15, -2e-15, 3e-16, 0.0, -1e-15, 2e-15, 0.0, 0.0]), (4.0, 0.0));
        let symmetric = [
            bezier([(1.0, 0.0), (0.6, 0.1), (0.0, 0.08), (0.0, 0.0)]),
            bezier([(0.0, 0.0), (0.0, -0.08), (0.6, -0.1), (1.0, 0.0)]),
        ];
        for degrees in (0..36).map(|k| f64::from(k) * 10.0 + 3.7) {
            let chain = placed(&symmetric, degrees, 2.5, Vec2::new(3.0, -1.0));
            for chain in [chain.clone(), reversed(&chain)] {
                let shape = thickness_and_camber(&chain).unwrap();
                assert_eq!((shape.max_camber, shape.max_camber_x), (0.0, 0.5), "{degrees}");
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

    /// The place of the largest thickness is where the curve has it: of a
    /// symmetric fit, where the tangent of a side is along the chord. (Read
    /// off straight lines between samples it was up to 3e-6 chords off, and
    /// with stations closer than the samples, on a kink between two of
    /// them, up to 2e-4.)
    #[test]
    fn the_largest_thickness_is_at_the_top_of_the_curve() {
        for n in [41, 61, 81] {
            let points: Vec<Vec2> = Naca::new("0012", true).unwrap().rounded(n, 6);
            let sections = [points[..n].to_vec(), points[n - 1..].to_vec()];
            let fit = crate::fit(&sections, &[15, 15], 5, &crate::FitOptions::default(), &mut crate::Silent).unwrap();
            let curves: Vec<BSpline> = fit.knots.iter().zip(&fit.control_points).map(|(k, c)| BSpline::new(5, k.clone(), c.clone()).unwrap()).collect();
            // The upper side runs from the trailing edge up to its top.
            let (mut rising, mut falling) = (0.0, 0.9);
            for _ in 0..60 {
                let u = 0.5 * (rising + falling);
                if curves[0].derivative(u, 1).y > 0.0 { rising = u } else { falling = u }
            }
            let top = Chord::of_curves(&curves).unwrap().place(curves[0].point(rising));
            let shape = thickness_and_camber(&curves).unwrap();
            assert!((shape.max_thickness_x - top.x).abs() < 1e-7, "{n}: {} for {}", shape.max_thickness_x, top.x);
            assert!((shape.max_thickness - 2.0 * top.y).abs() < 1e-12, "{n}: {} for {}", shape.max_thickness, 2.0 * top.y);
        }
    }

    /// A curve whose ends are its farthest points (a mean line, one
    /// surface) has no leading edge: its points are spaced over its whole
    /// length, all apart, the first and last on its ends, and it has no
    /// leading-edge radius and no thickness. (Its last end was taken for
    /// the leading edge, and half of the points fell on it.)
    #[test]
    fn a_curve_without_a_leading_edge_is_sampled_over_its_length() {
        let mean = bezier([(1.0, 0.0), (0.6, 0.05), (0.3, 0.06), (0.0, 0.0)]);
        let halves = [bezier([(1.0, 0.0), (0.8, 0.1), (0.7, 0.1), (0.5, 0.1)]), bezier([(0.5, 0.1), (0.3, 0.1), (0.2, 0.1), (0.0, 0.0)])];
        for chain in [vec![mean.clone()], vec![mean.reversed()], halves.to_vec(), placed(&halves, 40.0, 250.0, Vec2::new(3.0, -1.0))] {
            assert_eq!(Chord::of_curves(&chain), None);
            let n = 100;
            let points = resample(&chain, n).unwrap();
            assert_eq!(points.len(), 2 * n - 1);
            assert_eq!((points[0], points[2 * n - 2]), (chain_start(&chain), chain_end(&chain)));
            // Cosine spacing: the steps grow to the middle and fall from it.
            let steps: Vec<f64> = points.windows(2).map(|w| (w[1] - w[0]).norm()).collect();
            assert!(steps[..n - 1].windows(2).all(|w| w[1] > w[0]) && steps[n - 1..].windows(2).all(|w| w[1] < w[0]), "{steps:?}");
            assert!(leading_edge_radius(&chain).is_nan());
            assert_eq!(thickness_and_camber(&chain).unwrap_err().to_string(), "Leading edge found at an end; expected an airfoil (TE -> LE -> TE).");
        }
        // With the junction among them, each point still once.
        let (points, junctions) = resample_with_junctions(&halves, 100).unwrap();
        assert_eq!(points[junctions[0]], halves[0].end());
        assert!(points.windows(2).all(|w| w[0] != w[1]));
    }

    /// A leading edge where the curve stands still in no direction that can
    /// be told, its curvature no number, has a radius that is none either.
    #[test]
    fn a_radius_without_a_curvature_is_no_number() {
        let line = BSpline::uniform(2, vec![Vec2::zeros(), Vec2::zeros(), Vec2::zeros()]).unwrap();
        let top = LeadingEdge { section: 0, parameter: 0.5, point: Vec2::zeros(), junction: None };
        assert!(radius_at(&[line], &top).is_nan());
        let straight = BSpline::uniform(2, vec![Vec2::zeros(), Vec2::new(1.0, 0.0), Vec2::new(2.0, 0.0)]).unwrap();
        assert_eq!(radius_at(&[straight], &top), f64::INFINITY);
    }

    /// A blunt trailing edge is closed by a straight curve of the sections'
    /// degree from the last section's end to the first one's start; a sharp
    /// one by none.
    #[test]
    fn a_blunt_trailing_edge_is_closed_with_a_line() {
        let chain = |gap: f64| {
            [
                bezier([(1.0, gap), (0.6, 0.1), (0.0, 0.1), (0.0, 0.0)]),
                bezier([(0.0, 0.0), (0.0, -0.1), (0.6, -0.1), (1.0, -gap)]),
            ]
        };
        let curves = chain(0.01);
        let segment = trailing_edge_segment(&curves).unwrap();
        assert_eq!((segment.degree, segment.knots.len()), (3, 8));
        assert_eq!((segment.start(), segment.end()), (curves[1].end(), curves[0].start()));
        for u in [0.25, 0.5, 0.75] {
            assert!((segment.point(u) - Vec2::new(1.0, 0.01 * (2.0 * u - 1.0))).norm() < 1e-14);
        }
        assert!(trailing_edge_segment(&chain(0.0)).is_none());
    }
}
