//! Window tests of the plots: the profile, the trace and the framed charts.

use eframe::egui;
use egui_kittest::Harness;

use crate::app::App;
use crate::explorer::Row;
use crate::theme::size;
use crate::ui_tests::{finish, harness, hover_at, shot, small_project};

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
    h.input_mut().events.push(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: egui::vec2(0.0, 3.0),
        modifiers,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
    });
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
