//! Fit settings and results.

use std::fmt;

pub use bspline_varpro::Junction;
use bspline_varpro::{minimum_control_points as section_minimums, BSpline, KnotPlacement};

use crate::analysis::Report;
use crate::geometry::{Seam, Split};
use crate::{bail, Result, Vec2};

/// Junctions as one text, `G3, C0, G3` with a comma as the separator.
pub fn junctions_text(junctions: &[Junction], separator: &str) -> String {
    junctions.iter().map(Junction::to_string).collect::<Vec<_>>().join(separator)
}

/// Fewest control points per section for junctions of the given orders:
/// a section needs room for the conditions at both of its ends.
pub fn minimum_control_points(orders: &[usize], degree: usize) -> usize {
    section_minimums(orders, degree).into_iter().max().unwrap_or(degree + 1)
}

/// Fitting method.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OptimizerType {
    /// Levenberg-Marquardt variable projection.
    VarPro,
    /// A single constrained least-squares solve.
    DirectLsq,
}

impl OptimizerType {
    pub const ALL: [OptimizerType; 2] = [Self::VarPro, Self::DirectLsq];

    /// The stored value.
    pub fn value(self) -> &'static str {
        match self {
            Self::VarPro => "gn-varpro",
            Self::DirectLsq => "direct-lsq",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::VarPro => "VarPro LM",
            Self::DirectLsq => "Direct LSQ",
        }
    }

    /// What the optimizer does, in the active language.
    pub fn tooltip(self) -> &'static str {
        match self {
            Self::VarPro => crate::i18n::s("core-optimizer-varpro-tip"),
            Self::DirectLsq => crate::i18n::s("core-optimizer-direct-lsq-tip"),
        }
    }

    /// The type of a stored value, mapping retired optimizers to VarPro.
    /// Returns the type and whether the value was known.
    pub fn from_value(value: &str) -> (Self, bool) {
        match value.to_lowercase().as_str() {
            "gn-varpro" | "hierarchical-lsq" => (Self::VarPro, true),
            "direct-lsq" | "constrained-lsq" => (Self::DirectLsq, true),
            "orthogonal-lsq" | "param-opt" | "bfgs" | "slsqp" | "l-bfgs-b" | "cg" | "tnc" | "powell" | "nelder-mead" | "cobyla" | "de"
            | "da" | "bh" => (Self::VarPro, true),
            _ => (Self::VarPro, false),
        }
    }
}

impl fmt::Display for OptimizerType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

/// Spline shape settings.
#[derive(Debug, Clone, PartialEq)]
pub struct SplineConfig {
    pub degree: usize,
    pub num_control_points: usize,
    pub num_sections: usize,
    /// The continuity of every junction. Parametric by default: a mix of
    /// fits keeps it ([`crate::mixing`]).
    pub continuity: Junction,
    /// Per-junction continuity (`G2`, `C1`, ...), overriding the above.
    pub junction_continuity: Vec<Junction>,
    /// Every section is one Bezier curve: a single span, its control points
    /// one more than its degree. The two are set together, and a tolerance
    /// search raises and lowers the degree with the count, so each of its
    /// fits is Bezier too.
    pub bezier: bool,
    /// Join with G0 (C0) a junction that sits on a corner of the data,
    /// whatever continuity is set for it: for two sections, a sharp nose.
    /// The section count alone places the junctions. In a run it says the
    /// corners were looked at; the run's continuity is then the one fitted
    /// ([`Self::as_fitted`]).
    pub split_at_corners: bool,
}

impl Default for SplineConfig {
    fn default() -> Self {
        SplineConfig {
            degree: 5,
            num_control_points: 10,
            num_sections: 2,
            continuity: Junction::C3,
            junction_continuity: vec![],
            bezier: false,
            split_at_corners: true,
        }
    }
}

impl SplineConfig {
    /// Checks the settings.
    pub fn validated(self) -> Result<Self> {
        let s = self.num_sections;
        if s < 1 {
            bail!("{}", crate::i18n::tf("core-sections-at-least-one", &[("count", crate::formatting::whole(s as u64))]));
        }
        if self.bezier && self.num_control_points != self.degree + 1 {
            bail!(
                "{}",
                crate::i18n::tf(
                    "core-settings-bezier-count",
                    &[
                        ("degree", crate::formatting::whole(self.degree as u64)),
                        ("count", crate::formatting::whole((self.degree + 1) as u64)),
                        ("got", crate::formatting::whole(self.num_control_points as u64))
                    ]
                )
            );
        }
        // Lowest degree that can carry the continuity.
        let minimum = self.continuity.order.max(1);
        if s > 1 && self.junction_continuity.is_empty() && self.degree < minimum {
            bail!(
                "{}",
                crate::i18n::tf(
                    "core-settings-continuity-degree",
                    &[
                        ("continuity", self.continuity_set().into()),
                        ("minimum", crate::formatting::whole(minimum as u64)),
                        ("degree", crate::formatting::whole(self.degree as u64))
                    ]
                )
            );
        }
        if !self.junction_continuity.is_empty() {
            if self.junction_continuity.len() != s - 1 {
                bail!(
                    "{}",
                    crate::i18n::tf(
                        "core-settings-continuity-entries",
                        &[
                            ("sections", crate::formatting::whole(s as u64)),
                            ("junctions", crate::i18n::count(s - 1)),
                            ("entries", crate::i18n::count(self.junction_continuity.len()))
                        ]
                    )
                );
            }
            if let Some(spec) = self.junction_continuity.iter().find(|j| j.order > self.degree) {
                bail!(
                    "{}",
                    crate::i18n::tf(
                        "core-settings-spec-degree",
                        &[("spec", spec.to_string().into()), ("minimum", crate::formatting::whole(spec.order as u64))]
                    )
                );
            }
        }
        Ok(self)
    }

    /// How an outline is cut into sections for these settings.
    pub fn split(&self) -> Split {
        Split { sections: self.num_sections, corners: self.split_at_corners }
    }

    /// The continuity set for every junction (the `num_sections - 1` the
    /// section count places): `G2`, `C1`, ... One that sits on a corner is
    /// joined with G0 whatever this says ([`Self::seam_specs`]).
    pub fn junction_specs(&self) -> Vec<Junction> {
        if !self.junction_continuity.is_empty() {
            return self.junction_continuity.clone();
        }
        vec![self.continuity; self.num_sections.saturating_sub(1)]
    }

    /// The continuity of every junction of an outline cut for these
    /// settings: `G0` at a corner of the data (`C0` with parametric
    /// continuity), else that of the layout junction it is.
    pub fn seam_specs(&self, seams: &[Seam]) -> Vec<Junction> {
        let layout = self.junction_specs();
        let corner = Junction { order: 0, ..self.continuity };
        seams.iter().map(|s| s.layout.filter(|_| !s.corner).and_then(|k| layout.get(k)).copied().unwrap_or(corner)).collect()
    }

    /// The settings as a run that fitted an outline cut for them saves
    /// them: with the continuity the curve has. A junction on a corner is
    /// joined with G0 whatever the settings say, and the run says so:
    /// - junctions that all have one continuity: that is its `continuity`,
    ///   and it has no list (two sections at a sharp nose: `G0`);
    /// - else every junction has in `junction_continuity` what the curve
    ///   has there (`G3, G0, G3` for four sections at a sharp nose).
    ///
    /// Without a corner they are the settings as they are. Fitting the same
    /// outline with the result gives the same curve, and the result of the
    /// result is the same. (A corner beside the layout's junctions, of an
    /// airfoil of a project written while corners cut the outline
    /// themselves, has no place in the list: the settings then stay.)
    pub fn as_fitted(&self, seams: &[Seam]) -> SplineConfig {
        if !seams.iter().any(|s| s.corner) {
            return self.clone();
        }
        let specs = self.seam_specs(seams);
        if let Some(&one) = specs.first().filter(|first| specs.iter().all(|s| s == *first)) {
            return SplineConfig { continuity: one, junction_continuity: vec![], ..self.clone() };
        }
        // Per junction of the layout: what the seam that stands for it has.
        let mut layout = self.junction_specs();
        for (seam, spec) in seams.iter().zip(&specs) {
            if let Some(slot) = seam.layout.and_then(|k| layout.get_mut(k)) {
                *slot = *spec;
            }
        }
        if layout == self.junction_specs() {
            return self.clone();
        }
        SplineConfig { junction_continuity: layout, ..self.clone() }
    }

    /// Orders of the junctions.
    pub fn junction_orders(&self) -> Vec<usize> {
        self.junction_specs().iter().map(|j| j.order).collect()
    }

    pub fn minimum_control_points(&self) -> usize {
        // Junctions not listed are all alike, so three sections ask for as
        // much as any more of them: a count of any size, as a damaged file
        // can hold, takes no list of its length.
        let three = SplineConfig { num_sections: self.num_sections.min(3), ..self.clone() };
        minimum_control_points(&three.junction_orders(), self.degree)
    }

    /// The continuity set, as its label: `G3`, or `C3` where it is
    /// parametric; of junctions set one by one, which take nothing from it,
    /// theirs: `C2` where all have it, else each its own (`C3, C0, C3`).
    /// What a fit joins them with is of its method too:
    /// [`crate::optimize::continuity_set`].
    pub fn continuity_set(&self) -> String {
        let listed = &self.junction_continuity;
        match listed.first() {
            Some(one) if listed.iter().all(|s| s == one) => one.to_string(),
            Some(_) => junctions_text(listed, ", "),
            None => self.continuity.to_string(),
        }
    }
}

/// Start parameters of Direct LSQ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Parameterization {
    #[default]
    Centripetal,
    ArcLength,
}

impl Parameterization {
    pub fn value(self) -> &'static str {
        match self {
            Self::Centripetal => "centripetal",
            Self::ArcLength => "arc_length",
        }
    }

    pub fn from_value(value: &str) -> Result<Self> {
        match value {
            "centripetal" => Ok(Self::Centripetal),
            "arc_length" => Ok(Self::ArcLength),
            _ => bail!("{}", crate::i18n::tf("core-settings-parameterization", &[("value", bspline_varpro::numfmt::quoted(value).into())])),
        }
    }
}

pub fn placement_value(p: KnotPlacement) -> &'static str {
    match p {
        KnotPlacement::Uniform => "uniform",
        KnotPlacement::Free => "free",
    }
}

pub fn placement_from_value(value: &str) -> Result<KnotPlacement> {
    match value {
        "uniform" => Ok(KnotPlacement::Uniform),
        "free" => Ok(KnotPlacement::Free),
        _ => bail!("{}", crate::i18n::tf("core-settings-knot-placement", &[("value", bspline_varpro::numfmt::quoted(value).into())])),
    }
}

/// What a tolerance limits: the largest orthogonal deviation of a data
/// point from the curve, or their root mean square.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToleranceMetric {
    #[default]
    MaxDeviation,
    RmsDeviation,
}

impl ToleranceMetric {
    pub const ALL: [ToleranceMetric; 2] = [Self::MaxDeviation, Self::RmsDeviation];

    /// The stored value.
    pub fn value(self) -> &'static str {
        match self {
            Self::MaxDeviation => "max_deviation",
            Self::RmsDeviation => "rms_deviation",
        }
    }

    pub fn from_value(value: &str) -> Result<Self> {
        match value {
            "max_deviation" => Ok(Self::MaxDeviation),
            "rms_deviation" => Ok(Self::RmsDeviation),
            _ => bail!("{}", crate::i18n::tf("core-settings-tolerance-metric", &[("value", bspline_varpro::numfmt::quoted(value).into())])),
        }
    }

    /// The name in English, as the run log's columns and settings name it
    /// ("Max deviation", the name of its column).
    pub fn name(self) -> &'static str {
        match self {
            Self::MaxDeviation => "Max deviation",
            Self::RmsDeviation => "RMS deviation",
        }
    }

    /// The name as the window shows it, in the active language.
    pub fn label(self) -> &'static str {
        match self {
            Self::MaxDeviation => crate::i18n::s("core-metric-max-deviation"),
            Self::RmsDeviation => crate::i18n::s("core-metric-rms-deviation"),
        }
    }

    /// The metric of orthogonal deviations.
    pub fn of(self, deviations: &[f64]) -> f64 {
        match self {
            Self::MaxDeviation => deviations.iter().copied().fold(0.0, f64::max),
            Self::RmsDeviation if deviations.is_empty() => 0.0,
            Self::RmsDeviation => (deviations.iter().map(|d| d * d).sum::<f64>() / deviations.len() as f64).sqrt(),
        }
    }
}

/// Fitting method settings.
#[derive(Debug, Clone, PartialEq)]
pub struct OptimizationConfig {
    pub optimizer: OptimizerType,
    /// Fit the junction positions (else they stay at the section split points).
    pub optimize_le_position: bool,
    /// Weight of the curve's parametric bending against the mean squared
    /// distance of the points in VarPro fits (`ChainOptions::smoothing`):
    /// without unit, the same at any scale, knots, count and number of
    /// points.
    pub smoothing_weight: f64,
    /// Direct LSQ start parameters.
    pub parameterization: Parameterization,
    /// The tolerance of the metric `tolerance_metric`; `None` fits a fixed
    /// count.
    pub tolerance: Option<f64>,
    /// What the tolerance limits.
    pub tolerance_metric: ToleranceMetric,
    /// Uniform knots, or free knots whose positions are unknowns of the fit.
    pub knot_placement: KnotPlacement,
    /// Smallest spacing of free knots, as a fraction of a section (0 to 0.5).
    pub min_knot_gap: f64,
}

impl Default for OptimizationConfig {
    fn default() -> Self {
        OptimizationConfig {
            optimizer: OptimizerType::VarPro,
            optimize_le_position: false,
            smoothing_weight: 5e-12,
            parameterization: Parameterization::Centripetal,
            tolerance: None,
            tolerance_metric: ToleranceMetric::MaxDeviation,
            knot_placement: KnotPlacement::Uniform,
            min_knot_gap: bspline_varpro::MIN_KNOT_GAP,
        }
    }
}

impl OptimizationConfig {
    pub fn validated(self) -> Result<Self> {
        if let Some(t) = self.tolerance.filter(|t| t.is_nan() || *t <= 0.0) {
            bail!("{}", crate::i18n::tf("core-settings-tolerance-positive", &[("value", bspline_varpro::numfmt::shortest(t).into())]));
        }
        if !(0.0..=0.5).contains(&self.min_knot_gap) {
            bail!(
                "{}",
                crate::i18n::tf("core-settings-knot-gap", &[("value", bspline_varpro::numfmt::shortest(self.min_knot_gap).into())])
            );
        }
        Ok(self)
    }

    /// These settings as a fit reads them: each that its optimizer never
    /// reads, or that has no say beside the others, at its default. VarPro
    /// LM fits the parameters of the points itself, so it reads no
    /// parameterization; Direct LSQ solves once on uniform knots with a
    /// fairing weight of its own, so it reads no smoothing weight
    /// ([`OptimizerType::reads_smoothing`]), and its knots are uniform
    /// whatever Knots says. The knot spacing has a say only with free
    /// knots, the tolerance's metric only with a tolerance. Whether the
    /// junction positions are fitted has a say only where the cut has a
    /// junction, which these settings do not tell: it stays as set, and
    /// [`same_fit_settings`] compares it only there. Fits are told
    /// apart ([`same_fit_settings`]) and their files named
    /// ([`crate::naming::output_name`]) by these; a run stores its settings
    /// as they were set.
    pub fn as_used(&self) -> OptimizationConfig {
        let default = OptimizationConfig::default();
        let mut used = self.clone();
        if !self.optimizer.reads_smoothing() {
            used.smoothing_weight = default.smoothing_weight;
        }
        match self.optimizer {
            OptimizerType::VarPro => used.parameterization = default.parameterization,
            OptimizerType::DirectLsq => used.knot_placement = KnotPlacement::Uniform,
        }
        if used.knot_placement != KnotPlacement::Free {
            used.min_knot_gap = default.min_knot_gap;
        }
        if used.tolerance.is_none() {
            used.tolerance_metric = default.tolerance_metric;
        }
        used
    }
}

impl OptimizerType {
    /// Whether its fits read the smoothing weight: VarPro LM's do; Direct
    /// LSQ fairs the curve with a weight of its own.
    pub fn reads_smoothing(self) -> bool {
        self == Self::VarPro
    }
}

/// Whether fits of the settings `a` and of the settings `b`, of one outline
/// cut at `seams` (None: a cut not known, whose junctions are the layout's,
/// none on a corner), are the same as far as the settings can change them.
/// The fit settings count as their optimizer reads them
/// ([`OptimizationConfig::as_used`]), and whether the junction positions
/// are fitted only where the cut has a junction; the continuity by the
/// junctions as fitted ([`crate::optimize::fitted_junctions`]): a G3 and a
/// G2 set for two sections at a sharp nose are both G0 there, or C0 under
/// Direct LSQ, which joins the other junctions with C of the order set,
/// whatever Type and Per junction say. A cut of one section has no
/// junction, unless an earlier version cut it at a corner, so for it
/// neither counts. Bézier only with a tolerance, since a fixed
/// count of one more than the degree is the same fit with it or without.
/// The rule by which a fit takes an earlier one's place
/// ([`crate::project::Run::same_fit`]) and a run is a point of a sweep.
pub fn same_fit_settings(a: (&SplineConfig, &OptimizationConfig), b: (&SplineConfig, &OptimizationConfig), seams: Option<&[Seam]>) -> bool {
    let ((c, o), (d, p)) = (a, b);
    let layout: Vec<Seam>;
    let seams = match seams {
        Some(seams) => seams,
        None => {
            layout = (0..c.num_sections.saturating_sub(1)).map(|k| Seam { corner: false, layout: Some(k) }).collect();
            &layout
        }
    };
    let used = |o: &OptimizationConfig| OptimizationConfig { optimize_le_position: o.optimize_le_position && !seams.is_empty(), ..o.as_used() };
    let (o, p) = (used(o), used(p));
    let junctions = |config: &SplineConfig, options: &OptimizationConfig| crate::optimize::fitted_junctions(config, options, seams);
    c.degree == d.degree
        && c.num_control_points == d.num_control_points
        && c.num_sections == d.num_sections
        && c.split_at_corners == d.split_at_corners
        && (o.tolerance.is_none() || c.bezier == d.bezier)
        && junctions(c, &o) == junctions(d, &p)
        && o == p
}

/// A fitted spline chain as the application keeps it.
#[derive(Debug, Clone, PartialEq)]
pub struct FitResult {
    pub section_control_points: Vec<Vec<Vec2>>,
    pub degree: usize,
    pub final_error: f64,
    pub num_evaluations: usize,
    pub elapsed_seconds: f64,
    pub converged: bool,
    pub cancelled: bool,
    /// The knot vector of every section, always given.
    pub section_knots: Vec<Vec<f64>>,
    pub report: Option<Report>,
    /// The RMS distance of the data to the curve. Of most fits the final
    /// error; runs of the Python application measured it apart.
    pub rms_error: f64,
    /// What the fitting library said as it ended ("" when nothing).
    pub message: String,
}

/// The knots of a stored curve whose file leaves them out: open uniform. A
/// section with no more control points than its degree has none and gets an
/// empty list, which [`FitResult::check`] refuses when the project is opened.
pub(crate) fn knots_left_out(degree: usize, control_points: &[Vec<Vec2>]) -> Vec<Vec<f64>> {
    control_points.iter().map(|points| bspline_varpro::open_uniform_knots(degree, points.len()).unwrap_or_default()).collect()
}

impl FitResult {
    /// Knot vector of section `i`.
    pub fn knots(&self, i: usize) -> &[f64] {
        &self.section_knots[i]
    }

    /// Whether every section's knots are, bit for bit, the open uniform ones
    /// of its count: then a file leaves them out ([`knots_left_out`]) and
    /// reads them back exactly.
    pub fn has_open_uniform_knots(&self) -> bool {
        let same = |a: &[f64], b: &[f64]| a.iter().map(|x| x.to_bits()).eq(b.iter().map(|x| x.to_bits()));
        bspline_varpro::open_uniform_sections(self.degree, self.section_counts())
            .is_ok_and(|uniform| uniform.len() == self.section_knots.len() && uniform.iter().zip(&self.section_knots).all(|(u, k)| same(u, k)))
    }

    /// Whether its control points and knots are curves of its degree, on
    /// knots clamped on 0 to 1 as every fit's are
    /// ([`bspline_varpro::validate_knots`]). A project file that was damaged
    /// or edited can hold a run whose are not, and such a run cannot be
    /// drawn, measured or mixed ([`Self::knots`] and [`Self::curves`] take
    /// them as they are).
    pub fn check(&self) -> crate::Result<()> {
        let sections = self.section_control_points.len();
        if sections == 0 {
            crate::bail!("{}", crate::i18n::t("core-curve-no-control-points"));
        }
        if self.section_knots.len() != sections {
            crate::bail!("{}", crate::i18n::tf("core-curve-knot-vectors", &[("sections", crate::formatting::whole(sections as u64))]));
        }
        for (i, (points, knots)) in self.section_control_points.iter().zip(&self.section_knots).enumerate() {
            let curve = BSpline::new(self.degree, knots.clone(), points.clone());
            curve.and_then(|_| bspline_varpro::validate_knots(knots, self.degree)).map_err(|e| {
                crate::Error::new(crate::i18n::tf(
                    "core-curve-section-degree",
                    &[
                        ("section", crate::formatting::whole((i + 1) as u64)),
                        ("degree", crate::formatting::whole(self.degree as u64)),
                        ("reason", crate::said::library(&e.0).into()),
                    ],
                ))
            })?;
        }
        Ok(())
    }

    /// Its curves placed by `map`, a similarity of the plane (as
    /// [`crate::geometry::Chord::place`]): a B-spline is mapped by mapping
    /// its control points, its knots stay. Every measure it holds in chords
    /// (the errors, the report) holds still where the data go with it.
    pub fn place(&mut self, map: impl Fn(Vec2) -> Vec2) {
        for p in self.section_control_points.iter_mut().flatten() {
            *p = map(*p);
        }
    }

    pub fn all_knots(&self) -> Vec<Vec<f64>> {
        self.section_knots.clone()
    }

    /// One curve per section.
    pub fn curves(&self) -> Vec<BSpline> {
        self.section_control_points
            .iter()
            .zip(&self.section_knots)
            .map(|(p, k)| BSpline { degree: self.degree, knots: k.clone(), control_points: p.clone() })
            .collect()
    }

    /// The RMS orthogonal deviation of the report (runs without one: the
    /// RMS error), the measure runs are compared by.
    pub fn rms_deviation(&self) -> f64 {
        self.report.as_ref().map_or(self.rms_error, |r| r.rms_deviation)
    }

    /// Control points per section as one number, as the sidebar sets them:
    /// where the sections differ, the most of any (a section at a corner
    /// takes of the count what its points determine; a tolerance run of an
    /// older project grew each section apart). [`Self::section_counts`]
    /// says each section's.
    pub fn control_points_per_section(&self) -> usize {
        self.section_control_points.iter().map(Vec::len).max().unwrap_or(0)
    }

    /// Control points of the chain, each junction point once.
    pub fn num_control_points(&self) -> usize {
        let sections = self.section_control_points.len();
        self.section_control_points.iter().map(Vec::len).sum::<usize>() + 1 - sections.max(1)
    }

    pub fn section_counts(&self) -> Vec<usize> {
        self.section_control_points.iter().map(Vec::len).collect()
    }
}

/// One record of a fit's error history.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IterationRecord {
    /// The evaluation it is of, counted from 1 (the Python application
    /// counted some from 0).
    pub iteration: usize,
    pub error: f64,
    pub elapsed_seconds: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Knots are the open uniform ones bit for bit or they are knots of
    /// their own: a file leaves out only what it reads back exactly, and a
    /// mix says of its knots what its file does.
    #[test]
    fn open_uniform_knots_are_so_bit_for_bit() {
        let points: Vec<Vec<Vec2>> = [5, 7].map(|n| (0..n).map(|i| Vec2::new(i as f64, 0.0)).collect()).into();
        let fit = FitResult {
            section_knots: bspline_varpro::open_uniform_sections(3, [5, 7]).unwrap(),
            section_control_points: points,
            degree: 3,
            final_error: 0.0,
            num_evaluations: 0,
            elapsed_seconds: 0.0,
            converged: true,
            cancelled: false,
            report: None,
            rms_error: 0.0,
            message: String::new(),
        };
        let uniform = |fit: &FitResult| {
            let placement = crate::mixing::mix_options(fit).knot_placement;
            assert_eq!(placement == KnotPlacement::Uniform, fit.has_open_uniform_knots());
            fit.has_open_uniform_knots()
        };
        assert!(uniform(&fit));
        let knot = |s: usize, i: usize, v: f64| {
            let mut other = fit.clone();
            other.section_knots[s][i] = v;
            other
        };
        assert!(!uniform(&knot(1, 4, f64::from_bits(0.25f64.to_bits() + 1))));
        assert!(!uniform(&knot(0, 0, -0.0)), "written as -0.0, read back as 0.0");
        assert!(!uniform(&FitResult { section_knots: fit.section_knots[..1].to_vec(), ..fit.clone() }));
        // A section with too few control points has none.
        assert_eq!(knots_left_out(3, &[vec![Vec2::zeros(); 3], vec![Vec2::zeros(); 4]]), [vec![], vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0]]);
    }

    /// The settings a run saves have the continuity of its curve: G0 at
    /// a junction on a corner.
    #[test]
    fn settings_as_fitted() {
        let (corner, layout) = (|k| Seam { corner: true, layout: k }, |k| Seam { corner: false, layout: Some(k) });
        let list = |s: &[Junction]| s.to_vec();
        let set = SplineConfig::default();
        assert_eq!((set.continuity, set.split_at_corners), (Junction::C3, true));
        let set = SplineConfig { continuity: Junction::G3, ..set };
        // No corner: the settings.
        assert_eq!(set.as_fitted(&[layout(0)]), set);
        assert_eq!(set.as_fitted(&[]), set);
        // Two sections at a sharp nose: G0. (One section cut there, of a
        // project written while corners cut the outline themselves, too.)
        let g0 = SplineConfig { continuity: Junction::G0, ..set.clone() };
        assert_eq!(set.as_fitted(&[corner(Some(0))]), g0);
        let one = SplineConfig { num_sections: 1, ..set.clone() };
        assert_eq!(one.as_fitted(&[corner(None)]), SplineConfig { continuity: Junction::G0, ..one.clone() });
        // Parametric: C0.
        let c3 = SplineConfig { continuity: Junction::C3, ..set.clone() };
        let c0 = c3.as_fitted(&[corner(Some(0))]);
        assert_eq!((c0.continuity, c0.junction_specs()), (Junction::C0, list(&[Junction::C0])));
        // Four sections: the list of the layout's junctions, the nose G0.
        let four = SplineConfig { num_sections: 4, ..set.clone() };
        let seams = [layout(0), corner(Some(1)), layout(2)];
        let fitted = four.as_fitted(&seams);
        assert_eq!(fitted, SplineConfig { junction_continuity: list(&[Junction::G3, Junction::G0, Junction::G3]), ..four.clone() });
        let listed = SplineConfig { junction_continuity: list(&[Junction::G2, Junction::C3, Junction::G1]), ..four.clone() };
        assert_eq!(listed.as_fitted(&seams).junction_continuity, list(&[Junction::G2, Junction::G0, Junction::G1]));
        // A junction of the layout the cut does not have keeps what is set.
        assert_eq!(four.as_fitted(&[layout(0), corner(Some(1))]).junction_continuity, list(&[Junction::G3, Junction::G0, Junction::G3]));
        // Of a project written while corners cut the outline themselves: a
        // corner beside the layout's junctions, which the settings cannot
        // name.
        let three = SplineConfig { num_sections: 3, ..set.clone() };
        assert_eq!(three.as_fitted(&[layout(0), corner(None), layout(1)]), three);
        // Fitted again with what was saved: the same junctions, and saved
        // the same.
        for (config, seams) in [(&set, &[corner(Some(0))][..]), (&one, &[corner(None)]), (&c3, &[corner(Some(0))]), (&four, &seams), (&listed, &seams), (&three, &[layout(0), corner(None), layout(1)])] {
            let saved = config.as_fitted(seams);
            assert_eq!(saved.seam_specs(seams), config.seam_specs(seams), "{config:?}");
            assert_eq!(saved.as_fitted(seams), saved, "{config:?}");
            assert!(saved.clone().validated().is_ok(), "{saved:?}");
        }
    }

    /// Fits are told apart by the settings their optimizer reads, and by
    /// the junctions as fitted.
    #[test]
    fn fits_are_told_apart_by_the_settings_they_read() {
        let (corner, layout) = (|k| Seam { corner: true, layout: k }, |k| Seam { corner: false, layout: Some(k) });
        let set = SplineConfig { continuity: Junction::G3, ..SplineConfig::default() };
        let varpro = OptimizationConfig::default();
        let lsq = OptimizationConfig { optimizer: OptimizerType::DirectLsq, ..varpro.clone() };
        let same = |a: (&SplineConfig, &OptimizationConfig), b: (&SplineConfig, &OptimizationConfig), seams: Option<&[Seam]>| same_fit_settings(a, b, seams);
        // What VarPro LM never reads: the parameterization.
        let arc = Parameterization::ArcLength;
        assert!(same((&set, &varpro), (&set, &OptimizationConfig { parameterization: arc, ..varpro.clone() }), None));
        for read in [
            OptimizationConfig { smoothing_weight: 1e-9, ..varpro.clone() },
            OptimizationConfig { knot_placement: KnotPlacement::Free, ..varpro.clone() },
            OptimizationConfig { optimize_le_position: true, ..varpro.clone() },
            OptimizationConfig { tolerance: Some(1e-4), ..varpro.clone() },
            lsq.clone(),
        ] {
            assert!(!same((&set, &varpro), (&set, &read), None), "{read:?}");
        }
        // The spacing of free knots only with free knots, the metric only
        // with a tolerance.
        let free = OptimizationConfig { knot_placement: KnotPlacement::Free, ..varpro.clone() };
        assert!(!same((&set, &free), (&set, &OptimizationConfig { min_knot_gap: 0.3, ..free.clone() }), None));
        assert!(same((&set, &varpro), (&set, &OptimizationConfig { min_knot_gap: 0.3, ..varpro.clone() }), None));
        let rms = ToleranceMetric::RmsDeviation;
        assert!(same((&set, &varpro), (&set, &OptimizationConfig { tolerance_metric: rms, ..varpro.clone() }), None));
        let tol = OptimizationConfig { tolerance: Some(1e-4), ..varpro.clone() };
        assert!(!same((&set, &tol), (&set, &OptimizationConfig { tolerance_metric: rms, ..tol.clone() }), None));
        assert!(!same((&set, &tol), (&set, &OptimizationConfig { tolerance: Some(2e-4), ..tol.clone() }), None));
        // Bézier only with a tolerance.
        let bezier = SplineConfig { bezier: true, ..set.clone() };
        assert!(same((&set, &varpro), (&bezier, &varpro), None));
        assert!(!same((&set, &tol), (&bezier, &tol), None));
        // What Direct LSQ never reads: smoothing, free knots and their
        // spacing, the type of continuity; it reads the parameterization
        // and the order.
        for unread in [
            OptimizationConfig { smoothing_weight: 0.0, ..lsq.clone() },
            OptimizationConfig { knot_placement: KnotPlacement::Free, min_knot_gap: 0.3, ..lsq.clone() },
        ] {
            assert!(same((&set, &lsq), (&set, &unread), None), "{unread:?}");
            assert_eq!(unread.as_used(), lsq);
        }
        let c3 = SplineConfig { continuity: Junction::C3, ..set.clone() };
        assert!(same((&set, &lsq), (&c3, &lsq), None));
        assert!(!same((&set, &varpro), (&c3, &varpro), None));
        assert!(!same((&set, &lsq), (&set, &OptimizationConfig { parameterization: arc, ..lsq.clone() }), None));
        assert!(!same((&set, &lsq), (&SplineConfig { continuity: Junction::G2, ..set.clone() }, &lsq), None));
        // The junctions as fitted: G0 at a sharp nose whatever was set
        // there, C0 under Direct LSQ, which joins the other junctions with
        // C of the order set; one section has none.
        let g2 = SplineConfig { continuity: Junction::G2, ..set.clone() };
        assert!(same((&set, &varpro), (&g2, &varpro), Some(&[corner(Some(0))])));
        assert!(!same((&set, &varpro), (&g2, &varpro), Some(&[layout(0)])));
        assert!(same((&set, &lsq), (&g2, &lsq), Some(&[corner(Some(0))])));
        assert!(!same((&set, &lsq), (&g2, &lsq), Some(&[layout(0)])));
        let one = |config: &SplineConfig| SplineConfig { num_sections: 1, ..config.clone() };
        assert!(same((&one(&set), &varpro), (&one(&c3), &varpro), Some(&[])));
        assert!(same((&one(&set), &varpro), (&one(&g2), &varpro), None));
        assert!(!same((&set, &varpro), (&one(&set), &varpro), None));
        // The junction positions only where the cut has a junction: one
        // section has none, and a cut of an older file may have a corner
        // beside the layout, whose position they free.
        for options in [&varpro, &lsq] {
            let free = OptimizationConfig { optimize_le_position: true, ..options.clone() };
            assert!(same((&one(&set), options), (&one(&set), &free), None), "{options:?}");
            assert!(same((&one(&set), options), (&one(&set), &free), Some(&[])), "{options:?}");
            assert!(!same((&one(&set), options), (&one(&set), &free), Some(&[corner(None)])), "{options:?}");
            assert!(!same((&set, options), (&set, &free), None), "{options:?}");
        }
    }

    /// A curve of a project is one on clamped knots from 0 to 1, as every
    /// fit makes: any other vector is refused with what is wrong with it
    /// (review finding 209).
    #[test]
    fn a_curve_on_damaged_knots_is_refused() {
        let said = |points: usize, knots: &[f64]| {
            let mut fit = crate::project::model::tests::curve();
            fit.section_control_points = vec![vec![Vec2::new(0.0, 0.0); points]];
            fit.section_knots = vec![knots.to_vec()];
            fit.check().err().map(|e| e.0)
        };
        assert_eq!(said(5, &[0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 1.0]), None);
        for (points, knots, reason) in [
            (5, &[0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0][..], "Interior knots must lie strictly inside (0, 1)."),
            (5, &[0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0], "Interior knots must lie strictly inside (0, 1)."),
            (5, &[0.0, 0.0, 0.0, 0.1, 0.5, 1.0, 1.0, 1.0, 1.0], "Knot vector must be clamped on [0, 1] (degree + 1 zeros and ones)."),
            (5, &[0.0, 0.0, 0.0, 0.0, 0.5, 2.0, 2.0, 2.0, 2.0], "Knot vector must be clamped on [0, 1] (degree + 1 zeros and ones)."),
            (5, &[0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, f64::INFINITY], "Knot vector needs at least 8 finite values."),
            (5, &[0.0, 0.0, 0.0, 0.0, f64::NAN, 1.0, 1.0, 1.0, 1.0], "Knot vector must be nondecreasing."),
            (8, &[0.0, 0.0, 0.0, 0.0, 0.5, 0.5, 0.5, 0.5, 1.0, 1.0, 1.0, 1.0], "Interior knot multiplicity must not exceed the degree."),
            (5, &[0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0], "Knot vector length must be control points + degree + 1."),
            (3, &[0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0], "Number of control points (3) must be greater than degree (3)."),
        ] {
            assert_eq!(said(points, knots), Some(format!("section 1 is no curve of degree 3 ({reason})")), "{knots:?}");
        }
    }

    /// The fewest control points of settings are those of their junctions,
    /// however many sections they name: the count is not taken by writing
    /// each junction out (review finding 216).
    #[test]
    fn the_fewest_control_points_are_the_same_for_any_section_count() {
        let of = |num_sections| SplineConfig { num_sections, ..SplineConfig::default() }.minimum_control_points();
        assert_eq!([of(1), of(2), of(3), of(4), of(u32::MAX as usize)], [6, 6, 8, 8, 8]);
    }

    #[test]
    fn spline_config_rules() {
        let c = SplineConfig { continuity: Junction::C2, degree: 1, ..Default::default() };
        assert_eq!(c.clone().validated().unwrap_err().0, "C2 continuity requires degree >= 2, got 1");
        let c = SplineConfig { continuity: Junction::G2, ..c };
        assert_eq!(c.validated().unwrap_err().0, "G2 continuity requires degree >= 2, got 1");
        let c = SplineConfig { num_sections: 3, junction_continuity: vec![Junction::G2, Junction::C1], ..Default::default() };
        let c = c.validated().unwrap();
        assert_eq!(c.junction_specs(), [Junction::G2, Junction::C1]);
        assert_eq!(c.minimum_control_points(), 6);
        let bad = SplineConfig { num_sections: 3, junction_continuity: vec![Junction::G2], ..Default::default() };
        assert_eq!(bad.validated().unwrap_err().0, "3 sections have 2 junctions, but 1 continuity entry was given");
        let steep = SplineConfig { num_sections: 3, degree: 2, junction_continuity: vec![Junction::G2, Junction::C3], ..Default::default() };
        assert_eq!(steep.validated().unwrap_err().0, "C3 continuity requires degree >= 3");
        assert_eq!(minimum_control_points(&[], 1), 2);
        assert_eq!(minimum_control_points(&[3, 3], 1), 8);
    }
}
