//! Running a fit with the configured method.
//!
//! A fit runs in the units of the airfoil's points; what it takes and gives
//! as lengths is in chords of the outline ([`crate::geometry::ChordFrame`]):
//! the tolerance of a search, the errors of its progress, of its fits and
//! of their search, and the place a search names.

mod direct_lsq;
mod varpro;

use bspline_varpro::chain::shared_junctions;
use bspline_varpro::corners::smoothest_through;
use bspline_varpro::{minimum_control_points, Junction};

use crate::geometry::{AirfoilData, Seam};
use crate::models::{OptimizationConfig, OptimizerType, SplineConfig};
use crate::{bail, Result, Vec2};

/// What a progress update reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateKind {
    /// A residual evaluation; the error is the RMS error.
    Evaluation,
    /// A finished fit of a tolerance search; the error is the tolerance's
    /// metric of its deviations (by default the largest).
    Refit,
}

/// The state of a running fit.
#[derive(Debug, Clone, Copy)]
pub struct Update<'a> {
    pub kind: UpdateKind,
    pub control_points: &'a [Vec<Vec2>],
    pub knots: &'a [Vec<f64>],
    pub degree: usize,
    /// In chords of the airfoil.
    pub error: f64,
    /// Evaluations (residual evaluations, or linear solves) so far.
    pub evaluations: usize,
    /// Of a refit: the finished fit whole, as the search keeps it.
    pub fit: Option<&'a SearchFit>,
}

/// Watches a fit; returning `true` asks it to stop (Direct LSQ cannot stop).
pub trait Monitor {
    fn update(&mut self, update: &Update) -> bool;
}

/// A monitor that watches nothing.
pub struct Unmonitored;

impl Monitor for Unmonitored {
    fn update(&mut self, _: &Update) -> bool {
        false
    }
}

/// The outcome of an optimizer.
#[derive(Debug, Clone, PartialEq)]
pub struct RawResult {
    pub section_control_points: Vec<Vec<Vec2>>,
    /// The degree of its curves: the settings', or, of a fit of a Bezier
    /// tolerance search, one less than its control points.
    pub degree: usize,
    /// Knots of every section; open uniform when `None`.
    pub section_knots: Option<Vec<Vec<f64>>>,
    /// The error the run is judged by: the RMS error (Direct LSQ: of its
    /// solve), in chords of the airfoil, as is `rms_error`.
    pub error: f64,
    pub rms_error: f64,
    /// Iterations: the evaluations, or 1 for Direct LSQ.
    pub iterations: usize,
    pub evaluations: usize,
    pub success: bool,
    /// Stopped part way by its monitor: its curves are its best step's. Of
    /// a tolerance search it is the fit's own: a stopped search ends on a
    /// fit it finished, where it finished one ([`stopped_search`]).
    pub stopped: bool,
    pub message: String,
    /// Seconds from the start of the search to the end of this fit (fits
    /// of a tolerance search only).
    pub seconds: Option<f64>,
    /// The other fits of a tolerance search, in the order they ran. Each,
    /// like the result, is the fixed-count fit of its own count.
    pub earlier: Vec<RawResult>,
    /// For the result of a tolerance search: how the search ended.
    pub search: Option<SearchOutcome>,
}

impl RawResult {
    /// The knot vector of every section: its own, else open uniform (a
    /// section with no more control points than its degree has none).
    pub fn knots(&self) -> Result<Vec<Vec<f64>>> {
        match &self.section_knots {
            Some(knots) => Ok(knots.clone()),
            None => crate::models::open_uniform_sections(self.degree, &self.section_control_points),
        }
    }

    /// Whether what was run was cancelled: this fit, or the tolerance
    /// search it is the result of.
    pub fn cancelled(&self) -> bool {
        self.stopped || self.search.as_ref().is_some_and(|s| s.message == SearchEnd::Stopped.stored())
    }

    /// The fit it is as a run keeps it, ended after `elapsed` seconds (one
    /// stopped part way is cancelled, and not converged), without its report.
    /// A fit without knots of its own (Direct LSQ) gets the open uniform
    /// ones; a section with no more control points than its degree has
    /// none, and is no fit to keep.
    pub fn fit_result(&self, elapsed: f64) -> Result<crate::models::FitResult> {
        Ok(crate::models::FitResult {
            section_control_points: self.section_control_points.clone(),
            // Its own: a fit of a Bezier search has the degree of its count.
            degree: self.degree,
            final_error: self.error,
            num_iterations: self.iterations,
            num_evaluations: self.evaluations,
            elapsed_seconds: elapsed,
            converged: self.success && !self.stopped,
            cancelled: self.stopped,
            section_knots: self.knots()?,
            report: None,
            rms_error: self.rms_error,
            message: self.message.clone(),
        })
    }

    /// The report of this fit and of each of its earlier fits, in that
    /// order, measured on the sections of `airfoil` it was fitted to, with
    /// the tolerance of `options` (a search's fits against the search's),
    /// as every fit is measured when it is made.
    pub fn reports(&self, options: &crate::models::OptimizationConfig, airfoil: &AirfoilData) -> Result<Vec<crate::analysis::Report>> {
        std::iter::once(self)
            .chain(&self.earlier)
            .map(|r| {
                let fit = r.fit_result(0.0)?;
                Ok(crate::analysis::fit_report_for(&airfoil.sections, &fit, Some(airfoil.precision), options.tolerance, options.tolerance_metric))
            })
            .collect()
    }
}

/// A finished fit of a tolerance search, as the search keeps it.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchFit {
    /// The fit as a run keeps it, with its seconds from the search's start.
    pub raw: RawResult,
    /// The control points a section it was fitted with (a section at a
    /// corner takes of them what its points determine).
    pub count: usize,
    /// Its value of the tolerance's metric, in chords.
    pub deviation: f64,
    /// Its largest orthogonal deviation, in chords.
    pub max_deviation: f64,
    /// How far its curve runs back on itself between two neighbouring
    /// points at most, in chords (0 where it runs forward;
    /// [`crate::analysis::run_back`]).
    pub run_back: f64,
}

impl SearchFit {
    /// Whether it meets `tolerance`: its deviation within it, and its curve
    /// running back on itself by no more than it. A smaller run-back is the
    /// report's caution, no reason to refuse the fit.
    pub fn meets(&self, tolerance: f64) -> bool {
        self.deviation <= tolerance && self.run_back <= tolerance
    }

    /// By how much it misses a tolerance at least: the larger of its
    /// deviation and its run-back.
    fn miss(&self) -> f64 {
        self.deviation.max(self.run_back)
    }
}

/// The place of the fit that misses the tolerance least (the first of
/// equals).
pub(crate) fn closest<'a>(fits: impl Iterator<Item = &'a SearchFit>) -> usize {
    fits.enumerate().min_by(|(_, a), (_, b)| a.miss().total_cmp(&b.miss())).map_or(0, |(i, _)| i)
}

/// The result of a tolerance search that was stopped part way: of the fits
/// it finished (`finished`, in the order they ran), the one with the fewest
/// control points that meets `tolerance` ([`SearchFit::meets`]), else the
/// closest (the first of equals); the fit it was in when stopped (`partial`) only where it
/// finished none. The other fits it keeps are its earlier fits, and its
/// outcome says that it was stopped, after `evaluations` evaluations and
/// `seconds` of the whole search. `None` without a fit to keep.
///
/// This is the result of the desktop's search when it is stopped, and what
/// the browser keeps of the fits its worker reported when it ends the
/// worker mid-search.
pub fn stopped_search(finished: Vec<SearchFit>, partial: Option<SearchFit>, tolerance: f64, evaluations: usize, seconds: f64) -> Option<RawResult> {
    let stopped = SearchEnd::Stopped.stored();
    if finished.is_empty() {
        // Stopped in its first fit: that fit alone, which met nothing.
        return Some(ended_search(vec![partial?], 0, false, stopped, evaluations, seconds));
    }
    let fewest = (0..finished.len()).filter(|&i| finished[i].meets(tolerance)).min_by_key(|&i| finished[i].count);
    let chosen = fewest.unwrap_or_else(|| closest(finished.iter()));
    Some(ended_search(finished, chosen, fewest.is_some(), stopped, evaluations, seconds))
}

/// The result of a search that ended on `fits[chosen]`, with the other
/// fits as its earlier ones in the order they ran, and its outcome: whether
/// that fit met the tolerance (`met`), why the search ended (`message`, as
/// stored), its fits, `evaluations` and `seconds`.
pub(crate) fn ended_search(mut fits: Vec<SearchFit>, chosen: usize, met: bool, message: String, evaluations: usize, seconds: f64) -> RawResult {
    let found = fits.remove(chosen);
    let mut result = found.raw;
    result.search = Some(SearchOutcome {
        count: found.count,
        deviation: found.deviation,
        max_deviation: found.max_deviation,
        met,
        message,
        fits: fits.len() + 1,
        evaluations,
        seconds,
    });
    result.earlier = fits.into_iter().map(|f| f.raw).collect();
    result
}

/// How a tolerance search ended.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchOutcome {
    /// Control points per section of the fit it ended on.
    pub count: usize,
    /// That fit's value of the tolerance's metric, in chords.
    pub deviation: f64,
    /// That fit's largest orthogonal deviation, in chords.
    pub max_deviation: f64,
    /// Whether that fit meets the tolerance ([`SearchFit::meets`]).
    pub met: bool,
    /// Why it ended, in English as a project file stores it
    /// ([`SearchEnd::stored`]; shown with [`search_message`]).
    pub message: String,
    /// Fixed-count fits it ran (the result among them).
    pub fits: usize,
    /// Evaluations of all its fits.
    pub evaluations: usize,
    pub seconds: f64,
}

/// Why a tolerance search ended: what its message ([`SearchOutcome::message`])
/// says. The message is stored in English ([`SearchEnd::stored`]), as a
/// project file keeps it; the window shows it in its language by reading it
/// back ([`SearchEnd::parse`], [`search_message`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchEnd {
    /// Cancelled ([`bspline_varpro::STOPPED`]).
    Stopped,
    /// A fit met the tolerance, written as the message writes it.
    Within { tolerance: String },
    /// The search ran its most fits (`fits`) without meeting it; the
    /// closest fit had `counts` control points per section ("13, 12") and
    /// was farthest from the data near `x` (x/c, three decimals), or, where
    /// `back` holds how far (in chords, as the message writes it), ran
    /// back on itself by more than the tolerance and its deviation there.
    FitsUsed { fits: usize, counts: String, x: String, back: Option<String> },
    /// The search reached `limit` control points, as many as the points of
    /// a section allow, without meeting it; the closest fit as above.
    AtLimit { limit: usize, counts: String, x: String, back: Option<String> },
    /// The fitting library's search (`bspline_varpro::fit_to_tolerance`,
    /// as projects of the Python application hold it): the next refinement
    /// takes more control points than the limit allows, in each section
    /// held back (section from 1, the count it would take, the limit).
    Refinement { sections: Vec<(usize, usize, usize)> },
    /// The library's search: free knots crowd down to the knot spacing,
    /// written as the message writes it.
    KnotSpacing { spacing: String },
    /// The library's search: no knot span can be refined further.
    NoRefinement,
    /// The library's search ran out of rounds (its `max_iterations`).
    Rounds,
}

impl SearchEnd {
    /// The message in the active language.
    pub fn message(&self) -> String {
        match self {
            SearchEnd::Stopped => crate::i18n::t("core-search-stopped"),
            SearchEnd::Within { tolerance } => crate::i18n::tf("core-search-within", &[("tolerance", tolerance.as_str().into())]),
            SearchEnd::FitsUsed { fits, counts, x, back } => crate::i18n::tf(
                if back.is_some() { "core-search-not-reached-fits-back" } else { "core-search-not-reached-fits" },
                &[
                    ("fits", (*fits).into()),
                    ("counts", counts.as_str().into()),
                    ("x", x.as_str().into()),
                    ("back", back.as_deref().unwrap_or_default().into()),
                ],
            ),
            SearchEnd::AtLimit { limit, counts, x, back } => crate::i18n::tf(
                if back.is_some() { "core-search-not-reached-limit-back" } else { "core-search-not-reached-limit" },
                &[
                    ("limit", (*limit).into()),
                    ("counts", counts.as_str().into()),
                    ("x", x.as_str().into()),
                    ("back", back.as_deref().unwrap_or_default().into()),
                ],
            ),
            SearchEnd::Refinement { sections } => {
                crate::i18n::tf("core-search-not-reached-refinement", &[("sections", Self::held(sections).into())])
            }
            SearchEnd::KnotSpacing { spacing } => {
                crate::i18n::tf("core-search-not-reached-knot-spacing", &[("spacing", spacing.as_str().into())])
            }
            SearchEnd::NoRefinement => crate::i18n::t("core-search-not-reached-no-refinement"),
            SearchEnd::Rounds => crate::i18n::t("core-search-not-reached-rounds"),
        }
    }

    /// The sections a refinement is held back in: "section 1: 12 of at
    /// most 10; section 2: 11 of at most 10".
    fn held(sections: &[(usize, usize, usize)]) -> String {
        let whole = |n: usize| crate::formatting::whole(n as u64);
        let held = sections.iter().map(|&(section, count, limit)| {
            crate::i18n::tf("core-search-section-held", &[("section", whole(section)), ("count", whole(count)), ("limit", whole(limit))])
        });
        held.collect::<Vec<_>>().join("; ")
    }

    /// The message as a project file stores it: in English.
    pub fn stored(&self) -> String {
        match self {
            SearchEnd::Stopped => bspline_varpro::STOPPED.to_string(),
            _ => crate::i18n::english(|| self.message()),
        }
    }

    /// What a stored message says; `None` for one this version does not
    /// write (an older project's, or none).
    pub fn parse(stored: &str) -> Option<SearchEnd> {
        use std::sync::LazyLock;
        static FITS: LazyLock<regex::Regex> = LazyLock::new(|| {
            regex::Regex::new(r"^Tolerance not reached in (\d+) fits; the closest fit, (.+) control points, is farthest near x (\S+)\.$")
                .unwrap()
        });
        static LIMIT: LazyLock<regex::Regex> = LazyLock::new(|| {
            regex::Regex::new(
                r"^Tolerance not reached: (\d+) control points are as many as the points of a section allow; the closest fit, (.+) control points, is farthest near x (\S+)\.$",
            )
            .unwrap()
        });
        static FITS_BACK: LazyLock<regex::Regex> = LazyLock::new(|| {
            regex::Regex::new(
                r"^Tolerance not reached in (\d+) fits; the closest fit, (.+) control points, runs back on itself by (\S+) near x (\S+)\.$",
            )
            .unwrap()
        });
        static LIMIT_BACK: LazyLock<regex::Regex> = LazyLock::new(|| {
            regex::Regex::new(
                r"^Tolerance not reached: (\d+) control points are as many as the points of a section allow; the closest fit, (.+) control points, runs back on itself by (\S+) near x (\S+)\.$",
            )
            .unwrap()
        });
        if stored == bspline_varpro::STOPPED {
            return Some(SearchEnd::Stopped);
        }
        if let Some(tolerance) = stored.strip_prefix("Within tolerance ").and_then(|t| t.strip_suffix('.')) {
            return Some(SearchEnd::Within { tolerance: tolerance.to_string() });
        }
        let parts = |c: regex::Captures| (c[1].parse::<usize>().ok(), c[2].to_string(), c[3].to_string(), None);
        let back = |c: regex::Captures| (c[1].parse::<usize>().ok(), c[2].to_string(), c[4].to_string(), Some(c[3].to_string()));
        if let Some((Some(fits), counts, x, back)) = FITS.captures(stored).map(parts).or_else(|| FITS_BACK.captures(stored).map(back)) {
            return Some(SearchEnd::FitsUsed { fits, counts, x, back });
        }
        if let Some((Some(limit), counts, x, back)) = LIMIT.captures(stored).map(parts).or_else(|| LIMIT_BACK.captures(stored).map(back)) {
            return Some(SearchEnd::AtLimit { limit, counts, x, back });
        }
        Self::parse_library(stored)
    }

    /// What the fitting library's search wrote, read as [`Self::parse`]
    /// reads the application's.
    fn parse_library(stored: &str) -> Option<SearchEnd> {
        use std::sync::LazyLock;
        static HELD: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"^section (\d+): (\d+) of at most (\d+)$").unwrap());
        match stored {
            "Tolerance not reached: no knot span can be refined further." => return Some(SearchEnd::NoRefinement),
            "Tolerance not reached within max_iterations." => return Some(SearchEnd::Rounds),
            _ => {}
        }
        if let Some(spacing) = stored
            .strip_prefix("Tolerance not reached: the worst knot spans are as narrow as the knot spacing ")
            .and_then(|r| r.strip_suffix(" allows."))
        {
            return Some(SearchEnd::KnotSpacing { spacing: spacing.to_string() });
        }
        let held = stored
            .strip_prefix("Tolerance not reached: the next refinement takes more control points than the limit allows (")
            .and_then(|r| r.strip_suffix(")."))?;
        let section = |text: &str| {
            let c = HELD.captures(text)?;
            Some((c[1].parse().ok()?, c[2].parse().ok()?, c[3].parse().ok()?))
        };
        let sections = held.split("; ").map(section).collect::<Option<Vec<_>>>()?;
        Some(SearchEnd::Refinement { sections })
    }

    /// Whether the closest fit of a search that met no tolerance misses by
    /// running back on itself, farther than it deviates.
    pub fn runs_back(&self) -> bool {
        matches!(self, SearchEnd::FitsUsed { back: Some(_), .. } | SearchEnd::AtLimit { back: Some(_), .. })
    }

    /// What stopped a search that did not meet its tolerance, as a
    /// sentence ("The search stopped after 200 fits.", "11 control points
    /// are as many as the points of a section allow."); `None` otherwise.
    pub fn reason(&self) -> Option<String> {
        Some(match self {
            SearchEnd::FitsUsed { fits, .. } => crate::i18n::tf("core-search-reason-fits", &[("fits", (*fits).into())]),
            SearchEnd::AtLimit { limit, .. } => crate::i18n::tf("core-search-reason-limit", &[("limit", (*limit).into())]),
            SearchEnd::Refinement { sections } => {
                crate::i18n::tf("core-search-reason-refinement", &[("sections", Self::held(sections).into())])
            }
            SearchEnd::KnotSpacing { spacing } => {
                crate::i18n::tf("core-search-reason-knot-spacing", &[("spacing", spacing.as_str().into())])
            }
            SearchEnd::NoRefinement => crate::i18n::t("core-search-reason-no-refinement"),
            SearchEnd::Rounds => crate::i18n::t("core-search-reason-rounds"),
            SearchEnd::Stopped | SearchEnd::Within { .. } => return None,
        })
    }
}

/// A search's stored message ([`SearchOutcome::message`]) in the active
/// language; one it cannot read, as it is.
pub fn search_message(stored: &str) -> String {
    SearchEnd::parse(stored).map_or_else(|| stored.to_string(), |end| end.message())
}

/// An airfoil's sections as an optimizer fits them: the continuity of
/// every junction, the points of every section and the control points it
/// gets.
///
/// A junction at a corner of the data is G0; the others have the
/// continuity of the layout junction they are. An inserted junction's point
/// ends one section and starts the next, as a shared point does: a fit with
/// fixed junctions passes through it, and one with fitted junctions fits it
/// as it fits the airfoil's points, which holds the junction between the
/// two points it is inserted between. (Left out, a fitted junction of a
/// symmetric outline has optima either side of the axis, and the order of
/// the points picks one: NACA 0012 without its nose point, G3 with 7, 9 or
/// 10 control points 1.8e-1, 5.5e-2 and 3.2e-2 off its mirror image (with
/// the point 7.9e-12, 7.5e-6 and 7.2e-10), a Bezier curve of degree 6 to 15
/// 3.3e-3 to 1.8e-1 off (with the point 7.1e-7 at most).) It is not the
/// airfoil's: the run's error, the report and a search's deviations leave
/// it out, as they do the points added to a short section, but the fit
/// minimises it with them. A section that ends at a
/// corner is as long as the data make it, so its control points follow its
/// points: the configured count, but no more than its points determine
/// (one fewer than it has) and no fewer than its end conditions need. Where
/// even those are more than its points determine, it is fitted to its
/// points and more on the smoothest curve through them
/// ([`smoothest_through`]), so no control point is left to a penalty. The
/// other sections get the configured count, as without corners.
pub(crate) struct Chain {
    /// The points each section is fitted to.
    pub sections: Vec<Vec<Vec2>>,
    /// Continuity of every junction (as a fixed one).
    pub junctions: Vec<Junction>,
    /// Fewest control points of every section, for its end conditions.
    pub need: Vec<usize>,
    /// For a section at a corner: the most control points its points
    /// determine (at least its `need`).
    most: Vec<Option<usize>>,
    /// Which points of the chain (a junction point once) are the airfoil's.
    own: Vec<bool>,
    /// The chord of the airfoil, which lengths are given in.
    pub frame: crate::geometry::ChordFrame,
}

/// The continuity a fit with these settings gives each junction of an
/// outline cut at `seams`: `G2`, `C0`, ... It is what the curve has, so the
/// labels a run shows are those it was fitted with, and [`Chain`] joins its
/// sections by it.
///
/// VarPro joins each junction as set for the layout junction it is, and a
/// corner with G0 (C0 with parametric continuity)
/// ([`SplineConfig::seam_specs`]). Direct LSQ joins every junction alike,
/// parametrically, with the order of the continuity set: C0 on a corner,
/// else `C{order}`.
pub fn fitted_junctions(config: &SplineConfig, options: &OptimizationConfig, seams: &[Seam]) -> Vec<String> {
    match options.optimizer {
        OptimizerType::VarPro => config.seam_specs(seams),
        OptimizerType::DirectLsq => seams.iter().map(|seam| format!("C{}", if seam.corner { 0 } else { config.continuity.order() })).collect(),
    }
}

/// The continuity set for a fit with these settings, as its label, corners
/// aside: [`SplineConfig::continuity_set`], and of Direct LSQ, which joins
/// every junction parametrically with the one order set, `C{order}`
/// whatever type or list the settings hold.
pub fn continuity_set(config: &SplineConfig, options: &OptimizationConfig) -> String {
    match options.optimizer {
        OptimizerType::VarPro => config.continuity_set(),
        OptimizerType::DirectLsq => format!("C{}", config.continuity.order()),
    }
}

impl Chain {
    pub fn new(config: &SplineConfig, options: &OptimizationConfig, airfoil: &AirfoilData) -> Result<Self> {
        if options.optimizer == OptimizerType::VarPro {
            // The settings name the junctions of a layout: the airfoil's.
            let layout = config.junction_specs().len();
            if layout + 1 != airfoil.split.sections {
                bail!(
                    "{}",
                    crate::i18n::tf(
                        "core-chain-continuity-entries",
                        &[
                            ("expected", crate::formatting::whole(airfoil.split.sections.saturating_sub(1) as u64)),
                            ("got", crate::formatting::whole(layout as u64))
                        ]
                    )
                );
            }
        }
        // Joined as the labels say, read from the same text, so that a
        // run's labels and its fit cannot disagree.
        let junctions: Vec<Junction> = fitted_junctions(config, options, &airfoil.seams).iter().map(|s| s.parse::<Junction>()).collect::<Result<_>>()?;
        let need = minimum_control_points(&junctions.iter().map(|j| j.order).collect::<Vec<_>>(), config.degree);
        let at_corner = airfoil.at_corner();
        // Joined at an inserted junction's point as at a shared one.
        let joined = airfoil.joined_sections();
        let most: Vec<Option<usize>> = (0..need.len()).map(|i| at_corner[i].then(|| need[i].max(joined[i].len().saturating_sub(1)))).collect();
        let sections: Vec<Vec<Vec2>> =
            joined.iter().enumerate().map(|(i, points)| if at_corner[i] { smoothest_through(points, need[i] + 1) } else { points.clone() }).collect();
        // The airfoil's points among them, in the chain's order.
        let shared = shared_junctions(&sections);
        let mut own = Vec::new();
        for (i, (fitted, points)) in sections.iter().zip(&airfoil.sections).enumerate() {
            let mut given = points.iter().peekable();
            let flags: Vec<bool> = fitted.iter().map(|p| given.next_if(|q| *q == p).is_some()).collect();
            own.extend_from_slice(if i > 0 && shared[i - 1] { &flags[1..] } else { &flags });
        }
        Ok(Chain { sections, junctions, need, most, own, frame: airfoil.chord_frame() })
    }

    /// Control points of every section for a configured count.
    pub fn counts(&self, count: usize) -> Vec<usize> {
        self.need.iter().zip(&self.most).map(|(&need, most)| most.map_or(count, |most| count.clamp(need, most))).collect()
    }

    /// The fewest control points a count can be: what the end conditions of
    /// every section allow.
    pub fn fewest(&self) -> usize {
        self.need.iter().copied().max().unwrap_or(2)
    }

    /// The largest count worth fitting: one fewer than the points of the
    /// smallest section that takes the count as it is; of sections at
    /// corners alone, the most any of them takes.
    pub fn most(&self) -> usize {
        let plain = self.sections.iter().zip(&self.most).filter(|(_, most)| most.is_none()).map(|(s, _)| s.len() - 1).min();
        plain.or_else(|| self.most.iter().flatten().copied().max()).unwrap_or(0).max(self.fewest())
    }

    /// The first section that takes the count as it is and has too few
    /// points for its end conditions: its index, points and need.
    pub fn too_short(&self) -> Option<(usize, usize, usize)> {
        (0..self.need.len()).find(|&i| self.most[i].is_none() && self.need[i] > self.sections[i].len() - 1).map(|i| (i, self.sections[i].len(), self.need[i]))
    }

    /// The airfoil's own points of the chain, in order.
    pub fn own<T: Copy>(&self, chain: &[T]) -> Vec<T> {
        chain.iter().zip(&self.own).filter(|(_, own)| **own).map(|(v, _)| *v).collect()
    }

    /// The RMS distance of the airfoil's own points to their curve points:
    /// `fitted` (the fit's own figure, exactly) when no points were added,
    /// else from the squared distance of every point of the chain.
    pub fn rms(&self, fitted: f64, squared: impl FnOnce() -> Vec<f64>) -> f64 {
        if self.own.iter().all(|own| *own) {
            return fitted;
        }
        let mine = self.own(&squared());
        (mine.iter().sum::<f64>() / mine.len() as f64).sqrt()
    }

    /// Where the chain has points that are not the airfoil's (added to a
    /// short section, or an inserted junction's): its data, a junction
    /// point once, and which of them are the airfoil's.
    pub fn added(&self) -> Option<(Vec<Vec2>, Vec<bool>)> {
        (!self.own.iter().all(|own| *own)).then(|| (bspline_varpro::chain::chain_data(&self.sections), self.own.clone()))
    }
}

/// Fits the airfoil's sections with the configured method. An error is
/// said in the active language, the fitting library's too
/// ([`crate::said::library`]). Settings the project file refuses
/// ([`SplineConfig::validated`], [`OptimizationConfig::validated`]) are
/// not fitted, also where the airfoil would let them be (a junction on a
/// corner is joined with G0 whatever its continuity): no save could write
/// their run.
pub fn run_optimization(
    config: &SplineConfig,
    options: &OptimizationConfig,
    airfoil: &AirfoilData,
    monitor: &mut dyn Monitor,
) -> Result<RawResult> {
    config.clone().validated()?;
    options.clone().validated()?;
    // A tolerance search for Bezier sections has a chain for every degree.
    if config.bezier && options.optimizer == OptimizerType::VarPro && options.tolerance.is_some() {
        return varpro::bezier_search(config, options, airfoil, monitor).map_err(crate::said::library_error);
    }
    let chain = Chain::new(config, options, airfoil).map_err(crate::said::library_error)?;
    match options.optimizer {
        OptimizerType::VarPro => varpro::fit(config, options, &chain, monitor),
        OptimizerType::DirectLsq => direct_lsq::fit(config, options, &chain, monitor),
    }
    .map_err(crate::said::library_error)
}

/// The control points every section of `airfoil` gets in a fixed-count fit
/// of `config`, before it runs: the configured count, a section at a corner
/// what its points determine of it ([`Chain`]).
pub fn fitted_counts(config: &SplineConfig, options: &OptimizationConfig, airfoil: &AirfoilData) -> Result<Vec<usize>> {
    Ok(Chain::new(config, options, airfoil).map_err(crate::said::library_error)?.counts(config.num_control_points))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::geometry::Place;
    use crate::models::ContinuityMode;
    use bspline_varpro::airfoil::Naca4;

    pub fn naca2412() -> AirfoilData {
        let points: Vec<Vec2> =
            Naca4::new("2412", true).unwrap().points(81).iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect();
        AirfoilData::new(points, 2, "naca2412", "NACA 2412", 6).unwrap()
    }

    /// The settings of the reference fits (specification 21, item 11):
    /// the defaults, at the G3 and the 25 control points a section they were
    /// measured at.
    pub fn reference_config() -> SplineConfig {
        SplineConfig { num_control_points: 25, geometric_continuity: true, ..SplineConfig::default() }
    }

    /// Evaluations of the reference G3 fit (specification 21, item 11: 33
    /// in Python, whose junctions were written from one section's side; 31
    /// while the junction point's parameter was an unknown).
    pub const REFERENCE_EVALUATIONS: usize = 32;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-3 * b.abs()
    }

    /// How far the curve's direction turns at every junction, in degrees.
    fn tangent_breaks(sections: &[Vec<Vec2>]) -> Vec<f64> {
        sections
            .windows(2)
            .map(|w| {
                let (u, v) = (w[0][w[0].len() - 1] - w[0][w[0].len() - 2], w[1][1] - w[1][0]);
                (u.x * v.y - u.y * v.x).atan2(u.dot(&v)).abs().to_degrees()
            })
            .collect()
    }

    /// Cut at every corner of the points, as an airfoil of a project
    /// written before only the nose was cut at: the fit joins whatever
    /// corners an airfoil is cut at.
    fn cut(points: Vec<Vec2>, config: &SplineConfig) -> AirfoilData {
        if config.split_at_corners {
            crate::geometry::tests::cut_at_every_corner(points, config.split(), "", "")
        } else {
            AirfoilData::new(points, config.split(), "", "", 5).unwrap()
        }
    }

    fn counts(r: &RawResult) -> Vec<usize> {
        r.section_control_points.iter().map(Vec::len).collect()
    }

    /// A corner of the data is joined with G0 and nothing else is: the
    /// round nose of Saratov keeps the continuity of the settings, its
    /// ridge gets its corner. The sections at the ridge take the control
    /// points their points determine.
    #[test]
    fn corners_are_g0_and_nothing_else_is() {
        use crate::geometry::tests::saratov;
        let config = SplineConfig { num_control_points: 8, geometric_continuity: true, ..Default::default() };
        let airfoil = cut(saratov(), &config);
        assert_eq!(airfoil.section_sizes(), "[15, 9, 7]");
        let options = OptimizationConfig::default();
        let chain = Chain::new(&config, &options, &airfoil).unwrap();
        assert_eq!(chain.junctions.iter().map(|j| j.label()).collect::<Vec<_>>(), ["G3", "G0"]);
        let r = run_optimization(&config, &options, &airfoil, &mut Unmonitored).unwrap();
        assert!(r.success, "{}", r.message);
        assert_eq!(counts(&r), [8, 8, 6]);
        let breaks = tangent_breaks(&r.section_control_points);
        // The data turn 23 degrees at the ridge.
        assert!(breaks[0] < 1e-6 && (18.0..28.0).contains(&breaks[1]), "{breaks:?}");
        // Without the corner the ridge is rounded: no break anywhere, and
        // the points farther from the curve.
        let plain = SplineConfig { split_at_corners: false, ..config.clone() };
        let rounded = run_optimization(&plain, &options, &cut(saratov(), &plain), &mut Unmonitored).unwrap();
        assert_eq!(counts(&rounded), [8, 8]);
        assert!(tangent_breaks(&rounded.section_control_points)[0] < 1e-6 && rounded.rms_error > 1.2 * r.rms_error, "{} {}", rounded.rms_error, r.rms_error);
        // Direct LSQ: the same junctions, parametric. Its curve is free to
        // break at the ridge (how far, its fixed parameters leave open on
        // so few points) and is nearer the points for it.
        let lsq = OptimizationConfig { optimizer: OptimizerType::DirectLsq, ..options.clone() };
        let chain = Chain::new(&config, &lsq, &airfoil).unwrap();
        assert_eq!(chain.junctions.iter().map(|j| j.label()).collect::<Vec<_>>(), ["C3", "C0"]);
        let d = run_optimization(&config, &lsq, &airfoil, &mut Unmonitored).unwrap();
        let breaks = tangent_breaks(&d.section_control_points);
        assert_eq!(counts(&d), [8, 8, 6]);
        assert!(breaks[0] < 1e-6 && breaks[1] > 10.0, "{breaks:?}");
        let rounded = run_optimization(&plain, &lsq, &cut(saratov(), &plain), &mut Unmonitored).unwrap();
        assert!(tangent_breaks(&rounded.section_control_points)[0] < 1e-6 && rounded.rms_error > 1.5 * d.rms_error, "{} {}", rounded.rms_error, d.rms_error);
        // The continuity of each junction of the layout stays its own: with
        // four sections the third junction is the ridge.
        let four = SplineConfig { num_sections: 4, junction_continuity: vec!["G2".into(), "G3".into(), "G1".into()], ..config.clone() };
        let chain = Chain::new(&four, &options, &cut(saratov(), &four)).unwrap();
        assert_eq!(chain.junctions.iter().map(|j| j.label()).collect::<Vec<_>>(), ["G2", "G3", "G0"]);
        // An airfoil cut for other settings is not fitted as if it were.
        let three = SplineConfig { num_sections: 3, ..config.clone() };
        assert_eq!(run_optimization(&three, &options, &airfoil, &mut Unmonitored).unwrap_err().0, "Expected 1 continuity entries, got 2.");
    }

    /// Settings the project file refuses are not fitted, also where the
    /// airfoil would let them be: two sections at C3 need degree 3, and at
    /// a sharp nose, which is joined with G0, degree 2 is refused all the
    /// same, by either method. Fit settings it refuses are not fitted
    /// either.
    #[test]
    fn settings_the_project_file_refuses_are_not_fitted() {
        use crate::geometry::tests::wedge;
        let config = SplineConfig { degree: 2, num_control_points: 10, ..SplineConfig::default() };
        let airfoil = AirfoilData::new(wedge(0.005, None), config.split(), "", "", 5).unwrap();
        assert!(airfoil.seams[0].corner, "the nose is a corner, joined with G0");
        let three = SplineConfig { degree: 3, ..config.clone() };
        let lsq = OptimizationConfig { optimizer: OptimizerType::DirectLsq, ..Default::default() };
        for options in [OptimizationConfig::default(), lsq] {
            let refused = run_optimization(&config, &options, &airfoil, &mut Unmonitored).unwrap_err().0;
            assert_eq!(refused, "C3 continuity requires degree >= 3, got 2", "{}", options.optimizer);
            assert!(run_optimization(&three, &options, &airfoil, &mut Unmonitored).is_ok(), "{}", options.optimizer);
        }
        let wide = OptimizationConfig { min_knot_gap: 0.6, ..Default::default() };
        let refused = run_optimization(&three, &wide, &airfoil, &mut Unmonitored).unwrap_err().0;
        assert_eq!(refused, OptimizationConfig { min_knot_gap: 0.6, ..Default::default() }.validated().unwrap_err().0);
    }

    /// The continuity a run is labelled with is the one its chain joins its
    /// sections with, by either method, with corners and without: VarPro
    /// as set, G0 on a corner; Direct LSQ parametric, C0 on a corner. The
    /// junctions are those the chain had before it read the labels, so
    /// fits are what they were.
    #[test]
    fn fitted_junctions_match_the_chain() {
        use crate::geometry::tests::{diamond, saratov, wedge};
        use crate::geometry::Split;
        let labels = |chain: &Chain| chain.junctions.iter().map(|j| j.label()).collect::<Vec<_>>();
        let list = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let g3 = SplineConfig { geometric_continuity: true, ..SplineConfig::default() };
        let c2 = SplineConfig { continuity: ContinuityMode::G2, geometric_continuity: false, ..g3.clone() };
        let four = SplineConfig { num_sections: 4, junction_continuity: list(&["G2", "C3", "G1"]), ..g3.clone() };
        let plain = |c: &SplineConfig| SplineConfig { split_at_corners: false, ..c.clone() };
        let lsq = OptimizationConfig { optimizer: OptimizerType::DirectLsq, ..Default::default() };
        let varpro = OptimizationConfig::default();
        // (settings, outline, the junctions fitted by VarPro, by Direct LSQ)
        let cases: Vec<(SplineConfig, AirfoilData, Vec<String>, Vec<String>)> = vec![
            // A round nose: no corner.
            (g3.clone(), naca2412(), list(&["G3"]), list(&["C3"])),
            (c2.clone(), naca2412(), list(&["C2"]), list(&["C2"])),
            // A sharp nose under two sections: a corner, unless corners are
            // left alone.
            (g3.clone(), AirfoilData::new(wedge(0.005, None), g3.split(), "", "", 5).unwrap(), list(&["G0"]), list(&["C0"])),
            (c2.clone(), AirfoilData::new(wedge(0.005, None), c2.split(), "", "", 5).unwrap(), list(&["C0"]), list(&["C0"])),
            (plain(&g3), AirfoilData::new(wedge(0.005, None), plain(&g3).split(), "", "", 5).unwrap(), list(&["G3"]), list(&["C3"])),
            // Four sections of a diamond, a corner at every junction; and
            // of a sharp nose, the nose alone.
            (four.clone(), AirfoilData::new(diamond(), four.split(), "", "", 5).unwrap(), list(&["G0", "G0", "G0"]), list(&["C0", "C0", "C0"])),
            (four.clone(), AirfoilData::new(wedge(0.005, None), four.split(), "", "", 5).unwrap(), list(&["G2", "G0", "G1"]), list(&["C3", "C0", "C3"])),
            // Cut at every corner, as projects written before: the ridge
            // beside the layout's junction.
            (g3.clone(), crate::geometry::tests::cut_at_every_corner(saratov(), Split::at_corners(2, 0), "", ""), list(&["G3", "G0"]), list(&["C3", "C0"])),
        ];
        for (config, airfoil, by_varpro, by_lsq) in cases {
            for (options, expected) in [(&varpro, by_varpro), (&lsq, by_lsq)] {
                let fitted = fitted_junctions(&config, options, &airfoil.seams);
                let chain = Chain::new(&config, options, &airfoil).unwrap();
                assert_eq!((&fitted, &labels(&chain)), (&expected, &expected), "{} {config:?}", options.optimizer);
                // As the chain joined them before it read them from the labels.
                let before: Vec<Junction> = match options.optimizer {
                    OptimizerType::VarPro => config.seam_specs(&airfoil.seams).iter().map(|s| s.parse().unwrap()).collect(),
                    OptimizerType::DirectLsq => {
                        airfoil.seams.iter().map(|s| Junction::new(if s.corner { 0 } else { config.continuity.order() }, false, true).unwrap()).collect()
                    }
                };
                assert_eq!(chain.junctions, before, "{} {config:?}", options.optimizer);
            }
        }
    }

    /// A section of very few points between two corners is fitted to its
    /// own points, by either method, and meets its neighbours at a corner.
    /// Its bending is weighed like that of any other part of the curve: the
    /// default smoothing flattens the face's bulge of 2e-4 (a curvature of
    /// about 25, over 0.008) by 5.2e-5 at its middle point, where no
    /// smoothing passes that point within 2e-6. (While the weight was scaled
    /// per section by a property of its knots, so short a section was all
    /// but exempt: 1.1e-6.) With smoothing (or with the parameters fixed,
    /// as Direct LSQ has them) its control points stay on the face they
    /// describe. Without smoothing, VarPro's seven points do not decide the
    /// six control points: with their parameters free they tell the curve
    /// ten numbers, against eight free coordinates and five parameters, and
    /// the fit leaves the face to meet the added points closer (RMS 2.8e-10
    /// in 46 evaluations). Its curve then runs 5.1e-4 past each corner (to
    /// |y| = 4.5e-3, 13 % of the face's half-height beyond it), turns back,
    /// and reaches 3.5e-5 into the airfoil; the tangent breaks at the
    /// corners are 99.3 degrees, not 80.5. Nothing asks a fit without
    /// smoothing to keep to a face its points do not determine. It kept to
    /// the face while every section's parameters shared one normalization
    /// with the 250 points beside it, which held the face's parameters near
    /// their start for 2678 evaluations.
    #[test]
    fn a_few_points_between_corners_decide_their_section() {
        use crate::geometry::tests::cut_nose;
        let config = SplineConfig { num_control_points: 10, ..Default::default() };
        let airfoil = cut(cut_nose(), &config);
        assert_eq!(airfoil.section_sizes(), "[126, 3, 126]");
        let face = &airfoil.sections[1];
        let default = OptimizationConfig::default().smoothing_weight;
        for (optimizer, smoothing_weight) in [(OptimizerType::VarPro, default), (OptimizerType::VarPro, 0.0), (OptimizerType::DirectLsq, 0.0)] {
            let options = OptimizationConfig { optimizer, smoothing_weight, ..Default::default() };
            let chain = Chain::new(&config, &options, &airfoil).unwrap();
            // Six control points need seven points: four more than the face has.
            assert_eq!((chain.sections[1].len(), chain.own.iter().filter(|own| !**own).count()), (7, 4));
            assert_eq!(chain.own(&bspline_varpro::chain::chain_data(&chain.sections)), airfoil.coordinates);
            let r = run_optimization(&config, &options, &airfoil, &mut Unmonitored).unwrap();
            assert_eq!(counts(&r), [10, 6, 10], "{optimizer} {smoothing_weight}");
            let control = &r.section_control_points[1];
            assert!((control[0] - face[0]).norm() < 1e-12 && (control[5] - face[2]).norm() < 1e-12, "{control:?}");
            let curve = crate::BSpline { degree: 5, knots: bspline_varpro::open_uniform_knots(5, 6).unwrap(), control_points: control.clone() };
            let middle = bspline_varpro::chain::chain_deviations(&face[1..2], std::slice::from_ref(&curve))[0];
            let bound = if optimizer == OptimizerType::VarPro && smoothing_weight > 0.0 { 1e-4 } else { 2e-6 };
            assert!(middle < bound, "{optimizer} {smoothing_weight}: {middle}");
            assert!(r.rms_error.is_finite() && r.rms_error < 1e-4, "{optimizer} {smoothing_weight}: {}", r.rms_error);
            // The sections meet at a corner, never folded back onto each other.
            let breaks = tangent_breaks(&r.section_control_points);
            assert!(breaks.iter().all(|b| (60.0..100.0).contains(b)), "{optimizer} {smoothing_weight}: {breaks:?}");
            if optimizer == OptimizerType::VarPro && smoothing_weight == 0.0 {
                continue;
            }
            // The face runs from corner to corner through its middle
            // point, never leaving the strip its three points span.
            let on_face: Vec<Vec2> = (0..=40).map(|i| curve.derivative(i as f64 / 40.0, 0)).collect();
            let within = |p: &Vec2| (-0.000201..=1e-9).contains(&p.x) && p.y.abs() <= 0.004 + 1e-9;
            assert!(on_face.iter().all(within), "{optimizer} {smoothing_weight}: {control:?}");
            assert!(on_face.windows(2).all(|w| w[1].y < w[0].y), "{optimizer} {smoothing_weight}: {control:?}");
        }
    }

    /// A search with corners: every fit is the single run of its count, in
    /// which a section at a corner takes what its points determine; the
    /// count goes as far as the points of the other sections allow.
    #[test]
    fn a_search_sizes_sections_at_corners_by_their_points() {
        use crate::geometry::tests::{saratov, wedge};
        let config = SplineConfig { num_control_points: 6, ..Default::default() };
        let airfoil = cut(saratov(), &config);
        let tolerance = OptimizationConfig { tolerance: Some(1e-9), ..Default::default() };
        let chain = Chain::new(&config, &tolerance, &airfoil).unwrap();
        assert_eq!((chain.fewest(), chain.most(), chain.too_short()), (6, 14, None));
        assert_eq!((chain.counts(6), chain.counts(9), chain.counts(14)), (vec![6, 6, 6], vec![9, 8, 6], vec![14, 8, 6]));
        // The tolerance is out of reach: the search fits every count.
        let r = run_optimization(&config, &tolerance, &airfoil, &mut Unmonitored).unwrap();
        let search = r.search.clone().unwrap();
        assert!(!search.met && search.fits == 9, "{} fits: {}", search.fits, search.message);
        assert!(search.message.starts_with("Tolerance not reached: 14 control points are as many as the points of a section allow"), "{}", search.message);
        // The closest fit's control points, each section's.
        let closest = crate::formatting::section_counts(&counts(&r));
        assert!(closest.contains(", ") && search.message.contains(&format!("; the closest fit, {closest} control points, is farthest near x ")), "{}", search.message);
        for fit in r.earlier.iter().chain([&r]) {
            let n = counts(fit).into_iter().max().unwrap();
            assert_eq!(counts(fit), chain.counts(n));
            let single = run_optimization(
                &SplineConfig { num_control_points: n, ..config.clone() },
                &OptimizationConfig { tolerance: None, ..tolerance.clone() },
                &airfoil,
                &mut Unmonitored,
            )
            .unwrap();
            assert_eq!(single.section_control_points, fit.section_control_points, "{n} control points");
            assert_eq!((single.error, single.evaluations), (fit.error, fit.evaluations));
        }
        // Both sections of a sharp nose end at its corner: each takes the
        // count up to its own points, the longer one further.
        let mut sharp = wedge(0.05, None);
        sharp.truncate(sharp.len() - 4);
        let airfoil = cut(sharp, &config);
        assert_eq!(airfoil.section_sizes(), "[21, 17]");
        let chain = Chain::new(&config, &tolerance, &airfoil).unwrap();
        assert_eq!((chain.fewest(), chain.most(), chain.counts(18)), (6, 20, vec![18, 16]));
        // What a fixed-count fit of a count gives each section, before it runs.
        let fixed = OptimizationConfig::default();
        assert_eq!(fitted_counts(&SplineConfig { num_control_points: 25, ..config.clone() }, &fixed, &airfoil).unwrap(), [20, 16]);
        assert_eq!(fitted_counts(&SplineConfig { num_control_points: 12, ..config.clone() }, &fixed, &airfoil).unwrap(), [12, 12]);
    }

    /// A tolerance search for Bezier sections raises and lowers the degree
    /// with the count: every fit has one control point more than its degree
    /// and no knot inside, and is the single Bezier fit of its degree. It
    /// ends on the lowest degree within the tolerance.
    #[test]
    fn a_bezier_search_takes_the_degree_with_the_count() {
        let airfoil = naca2412();
        let bezier = |degree: usize| SplineConfig { degree, num_control_points: degree + 1, bezier: true, ..Default::default() };
        let fixed = OptimizationConfig::default();
        let tolerance = OptimizationConfig { tolerance: Some(1e-4), ..fixed.clone() };
        // Up from a low degree, and down from a high one: the same end.
        let up = run_optimization(&bezier(5), &tolerance, &airfoil, &mut Unmonitored).unwrap();
        let down = run_optimization(&bezier(14), &tolerance, &airfoil, &mut Unmonitored).unwrap();
        let found = up.search.clone().unwrap();
        assert!(found.met && down.search.as_ref().unwrap().met, "{}", found.message);
        assert_eq!((found.count, up.degree), (down.search.as_ref().unwrap().count, down.degree));
        assert!(up.degree > 5 && up.degree < 14, "{}", up.degree);
        for search in [&up, &down] {
            let fits: Vec<&RawResult> = search.earlier.iter().chain([search]).collect();
            assert_eq!(fits.len(), search.search.as_ref().unwrap().fits);
            for fit in &fits {
                let n = fit.degree + 1;
                assert_eq!(counts(fit), [n, n], "degree {}", fit.degree);
                // Bezier: the knots of an open curve without a span between.
                let knots = fit.section_knots.as_ref().unwrap();
                assert!(knots.iter().all(|k| k.len() == 2 * n && k[..n].iter().all(|v| *v == 0.0) && k[n..].iter().all(|v| *v == 1.0)), "{knots:?}");
                let single = run_optimization(&bezier(fit.degree), &fixed, &airfoil, &mut Unmonitored).unwrap();
                assert_eq!((single.degree, &single.section_control_points), (fit.degree, &fit.section_control_points));
            }
            // A degree after the other (the result stands last, whenever it ran).
            let mut degrees: Vec<usize> = fits.iter().map(|f| f.degree).collect();
            degrees.sort();
            assert!(degrees.windows(2).all(|w| w[1] == w[0] + 1), "{degrees:?}");
        }
        // The lowest: one degree less is not within the tolerance.
        let below = up.earlier.iter().chain(&down.earlier).find(|f| f.degree + 1 == up.degree).expect("the degree below was tried");
        let deviation = |r: &RawResult| {
            let curves: Vec<crate::BSpline> = r
                .section_control_points
                .iter()
                .zip(r.section_knots.as_ref().unwrap())
                .map(|(c, k)| crate::BSpline { degree: r.degree, knots: k.clone(), control_points: c.clone() })
                .collect();
            bspline_varpro::chain::chain_deviations(&airfoil.coordinates, &curves).into_iter().fold(0.0, f64::max)
        };
        assert!(deviation(below) > 1e-4 && deviation(&up) <= 1e-4, "{} {}", deviation(below), deviation(&up));
        // Without a tolerance it is the fit its degree and count name.
        let plain = SplineConfig { bezier: false, ..bezier(8) };
        let (a, b) = (run_optimization(&bezier(8), &fixed, &airfoil, &mut Unmonitored).unwrap(), run_optimization(&plain, &fixed, &airfoil, &mut Unmonitored).unwrap());
        assert_eq!(a, b);
        // Bezier settings have the count of their degree.
        let wrong = SplineConfig { num_control_points: 12, ..bezier(8) };
        assert_eq!(wrong.validated().unwrap_err().0, "A Bezier curve of degree 8 has 9 control points, got 12");
        // A degree too low for the junction is not tried: G3 needs room.
        assert!(up.earlier.iter().chain([&up]).all(|f| f.degree >= 3));
    }

    /// Without corners in the data the setting changes nothing.
    #[test]
    fn airfoils_without_corners_are_fitted_as_before() {
        let with = SplineConfig::default();
        let without = SplineConfig { split_at_corners: false, ..with.clone() };
        assert!(with.split_at_corners);
        let (a, b) = (naca2412().resplit(with.split()).unwrap(), naca2412().resplit(without.split()).unwrap());
        assert_eq!((&a.sections, &a.junctions, &a.seams), (&b.sections, &b.junctions, &b.seams));
        for options in [OptimizationConfig::default(), OptimizationConfig { tolerance: Some(2e-5), ..Default::default() }] {
            let (x, y) = (run_optimization(&with, &options, &a, &mut Unmonitored).unwrap(), run_optimization(&without, &options, &b, &mut Unmonitored).unwrap());
            assert_eq!((&x.section_control_points, x.error, x.evaluations), (&y.section_control_points, y.error, y.evaluations));
        }
    }

    /// A wedge with a flat bottom and a straight upper face, fitted with the
    /// default settings, has a straight section whose `dκ/ds` is rounding
    /// alone. Its report is measured in milliseconds: while the roughness
    /// halved its pieces towards an accuracy that rounding never reaches,
    /// to 10,000 halvings, it took about a second.
    #[test]
    fn the_report_of_a_straight_section_is_measured_in_milliseconds() {
        let r6 = |v: f64| (v * 1e6).round() / 1e6;
        let mut points: Vec<Vec2> = (0..=20).map(|i| 1.0 - i as f64 / 20.0).map(|x| Vec2::new(r6(x), r6(0.1 * x))).collect();
        points.extend((1..=20).map(|i| Vec2::new(r6(i as f64 / 20.0), 0.0)));
        let config = SplineConfig::default();
        let airfoil = cut(points, &config);
        let fit = run_optimization(&config, &OptimizationConfig::default(), &airfoil, &mut Unmonitored).unwrap().fit_result(0.0).unwrap();
        let measure = || crate::analysis::fit_report(&airfoil.sections, &fit, Some(airfoil.precision), None);
        let report = measure();
        // The shortest of three, as another program can hold one up.
        let took = (0..3)
            .map(|_| {
                let started = web_time::Instant::now();
                measure();
                started.elapsed().as_secs_f64()
            })
            .fold(f64::INFINITY, f64::min);
        let roughness = report.fairness.as_ref().unwrap().roughness;
        assert!(took < 0.25 && roughness < 1e-15, "{took} s, roughness {roughness:e}");
    }

    /// A geometric junction at a round nose is smooth, also at a small count,
    /// where a corner in almost no length would lower the error: the curve
    /// turns by less than a degree within 1e-6 of the chord either side of it.
    /// (With unbounded shifts the G2 fit turned by 23.6 degrees there, met
    /// its conditions and converged.)
    #[test]
    fn a_geometric_junction_turns_no_corner_at_a_round_nose() {
        let parsed = crate::io::parse_airfoil_text(include_str!("../../tests/fixtures/e325-uiuc.dat"), Some("e325-uiuc.dat")).unwrap();
        for order in [ContinuityMode::G2, ContinuityMode::G3] {
            let config = SplineConfig { num_control_points: 10, num_sections: 2, degree: 5, geometric_continuity: true, continuity: order, ..Default::default() };
            let airfoil = cut(parsed.coords.clone(), &config);
            let raw = run_optimization(&config, &OptimizationConfig::default(), &airfoil, &mut Unmonitored).unwrap();
            assert!(raw.success, "{}", raw.message);
            let fit = raw.fit_result(0.0, false).unwrap();
            let curves = fit.curves();
            let nose = curves[1].start();
            // The tangent where a curve is 1e-6 from the junction, bisected.
            let tangent = |curve: &crate::BSpline, end: f64| {
                let (mut near, mut far) = (end, 0.5);
                for _ in 0..100 {
                    let u = 0.5 * (near + far);
                    if (curve.point(u) - nose).norm() < 1e-6 { near = u } else { far = u }
                }
                curve.derivative(far, 1)
            };
            let (a, b) = (tangent(&curves[0], 1.0), tangent(&curves[1], 0.0));
            let turn = bspline_varpro::curve::cross(a, b).atan2(a.dot(&b)).abs().to_degrees();
            assert!(turn < 1.0, "{order:?}: {turn} degrees");
            assert!(fit.rms_error < 3e-5, "{order:?}: {}", fit.rms_error);
        }
    }

    /// The deviations of a fit are the distances to the nearest points of
    /// its curve: none is larger than the distance to the curve's point at
    /// the data point's own parameter, so their RMS is at most the fit's RMS
    /// error, and the largest is the one a dense sampling of the curve
    /// finds. One section of 15 control points on e850, and two of 26 with
    /// no smoothing on fx63145, whose curve shoots out far between two of
    /// its points, so fast that its samples there lie far apart: while only
    /// the nearest samples were refined, its RMS deviation was larger than
    /// its RMS error.
    #[test]
    fn the_rms_deviation_is_at_most_the_rms_error() {
        for (file, text, num_sections, num_control_points, smoothing_weight) in [
            ("e850-bf.dat", include_str!("../../tests/fixtures/e850-bf.dat"), 1, 15, OptimizationConfig::default().smoothing_weight),
            ("fx63145-bf.dat", include_str!("../../tests/fixtures/fx63145-bf.dat"), 2, 26, 0.0),
        ] {
            let parsed = crate::io::parse_airfoil_text(text, Some(file)).unwrap();
            let config = SplineConfig { num_sections, num_control_points, ..Default::default() };
            let airfoil = cut(parsed.coords.clone(), &config);
            let options = OptimizationConfig { smoothing_weight, ..Default::default() };
            let fit = run_optimization(&config, &options, &airfoil, &mut Unmonitored).unwrap().fit_result(0.0).unwrap();
            let report = crate::analysis::fit_report(&airfoil.sections, &fit, Some(airfoil.precision), None);
            assert!(report.rms_deviation <= fit.rms_error * (1.0 + 1e-6), "{file}: {:e} beside {:e}", report.rms_deviation, fit.rms_error);
            let dense: Vec<Vec2> = fit.curves().iter().flat_map(|c| (0..=200_000).map(|k| c.point(k as f64 / 200_000.0)).collect::<Vec<_>>()).collect();
            let nearest = |q: &Vec2| dense.iter().map(|p| (p - q).norm()).fold(f64::INFINITY, f64::min);
            let chord = crate::geometry::ChordFrame::of(&airfoil.coordinates).length;
            let largest = airfoil.coordinates.iter().map(nearest).fold(0.0, f64::max) / chord;
            assert!((report.max_deviation - largest).abs() <= 1e-2 * largest, "{file}: {:e} against {largest:e}", report.max_deviation);
        }
    }

    /// A default fit of e472 (two sections of 10 control points, degree 5,
    /// C3) folds a stretch of its lower side between two points and still
    /// converges within 1.4e-3 of every point: its curve runs back on
    /// itself, which the distances at the points do not show. That is
    /// found, at the points between which it happens. A tolerance search
    /// refuses such a fit where it runs back by more than the tolerance, and
    /// goes down from it while the deviations keep within the tolerance, as
    /// fewer control points are the remedy: at twice the fit's largest
    /// deviation it ends on 6, as before fits were judged by their run-back,
    /// not on 11. A default fit of NACA 2412 runs forward throughout.
    #[test]
    fn a_fit_that_runs_back_by_more_than_the_tolerance_is_found_and_refused() {
        let parsed = crate::io::parse_airfoil_text(include_str!("../../tests/fixtures/e472-uiuc.dat"), Some("e472-uiuc.dat")).unwrap();
        let config = SplineConfig::default();
        let airfoil = cut(parsed.coords.clone(), &config);
        let fixed = OptimizationConfig::default();
        let raw = run_optimization(&config, &fixed, &airfoil, &mut Unmonitored).unwrap();
        assert!(raw.success, "{}", raw.message);
        let fit = raw.fit_result(0.0).unwrap();
        let curves = fit.curves();
        let report = crate::analysis::fit_report(&airfoil.sections, &fit, Some(airfoil.precision), None);
        let (point, back) = crate::analysis::run_back(&airfoil.coordinates, &curves).expect("it runs back");
        // The curve itself, sampled finely between the feet of those two
        // points: it moves against the chord between them by as much.
        let (a, b) = (airfoil.coordinates[point], airfoil.coordinates[point + 1]);
        let feet = crate::analysis::foot_points(&[a, b], &curves);
        assert_eq!(feet.curve[0], feet.curve[1], "on one section");
        let curve = &curves[feet.curve[0]];
        let (ua, ub) = (feet.parameter[0].min(feet.parameter[1]), feet.parameter[0].max(feet.parameter[1]));
        let along = (curve.point(ub) - curve.point(ua)).normalize();
        let (mut reached, mut fine) = (f64::NEG_INFINITY, 0.0f64);
        for k in 0..=100_000 {
            let x = (curve.point(ua + (ub - ua) * k as f64 / 100_000.0) - curve.point(ua)).dot(&along);
            reached = reached.max(x);
            fine = fine.max(reached - x);
        }
        let chord = crate::geometry::ChordFrame::of(&airfoil.coordinates).length;
        assert!(back > 1e-2 && (back - fine / chord).abs() <= 1e-3 * back, "{back} against {}", fine / chord);
        assert!(report.max_deviation < 1.4e-3, "{}", report.max_deviation);
        // Searches from 10 with tolerances its deviation keeps within: the
        // fold refuses the fit, and the searches end on fits that run back
        // by no more than the tolerance, below 10 where a fit there meets it.
        for (factor, ends_on) in [(2.0, 6), (1.01, 11)] {
            let tolerance = factor * report.max_deviation;
            let search = OptimizationConfig { tolerance: Some(tolerance), ..fixed.clone() };
            let found = run_optimization(&config, &search, &airfoil, &mut Unmonitored).unwrap();
            let outcome = found.search.clone().unwrap();
            let counts: Vec<usize> = found.earlier.iter().map(|f| f.section_control_points[0].len()).collect();
            let ended = crate::analysis::run_back(&airfoil.coordinates, &found.fit_result(0.0).unwrap().curves());
            assert!(outcome.count != 10 && counts.first() == Some(&10), "{factor}: {} {counts:?}", outcome.message);
            assert!(!outcome.met || ended.is_none_or(|(_, back)| back <= tolerance), "{factor}: {ended:?}");
            assert!(outcome.met && outcome.count == ends_on, "{factor}: {} {}", outcome.count, outcome.message);
        }
        // NACA 2412, the same settings: no fold.
        let naca = naca2412();
        let plain = run_optimization(&config, &fixed, &naca, &mut Unmonitored).unwrap().fit_result(0.0).unwrap();
        assert_eq!(crate::analysis::run_back(&naca.coordinates, &plain.curves()), None);
    }

    /// Beside a thin trailing edge, or in a thin section, a point's nearest
    /// point of the curve can lie on the other surface. The stretch between
    /// two neighbouring points is still the one between them along the
    /// chain, never round the nose: the default fits of these airfoils run
    /// forward, and no fit of a tolerance search from 10 control points, at
    /// twice the default fit's largest deviation, runs back, so the search
    /// ends where the deviations alone end it. Measured between the nearest
    /// points in the chain's order, they ran back by 0.75 to 0.999 of the
    /// chord, and the searches took 15, 19 and 41 control points.
    #[test]
    fn a_point_nearer_the_other_surface_folds_no_fit() {
        for (file, text, count) in [
            ("NACA63-209-bf.dat", include_str!("../../tests/fixtures/NACA63-209-bf.dat"), 8),
            ("mh50-tf.dat", include_str!("../../tests/fixtures/mh50-tf.dat"), 10),
            ("E378-nasg.dat", include_str!("../../tests/fixtures/E378-nasg.dat"), 7),
        ] {
            let parsed = crate::io::parse_airfoil_text(text, Some(file)).unwrap();
            let config = SplineConfig::default();
            let airfoil = cut(parsed.coords.clone(), &config);
            let fixed = OptimizationConfig::default();
            let fit = run_optimization(&config, &fixed, &airfoil, &mut Unmonitored).unwrap().fit_result(0.0).unwrap();
            assert_eq!(crate::analysis::run_back(&airfoil.coordinates, &fit.curves()), None, "{file}");
            let report = crate::analysis::fit_report(&airfoil.sections, &fit, Some(airfoil.precision), None);
            let search = OptimizationConfig { tolerance: Some(2.0 * report.max_deviation), ..fixed.clone() };
            let found = run_optimization(&config, &search, &airfoil, &mut Unmonitored).unwrap();
            let outcome = found.search.clone().unwrap();
            for one in found.earlier.iter().chain([&found]) {
                let curves = one.fit_result(0.0).unwrap().curves();
                assert_eq!(crate::analysis::run_back(&airfoil.coordinates, &curves), None, "{file}");
            }
            assert!(outcome.met && outcome.count == count, "{file}: {} {}", outcome.count, outcome.message);
        }
    }

    /// Every fit of a tolerance search is the fixed-count run of its count,
    /// so double-clicking it reproduces it; the search ends on the fewest
    /// that meet the tolerance, going up from below and down from above.
    #[test]
    fn a_search_is_a_series_of_single_runs() {
        let airfoil = naca2412();
        let config = SplineConfig { num_control_points: 8, num_sections: 2, ..Default::default() };
        let tolerance = OptimizationConfig { tolerance: Some(2e-5), ..Default::default() };
        let up = run_optimization(&config, &tolerance, &airfoil, &mut Unmonitored).unwrap();
        let search = up.search.clone().unwrap();
        assert!(search.met, "{}", search.message);
        let mut fits: Vec<&RawResult> = up.earlier.iter().chain([&up]).collect();
        fits.sort_by_key(|f| f.section_control_points[0].len());
        let counts: Vec<usize> = fits.iter().map(|f| f.section_control_points[0].len()).collect();
        assert_eq!(counts, (8..=search.count).collect::<Vec<_>>());
        assert_eq!(search.fits, counts.len());
        for fit in &fits {
            let n = fit.section_control_points[0].len();
            assert!(fit.section_control_points.iter().all(|s| s.len() == n));
            let single = run_optimization(
                &SplineConfig { num_control_points: n, ..config.clone() },
                &OptimizationConfig { tolerance: None, ..tolerance.clone() },
                &airfoil,
                &mut Unmonitored,
            )
            .unwrap();
            assert_eq!(single.section_control_points, fit.section_control_points, "{n} control points");
            assert_eq!((single.error, single.evaluations), (fit.error, fit.evaluations));
        }
        // From above, one fewer while the tolerance holds: the same end.
        let above = SplineConfig { num_control_points: search.count + 3, ..config.clone() };
        let down = run_optimization(&above, &tolerance, &airfoil, &mut Unmonitored).unwrap();
        let from_above = down.search.unwrap();
        assert!(from_above.met && from_above.count <= search.count, "{} > {}", from_above.count, search.count);
        assert_eq!(down.section_control_points[0].len(), from_above.count);
    }

    /// With the RMS deviation as the target the search ends on the fewest
    /// whose RMS meets the tolerance: never more than for the largest
    /// deviation, which is at least the RMS.
    #[test]
    fn the_target_can_be_the_rms_deviation() {
        use crate::models::ToleranceMetric;
        let airfoil = naca2412();
        let config = SplineConfig { num_control_points: 8, num_sections: 2, ..Default::default() };
        let max = OptimizationConfig { tolerance: Some(2e-5), ..Default::default() };
        let rms = OptimizationConfig { tolerance_metric: ToleranceMetric::RmsDeviation, ..max.clone() };
        let by_max = run_optimization(&config, &max, &airfoil, &mut Unmonitored).unwrap().search.unwrap();
        let r = run_optimization(&config, &rms, &airfoil, &mut Unmonitored).unwrap();
        let by_rms = r.search.clone().unwrap();
        assert!(by_rms.met && by_rms.deviation <= 2e-5 && by_rms.deviation <= by_rms.max_deviation);
        assert!(by_rms.count < by_max.count, "{} >= {}", by_rms.count, by_max.count);
        // The search's value is the report's RMS deviation.
        let fit = crate::models::FitResult {
            section_control_points: r.section_control_points.clone(),
            degree: config.degree,
            final_error: r.error,
            num_iterations: 1,
            num_evaluations: 1,
            elapsed_seconds: 0.0,
            converged: true,
            cancelled: false,
            section_knots: r.knots().unwrap(),
            report: None,
            rms_error: r.rms_error,
            message: r.message.clone(),
        };
        let report = crate::analysis::fit_report_for(&airfoil.sections, &fit, Some(6), Some(2e-5), ToleranceMetric::RmsDeviation);
        assert!((report.rms_deviation - by_rms.deviation).abs() <= 1e-3 * by_rms.deviation, "{} {}", report.rms_deviation, by_rms.deviation);
        assert_eq!((report.target(), report.within_tolerance()), (report.rms_deviation, Some(true)));
        assert!(report.rows(None).iter().any(|row| row.label == "RMS tolerance"));
        assert!(report.summary_line().ends_with("(RMS tolerance 2.00e-05)"), "{}", report.summary_line());
    }

    /// How far a fit of two sections of a symmetric outline is from its own
    /// mirror image: the largest distance of a control point of the upper
    /// section from the mirrored lower one's, and of the curve from the
    /// mirrored curve, sampled at 401 parameters of each section.
    fn off_mirror(r: &RawResult, degree: usize) -> (f64, f64) {
        let (upper, lower) = (&r.section_control_points[0], &r.section_control_points[1]);
        let mirror = |p: &Vec2| Vec2::new(p.x, -p.y);
        let points = upper.iter().zip(lower.iter().rev()).map(|(a, b)| (a - mirror(b)).norm()).fold(0.0, f64::max);
        let knots = r.knots().unwrap();
        let curve = |s: usize| crate::BSpline { degree, knots: knots[s].clone(), control_points: r.section_control_points[s].clone() };
        let (a, b) = (curve(0), curve(1));
        let samples = 400;
        let off = (0..=samples)
            .map(|i| {
                let u = i as f64 / samples as f64;
                (a.point(u) - mirror(&b.point(1.0 - u))).norm()
            })
            .fold(0.0, f64::max);
        (points, off)
    }

    /// The largest distance between the control points of a fit and those
    /// of the fit of the points listed the other way round, read back.
    fn off_reversed(r: &RawResult, back: &RawResult) -> f64 {
        let n = r.section_control_points.len();
        (0..n)
            .map(|s| {
                let (a, b) = (&r.section_control_points[s], &back.section_control_points[n - 1 - s]);
                a.iter().zip(b.iter().rev()).map(|(p, q)| (p - q).norm()).fold(0.0, f64::max)
            })
            .fold(0.0, f64::max)
    }

    /// A symmetric outline without a nose point has two nose points exactly
    /// as far from its trailing edge. The cut is at a point inserted between
    /// them on the axis, which both sections end at and the fit passes
    /// through (a fixed junction) or is drawn to (a fitted one); it is not
    /// the airfoil's, so the error leaves it out. The fit is then its own
    /// mirror image to rounding, and the fit of the points listed the other
    /// way round is the same fit: NACA 0012 of 80 points a side, default
    /// settings at 25 control points a section, 2.3e-13 off in the control
    /// points with the junction fixed and 9.0e-13 with it fitted on Windows,
    /// 4.5e-13 and 2.0e-13 on Linux (with its nose point, 6.1e-14 and
    /// 6.3e-14 on Windows, 1.3e-13 and 4.1e-13 on Linux). The sines and
    /// cosines the outline's points are made with differ in the last digit
    /// from one system to another, so the test allows 2e-12 for each. Cut at
    /// the first-listed nose point, the fit was 2.3e-2 off its mirror image,
    /// on one side one way round and on the other the other way.
    ///
    /// The inserted point is where the smoothest curve through the points
    /// puts the nose: x 8.5e-6 here, where the outline's is 0. A fit through
    /// it is that much less close to the points beside it: RMS 6.05e-7 and
    /// largest deviation 4.9e-6 with the junction fixed (fitted: 3.8e-7 and
    /// 3.0e-6), where the lopsided cut at a nose point had 6.9e-8 and
    /// 4.6e-7.
    #[test]
    fn a_symmetric_outline_without_a_nose_point_is_fitted_symmetrically() {
        let with_nose = Naca4::new("0012", true).unwrap().points(81);
        let mut without = with_nose.clone();
        without.remove(80);
        let back: Vec<Vec2> = without.iter().rev().copied().collect();
        let config = reference_config();
        let options = OptimizationConfig::default();
        let fit = |airfoil: &AirfoilData, options: &OptimizationConfig| run_optimization(&config, options, airfoil, &mut Unmonitored).unwrap();
        let cut = |points: &[Vec2]| AirfoilData::new(points.to_vec(), config.split(), "", "", 6).unwrap();
        let airfoil = cut(&without);
        let Place::Inserted { after: 79, point } = airfoil.junctions[0] else { panic!("{:?}", airfoil.junctions) };
        assert_eq!((point.y, airfoil.section_sizes()), (0.0, "[80, 80]".to_string()));
        assert!(point.x > 0.0 && point.x < 1e-5, "{point:?}");
        let chain = Chain::new(&config, &options, &airfoil).unwrap();
        assert_eq!((chain.sections[0].last(), chain.sections[1].first()), (Some(&point), Some(&point)));
        assert_eq!((chain.own.len(), chain.own.iter().filter(|own| !**own).count()), (161, 1));
        let largest = |r: &RawResult| {
            let knots = r.knots().unwrap();
            let curves: Vec<crate::BSpline> =
                (0..2).map(|s| crate::BSpline { degree: config.degree, knots: knots[s].clone(), control_points: r.section_control_points[s].clone() }).collect();
            bspline_varpro::chain::chain_deviations(&without, &curves)
        };
        for (fitted, rms, max) in [(false, 6.0539e-7, 4.861e-6), (true, 3.7775e-7, 3.020e-6)] {
            let options = OptimizationConfig { optimize_le_position: fitted, ..options.clone() };
            let (forward, reversed, nose) = (fit(&airfoil, &options), fit(&cut(&back), &options), fit(&cut(&with_nose), &options));
            assert!(forward.success, "{}", forward.message);
            let (points, curve) = off_mirror(&forward, config.degree);
            let nose_off = off_mirror(&nose, config.degree).0;
            assert!(points <= 2e-12 && curve <= 2e-12 && nose_off <= 2e-12, "{fitted}: {points:e} {curve:e} {nose_off:e}");
            assert!(off_reversed(&forward, &reversed) <= 2e-12, "{fitted}");
            // A fixed junction is on the inserted point.
            if !fitted {
                let ends = [forward.section_control_points[0].last().unwrap(), forward.section_control_points[1].first().unwrap()];
                assert!(ends.iter().all(|e| (*e - point).norm() < 1e-15), "{ends:?} {point:?}");
            }
            // The error is of the airfoil's points alone: about the curve's
            // RMS distance from them.
            let deviations = largest(&forward);
            let distance = (deviations.iter().map(|d| d * d).sum::<f64>() / deviations.len() as f64).sqrt();
            assert!(forward.rms_error >= distance && forward.rms_error < 1.5 * distance, "{} {distance}", forward.rms_error);
            assert!(close(forward.rms_error, rms) && close(deviations.iter().copied().fold(0.0, f64::max), max), "{fitted}: {} {deviations:?}", forward.rms_error);
        }
        // The inserted point holds a fitted junction on the axis where,
        // without a point there, the order of the points would pick an
        // optimum on one side of it (G3 with 7 control points 1.8e-1 off
        // its mirror image, a Bezier curve of degree 8 8.9e-2).
        let fitted = OptimizationConfig { optimize_le_position: true, ..options.clone() };
        let g3 = SplineConfig { num_control_points: 7, ..config.clone() };
        let bezier = SplineConfig { degree: 8, num_control_points: 9, bezier: true, ..config.clone() };
        for (config, bound) in [(g3, 1e-10), (bezier, 1e-8)] {
            let r = run_optimization(&config, &fitted, &airfoil, &mut Unmonitored).unwrap();
            let (points, _) = off_mirror(&r, r.degree);
            assert!(points <= bound, "{} control points: {points:e}", config.num_control_points);
            let plain = Chain { sections: airfoil.sections.clone(), ..Chain::new(&config, &fitted, &airfoil).unwrap() };
            let plain = Chain { own: vec![true; 160], ..plain };
            let without = varpro::fit(&config, &fitted, &plain, &mut Unmonitored).unwrap();
            assert!(off_mirror(&without, without.degree).0 > 1e-2, "{} control points", config.num_control_points);
        }
        // Cut at the first-listed of the two, as formats 1 and 2 cut: one
        // side has the nose point.
        let (sections, junctions, seams) = crate::geometry::cut_into_sections_by(&without, config.split(), crate::geometry::Ties::First, None).unwrap();
        assert_eq!(junctions, [Place::Point(79)]);
        let lopsided = fit(&AirfoilData { sections, junctions, seams, ..airfoil.clone() }, &options);
        assert!(off_mirror(&lopsided, config.degree).0 > 1e-2);
    }

    /// The live updates of a fit report its error as the run does, of the
    /// airfoil's own points, so the convergence chart ends on the run's
    /// RMS: with a fitted junction inserted between two points (whose
    /// point the fit is drawn to but does not reach) and with a short
    /// section's added points, in a fit and in a search. They reported the
    /// library's RMS over all the points of the chain.
    #[test]
    fn live_updates_report_the_runs_error() {
        struct Errors(Vec<f64>);
        impl Monitor for Errors {
            fn update(&mut self, u: &Update) -> bool {
                if u.kind == UpdateKind::Evaluation {
                    self.0.push(u.error);
                }
                false
            }
        }
        let tied = AirfoilData::new(crate::geometry::tests::naca0012_without_nose(), 2, "", "", 6).unwrap();
        let fitted = OptimizationConfig { optimize_le_position: true, ..Default::default() };
        let config = SplineConfig { num_control_points: 10, ..Default::default() };
        let short = cut(crate::geometry::tests::cut_nose(), &config);
        let search = OptimizationConfig { tolerance: Some(1e-5), ..Default::default() };
        for (airfoil, options) in [(&tied, &fitted), (&short, &OptimizationConfig::default()), (&short, &search)] {
            let mut errors = Errors(vec![]);
            let r = run_optimization(&config, options, airfoil, &mut errors).unwrap();
            assert!(errors.0.contains(&r.rms_error), "{} not among {:?}", r.rms_error, &errors.0[errors.0.len().saturating_sub(5)..]);
        }
    }

    #[test]
    fn reference_fits() {
        let airfoil = naca2412();
        let config = reference_config();
        let options = OptimizationConfig::default();
        let r = run_optimization(&config, &options, &airfoil, &mut Unmonitored).unwrap();
        assert!(close(r.error, 8.889e-7), "{}", r.error);
        assert_eq!((r.iterations, r.evaluations), (REFERENCE_EVALUATIONS, REFERENCE_EVALUATIONS));
        assert_eq!(r.message, "`ftol` termination condition is satisfied.");

        let config = SplineConfig { continuity: ContinuityMode::G2, geometric_continuity: false, ..reference_config() };
        let options = OptimizationConfig { optimizer: OptimizerType::DirectLsq, ..options };
        let r = run_optimization(&config, &options, &airfoil, &mut Unmonitored).unwrap();
        assert!(close(r.error, 1.897e-5), "{}", r.error);
        assert_eq!((r.iterations, r.evaluations), (1, 1));
        assert_eq!(r.section_control_points.iter().map(Vec::len).collect::<Vec<_>>(), vec![25, 25]);
    }

    /// A millimetre airfoil (the unit-chord file scaled by 250 and moved,
    /// and by 1000, moved and turned) is fitted in millimetres and measured
    /// in chords: a tolerance in chords means the same, and its search, its
    /// errors, its report and the place of its worst point are the unit
    /// file's, to within rounding. The automatic tolerance and the rounding
    /// of the data follow the file's decimals: the same where the scale is
    /// a power of ten, which leaves the digits as they were.
    #[test]
    fn a_millimetre_airfoil_measures_as_its_unit_chord_file() {
        use crate::analysis::{default_tolerance, Report};
        let unit = naca2412();
        assert_eq!(unit.chord_frame().length, 1.0, "a unit chord measures as it is");
        let turn = |p: Vec2, angle: f64| Vec2::new(p.x * angle.cos() - p.y * angle.sin(), p.x * angle.sin() + p.y * angle.cos());
        let config = SplineConfig::default();
        let search = OptimizationConfig { tolerance: Some(2e-6), ..Default::default() };
        let fitted = |airfoil: &AirfoilData, options: &OptimizationConfig| {
            let raw = run_optimization(&config, options, airfoil, &mut Unmonitored).unwrap();
            let reports = raw.reports(options, airfoil).unwrap();
            (raw, reports)
        };
        let near = |a: f64, b: f64, what: &str| assert!((a - b).abs() <= 1e-6 * a.abs().max(b.abs()), "{what}: {a} {b}");
        let same = |a: &Report, b: &Report| {
            near(a.max_deviation, b.max_deviation, "max deviation");
            near(a.rms_deviation, b.rms_deviation, "RMS deviation");
            for (x, y) in a.section_max_deviation.iter().zip(&b.section_max_deviation) {
                near(*x, *y, "section deviation");
            }
            assert_eq!((a.tolerance, a.worst_point, a.control_points), (b.tolerance, b.worst_point, b.control_points));
            let (f, g) = (a.fairness.as_ref().unwrap(), b.fairness.as_ref().unwrap());
            near(f.max_curvature, g.max_curvature, "max curvature");
            near(f.max_curvature_slope, g.max_curvature_slope, "max curvature slope");
            near(f.roughness, g.roughness, "roughness");
            near(f.leading_edge_radius.unwrap(), g.leading_edge_radius.unwrap(), "leading-edge radius");
            assert_eq!((f.curvature_extrema, f.inflections), (g.curvature_extrema, g.inflections));
            for (j, k) in f.junctions.iter().zip(&g.junctions) {
                // Jumps of rounding at a G3 junction: alike in size only.
                let tiny = |x: f64, y: f64, size: f64| (x - y).abs() <= 1e-6 * size;
                assert!(tiny(j.gap, k.gap, 1.0) && tiny(j.curvature_jump, k.curvature_jump, f.max_curvature), "{j:?} {k:?}");
                assert!(tiny(j.curvature_slope_jump, k.curvature_slope_jump, f.max_curvature_slope), "{j:?} {k:?}");
                let (s, t) = (j.size.unwrap(), k.size.unwrap());
                near(s.curvature, t.curvature, "junction curvature");
                near(s.curvature_slope, t.curvature_slope, "junction curvature slope");
            }
            let (s, t) = (a.shape.unwrap(), b.shape.unwrap());
            near(s.max_thickness, t.max_thickness, "thickness");
            near(s.max_camber, t.max_camber, "camber");
        };
        let (plain, plain_reports) = fitted(&unit, &OptimizationConfig::default());
        let (found, found_reports) = fitted(&unit, &search);
        for (scale, shift, angle, decimals) in [(250.0, Vec2::new(30.0, -12.5), 0.0, 3), (1000.0, Vec2::new(-400.0, 75.0), 0.3, 3)] {
            let points: Vec<Vec2> = unit.coordinates.iter().map(|&p| turn(p * scale, angle) + shift).collect();
            let mm = AirfoilData::new(points, 2, "naca2412_mm", "NACA 2412", decimals).unwrap();
            let frame = mm.chord_frame();
            near(frame.length, scale, "chord");
            assert_eq!(mm.section_sizes(), unit.section_sizes());
            // A fixed count, and a search for a tolerance in chords.
            let (raw, reports) = fitted(&mm, &OptimizationConfig::default());
            near(raw.error, plain.error, "RMS error");
            same(&reports[0], &plain_reports[0]);
            let (raw, reports) = fitted(&mm, &search);
            let (s, t) = (raw.search.as_ref().unwrap(), found.search.as_ref().unwrap());
            assert_eq!((s.count, s.met, s.fits, &s.message), (t.count, t.met, t.fits, &t.message));
            near(s.max_deviation, t.max_deviation, "search's deviation");
            assert_eq!(reports.len(), found_reports.len());
            for (a, b) in reports.iter().zip(&found_reports) {
                same(a, b);
            }
            // The worst point at the same place along the chord.
            let worst = reports[0].worst_point.unwrap();
            assert!((frame.along(mm.coordinates[worst]) - unit.coordinates[worst].x).abs() < 1e-12);
            // The rounding of the data and the automatic tolerance are of
            // the file's decimals: 3 in millimetres are 6 at a unit chord
            // of 1000.
            let floor = reports[0].precision_floor.unwrap();
            if scale == 1000.0 {
                near(floor, found_reports[0].precision_floor.unwrap(), "rounding");
                near(default_tolerance(&mm.coordinates, mm.precision), default_tolerance(&unit.coordinates, unit.precision), "automatic tolerance");
            } else {
                near(floor, crate::analysis::rounding_of_decimals(3) / scale, "rounding");
            }
        }
    }

    /// What the fitting library's own search wrote (projects of the Python
    /// application hold it) is read back and stored again as it was, and
    /// its message and reason are said in the window's language: in
    /// English the report's sentences of before.
    #[test]
    fn the_librarys_search_ends_are_read_in_every_language() {
        use crate::i18n::{outside_markers, with_locale, Locale};
        let ends = [
            (
                "Tolerance not reached: the next refinement takes more control points than the limit allows (section 1: 12 of at most 10; section 2: 11 of at most 10).",
                SearchEnd::Refinement { sections: vec![(1, 12, 10), (2, 11, 10)] },
                "The next refinement takes more control points than the limit allows (section 1: 12 of at most 10; section 2: 11 of at most 10).",
            ),
            (
                "Tolerance not reached: the worst knot spans are as narrow as the knot spacing 0.01 allows.",
                SearchEnd::KnotSpacing { spacing: "0.01".into() },
                "The worst knot spans are as narrow as the knot spacing 0.01 allows.",
            ),
            ("Tolerance not reached: no knot span can be refined further.", SearchEnd::NoRefinement, "No knot span can be refined further."),
            ("Tolerance not reached within max_iterations.", SearchEnd::Rounds, "Within max_iterations."),
        ];
        for (stored, end, reason) in ends {
            assert_eq!(SearchEnd::parse(stored), Some(end.clone()), "{stored}");
            assert_eq!(with_locale(Locale::De, || end.stored()), stored);
            assert_eq!((end.message(), end.reason().as_deref()), (stored.to_string(), Some(reason)));
            let (message, german) = with_locale(Locale::De, || (search_message(stored), end.reason().unwrap()));
            assert!(message.starts_with("Toleranz ") && german != reason, "{message} {german}");
            with_locale(Locale::Pseudo, || {
                let letters = |t: &str| outside_markers(t).chars().filter(|c| c.is_alphabetic()).collect::<String>();
                assert_eq!((letters(&end.message()), letters(&end.reason().unwrap())), (String::new(), String::new()), "{end:?}");
            });
        }
        let german = |end: SearchEnd| with_locale(Locale::De, || end.reason().unwrap());
        assert_eq!(
            german(SearchEnd::Refinement { sections: vec![(1, 12, 10)] }),
            "Die nächste Verfeinerung erfordert mehr Kontrollpunkte, als die Obergrenze zulässt (Abschnitt 1: 12 von höchstens 10)."
        );
        assert_eq!(german(SearchEnd::AtLimit { limit: 11, counts: "13, 12".into(), x: "0.012".into(), back: None }), "Mehr als 11 Kontrollpunkte lassen die Punkte eines Abschnitts nicht zu.");
        assert_eq!(german(SearchEnd::FitsUsed { fits: 200, counts: "13".into(), x: "0.012".into(), back: None }), "Die Suche endete nach 200 Anpassungen.");
        assert_eq!(german(SearchEnd::FitsUsed { fits: 1, counts: "13".into(), x: "0.012".into(), back: Some("2.40e-05".into()) }), "Die Suche endete nach 1 Anpassung.");
        // A list of sections not as the library writes it is not read.
        assert_eq!(SearchEnd::parse("Tolerance not reached: the next refinement takes more control points than the limit allows (soon)."), None);
    }
}
