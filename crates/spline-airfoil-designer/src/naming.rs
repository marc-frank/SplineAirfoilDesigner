//! The names of fitted spline files (spec 16) and the airfoil files of a
//! folder.
//!
//! A spline written of a run is named after its airfoil's file and all the
//! settings its fit read, uniformly—default values are written just like
//! any other value, so names stay self-describing even if defaults change.
//! The tolerance is in chords, so one tolerance means the same for files of
//! any size or units.

use std::path::Path;

use bspline_varpro::numfmt::{exponent, general};
use bspline_varpro::KnotPlacement;

use crate::io::LoadFrame;
use crate::models::{junctions_text, OptimizationConfig, OptimizerType, SplineConfig, ToleranceMetric};
use crate::project::Run;
use crate::Result;

/// A number for a file name, the same in every locale: small ones as
/// `1e-4` or `2.5e-5`, others with three significant digits.
pub fn num(v: f64) -> String {
    if v != 0.0 && v.abs() < 1e-2 {
        let text = exponent(v, 2);
        let (mantissa, exp) = text.split_once('e').unwrap();
        let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
        format!("{mantissa}e{}", exp.parse::<i32>().unwrap())
    } else {
        general(v, 3)
    }
}

/// The spline file of `stem` fitted with these settings, read in `frame`:
/// every setting as the fit reads it ([`OptimizationConfig::as_used`]) is
/// named uniformly, default or not, so names never depend on default values
/// (`naca0012.deg5.n10.s2.C3.corners.varpro.knots-uniform.smooth5e-12.spline.dat`,
/// `naca0012.deg5.n30.s3.G2-C1.corners.varpro.tol1e-4.max.knots-uniform.smooth5e-12.spline.dat`,
/// `naca0012.deg5.n10.s2.C3.corners.lsq.centripetal.knots-uniform.spline.dat`:
/// Direct LSQ fits on uniform knots and reads no smoothing weight, whatever
/// was set for VarPro LM). The tolerance is in chords.
pub fn output_name(stem: &str, config: &SplineConfig, opt: &OptimizationConfig, auto_tolerance: bool, frame: LoadFrame) -> String {
    let opt = &opt.as_used(config);
    let mut parts = curve_parts(stem, config);
    // A search for Bezier sections is another search; a fixed-count fit is
    // already defined by its degree and count (n = deg + 1).
    if config.bezier && opt.tolerance.is_some() {
        parts.push("bezier".into());
    }
    parts.push(if config.split_at_corners { "corners" } else { "no-corners" }.into());
    parts.push(match opt.optimizer {
        OptimizerType::VarPro => "varpro".into(),
        OptimizerType::DirectLsq => "lsq".into(),
    });
    if opt.optimizer == OptimizerType::DirectLsq {
        parts.push(opt.parameterization.value().replace('_', "-"));
    }
    if let Some(t) = opt.tolerance {
        parts.push(if auto_tolerance { "tol-auto".into() } else { format!("tol{}", num(t)) });
        parts.push(match opt.tolerance_metric {
            ToleranceMetric::MaxDeviation => "max".into(),
            ToleranceMetric::RmsDeviation => "rms".into(),
        });
    }
    parts.push(format!("knots-{}", crate::models::placement_value(opt.knot_placement)));
    if opt.knot_placement == KnotPlacement::Free {
        parts.push(format!("gap{}", num(opt.min_knot_gap)));
    }
    if opt.optimizer.reads_smoothing() {
        parts.push(format!("smooth{}", num(opt.smoothing_weight)));
    }
    if opt.optimize_le_position {
        parts.push("free-le".into());
    }
    named(parts, frame)
}

/// The spline file of `run`, a run of the airfoil `stem`: named by its
/// settings ([`output_name`]), aligned where the run is. A mix was not
/// fitted: its name says what its curve is, and `mix` for how it was made
/// (`naca4012.deg5.n12.s2.C3.mix.spline.dat`).
pub fn run_output_name(stem: &str, run: &Run) -> String {
    let frame = LoadFrame::aligned(run.transform.is_some());
    let Some(options) = run.options() else {
        let mut parts = curve_parts(stem, &run.spline_config);
        parts.push("mix".into());
        return named(parts, frame);
    };
    output_name(stem, &run.spline_config, options, false, frame)
}

/// The title line of a file written of `run` (None of a fit the project
/// does not hold): the airfoil's name, else its file's. A mix's says that
/// it is one, of which airfoils and by which weights
/// (`naca4412: mix of naca2412 0.600, naca4415 0.400`), the same in every
/// locale.
pub fn title_line(name: &str, filename: &str, run: Option<&Run>) -> String {
    let name = if name.is_empty() { filename } else { name };
    match run.and_then(Run::sources) {
        Some(sources) => {
            let parts: Vec<String> = sources.iter().map(|s| format!("{} {:.3}", s.name, s.weight)).collect();
            format!("{name}: mix of {}", parts.join(", "))
        }
        None => name.to_string(),
    }
}

/// The first parts of a name, what the curve is: its degree, control
/// points a section, sections and continuity.
fn curve_parts(stem: &str, config: &SplineConfig) -> Vec<String> {
    let mut parts = vec![
        stem.to_string(),
        format!("deg{}", config.degree),
        format!("n{}", config.num_control_points),
        format!("s{}", config.num_sections),
    ];
    let specs = config.junction_specs();
    if !specs.is_empty() {
        let all_equal = specs.iter().all(|s| *s == specs[0]);
        parts.push(if all_equal { specs[0].to_string() } else { junctions_text(&specs, "-") });
    }
    parts
}

/// The name of `parts`, with the last ones: the frame the file is in.
fn named(mut parts: Vec<String>, frame: LoadFrame) -> String {
    if frame.normalize {
        parts.push("normalized".into());
    }
    if frame.align {
        parts.push("aligned".into());
    }
    parts.join(".") + ".spline.dat"
}

/// The names of files saved together into one folder, each once: the
/// second of a name gets ` (2)` before its `.spline.dat` (or its
/// extension), the third ` (3)`, and so on, skipping a number another file
/// takes already. Names are told apart as a folder of Windows or macOS
/// tells them, whatever their case, so no file takes another's place there.
pub fn numbered(names: &[String]) -> Vec<String> {
    let key = |n: &str| n.to_lowercase();
    let mut taken: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut out: Vec<String> = Vec::with_capacity(names.len());
    // The plain names first, so that a name made with a number never takes
    // the place of a file that has that name of its own.
    let plain: std::collections::HashSet<String> = names.iter().map(|n| key(n)).collect();
    for name in names {
        if taken.insert(key(name)) {
            out.push(name.clone());
            continue;
        }
        const SPLINE: &str = ".spline.dat";
        let spline_at = name.len().checked_sub(SPLINE.len()).filter(|&at| name.get(at..).is_some_and(|e| e.eq_ignore_ascii_case(SPLINE)));
        let (stem, ext) = match spline_at.or_else(|| name.rfind('.').filter(|&at| at > 0)) {
            Some(at) => name.split_at(at),
            None => (name.as_str(), ""),
        };
        let mut k = 2;
        loop {
            let candidate = format!("{stem} ({k}){ext}");
            if !plain.contains(&key(&candidate)) && taken.insert(key(&candidate)) {
                out.push(candidate);
                break;
            }
            k += 1;
        }
    }
    out
}

/// The airfoil files of a folder (not recursive), sorted by name: names
/// ending in `.dat` that are not spline files.
pub fn airfoil_files(folder: &Path) -> Result<Vec<String>> {
    let entries = std::fs::read_dir(folder).map_err(crate::said::io_error)?;
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| is_airfoil_file(n))
        .collect();
    names.sort();
    Ok(names)
}

/// Whether a file name is an airfoil file: `.dat`, not a spline file.
pub fn is_airfoil_file(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".dat") && !lower.contains(".spline.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Junction;

    #[test]
    fn numbers() {
        let cases = [
            (1e-4, "1e-4"),
            (2.5e-5, "2.5e-5"),
            (0.001, "1e-3"),
            (0.0123, "0.0123"),
            (0.5, "0.5"),
            (1e-6, "1e-6"),
            (3.33333e-7, "3.33e-7"),
        ];
        for (v, text) in cases {
            assert_eq!(num(v), text);
        }
    }

    /// A file's title line is the airfoil's name, else its file's; of a mix
    /// the airfoils mixed follow, in order, each with its weight.
    #[test]
    fn a_title_line_says_what_was_mixed() {
        use crate::project::model::{tests as model, AirfoilKey, MixSource, Origin};
        let mut run = model::run(1, AirfoilKey(1));
        assert_eq!(title_line("NACA 2412", "naca2412", Some(&run)), "NACA 2412");
        assert_eq!(title_line("", "naca2412", None), "naca2412");
        let source = |name: &str, weight| MixSource { run: None, name: name.into(), weight, locked: false };
        run.origin = Origin::Mix(vec![source("naca2412", 0.6), source("e387", 0.0), source("naca4415", 0.4)]);
        assert_eq!(title_line("naea4412", "", Some(&run)), "naea4412: mix of naca2412 0.600, e387 0.000, naca4415 0.400");
    }

    #[test]
    fn names_taken_twice_are_numbered() {
        let names: Vec<String> =
            ["a.deg5.spline.dat", "b.deg5.spline.dat", "a.deg5.spline.dat", "A.deg5.spline.dat", "a.deg5 (2).spline.dat", "notes.txt", "notes.txt"]
                .iter()
                .map(|n| n.to_string())
                .collect();
        assert_eq!(
            numbered(&names),
            [
                "a.deg5.spline.dat",
                "b.deg5.spline.dat",
                "a.deg5 (3).spline.dat",
                "A.deg5 (4).spline.dat",
                "a.deg5 (2).spline.dat",
                "notes.txt",
                "notes (2).txt"
            ]
        );
    }

    #[test]
    fn output_names() {
        let (spline, opt) = (SplineConfig { continuity: Junction::G3, ..SplineConfig::default() }, OptimizationConfig::default());
        assert_eq!(
            output_name("naca0012", &spline, &opt, false, LoadFrame::default()),
            "naca0012.deg5.n10.s2.G3.corners.varpro.knots-uniform.smooth5e-12.spline.dat"
        );
        let config = SplineConfig {
            num_control_points: 30,
            num_sections: 3,
            junction_continuity: vec![Junction::G2, Junction::C1],
            ..SplineConfig::default()
        };
        let o = OptimizationConfig {
            tolerance: Some(1e-4),
            knot_placement: KnotPlacement::Uniform,
            ..Default::default()
        };
        assert_eq!(
            output_name("naca0012", &config, &o, false, LoadFrame::default()),
            "naca0012.deg5.n30.s3.G2-C1.corners.varpro.tol1e-4.max.knots-uniform.smooth5e-12.spline.dat"
        );
        let o = OptimizationConfig {
            tolerance: Some(1e-5),
            tolerance_metric: ToleranceMetric::RmsDeviation,
            knot_placement: KnotPlacement::Free,
            ..Default::default()
        };
        assert_eq!(
            output_name("naca0012", &spline, &o, true, LoadFrame::default()),
            "naca0012.deg5.n10.s2.G3.corners.varpro.tol-auto.rms.knots-free.gap0.05.smooth5e-12.spline.dat"
        );
        let gap = OptimizationConfig { knot_placement: KnotPlacement::Free, min_knot_gap: 0.02, ..Default::default() };
        assert_eq!(
            output_name("x", &spline, &gap, false, LoadFrame::default()),
            "x.deg5.n10.s2.G3.corners.varpro.knots-free.gap0.02.smooth5e-12.spline.dat"
        );
        let config = SplineConfig {
            degree: 3,
            continuity: Junction::C2,
            ..SplineConfig::default()
        };
        let o = OptimizationConfig {
            optimizer: OptimizerType::DirectLsq,
            parameterization: crate::models::Parameterization::ArcLength,
            knot_placement: KnotPlacement::Uniform,
            smoothing_weight: 0.01,
            optimize_le_position: true,
            ..Default::default()
        };
        assert_eq!(
            output_name("x", &config, &o, false, LoadFrame::default()),
            "x.deg3.n10.s2.C2.corners.lsq.arc-length.knots-uniform.free-le.spline.dat"
        );
        // Direct LSQ fits on uniform knots: free knots and their spacing,
        // set for VarPro LM, are not its own.
        let o = OptimizationConfig { knot_placement: KnotPlacement::Free, min_knot_gap: 0.02, ..o };
        assert_eq!(
            output_name("x", &config, &o, false, LoadFrame::default()),
            "x.deg3.n10.s2.C2.corners.lsq.arc-length.knots-uniform.free-le.spline.dat"
        );
        let one = SplineConfig { num_sections: 1, ..spline.clone() };
        assert_eq!(
            output_name("x", &one, &opt, false, LoadFrame::default()),
            "x.deg5.n10.s1.corners.varpro.knots-uniform.smooth5e-12.spline.dat"
        );
        let smooth = SplineConfig { split_at_corners: false, continuity: Junction::G2, ..spline };
        assert_eq!(
            output_name("x", &smooth, &opt, false, LoadFrame::default()),
            "x.deg5.n10.s2.G2.no-corners.varpro.knots-uniform.smooth5e-12.spline.dat"
        );
        assert_eq!(
            output_name("x", &one, &opt, false, LoadFrame { normalize: false, align: true }),
            "x.deg5.n10.s1.corners.varpro.knots-uniform.smooth5e-12.aligned.spline.dat"
        );
        assert_eq!(
            output_name("x", &SplineConfig::default(), &opt, false, LoadFrame { normalize: true, align: true }),
            "x.deg5.n10.s2.C3.corners.varpro.knots-uniform.smooth5e-12.normalized.aligned.spline.dat"
        );
    }
}
