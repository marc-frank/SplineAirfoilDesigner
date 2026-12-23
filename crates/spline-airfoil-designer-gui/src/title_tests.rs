//! The title row of the sheet, in Fitting and in Mixing: where its tabs
//! stand, what it says where it is narrow, and the line its words stand on.

use eframe::egui;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

use crate::app::App;
use crate::explorer::Row;
use crate::i18n::Language;
use crate::key_owner_tests::{compare_three, long_fit};
use crate::mixing_tests::{three_mixed, tooltips_at};
use crate::ui_tests::{click_at, finish, harness_of, rects_of, shot};

/// A text painted in the title row.
#[derive(Debug, Clone)]
struct Word {
    text: String,
    /// Cut with an ellipsis.
    cut: bool,
    left: f32,
    right: f32,
    /// Where the line it stands on is painted.
    baseline: f32,
}

/// The texts painted in the title row, from left to right.
fn words(h: &Harness<'static, App>) -> Vec<Word> {
    fn walk(shape: &egui::Shape, title: egui::Rect, out: &mut Vec<Word>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, title, out)),
            egui::Shape::Text(t) => {
                let at = t.galley.rect.translate(t.pos.to_vec2());
                let Some((row, glyph)) = t.galley.rows.first().and_then(|r| r.glyphs.first().map(|g| (r.pos.y, g.pos.y))) else { return };
                if title.contains(at.center()) {
                    // A text is painted from a whole pixel.
                    let baseline = t.pos.y.round() + row + glyph;
                    out.push(Word { text: t.galley.text().to_string(), cut: t.galley.elided, left: at.left(), right: at.right(), baseline });
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|c| walk(&c.shape, h.state().regions.title, &mut out));
    out.sort_by(|a, b| a.left.total_cmp(&b.left));
    out
}

/// The texts of the title row before its tabs, joined: the name, the run's
/// words and the verdict.
fn said(h: &Harness<'static, App>) -> Vec<String> {
    let profile = crate::i18n::t("tab-profile");
    words(h).into_iter().map(|w| w.text).take_while(|t| *t != profile).collect()
}

/// Where the tabs and the Export icon stand in the title row.
fn places(h: &Harness<'static, App>) -> Vec<(&'static str, egui::Rect)> {
    let title = h.state().regions.title;
    let of = |name| rects_of(h, name).into_iter().find(|r| title.contains(r.center())).map(|r| (name, r));
    ["Profile", "Trace", "Report", "Points", "Export"].into_iter().filter_map(of).collect()
}

/// NACA 2412 under the name `name` in the least window, where the title
/// row holds the four tabs, not fitted.
fn narrow(name: &str) -> Harness<'static, App> {
    let mut h = harness_of(880.0, 420.0);
    h.state_mut().new_naca_airfoil("2412", 41, true);
    if !name.is_empty() {
        let mut named = h.state().stored_outline().unwrap().clone();
        named.filename = name.into();
        assert!(h.state_mut().set_airfoil(named, "", crate::actions::Loading::plain(crate::actions::Origin::Created)));
    }
    h.run_steps(3);
    h
}

fn fit(h: &mut Harness<'static, App>, count: usize) {
    h.state_mut().settings.control_points.value.set(count);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(h);
}

/// The tabs and Export stand at the same place before, during and after a
/// fit, whatever run is shown, with runs compared and on every tab; in
/// Mixing they stand as far from Export whatever the mix is called. Review
/// finding 335.
#[test]
fn the_title_rows_tabs_never_move() {
    let mut h = narrow("");
    let before = places(&h);
    assert_eq!(before.iter().map(|p| p.0).collect::<Vec<_>>(), ["Profile", "Trace", "Report", "Points", "Export"]);
    for n in [8, 10, 12] {
        fit(&mut h, n);
        assert_eq!(places(&h), before, "after the fit with {n} control points");
    }
    shot(&mut h, "title_tabs_fitted");
    h.state_mut().select_run(Row::Run(1));
    h.run_steps(3);
    assert_eq!(places(&h), before, "another run");
    compare_three(&mut h);
    assert!(h.query_by_label("Stop comparing").is_some());
    assert_eq!(places(&h), before, "with runs compared");
    assert_eq!(said(&h), ["naca2412", "run 1, 2 compared"], "the comparison, not a verdict that needs nothing");
    shot(&mut h, "title_tabs_compared");
    for (name, tab) in before.iter().take(4) {
        click_at(&mut h, tab.center().x, tab.center().y);
        h.run_steps(2);
        assert_eq!(places(&h), before, "on the tab {name}");
    }
    long_fit(&mut h);
    if h.state().fitting() {
        assert_eq!(places(&h), before, "while a fit runs");
        h.state_mut().cancel_now();
    }
    finish(&mut h);
    // In Mixing.
    let mut h = three_mixed();
    h.set_size(egui::vec2(911.0, 512.0));
    h.run_steps(4);
    let right = |h: &Harness<'static, App>| {
        let places = places(h);
        assert_eq!(places.iter().map(|p| p.0).collect::<Vec<_>>(), ["Profile", "Trace", "Export"]);
        places[2].1.left() - places[1].1.right()
    };
    assert!((0.0..=crate::theme::size::LABEL_GAP).contains(&right(&h)), "Trace {} before Export", right(&h));
}

/// The name, the run's words, the verdict and the tabs of a title row
/// stand on one line, in both views. Review finding 373.
#[test]
fn the_title_rows_words_stand_on_one_line() {
    let mut h = harness_of(1200.0, 800.0);
    h.state_mut().new_naca_airfoil("2412", 41, true);
    fit(&mut h, 10);
    let mut mixed = three_mixed();
    mixed.set_size(egui::vec2(911.0, 512.0));
    mixed.run_steps(4);
    shot(&mut mixed, "title_line_mixing");
    for (h, least) in [(&h, 5), (&mixed, 3)] {
        let words = words(h);
        assert!(words.len() >= least, "{words:?}");
        assert!(words.iter().all(|w| (w.baseline - words[0].baseline).abs() < 0.1), "{words:?}");
    }
    shot(&mut h, "title_line");
}

const LONG: &str = "naca4415_modified_smoothed_v2_final_for_the_wind_tunnel";

/// Where the title row is too narrow for a verdict, one with a lamp says
/// its shortest form, a text of its own in both languages, and one without
/// a lamp goes. Review finding 368.
#[test]
fn a_narrow_title_row_says_the_shortest_form_of_every_verdict() {
    use spline_airfoil_designer::models::FitResult;
    let mut h = narrow(LONG);
    fit(&mut h, 10);
    let of_tolerance = |t: f64| move |r: &mut FitResult| r.report.as_mut().unwrap().tolerance = Some(t);
    type Change = Box<dyn Fn(&mut FitResult)>;
    let cases: Vec<(&str, Change, [Option<&str>; 2])> = vec![
        ("fitted", Box::new(|_| {}), [None, None]),
        ("within", Box::new(of_tolerance(1.0)), [None, None]),
        ("missed", Box::new(of_tolerance(1e-12)), [Some("Missed"), Some("Verfehlt")]),
        ("missed, not converged", Box::new(move |r| { of_tolerance(1e-12)(r); r.converged = false }), [Some("Missed"), Some("Verfehlt")]),
        ("not converged", Box::new(|r| r.converged = false), [Some("Not converged"), Some("Nicht konvergiert")]),
        ("within, not converged", Box::new(move |r| { of_tolerance(1.0)(r); r.converged = false }), [Some("Not converged"), Some("Nicht konvergiert")]),
        ("cancelled", Box::new(|r| r.cancelled = true), [Some("Cancelled"), Some("Abgebrochen")]),
        ("no finite deviation", Box::new(|r| r.report.as_mut().unwrap().max_deviation = f64::NAN), [Some("Failed"), Some("Fehlgeschlagen")]),
    ];
    let mut clean = h.state().fit().unwrap().clone();
    clean.converged = true;
    for (what, change, expected) in cases {
        let mut fit = clean.clone();
        change(&mut fit);
        {
            let app = h.state_mut();
            *app.fit_mut().unwrap() = fit.clone();
            let run = std::sync::Arc::make_mut(app.projects.file.as_mut().unwrap().runs.last_mut().unwrap());
            run.optimization_config.tolerance = fit.report.as_ref().unwrap().tolerance;
            run.result = fit;
            app.projects.touch();
        }
        for (language, expected) in [Language::English, Language::German].into_iter().zip(expected) {
            h.state_mut().set_language(language);
            h.run_steps(3);
            let verdict = h.state().verdict().expect("a verdict");
            assert_eq!(verdict.lamp.is_some(), expected.is_some(), "{what}: {verdict:?}");
            assert_eq!(said(&h).get(1).map(String::as_str), expected, "{what} in {language:?}: {:?}", said(&h));
            assert!(words(&h)[0].cut, "the name makes room");
        }
    }
    h.state_mut().set_language(Language::English);
}

/// Where a title row has no room for all the run's words it shows them cut
/// short in the room there is: "not fitted yet", "fitting", and what the
/// run is compared with; whole on hover. The cross that ends the
/// comparison names it. Review finding 369.
#[test]
fn a_narrow_title_row_shows_the_runs_words_cut_short() {
    // A name that leaves a few letters' room.
    let mut name = String::new();
    let mut h = narrow("naca");
    for n in 1..60 {
        name = format!("naca{}", "o".repeat(n));
        let mut named = h.state().stored_outline().unwrap().clone();
        named.filename = name.clone();
        assert!(h.state_mut().set_airfoil(named, "", crate::actions::Loading::plain(crate::actions::Origin::Created)));
        h.run_steps(2);
        let tabs = places(&h)[0].1.left();
        if tabs - words(&h)[0].right < 80.0 {
            break;
        }
    }
    let run = words(&h)[1].clone();
    assert!(run.text == "not fitted yet" && run.cut, "{name}: {:?}", words(&h));
    assert!(!words(&h)[0].cut, "the name is whole");
    // Compared: the row says a part of it, and the cross all of it.
    let mut h = narrow("");
    for n in [8, 10, 12] {
        fit(&mut h, n);
    }
    h.state_mut().set_language(Language::German);
    compare_three(&mut h);
    shot(&mut h, "title_compared_narrow");
    let row = said(&h);
    assert!(row.iter().any(|w| w.contains("2 verglichen")), "{row:?}");
    let cross = rects_of(&h, "Vergleich beenden")[0].center();
    let tip = tooltips_at(&mut h, cross).join("\n");
    assert!(tip.starts_with("Vergleich beenden (Esc)\n") && tip.contains(&h.state().comparing.title_tooltip()), "{tip}");
    h.state_mut().set_language(Language::English);
    // While a fit runs.
    long_fit(&mut h);
    if h.state().fitting() {
        assert!(said(&h).iter().any(|w| w.starts_with("fitting")), "{:?}", said(&h));
        h.state_mut().cancel_now();
    }
    finish(&mut h);
}
