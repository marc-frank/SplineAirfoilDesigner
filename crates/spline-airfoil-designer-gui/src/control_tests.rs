//! What the shared controls of `widgets.rs` do in the real window.

use eframe::egui;
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;

use crate::app::App;
use crate::mixing::Mode;
use crate::mixing_tests::tooltips_at;
use crate::log::column_label;
use crate::runs::{column_named, XAxis};
use crate::theme::size;
use crate::test_support::{painted_text_shapes, start_held_fit, text_rect, wheel_event};
use crate::ui_tests::{click_at, double_click_at, drag, finish, harness_of, key, naca_airfoils, rects_of, three_airfoils};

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
        assert_eq!(h.get_all_by_role(Role::TextInput).filter(|n| n.value().as_deref() == Some("rms")).count(), 1, "{name}: every letter");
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

/// Enter in an axis list with nothing typed closes the list and leaves the
/// axis as it was; with a search it takes the first found; where nothing
/// matches the list says so, stays open and its search keeps the keys.
/// Review finding 125.
#[test]
fn enter_in_an_axis_list_takes_only_what_was_searched_for() {
    let mut h = charted();
    let points = column_named("Control points").unwrap();
    h.state_mut().explorer.x_axis = XAxis::Column(points);
    h.run_steps(3);
    let open = |h: &mut Harness<'static, App>| {
        let at = axis(h, "X axis").center();
        click_at(h, at.x, at.y);
        h.run_steps(3);
        assert!(egui::Popup::is_any_open(&h.ctx));
    };
    let is = |h: &Harness<'static, App>, column: usize| h.state().explorer.x_axis == XAxis::Column(column);
    open(&mut h);
    key(&mut h, egui::Key::Enter, NONE);
    h.run_steps(3);
    assert!(!egui::Popup::is_any_open(&h.ctx), "Enter closes the list");
    assert!(is(&h, points), "the axis stays");
    open(&mut h);
    let search = keys_at(&h);
    type_keys(&mut h, "zzz");
    key(&mut h, egui::Key::Enter, NONE);
    h.run_steps(3);
    assert!(h.query_by_label("No column matches").is_some(), "the list says so");
    assert!(keys_at(&h).is_some() && keys_at(&h) == search, "the search keeps the keys");
    assert!(is(&h, points));
    key(&mut h, egui::Key::Escape, NONE);
    h.run_steps(3);
    open(&mut h);
    type_keys(&mut h, "rms");
    key(&mut h, egui::Key::Enter, NONE);
    h.run_steps(3);
    assert!(!egui::Popup::is_any_open(&h.ctx));
    assert!(is(&h, column_named("RMS deviation").unwrap()), "the first found");
}

/// An open list shows the item chosen, whatever it was scrolled to before,
/// and an axis list's search field stays above the rows while they scroll.
/// Review finding 126.
#[test]
fn an_open_list_shows_the_item_chosen() {
    let mut h = charted();
    // A column far down the list.
    let groups = crate::runs::GROUPS;
    let last = *groups.last().unwrap().1.last().unwrap();
    for name in ["Control points", last, "RMS deviation"] {
        h.state_mut().explorer.x_axis = XAxis::Column(column_named(name).unwrap());
        h.run_steps(2);
        let label = column_label(column_named(name).unwrap());
        let at = axis(&h, "X axis").center();
        quick_click(&mut h, at);
        h.run_steps(1);
        let room = list(&h);
        // Under the search field, on the first frame that shows the list.
        let rows = room.with_min_y(room.top() + size::CONTROL_HEIGHT + size::CONTROL_GAP);
        assert!(in_view(&h, label, rows), "{name} in {rows:?}: {:?}", rects_of(&h, label));
        h.run_steps(1);
        let search = h.ctx.read_response(keys_at(&h).expect("the search has the keys")).unwrap().rect;
        // Scrolled away: the search stays.
        h.input_mut().events.push(egui::Event::PointerMoved(rows.center()));
        h.input_mut().events.push(wheel_event(egui::vec2(0.0, if name == last { 20.0 } else { -20.0 })));
        h.run_steps(40);
        assert_eq!(h.ctx.read_response(keys_at(&h).unwrap()).unwrap().rect, search, "{name}: the search field stays");
        assert!(!in_view(&h, label, rows), "{name}: the rows scrolled");
        key(&mut h, egui::Key::Escape, NONE);
        h.run_steps(3);
    }
}

/// The Spline list of Mixing opens on the group mixed, and Tab brings the
/// group with the keys into view. Review finding 126.
#[test]
fn the_spline_list_shows_the_group_mixed() {
    let (mut h, airfoils) = naca_airfoils(&["2412"]);
    for degree in 2..=7usize {
        for sections in [1usize, 2] {
            let s = &mut h.state_mut().settings;
            s.degree.value.set(degree);
            s.sections.value.set(sections);
            s.continuity.order = 1;
            s.control_points.value.set(12);
            h.run_steps(1);
            h.state_mut().on_fit();
            finish(&mut h);
        }
    }
    h.state_mut().set_mode(Mode::Mixing);
    assert!(h.state_mut().choose_airfoil(airfoils[0]));
    h.run_steps(3);
    let groups = h.state().mix_groups();
    assert!(groups.len() >= 10, "{}", groups.len());
    for &(group, _) in [groups.last().unwrap(), &groups[0]] {
        h.state_mut().set_mix_group(group);
        h.run_steps(3);
        let combo = h.get_by_role_and_label(Role::ComboBox, "Spline group").rect();
        quick_click(&mut h, combo.center());
        h.run_steps(1);
        let room = list(&h);
        let words = crate::mix::group_words("mixing-group", group, &[]);
        let label = format!("{words}, 1 airfoil");
        assert!(in_view(&h, &label, room), "{label:?} in {room:?}: {:?}", rects_of(&h, &label));
        if group == groups[0].0 {
            let mut reached = 0;
            // From the menu bar on, through the column to the list.
            for _ in 0..40 {
                key(&mut h, egui::Key::Tab, NONE);
                h.run_steps(2);
                let at = h.ctx.read_response(keys_at(&h).expect("the keys")).unwrap().rect;
                if rects_of(&h, &label)[0].x_range() == at.x_range() {
                    reached += 1;
                    assert!(room.contains_rect(at), "the group with the keys in view: {at:?} in {room:?}");
                }
            }
            assert!(reached == groups.len(), "Tab reaches the groups: {reached} of {}", groups.len());
        }
        key(&mut h, egui::Key::Escape, NONE);
        h.run_steps(3);
    }
}

/// A double-click in a dialog drawn over the edge of the left column is
/// the dialog's: the column keeps its width, in both modes. On the edge
/// itself it puts the default width back. Review finding 135.
#[test]
fn a_double_click_over_the_columns_edge_is_the_dialogs() {
    for mode in [Mode::Fitting, Mode::Mixing] {
        let mut h = harness_of(900.0, 700.0);
        h.run_steps(3);
        h.state_mut().set_mode(mode);
        h.run_steps(3);
        let column = |h: &Harness<'static, App>| h.state().sidebar_rect;
        let default = column(&h).width();
        let edge = column(&h).right();
        drag(&mut h, egui::pos2(edge, 350.0), egui::pos2(edge + 40.0, 350.0));
        h.run_steps(2);
        let (wide, edge) = (column(&h).width(), column(&h).right());
        assert!(wide > default + 20.0, "{mode:?}: {wide} over {default}");
        h.state_mut().on_new_naca();
        h.run_steps(4);
        let layer = h.ctx.layer_id_at(egui::pos2(edge, 350.0)).expect("a layer");
        assert_ne!(layer.order, egui::Order::Background, "{mode:?}: the dialog over the edge");
        double_click_at(&mut h, edge, 350.0);
        h.run_steps(4);
        assert_eq!(column(&h).width(), wide, "{mode:?}: the column keeps its width");
        h.state_mut().dialog = None;
        h.run_steps(4);
        double_click_at(&mut h, edge, 350.0);
        h.run_steps(4);
        assert_eq!(column(&h).width(), default, "{mode:?}: the default width");
    }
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

/// Enter in the Add airfoil list adds the first airfoil found and leaves the
/// search the keys: the list stays open for the next. Review finding 125.
#[test]
fn enter_in_the_add_airfoil_list_leaves_its_search_the_keys() {
    let (mut h, _) = three_airfoils();
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    let button = h.query_all_by_role_and_label(Role::Button, "Add airfoil").next().expect("Add airfoil").rect();
    click_at(&mut h, button.center().x, button.center().y);
    h.run_steps(3);
    let search = keys_at(&h);
    for (n, text) in [(0, "zzz"), (1, "naca")] {
        key(&mut h, egui::Key::A, egui::Modifiers::COMMAND);
        type_keys(&mut h, text);
        key(&mut h, egui::Key::Enter, NONE);
        h.run_steps(3);
        assert_eq!(h.state().mix.chosen.len(), n, "{text}");
        assert!(egui::Popup::is_any_open(&h.ctx), "{text}: the list stays");
        assert_eq!(keys_at(&h), search, "{text}: the search has the keys");
    }
}

/// The texts painted in `rect`, each with its place and colour.
fn painted(h: &Harness<'static, App>, rect: egui::Rect) -> Vec<(String, egui::Rect, egui::Color32)> {
    let color = |t: &egui::epaint::TextShape| {
        let laid_out = t.galley.job.sections.first().map(|s| s.format.color).filter(|c| *c != egui::Color32::PLACEHOLDER);
        laid_out.unwrap_or(t.fallback_color)
    };
    let mut out: Vec<_> = painted_text_shapes(h).map(|t| (t.galley.text().to_string(), text_rect(t), color(t))).collect();
    out.retain(|(text, at, _)| !text.is_empty() && rect.contains(at.center()));
    out
}

/// While a fit runs, a setting it uses keeps its value in pencil, and one
/// its own rule had switched off before stays in the disabled grey: the
/// knot spacing of a fit with uniform knots. Review finding 374.
#[test]
fn a_setting_the_running_fit_does_not_use_stays_dim() {
    let (mut h, _) = naca_airfoils(&["2412"]);
    h.state_mut().settings.tolerance_goal = false;
    start_held_fit(&mut h);
    let p = h.state().palette.clone();
    let colours = |h: &Harness<'static, App>, label: &str| painted(h, control(h, label)).into_iter().map(|t| t.2).collect::<Vec<_>>();
    assert_eq!(colours(&h, "Degree"), [p.pencil], "the degree is what is fitted with");
    assert_eq!(colours(&h, "Knot spacing"), [p.disabled], "the knot spacing is not");
    h.state_mut().cancel_now();
    finish(&mut h);
}

/// The tolerance Auto sets is a value a screen reader says with its row's
/// name, and that is selected with the pointer and copied; it stands in
/// pencil where a field's value stands. Review finding 376.
#[test]
fn the_automatic_tolerance_is_selected_and_copied() {
    let (mut h, _) = naca_airfoils(&["2412"]);
    {
        let s = &mut h.state_mut().settings;
        (s.tolerance_goal, s.auto_tolerance) = (true, true);
    }
    h.run_steps(3);
    let value = spline_airfoil_designer::formatting::number(h.state().settings.tolerance, ".3g");
    let row = control(&h, "Max deviation");
    let (text, at, colour) = painted(&h, row).pop().expect("the value");
    assert_eq!((text.as_str(), colour, at.left().round()), (value.as_str(), h.state().palette.pencil, (row.left() + size::CELL_PADDING).round()));
    let named = h.query_all_by_label(&value).any(|n| n.accesskit_node().data().label() == Some("Max deviation"));
    assert!(named, "the value by its row's name");
    // One tooltip, on the value as beside it, also while it is not available.
    for goal in [true, false] {
        h.state_mut().settings.tolerance_goal = goal;
        h.run_steps(3);
        let (on, beside) = (tooltips_at(&mut h, at.center()), tooltips_at(&mut h, egui::pos2(row.right() - 10.0, row.center().y)));
        assert_eq!((on.len(), &on), (1, &beside), "goal {goal}");
    }
    h.state_mut().settings.tolerance_goal = true;
    h.run_steps(3);
    let middle = at.center().y;
    drag(&mut h, egui::pos2(at.left() + 0.5, middle), egui::pos2(at.right() + 4.0, middle));
    h.input_mut().events.push(egui::Event::Copy);
    h.step();
    let copied = h.output().platform_output.commands.iter().any(|c| matches!(c, egui::OutputCommand::CopyText(t) if *t == value));
    assert!(copied, "{:?}", h.output().platform_output.commands);
}

/// The items of an ordinary dropdown's list and of a searchable one's are
/// 26 tall with nothing between them, their texts as far in, a check
/// before the current one and no fill. Review finding 377.
#[test]
fn every_dropdowns_list_looks_the_same() {
    let mut h = charted();
    // Where the names of the log's views do not fit, a dropdown has them.
    h.set_size(egui::vec2(911.0, 700.0));
    h.run_steps(4);
    let mut looks = Vec::new();
    for (name, items) in [("Log view", ["Rows", "Columns", "Chart"]), ("X axis", ["Degree", "Sections", "Control points"])] {
        let at = axis(&h, name).center();
        click_at(&mut h, at.x, at.y);
        h.run_steps(3);
        let place = list(&h);
        let rows: Vec<egui::Rect> = h
            .query_all_by_role(Role::Button)
            .filter(|n| place.contains_rect(n.rect()) && n.accesskit_node().label().is_some_and(|l| items.contains(&l.as_str()) || name == "Log view"))
            .map(|n| n.rect())
            .collect();
        assert!(rows.len() >= 3, "{name}: {rows:?}");
        let texts: Vec<f32> = rows.iter().map(|r| painted(&h, *r).last().expect("its text").1.left() - r.left()).collect();
        let fills = crate::ui_tests::fills(&h).into_iter().filter(|(r, c)| rows.contains(r) && *c == h.state().palette.selected).count();
        looks.push((rows.iter().map(|r| r.height()).collect::<Vec<_>>()[..3].to_vec(), texts[0].round(), fills));
        if name == "Log view" {
            assert!(rows.windows(2).all(|w| (w[1].top() - w[0].top() - size::CONTROL_HEIGHT).abs() < 0.1), "{rows:?}");
        }
        crate::ui_tests::shot(&mut h, &format!("list_{}", name.replace(' ', "_")));
        key(&mut h, egui::Key::Escape, NONE);
        h.run_steps(2);
    }
    assert_eq!(looks[0], looks[1], "row heights, where a text begins, filled rows");
    // A click still chooses and closes the list.
    let at = axis(&h, "Log view").center();
    click_at(&mut h, at.x, at.y);
    h.run_steps(3);
    let row = rects_of(&h, "Rows").into_iter().find(|r| list(&h).contains_rect(*r)).expect("Rows in the list").center();
    click_at(&mut h, row.x, row.y);
    h.run_steps(3);
    assert!(!egui::Popup::is_any_open(&h.ctx));
    assert!(!h.state().explorer.chart && !h.state().explorer.grid.columns_view, "the rows");
}

/// The longest item of a dropdown keeps a gap before the chevron when it
/// is the one shown. Review finding 389.
#[test]
fn a_dropdowns_longest_item_keeps_off_its_chevron() {
    let mut h = charted();
    h.set_size(egui::vec2(911.0, 700.0));
    h.run_steps(4);
    h.state_mut().set_log_view(1);
    h.run_steps(4);
    let combo = axis(&h, "Log view");
    let (text, at, _) = painted(&h, combo).pop().expect("its value");
    assert!(!text.ends_with('…'), "{text}");
    let chevron = combo.right() - size::CELL_PADDING - size::GLYPH;
    assert!(at.right() + size::CONTROL_GAP <= chevron + 0.5, "{text} ends at {} before the chevron at {chevron}", at.right());
}

/// The recent files of the empty window say the end of their folders,
/// which tells files of one name apart, cut from the left at a separator.
/// Review finding 370.
#[test]
fn recent_files_say_the_end_of_their_folders() {
    let mut h = harness_of(1000.0, 700.0);
    let deep = "C:/Users/pilot/Documents/Projects/Gliders and models/Drawings of 2026/Measured sections/Library";
    let files: Vec<String> = ["uiuc", "selig"].iter().map(|f| format!("{deep}/{f}/naca2412.dat")).collect();
    h.state_mut().store.set_recent_files(&files);
    h.run_steps(3);
    let said: Vec<String> = painted(&h, h.ctx.content_rect()).into_iter().map(|t| t.0).filter(|t| t.starts_with('…')).collect();
    assert_eq!(said.len(), 2, "{said:?}");
    for (said, folder) in said.iter().zip(["uiuc", "selig"]) {
        assert!(said.starts_with("…/") && said.ends_with(&format!("/Library/{folder}")), "{said}");
    }
}

/// Every piece of a section's line in the junction chain is long enough to
/// show its side's colour, or the numbers give up their gaps. Review
/// finding 371.
#[test]
fn the_junction_chains_lines_stay_lines() {
    let (mut h, _) = naca_airfoils(&["2412"]);
    for (sections, numbered) in [(2, true), (3, true), (4, false)] {
        h.state_mut().settings.sections.value.set(sections);
        h.run_steps(4);
        let chain = control(&h, "Per junction");
        let lines: Vec<f32> = h
            .output()
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::LineSegment { points: [a, b], .. } if a.y == b.y && chain.contains(*a) && chain.contains(*b) => Some(b.x - a.x),
                _ => None,
            })
            .collect();
        assert!(!lines.is_empty() && lines.iter().all(|l| *l >= 6.0), "{sections} sections: {lines:?}");
        assert_eq!(painted(&h, chain).iter().any(|t| t.0 == "1"), numbered, "{sections} sections: their numbers");
        crate::ui_tests::shot(&mut h, &format!("chain_{sections}"));
    }
}

/// Cancel, while a fit runs, is `selected` under the pointer and `rule`
/// pressed, as a filter's token on the same ground. Review finding 393.
#[test]
fn cancel_answers_the_pointer_as_a_token_does() {
    let p = crate::theme::Palette::new(false, 0);
    let ground = p.clone();
    let setup = |ctx: &egui::Context| {
        crate::fonts::install(ctx);
        crate::theme::install(ctx, 0);
    };
    let mut h = Harness::builder().with_size([240.0, 60.0]).with_theme(egui::Theme::Light).with_context_setup(setup).build_ui(move |ui| {
        crate::widgets::busy_button(ui, &p, 200.0, "", None, false);
    });
    h.run();
    let at = h.get_by_label("Cancel").rect().center();
    let fill = |h: &Harness<'_, ()>| {
        h.output().shapes.iter().filter_map(|c| match &c.shape { egui::Shape::Rect(r) if r.rect.contains(at) && r.rect.width() == 200.0 => Some(r.fill), _ => None }).next_back()
    };
    assert_eq!(fill(&h), Some(ground.raised));
    h.hover_at(at);
    h.run();
    assert_eq!(fill(&h), Some(ground.selected), "under the pointer");
    h.drag_at(at);
    h.run();
    assert_eq!(fill(&h), Some(ground.rule), "pressed");
}

/// The icon button named `name` in the bar row of the log or of the list of
/// the mixes, the lowest of that name.
fn bar_icon(h: &Harness<'static, App>, name: &str) -> egui::Rect {
    rects_of(h, name).into_iter().max_by(|a, b| a.top().total_cmp(&b.top())).unwrap_or_else(|| panic!("no {name:?}"))
}

/// The icons of the log's bar, of the list of the mixes' and of the report,
/// not available, say why in place of what they do. Review finding 847.
#[test]
fn an_icon_not_available_says_why() {
    let (mut h, _) = naca_airfoils(&["2412"]);
    h.state_mut().set_report_column(true);
    h.state_mut().set_report_tab(0);
    h.run_steps(3);
    let copy_of_report = |h: &Harness<'static, App>| rects_of(h, "Copy").into_iter().min_by(|a, b| a.top().total_cmp(&b.top())).expect("the report's Copy");
    let at = copy_of_report(&h).center();
    assert_eq!(tip_at(&mut h, at), "Fit a spline first (Ctrl+Enter)", "the report's Copy without a fit");
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().projects.selected.clear();
    h.run_steps(3);
    for (name, why) in [("Copy", "Select runs in the log first"), ("Delete", "Select runs or airfoils in the log first")] {
        let at = bar_icon(&h, name).center();
        assert_eq!(tip_at(&mut h, at), why, "{name} with nothing selected");
    }
    let run = h.state().projects.runs()[0].number;
    h.state_mut().select_run(crate::explorer::Row::Run(run));
    h.run_steps(3);
    let at = bar_icon(&h, "Delete").center();
    assert!(tip_at(&mut h, at).starts_with("Delete selected (Delete). Edit > Restore undoes this."), "available");
    h.state_mut().set_mode(crate::mixing::Mode::Mixing);
    h.run_steps(3);
    h.state_mut().mix_view.selected.clear();
    h.run_steps(3);
    let at = bar_icon(&h, "Copy").center();
    assert_eq!(tip_at(&mut h, at), "Select mixes in the list first");
    h.state_mut().set_mode(crate::mixing::Mode::Fitting);
    // A sweep of more fits than the frames the tooltips are read in: each
    // starts in a frame, so it runs on however fast a fit is.
    crate::ui_tests::sweep_counts(&mut h, 8, 90);
    h.state_mut().on_fit();
    h.run_steps(2);
    for name in ["Delete", "Load settings", "Align airfoils"] {
        let at = bar_icon(&h, name).center();
        let tip = tip_at(&mut h, at);
        assert!(h.state().fitting(), "the fit still runs");
        assert_eq!(tip, "Cancel the fit first (Esc)", "{name} while a fit runs");
    }
    let at = copy_of_report(&h).center();
    assert_eq!(tip_at(&mut h, at), "Cancel the fit first (Esc)", "the report's Copy while a fit runs");
    h.state_mut().cancel_now();
}

/// Whatever is copied, the status line says so where the clipboard took it,
/// and where it did not says why, and no button shows a check. Review
/// finding 33.
#[test]
fn a_copy_is_said_only_where_the_clipboard_took_it() {
    use crate::dialogs::{Dialog, ReadReport};
    let copied = |h: &Harness<'static, App>| h.output().platform_output.commands.iter().any(|c| matches!(c, egui::OutputCommand::CopyText(_)));
    let (mut h, _) = naca_airfoils(&["2412"]);
    h.state_mut().on_fit();
    finish(&mut h);
    let run = h.state().projects.runs()[0].number;
    h.state_mut().select_run(crate::explorer::Row::Run(run));
    let failed = "Could not copy: another program is using the clipboard";
    let ctx = h.ctx.clone();
    for refused in [true, false] {
        crate::parent::REFUSED.set(refused);
        let said = |h: &mut Harness<'static, App>, words: &str| {
            let status = std::mem::take(&mut h.state_mut().status);
            assert_eq!(status, if refused { failed } else { words }, "refused: {refused}");
        };
        // A mistake of a file being loaded, Ctrl+C.
        let mut points: Vec<String> = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("2412", true).unwrap().points(41).iter().map(|q| format!("{:.6} {:.6}", q.x, q.y)).collect();
        points.insert(8, points[8].clone());
        let parsed = spline_airfoil_designer::io::parse_airfoil_text(&format!("made up\n{}\n", points.join("\n")), Some("made_up")).unwrap();
        let mut report = ReadReport::new(parsed, "made_up", "made_up", "made_up", "", crate::actions::Origin::Loaded);
        report.toggle_selected(0);
        h.state_mut().dialog = Some(Dialog::ReadReport(report));
        h.run_steps(3);
        h.input_mut().events.push(egui::Event::Copy);
        h.step();
        assert_eq!(copied(&h), !refused);
        said(&mut h, "Copied the mistake");
        // About's version, and the page of the source.
        h.state_mut().dialog = Some(Dialog::about());
        h.run_steps(4);
        let name = spline_airfoil_designer::VERSION;
        let line = h.query_all_by_label_contains(name).map(|n| n.rect()).find(|r| r.height() < 20.0 && r.top() > 100.0).expect("the version line");
        let at = rects_of(&h, "Copy").into_iter().find(|r| (r.center().y - line.center().y).abs() < 2.0).expect("the version's Copy").center();
        click_at(&mut h, at.x, at.y);
        h.run_steps(1);
        said(&mut h, "Copied the version");
        h.state_mut().status.clear();
        let link = crate::dialogs::SOURCE.trim_start_matches("https://");
        h.get_by_label(link).click();
        h.run_steps(2);
        let page = if refused { format!("The page did not open: access denied. Its address is {}.", crate::dialogs::SOURCE) } else { String::new() };
        assert_eq!(h.state().status, page);
        h.state_mut().dialog = None;
        h.run_steps(2);
        assert_eq!(h.state_mut().copy_report(&ctx), !refused);
        said(&mut h, "Copied the report");
        for (kind, words) in [(1, "Copied 81 points"), (2, "Copied 20 control points")] {
            let table = h.state_mut().point_table(kind);
            assert_eq!(h.state_mut().copy_points(&ctx, &table), !refused);
            said(&mut h, words);
        }
        let table = h.state_mut().table();
        assert_eq!(h.state_mut().copy_selected_runs(&ctx, &table), !refused);
        said(&mut h, "Copied 1 run");
        // The message log's icon.
        h.state_mut().messages.set_open(true);
        h.run_steps(3);
        let at = rects_of(&h, "Copy").into_iter().chain(rects_of(&h, "Copied")).max_by(|a, b| a.top().total_cmp(&b.top())).expect("the log of messages' Copy").center();
        click_at(&mut h, at.x, at.y);
        h.run_steps(2);
        said(&mut h, "Copied the messages");
        h.state_mut().messages.set_open(false);
    }
}

/// In the message log a message's time and its first line stand on one
/// baseline. Review finding 384.
#[test]
fn a_messages_time_stands_on_its_line() {
    let mut h = crate::ui_tests::harness();
    for text in ["The first message", "The second message"] {
        h.state_mut().set_status(text);
    }
    h.state_mut().messages.set_open(true);
    h.run_steps(4);
    let texts: Vec<_> = painted_text_shapes(&h).map(|t| (t.galley.text().to_string(), text_rect(t))).collect();
    let time = |s: &str| s.len() >= 4 && s.contains(':') && s.chars().all(|c| c.is_ascii_digit() || c == ':');
    let times: Vec<_> = texts.iter().filter(|t| time(&t.0)).collect();
    assert_eq!(times.len(), 2, "{texts:?}");
    for text in ["The first message", "The second message"] {
        // Not the status line's.
        let line = texts.iter().filter(|t| t.0 == text).min_by(|a, b| a.1.top().total_cmp(&b.1.top())).expect("the message").1;
        assert!(times.iter().any(|t| t.1.top() == line.top()), "{text:?} at {line:?}, the times at {times:?}");
    }
}
