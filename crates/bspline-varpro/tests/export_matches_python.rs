//! The CAD writers write the Python version's files byte for byte, apart
//! from the time stamp, and the merged chain is Python's. The fixture is
//! tests/data/python_export/exports.json (make_fixtures.py writes its texts
//! with the Python exporter): two sections of an airfoil in every unit, and
//! two sections with uneven knots and coordinates below 0 on both axes, which
//! meet at a corner.

use bspline_varpro::export::{merge_curves, to_dxf, to_iges, to_step, Units};
use bspline_varpro::{BSpline, Vec2};
use serde_json::Value;

fn numbers(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()
}

fn curve(v: &Value) -> BSpline {
    let points = v["control_points"].as_array().unwrap().iter().map(|p| Vec2::from_vec(numbers(p))).collect();
    BSpline { degree: v["degree"].as_u64().unwrap() as usize, knots: numbers(&v["knots"]), control_points: points }
}

/// `text` with the time of STEP (`YYYY-MM-DDTHH:MM:SS`) and of IGES
/// (`YYYYMMDD.HHMMSS`) as `STAMP`.
fn without_stamps(text: &str) -> String {
    let stamp = regex::Regex::new(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d|\d{8}\.\d{6}").unwrap();
    stamp.replace_all(text, "STAMP").into_owned()
}

#[test]
fn cad_files_match_python() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/python_export/exports.json")).unwrap();
    assert_eq!(cases.len(), 2);
    for case in &cases {
        let curves: Vec<BSpline> = case["curves"].as_array().unwrap().iter().map(curve).collect();
        let (name, scale) = (case["name"].as_str().unwrap(), case["scale"].as_f64().unwrap());
        for (unit, texts) in case["texts"].as_object().unwrap() {
            let units: Units = unit.parse().unwrap();
            let step = without_stamps(&to_step(&curves, name, scale, units).unwrap());
            assert_eq!(step, texts["step"].as_str().unwrap(), "{name}, STEP {unit}");
            let iges = without_stamps(&to_iges(&curves, name, scale, units).unwrap());
            assert_eq!(iges, texts["iges"].as_str().unwrap(), "{name}, IGES {unit}");
            let dxf = to_dxf(&curves, scale, case["layer"].as_str().unwrap(), units).unwrap();
            assert_eq!(dxf, texts["dxf"].as_str().unwrap(), "{name}, DXF {unit}");
        }
        let (merged, expected) = (merge_curves(&curves).unwrap(), curve(&case["merged"]));
        assert_eq!(merged.knots.len(), expected.knots.len(), "{name}");
        assert!(merged.knots.iter().zip(&expected.knots).all(|(a, b)| (a - b).abs() < 1e-12), "{name}: {:?}", merged.knots);
        assert!(merged.control_points.iter().zip(&expected.control_points).all(|(a, b)| (a - b).norm() < 1e-9), "{name}");
    }
}
