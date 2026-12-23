//! Direct LSQ: one constrained linear least-squares solve on uniform knots
//! with the data parameters taken from the point spacing.
//!
//! The chain is fitted as a whole with parametric continuity, the
//! derivatives of the sections equal where they meet (position alone at a
//! corner of the data): the ends are fixed, the sections joined
//! and, unless the junctions are free, pinned to their split points. One
//! solve, one evaluation, no iteration.
//!
//! Direct LSQ promises the least-squares curve of its parameters, from one
//! solve that always gives a curve. Where the points leave curves open (more
//! control points than they determine, or knot spans they barely reach) it
//! takes, of the curves that fit them as well, the one that bends least: the
//! solve carries a fairing term, the chain's bending as VarPro's smoothing
//! weighs it, at [`FAIRING`]. A chain of degree 1 does not bend: it takes
//! the one that stretches least, at [`STRETCHING`], so a control point the
//! points leave open lies on the line between its neighbours. (It took the
//! control points nearest the centroid, and the curve dipped towards it
//! between the points: 2e-2 from the airfoil at 30 control points to 21
//! points a side, 1.5e-3 now.) Like the curve, either energy does not change
//! when the points are moved, rotated or listed the other way round. The
//! solve is the library's one constrained solve, which VarPro makes at every
//! evaluation, here at the parameters of the point spacing
//! ([`fit_at_spacing`]); it is for the control points' offsets from the data
//! centroid. (It used a ridge `1e-10·|P|²` on the control points as they
//! lie, which pulled them towards the coordinate origin: NACA 2412 moved by
//! 1e5 gave control points 1.05e-5 apart at 25 control points, and with 30
//! control points to the 21 points of a side the curve followed the shift, a
//! shift of 1 moving it by 0.10.) Rejecting such counts instead would make a
//! method that always fits fail, on a test of the points' rank that a count
//! alone does not decide.

use bspline_varpro::{fit_at_spacing, ChainOptions};

use super::{varpro, Chain, Monitor, RawResult, Update, UpdateKind};
use crate::models::{OptimizationConfig, Parameterization, SplineConfig};
use crate::Result;

/// Weight of the chain's bending against the mean squared distance of the
/// points in the solve, in the units of VarPro's smoothing weight (default
/// 5e-12): small enough that a fit the points determine moves by less than
/// 1e-6 of its RMS (NACA 2412, 81 points a side, 25 and 60 control points:
/// 4e-10 and 1.1e-6), large enough to be solved well above rounding where
/// they do not: a fit the points leave open is the same for the points
/// moved by 1e5 or listed the other way to 6e-8 (NACA 0012 and 2412, 6 to
/// 21 points a side, degrees 3 to 5, 25 to 80 control points: 5.1e-8 at
/// worst, 7.1e-9 and 8.5e-9 for 30 control points to 21 points a side).
/// Where the points barely reach a span it decides the curve between
/// them: at 75 control points to 81 points a side the curve without it
/// strays 8.7e-3 from the airfoil between the points
/// (1.8e-5 with it), for 9e-4 of the RMS at the points.
const FAIRING: f64 = 1e-15;

/// The fairing weight of a chain of degree 1, whose bending is zero: its
/// stretching, which puts control points the points leave open on the line
/// between their neighbours. The stretching of an airfoil is far smaller
/// than its bending, so [`FAIRING`] would leave the open directions near
/// rounding (21 points a side, 30 control points: fits 5e-6 apart for the
/// points moved by 1e5 or reversed); at 1e-11 they are 4.6e-10 apart (NACA
/// 2412 and 0012, 6 to 21 points a side, 30 to 60 control points: up to
/// 3.3e-9), and a fit the points determine (81 points a side, 25 to 75
/// control points) changes by less than 2e-12 of its RMS.
const STRETCHING: f64 = 1e-11;

pub fn fit(config: &SplineConfig, options: &OptimizationConfig, chain: &Chain, monitor: &mut dyn Monitor) -> Result<RawResult> {
    let exponent = match options.parameterization {
        Parameterization::Centripetal => 0.5,
        Parameterization::ArcLength => 1.0,
    };
    // Without a ridge: the bending vanishes only on a straight section,
    // which two of its points determine, and the stretching of a degree-1
    // chain only on a section that is one point, which any of its points
    // determines, so the system is regular at any count.
    let weight = if config.degree >= 2 { FAIRING } else { STRETCHING };
    let settings = ChainOptions { regularization: 0.0, ..varpro::chain_options(chain, options, weight) };
    let result = fit_at_spacing(&chain.sections, &chain.counts(config.num_control_points), config.degree, exponent, &settings)?;
    let raw = varpro::raw(chain, result, 1);
    monitor.update(&Update {
        kind: UpdateKind::Evaluation,
        control_points: &raw.section_control_points,
        knots: &raw.section_knots,
        degree: raw.degree,
        error: raw.error,
        evaluations: 1,
        fit: None,
    });
    Ok(raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::optimize::Unmonitored;
    use crate::Vec2;
    use bspline_varpro::airfoil::Naca4;
    use bspline_varpro::{open_uniform_knots, BSpline};

    fn naca2412(per_side: usize) -> Vec<Vec2> {
        Naca4::new("2412", true).unwrap().points(per_side).iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect()
    }

    /// The Direct LSQ control points of `points` moved by `shift`, moved back.
    fn fitted(points: &[Vec2], degree: usize, count: usize, order: usize, free: bool, shift: Vec2) -> Vec<Vec<Vec2>> {
        use crate::geometry::AirfoilData;
        use crate::models::{Junction, OptimizerType};
        let continuity = Junction { order, geometric: false };
        let config = SplineConfig { degree, num_control_points: count, continuity, ..SplineConfig::default() };
        let options = OptimizationConfig { optimizer: OptimizerType::DirectLsq, optimize_le_position: free, ..OptimizationConfig::default() };
        let moved: Vec<Vec2> = points.iter().map(|p| p + shift).collect();
        let airfoil = AirfoilData::new(moved, config.split(), "", "", 6).unwrap();
        let r = crate::optimize::run_optimization(&config, &options, &airfoil, &mut Unmonitored).unwrap();
        r.section_control_points.iter().map(|s| s.iter().map(|p| p - shift).collect()).collect()
    }

    fn apart(a: &[Vec<Vec2>], b: &[Vec<Vec2>]) -> f64 {
        assert_eq!(a.iter().map(Vec::len).collect::<Vec<_>>(), b.iter().map(Vec::len).collect::<Vec<_>>());
        a.iter().flatten().zip(b.iter().flatten()).map(|(x, y)| (x - y).norm()).fold(0.0, f64::max)
    }

    /// The fit of an outline moved by 1e5 is the fit moved, to the rounding
    /// of coordinates of that size (1.3e-11 to 4.1e-11 measured; a ridge on the
    /// control points as they lay put them 1.05e-5 apart), at C2 and C3,
    /// junctions fixed or free.
    #[test]
    fn a_moved_outline_gives_the_moved_fit() {
        let points = naca2412(81);
        for order in [2, 3] {
            for free in [false, true] {
                let here = fitted(&points, 5, 25, order, free, Vec2::zeros());
                for shift in [Vec2::new(1e5, 0.0), Vec2::new(1e5, -1e5)] {
                    let there = fitted(&points, 5, 25, order, free, shift);
                    assert!(apart(&here, &there) < 1e-9, "C{order}, free {free}, {shift:?}: {:e}", apart(&here, &there));
                }
            }
        }
    }

    /// The result has the knots of the curve it solved for: the open uniform
    /// ones of each section's count.
    #[test]
    fn the_result_holds_its_uniform_knots() {
        let config = SplineConfig { num_control_points: 12, ..SplineConfig::default() };
        let options = OptimizationConfig { optimizer: crate::models::OptimizerType::DirectLsq, ..OptimizationConfig::default() };
        let airfoil = crate::geometry::AirfoilData::new(naca2412(41), config.split(), "", "", 6).unwrap();
        let r = crate::optimize::run_optimization(&config, &options, &airfoil, &mut Unmonitored).unwrap();
        assert_eq!(r.section_knots, vec![open_uniform_knots(5, 12).unwrap(); 2]);
        assert!(r.fit_result(0.0).check().is_ok());
    }

    /// With more control points than the points determine (30 to the 21
    /// points of a side) the fit is the curve through the points that bends
    /// least: within 2e-4 of the airfoil they were taken from (7.2e-5
    /// measured; the smallest control points left it by 1.3e-3, and those
    /// nearest the coordinate origin by 2.2e-3, a shift of 1 moving them by
    /// 0.10). It does not depend on where the points lie or the direction
    /// they run, beyond the rounding of a solve the points leave
    /// ill-conditioned: to 1e-7 for the points moved by 1e5 and reversed
    /// (7.1e-9 and 8.5e-9 measured).
    #[test]
    fn counts_the_points_leave_open_take_the_fairest_curve() {
        let points = naca2412(21);
        let here = fitted(&points, 5, 30, 2, false, Vec2::zeros());
        let there = fitted(&points, 5, 30, 2, false, Vec2::new(1e5, -1e5));
        assert!(apart(&here, &there) < 1e-7, "moved: {:e}", apart(&here, &there));
        let reversed: Vec<Vec2> = points.iter().rev().copied().collect();
        let back: Vec<Vec<Vec2>> = fitted(&reversed, 5, 30, 2, false, Vec2::zeros()).iter().rev().map(|s| s.iter().rev().copied().collect()).collect();
        assert!(apart(&here, &back) < 1e-7, "reversed: {:e}", apart(&here, &back));
        let curves: Vec<BSpline> =
            here.iter().map(|c| BSpline { degree: 5, knots: open_uniform_knots(5, c.len()).unwrap(), control_points: c.clone() }).collect();
        let truth = Naca4::new("2412", true).unwrap().points(1001);
        let worst = bspline_varpro::diagnostics::distance_to_curves(&truth, &curves).into_iter().fold(0.0, f64::max);
        assert!(worst < 2e-4, "{worst:e}");
    }

    /// A chain of degree 1 with more control points than points (30 to the
    /// 21 points of a side, C0, the junction free or fixed) puts the control
    /// points the points leave open on the line between their neighbours:
    /// the curve is within 2e-3 of the airfoil (1.46e-3 measured, the
    /// distance of the straight lines between its points; the control points
    /// nearest the centroid left it by 2e-2), and it is the same for the
    /// points moved by 1e5 and listed the other way to 5e-9 (4.6e-10 and
    /// 3.5e-10 measured).
    #[test]
    fn a_degree_one_chain_left_open_takes_the_straightest_curve() {
        let points = naca2412(21);
        for free in [true, false] {
            let here = fitted(&points, 1, 30, 0, free, Vec2::zeros());
            let there = fitted(&points, 1, 30, 0, free, Vec2::new(1e5, -1e5));
            assert!(apart(&here, &there) < 5e-9, "free {free}, moved: {:e}", apart(&here, &there));
            let reversed: Vec<Vec2> = points.iter().rev().copied().collect();
            let back: Vec<Vec<Vec2>> =
                fitted(&reversed, 1, 30, 0, free, Vec2::zeros()).iter().rev().map(|s| s.iter().rev().copied().collect()).collect();
            assert!(apart(&here, &back) < 5e-9, "free {free}, reversed: {:e}", apart(&here, &back));
            let curves: Vec<BSpline> =
                here.iter().map(|c| BSpline { degree: 1, knots: open_uniform_knots(1, c.len()).unwrap(), control_points: c.clone() }).collect();
            let truth = Naca4::new("2412", true).unwrap().points(1001);
            let worst = bspline_varpro::diagnostics::distance_to_curves(&truth, &curves).into_iter().fold(0.0, f64::max);
            assert!(worst < 2e-3, "free {free}: {worst:e}");
        }
    }
}
