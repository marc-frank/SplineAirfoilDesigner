//! What a search's outcome stores, with a decimal comma as the display's
//! decimal point. The decimal point is one for the whole process, so this
//! test has a program of its own.

use spline_airfoil_designer::formatting::{number, set_decimal_point};
use spline_airfoil_designer::geometry::AirfoilData;
use spline_airfoil_designer::io::parse_airfoil_text;
use spline_airfoil_designer::models::{OptimizationConfig, SplineConfig};
use spline_airfoil_designer::optimize::{run_optimization, SearchEnd, Unmonitored};

/// The message of a search is stored with decimal points, whatever the
/// display's: also how far its closest fit runs back on itself. (coanda1,
/// its nose joined and not a corner, is missed by its run-back alone.)
#[test]
fn a_searchs_message_is_stored_with_decimal_points() {
    set_decimal_point(',');
    assert_eq!(number(0.5, ".1f"), "0,5");
    let parsed = parse_airfoil_text(include_str!("fixtures/coanda1-bf.dat"), Some("coanda1")).unwrap();
    let config = SplineConfig { split_at_corners: false, ..SplineConfig::default() };
    let airfoil = AirfoilData::new(parsed.coords, config.split(), "coanda1", "Coanda 1", 8).unwrap();
    let options = OptimizationConfig { tolerance: Some(8e-6), ..OptimizationConfig::default() };
    let search = run_optimization(&config, &options, &airfoil, &mut Unmonitored).unwrap().search.unwrap();
    let end = SearchEnd::parse(&search.message).unwrap();
    assert!(!search.met && end.runs_back(), "{}", search.message);
    let (SearchEnd::AtLimit { closest, .. } | SearchEnd::FitsUsed { closest, .. }) = end else { panic!("{}", search.message) };
    let back = closest.unwrap().back.unwrap();
    assert!(back.parse::<f64>().is_ok_and(|b| b > 8e-6), "{}", search.message);
}
