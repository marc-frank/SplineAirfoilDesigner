//! Measuring a fit: orthogonal deviation, fairness, junction continuity,
//! leading-edge radius, thickness and camber.

pub use bspline_varpro::airfoil::ToleranceSource;
use bspline_varpro::airfoil::{default_tolerance as library_default_tolerance, leading_edge_radius, thickness_and_camber};
use bspline_varpro::chain::{chain_data, largest_extent, shared_junctions};
use bspline_varpro::diagnostics::{curvature_inflections, fairness, junctions, project};
use bspline_varpro::{interior_knots, BSpline};

use crate::formatting::number;
use crate::models::{FitResult, ToleranceMetric};
use crate::Vec2;

/// Curvature measures of a fit of degree 2 or more.
#[derive(Debug, Clone, PartialEq)]
pub struct FairnessReport {
    pub curvature_extrema: usize,
    /// Where the signed curvature changes sign along the chain
    /// ([`curvature_inflections`]); `None` where not counted (reports of
    /// older files, until the window shows them).
    pub inflections: Option<usize>,
    pub roughness: f64,
    pub max_curvature_slope: f64,
    pub max_curvature: f64,
    pub junctions: Vec<JunctionReport>,
    /// `None` when it could not be measured.
    pub leading_edge_radius: Option<f64>,
}

/// Continuity measured at a junction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JunctionReport {
    pub gap: f64,
    pub tangent_angle_deg: f64,
    pub curvature_jump: f64,
    pub curvature_slope_jump: f64,
}

/// Thickness and camber in fractions of the chord.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapeReport {
    pub max_thickness: f64,
    pub max_thickness_x: f64,
    pub max_camber: f64,
    pub max_camber_x: f64,
}

/// Quality measurements of a fit.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub max_deviation: f64,
    /// The point of [`Self::max_deviation`], the first of equal ones: its
    /// index among the points of the outline the sections were cut from,
    /// which give its x and its side ([`crate::geometry::side_of`]).
    /// `None` where not measured (reports of older files, until the window
    /// shows them: [`Self::measure_missing`]) or where no deviation is a
    /// number.
    pub worst_point: Option<usize>,
    pub rms_deviation: f64,
    pub section_max_deviation: Vec<f64>,
    pub control_points: usize,
    pub section_control_points: Vec<usize>,
    pub section_interior_knots: Vec<usize>,
    pub degree: usize,
    pub tolerance: Option<f64>,
    /// What the tolerance limits.
    pub tolerance_metric: ToleranceMetric,
    /// Largest error the rounding of the data alone causes.
    pub precision_floor: Option<f64>,
    pub fairness: Option<FairnessReport>,
    /// `None` for a chain that is not an airfoil, or when not measured
    /// ([`Self::shape_measured`]).
    pub shape: Option<ShapeReport>,
    /// Whether the shape was measured: reports saved before it was are
    /// not, and the window measures it when it shows one.
    pub shape_measured: bool,
}

/// Measures a fit against the sections it was fitted to.
pub fn fit_report(sections: &[Vec<Vec2>], fit: &FitResult, precision: Option<i32>, tolerance: Option<f64>) -> Report {
    fit_report_for(sections, fit, precision, tolerance, ToleranceMetric::MaxDeviation)
}

/// [`fit_report`] for a tolerance of `metric`.
pub fn fit_report_for(
    sections: &[Vec<Vec2>],
    fit: &FitResult,
    precision: Option<i32>,
    tolerance: Option<f64>,
    tolerance_metric: ToleranceMetric,
) -> Report {
    let curves = fit.curves();
    let data = chain_data(sections);
    let (nearest, deviation) = deviations(&data, &curves);
    let section_max_deviation =
        (0..curves.len()).map(|s| (0..data.len()).filter(|&i| nearest[i] == s).map(|i| deviation[i]).fold(0.0, f64::max)).collect();
    let degree = fit.degree;
    let fairness = (degree >= 2).then(|| {
        let f = fairness(&curves);
        FairnessReport {
            curvature_extrema: f.curvature_extrema,
            inflections: Some(curvature_inflections(&curves).len()),
            roughness: f.roughness,
            max_curvature_slope: f.max_curvature_slope,
            max_curvature: f.max_curvature,
            junctions: junctions(&curves)
                .into_iter()
                .map(|j| JunctionReport {
                    gap: j.gap,
                    tangent_angle_deg: j.tangent_angle.to_degrees(),
                    curvature_jump: j.curvature_jump,
                    curvature_slope_jump: j.curvature_slope_jump,
                })
                .collect(),
            leading_edge_radius: Some(leading_edge_radius(&curves)).filter(|r| !r.is_nan()),
        }
    });
    let max_deviation = deviation.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mut report = Report {
        max_deviation,
        worst_point: first_largest(&deviation).map(|i| outline_indices(sections)[i]),
        rms_deviation: (deviation.iter().map(|d| d * d).sum::<f64>() / deviation.len() as f64).sqrt(),
        section_max_deviation,
        control_points: 0,
        section_control_points: vec![],
        section_interior_knots: vec![],
        degree,
        tolerance,
        tolerance_metric,
        precision_floor: None,
        fairness,
        shape: airfoil_shape(&curves),
        shape_measured: true,
    };
    report.echo(fit, precision, tolerance, tolerance_metric);
    report
}

/// The section nearest to every point and the point's orthogonal distance
/// to it (the first section of equal distances).
fn deviations(points: &[Vec2], curves: &[BSpline]) -> (Vec<usize>, Vec<f64>) {
    let distances: Vec<Vec<f64>> = curves.iter().map(|c| project(points, c).into_iter().map(|(_, d)| d).collect()).collect();
    let nearest: Vec<usize> =
        (0..points.len()).map(|i| (0..curves.len()).fold(0, |b, s| if distances[s][i] < distances[b][i] { s } else { b })).collect();
    let deviation = (0..points.len()).map(|i| distances[nearest[i]][i]).collect();
    (nearest, deviation)
}

/// The index of the largest value, the first of equal ones; `None` when no
/// value is a number.
fn first_largest(values: &[f64]) -> Option<usize> {
    let largest = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    values.iter().position(|&v| v == largest)
}

/// The index among the outline's points of every point of the chain of
/// `sections` ([`chain_data`]), for sections cut from an outline: each
/// section begins on the point the one before ends on. A junction point the
/// chain has twice, as it does where the point is no number and so not
/// found shared, is that one point both times.
fn outline_indices(sections: &[Vec<Vec2>]) -> Vec<usize> {
    let shared = shared_junctions(sections);
    let mut indices = Vec::new();
    let mut start = 0;
    for (s, section) in sections.iter().enumerate() {
        let skip = s > 0 && shared[s - 1];
        indices.extend((usize::from(skip)..section.len()).map(|j| start + j));
        start += section.len().saturating_sub(1);
    }
    indices
}

/// The point of `points` farthest from the curves fitted to them, the first
/// of equal ones: the worst point of a report ([`Report::worst_point`]),
/// measured on the outline itself. `None` when no distance is a number.
pub fn worst_point(points: &[Vec2], curves: &[BSpline]) -> Option<usize> {
    first_largest(&deviations(points, curves).1)
}

/// Thickness and camber of a fitted chain, or `None` if it is no airfoil.
pub fn airfoil_shape(curves: &[BSpline]) -> Option<ShapeReport> {
    let shape = thickness_and_camber(curves).ok()?;
    Some(ShapeReport {
        max_thickness: shape.max_thickness,
        max_thickness_x: shape.max_thickness_x,
        max_camber: shape.max_camber,
        max_camber_x: shape.max_camber_x,
    })
}

impl Report {
    /// Fills what the report tells of the fit and its settings rather than
    /// measures: the control points and distinct interior knots of `fit`
    /// per section, its degree, the tolerance with what it limits, and the
    /// precision floor of data of `precision` decimals. A project file
    /// keeps only the measurements, so reading one fills these again
    /// exactly as fitting did.
    pub fn echo(&mut self, fit: &FitResult, precision: Option<i32>, tolerance: Option<f64>, tolerance_metric: ToleranceMetric) {
        let sections = fit.section_control_points.len().min(fit.section_knots.len());
        self.control_points = fit.num_control_points();
        self.section_control_points = fit.section_counts();
        self.section_interior_knots =
            (0..sections).map(|i| bspline_varpro::basis::distinct(interior_knots(fit.knots(i), fit.degree)).len()).collect();
        self.degree = fit.degree;
        self.tolerance = tolerance;
        self.tolerance_metric = tolerance_metric;
        self.precision_floor = precision.map(rounding_of_decimals);
    }

    /// Measures what a report of an older file lacks, as the window does
    /// when it shows the run: the shape, the worst point among `outline`
    /// (the airfoil's points, which the run's sections cut) and the
    /// inflections of a curve of degree 2 or more. A report whose fit has
    /// no worst point because no deviation is a number (a diverged fit) is
    /// measured again each time: for one run that is quick, and a flag for
    /// it would be one more thing the model keeps and the file does not.
    pub fn measure_missing(&mut self, outline: &[Vec2], curves: &[BSpline]) {
        if !self.shape_measured {
            self.shape = airfoil_shape(curves);
            self.shape_measured = true;
        }
        if self.worst_point.is_none() {
            self.worst_point = worst_point(outline, curves);
        }
        if let Some(f) = self.fairness.as_mut().filter(|f| f.inflections.is_none()) {
            f.inflections = Some(curvature_inflections(curves).len());
        }
    }

    /// The value its tolerance limits.
    pub fn target(&self) -> f64 {
        match self.tolerance_metric {
            ToleranceMetric::MaxDeviation => self.max_deviation,
            ToleranceMetric::RmsDeviation => self.rms_deviation,
        }
    }

    /// Whether the fit is within its tolerance (`None` without one).
    pub fn within_tolerance(&self) -> Option<bool> {
        self.tolerance.filter(|t| *t != 0.0).map(|t| self.target() <= t * (1.0 + 1e-9))
    }

    /// One line for the status bar.
    pub fn summary_line(&self) -> String {
        let mut text = format!(
            "max deviation {}, RMS {}, {} control points",
            number(self.max_deviation, ".2e"),
            number(self.rms_deviation, ".2e"),
            self.control_points
        );
        if let Some(t) = self.tolerance.filter(|t| *t != 0.0) {
            let rms = if self.tolerance_metric == ToleranceMetric::RmsDeviation { "RMS " } else { "" };
            text += &format!(" ({rms}tolerance {})", number(t, ".2e"));
        }
        text
    }

    /// The rows of the report window.
    pub fn rows(&self) -> Vec<ReportRow> {
        let join = |values: &[usize]| values.iter().map(usize::to_string).collect::<Vec<_>>().join(", ");
        let mut rows = vec![
            ReportRow::new("Max orthogonal deviation", number(self.max_deviation, ".3e")),
            ReportRow::new("RMS orthogonal deviation", number(self.rms_deviation, ".3e")),
            ReportRow::new(
                "Max deviation per section",
                self.section_max_deviation.iter().map(|d| number(*d, ".2e")).collect::<Vec<_>>().join(", "),
            ),
        ];
        let tolerance = self.tolerance.filter(|t| *t != 0.0);
        if let Some(t) = tolerance {
            let met = self.within_tolerance() == Some(true);
            rows.push(ReportRow {
                label: match self.tolerance_metric {
                    ToleranceMetric::MaxDeviation => "Tolerance",
                    ToleranceMetric::RmsDeviation => "RMS tolerance",
                },
                value: number(t, ".3e"),
                note: Some(if met { Note::Ok("met") } else { Note::Warn("not met") }),
            });
        }
        if let Some(floor) = self.precision_floor.filter(|f| *f != 0.0) {
            let below = tolerance.is_some_and(|t| t < floor);
            rows.push(ReportRow {
                label: "Rounding error of the data",
                value: number(floor, ".2e"),
                note: below.then_some(Note::Warn("tolerance is below the data rounding")),
            });
        }
        rows.extend([
            ReportRow::new("Degree", self.degree.to_string()),
            ReportRow::new("Control points (chain)", self.control_points.to_string()),
            ReportRow::new("Control points per section", join(&self.section_control_points)),
            ReportRow::new("Interior knots per section", join(&self.section_interior_knots)),
        ]);
        if let Some(f) = &self.fairness {
            rows.extend([
                ReportRow::new("Max curvature", number(f.max_curvature, ".4g")),
                ReportRow::new("Curvature extrema (wiggles)", f.curvature_extrema.to_string()),
                ReportRow::new("Roughness ∫(dκ/ds)² ds", number(f.roughness, ".4g")),
            ]);
            if let Some(r) = f.leading_edge_radius.filter(|r| *r != 0.0) {
                rows.push(ReportRow::new("Leading-edge radius", number(r, ".6g")));
            }
        }
        if let Some(s) = &self.shape {
            let at_chord = |v: f64, x: f64| format!("{}% at {}% chord", number(100.0 * v, ".3f"), number(100.0 * x, ".1f"));
            rows.push(ReportRow::new("Max thickness", at_chord(s.max_thickness, s.max_thickness_x)));
            rows.push(ReportRow::new("Max camber", at_chord(s.max_camber, s.max_camber_x)));
        }
        rows
    }

    /// The report as text: `title`, then a line per row (label, tab,
    /// value and its note in parentheses), then the junction table with tab
    /// separated columns; it pastes into a spreadsheet as cells.
    pub fn text(&self, title: &str) -> String {
        let mut lines = vec![title.to_string()];
        for row in self.rows() {
            let note = match row.note {
                Some(Note::Ok(t) | Note::Warn(t)) => format!(" ({t})"),
                None => String::new(),
            };
            lines.push(format!("{}\t{}{note}", row.label, row.value));
        }
        let junctions = self.junction_rows();
        if !junctions.is_empty() {
            lines.push(String::new());
            lines.push(JUNCTION_COLUMNS.join("\t"));
            lines.extend(junctions.iter().map(|r| r.join("\t")));
        }
        lines.join("\n") + "\n"
    }

    /// The junction table: index, gap, tangent angle, Δκ, Δ dκ/ds.
    pub fn junction_rows(&self) -> Vec<[String; 5]> {
        let Some(f) = &self.fairness else { return vec![] };
        f.junctions
            .iter()
            .enumerate()
            .map(|(i, j)| {
                [
                    (i + 1).to_string(),
                    number(j.gap, ".1e"),
                    number(j.tangent_angle_deg, ".2e") + "°",
                    number(j.curvature_jump, ".2e"),
                    number(j.curvature_slope_jump, ".2e"),
                ]
            })
            .collect()
    }
}

/// Header of [`Report::junction_rows`].
pub const JUNCTION_COLUMNS: [&str; 5] = ["Junction", "Gap", "Tangent angle", "Δκ", "Δ dκ/ds"];

/// A remark after a report value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Note {
    Ok(&'static str),
    Warn(&'static str),
}

/// A labelled value of the report window.
#[derive(Debug, Clone, PartialEq)]
pub struct ReportRow {
    pub label: &'static str,
    pub value: String,
    pub note: Option<Note>,
}

impl ReportRow {
    fn new(label: &'static str, value: String) -> Self {
        ReportRow { label, value, note: None }
    }
}

/// The largest error the rounding of points to `precision` decimals alone
/// causes (a report's precision floor, "Rounding of the data"): half the
/// last decimal in x and in y. A project file may give any decimals; of
/// the least, the floor is as infinite as 10 to the power of its negation,
/// which overflows.
pub fn rounding_of_decimals(precision: i32) -> f64 {
    0.5 * 2f64.sqrt() * precision.checked_neg().map_or(f64::INFINITY, |e| 10f64.powi(e))
}

/// Signed orthogonal distances of points to the nearest section of a fit.
#[derive(Debug, Clone, PartialEq)]
pub struct FootPoints {
    /// Positive to the right of the direction of travel (outside for
    /// Selig-ordered data): `foot + distance * normal` is the point.
    pub distance: Vec<f64>,
    pub foot: Vec<Vec2>,
    pub normal: Vec<Vec2>,
    /// The nearest section of every point (nondecreasing along the chain).
    pub section: Vec<usize>,
    /// The curve each foot lies on and its parameter there.
    pub curve: Vec<usize>,
    pub parameter: Vec<f64>,
}

/// Foot points of `points` on the curves, each searched on the whole of
/// every curve. Not refined from a previous fit: the solver's steps can move
/// a point's parameter anywhere on the curve, so a search started from the
/// previous step's parameters lands on the wrong part of it.
pub fn foot_points(points: &[Vec2], curves: &[BSpline]) -> FootPoints {
    let n = points.len();
    let per_curve: Vec<Vec<(f64, f64)>> = curves.iter().map(|c| project(points, c)).collect();
    let parameters: Vec<Vec<f64>> = (0..n).map(|i| per_curve.iter().map(|feet| feet[i].0).collect()).collect();
    let tie = 1e-9 * largest_extent(points).max(1e-300);
    let mut result = FootPoints { distance: vec![], foot: vec![], normal: vec![], section: vec![], curve: vec![], parameter: vec![] };
    let mut running = 0;
    for (i, point) in points.iter().enumerate() {
        let candidates: Vec<(Vec2, f64)> = curves
            .iter()
            .zip(&parameters[i])
            .map(|(c, &u)| {
                let at = c.point(u);
                (at, (point - at).norm())
            })
            .collect();
        let best = (0..curves.len()).fold(0, |b, s| if candidates[s].1 < candidates[b].1 { s } else { b });
        let near = |s: usize| candidates[s].1 <= candidates[best].1 + tie;
        let section = (0..curves.len()).find(|&s| near(s)).unwrap_or(best);
        running = running.max(section);
        // Of the curves as near as the nearest (a closed trailing edge lies
        // on the first and the last alike), the one the chain has reached:
        // the first point is on the first curve, the last on the last.
        let on = (running..curves.len()).find(|&s| near(s)).unwrap_or(best);
        let (foot, distance) = candidates[on];
        let tangent = curves[on].derivative(parameters[i][on], 1);
        let normal = Vec2::new(tangent.y, -tangent.x) / tangent.norm().max(1e-300);
        let signed = distance.copysign((point - foot).dot(&normal));
        result.distance.push(signed);
        result.foot.push(foot);
        result.normal.push(normal);
        result.section.push(running);
        result.curve.push(on);
        result.parameter.push(parameters[i][on]);
    }
    result
}

/// A tolerance a fit can meet: from the decimals of the file (0 means
/// unknown) and the noise of the points.
pub fn default_tolerance(coordinates: &[Vec2], precision: i32) -> f64 {
    library_default_tolerance(coordinates, (precision != 0).then_some(precision))
}

/// [`default_tolerance`] and which of its rules set it: the last decimal
/// of the file, the noise of the points or the airfoil's size.
pub fn default_tolerance_and_source(coordinates: &[Vec2], precision: i32) -> (f64, ToleranceSource) {
    bspline_varpro::airfoil::default_tolerance_and_source(coordinates, (precision != 0).then_some(precision))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ContinuityMode, OptimizationConfig, SplineConfig};
    use crate::optimize::{run_optimization, RawResult, Unmonitored};

    fn to_fit(raw: RawResult, degree: usize) -> FitResult {
        let section_knots = raw.knots().unwrap();
        FitResult {
            section_control_points: raw.section_control_points,
            degree,
            final_error: raw.error,
            num_iterations: raw.iterations,
            num_evaluations: raw.evaluations,
            elapsed_seconds: 0.0,
            converged: raw.success,
            cancelled: false,
            section_knots,
            report: None,
            rms_error: raw.rms_error,
            message: raw.message,
        }
    }

    fn close(a: f64, b: f64, rel: f64) -> bool {
        (a - b).abs() <= rel * b.abs()
    }

    /// Each foot point says the curve it lies on and its parameter there,
    /// and the rounding of the data is half the last decimal in x and y.
    #[test]
    fn a_foot_knows_its_curve_and_parameter() {
        let airfoil = crate::optimize::tests::naca2412();
        let fit = to_fit(run_optimization(&SplineConfig::default(), &OptimizationConfig::default(), &airfoil, &mut Unmonitored).unwrap(), 5);
        let curves = fit.curves();
        let feet = foot_points(&airfoil.coordinates, &curves);
        assert_eq!((feet.curve.len(), feet.parameter.len()), (airfoil.coordinates.len(), airfoil.coordinates.len()));
        for i in 0..airfoil.coordinates.len() {
            assert!((curves[feet.curve[i]].point(feet.parameter[i]) - feet.foot[i]).norm() < 1e-12, "point {i}");
        }
        // A closed trailing edge lies on the first and the last curve alike:
        // the first point goes to the first, the last to the last, and the
        // curves follow on between them.
        assert!(airfoil.coordinates[0] == airfoil.coordinates[airfoil.coordinates.len() - 1], "a closed trailing edge");
        assert!(feet.curve.windows(2).all(|w| w[0] <= w[1]), "{:?}", feet.curve);
        assert_eq!((feet.curve.first(), feet.curve.last()), (Some(&0), Some(&(curves.len() - 1))));
        assert!((rounding_of_decimals(6) - 0.5 * 2f64.sqrt() * 1e-6).abs() < 1e-20);
        assert_eq!(rounding_of_decimals(i32::MIN), f64::INFINITY);
    }

    #[test]
    fn reference_reports() {
        let airfoil = crate::optimize::tests::naca2412();
        assert_eq!(default_tolerance(&airfoil.coordinates, 6), 1e-6);
        let config = SplineConfig::default();
        let options = OptimizationConfig::default();
        let fit = to_fit(run_optimization(&config, &options, &airfoil, &mut Unmonitored).unwrap(), 5);
        let r = fit_report(&airfoil.sections, &fit, Some(6), None);
        assert!(close(r.max_deviation, 4.587e-6, 1e-3), "{}", r.max_deviation);
        assert!(close(r.rms_deviation, 8.978e-7, 1e-3));
        let f = r.fairness.as_ref().unwrap();
        assert_eq!(f.curvature_extrema, 5);
        // The worst point is the outline's point of the largest deviation,
        // which gives its x and side; the inflections are those the
        // profile marks.
        let worst = r.worst_point.unwrap();
        let curves = fit.curves();
        let distances = bspline_varpro::diagnostics::distance_to_curves(&airfoil.coordinates, &curves);
        assert_eq!(distances[worst].to_bits(), r.max_deviation.to_bits());
        assert!(distances[..worst].iter().all(|&d| d < r.max_deviation));
        assert_eq!((worst, crate::geometry::side_of(&airfoil.coordinates, worst)), (46, crate::geometry::Side::Upper));
        assert_eq!(f.inflections, Some(0));
        assert_eq!(bspline_varpro::diagnostics::curvature_inflections(&curves).len(), 0);
        assert!(close(f.leading_edge_radius.unwrap(), 0.015698, 1e-3));
        let s = r.shape.unwrap();
        assert!(close(s.max_thickness, 0.12004, 1e-4) && close(s.max_thickness_x, 0.2988, 1e-3));
        assert!(close(s.max_camber, 0.020000, 1e-3) && close(s.max_camber_x, 0.4065, 1e-3));
        assert_eq!(r.summary_line(), "max deviation 4.59e-06, RMS 8.98e-07, 49 control points");
        // As text: the title, a tab between label and value, the junction table.
        let text = r.text("NACA 2412");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "NACA 2412");
        assert_eq!(lines[1], "Max orthogonal deviation\t4.587e-06");
        assert!(lines.contains(&"Control points (chain)\t49"), "{text}");
        assert!(lines.contains(&"Junction\tGap\tTangent angle\tΔκ\tΔ dκ/ds"), "{text}");
        assert!(text.ends_with('\n'));

        let config = SplineConfig { continuity: ContinuityMode::G2, geometric_continuity: false, ..Default::default() };
        let options = OptimizationConfig { optimizer: crate::models::OptimizerType::DirectLsq, ..options };
        let fit = to_fit(run_optimization(&config, &options, &airfoil, &mut Unmonitored).unwrap(), 5);
        let r = fit_report(&airfoil.sections, &fit, Some(6), None);
        assert!(close(r.max_deviation, 4.722e-5, 1e-3), "{}", r.max_deviation);
        assert!(close(r.rms_deviation, 8.807e-6, 1e-3), "{}", r.rms_deviation);
        assert_eq!(r.fairness.as_ref().unwrap().curvature_extrema, 8);

        // A cambered airfoil whose lower side turns from convex at the nose
        // to concave: one inflection, on the lower side.
        let points: Vec<Vec2> = bspline_varpro::airfoil::Naca4::new("6409", true)
            .unwrap()
            .points(81)
            .iter()
            .map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6))
            .collect();
        let airfoil = crate::geometry::AirfoilData::new(points, 2, "naca6409", "NACA 6409", 6).unwrap();
        let fit =
            to_fit(run_optimization(&SplineConfig::default(), &OptimizationConfig::default(), &airfoil, &mut Unmonitored).unwrap(), 5);
        let r = fit_report(&airfoil.sections, &fit, Some(6), None);
        assert_eq!(r.fairness.unwrap().inflections, Some(1));
        assert_eq!(bspline_varpro::diagnostics::curvature_inflections(&fit.curves())[0].0, 1, "on the lower section");
    }

    /// A NACA 0012 of 81 points and a fit of it.
    fn naca0012_fit() -> (crate::geometry::AirfoilData, FitResult) {
        let points: Vec<Vec2> = bspline_varpro::airfoil::Naca4::new("0012", true)
            .unwrap()
            .points(41)
            .iter()
            .map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6))
            .collect();
        let airfoil = crate::geometry::AirfoilData::new(points, 2, "naca0012", "NACA 0012", 6).unwrap();
        let config = SplineConfig { num_control_points: 8, ..Default::default() };
        let fit = to_fit(run_optimization(&config, &OptimizationConfig::default(), &airfoil, &mut Unmonitored).unwrap(), config.degree);
        (airfoil, fit)
    }

    /// A report of an older file, without the shape, the worst point and
    /// the inflections, gets them as the fit's own report has them, measured
    /// on the outline.
    #[test]
    fn a_report_of_an_older_file_gets_what_it_lacks() {
        let (airfoil, fit) = naca0012_fit();
        let full = fit_report(&airfoil.sections, &fit, Some(6), None);
        assert!(full.worst_point.is_some() && full.fairness.as_ref().unwrap().inflections.is_some());
        let mut old = full.clone();
        old.worst_point = None;
        old.fairness.as_mut().unwrap().inflections = None;
        old.shape = None;
        old.shape_measured = false;
        old.measure_missing(&airfoil.coordinates, &fit.curves());
        assert_eq!(old, full);
        // What it has is kept.
        let mut kept = full.clone();
        kept.worst_point = Some(3);
        kept.fairness.as_mut().unwrap().inflections = Some(7);
        kept.measure_missing(&airfoil.coordinates, &fit.curves());
        assert_eq!((kept.worst_point, kept.fairness.unwrap().inflections), (Some(3), Some(7)));
    }

    /// A diverged fit, its control points no numbers, has no worst point and
    /// no inflections.
    #[test]
    fn a_diverged_fit_has_no_worst_point_and_no_inflections() {
        let (airfoil, mut fit) = naca0012_fit();
        for c in fit.section_control_points.iter_mut().flatten() {
            *c = Vec2::repeat(f64::NAN);
        }
        let r = fit_report(&airfoil.sections, &fit, Some(6), None);
        assert_eq!((r.worst_point, r.fairness.unwrap().inflections), (None, Some(0)));
    }

    /// The worst point is the outline's point also where a junction point is
    /// no number, which the chain then has twice: after it every index
    /// would be one too high, the last one past the outline.
    #[test]
    fn the_worst_point_is_the_outlines_point_past_a_junction_that_is_no_number() {
        let (airfoil, fit) = naca0012_fit();
        let mut points = airfoil.coordinates.clone();
        let (n, nose) = (points.len(), airfoil.junction_indices[0]);
        points[nose] = Vec2::repeat(f64::NAN);
        points[n - 1].y -= 0.01;
        let sections = vec![points[..=nose].to_vec(), points[nose..].to_vec()];
        assert_eq!(chain_data(&sections).len(), n + 1, "the chain has the junction point twice");
        let r = fit_report(&sections, &fit, Some(6), None);
        assert_eq!(r.worst_point, Some(n - 1));
        assert_eq!(crate::geometry::side_of(&airfoil.coordinates, n - 1), crate::geometry::Side::Lower);
        assert_eq!(worst_point(&points, &fit.curves()), Some(n - 1));
    }
}
