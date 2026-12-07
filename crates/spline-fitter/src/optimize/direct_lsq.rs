//! Direct LSQ: one constrained linear least-squares solve on uniform knots
//! with the data parameters taken from the point spacing.
//!
//! The chain is fitted as a whole with parametric continuity, the
//! derivatives of each section per unit of the parameter the points are
//! given (position alone at a corner of the data): the ends are fixed, the sections joined
//! and, unless the junctions are free, pinned to their split points. One
//! solve, one evaluation, no iteration.

use bspline_varpro::basis::SparseRows;
use bspline_varpro::chain::{chain_data, chain_parameters, evaluate_chain, locate};
use bspline_varpro::{centripetal_parameters, open_uniform_knots, BSpline, ChainConstraints, End, Junction, KktSolver};
use nalgebra::DMatrix;

use super::{Chain, Monitor, RawResult, Update, UpdateKind};
use crate::models::{OptimizationConfig, Parameterization, SplineConfig};
use crate::{Result, Vec2};

/// Ridge of the linear solve.
const REGULARIZATION: f64 = 1e-10;

pub fn fit(config: &SplineConfig, options: &OptimizationConfig, chain: &Chain, monitor: &mut dyn Monitor) -> Result<RawResult> {
    let alpha = match options.parameterization {
        Parameterization::Centripetal => 0.5,
        Parameterization::ArcLength => 1.0,
    };
    solve(config, chain, monitor, alpha, alpha, options.optimize_le_position)
}

/// The fit of points parameterized with exponent `alpha`, its junctions
/// joined as one curve over the parameter of exponent `rows`: in a fit the
/// same, so that the join is the one the points imply.
fn solve(
    config: &SplineConfig,
    chain: &Chain,
    monitor: &mut dyn Monitor,
    alpha: f64,
    rows: f64,
    free_junctions: bool,
) -> Result<RawResult> {
    let p = config.degree;
    let sections = &chain.sections;
    let counts = chain.counts(config.num_control_points);
    let s = sections.len();
    let knots = counts.iter().map(|&n| open_uniform_knots(p, n)).collect::<bspline_varpro::Result<Vec<_>>>()?;
    let data = chain_data(sections);
    let local: Vec<Vec<f64>> = sections.iter().map(|sec| centripetal_parameters(sec, alpha)).collect();
    let u = chain_parameters(&local, sections);
    let fixed = !(free_junctions && s > 1);
    let junctions: Vec<Junction> = chain.junctions.iter().map(|j| Junction { geometric: false, fixed, ..*j }).collect();
    let constraints = ChainConstraints::new(sections, &knots, p, junctions, End::default(), End::default(), rows)?.build(&[]);

    let mut offsets = vec![0];
    for n in &counts {
        offsets.push(offsets[offsets.len() - 1] + n);
    }
    let basis = SparseRows::new(&u, &knots, &offsets, p, 0, |v| locate(v, s));
    let rhs = basis.tr_mul(&DMatrix::from_fn(data.len(), 2, |i, k| data[i][k]));
    let control = KktSolver::new(&basis.gram(), &constraints.c, REGULARIZATION).solve(&rhs, Some(&constraints.d));

    let section_control_points: Vec<Vec<Vec2>> =
        offsets.windows(2).map(|w| (w[0]..w[1]).map(|i| Vec2::new(control[(i, 0)], control[(i, 1)])).collect()).collect();
    let curves: Vec<BSpline> = section_control_points
        .iter()
        .zip(&knots)
        .map(|(c, k)| BSpline { degree: p, knots: k.clone(), control_points: c.clone() })
        .collect();
    // Of the airfoil's own points.
    let squared: Vec<f64> = data.iter().zip(&u).map(|(d, &v)| (evaluate_chain(&curves, v, 0) - d).norm_squared()).collect();
    let error = chain.rms((squared.iter().sum::<f64>() / squared.len() as f64).sqrt(), || squared.clone());
    monitor.update(&Update {
        kind: UpdateKind::Evaluation,
        control_points: &section_control_points,
        knots: &knots,
        degree: p,
        error,
        evaluations: 1,
    });
    Ok(RawResult {
        section_control_points,
        degree: p,
        section_knots: None,
        error,
        rms_error: error,
        iterations: 1,
        evaluations: 1,
        success: true,
        message: String::new(),
        seconds: None,
        earlier: vec![],
        search: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::optimize::Unmonitored;
    use bspline_varpro::airfoil::Naca4;
    use bspline_varpro::minimum_control_points;

    /// The junctions of a nose cut into 15, 8 and 15 control points join
    /// the sections as one curve over the parameter the points are given:
    /// measured in the other parameterization the join fits them worse, at
    /// C1 to C3, centripetal or chord length.
    #[test]
    fn a_nose_cut_is_joined_in_the_points_own_parameter() {
        let points: Vec<Vec2> =
            Naca4::new("2412", true).unwrap().points(81).iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect();
        let sections = vec![points[..=70].to_vec(), points[70..=80].to_vec(), points[80..].to_vec()];
        let config = SplineConfig { num_control_points: 15, ..SplineConfig::default() };
        for order in 1..=3 {
            let junctions = vec![Junction::new(order, false, true).unwrap(); 2];
            let need = minimum_control_points(&[order, order], config.degree);
            let own = vec![true; 159];
            let chain = Chain { sections: sections.clone(), junctions, need, most: vec![None, Some(8), None], own };
            assert_eq!(chain.counts(15), vec![15, 8, 15]);
            for (own, other) in [(0.5, 1.0), (1.0, 0.5)] {
                let error = |rows| solve(&config, &chain, &mut Unmonitored, own, rows, false).unwrap().error;
                let (right, wrong) = (error(own), error(other));
                assert!(right < 0.85 * wrong, "C{order}, parameters {own}: {right:e} against {wrong:e}");
            }
        }
    }
}
