//! Batch conversion: fitting every airfoil file of a folder.
//!
//! Each file is read as the load window reads it, with every correction,
//! and placed in the batch's [`LoadFrame`] (by default where the file has
//! it, in its units); a tolerance is in chords of each airfoil, so one
//! tolerance means the same for files of any size or units.

use std::path::{Path, PathBuf};

use bspline_varpro::numfmt::{exponent, general};
use bspline_varpro::KnotPlacement;

use crate::analysis::default_tolerance;
use crate::geometry::AirfoilData;
use crate::io::{decode, parse_airfoil_file, parse_airfoil_text, spline_data_text, LoadFrame, ParsedAirfoil, SplineFile};
use crate::models::{OptimizationConfig, OptimizerType, Parameterization, SplineConfig};
use crate::optimize::{run_optimization, Monitor, RawResult};
use crate::{bail, Error, Result};

/// The settings of a new window, against which output names are made: the
/// defaults of the models.
pub fn reference_settings() -> (SplineConfig, OptimizationConfig) {
    (SplineConfig::default(), OptimizationConfig::default())
}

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

/// The batch output file of `stem` fitted with these settings, read in
/// `frame`: the degree always, every other setting when it differs from a
/// new window's, and the frame when it is not the file's own, so two
/// different settings never write the same file
/// (`naca0012.deg5.n30.s3.G2-C1.tol1e-4.spline.dat`,
/// `naca0012.deg5.normalized.aligned.spline.dat`). The tolerance is in
/// chords.
pub fn output_name(stem: &str, config: &SplineConfig, opt: &OptimizationConfig, auto_tolerance: bool, frame: LoadFrame) -> String {
    let (reference, reference_opt) = reference_settings();
    let mut parts = vec![stem.to_string(), format!("deg{}", config.degree)];
    if config.num_control_points != reference.num_control_points {
        parts.push(format!("n{}", config.num_control_points));
    }
    if config.num_sections != reference.num_sections {
        parts.push(format!("s{}", config.num_sections));
    }
    let specs = config.junction_specs();
    if !specs.is_empty() && specs.iter().any(|s| s != "G3") {
        let all_equal = specs.iter().all(|s| *s == specs[0]);
        parts.push(if all_equal { specs[0].clone() } else { specs.join("-") });
    }
    // A search for Bezier sections is another search; a fixed-count fit is
    // the fit its degree and count name.
    if config.bezier && opt.tolerance.is_some() {
        parts.push("bezier".into());
    }
    if config.split_at_corners != reference.split_at_corners {
        parts.push(if config.split_at_corners { "corners" } else { "no-corners" }.into());
    }
    if opt.optimizer != reference_opt.optimizer {
        parts.push(match opt.optimizer {
            OptimizerType::DirectLsq => "lsq".into(),
            other => other.value().into(),
        });
        if opt.parameterization != Parameterization::Centripetal {
            parts.push(opt.parameterization.value().replace('_', "-"));
        }
    }
    if let Some(t) = opt.tolerance {
        parts.push(if auto_tolerance { "tol-auto".into() } else { format!("tol{}", num(t)) });
        if opt.tolerance_metric == crate::models::ToleranceMetric::RmsDeviation {
            parts.push("rms".into());
        }
    }
    if opt.knot_placement != reference_opt.knot_placement {
        parts.push(format!("knots-{}", crate::models::placement_value(opt.knot_placement)));
    }
    if opt.knot_placement == KnotPlacement::Free && opt.min_knot_gap != reference_opt.min_knot_gap {
        parts.push(format!("gap{}", num(opt.min_knot_gap)));
    }
    if opt.smoothing_weight != reference_opt.smoothing_weight {
        parts.push(format!("smooth{}", num(opt.smoothing_weight)));
    }
    if opt.optimize_le_position {
        parts.push("free-le".into());
    }
    if frame.normalize {
        parts.push("normalized".into());
    }
    if frame.align {
        parts.push("aligned".into());
    }
    parts.join(".") + ".spline.dat"
}

/// The airfoil files of a folder (not recursive), sorted by name: names
/// ending in `.dat` that are not spline files.
pub fn airfoil_files(folder: &Path) -> Result<Vec<String>> {
    let entries = std::fs::read_dir(folder).map_err(|e| Error::new(e.to_string()))?;
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| is_airfoil_file(n))
        .collect();
    names.sort();
    Ok(names)
}

/// Whether a file name is a batch's airfoil: `.dat`, not a spline file.
pub fn is_airfoil_file(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".dat") && !lower.contains(".spline.")
}

/// What happened to one file of a batch.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// The target file exists already.
    Skipped(PathBuf),
    /// Fitted and written.
    Done(RawResult),
    /// The monitor asked to stop.
    Cancelled,
}

/// A file read for a batch, ready to fit.
pub struct BatchItem {
    pub airfoil: AirfoilData,
    pub output: PathBuf,
    /// Mistakes the reader removed from the file (the corrected points are
    /// fitted, as the window's default).
    pub corrections: usize,
}

/// Reads one source file, placed in `frame`, and names its output in
/// `target`.
pub fn prepare(
    source: &Path,
    target: &Path,
    config: &SplineConfig,
    opt: &OptimizationConfig,
    auto_tolerance: bool,
    frame: LoadFrame,
) -> Result<BatchItem> {
    let file_name = source.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    prepare_parsed(parse_airfoil_file(source)?, &file_name, target, config, opt, auto_tolerance, frame)
}

/// [`prepare`] for a file already read (the browser reads a batch's files
/// first): its name and contents.
pub fn prepare_bytes(
    name: &str,
    bytes: &[u8],
    target: &Path,
    config: &SplineConfig,
    opt: &OptimizationConfig,
    auto_tolerance: bool,
    frame: LoadFrame,
) -> Result<BatchItem> {
    let file_name = Path::new(name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    prepare_parsed(parse_airfoil_text(&decode(bytes), Some(&file_name)), &file_name, target, config, opt, auto_tolerance, frame)
}

fn prepare_parsed(
    parsed: Option<ParsedAirfoil>,
    file_name: &str,
    target: &Path,
    config: &SplineConfig,
    opt: &OptimizationConfig,
    auto_tolerance: bool,
    frame: LoadFrame,
) -> Result<BatchItem> {
    let Some(parsed) = parsed else { bail!("Failed to parse") };
    let file_name = file_name.to_string();
    let (coords, precision) = parsed.corrected(frame);
    let name = parsed.name.unwrap_or_else(|| file_name.clone());
    let corrections = parsed.cleanup.findings.len();
    let airfoil = AirfoilData::new(coords, config.split(), &file_name, &name, precision)?;
    let stem = if file_name.is_empty() { &name } else { &file_name };
    let output = target.join(output_name(stem, config, opt, auto_tolerance, frame));
    Ok(BatchItem { airfoil, output, corrections })
}

/// Fits one prepared file and writes its spline (in the units of its
/// points; its tolerance is in chords).
pub fn convert(
    item: &BatchItem,
    config: &SplineConfig,
    opt: &OptimizationConfig,
    auto_tolerance: bool,
    monitor: &mut dyn Monitor,
    cancelled: impl Fn() -> bool,
) -> Result<Outcome> {
    if item.output.exists() {
        return Ok(Outcome::Skipped(item.output.clone()));
    }
    let mut opt = opt.clone();
    if opt.tolerance.is_some() && auto_tolerance {
        opt.tolerance = Some(default_tolerance(&item.airfoil.coordinates, item.airfoil.precision));
    }
    let result = run_optimization(config, &opt, &item.airfoil, monitor)?;
    if cancelled() {
        return Ok(Outcome::Cancelled);
    }
    if !result.success {
        bail!("Optimizer did not converge: {}", result.message);
    }
    write_result(item, config, &result)?;
    Ok(Outcome::Done(result))
}

/// Writes the fitted spline of a batch item (with 12 decimals).
pub fn write_result(item: &BatchItem, config: &SplineConfig, result: &RawResult) -> Result<()> {
    let text = result_text(item, config, result)?;
    std::fs::write(&item.output, text).map_err(|e| Error::new(e.to_string()))
}

/// The text [`write_result`] writes.
pub fn result_text(item: &BatchItem, config: &SplineConfig, result: &RawResult) -> Result<String> {
    let a = &item.airfoil;
    let spline = SplineFile {
        name: if a.name.is_empty() { a.filename.clone() } else { a.name.clone() },
        degree: Some(result.degree),
        control_points: result.section_control_points.clone(),
        knots: result.section_knots.clone(),
        continuity: Some(config.seam_specs(&a.seams)),
    };
    spline_data_text(&spline, Some(12))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A batch has one section count for every file, which alone places
    /// the junctions; a file whose junction sits on a corner (a sharp nose
    /// under two sections) is joined there with G0, unless the settings
    /// leave corners alone. A corner without a junction on it is not cut at.
    #[test]
    fn files_are_joined_at_their_own_corners() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, points: &[crate::Vec2]| {
            let rows: String = points.iter().map(|p| format!("{:.6} {:.6}
", p.x, p.y)).collect();
            std::fs::write(dir.path().join(name), format!("{name}
{rows}")).unwrap();
        };
        write("sharp.dat", &crate::geometry::tests::wedge(0.02, None));
        write("ridge.dat", &crate::geometry::tests::saratov());
        write("round.dat", &bspline_varpro::airfoil::Naca4::new("2412", true).unwrap().points(41));
        let opt = OptimizationConfig::default();
        let config = SplineConfig { num_control_points: 8, ..SplineConfig::default() };
        let cut = |config: &SplineConfig| {
            ["sharp.dat", "ridge.dat", "round.dat"].map(|name| {
                let a = prepare(&dir.path().join(name), dir.path(), config, &opt, false, LoadFrame::default()).unwrap().airfoil;
                (a.section_sizes(), a.seams.iter().map(|s| s.corner).collect::<Vec<_>>())
            })
        };
        let sizes = ["[51, 51]", "[15, 15]", "[41, 41]"].map(String::from);
        assert_eq!(cut(&config), [(sizes[0].clone(), vec![true]), (sizes[1].clone(), vec![false]), (sizes[2].clone(), vec![false])]);
        let plain = SplineConfig { split_at_corners: false, ..config.clone() };
        assert_eq!(cut(&plain), sizes.clone().map(|s| (s, vec![false])));
        // One section has no junction to sit on the sharp nose.
        let one = SplineConfig { num_sections: 1, ..config.clone() };
        assert_eq!(cut(&one).map(|c| c.0), ["[101]", "[29]", "[81]"]);
        let item = prepare(&dir.path().join("sharp.dat"), dir.path(), &config, &opt, false, LoadFrame::default()).unwrap();
        let Outcome::Done(result) = convert(&item, &config, &opt, false, &mut crate::optimize::Unmonitored, || false).unwrap() else {
            panic!("not fitted");
        };
        assert_eq!(result.section_control_points.iter().map(Vec::len).collect::<Vec<_>>(), [8, 8]);
        // The file names the junction as it is joined.
        assert!(result_text(&item, &config, &result).unwrap().contains("G0"));
        assert!(dir.path().join("sharp.deg5.n8.spline.dat").exists());
    }

    /// A batch reads each file where the file has it, in its units, unless
    /// its frame asks for Normalize or Align, which the output name then
    /// says; its tolerance is in chords, so a millimetre file is fitted as
    /// its unit-chord file is.
    #[test]
    fn a_millimetre_file_is_fitted_in_its_units_to_a_tolerance_in_chords() {
        let dir = tempfile::tempdir().unwrap();
        let naca = bspline_varpro::airfoil::Naca4::new("2412", true).unwrap().points(41);
        let write = |name: &str, points: &[crate::Vec2], decimals: usize| {
            let rows: String = points.iter().map(|p| format!("{:.*} {:.*}\n", decimals, p.x, decimals, p.y)).collect();
            std::fs::write(dir.path().join(name), format!("{name}\n{rows}")).unwrap();
        };
        write("unit.dat", &naca, 6);
        let mm: Vec<crate::Vec2> = naca.iter().map(|p| p * 250.0 + crate::Vec2::new(40.0, 10.0)).collect();
        write("mm.dat", &mm, 4);
        let config = SplineConfig::default();
        let opt = OptimizationConfig { tolerance: Some(1e-5), ..OptimizationConfig::default() };
        let frames = [LoadFrame::default(), LoadFrame { normalize: true, align: false }, LoadFrame { normalize: true, align: true }];
        let item = |name: &str, frame: LoadFrame| prepare(&dir.path().join(name), dir.path(), &config, &opt, false, frame).unwrap();
        // Where the file has it, in millimetres, with its decimals.
        let raw = item("mm.dat", frames[0]);
        assert_eq!((raw.airfoil.coordinates[0], raw.airfoil.precision), (crate::Vec2::new(290.0, 10.0), 4));
        assert!((raw.airfoil.chord_frame().length - 250.0).abs() < 1e-9);
        let normalized = item("mm.dat", frames[1]);
        assert!((normalized.airfoil.coordinates[0] - crate::Vec2::new(1.0, 0.0)).norm() < 1e-12, "{:?}", normalized.airfoil.coordinates[0]);
        assert_eq!(normalized.airfoil.precision, 6);
        let names: Vec<String> = frames.map(|f| item("mm.dat", f).output.file_name().unwrap().to_string_lossy().into_owned()).to_vec();
        assert_eq!(names, ["mm.deg5.tol1e-5.spline.dat", "mm.deg5.tol1e-5.normalized.spline.dat", "mm.deg5.tol1e-5.normalized.aligned.spline.dat"]);
        assert_eq!(output_name("x", &config, &OptimizationConfig::default(), false, LoadFrame { normalize: false, align: true }), "x.deg5.aligned.spline.dat");
        // The same tolerance in chords: the same control points, and the
        // spline written in millimetres.
        let fit = |item: &BatchItem| match convert(item, &config, &opt, false, &mut crate::optimize::Unmonitored, || false).unwrap() {
            Outcome::Done(result) => result,
            other => panic!("{other:?}"),
        };
        let (a, b) = (fit(&raw), fit(&item("unit.dat", frames[0])));
        let (s, t) = (a.search.as_ref().unwrap(), b.search.as_ref().unwrap());
        assert_eq!((s.count, s.met), (t.count, t.met));
        // The files round differently (1e-4 of 250 is 4e-7 of the chord).
        assert!(s.met && (s.max_deviation - t.max_deviation).abs() < 0.1 * t.max_deviation, "{} {}", s.max_deviation, t.max_deviation);
        assert!((a.section_control_points[0][0] - crate::Vec2::new(290.0, 10.0)).norm() < 1e-9);
        // The automatic tolerance is in chords too.
        let auto = crate::analysis::default_tolerance(&raw.airfoil.coordinates, raw.airfoil.precision);
        let length = bspline_varpro::airfoil::default_tolerance(&raw.airfoil.coordinates, Some(4));
        assert!(length >= 1e-4 && (auto - length / 250.0).abs() < 1e-15 * auto, "{auto} {length}");
    }

    /// Batch convert with both boxes places every file as the load window
    /// does: its point farthest from the trailing-edge midpoint exactly on
    /// (0, 0) and that midpoint on (1, 0), cambered, tilted, in millimetres
    /// or in percent.
    #[test]
    fn both_boxes_place_each_file_on_its_chord_exactly() {
        use crate::geometry::Chord;
        let dir = tempfile::tempdir().unwrap();
        let (sin, cos) = 0.2f64.sin_cos();
        let mut names = vec![];
        for code in ["2412", "4424", "6418"] {
            let unit = bspline_varpro::airfoil::Naca4::new(code, true).unwrap().points(41);
            let files: [(&str, Vec<crate::Vec2>); 4] = [
                ("unit", unit.clone()),
                ("tilted", unit.iter().map(|q| crate::Vec2::new(0.3 + cos * q.x - sin * q.y, -0.1 + sin * q.x + cos * q.y)).collect()),
                ("mm", unit.iter().map(|q| q * 250.0 + crate::Vec2::new(40.0, 10.0)).collect()),
                ("percent", unit.iter().map(|q| q * 100.0).collect()),
            ];
            for (what, points) in files {
                let name = format!("{code}{what}.dat");
                let rows: String = points.iter().map(|p| format!("{:.6} {:.6}\n", p.x, p.y)).collect();
                std::fs::write(dir.path().join(&name), format!("{name}\n{rows}")).unwrap();
                names.push(name);
            }
        }
        let frame = LoadFrame { normalize: true, align: true };
        for name in names {
            let item = prepare(&dir.path().join(&name), dir.path(), &SplineConfig::default(), &OptimizationConfig::default(), false, frame).unwrap();
            let chord = Chord::of(&item.airfoil.coordinates).unwrap();
            assert!(chord.leading.norm() < 1e-12 && (chord.trailing - crate::Vec2::new(1.0, 0.0)).norm() < 1e-12, "{name}: {chord:?}");
            assert_eq!(item.airfoil.chord_frame().along(chord.leading), 0.0, "{name}");
        }
    }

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

    #[test]
    fn output_names() {
        let (spline, opt) = reference_settings();
        assert_eq!(output_name("naca0012", &spline, &opt, false, LoadFrame::default()), "naca0012.deg5.spline.dat");
        let config = SplineConfig {
            num_control_points: 30,
            num_sections: 3,
            junction_continuity: vec!["G2".into(), "C1".into()],
            ..SplineConfig::default()
        };
        let o = OptimizationConfig {
            tolerance: Some(1e-4),
            knot_placement: KnotPlacement::Uniform,
            ..Default::default()
        };
        assert_eq!(output_name("naca0012", &config, &o, false, LoadFrame::default()), "naca0012.deg5.n30.s3.G2-C1.tol1e-4.spline.dat");
        let o = OptimizationConfig {
            tolerance: Some(1e-5),
            knot_placement: KnotPlacement::Free,
            ..Default::default()
        };
        assert_eq!(output_name("naca0012", &spline, &o, true, LoadFrame::default()), "naca0012.deg5.tol-auto.knots-free.spline.dat");
        let gap = OptimizationConfig { knot_placement: KnotPlacement::Free, min_knot_gap: 0.02, ..Default::default() };
        assert_eq!(output_name("x", &spline, &gap, false, LoadFrame::default()), "x.deg5.knots-free.gap0.02.spline.dat");
        let config = SplineConfig {
            degree: 3,
            continuity: crate::models::ContinuityMode::G2,
            geometric_continuity: false,
            ..SplineConfig::default()
        };
        let o = OptimizationConfig {
            optimizer: OptimizerType::DirectLsq,
            parameterization: Parameterization::ArcLength,
            knot_placement: KnotPlacement::Uniform,
            smoothing_weight: 0.01,
            optimize_le_position: true,
            ..Default::default()
        };
        assert_eq!(output_name("x", &config, &o, false, LoadFrame::default()), "x.deg3.C2.lsq.arc-length.smooth0.01.free-le.spline.dat");
        let one = SplineConfig { num_sections: 1, ..spline.clone() };
        assert_eq!(output_name("x", &one, &opt, false, LoadFrame::default()), "x.deg5.s1.spline.dat");
        // Corners left alone, where a new window joins them with G0.
        let smooth = SplineConfig { split_at_corners: false, continuity: crate::models::ContinuityMode::G2, ..spline };
        assert_eq!(output_name("x", &smooth, &opt, false, LoadFrame::default()), "x.deg5.G2.no-corners.spline.dat");
    }
}
