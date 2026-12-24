//! What the window tests share: the pointer's gestures, files dropped on
//! the window, waiting with a limit, what the last frame painted, a fitted
//! airfoil, a fit held while it runs and the library project. The windows
//! themselves are made in [`crate::ui_tests`].

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;

use crate::app::App;
use crate::ui_tests::{finish, harness};

/// Judges the run on the sheet by `tolerance`, as if it had been fitted to
/// it: the tolerance of its report, on the sheet and in the project, and of
/// its settings, or of its search's, which then met it or did not.
pub(crate) fn judge_by(h: &mut Harness<'static, App>, tolerance: Option<f64>) {
    let app = h.state_mut();
    app.fit_mut().unwrap().report.as_mut().unwrap().tolerance = tolerance;
    let number = app.shown_run().unwrap();
    let file = app.projects.file.as_mut().unwrap();
    let run = Arc::make_mut(file.runs.iter_mut().find(|r| r.number == number).unwrap());
    let report = run.result.report.as_mut().unwrap();
    report.tolerance = tolerance;
    if let Some(search) = run.search {
        let search = Arc::make_mut(file.searches.iter_mut().find(|s| s.number == search).unwrap());
        let options = &mut search.optimization_config;
        options.tolerance = tolerance;
        search.outcome.met = tolerance.is_none_or(|t| report.meets(t, options.tolerance_metric));
    } else {
        run.options_mut().unwrap().tolerance = tolerance;
    }
    app.projects.touch();
}

/// A turn of a mouse's wheel by `notches`, with no key held.
pub(crate) fn wheel_event(notches: egui::Vec2) -> egui::Event {
    wheel_event_holding(notches, egui::Modifiers::NONE)
}

/// A turn of a mouse's wheel by `notches` with the keys `modifiers` held.
pub(crate) fn wheel_event_holding(notches: egui::Vec2, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: notches, modifiers, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel }
}

/// The right button pressed at `pos` and let go, a frame each, with the
/// pointer there already.
pub(crate) fn press_right(h: &mut Harness<'static, App>, pos: egui::Pos2) {
    for pressed in [true, false] {
        h.input_mut().events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE });
        h.run_steps(1);
    }
}

/// A right-click at `pos`, and what it opens laid out.
pub(crate) fn right_click_at(h: &mut Harness<'static, App>, pos: egui::Pos2) {
    h.input_mut().events.push(egui::Event::PointerMoved(pos));
    h.run_steps(1);
    press_right(h, pos);
    h.run_steps(2);
}

/// A file or folder dropped on the window, by its path.
#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

/// Drops the file or folder `path` on the window: the next frame takes it,
/// with whatever else is dropped before that.
pub(crate) fn drop_file(h: &mut Harness<'static, App>, path: impl Into<PathBuf>) {
    h.input_mut().dropped_files.push(std::sync::Arc::new(Dropped(path.into())));
}

/// Runs frames until `done`, which looks at the window before the first and
/// after each of them; fails, saying what it waited for, after two minutes.
pub(crate) fn step_until(h: &mut Harness<'static, App>, what: &str, mut done: impl FnMut(&Harness<'static, App>) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(120);
    while !done(h) {
        assert!(Instant::now() < deadline, "waited two minutes for {what}: {}", h.state().status);
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Runs frames until the runs are measured in the background.
pub(crate) fn wait_measured(h: &mut Harness<'static, App>) {
    step_until(h, "the runs to be measured", |h| h.state().measuring.is_none());
}

/// Every shape of `shapes` in the order they are painted, those within
/// others taken out of them, each with what clips it.
pub(crate) fn leaves(shapes: &[egui::epaint::ClippedShape]) -> Vec<(&egui::Shape, egui::Rect)> {
    fn walk<'a>(shape: &'a egui::Shape, clip: egui::Rect, out: &mut Vec<(&'a egui::Shape, egui::Rect)>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, clip, out)),
            _ => out.push((shape, clip)),
        }
    }
    let mut out = Vec::new();
    shapes.iter().for_each(|c| walk(&c.shape, c.clip_rect, &mut out));
    out
}

/// The texts the last frame painted, in the order they were.
pub(crate) fn painted_text_shapes<'a, S>(h: &'a Harness<'_, S>) -> impl Iterator<Item = &'a egui::epaint::TextShape> {
    leaves(&h.output().shapes).into_iter().filter_map(|(shape, _)| match shape {
        egui::Shape::Text(t) => Some(t),
        _ => None,
    })
}

/// Where a painted text stands.
pub(crate) fn text_rect(t: &egui::epaint::TextShape) -> egui::Rect {
    t.galley.rect.translate(t.pos.to_vec2())
}

/// The layers of popups, menus and windows over the window.
pub(crate) fn popup_layers(h: &Harness<'static, App>) -> Vec<egui::LayerId> {
    h.ctx.memory(|m| m.areas().visible_layer_ids()).into_iter().filter(|l| !matches!(l.order, egui::Order::Background | egui::Order::Tooltip)).collect()
}

/// The control labelled `label` of the popup or menu that is open, None
/// where it has none: a control of the window behind it, which may have the
/// same name, is not it.
pub(crate) fn menu_item<'a>(h: &'a Harness<'static, App>, label: &'a str) -> Option<egui_kittest::Node<'a>> {
    let popups = popup_layers(h);
    let inside: Vec<_> = h.ctx.viewport(|v| {
        let layers = v.this_pass.widgets.layers().filter(|(layer, _)| popups.contains(layer));
        layers.flat_map(|(_, controls)| controls).map(|w| w.id.accesskit_id()).collect()
    });
    h.query_all_by_label(label).find(|n| inside.contains(&n.accesskit_node().locate().0))
}

/// How tall the control `name` of the window's bar is: a menu's title, the
/// version and the window's buttons fill it; Save, Undo,
/// Redo, New project, Preferences and Help are icon buttons as everywhere, and the cross of a
/// project's tab ("Close" and its name) is a glyph.
pub(crate) fn bar_control_height(name: &str) -> f32 {
    use crate::theme::size;
    if name.starts_with("Close ") {
        return size::GLYPH;
    }
    let icon = ["Save project", "Undo", "Redo", "New project", "Preferences...", "Help", "SplineAirfoilDesigner on GitHub"].iter().any(|icon| name.starts_with(icon));
    if icon { size::CONTROL_HEIGHT } else { size::BAR_HEIGHT }
}

/// A new NACA airfoil of `points` points a side, fitted with the settings
/// as they are.
pub(crate) fn fit_new_naca(h: &mut Harness<'static, App>, code: &str, points: usize) {
    h.state_mut().new_naca_airfoil(code, points, true);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(h);
}

/// Starts a fit with the settings as they are and holds it: with Live
/// preview Detailed, which this sets, the solver waits until the window
/// has drawn each step. So however fast the computer, the fit goes on by at
/// most one step a frame, and its first is on the way. A test that lets it
/// go on to its end sets Live preview to Minimal first ([`finish_held`]).
pub(crate) fn start_held_fit(h: &mut Harness<'static, App>) {
    start_held(h, App::on_fit);
}

/// [`start_held_fit`] of what `start` starts, such as the fits of several
/// airfoils.
pub(crate) fn start_held(h: &mut Harness<'static, App>, start: impl FnOnce(&mut App)) {
    h.state_mut().set_live_mode(crate::job::LiveMode::Detailed);
    start(h.state_mut());
    step_until(h, "the first step of the fit", |h| !h.state().fitting() || h.state().running.as_ref().is_some_and(|r| r.live().evaluations() > 0));
    assert!(h.state().fitting(), "no fit runs: {}", h.state().status);
}

/// Lets a held fit go on by itself, and runs frames until it ends.
pub(crate) fn finish_held(h: &mut Harness<'static, App>) {
    h.state_mut().set_live_mode(crate::job::LiveMode::Minimal);
    finish(h);
}

/// Whether the running fit was cancelled.
pub(crate) fn cancelled(h: &Harness<'static, App>) -> bool {
    h.state().running.as_ref().is_some_and(|r| r.live().cancelled())
}

/// The folder that `SPLINE_AIRFOIL_DESIGNER_SHOTS` names; fails where it
/// names none. A test that only takes pictures asks for it first.
pub(crate) fn shots_folder() -> PathBuf {
    std::env::var_os("SPLINE_AIRFOIL_DESIGNER_SHOTS").expect("SPLINE_AIRFOIL_DESIGNER_SHOTS names no folder for the pictures").into()
}

/// Copies the project file that `SPLINE_AIRFOIL_DESIGNER_LIBRARY` names
/// into `dir`: the file itself is only read.
pub(crate) fn library_copy(dir: &tempfile::TempDir) -> PathBuf {
    let Some(source) = std::env::var_os("SPLINE_AIRFOIL_DESIGNER_LIBRARY") else { panic!("SPLINE_AIRFOIL_DESIGNER_LIBRARY names no project file") };
    let path = dir.path().join(Path::new(&source).file_name().unwrap());
    std::fs::copy(&source, &path).unwrap();
    path
}

/// Opens the project file at `path` and waits for its reading to end.
pub(crate) fn open_and_wait(h: &mut Harness<'static, App>, path: &Path) {
    assert!(h.state_mut().open_project(path));
    step_until(h, "the project to be read", |h| !matches!(h.state().dialog, Some(crate::dialogs::Dialog::Working(_))));
    h.run_steps(3);
}

/// The library opened from a temporary copy, its first row shown.
pub(crate) fn library_harness() -> (Harness<'static, App>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let path = library_copy(&dir);
    let mut h = harness();
    h.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), Some(0));
    h.run_steps(2);
    open_and_wait(&mut h, &path);
    h.run_steps(1);
    if let Some((row, _)) = h.state_mut().first_row() {
        h.state_mut().select_run(row);
    }
    h.run_steps(6);
    (h, dir)
}
