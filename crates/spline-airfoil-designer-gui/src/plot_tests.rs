//! Window tests of the plots: the profile, the trace and the framed charts.

use eframe::egui;
use egui_kittest::Harness;

use crate::app::App;
use crate::explorer::Row;
use crate::theme::size;
use crate::mixing_tests::{texts_in, tooltips_at};
use crate::test_support::{judge_by, leaves, painted_text_shapes, text_rect, wheel_event_holding};
use crate::ui_tests::{click_at, double_click_at, finish, harness, harness_of, hover_at, key, shot, small_project, sweep_counts, tap};
use spline_airfoil_designer::bspline_varpro::airfoil::Naca4;
use spline_airfoil_designer::geometry::Outline;
use spline_airfoil_designer::Vec2;

/// An airfoil of 41 points a side fitted with `count` control points a
/// section, without glides.
fn fitted(h: &mut Harness<'static, App>, code: &str, count: usize) {
    h.state_mut().zoom_ms = 0;
    h.state_mut().new_naca_airfoil(code, 41, true);
    fit(h, count);
}

/// Another fit of the airfoil on screen.
fn fit(h: &mut Harness<'static, App>, count: usize) {
    h.run_steps(2);
    h.state_mut().settings.control_points.value.set(count);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(h);
}

/// The profile's plot area.
fn profile_frame(h: &Harness<'static, App>) -> egui::Rect {
    let app = h.state();
    crate::plots::profile_frame(app.regions.profile, app.main_plot.left_gutter())
}

/// Turns the wheel three notches over `at`.
fn wheel(h: &mut Harness<'static, App>, at: egui::Pos2, modifiers: egui::Modifiers) {
    h.input_mut().events.push(egui::Event::ModifiersChanged(modifiers));
    h.input_mut().events.push(egui::Event::PointerMoved(at));
    h.run_steps(1);
    h.input_mut().events.push(wheel_event_holding(egui::vec2(0.0, 3.0), modifiers));
    h.run_steps(1);
    h.input_mut().events.push(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
}

/// Presses `button` at `from`, moves it to `to` and lets go.
fn drag(h: &mut Harness<'static, App>, button: egui::PointerButton, from: egui::Pos2, to: egui::Pos2, modifiers: egui::Modifiers) {
    h.input_mut().events.push(egui::Event::ModifiersChanged(modifiers));
    hover_at(h, from);
    h.input_mut().events.push(egui::Event::PointerButton { pos: from, button, pressed: true, modifiers });
    h.run_steps(1);
    for k in 1..=5 {
        h.input_mut().events.push(egui::Event::PointerMoved(from.lerp(to, k as f32 / 5.0)));
        h.run_steps(1);
    }
    h.input_mut().events.push(egui::Event::PointerButton { pos: to, button, pressed: false, modifiers });
    h.input_mut().events.push(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    h.run_steps(2);
}

/// How far the comb on screen comes to the profile's plot area's edges:
/// the least distance of a tooth's end inside it, negative past it.
fn comb_clearance(h: &Harness<'static, App>) -> f32 {
    let plot = &h.state().main_plot;
    let (frame, shown) = (profile_frame(h), plot.view.shown.unwrap());
    let scale = f64::from(frame.width()) / shown.width();
    let teeth = plot.comb_teeth.as_ref().expect("the comb");
    let law = plot.comb.law;
    let length = |value: f64| {
        if plot.comb.auto {
            let unit = f64::from(size::COMB_MEDIAN) / scale / law.length(teeth.reference, teeth.reference);
            let most = if law == crate::plots::CombLaw::Linear { f64::from(size::COMB_CLIP) / scale } else { f64::INFINITY };
            (unit * law.length(value, teeth.reference)).clamp(-most, most)
        } else {
            teeth.chord.length * plot.comb.height * law.length(value, 1.0)
        }
    };
    teeth.sections.iter().flatten().fold(f32::INFINITY, |least, t| {
        let tip = t.base + t.normal * length(t.value);
        let x = frame.left() + ((tip.x - shown.min()[0]) * scale) as f32;
        let y = frame.bottom() - ((tip.y - shown.min()[1]) * scale) as f32;
        least.min(x - frame.left()).min(frame.right() - x).min(y - frame.top()).min(frame.bottom() - y)
    })
}

/// While the comb is on, the view that follows its data has the whole comb
/// in it with the margin round the data, the nose's long teeth too: as the
/// comb is switched on, under either law and scale, in a small window, with
/// the comb on before the fit, after another run is shown, and after
/// Autoscale of a zoomed view. Switched off, the view is as without it; a
/// view the user zoomed stays as it is (review finding 287).
#[test]
fn the_automatic_view_holds_the_comb() {
    use crate::plots::CombLaw;
    for (w, ht) in [(1500.0, 950.0), (1200.0, 1000.0)] {
        let mut h = harness_of(w, ht);
        fitted(&mut h, "2412", 10);
        let without = h.state().main_plot.view.shown.unwrap();
        let comb = |h: &mut Harness<'static, App>, on: bool, law: CombLaw, auto: bool| {
            let plot = &mut h.state_mut().main_plot;
            (plot.comb_on, plot.comb.law, plot.comb.auto) = (on, law, auto);
            plot.refresh_comb();
            h.run_steps(4);
        };
        let whole = |h: &Harness<'static, App>, when: &str| {
            assert!(h.state().main_plot.view.follow, "{when} at {w}: the view follows");
            let clear = comb_clearance(h);
            assert!(clear >= size::AUTOSCALE_MARGIN - 1.0, "{when} at {w}: the comb comes to {clear} points of the edge");
        };
        for (law, auto) in [(CombLaw::Compressed, true), (CombLaw::Linear, true), (CombLaw::Compressed, false)] {
            comb(&mut h, true, law, auto);
            whole(&h, &format!("{law:?}, automatic {auto}"));
            shot(&mut h, &format!("comb_{law:?}_{auto}_{w}"));
        }
        comb(&mut h, false, CombLaw::Compressed, true);
        assert_eq!(h.state().main_plot.view.shown.unwrap(), without, "the comb off at {w}");
        // A zoomed view is the user's, until it is autoscaled.
        let at = profile_frame(&h).center();
        wheel(&mut h, at, egui::Modifiers::NONE);
        h.run_steps(2);
        let zoomed = h.state().main_plot.view.shown.unwrap();
        comb(&mut h, true, CombLaw::Compressed, true);
        assert_eq!(h.state().main_plot.view.shown.unwrap(), zoomed, "zoomed at {w}");
        double_click_at(&mut h, at.x, at.y);
        h.run_steps(3);
        whole(&h, "autoscaled");
        // Another run of it, fitted with the comb on, and the first again.
        fit(&mut h, 14);
        whole(&h, "another fit");
        h.state_mut().select_run(Row::Run(1));
        h.run_steps(3);
        whole(&h, "the first run again");
        // The window made narrower.
        h.set_size(egui::vec2(w - 150.0, ht));
        h.run_steps(5);
        whole(&h, "narrower");
    }
    // The comb on before the first fit.
    let mut h = harness();
    h.state_mut().main_plot.comb_on = true;
    fitted(&mut h, "4415", 12);
    assert!(h.state().main_plot.view.follow && comb_clearance(&h) >= size::AUTOSCALE_MARGIN - 1.0, "{}", comb_clearance(&h));
}

/// However long the comb's teeth are drawn (a fixed scale), the automatic
/// view draws the airfoil at least half as large as without the comb.
#[test]
fn a_long_comb_leaves_the_airfoil_half_of_the_view() {
    let mut h = harness();
    fitted(&mut h, "2412", 10);
    let plot = &mut h.state_mut().main_plot;
    (plot.comb_on, plot.comb.auto, plot.comb.law, plot.comb.height) = (true, false, crate::plots::CombLaw::Linear, 1.0);
    plot.refresh_comb();
    h.run_steps(4);
    let data = &h.state().main_plot.drawn.data;
    let (left, right) = data.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(l, r), q| (l.min(q.x), r.max(q.x)));
    let frame = profile_frame(&h);
    let half = (frame.width() - 2.0 * size::AUTOSCALE_MARGIN) / 2.0;
    assert!(right - left >= half * 0.95 && frame.expand(0.5).x_range().contains(left) && frame.expand(0.5).x_range().contains(right), "{left}..{right} in {frame:?}");
}

/// Every compared run whose line is in view has its label whole inside the
/// plot area, 13 points or more from the next, wherever the profile is
/// zoomed to: the lower side, the upper side, the nose and the trailing
/// edge, near the top and the bottom of the plot area (review finding 288).
#[test]
fn the_labels_of_compared_runs_stay_inside_the_plot() {
    let mut h = small_project(1500.0, 950.0);
    h.state_mut().zoom_ms = 0;
    h.state_mut().select_run(Row::Run(1));
    h.run_steps(3);
    let order = h.state_mut().table().order.clone();
    for n in [2, 3, 24] {
        h.state_mut().click_run(Row::Run(n), &order, egui::Modifiers::COMMAND);
    }
    h.run_steps(4);
    let shape = f64::from(profile_frame(&h).height() / profile_frame(&h).width());
    // The view's left end, its width, and its middle height.
    for (name, x, width, y) in [
        ("the lower side", 0.30, 0.10, -0.058),
        ("the lower side at the top", 0.30, 0.10, -0.058 - 0.045 * shape),
        ("the lower side at the bottom", 0.30, 0.10, -0.058 + 0.045 * shape),
        ("the upper side", 0.30, 0.10, 0.058),
        ("the nose", -0.01, 0.04, 0.0),
        ("the trailing edge", 0.90, 0.20, 0.0),
        ("the trailing edge at the top", 0.90, 0.20, -0.095 * shape),
        ("the trailing edge at the bottom", 0.90, 0.20, 0.095 * shape),
        ("the whole", -0.1, 1.2, 0.0),
    ] {
        let half = width * shape / 2.0;
        h.state_mut().main_plot.put_back(Some(egui_plot::PlotBounds::from_min_max([x, y - half], [x + width, y + half])));
        h.run_steps(4);
        let frame = profile_frame(&h);
        shot(&mut h, &format!("compared_{}", name.replace(' ', "_")));
        let labels = &h.state().main_plot.drawn.compared_labels;
        assert_eq!(labels.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>(), ["run 2", "run 3", "run 24, cancelled"], "{name}");
        for (rect, text) in labels {
            assert!(frame.contains_rect(*rect), "{name}: {text} at {rect:?} in {frame:?}");
        }
        for w in labels.windows(2) {
            assert!(w[1].0.center().y - w[0].0.center().y >= size::COMPARED_LABEL_STACK - 0.01, "{name}: {labels:?}");
        }
    }
}

/// Only the primary button pans a plot or draws a box in the runs chart: a
/// drag with another one leaves the view following its data (review finding
/// 304).
#[test]
fn a_drag_with_another_button_leaves_the_plots_alone() {
    let mut h = harness();
    fitted(&mut h, "2412", 8);
    fit(&mut h, 10);
    h.state_mut().set_log_view(2);
    h.run_steps(3);
    let by = egui::vec2(60.0, 10.0);
    let trace = h.state().trace.drawn.channels[0].2.center();
    let chart = h.state().comparison.view.drawn.frame.unwrap().center();
    let profile = profile_frame(&h).center();
    // The trace shows a part of its stations: it can be panned.
    wheel(&mut h, trace, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().trace.zoomed());
    let selected = h.state().projects.selected.clone();
    for button in [egui::PointerButton::Secondary, egui::PointerButton::Middle] {
        let before = (h.state().main_plot.view.shown, h.state().trace.drawn.view, h.state().comparison.view.shown);
        drag(&mut h, button, profile, profile + by, egui::Modifiers::NONE);
        drag(&mut h, button, trace, trace + by, egui::Modifiers::NONE);
        drag(&mut h, button, chart, chart + by, egui::Modifiers::NONE);
        drag(&mut h, button, chart, chart + by, egui::Modifiers::SHIFT);
        let app = h.state();
        assert!(app.main_plot.view.follow && app.comparison.view.follow, "{button:?}");
        assert_eq!((app.main_plot.view.shown, app.trace.drawn.view, app.comparison.view.shown), before, "{button:?}");
        assert_eq!(app.projects.selected, selected, "{button:?}: no box selects");
    }
    let before = h.state().trace.drawn.view;
    for at in [profile, trace, chart] {
        drag(&mut h, egui::PointerButton::Primary, at, at + by, egui::Modifiers::NONE);
    }
    let app = h.state();
    assert!(!app.main_plot.view.follow && !app.comparison.view.follow && app.trace.drawn.view != before, "the primary button pans");
}

/// The chord line of a run aligned to its own curve is that curve's: level,
/// from its nose to its trailing edge. Of the run as fitted, and aligned to
/// its data, it is the data's (review finding 305).
#[test]
fn the_chord_line_is_the_one_the_run_is_aligned_to() {
    use spline_airfoil_designer::geometry::Chord;
    use spline_airfoil_designer::project::AlignTo;
    let mut h = harness();
    fitted(&mut h, "4415", 6);
    for to in [None, Some(AlignTo::Curve), Some(AlignTo::Data), Some(AlignTo::Curve)] {
        h.state_mut().align(crate::align::Scope::All, to);
        h.run_steps(4);
        let app = h.state();
        let chord = match to {
            Some(AlignTo::Curve) => Chord::of_curves(&app.fit().unwrap().curves()),
            _ => Chord::of(app.main_plot.data()),
        }
        .unwrap();
        let (frame, shown) = (profile_frame(&h), app.main_plot.view.shown.unwrap());
        let scale = f64::from(frame.width()) / shown.width();
        let at = |q: spline_airfoil_designer::Vec2| {
            egui::pos2(frame.left() + ((q.x - shown.min()[0]) * scale) as f32, frame.bottom() - ((q.y - shown.min()[1]) * scale) as f32)
        };
        // The dashes of the chord line: in rule, inside the plot's frame.
        let rule = app.palette.rule;
        let dashes: Vec<egui::Pos2> = h
            .output()
            .shapes
            .iter()
            .filter(|s| frame.expand(1.0).contains_rect(s.clip_rect))
            .filter_map(|s| if let egui::Shape::LineSegment { points, stroke } = &s.shape { (stroke.color == rule).then_some(*points) } else { None })
            .flatten()
            .collect();
        assert!(dashes.len() > 10, "{to:?}: the chord line is drawn");
        let first = dashes.iter().min_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
        assert!(first.distance(at(chord.leading)) < 0.3, "{to:?}: starts at {first:?}, the nose is at {:?}", at(chord.leading));
        if to == Some(AlignTo::Curve) {
            let (low, high) = dashes.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(l, h), q| (l.min(q.y), h.max(q.y)));
            assert!(high - low < 0.05, "it leans by {} points", high - low);
        }
    }
}

/// A convergence chart the user zoomed follows its data again when another
/// history takes the place of its own: another run's, or a search's. The
/// run shown again with the same history keeps the zoom (review finding
/// 306).
#[test]
fn another_runs_convergence_chart_is_fitted() {
    let mut h = harness_of(1500.0, 2000.0);
    fitted(&mut h, "2412", 6);
    fit(&mut h, 14);
    h.run_steps(3);
    let zoom = |h: &mut Harness<'static, App>| {
        let at = h.state().loss().view.drawn.frame.expect("the chart is drawn").right_bottom() - egui::vec2(3.0, 3.0);
        assert!(h.state().convergence_seen.unwrap().contains(at), "{:?} {at:?}", h.state().convergence_seen);
        for _ in 0..4 {
            wheel(h, at, egui::Modifiers::COMMAND);
            h.run_steps(2);
        }
        assert!(!h.state().loss().view.follow, "zoomed");
    };
    zoom(&mut h);
    let zoomed = h.state().loss().view.shown;
    // Aligned, the run is shown anew with its history.
    h.state_mut().align(crate::align::Scope::All, Some(spline_airfoil_designer::project::AlignTo::Curve));
    h.run_steps(3);
    assert_eq!((h.state().loss().view.follow, h.state().loss().view.shown), (false, zoomed), "the same history keeps the zoom");
    h.state_mut().select_run(Row::Run(1));
    h.run_steps(3);
    let app = h.state();
    let error = app.projects.run(1).unwrap().history().last().unwrap().error;
    let shown = app.loss().view.shown.unwrap();
    assert!(app.loss().view.follow, "another run's");
    assert!((shown.min()[1]..=shown.max()[1]).contains(&error.log10()), "its last step {error} is in {shown:?}");
}

/// The convergence chart of a fit of one step counts whole evaluations and
/// has a number up its y axis (review finding 307).
#[test]
fn a_short_fits_convergence_chart_has_whole_steps_and_a_number() {
    let mut h = harness();
    h.state_mut().settings.optimizer = spline_airfoil_designer::models::OptimizerType::DirectLsq;
    fitted(&mut h, "2412", 10);
    h.run_steps(3);
    let app = h.state();
    assert_eq!(app.loss().len(), 1, "Direct LSQ is one step");
    let drawn = &app.loss().view.drawn;
    assert_eq!(drawn.x_labels.len(), 1, "1 alone: {:?}", drawn.x_labels);
    assert!((drawn.x_labels[0].center().x - drawn.frame.unwrap().center().x).abs() < 1.0);
    assert!(!drawn.y_labels.is_empty());
}

/// Each mark of a sweep's plan has a tooltip: the value it stands at, and
/// how many fits are to come or made there, or why it is left out (review
/// finding 308).
#[test]
fn the_marks_of_a_sweeps_plan_say_what_they_are() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness();
    h.state_mut().zoom_ms = 0;
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    {
        let s = &mut h.state_mut().settings;
        s.degree.value.set(3);
        s.degree.toggle(true);
        s.degree.end.set(9);
    }
    sweep_counts(&mut h, 6, 8);
    h.state_mut().set_log_view(2);
    h.run_steps(4);
    // Where the plan's mark at `x` stands.
    let mark = |h: &Harness<'static, App>, x: f64| {
        let view = &h.state().comparison.view;
        let (frame, shown) = (view.drawn.frame.unwrap(), view.shown.unwrap());
        egui::pos2(frame.left() + ((x - shown.min()[0]) / shown.width()) as f32 * frame.width(), frame.bottom() - size::PLAN_BASELINE)
    };
    let says = |h: &mut Harness<'static, App>, x: f64, words: &str| {
        let at = mark(h, x);
        hover_at(h, at);
        h.run_steps(3);
        assert!(h.query_all_by_label(words).next().is_some(), "{words:?} at {x}");
        // Off it, nothing is said.
        hover_at(h, at - egui::vec2(0.0, 40.0));
        h.run_steps(3);
        assert!(h.query_all_by_label(words).next().is_none(), "{words:?} beside {x}");
    };
    says(&mut h, 3.0, "Degree 3: 3 fits to come");
    let at = mark(&h, 9.0);
    hover_at(&mut h, at);
    h.run_steps(3);
    shot(&mut h, "plan_tooltip");
    says(&mut h, 9.0, "Degree 9: left out, too few control points");
    // Sections at a degree too low for C3.
    {
        let s = &mut h.state_mut().settings;
        s.degree.toggle(false);
        s.sections.value.set(1);
        s.degree.value.set(2);
    }
    h.run_steps(2);
    sweep_counts(&mut h, 10, 11);
    {
        let s = &mut h.state_mut().settings;
        s.sections.toggle(true);
        s.sections.end.set(3);
    }
    h.run_steps(4);
    says(&mut h, 1.0, "Sections 1: 2 fits to come");
    says(&mut h, 3.0, "Sections 3: left out, too low a degree for the continuity");
}

/// The Thickness and camber chart glides as it is zoomed, for as long as
/// Preferences sets (review finding 309).
#[test]
fn the_shape_chart_glides_as_it_is_zoomed() {
    let mut h = harness_of(1500.0, 1400.0);
    fitted(&mut h, "2412", 8);
    h.state_mut().store.set_bool("report/open/Shape", true);
    h.run_steps(4);
    let width = |h: &Harness<'static, App>| h.state().report_panel.as_ref().unwrap().view.shown.unwrap().width();
    let at = h.state().report_panel.as_ref().unwrap().view.drawn.frame.unwrap().center();
    let mut ends = vec![];
    for (ms, glides) in [(0, false), (650, true)] {
        h.state_mut().zoom_ms = ms;
        let whole = width(&h);
        wheel(&mut h, at, egui::Modifiers::COMMAND);
        let first = width(&h);
        h.run_steps(200);
        let end = width(&h);
        assert!(first < whole && end < whole * 0.9, "{ms}: zoomed from {whole} over {first} to {end}");
        assert_eq!(first > end * 1.01, glides, "{ms}: {whole}, {first}, {end}");
        ends.push(end / whole);
        double_click_at(&mut h, at.x, at.y);
        h.run_steps(3);
    }
    assert!((ends[0] - ends[1]).abs() < 1e-3, "as far either way: {ends:?}");
}

/// A framed chart numbers its last grid line where the margin beside the
/// plot area holds the half of the number past it: 300 in the preview of an
/// airfoil 285.5 long (review finding 322).
#[test]
fn the_last_grid_line_of_a_framed_chart_has_its_number() {
    let mut h = harness();
    let naca = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("2412", true).unwrap().points(41);
    let lines: String = naca.iter().map(|q| format!("{:.4} {:.4}\n", 285.5 * q.x, 285.5 * q.y)).collect();
    h.state_mut().paste_text(&format!("mm\n{lines}"));
    h.run_steps(4);
    let (shown, drawn) = match &h.state().dialog {
        Some(crate::dialogs::Dialog::ReadReport(r)) => (r.view.shown.unwrap(), r.view.drawn.clone()),
        _ => panic!("the load window"),
    };
    shot(&mut h, "preview_250");
    let frame = drawn.frame.unwrap();
    let at = frame.left() + ((300.0 - shown.min()[0]) / shown.width()) as f32 * frame.width();
    assert!(at < frame.right() && at > frame.right() - 8.0, "300 stands at the end of the plot area: {at} in {frame:?}");
    let label = drawn.x_labels.iter().find(|l| (l.center().x - at).abs() < 1.0).expect("its number");
    assert!(label.right() > frame.right(), "{label:?} reaches past {frame:?}");
    assert!(drawn.x_labels.iter().chain(&drawn.y_labels).all(|l| drawn.outer.unwrap().contains_rect(*l)));
}

/// Shows `points` as another airfoil of the project.
fn show_points(h: &mut Harness<'static, App>, name: &str, points: Vec<Vec2>) {
    let outline = Outline { coordinates: points, filename: format!("{name}.dat"), name: name.into(), precision: 6 };
    assert!(h.state_mut().set_airfoil(outline, "", crate::actions::Loading::plain(crate::actions::Origin::Created)), "{}", h.state().status);
    h.run_steps(4);
}

/// The points of a NACA section of 41 points a side.
fn naca(code: &str) -> Vec<Vec2> {
    Naca4::new(code, true).unwrap().points(41)
}

/// Whether every data point of the profile is inside its plot area.
fn whole(h: &Harness<'static, App>) -> bool {
    let frame = profile_frame(h);
    let drawn = &h.state().main_plot.drawn.data;
    !drawn.is_empty() && drawn.iter().all(|q| frame.contains(*q))
}

/// The profile's frame made wider or lower, by a column folded or the
/// window resized, shows the airfoil whole again; a view the user zoomed is
/// not fitted to it (review finding 16).
#[test]
fn a_resized_profile_shows_the_airfoil_whole() {
    let mut h = harness_of(911.0, 512.0);
    fitted(&mut h, "2430", 10);
    assert!(whole(&h));
    let fold = |h: &mut Harness<'static, App>| {
        key(h, egui::Key::B, egui::Modifiers::COMMAND);
        h.run_steps(5);
    };
    fold(&mut h);
    assert!(whole(&h) && h.state().main_plot.view.follow, "the settings column folded");
    h.set_size(egui::vec2(1300.0, 460.0));
    h.run_steps(5);
    assert!(whole(&h) && h.state().main_plot.view.follow, "the window wider and lower");
    let at = profile_frame(&h).center();
    wheel(&mut h, at, egui::Modifiers::NONE);
    h.run_steps(2);
    let zoomed = h.state().main_plot.view.shown.unwrap();
    fold(&mut h);
    let shown = h.state().main_plot.view.shown.unwrap();
    assert!((shown.width() / zoomed.width() - 1.0).abs() < 1e-9 && !h.state().main_plot.view.follow, "a zoomed view is the user's: {zoomed:?} {shown:?}");
}

/// The zoom readout says how much autoscale would widen the view, also
/// where another airfoil took the place of the one the view was last fitted
/// to (review finding 38).
#[test]
fn the_zoom_readout_is_of_the_airfoil_on_screen() {
    let mut h = harness();
    h.state_mut().zoom_ms = 0;
    show_points(&mut h, "unit", naca("2412"));
    let at = profile_frame(&h).center();
    wheel(&mut h, at, egui::Modifiers::NONE);
    h.run_steps(2);
    // Thicker and larger: its autoscaled view is not as much wider as it is.
    show_points(&mut h, "larger", naca("0030").iter().map(|p| *p * 1.9).collect());
    h.set_size(egui::vec2(1500.0, 700.0));
    h.run_steps(4);
    let view = &h.state().main_plot.view;
    assert!(!view.follow, "the zoomed view stays");
    let (zoomed, readout) = (view.shown.unwrap(), view.zoom_readout.clone());
    double_click_at(&mut h, at.x, at.y);
    h.run_steps(3);
    let auto = h.state().main_plot.view.shown.unwrap();
    assert!(whole(&h));
    assert_eq!(readout, crate::plots::zoom_words(auto.width() / zoomed.width()));
}

/// Another airfoil in a view the user has not moved shows whole: the view
/// stays where it holds it, else it is fitted. A view the user zoomed stays
/// (review finding 39).
#[test]
fn another_airfoil_is_not_cut_off_in_a_view_nobody_moved() {
    let mut h = harness_of(911.0, 512.0);
    h.state_mut().zoom_ms = 0;
    let flapped = || naca("0012").iter().map(|p| Vec2::new(p.x, p.y - (p.x - 0.6).max(0.0))).collect::<Vec<_>>();
    show_points(&mut h, "plain", naca("0012"));
    let plain = h.state().main_plot.view.shown.unwrap();
    show_points(&mut h, "flapped", flapped());
    assert!(whole(&h) && h.state().main_plot.view.follow, "the flap in view");
    let view = h.state().main_plot.view.shown.unwrap();
    assert_ne!(view, plain);
    show_points(&mut h, "thin", naca("0009"));
    assert_eq!(h.state().main_plot.view.shown.unwrap(), view, "whole in the view there is, which stays");
    // Held, a frame of another size still shows it whole.
    h.set_size(egui::vec2(1100.0, 440.0));
    h.run_steps(5);
    assert!(whole(&h));
    let at = profile_frame(&h).center();
    wheel(&mut h, at, egui::Modifiers::NONE);
    h.run_steps(2);
    let zoomed = h.state().main_plot.view.shown.unwrap();
    show_points(&mut h, "flapped again", flapped());
    assert_eq!(h.state().main_plot.view.shown.unwrap(), zoomed, "the user's view stays");
}

/// A run opened on an empty sheet follows its data, though the airfoil is
/// placed twice before the first frame: as the project holds it, then as
/// the run is aligned (review finding 40).
#[test]
fn a_run_shown_on_an_empty_sheet_is_not_marked_as_zoomed() {
    let mut h = harness();
    fitted(&mut h, "4412", 10);
    let held = h.state().main_plot.data().to_vec();
    h.state_mut().align_shown_to_curve();
    h.run_steps(3);
    let run = h.state().shown().cloned().expect("the run");
    h.state_mut().clear_airfoil();
    h.run_steps(2);
    h.state_mut().show_run(&run);
    assert_ne!(h.state().main_plot.data(), held.as_slice(), "aligned to its curve");
    h.run_steps(3);
    assert!(h.state().main_plot.view.follow && whole(&h));
}

/// The worst point's callout never says of a miss that it is 1 times its
/// tolerance: it takes the figures that tell the two apart.
#[test]
fn a_near_miss_is_not_called_once_the_tolerance() {
    use crate::sheet::times_words;
    assert_eq!([1.03, 1.0004, 1.049].map(times_words), ["1.03", "1.0004", "1.05"]);
    assert_eq!([0.996, 1.0].map(times_words), ["0.996", "1"]);
    assert_eq!([1.06, 2.34, 9.4, 12.6].map(times_words), ["1.1", "2.3", "9.4", "13"]);
}

/// Z goes back only for the run it zoomed: on another run it zooms to that
/// one's worst point, and the next Z puts the view before the first zoom
/// back. Views from before an autoscale are gone (review finding 48).
#[test]
fn z_on_another_run_zooms_to_its_own_worst_point() {
    let mut h = harness();
    fitted(&mut h, "2412", 8);
    fit(&mut h, 12);
    let show = |h: &mut Harness<'static, App>, run: u32| {
        h.state_mut().select_run(Row::Run(run));
        h.run_steps(3);
    };
    let z = |h: &mut Harness<'static, App>| {
        key(h, egui::Key::Z, egui::Modifiers::NONE);
        h.run_steps(3);
    };
    // Zoomed 20 times with the shown run's worst point in the middle.
    let on_its_worst = |h: &mut Harness<'static, App>, before: egui_plot::PlotBounds, when: &str| {
        let worst = h.state_mut().worst_point().expect("a worst point");
        let (at, view) = (h.state().main_plot.data()[worst], h.state().main_plot.view.shown.unwrap());
        assert!((before.width() / view.width() - 20.0).abs() < 1e-3, "{when}: {view:?}");
        assert!((view.center().x - at.x).abs() < 0.05 * view.width() && (view.center().y - at.y).abs() < 0.05 * view.height(), "{when}: {view:?} on {at:?}");
        worst
    };
    show(&mut h, 1);
    let before = h.state().main_plot.view.shown.unwrap();
    z(&mut h);
    let first = on_its_worst(&mut h, before, "run 1");
    show(&mut h, 2);
    assert!(h.state().main_plot.drawn.worst.is_none(), "Z zoomed to the point of run 1, so run 2's is not marked");
    z(&mut h);
    assert_ne!(on_its_worst(&mut h, before, "run 2"), first, "two places");
    z(&mut h);
    assert_eq!(h.state().main_plot.view.shown.unwrap(), before, "the view before the first zoom");
    assert!(h.state().main_plot.view.follow && !h.state().trace.zoomed());
    // Zoomed by Z, autoscaled, then another airfoil in the view there is:
    // Z zooms there at once.
    z(&mut h);
    let at = profile_frame(&h).center();
    double_click_at(&mut h, at.x, at.y);
    h.run_steps(3);
    h.state_mut().new_naca_airfoil("0009", 41, true);
    fit(&mut h, 8);
    assert!(!h.state().main_plot.view.follow, "held");
    double_click_at(&mut h, at.x, at.y);
    h.run_steps(3);
    let before = h.state().main_plot.view.shown.unwrap();
    show(&mut h, 2);
    show(&mut h, 3);
    z(&mut h);
    on_its_worst(&mut h, before, "after the autoscale");
}

/// While several airfoils are fitted the junctions have the chips they have
/// while one is: the continuity fitted and the place (review finding 46).
#[test]
fn the_junctions_have_chips_while_several_airfoils_are_fitted() {
    let (mut h, _) = crate::ui_tests::naca_airfoils(&["2412", "4415"]);
    h.state_mut().live_mode = crate::job::LiveMode::Detailed;
    h.state_mut().settings.control_points.value.set(40);
    h.run_steps(2);
    let chips = |h: &mut Harness<'static, App>| {
        let mut seen = vec![];
        for _ in 0..3000 {
            h.step();
            if !h.state().fitting() {
                break;
            }
            seen.extend(h.state().main_plot.drawn.chips.iter().map(|(_, text, tip, _)| (text.clone(), tip.clone())));
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        seen.dedup();
        seen
    };
    h.state_mut().on_fit();
    let one = chips(&mut h);
    assert_eq!(one, [("C3".to_string(), "Junction at the nose, fitted C3".to_string())]);
    h.run_steps(3);
    h.state_mut().fit_airfoils(false);
    assert_eq!(chips(&mut h), one);
}

/// A chart keeps its x axis's numbers and title in its box however low it
/// is: the runs chart in the least window, the preview of the load window
/// there, and the profile under the tallest log (review finding 329).
#[test]
fn a_low_chart_keeps_its_x_axis_in_its_box() {
    let axis_in_view = |h: &Harness<'static, App>, drawn: &crate::plots::ChartDrawn, what: &str| {
        let (outer, frame) = (drawn.outer.unwrap(), drawn.frame.unwrap());
        assert!(!drawn.x_labels.is_empty(), "{what}: numbers");
        for l in drawn.x_labels.iter().chain(&drawn.y_labels) {
            assert!(outer.contains_rect(*l), "{what}: {l:?} in {outer:?}");
        }
        assert!(outer.contains_rect(drawn.y_title.unwrap()), "{what}: the y title {:?} in {outer:?}", drawn.y_title);
        let texts = crate::mixing_tests::texts_in(h, outer);
        // The lowest text in the middle under the plot area.
        let under = texts.iter().filter(|(_, at)| (at.center().x - frame.center().x).abs() < 1.0 && at.top() > frame.bottom());
        let (title, at) = under.max_by(|a, b| a.1.top().total_cmp(&b.1.top())).unwrap_or_else(|| panic!("{what}: no title under {frame:?}: {texts:?}"));
        assert!(title.parse::<f64>().is_err(), "{what}: a number {title:?}, no title");
        assert!(at.bottom() <= outer.bottom(), "{what}: {title:?} at {at:?} in {outer:?}");
    };
    let mut h = harness_of(880.0, 420.0);
    h.state_mut().zoom_ms = 0;
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    sweep_counts(&mut h, 6, 8);
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().set_log_view(2);
    h.run_steps(4);
    shot(&mut h, "low_runs_chart");
    let drawn = h.state().comparison.view.drawn.clone();
    let area = drawn.frame.unwrap();
    assert!(area.height() < 64.0 && area.height() > 8.0, "a low plot area, {area:?}");
    axis_in_view(&h, &drawn, "the runs chart");
    // The profile under the tallest log.
    h.set_size(egui::vec2(1500.0, 950.0));
    h.state_mut().log_height = Some(5000.0);
    h.run_steps(4);
    shot(&mut h, "low_profile");
    let profile = h.state().regions.profile;
    assert!(profile_frame(&h).height() < 64.0, "{profile:?}");
    let (_, at) = crate::mixing_tests::texts_in(&h, profile).into_iter().find(|(t, _)| t == "x/c").expect("the profile's x title");
    assert!(at.bottom() <= profile.bottom(), "{at:?} in {profile:?}");
    // The preview of a file with mistakes: a point far off the outline.
    let mut h = harness_of(880.0, 420.0);
    let mut lines: Vec<String> = Naca4::new("2412", true).unwrap().points(41).iter().map(|q| format!("{:.6} {:.6}", q.x, q.y)).collect();
    lines.insert(20, "0.500000 0.900000".into());
    h.state_mut().paste_text(&format!("bump\n{}", lines.join("\n")));
    h.run_steps(4);
    shot(&mut h, "low_preview");
    let drawn = match &h.state().dialog {
        Some(crate::dialogs::Dialog::ReadReport(r)) => {
            assert!(r.has_mistakes());
            r.view.drawn.clone()
        }
        _ => panic!("the load window"),
    };
    axis_in_view(&h, &drawn, "the preview");
}

/// While a fit runs the profile draws every whisker in pencil, as the trace
/// draws its stems, the tolerance line where it is; the run ended, its
/// misses are in alert (review finding 361).
#[test]
fn the_profile_marks_no_miss_while_a_fit_runs() {
    let mut h = harness();
    h.state_mut().zoom_ms = 0;
    h.state_mut().new_naca_airfoil("2412", 81, true);
    {
        let app = h.state_mut();
        app.main_plot.deviation_on = true;
        app.settings.tolerance_goal = true;
        app.settings.auto_tolerance = false;
        app.settings.tolerance = 1e-5;
    }
    h.run_steps(2);
    let beyond = |h: &Harness<'static, App>| h.state().main_plot.drawn.deviation.as_ref().map(|d| d.beyond.iter().map(Vec::len).sum::<usize>());
    crate::test_support::start_held_fit(&mut h);
    crate::ui_tests::until_a_live_step(&mut h);
    assert!(h.state().main_plot.misses() > 0, "an early step misses");
    assert_eq!(beyond(&h), Some(0), "none in alert");
    assert!(!h.state().main_plot.tolerance_line.is_empty(), "the tolerance line stays");
    shot(&mut h, "live_whiskers");
    crate::test_support::finish_held(&mut h);
    h.run_steps(2);
    // The run judged by a tolerance it misses.
    judge_by(&mut h, Some(1e-9));
    h.run_steps(3);
    assert!(beyond(&h).unwrap() > 0, "misses of the ended run");
}

/// The circles the last frame painted that stand in `rect`.
fn circles(h: &Harness<'static, App>, rect: egui::Rect) -> Vec<egui::epaint::CircleShape> {
    let circle = |(shape, _)| match shape {
        &egui::Shape::Circle(c) if rect.contains(c.center) => Some(c),
        _ => None,
    };
    leaves(&h.output().shapes).into_iter().filter_map(circle).collect()
}

/// The pin's thin ring stands clear of the probe's ring, and that round a
/// 9-point mark fits inside it (review finding 362).
#[test]
fn a_pinned_probe_has_a_ring_apart_from_the_probes() {
    let mut h = harness();
    fitted(&mut h, "2412", 8);
    h.run_steps(2);
    let at = h.state().main_plot.drawn.data[12];
    let rings = |h: &Harness<'static, App>| -> Vec<(f32, f32)> {
        let probe = h.state().main_plot.drawn.probe.expect("the probe");
        let ink = h.state().palette.ink;
        let of = circles(h, egui::Rect::from_center_size(probe, egui::Vec2::splat(0.5)));
        // The radii each covers: egui draws the pen outside the radius.
        let mut out: Vec<_> = of.iter().filter(|c| c.stroke.color == ink).map(|c| (c.radius, c.radius + c.stroke.width)).collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    };
    hover_at(&mut h, at);
    h.run_steps(2);
    let one = rings(&h);
    assert_eq!(one.len(), 1, "{one:?}");
    h.state_mut().probe.choose(Some((12, None)));
    hover_at(&mut h, egui::pos2(1.0, 1.0));
    h.run_steps(2);
    shot(&mut h, "pinned_probe");
    let two = rings(&h);
    let (probe, pin) = (two[0], *two.last().unwrap());
    assert_eq!(probe, one[0], "the probe's ring stays as it was");
    assert!(pin.0 - probe.1 >= 0.5, "the pin's ring {pin:?} apart from the probe's {probe:?}");
}

/// Where the Deviation toggle of the legend strip stands.
fn deviation_toggle(h: &Harness<'static, App>) -> egui::Rect {
    let strip = h.state().regions.legend;
    crate::ui_tests::rects_of(h, "Deviation").into_iter().find(|r| strip.contains(r.center())).expect("the toggle")
}

/// The Deviation toggle's last whisker is in alert only where the run shown
/// misses its tolerance; the hollow ends of its picture, all three while it
/// is off, are filled with the toggle's fill, so no whisker runs through
/// its ring (review findings 363 and 386).
#[test]
fn the_deviation_toggle_shows_a_miss_only_of_a_run_that_missed() {
    let mut h = harness();
    fitted(&mut h, "2412", 8);
    let look = |h: &mut Harness<'static, App>, on: bool, tolerance: Option<f64>| {
        h.state_mut().main_plot.deviation_on = on;
        h.state_mut().main_plot.refresh_deviation();
        judge_by(h, tolerance);
        hover_at(h, egui::pos2(1.0, 1.0));
        h.run_steps(3);
        shot(h, &format!("deviation_toggle_{on}_{}", tolerance.is_some_and(|t| t < 1e-5)));
        let alert = h.state().palette.alert;
        let ends = circles(h, deviation_toggle(h));
        assert_eq!(ends.len(), 3, "an end a whisker: {ends:?}");
        assert!(ends.iter().all(|c| c.fill.a() == 255), "no whisker shows through its end, on {on}: {ends:?}");
        ends.iter().any(|c| c.fill == alert || c.stroke.color == alert)
    };
    assert!(!look(&mut h, true, None), "no tolerance");
    assert!(!look(&mut h, true, Some(1.0)), "met");
    assert!(look(&mut h, true, Some(1e-9)), "missed");
    assert!(!look(&mut h, false, Some(1e-9)), "off");
}

/// A dot is as wide as its size in the theme says, whatever its halo: the
/// curvature extrema on the profile, as in the trace and on their toggle,
/// the runs of the chart and the maxima of the shape chart (review finding
/// 387).
#[test]
fn a_dot_is_as_wide_as_its_size_says() {
    let mut h = harness_of(1500.0, 1400.0);
    fitted(&mut h, "2412", 8);
    h.state_mut().main_plot.show_extrema = true;
    h.state_mut().main_plot.refresh_extrema();
    h.state_mut().store.set_bool("report/open/Shape", true);
    h.state_mut().set_log_view(2);
    h.run_steps(4);
    let p = h.state().palette.clone();
    // The fill reaches the radius; egui draws the pen outside it.
    let dots = |rect: egui::Rect| -> Vec<f32> {
        circles(&h, rect).into_iter().filter(|c| c.fill != p.sheet && c.stroke.color == p.sheet && c.stroke.width > 0.0).map(|c| 2.0 * c.radius).collect()
    };
    let extrema = dots(profile_frame(&h));
    assert!(!extrema.is_empty() && extrema.iter().all(|d| *d == size::EXTREMUM_DOT), "{extrema:?}");
    let runs = dots(h.state().comparison.view.drawn.frame.unwrap());
    assert_eq!(runs, [size::RUN_MARK]);
    let shape = h.state().report_panel.as_ref().unwrap().view.drawn.frame.unwrap();
    assert_eq!(dots(shape), [size::MAXIMUM_DOT; 2], "the maxima");
}

/// Runs of one airfoil within a decade are read on the log chart's axis: it
/// has a line at the power of ten in view alone, and numbers beside it
/// (review finding 280).
#[test]
fn the_runs_chart_has_numbers_within_a_decade() {
    let mut h = harness();
    fitted(&mut h, "2412", 10);
    h.state_mut().set_log_view(2);
    h.run_steps(4);
    let c = &h.state().comparison;
    assert!(c.log_y && c.points.len() == 1, "{:?}", c.points);
    assert!(c.view.drawn.y_labels.len() >= 3, "{:?}", c.view.drawn.y_labels);
}

/// Curve switched off on the profile takes the compared runs' curves from it,
/// as the shown run's, and leaves their lines in the trace (review finding
/// 296).
#[test]
fn compared_runs_stay_in_the_trace_with_the_curve_off() {
    let mut h = small_project(1500.0, 950.0);
    h.state_mut().zoom_ms = 0;
    h.state_mut().select_run(Row::Run(1));
    h.run_steps(3);
    let order = h.state_mut().table().order.clone();
    for n in [2, 3] {
        h.state_mut().click_run(Row::Run(n), &order, egui::Modifiers::COMMAND);
    }
    h.run_steps(4);
    let drawn = |h: &Harness<'static, App>| {
        let profile = &h.state().main_plot.drawn;
        (h.state().trace.drawn.compared.len(), profile.compared.iter().flatten().map(Vec::len).sum::<usize>() > 0, profile.compared_labels.len())
    };
    assert_eq!(drawn(&h), (4, true, 2), "a deviation and a curvature line each");
    h.state_mut().main_plot.show_curve = false;
    h.state_mut().main_plot.refresh_curve();
    h.run_steps(4);
    shot(&mut h, "compared_with_the_curve_off");
    assert_eq!(drawn(&h), (4, false, 0));
    // The pointer over the profile meets none of them.
    let frame = profile_frame(&h);
    hover_at(&mut h, frame.center());
    assert_eq!(h.state().main_plot.drawn.compared_hover, None);
    h.state_mut().main_plot.show_curve = true;
    h.state_mut().main_plot.refresh_curve();
    h.run_steps(4);
    assert_eq!(drawn(&h), (4, true, 2));
}

/// The straight lines painted in the last frame, along or down.
fn straight_lines(h: &Harness<'static, App>) -> Vec<[egui::Pos2; 2]> {
    let line = |c: &egui::epaint::ClippedShape| match &c.shape {
        egui::Shape::LineSegment { points, .. } if points[0].x == points[1].x || points[0].y == points[1].y => Some(*points),
        _ => None,
    };
    h.output().shapes.iter().filter_map(line).collect()
}

/// The last step of a fit the user cancelled is judged by nothing, as a
/// step of a running fit: with its tolerance missed, its stems are pencil
/// inside the corridor's scale, its whiskers and its worst point are not
/// in alert, and no line of the report is. Review finding 372.
#[test]
fn a_cancelled_step_is_not_judged_by_the_tolerance() {
    let mut h = harness_of(1500.0, 1500.0);
    fitted(&mut h, "2412", 8);
    h.state_mut().main_plot.deviation_on = true;
    let look = |h: &mut Harness<'static, App>, cancelled: bool| {
        let app = h.state_mut();
        let mut fit = app.fit().unwrap().clone();
        fit.cancelled = cancelled;
        fit.report.as_mut().unwrap().tolerance = Some(1e-5);
        *app.fit_mut().unwrap() = fit.clone();
        let run = std::sync::Arc::make_mut(app.projects.file.as_mut().unwrap().runs.last_mut().unwrap());
        run.options_mut().unwrap().tolerance = Some(1e-5);
        run.result = fit;
        app.projects.touch();
        app.show_current_fit();
        app.refresh_comparison();
        h.run_steps(4);
    };
    // The whiskers drawn as misses.
    let whiskers = |app: &App| app.main_plot.drawn.deviation.as_ref().expect("whiskers").beyond.iter().map(Vec::len).sum::<usize>();
    look(&mut h, false);
    let app = h.state();
    let edge = app.trace.drawn.corridor[0];
    assert!(app.trace.drawn.beyond > 0 && whiskers(app) > 0 && app.main_plot.drawn.callout.is_some(), "a finished run that missed");
    look(&mut h, true);
    shot(&mut h, "cancelled_not_judged");
    let app = h.state();
    let drawn = &app.trace.drawn;
    assert_eq!((drawn.beyond, whiskers(app)), (0, 0));
    assert!(drawn.corridor[0] < edge - 1.0, "the corridor's scale, not the deviations': {:?}", drawn.corridor);
    assert!(drawn.worst.is_some() && app.main_plot.drawn.worst.is_some(), "its worst point is named");
    assert!(app.main_plot.drawn.callout.is_none(), "the callout waits for the pointer");
    let alert = app.palette.alert;
    let red: Vec<String> = crate::ui_tests::painted_text_colors(&h).into_iter().filter(|t| t.1 == alert).map(|t| t.0).collect();
    assert!(red.is_empty(), "{red:?}");
}

/// The plots mark a miss only where the report's lamp is for a missed
/// tolerance: in alert is the fit a search ended on without reaching its
/// tolerance, on the search's row and as itself; an earlier fit of the
/// search, and one a cancelled search ended on, is drawn in pencil, its
/// callout waiting for the pointer, against the same tolerance line and
/// corridor. Review finding 898.
#[test]
fn the_plots_mark_a_miss_only_where_the_report_does() {
    use crate::runs::Attention;
    let mut h = harness_of(1500.0, 1500.0);
    h.state_mut().zoom_ms = 0;
    h.state_mut().new_naca_airfoil("2412", 23, true);
    {
        let s = &mut h.state_mut().settings;
        (s.tolerance_goal, s.auto_tolerance, s.tolerance) = (true, false, 1e-9);
        s.control_points.value.set(8);
    }
    h.state_mut().main_plot.deviation_on = true;
    h.run_steps(3);
    h.state_mut().on_fit();
    finish(&mut h);
    let (search, ended_on) = h.state().projects.searches().last().map(|s| (s.number, s.ended_on.unwrap())).unwrap();
    let earlier = h.state().projects.runs().iter().map(|r| r.number).find(|n| *n != ended_on).expect("an earlier fit");
    let mut check = |row: Row, attention: Option<Attention>, what: &str| {
        h.state_mut().select_run(row);
        hover_at(&mut h, egui::pos2(1.0, 1.0));
        h.run_steps(4);
        shot(&mut h, &format!("judged_{}", what.replace(' ', "_")));
        let app = h.state();
        assert_eq!(app.attention(), attention, "{what}");
        let missed = attention == Some(Attention::Missed);
        let (plot, trace) = (&app.main_plot.drawn, &app.trace.drawn);
        assert!(app.main_plot.misses() > 0 && plot.worst.is_some() && trace.worst.is_some(), "{what}: beyond the tolerance, its worst point named");
        assert!(!app.main_plot.tolerance_line.is_empty() && trace.corridor.len() == 2, "{what}: the tolerance is drawn");
        let whiskers = plot.deviation.as_ref().expect("whiskers").beyond.iter().map(Vec::len).sum::<usize>();
        assert_eq!((whiskers > 0, trace.beyond > 0, plot.callout.is_some()), (missed, missed, missed), "{what}");
        let alert = app.palette.alert;
        let red = |rect: egui::Rect| circles(&h, rect).iter().any(|c| c.fill == alert || c.stroke.color == alert);
        assert_eq!((red(app.regions.profile), red(app.regions.trace.unwrap()), red(deviation_toggle(&h))), (missed, missed, missed), "{what}: in alert");
        let tag = trace.worst.clone().unwrap();
        let color = crate::ui_tests::painted_text_colors(&h).into_iter().find(|t| t.0 == tag).expect("the tag").1;
        assert_eq!(color == alert, missed, "{what}: the tag");
    };
    check(Row::Search(search), Some(Attention::Missed), "the search");
    check(Row::Run(ended_on), Some(Attention::Missed), "the fit it ended on");
    check(Row::Run(earlier), None, "an earlier fit");
    let app = h.state_mut();
    std::sync::Arc::make_mut(app.projects.file.as_mut().unwrap().searches.last_mut().unwrap()).outcome.cancelled = true;
    app.projects.touch();
    let mut check = |row: Row, attention: Option<Attention>, what: &str| {
        h.state_mut().select_run(row);
        h.run_steps(4);
        let app = h.state();
        assert_eq!(app.attention(), attention, "{what}");
        assert_eq!((app.trace.drawn.beyond, app.main_plot.drawn.callout.is_some()), (0, false), "{what}");
    };
    check(Row::Run(ended_on), None, "the fit a cancelled search ended on");
    check(Row::Search(search), Some(Attention::Cancelled), "a cancelled search");
}

/// The trace on its own tab has no line of its own under the title row's:
/// one rule parts them, as on every tab, in both views. Review finding
/// 388.
#[test]
fn one_rule_parts_the_trace_tab_from_the_title_row() {
    let mut h = harness_of(911.0, 512.0);
    fitted(&mut h, "2412", 8);
    let mut mixed = crate::mixing_tests::three_mixed();
    mixed.set_size(egui::vec2(911.0, 512.0));
    for h in [&mut h, &mut mixed] {
        h.run_steps(4);
        h.state_mut().set_sheet_tab(crate::sheet::TAB_TRACE);
        h.run_steps(3);
        let title = h.state().regions.title;
        let rules: Vec<f32> = straight_lines(h)
            .into_iter()
            .filter(|[a, b]| a.y == b.y && (a.y - title.bottom()).abs() < 2.0 && (b.x - a.x).abs() > 0.9 * title.width())
            .map(|l| l[0].y)
            .collect();
        assert_eq!(rules.len(), 1, "{rules:?} about {}", title.bottom());
    }
}

/// A side's name on the trace's axis and "Whole outline" are in ink under
/// the pointer, as the app's other tabs. Review finding 391.
#[test]
fn the_traces_side_names_answer_the_pointer() {
    let mut h = harness_of(1500.0, 950.0);
    fitted(&mut h, "2412", 8);
    h.run_steps(3);
    let p = h.state().palette.clone();
    let colour = |h: &Harness<'static, App>, name: &str| crate::ui_tests::painted_text_colors(h).into_iter().find(|t| t.0 == name).unwrap_or_else(|| panic!("{name}")).1;
    let names = h.state().trace.drawn.names.clone();
    assert!(!names.is_empty());
    for (at, name, _) in &names {
        hover_at(&mut h, egui::pos2(5.0, 5.0));
        assert_eq!(colour(&h, name), p.pencil, "{name}");
        hover_at(&mut h, at.center());
        assert_eq!(colour(&h, name), p.ink, "{name} under the pointer");
    }
    crate::ui_tests::click_at(&mut h, names[0].0.center().x, names[0].0.center().y);
    h.run_steps(4);
    let whole = h.state().trace.drawn.whole.expect("Whole outline while zoomed");
    hover_at(&mut h, egui::pos2(5.0, 5.0));
    assert_eq!(colour(&h, "Whole outline"), p.pencil);
    hover_at(&mut h, whole.center());
    assert_eq!(colour(&h, "Whole outline"), p.ink, "under the pointer");
}

/// The left axes of the profile and of the trace's channels under it are
/// one line down the sheet. Review finding 392.
#[test]
fn the_left_axes_of_the_profile_and_the_trace_are_one_line() {
    let mut h = harness_of(1500.0, 950.0);
    fitted(&mut h, "2412", 8);
    h.run_steps(3);
    let mut mixed = crate::mixing_tests::three_mixed();
    mixed.set_size(egui::vec2(1500.0, 950.0));
    mixed.run_steps(4);
    for (h, channels) in [(&h, 2), (&mixed, 1)] {
        let sheet = h.state().regions.sheet;
        let left = {
            let app = h.state();
            let plot = if channels == 2 { &app.main_plot } else { &app.mix_view.plot };
            crate::plots::profile_frame(app.regions.profile, plot.left_gutter()).left()
        };
        let axes: Vec<f32> = straight_lines(h)
            .into_iter()
            .filter(|[a, b]| a.x == b.x && (a.x - left).abs() < 2.0 && (b.y - a.y).abs() > 20.0 && sheet.contains(a.lerp(*b, 0.5)))
            .map(|l| l[0].x)
            .collect();
        assert_eq!(axes, vec![left - 0.5; channels + 1], "the profile's and {channels} channels'");
    }
}

/// The compared runs' lines in the trace have no labels, which stood on the
/// lines: the one under the pointer says whose it is, as on the profile, its
/// row in the log is lit, and a click or a tap there shows that run and pins
/// no point. Review finding 321.
#[test]
fn a_compared_line_in_the_trace_is_named_under_the_pointer() {
    let mut h = small_project(1500.0, 950.0);
    h.state_mut().zoom_ms = 0;
    h.state_mut().select_run(Row::Run(1));
    h.run_steps(3);
    let order = h.state_mut().table().order.clone();
    for n in [2, 3] {
        h.state_mut().click_run(Row::Run(n), &order, egui::Modifiers::COMMAND);
    }
    h.run_steps(4);
    let trace = h.state().regions.trace.expect("the trace");
    let named: Vec<String> = texts_in(&h, trace).into_iter().map(|t| t.0).filter(|t| t.starts_with("run ")).collect();
    assert!(named.is_empty(), "no labels on the lines: {named:?}");
    // In the deviation: the runs' curvatures lie on one another.
    let area = h.state().trace.drawn.channels[0].2;
    let mut met = vec![];
    for across in [0.2, 0.35, 0.65, 0.8] {
        let mut y = area.top() + 1.0;
        while y < area.bottom() && met.len() < 2 {
            let at = egui::pos2(area.left() + across * area.width(), y);
            hover_at(&mut h, at);
            if let Some(Row::Run(n)) = h.state().explorer.hovered_on_plot {
                if met.iter().all(|(m, _)| *m != n) {
                    met.push((n, at));
                }
            }
            y += 2.0;
        }
    }
    met.sort_by_key(|m| m.0);
    assert_eq!(met.iter().map(|m| m.0).collect::<Vec<_>>(), [2, 3], "each found under the pointer");
    let tips = tooltips_at(&mut h, met[1].1);
    assert!(tips.iter().any(|t| t.starts_with("Run 3: ")), "{tips:?}");
    shot(&mut h, "compared_in_the_trace");
    click_at(&mut h, met[1].1.x, met[1].1.y);
    assert_eq!(h.state().shown_run(), Some(3));
    assert_eq!(h.state().probe.pinned(), None, "the click showed the run, it pinned no point");
    // A tap, whose release takes the pointer away, does the same.
    let first = h.state().comparing.rows.iter().position(|(r, _)| *r == Row::Run(1)).expect("run 1 is compared now");
    h.state_mut().show_compared(first);
    h.run_steps(4);
    assert_eq!(h.state().shown_run(), Some(1));
    tap(&mut h, met[1].1);
    assert_eq!((h.state().shown_run(), h.state().probe.pinned()), (Some(3), None), "the tap");
    // Enter, while the trace has the keys, is the pinned point's, also with
    // the pointer on a compared line.
    let id = h.state().trace.drawn.id.expect("the trace");
    h.ctx.memory_mut(|m| m.request_focus(id));
    h.run_steps(2);
    key(&mut h, egui::Key::Home, egui::Modifiers::NONE);
    let pinned = h.state().probe.pinned();
    hover_at(&mut h, met[0].1);
    assert_eq!(h.state().explorer.hovered_on_plot, Some(Row::Run(2)));
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(4);
    assert!(!h.state().main_plot.view.follow, "the profile shows the point");
    assert!(pinned.is_some() && h.state().probe.pinned() == pinned);
    assert_eq!(h.state().shown_run(), Some(3), "Enter shows no run");
}

/// Zoomed in as far as it goes, the trace stays where it is however far the
/// wheel turns on, with the place under the pointer where it was. Review
/// finding 323.
#[test]
fn the_wheel_at_the_deepest_zoom_leaves_the_trace_where_it_is() {
    let mut h = harness_of(1500.0, 950.0);
    fitted(&mut h, "2412", 8);
    h.run_steps(3);
    let area = h.state().trace.drawn.channels[0].2;
    let at = egui::pos2(area.left() + 0.3 * area.width(), area.center().y);
    let under = |h: &Harness<'static, App>| {
        let (lo, hi) = h.state().trace.drawn.view;
        lo + 0.3 * (hi - lo)
    };
    let before = under(&h);
    let span = |h: &Harness<'static, App>| h.state().trace.drawn.view.1 - h.state().trace.drawn.view.0;
    let mut turns = 0;
    while span(&h) > 1.0001e-4 {
        wheel(&mut h, at, egui::Modifiers::NONE);
        turns += 1;
        assert!(turns < 200, "{}", span(&h));
    }
    h.run_steps(2);
    let deepest = h.state().trace.drawn.view;
    assert!((under(&h) - before).abs() < 1e-6, "{before} {}", under(&h));
    for _ in 0..5 {
        wheel(&mut h, at, egui::Modifiers::NONE);
    }
    h.run_steps(2);
    let view = h.state().trace.drawn.view;
    assert!((view.0 - deepest.0).abs() < 1e-9 && (view.1 - deepest.1).abs() < 1e-9, "{deepest:?} {view:?}");
}

/// A stem, its dot and the worst one's leader are on one line, and each stem
/// fills whole pixels: one of 1 point stands on a pixel's middle, a missed
/// one, 2 points wide, between two. Review finding 324.
#[test]
fn a_missed_stem_and_its_dot_are_on_one_line() {
    let mut h = harness_of(1500.0, 950.0);
    fitted(&mut h, "2412", 8);
    {
        let app = h.state_mut();
        let mut fit = app.fit().unwrap().clone();
        let tolerance = fit.report.as_ref().unwrap().max_deviation / 2.0;
        fit.report.as_mut().unwrap().tolerance = Some(tolerance);
        *app.fit_mut().unwrap() = fit.clone();
        let run = std::sync::Arc::make_mut(app.projects.file.as_mut().unwrap().runs.last_mut().unwrap());
        run.options_mut().unwrap().tolerance = Some(tolerance);
        run.result = fit;
        app.projects.touch();
        app.show_current_fit();
        app.refresh_comparison();
    }
    h.run_steps(4);
    let area = h.state().trace.drawn.channels[0].2;
    let (alert, pencil) = (h.state().palette.alert, h.state().palette.pencil);
    let shapes = &h.output().shapes;
    let stems = |color: egui::Color32, width: f32| -> Vec<f32> {
        let upright = leaves(shapes).into_iter().filter_map(|(shape, _)| match shape {
            egui::Shape::LineSegment { points, stroke } if stroke.color == color && stroke.width == width && points[0].x == points[1].x => Some(points[0]),
            _ => None,
        });
        upright.filter(|q| area.contains(*q)).map(|q| q.x).collect()
    };
    let dots = |color: egui::Color32, across: f32| -> Vec<f32> {
        let round = leaves(shapes).into_iter().filter_map(|(shape, _)| match shape {
            egui::Shape::Circle(c) if c.fill == color && c.radius == across / 2.0 => Some(c.center),
            _ => None,
        });
        round.filter(|q| area.x_range().contains(q.x) && area.expand(4.0).contains(*q)).map(|q| q.x).collect()
    };
    let (missed, kept) = (stems(alert, 2.0), stems(pencil, 1.0));
    assert!(missed.len() > 2 && kept.len() > 10, "{missed:?} {kept:?}");
    assert!(missed.iter().all(|x| x.fract() == 0.0), "{missed:?}");
    assert!(kept.iter().all(|x| x.fract() == 0.5), "{kept:?}");
    let missed_dots = dots(alert, size::MISS_DOT);
    assert!(missed.iter().all(|x| missed_dots.contains(x)), "{missed:?} {missed_dots:?}");
    let worst = h.state().trace.drawn.worst_stem.expect("the worst stem's tag");
    assert!(missed.contains(&worst), "its leader: {worst} of {missed:?}");
}

/// The trace's side names stand a point clear of the tick labels, as
/// painted, and inside the axis row. Review finding 325.
#[test]
fn the_side_names_stand_clear_of_the_tick_labels() {
    let mut h = harness_of(1500.0, 950.0);
    fitted(&mut h, "2412", 8);
    h.run_steps(3);
    shot(&mut h, "trace_axis_row");
    let axis = h.state().trace.drawn.axis.expect("the axis row");
    let ink = |t: &egui::epaint::TextShape| t.galley.mesh_bounds.translate(t.pos.to_vec2());
    let row = painted_text_shapes(&h).filter(|t| axis.contains(text_rect(t).center()));
    let (names, ticks): (Vec<_>, Vec<_>) = row.partition(|t| crate::trace::side_names().contains(&t.galley.text()));
    assert!(names.len() == 3 && ticks.len() > 5, "{} {}", names.len(), ticks.len());
    let ticks = ticks.iter().map(|t| ink(t).bottom()).fold(0.0, f32::max);
    for name in names {
        let at = ink(name);
        assert!(at.top() >= ticks + 0.9 && at.bottom() <= axis.bottom(), "{:?} at {at:?}, the ticks to {ticks}, the row {axis:?}", name.galley.text());
    }
}

/// What the report and the settings say of a tolerance search is what it
/// showed: that one control point fewer misses the tolerance where it tried
/// that and the project holds the fit, never that no smaller count keeps it.
/// Review finding 595.
#[test]
fn a_search_claims_no_more_than_it_tried() {
    let mut h = harness_of(1500.0, 950.0);
    h.state_mut().new_naca_airfoil("2412", 41, true);
    {
        let s = &mut h.state_mut().settings;
        (s.tolerance_goal, s.auto_tolerance, s.tolerance) = (true, false, 1e-4);
        s.control_points.value.set(12);
    }
    h.run_steps(2);
    let kept = "from 12 control points to a count that keeps every point within 0.0001; one control point fewer misses it.";
    assert_eq!(h.state().plan_line(), format!("Tolerance search: {kept}"));
    h.state_mut().on_fit();
    finish(&mut h);
    let ended = "Tolerance search 1 ended on this fit, which keeps every point within 0.0001";
    assert_eq!(h.state_mut().report_what().unwrap(), format!("{ended}; one control point fewer misses it."));
    // Without the fit that missed, nothing shows it.
    let shown = h.state().shown_run().unwrap();
    let count = |h: &Harness<'static, App>, n: u32| h.state().projects.runs().iter().find(|r| r.number == n).unwrap().spline_config.num_control_points;
    let fewer = h.state().projects.runs().iter().find(|r| r.spline_config.num_control_points + 1 == count(&h, shown)).unwrap().number;
    h.state_mut().select_run(Row::Run(fewer));
    h.state_mut().delete_selected_runs();
    h.state_mut().select_run(Row::Run(shown));
    h.run_steps(2);
    assert_eq!(h.state_mut().report_what().unwrap(), format!("{ended}."));
    // Met at the fewest control points a section can have: none was tried.
    let least = h.state().settings.spline_config().unwrap().minimum_control_points();
    h.state_mut().settings.tolerance = 0.05;
    h.state_mut().settings.control_points.value.set(least);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    assert_eq!(h.state_mut().report_what().unwrap(), "Tolerance search 2 ended on this fit, which keeps every point within 0.05.");
}

/// The Junctions head says a continuity all junctions have once. Review
/// finding 596.
#[test]
fn the_junctions_head_says_a_shared_continuity_once() {
    let mut h = harness_of(1500.0, 950.0);
    h.state_mut().zoom_ms = 0;
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    h.state_mut().settings.sections.value.set(4);
    fit(&mut h, 8);
    let heads = painted_text_shapes(&h).map(|t| t.galley.text().to_string()).filter(|t| t.contains("junctions, fitted ")).collect::<Vec<_>>();
    assert!(!heads.is_empty() && heads.iter().all(|t| t.starts_with("3 junctions, fitted C3") && !t.contains("C3, C3")), "{heads:?}");
}
