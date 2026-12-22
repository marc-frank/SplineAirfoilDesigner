//! Window tests of the plots: the profile, the trace and the framed charts.

use eframe::egui;
use egui_kittest::Harness;

use crate::app::App;
use crate::ui_tests::{finish, harness, hover_at};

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
