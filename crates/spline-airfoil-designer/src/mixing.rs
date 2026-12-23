//! Mixing airfoils: the fits of several airfoils mixed by weights into one
//! exact spline, and a mix stored as an airfoil of its own with its run.
//!
//! Fits of one degree and one number of sections can be mixed, whatever
//! their knots; a [`MixGroup`] are those of them joined with one
//! continuity, or with any. Each is mixed as it lies in the project, aligned
//! as the user aligned it or not at all ([`as_it_lies`]): mixing places
//! nothing itself, so airfoils of other sizes and places are to be aligned
//! first (Edit > Align). Only the order is made the same: every curve is
//! listed counterclockwise ([`bspline_varpro::airfoil::counterclockwise`]),
//! so that section `k` is the same part of every outline, whichever end
//! its points were listed from. The
//! sections are then mixed by the library ([`bspline_varpro::mixing::mix`]):
//! section `k` of the mix is the weighted sum of the sections `k` at every
//! parameter, exactly, on the union of their knots, so the mix can have
//! more control points than any fit. Fits joined with C1 to C3 mix into a
//! curve joined so too; of fits joined with G1 to G3 the junction point is
//! shared (G0) and nothing more in general. What the mix has is measured
//! ([`continuity_of`]), and a stored mix says it.

use crate::analysis::fit_report;
use crate::geometry::{Cut, Outline, Seam};
use crate::models::{FitResult, Junction, OptimizationConfig, SplineConfig};
use crate::project::{date_instant, now_iso, AirfoilKey, MixSource, Origin, ProjectAirfoil, ProjectFile, Run};
use crate::{BSpline, Error, Result};
use bspline_varpro::KnotPlacement;

/// Points per side of the outline of a stored mix ([`stored_mix`]), the
/// leading edge shared, besides the junction points.
pub const OUTLINE_POINTS_PER_SIDE: usize = 121;

/// The decimals of the outline of a stored mix: its points are the curve's
/// own, unrounded, as many decimals as a double holds at unit chord.
pub const OUTLINE_PRECISION: i32 = 16;

/// Fits that mix, as the user chooses them: of one degree and one number of
/// sections, which fits must share to be mixed, and of one continuity or
/// any, as what the mix keeps of it differs ([`keeps_continuity`]). Their
/// knots and control-point counts may differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MixGroup {
    pub degree: usize,
    pub sections: usize,
    /// The one continuity the fits were set to be joined with, corners
    /// aside ([`Run::one_continuity`]); none: whichever each has, as those of one
    /// section, which have none.
    pub continuity: Option<Junction>,
}

impl MixGroup {
    /// The narrowest group `run` is of. One whose junctions were set one by
    /// one, not alike, is of that of any continuity.
    pub fn of(run: &Run) -> MixGroup {
        let sections = run.result.section_control_points.len();
        MixGroup { degree: run.result.degree, sections, continuity: if sections > 1 { run.one_continuity() } else { None } }
    }

    /// The group of all fits this one's can be mixed with.
    pub fn any(self) -> MixGroup {
        MixGroup { continuity: None, ..self }
    }

    /// Whether the fits of `other` are of this group.
    pub fn holds(self, other: MixGroup) -> bool {
        other == self || other.any() == self
    }

    /// The narrowest group that holds all of `groups`, which can be mixed;
    /// none of none.
    pub fn holding(groups: impl IntoIterator<Item = MixGroup>) -> Option<MixGroup> {
        groups.into_iter().reduce(|a, b| if a == b { a } else { a.any() })
    }

    /// The group of the fits stored mix `mix` was made of: of those it
    /// names that `project` still holds and that mix with its curve; with
    /// none left, that of any continuity. (The curve does not say it: one
    /// mixed of G3 fits is joined with G0.)
    pub fn of_sources(project: &ProjectFile, mix: &Run) -> MixGroup {
        let any = MixGroup::of(mix).any();
        let named = mix.sources().unwrap_or_default().iter().filter_map(|s| named_run(project, mix, s));
        MixGroup::holding(named.map(MixGroup::of).filter(|g| any.holds(*g))).unwrap_or(any)
    }
}

/// The run `source` of stored mix `mix` names, where `project` holds it.
fn named_run<'a>(project: &'a ProjectFile, mix: &Run, source: &MixSource) -> Option<&'a Run> {
    source.run.filter(|&n| n != mix.number).and_then(|n| project.run(n))
}

/// How new a run of `project` is, to compare ([`age`]).
pub type Age = (bool, Option<i64>, bool, u32);

/// How new a run of `project` is, to compare: a cancelled fit
/// ([`is_cancelled`]) is older than any that is not; then the instant of
/// its date ([`date_instant`]; a date that is none, older than any), then
/// whether it is a search's result ([`is_result`]), then its number. The
/// fits of one search share their search's date, and whether it was
/// cancelled: of them the one it ended on is the newest, not the trial it
/// ran last (a count that missed the tolerance, or one farther from it). A
/// run fitted again with the same settings keeps its number but has the
/// new date.
pub fn age(run: &Run, project: &ProjectFile) -> Age {
    (!is_cancelled(run, project), date_instant(&run.timestamp), is_result(run, project), run.number)
}

/// Whether `run` counts as a cancelled fit: its fit was cancelled
/// ([`FitResult::cancelled`]), or it is a fit of a search that was, whose
/// finished fits carry no mark of their own.
pub fn is_cancelled(run: &Run, project: &ProjectFile) -> bool {
    run.result.cancelled || run.search.and_then(|n| project.search(n)).is_some_and(|s| s.outcome.cancelled)
}

/// Whether `run` is what its search found: a run of no search, the fit
/// its search ended on, or any fit of a search whose fit it ended on was
/// deleted (of which the last, by number, is then shown, as the window
/// shows it).
pub fn is_result(run: &Run, project: &ProjectFile) -> bool {
    match run.search.and_then(|n| project.search(n)) {
        Some(search) => search.ended_on.is_none_or(|n| n == run.number),
        None => true,
    }
}

/// The newest ([`age`]) of `runs` (of `project`) that is of `group`: the
/// fit a mix takes of an airfoil by default (`runs` its runs,
/// [`ProjectFile::runs_of`]), and where the run a stored mix names is gone
/// or of another group ([`resolve_sources`]).
pub fn newest_fit<'a>(runs: impl IntoIterator<Item = &'a Run>, group: MixGroup, project: &ProjectFile) -> Option<&'a Run> {
    runs.into_iter().filter(|r| group.holds(MixGroup::of(r))).max_by_key(|r| age(r, project))
}

/// Where a source of a stored mix is in the project now
/// ([`resolve_sources`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceFit {
    /// The run it names, of the mix's group.
    Run(u32),
    /// The run it names is gone (deleted, or run again into another
    /// group), or it names none: the newest fit of the mix's group
    /// ([`newest_fit`]) of the airfoils that can be its own.
    Fallback(u32),
    /// Its run is gone and the airfoils that can be its own (this one the
    /// first) have no fit of the mix's group.
    NoFit(AirfoilKey),
    /// Its run is gone and no airfoil can be its own.
    Missing,
}

/// Where the sources of stored mix `mix` ([`Run::sources`]) are in `project`
/// now, one for each of its sources, in order (none for a run that is no
/// mix), to adjust the mix with: the run a source names where the project
/// holds it and it is of the mix's group ([`MixGroup::of_sources`]). The other sources then, in order, look for their airfoil: that
/// of the run they name where the project holds it, else one of the name
/// they keep ([`Outline::display_name`]); never the mix's own, nor one that
/// another source has. Theirs is the newest fit of that group of it (none
/// made of the mix itself, [`ProjectFile::is_made_of`]), else the airfoil
/// without a fit, or nothing.
pub fn resolve_sources(project: &ProjectFile, mix: &Run) -> Vec<SourceFit> {
    let Some(sources) = mix.sources() else { return vec![] };
    let group = MixGroup::of_sources(project, mix);
    let named = |source: &MixSource| named_run(project, mix, source);
    let held: Vec<Option<&Run>> = sources.iter().map(|s| named(s).filter(|r| group.holds(MixGroup::of(r)))).collect();
    let mut taken: Vec<AirfoilKey> = held.iter().flatten().map(|r| r.airfoil).chain([mix.airfoil]).collect();
    let mut find = |source: &MixSource| {
        let own = named(source).map(|r| r.airfoil);
        let can_be = |a: &ProjectAirfoil| own.map_or_else(|| a.outline.display_name() == source.name, |key| a.key == key);
        let airfoils: Vec<AirfoilKey> = project.airfoils.iter().filter(|a| can_be(a) && !taken.contains(&a.key)).map(|a| a.key).collect();
        let fits = project.runs.iter().map(|r| &**r).filter(|r| airfoils.contains(&r.airfoil) && !project.is_made_of(r.number, mix.number));
        let (airfoil, fit) = match (newest_fit(fits, group, project), airfoils.first()) {
            (Some(run), _) => (run.airfoil, SourceFit::Fallback(run.number)),
            (None, Some(&key)) => (key, SourceFit::NoFit(key)),
            (None, None) => return SourceFit::Missing,
        };
        taken.push(airfoil);
        fit
    };
    sources.iter().zip(&held).map(|(source, run)| run.map_or_else(|| find(source), |r| SourceFit::Run(r.number))).collect()
}

/// The curves of `run` as a mix takes them: where the project shows them
/// ([`Run::shown_result`]: aligned as the run is, else as fitted), listed
/// counterclockwise, in Selig order
/// ([`bspline_varpro::airfoil::counterclockwise`]: those of an outline
/// listed clockwise, from the trailing edge along the lower side, are
/// reversed).
pub fn as_it_lies(run: &Run) -> Vec<BSpline> {
    bspline_varpro::airfoil::counterclockwise(&run.shown_result().curves())
}

/// The fits mixed by their weights (at least 0, adding up to 1), each
/// where it lies, listed counterclockwise ([`mix_chains`]). The fits must
/// be of one degree and one number of sections.
pub fn mix(sources: &[(&FitResult, f64)]) -> Result<FitResult> {
    let chains: Vec<Vec<BSpline>> = sources.iter().map(|(fit, _)| bspline_varpro::airfoil::counterclockwise(&fit.curves())).collect();
    let weights: Vec<f64> = sources.iter().map(|(_, w)| *w).collect();
    mix_chains(&chains, &weights)
}

/// The mix of chains of curves listed counterclockwise (each
/// [`as_it_lies`]) by their weights: section `k` of the mix is the
/// weighted sum of the sections `k` at every parameter, exactly
/// ([`bspline_varpro::mixing::mix`]); a chain of weight 0 adds nothing,
/// not even knots. As a fit: the mixed control points and knots, its
/// degree, converged in no evaluations and no time, with no report and no
/// error (it has no data), and a message that says it is a mix (stored in
/// English).
pub fn mix_chains(chains: &[Vec<BSpline>], weights: &[f64]) -> Result<FitResult> {
    Ok(fit_of(bspline_varpro::mixing::mix(chains, weights)?, chains.len()))
}

/// A fit of mixed curves, of `count` fits.
fn fit_of(curves: Vec<BSpline>, count: usize) -> FitResult {
    FitResult {
        degree: curves.first().map_or(0, |c| c.degree),
        section_control_points: curves.iter().map(|c| c.control_points.clone()).collect(),
        section_knots: curves.into_iter().map(|c| c.knots).collect(),
        final_error: 0.0,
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

/// The outline of mixed curves (a chain in Selig order, where it lies):
/// `per_side` points a side of the leading edge, cosine spaced by arc
/// length so they are dense at both edges, the leading edge among them
/// (as many over the whole length of a chain without one, as mixed mean
/// lines), and every junction point of the chain, exactly, among them too
/// ([`bspline_varpro::airfoil::resample_with_junctions`]). With it the cut
/// on those junction points ([`Cut::on_points`]), each the junction of
/// the layout it is, those of `corners` ([`mixed_corners`]) corners. Named
/// `name`, with no file name.
pub fn mixed_outline(curves: &[BSpline], per_side: usize, name: &str, corners: &[bool]) -> Result<(Outline, Cut)> {
    let (coordinates, junctions) = bspline_varpro::airfoil::resample_with_junctions(curves, per_side)?;
    let seams = (0..junctions.len()).map(|k| Seam { corner: corners.get(k) == Some(&true), layout: Some(k) }).collect();
    let outline = Outline { coordinates, filename: String::new(), name: name.into(), precision: OUTLINE_PRECISION };
    Ok((outline, Cut::on_points(junctions, seams)))
}

/// The continuity mixed curves have at each junction: `C1` to `C3` as far
/// as the derivatives agree
/// ([`bspline_varpro::diagnostics::parametric_order`]), else `G0`, the
/// shared junction point.
pub fn continuity_of(curves: &[BSpline]) -> Vec<Junction> {
    let order = |w: &[BSpline]| bspline_varpro::diagnostics::parametric_order(&w[0], &w[1]);
    curves.windows(2).map(|w| match order(w) { 0 => Junction::G0, order => Junction { order, geometric: false } }).collect()
}

/// Whether a mix keeps how smoothly `run`'s curve runs through its
/// junctions: each, but those on a corner of its airfoil, is joined with
/// the highest parametric continuity its degree has up to C3, measured on
/// the curve. One joined with G1 to G3 mixes into a curve joined with G0.
pub fn keeps_continuity(run: &Run) -> bool {
    let best = best_order(run.result.degree);
    let curves = run.result.curves();
    curves.windows(2).zip(corners(run)).all(|(w, corner)| corner || bspline_varpro::diagnostics::parametric_order(&w[0], &w[1]) >= best)
}

/// Which junctions of `run`'s curve sit on a corner of its airfoil.
fn corners(run: &Run) -> Vec<bool> {
    let seams = run.cut.as_ref().map_or(&[][..], |c| &c.seams);
    (1..run.result.section_control_points.len()).map(|k| seams.get(k - 1).is_some_and(|s| s.corner)).collect()
}

/// Which junctions of a mix of `sources` (each a run and its weight) are
/// corners: those on a corner of every airfoil mixed with a weight above 0,
/// counted in the order the sections are mixed in ([`as_it_lies`]).
pub fn mixed_corners(sources: &[(&Run, f64)]) -> Vec<bool> {
    let each = sources.iter().filter(|(_, weight)| *weight > 0.0).map(|(run, _)| {
        let mut corners = corners(run);
        if as_it_lies(run) != run.shown_result().curves() {
            corners.reverse();
        }
        corners
    });
    each.reduce(|a, b| a.iter().zip(&b).map(|(a, b)| *a && *b).collect()).unwrap_or_default()
}

/// The highest continuity order a junction of curves of `degree` is joined
/// with: 3, or the degree where that is less.
pub fn best_order(degree: usize) -> usize {
    degree.min(3)
}

/// The settings a stored mix says it has: its degree, sections and
/// largest per-section count, the continuity its curve has at its
/// junctions ([`continuity_of`]; one for all, or else each its own), no
/// corners (a mix that has some says so, [`stored_mix`]) and no Bezier
/// search.
pub fn mix_config(fit: &FitResult) -> SplineConfig {
    let junctions = continuity_of(&fit.curves());
    let one = junctions.first().filter(|first| junctions.iter().all(|j| j == *first)).copied();
    SplineConfig {
        degree: fit.degree,
        num_control_points: fit.control_points_per_section(),
        num_sections: fit.section_control_points.len(),
        continuity: one.unwrap_or(Junction::G0),
        junction_continuity: if one.is_some() { vec![] } else { junctions },
        bezier: false,
        split_at_corners: false,
    }
}

/// The options a project file says a stored mix has, whose settings it
/// writes as every run's: the defaults, without a tolerance, its knots
/// uniform where every section's are the open uniform knots of its count,
/// else free.
pub fn mix_options(fit: &FitResult) -> OptimizationConfig {
    OptimizationConfig {
        knot_placement: if fit.has_open_uniform_knots() { KnotPlacement::Uniform } else { KnotPlacement::Free },
        ..OptimizationConfig::default()
    }
}

/// A mix stored as an airfoil of its own (Add to project): the outline of
/// the mix ([`mixed_outline`], `per_side` points a side, named `name`)
/// and its run, the exact mixed fit (as [`mix`] gives it), where it lies.
/// The run has the cut on the junction points, those of `corners`
/// ([`mixed_corners`]) marked as corners, the settings of [`mix_config`]
/// (with `split_at_corners` where it has a corner), its report measured on
/// its outline (a deviation of rounding only), and `sources` as its
/// [`Origin::Mix`]. Its number and airfoil are given when it is added
/// ([`crate::project::ProjectFile::add_mix`]).
pub fn stored_mix(fit: &FitResult, sources: Vec<MixSource>, name: &str, per_side: usize, corners: &[bool]) -> Result<(Outline, Run)> {
    check_sources(&sources)?;
    let mut result = fit.clone();
    let (outline, cut) = mixed_outline(&result.curves(), per_side, name, corners)?;
    let spline_config = SplineConfig { split_at_corners: corners.contains(&true), ..mix_config(&result) };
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
        origin: Origin::Mix(sources),
        cut: Some(cut),
        result,
        transform: None,
    };
    Ok((outline, run))
}

/// A name for a mix, made of its airfoils' names: each character is drawn
/// from one of the names, a name's weight its chance, and taken from that
/// name at the same place along it (a character halfway along the mix's
/// name comes from halfway along the name drawn), so each airfoil gives
/// about its weight's share of the characters. The name is as long as the
/// names are on average by weight; runs of spaces become one, and the ends
/// are trimmed.
///
/// The draws follow from the names alone (not their order), so the same
/// airfoils give the same draws: a weight that changes a little changes
/// the name only where it crosses a draw or where the name's length changes
/// (then every character may come from another place), and the name stays
/// the same from one session to the next. Names without weight (or empty)
/// take no part; with none left the name is empty.
pub fn blend_name(names: &[&str], weights: &[f64]) -> String {
    let mut taken: Vec<(Vec<char>, f64)> = names
        .iter()
        .zip(weights)
        .filter(|(n, w)| w.is_finite() && **w > 0.0 && !n.trim().is_empty())
        .map(|(n, &w)| (n.trim().chars().collect(), w))
        .collect();
    let total: f64 = taken.iter().map(|t| t.1).sum();
    if taken.is_empty() || total <= 0.0 {
        return String::new();
    }
    taken.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let length = taken.iter().map(|(c, w)| w / total * c.len() as f64).sum::<f64>().round().max(1.0) as usize;
    // FNV-1a over the names in order, a unit separating them.
    let seed = taken.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, (chars, _)| {
        chars.iter().chain(std::iter::once(&'\u{1f}')).fold(h, |h, &c| (h ^ c as u64).wrapping_mul(0x0000_0100_0000_01b3))
    });
    // SplitMix64: one draw a place, in [0, 1).
    let draw = |j: usize| {
        let mut z = seed.wrapping_add((j as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (z ^ (z >> 31)) as f64 / 2f64.powi(64)
    };
    let mut name = String::with_capacity(length);
    for j in 0..length {
        let u = draw(j) * total;
        let mut sum = 0.0;
        let (chars, _) = taken.iter().find(|(_, w)| {
            sum += w;
            u < sum
        }).unwrap_or(&taken[taken.len() - 1]);
        let at = (((j as f64 + 0.5) / length as f64) * chars.len() as f64) as usize;
        let c = chars[at.min(chars.len() - 1)];
        if !(c.is_whitespace() && (name.is_empty() || name.ends_with(' '))) {
            name.push(if c.is_whitespace() { ' ' } else { c });
        }
    }
    name.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::AirfoilData;
    use crate::models::OptimizerType;
    use crate::optimize::{run_optimization, Unmonitored};
    use crate::project::ProjectFile;
    use std::sync::Arc;
    use crate::Vec2;

    /// A blended name is drawn from the names by weight: one name alone
    /// is itself, the draws do not depend on the names' order, each name
    /// gives about its weight's share of the characters, and a small change
    /// of a weight changes few of them.
    #[test]
    fn a_blended_name() {
        assert_eq!(blend_name(&["naca2412"], &[1.0]), "naca2412");
        assert_eq!(blend_name(&["naca2412", "clarky"], &[1.0, 0.0]), "naca2412");
        assert_eq!(blend_name(&[], &[]), "");
        assert_eq!(blend_name(&["", "  "], &[0.5, 0.5]), "");
        let a = blend_name(&["naca2412", "clarky", "e387"], &[0.5, 0.3, 0.2]);
        assert_eq!(a, blend_name(&["e387", "naca2412", "clarky"], &[0.2, 0.5, 0.3]), "the order does not matter");
        assert_eq!(a.chars().count(), (0.5f64 * 8.0 + 0.3 * 6.0 + 0.2 * 4.0).round() as usize);
        assert!(a.chars().all(|c| "naca2412clarkye387".contains(c)), "{a}");
        // Shares: of two names of distinct letters, long enough to count.
        let (x, y) = ("a".repeat(400), "b".repeat(400));
        for w in [0.1, 0.25, 0.5, 0.8] {
            let name = blend_name(&[&x, &y], &[w, 1.0 - w]);
            let share = name.chars().filter(|&c| c == 'a').count() as f64 / name.chars().count() as f64;
            assert!((share - w).abs() < 0.06, "{w}: {share}");
        }
        // A weight moved by a hundredth changes few characters.
        let before: Vec<char> = blend_name(&[&x, &y], &[0.5, 0.5]).chars().collect();
        let after: Vec<char> = blend_name(&[&x, &y], &[0.51, 0.49]).chars().collect();
        let changed = before.iter().zip(&after).filter(|(a, b)| a != b).count();
        assert!(changed <= 12, "{changed} of {}", before.len());
        // Unless the name's length changes: here from 7 to 8 places.
        let dae = |w: f64| blend_name(&["NACA 0012", "DAE-21"], &[w, 1.0 - w]);
        assert_eq!((dae(0.4995).as_str(), dae(0.5).as_str()), ("DAA -21", "DACA-221"));
        // Spaces: never two in a row, none at the ends.
        let spaced = blend_name(&["NACA 2412", "Clark Y"], &[0.5, 0.5]);
        assert!(!spaced.contains("  ") && spaced.trim() == spaced, "{spaced:?}");
    }

    /// A fit of NACA `code` (81 points a side, rounded to 6 decimals)
    /// with `count` control points a section, 2 sections, G3.
    fn naca_fit(code: &str, count: usize, knots: KnotPlacement) -> FitResult {
        let naca = bspline_varpro::airfoil::Naca4::new(code, true).unwrap();
        let points: Vec<Vec2> = naca.rounded(81, 6);
        let data = AirfoilData::new(points, 2, "", code, 6).unwrap();
        let config = SplineConfig { degree: 5, num_control_points: count, continuity: Junction::G3, ..SplineConfig::default() };
        let options = OptimizationConfig { knot_placement: knots, ..OptimizationConfig::default() };
        run_optimization(&config, &options, &data, &mut Unmonitored).unwrap().fit_result(0.0)
    }

    fn sources(weights: &[f64]) -> Vec<MixSource> {
        weights.iter().enumerate().map(|(i, &weight)| MixSource { run: None, name: format!("Airfoil {}", i + 1), weight, locked: false }).collect()
    }

    fn distance(a: &[BSpline], b: &[BSpline]) -> f64 {
        a.iter()
            .zip(b)
            .flat_map(|(a, b)| (0..=500).map(move |i| (a.point(i as f64 / 500.0) - b.point(i as f64 / 500.0)).norm()))
            .fold(0.0, f64::max)
    }

    /// Weights (1, 0) give the first fit, its knots included; (0.3, 0.7)
    /// the weighted sum of both where they lie at every parameter, on the
    /// union of their knots: neither is moved, turned or scaled.
    #[test]
    fn a_mix_is_the_weighted_sum_where_the_fits_lie() {
        let a = naca_fit("2412", 10, KnotPlacement::Free);
        // Moved, turned and scaled: it is mixed so.
        let mut b = naca_fit("0012", 9, KnotPlacement::Free);
        let (sin, cos) = 0.3f64.sin_cos();
        b.place(|p| Vec2::new(cos * p.x - sin * p.y, sin * p.x + cos * p.y) * 250.0 + Vec2::new(40.0, -12.0));
        let (pa, pb) = (a.curves(), b.curves());
        let alone = mix(&[(&a, 1.0), (&b, 0.0)]).unwrap();
        assert_eq!(alone.section_knots, a.section_knots);
        assert_eq!(alone.curves(), pa);
        let mixed = mix(&[(&a, 0.3), (&b, 0.7)]).unwrap();
        // Of their curves, the same fit.
        let placed = mix_chains(&[pa.clone(), pb.clone()], &[0.3, 0.7]).unwrap();
        assert_eq!((placed.curves(), &placed.message), (mixed.curves(), &mixed.message));
        assert!(mixed.converged && !mixed.cancelled && mixed.num_evaluations == 0);
        assert_eq!(mixed.message, "Mixed from 2 fits by weight.");
        assert_eq!((mixed.degree, mixed.section_control_points.len()), (5, 2));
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
        assert!(worst < 1e-12 * 250.0, "{worst:e}");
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
        let (outline, _) = stored_mix(&fit, sources(&[0.5, 0.5]), "M", 61, &[]).unwrap();
        assert!(crate::geometry::orientation(&outline.coordinates) > 0.0);
        // Both ends are the closed trailing edge, on the axis to rounding
        // (2.5e-18 and 9.1e-24 on Windows, -1.9e-17 and 8.7e-19 on Linux):
        // the points beside them show that the upper side comes first.
        let c = &outline.coordinates;
        assert!(c[1].y > c[c.len() - 2].y, "{:e} {:e}", c[1].y, c[c.len() - 2].y);
    }

    /// Fits joined with C3 mix into a curve joined with C3, whichever the
    /// airfoils, their knots and how they lie, and the stored mix says so;
    /// of fits joined with G3 the mix keeps the junction point alone.
    #[test]
    fn a_mix_of_c3_fits_is_c3() {
        let fitted = |code: &str, sections: usize, geometric: bool, knots| {
            let points: Vec<Vec2> = bspline_varpro::airfoil::Naca4::new(code, true).unwrap().points(81);
            let config = SplineConfig { num_sections: sections, continuity: Junction { geometric, ..Junction::C3 }, ..SplineConfig::default() };
            let data = AirfoilData::new(points, config.split(), "", code, 16).unwrap();
            let options = OptimizationConfig { knot_placement: knots, ..OptimizationConfig::default() };
            run_optimization(&config, &options, &data, &mut Unmonitored).unwrap().fit_result(0.0)
        };
        for sections in [2, 4] {
            let (a, mut b) = (fitted("2412", sections, false, KnotPlacement::Uniform), fitted("6418", sections, false, KnotPlacement::Free));
            let (sin, cos) = 0.2f64.sin_cos();
            b.place(|p| Vec2::new(cos * p.x - sin * p.y, sin * p.x + cos * p.y) * 1.3 + Vec2::new(0.4, -0.1));
            let mixed = mix(&[(&a, 0.35), (&b, 0.65)]).unwrap();
            assert_eq!(continuity_of(&mixed.curves()), vec![Junction::C3; sections - 1]);
            for j in bspline_varpro::diagnostics::junctions(&mixed.curves()) {
                assert!(j.tangent_angle < 1e-12 && j.curvature_jump < 1e-8 && j.curvature_slope_jump < 1e-5, "{j:?}");
            }
            let (_, run) = stored_mix(&mixed, sources(&[0.35, 0.65]), "M", 61, &[]).unwrap();
            assert_eq!(run.fitted_continuity(), vec![Junction::C3; sections - 1]);
            assert!(run.spline_config.junction_continuity.is_empty() && run.spline_config.clone().validated().is_ok());
        }
        let g = mix(&[(&fitted("2412", 2, true, KnotPlacement::Uniform), 0.5), (&fitted("6418", 2, true, KnotPlacement::Uniform), 0.5)]).unwrap();
        assert_eq!(continuity_of(&g.curves()), [Junction::G0]);
        // Which runs a mix keeps the continuity of: a C3 run, and one whose
        // only junction without it is on a corner.
        let run = |fit: FitResult, corner: bool| {
            let cut = Cut::on_points(vec![80], vec![Seam { corner, layout: Some(0) }]);
            Run { cut: Some(cut), result: fit, ..crate::project::model::tests::run(1, AirfoilKey(1)) }
        };
        assert!(keeps_continuity(&run(fitted("2412", 2, false, KnotPlacement::Uniform), false)));
        assert!(!keeps_continuity(&run(fitted("2412", 2, true, KnotPlacement::Uniform), false)));
        assert!(keeps_continuity(&run(fitted("2412", 2, true, KnotPlacement::Uniform), true)));
    }

    /// A stored mix says how it is joined: with one continuity at every
    /// junction by that alone, with others by a list, and of one section,
    /// which has no junction, by G0 and an empty list. Its settings are
    /// valid ones, and a project file keeps them.
    #[test]
    fn a_stored_mix_says_its_continuity_junction_by_junction() {
        let fitted = |code: &str, junctions: &[Junction]| {
            let points: Vec<Vec2> = bspline_varpro::airfoil::Naca4::new(code, true).unwrap().points(81);
            let config = SplineConfig { num_sections: junctions.len() + 1, junction_continuity: junctions.to_vec(), ..SplineConfig::default() };
            let data = AirfoilData::new(points, config.split(), "", code, 16).unwrap();
            run_optimization(&config, &OptimizationConfig::default(), &data, &mut Unmonitored).unwrap().fit_result(0.0)
        };
        let mixed = [Junction::C3, Junction::G0, Junction::C3];
        for (joined, one, each) in [(&mixed[..], Junction::G0, &mixed[..]), (&[], Junction::G0, &[]), (&[Junction::C3], Junction::C3, &[])] {
            let (a, b) = (fitted("2412", joined), fitted("6418", joined));
            let fit = mix(&[(&a, 0.35), (&b, 0.65)]).unwrap();
            let config = mix_config(&fit);
            assert_eq!((config.num_sections, config.continuity, &config.junction_continuity[..]), (joined.len() + 1, one, each));
            let (outline, run) = stored_mix(&fit, sources(&[0.35, 0.65]), "M", 61, &[]).unwrap();
            assert_eq!((&run.spline_config, run.fitted_continuity()), (&config, joined.to_vec()));
            assert!(config.validated().is_ok());
            let mut project = ProjectFile::default();
            project.add_mix(outline, run).unwrap();
            let back = crate::project::v3::project_of(crate::project::v3::project_bytes(&project).unwrap()).unwrap();
            assert_eq!(back.runs, project.runs);
        }
    }

    /// Where every airfoil mixed has a corner at a junction, the mix has one
    /// there: the stored mix marks it, so that its G0 counts as the corner's
    /// and not as a fit joined roughly. A corner of one airfoil alone is
    /// none of the mix, whatever its weight, unless the other weighs
    /// nothing; and a source listed clockwise has its corners at the
    /// junctions as they are listed the other way (review finding 169).
    #[test]
    fn a_corner_every_source_has_is_one_of_the_mix() {
        // A wedge, sharp at the nose, or rounded there.
        let fitted = |height: f64, sharp: bool, back: bool, sections: usize| {
            let half = |x: f64| height * if sharp { x.min(1.0 - x) } else { x.sqrt() * (1.0 - x) } + 0.02 * x;
            let xs: Vec<f64> = (0..=200).map(|i| 1.0 - i as f64 / 200.0).map(|x| if sharp { x } else { x * x }).collect();
            let mut points: Vec<Vec2> = xs.iter().map(|&x| Vec2::new(x, half(x))).chain(xs.iter().rev().skip(1).map(|&x| Vec2::new(x, -half(x)))).collect();
            if back {
                points.reverse();
            }
            let config = SplineConfig { num_sections: sections, num_control_points: 7, continuity: Junction::C3, split_at_corners: true, ..SplineConfig::default() };
            let data = AirfoilData::new(points, config.split(), "", "wedge", 16).unwrap();
            let result = run_optimization(&config, &OptimizationConfig::default(), &data, &mut Unmonitored).unwrap().fit_result(0.0);
            Run { cut: Some(data.cut.clone()), result, spline_config: config, ..crate::project::model::tests::run(1, AirfoilKey(1)) }
        };
        let store = |parts: &[(&Run, f64)]| {
            let chains: Vec<Vec<BSpline>> = parts.iter().map(|(r, _)| as_it_lies(r)).collect();
            let weights: Vec<f64> = parts.iter().map(|p| p.1).collect();
            stored_mix(&mix_chains(&chains, &weights).unwrap(), sources(&weights), "M", 61, &mixed_corners(parts)).unwrap()
        };
        let corners = |run: &Run| run.cut.as_ref().unwrap().seams.iter().map(|s| s.corner).collect::<Vec<_>>();
        let (a, b) = (fitted(0.1, true, false, 2), fitted(0.16, true, false, 2));
        assert_eq!((corners(&a), corners(&b)), (vec![true], vec![true]));
        let (outline, run) = store(&[(&a, 0.4), (&b, 0.6)]);
        assert_eq!(corners(&run), [true]);
        assert_eq!(run.fitted_continuity(), [Junction::G0]);
        assert!(run.spline_config.split_at_corners && keeps_continuity(&run));
        run.cut.as_ref().unwrap().check(&outline.coordinates, &run.spline_config).unwrap();
        // Through a file, and mixed again.
        let mut project = ProjectFile::default();
        let (_, number) = project.add_mix(outline, run).unwrap();
        let back = crate::project::v3::project_of(crate::project::v3::project_bytes(&project).unwrap()).unwrap();
        assert_eq!(back.runs, project.runs);
        assert_eq!(mixed_corners(&[(project.run(number).unwrap(), 0.5), (&a, 0.5)]), [true]);
        // One without the corner: none, unless it weighs nothing.
        let round = fitted(0.1, false, false, 2);
        assert_eq!(corners(&round), [false]);
        let (_, run) = store(&[(&a, 0.4), (&round, 0.6)]);
        assert!(corners(&run) == [false] && !run.spline_config.split_at_corners && !keeps_continuity(&run));
        assert_eq!(corners(&store(&[(&a, 1.0), (&round, 0.0)]).1), [true]);
        assert_eq!(mixed_corners(&[]), Vec::<bool>::new());
        // Of four sections, one listed clockwise: the same junction, the nose.
        let (c, d) = (fitted(0.1, true, false, 4), fitted(0.16, true, true, 4));
        assert_eq!(corners(&store(&[(&c, 0.4), (&d, 0.6)]).1), corners(&c));
        // The flags are taken in the order the sections are mixed in.
        let marked = |mut run: Run, at: usize| {
            run.cut.as_mut().unwrap().seams.iter_mut().enumerate().for_each(|(k, s)| s.corner = k == at);
            run
        };
        let (c, d) = (marked(c, 0), marked(d, 2));
        assert_eq!(mixed_corners(&[(&c, 0.4), (&d, 0.6)]), [true, false, false]);
        assert_eq!(mixed_corners(&[(&c, 0.4), (&marked(d, 0), 0.6)]), [false; 3]);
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

    /// A stored mix: its outline the mix's, where it lies, with every
    /// junction point among its points, its run the exact mix on it, measured there to
    /// rounding, G0 at its junctions, and a mix (not an optimizer) as its
    /// method. It goes into a project as an airfoil with its run, and comes
    /// back from a file as it went in.
    #[test]
    fn a_stored_mix_is_an_airfoil_with_its_exact_run() {
        let (a, b) = (naca_fit("2412", 10, KnotPlacement::Free), naca_fit("0012", 9, KnotPlacement::Uniform));
        let fit = mix(&[(&a, 0.6), (&b, 0.4)]).unwrap();
        let (outline, run) = stored_mix(&fit, sources(&[0.6, 0.4]), "Mix of A 0.60, B 0.40", 101, &[]).unwrap();
        assert_eq!(outline.name, "Mix of A 0.60, B 0.40");
        // 101 a side, the leading edge shared, and the junction point
        // where it is not the leading edge.
        let on_nose = bspline_varpro::airfoil::leading_edge(&run.result.curves()).junction.is_some();
        assert_eq!(outline.coordinates.len(), if on_nose { 201 } else { 202 });
        let curves = run.result.curves();
        let cut = run.cut.as_ref().unwrap();
        let [crate::geometry::Place::Point(junction)] = cut.junctions[..] else { panic!("{cut:?}") };
        assert_eq!(outline.coordinates[junction], curves[0].end());
        // The mix as it lies, placed nowhere else.
        assert_eq!(curves, fit.curves());
        let report = run.result.report.as_ref().unwrap();
        assert!(report.max_deviation < 1e-12, "{:e}", report.max_deviation);
        assert_eq!(run.result.rms_error, report.rms_deviation);
        assert_eq!(run.fitted_continuity(), [Junction::G0]);
        assert_eq!(run.curve_continuity(), Some(vec![Junction::G0]));
        assert_eq!(run.method_name(), "Mix");
        assert_eq!(fit.section_knots, run.result.section_knots);
        // Free knots of one fit: the mix's are not uniform.
        assert_eq!((run.options(), run.history()), (None, &[][..]));
        let options = mix_options(&run.result);
        assert_eq!((options.knot_placement, options.optimizer), (KnotPlacement::Free, OptimizerType::VarPro));
        cut.check(&outline.coordinates, &run.spline_config).unwrap();
        let mut project = ProjectFile::default();
        let (key, number) = project.add_mix(outline.clone(), run.clone()).unwrap();
        assert_eq!(project.airfoil(key).unwrap().outline, outline);
        let stored = project.run(number).unwrap();
        assert_eq!((stored.airfoil, stored.search, stored.is_mix()), (key, None, true));
        // A fit of the same settings does not take its place.
        let fitted = Run { origin: Origin::Fit { options, history: vec![] }, ..stored.clone() };
        assert!(!stored.same_fit(&fitted) && stored.same_fit(stored));
        // Its spline file is named by its curve, not by settings of a fit.
        let name = |run: &Run| crate::naming::run_output_name("x", run);
        assert_eq!(name(stored), "x.deg5.n13.s2.G0.mix.spline.dat");
        assert_eq!(name(&fitted), "x.deg5.n13.s2.G0.no-corners.varpro.knots-free.gap0.05.smooth5e-12.spline.dat");
        // Through a file and back.
        let bytes = crate::project::v3::project_bytes(&project).unwrap();
        let back = crate::project::v3::project_of(bytes).unwrap();
        assert_eq!(back.runs, project.runs);
        assert_eq!(back.run(number).unwrap().sources(), Some(&sources(&[0.6, 0.4])[..]));
    }

    /// A run of airfoil `key` with curve `fit`, of `date`.
    fn fitted(number: u32, key: AirfoilKey, fit: &FitResult, date: &str) -> Run {
        Run { result: fit.clone(), timestamp: date.into(), ..crate::project::model::tests::run(number, key) }
    }

    fn named(name: &str) -> Outline {
        Outline { name: name.to_uppercase(), filename: name.into(), ..crate::project::model::tests::naca0012() }
    }

    /// The newest fit of a group is the one of the latest date (a date
    /// that is none is older than any), of one date the one of the larger
    /// number; fits of other groups do not count.
    #[test]
    fn the_newest_fit_is_the_latest() {
        let fit = naca_fit("2412", 8, KnotPlacement::Uniform);
        let other = crate::project::model::tests::curve();
        let key = AirfoilKey(1);
        let runs = [
            fitted(1, key, &fit, "2026-12-07T11:00:00.000000+01:00"),
            // Fitted again later: its number kept, its date new.
            fitted(2, key, &fit, "2026-12-07T12:00:00.000000+01:00"),
            fitted(3, key, &fit, "2026-12-07T11:30:00.000000+00:00"),
            fitted(4, key, &other, "2026-12-08T10:00:00.000000+01:00"),
            fitted(5, key, &fit, "not a date"),
        ];
        let group = MixGroup::of(&fitted(1, key, &fit, ""));
        let project = ProjectFile::default();
        assert_eq!(newest_fit(&runs, group, &project).map(|r| r.number), Some(3), "12:30 at +01:00 is the latest");
        assert_eq!(newest_fit(&runs[..2], group, &project).map(|r| r.number), Some(2));
        let tied = [fitted(6, key, &fit, "2026-12-07T11:30:00.000000+00:00"), runs[2].clone()];
        assert_eq!(newest_fit(&tied, group, &project).map(|r| r.number), Some(6));
        assert_eq!(newest_fit(&runs[4..], group, &project).map(|r| r.number), Some(5));
        assert_eq!(newest_fit(&runs[3..4], group, &project), None);
    }

    /// The fits of a tolerance search share its date: the newest of them
    /// is the one it ended on, not the trial it ran last (a count that
    /// missed the tolerance); with that fit deleted, its last.
    #[test]
    fn the_newest_fit_of_a_search_is_the_one_it_ended_on() {
        let fit = naca_fit("2412", 8, KnotPlacement::Uniform);
        let key = AirfoilKey(1);
        let date = "2026-12-07T11:00:00.000000+01:00";
        let mut project = ProjectFile::default();
        // 12 points met the tolerance, 11 did, 10 missed: it ended on 11.
        let trials: Vec<Run> = (1..=3).map(|n| Run { search: Some(7), ..fitted(n, key, &fit, date) }).collect();
        project.searches.push(Arc::new(crate::project::Search { ended_on: Some(2), ..crate::project::model::tests::search(7, key) }));
        let group = MixGroup::of(&fitted(1, key, &fit, ""));
        assert_eq!(newest_fit(&trials, group, &project).map(|r| r.number), Some(2));
        assert!(is_result(&trials[1], &project) && !is_result(&trials[2], &project));
        // A later run of its own is newer still.
        let later = fitted(4, key, &fit, "2026-12-07T12:00:00.000000+01:00");
        assert_eq!(newest_fit(trials.iter().chain([&later]), group, &project).map(|r| r.number), Some(4));
        // The fit it ended on deleted: its last.
        Arc::make_mut(&mut project.searches[0]).ended_on = None;
        assert_eq!(newest_fit(&trials, group, &project).map(|r| r.number), Some(3));
    }

    /// A cancelled fit is the newest only where every fit of the group
    /// counts as cancelled: an older finished fit comes first. The fits of a
    /// cancelled search count as cancelled, as they share its date, so of
    /// them the one it ended on, which alone carries the mark, still comes
    /// first, not a trial it ran (review finding 148).
    #[test]
    fn a_cancelled_fit_is_the_newest_only_where_all_are_cancelled() {
        let fit = naca_fit("2412", 8, KnotPlacement::Uniform);
        let stopped = FitResult { cancelled: true, ..fit.clone() };
        let key = AirfoilKey(1);
        let group = MixGroup::of(&fitted(1, key, &fit, ""));
        let mut project = ProjectFile::default();
        let older = fitted(1, key, &fit, "2026-12-07T10:00:00.000000+01:00");
        let later = fitted(2, key, &stopped, "2026-12-07T11:00:00.000000+01:00");
        assert_eq!(newest_fit([&older, &later], group, &project).map(|r| r.number), Some(1));
        assert_eq!(newest_fit([&later], group, &project).map(|r| r.number), Some(2), "alone, it is taken");
        assert!(is_cancelled(&later, &project) && !is_cancelled(&older, &project));
        // A search cancelled after three fits ended on its second, which
        // carries the mark; the others do not.
        let date = "2026-12-07T12:00:00.000000+01:00";
        let fits: Vec<Run> = (3..=5).map(|n| Run { search: Some(7), ..fitted(n, key, if n == 4 { &stopped } else { &fit }, date) }).collect();
        let mut search = crate::project::model::tests::search(7, key);
        (search.ended_on, search.outcome.cancelled) = (Some(4), true);
        project.searches.push(Arc::new(search));
        assert!(fits.iter().all(|r| is_cancelled(r, &project)));
        assert_eq!(newest_fit(&fits, group, &project).map(|r| r.number), Some(4), "its result, not its last trial");
        assert_eq!(newest_fit(fits.iter().chain([&older]), group, &project).map(|r| r.number), Some(1));
        assert_eq!(newest_fit(fits.iter().chain([&later]), group, &project).map(|r| r.number), Some(4), "of cancelled fits the latest");
    }

    /// Fits of one degree and one number of sections joined with another
    /// continuity are of other groups, and all of that of any. The group is
    /// of what was set, corners aside: of Direct LSQ, which joins
    /// parametrically, C; of junctions set apart and of one section, none.
    #[test]
    fn a_group_has_one_continuity_or_any() {
        let fit = naca_fit("2412", 8, KnotPlacement::Uniform);
        let of = |change: &dyn Fn(&mut Run)| {
            let mut run = fitted(1, AirfoilKey(1), &fit, "");
            run.spline_config.continuity = Junction::G3;
            change(&mut run);
            MixGroup::of(&run)
        };
        let g3 = of(&|_| {});
        let c3 = of(&|r| r.spline_config.continuity = Junction::C3);
        assert_eq!(g3, MixGroup { degree: 5, sections: 2, continuity: Some(Junction::G3) });
        assert_eq!(c3, MixGroup { continuity: Some(Junction::C3), ..g3 });
        assert_eq!(of(&|r| if let Origin::Fit { options, .. } = &mut r.origin { options.optimizer = OptimizerType::DirectLsq }), c3);
        assert_eq!(of(&|r| r.spline_config.junction_continuity = vec![Junction::C3]), c3);
        assert_eq!(of(&|r| r.spline_config.junction_continuity = vec![Junction::C3, Junction::G3]), g3.any());
        let one = of(&|r| { r.result.section_control_points.truncate(1) });
        assert_eq!(one, MixGroup { degree: 5, sections: 1, continuity: None });
        assert!(g3.holds(g3) && !g3.holds(c3) && !g3.holds(g3.any()));
        assert!(g3.any().holds(g3) && g3.any().holds(c3) && g3.any().holds(g3.any()) && !g3.any().holds(one));
        assert_eq!(MixGroup::holding([g3, g3]), Some(g3));
        assert_eq!(MixGroup::holding([g3, c3, g3]), Some(g3.any()));
        assert_eq!(MixGroup::holding([]), None);
    }

    /// The group of a stored mix is that of the fits it names, not of its
    /// curve: of two G3 fits, whose mix is joined with G0, G3, and a run
    /// gone gives way to the newest G3 fit, not to a newer C3 one. A mix of
    /// a G3 and a C3 fit is of any continuity and has both back.
    #[test]
    fn a_stored_mix_is_of_the_group_of_its_sources() {
        let (a, b) = (naca_fit("2412", 8, KnotPlacement::Uniform), naca_fit("0012", 8, KnotPlacement::Uniform));
        let mut project = ProjectFile::default();
        let (ka, kb) = (project.add_airfoil(named("naca2412")), project.add_airfoil(named("naca0012")));
        let all = [(1, ka, &a, Junction::G3), (2, ka, &a, Junction::G3), (3, ka, &a, Junction::C3), (4, kb, &b, Junction::G3), (5, kb, &b, Junction::C3)];
        for (number, key, fit, continuity) in all {
            let mut run = fitted(number, key, fit, &format!("2026-12-07T1{number}:00:00.000000+01:00"));
            run.spline_config.continuity = continuity;
            project.runs.push(Arc::new(run));
        }
        let stored = |runs: [u32; 2]| {
            let sources = runs.iter().zip(["naca2412", "naca0012"]).map(|(&n, name)| MixSource { run: Some(n), name: name.into(), weight: 0.5, locked: false }).collect();
            Run { number: 6, ..stored_mix(&mix(&[(&a, 0.5), (&b, 0.5)]).unwrap(), sources, "", 41, &[]).unwrap().1 }
        };
        let (same, both) = (stored([1, 4]), stored([1, 5]));
        assert_eq!(MixGroup::of(&same).continuity, Some(Junction::G0));
        assert_eq!(MixGroup::of_sources(&project, &same).continuity, Some(Junction::G3));
        assert_eq!(MixGroup::of_sources(&project, &both).continuity, None);
        assert_eq!(resolve_sources(&project, &both), [SourceFit::Run(1), SourceFit::Run(5)]);
        project.runs.remove(0);
        assert_eq!(resolve_sources(&project, &same), [SourceFit::Fallback(2), SourceFit::Run(4)]);
        project.runs.remove(0);
        assert_eq!(resolve_sources(&project, &same), [SourceFit::NoFit(ka), SourceFit::Run(4)]);
    }

    /// A stored mix names the runs it was made of: they are found again as
    /// long as they are there; a run gone falls back to the newest fit of
    /// the group of an airfoil of its name, else that airfoil without a
    /// fit, else nothing. Added again, the same mix is not added twice. It
    /// is updated in place, its airfoil and number kept, unless its airfoil
    /// has other runs or it would be one of its own sources.
    #[test]
    fn a_stored_mix_is_found_again_and_updated_in_place() {
        let (a, b) = (naca_fit("2412", 10, KnotPlacement::Free), naca_fit("0012", 9, KnotPlacement::Uniform));
        let mut project = ProjectFile::default();
        let (ka, kb) = (project.add_airfoil(named("naca2412")), project.add_airfoil(named("naca0012")));
        for run in [fitted(1, ka, &a, "2026-12-07T10:00:00.000000+01:00"), fitted(2, ka, &a, "2026-12-07T11:00:00.000000+01:00"), fitted(3, kb, &b, "2026-12-07T10:30:00.000000+01:00")] {
            project.runs.push(Arc::new(run));
        }
        project.next_run = 4;
        let sources = vec![
            MixSource { run: Some(1), name: "naca2412".into(), weight: 0.6, locked: true },
            MixSource { run: Some(3), name: "naca0012".into(), weight: 0.4, locked: false },
        ];
        let store = |weights: [f64; 2], sources: &[MixSource]| {
            let fit = mix(&[(&a, weights[0]), (&b, weights[1])]).unwrap();
            let sources = sources.iter().zip(weights).map(|(s, weight)| MixSource { weight, ..s.clone() }).collect();
            stored_mix(&fit, sources, "Mix of naca2412 and naca0012", 41, &[]).unwrap()
        };
        let (outline, run) = store([0.6, 0.4], &sources);
        let (key, number) = project.add_mix(outline.clone(), run.clone()).unwrap();
        assert_eq!(number, 4);
        // The same mix again, a lock changed: the same airfoil and run.
        let mut relocked = run.clone();
        relocked.sources_mut().unwrap()[1].locked = true;
        assert_eq!(project.add_mix(outline.clone(), relocked).unwrap(), (key, 4));
        assert_eq!((project.runs.len(), project.airfoils.len(), project.next_run), (4, 3, 5));
        assert!(project.run(4).unwrap().sources().unwrap()[1].locked);
        // Of other weights: another airfoil and run.
        let (other_outline, other_run) = store([0.5, 0.5], &sources);
        let (other_key, other) = project.add_mix(other_outline, other_run).unwrap();
        assert_ne!((other_key, other), (key, 4));
        project.runs.retain(|r| r.number != other);
        project.airfoils.retain(|a| a.key != other_key);

        let mixed = |p: &ProjectFile| p.run(4).unwrap().clone();
        assert_eq!(resolve_sources(&project, &mixed(&project)), [SourceFit::Run(1), SourceFit::Run(3)]);
        assert_eq!(resolve_sources(&project, project.run(1).unwrap()), [], "no mix");
        // Run 1 deleted: the newest fit of its airfoil, by name.
        project.runs.retain(|r| r.number != 1);
        assert_eq!(resolve_sources(&project, &mixed(&project)), [SourceFit::Fallback(2), SourceFit::Run(3)]);
        // Run 3 fitted again into another group: gone, and its airfoil
        // has no fit of the mix's group.
        let at = project.runs.iter().position(|r| r.number == 3).unwrap();
        project.runs[at] = Arc::new(fitted(3, kb, &crate::project::model::tests::curve(), "2026-12-07T12:00:00.000000+01:00"));
        assert_eq!(resolve_sources(&project, &mixed(&project)), [SourceFit::Fallback(2), SourceFit::NoFit(kb)]);
        // The run there says the airfoil, whatever that is called now and
        // whichever other has its old name (review finding 168).
        let held = project.clone();
        Arc::make_mut(project.airfoils.iter_mut().find(|a| a.key == kb).unwrap()).outline.filename = "renamed".into();
        assert_eq!(resolve_sources(&project, &mixed(&project)), [SourceFit::Fallback(2), SourceFit::NoFit(kb)]);
        let other = project.add_airfoil(named("naca0012"));
        project.runs.push(Arc::new(fitted(5, other, &b, "2026-12-07T13:00:00.000000+01:00")));
        assert_eq!(resolve_sources(&project, &mixed(&project)), [SourceFit::Fallback(2), SourceFit::NoFit(kb)]);
        project.runs.push(Arc::new(fitted(6, kb, &b, "2026-12-07T09:00:00.000000+01:00")));
        assert_eq!(resolve_sources(&project, &mixed(&project)), [SourceFit::Fallback(2), SourceFit::Fallback(6)]);
        project = held;
        // Its airfoil deleted too: missing.
        project.runs.retain(|r| r.airfoil != kb);
        project.airfoils.retain(|a| a.key != kb);
        assert_eq!(resolve_sources(&project, &mixed(&project)), [SourceFit::Fallback(2), SourceFit::Missing]);

        // Updated in place: the airfoil keeps its key, the run its number.
        let (new_outline, new_run) = store([0.3, 0.7], &sources);
        assert_eq!(project.mix_update_refusal(4, &new_outline, &sources), None);
        let before = project.clone();
        assert_eq!(project.replace_mix(4, new_outline.clone(), new_run.clone()).unwrap(), key);
        assert_eq!((project.runs.len(), project.airfoils.len(), project.next_run), (before.runs.len(), before.airfoils.len(), before.next_run));
        assert_eq!(project.airfoil(key).unwrap().outline, new_outline);
        let updated = project.run(4).unwrap();
        assert_eq!((updated.airfoil, updated.search, &updated.result, &updated.origin), (key, None, &new_run.result, &new_run.origin));
        // Refused: of itself, of no mix, of a run not there, of an airfoil
        // with another run; the project unchanged.
        let own = vec![MixSource { run: Some(4), name: "Mix".into(), weight: 1.0, locked: false }];
        assert_eq!(project.mix_update_refusal(4, &outline, &own).as_deref(), Some("a mix cannot be one of its own sources"));
        assert_eq!(project.mix_update_refusal(2, &outline, &sources).as_deref(), Some("run 2 is not a mix"));
        assert_eq!(project.mix_update_refusal(9, &outline, &sources).as_deref(), Some("run 9 is no longer in the project"));
        project.runs.push(Arc::new(fitted(5, key, &a, "2026-12-07T13:00:00.000000+01:00")));
        project.next_run = 6;
        let reason = "Mix of naca2412 and naca0012 has runs besides its mix, fitted to the outline that updating the mix would replace";
        assert_eq!(project.mix_update_refusal(4, &outline, &sources).as_deref(), Some(reason));
        let kept = project.clone();
        assert_eq!(project.replace_mix(4, outline, run).unwrap_err().0, reason);
        assert_eq!(project, kept);
    }

    /// A mix added or updated is taken back and again as it was: its
    /// airfoil's key, its run's number, its outline and curve; an
    /// alignment chosen since stays. No number is given twice.
    #[test]
    fn a_mix_stored_is_taken_back_and_again() {
        use crate::project::{AlignTo, StoreStep};
        let (mut project, store) = two_fitted();
        let before = project.clone();
        let (outline, run) = store([0.6, 0.4], "Mix");
        let mut add = StoreStep::add(&mut project, outline, run).unwrap();
        let (key, number) = add.place();
        assert_eq!((number, add.name()), (3, "Mix"));
        let added = project.clone();
        add.take(&mut project, true).unwrap();
        assert_eq!(project, ProjectFile { next_run: 4, next_key: added.next_key, ..before.clone() }, "the numbers stay given");
        assert_eq!(add.refusal(&project, true).as_deref(), Some("run 3 is no longer in the project"));
        // An airfoil added meanwhile takes another key; the mix comes back
        // to its place.
        let other = project.add_airfoil(named("naca4415"));
        assert_ne!(other, key);
        add.take(&mut project, false).unwrap();
        assert_eq!((&project.runs, &project.airfoils[..3]), (&added.runs, &added.airfoils[..]));
        assert_eq!(add.refusal(&project, false).as_deref(), Some("run 3 is in the project already"));

        // Updated, then aligned: the update taken back keeps the alignment.
        let (outline, run) = store([0.3, 0.7], "Other");
        let mut update = StoreStep::update(&mut project, number, outline, run).unwrap();
        assert_eq!((update.place(), update.name()), ((key, number), "Other"));
        let updated = project.clone();
        // The step before it does not take the update away.
        assert_eq!(add.refusal(&project, true).as_deref(), Some("run 3 was changed since"));
        update.take(&mut project, true).unwrap();
        assert_eq!((&project.runs, &project.airfoils[..3]), (&added.runs, &added.airfoils[..]));
        update.take(&mut project, false).unwrap();
        assert_eq!(project, updated);
        project.align(&[key].into(), &Default::default(), Some(AlignTo::Data));
        update.take(&mut project, true).unwrap();
        let (airfoil, run) = (project.airfoil(key).unwrap(), project.run(number).unwrap());
        assert_eq!((airfoil.align, run.aligned_to()), (Some(AlignTo::Data), Some(AlignTo::Data)));
        assert_eq!((&airfoil.outline, &run.result), (&added.airfoil(key).unwrap().outline, &added.run(number).unwrap().result));
        assert_eq!(run.transform, project.transform_for(run, Some(AlignTo::Data)), "on its own chord");
        // Added, aligned and taken back, it comes back aligned.
        add.take(&mut project, true).unwrap();
        assert!(project.airfoil(key).is_none() && project.run(number).is_none());
        add.take(&mut project, false).unwrap();
        assert_eq!(project.run(number).unwrap().aligned_to(), Some(AlignTo::Data));
    }

    /// A mix added again takes the place of the run it is already, and its
    /// alignment with it, on its own chord, though its airfoil lies as
    /// stored.
    #[test]
    fn a_mix_added_again_keeps_the_alignment_of_its_run() {
        use crate::project::AlignTo;
        let (mut project, store) = two_fitted();
        let (outline, run) = store([0.6, 0.4], "Mix");
        let (key, number) = project.add_mix(outline.clone(), run.clone()).unwrap();
        project.align(&Default::default(), &[number].into(), Some(AlignTo::Curve));
        assert_eq!(project.add_mix(outline, run).unwrap(), (key, number));
        let run = project.run(number).unwrap();
        assert_eq!((project.airfoil(key).unwrap().align, run.aligned_to()), (None, Some(AlignTo::Curve)));
        assert_eq!(run.transform, project.transform_for(run, Some(AlignTo::Curve)));
    }

    /// A step is refused, the project unchanged, where something made
    /// since would go with the mix or lose what it is of.
    #[test]
    fn a_mix_stored_is_not_taken_back_from_under_what_was_made_since() {
        use crate::project::StoreStep;
        let (mut project, store) = two_fitted();
        let (outline, run) = store([0.6, 0.4], "Mix");
        let mut add = StoreStep::add(&mut project, outline.clone(), run.clone()).unwrap();
        let (key, number) = add.place();
        let added = project.clone();
        let refused = |step: &mut StoreStep, project: &mut ProjectFile, back: bool, why: &str| {
            let kept = project.clone();
            assert_eq!(step.refusal(project, back).as_deref(), Some(why));
            assert_eq!(step.take(project, back).unwrap_err().0, why);
            assert_eq!(*project, kept);
        };
        // A fit of its airfoil; a search.
        project.runs.push(Arc::new(fitted(4, key, &naca_fit("2412", 8, KnotPlacement::Uniform), "2026-12-07T13:00:00.000000+01:00")));
        refused(&mut add, &mut project, true, "Mix has other runs now");
        project = added.clone();
        project.searches.push(Arc::new(crate::project::model::tests::search(1, key)));
        refused(&mut add, &mut project, true, "Mix has other runs now");
        // A source of another mix.
        project = added.clone();
        let (of_it, mut mix_of_it) = store([0.2, 0.8], "Mix of the mix");
        mix_of_it.sources_mut().unwrap()[0].run = Some(number);
        project.add_mix(of_it, mix_of_it).unwrap();
        refused(&mut add, &mut project, true, "run 3 is a source of the mix Mix of the mix");
        // Its run deleted, its airfoil kept; then both.
        project = added.clone();
        project.runs.retain(|r| r.number != number);
        refused(&mut add, &mut project, true, "run 3 is no longer in the project");
        refused(&mut add, &mut project, false, "Mix is in the project already");
        // The mix added once more goes to the airfoil that stayed: taken
        // back, the run alone goes, the airfoil's own fits or not.
        let mut again = StoreStep::add(&mut project, outline, run).unwrap();
        assert_eq!((again.place(), again.changes_airfoil()), ((key, 4), false));
        project.runs.push(Arc::new(fitted(5, key, &naca_fit("2412", 8, KnotPlacement::Uniform), "2026-12-07T13:00:00.000000+01:00")));
        again.take(&mut project, true).unwrap();
        assert!(project.run(4).is_none() && project.run(5).is_some() && project.airfoil(key).is_some());
        again.take(&mut project, false).unwrap();
        assert_eq!(project.runs.iter().map(|r| r.number).collect::<Vec<_>>(), [1, 2, 4, 5]);
        // Taken back, its name given to another airfoil meanwhile.
        project = added.clone();
        add.take(&mut project, true).unwrap();
        project.add_airfoil(Outline { name: String::new(), filename: "Mix".into(), ..named("naca4415") });
        refused(&mut add, &mut project, false, "another airfoil is called Mix now");
    }

    /// An update that keeps the outline's points (a new name, a lock) is
    /// stored in place also beside another run of the mix's airfoil, which
    /// was fitted to those points, and is taken back and again there; one
    /// of other points is refused.
    #[test]
    fn a_new_name_or_lock_is_stored_beside_other_runs() {
        use crate::project::StoreStep;
        let (mut project, store) = two_fitted();
        let (outline, run) = store([0.6, 0.4], "Mix");
        let (key, number) = project.add_mix(outline.clone(), run.clone()).unwrap();
        project.runs.push(Arc::new(fitted(4, key, &naca_fit("2412", 8, KnotPlacement::Uniform), "2026-12-07T13:00:00.000000+01:00")));
        project.next_run = 5;
        let renamed = Outline { name: "Root".into(), ..outline.clone() };
        let mut relocked = run.clone();
        relocked.sources_mut().unwrap()[0].locked = true;
        assert_eq!(project.mix_update_refusal(number, &renamed, relocked.sources().unwrap()), None);
        let mut step = StoreStep::update(&mut project, number, renamed.clone(), relocked.clone()).unwrap();
        assert!(step.changes_airfoil() && !step.replaces_points());
        let (airfoil, mixed) = (project.airfoil(key).unwrap(), project.run(number).unwrap());
        assert_eq!((&airfoil.outline, &mixed.origin, &mixed.result), (&renamed, &relocked.origin, &run.result));
        assert!(project.run(4).is_some_and(|r| r.airfoil == key));
        let updated = project.clone();
        step.take(&mut project, true).unwrap();
        assert_eq!((&project.airfoil(key).unwrap().outline, &project.run(number).unwrap().origin), (&outline, &run.origin));
        step.take(&mut project, false).unwrap();
        assert_eq!(project, updated);
        // Other points: refused, the project unchanged.
        let (other, other_run) = store([0.3, 0.7], "Root");
        let kept = project.clone();
        let reason = "Root has runs besides its mix, fitted to the outline that updating the mix would replace";
        assert_eq!(project.replace_mix(number, other, other_run).unwrap_err().0, reason);
        assert_eq!(project, kept);
    }

    /// A mix deleted takes its airfoil along, taken back both are as they
    /// were; an airfoil with a fit of its own stays, and a mix made of the
    /// one deleted does not keep it.
    #[test]
    fn a_mix_deleted_is_put_back_and_deleted_again() {
        use crate::project::{StoreKind, StoreStep};
        let (mut project, store) = two_fitted();
        let before = project.clone();
        let (outline, run) = store([0.6, 0.4], "Mix");
        let (key, number) = project.add_mix(outline, run).unwrap();
        let (of_it, mut mix_of_it) = store([0.2, 0.8], "Mix of the mix");
        mix_of_it.sources_mut().unwrap()[0].run = Some(number);
        project.add_mix(of_it, mix_of_it).unwrap();
        let added = project.clone();
        let mut delete = StoreStep::delete(&mut project, number).unwrap();
        assert_eq!((delete.kind(), delete.place(), delete.name()), (StoreKind::Deleted, (key, number), "Mix"));
        let deleted = project.clone();
        assert!(project.run(number).is_none() && project.airfoil(key).is_none());
        assert_eq!((project.runs.len(), project.airfoils.len()), (before.runs.len() + 1, before.airfoils.len() + 1));
        delete.take(&mut project, true).unwrap();
        assert_eq!(project, added);
        delete.take(&mut project, false).unwrap();
        assert_eq!(project, deleted);
        // A fit of its airfoil: the mix goes alone.
        project = added.clone();
        project.runs.push(Arc::new(fitted(9, key, &naca_fit("2412", 8, KnotPlacement::Uniform), "2026-12-07T13:00:00.000000+01:00")));
        let mut delete = StoreStep::delete(&mut project, number).unwrap();
        assert!(project.run(number).is_none() && project.airfoil(key).is_some() && project.run(9).is_some());
        delete.take(&mut project, true).unwrap();
        assert!(project.run(number).is_some());
        // A fit is no mix to delete.
        assert_eq!(StoreStep::delete(&mut project, 1).unwrap_err().0, "run 1 is not a mix");
    }

    /// A source whose run is gone takes no airfoil that another source has,
    /// whichever comes first: with two airfoils of one name it is its own,
    /// without a fit where it has none left, else missing (review finding
    /// 162). It takes neither the mix's own airfoil nor a mix made of the mix.
    #[test]
    fn a_source_takes_no_airfoil_another_has() {
        let (mut project, store) = two_fitted();
        let (first, twin) = (project.airfoils[0].key, project.add_airfoil(Outline { name: "again".into(), ..named("naca0012") }));
        assert_eq!(project.airfoil(twin).unwrap().outline.display_name(), "naca0012");
        let fit = project.run(2).unwrap().result.clone();
        for (number, date) in [(3, "2026-12-07T10:40:00.000000+01:00"), (4, "2026-12-07T10:50:00.000000+01:00")] {
            project.runs.push(Arc::new(fitted(number, twin, &fit, date)));
        }
        let (outline, mut run) = store([0.6, 0.4], "Mix");
        let source = |run, weight| MixSource { run, name: "naca0012".into(), weight, locked: false };
        run.origin = Origin::Mix(vec![source(Some(2), 0.3), source(Some(3), 0.3), MixSource { name: "naca2412".into(), ..source(Some(1), 0.4) }]);
        project.next_run = 5;
        let (own, number) = project.add_mix(outline, run).unwrap();
        let found = |p: &ProjectFile| resolve_sources(p, p.run(number).unwrap());
        assert_eq!(found(&project), [SourceFit::Run(2), SourceFit::Run(3), SourceFit::Run(1)]);
        let other = project.airfoils[1].key;
        project.runs.retain(|r| r.number != 2);
        assert_eq!(found(&project), [SourceFit::NoFit(other), SourceFit::Run(3), SourceFit::Run(1)]);
        // The mix called as they are is none of them.
        let named_so = project.airfoils.iter().position(|a| a.key == own).unwrap();
        Arc::make_mut(&mut project.airfoils[named_so]).outline.name = "naca0012".into();
        project.airfoils.retain(|a| a.key != other);
        assert_eq!(found(&project), [SourceFit::Missing, SourceFit::Run(3), SourceFit::Run(1)]);
        // Both runs gone: one airfoil is one source's.
        project.runs.retain(|r| r.number != 3);
        assert_eq!(found(&project), [SourceFit::Fallback(4), SourceFit::Missing, SourceFit::Run(1)]);
        // A mix of this mix, on the airfoil of a source, does not stand in.
        project.runs.retain(|r| r.number != 1);
        let of_mix = Run { origin: Origin::Mix(vec![source(Some(number), 1.0)]), ..fitted(6, first, &fit, "2026-12-07T11:00:00.000000+01:00") };
        project.runs.push(Arc::new(of_mix));
        assert_eq!(found(&project)[2], SourceFit::NoFit(first));
    }

    /// A mix is not updated to one made of itself by way of another mix (or
    /// several); a name or a lock is still written into one a project holds
    /// so already (review finding 165).
    #[test]
    fn mixes_are_not_made_of_each_other() {
        let (mut project, store) = two_fitted();
        let (outline, run) = store([0.6, 0.4], "A");
        let (_, a) = project.add_mix(outline.clone(), run.clone()).unwrap();
        let of = |number| vec![MixSource { run: Some(number), name: "source".into(), weight: 1.0, locked: false }];
        let mut last = a;
        for (k, name) in ["B", "C"].into_iter().enumerate() {
            let (outline, run) = store([0.5 - 0.1 * k as f64, 0.5 + 0.1 * k as f64], name);
            last = project.add_mix(outline, Run { origin: Origin::Mix(of(last)), ..run }).unwrap().1;
        }
        let (other, _) = store([0.2, 0.8], "A");
        for source in [a, a + 1, last] {
            assert_eq!(project.mix_update_refusal(a, &other, &of(source)).as_deref(), Some("a mix cannot be one of its own sources"), "{source}");
        }
        assert_eq!(project.mix_update_refusal(last, &other, &of(a)), None);
        // A project that holds such mixes already: neither changed nor
        // kept from a name and a lock.
        let at = project.runs.iter().position(|r| r.number == a).unwrap();
        Arc::make_mut(&mut project.runs[at]).origin = Origin::Mix(of(last));
        let locked = vec![MixSource { locked: true, ..of(last).remove(0) }];
        assert_eq!(project.mix_update_refusal(a, &Outline { name: "Root".into(), ..outline }, &locked), None);
        assert!(project.mix_update_refusal(a, &other, &locked).is_some());
    }

    /// A project of two airfoils with a fit each (runs 1 and 2), and what
    /// stores a mix of them by two weights, under a name.
    fn two_fitted() -> (ProjectFile, impl Fn([f64; 2], &str) -> (Outline, Run)) {
        let (a, b) = (naca_fit("2412", 10, KnotPlacement::Free), naca_fit("0012", 9, KnotPlacement::Uniform));
        let mut project = ProjectFile::default();
        let (ka, kb) = (project.add_airfoil(named("naca2412")), project.add_airfoil(named("naca0012")));
        project.runs.push(Arc::new(fitted(1, ka, &a, "2026-12-07T10:00:00.000000+01:00")));
        project.runs.push(Arc::new(fitted(2, kb, &b, "2026-12-07T10:30:00.000000+01:00")));
        project.next_run = 3;
        let store = move |weights: [f64; 2], name: &str| {
            let fit = mix(&[(&a, weights[0]), (&b, weights[1])]).unwrap();
            let source = |run, name: &str, weight| MixSource { run: Some(run), name: name.into(), weight, locked: false };
            stored_mix(&fit, vec![source(1, "naca2412", weights[0]), source(2, "naca0012", weights[1])], name, 41, &[]).unwrap()
        };
        (project, store)
    }
}
