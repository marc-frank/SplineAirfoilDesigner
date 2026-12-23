//! The settings column (Logbook, section 7.1): its top row with the state
//! line, the Airfoil block, the sections Goal, Curve and Solver on one
//! grid, and the Fit area pinned under them, whose last control is Fit
//! spline.
//!
//! Every row takes its parts from [`SettingsGrid::row`]: a label column, a
//! control column and a trailing slot. Every control fills the control
//! column, so all of them start and end on the same two edges, and only
//! sweep icons stand in the slot.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Weak};

use eframe::egui::{self, Align, FontId, Layout, Rect, RichText, Sense, Ui, UiBuilder, Vec2};
use spline_airfoil_designer::analysis::ToleranceSource;
use spline_airfoil_designer::bspline_varpro::KnotPlacement;
use spline_airfoil_designer::formatting::{decimal_point, number};
use spline_airfoil_designer::geometry::{corners, leading_edge, side_of_place, AirfoilData, ChordFrame, Corner, Outline, Place, Side, Split};
use spline_airfoil_designer::models::{junctions_text, Junction, OptimizationConfig, OptimizerType, Parameterization, SplineConfig, ToleranceMetric};
use spline_airfoil_designer::optimize::{fitted_counts, fitted_junctions};
use spline_airfoil_designer::project::ProjectAirfoil;
use spline_airfoil_designer::Vec2 as Point;

use crate::app::{App, Command};
use crate::chain::{self, Joint};
use crate::column::settings_row;
use crate::explorer::Row;
use crate::fitting::Progress;
use crate::job::LiveMode;
use crate::menu::{self, Menu};
use crate::settings::{FloatSweep, IntSweep, Settings};
use crate::theme::{size, typeface, Glyph, GridRow, Palette, SettingsGrid, FIT_AREA_CHOICE, SETTINGS_CHOICES, SETTINGS_LABELS};
use crate::widgets::{self, Field, IntOptions, Tip};
use crate::i18n;

/// The tooltip of the Airfoil block's Open button: it opens either kind of
/// file the app opens.
const OPEN_TIP: &str = "window-open-tip";

/// The trailing slot of the settings grid: a gap and one icon button.
const SLOT: f32 = size::CONTROL_GAP + size::CONTROL_HEIGHT;

/// How long a section takes to open or close.
const SECTION_MOTION: f32 = 0.12;

/// Where Goal's rows point to while Direct LSQ is chosen.
const NEEDS_VARPRO: &str = "window-needs-varpro";

/// A tolerance's metric as the settings column names it: its canonical
/// label (`theme::SETTINGS_LABELS`, `theme::SETTINGS_CHOICES`), shown in
/// the active language by `i18n::label`.
fn metric_label(metric: ToleranceMetric) -> &'static str {
    match metric {
        ToleranceMetric::MaxDeviation => "Max deviation",
        ToleranceMetric::RmsDeviation => "RMS deviation",
    }
}

/// A range of values: "8 to 30".
fn range_words(from: impl ToString, to: impl ToString) -> String {
    i18n::tf("window-range", &[("from", from.to_string().into()), ("to", to.to_string().into())])
}

/// A field of the settings that differs from the shown run's: the row it
/// ticks, its name in the state line and the value the run used.
#[derive(Debug, Clone, PartialEq)]
pub struct Difference {
    pub key: &'static str,
    pub name: String,
    pub used: String,
}

/// What the state line says, and the ticks of the rows that differ.
#[derive(Debug, Clone, Default)]
struct State {
    line: String,
    /// (key, tooltip) of every row that differs.
    ticks: Vec<(&'static str, String)>,
}

/// An icon of the column's top row that was clicked. It acts once the
/// column is drawn, after the fields have taken what was typed into them,
/// so a field writes nothing back over what it sets.
#[derive(Debug, Clone, Copy)]
enum HeadAction {
    RestoreDefaults,
    LoadSettings(Row),
}

/// The rows of a column as they are drawn: the palette, the grid, the
/// ticks of the fields that differ and the rows so far.
struct Form {
    p: Palette,
    grid: SettingsGrid,
    /// The column's inset each side of its rows (none where a frame's
    /// margin holds it).
    inset: f32,
    ticks: Vec<(&'static str, String)>,
    /// The rules' adjustments of the latest edit, by row key: a note under
    /// the row.
    adjusted: Vec<(&'static str, String)>,
    rows: Vec<(String, GridRow)>,
    /// The label of the latest row as it is shown.
    label: &'static str,
}

impl Form {
    /// A row of `label` ([`settings_row`]), with the tick of `key` where the
    /// shown run differs. Its label is one of those the settings grid is
    /// measured from, so a new or longer label widens the grid.
    fn row(&mut self, ui: &mut Ui, label: &'static str, key: &str, enabled: bool, tip: &str, height: f32) -> GridRow {
        debug_assert!(label.is_empty() || SETTINGS_LABELS.contains(&label), "{label:?} is not in theme::SETTINGS_LABELS");
        let shown = if label.is_empty() { "" } else { crate::i18n::label(label) };
        let row = settings_row(ui, &self.p, &self.grid, self.inset, shown, enabled, tip, height);
        if let Some((_, used)) = self.ticks.iter().find(|(k, _)| *k == key) {
            let [w, h] = size::DIFF_TICK;
            let top = row.label.top();
            let gap = Rect::from_x_y_ranges(row.label.right()..=row.label.right() + size::LABEL_GAP, top..=top + size::CONTROL_HEIGHT);
            ui.painter().rect_filled(Rect::from_center_size(gap.center(), Vec2::new(w, h)), 0.0, self.p.ink);
            ui.interact(gap, ui.make_persistent_id(("tick", key)), Sense::hover()).tip(used);
        }
        self.rows.push((label.to_string(), row));
        self.label = shown;
        row
    }

    /// Runs `add` in the control column of the latest row ([`place`]), whose
    /// label names what stands there for a screen reader.
    fn control<R>(&self, ui: &mut Ui, salt: impl std::hash::Hash + std::fmt::Debug, add: impl FnOnce(&mut Ui) -> R) -> R {
        let (_, row) = self.rows.last().expect("a row");
        place(ui, row.control, salt, |ui| widgets::named_by(ui, self.label, add))
    }

    /// The rules' note under the row of `key`, where its latest edit
    /// adjusted it.
    fn adjustment(&mut self, ui: &mut Ui, key: &str) {
        if let Some((_, note)) = self.adjusted.iter().find(|(k, _)| *k == key).cloned() {
            self.note(ui, &note, true);
        }
    }

    /// A note under a row: Micro, from the control column's left edge,
    /// wrapped at its right edge, never cut short; pencil, or the disabled
    /// grey where its row is not available.
    fn note(&mut self, ui: &mut Ui, text: &str, enabled: bool) -> egui::Response {
        let width = ui.available_width() - 2.0 * self.inset;
        let control = self.grid.control_width(width);
        let color = if enabled && ui.is_enabled() { self.p.pencil } else { self.p.disabled };
        let galley = ui.painter().layout(text.to_string(), FontId::proportional(typeface::MICRO), color, control);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), galley.size().y), Sense::hover());
        let at = egui::pos2(rect.left() + self.inset + self.grid.label + size::LABEL_GAP, rect.top());
        ui.put(Rect::from_min_size(at, galley.size()), egui::Label::new(galley).selectable(false))
    }
}

/// Runs `add` in `rect` (a part of a row), left to right with no spacing,
/// centred on the row.
pub(crate) fn place<R>(ui: &mut Ui, rect: Rect, salt: impl std::hash::Hash + std::fmt::Debug, add: impl FnOnce(&mut Ui) -> R) -> R {
    let mut child = ui.new_child(UiBuilder::new().id_salt(salt).max_rect(rect).layout(Layout::left_to_right(Align::Center)));
    child.spacing_mut().item_spacing.x = 0.0;
    add(&mut child)
}

/// A segmented choice of the settings column across `width`; not
/// available, it says `why_not` over every cell. Its choices are among
/// those the grid is measured from, so a wider one widens the column (or
/// the Fit area's Live preview, which the grid's test checks fits it).
fn choice<T: PartialEq + Copy>(ui: &mut Ui, p: &Palette, value: &mut T, items: &[(T, &'static str, &str)], width: f32, why_not: &str) -> bool {
    let same = |c: &[&str]| c.len() == items.len() && c.iter().zip(items).all(|(a, (_, b, _))| a == b);
    debug_assert!(
        SETTINGS_CHOICES.iter().any(|c| same(c)) || same(&FIT_AREA_CHOICE),
        "{:?} is in neither theme::SETTINGS_CHOICES nor theme::FIT_AREA_CHOICE",
        items.iter().map(|i| i.1).collect::<Vec<_>>()
    );
    let localized: Vec<(T, &'static str, &str)> = items.iter().map(|&(v, text, tip)| (v, crate::i18n::label(text), tip)).collect();
    widgets::segmented_why(ui, p, value, &localized, width, why_not)
}

/// The "to" of a sweep pair, in pencil, centred in its gap.
fn sweep_to(ui: &mut Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(size::SWEEP_TO, size::CONTROL_HEIGHT), Sense::hover());
    let color = if ui.is_enabled() { p.pencil } else { p.disabled };
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, i18n::s("window-sweep-to"), FontId::proportional(typeface::BASE), color);
}

/// The widths of a sweep pair's ends across `width`: the first end and the
/// last share what the "to" leaves.
fn pair_widths(width: f32) -> (f32, f32) {
    let first = ((width - size::SWEEP_TO) / 2.0).floor();
    (first, width - size::SWEEP_TO - first)
}

/// The name of a sweep's last end for a screen reader: its row's, whose
/// first end has it alone.
fn end_name(ui: &Ui) -> String {
    i18n::tf("window-sweep-end-name", &[("name", widgets::row_name(ui).unwrap_or_default().into())])
}

/// An integer setting across the control column: one field, or while
/// swept "[start] to [end]".
fn int_sweep(ui: &mut Ui, p: &Palette, id: &str, sweep: &mut IntSweep, width: f32, tooltip: &str) {
    let v = &mut sweep.value;
    if !sweep.active {
        widgets::int_field(ui, p, (id, "value"), &mut v.value, (v.min, v.max), Field::new(width, tooltip), IntOptions::default());
        return;
    }
    let (first, last) = pair_widths(width);
    widgets::int_field(ui, p, (id, "value"), &mut v.value, (v.min, v.max), Field::new(first, tooltip), IntOptions::default());
    sweep_to(ui, p);
    let e = &mut sweep.end;
    widgets::int_field(ui, p, (id, "end"), &mut e.value, (e.min, e.max), Field::new(last, crate::i18n::s("sidebar-sweep-end-tip")).with_name(&end_name(ui)), IntOptions::default());
}

/// The smoothing weight across the control column: one field, or while
/// swept "[start] to [end]". One step up from 0 is the sweep's single
/// step, the default weight.
fn float_sweep(ui: &mut Ui, p: &Palette, sweep: &mut FloatSweep, width: f32, tooltip: &str) {
    let step = sweep.single_step;
    if !sweep.active {
        widgets::scientific_field(ui, p, "smoothing", &mut sweep.value, (0.0, f64::INFINITY), step, Field::new(width, tooltip));
        return;
    }
    let (first, last) = pair_widths(width);
    widgets::scientific_field(ui, p, "smoothing", &mut sweep.value, (0.0, f64::INFINITY), step, Field::new(first, tooltip));
    sweep_to(ui, p);
    widgets::scientific_field(ui, p, "smoothing_end", &mut sweep.end, (0.0, f64::INFINITY), step, Field::new(last, crate::i18n::s("sidebar-sweep-end-tip")).with_name(&end_name(ui)));
}

/// What a junction's continuity asks of the curve there.
pub(crate) fn continuity_tip(order: usize, geometric: bool) -> String {
    // A whole sentence for each order and kind.
    let id = match (order.min(3), geometric) {
        (0, true) => "window-continuity-g0",
        (1, true) => "window-continuity-g1",
        (2, true) => "window-continuity-g2",
        (_, true) => "window-continuity-g3",
        (0, false) => "window-continuity-c0",
        (1, false) => "window-continuity-c1",
        (2, false) => "window-continuity-c2",
        (_, false) => "window-continuity-c3",
    };
    i18n::t(id)
}

/// The outline the window is about as the next fit cuts it, and what the
/// settings column says of that cut ([`App::next_cut`]).
pub(crate) struct NextCut {
    /// What it is made of: the airfoil as the project holds it (held
    /// weakly: the project changes one by giving it another allocation),
    /// the split, and how numbers and texts are written.
    of: Weak<ProjectAirfoil>,
    split: Split,
    written: (char, i18n::Locale),
    /// The airfoil cut; none where it has too few points for the sections.
    pub airfoil: Option<AirfoilData>,
    /// Where each junction sits.
    places: Vec<chain::Place>,
    /// The note under the Corners checkbox, and what it says on hover.
    corners: (String, String),
    /// The control points each section gets of a fixed count, with the
    /// settings they were counted for last ([`App::next_counts`]).
    counts: RefCell<Option<(SplineConfig, OptimizationConfig, Vec<usize>)>>,
}

/// Where the `junctions` of `outline` sit on a corner of it, as the points
/// show them: the note under the Corners checkbox, and what it says on
/// hover. Empty without any corner. Read from the points alone, no fit.
fn corners_found(outline: &Outline, junctions: &[Place]) -> (String, String) {
    let coords = &outline.coordinates[..];
    let found = corners(coords, Some(outline.precision));
    let le = leading_edge(coords).unwrap_or(Place::Point(0));
    // At x/c, along the chord.
    let frame = ChordFrame::of(coords);
    // The places as a list ("x 0.400 and x 0.570"), and how many.
    let places = |corners: &[&Corner]| {
        let mut places: Vec<String> = vec![];
        for c in corners {
            let place = if Place::Point(c.index) == le {
                i18n::t("window-place-nose")
            } else {
                i18n::tf("window-place-x", &[("x", number(frame.along(coords[c.index]), ".3f").into())])
            };
            if !places.contains(&place) {
                places.push(place);
            }
        }
        (i18n::and_list(&places), places.len())
    };
    let (clear, sparse): (Vec<&Corner>, Vec<&Corner>) = found.iter().partition(|c| !c.sparse);
    let joined: Vec<&Corner> = clear.iter().copied().filter(|c| junctions.contains(&Place::Point(c.index))).collect();
    if !joined.is_empty() {
        let (places, count) = places(&joined);
        return (i18n::tf("window-corner-at", &[("places", places.into()), ("count", i18n::count(count))]), i18n::t("window-corner-at-tip"));
    }
    if sparse.iter().any(|c| junctions.contains(&Place::Point(c.index))) {
        return (i18n::t("window-corner-sparse"), i18n::t("window-corner-sparse-tip"));
    }
    if clear.is_empty() {
        return (String::new(), String::new());
    }
    let (places, count) = places(&clear);
    (i18n::t("window-corner-none"), i18n::tf("window-corner-none-tip", &[("places", places.into()), ("count", i18n::count(count))]))
}

/// Where each of `junctions` sits on `coords`: at the nose, or at x/c along
/// the chord on a side ("x 0.400, upper side").
fn junction_places(coords: &[Point], junctions: &[Place]) -> Vec<chain::Place> {
    let frame = ChordFrame::of(coords);
    junctions
        .iter()
        .map(|at| match side_of_place(coords, at) {
            Side::Nose => chain::Place::Nose,
            Side::Upper => chain::Place::Upper(number(frame.along(at.point(coords)), ".3f")),
            Side::Lower => chain::Place::Lower(number(frame.along(at.point(coords)), ".3f")),
        })
        .collect()
}

/// The fields of `now` that differ from `then` (the settings of the run
/// compared, applied to a copy of `now`), in the column's order: only those
/// `now` shows as used, as the log compares runs for "same settings". A
/// field that sweeps differs whatever its start: the next fit is a sweep,
/// and a range is not the run's one value.
pub fn differences(now: &Settings, then: &Settings) -> Vec<Difference> {
    let mut found = Vec::new();
    // Each field by its name in the active language.
    let mut add = |key: &'static str, name: &'static str, differs: bool, used: String| {
        if differs {
            found.push(Difference { key, name: i18n::t(name), used });
        }
    };
    let said = |id: &'static str| i18n::t(id);
    let g = |v: f64| number(v, ".3g");
    let close = |a: f64, b: f64| (a - b).abs() <= 1e-9 * a.abs().max(b.abs());
    let varpro = now.varpro() && then.varpro();
    let goal = i18n::label(if then.tolerance_goal { "Tolerance" } else { "Fixed count" });
    add("goal", "window-field-goal", now.varpro() && now.tolerance_goal != then.tolerance_goal, goal.into());
    let searching = now.tolerance_mode() && then.tolerance_mode();
    add("target", "window-field-target", searching && now.tolerance_metric != then.tolerance_metric, i18n::label(metric_label(then.tolerance_metric)).into());
    let tolerance = match now.tolerance_metric {
        ToleranceMetric::MaxDeviation => "window-field-max-deviation",
        ToleranceMetric::RmsDeviation => "window-field-rms-deviation",
    };
    add("tolerance", tolerance, searching && !close(now.tolerance, then.tolerance), g(then.tolerance));
    let (degree, then_degree) = (now.degree.value.value, then.degree.value.value);
    add("degree", "window-field-degree", now.degree.active || degree != then_degree, then_degree.to_string());
    let count = if now.tolerance_mode() { "window-field-start-count" } else { "window-field-control-points" };
    let then_count = then.control_points.value.value;
    add("count", count, now.control_points.active || now.control_points.value.value != then_count, then_count.to_string());
    let spans = said(if then.bezier { "window-used-single-spans" } else { "window-used-several-spans" });
    add("bezier", "window-field-bezier", now.bezier != then.bezier, spans);
    let then_sections = then.sections.value.value;
    add("sections", "window-field-sections", now.sections.active || now.sections.value.value != then_sections, then_sections.to_string());
    add("continuity", "window-field-continuity", now.has_junctions() && now.continuity_spec() != then.continuity_spec(), then.continuity_spec().to_string());
    let overrides = |s: &Settings| s.junction_overrides().contains(&true);
    let junctions_differ = now.junction_specs() != then.junction_specs() && (overrides(now) || overrides(then));
    add("per_junction", "window-field-per-junction", now.varpro() && !now.junction_specs().is_empty() && junctions_differ, junctions_text(&then.junction_specs(), ", "));
    let corners = said(if then.corners { "window-used-corners-g0" } else { "window-used-corners-none" });
    add("corners", "window-field-corners", now.corners != then.corners, corners);
    add("optimizer", "window-field-optimizer", now.optimizer != then.optimizer, then.optimizer.display_name().into());
    add("knots", "window-field-knots", varpro && now.knot_placement != then.knot_placement, i18n::label(placement_name(then.knot_placement)).into());
    let lsq = !now.varpro() && !then.varpro();
    let parameterization = i18n::label(parameterization_name(then.parameterization));
    add("parameterization", "window-field-parameterization", lsq && now.parameterization != then.parameterization, parameterization.into());
    let free = |s: &Settings| s.free_knots();
    add("knot_gap", "window-field-knot-spacing", free(now) && free(then) && !close(now.knot_gap, then.knot_gap), number(then.knot_gap, ".3f"));
    add("smoothing", "window-field-smoothing", varpro && (now.smoothing.active || !close(now.smoothing.value, then.smoothing.value)), g(then.smoothing.value));
    let positions = said(if then.optimize_junctions { "window-used-optimized-positions" } else { "window-used-fixed-positions" });
    add("junctions", "window-field-junctions", now.has_junctions() && now.optimize_junctions != then.optimize_junctions, positions);
    found
}

/// A step of the settings in words, as Edit > Undo and Redo name it:
/// "control points 25 to 30" for one field (its name alone, "Bézier", for
/// one that is on or off), "degree and control points" for two or three,
/// "4 settings" for more; empty when nothing a fit uses changed.
pub fn step_words(from: &Settings, to: &Settings) -> String {
    // The fields as values, without their sweeps: `differences` names a
    // field that sweeps whatever changed (it compares a next fit with a
    // run), where a step names only what it changed. A sweep turned on or
    // off, or its range changed, is a change of its field.
    let values = |s: &Settings| {
        let mut s = s.clone();
        s.stop_sweeps();
        s
    };
    let (mut plain_from, plain_to) = (values(from), values(to));
    // With Auto checked in both the tolerance is the airfoil's, not a
    // setting the step changed.
    if from.auto_tolerance && to.auto_tolerance {
        plain_from.tolerance = plain_to.tolerance;
    }
    let before = differences(&plain_to, &plain_from);
    let after = differences(&plain_from, &plain_to);
    let mut keys: Vec<&'static str> = after.iter().map(|d| d.key).collect();
    for d in &before {
        if !keys.contains(&d.key) {
            keys.push(d.key);
        }
    }
    let int_sweep = |a: &crate::settings::IntSweep, b: &crate::settings::IntSweep| a.active != b.active || (a.active && a.end.value != b.end.value);
    let float_sweep = |a: &crate::settings::FloatSweep, b: &crate::settings::FloatSweep| a.active != b.active || (a.active && (a.end != b.end || a.step != b.step));
    let named = [differences(from, to), differences(to, from)].concat();
    // Continuity and Junctions, where only a sweep of the sections from one
    // has junctions: the settings without their sweeps have none.
    let of_steps = |key| named.iter().any(|d| d.key == key);
    let swept = [
        ("degree", int_sweep(&from.degree, &to.degree)),
        ("count", int_sweep(&from.control_points, &to.control_points)),
        ("sections", int_sweep(&from.sections, &to.sections)),
        ("continuity", of_steps("continuity")),
        ("smoothing", float_sweep(&from.smoothing, &to.smoothing)),
        ("junctions", of_steps("junctions")),
    ];
    for (key, changed) in swept {
        if changed && !keys.contains(&key) {
            keys.push(key);
        }
    }
    // The names, else as the settings with their sweeps say them.
    let of = |list: &[Difference], key| list.iter().find(|d| d.key == key).cloned();
    let name = |key| of(&after, key).or_else(|| of(&before, key)).or_else(|| of(&named, key)).map(|d| d.name);
    match keys[..] {
        [] => String::new(),
        // On or off: the values would repeat the name.
        [key @ ("bezier" | "corners" | "junctions")] => name(key).unwrap_or_default(),
        [key] => match (of(&before, key), of(&after, key)) {
            (Some(a), Some(b)) if a.used != b.used => {
                i18n::tf("window-step-change", &[("name", b.name.into()), ("from", a.used.into()), ("to", b.used.into())])
            }
            _ => name(key).unwrap_or_default(),
        },
        _ if keys.len() <= 3 => {
            let names: Vec<String> = keys.iter().filter_map(|&k| name(k)).collect();
            i18n::and_list(&names)
        }
        _ => i18n::tf("window-step-settings", &[("count", i18n::count(keys.len()))]),
    }
}

/// "Same as run 9", "Differs from run 9 in degree and smoothing": up to
/// three fields, then how many more. `reference` is the row compared as
/// its words say it ([`App::compared_row`]: "run 9", "search 3").
fn state_sentence(reference: &str, names: &[String]) -> String {
    let fields = match names {
        [] => return i18n::tf("window-state-same", &[("reference", reference.into())]),
        [a, b, c, rest @ ..] if !rest.is_empty() => {
            let first = [a, b, c].map(|n| n.as_str()).join(", ");
            i18n::tf("window-state-more", &[("fields", first.into()), ("count", i18n::count(rest.len()))])
        }
        names => i18n::and_list(names),
    };
    i18n::tf("window-state-differs", &[("reference", reference.into()), ("fields", fields.into())])
}

fn placement_name(placement: KnotPlacement) -> &'static str {
    match placement {
        KnotPlacement::Uniform => "Uniform",
        KnotPlacement::Free => "Free",
    }
}

fn parameterization_name(parameterization: Parameterization) -> &'static str {
    match parameterization {
        Parameterization::Centripetal => "Centripetal",
        Parameterization::ArcLength => "Arc length",
    }
}

/// The category of English's ordinal suffix of `n`: "one" for "1st",
/// "two" for "2nd", "few" for "3rd", "other" for "4th" and "11th" (the
/// messages choose the suffix by it; other languages need none).
fn ordinal_category(n: usize) -> &'static str {
    match (n % 10, n % 100) {
        (_, 11..=13) => "other",
        (1, _) => "one",
        (2, _) => "two",
        (3, _) => "few",
        _ => "other",
    }
}

/// "1st", "2nd", "23rd", "11th".
#[cfg(test)]
fn ordinal(n: usize) -> String {
    let suffix = match ordinal_category(n) {
        "one" => "st",
        "two" => "nd",
        "few" => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// The arguments of a message that says `n` as an ordinal: `n` and its
/// English suffix's category.
fn ordinal_args(n: usize) -> [(&'static str, i18n::FluentValue<'static>); 2] {
    [("n", i18n::count(n)), ("nth", ordinal_category(n).into())]
}

/// A value of an integer setting as its closed section names it: "5", or
/// "5 to 7" while swept.
fn range_of(w: &IntSweep) -> String {
    if w.active {
        range_words(w.value.value, w.end.value)
    } else {
        w.value.value.to_string()
    }
}

/// What a fit of `c` fits: "2 × 25 control points, degree 5, G3"; with the
/// `counts` each section gets where they are known, as the readout writes
/// them ("25, 12" where a section at a corner takes fewer), and the label
/// each junction is joined with.
fn fit_words(c: &SplineConfig, counts: Option<&[usize]>, junctions: &[Junction]) -> String {
    let count = count_text(counts.unwrap_or(&vec![c.num_control_points; c.num_sections.max(1)]));
    let args = [("count", count.into()), ("degree", c.degree.to_string().into()), ("continuity", continuity_words(junctions).into())];
    i18n::tf(if junctions.is_empty() { "window-fit-words" } else { "window-fit-words-joined" }, &args)
}

/// What a closed section's head says: its values in full, and in short
/// for a column too narrow for them (the head shows the full ones where
/// they fit, and on hover always).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct HeadValues {
    pub full: String,
    pub short: String,
}

/// What Goal's closed head says.
fn goal_values(s: &Settings) -> HeadValues {
    if s.tolerance_mode() {
        let tolerance = || [("tolerance", number(s.tolerance, ".3g").into())];
        let full = match s.tolerance_metric {
            ToleranceMetric::MaxDeviation => "window-head-tolerance-max",
            ToleranceMetric::RmsDeviation => "window-head-tolerance-rms",
        };
        HeadValues { full: i18n::tf(full, &tolerance()), short: i18n::tf("window-head-tolerance", &tolerance()) }
    } else {
        let fixed = i18n::label("Fixed count");
        HeadValues { full: fixed.into(), short: fixed.into() }
    }
}

/// What Curve's closed head says: in short the count as "2 × 25", as the
/// plan line and the log write it. The sections are joined with
/// `continuity`.
fn curve_values(s: &Settings, continuity: String) -> HeadValues {
    let from = s.tolerance_mode();
    let count = range_of(&s.control_points);
    let several = s.sections.active || s.sections.value.value != 1;
    let sections = if several { i18n::tf("window-head-sections", &[("sections", range_of(&s.sections).into())]) } else { i18n::t("window-head-one-section") };
    let together = if several { format!("{} × {count}", range_of(&s.sections)) } else { count.clone() };
    let degree = i18n::tf("window-head-degree", &[("degree", range_of(&s.degree).into())]);
    let counted = i18n::tf(if from { "window-head-count-from" } else { "window-head-count" }, &[("count", count.into())]);
    let together = if from { i18n::tf("window-head-from", &[("count", together.into())]) } else { together };
    let mut full = vec![degree.clone(), counted, sections];
    let mut short = vec![degree, together];
    if s.has_junctions() {
        full.push(continuity.clone());
        short.push(continuity);
        if !s.corners {
            full.push(i18n::t("window-used-corners-none"));
            short.push(i18n::t("window-used-corners-none"));
        }
    }
    if s.bezier {
        full.push("Bézier".into());
        short.push("Bézier".into());
    }
    HeadValues { full: full.join(", "), short: short.join(", ") }
}

/// What Solver's closed head says: in short the knots without the word.
fn solver_values(s: &Settings) -> HeadValues {
    let (full, short, args) = if s.varpro() {
        let smoothing = if s.smoothing.active { range_words(number(s.smoothing.value, ".3g"), number(s.smoothing.end, ".3g")) } else { number(s.smoothing.value, ".3g") };
        let (full, short) = match s.knot_placement {
            KnotPlacement::Uniform => ("window-head-varpro-uniform", "window-head-varpro-uniform-short"),
            KnotPlacement::Free => ("window-head-varpro-free", "window-head-varpro-free-short"),
        };
        (full, short, vec![("smoothing", smoothing.into()), ("spacing", number(s.knot_gap, ".3f").into())])
    } else {
        let only = match s.parameterization {
            Parameterization::Centripetal => "window-head-lsq-centripetal",
            Parameterization::ArcLength => "window-head-lsq-arc-length",
        };
        (only, only, Vec::new())
    };
    let positions = if s.optimize_junctions && s.has_junctions() { format!(", {}", i18n::t("window-used-optimized-positions")) } else { String::new() };
    HeadValues { full: i18n::tf(full, &args) + &positions, short: i18n::tf(short, &args) + &positions }
}

impl App {
    /// The settings column: its top row and state line, the settings of
    /// the next fit (they scroll), and the Fit area pinned under them,
    /// whose last control is Fit spline.
    pub fn sidebar(&mut self, ui: &mut Ui) {
        let State { line, ticks } = self.state();
        let area = |app: &mut App, ui: &mut Ui| {
            let mut rows = Vec::new();
            app.fit_area(ui, &mut rows);
            rows
        };
        let shown = self.left_column(ui, &line, Self::settings_tools, area, |app, ui| {
            let p = app.palette.clone();
            let ticks = if app.fitting() { Vec::new() } else { ticks };
            let mut form = Form { p: p.clone(), grid: SettingsGrid::of(ui.ctx()), inset: size::INSET, ticks, adjusted: app.adjusted.clone(), rows: Vec::new(), label: "" };
            app.airfoil_block(ui, &form);
            widgets::rule(ui, &p);
            app.settings_section(ui, &mut form, "Goal", goal_values(&app.settings), Self::goal_rows);
            widgets::rule(ui, &p);
            app.settings_section(ui, &mut form, "Curve", curve_values(&app.settings, app.next_continuity()), Self::curve_rows);
            widgets::rule(ui, &p);
            app.settings_section(ui, &mut form, "Solver", solver_values(&app.settings), Self::solver_rows);
            form.rows
        });
        self.settings_rows = shown.area;
        self.settings_rows.extend(shown.body);
        // The top row's icon clicked, now that the fields have taken what
        // was typed into them: what it sets is not written over by a field,
        // and the frame drawn next, at once, shows it.
        if let Some(action) = shown.tools {
            match action {
                HeadAction::RestoreDefaults => self.restore_default_settings(),
                HeadAction::LoadSettings(row) => self.load_settings(row),
            }
            ui.ctx().request_repaint();
        }
    }

    /// The settings of a row of the log: a run's, or the settings a search
    /// ran with (what Load settings loads from its row). None of a mix,
    /// which was not fitted ([`Self::mix_without_settings`]).
    fn row_settings(&self, row: Row) -> Option<(&SplineConfig, &OptimizationConfig)> {
        if self.mix_without_settings(row).is_some() {
            return None;
        }
        match row {
            Row::Run(n) => self.projects.run(n).map(|r| (&r.spline_config, &r.optimization_config)),
            Row::Search(n) => self.projects.search(n).map(|s| (&s.spline_config, &s.optimization_config)),
            // An airfoil's row: its best run's, which a click on it shows.
            Row::Airfoil(key) => self.best_run_of(key).map(|r| (&r.spline_config, &r.optimization_config)),
        }
    }

    /// The row the fields are compared with: the shown run, or where it is
    /// a fit of a tolerance search, that search (the fields hold a search's
    /// settings, not one of its fits'), whichever row is selected. Its
    /// name and its row.
    fn compared_row(&self) -> Option<(String, Row)> {
        let shown = self.shown()?;
        match shown.search.filter(|&n| self.projects.search(n).is_some()) {
            Some(n) => Some((i18n::tf("window-ref-search", &[("search", n.to_string().into())]), Row::Search(n))),
            None => Some((i18n::tf("window-ref-run", &[("run", shown.number.to_string().into())]), Row::Run(shown.number))),
        }
    }

    /// The fields that differ from the settings of `row`.
    fn differences_from(&self, row: Row) -> Option<Vec<Difference>> {
        let (c, o) = self.row_settings(row)?;
        let mut then = self.settings.clone();
        then.apply_configs(c, o);
        Some(differences(&self.settings, &then))
    }

    /// Whether the fields hold the settings of `row`, so that Load settings
    /// has nothing to load.
    pub(crate) fn fields_hold(&self, row: Row) -> bool {
        self.differences_from(row).is_some_and(|d| d.is_empty())
    }

    /// Takes from `found`, the fields that differ from the settings of
    /// `row`, those that do not make the next fit another than the row's, by
    /// the rule by which a fit takes an earlier one's place
    /// ([`same_fit_settings`](spline_airfoil_designer::models::same_fit_settings)):
    /// Bézier without a tolerance, and the continuity where the row's cut is
    /// the next fit's and its junctions are fitted the same (G3 and G2 at a
    /// sharp nose, both G0). With the sections swept the continuity stays,
    /// as each step has a cut of its own.
    fn drop_what_fits_alike(&self, found: &mut Vec<Difference>, row: Row) {
        let s = &self.settings;
        if !s.tolerance_mode() {
            found.retain(|d| d.key != "bezier");
        }
        let cut = match row {
            Row::Search(n) => self.projects.search(n).and_then(|search| search.cut.as_ref()),
            row => self.run_of_row(row).and_then(|run| run.cut.as_ref()),
        };
        let next = self.next_cut().and_then(|next| Some(next.airfoil.as_ref()?.cut()));
        let (Some(cut), Some((c, o))) = (cut.filter(|cut| next.as_ref() == Some(cut) && !s.sections.active), self.row_settings(row)) else { return };
        let (Ok(config), Ok(options)) = (s.spline_config(), s.optimization_config()) else { return };
        if fitted_junctions(&config, &options, &cut.seams) == fitted_junctions(c, o, &cut.seams) {
            found.retain(|d| !matches!(d.key, "continuity" | "per_junction"));
        }
    }

    /// The state line and the ticks: how these settings stand to the row
    /// compared. A mix was not fitted, so nothing is compared with it: the
    /// line says so, without ticks.
    fn state(&self) -> State {
        if self.fitting() {
            return State { line: i18n::t("window-state-fitting"), ..State::default() };
        }
        if let Some(line) = self.compared_row().and_then(|(_, row)| self.mix_without_settings(row)) {
            return State { line, ticks: vec![] };
        }
        let Some((mut found, name, row)) = self.compared_row().and_then(|(name, row)| Some((self.differences_from(row)?, name, row))) else {
            return State { line: i18n::t("window-state-no-run"), ..State::default() };
        };
        self.drop_what_fits_alike(&mut found, row);
        // The tick's tooltip: "Run 9 used 5".
        let used = |value: &str| match row {
            Row::Search(n) => i18n::tf("window-tick-search", &[("search", n.to_string().into()), ("value", value.into())]),
            Row::Run(n) => i18n::tf("window-tick-run", &[("run", n.to_string().into()), ("value", value.into())]),
            Row::Airfoil(_) => value.to_string(),
        };
        let names: Vec<String> = found.iter().map(|d| d.name.clone()).collect();
        State { line: state_sentence(&name, &names), ticks: found.iter().map(|d| (d.key, used(&d.used))).collect() }
    }

    /// The rows of the column that a tick marks, by their keys.
    #[cfg(test)]
    pub(crate) fn ticked(&self) -> Vec<&'static str> {
        self.state().ticks.iter().map(|t| t.0).collect()
    }

    /// The settings' own icons in the column's top `row`: Restore default
    /// settings and Load settings, ending on the control column's edge. The
    /// one clicked, which [`Self::sidebar`] carries out once the fields are
    /// drawn.
    fn settings_tools(&mut self, ui: &mut Ui, row: GridRow) -> Option<HeadAction> {
        let p = self.palette.clone();
        let load = row.control.with_min_x(row.control.right() - size::CONTROL_HEIGHT);
        let selected = self.settings_to_load();
        let tip = self.load_settings_tip(&selected);
        // Restore default settings just left of it, the same kind of icon.
        let restore = load.translate(Vec2::new(-(size::CONTROL_HEIGHT + size::CONTROL_GAP), 0.0));
        let why_not = self.restore_defaults_why_not();
        let restore_tip = why_not.unwrap_or(crate::app::restore_defaults_tip());
        let restore_name = &i18n::unmarked("menu-restore-defaults");
        let mut asked = None;
        if place(ui, restore, "restore_defaults", |ui| widgets::named_icon_button(ui, &p, Glyph::Reset, why_not.is_none(), restore_name, restore_tip)).clicked() {
            asked = Some(HeadAction::RestoreDefaults);
        }
        let load_name = &i18n::unmarked("menu-load-settings");
        if place(ui, load, "load_settings", |ui| widgets::named_icon_button(ui, &p, Glyph::LoadSettings, selected.is_ok(), load_name, &tip)).clicked() {
            asked = selected.ok().map(HeadAction::LoadSettings).or(asked);
        }
        asked
    }

    /// The hidden sidebar: a rail with the button that shows it.
    pub fn sidebar_rail(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        egui::Panel::left("sidebar_rail")
            .resizable(false)
            .exact_size(size::RAIL)
            .frame(egui::Frame::new().fill(p.frame).inner_margin(egui::Margin { left: 1, right: 1, top: 2, bottom: 2 }))
            .show(ui, |ui| {
                if widgets::flat_icon_button(ui, &p, Glyph::ChevronRight, i18n::s("window-show-sidebar")).clicked() {
                    self.set_sidebar_visible(true);
                }
            });
    }

    /// The Airfoil block: its head with Open in the slot, the airfoil's
    /// name, the first line of its file and its points.
    fn airfoil_block(&mut self, ui: &mut Ui, form: &Form) {
        let p = &form.p;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::BAR_HEIGHT), Sense::hover());
        let row = form.grid.row(rect.shrink2(Vec2::new(form.inset, 0.0)));
        ui.painter().text(row.label.left_center(), egui::Align2::LEFT_CENTER, crate::i18n::s("label-airfoil"), crate::fonts::bold_id(typeface::BASE), p.ink);
        // File > Open's: where it is not available, its reason the tooltip.
        let why = Command::Open.why_not(self);
        let (open_name, open_tip) = (&i18n::unmarked("menu-open"), why.as_deref().unwrap_or(i18n::s(OPEN_TIP)));
        if place(ui, row.slot, "open", |ui| widgets::named_icon_button(ui, p, Glyph::Open, why.is_none(), open_name, open_tip)).clicked() {
            Command::Open.run(self, ui.ctx());
        }
        let (name, said, detail) = match self.stored_outline() {
            Some(a) => (
                a.display_name().to_string(),
                a.description().map(str::to_string),
                i18n::tf("window-airfoil-detail", &[("points", i18n::count(a.coordinates.len())), ("decimals", i18n::count(a.precision.max(0) as usize))]),
            ),
            // The empty state invites its one action, with its key.
            None => (i18n::t("window-no-airfoil-loaded"), None, i18n::t("window-no-airfoil-hint")),
        };
        // On hover: what the file says of its airfoil in its first line,
        // and where the file is.
        let source = self.airfoil_source();
        let tip = [said.as_deref().unwrap_or(""), crate::store::shown_path(&source)].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
        // Each line on its type's line height: the name a Title line, the
        // others Base lines, from the label column's left edge to the
        // control column's right one.
        let mut lines = vec![(RichText::new(name).font(crate::fonts::bold_id(typeface::TITLE)).color(p.ink), typeface::TITLE_LINE)];
        if let Some(said) = said {
            lines.push((RichText::new(said).size(typeface::BASE).color(p.pencil), typeface::BASE_LINE));
        }
        lines.push((RichText::new(detail).size(typeface::BASE).color(p.pencil), typeface::BASE_LINE));
        for (text, height) in lines {
            let (line, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
            let at = Rect::from_x_y_ranges(row.label.left()..=row.control.right(), line.y_range());
            ui.scope_builder(UiBuilder::new().max_rect(at).layout(Layout::left_to_right(Align::Center)), |ui| widgets::cut_label(ui, text, &tip));
        }
        ui.add_space(size::INSET);
    }

    /// A section of the settings that opens and closes: its head, and its
    /// rows under it unless closed, opening and closing in 120 ms. Its
    /// rows are locked while a fit runs; its head is not.
    fn settings_section(&mut self, ui: &mut Ui, form: &mut Form, title: &'static str, values: HeadValues, rows: fn(&mut Self, &mut Form, &mut Ui)) {
        let key = format!("settings/open/{title}");
        let was = self.store.bool(&key, true);
        let mut open = was;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), size::BAR_HEIGHT), Sense::hover());
        let values_from = form.grid.row(rect.shrink2(Vec2::new(form.inset, 0.0))).control.left();
        widgets::section_head(ui, &form.p, rect, crate::i18n::label(title), &mut open, values_from, (&values.full, &values.short));
        if open != was {
            self.store.set_bool(&key, open);
        }
        let id = ui.make_persistent_id(("section_body", title));
        // At once where the browser asks for reduced motion.
        let motion = if self.reduced_motion { 0.0 } else { SECTION_MOTION };
        let t = ui.ctx().animate_bool_with_time(id, open, motion);
        if t <= 0.0 {
            return;
        }
        let shown = egui::emath::easing::cubic_out(t);
        let width = ui.available_width();
        let top = ui.cursor().min;
        let full_id = id.with("height");
        let known = ui.ctx().data(|d| d.get_temp::<f32>(full_id));
        let room = Rect::from_min_size(top, Vec2::new(width, f32::INFINITY));
        let mut body = ui.new_child(UiBuilder::new().id_salt(("section", title)).max_rect(room).layout(Layout::top_down(Align::Min)));
        body.spacing_mut().item_spacing.y = size::CONTROL_GAP;
        if t < 1.0 {
            let clip = Rect::from_min_size(top, Vec2::new(width, known.unwrap_or(0.0) * shown));
            body.set_clip_rect(clip.intersect(ui.clip_rect()));
        }
        let fitting = self.fitting();
        widgets::lock_form(&mut body, fitting, |ui| rows(self, form, ui));
        let full = body.min_rect().height() + size::SECTION_END;
        ui.ctx().data_mut(|d| d.insert_temp(full_id, full));
        ui.allocate_exact_size(Vec2::new(width, full * shown), Sense::hover());
    }

    /// Goal: the fixed count or the tolerance search, and the tolerance.
    fn goal_rows(&mut self, form: &mut Form, ui: &mut Ui) {
        let p = form.p.clone();
        let has_airfoil = self.stored_outline().is_some();
        let s = &mut self.settings;
        let (varpro, searching) = (s.varpro(), s.tolerance_mode());
        let why = if varpro { "" } else { i18n::s(NEEDS_VARPRO) };
        let row = form.row(ui, "Goal", "goal", varpro, why, size::CONTROL_HEIGHT);
        form.control(ui, "goal", |ui| {
            widgets::available_ui(ui, varpro, |ui| {
                // With Direct LSQ the goal in effect: a fixed count.
                let mut shown = s.tolerance_goal && varpro;
                let goal = if varpro { &mut s.tolerance_goal } else { &mut shown };
                choice(
                    ui,
                    &p,
                    goal,
                    &[
                        (false, "Fixed count", crate::i18n::s("sidebar-goal-fixed-tip")),
                        (true, "Tolerance", crate::i18n::s("sidebar-goal-tolerance-tip")),
                    ],
                    row.control.width(),
                    why,
                );
            });
        });
        // Target is a tolerance search's: with Direct LSQ where to change
        // that, else that a fixed count has none.
        let target_why = if !varpro { i18n::s(NEEDS_VARPRO) } else if searching { "" } else { crate::i18n::s("sidebar-tolerance-only") };
        let row = form.row(ui, "Target", "target", searching, target_why, size::CONTROL_HEIGHT);
        form.control(ui, "target", |ui| {
            widgets::available_ui(ui, searching, |ui| {
                choice(
                    ui,
                    &p,
                    &mut s.tolerance_metric,
                    &[
                        (ToleranceMetric::MaxDeviation, metric_label(ToleranceMetric::MaxDeviation), crate::i18n::s("sidebar-target-max-tip")),
                        (
                            ToleranceMetric::RmsDeviation,
                            metric_label(ToleranceMetric::RmsDeviation),
                            crate::i18n::s("sidebar-target-rms-tip"),
                        ),
                    ],
                    row.control.width(),
                    target_why,
                );
            });
        });
        // Named for what it limits.
        let tolerance_tip = crate::i18n::s(match s.tolerance_metric {
            ToleranceMetric::MaxDeviation => "sidebar-tol-max-tip",
            ToleranceMetric::RmsDeviation => "sidebar-tol-rms-tip",
        });
        let row = form.row(ui, metric_label(s.tolerance_metric), "tolerance", searching && !s.auto_tolerance, target_why, size::CONTROL_HEIGHT);
        form.control(ui, "tolerance", |ui| {
            widgets::available_ui(ui, searching, |ui| {
                if s.auto_tolerance {
                    // Set by the rule, not typed: the value in pencil.
                    let text = if has_airfoil { number(s.tolerance, ".3g") } else { i18n::t("window-from-airfoil") };
                    let tip = widgets::why_or(target_why, crate::i18n::s("sidebar-tol-auto-derived-tip"));
                    widgets::derived_value(ui, &p, &text, row.control.width(), tip);
                } else {
                    widgets::scientific_field(ui, &p, "tolerance", &mut s.tolerance, (1e-9, f64::INFINITY), 1e-6, Field::new(row.control.width(), widgets::why_or(target_why, tolerance_tip)));
                }
            });
        });
        // Auto has a row of its own under the field it sets; its label
        // column stays empty.
        form.row(ui, "", "auto", searching, target_why, size::CONTROL_HEIGHT);
        let was = s.auto_tolerance;
        form.control(ui, "auto", |ui| {
            widgets::available_ui(ui, searching, |ui| {
                widgets::checkbox(ui, &p, &mut s.auto_tolerance, crate::i18n::s("label-auto")).tip(widgets::why_or(target_why, crate::i18n::s("sidebar-tol-auto-tip")));
            });
        });
        let auto = s.auto_tolerance;
        if auto && !was {
            self.update_auto_tolerance();
        }
        if let (true, Some(source)) = (auto && has_airfoil, self.tolerance_source) {
            let note = i18n::s(match source {
                ToleranceSource::Decimals => "window-tol-decimals",
                ToleranceSource::Noise => "window-tol-noise",
                ToleranceSource::Size => "window-tol-size",
            });
            form.note(ui, note, searching);
        }
    }

    /// The cut the next fit makes with the settings as they are: of the
    /// points as the project holds them, with their own decimals, however
    /// they are shown. Made anew where the airfoil or the settings it
    /// depends on changed, not on every frame. None without an airfoil.
    pub(crate) fn next_cut(&self) -> Option<Rc<NextCut>> {
        let airfoil = self.projects.airfoil_arc(self.plotted()?)?;
        let split = Split { corners: self.settings.corners, ..Split::from(self.settings.sections.value.value.max(1)) };
        let written = (decimal_point(), i18n::active());
        let mut kept = self.next_cut.borrow_mut();
        if let Some(cut) = kept.as_ref().filter(|c| c.of.as_ptr() == Arc::as_ptr(airfoil) && c.split == split && c.written == written) {
            return Some(cut.clone());
        }
        let outline = &airfoil.outline;
        let cut = outline.cut(split).ok();
        let junctions = cut.as_ref().map_or(&[][..], |a| &a.junctions);
        let (places, corners) = (junction_places(&outline.coordinates, junctions), corners_found(outline, junctions));
        *kept = Some(Rc::new(NextCut { of: Arc::downgrade(airfoil), split, written, airfoil: cut, places, corners, counts: RefCell::default() }));
        kept.clone()
    }

    /// The control points each section gets of the count set, in a fit with
    /// a fixed count: a section at a corner takes of it what its points
    /// determine.
    fn next_counts(&self) -> Vec<usize> {
        let s = &self.settings;
        let set = || vec![s.control_points.value.value; s.sections.value.value.max(1)];
        let (Ok(config), Ok(options), Some(cut)) = (s.spline_config(), s.optimization_config(), self.next_cut()) else { return set() };
        let mut kept = cut.counts.borrow_mut();
        if let Some((_, _, counts)) = kept.as_ref().filter(|(c, o, _)| *c == config && *o == options) {
            return counts.clone();
        }
        let counts = cut.airfoil.as_ref().and_then(|a| fitted_counts(&config, &options, a).ok()).unwrap_or_else(set);
        *kept = Some((config, options, counts.clone()));
        counts
    }

    /// How the next fit joins its sections, as the plan line and Curve's
    /// closed head say it: every junction as it will be joined, or with the
    /// sections swept, whose steps have each their own, Continuity's.
    fn next_continuity(&self) -> String {
        let s = &self.settings;
        match (s.spline_config(), s.optimization_config()) {
            (Ok(config), Ok(options)) if !s.sections.active => continuity_words(&self.junction_labels(&config, &options)),
            _ => s.continuity_spec().to_string(),
        }
    }

    /// Curve: degree, control points, Bézier, sections, how they join and
    /// the corners.
    fn curve_rows(&mut self, form: &mut Form, ui: &mut Ui) {
        let p = form.p.clone();
        let fitting = self.fitting();
        // Where the next fit has its junctions, and which it joins with G0:
        // those on a clear corner of the data while Corners is checked.
        let cut = self.next_cut();
        let on_corner = |i: usize| cut.as_ref().and_then(|c| c.airfoil.as_ref()?.seams.get(i)).is_some_and(|s| s.corner);
        let s = &mut self.settings;
        let (searching, has_junctions) = (s.tolerance_mode(), s.has_junctions());
        let sweep_row = |form: &mut Form, ui: &mut Ui, label: &'static str, key: &'static str, sweep: &mut IntSweep, why_not: &str, tooltip: &str| {
            let row = form.row(ui, label, key, true, "", size::CONTROL_HEIGHT);
            form.control(ui, key, |ui| int_sweep(ui, &p, key, sweep, row.control.width(), tooltip));
            place(ui, row.slot, (key, "sweep"), |ui| {
                let mut active = sweep.active;
                if widgets::sweep_toggle(ui, &p, &mut active, sweep.allowed, why_not) {
                    sweep.toggle(active);
                }
            });
            form.adjustment(ui, key);
        };
        let degree_why = crate::i18n::s("sidebar-bezier-degree-locked");
        sweep_row(form, ui, "Degree", "degree", &mut s.degree, degree_why, crate::i18n::s("sidebar-degree-tip"));
        let count_label = if searching { "Start count" } else { "Control points" };
        let count_why = crate::i18n::s("sidebar-count-locked");
        sweep_row(form, ui, count_label, "count", &mut s.control_points, count_why, crate::i18n::s("sidebar-count-tip"));
        form.row(ui, "Bézier", "bezier", true, "", size::CONTROL_HEIGHT);
        form.control(ui, "bezier", |ui| {
            widgets::checkbox(ui, &p, &mut s.bezier, crate::i18n::s("label-single-span")).tip(crate::i18n::s("sidebar-bezier-tip"));
        });
        sweep_row(form, ui, "Sections", "sections", &mut s.sections, "", crate::i18n::s("sidebar-sections-tip"));
        // The continuity matrix: a cell sets the order and the kind.
        let none = crate::i18n::s("sidebar-one-section-no-junctions");
        let tip = if has_junctions { "" } else { none };
        let row = form.row(ui, "Continuity", "continuity", has_junctions, tip, 2.0 * size::CONTROL_HEIGHT);
        let varpro = s.varpro();
        let cell_tip = |order: usize, geometric: bool| {
            if !has_junctions {
                none.to_string()
            } else if geometric && !varpro {
                crate::i18n::t("sidebar-direct-lsq-parametric")
            } else {
                continuity_tip(order, geometric)
            }
        };
        let chosen = (s.continuity.order, s.continuity_spec().geometric);
        let picked = form.control(ui, "continuity", |ui| {
            widgets::available_ui(ui, has_junctions, |ui| {
                widgets::continuity_matrix(ui, &p, ui.make_persistent_id("continuity_matrix"), chosen, [varpro, true], row.control.width(), &cell_tip)
            })
        });
        if let Some((order, geometric)) = picked {
            s.continuity.order = order;
            if varpro {
                s.continuity.geometric = geometric;
            }
        }
        form.adjustment(ui, "continuity");
        // The junction chain: one chip a junction (VarPro LM only, as the
        // Per junction entries are).
        if varpro {
            let overrides = s.junction_overrides();
            let continuity = s.continuity_spec();
            let corner = Junction { order: 0, ..continuity };
            let junctions: Vec<Joint> = s
                .junction_specs()
                .into_iter()
                .enumerate()
                .map(|(i, spec)| Joint {
                    spec,
                    overridden: overrides.get(i).copied().unwrap_or(false),
                    corner: on_corner(i).then_some(corner),
                    place: cut.as_ref().and_then(|c| c.places.get(i)).cloned().unwrap_or(chain::Place::Unknown),
                })
                .collect();
            // Those of the sections set: none at the start of a sweep from one.
            let settable = !junctions.is_empty();
            let tip = if settable { crate::i18n::s("sidebar-per-junction-tip") } else { none };
            let row = form.row(ui, "Per junction", "per_junction", settable, tip, chain::chain_height());
            let edit = form.control(ui, "per_junction", |ui| chain::chain(ui, &p, row.control.width(), &junctions, settable, continuity));
            // Nothing in the column changes while a fit runs.
            if let Some((i, spec)) = edit.filter(|_| !fitting) {
                s.set_junction(i, spec);
            }
        }
        // Corners: whether a junction on a corner of the data is joined
        // with G0, and where the open airfoil has such junctions.
        form.row(ui, "Corners", "corners", true, "", size::CONTROL_HEIGHT);
        let tip = crate::i18n::s("sidebar-corners-tip");
        form.control(ui, "corners", |ui| {
            widgets::checkbox(ui, &p, &mut s.corners, crate::i18n::s("label-join-g0")).tip(tip);
        });
        if let Some((found, found_tip)) = cut.as_ref().map(|c| &c.corners).filter(|c| !c.0.is_empty()) {
            form.note(ui, found, true).tip(found_tip);
        }
    }

    /// Solver: the optimizer and its own settings.
    fn solver_rows(&mut self, form: &mut Form, ui: &mut Ui) {
        let p = form.p.clone();
        let s = &mut self.settings;
        let row = form.row(ui, "Optimizer", "optimizer", true, "", size::CONTROL_HEIGHT);
        form.control(ui, "optimizer", |ui| {
            choice(
                ui,
                &p,
                &mut s.optimizer,
                &[
                    (OptimizerType::VarPro, "VarPro LM", OptimizerType::VarPro.tooltip()),
                    (OptimizerType::DirectLsq, "Direct LSQ", OptimizerType::DirectLsq.tooltip()),
                ],
                row.control.width(),
                "",
            );
        });
        let has_junctions = s.has_junctions();
        if s.varpro() {
            let row = form.row(ui, "Knots", "knots", true, "", size::CONTROL_HEIGHT);
            form.control(ui, "knots", |ui| {
                choice(
                    ui,
                    &p,
                    &mut s.knot_placement,
                    &[
                        (KnotPlacement::Uniform, "Uniform", crate::i18n::s("sidebar-knots-uniform-tip")),
                        (KnotPlacement::Free, "Free", crate::i18n::s("sidebar-knots-free-tip")),
                    ],
                    row.control.width(),
                    "",
                );
            });
            let free = s.free_knots();
            let tip = if free { "" } else { crate::i18n::s("sidebar-knots-spacing-locked") };
            let row = form.row(ui, "Knot spacing", "knot_gap", free, tip, size::CONTROL_HEIGHT);
            form.control(ui, "knot_gap", |ui| {
                widgets::available_ui(ui, free, |ui| knot_gap_field(ui, &p, &mut s.knot_gap, row.control.width(), tip));
            });
            let row = form.row(ui, "Smoothing", "smoothing", true, "", size::CONTROL_HEIGHT);
            let default = OptimizationConfig::default().smoothing_weight;
            let tip = crate::i18n::tf("sidebar-smoothing-tip", &[("default", number(default, ".6g").into())]);
            form.control(ui, "smoothing", |ui| float_sweep(ui, &p, &mut s.smoothing, row.control.width(), &tip));
            place(ui, row.slot, ("smoothing", "sweep"), |ui| {
                let mut active = s.smoothing.active;
                if widgets::sweep_toggle(ui, &p, &mut active, true, "") {
                    s.smoothing.toggle(active);
                }
            });
            // The step of the sweep, while it sweeps (its slot empty).
            if s.smoothing.active {
                let row = form.row(ui, "Step", "smoothing_step", true, "", size::CONTROL_HEIGHT);
                let sm = &mut s.smoothing;
                let min = sm.single_step / 1000.0;
                form.control(ui, "smoothing_step", |ui| {
                    widgets::scientific_field(ui, &p, "smoothing_step", &mut sm.step, (min, f64::INFINITY), sm.single_step, Field::new(row.control.width(), crate::i18n::s("sidebar-sweep-step-tip")));
                });
            }
        } else {
            let row = form.row(ui, "Parameterization", "parameterization", true, "", size::CONTROL_HEIGHT);
            form.control(ui, "parameterization", |ui| {
                choice(ui, &p, &mut s.parameterization, &[
                    (Parameterization::Centripetal, "Centripetal", crate::i18n::s("sidebar-param-centripetal-tip")),
                    (Parameterization::ArcLength, "Arc length", crate::i18n::s("sidebar-param-arc-tip")),
                ], row.control.width(), "");
            });
        }
        let tip = if has_junctions { "" } else { crate::i18n::s("sidebar-one-section-no-junctions") };
        form.row(ui, "Junctions", "junctions", has_junctions, tip, size::CONTROL_HEIGHT);
        form.control(ui, "junctions", |ui| {
            widgets::available_ui(ui, has_junctions, |ui| {
                widgets::checkbox(ui, &p, &mut s.optimize_junctions, crate::i18n::s("label-optimize-positions")).tip(widgets::why_or(tip, crate::i18n::s("sidebar-optimize-junctions-tip")));
            });
        });
    }

    /// Cancel (the busy button, Esc, Fit > Cancel): a single fit stops at
    /// once; a job of several fits (a sweep, the fits of several airfoils,
    /// a tolerance search) asks first ("Cancel fitting"), and goes on while
    /// it asks.
    pub fn on_cancel(&mut self) {
        let asks = self.running.as_ref().is_some_and(|r| r.cancel_question().is_some() && !r.live().cancelled());
        if asks {
            // Behind another dialog (which keeps the keys and the pointer
            // from the window) nothing is asked, and nothing cancelled.
            if !self.modal_open() {
                self.dialog = Some(crate::dialogs::Dialog::CancelJob);
            }
            return;
        }
        self.cancel_now();
    }

    /// Stops the running fit (or the one about to start) without asking.
    pub fn cancel_now(&mut self) {
        // The Fit area says "Cancelling..." until the job has stopped; its
        // end is said in the status line.
        if let Some(r) = &self.running {
            r.cancel();
        } else if self.preparing.take().is_some() {
            // Not started yet: nothing to wait for. The airfoil, cut for the
            // fit already, goes back as after a job that made nothing.
            self.show_before();
            self.set_status(i18n::t("window-cancelled"));
        }
    }

    /// The Fit area, pinned under the settings: the plan line, Live
    /// preview, then Fit spline, the column's last control (Cancel takes
    /// its place while a fit runs). Both end on the control column's edge.
    /// Fit spline is split: its chevron part opens Fit all airfoils and
    /// Fit the selected airfoils.
    fn fit_area(&mut self, ui: &mut Ui, rows: &mut Vec<(String, GridRow)>) {
        let p = self.palette.clone();
        let mut form = Form { p: p.clone(), grid: SettingsGrid::of(ui.ctx()), inset: 0.0, ticks: Vec::new(), adjusted: Vec::new(), rows: Vec::new(), label: "" };
        ui.spacing_mut().item_spacing.y = 0.0;
        let reach = ui.available_width() - SLOT;
        let plan = self.plan_line();
        let galley = wrapped(ui, &plan, reach, size::PLAN_LINES, p.pencil);
        ui.add(egui::Label::new(galley).selectable(false));
        ui.add_space(size::CELL_PADDING);
        // About the fit in progress: live while it runs.
        let row = form.row(ui, "Live preview", "live_preview", true, "", size::CONTROL_HEIGHT);
        form.control(ui, "live_preview", |ui| {
            let mut mode = self.live_mode;
            let [minimal, moderate, detailed] = LiveMode::LABELS;
            let items = [
                (LiveMode::Minimal, minimal, crate::i18n::s("sidebar-live-minimal-tip")),
                (LiveMode::Moderate, moderate, crate::i18n::s("sidebar-live-moderate-tip")),
                (LiveMode::Detailed, detailed, crate::i18n::s("sidebar-live-detailed-tip")),
            ];
            if choice(ui, &p, &mut mode, &items, row.control.width(), "") {
                self.set_live_mode(mode);
            }
        });
        ui.add_space(size::CONTROL_GAP);
        if self.fitting() {
            // Busy: Cancel in its place, with how far the job is.
            let (progress, share) = match self.running.as_ref().map(|r| r.progress()) {
                Some(Progress::Fit { evaluations }) => (i18n::tf("window-progress-evaluations", &[("count", i18n::count(evaluations))]), None),
                Some(Progress::Search { fit }) => (i18n::tf("window-progress-search", &[("fit", i18n::count(fit))]), None),
                Some(Progress::Steps { done, of }) => {
                    let args = [("fit", i18n::count((done + 1).min(of))), ("of", i18n::count(of))];
                    (i18n::tf("window-progress-steps", &args), Some(done as f32 / of.max(1) as f32))
                }
                None => (String::new(), None),
            };
            let cancelling = self.running.as_ref().is_some_and(|r| r.live().cancelled());
            // Named for the job: a sweep, several airfoils or a search asks
            // first.
            // (By the job's kind, as its question asks: not by the question's
            // words, which are the user's language.)
            use crate::fitting::Running;
            let tip = crate::i18n::s(match self.running.as_ref() {
                Some(Running::Sweep(..)) => "sidebar-cancel-sweep-tip",
                Some(Running::Airfoils(..)) => "sidebar-cancel-airfoils-tip",
                Some(r @ Running::Fit(_)) if r.configs().1.tolerance.is_some() => "sidebar-cancel-search-tip",
                _ => "sidebar-cancel-fit-tip",
            });
            if widgets::busy_button(ui, &p, reach, &progress, share, cancelling).on_hover_text(tip).clicked() {
                self.on_cancel();
            }
        } else {
            // Fit spline's command says whether it is available, its reason
            // the tooltip (without an airfoil there is nothing to fit, and
            // the plan line says how to start), its key and what it does.
            let why = Command::FitSpline.why_not(self);
            let tip = why.as_deref().unwrap_or(crate::i18n::s("sidebar-fit-tip"));
            // The chevron opens the fits of several airfoils, each item
            // with why it is not available; with no project there are none.
            let more_ready = !self.projects.airfoils().is_empty();
            let more_tip = crate::i18n::s(if more_ready { "sidebar-fit-batch-tip" } else { "sidebar-fit-batch-disabled" });
            let mut chosen = None;
            let (fit, more) = widgets::split_primary_button(ui, &p, &i18n::unmarked("menu-fit-spline"), Command::FitSpline.key(self.mode), reach, why.is_none(), fit_more(), more_ready, FIT_MORE_PLACE, |ui, more| {
                widgets::alt_down_opens(ui, more);
                let popup = egui::Popup::menu(more).align(FIT_MORE_PLACE.align).align_alternatives(FIT_MORE_PLACE.alternatives.unwrap_or_default());
                chosen = menu::popup(popup, &p, || self.fit_airfoils_items(Menu::new()));
            });
            if let Some(act) = chosen {
                act(self, ui.ctx());
            }
            // The fit starts at the end of the frame, as for Ctrl+Enter:
            // the fields, drawn after this area, take what was typed into
            // them first.
            if fit.on_hover_text(tip).clicked() {
                Command::FitSpline.run(self, ui.ctx());
            }
            more.on_hover_text(more_tip);
        }
        rows.extend(form.rows);
    }

    /// What Fit spline will do, in a sentence, why no fit can have the
    /// settings (C3 with degree 2), in the words Fit spline refuses them in,
    /// or what the running fit is doing.
    pub(crate) fn plan_line(&self) -> String {
        if let Some(running) = &self.running {
            return running.doing();
        }
        if self.fitting() {
            return i18n::t("window-plan-starting");
        }
        if self.airfoil().is_none() {
            return i18n::t("window-open-airfoil-to-fit");
        }
        let s = &self.settings;
        if let Some(why) = s.sweep_too_many() {
            return why.to_string();
        }
        let (config, options) = match s.spline_config().and_then(|c| Ok((c, s.optimization_config()?))) {
            Ok(configs) => configs,
            Err(e) => return crate::fitting::settings_error_words(s, &e.0),
        };
        if s.sweeping() {
            let (fits, left_out) = self.sweep_counts(&config, &options);
            return sweep_plan(s, fits, left_out, &self.next_counts(), self.next_continuity());
        }
        if s.tolerance_mode() {
            let id = match s.tolerance_metric {
                ToleranceMetric::MaxDeviation => "window-plan-tolerance-max",
                ToleranceMetric::RmsDeviation => "window-plan-tolerance-rms",
            };
            let start = s.control_points.value.value;
            return i18n::tf(id, &[("start", start.to_string().into()), ("tolerance", number(s.tolerance, ".3g").into())]);
        }
        let (counts, degree) = (self.next_counts(), s.degree.value.value);
        let args = [("count", count_text(&counts).into()), ("degree", degree.to_string().into()), ("continuity", self.next_continuity().into())];
        i18n::tf(if counts.len() > 1 { "window-plan-fit-joined" } else { "window-plan-fit" }, &args)
    }

    /// How many fits the sweep in the settings, whose configurations are
    /// `config` and `options`, makes and how many combinations it leaves
    /// out, by its own rule: counted once for the settings.
    fn sweep_counts(&self, config: &SplineConfig, options: &OptimizationConfig) -> (usize, usize) {
        let s = &self.settings;
        let mut counted = self.sweep_counted.borrow_mut();
        if let Some((_, counts)) = counted.as_ref().filter(|(of, _)| of == s) {
            return *counts;
        }
        let (fits, left_out) = crate::settings::sweep_fits(config, options, &crate::settings::sweep_axes(s));
        let counts = (fits.len(), left_out.len());
        *counted = Some((s.clone(), counts));
        counts
    }
}

impl crate::fitting::Running {
    /// What the running job is doing, for the plan line.
    pub fn doing(&self) -> String {
        use crate::fitting::Running;
        let (config, options) = self.configs();
        let fitting = |counts| {
            let junctions: Vec<Junction> = self.junctions().into_iter().map(|j| j.0).collect();
            i18n::tf("window-doing-fit", &[("what", fit_words(config, counts, &junctions).into())])
        };
        match (self, self.progress()) {
            (Running::Fit(_), Progress::Search { fit }) => {
                let refits = self.live().refits();
                let sections = config.num_sections.max(1);
                let fit: (&str, i18n::FluentValue) = ("fit", i18n::count(fit));
                match refits.last() {
                    // As the readout writes them: "2 × 13", or "13, 12" where
                    // a section at a corner takes fewer.
                    Some(last) => {
                        let id = match options.tolerance_metric {
                            ToleranceMetric::MaxDeviation => "window-doing-search-last-max",
                            ToleranceMetric::RmsDeviation => "window-doing-search-last-rms",
                        };
                        i18n::tf(id, &[fit, ("counts", count_text(&last.counts).into()), ("error", number(last.error, ".2e").into())])
                    }
                    None => i18n::tf("window-doing-search", &[fit, ("counts", count_text(&vec![config.num_control_points; sections]).into())]),
                }
            }
            (Running::Fit(job), _) => fitting(job.counts.as_deref()),
            (Running::Sweep(..), Progress::Steps { done, of }) => {
                let mut args = ordinal_args(done + 1).to_vec();
                args.push(("of", i18n::count(of)));
                let said = match self.step_label() {
                    Some(step) => {
                        args.push(("step", step.into()));
                        i18n::tf("window-doing-sweep-step", &args)
                    }
                    None => i18n::tf("window-doing-sweep", &args),
                };
                match self.lowest_so_far() {
                    Some(rms) => format!("{said} {}", i18n::tf("window-doing-lowest", &[("rms", number(rms, ".2e").into())])),
                    None => said,
                }
            }
            (Running::Airfoils(..), _) => {
                let (name, place, of) = self.airfoil_label().unwrap_or_default();
                let step = self.step_label();
                let mut args: Vec<(&str, i18n::FluentValue)> = vec![("name", name.into())];
                // The selection's one airfoil.
                if of != 1 {
                    args.extend(ordinal_args(place));
                    args.push(("of", i18n::count(of)));
                }
                let id = match (of, &step) {
                    (1, None) => "window-doing-airfoil",
                    (1, Some(_)) => "window-doing-airfoil-step",
                    (_, None) => "window-doing-airfoils",
                    (_, Some(_)) => "window-doing-airfoils-step",
                };
                if let Some(step) = step {
                    args.push(("step", step.into()));
                }
                i18n::tf(id, &args)
            }
            _ => fitting(None),
        }
    }
}

/// Where Fit spline's chevron opens its menu: above it, over the
/// settings, its right edge on the button's; below where the window
/// leaves no room above.
const FIT_MORE_PLACE: widgets::MenuPlace = widgets::MenuPlace {
    align: egui::RectAlign::TOP_END,
    alternatives: Some(&[egui::RectAlign::BOTTOM_END]),
    estimate: widgets::MenuPlace::menu_rows(2),
};

/// The name of Fit spline's chevron for assistive tools, in English as the
/// tests name it ([`fit_more`] in the active language).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const FIT_MORE: &str = "Fit all the airfoils or the selected ones";

/// The name of Fit spline's chevron for assistive tools.
fn fit_more() -> &'static str {
    i18n::s("window-fit-more")
}

/// What a sweep of `s` will do: `fits` steps, each a fit or a tolerance
/// search, and every setting they use, the swept ones as ranges and the
/// others as their values (`counts`, the control points each section gets of
/// the count set, and `continuity`, how they are joined); then how many
/// combinations it leaves out.
/// "23 fits: control points 8 to 30, degree 5, 2 sections, G3."
fn sweep_plan(s: &Settings, fits: usize, left_out: usize, counts: &[usize], continuity: String) -> String {
    let ends = |sweep: &crate::settings::IntSweep| {
        let (low, high) = sweep.range();
        range_words(low, high)
    };
    let searching = s.tolerance_mode();
    let sections = s.sections.value.value.max(1);
    let count = s.control_points.value.value;
    let mut parts = Vec::new();
    let counted: (&str, i18n::FluentValue) = ("count", count.to_string().into());
    let sections_arg: (&str, i18n::FluentValue) = ("sections", sections.to_string().into());
    // The count, with the sections where they are one value: "2 × 25".
    parts.push(if searching {
        i18n::tf("window-sweep-from-count", &[counted.clone()])
    } else if s.control_points.active {
        i18n::tf("window-sweep-count-range", &[("range", ends(&s.control_points).into())])
    } else if s.sections.active {
        i18n::tf("window-sweep-count-per-section", &[counted.clone()])
    } else {
        i18n::tf("window-head-count", &[("count", count_text(counts).into())])
    });
    let degree = if s.degree.active { ends(&s.degree) } else { s.degree.value.value.to_string() };
    parts.push(i18n::tf("window-sweep-degree", &[("degree", degree.into())]));
    if s.sections.active {
        parts.push(i18n::tf("window-sweep-sections-range", &[("range", ends(&s.sections).into())]));
    } else if sections > 1 && (searching || s.control_points.active) {
        parts.push(i18n::tf("window-head-sections", &[sections_arg]));
    }
    // How they join, wherever a step has junctions.
    if s.has_junctions() {
        parts.push(continuity);
    }
    if s.smoothing.active {
        let values = s.smoothing.values();
        let label = |v: Option<&f64>| v.map(|v| crate::settings::AxisValue::Float(*v).label()).unwrap_or_default();
        parts.push(i18n::tf("window-sweep-smoothing", &[("range", range_words(label(values.first()), label(values.last())).into())]));
    }
    if searching {
        let within = match s.tolerance_metric {
            ToleranceMetric::MaxDeviation => "window-sweep-within-max",
            ToleranceMetric::RmsDeviation => "window-sweep-within-rms",
        };
        parts.push(i18n::tf(within, &[("tolerance", number(s.tolerance, ".3g").into())]));
    }
    let what = if searching { "window-sweep-searches" } else { "window-sweep-fits" };
    let plan = i18n::tf(what, &[("count", i18n::count(fits)), ("parts", parts.join(", ").into())]);
    match left_out {
        0 => plan,
        k => format!("{plan} {}", i18n::tf("window-sweep-left-out", &[("count", i18n::count(k))])),
    }
}

/// `text` in Micro, wrapped at `width`, at most `lines` lines (the last
/// cut short with an ellipsis; a label of it says the whole text on hover
/// where it is cut, by itself).
pub(crate) fn wrapped(ui: &Ui, text: &str, width: f32, lines: usize, color: egui::Color32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_string(), FontId::proportional(typeface::MICRO), color, width);
    job.wrap.max_rows = lines;
    job.wrap.break_anywhere = false;
    job.wrap.overflow_character = Some('…');
    ui.painter().layout_job(job)
}

/// The Knot spacing field, 0 to 0.5.
fn knot_gap_field(ui: &mut Ui, p: &Palette, value: &mut f64, width: f32, why_not: &str) {
    let tooltip = widgets::why_or(why_not, i18n::s("window-knot-gap-tip"));
    widgets::decimal_field(ui, p, "knot_gap", value, (0.0, 0.5), Field::new(width, tooltip));
}

/// Control points per section as one readout: "25", "2 × 10" for equal
/// sections, else each section's from the start of the outline on, "13,
/// 12" (a section at a corner takes of the count what its points
/// determine).
pub(crate) fn count_text(counts: &[usize]) -> String {
    match counts {
        [_, _, ..] if counts.iter().all(|c| *c == counts[0]) => format!("{} × {}", counts.len(), counts[0]),
        _ => spline_airfoil_designer::formatting::section_counts(counts),
    }
}

/// The labels of a curve's junctions as one readout: "G3" where all have
/// it, else each junction's from the start of the outline on, "G2, G0, G2".
pub(crate) fn continuity_words(junctions: &[Junction]) -> String {
    match junctions {
        [one, rest @ ..] if rest.iter().all(|j| j == one) => one.to_string(),
        _ => junctions_text(junctions, ", "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A step names what it changed: a field that sweeps on both sides of
    /// the step is not named unless its values or its range changed.
    #[test]
    fn a_step_names_only_what_it_changed() {
        let mut from = Settings::default();
        from.degree.toggle(true);
        let mut to = from.clone();
        to.control_points.value.set(30);
        assert_eq!(step_words(&from, &to), "control points 10 to 30");
        let mut swept = to.clone();
        swept.degree.end.set(swept.degree.end.value - 1);
        assert_eq!(step_words(&to, &swept), "degree");
        let mut off = to.clone();
        off.degree.toggle(false);
        assert_eq!(step_words(&to, &off), "degree");
        assert_eq!(step_words(&to, &to.clone()), "");
        // Sections swept from one: the junctions of its later steps.
        let mut from = Settings::default();
        from.sections.value.set(1);
        from.sections.toggle(true);
        let mut to = from.clone();
        to.optimize_junctions = true;
        assert_eq!(step_words(&from, &to), "junction positions");
        to.continuity.order = 2;
        assert_eq!(step_words(&from, &to), "continuity and junction positions");
    }

    /// A setting that is on or off is named alone in a step: its values
    /// repeat its name. A run's tick still says the value it used. Review
    /// finding 653.
    #[test]
    fn a_step_of_a_setting_on_or_off_is_its_name() {
        let from = Settings::default();
        let changes: [(&str, fn(&mut Settings)); 3] =
            [("Bézier", |s| s.bezier = !s.bezier), ("corners", |s| s.corners = !s.corners), ("junction positions", |s| s.optimize_junctions = !s.optimize_junctions)];
        for (name, change) in changes {
            let mut to = from.clone();
            change(&mut to);
            assert_eq!((step_words(&from, &to).as_str(), step_words(&to, &from).as_str()), (name, name));
            assert_ne!(differences(&to, &from)[0].used, differences(&from, &to)[0].used, "{name}");
        }
    }

    /// RMS keeps its capitals inside a sentence (review finding 598), and
    /// several corners are said in the plural (652).
    #[test]
    fn sentences_of_the_column_are_spelled_right() {
        let mut s = Settings::default();
        (s.tolerance_goal, s.tolerance, s.tolerance_metric) = (true, 1e-5, ToleranceMetric::RmsDeviation);
        assert_eq!(goal_values(&s).full, "Tolerance 1e-05, RMS deviation");
        let mut then = s.clone();
        then.tolerance = 2e-5;
        assert_eq!(differences(&s, &then)[0].name, "RMS deviation");
        let doing = i18n::tf("window-doing-search-last-rms", &[("fit", 2.into()), ("counts", "2 × 11".into()), ("error", "2.1e-05".into())]);
        assert_eq!(doing, "Tolerance search: fit 2; the last fitted 2 × 11 control points with an RMS deviation of 2.1e-05.");
        let tip = |places: &str, count: usize| i18n::tf("window-corner-none-tip", &[("places", places.into()), ("count", i18n::count(count))]);
        assert_eq!(tip("x 0.400", 1), "The points have a corner at x 0.400, where the Sections setting places no junction: it is fitted like the rest of its side.");
        assert_eq!(
            tip("x 0.400 and x 0.570", 2),
            "The points have corners at x 0.400 and x 0.570, where the Sections setting places no junction: each is fitted like the rest of its side."
        );
    }

    /// Control points as one readout: one section's count, "2 × 10" for
    /// equal sections, else each section's, in order.
    #[test]
    fn a_count_reads_as_its_sections() {
        assert_eq!(count_text(&[25]), "25");
        assert_eq!(count_text(&[10, 10]), "2 × 10");
        assert_eq!(count_text(&[13, 12]), "13, 12");
        assert_eq!(count_text(&[12, 13, 12]), "12, 13, 12");
    }

    #[test]
    fn the_state_line_names_up_to_three_fields() {
        let names = |k: usize| ["degree", "control points", "sections", "smoothing", "knots"][..k].iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(state_sentence("run 9", &names(0)), "Same as run 9");
        assert_eq!(state_sentence("run 9", &names(2)), "Differs from run 9 in degree and control points");
        assert_eq!(state_sentence("run 9", &names(3)), "Differs from run 9 in degree, control points and sections");
        assert_eq!(state_sentence("run 9", &names(5)), "Differs from run 9 in degree, control points, sections and 2 more");
    }

    /// In German the state line and a step are whole German sentences,
    /// and a sweep's count needs no ordinal suffix.
    #[test]
    fn the_state_line_and_a_step_speak_german() {
        let _de = i18n::ThreadLocale::new(i18n::Locale::De);
        let names = |k: usize| ["Grad", "Kontrollpunkte", "Abschnitte", "Glättung", "Knoten"][..k].iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(state_sentence("Lauf 9", &names(0)), "Wie Lauf 9");
        assert_eq!(state_sentence("Lauf 9", &names(2)), "Unterschiede zu Lauf 9: Grad und Kontrollpunkte");
        assert_eq!(state_sentence("Lauf 9", &names(5)), "Unterschiede zu Lauf 9: Grad, Kontrollpunkte, Abschnitte und 2 weitere");
        let from = Settings::default();
        let mut to = from.clone();
        to.control_points.value.set(30);
        assert_eq!(step_words(&from, &to), "Kontrollpunkte von 10 auf 30");
        let mut args = ordinal_args(2).to_vec();
        args.push(("of", "5".into()));
        assert_eq!(i18n::tf("window-doing-sweep", &args), "Anpassung 2 von 5 läuft.");
        drop(_de);
        assert_eq!(i18n::tf("window-doing-sweep", &args), "Fitting the 2nd of 5.");
    }

    #[test]
    fn ordinals() {
        let said: Vec<String> = [1, 2, 3, 4, 11, 12, 13, 21, 22, 23, 101, 111].into_iter().map(ordinal).collect();
        assert_eq!(said, ["1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "23rd", "101st", "111th"]);
    }

    /// Only the fields the settings show as used differ: a target or a
    /// tolerance not searched for does not, nor the smoothing of Direct
    /// LSQ.
    #[test]
    fn the_differences_follow_what_is_used() {
        let mut now = Settings::default();
        now.continuity = Junction::G3;
        let mut then = now.clone();
        then.tolerance_metric = ToleranceMetric::RmsDeviation;
        then.tolerance = 1.0;
        then.degree.value.set(4);
        let keys: Vec<&str> = differences(&now, &then).iter().map(|d| d.key).collect();
        assert_eq!(keys, ["degree"]);
        let mut lsq = now.clone();
        lsq.optimizer = OptimizerType::DirectLsq;
        let mut then = lsq.clone();
        then.smoothing.value = 0.5;
        then.knot_placement = KnotPlacement::Free;
        assert!(differences(&lsq, &then).is_empty());
        // Direct LSQ joins parametrically: its run's C3 is not G3.
        let found = differences(&now, &lsq);
        let said: Vec<(&str, &str)> = found.iter().map(|d| (d.key, d.used.as_str())).collect();
        assert_eq!(said, [("continuity", "C3"), ("optimizer", "Direct LSQ")]);
        // A field that sweeps differs, even from its own start: the next
        // fit is a sweep.
        let mut swept = now.clone();
        swept.degree.toggle(true);
        swept.smoothing.toggle(true);
        let mut then = swept.clone();
        then.degree.value.set(swept.degree.value.value);
        let found = differences(&swept, &then);
        let said: Vec<(&str, &str)> = found.iter().map(|d| (d.key, d.used.as_str())).collect();
        assert_eq!(said, [("degree", "5"), ("smoothing", "5e-12")]);
        let mut swept = now.clone();
        swept.control_points.toggle(true);
        assert_eq!(differences(&swept, &swept.clone()).iter().map(|d| d.key).collect::<Vec<_>>(), ["count"]);
        let mut swept = now.clone();
        swept.sections.toggle(true);
        assert_eq!(differences(&swept, &swept.clone()).iter().map(|d| d.key).collect::<Vec<_>>(), ["sections"]);
        // Swept from one section, a run's Continuity and its junction
        // positions are compared; Per junction, which the start has none
        // of, is not.
        let mut then = now.clone();
        then.keep_curve_valid(crate::settings::Change::Other);
        then.set_junction(0, Some(Junction::G1));
        then.optimize_junctions = true;
        let mut swept = now.clone();
        swept.sections.value.set(1);
        swept.sections.toggle(true);
        assert_eq!(differences(&swept, &then).iter().map(|d| d.key).collect::<Vec<_>>(), ["sections", "junctions"]);
    }

    /// The plan line of a sweep names every setting its fits use, the
    /// swept ones as ranges and the others as values, and says when each
    /// step is a tolerance search.
    #[test]
    fn the_sweep_plan_names_every_setting() {
        let plan_of = |s: &Settings, fits, left_out| sweep_plan(s, fits, left_out, &[10, 10], "G3".into());
        let mut s = Settings::default();
        s.continuity = Junction::G3;
        s.degree.toggle(true);
        s.degree.end.set(9);
        assert_eq!(plan_of(&s, 5, 0), "5 fits: 2 × 10 control points, degree 5 to 9, G3.");
        let mut count = Settings::default();
        count.continuity = Junction::G3;
        count.control_points.toggle(true);
        count.control_points.value.set(8);
        count.control_points.end.set(30);
        assert_eq!(plan_of(&count, 23, 0), "23 fits: control points 8 to 30, degree 5, 2 sections, G3.");
        // Each step a tolerance search.
        let mut search = s.clone();
        search.tolerance_goal = true;
        search.tolerance = 1e-6;
        assert_eq!(plan_of(&search, 5, 0), "5 tolerance searches: from 10 control points, degree 5 to 9, 2 sections, G3, every point within 1e-06.");
        search.tolerance_metric = ToleranceMetric::RmsDeviation;
        assert!(plan_of(&search, 1, 0).starts_with("1 tolerance search: "), "{}", plan_of(&search, 1, 0));
        assert!(plan_of(&search, 1, 0).ends_with("the RMS deviation within 1e-06."));
        // Sections swept from 1: the continuity of the steps with junctions.
        let mut sections = Settings::default();
        sections.continuity = Junction::G3;
        sections.sections.value.set(1);
        sections.sections.toggle(true);
        sections.sections.end.set(3);
        assert_eq!(
            plan_of(&sections, 3, 1),
            "3 fits: 10 control points a section, degree 5, sections 1 to 3, G3. 1 is left out, with too few control points for its degree and junctions or too low a degree for its continuity."
        );
        // Smoothing alone: the count and the sections as they are.
        let mut smoothing = Settings::default();
        smoothing.continuity = Junction::G3;
        smoothing.smoothing.toggle(true);
        let plan = plan_of(&smoothing, 10, 0);
        assert!(plan.starts_with("10 fits: 2 × 10 control points, degree 5, G3, smoothing 5e-12 to 5e-11"), "{plan}");
    }

    /// A closed head's values in full and in short: the short ones keep
    /// every value.
    #[test]
    fn closed_heads_say_every_value_in_short() {
        let mut s = Settings::default();
        s.continuity = Junction::G3;
        assert_eq!(curve_values(&s, "G3".into()), HeadValues { full: "Degree 5, 10 control points, 2 sections, G3".into(), short: "Degree 5, 2 × 10, G3".into() });
        assert_eq!(solver_values(&s).short, "VarPro LM, uniform, smoothing 5e-12");
        let mut t = s.clone();
        t.tolerance_goal = true;
        t.tolerance = 2e-6;
        assert_eq!(goal_values(&t), HeadValues { full: "Tolerance 2e-06, max deviation".into(), short: "Tolerance 2e-06".into() });
        assert_eq!(curve_values(&t, "G3".into()).short, "Degree 5, from 2 × 10, G3");
    }

    /// A closed head names the settings that change the fit where they are
    /// not as by default: Corners off, the junction positions fitted, both
    /// only where a fit has junctions, and the spacing of free knots
    /// (review finding 49).
    #[test]
    fn closed_heads_name_what_is_not_as_by_default() {
        let mut s = Settings::default();
        s.corners = false;
        s.optimize_junctions = true;
        assert_eq!(
            curve_values(&s, "C3".into()),
            HeadValues { full: "Degree 5, 10 control points, 2 sections, C3, no G0 at corners".into(), short: "Degree 5, 2 × 10, C3, no G0 at corners".into() }
        );
        s.knot_placement = KnotPlacement::Free;
        s.knot_gap = 0.02;
        assert_eq!(
            solver_values(&s),
            HeadValues {
                full: "VarPro LM, free knots, spacing 0.020, smoothing 5e-12, optimized positions".into(),
                short: "VarPro LM, free, spacing 0.020, smoothing 5e-12, optimized positions".into()
            }
        );
        s.sections.value.set(1);
        assert_eq!(curve_values(&s, String::new()).full, "Degree 5, 10 control points, 1 section");
        assert_eq!(solver_values(&s).full, "VarPro LM, free knots, spacing 0.020, smoothing 5e-12");
    }

    #[test]
    fn continuity_tips_say_what_matches() {
        assert!(continuity_tip(2, true).starts_with("G2: curvature matches"));
        assert!(continuity_tip(3, false).starts_with("C3: the first three derivatives match"));
        assert!(continuity_tip(0, true).starts_with("G0"));
    }
}
