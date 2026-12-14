//! Mixing airfoils: the fits of several airfoils mixed by weights into one
//! exact spline, and a mix stored as an airfoil of its own with its run.
//!
//! Fits of one [`MixGroup`] (degree and number of sections) can be mixed,
//! whatever their knots. Each is mixed in its own chord frame: its curve
//! listed counterclockwise ([`bspline_varpro::airfoil::counterclockwise`],
//! so that section `k` is the same part of every outline, whichever end
//! its points were listed from) and placed on its own chord
//! ([`Chord::of_curves`], [`Chord::place`]: leading edge on (0, 0),
//! trailing-edge midpoint on (1, 0)), so the mix is of the shapes at unit
//! chord, wherever, however turned and however large the airfoils are. The
//! sections are then mixed by the library ([`bspline_varpro::mixing::mix`]):
//! section `k` of the mix is the weighted sum of the sections `k` at every
//! parameter, exactly, on the union of their knots, so the mix can have
//! more control points than any fit. Its junctions are joined with G0 (the
//! shared junction point) exactly; a higher continuity only where the fits
//! agree on it, which is why a stored mix says G0 at every junction.

use crate::analysis::fit_report;
use crate::geometry::{Chord, Cut, Outline, Seam};
use crate::models::{ContinuityMode, FitResult, OptimizationConfig, SplineConfig};
use crate::project::{now_iso, AirfoilKey, MixSource, Run};
use crate::{BSpline, Error, Result};
use bspline_varpro::KnotPlacement;

/// Points per side of the outline of a stored mix ([`stored_mix`]), the
/// leading edge shared, besides the junction points.
pub const OUTLINE_POINTS_PER_SIDE: usize = 121;

/// The decimals of the outline of a stored mix: its points are the curve's
/// own, unrounded, as many decimals as a double holds at unit chord.
pub const OUTLINE_PRECISION: i32 = 16;

/// What fits must share to be mixed: the degree and the number of
/// sections. Their knots and control-point counts may differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MixGroup {
    pub degree: usize,
    pub sections: usize,
}

impl MixGroup {
    /// The group of a fit.
    pub fn of(fit: &FitResult) -> MixGroup {
        MixGroup { degree: fit.degree, sections: fit.section_control_points.len() }
    }
}

/// Curves of an airfoil listed counterclockwise, in Selig order
/// ([`bspline_varpro::airfoil::counterclockwise`]: those of an outline
/// listed clockwise, from the trailing edge along the lower side, are
/// reversed), and placed on their own chord ([`Chord::of_curves`]): the
/// one similarity that puts the leading edge on (0, 0) and the
/// trailing-edge midpoint on (1, 0), applied to the control points. An
/// error for curves without a chord (an arc, an S).
pub fn on_own_chord(curves: &[BSpline]) -> Result<Vec<BSpline>> {
    let curves = bspline_varpro::airfoil::counterclockwise(curves);
    let chord = Chord::of_curves(&curves).ok_or_else(|| Error::new(crate::i18n::t("core-mix-no-chord")))?;
    Ok(curves.into_iter().map(|c| BSpline { control_points: c.control_points.iter().map(|&p| chord.place(p)).collect(), ..c }).collect())
}

/// The mix of chains of curves, each with its weight (at least 0, adding
/// up to 1), each chain placed on its own chord first ([`on_own_chord`]):
/// section `k` of the mix is the weighted sum of the placed sections `k`
/// at every parameter, exactly ([`bspline_varpro::mixing::mix`]). A chain
/// of weight 0 adds nothing, not even knots.
pub fn mix_curves(sources: &[(&[BSpline], f64)]) -> Result<Vec<BSpline>> {
    let chains = sources.iter().map(|(curves, _)| on_own_chord(curves)).collect::<Result<Vec<_>>>()?;
    let weights: Vec<f64> = sources.iter().map(|(_, w)| *w).collect();
    bspline_varpro::mixing::mix(&chains, &weights).map_err(crate::said::library_error)
}

/// The fits mixed by their weights ([`mix_curves`]) as a fit: the mixed
/// control points and knots, its degree, converged in no iterations and
/// no time, with no report and no error (it has no data), and a message
/// that says it is a mix (stored in English). The fits must be of one
/// [`MixGroup`].
pub fn mix(sources: &[(&FitResult, f64)]) -> Result<FitResult> {
    let curves: Vec<(Vec<BSpline>, f64)> = sources.iter().map(|(fit, w)| (fit.curves(), *w)).collect();
    let borrowed: Vec<(&[BSpline], f64)> = curves.iter().map(|(c, w)| (c.as_slice(), *w)).collect();
    let mixed = mix_curves(&borrowed)?;
    Ok(fit_of(mixed, sources.len()))
}

/// A fit of mixed curves, of `count` fits.
fn fit_of(curves: Vec<BSpline>, count: usize) -> FitResult {
    FitResult {
        degree: curves.first().map_or(0, |c| c.degree),
        section_control_points: curves.iter().map(|c| c.control_points.clone()).collect(),
        section_knots: curves.into_iter().map(|c| c.knots).collect(),
        final_error: 0.0,
        num_iterations: 0,
        num_evaluations: 0,
        elapsed_seconds: 0.0,
        converged: true,
        cancelled: false,
        report: None,
        rms_error: 0.0,
        message: crate::i18n::english(|| crate::i18n::tf("core-mix-message", &[("count", crate::i18n::count(count))])),
    }
}

/// Checks what a stored mix says it was made of: at least one airfoil,
/// and weights that are weights (finite, at least 0, adding up to 1 within
/// [`bspline_varpro::mixing::WEIGHT_SUM_TOLERANCE`]).
pub fn check_sources(sources: &[MixSource]) -> Result<()> {
    if sources.is_empty() {
        crate::bail!("{}", crate::i18n::t("core-check-mix-empty"));
    }
    let weights: Vec<f64> = sources.iter().map(|s| s.weight).collect();
    bspline_varpro::mixing::mix_weights(&weights).map_err(|_| Error::new(crate::i18n::t("core-check-mix-weights")))?;
    Ok(())
}

/// The outline of mixed curves (a chain in Selig order, as they are: a
/// stored mix places them on their own chord first, [`stored_mix`]):
/// `per_side` points a side of the leading edge, cosine spaced by arc
/// length so they are dense at both edges, the leading edge among them,
/// and every junction point of the chain, exactly, among them too
/// ([`bspline_varpro::airfoil::resample_with_junctions`]). With it the cut
/// on those junction points ([`Cut::on_points`]), each the junction of
/// the layout it is and none a corner. Named `name`, with no file name.
pub fn mixed_outline(curves: &[BSpline], per_side: usize, name: &str) -> Result<(Outline, Cut)> {
    let (coordinates, junctions) =
        bspline_varpro::airfoil::resample_with_junctions(curves, per_side).map_err(crate::said::library_error)?;
    let seams = (0..junctions.len()).map(|k| Seam { corner: false, layout: Some(k) }).collect();
    let outline = Outline { coordinates, filename: String::new(), name: name.into(), precision: OUTLINE_PRECISION };
    Ok((outline, Cut::on_points(junctions, seams)))
}

/// The settings a stored mix says it has: its degree, sections and
/// largest per-section count, G0 at every junction (what a mix has
/// exactly), no corners looked for and no Bezier search.
pub fn mix_config(fit: &FitResult) -> SplineConfig {
    SplineConfig {
        degree: fit.degree,
        num_control_points: fit.control_points_per_section(),
        num_sections: fit.section_control_points.len(),
        continuity: ContinuityMode::G0,
        geometric_continuity: true,
        junction_continuity: vec![],
        bezier: false,
        split_at_corners: false,
    }
}

/// The options a stored mix says it has: the defaults, without a
/// tolerance, its knots uniform where every section's are the open
/// uniform knots of its count, else free.
pub fn mix_options(fit: &FitResult) -> OptimizationConfig {
    let uniform = fit
        .section_control_points
        .iter()
        .zip(&fit.section_knots)
        .all(|(points, knots)| bspline_varpro::open_uniform_knots(fit.degree, points.len()).is_ok_and(|u| &u == knots));
    OptimizationConfig {
        knot_placement: if uniform { KnotPlacement::Uniform } else { KnotPlacement::Free },
        ..OptimizationConfig::default()
    }
}

/// A mix stored as an airfoil of its own (Add to project): the outline of
/// the mix ([`mixed_outline`], `per_side` points a side, named `name`)
/// and its run, the exact mixed fit. The fit (as [`mix`] gives it) is
/// placed on its own chord first, so the outline has unit chord exactly;
/// a similarity, so the shape is the mix's. The run has the cut on the
/// junction points, the settings of [`mix_config`] and [`mix_options`],
/// its report measured on its outline (a deviation of rounding only), no
/// history, and `sources` as its [`Run::mix`]. Its number and airfoil are
/// given when it is added ([`crate::project::ProjectFile::add_mix`]).
pub fn stored_mix(fit: &FitResult, sources: Vec<MixSource>, name: &str, per_side: usize) -> Result<(Outline, Run)> {
    check_sources(&sources)?;
    let curves = on_own_chord(&fit.curves())?;
    let mut result = fit_of(curves, sources.len());
    result.message = fit.message.clone();
    let (outline, cut) = mixed_outline(&result.curves(), per_side, name)?;
    let (spline_config, optimization_config) = (mix_config(&result), mix_options(&result));
    let data = outline.with_cut(&cut, spline_config.split())?;
    let report = fit_report(&data.sections, &result, Some(outline.precision), None);
    (result.final_error, result.rms_error) = (report.rms_deviation, report.rms_deviation);
    result.report = Some(report);
    let run = Run {
        number: 0,
        airfoil: AirfoilKey(0),
        search: None,
        timestamp: now_iso(),
        spline_config,
        optimization_config,
        cut: Some(cut),
        result,
        loss_history: vec![],
        transform: None,
        mix: Some(sources),
    };
    Ok((outline, run))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::AirfoilData;
    use crate::models::OptimizerType;
    use crate::optimize::{run_optimization, Unmonitored};
    use crate::project::ProjectFile;
    use crate::Vec2;

    /// A fit of NACA `code` (81 points a side, rounded to 6 decimals)
    /// with `count` control points a section, 2 sections, as the
    /// application fits it.
    fn naca_fit(code: &str, count: usize, knots: KnotPlacement) -> FitResult {
        let naca = bspline_varpro::airfoil::Naca4::new(code, true).unwrap();
        let points: Vec<Vec2> = naca.points(81).into_iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect();
        let data = AirfoilData::new(points, 2, "", code, 6).unwrap();
        let config = SplineConfig { degree: 5, num_control_points: count, ..SplineConfig::default() };
        let options = OptimizationConfig { knot_placement: knots, ..OptimizationConfig::default() };
        run_optimization(&config, &options, &data, &mut Unmonitored).unwrap().fit_result(0.0, false).unwrap()
    }

    fn sources(weights: &[f64]) -> Vec<MixSource> {
        weights.iter().enumerate().map(|(i, &weight)| MixSource { name: format!("Airfoil {}", i + 1), weight }).collect()
    }

    fn distance(a: &[BSpline], b: &[BSpline]) -> f64 {
        a.iter()
            .zip(b)
            .flat_map(|(a, b)| (0..=500).map(move |i| (a.point(i as f64 / 500.0) - b.point(i as f64 / 500.0)).norm()))
            .fold(0.0, f64::max)
    }

    /// Weights (1, 0) give the first fit on its own chord, its knots
    /// included; (0.3, 0.7) the weighted sum of both on their own chords
    /// at every parameter, on the union of their knots.
    #[test]
    fn a_mix_is_the_weighted_sum_on_own_chords() {
        let a = naca_fit("2412", 10, KnotPlacement::Free);
        // Moved, turned and scaled: the chord frame takes it back.
        let mut b = naca_fit("0012", 9, KnotPlacement::Free);
        let (sin, cos) = 0.3f64.sin_cos();
        b.place(|p| Vec2::new(cos * p.x - sin * p.y, sin * p.x + cos * p.y) * 250.0 + Vec2::new(40.0, -12.0));
        let (pa, pb) = (on_own_chord(&a.curves()).unwrap(), on_own_chord(&b.curves()).unwrap());
        let alone = mix(&[(&a, 1.0), (&b, 0.0)]).unwrap();
        assert_eq!(alone.section_knots, a.section_knots);
        assert!(distance(&alone.curves(), &pa) < 1e-15);
        let mixed = mix(&[(&a, 0.3), (&b, 0.7)]).unwrap();
        assert!(mixed.converged && !mixed.cancelled && mixed.num_iterations == 0);
        assert_eq!(mixed.message, "Mixed from 2 fits by weight.");
        assert_eq!(MixGroup::of(&mixed), MixGroup { degree: 5, sections: 2 });
        assert!(mixed.section_counts().iter().all(|&n| n >= 10));
        let sum: Vec<BSpline> = pa
            .iter()
            .zip(&pb)
            .map(|(p, q)| {
                let points = (0..=500).map(|i| p.point(i as f64 / 500.0) * 0.3 + q.point(i as f64 / 500.0) * 0.7).collect::<Vec<_>>();
                // As a polyline on the same parameters: compared point by point.
                BSpline::new(1, bspline_varpro::open_uniform_knots(1, 501).unwrap(), points).unwrap()
            })
            .collect();
        let worst = mixed
            .curves()
            .iter()
            .zip(&sum)
            .flat_map(|(m, s)| (0..=500).map(move |i| (m.point(i as f64 / 500.0) - s.control_points[i]).norm()))
            .fold(0.0, f64::max);
        assert!(worst < 1e-12, "{worst:e}");
        // Uniform knots of one count: nothing inserted.
        let (u, v) = (naca_fit("2412", 10, KnotPlacement::Uniform), naca_fit("4412", 10, KnotPlacement::Uniform));
        assert_eq!(mix(&[(&u, 0.5), (&v, 0.5)]).unwrap().section_knots, u.section_knots);
    }

    /// The fit of an outline listed clockwise (from the trailing edge along
    /// the lower side) mixes as the same fit in Selig order: its sections
    /// are taken in Selig order, so upper side mixes with upper side, and
    /// the mix, and the outline of a stored mix, run counterclockwise.
    #[test]
    fn a_fit_listed_clockwise_mixes_in_selig_order() {
        let a = naca_fit("2412", 10, KnotPlacement::Free);
        let b = naca_fit("0012", 9, KnotPlacement::Free);
        // The same curves listed from the other end, turned upside down
        // by the listing only.
        let clockwise = |fit: &FitResult| {
            let curves: Vec<BSpline> = fit.curves().iter().rev().map(BSpline::reversed).collect();
            FitResult {
                section_control_points: curves.iter().map(|c| c.control_points.clone()).collect(),
                section_knots: curves.iter().map(|c| c.knots.clone()).collect(),
                ..fit.clone()
            }
        };
        let (ac, bc) = (clockwise(&a), clockwise(&b));
        assert!(crate::geometry::orientation(&bspline_varpro::airfoil::resample(&ac.curves(), 41).unwrap()) < 0.0);
        let selig = mix(&[(&a, 0.3), (&b, 0.7)]).unwrap();
        for (x, y) in [(&ac, &b), (&a, &bc), (&ac, &bc)] {
            let mixed = mix(&[(x, 0.3), (y, 0.7)]).unwrap();
            assert!(distance(&mixed.curves(), &selig.curves()) < 1e-12, "{:e}", distance(&mixed.curves(), &selig.curves()));
        }
        // All listed clockwise: the stored outline is in Selig order still.
        let fit = mix(&[(&ac, 0.5), (&bc, 0.5)]).unwrap();
        let (outline, _) = stored_mix(&fit, sources(&[0.5, 0.5]), "M", 61).unwrap();
        assert!(crate::geometry::orientation(&outline.coordinates) > 0.0);
        assert!(outline.coordinates[0].y > outline.coordinates[outline.coordinates.len() - 1].y);
    }

    /// Fits of other groups are not mixed; weights must be weights.
    #[test]
    fn what_cannot_be_mixed_is_refused() {
        let a = naca_fit("2412", 10, KnotPlacement::Uniform);
        let mut cubic = a.clone();
        cubic.degree = 3;
        cubic.section_knots = a.section_control_points.iter().map(|p| bspline_varpro::open_uniform_knots(3, p.len()).unwrap()).collect();
        assert_eq!(mix(&[(&a, 0.5), (&cubic, 0.5)]).unwrap_err().0, "Every section needs the same degree.");
        assert_eq!(mix(&[(&a, 0.5), (&a, 0.6)]).unwrap_err().0, "Weights must be finite and nonnegative, and add up to 1.");
        assert_eq!(check_sources(&[]).unwrap_err().0, "it names no airfoils");
        assert_eq!(check_sources(&sources(&[0.5, -0.5, 1.0])).unwrap_err().0, "its weights must be finite, at least 0 and add up to 1");
        assert!(check_sources(&sources(&[0.25, 0.75])).is_ok());
    }

    /// A stored mix: its outline at unit chord with every junction point
    /// among its points, its run the exact mix on it, measured there to
    /// rounding, G0 at its junctions, and a mix (not an optimizer) as its
    /// method. It goes into a project as an airfoil with its run, and comes
    /// back from a file of format 3 as it went in.
    #[test]
    fn a_stored_mix_is_an_airfoil_with_its_exact_run() {
        let (a, b) = (naca_fit("2412", 10, KnotPlacement::Free), naca_fit("0012", 9, KnotPlacement::Uniform));
        let fit = mix(&[(&a, 0.6), (&b, 0.4)]).unwrap();
        let (outline, run) = stored_mix(&fit, sources(&[0.6, 0.4]), "Mix of A 0.60, B 0.40", 101).unwrap();
        assert_eq!(outline.name, "Mix of A 0.60, B 0.40");
        // 101 a side, the leading edge shared, and the junction point
        // where it is not the leading edge.
        let on_nose = bspline_varpro::airfoil::leading_edge(&run.result.curves()).junction.is_some();
        assert_eq!(outline.coordinates.len(), if on_nose { 201 } else { 202 });
        let curves = run.result.curves();
        let cut = run.cut.as_ref().unwrap();
        let [crate::geometry::Place::Point(junction)] = cut.junctions[..] else { panic!("{cut:?}") };
        assert_eq!(outline.coordinates[junction], curves[0].end());
        // Unit chord: the curve on its own chord.
        let chord = Chord::of_curves(&curves).unwrap();
        assert!((chord.leading - Vec2::zeros()).norm() < 1e-12 && (chord.trailing - Vec2::new(1.0, 0.0)).norm() < 1e-15);
        let report = run.result.report.as_ref().unwrap();
        assert!(report.max_deviation < 1e-12, "{:e}", report.max_deviation);
        assert_eq!(run.result.rms_error, report.rms_deviation);
        assert_eq!(run.fitted_continuity(), ["G0"]);
        assert_eq!(run.curve_continuity(), Some(vec!["G0".to_string()]));
        assert_eq!(run.method_name(), "Mix");
        assert_eq!(fit.section_knots, run.result.section_knots);
        // Free knots of one fit: the mix's are not uniform.
        assert_eq!(run.optimization_config.knot_placement, KnotPlacement::Free);
        assert_eq!(run.optimization_config.optimizer, OptimizerType::VarPro);
        cut.check(&outline.coordinates, &run.spline_config).unwrap();
        let mut project = ProjectFile::default();
        let (key, number) = project.add_mix(outline.clone(), run.clone()).unwrap();
        assert_eq!(project.airfoil(key).unwrap().outline, outline);
        let stored = project.run(number).unwrap();
        assert_eq!((stored.airfoil, stored.search, stored.is_mix()), (key, None, true));
        // A fit of the same settings does not take its place.
        let fitted = Run { mix: None, ..stored.clone() };
        assert!(!stored.same_fit(&fitted) && stored.same_fit(stored));
        // Through a file of format 3 and back.
        let bytes = crate::project::v3::project_bytes(&project).unwrap();
        let back = crate::project::v3::open(bytes).unwrap().finish().unwrap().project;
        assert_eq!(back.runs, project.runs);
        assert_eq!(back.run(number).unwrap().mix, Some(sources(&[0.6, 0.4])));
    }
}
