//! Outputs of the Python implementation (frozen in `fixtures/`) reproduced:
//! the airfoil reader on fuzzed files, and the CAD, spline and airfoil
//! files byte for byte (timestamps aside).

use serde_json::Value;
use spline_airfoil_designer::bspline_varpro::export::{merge_curves, to_dxf, to_iges, to_step, Units};
use spline_airfoil_designer::geometry::Chord;
use spline_airfoil_designer::io::{export_airfoil_data, export_spline_data, parse_airfoil_text, LoadFrame, Mistake, SplineFile};
use spline_airfoil_designer::{BSpline, Vec2};

fn points(v: &Value) -> Vec<Vec2> {
    v.as_array().unwrap().iter().map(|p| Vec2::new(p[0].as_f64().unwrap(), p[1].as_f64().unwrap())).collect()
}

fn curve(v: &Value) -> BSpline {
    BSpline {
        degree: v["degree"].as_u64().unwrap() as usize,
        knots: v["knots"].as_array().unwrap().iter().map(|k| k.as_f64().unwrap()).collect(),
        control_points: points(&v["control_points"]),
    }
}

/// Python always normalized what it read, and never turned it; Rust keeps
/// the file's frame unless asked.
const NORMALIZE: LoadFrame = LoadFrame { normalize: true, align: false };

#[test]
fn airfoil_reader_matches_python() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("fixtures/airfoil_texts.json")).unwrap();
    let mut placed_otherwise = 0;
    for (i, case) in cases.iter().enumerate() {
        let mut text = case["text"].as_str().unwrap();
        // Python made every comma a dot in a line with no dot and two fields
        // or more, so it lost the lines in which that dot made a field no
        // number (`1 , 0` became `1 . 0`, `1D+00, -2d-17` became
        // `1D+00. -2d-17`, `(1,00000000, -0,00000000)`); Rust makes a comma
        // a dot only before a digit and reads them. These files with
        // Python's dots read as Python read them.
        let commas_made_dots;
        if [58, 305, 419, 474].contains(&i) {
            commas_made_dots = with_python_commas(text);
            let python = parse_airfoil_text(&commas_made_dots, Some("file")).map_or(0, |p| p.read_points.len());
            assert!(parse_airfoil_text(text, Some("file")).unwrap().read_points.len() > python, "case {i}\n{text}");
            text = &commas_made_dots;
        }
        // Three places, their points written several times, and a mark: Rust
        // finds no point far off among fewer than five places and keeps the
        // mark, which Python dropped. Without the mark's line these files
        // read as Python read them.
        if [0, 52].contains(&i) {
            let read = parse_airfoil_text(text, Some("file")).unwrap();
            assert!(read.cleanup.findings.iter().all(|f| f.mistake != Mistake::FarOff), "case {i}\n{text}");
            text = text.trim_end().strip_suffix("999 999").unwrap();
        }
        // A name that reads as numbers (`0012 64`) before an outline with a
        // point far off it, a mark at its end or point counts that are not
        // its own (3, 161, 288, 452): Python judged that row with the far
        // point, which widened the box of the points, and read it as a point.
        // Rust judges it without the points far off and reads the file as it
        // does with a name in words.
        if [3, 24, 41, 54, 108, 161, 288, 452].contains(&i) {
            let (name, rows) = text.trim_start_matches('\u{feff}').split_once('\n').unwrap();
            let p = parse_airfoil_text(text, Some("file")).unwrap();
            assert_eq!((p.name.as_deref(), case["name"].as_str()), (Some(name), Some("file")), "case {i}\n{text}");
            assert_eq!(p.cleanup.findings.iter().filter(|f| f.mistake == Mistake::FarOff).count(), 1, "case {i}\n{text}");
            assert_eq!(p.coords, parse_airfoil_text(&format!("name\n{rows}"), None).unwrap().coords, "case {i}\n{text}");
            continue;
        }
        let parsed = parse_airfoil_text(text, Some("file"));
        match (&case["coords"], parsed) {
            (Value::Null, None) => {}
            (Value::Null, Some(p)) => panic!("case {i}: Python found no coordinates, Rust {} points\n{text}", p.coords.len()),
            (_, None) => panic!("case {i}: Rust found no coordinates\n{text}"),
            (expected, Some(p)) => {
                assert_eq!(p.name.as_deref(), case["name"].as_str(), "case {i}\n{text}");
                // Rust drops repeated and stray points, which Python keeps,
                // and lists points far off the outline as mistakes, which
                // Python dropped unseen: the points read less those far off
                // are Python's.
                let far: Vec<bool> = p.cleanup.findings.iter().map(|f| f.mistake == Mistake::FarOff).collect();
                // Python dropped the points farther from the median point
                // than `q3 + 5·(q3 - q1)` of the distances (3.7): here 19 of
                // the 23 points coincide, so that is 0, and it dropped the
                // four at x = 1, the ends of this flat outline, which Rust
                // keeps.
                if i == 18 {
                    let (read, _) = p.with_corrections(&far, LoadFrame::default());
                    let other_end: Vec<Vec2> = read.into_iter().filter(|q| q.x != 1.0).collect();
                    assert!(close(&other_end, &points(expected)), "case {i}\n{text}");
                    continue;
                }
                let (coords, precision) = p.with_corrections(&far, NORMALIZE);
                if !p.cleanup.any() {
                    assert_eq!((coords.clone(), precision), p.corrected(NORMALIZE), "case {i}\n{text}");
                }
                // Python took the fewest decimals of plain and e-notation
                // numbers, so an integer row ("999 999") among numbers in
                // e-notation gave the file none; Rust counts the decimals the
                // values use, which an integer fills none of.
                let python = case["precision"].as_i64().unwrap();
                let decimals = match i {
                    2 => 3,
                    36 => 4,
                    81 => 2,
                    188 => 5,
                    399 => 3,
                    581 => 5,
                    _ => python,
                };
                assert_eq!(precision as i64, decimals, "case {i} (Python {python})\n{text}");
                let expected = points(expected);
                assert_eq!(coords.len(), expected.len(), "case {i}\n{text}");
                if close(&coords, &expected) {
                    continue;
                }
                // Python's leading edge was the smallest x, its chord
                // measured along x, and the trailing-edge midpoint moved to
                // y = 0; Rust's leading edge is the point farthest from the
                // trailing-edge midpoint, moved to (0, 0), and the chord is
                // its distance from there. Where Python left that
                // point off (0, 0) (the leading edge not level with the
                // trailing edge, or another point farthest from it), the two
                // differ by a move and a scale: Python's points placed by
                // Rust's rule are Rust's.
                let chord = Chord::of(&expected).unwrap();
                assert!(chord.leading != Vec2::zeros() || chord.length() != 1.0, "case {i}\n{text}");
                let placed: Vec<Vec2> = expected.iter().map(|q| (q - chord.leading) / chord.length()).collect();
                assert!(close(&coords, &placed), "case {i}: {coords:?} != {placed:?}\n{text}");
                placed_otherwise += 1;
            }
        }
    }
    // Normalize places every file exactly by the farthest-point rule, one
    // within 5e-3 of a unit chord too (Python kept those as written).
    assert_eq!(placed_otherwise, 76);
}

/// `text` with Python's commas: in a line whose numbers have no dot and
/// are two fields or more, every comma a dot.
fn with_python_commas(text: &str) -> String {
    let lines = text.lines().map(|line| {
        let content = line.split('#').next().unwrap();
        if content.contains(',') && !content.contains('.') && content.replace(';', " ").split_whitespace().count() >= 2 {
            format!("{}{}", content.replace(',', "."), &line[content.len()..])
        } else {
            line.to_string()
        }
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// The same points to within rounding.
fn close(a: &[Vec2], b: &[Vec2]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).norm() <= 1e-12 * (1.0 + b.norm()))
}

fn exports() -> Value {
    serde_json::from_str(include_str!("fixtures/exports.json")).unwrap()
}

fn without_stamps(text: &str) -> String {
    let re = regex::Regex::new(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d|\d{8}\.\d{6}").unwrap();
    re.replace_all(text, "STAMP").into_owned()
}

#[test]
fn cad_files_match_python() {
    let data = exports();
    let curves: Vec<BSpline> = data["curves"].as_array().unwrap().iter().map(curve).collect();
    for (name, units) in [("mm", Units::Millimetre), ("m", Units::Metre), ("inch", Units::Inch)] {
        let step = without_stamps(&to_step(&curves, "NACA 2412 é", 1.5, units).unwrap());
        assert_eq!(step, data[format!("step_{name}")].as_str().unwrap(), "STEP {name}");
        let iges = without_stamps(&to_iges(&curves, "NACA 2412 é", 1.5, units).unwrap());
        assert_eq!(iges, data[format!("iges_{name}")].as_str().unwrap(), "IGES {name}");
        let dxf = to_dxf(&curves, 1.5, "Profil Ä", units).unwrap();
        assert_eq!(dxf, data[format!("dxf_{name}")].as_str().unwrap(), "DXF {name}");
    }
    let merged = merge_curves(&curves).unwrap();
    let expected = curve(&data["merged"]);
    assert_eq!(merged.knots.len(), expected.knots.len());
    for (a, b) in merged.knots.iter().zip(&expected.knots) {
        assert!((a - b).abs() < 1e-12);
    }
    for (a, b) in merged.control_points.iter().zip(&expected.control_points) {
        assert!((a - b).norm() < 1e-9);
    }
}

#[test]
fn spline_and_airfoil_files_match_python() {
    let data = exports();
    let curves: Vec<BSpline> = data["curves"].as_array().unwrap().iter().map(curve).collect();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.spline.dat");
    let spline = SplineFile {
        name: "#NACA 2412".into(),
        degree: Some(5),
        control_points: curves.iter().map(|c| c.control_points.clone()).collect(),
        knots: Some(curves.iter().map(|c| c.knots.clone()).collect()),
        continuity: Some(vec!["G3".into()]),
    };
    export_spline_data(&path, &spline, Some(12)).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), data["spline_file"].as_str().unwrap());
    let dat = dir.path().join("a.dat");
    let pts: Vec<Vec2> = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("2412", true)
        .unwrap()
        .points(41)
        .iter()
        .map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6))
        .collect();
    export_airfoil_data(&dat, &pts, Some("NACA 2412"), Some(6)).unwrap();
    assert_eq!(std::fs::read_to_string(&dat).unwrap(), data["dat_file"].as_str().unwrap());
}

#[test]
fn projects_round_trip_with_python() {
    use spline_airfoil_designer::project::v3::{open, project_bytes, Opened, FORMAT_VERSION};
    use spline_airfoil_designer::project::ProjectFile;
    let bytes = include_bytes!("fixtures/python.asfproj").to_vec();
    let Ok(Opened::Older(import)) = open(bytes) else { panic!("Python's project is not imported") };
    let loaded = import.finish().unwrap();
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let project = &loaded.project;
    assert_eq!(project.read_version.as_deref(), Some("1.0.0"));
    assert_eq!(project.runs.iter().map(|r| r.number).collect::<Vec<_>>(), vec![1, 2]);
    let report = project.runs[0].result.report.as_ref().unwrap();
    // It keeps its deviations; the curvature measures and the shape Python
    // took otherwise are left out, to be measured as this version measures.
    assert!(report.max_deviation.is_finite() && report.rms_deviation.is_finite());
    assert!(report.lacks_curvature() && report.lacks_shape());
    // Python's project has one airfoil, which its runs fitted.
    assert_eq!(project.airfoils.len(), 1);
    assert!(project.runs.iter().all(|r| r.airfoil == project.airfoils[0].key));
    // Rust writes what it read, field for field, in its own format.
    let bytes = project_bytes(project).unwrap();
    let Ok(Opened::Current(reader)) = open(bytes.clone()) else { panic!("not written in format 4") };
    let again = reader.finish().unwrap();
    assert!(again.warnings.is_empty(), "{:?}", again.warnings);
    assert_eq!(again.project, ProjectFile { read_version: Some(FORMAT_VERSION.into()), ..project.clone() });
    if let Some(path) = std::env::var_os("SPLINE_AIRFOIL_DESIGNER_PROJECT_OUT") {
        std::fs::write(path, bytes).unwrap();
    }
}
