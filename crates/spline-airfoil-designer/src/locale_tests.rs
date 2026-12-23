//! The core's texts in every language: English as it is said here,
//! German different where it says something, and every text a
//! column or a search shows made by the catalog (the
//! pseudo-locale marks what is).

use crate::i18n::{outside_markers, with_locale, Locale};
use crate::io::{Finding, Mistake};
use crate::models::{Junction, OptimizerType, SplineConfig, ToleranceMetric};
use crate::optimize::{ClosestFit, SearchEnd};
use crate::runs_table::COLUMNS;
use crate::Vec2;

fn ends() -> Vec<SearchEnd> {
    let closest = |counts: &str, x: &str, back: Option<&str>| Some(ClosestFit { counts: counts.into(), x: x.into(), back: back.map(Into::into) });
    vec![
        SearchEnd::Stopped,
        SearchEnd::Within { tolerance: "0.0001".into() },
        SearchEnd::FitsUsed { fits: 200, closest: closest("13, 12", "0.570", None) },
        SearchEnd::AtLimit { limit: 14, closest: closest("14", "0.012", None) },
        SearchEnd::FitsUsed { fits: 200, closest: closest("13, 12", "0.570", Some("4.47e-02")) },
        SearchEnd::AtLimit { limit: 14, closest: closest("14", "0.833", Some("2.40e-05")) },
    ]
}

/// The core's English texts, each sentence of a tooltip on one line.
#[test]
fn the_english_texts() {
    assert_eq!(
        OptimizerType::VarPro.tooltip(),
        "Levenberg-Marquardt Variable Projection (bspline-varpro).\n\
         Tolerance search: a number of control points that keeps a tolerance, \
         where one fewer misses it, with the knots as set.\n\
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
    let stopped = |fits| SearchEnd::FitsUsed { fits, closest: None }.reason().unwrap();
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
/// language; what stopped the search is said in the window's.
#[test]
fn search_messages_are_stored_in_english_and_read_back() {
    let messages = [
        "Stopped by callback.",
        "Within tolerance 0.0001.",
        "Tolerance not reached in 200 fits; the closest fit, 13, 12 control points, is farthest near x 0.570.",
        "Tolerance not reached: 14 control points are as many as the points of a section allow; the closest fit, 14 control points, is farthest near x 0.012.",
        "Tolerance not reached in 200 fits; the closest fit, 13, 12 control points, runs back on itself by 4.47e-02 near x 0.570.",
        "Tolerance not reached: 14 control points are as many as the points of a section allow; the closest fit, 14 control points, runs back on itself by 2.40e-05 near x 0.833.",
    ];
    assert_eq!(ends().len(), messages.len());
    for (end, message) in ends().into_iter().zip(messages) {
        assert_eq!(with_locale(Locale::De, || end.stored()), message);
        assert_eq!(SearchEnd::parse(message), Some(end));
    }
    assert_eq!(SearchEnd::parse("Something an older version said."), None);
    // Older versions said the section limit without the closest fit, and
    // the closest fit's place with its height.
    let limit = "Tolerance not reached: 14 control points are as many as the points of a section allow.";
    assert_eq!(SearchEnd::parse(limit), Some(SearchEnd::AtLimit { limit: 14, closest: None }));
    assert_eq!(SearchEnd::AtLimit { limit: 14, closest: None }.stored(), limit);
    let used = "Tolerance not reached in 200 fits; the closest fit, 13 control points, is farthest near (0.5700, 0.0121).";
    assert_eq!(SearchEnd::parse(used), Some(SearchEnd::FitsUsed { fits: 200, closest: None }));
    assert_eq!(ends()[3].reason().as_deref(), Some("14 control points are as many as the points of a section allow."));
    assert_eq!(ends()[2].reason().as_deref(), Some("The search stopped after 200 fits."));
}

/// Every text of the columns and a search comes from the
/// catalog: in the pseudo-locale nothing but data is left outside its
/// markers.
#[test]
fn the_texts_come_from_the_catalog() {
    with_locale(Locale::Pseudo, || {
        let letters = |t: &str| outside_markers(t).chars().filter(|c| c.is_alphabetic() && *c != 'e').collect::<String>();
        for column in &COLUMNS {
            assert!(outside_markers(column.label()).is_empty(), "{}", column.name);
            assert!(outside_markers(column.help()).is_empty(), "{}", column.name);
        }
        for end in ends() {
            assert_eq!(letters(&end.reason().unwrap_or_default()), "", "{end:?}");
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
