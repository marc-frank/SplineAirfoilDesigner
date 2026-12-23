//! The core's texts in every language: English exactly as before the
//! catalog, German different where it says something, and every text a
//! report, a column or a search shows made by the catalog (the
//! pseudo-locale marks what is).

use crate::analysis::{FairnessReport, JunctionReport, Report, ShapeReport};
use crate::i18n::{outside_markers, with_locale, Locale};
use crate::io::{Finding, Mistake};
use crate::models::{Junction, OptimizerType, SplineConfig, ToleranceMetric};
use crate::optimize::{search_message, SearchEnd};
use crate::runs_table::COLUMNS;
use crate::Vec2;

fn report() -> Report {
    Report {
        max_deviation: 1.25e-4,
        worst_point: Some(3),
        rms_deviation: 3.5e-5,
        section_max_deviation: vec![1.25e-4, 9.0e-5],
        run_back: Some(Some((3, 2e-3))),
        control_points: 19,
        section_control_points: vec![10, 10],
        section_interior_knots: vec![4, 4],
        degree: 5,
        tolerance: Some(1e-4),
        tolerance_metric: ToleranceMetric::RmsDeviation,
        precision_floor: Some(3.5e-4),
        fairness: Some(FairnessReport {
            version: crate::analysis::FAIRNESS_VERSION,
            curvature_extrema: 4,
            inflections: Some(1),
            roughness: 12.5,
            max_curvature_slope: 3e5,
            max_curvature: 120.0,
            junctions: vec![JunctionReport {
                gap: 0.0,
                tangent_angle_deg: 0.0,
                curvature_jump: 0.0,
                curvature_slope_jump: 0.0,
                size: None,
            }],
            leading_edge_radius: Some(0.0),
        }),
        shape: Some(ShapeReport { max_thickness: 0.12, max_thickness_x: 0.3, max_camber: 0.02, max_camber_x: 0.4 }),
        shape_measured: true,
    }
}

fn ends() -> Vec<SearchEnd> {
    vec![
        SearchEnd::Stopped,
        SearchEnd::Within { tolerance: "0.0001".into() },
        SearchEnd::FitsUsed { fits: 200, counts: "13, 12".into(), x: "0.570".into(), back: None },
        SearchEnd::AtLimit { limit: 14, counts: "14".into(), x: "0.012".into(), back: None },
        SearchEnd::FitsUsed { fits: 200, counts: "13, 12".into(), x: "0.570".into(), back: Some("4.47e-02".into()) },
        SearchEnd::AtLimit { limit: 14, counts: "14".into(), x: "0.833".into(), back: Some("2.40e-05".into()) },
    ]
}

/// The English the core showed before its texts came from the catalog, each
/// sentence of a tooltip on one line.
#[test]
fn english_is_as_it_was() {
    assert_eq!(
        OptimizerType::VarPro.tooltip(),
        "Levenberg-Marquardt Variable Projection (bspline-varpro).\n\
         Tolerance mode: fewest control points within a maximum \
         orthogonal deviation, non-uniform knots.\n\
         Geometric (G) or parametric (C) continuity per junction.\n\
         Recommended for CAD-quality results."
    );
    assert_eq!(
        OptimizerType::DirectLsq.tooltip(),
        "Direct LSQ: a single solve, no iteration.\n\
         One constrained least-squares solve on uniform knots, with the \
         data parameters taken from the point spacing (Parameterization).\n\
         Parametric continuity; junctions fixed or free (Junctions).\n\
         Fastest, but less accurate than VarPro LM."
    );
    for metric in ToleranceMetric::ALL {
        assert_eq!(metric.label(), metric.name());
    }
    for column in &COLUMNS {
        assert_eq!(column.label(), column.name);
        assert_eq!(column.help(), column.tooltip, "{}", column.name);
    }
    let finding = |mistake| Finding { mistake, index: 0, point: Vec2::new(0.0, 0.0), line: None, removes: vec![] };
    assert_eq!(finding(Mistake::Repeated { times: 1 }).description(), "Written twice in a row");
    assert_eq!(finding(Mistake::Repeated { times: 2 }).description(), "Written 3 times in a row");
    assert_eq!(finding(Mistake::RepeatedOutline { points: 1 }).description(), "The whole outline again, 1 more point");
    assert_eq!(finding(Mistake::FarOff).description(), "Far off the rest of the outline");
    let r = report();
    assert_eq!(r.summary_line(), "max deviation 1.25e-04, RMS 3.50e-05, 19 control points (RMS tolerance 1.00e-04)");
    assert_eq!(
        SearchEnd::FitsUsed { fits: 200, counts: "13, 12".into(), x: "0.570".into(), back: None }.stored(),
        "Tolerance not reached in 200 fits; the closest fit, 13, 12 control points, is farthest near x 0.570."
    );
    assert_eq!(SearchEnd::Stopped.stored(), bspline_varpro::STOPPED);
}

/// A message with a number in it has the number's form of its words and
/// verbs, one or several, in both languages.
#[test]
fn a_number_has_its_words_form() {
    let config = |sections: usize, entries: usize| {
        let c = SplineConfig { num_sections: sections, junction_continuity: vec![Junction::G2; entries], ..Default::default() };
        c.validated().unwrap_err().0
    };
    let outline = |points| Finding { mistake: Mistake::RepeatedOutline { points }, index: 0, point: Vec2::new(0.0, 0.0), line: None, removes: vec![] };
    let stopped = |fits| SearchEnd::FitsUsed { fits, counts: "13".into(), x: "0.570".into(), back: None }.reason().unwrap();
    assert_eq!(config(1, 1), "1 section has 0 junctions, but 1 continuity entry was given");
    assert_eq!(config(2, 3), "2 sections have 1 junction, but 3 continuity entries were given");
    let too_few = |sections, points: usize| crate::geometry::split_into_sections(&vec![Vec2::new(0.0, 0.0); points], sections).unwrap_err().0;
    assert_eq!([too_few(1, 1), too_few(2, 1)], ["Need at least 2 points for 1 section, got 1", "Need at least 3 points for 2 sections, got 1"]);
    assert_eq!(outline(2).description(), "The whole outline again, 2 more points");
    assert_eq!([stopped(1), stopped(2)], ["The search stopped after 1 fit.", "The search stopped after 2 fits."]);
    with_locale(Locale::De, || {
        assert_eq!(config(1, 1), "1 Abschnitt hat 0 Übergänge, aber es wurde 1 Stetigkeitsangabe gemacht");
        assert_eq!(config(2, 3), "2 Abschnitte haben 1 Übergang, aber es wurden 3 Stetigkeitsangaben gemacht");
    });
}

/// A search's message is stored in English and read back from it, in any
/// language; the window shows it in its own.
#[test]
fn search_messages_are_stored_in_english_and_read_back() {
    for end in ends() {
        let stored = with_locale(Locale::De, || end.stored());
        assert_eq!(stored, end.stored());
        assert_eq!(SearchEnd::parse(&stored), Some(end.clone()), "{stored}");
        assert_eq!(search_message(&stored), stored);
        let german = with_locale(Locale::De, || search_message(&stored));
        assert_ne!(german, stored);
    }
    assert_eq!(search_message("Something an older version said."), "Something an older version said.");
    assert_eq!(ends()[3].reason().as_deref(), Some("14 control points are as many as the points of a section allow."));
    assert_eq!(ends()[2].reason().as_deref(), Some("The search stopped after 200 fits."));
}

/// Every text of a report, the columns and a search comes from the
/// catalog: in the pseudo-locale nothing but data is left outside its
/// markers.
#[test]
fn the_texts_come_from_the_catalog() {
    with_locale(Locale::Pseudo, || {
        let r = report();
        let letters = |t: &str| outside_markers(t).chars().filter(|c| c.is_alphabetic() && *c != 'e').collect::<String>();
        assert_eq!(letters(&r.summary_line()), "");
        for column in &COLUMNS {
            assert!(outside_markers(column.label()).is_empty(), "{}", column.name);
            assert!(outside_markers(column.help()).is_empty(), "{}", column.name);
        }
        for end in ends() {
            assert_eq!(letters(&end.message()), "", "{end:?}");
        }
        assert!(outside_markers(OptimizerType::VarPro.tooltip()).is_empty());
    });
}

#[test]
fn german_says_it_in_german() {
    with_locale(Locale::De, || {
        assert_eq!(COLUMNS[crate::runs_table::RUN_COLUMN].label(), "Lauf");
        assert_eq!(ToleranceMetric::MaxDeviation.label(), "Maximale Abweichung");
        assert_eq!(ToleranceMetric::MaxDeviation.name(), "Max deviation");
        let finding =
            Finding { mistake: Mistake::Repeated { times: 1 }, index: 0, point: Vec2::new(0.0, 0.0), line: None, removes: vec![] };
        assert_eq!(finding.description(), "Steht zweimal hintereinander");
        assert_eq!(
            crate::models::SplineConfig { num_sections: 0, ..Default::default() }.validated().unwrap_err().0,
            "num_sections muss >= 1 sein, ist aber 0"
        );
    });
}
