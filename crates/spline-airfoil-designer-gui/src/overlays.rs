//! Geometry of the plot overlays: curvature comb, deviation whiskers and
//! the tolerance band.

use spline_airfoil_designer::analysis::{keeps_within, FootPoints};
use spline_airfoil_designer::geometry::ChordFrame;
use spline_airfoil_designer::bspline_varpro::airfoil::{cumulative, interp, ArcTable};
use spline_airfoil_designer::bspline_varpro::basis::linspace;
use spline_airfoil_designer::bspline_varpro::curve::{cross, curvature, curvature_and_derivatives, right_normal};
use spline_airfoil_designer::{BSpline, Vec2};

/// Samples of the grid a section's teeth are spaced on, at least.
const COMB_FINE_SAMPLES: usize = 4000;
/// Share of the turning angle in the tooth spacing.
const COMB_TURNING_SHARE: f64 = 0.5;

/// The whiskers and envelopes of the points on one side of the curve,
/// inside or outside.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Strokes {
    /// The whiskers, foot to tip.
    pub teeth: Vec<[Vec2; 2]>,
    /// Envelopes through the tips, one polyline per run of points.
    pub envelopes: Vec<Vec<Vec2>>,
}

/// What the comb and the trace's curvature channel show: κ or a derivative
/// of it along the arc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Quantity {
    #[default]
    Curvature,
    Gradient,
    Acceleration,
    Jerk,
}

impl Quantity {
    pub const ALL: [Self; 4] = [Self::Curvature, Self::Gradient, Self::Acceleration, Self::Jerk];

    /// How many times κ is derived, which is its place in [`Self::ALL`] and
    /// what the settings store.
    pub fn order(self) -> usize {
        self as usize
    }

    /// The quantity stored as `order`, the nearest there is.
    pub fn of_order(order: i64) -> Self {
        Self::ALL[order.clamp(0, Self::ALL.len() as i64 - 1) as usize]
    }

    /// The name in the active language, as the window shows it.
    pub fn name(self) -> &'static str {
        crate::i18n::s(match self {
            Self::Curvature => "plots-quantity-curvature",
            Self::Gradient => "plots-quantity-gradient",
            Self::Acceleration => "plots-quantity-acceleration",
            Self::Jerk => "plots-quantity-jerk",
        })
    }

    /// The symbol in the trace's readout.
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Curvature => "κ",
            Self::Gradient => "dκ/ds",
            Self::Acceleration => "d²κ/ds²",
            Self::Jerk => "d³κ/ds³",
        }
    }
}

/// Parameters of `n` teeth, evenly spaced in a blend of arc length and
/// turning angle, so a leading edge that turns through most of the angle in
/// a short distance gets a matching share of the teeth.
pub fn comb_parameters(curve: &BSpline, n: usize) -> Vec<f64> {
    let stations = Stations::on_grid(std::slice::from_ref(curve), COMB_FINE_SAMPLES.max(20 * n));
    linspace(0.0, 1.0, n).into_iter().map(|v| stations.parameter_in(0, v)).collect()
}

/// The comb's `quantity` at each of `t`, exact from the curve's derivatives
/// up to the fifth (`curvature_and_derivatives` of the fitting library),
/// each where it is asked for, so it is the same whatever else is asked
/// with it. At a knot where it jumps it is the value of the span after the
/// knot; 0 where the curve does not move.
pub fn comb_values(curve: &BSpline, t: &[f64], quantity: Quantity) -> Vec<f64> {
    t.iter()
        .map(|&u| {
            let d = curve.derivatives(u, 5);
            if d[1].norm_squared() <= 0.0 {
                0.0
            } else {
                curvature_and_derivatives(&d)[quantity.order()]
            }
        })
        .collect()
}

/// Points of the curves at 200 parameters each, in chain order.
fn chain_samples(curves: &[BSpline]) -> Vec<Vec2> {
    curves.iter().flat_map(|c| linspace(0.0, 1.0, 200).into_iter().map(move |u| c.point(u))).collect()
}

/// How the comb's teeth grow with the quantity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombLaw {
    /// As the trace draws it: `r asinh(v / r)` of the reference `r`, true
    /// to the quantity where it is small and growing as its logarithm where
    /// it is large, so the nose stays in view.
    Compressed,
    /// In proportion to the quantity.
    Linear,
}

impl CombLaw {
    /// A tooth's length for `value` of a comb whose reference is
    /// `reference`, in the units of the value; it keeps the value's sign.
    pub fn length(self, value: f64, reference: f64) -> f64 {
        match self {
            CombLaw::Compressed if reference > 0.0 => reference * (value / reference).asinh(),
            _ => value,
        }
    }
}

/// One tooth of the comb: where it stands on the curve, the outline's
/// outward normal there (the curve's right normal times the chain's
/// [`orientation`]), and the quantity there on the airfoil scaled to a
/// unit chord, signed as it is shown ([`shown_sign`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tooth {
    pub base: Vec2,
    pub normal: Vec2,
    pub value: f64,
}

impl Tooth {
    /// The tooth `t` of the way from this one to `to`.
    fn towards(&self, to: &Tooth, t: f64) -> Tooth {
        Tooth { base: towards(&self.base, &to.base, t), normal: towards(&self.normal, &to.normal, t), value: self.value + (to.value - self.value) * t }
    }
}

fn towards(a: &Vec2, b: &Vec2, t: f64) -> Vec2 {
    *a + (*b - *a) * t
}

/// The comb of a chain of curves before it is scaled: the teeth of each
/// section, the chord, and the reference: the median size of the quantity
/// over points spread evenly along the whole outline.
#[derive(Debug, Clone, PartialEq)]
pub struct CombTeeth {
    pub sections: Vec<Vec<Tooth>>,
    pub chord: ChordFrame,
    pub reference: f64,
}

/// Points along the outline the comb's reference is measured at.
const REFERENCE_SAMPLES: usize = 800;

/// The chord of a chain of curves ([`ChordFrame::of_curves`]) and the reference
/// of the comb's `quantity` along it: the median size of the quantity, on the
/// airfoil scaled to a unit chord, over points spread evenly along the
/// whole outline, so a short section counts for as little as it is long.
/// The comb's compressed law and the trace's curvature channel share it.
pub fn comb_reference(curves: &[BSpline], quantity: Quantity) -> (ChordFrame, f64) {
    let chord = ChordFrame::of_curves(curves);
    let unit = chord.curvature_factor(quantity.order());
    let tables: Vec<ArcTable> = curves.iter().map(ArcTable::of).collect();
    let total: f64 = tables.iter().map(ArcTable::length).sum();
    let mut sizes: Vec<f64> = Vec::new();
    for (curve, table) in curves.iter().zip(&tables) {
        let n = if total > 0.0 { ((REFERENCE_SAMPLES as f64 * table.length() / total).round() as usize).max(5) } else { 5 };
        sizes.extend(comb_values(curve, &table.evenly(n), quantity).into_iter().map(|v| (v * unit).abs()).filter(|v| v.is_finite()));
    }
    sizes.sort_by(f64::total_cmp);
    (chord, sizes.get(sizes.len() / 2).copied().unwrap_or(0.0))
}

/// The orientation of a chain of curves: [`orientation`] of its points
/// at 200 parameters each, in chain order.
pub fn chain_orientation(curves: &[BSpline]) -> f64 {
    orientation(&chain_samples(curves))
}

/// The sign a value of the comb's `quantity` (κ, or its `quantity`-th
/// derivative along the arc) on an outline of `orientation` (+1
/// counterclockwise, -1 clockwise: [`orientation`], [`chain_orientation`])
/// is shown with, wherever the app shows one: the comb, the trace's
/// curvature channel and its readout, the curvature points' values and
/// the data's own curvature ([`data_curvature`]).
///
/// The one rule: κ is positive where the outline is convex (bends toward
/// its inside), and its derivatives are taken along the arc running
/// counterclockwise round it. κ as computed is positive where the curve
/// turns counterclockwise as it runs, so convex is positive for points
/// listed counterclockwise (Selig order) and negative for points listed
/// clockwise; times the orientation it is convex-positive either way. The
/// arc run counterclockwise is the arc as listed times the orientation, so
/// the `n`-th derivative takes the orientation `n` times more: the sign is
/// the orientation to the power `n + 1`, the orientation for κ and
/// d²κ/ds², +1 for dκ/ds and d³κ/ds³ (which a reversal leaves as they are:
/// κ and the direction of the arc turn round together). Every value is the
/// same at the same place of the outline whichever end its points are
/// listed from (at a knot where it jumps, each listing has the value after
/// the knot as its points run: [`comb_values`]), and as before for points
/// listed counterclockwise.
pub fn shown_sign(orientation: f64, quantity: Quantity) -> f64 {
    if quantity.order() % 2 == 0 {
        orientation
    } else {
        1.0
    }
}

/// The curvature comb's teeth: per section, `density` teeth along the
/// outward normal, spaced as [`comb_parameters`] spaces them, with the
/// quantity of the airfoil scaled to a unit chord (the comb looks the same
/// at any size of the data), signed as shown ([`shown_sign`]): a convex
/// outline has its κ comb outside, whichever end its points are listed
/// from, as does every other quantity where it is positive.
///
/// A chain that encloses no area (a straight line, or an S whose two lobes
/// cancel, where dκ/ds is not 0) takes its orientation from the direction
/// it runs ([`orientation`]). The trace shows the same values.
pub fn comb_teeth(curves: &[BSpline], quantity: Quantity, density: usize) -> CombTeeth {
    let density = density.max(5);
    let (chord, reference) = comb_reference(curves, quantity);
    let turning = chain_orientation(curves);
    let unit = shown_sign(turning, quantity) * chord.curvature_factor(quantity.order());
    let sections = curves
        .iter()
        .map(|curve| {
            let t = comb_parameters(curve, density);
            let values = comb_values(curve, &t, quantity);
            t.iter()
                .zip(&values)
                .map(|(&u, &v)| {
                    let d = curve.derivatives(u, 1);
                    Tooth { base: d[0], normal: right_normal(d[1]) * turning, value: if v.is_finite() { v * unit } else { 0.0 } }
                })
                .collect()
        })
        .collect();
    CombTeeth { sections, chord, reference }
}

/// A curve as it is drawn: its points and the comb's teeth, by section.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Outline {
    pub points: Vec<Vec<Vec2>>,
    pub teeth: Vec<Vec<Tooth>>,
}

impl Outline {
    /// This curve drawn as `to` is: as many points and teeth, each at the
    /// same share of the way round, whatever sections either has. Without
    /// teeth, `to`'s of no length.
    pub fn drawn_as(&self, to: &Outline) -> Outline {
        let teeth = if self.teeth.is_empty() {
            to.teeth.iter().map(|s| s.iter().map(|t| Tooth { value: 0.0, ..*t }).collect()).collect()
        } else {
            along(&self.teeth, &to.teeth, |t| t.base, Tooth::towards)
        };
        Outline { points: along(&self.points, &to.points, |q| *q, towards), teeth }
    }

    /// The outline `t` of the way from this one to `to`, which it is drawn
    /// as.
    pub fn towards(&self, to: &Outline, t: f64) -> Outline {
        fn between<T: Copy>(a: &[Vec<T>], b: &[Vec<T>], each: impl Fn(&T, &T) -> T) -> Vec<Vec<T>> {
            a.iter().zip(b).map(|(a, b)| a.iter().zip(b).map(|(a, b)| each(a, b)).collect()).collect()
        }
        Outline { points: between(&self.points, &to.points, |a, b| towards(a, b, t)), teeth: between(&self.teeth, &to.teeth, |a, b| a.towards(b, t)) }
    }
}

/// The items of the chain `from`, each `at` a place, where those of `to`
/// are: at the same share of the chain's length, the other way round where
/// the two are listed so.
fn along<T: Copy>(from: &[Vec<T>], to: &[Vec<T>], at: impl Fn(&T) -> Vec2, between: impl Fn(&T, &T, f64) -> T) -> Vec<Vec<T>> {
    let places = |chain: &[Vec<T>]| -> Vec<Vec2> { chain.iter().flatten().map(&at).collect() };
    let shares = |places: &[Vec2]| -> Vec<f64> {
        let mut length = 0.0;
        let so_far: Vec<f64> = (0..places.len()).map(|i| {
            length += if i > 0 { (places[i] - places[i - 1]).norm() } else { 0.0 };
            length
        }).collect();
        so_far.into_iter().map(|l| if length > 0.0 { l / length } else { 0.0 }).collect()
    };
    let (old, new) = (places(from), places(to));
    if old.len() < 2 {
        return to.to_vec();
    }
    let back = orientation(&old) * orientation(&new) < 0.0;
    let items: Vec<T> = from.iter().flatten().copied().collect();
    let (old, mut new) = (shares(&old), shares(&new).into_iter());
    let item = |share: f64| {
        let k = old.partition_point(|s| *s < share).clamp(1, old.len() - 1);
        let span = old[k] - old[k - 1];
        between(&items[k - 1], &items[k], if span > 0.0 { ((share - old[k - 1]) / span).clamp(0.0, 1.0) } else { 1.0 })
    };
    to.iter().map(|section| section.iter().zip(&mut new).map(|(_, share)| item(if back { 1.0 - share } else { share })).collect()).collect()
}

/// Samples of a section's grid of the trace's stations.
const STATION_SAMPLES: usize = 2000;

/// The trace's station axis along a chain of curves: the comb's own
/// blended measure, half arc length and half turning angle
/// (`COMB_TURNING_SHARE`), over the whole outline, 0 where the first
/// section starts and 1 where the last ends. The nose, which turns through
/// nearly 180° in a few per cent of the arc, gets about a third of it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stations {
    /// Per section, its grid of parameters and the station at each
    /// (nondecreasing along the chain).
    pub sections: Vec<(Vec<f64>, Vec<f64>)>,
}

/// The blend of arc length and turning, each cumulative and as a share of
/// its whole.
fn blend(arc: f64, arc_total: f64, turn: f64, turn_total: f64) -> f64 {
    let arc = if arc_total > 0.0 { arc / arc_total } else { 0.0 };
    if turn_total > 0.0 {
        (1.0 - COMB_TURNING_SHARE) * arc + COMB_TURNING_SHARE * turn / turn_total
    } else {
        arc
    }
}

impl Stations {
    /// The stations of a chain of curves.
    pub fn of_curves(curves: &[BSpline]) -> Self {
        Self::on_grid(curves, STATION_SAMPLES)
    }

    /// The stations at `samples` evenly spaced parameters of each section
    /// and its knots. What has no finite speed or curvature adds nothing.
    fn on_grid(curves: &[BSpline], samples: usize) -> Self {
        let grids: Vec<_> = curves
            .iter()
            .map(|curve| {
                cumulative(curve, samples, 2, |d| {
                    let v = d[1].norm();
                    [v, curvature(d[1], d[2]).abs() * v].map(|rate| if rate.is_finite() { rate } else { 0.0 })
                })
            })
            .collect();
        let [arc_total, turn_total] = [0, 1].map(|i| grids.iter().map(|(t, sums)| sums[i][t.len() - 1]).sum::<f64>());
        let (mut arc_before, mut turn_before) = (0.0, 0.0);
        let mut sections = Vec::with_capacity(curves.len());
        for (k, (t, [arc, turn])) in grids.into_iter().enumerate() {
            let last = t.len() - 1;
            let stations = if arc_total > 0.0 {
                arc.iter().zip(&turn).map(|(a, b)| blend(arc_before + a, arc_total, turn_before + b, turn_total)).collect()
            } else {
                // A chain that does not move: its sections side by side.
                t.iter().map(|u| (k as f64 + (u - t[0]) / (t[last] - t[0])) / curves.len() as f64).collect()
            };
            arc_before += arc[last];
            turn_before += turn[last];
            sections.push((t, stations));
        }
        Stations { sections }
    }

    /// The station of parameter `u` of section `section`.
    pub fn station(&self, section: usize, u: f64) -> f64 {
        let Some((t, s)) = self.sections.get(section) else { return 0.0 };
        interp(u, t, s)
    }

    /// The section and parameter at `station`: the first section whose
    /// stretch holds it.
    pub fn parameter(&self, station: f64) -> Option<(usize, f64)> {
        let last = self.sections.len().checked_sub(1)?;
        let k = self.sections.iter().position(|(_, s)| station <= s[s.len() - 1]).unwrap_or(last);
        Some((k, self.parameter_in(k, station)))
    }

    /// The parameter of section `section` at `station` (its end's beyond
    /// its stretch).
    pub fn parameter_in(&self, section: usize, station: f64) -> f64 {
        let Some((t, s)) = self.sections.get(section) else { return 0.0 };
        interp(station, s, t)
    }

    /// Where each junction is: the station where a section ends and the
    /// next begins.
    pub fn junctions(&self) -> Vec<f64> {
        let n = self.sections.len().saturating_sub(1);
        self.sections[..n].iter().map(|(_, s)| s[s.len() - 1]).collect()
    }
}

/// The stations of the points of a polyline (the data before there is a
/// curve) by the same blend: the arc along it, and the turning at each
/// point, half of it on the way there and half on the way on, so that the
/// polyline listed from its other end has the same places.
pub fn polyline_stations(points: &[Vec2]) -> Vec<f64> {
    let n = points.len();
    if n < 2 {
        return vec![0.0; n];
    }
    let mut arc = vec![0.0; n];
    let mut turn = vec![0.0; n];
    let mut before = 0.0;
    for i in 1..n {
        arc[i] = arc[i - 1] + (points[i] - points[i - 1]).norm();
        let mut half = 0.0;
        if i + 1 < n {
            let (a, b) = (points[i] - points[i - 1], points[i + 1] - points[i]);
            let angle = cross(a, b).atan2(a.dot(&b)).abs();
            if angle.is_finite() {
                half = angle / 2.0;
            }
        }
        turn[i] = turn[i - 1] + before + half;
        before = half;
    }
    let (arc_total, turn_total) = (arc[n - 1], turn[n - 1]);
    if arc_total <= 0.0 {
        return linspace(0.0, 1.0, n);
    }
    arc.iter().zip(&turn).map(|(a, t)| blend(*a, arc_total, *t, turn_total)).collect()
}

/// The data's own curvature: for each point with a neighbour on either
/// side, the Menger curvature of the three (the circle through them),
/// scaled from `chord` to a unit chord and signed as the curve's κ
/// is shown on an outline of `orientation` ([`shown_sign`]: positive where
/// it is convex). The first and last point have none.
pub fn data_curvature(points: &[Vec2], orientation: f64, chord: &ChordFrame) -> Vec<(usize, f64)> {
    let unit = shown_sign(orientation, Quantity::Curvature) * chord.curvature_factor(0);
    (1..points.len().saturating_sub(1))
        .filter_map(|i| {
            let (a, b, c) = (points[i - 1], points[i], points[i + 1]);
            let lengths = (b - a).norm() * (c - b).norm() * (c - a).norm();
            let k = unit * 2.0 * cross(b - a, c - b) / lengths;
            (lengths > 0.0 && k.is_finite()).then_some((i, k))
        })
        .collect()
}

/// Index of the points inside the curve in [`Deviation`]'s strokes and dots.
pub const INSIDE: usize = 0;
/// Index of the points outside the curve.
pub const OUTSIDE: usize = 1;

/// The deviation overlay and the tolerance line.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Deviation {
    /// Whiskers and envelopes of the points inside and outside the curve.
    pub strokes: [Strokes; 2],
    /// Tips of the whiskers, one dot per data point, by side.
    pub dots: [Vec<Vec2>; 2],
    /// The whiskers of the points beyond the tolerance (among the strokes
    /// too), by side: misses, drawn in alert.
    pub beyond: [Vec<[Vec2; 2]>; 2],
}

/// +1 when the points run counterclockwise, else -1: the rule the sides
/// are named by too ([`spline_airfoil_designer::geometry::side_of`]).
pub use spline_airfoil_designer::geometry::orientation;

/// Every data point's distance from the curve, drawn outward whatever its
/// sign: a whisker of length `scale · |distance|` along the outward normal,
/// by its side (inside or outside the curve); at scale 1 every length is
/// the real distance. With a `limit` (the tolerance, a real distance) the
/// points farther from the curve are also listed as beyond it. The limit
/// affects their styling only: every whisker uses the same scale.
pub fn deviation(coords: &[Vec2], feet: &FootPoints, scale: f64, limit: Option<f64>) -> Option<Deviation> {
    let positive = |v: f64| v.is_finite() && v > 0.0;
    if coords.len() < 2 || !positive(scale) {
        return None;
    }
    let out_sign = orientation(coords);
    // Signed toward the outside, so the side is the sign.
    let outward: Vec<f64> = feet.distance.iter().map(|d| d * out_sign).collect();
    let side = |v: f64| if v > 0.0 { OUTSIDE } else { INSIDE };
    let normal = |i: usize| feet.normal[i] * out_sign;
    let beyond = |i: usize| limit.is_some_and(|l| !keeps_within(outward[i].abs(), l));
    let reach = |i: usize| scale * outward[i].abs();
    let tips: Vec<Vec2> = (0..coords.len()).map(|i| feet.foot[i] + normal(i) * reach(i)).collect();
    let mut out = Deviation::default();
    let mut run = vec![tips[0]];
    for i in 0..coords.len() {
        let s = side(outward[i]);
        out.strokes[s].teeth.push([feet.foot[i], tips[i]]);
        out.dots[s].push(tips[i]);
        if beyond(i) {
            out.beyond[s].push([feet.foot[i], tips[i]]);
        }
        let next = i + 1;
        if next == coords.len() {
            out.strokes[s].envelopes.push(std::mem::take(&mut run));
        } else if side(outward[next]) != s {
            // The envelope meets the curve where the deviation changes sign.
            let t = outward[i].abs() / (outward[i].abs() + outward[next].abs()).max(1e-300);
            let zero = feet.foot[i] + (feet.foot[next] - feet.foot[i]) * t;
            run.push(zero);
            out.strokes[s].envelopes.push(std::mem::replace(&mut run, vec![zero, tips[next]]));
        } else {
            run.push(tips[next]);
        }
    }
    Some(out)
}

/// The tolerance line of the data alone (no fit needed): every data point
/// moved `reach` out along the outward normal of the data polygon there
/// (the direction from its neighbour before to the one after, turned).
pub fn tolerance_line(coords: &[Vec2], reach: f64) -> Vec<Vec2> {
    let n = coords.len();
    if n < 2 || !(reach.is_finite() && reach > 0.0) {
        return vec![];
    }
    let out_sign = orientation(coords);
    (0..n)
        .map(|i| {
            let (a, b) = (coords[i.saturating_sub(1)], coords[(i + 1).min(n - 1)]);
            // Repeated neighbours: the direction of the whole polygon.
            let t = if (b - a).norm() > 0.0 { b - a } else { coords[n - 1] - coords[0] };
            coords[i] + right_normal(t) * out_sign * reach
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arc() -> BSpline {
        BSpline::uniform(3, vec![Vec2::new(1.0, 0.0), Vec2::new(1.0, 0.55), Vec2::new(0.55, 1.0), Vec2::new(0.0, 1.0)]).unwrap()
    }

    #[test]
    fn comb_teeth_point_outward_on_a_counterclockwise_arc() {
        let c = arc();
        let comb = comb_teeth(&[c], Quantity::Curvature, 20);
        assert_eq!((comb.sections.len(), comb.sections[0].len()), (1, 20));
        let tooth = comb.sections[0][10];
        let tip = tooth.base + tooth.normal * (0.05 * tooth.value);
        // Positive curvature (counterclockwise) along the right normal: outward.
        assert!(tip.norm() > tooth.base.norm());
        // The arc is near a unit circle: its curvature, and the reference, near 1.
        assert!((comb.reference - 1.0).abs() < 0.1, "{}", comb.reference);
    }

    /// The compressed law keeps a small value and its sign, and grows as
    /// the logarithm of a large one.
    #[test]
    fn the_compressed_law_keeps_small_values() {
        let law = CombLaw::Compressed;
        assert!((law.length(0.01, 1.0) - 0.01).abs() < 1e-6);
        assert!((law.length(-0.01, 1.0) + 0.01).abs() < 1e-6);
        assert!(law.length(100.0, 1.0) < 6.0);
        assert_eq!(CombLaw::Linear.length(100.0, 1.0), 100.0);
    }

    /// A missed tolerance changes only the styling, never a whisker's
    /// length or the envelope and tips beside it.
    #[test]
    fn misses_use_the_same_geometry_as_other_deviations() {
        let c = arc();
        let (coords, mut feet) = off_arc(&c, 1e-3);
        feet.distance[0] = 1e-2;
        for scale in [1.0, 10.0, 1e6] {
            let missed = deviation(&coords, &feet, scale, Some(5e-3)).unwrap();
            let within = deviation(&coords, &feet, scale, Some(5e-2)).unwrap();
            assert!(missed.beyond.iter().any(|side| !side.is_empty()));
            assert!(within.beyond.iter().all(Vec::is_empty));
            assert_eq!(missed.strokes, within.strokes);
            assert_eq!(missed.dots, within.dots);
            assert!((longest_whisker(&missed) - scale * 1e-2).abs() < 1e-10);
        }
    }

    /// The teeth of a comb as lines from the curve, each `0.05` long where
    /// its value is 1 (the linear law).
    fn teeth_drawn(comb: &CombTeeth) -> Vec<Vec<[Vec2; 2]>> {
        comb.sections.iter().map(|teeth| teeth.iter().map(|t| [t.base, t.base + t.normal * (0.05 * t.value)]).collect()).collect()
    }

    /// A cambered airfoil of two sections, its curvature and every
    /// derivative of it varying along it, listed counterclockwise.
    fn cambered() -> Vec<BSpline> {
        let curve = |points: &[(f64, f64)]| BSpline::uniform(5, points.iter().map(|&(x, y)| Vec2::new(x, y)).collect()).unwrap();
        vec![
            curve(&[(1.0, 0.0), (0.7, 0.08), (0.4, 0.14), (0.1, 0.12), (0.0, 0.05), (0.0, 0.0)]),
            curve(&[(0.0, 0.0), (0.0, -0.03), (0.15, -0.05), (0.45, -0.02), (0.75, 0.0), (1.0, 0.0)]),
        ]
    }

    /// The same chain listed from the other end.
    fn reversed(chain: &[BSpline]) -> Vec<BSpline> {
        chain.iter().rev().map(BSpline::reversed).collect()
    }

    /// Every comb, κ to d³κ/ds³, is the same when the points are listed
    /// the other way: each tooth on the same side, of the same length, its
    /// value the same, sign included.
    #[test]
    fn combs_stay_on_their_side_when_the_curve_is_reversed() {
        let chain = cambered();
        let back = reversed(&chain);
        for quantity in Quantity::ALL {
            let (forward_comb, reversed_comb) = (comb_teeth(&chain, quantity, 40), comb_teeth(&back, quantity, 40));
            let (forward, reversed) = (teeth_drawn(&forward_comb), teeth_drawn(&reversed_comb));
            let longest = forward.iter().flatten().map(|[a, b]| (b - a).norm()).fold(0.0, f64::max);
            assert!(longest > 1e-3, "{quantity:?}: {longest}");
            // Section 0 forward is section 1 reversed, its teeth in reverse.
            for (side, other) in [(0, 1), (1, 0)] {
                let (f, r) = (&forward[side], &reversed[other]);
                assert_eq!(f.len(), r.len());
                for ([fb, ft], [rb, rt]) in f.iter().zip(r.iter().rev()) {
                    assert!((fb - rb).norm() < 1e-9 && (ft - rt).norm() < 1e-6 * longest, "{quantity:?}: {fb} {ft} against {rb} {rt}");
                }
                let largest = forward_comb.sections.iter().flatten().map(|t| t.value.abs()).fold(0.0, f64::max);
                for (f, r) in forward_comb.sections[side].iter().zip(reversed_comb.sections[other].iter().rev()) {
                    assert!((f.value - r.value).abs() <= 1e-6 * largest, "{quantity:?}: {} against {}", f.value, r.value);
                    assert!((f.normal - r.normal).norm() < 1e-9, "{quantity:?}: the outward normal");
                }
            }
        }
    }

    /// The teeth stand at the same places in any units: a curve drawn 1e-5
    /// times as large has its share of them at the nose too.
    #[test]
    fn the_teeth_stand_alike_at_any_scale() {
        for curve in cambered() {
            let small = BSpline { control_points: curve.control_points.iter().map(|p| p * 1e-5).collect(), ..curve.clone() };
            let (large, small) = (comb_parameters(&curve, 40), comb_parameters(&small, 40));
            assert!(large.iter().zip(&small).all(|(a, b)| (a - b).abs() < 1e-9), "{large:?} {small:?}");
        }
    }

    /// κ is positive where the outline is convex, whichever way its points
    /// run: at the nose of the cambered airfoil, and all round a circle
    /// listed either way; its comb stands outside.
    #[test]
    fn convex_is_positive_either_way_round() {
        let chain = cambered();
        for curves in [chain.clone(), reversed(&chain)] {
            let comb = comb_teeth(&curves, Quantity::Curvature, 40);
            // The tooth nearest the nose, (0, 0).
            let nose = comb.sections.iter().flatten().min_by(|a, b| a.base.norm().total_cmp(&b.base.norm())).unwrap();
            assert!(nose.value > 0.0 && nose.normal.x < -0.9, "{nose:?}");
        }
        let circle: Vec<Vec2> = (0..36)
            .map(|i| {
                let a = i as f64 * std::f64::consts::TAU / 36.0;
                Vec2::new(a.cos(), a.sin())
            })
            .collect();
        for points in [circle.clone(), circle.iter().rev().copied().collect()] {
            let kappa = data_curvature(&points, orientation(&points), &ChordFrame::UNIT);
            assert_eq!(kappa.len(), 34);
            assert!(kappa.iter().all(|(_, k)| (k - 1.0).abs() < 1e-2), "{kappa:?}");
        }
    }

    /// The data's own curvature is the same at each point whichever end
    /// the points are listed from, exactly: the circle through a point and
    /// its neighbours does not depend on their order.
    #[test]
    fn the_datas_curvature_is_the_same_either_way_round() {
        use spline_airfoil_designer::bspline_varpro::airfoil::Naca4;
        let points = Naca4::new("6412", true).unwrap().points(41);
        let back: Vec<Vec2> = points.iter().rev().copied().collect();
        let (forward, reversed) = (data_curvature(&points, orientation(&points), &ChordFrame::UNIT), data_curvature(&back, orientation(&back), &ChordFrame::UNIT));
        assert_eq!(orientation(&points), -orientation(&back));
        assert_eq!(forward.len(), reversed.len());
        let n = points.len();
        for ((i, f), (j, r)) in forward.iter().zip(reversed.iter().rev()) {
            assert_eq!((*i, *f), (n - 1 - j, *r));
        }
        // The nose bends the outline toward its inside: positive.
        let nose = forward.iter().find(|(i, _)| *i == n / 2).unwrap().1;
        assert!(nose > 10.0, "{nose}");
    }

    /// A curve that encloses no area, as a point-symmetric S, has every
    /// comb on the same side either way round too: its signed area was
    /// rounding of the same sign both ways (-2.7e-16 and -3.3e-16 for the
    /// first S), so its dκ/ds and d³κ/ds³ combs switched sides.
    #[test]
    fn combs_of_an_s_stay_on_their_side_when_it_is_reversed() {
        let shapes = [
            [(0.0, 0.0), (1.0, 1.0), (2.0, -1.0), (3.0, 0.0)],
            [(-1.5, 0.0), (-0.5, 1.0), (0.5, -1.0), (1.5, 0.0)],
            [(0.0, 0.0), (0.3, 0.2), (0.7, -0.2), (1.0, 0.0)],
            [(0.0, 0.0), (1.0, 0.3), (-1.0, 0.7), (0.0, 1.0)],
        ];
        for points in shapes {
            let s = BSpline::uniform(3, points.iter().map(|&(x, y)| Vec2::new(x, y)).collect()).unwrap();
            let back = s.reversed();
            assert_eq!(orientation(&chain_samples(std::slice::from_ref(&s))), -orientation(&chain_samples(std::slice::from_ref(&back))), "{points:?}");
            for quantity in Quantity::ALL {
                let forward = teeth_drawn(&comb_teeth(std::slice::from_ref(&s), quantity, 40));
                let reversed = teeth_drawn(&comb_teeth(std::slice::from_ref(&back), quantity, 40));
                let longest = forward[0].iter().map(|[a, b]| (b - a).norm()).fold(0.0, f64::max);
                assert!(longest > 1e-3, "{quantity:?}: {longest}");
                let (f, r) = (&forward[0], &reversed[0]);
                assert_eq!(f.len(), r.len());
                for ([fb, ft], [rb, rt]) in f.iter().zip(r.iter().rev()) {
                    assert!((fb - rb).norm() < 1e-9 && (ft - rt).norm() < 1e-6 * longest, "{points:?} {quantity:?}: {fb} {ft} against {rb} {rt}");
                }
            }
        }
    }

    /// The comb's values are the curve's own at any density: on a cubic
    /// with 8 interior knots, where dκ/ds jumps and d²κ/ds² and d³κ/ds³
    /// with it, each quantity at 91 parameters and at 901, the knots among
    /// them, is the exact value there (at a knot, the value of the span
    /// after it).
    #[test]
    fn the_combs_values_are_exact_at_any_density() {
        let points = (0..12).map(|i| Vec2::new(i as f64 / 11.0, 0.1 * (2.5 * i as f64).sin() + 0.02 * (i * i) as f64 / 11.0)).collect();
        let cubic = BSpline::uniform(3, points).unwrap();
        let knots = spline_airfoil_designer::bspline_varpro::basis::interior_knots(&cubic.knots, 3);
        assert_eq!(knots.len(), 8);
        for &k in knots {
            let (left, right) = (curvature_and_derivatives(&cubic.left_derivatives(k, 5)), cubic.curvature_and_derivatives(k));
            let jumps = (1..4).all(|q| (left[q] - right[q]).abs() > 1e-3 * left[q].abs().max(right[q].abs()));
            assert!(jumps, "at {k}: {left:?} from the left, {right:?} from the right");
        }
        for n in [91, 901] {
            let mut t = linspace(0.0, 1.0, n - knots.len());
            t.extend_from_slice(knots);
            t.sort_by(f64::total_cmp);
            for quantity in Quantity::ALL {
                let exact: Vec<f64> = t.iter().map(|&u| cubic.curvature_and_derivatives(u)[quantity.order()]).collect();
                let largest = exact.iter().fold(0.0, |m: f64, v| m.max(v.abs()));
                let values = comb_values(&cubic, &t, quantity);
                let off = |i: usize| (values[i] - exact[i]).abs();
                let i = (0..n).max_by(|&a, &b| off(a).total_cmp(&off(b))).unwrap();
                assert!(
                    off(i) <= 1e-12 * largest,
                    "quantity {quantity:?}, {n} values, farthest off at {}: {} against {} (largest {largest})",
                    t[i],
                    values[i],
                    exact[i]
                );
            }
        }
    }

    /// A section with a point that is not a number (a step of a fit that
    /// diverged) has its teeth where it is a curve, and the sections beside
    /// it have theirs (review finding 463).
    #[test]
    fn a_point_that_is_no_number_leaves_the_comb_its_teeth() {
        let mut chain = cambered();
        chain.push(BSpline::uniform(3, (0..12).map(|k| Vec2::new(1.0 + k as f64 / 11.0, if k == 0 { f64::NAN } else { 0.1 * (k as f64).sin() })).collect()).unwrap());
        let teeth = teeth_drawn(&comb_teeth(&chain, Quantity::Curvature, 40));
        let drawn = |k: usize| teeth[k].iter().filter(|[a, b]| (b - a).norm() > 0.0).count();
        assert!(drawn(0) > 30 && drawn(1) > 30 && drawn(2) > 20, "{} {} {}", drawn(0), drawn(1), drawn(2));
    }

    #[test]
    fn higher_quantities_are_finite() {
        let c = arc();
        let t = comb_parameters(&c, 30);
        assert!(comb_values(&c, &t, Quantity::Jerk).iter().all(|v| v.is_finite()));
    }

    /// Points 1e-3 outside a unit arc, as foot points at its parameters.
    fn off_arc(c: &BSpline, offset: f64) -> (Vec<Vec2>, FootPoints) {
        let u = linspace(0.0, 1.0, 9);
        let foot: Vec<Vec2> = u.iter().map(|&t| c.point(t)).collect();
        let normal: Vec<Vec2> = u
            .iter()
            .map(|&t| right_normal(c.derivative(t, 1)))
            .collect();
        let coords = foot.iter().zip(&normal).map(|(f, n)| f + n * offset).collect();
        let n = u.len();
        (coords, FootPoints { distance: vec![offset; n], foot, normal, curve: vec![0; n], parameter: u })
    }

    fn longest_whisker(d: &Deviation) -> f64 {
        d.strokes.iter().flat_map(|s| &s.teeth).map(|[a, b]| (b - a).norm()).fold(0.0, f64::max)
    }

    /// Points farther from the curve than the tolerance are beyond it,
    /// whichever their side; without a tolerance none is.
    #[test]
    fn points_beyond_the_tolerance_are_listed() {
        let c = arc();
        let (_, mut feet) = off_arc(&c, 1e-3);
        for (i, d) in feet.distance.iter_mut().enumerate() {
            *d = match i % 3 {
                0 => 1e-3,
                1 => -3e-3,
                _ => 2e-4,
            };
        }
        let coords: Vec<Vec2> = (0..feet.foot.len()).map(|i| feet.foot[i] + feet.normal[i] * feet.distance[i]).collect();
        let d = deviation(&coords, &feet, 50.0, Some(5e-4)).unwrap();
        let far = |k: usize| (0..coords.len()).filter(|i| i % 3 == k).count();
        assert_eq!((d.beyond[OUTSIDE].len(), d.beyond[INSIDE].len()), (far(0), far(1)));
        assert!(deviation(&coords, &feet, 50.0, None).unwrap().beyond.iter().all(Vec::is_empty));
        // One equal to the tolerance to rounding is none.
        let d = deviation(&coords, &feet, 50.0, Some(1e-3 * (1.0 - 1e-12))).unwrap();
        assert_eq!((d.beyond[OUTSIDE].len(), d.beyond[INSIDE].len()), (0, far(1)));
    }

    #[test]
    fn whiskers_are_the_real_distances_times_the_scale() {
        let c = arc();
        let (coords, feet) = off_arc(&c, 1e-3);
        for scale in [1.0, 2.0, 10.0] {
            let d = deviation(&coords, &feet, scale, None).unwrap();
            assert!((longest_whisker(&d) - scale * 1e-3).abs() < 1e-12);
        }
    }

    /// The tolerance line needs the data only: each point moved out by the
    /// reach, in either direction of travel.
    #[test]
    fn tolerance_line_is_the_data_moved_out() {
        // A counterclockwise circle of radius 1.
        let circle: Vec<Vec2> = (0..36)
            .map(|i| {
                let a = i as f64 * std::f64::consts::TAU / 36.0;
                Vec2::new(a.cos(), a.sin())
            })
            .collect();
        for coords in [circle.clone(), circle.iter().rev().copied().collect()] {
            let line = tolerance_line(&coords, 0.01);
            assert_eq!(line.len(), coords.len());
            for (q, on_line) in coords.iter().zip(&line) {
                assert!(((on_line - q).norm() - 0.01).abs() < 1e-12);
                assert!(on_line.norm() > 1.0 + 0.009, "{q} -> {on_line}");
            }
        }
        assert!(tolerance_line(&circle, 0.0).is_empty());
    }

    #[test]
    fn whiskers_point_outward_and_take_the_color_of_their_side() {
        let c = arc();
        for (offset, side) in [(1e-3, OUTSIDE), (-1e-3, INSIDE)] {
            let (coords, feet) = off_arc(&c, offset);
            let d = deviation(&coords, &feet, 50.0, None).unwrap();
            assert_eq!(d.strokes[side].teeth.len(), coords.len());
            assert!(d.strokes[1 - side].teeth.is_empty() && d.dots[1 - side].is_empty());
            for [foot, tip] in &d.strokes[side].teeth {
                assert!(tip.norm() > foot.norm() + 1e-3, "{offset}: {foot} -> {tip}");
            }
        }
        // The same points in clockwise order still draw outward.
        let (mut coords, mut feet) = off_arc(&c, -1e-3);
        coords.reverse();
        feet.foot.reverse();
        feet.normal = feet.normal.iter().rev().map(|n| -n).collect();
        feet.distance = feet.distance.iter().map(|d| -d).collect();
        let d = deviation(&coords, &feet, 50.0, None).unwrap();
        assert_eq!(d.dots[INSIDE].len(), coords.len());
        for [foot, tip] in &d.strokes[INSIDE].teeth {
            assert!(tip.norm() > foot.norm() + 1e-3);
        }
    }

    #[test]
    fn envelope_meets_the_curve_where_the_deviation_changes_sign() {
        let c = arc();
        let (_, mut feet) = off_arc(&c, 1e-3);
        // Outside for the first four points, inside for the rest.
        for (i, d) in feet.distance.iter_mut().enumerate() {
            *d = if i < 4 { 1e-3 } else { -3e-3 };
        }
        let coords: Vec<Vec2> = (0..feet.foot.len()).map(|i| feet.foot[i] + feet.normal[i] * feet.distance[i]).collect();
        let d = deviation(&coords, &feet, 50.0, None).unwrap();
        let (outside, inside) = (&d.strokes[OUTSIDE].envelopes, &d.strokes[INSIDE].envelopes);
        assert_eq!((outside.len(), inside.len()), (1, 1));
        let zero = *outside[0].last().unwrap();
        assert_eq!(zero, inside[0][0]);
        // A quarter of the way from foot 3 to foot 4: |1e-3| / (|1e-3| + |-3e-3|).
        assert!((zero - (feet.foot[3] + (feet.foot[4] - feet.foot[3]) * 0.25)).norm() < 1e-12);
        assert_eq!(outside[0].len(), 5);
        assert_eq!(inside[0].len(), 6);
    }

    /// The stations of a polyline do not depend on the end it is listed
    /// from: reversed, they are mirrored, also at a sharp corner (review
    /// finding 303).
    #[test]
    fn a_reversed_polyline_has_mirrored_stations() {
        let naca = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("0012", true).unwrap().points(41);
        let wedge: Vec<Vec2> = [(1.0, 0.0), (0.4, 0.1), (0.0, 0.1), (0.0, 0.0), (0.7, -0.02), (1.0, 0.0)].iter().map(|&(x, y)| Vec2::new(x, y)).collect();
        for points in [&naca, &wedge] {
            let back: Vec<Vec2> = points.iter().rev().copied().collect();
            let (there, back) = (polyline_stations(points), polyline_stations(&back));
            assert_eq!((there[0], there[there.len() - 1]), (0.0, 1.0));
            assert!(there.windows(2).all(|w| w[0] < w[1]), "{there:?}");
            for (s, r) in there.iter().zip(back.iter().rev()) {
                assert!((s + r - 1.0).abs() < 1e-12, "{s} {r}");
            }
        }
        // The nose of a symmetric outline is in the middle.
        assert!((polyline_stations(&naca)[40] - 0.5).abs() < 1e-12);
    }

    /// A curve drawn as another has its points and teeth and is the same
    /// curve: also of other sections, and listed from the other end.
    /// Without a comb the other's grows from none.
    #[test]
    fn an_outline_is_drawn_as_another() {
        let arc = |n: usize, back: bool| -> Vec<Vec2> {
            let at = |i: usize| std::f64::consts::PI * i as f64 / (n - 1) as f64;
            let points = (0..n).map(|i| Vec2::new(at(i).cos(), at(i).sin()));
            if back { points.rev().collect() } else { points.collect() }
        };
        let tooth = |q: &Vec2| Tooth { base: *q, normal: *q, value: 2.0 };
        let of = |points: Vec<Vec2>, sections: &[usize]| {
            let mut left = points.into_iter();
            let points: Vec<Vec<Vec2>> = sections.iter().map(|n| left.by_ref().take(*n).collect()).collect();
            Outline { teeth: points.iter().map(|s| s.iter().map(tooth).collect()).collect(), points }
        };
        let from = of(arc(400, false), &[400]);
        for back in [false, true] {
            let to = of(arc(90, back), &[30, 60]);
            let drawn = from.drawn_as(&to);
            assert_eq!(drawn.points.iter().map(Vec::len).collect::<Vec<_>>(), [30, 60]);
            for (a, b) in drawn.points.iter().flatten().zip(to.points.iter().flatten()) {
                assert!((*a - *b).norm() < 1e-3, "{a:?} {b:?} {back}");
            }
            assert!(drawn.teeth.iter().flatten().all(|t| (t.value - 2.0).abs() < 1e-12));
            assert_eq!(drawn.towards(&to, 1.0).points.concat().len(), 90);
            let bare = Outline { teeth: vec![], ..from.clone() }.drawn_as(&to);
            assert!(bare.teeth.iter().flatten().zip(to.teeth.iter().flatten()).all(|(a, b)| a.value == 0.0 && a.base == b.base));
        }
    }
}
