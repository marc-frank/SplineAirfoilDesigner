//! What the shared controls of `widgets.rs` do in the real window.

use eframe::egui;
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;

use crate::app::App;
use crate::mixing::Mode;
use crate::mixing_tests::tooltips_at;
use crate::runs::column_named;
use crate::theme::size;
use crate::ui_tests::{click_at, finish, harness_of, key, naca_airfoils, rects_of, three_airfoils};

const NONE: egui::Modifiers = egui::Modifiers::NONE;

/// The tooltips at `at`, their texts together.
fn tip_at(h: &mut Harness<'static, App>, at: egui::Pos2) -> String {
    tooltips_at(h, at).join("\n")
}

/// Where the control of the settings row `label` is.
fn control(h: &Harness<'static, App>, label: &str) -> egui::Rect {
    h.state().settings_rows.iter().find(|(l, _)| l == label).map(|(_, r)| r.control).unwrap_or_else(|| panic!("no settings row {label:?}"))
}

/// What has the keys.
fn keys_at(h: &Harness<'static, App>) -> Option<egui::Id> {
    h.ctx.memory(|m| m.focused())
}

/// Types the letters of `text` as a keyboard does: each its key and its
/// text.
fn type_keys(h: &mut Harness<'static, App>, text: &str) {
    for c in text.chars() {
        let k = egui::Key::from_name(&c.to_uppercase().to_string()).expect("a letter's key");
        h.input_mut().events.push(egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: NONE });
        h.input_mut().events.push(egui::Event::Text(c.to_string()));
        h.input_mut().events.push(egui::Event::Key { key: k, physical_key: None, pressed: false, repeat: false, modifiers: NONE });
        h.run_steps(1);
    }
    h.run_steps(2);
}

/// A click without a frame more than its press and release take.
fn quick_click(h: &mut Harness<'static, App>, pos: egui::Pos2) {
    h.input_mut().events.push(egui::Event::PointerMoved(pos));
    h.run_steps(1);
    for pressed in [true, false] {
        h.input_mut().events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: NONE });
        h.run_steps(1);
    }
}

/// naca2412 fitted with 8 and 10 control points, the log in Chart view.
fn charted() -> Harness<'static, App> {
    let (mut h, _) = naca_airfoils(&["2412"]);
    for n in [8usize, 10] {
        h.state_mut().settings.control_points.value.set(n);
        h.run_steps(2);
        h.state_mut().on_fit();
        finish(&mut h);
    }
    h.state_mut().set_log_view(2);
    h.run_steps(4);
    h
}

/// The axis dropdown `name` of the runs chart.
fn axis(h: &Harness<'static, App>, name: &str) -> egui::Rect {
    h.get_by_role_and_label(Role::ComboBox, name).rect()
}

/// The list open on top.
fn list(h: &Harness<'static, App>) -> egui::Rect {
    assert!(egui::Popup::is_any_open(&h.ctx), "a list is open");
    h.ctx.memory(|m| m.areas().top_layer_id(egui::Order::Foreground).and_then(|l| m.area_rect(l.id))).expect("the list")
}

/// Whether the button `label` stands whole in `room`.
fn in_view(h: &Harness<'static, App>, label: &str, room: egui::Rect) -> bool {
    rects_of(h, label).into_iter().any(|r| room.contains_rect(r))
}

/// A control that is not available says why where the pointer is, on the
/// control as over its label; a legend swatch without its name says it.
/// Review finding 89.
#[test]
fn a_control_not_available_says_why_on_the_control() {
    let (mut h, _) = naca_airfoils(&["2412"]);
    let only = "Available only when Goal is set to Tolerance";
    h.state_mut().settings.tolerance_goal = false;
    h.run_steps(3);
    let auto = |h: &Harness<'static, App>| rects_of(h, "Auto").into_iter().find(|r| h.state().sidebar_rect.contains_rect(*r)).expect("Auto");
    let at = auto(&h).center();
    assert_eq!(tip_at(&mut h, at), only, "Auto");
    h.state_mut().settings.auto_tolerance = false;
    h.run_steps(3);
    let at = control(&h, "Max deviation").center();
    assert_eq!(tip_at(&mut h, at), only, "the tolerance");
    h.state_mut().settings.sections.value.set(1);
    h.run_steps(3);
    let at = rects_of(&h, "Optimize positions")[0].center();
    assert_eq!(tip_at(&mut h, at), "A single section has no junctions", "Optimize positions");
    let at = control(&h, "Knot spacing").center();
    let (label, field) = {
        let row = h.state().settings_rows.iter().find(|(l, _)| l == "Knot spacing").unwrap().1;
        (row.label.center(), at)
    };
    let why = tip_at(&mut h, label);
    assert!(!why.is_empty());
    assert_eq!(tip_at(&mut h, field), why, "Knot spacing");
    // A sweep toggle keeps its name and says its reason alone.
    h.state_mut().settings.tolerance_goal = true;
    h.run_steps(3);
    let slot = h.state().settings_rows.iter().find(|(l, _)| l == "Start count").unwrap().1.slot;
    let tip = tip_at(&mut h, slot.center());
    assert!(!tip.is_empty() && !tip.contains("Sweep a range of values"), "{tip}");
    assert!(h.query_all_by_label("Sweep a range of values: one fit per value, or per combination with the other swept settings").count() >= 4, "every toggle by its name");
    // A button of a popover.
    h.state_mut().settings.sections.value.set(2);
    h.run_steps(3);
    h.get_by_label("Junction at the nose").click();
    h.run_steps(3);
    let same = h.get_by_role_and_label(Role::Button, "Same as Continuity (C3)");
    assert!(same.accesskit_node().is_disabled());
    let at = same.rect().center();
    assert_eq!(tip_at(&mut h, at), crate::i18n::t("chain-same-as-continuity-tip"), "Same as Continuity");
    egui::Popup::close_all(&h.ctx);
    h.run_steps(3);
    // A dialog's button.
    h.state_mut().store.set_string("naca_code", "24");
    h.state_mut().on_new_naca();
    h.run_steps(4);
    let create = h.get_by_role_and_label(Role::Button, "Create NACA airfoil").rect();
    assert!(!tip_at(&mut h, create.center()).is_empty(), "Create says why");
}

/// Without a fit the legend's toggles are grey; where they are swatches
/// alone their tooltip still names them. Review finding 89.
#[test]
fn a_grey_legend_swatch_names_itself() {
    let mut h = harness_of(880.0, 700.0);
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    let swatch = h.get_by_role_and_label(Role::Button, "Curvature comb").rect();
    assert!(swatch.width() < 50.0, "a swatch alone: {swatch:?}");
    let tip = tip_at(&mut h, swatch.center());
    assert!(tip.starts_with("Curvature comb"), "{tip:?}");
}

/// A locked weight says why it cannot be typed. Review finding 89.
#[test]
fn a_locked_weight_says_why() {
    let (mut h, airfoils) = three_airfoils();
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().set_mode(Mode::Mixing);
    for airfoil in airfoils {
        assert!(h.state_mut().choose_airfoil(airfoil));
    }
    h.run_steps(3);
    h.get_by_label("Lock the weight of naca2412").click();
    h.run_steps(3);
    assert!(h.state().mix.chosen[0].locked);
    let at = rects_of(&h, "Weight of naca2412")[0].center();
    let tip = tip_at(&mut h, at);
    assert_eq!(tip, crate::i18n::t("mixing-weight-locked"));
}

/// What is typed right after a click on an axis of the runs chart is the
/// list's search: no letter is a shortcut of the log. Review finding 90.
#[test]
fn an_axis_list_takes_the_letters_typed_as_it_opens() {
    let mut h = charted();
    for name in ["Y axis", "X axis"] {
        let at = axis(&h, name).center();
        quick_click(&mut h, at);
        type_keys(&mut h, "rms");
        assert!(h.state().explorer.chart, "{name}: the chart stays");
        let list = list(&h);
        assert!(in_view(&h, "RMS deviation", list), "{name}: found");
        assert!(!in_view(&h, "Control points", list), "{name}: the search holds what was typed");
        key(&mut h, egui::Key::Escape, NONE);
        h.run_steps(3);
        assert!(!egui::Popup::is_any_open(&h.ctx));
    }
}

/// A click on a field's × empties the field and leaves it the keys: the
/// log's filter, an axis list's search and the condition of a column's
/// popup. Review finding 124.
#[test]
fn a_field_emptied_by_its_cross_keeps_the_keys() {
    let mut h = charted();
    let cross = |field: egui::Rect| egui::pos2(field.right() + 10.0, field.center().y);
    let field_of_keys = |h: &Harness<'static, App>| h.ctx.read_response(keys_at(h).expect("a field has the keys")).unwrap().rect;
    // The log's filter.
    key(&mut h, egui::Key::F, egui::Modifiers::COMMAND);
    h.run_steps(2);
    let filter = keys_at(&h);
    type_keys(&mut h, "naca");
    assert_eq!(h.state().explorer.grid.filters.text, "naca");
    let at = cross(field_of_keys(&h));
    click_at(&mut h, at.x, at.y);
    assert_eq!(h.state().explorer.grid.filters.text, "");
    assert_eq!(keys_at(&h), filter, "the filter has the keys");
    type_keys(&mut h, "z");
    assert_eq!(h.state().explorer.grid.filters.text, "z", "typed into it");
    // An axis' search.
    let at = axis(&h, "Y axis").center();
    click_at(&mut h, at.x, at.y);
    h.run_steps(2);
    let search = keys_at(&h);
    type_keys(&mut h, "rms");
    let at = cross(field_of_keys(&h));
    click_at(&mut h, at.x, at.y);
    assert_eq!(keys_at(&h), search, "the search has the keys");
    type_keys(&mut h, "zzz");
    assert!(h.query_by_label("No column matches").is_some(), "typed into it");
    key(&mut h, egui::Key::Escape, NONE);
    h.run_steps(3);
    // A column's condition.
    h.state_mut().set_log_view(0);
    h.state_mut().explorer.grid.filters.clear();
    h.run_steps(3);
    let log = h.state().regions.log.unwrap();
    h.state_mut().explorer.grid.open_popup(column_named("Degree").unwrap(), egui::Rect::from_min_size(log.min + egui::vec2(200.0, 40.0), egui::vec2(116.0, 25.0)));
    h.run_steps(4);
    let condition = keys_at(&h);
    type_keys(&mut h, "x");
    let at = cross(field_of_keys(&h));
    click_at(&mut h, at.x, at.y);
    assert_eq!(keys_at(&h), condition, "the condition has the keys");
}

/// A click on the × leaves the filter the keys also while Keyboard shortcuts
/// is open, drawn inside the main window as in the browser. Review finding
/// 124.
#[test]
fn a_field_emptied_by_its_cross_keeps_the_keys_beside_a_window() {
    let mut h = charted();
    key(&mut h, egui::Key::F1, NONE);
    h.run_steps(4);
    assert!(h.state().shortcuts.is_some());
    let filter = h.state().explorer.grid.filter_id.expect("the filter");
    let field = h.ctx.read_response(filter).unwrap().rect;
    // Beside the window, which stands over its middle.
    click_at(&mut h, field.left() + 10.0, field.center().y);
    assert_eq!(keys_at(&h), Some(filter));
    type_keys(&mut h, "naca");
    let field = h.ctx.read_response(filter).unwrap().rect;
    click_at(&mut h, field.right() + 10.0, field.center().y);
    assert_eq!(h.state().explorer.grid.filters.text, "");
    assert_eq!(keys_at(&h), Some(filter), "the filter has the keys");
}

/// With the pointer on a field's ×, the field's border is the edge grey all
/// round, as with the pointer on its text. Review finding 124.
#[test]
fn a_fields_cross_is_part_of_the_field_under_the_pointer() {
    let mut h = charted();
    h.state_mut().explorer.grid.filters.text = "naca".into();
    h.run_steps(3);
    let field = rects_of(&h, "Filter runs").into_iter().chain(h.state().explorer.grid.filter_id.and_then(|id| h.ctx.read_response(id)).map(|r| r.rect)).last().unwrap();
    let edge = h.state().palette.edge;
    let framed = |h: &Harness<'static, App>| {
        crate::ui_tests::strokes(h).into_iter().any(|(r, w, c)| w == 1.0 && c == edge && (r.left() - field.left()).abs() < 0.5 && (r.height() - size::CONTROL_HEIGHT).abs() < 0.5)
    };
    assert!(!framed(&h), "at rest");
    for at in [field.center(), egui::pos2(field.right() + 10.0, field.center().y)] {
        h.input_mut().events.push(egui::Event::PointerMoved(at));
        h.run_steps(3);
        assert!(framed(&h), "the pointer at {at:?} of {field:?}");
    }
}
