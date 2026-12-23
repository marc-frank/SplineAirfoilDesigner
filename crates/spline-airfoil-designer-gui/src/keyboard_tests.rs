//! What the keyboard reaches and what a screen reader is told, in the real
//! window: every Tab stop has a name, lists and tables are walked to their
//! ends by the keys, and what only a field uses is dead only in a field.

use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;

use crate::app::App;
use crate::dialogs::Dialog;
use crate::mixing::Mode;
use crate::test_support::{fit_new_naca, leaves};
use crate::ui_tests::{append_runs, copied, drag, finish, harness, key, rects_of, small_project, three_airfoils};
use egui::accesskit::{Role, Toggled};

const NONE: egui::Modifiers = egui::Modifiers::NONE;
const SHIFT: egui::Modifiers = egui::Modifiers::SHIFT;

/// The control with the keys: its id, its place and the part of it shown.
fn focused(h: &Harness<'static, App>) -> Option<(egui::Id, egui::Rect, egui::Rect)> {
    let id = h.ctx.memory(|m| m.focused())?;
    let r = h.ctx.read_response(id)?;
    Some((id, r.rect, r.interact_rect))
}

/// The role and the name a screen reader is given of the control with the
/// keys: a label's is its text, a field's is not what it holds.
fn spoken(h: &Harness<'static, App>) -> Option<(Role, String)> {
    let n = h.root().children_recursive().find(|n| n.accesskit_node().is_focused())?;
    let n = n.accesskit_node();
    let text = if n.role() == Role::Label { n.value() } else { None };
    Some((n.role(), n.label().or(text).unwrap_or_default().to_string()))
}

/// The value a screen reader is given of the one `role` named `name`.
fn value_of(h: &Harness<'static, App>, role: Role, name: &str) -> String {
    h.get_by_role_and_label(role, name).accesskit_node().value().unwrap_or_default()
}

/// Whether every place in `area` that `text` is painted at (one at least)
/// has a label for a screen reader that says it.
fn read_where_painted(h: &Harness<'static, App>, area: egui::Rect, text: &str) -> bool {
    let labels: Vec<egui::Rect> = h.query_all_by_role(Role::Label).filter(|n| n.accesskit_node().value().as_deref() == Some(text)).map(|n| n.rect()).collect();
    let painted: Vec<egui::Pos2> = leaves(&h.output().shapes)
        .into_iter()
        .filter_map(|(s, clip)| match s {
            egui::Shape::Text(t) if t.galley.text() == text => Some(t.visual_bounding_rect().intersect(clip)).filter(|r| r.is_positive() && area.contains_rect(*r)).map(|r| r.center()),
            _ => None,
        })
        .collect();
    assert!(!painted.is_empty(), "{text:?} is not on screen");
    painted.iter().all(|at| labels.iter().any(|r| r.expand(1.0).contains(*at)))
}

/// Walks by Tab until it comes round: the role and name of each stop.
fn walk(h: &mut Harness<'static, App>) -> Vec<(Role, String)> {
    h.ctx.memory_mut(|m| if let Some(id) = m.focused() { m.surrender_focus(id) });
    let (mut seen, mut stops): (Vec<egui::Id>, Vec<(Role, String)>) = (Vec::new(), Vec::new());
    for _ in 0..300 {
        key(h, egui::Key::Tab, NONE);
        h.run_steps(1);
        let Some(id) = h.ctx.memory(|m| m.focused()) else { continue };
        if seen.contains(&id) {
            return stops;
        }
        seen.push(id);
        stops.push(spoken(h).unwrap_or((Role::Unknown, String::new())));
    }
    panic!("Tab does not come round: {stops:?}");
}

/// F1, F8, undo and paste act while a button has the keys, which uses none
/// of them; in a text field they are the field's. Review finding 397.
#[test]
fn keys_a_button_does_not_use_are_the_window_s() {
    let mut h = small_project(1500.0, 950.0);
    let on_messages = |h: &mut Harness<'static, App>| {
        h.get_by_role_and_label(Role::Button, "Messages").focus();
        h.run_steps(2);
        assert_eq!(spoken(h).unwrap().1, "Messages");
    };
    on_messages(&mut h);
    let before = h.state().status.clone();
    key(&mut h, egui::Key::F8, NONE);
    h.run_steps(2);
    let said = h.state().status.clone();
    assert!(said != before && said.contains("need attention"), "F8: {said}");
    // Undo, of a settings change.
    h.state_mut().settings.control_points.value.set(17);
    h.run_steps(3);
    on_messages(&mut h);
    key(&mut h, egui::Key::Z, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_ne!(h.state().settings.control_points.value.value, 17, "Ctrl+Z");
    // Paste, of an empty clipboard.
    on_messages(&mut h);
    h.input_mut().events.push(egui::Event::Paste("nothing".into()));
    h.run_steps(2);
    assert!(h.state().status.starts_with("No airfoil coordinates on the clipboard"), "Ctrl+V: {}", h.state().status);
    on_messages(&mut h);
    key(&mut h, egui::Key::F1, NONE);
    h.run_steps(3);
    assert!(h.state().shortcuts.is_some(), "F1");
    h.state_mut().shortcuts = None;
    h.run_steps(3);
    // In the log's filter F1 and F8 do nothing.
    h.state_mut().explorer.grid.focus_filter = true;
    h.run_steps(3);
    assert!(h.ctx.text_edit_focused());
    let before = h.state().status.clone();
    key(&mut h, egui::Key::F8, NONE);
    key(&mut h, egui::Key::F1, NONE);
    h.run_steps(3);
    assert!(h.state().shortcuts.is_none() && h.state().status == before);
}

/// A menu's item that can be checked says whether it is; one that cannot
/// says nothing of it. Review finding 398.
#[test]
fn a_menu_item_says_whether_it_is_checked() {
    let mut h = small_project(1500.0, 950.0);
    for shown in [true, false] {
        h.state_mut().set_explorer_visible(shown);
        h.run_steps(2);
        key(&mut h, egui::Key::V, egui::Modifiers::ALT);
        h.run_steps(3);
        let state = |label: &str| h.get_by_role_and_label(Role::Button, label).accesskit_node().toggled();
        assert_eq!(state("Run log"), Some(if shown { Toggled::True } else { Toggled::False }));
        assert_eq!((state("Fitting"), state("Mixing")), (Some(Toggled::True), Some(Toggled::False)));
        key(&mut h, egui::Key::Escape, NONE);
        h.run_steps(2);
    }
    key(&mut h, egui::Key::F, egui::Modifiers::ALT);
    h.run_steps(3);
    // (The side bar's Open icon has the item's name.)
    assert!(h.get_all_by_role_and_label(Role::Button, "Open...").all(|n| n.accesskit_node().toggled().is_none()));
}

/// The load window's preview marks the points left out with crosses and the
/// mistakes left in with rings. Review finding 414.
#[test]
fn the_preview_tells_points_left_out_by_shape() {
    let mut h = harness();
    // The leading edge written twice.
    h.state_mut().paste_text("t\n1 0\n0.75 0.03\n0.5 0.05\n0.25 0.055\n0.1 0.04\n0 0\n0 0\n0.1 -0.04\n0.25 -0.055\n0.5 -0.05\n0.75 -0.03\n1 0\n");
    h.run_steps(4);
    let (alert, pencil) = (h.state().palette.alert, h.state().palette.pencil);
    let mark = |stroke: &egui::Stroke, color| stroke.width == 1.5 && stroke.color == color;
    let marks = |h: &Harness<'static, App>, color| {
        let shapes = leaves(&h.output().shapes);
        let rings = shapes.iter().filter(|(s, _)| matches!(s, egui::Shape::Circle(c) if mark(&c.stroke, color))).count();
        let strokes = shapes.iter().filter(|(s, _)| matches!(s, egui::Shape::LineSegment { stroke, .. } if mark(stroke, color))).count();
        (rings, strokes)
    };
    assert_eq!(marks(&h, alert), (0, 2), "one cross of two strokes on the point left out");
    if let Some(Dialog::ReadReport(r)) = &mut h.state_mut().dialog {
        r.accept[0] = false;
    }
    h.run_steps(2);
    assert_eq!(marks(&h, alert), (0, 0));
    assert_eq!(marks(&h, pencil).0, 1, "a ring on the mistake left in");
}

/// naca2412 of 161 points, fitted, its Points tab shown beside the profile.
fn points_tab() -> Harness<'static, App> {
    let mut h = harness();
    fit_new_naca(&mut h, "2412", 81);
    h.state_mut().set_report_tab(1);
    h.state_mut().set_point_kind(0);
    h.run_steps(3);
    h
}

/// Presses Tab until the keys are in the Points table.
fn tab_into_points(h: &mut Harness<'static, App>) {
    for _ in 0..200 {
        key(h, egui::Key::Tab, NONE);
        h.run_steps(1);
        if focused(h).is_some_and(|(_, at, _)| h.state().explorer.points_rect.contains_rect(at)) {
            return;
        }
    }
    panic!("Tab does not reach the Points table");
}

/// The Points table is one Tab stop, and its keys reach every cell: arrows,
/// a page, Home and End move the selection, with Shift they extend it, and
/// the row they go to is in view. Review finding 400.
#[test]
fn the_points_table_is_worked_with_the_keys() {
    let mut h = points_tab();
    tab_into_points(&mut h);
    key(&mut h, egui::Key::Tab, NONE);
    h.run_steps(1);
    assert!(!focused(&h).is_some_and(|(_, at, _)| h.state().explorer.points_rect.contains_rect(at)), "one stop");
    key(&mut h, egui::Key::Tab, SHIFT);
    h.run_steps(2);
    let at = |h: &Harness<'static, App>, line: usize| {
        let (_, row, shown) = focused(h).expect("the table keeps the keys");
        assert!(h.state().explorer.points_rect.contains_rect(row) && shown.expand(0.5).contains_rect(row), "{row:?} shows {shown:?}");
        assert_eq!(h.state().explorer.point_selection.unwrap().1 .0, line);
        assert_eq!(h.state().probe.pinned(), Some(line), "the point of the plots too");
    };
    let press = |h: &mut Harness<'static, App>, k, modifiers| {
        h.input_mut().events.push(egui::Event::ModifiersChanged(modifiers));
        key(h, k, modifiers);
        h.input_mut().events.push(egui::Event::ModifiersChanged(NONE));
        h.run_steps(2);
    };
    // The first arrow selects the current row.
    press(&mut h, egui::Key::ArrowDown, NONE);
    at(&h, 0);
    assert_eq!(h.state().explorer.point_selection, Some(((0, 0), (0, 2))));
    for _ in 0..79 {
        key(&mut h, egui::Key::ArrowDown, NONE);
    }
    h.run_steps(2);
    at(&h, 79);
    press(&mut h, egui::Key::End, NONE);
    at(&h, 160);
    press(&mut h, egui::Key::PageUp, NONE);
    let page = 160 - h.state().explorer.point_selection.unwrap().1 .0;
    assert!(page > 5, "a page of {page}");
    press(&mut h, egui::Key::Home, NONE);
    at(&h, 0);
    // Cells: from the last of the row to the one before, down in its column.
    press(&mut h, egui::Key::ArrowLeft, NONE);
    press(&mut h, egui::Key::ArrowDown, NONE);
    assert_eq!(h.state().explorer.point_selection, Some(((1, 1), (1, 1))));
    press(&mut h, egui::Key::ArrowDown, SHIFT);
    press(&mut h, egui::Key::ArrowRight, SHIFT);
    assert_eq!(h.state().explorer.point_selection, Some(((1, 1), (2, 2))));
    let table = h.state_mut().point_table(1);
    let rows = &table.tables[0].1;
    assert_eq!(copied(&mut h), [format!("{}\t{}\n{}\t{}", rows[1][1], rows[1][2], rows[2][1], rows[2][2])]);
    // Space takes the whole row.
    press(&mut h, egui::Key::Space, NONE);
    assert_eq!(h.state().explorer.point_selection, Some(((2, 0), (2, 2))));
    // A click gives the table the keys at the row clicked, and the window
    // keeps its own (Z).
    let row = rects_of(&h, &rows[4].join(" "))[0];
    crate::ui_tests::click_at(&mut h, row.left() + 10.0, row.center().y);
    h.run_steps(2);
    press(&mut h, egui::Key::ArrowDown, NONE);
    assert_eq!(h.state().explorer.point_selection, Some(((5, 0), (5, 0))));
    assert!(!h.state().typing(&h.ctx));
}

/// Among the control points the keys pass over the titles of the sections.
/// Review finding 400.
#[test]
fn the_keys_pass_over_the_sections_titles() {
    let mut h = points_tab();
    h.state_mut().set_point_kind(1);
    h.run_steps(3);
    let table = h.state_mut().point_table(2);
    let first = table.tables[0].1.len();
    tab_into_points(&mut h);
    // Line 0 is the first section's title, `first + 1` the second's.
    let mut lines = Vec::new();
    for _ in 0..first + 1 {
        key(&mut h, egui::Key::ArrowDown, NONE);
        h.run_steps(1);
        lines.push(h.state().explorer.point_selection.unwrap().1 .0);
    }
    assert_eq!(lines, (1..=first).chain([first + 2]).collect::<Vec<_>>());
}

/// The border of the Points table's row with the keys is painted over the
/// fill of its selected cells. Review finding 401.
#[test]
fn the_focus_border_of_a_selected_point_row_is_whole() {
    let mut h = points_tab();
    tab_into_points(&mut h);
    key(&mut h, egui::Key::Space, NONE);
    h.run_steps(2);
    let (_, row, _) = focused(&h).unwrap();
    let (ink, selected) = (h.state().palette.ink, h.state().palette.selected);
    let shapes = leaves(&h.output().shapes);
    let border = shapes.iter().position(|(s, _)| matches!(s, egui::Shape::Rect(r) if r.stroke.color == ink && r.stroke.width == 1.0 && r.rect == row)).expect("the border");
    let fill = shapes.iter().rposition(|(s, _)| matches!(s, egui::Shape::Rect(r) if r.fill == selected && row.expand(0.1).contains_rect(r.rect))).expect("the selected cells");
    assert!(border > fill, "the border is painted {border}, the fill {fill}");
}

/// Every Tab stop of the views has a role and a name: the heads with their
/// sort and filter, the chevrons, the tables, the plots, and in the
/// settings column the choices and the fields' steps, and those of
/// Preferences and Keyboard shortcuts. Review findings 402, 405 and 412.
#[test]
fn every_tab_stop_has_a_name() {
    let mut h = small_project(1500.0, 950.0);
    let whole = |stops: &[(Role, String)], view: &str| {
        let without: Vec<_> = stops.iter().enumerate().filter(|(_, (role, name))| name.trim().is_empty() || *role == Role::Unknown || *role == Role::GenericContainer).collect();
        assert!(without.is_empty(), "{view}: {without:?} of {stops:?}");
    };
    let holds = |stops: &[(Role, String)], role: Role, name: &str| assert!(stops.iter().any(|(r, n)| *r == role && n == name), "no {name:?} in {stops:?}");
    let column = crate::runs::column_named("Max deviation").unwrap();
    h.state_mut().explorer.grid.sort = (column, false);
    h.state_mut().explorer.grid.filters.excluded.insert(column, Default::default());
    // Zoomed, so that the autoscale button is there.
    let bounds = h.state_mut().main_plot.zoom_on(10, crate::theme::size::WORST_ZOOM);
    assert!(bounds.is_some());
    h.run_steps(3);
    let rows = walk(&mut h);
    whole(&rows, "Rows");
    holds(&rows, Role::Button, "Max deviation column, sorted descending, filtered");
    holds(&rows, Role::RadioGroup, "Knots");
    assert_eq!(value_of(&h, Role::RadioGroup, "Knots"), "Uniform");
    holds(&rows, Role::RadioGroup, "Continuity");
    holds(&rows, Role::RadioGroup, "Live preview");
    holds(&rows, Role::RadioGroup, "Log scale");
    holds(&rows, Role::TextInput, "Degree");
    holds(&rows, Role::TextInput, "Smoothing");
    holds(&rows, Role::Button, "Increase");
    holds(&rows, Role::Button, "Decrease");
    holds(&rows, Role::Button, "RMS deviation column");
    holds(&rows, Role::Table, "Run log");
    holds(&rows, Role::Button, "Hide the runs of this airfoil (Left), with Ctrl of all airfoils");
    holds(&rows, Role::Button, "Reset view to fit all data (double-click plot)");
    holds(&rows, Role::Image, "Profile");
    holds(&rows, Role::Image, "Trace");
    h.state_mut().explorer.grid.filters.text = "naca".into();
    h.state_mut().explorer.grid.columns_view = true;
    h.state_mut().set_report_tab(1);
    h.run_steps(3);
    let columns = walk(&mut h);
    whole(&columns, "Columns, and the Points tab");
    holds(&columns, Role::Button, "Clear");
    h.state_mut().explorer.grid.columns_view = false;
    h.state_mut().explorer.chart = true;
    h.run_steps(3);
    whole(&walk(&mut h), "Chart");
    let chart = format!("{} over {}", h.state().comparison.y_label, h.state().comparison.x_label);
    h.get_by_role_and_label(Role::Image, &chart);

    let (mut h, keys) = three_airfoils();
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().set_mode(Mode::Mixing);
    for k in keys {
        h.state_mut().choose_airfoil(k);
    }
    h.run_steps(3);
    let mixing = walk(&mut h);
    whole(&mixing, "Mixing");
    holds(&mixing, Role::Table, "List of mixes");
    holds(&mixing, Role::Button, "Number column, sorted descending");
    h.state_mut().open_preferences();
    h.run_steps(4);
    whole(&walk(&mut h), "Preferences");
    h.state_mut().preferences = None;
    h.state_mut().shortcuts_to_front();
    h.run_steps(3);
    h.state_mut().shortcuts.as_mut().unwrap().filter = "Ctrl".into();
    h.run_steps(3);
    let shortcuts = walk(&mut h);
    whole(&shortcuts, "Keyboard shortcuts");
    holds(&shortcuts, Role::TextInput, "Search shortcuts or actions");
}

/// The fields and choices of the dialogs' forms and of the legend strip's
/// popovers are named by their rows' labels, the two ends of a sweep told
/// apart. Review findings 412 and 413.
#[test]
fn a_row_s_label_names_its_control() {
    let mut h = small_project(1500.0, 950.0);
    let stops = |h: &mut Harness<'static, App>, expected: &[(Role, &str)]| {
        h.run_steps(4);
        let stops = walk(h);
        assert!(stops.iter().all(|(role, name)| !name.trim().is_empty() && !matches!(role, Role::Unknown | Role::GenericContainer)), "{stops:?}");
        for (role, name) in expected {
            assert_eq!(stops.iter().filter(|(r, n)| r == role && n == name).count(), 1, "{role:?} {name:?} in {stops:?}");
        }
    };
    h.state_mut().on_new_naca();
    stops(&mut h, &[(Role::TextInput, "Digits"), (Role::TextInput, "Points per side"), (Role::RadioGroup, "Trailing edge")]);
    h.state_mut().dialog = None;
    h.run_steps(2);
    h.state_mut().on_export_cad();
    stops(&mut h, &[(Role::RadioGroup, "Format"), (Role::RadioGroup, "Units"), (Role::TextInput, "Chord")]);
    h.state_mut().dialog = None;
    h.state_mut().open_preferences();
    stops(&mut h, &[(Role::RadioGroup, "Mode"), (Role::RadioGroup, "Language"), (Role::TextInput, "Scrolling"), (Role::TextInput, "Zooming")]);
    h.state_mut().preferences = None;
    h.state_mut().settings.smoothing.toggle(true);
    h.run_steps(2);
    h.get_by_label("Curvature comb settings").click();
    stops(&mut h, &[(Role::RadioGroup, "Law"), (Role::RadioGroup, "Scale"), (Role::TextInput, "Density"), (Role::TextInput, "Smoothing"), (Role::TextInput, "Smoothing, end value")]);
}

/// The sentences of views with nothing to show, painted in their middle,
/// are read by a screen reader: the Points table's, the trace's channels',
/// the weights chart's and the Mix group's. Review finding 407.
#[test]
fn the_sentence_of_an_empty_view_is_read() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.state_mut().set_report_tab(1);
    h.state_mut().set_point_kind(1);
    h.run_steps(4);
    let hint = h.state_mut().point_table(2).hint;
    assert!(read_where_painted(&h, h.ctx.content_rect(), hint), "{hint}");
    let messages = h.state().trace.drawn.messages.clone();
    assert!(!messages.is_empty());
    for message in messages {
        assert!(read_where_painted(&h, h.ctx.content_rect(), &message), "{message}");
    }
    let (mut h, keys) = three_airfoils();
    h.state_mut().set_mode(Mode::Mixing);
    h.state_mut().choose_airfoil(keys[0]);
    h.run_steps(4);
    for id in ["mixing-needs-another", "mixing-facts-none"] {
        let text = crate::i18n::t(id);
        assert!(read_where_painted(&h, h.ctx.content_rect(), &text), "{text}");
    }
}

/// A fact of the report has its label for a screen reader, not its value
/// alone, and so have the licence and the fonts in About. Review finding 409.
#[test]
fn a_fact_of_the_report_is_read_with_its_label() {
    let mut h = small_project(1500.0, 950.0);
    let facts = h.state_mut().report_facts("Deviation").expect("the group");
    let report = h.state().regions.report.expect("the report column");
    assert!(!facts.is_empty());
    for (label, _) in facts {
        assert!(read_where_painted(&h, report, &label), "{label}");
    }
    h.state_mut().dialog = Some(crate::dialogs::Dialog::About { licence: false });
    h.run_steps(4);
    for (name, value) in [("dialogs-licence", env!("CARGO_PKG_LICENSE")), ("dialogs-fonts", crate::i18n::s("dialogs-fonts-b612"))] {
        assert_eq!(h.get_by_role_and_label(Role::Label, value).accesskit_node().label().as_deref(), Some(crate::i18n::s(name)));
    }
}

/// The border of the log's row or column with the keys is the edge grey,
/// and ink on the selected grey, where the edge grey is too near it.
/// Review finding 410.
#[test]
fn the_focus_border_stands_out_on_a_selected_row() {
    let mut h = small_project(1500.0, 950.0);
    for columns in [false, true] {
        h.state_mut().set_log_view(usize::from(columns));
        h.ctx.memory_mut(|m| m.request_focus(crate::log::table_focus()));
        h.run_steps(2);
        let next = if columns { egui::Key::ArrowRight } else { egui::Key::ArrowDown };
        key(&mut h, next, NONE);
        h.run_steps(3);
        let border = |h: &Harness<'static, App>| {
            let table = h.state().explorer.grid.table_rect;
            let of_a_row = |r: &egui::Rect| if columns { r.height() > 0.5 * table.height() } else { (r.height() - crate::theme::size::ROW_HEIGHT).abs() < 0.5 && r.width() > 0.9 * table.width() };
            let borders: Vec<egui::Color32> = crate::ui_tests::strokes(h).into_iter().filter(|(r, w, _)| *w == 1.0 && r.intersects(table) && r.width() < table.width() + 1.0 && of_a_row(r)).map(|s| s.2).collect();
            assert_eq!(borders.len(), 1, "{borders:?} columns {columns}");
            borders[0]
        };
        assert_eq!(h.state().projects.selected.len(), 1);
        assert_eq!(border(&h), h.state().palette.ink, "selected, columns {columns}");
        key(&mut h, egui::Key::Space, egui::Modifiers::COMMAND);
        h.run_steps(3);
        assert!(h.state().projects.selected.is_empty());
        assert_eq!(border(&h), h.state().palette.edge, "not selected, columns {columns}");
    }
}

/// While the trace has the keys, Enter shows the pinned point on the
/// profile, as the context menu's entry does, which says the key; without
/// a pin it does nothing. Review finding 411.
#[test]
fn enter_shows_the_pinned_point_on_the_profile() {
    let mut h = small_project(1500.0, 950.0);
    let trace = h.state().trace.drawn.id.expect("the trace");
    h.ctx.memory_mut(|m| m.request_focus(trace));
    h.run_steps(2);
    let before = h.state().main_plot.view.shown.unwrap();
    key(&mut h, egui::Key::Enter, NONE);
    h.run_steps(20);
    assert_eq!(h.state().main_plot.view.shown, Some(before), "nothing is pinned");
    key(&mut h, egui::Key::Home, NONE);
    for _ in 0..5 {
        key(&mut h, egui::Key::ArrowRight, NONE);
    }
    let pinned = h.state().probe.pinned().expect("a point");
    key(&mut h, egui::Key::Enter, NONE);
    h.run_steps(20);
    let view = &h.state().main_plot.view;
    let shown = view.shown.unwrap();
    assert!(!view.follow && shown.width() < 0.15 * before.width(), "{before:?} to {shown:?}");
    let at = h.state().stored_outline().unwrap().coordinates[pinned];
    assert!((shown.center().x - at.x).abs() < 0.1 * shown.width(), "{shown:?} about {at:?}");
    assert_eq!(h.state().probe.pinned(), Some(pinned));
    assert!(h.ctx.memory(|m| m.has_focus(trace)), "the trace keeps the keys");
    let area = h.state().trace.drawn.channels[0].2;
    crate::test_support::right_click_at(&mut h, area.center());
    let item = h.get_by_label(crate::i18n::s("plots-trace-show-on-profile")).rect();
    assert!(leaves(&h.output().shapes).iter().any(|(s, _)| matches!(s, egui::Shape::Text(t) if t.galley.text() == "Enter" && item.contains(t.pos))), "the entry says its key");
    assert!(crate::keys::matching("pinned point").iter().any(|(_, keys)| keys.iter().any(|(_, key)| *key == "Enter")));
}

/// A progress bar is read with the percentage beside it, rounded down and
/// 99 at most while the work runs, and a box that shows a bar as partly
/// checked. Review finding 415.
#[test]
fn a_bar_and_a_partly_checked_box_are_read_as_shown() {
    for (share, text) in [(0.996, "99%"), (1.0, "99%"), (0.236, "23%")] {
        let mut h = Harness::new_ui(move |ui| crate::dialogs::progress_row(ui, &crate::theme::Palette::new(false, 0), share));
        h.run_steps(2);
        assert_eq!(h.get_by_role(Role::ProgressIndicator).accesskit_node().label().as_deref(), Some(text));
        assert!(leaves(&h.output().shapes).iter().any(|(s, _)| matches!(s, egui::Shape::Text(t) if t.galley.text() == text)));
    }
    // A column's values, one left out.
    let mut h = small_project(1500.0, 950.0);
    let column = crate::runs::column_named("Control points").unwrap();
    let head = h.state().explorer.grid.sections.iter().find(|(c, _)| *c == column).unwrap().1;
    h.state_mut().explorer.grid.open_popup(column, head);
    h.run_steps(4);
    let state = |h: &Harness<'static, App>, name: &str| h.get_by_role_and_label(Role::CheckBox, name).accesskit_node().toggled();
    let all = crate::i18n::s("runlog-all-values");
    assert_eq!((state(&h, all), state(&h, "8")), (Some(Toggled::True), Some(Toggled::True)));
    h.get_by_role_and_label(Role::CheckBox, "8").click();
    h.run_steps(4);
    assert_eq!((state(&h, all), state(&h, "8")), (Some(Toggled::Mixed), Some(Toggled::False)));
}

/// Tab goes through a list that scrolls to its last control and Shift+Tab
/// back to its first, each in view: the control's place and name.
fn through(h: &mut Harness<'static, App>, modifiers: egui::Modifiers, last: impl Fn(&str) -> bool) -> Vec<String> {
    let mut names = Vec::new();
    for _ in 0..80 {
        key(h, egui::Key::Tab, modifiers);
        h.run_steps(3);
        let (id, at, shown) = focused(h).expect("a control has the keys");
        let name = spoken(h).unwrap().1;
        assert!(shown.expand(0.5).contains_rect(at), "{name:?} {id:?} at {at:?} shows {shown:?}, after {names:?}");
        names.push(name.clone());
        if last(&name) {
            return names;
        }
    }
    panic!("not reached: {names:?}");
}

/// Tab and Shift+Tab walk the whole of a column's values, of the Add
/// airfoil list and of the stored mixes, each control in view. Review
/// finding 403.
#[test]
fn tab_walks_the_whole_of_a_scrolled_list() {
    // A column's values: the runs' numbers.
    let mut h = small_project(1500.0, 950.0);
    append_runs(&mut h, 20);
    h.run_steps(3);
    let column = crate::runs::RUN_COLUMN;
    let head = h.state().explorer.grid.sections.iter().find(|(c, _)| *c == column).unwrap().1;
    h.state_mut().explorer.grid.open_popup(column, head);
    h.run_steps(4);
    let values: Vec<String> = h.state().column_values(column).into_iter().map(|v| v.text).collect();
    assert!(values.len() > 2 * crate::theme::size::POPUP_VALUES);
    let (first, last) = (values[0].clone(), values.last().unwrap().clone());
    let down = through(&mut h, NONE, |name| name == last);
    assert!(down.ends_with(&values), "{down:?}");
    let up = through(&mut h, SHIFT, |name| name == first);
    assert_eq!(up.len(), values.len() - 1, "{up:?}");

    // The airfoils to add, more than the list shows.
    let mut h = harness();
    let codes: Vec<String> = (0..crate::theme::size::ADD_LIST_ROWS + 6).map(|k| format!("24{:02}", k + 6)).collect();
    for code in &codes {
        h.state_mut().new_naca_airfoil(code, 41, true);
        h.run_steps(1);
        h.state_mut().on_fit();
        finish(&mut h);
    }
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    h.get_all_by_role_and_label(Role::Button, "Add airfoil").next().unwrap().click();
    h.run_steps(4);
    let names: Vec<String> = codes.iter().map(|c| format!("naca{c}")).collect();
    let down = through(&mut h, NONE, |name| *name == names[names.len() - 1]);
    assert!(down.ends_with(&names), "{down:?}");
    let up = through(&mut h, SHIFT, |name| *name == names[0]);
    assert_eq!(up.len(), names.len() - 1, "{up:?}");
}

/// [`tab_walks_the_whole_of_a_scrolled_list`], of the stored mixes, a menu:
/// the arrows go through it too. Review finding 403.
#[test]
fn the_keys_walk_the_whole_list_of_stored_mixes() {
    let mut h = crate::mixing_tests::three_mixed();
    {
        let app = h.state_mut();
        let file = app.projects.file.as_mut().unwrap();
        let mix = file.runs.iter().rev().find(|r| r.is_mix()).expect("the mix is stored");
        let mix = (**mix).clone();
        for _ in 0..crate::theme::size::ADD_LIST_ROWS + 6 {
            let mut run = mix.clone();
            run.number = file.next_run;
            file.next_run += 1;
            file.runs.push(std::sync::Arc::new(run));
        }
        app.projects.touch();
        app.new_mix();
        app.set_explorer_visible(false);
    }
    h.run_steps(3);
    let stored = h.state().stored_mixes();
    h.get_by_role_and_label(Role::Button, "Adjust a stored mix").click();
    h.run_steps(3);
    let of = |(run, name): &(u32, String)| format!("{name}, run {run}");
    let (first, last) = (of(&stored[0]), of(stored.last().unwrap()));
    let down = through(&mut h, NONE, |name| *name == last);
    assert!(down.ends_with(&stored.iter().map(of).collect::<Vec<_>>()), "{down:?}");
    through(&mut h, SHIFT, |name| *name == first);
}

/// In the message log a message's text is selected with the pointer and
/// copied, and the keys scroll the list. Review finding 404.
#[test]
fn a_message_is_selected_and_the_message_log_scrolls_by_the_keys() {
    use crate::messages::Kind;
    let mut h = small_project(1500.0, 950.0);
    for k in 0..60 {
        h.state_mut().messages.add(&format!("Message number {k}."), Kind::Error);
    }
    h.get_by_role_and_label(Role::Button, "Messages").click();
    h.run_steps(3);
    let current = h.state().explorer.grid.current;
    let of = |h: &Harness<'static, App>, k: usize| h.get_by_label_contains(&format!("Message number {k}.")).rect();
    let row = of(&h, 58);
    let next = of(&h, 57).top() - row.top();
    assert_eq!(next, crate::theme::size::ROW_HEIGHT, "a message of one line is a row tall");
    drag(&mut h, row.left_center() + egui::vec2(1.0, 0.0), row.right_center() - egui::vec2(1.0, 0.0));
    assert_eq!(copied(&mut h), ["Message number 58."]);
    let top = of(&h, 59).top();
    let mut place = |k| {
        key(&mut h, k, NONE);
        h.run_steps(3);
        top - of(&h, 59).top()
    };
    let row = crate::theme::size::ROW_HEIGHT;
    let line = place(egui::Key::ArrowDown);
    assert_eq!(line, row);
    let page = place(egui::Key::PageDown);
    assert!(page > 5.0 * row, "{page}");
    let end = place(egui::Key::End);
    assert!(end > 40.0 * row, "{end}");
    assert!((place(egui::Key::ArrowUp) - (end - row)).abs() < 0.5);
    assert!(place(egui::Key::PageUp) < end - 5.0 * row);
    assert_eq!(place(egui::Key::Home), 0.0);
    assert_eq!(h.state().explorer.grid.current, current, "the log behind it keeps its row");
}
