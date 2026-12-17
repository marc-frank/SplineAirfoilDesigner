//! The Mixing view, driven headlessly as a user would (specification
//! 19.25): switching modes, choosing airfoils through the Add airfoil
//! list, the chart's drag, the notice of airfoils without a fit of the
//! group, Add to project, the Logbook's rules of the view; a stored mix
//! saved, reopened, adjusted and updated in place; Mix selected airfoils;
//! the exports of the mix; undo and redo of the mix.

use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use eframe::egui;

use crate::app::App;
use crate::explorer::Row;
use crate::mixing::{KeepMix, Mode};
use crate::ui_tests::{drag, finish, harness, key, naca_airfoils, rects_of, shot, three_airfoils};

/// The sum of the weights mixed.
fn mixed_sum(app: &App) -> f64 {
    app.mix_weights().iter().map(|m| m.2).sum()
}

/// Where the node named `label` is.
fn rect_of(h: &Harness<'static, App>, label: &str) -> egui::Rect {
    rects_of(h, label).into_iter().next().unwrap_or_else(|| panic!("no {label:?}"))
}

/// [`three_airfoils`] with 4415 fitted too, in Mixing, all three chosen.
fn three_mixed() -> Harness<'static, App> {
    let (mut h, keys) = three_airfoils();
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().set_mode(Mode::Mixing);
    for key in keys {
        assert!(h.state_mut().choose_airfoil(key));
    }
    h.run_steps(3);
    h
}

/// The tabs in the left column's head, Ctrl+1 and Ctrl+2 and View's
/// items switch the mode; it is kept between sessions. In Mixing the
/// settings column gives way to the mix column, the fitting body to the
/// mix's sheet, and Ctrl+Enter fits nothing.
#[test]
fn switching_modes() {
    let mut h = harness();
    h.run_steps(3);
    assert_eq!(h.state().mode, Mode::Fitting);
    h.get_by_role_and_label(Role::Tab, "Mixing").click();
    h.run_steps(3);
    assert_eq!(h.state().mode, Mode::Mixing);
    assert_eq!(h.state().store.string("panels/mode", ""), "mixing");
    assert!(h.state().mix.column_rect.is_some() && h.state().sidebar_rect == egui::Rect::NOTHING);
    assert!(h.query_by_label("Add airfoils to mix").is_some(), "the invitation");
    assert!(h.query_all_by_label("No project yet: open the airfoils to mix first (Ctrl+O)").count() > 0, "why Add airfoil is not available");
    shot(&mut h, "mixing_empty");
    key(&mut h, egui::Key::Num1, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(h.state().mode, Mode::Fitting);
    assert!(h.state().sidebar_rect.width() > 0.0 && h.state().mix.column_rect.is_none());
    key(&mut h, egui::Key::Num2, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(h.state().mode, Mode::Mixing);
    // In Mixing, Ctrl+Enter does not fit the airfoil on screen.
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(2);
    key(&mut h, egui::Key::Enter, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert!(!h.state().fitting() && h.state().projects.runs().is_empty());
    // View > Fitting, checked by the mode.
    h.get_by_label("View").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Fitting").click();
    h.run_steps(2);
    assert_eq!(h.state().mode, Mode::Fitting);
}

/// A session that starts in Mixing knows where its body is: the drop
/// overlay frames it and View > Report column knows the column would fit,
/// also after the window is resized there.
#[test]
fn the_body_is_known_in_mixing() {
    let mut h = harness();
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    let regions = h.state().regions;
    assert!(regions.body.is_positive() && regions.sheet.is_positive() && regions.body.contains_rect(regions.sheet), "{regions:?}");
    // The sheet over the table, as Fitting's over the log.
    assert!(regions.log.is_some_and(|log| log.is_positive() && log.top() >= regions.sheet.bottom()), "{regions:?}");
    let column = h.state().mix.column_rect.unwrap();
    assert!((regions.body.left() - column.right()).abs() < 1.0, "the body beside the mix column: {regions:?} {column:?}");
    assert!(regions.column_fits, "the report column fits at 1500 wide, as in Fitting");
    h.set_size(egui::vec2(1100.0, 700.0));
    h.run_steps(3);
    assert!(h.state().regions.body.width() < regions.body.width() && h.state().regions.body.height() < regions.body.height());
}

/// Add airfoil opens the project's airfoils with a search; one is added
/// with a click, the list staying open; one without a fit of the group
/// is listed, not available, and says why.
#[test]
fn choosing_airfoils_through_the_add_list() {
    let (mut h, keys) = three_airfoils();
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    let group = h.state().mix_group().expect("a group of fits");
    assert_eq!(h.state().mix_groups(), vec![(group, 2)], "2412 and 0012 have fits of one group");
    assert!(h.query_by_label("Add airfoils to mix").is_some());
    // The invitation's button and the table's both open the list.
    assert_eq!(h.query_all_by_role_and_label(Role::Button, "Add airfoil").count(), 2);
    h.query_all_by_role_and_label(Role::Button, "Add airfoil").next().unwrap().click();
    h.run_steps(3);
    assert!(h.query_by_role_and_label(Role::Button, "naca0012").is_some(), "the list is open");
    // The search has the keys: it narrows the list to 0012.
    h.input_mut().events.push(egui::Event::Text("0012".into()));
    h.run_steps(3);
    assert_eq!(h.state().mix.search, "0012", "the search has the keys");
    assert!(h.query_by_role_and_label(Role::Button, "naca2412").is_none(), "filtered out");
    shot(&mut h, "mixing_add_list");
    h.get_by_role_and_label(Role::Button, "naca0012").click();
    h.run_steps(3);
    assert_eq!(h.state().mix.chosen.len(), 1);
    assert_eq!(h.state().mix.chosen[0].airfoil, keys[1]);
    // No chart (a note is painted in its place), and the weight field,
    // named by its airfoil, says why it takes no weight.
    assert!(h.query_by_label_contains("on the chart").is_none(), "no chart's handles");
    let field = h.get_by_role_and_label(Role::TextInput, "Weight of naca0012");
    assert_eq!(field.accesskit_node().description().as_deref(), Some("A mix needs two airfoils: add another"));
    // The list is still open; cleared, it lists all three.
    h.state_mut().mix.search.clear();
    h.run_steps(3);
    let unfitted = h.get_by_role_and_label(Role::Button, "naca4415");
    assert!(unfitted.accesskit_node().is_disabled(), "4415 has no fit of the group");
    assert!(h.get_by_role_and_label(Role::Button, "naca0012").accesskit_node().is_disabled(), "0012 is chosen");
    h.get_by_role_and_label(Role::Button, "naca2412").click();
    h.run_steps(3);
    let app = h.state();
    assert_eq!(app.mix.chosen.iter().map(|c| c.airfoil).collect::<Vec<_>>(), [keys[1], keys[0]]);
    assert_eq!(app.mix.chosen.iter().map(|c| c.weight).collect::<Vec<_>>(), [0.5, 0.5]);
    // The newest fit of 2412 (12 control points) is the one mixed.
    let newest = app.projects.runs().iter().filter(|r| r.airfoil == keys[0]).max_by_key(|r| r.number).unwrap().number;
    assert_eq!(app.mix_fit(1), Some(newest));
    assert_eq!(app.mix_state_line(), format!("2 airfoils, degree {}, {} sections", group.degree, group.sections));
    // Esc closes the list.
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(h.query_by_role_and_label(Role::Button, "naca4415").is_none());
}

/// Dragging a spoke's handle changes the weights, which keep a sum of 1,
/// and the mix's curve with them; the drag is one gesture.
#[test]
fn dragging_the_chart_changes_the_mix() {
    let mut h = three_mixed();
    let before: Vec<f64> = h.state().mix.chosen.iter().map(|c| c.weight).collect();
    let curve = h.state().mix.plot.sampled().to_vec();
    assert!(!curve.is_empty());
    let handle = rect_of(&h, "Weight of naca2412 on the chart");
    // Spoke 0 points up: dragged up, its weight grows.
    drag(&mut h, handle.center(), handle.center() - egui::vec2(0.0, 40.0));
    h.run_steps(3);
    let after: Vec<f64> = h.state().mix.chosen.iter().map(|c| c.weight).collect();
    assert!(after[0] > before[0] + 0.05, "{before:?} {after:?}");
    assert!((mixed_sum(h.state()) - 1.0).abs() < 1e-12, "{after:?}");
    assert_ne!(h.state().mix.plot.sampled(), curve.as_slice(), "the curve follows");
    // A typed weight: the unlocked others make room.
    assert!(h.state_mut().set_mix_weight(1, 0.25));
    assert_eq!(h.state().mix.chosen[1].weight, 0.25);
    assert!((mixed_sum(h.state()) - 1.0).abs() < 1e-12);
    // Locked, a weight stays while the others change; a third lock is
    // refused.
    assert!(h.state_mut().set_mix_locked(1, true));
    assert!(!h.state_mut().set_mix_locked(0, true));
    h.run_steps(2);
    assert!(h.get_by_role_and_label(Role::Button, "Lock the weight of naca2412").accesskit_node().is_disabled());
    assert!(h.state_mut().equal_mix_weights());
    assert_eq!(h.state().mix.chosen[1].weight, 0.25);
    assert!((h.state().mix.chosen[0].weight - 0.375).abs() < 1e-12);
    h.run_steps(2);
    assert_eq!(h.state().equal_why_not().as_deref(), Some("The unlocked weights are equal already"));
}

/// Chosen airfoils without a fit of the group are listed dimmed, left out
/// of the mix, and a notice names them; Remove them takes them out.
#[test]
fn the_missing_fit_notice_and_remove_them() {
    let (mut h, keys) = three_airfoils();
    h.state_mut().set_mode(Mode::Mixing);
    for &key in &keys {
        h.state_mut().choose_airfoil(key);
    }
    h.run_steps(3);
    let g = h.state().mix_group().unwrap();
    let said = format!("1 of 3 airfoils has no fit with degree {} and {} sections: naca4415", g.degree, g.sections);
    assert!(h.query_by_label_contains(&said).is_some(), "the notice");
    assert_eq!(h.state().mix_active().len(), 2, "4415 is left out");
    assert!((mixed_sum(h.state()) - 1.0).abs() < 1e-12);
    shot(&mut h, "mixing_notice");
    h.get_by_role_and_label(Role::Button, "Remove them").click();
    h.run_steps(3);
    assert!(h.query_by_label_contains(&said).is_none());
    assert_eq!(h.state().mix.chosen.iter().map(|c| c.airfoil).collect::<Vec<_>>(), [keys[0], keys[1]]);
    // An airfoil removed from the project leaves the mix; a fit deleted
    // gives way to the airfoil's newest of the group.
    let runs: Vec<u32> = h.state().projects.runs().iter().filter(|r| r.airfoil == keys[0]).map(|r| r.number).collect();
    h.state_mut().set_mix_run(0, Some(runs[0]));
    assert_eq!(h.state().mix_fit(0), Some(runs[0]));
    h.state_mut().select_run(crate::explorer::Row::Run(runs[0]));
    h.state_mut().delete_selected_runs();
    h.run_steps(3);
    assert_eq!(h.state().mix.chosen[0].run, None);
    assert_eq!(h.state().mix_fit(0), Some(runs[1]));
    h.state_mut().switch_airfoil(keys[1]);
    h.state_mut().remove_current_airfoil();
    h.run_steps(3);
    assert_eq!(h.state().mix.chosen.iter().map(|c| c.airfoil).collect::<Vec<_>>(), [keys[0]]);
}

/// Add to project stores the mix as an airfoil with the mix as its run,
/// named by its name (blended from its airfoils' by weight); without two
/// airfoils it says why.
#[test]
fn add_to_project_stores_the_mix() {
    let mut h = three_mixed();
    let airfoils = h.state().projects.airfoils().len();
    assert_eq!(h.state_mut().mix_why_not(), None);
    let name = h.state().mix_name();
    let blended = spline_airfoil_designer::mixing::blend_name(&["naca2412", "naca0012", "naca4415"], &h.state().mix_weights().iter().map(|m| m.2).collect::<Vec<_>>());
    assert_eq!(name, blended);
    assert!(name.starts_with("naca") && name.len() == "naca2412".len(), "{name}");
    h.get_by_role_and_label(Role::Button, "Add to project").click();
    h.run_steps(3);
    let app = h.state();
    assert_eq!(app.projects.airfoils().len(), airfoils + 1);
    let run = app.projects.runs().last().unwrap();
    let sources = run.mix.as_ref().expect("a mix run");
    assert_eq!(sources.len(), 3);
    assert_eq!(app.projects.airfoil_name(run.airfoil), name);
    assert!(app.status.starts_with(&format!("Added {name} to the project as run {}", run.number)), "{}", app.status);
    // The mix's airfoil is one more airfoil of the group to choose.
    assert_eq!(app.mix_groups()[0].1, 4);
    // Two airfoils removed: one is left, and Add to project says why.
    h.state_mut().remove_chosen(0);
    h.state_mut().remove_chosen(0);
    h.run_steps(2);
    let g = h.state().mix_group().unwrap();
    let why = format!("Choose two airfoils or more with a fit of degree {} and {} sections", g.degree, g.sections);
    assert_eq!(h.state_mut().mix_why_not(), Some(why.clone()));
    assert!(h.get_by_role_and_label(Role::Button, "Add to project").accesskit_node().is_disabled());
}

/// A mix added says so where it was added: the column's line names its
/// run after a check, the button has nothing more to add, and Show in
/// project shows the run in Fitting, its row selected in the log, also
/// where the log is hidden and a filter hides the row. Changed, the mix is
/// another and can be added; changed back, it is the one in the project
/// again, also under a numbered name.
#[test]
fn a_mix_added_is_said_to_be_in_the_project() {
    let mut h = three_mixed();
    let disabled = |h: &Harness<'static, App>, label: &str| h.get_by_role_and_label(Role::Button, label).accesskit_node().is_disabled();
    assert_eq!(h.state_mut().mix_in_project(), None);
    assert!(!disabled(&h, "Add to project") && h.query_by_label("Show in project").is_none());
    h.get_by_role_and_label(Role::Button, "Add to project").click();
    h.run_steps(3);
    let run = h.state().projects.runs().last().unwrap().clone();
    let name = h.state().projects.airfoil_name(run.airfoil).to_string();
    let words = format!("In the project as run {}, {name}", run.number);
    assert!(h.query_by_label(&words).is_some(), "the column says where the mix is");
    assert!(disabled(&h, "Add to project"));
    shot(&mut h, "mixing_added");
    // Exported as before: only adding it again has no use.
    assert_eq!(h.state_mut().mix_why_not(), None);
    let (airfoils, runs) = (h.state().projects.airfoils().len(), h.state().projects.runs().len());
    // Another weight: another mix, of the name typed, so it is numbered.
    h.state_mut().mix.name = name.clone();
    assert!(h.state_mut().set_mix_weight(0, 0.5));
    h.run_steps(2);
    assert!(h.query_by_label(&words).is_none() && !disabled(&h, "Add to project"));
    for _ in 0..2 {
        // Twice: the second time it is there already, under its number.
        h.state_mut().add_mix_to_project();
        h.run_steps(2);
        assert_eq!((h.state().projects.airfoils().len(), h.state().projects.runs().len()), (airfoils + 1, runs + 1));
    }
    let second = h.state().projects.runs().last().unwrap().clone();
    assert_eq!(h.state().projects.airfoil_name(second.airfoil), format!("{name} (2)"));
    assert_eq!(h.state().status, format!("In the project as run {}, {name} (2)", second.number));
    // Another name: another airfoil.
    h.state_mut().mix.name = "Wing root".into();
    assert_eq!(h.state_mut().add_why_not(), None);
    h.state_mut().mix.name = name.clone();
    // Shown in the project, the log hidden and filtered to nothing.
    h.state_mut().set_explorer_visible(false);
    h.state_mut().explorer.filters.text = "nothing has this name".into();
    h.state_mut().filters_changed();
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Show in project").click();
    h.run_steps(3);
    let row = Row::Run(second.number);
    let app = h.state_mut();
    assert_eq!((app.mode, app.projects.shown_run), (Mode::Fitting, Some(second.number)));
    assert!(app.explorer_visible && app.projects.selected.iter().eq([&row]));
    assert!(app.table().order.contains(&row), "listed");
    shot(&mut h, "mixing_shown_in_project");
    // Deleted there, the mix is not in the project any more.
    h.state_mut().delete_selected_runs();
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(2);
    assert_eq!(h.state_mut().mix_in_project(), None);
}

/// A stored mix adjusted is in the project until something of it changes,
/// a lock or its name too, which Update mix then stores.
#[test]
fn an_adjusted_mix_unchanged_has_nothing_to_update() {
    let mut h = three_mixed();
    let (number, _) = stored(&mut h);
    h.state_mut().adjust_mix(number);
    h.run_steps(3);
    let disabled = |h: &Harness<'static, App>, label: &str| h.get_by_role_and_label(Role::Button, label).accesskit_node().is_disabled();
    assert!(disabled(&h, "Update mix") && disabled(&h, "Add as new airfoil"));
    assert!(h.query_by_role_and_label(Role::Button, "Show in project").is_some());
    shot(&mut h, "mixing_adjusted_unchanged");
    assert!(h.state_mut().set_mix_locked(0, true));
    h.run_steps(2);
    assert!(!disabled(&h, "Update mix") && disabled(&h, "Add as new airfoil"), "a lock changed: the same mix, adjusted otherwise");
    h.state_mut().update_mix();
    h.run_steps(2);
    assert!(h.state().projects.run(number).unwrap().mix.as_ref().unwrap()[0].locked);
    assert!(disabled(&h, "Update mix"));
    h.state_mut().mix.name = "Wing root".into();
    h.run_steps(2);
    assert!(!disabled(&h, "Update mix") && !disabled(&h, "Add as new airfoil"));
    h.get_by_role_and_label(Role::Button, "Update mix").click();
    h.run_steps(3);
    assert!(disabled(&h, "Update mix"));
    assert!(h.query_by_label(&format!("In the project as run {number}, Wing root")).is_some());
}

/// The Logbook's rules hold in the Mixing view: every button and field 26
/// tall, the mix column's controls equally wide, ending on the control
/// column's edge, and the airfoils' rows in columns, ending on the slot's
/// right edge.
#[test]
fn the_mixing_view_keeps_the_rules() {
    use crate::theme::{size, ThemeMode};
    let mut h = three_mixed();
    for mode in [ThemeMode::Dark, ThemeMode::Light] {
        h.state_mut().set_theme(Some(mode), None);
        h.run_steps(3);
        let mut seen = 0;
        for role in [Role::Button, Role::TextInput, Role::ComboBox] {
            for node in h.query_all_by_role(role) {
                let (rect, name) = (node.rect(), node.accesskit_node().label().unwrap_or_default());
                let height = if rect.top() < size::MENU_BAR_HEIGHT { size::MENU_BAR_HEIGHT - 1.0 } else { size::CONTROL_HEIGHT };
                assert_eq!(rect.height(), height, "{role:?} {name:?} at {rect:?}");
                seen += 1;
            }
        }
        assert!(seen > 20, "only {seen} controls");
    }
    // The column: the group's dropdown and the name in the control
    // column, equally wide, ending where Add to project does.
    let column = h.state().mix.column_rect.unwrap();
    let combo = rect_of(&h, "Spline group");
    let name = h.get_by_role_and_label(Role::TextInput, "Name").rect();
    let ppp = h.ctx.pixels_per_point();
    let name = egui::Rect::from_min_max((name.min.to_vec2() / ppp).to_pos2(), (name.max.to_vec2() / ppp).to_pos2());
    let add = rect_of(&h, "Add to project");
    assert!(column.contains_rect(combo) && column.contains_rect(name) && column.contains_rect(add));
    assert!((combo.left() - name.left()).abs() < 0.5 && (combo.right() - name.right()).abs() < 0.5, "{combo:?} {name:?}");
    assert!((combo.right() - add.right()).abs() < 0.5, "{combo:?} {add:?}");
    // The chart across the column, under the Weights head and Equal
    // weights in the slot.
    let tabs = rect_of(&h, "Fitting");
    assert!((add.left() - (column.left() + size::INSET)).abs() < 0.5 && add.left() <= tabs.left() + size::CELL_PADDING + 0.5, "{add:?} {tabs:?}");
    let hide = rect_of(&h, "Hide the sidebar");
    assert!((add.right() + size::CONTROL_GAP - hide.left()).abs() < 0.5, "Add to project ends where the slot begins: {add:?} {hide:?}");
    let equal = rect_of(&h, "Equal weights");
    assert!((equal.left() - hide.left()).abs() < 0.5 && (equal.right() - hide.right()).abs() < 0.5, "Equal weights in the slot: {equal:?} {hide:?}");
    let (chart, drawn) = h.state().mix.chart_rects.expect("the chart");
    assert!((chart.left() - add.left()).abs() < 0.5 && (chart.right() - hide.right()).abs() < 0.5, "the chart from the label column to the slot: {chart:?}");
    assert!(chart.top() > equal.bottom() && drawn.top() - chart.top() < 1.0 && chart.bottom() - drawn.bottom() < 1.5, "no room left above or under it: {drawn:?} in {chart:?}");
    // A short window: the chart gives way, so the column does not scroll
    // and its controls keep Add to project's edges.
    h.set_size(egui::vec2(1100.0, 780.0));
    h.run_steps(4);
    let (short, _) = h.state().mix.chart_rects.expect("the chart");
    assert!(short.height() < chart.height(), "{short:?} {chart:?}");
    let (combo, add) = (rect_of(&h, "Spline group"), rect_of(&h, "Add to project"));
    assert!((combo.right() - add.right()).abs() < 0.5, "no scroll bar: {combo:?} {add:?}");
    let column = h.state().mix.column_rect.unwrap();
    let facts = rects_of(&h, "Max thickness").into_iter().find(|r| column.contains_rect(*r)).unwrap();
    assert!(facts.bottom() < add.top(), "the facts in view over the foot: {facts:?} {add:?}");
    h.set_size(egui::vec2(1500.0, 950.0));
    h.run_steps(4);
    // A row's weight field is named by its airfoil; the Mix group's
    // values are labels of the toolkit's (selectable), not painted text.
    assert!(h.query_by_role_and_label(Role::TextInput, "Weight of naca0012").is_some(), "the weight field named");
    let facts = h.state_mut().current_mix().unwrap().unwrap().facts.clone();
    let (t, x) = facts.thickness.unwrap();
    let number = |v: f64| spline_airfoil_designer::formatting::number(100.0 * v, ".1f");
    let thickness = format!("{}% at {}% chord", number(t), number(x));
    assert!(h.query_all_by_role(Role::Label).any(|n| n.accesskit_node().value().as_deref() == Some(thickness.as_str())), "{thickness} a label of its own");
    // The airfoils' rows, in the column: each control in its place, remove
    // on the slot's right edge under Add airfoil.
    let names = ["naca2412", "naca0012", "naca4415"];
    let all = |h: &Harness<'static, App>, of: &str| names.map(|n| rect_of(h, &of.replace("{}", n)));
    let (removes, locks, weights) = (all(&h, "Remove {}"), all(&h, "Lock the weight of {}"), names.map(|n| {
        let r = h.get_by_role_and_label(Role::TextInput, &format!("Weight of {n}")).rect();
        egui::Rect::from_min_max((r.min.to_vec2() / ppp).to_pos2(), (r.max.to_vec2() / ppp).to_pos2())
    }));
    let (hide, add_icon, column) = (rect_of(&h, "Hide the sidebar"), rect_of(&h, "Add airfoil"), h.state().mix.column_rect.unwrap());
    assert!((add_icon.left() - hide.left()).abs() < 0.5 && (add_icon.right() - hide.right()).abs() < 0.5, "Add airfoil in the slot: {add_icon:?} {hide:?}");
    for k in 0..3 {
        assert!((removes[k].right() - hide.right()).abs() < 0.5, "remove ends on the slot's edge: {:?} {hide:?}", removes[k]);
        assert!(column.contains_rect(removes[k]) && removes[k].top() > add_icon.bottom());
        assert!((locks[k].left() - locks[0].left()).abs() < 0.5 && (weights[k].left() - weights[0].left()).abs() < 0.5);
        assert!(weights[k].right() < locks[k].left() && locks[k].right() <= removes[k].left() + 0.5);
        let name = rects_of(&h, names[k]).into_iter().find(|r| (r.center().y - removes[k].center().y).abs() < 2.0).expect("its name on the row");
        assert!(name.left() > column.left() + size::PROFILE[0] && name.right() < weights[k].left(), "{name:?}");
    }
    // 2412 has two fits of the group, so a chevron to choose; the others,
    // with one, have none.
    let fit = rect_of(&h, "Fit of naca2412");
    assert!(fit.right() < weights[0].left() && (fit.center().y - weights[0].center().y).abs() < 0.5, "{fit:?}");
    for name in &names[1..] {
        assert!(h.query_by_label(&format!("Fit of {name}")).is_none(), "nothing to choose for {name}");
    }
}

/// The chevron of an airfoil with several fits of the group lists them,
/// newest first, the one mixed checked; one chosen is mixed.
#[test]
fn a_row_s_chevron_chooses_its_fit() {
    let mut h = three_mixed();
    let items = h.state().fit_items(0);
    assert_eq!(items.len(), 2);
    let fit = |h: &Harness<'static, App>| h.state().mix_weights()[0].1;
    assert_eq!(fit(&h), items[0].0, "the newest");
    for k in [1, 0] {
        h.get_by_label("Fit of naca2412").click();
        h.run_steps(3);
        shot(&mut h, "mixing_fit_menu");
        h.get_by_role_and_label(Role::Button, &items[k].1).click();
        h.run_steps(3);
        assert_eq!(fit(&h), items[k].0);
    }
    assert_eq!(h.state().mix.chosen[0].run, None, "the newest is taken as the newest, so a newer one follows");
}

/// The texts the last frame painted that start in `rect` (points), each
/// with where it stands.
fn texts_in(h: &Harness<'static, App>, rect: egui::Rect) -> Vec<(String, egui::Rect)> {
    fn walk(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, out)),
            egui::Shape::Text(t) => out.push((t.galley.text().to_string(), t.galley.rect.translate(t.pos.to_vec2()))),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &h.output().shapes {
        walk(&clipped.shape, &mut out);
    }
    out.retain(|(text, at)| !text.is_empty() && rect.contains(at.left_center()));
    out
}

/// The Spline dropdown says the group's degree and sections whole, at the
/// column's default and least width, in both languages and at any zoom;
/// its list says with each group, at the right, how many airfoils have a
/// fit of it, cut nowhere and named whole for a screen reader.
#[test]
fn the_spline_dropdown_is_not_cut() {
    use crate::i18n::Language;
    let mut h = three_mixed();
    // A second group, of one airfoil.
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().settings.degree.value.set(4);
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().set_mode(Mode::Mixing);
    // A node's place in points, as the shapes are, at any zoom.
    let place = |h: &Harness<'static, App>, label: &str| rect_of(h, label) / h.ctx.pixels_per_point();
    let english = ("Spline group", "Degree 5, 2 sections", [("Degree 5, 2 sections", "3 airfoils"), ("Degree 4, 2 sections", "1 airfoil")]);
    let german = ("Splinegruppe", "Grad 5, 2 Abschnitte", [("Grad 5, 2 Abschnitte", "3 Profile"), ("Grad 4, 2 Abschnitte", "1 Profil")]);
    for (language, (name, closed, items)) in [(Language::English, english), (Language::German, german)] {
        h.state_mut().set_language(language);
        for zoom in [0.8, 1.0, 1.25, 1.5, 2.0] {
            h.ctx.set_zoom_factor(zoom);
            h.run_steps(4);
            let least = crate::theme::SettingsGrid::of(&h.ctx).sidebar_min();
            let column = h.state().mix.column_rect.unwrap();
            assert!((column.width() - least).abs() < 1.0, "the least width is the default: {column:?} {least}");
            let said: Vec<String> = texts_in(&h, place(&h, name)).into_iter().map(|t| t.0).collect();
            assert_eq!(said, [closed], "{language:?} at zoom {zoom}");
            let combo = h.get_by_role_and_label(Role::ComboBox, name);
            assert_eq!(combo.accesskit_node().value().as_deref(), Some(closed));
            if zoom == 1.0 {
                shot(&mut h, &format!("mixing_spline_closed_{}", language.value()));
            }
            h.get_by_role_and_label(Role::ComboBox, name).click();
            h.run_steps(3);
            for (text, count) in items {
                // Its name says both; they are painted apart, whole.
                let row = place(&h, &format!("{text}, {count}"));
                // Over what the list covers, so painted last.
                let mut painted = texts_in(&h, row);
                painted.drain(..painted.len().saturating_sub(2));
                assert_eq!(painted.iter().map(|t| t.0.as_str()).collect::<Vec<_>>(), [text, count], "{language:?} at zoom {zoom}");
                let (text, count) = (painted[0].1, painted[1].1);
                assert!(row.contains_rect(count.shrink(0.5)) && text.right() + crate::theme::size::LABEL_GAP <= count.left() + 0.5, "{row:?} {text:?} {count:?}");
                assert!((row.right() - count.right() - (text.left() - row.left())).abs() < 1.0, "the count at the right edge: {row:?} {count:?}");
            }
            if zoom == 1.0 {
                shot(&mut h, &format!("mixing_spline_open_{}", language.value()));
            }
            key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
            h.run_steps(2);
        }
    }
    h.state_mut().set_language(Language::English);
    // A row of the list chooses its group and closes the list.
    h.ctx.set_zoom_factor(1.0);
    h.run_steps(3);
    h.get_by_role_and_label(Role::ComboBox, "Spline group").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Degree 4, 2 sections, 1 airfoil").click();
    h.run_steps(3);
    assert_eq!(h.state().mix_group().map(|g| (g.degree, g.sections)), Some((4, 2)));
    assert_eq!(h.get_by_role_and_label(Role::ComboBox, "Spline group").accesskit_node().value().as_deref(), Some("Degree 4, 2 sections"));
    assert!(h.query_by_label("Degree 5, 2 sections, 3 airfoils").is_none(), "the list is closed");
}

/// Any group's degree and sections fit the dropdown at the column's least
/// width, with numbers of one and of two digits, and so does what it says
/// without fits.
#[test]
fn every_group_fits_the_spline_dropdown() {
    use crate::i18n::{self, Language};
    for language in [Language::English, Language::German] {
        i18n::set_language(language);
        for zoom in [0.8, 1.0, 1.25, 1.5, 2.0] {
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::fonts::definitions(true));
            ctx.set_zoom_factor(zoom);
            // The zoom is taken as the next frame begins.
            for _ in 0..2 {
                let mut out = ctx.run_ui(Default::default(), |ui| {
                    let room = crate::theme::SettingsGrid::of(ui.ctx()).control;
                    let mut said = vec![i18n::t("mixing-group-none")];
                    for degree in [1, 9, 10, 88] {
                        for sections in [1, 2, 10, 88] {
                            said.push(i18n::tf("mixing-group", &[("degree", degree.into()), ("sections", sections.into())]));
                        }
                    }
                    for text in &said {
                        let width = crate::widgets::combo_width(ui, &[text]);
                        assert!(width <= room, "{text:?} needs {width} of {room} at zoom {zoom}");
                    }
                });
                out.textures_delta.clear();
            }
        }
    }
    i18n::set_language(Language::English);
}

/// Screenshots of the Mixing view, light and dark, with 3 and with 6
/// airfoils, a row under the pointer, and a stored mix adjusted
/// (`SPLINE_AIRFOIL_DESIGNER_SHOTS`).
#[test]
fn mixing_view_shots() {
    use crate::theme::ThemeMode;
    let mut h = three_mixed();
    for (mode, name) in [(ThemeMode::Light, "light"), (ThemeMode::Dark, "dark")] {
        h.state_mut().set_theme(Some(mode), None);
        h.run_steps(4);
        shot(&mut h, &format!("mixing_3_{name}"));
    }
    let row = rect_of(&h, "naca0012");
    h.input_mut().events.push(egui::Event::PointerMoved(row.center()));
    h.run_steps(4);
    shot(&mut h, "mixing_3_dark_hovered_row");
    h.state_mut().set_theme(Some(ThemeMode::Light), None);
    h.run_steps(4);
    shot(&mut h, "mixing_3_light_hovered_row");
    h.state_mut().add_mix_to_project();
    h.run_steps(2);
    let number = h.state().projects.runs().last().unwrap().number;
    h.state_mut().adjust_mix(number);
    h.run_steps(4);
    shot(&mut h, "mixing_3_light_adjusting");
    let (mut h, keys) = naca_airfoils(&["0006", "0012", "2412", "4412", "4415", "6409"]);
    h.state_mut().fit_airfoils(false);
    finish(&mut h);
    h.state_mut().set_mode(Mode::Mixing);
    for key in keys {
        assert!(h.state_mut().choose_airfoil(key));
    }
    h.run_steps(3);
    assert_eq!(h.state().mix_active().len(), 6);
    assert!(h.state_mut().set_mix_locked(2, true));
    for (mode, name) in [(ThemeMode::Light, "light"), (ThemeMode::Dark, "dark")] {
        h.state_mut().set_theme(Some(mode), None);
        h.run_steps(4);
        shot(&mut h, &format!("mixing_6_{name}"));
    }
    h.set_size(egui::vec2(1100.0, 700.0));
    h.run_steps(4);
    shot(&mut h, "mixing_6_dark_narrow");
}

/// A row of the table under the pointer lights its source's line on the
/// profile (in ink, labelled) and its spoke; a spoke under the pointer
/// lights its row and line, and so does the source's line itself.
#[test]
fn a_row_spoke_or_line_under_the_pointer_lights_the_others() {
    let mut h = three_mixed();
    h.run_steps(2);
    assert_eq!(h.state().mix.plot.compared.len(), 3, "the sources drawn");
    assert!(h.state().mix.plot.compared_ink.is_none() && h.state().mix.plot.drawn.compared_labels.is_empty(), "no labels while none is lit");
    let row = rect_of(&h, "naca0012");
    h.input_mut().events.push(egui::Event::PointerMoved(row.center()));
    h.run_steps(3);
    let app = h.state();
    assert_eq!(app.mix.hovered, Some(1));
    assert_eq!(app.mix.plot.compared_ink, Some(1), "its line in ink");
    assert_eq!(app.mix.lit_spoke, Some(1), "its spoke");
    assert_eq!(app.mix.plot.drawn.compared_labels.len(), 1, "its line labelled");
    // A spoke's handle.
    let handle = rect_of(&h, "Weight of naca4415 on the chart");
    h.input_mut().events.push(egui::Event::PointerMoved(handle.center()));
    h.run_steps(3);
    assert_eq!(h.state().mix.hovered, Some(2));
    assert_eq!(h.state().mix.plot.compared_ink, Some(2));
    // The line of a source, where it stands apart from the mix.
    let drawn = &h.state().mix.plot.drawn;
    let mix: Vec<egui::Pos2> = drawn.curve.iter().flatten().copied().collect();
    let away = |q: &egui::Pos2| mix.iter().map(|m| m.distance(*q)).fold(f32::INFINITY, f32::min);
    let at = drawn.compared[0].iter().flatten().copied().max_by(|a, b| away(a).total_cmp(&away(b))).unwrap();
    assert!(away(&at) > 3.0, "the source apart from the mix at {at:?}");
    h.input_mut().events.push(egui::Event::PointerMoved(at));
    h.run_steps(3);
    assert_eq!(h.state().mix.plot.drawn.compared_hover, Some(0));
    assert_eq!(h.state().mix.hovered, Some(0), "its row lit");
    assert_eq!(h.state().mix.lit_spoke, Some(0), "its spoke lit");
}

/// The mix's name is blended from its airfoils' names by weight (the
/// field's hint) until one is typed; it sticks while the weights change,
/// is no step of the mix's history, and the field emptied it is blended
/// again. A stored mix adjusted starts from its stored name; Mix selected
/// airfoils empties it.
#[test]
fn the_mix_s_name_is_blended_until_typed() {
    let mut h = three_mixed();
    let blended = h.state().blended_mix_name();
    assert!(!blended.is_empty());
    assert_eq!(h.state().mix_name(), blended);
    let field = h.get_by_role_and_label(Role::TextInput, "Name");
    assert_eq!(field.accesskit_node().value().as_deref().unwrap_or_default(), "", "empty: the hint shows the blended name");
    let undo = h.state().mix_undo_text();
    field.click();
    h.run_steps(2);
    h.input_mut().events.push(egui::Event::Text("Wing root".into()));
    h.run_steps(3);
    assert_eq!(h.state().mix.name, "Wing root");
    assert_eq!(h.state().mix_name(), "Wing root");
    assert!(h.query_by_label("Wing root").is_some(), "the title shows it");
    assert_eq!(h.state().mix_undo_text(), undo, "no step of the mix's history");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.state_mut().set_mix_weight(0, 0.6));
    h.run_steps(2);
    assert_eq!(h.state().mix_name(), "Wing root", "kept while the weights change");
    // Stored and adjusted: the stored name.
    h.state_mut().add_mix_to_project();
    h.run_steps(2);
    let run = h.state().projects.runs().last().unwrap().clone();
    assert_eq!(h.state().projects.airfoil_name(run.airfoil), "Wing root");
    // The field emptied: blended again.
    h.get_by_role_and_label(Role::TextInput, "Name").click();
    h.run_steps(2);
    key(&mut h, egui::Key::A, egui::Modifiers::COMMAND);
    key(&mut h, egui::Key::Backspace, egui::Modifiers::NONE);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().mix.name, "");
    assert_eq!(h.get_by_role_and_label(Role::TextInput, "Name").accesskit_node().value().as_deref().unwrap_or_default(), "");
    assert_eq!(h.state().mix_name(), h.state().blended_mix_name(), "emptied, blended again");
    assert_ne!(h.state().mix_name(), "Wing root");
    h.state_mut().adjust_mix(run.number);
    h.run_steps(2);
    assert_eq!(h.state().mix.name, "Wing root", "adjusting starts from the stored name");
    assert_eq!(h.get_by_role_and_label(Role::TextInput, "Name").accesskit_node().value().as_deref(), Some("Wing root"));
    // Mix selected airfoils: a new mix, its name blended again.
    h.state_mut().mix.name = "Typed".into();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    h.state_mut().projects.selected = keys.iter().map(|&k| Row::Airfoil(k)).collect();
    h.state_mut().mix_selected_airfoils();
    h.run_steps(2);
    assert_eq!(h.state().mix.name, "", "Mix selected airfoils empties it");
    assert_eq!(h.get_by_role_and_label(Role::TextInput, "Name").accesskit_node().value().as_deref().unwrap_or_default(), "");
}

/// Each mix keeps its own name through undo and redo: the steps that
/// start another mix (Adjust mix, Mix selected airfoils) take theirs
/// back and again, and another project lets a typed name go.
#[test]
fn undo_brings_back_the_name_of_its_mix() {
    let mut h = three_mixed();
    h.state_mut().mix.name = "Root blend".into();
    let (root, root_key) = stored(&mut h);
    assert!(h.state_mut().set_mix_weight(0, 0.6));
    h.state_mut().mix.name = "Tip blend".into();
    let (tip, _) = stored(&mut h);
    h.state_mut().mix.name = "Typed".into();
    h.state_mut().adjust_mix(root);
    h.run_steps(2);
    h.state_mut().adjust_mix(tip);
    h.run_steps(2);
    assert_eq!(h.state().mix.name, "Tip blend");
    h.state_mut().mix_undo();
    h.run_steps(2);
    assert_eq!(h.state().mix.adjusting.map(|a| a.run), Some(root));
    assert_eq!(h.state().mix.name, "Root blend", "the name of the mix put back");
    assert_eq!(h.get_by_role_and_label(Role::TextInput, "Name").accesskit_node().value().as_deref(), Some("Root blend"));
    // Update mix keeps the stored airfoil's name.
    h.state_mut().update_mix();
    h.run_steps(2);
    assert_eq!(h.state().projects.airfoil_name(root_key), "Root blend", "{}", h.state().status);
    h.state_mut().mix_redo();
    assert_eq!(h.state().mix.name, "Tip blend");
    // Back before Adjust mix: the new mix and the name typed for it.
    h.state_mut().mix_undo();
    h.state_mut().mix_undo();
    assert_eq!(h.state().mix.adjusting, None);
    assert_eq!(h.state().mix.name, "Typed");
    // Mix selected airfoils while adjusting, undone: the stored name.
    h.state_mut().mix_redo();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    h.state_mut().projects.selected = keys.iter().map(|&k| Row::Airfoil(k)).collect();
    h.state_mut().mix_selected_airfoils();
    assert_eq!(h.state().mix.name, "");
    assert_eq!(h.state().mix_undo_text(), "&Undo mix selected airfoils");
    h.state_mut().mix_undo();
    assert_eq!(h.state().mix.name, "Root blend");
    // Another project: the name typed is let go.
    h.state_mut().mix.name = "Typed".into();
    h.state_mut().reset_project();
    assert_eq!(h.state().mix.name, "");
}

/// New mix, at the right of the title row while there is a mix, lets it
/// go and starts another with nothing chosen and no name typed, in the
/// same group; the mix added stays in the project, and Undo brings the
/// one let go back, as the status line says where the project lacks it.
#[test]
fn new_mix_starts_another() {
    let mut h = three_mixed();
    let group = h.state().mix_group();
    h.state_mut().mix.name = "Root blend".into();
    let (root, root_key) = stored(&mut h);
    shot(&mut h, "mixing_new_mix");
    h.get_by_role_and_label(Role::Button, "New mix").click();
    h.run_steps(3);
    let app = h.state();
    assert!(app.mix.chosen.is_empty() && app.mix.adjusting.is_none());
    assert_eq!((app.mix.name.as_str(), app.mix_group()), ("", group));
    assert_eq!(app.status, "New mix");
    assert!(app.projects.run(root).is_some_and(|r| r.is_mix()), "the mix added stays");
    assert!(h.query_by_label("Add airfoils to mix").is_some(), "the invitation");
    assert!(h.query_by_role_and_label(Role::Button, "New mix").is_none(), "nothing to let go");
    shot(&mut h, "mixing_new_mix_started");
    // A second mix beside the first, of two of the airfoils.
    let keys: Vec<_> = h.state().projects.airfoils().iter().map(|a| a.key).filter(|&k| k != root_key).collect();
    for &key in &keys[..2] {
        assert!(h.state_mut().choose_airfoil(key));
    }
    h.run_steps(2);
    let (second, _) = stored(&mut h);
    assert_ne!(second, root);
    // Changed and not added, then let go: the status line says how to get
    // it back, and Undo does. While one is adjusted, the same.
    for adjusting in [false, true] {
        if adjusting {
            h.state_mut().adjust_mix(root);
        }
        assert!(h.state_mut().set_mix_weight(0, 0.7));
        h.run_steps(2);
        let (chosen, name, adjusted) = (h.state().mix.chosen.len(), h.state().mix.name.clone(), h.state().mix.adjusting.is_some());
        h.get_by_role_and_label(Role::Button, "New mix").click();
        h.run_steps(2);
        assert!(h.state().mix.chosen.is_empty() && h.state().mix.adjusting.is_none());
        assert_eq!(h.state().status, "New mix. The one before is not in the project: Undo (Ctrl+Z) brings it back");
        assert_eq!(h.state().mix_undo_text(), "&Undo new mix");
        h.state_mut().mix_undo();
        h.run_steps(2);
        assert_eq!((h.state().mix.chosen.len(), h.state().mix.name.clone(), h.state().mix.adjusting.is_some()), (chosen, name, adjusted));
        assert!((h.state().mix_weights()[0].2 - 0.7).abs() < 1e-9);
    }
}

/// The legend strip in Mixing is Fitting's without Deviation (the mix has
/// no data to deviate from); its toggles are Fitting's choices too.
#[test]
fn the_legend_strip_in_mixing_has_no_deviation() {
    let mut h = three_mixed();
    let legend = h.state().regions.legend;
    assert!(legend.is_positive());
    let ppp = h.ctx.pixels_per_point();
    let in_legend = |h: &Harness<'static, App>, label: &str| {
        h.query_all_by_label(label).any(|n| legend.contains((n.rect().center().to_vec2() / ppp).to_pos2()))
    };
    assert!(in_legend(&h, "Curve") && in_legend(&h, "Curvature comb"), "the strip's toggles");
    assert!(!in_legend(&h, "Deviation"), "no Deviation in Mixing");
    // Shared with Fitting: the comb shown here is shown there.
    let comb = h.state().main_plot.comb_on;
    let toggle = h.query_all_by_label("Curvature comb").find(|n| legend.contains((n.rect().center().to_vec2() / ppp).to_pos2())).unwrap();
    toggle.click();
    h.run_steps(3);
    assert_eq!(h.state().mix.plot.comb_on, !comb);
    assert_eq!(h.state().main_plot.comb_on, !comb);
    h.state_mut().set_mode(Mode::Fitting);
    h.run_steps(3);
    let legend = h.state().regions.legend;
    assert!(h.query_all_by_label("Deviation").any(|n| legend.contains((n.rect().center().to_vec2() / ppp).to_pos2())), "Fitting's strip has it");
}

/// Ctrl+Shift+E hides the list of the mixes in Mixing as it hides the log
/// in Fitting (one choice); the list's chevron hides it too. The airfoils
/// mixed stay, in the column.
#[test]
fn the_list_of_mixes_hides_as_the_log_does() {
    let mut h = three_mixed();
    assert!(h.state().regions.log.is_some());
    assert_eq!(h.query_all_by_label("Max thickness").count(), 2, "the Mix group's fact and the list's head");
    h.get_by_label("Hide the mixes").click();
    h.run_steps(3);
    assert!(!h.state().explorer_visible && h.state().regions.log.is_none());
    assert!(h.query_by_role_and_label(Role::TextInput, "Weight of naca0012").is_some());
    assert_eq!(h.query_all_by_label("Max thickness").count(), 1);
    assert!(h.query_by_label("Show the project explorer").is_none(), "named for the mixes in Mixing");
    h.get_by_label("Show the mixes").click();
    h.run_steps(3);
    assert!(h.state().explorer_visible && h.state().regions.log.is_some());
    key(&mut h, egui::Key::E, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT);
    h.run_steps(3);
    assert!(!h.state().explorer_visible);
}

/// With the column hidden, the Add airfoil list the invitation opened
/// stays open after the first airfoil chosen, where it was, for the next.
#[test]
fn the_add_list_stays_open_with_the_column_hidden() {
    let (mut h, keys) = three_airfoils();
    h.state_mut().set_mode(Mode::Mixing);
    h.state_mut().set_sidebar_visible(false);
    h.run_steps(3);
    assert_eq!(h.query_all_by_role_and_label(Role::Button, "Add airfoil").count(), 1, "the invitation's alone");
    h.get_by_role_and_label(Role::Button, "Add airfoil").click();
    h.run_steps(3);
    let at = h.get_by_role_and_label(Role::Button, "naca0012").rect();
    h.get_by_role_and_label(Role::Button, "naca0012").click();
    h.run_steps(3);
    assert_eq!(h.state().mix.chosen.len(), 1);
    assert!(h.query_by_role_and_label(Role::Button, "Add airfoil").is_none(), "no button on screen");
    assert_eq!(h.get_by_role_and_label(Role::Button, "naca0012").rect(), at, "the list open where it was");
    h.get_by_role_and_label(Role::Button, "naca2412").click();
    h.run_steps(3);
    assert_eq!(h.state().mix.chosen.iter().map(|c| c.airfoil).collect::<Vec<_>>(), [keys[1], keys[0]]);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(h.query_by_role_and_label(Role::Button, "naca4415").is_none(), "closed");
    h.state_mut().set_sidebar_visible(true);
    h.run_steps(3);
    assert!(h.query_by_role_and_label(Role::Button, "Add airfoil").is_some(), "the column's");
}

/// The weights and locks of the airfoils chosen.
fn weights(app: &App) -> Vec<(f64, bool)> {
    app.mix.chosen.iter().map(|c| (c.weight, c.locked)).collect()
}

/// Clicks `item` of the menu `menu`.
fn menu_item(h: &mut Harness<'static, App>, menu: &str, item: &str) {
    h.get_by_label(menu).click();
    h.run_steps(2);
    // Under the menu bar the view may have a button of the same name.
    h.query_all_by_role_and_label(Role::Button, item).last().unwrap_or_else(|| panic!("no {item:?}")).click();
    h.run_steps(3);
}

/// Add to project, in the project as of now: the mix run's number and its
/// airfoil.
fn stored(h: &mut Harness<'static, App>) -> (u32, spline_airfoil_designer::project::AirfoilKey) {
    h.state_mut().add_mix_to_project();
    h.run_steps(2);
    let run = h.state().projects.runs().last().unwrap().clone();
    assert!(run.is_mix(), "{}", h.state().status);
    (run.number, run.airfoil)
}

/// A stored mix names its sources' runs, with their weights and locks;
/// the project saves as format 4 and opens again with them; Runs > Adjust
/// mix on its run opens it in Mixing with its weights and locks, and the
/// column's buttons become Add as new airfoil and Update mix.
#[test]
fn a_stored_mix_is_saved_reopened_and_adjusted() {
    let mut h = three_mixed();
    assert!(h.state_mut().set_mix_weight(0, 0.5));
    assert!(h.state_mut().set_mix_locked(0, true));
    h.run_steps(2);
    let mixed = weights(h.state());
    let runs: Vec<u32> = h.state().mix_active().iter().map(|&(_, n)| n).collect();
    h.get_by_role_and_label(Role::Button, "Add to project").click();
    h.run_steps(3);
    let run = h.state().projects.runs().last().unwrap().clone();
    let sources = run.mix.clone().expect("a mix run");
    assert_eq!(sources.iter().map(|s| s.run).collect::<Vec<_>>(), runs.iter().map(|&n| Some(n)).collect::<Vec<_>>());
    assert_eq!(sources.iter().map(|s| (s.weight, s.locked)).collect::<Vec<_>>(), mixed);
    assert_eq!(h.state().mix.adjusting, None, "Add to project adjusts nothing");
    // Saved: format 4, with the references.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mixed.splineairfoil");
    h.state_mut().projects.path = Some(path.clone());
    h.state_mut().on_save_project();
    h.run_steps(2);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("{\"format_version\":4,"), "{}", &text[..60]);
    let read = spline_airfoil_designer::project::v3::open(std::fs::read(&path).unwrap()).unwrap().finish().unwrap().project;
    assert_eq!(read.run(run.number).and_then(|r| r.mix.clone()), Some(sources.clone()));
    // Opened in another window, the mix run shown in Fitting: Runs >
    // Adjust mix.
    let mut h = crate::ui_tests::harness();
    assert!(h.state_mut().open_project(&path));
    h.run_steps(3);
    assert!(h.state().adjust_why_not().is_some(), "no mix run shown or selected");
    h.state_mut().select_run(Row::Run(run.number));
    h.run_steps(2);
    assert_eq!(h.state().mix_run_target(), Some(run.number));
    // The log's info box names its method: Mix, no optimizer.
    let info = h.state().info();
    assert!(info.pairs.iter().any(|(k, v)| k == "Optimizer" && v == "Mix"), "{:?}", info.pairs);
    menu_item(&mut h, "Runs", "Adjust mix");
    let app = h.state();
    assert_eq!(app.mode, Mode::Mixing);
    assert_eq!(app.mix.adjusting.map(|a| a.run), Some(run.number));
    assert_eq!(weights(app), mixed, "the weights and locks as stored");
    assert_eq!(app.mix_active().iter().map(|&(_, n)| n).collect::<Vec<_>>(), runs, "the runs it was mixed of");
    assert!(app.mix_state_line().starts_with(&format!("Adjusting run {}: 3 airfoils", run.number)), "{}", app.mix_state_line());
    assert!(app.status.starts_with(&format!("Adjusting run {}", run.number)), "{}", app.status);
    assert!(h.query_by_role_and_label(Role::Button, "Update mix").is_some());
    assert!(h.query_by_role_and_label(Role::Button, "Add as new airfoil").is_some());
    assert!(h.query_by_role_and_label(Role::Button, "Add to project").is_none());
    shot(&mut h, "mixing_adjusted");
    // Stop adjusting: the mix stays, a new one.
    h.get_by_role_and_label(Role::Button, "Stop adjusting").click();
    h.run_steps(3);
    assert_eq!(h.state().mix.adjusting, None);
    assert_eq!(weights(h.state()), mixed);
    assert!(h.query_by_role_and_label(Role::Button, "Add to project").is_some());
}

/// Update mix stores the mix over the stored one, its airfoil and run
/// keeping their key and number; refused with the core's reason once the
/// mix's airfoil has a fit of its own, while Add as new airfoil still
/// adds one.
#[test]
fn update_mix_replaces_the_stored_mix_in_place() {
    let mut h = three_mixed();
    let (number, key) = stored(&mut h);
    let (airfoils, runs) = (h.state().projects.airfoils().len(), h.state().projects.runs().len());
    h.state_mut().adjust_mix(number);
    h.run_steps(2);
    assert!(h.state_mut().set_mix_weight(0, 0.6));
    h.run_steps(2);
    let name = h.state().mix_name();
    assert_eq!(h.state_mut().update_why_not(), None);
    let outline = h.state().projects.airfoil_arc(key).unwrap().outline.coordinates.clone();
    h.get_by_role_and_label(Role::Button, "Update mix").click();
    h.run_steps(3);
    let app = h.state();
    assert_eq!((app.projects.airfoils().len(), app.projects.runs().len()), (airfoils, runs), "replaced in place");
    let run = app.projects.run(number).unwrap();
    assert_eq!(run.airfoil, key);
    assert_eq!(run.mix.as_ref().unwrap()[0].weight, 0.6);
    assert_eq!(app.projects.airfoil_name(key), name);
    assert_ne!(app.projects.airfoil_arc(key).unwrap().outline.coordinates, outline, "the outline is the new mix's");
    assert_eq!(app.status, format!("Updated run {number}, {name}"));
    assert_eq!(app.mix.adjusting.map(|a| a.run), Some(number));
    assert!(app.projects.modified);
    // The mix's airfoil fitted in Fitting: its outline is no longer only
    // the mix's.
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().switch_airfoil(key);
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    // Unchanged there is nothing to update; changed, the core refuses.
    assert_eq!(h.state_mut().mix_in_project(), Some(number));
    assert!(h.state_mut().set_mix_weight(0, 0.602));
    h.run_steps(2);
    let why = format!("{name} has runs besides its mix, fitted to the outline that updating the mix would replace.");
    assert_eq!(h.state_mut().update_why_not(), Some(why.clone()));
    assert!(h.get_by_role_and_label(Role::Button, "Update mix").accesskit_node().is_disabled());
    assert!(h.query_by_label(&why).is_some(), "the column says why");
    // The same mix again would be the stored one (13.7): a weight changed
    // below the name's decimals makes another mix of the same name.
    assert!(h.state_mut().set_mix_weight(0, 0.601));
    h.run_steps(2);
    assert_eq!(h.state().mix_name(), name);
    h.get_by_role_and_label(Role::Button, "Add as new airfoil").click();
    h.run_steps(3);
    let app = h.state();
    assert_eq!(app.projects.airfoils().len(), airfoils + 1);
    assert!(app.projects.runs().last().unwrap().is_mix());
    assert_eq!(app.mix.adjusting.map(|a| a.run), Some(number), "the stored mix adjusted stays the one");
    // A name the project has: numbered.
    assert_eq!(app.projects.airfoil_name(app.projects.runs().last().unwrap().airfoil), format!("{name} (2)"));
}

/// Another group looked at, which leaves airfoils out, changes no weight
/// or lock the user set: back in the first group the mix is as it was.
#[test]
fn another_group_looked_at_keeps_the_weights() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    assert!(h.state_mut().set_mix_weight(0, 0.5));
    assert!(h.state_mut().set_mix_locked(0, true));
    h.run_steps(2);
    let first = h.state().mix_group().unwrap();
    let before = weights(h.state());
    let mixed = h.state().mix_weights();
    // 2412 and 0012 fitted with 3 sections: a group 4415 has no fit of.
    h.state_mut().set_mode(Mode::Fitting);
    for &key in &keys[..2] {
        h.state_mut().switch_airfoil(key);
        h.state_mut().settings.sections.value.set(3);
        h.state_mut().on_fit();
        finish(&mut h);
    }
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(2);
    let other = h.state().mix_groups().into_iter().map(|(g, _)| g).find(|g| *g != first).expect("a second group");
    h.state_mut().set_mix_group(other);
    h.run_steps(2);
    // Two mixed: the lock goes for them, and they share the whole.
    let two = h.state().mix_weights();
    assert_eq!(two.len(), 2);
    assert!(two.iter().all(|m| !m.3) && (two[0].2 + two[1].2 - 1.0).abs() < 1e-12, "{two:?}");
    assert_eq!(weights(h.state()), before, "what the user set stays");
    h.state_mut().set_mix_group(first);
    h.run_steps(2);
    assert_eq!(weights(h.state()), before);
    assert_eq!(h.state().mix_weights(), mixed, "the mix as it was");
}

/// A stored mix no longer adjusted (Stop adjusting, or its run deleted)
/// lets go of the sources it listed whose airfoil is gone.
#[test]
fn a_mix_no_longer_adjusted_lets_its_missing_sources_go() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    let (number, _) = stored(&mut h);
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().switch_airfoil(keys[1]);
    h.state_mut().remove_current_airfoil();
    h.run_steps(2);
    h.state_mut().adjust_mix(number);
    h.run_steps(2);
    assert_eq!(h.state().mix.missing.len(), 1);
    h.state_mut().stop_adjusting();
    h.run_steps(2);
    assert!(h.state().mix.missing.is_empty() && h.query_by_role_and_label(Role::Button, "Remove naca0012").is_none());
    h.state_mut().adjust_mix(number);
    h.run_steps(2);
    assert_eq!(h.state().mix.missing.len(), 1);
    // The mix run deleted in Fitting.
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().select_run(Row::Run(number));
    h.state_mut().delete_selected_runs();
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    assert_eq!(h.state().mix.adjusting, None);
    assert!(h.state().mix.missing.is_empty(), "{:?}", h.state().mix.missing);
    assert!(h.query_by_role_and_label(Role::Button, "Remove naca0012").is_none());
    assert!(h.query_by_label_contains("naca0012").is_none(), "no row or notice names it");
}

/// Edit > Undo names the step it takes back: what the program changed
/// since (an airfoil gone from the project) is no part of it.
#[test]
fn undo_names_the_step_it_takes_back() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    assert!(h.state_mut().set_mix_locked(0, true));
    h.run_steps(2);
    assert_eq!(h.state().mix_undo_text(), "&Undo lock naca2412");
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().switch_airfoil(keys[2]);
    h.state_mut().remove_current_airfoil();
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    assert_eq!(h.state().mix.chosen.len(), 2);
    assert_eq!(h.state().mix_undo_text(), "&Undo lock naca2412");
    h.state_mut().mix_undo();
    h.run_steps(2);
    assert_eq!(weights(h.state()).iter().filter(|w| w.1).count(), 0, "the lock taken back");
    assert_eq!(h.state().mix.chosen.len(), 2, "4415 stays gone");
}

/// The sources' lines on the mix's profile, as sampled.
fn sources_drawn(app: &App) -> Vec<Vec<Vec<spline_airfoil_designer::Vec2>>> {
    app.mix.plot.compared.iter().map(|c| c.sampled.clone()).collect()
}

/// A source run fitted again under its number, to another curve: the
/// sources drawn are the ones mixed.
#[test]
fn a_source_fitted_again_is_drawn_anew() {
    let mut h = three_mixed();
    let drawn = sources_drawn(h.state());
    let (source, other) = (h.state().mix_active()[1].1, h.state().mix_active()[0].1);
    {
        let file = h.state_mut().projects.file.as_mut().unwrap();
        let curve = file.run(other).unwrap().result.clone();
        let at = file.runs.iter().position(|r| r.number == source).unwrap();
        file.runs[at] = std::sync::Arc::new(spline_airfoil_designer::project::Run { result: curve, ..(*file.runs[at]).clone() });
    }
    h.state_mut().projects.touch();
    h.run_steps(3);
    let now = sources_drawn(h.state());
    assert_ne!(now[1], drawn[1], "the new curve of the source");
    assert_eq!(now[1], now[0], "the same curve as the other source now");
    assert_eq!(now[2], drawn[2]);
}

/// Update mix replaces the outline its airfoil's deleted runs were fitted
/// to: they are forgotten, so Edit > Restore deleted runs cannot put a fit
/// of the old outline on the new one.
#[test]
fn update_mix_forgets_the_deleted_runs_of_its_airfoil() {
    let mut h = three_mixed();
    let (number, key) = stored(&mut h);
    // The mix's airfoil fitted in Fitting, then the fit deleted: Update
    // mix is available again.
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().switch_airfoil(key);
    h.state_mut().on_fit();
    finish(&mut h);
    let fitted = h.state().projects.runs().iter().find(|r| r.airfoil == key && !r.is_mix()).expect("a fit of the mix's airfoil").number;
    h.state_mut().select_run(Row::Run(fitted));
    h.state_mut().delete_selected_runs();
    h.run_steps(2);
    assert_eq!(h.state().projects.deleted.len(), 1);
    h.state_mut().adjust_mix(number);
    h.run_steps(2);
    assert!(h.state_mut().set_mix_weight(0, 0.6));
    h.run_steps(2);
    assert_eq!(h.state_mut().update_why_not(), None);
    h.state_mut().update_mix();
    h.run_steps(2);
    assert!(h.state().status.starts_with(&format!("Updated run {number}")), "{}", h.state().status);
    assert!(h.state().projects.deleted.is_empty(), "the fit of the old outline is forgotten");
    h.state_mut().restore_deleted_runs();
    h.run_steps(2);
    assert!(h.state().projects.run(fitted).is_none(), "not restored onto the new outline");
    assert_eq!(h.state().projects.runs().iter().filter(|r| r.airfoil == key).count(), 1);
}

/// The names of stored mixes stay unique: the same mix added again goes
/// over its airfoil under its name, but a mix of the same sources with
/// another outline (a source fitted again under its number) is another
/// airfoil, numbered; and Update mix never takes another airfoil's name.
#[test]
fn stored_mixes_keep_unique_names() {
    let mut h = three_mixed();
    let names = |h: &Harness<'static, App>| {
        let mut n: Vec<String> = h.state().projects.airfoils().iter().map(|a| a.outline.display_name().to_string()).collect();
        n.sort();
        n
    };
    let unique = |h: &Harness<'static, App>| {
        let mut n = names(h);
        let all = n.len();
        n.dedup();
        assert_eq!(n.len(), all, "{n:?}");
    };
    let (number, _) = stored(&mut h);
    let name = h.state().projects.airfoil_name(h.state().projects.run(number).unwrap().airfoil).to_string();
    // The same mix again: stored over itself, its name kept.
    let airfoils = h.state().projects.airfoils().len();
    assert_eq!(stored(&mut h).0, number);
    assert_eq!(h.state().projects.airfoils().len(), airfoils);
    // A source run fitted again under its number, to another curve: the
    // same sources by number, name and weight, but another outline.
    let source = h.state().mix_active()[1].1;
    let other = h.state().mix_active()[0].1;
    {
        let file = h.state_mut().projects.file.as_mut().unwrap();
        let curve = file.run(other).unwrap().result.clone();
        let at = file.runs.iter().position(|r| r.number == source).unwrap();
        file.runs[at] = std::sync::Arc::new(spline_airfoil_designer::project::Run { result: curve, ..(*file.runs[at]).clone() });
    }
    h.state_mut().projects.touch();
    h.run_steps(2);
    let (refitted, key) = stored(&mut h);
    assert_ne!(refitted, number);
    assert_eq!(h.state().projects.airfoil_name(key), format!("{name} (2)"));
    unique(&h);
    // Adjusting the first: another mix added as new, then the first
    // updated to the same mix. Update mix does not take the new one's
    // name.
    h.state_mut().adjust_mix(number);
    h.run_steps(2);
    assert!(h.state_mut().set_mix_weight(0, 0.6));
    h.run_steps(2);
    assert_eq!(h.state().mix_name(), name, "adjusting starts from the stored name");
    h.state_mut().add_mix_to_project();
    h.run_steps(2);
    let added = h.state().projects.runs().last().unwrap().airfoil;
    assert_eq!(h.state().projects.airfoil_name(added), format!("{name} (3)"));
    assert_eq!(h.state().mix.adjusting.map(|a| a.run), Some(number));
    // Named as the one added, the update is numbered.
    let taken = format!("{name} (3)");
    h.state_mut().mix.name = taken.clone();
    h.state_mut().update_mix();
    h.run_steps(2);
    assert!(h.state().status.starts_with(&format!("Updated run {number}")), "{}", h.state().status);
    let key = h.state().projects.run(number).unwrap().airfoil;
    assert_eq!(h.state().projects.airfoil_name(key), format!("{taken} (2)"));
    unique(&h);
}

/// Adjusting a stored mix whose source fit is gone mixes the airfoil's
/// newest fit of the group in its place, and says so; a source whose
/// airfoil is gone is listed, missing, and Remove them takes it off.
#[test]
fn adjusting_notes_what_is_gone() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    let fits = h.state().mix_fits_of(keys[0]);
    let (newest, older) = (fits[0], fits[1]);
    h.state_mut().set_mix_run(0, Some(older));
    let (number, _) = stored(&mut h);
    // The older fit of 2412 deleted, and 0012 removed from the project.
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().select_run(Row::Run(older));
    h.state_mut().delete_selected_runs();
    h.state_mut().switch_airfoil(keys[1]);
    h.state_mut().remove_current_airfoil();
    h.run_steps(2);
    h.state_mut().adjust_mix(number);
    h.run_steps(3);
    let app = h.state();
    assert_eq!(app.mix.chosen.iter().map(|c| c.airfoil).collect::<Vec<_>>(), [keys[0], keys[2]]);
    assert_eq!((app.mix.chosen[0].gone, app.mix_fit(0)), (Some(older), Some(newest)));
    assert_eq!(app.mix.missing.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["naca0012"]);
    assert!((mixed_sum(app) - 1.0).abs() < 1e-12);
    let gone = format!("The fit of naca2412 that run {number} mixed is no longer in the project: its newest fit of the group is mixed in its place");
    assert!(h.query_by_label_contains(&gone).is_some(), "the notice of the fit gone");
    let g = app.mix_group().unwrap();
    let missing = "naca0012 is no longer in the project: left out of the mix";
    assert!(h.query_by_label_contains(missing).is_some(), "the notice of the airfoil gone, for what it is");
    assert!(h.query_by_label_contains(&format!("has no fit with degree {}", g.degree)).is_none(), "not said to have no fit");
    assert!(h.query_by_role_and_label(Role::Button, "Remove naca0012").is_some(), "its row");
    shot(&mut h, "mixing_adjusted_gone");
    h.state_mut().set_theme(Some(crate::theme::ThemeMode::Light), None);
    h.run_steps(4);
    shot(&mut h, "mixing_adjusted_gone_light");
    h.get_by_role_and_label(Role::Button, "Remove them").click();
    h.run_steps(3);
    assert!(h.state().mix.missing.is_empty() && h.query_by_label_contains(missing).is_none());
    // Its fit chosen, the fit gone is no longer noted.
    h.state_mut().set_mix_run(0, Some(newest));
    h.run_steps(2);
    assert!(h.query_by_label_contains(&gone).is_none());
}

/// Runs > Mix selected airfoils: the selected airfoils (a selected run's
/// airfoil mixing that run) in Mixing, with equal weights, in the group
/// most of them have a fit of; not available with nothing selected.
#[test]
fn mix_selected_airfoils_from_the_log() {
    let (mut h, keys) = three_airfoils();
    h.run_steps(2);
    let run_0012 = h.state().projects.runs().iter().find(|r| r.airfoil == keys[1]).unwrap().number;
    assert_eq!(h.state_mut().mix_selected_why_not().as_deref(), Some("Select airfoils or runs in the log first"));
    h.state_mut().projects.selected = [Row::Airfoil(keys[0]), Row::Run(run_0012), Row::Airfoil(keys[2])].into_iter().collect();
    h.run_steps(2);
    menu_item(&mut h, "Runs", "Mix selected airfoils");
    let app = h.state();
    assert_eq!(app.mode, Mode::Mixing);
    let mut chosen: Vec<_> = app.mix.chosen.iter().map(|c| c.airfoil).collect();
    chosen.sort();
    assert_eq!(chosen, keys);
    let i = app.mix.chosen.iter().position(|c| c.airfoil == keys[1]).unwrap();
    assert_eq!(app.mix.chosen[i].run, Some(run_0012), "the selected run");
    assert_eq!(app.mix_active().len(), 2, "4415 has no fit");
    assert!(app.mix_weights().iter().all(|m| m.2 == 0.5));
    assert_eq!(app.status, "Mixing 3 airfoils");
    // Only an unfitted airfoil selected: nothing to mix.
    h.state_mut().projects.selected = [Row::Airfoil(keys[2])].into_iter().collect();
    assert_eq!(h.state_mut().mix_selected_why_not().as_deref(), Some("The selected airfoils have no fits to mix yet: fit them first"));
}

/// A mix holds as many airfoils as are selected: the unfitted join it
/// left out of the mix, in the log's order.
#[test]
fn mixing_many_selected_airfoils() {
    let codes = ["0006", "0008", "0009", "0010", "0012", "0015", "0018", "1408", "1410", "1412", "2408", "2410", "2412", "2415", "4412"];
    let (mut h, keys) = naca_airfoils(&codes);
    h.state_mut().fit_airfoils(false);
    finish(&mut h);
    // The first three in the log not fitted.
    let rows = keys[..3].iter().map(|&k| Row::Airfoil(k)).collect();
    h.state_mut().delete_rows(&rows, false);
    h.run_steps(2);
    let order = h.state_mut().airfoils_in_log_order();
    let unfitted: Vec<_> = keys[..3].to_vec();
    assert!(order.iter().take(3).all(|k| unfitted.contains(k)), "the unfitted first in the log");
    h.state_mut().projects.selected = keys.iter().map(|&k| Row::Airfoil(k)).collect();
    h.state_mut().mix_selected_airfoils();
    h.run_steps(2);
    let app = h.state();
    let chosen: Vec<_> = app.mix.chosen.iter().map(|c| c.airfoil).collect();
    assert_eq!(chosen.len(), codes.len());
    assert_eq!(app.mix_active().len(), codes.len() - unfitted.len());
    assert!(app.mix_active().iter().all(|(i, _)| !unfitted.contains(&chosen[*i])));
    assert_eq!(app.status, "Mixing 15 airfoils");
}

/// In Mixing, Save fitted airfoil, Save spline and Export CAD write the
/// mix, named by it; without a mix they say why, as Add to project does.
#[test]
fn the_mix_is_exported() {
    let dir = tempfile::tempdir().unwrap();
    crate::actions::SAVE_INTO.with(|f| *f.borrow_mut() = Some(dir.path().to_path_buf()));
    let mut h = three_mixed();
    let name = h.state().mix_name();
    let stem = spline_airfoil_designer::formatting::file_stem(&name, "mix");
    h.state_mut().save_airfoil(41);
    let dat = dir.path().join(format!("{stem}_fitted.dat"));
    assert_eq!(h.state().status, format!("Saved {}", dat.display()));
    let parsed = spline_airfoil_designer::io::parse_airfoil_text(&std::fs::read_to_string(&dat).unwrap(), None).unwrap();
    assert_eq!(parsed.name.as_deref(), Some(name.as_str()));
    assert_eq!(parsed.read_points.len(), 81);
    h.state_mut().on_save_spline();
    let degree = h.state_mut().current_mix().unwrap().unwrap().fit.degree;
    let spline = dir.path().join(format!("{stem}.deg{degree}.spline.dat"));
    let read = spline_airfoil_designer::io::parse_spline_data(&spline).unwrap_or_else(|e| panic!("{e:?}: {}", h.state().status));
    assert_eq!((read.name.as_str(), read.degree), (name.as_str(), Some(degree)));
    assert_eq!(read.continuity, Some(vec!["C3".to_string()]), "the mix of C3 fits is C3");
    let choice = crate::dialogs::CadChoice { format: 2, units: "mm", scale: 100.0, merge: false, close_te: false };
    h.state_mut().export_cad(choice);
    let dxf = std::fs::read_dir(dir.path()).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x == "dxf")).expect("a DXF file");
    assert!(std::fs::read_to_string(&dxf).unwrap().contains("SPLINE"));
    // Ctrl+E asks how to export the mix.
    key(&mut h, egui::Key::E, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert!(h.state().dialog.is_some(), "the CAD dialog: {}", h.state().status);
    // Its factor is of the mix's chord, not of the airfoil's in Fitting.
    for p in &mut h.state_mut().airfoil.as_mut().unwrap().coordinates {
        *p *= 1000.0;
    }
    h.run_steps(2);
    let chord = h.state_mut().mix_export().unwrap().1.chord_frame().length;
    let factor = spline_airfoil_designer::formatting::number(100.0 / chord, ".4g");
    assert!(says(&h, &format!("The coordinates are multiplied by {factor}")));
    h.state_mut().dialog = None;
    // One airfoil left: the exports say why not.
    h.state_mut().remove_chosen(0);
    h.state_mut().remove_chosen(0);
    h.run_steps(2);
    let why = h.state_mut().mix_why_not().unwrap();
    h.state_mut().on_save_spline();
    assert_eq!(h.state().status, why);
    h.get_by_label("File").click();
    h.run_steps(2);
    assert!(h.get_by_role_and_label(Role::Button, "Save spline (.spline.dat)...").accesskit_node().is_disabled());
    crate::actions::SAVE_INTO.with(|f| *f.borrow_mut() = None);
}

/// Edit > Undo and Redo (and Ctrl+Z, Ctrl+Y) step through the mix in
/// Mixing: a drag of the chart is one step, a removal another, each
/// named in the menu.
#[test]
fn undo_and_redo_step_through_the_mix() {
    let mut h = three_mixed();
    let start = weights(h.state());
    let handle = rect_of(&h, "Weight of naca2412 on the chart");
    drag(&mut h, handle.center(), handle.center() - egui::vec2(0.0, 40.0));
    h.run_steps(2);
    let dragged = weights(h.state());
    assert_ne!(dragged, start);
    assert_eq!(h.state().mix_undo_text(), "&Undo weights");
    key(&mut h, egui::Key::Z, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(weights(h.state()), start, "the whole drag, one step");
    key(&mut h, egui::Key::Y, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(weights(h.state()), dragged);
    // A removal, through the Edit menu.
    h.state_mut().remove_chosen(1);
    h.run_steps(2);
    assert_eq!(h.state().mix.chosen.len(), 2);
    menu_item(&mut h, "Edit", "Undo remove naca0012");
    assert_eq!(h.state().mix.chosen.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["naca2412", "naca0012", "naca4415"]);
    assert_eq!(weights(h.state()), dragged);
    assert_eq!(h.state().mix_redo_text(), "&Redo remove naca0012");
    menu_item(&mut h, "Edit", "Redo remove naca0012");
    assert_eq!(h.state().mix.chosen.len(), 2);
    // Five steps back (three airfoils chosen, the drag, the removal):
    // nothing chosen.
    for _ in 0..5 {
        h.state_mut().mix_undo();
    }
    assert!(h.state().mix.chosen.is_empty());
    assert!(!h.state().mix_can_undo());
    // In Fitting, Undo is the settings' again.
    h.state_mut().set_mode(Mode::Fitting);
    assert!(!h.state().undo_text().contains("naca"));
}

/// The values of a row of the table, as its labels say them.
fn says(h: &Harness<'static, App>, text: &str) -> bool {
    h.query_all_by_role(Role::Label).any(|n| n.accesskit_node().value().as_deref() == Some(text))
}

/// The list of the mixes says what each is made of, where it is thickest
/// and most cambered, and its leading-edge radius; the name of an airfoil
/// mixed says the same of its fit on hover. A fit is measured while the
/// frame has time left, and once.
#[test]
fn the_list_says_what_each_mix_is_and_measures() {
    use spline_airfoil_designer::bspline_varpro::airfoil::{leading_edge_radius, thickness_and_camber};
    use spline_airfoil_designer::formatting::number;
    use std::time::Duration;
    let (mut h, keys) = three_airfoils();
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    let list = |h: &Harness<'static, App>| texts_in(h, h.state().regions.log.unwrap()).into_iter().map(|(t, _)| t).collect::<Vec<_>>();
    assert!(list(&h).iter().any(|t| t == "No mixes in the project yet: Add to project puts the mix here"), "{:?}", list(&h));
    for key in &keys[..2] {
        assert!(h.state_mut().choose_airfoil(*key));
    }
    h.state_mut().current_mix();
    assert_eq!(h.state_mut().mixed_shape(0, &mut Duration::default()), None, "no time left");
    let mut left = Duration::from_nanos(1);
    assert!(h.state_mut().mixed_shape(0, &mut left).is_some());
    assert!(left.is_zero(), "one fit at least, then no more");
    let shape = h.state_mut().mixed_shape(0, &mut left).expect("measured already");
    assert_eq!(shape.lines().len(), 5);
    // Three mixes: the newest first.
    for weight in [0.2, 0.5, 0.7] {
        assert!(h.state_mut().set_mix_weight(0, weight));
        stored(&mut h);
    }
    h.run_steps(6);
    let percent = |v: f64| format!("{}%", number(100.0 * v, ".1f"));
    let said = list(&h);
    let numbers: Vec<u32> = h.state().projects.runs().iter().filter(|r| r.is_mix()).map(|r| r.number).collect();
    assert_eq!(numbers.len(), 3);
    let runs: Vec<String> = said.iter().filter(|t| t.starts_with("Run ")).cloned().collect();
    assert_eq!(runs, numbers.iter().rev().map(|n| format!("Run {n}")).collect::<Vec<_>>(), "the newest first");
    assert!(said.iter().any(|t| t == "3 mixes"), "{said:?}");
    for number_of in &numbers {
        let run = h.state().projects.run(*number_of).unwrap().clone();
        let curves = spline_airfoil_designer::mixing::as_it_lies(&run);
        let shape = thickness_and_camber(&curves).unwrap();
        let weight = run.mix.as_ref().unwrap()[0].weight;
        let made = format!("naca2412 {weight:.2}, naca0012 {:.2}", 1.0 - weight);
        for text in [made, percent(shape.max_thickness), percent(shape.max_thickness_x), percent(shape.max_camber), number(leading_edge_radius(&curves), ".4f")] {
            assert!(said.contains(&text), "{text}: {said:?}");
        }
    }
    assert_eq!(crate::mixing::radius_text(0.0, ".4f"), "sharp");
    shot(&mut h, "mixing_list_of_three");
}

/// A click on a mix in the list opens it to be adjusted, selected in the
/// list; one that lets a mix go the project does not hold says how to get
/// it back, and a click on the one open already keeps its changes.
#[test]
fn a_click_on_a_mix_in_the_list_opens_it() {
    let mut h = three_mixed();
    let (first, _) = stored(&mut h);
    assert!(h.state_mut().set_mix_weight(0, 0.6));
    let (second, _) = stored(&mut h);
    assert_eq!(h.state_mut().mix_shown(), Some(second), "the sheet shows it as the project holds it");
    let row = |h: &Harness<'static, App>, n: u32| {
        let run = h.state().projects.run(n).unwrap();
        format!("{}, run {n}", h.state().projects.airfoil_name(run.airfoil))
    };
    let click = |h: &mut Harness<'static, App>, n: u32| {
        let label = row(h, n);
        h.get_by_role_and_label(Role::Button, &label).click();
        h.run_steps(3);
    };
    click(&mut h, first);
    assert_eq!(h.state().mix.adjusting.map(|a| a.run), Some(first));
    assert!((h.state().mix_weights()[0].2 - 1.0 / 3.0).abs() < 1e-9);
    assert!(h.state().status.starts_with(&format!("Adjusting run {first}")) && !h.state().status.contains("Undo"), "{}", h.state().status);
    // Changed: a click on it again changes nothing.
    assert!(h.state_mut().set_mix_weight(0, 0.8));
    h.run_steps(2);
    click(&mut h, first);
    assert!((h.state().mix_weights()[0].2 - 0.8).abs() < 1e-9, "its changes stay");
    // The other: the change is let go, and Undo brings it back.
    click(&mut h, second);
    assert_eq!(h.state().mix.adjusting.map(|a| a.run), Some(second));
    assert!(h.state().status.contains("Undo (Ctrl+Z)"), "{}", h.state().status);
    h.state_mut().mix_undo();
    assert_eq!(h.state().mix.adjusting.map(|a| a.run), Some(first));
    assert!((h.state().mix_weights()[0].2 - 0.8).abs() < 1e-9);
    h.run_steps(3);
    // A right-click: Adjust mix and Show in project.
    let label = row(&h, second);
    h.get_by_role_and_label(Role::Button, &label).click_secondary();
    h.run_steps(3);
    shot(&mut h, "mixing_list_menu");
    let menu = h.query_all_by_role_and_label(Role::Button, "Show in project").last().unwrap();
    menu.click();
    h.run_steps(3);
    assert_eq!((h.state().mode, h.state().projects.shown_run), (Mode::Fitting, Some(second)));
}

/// The table's heads stand on one line each where there is room for all
/// its columns so; a narrower table breaks the long ones before it gives
/// up a column.
#[test]
fn the_table_s_heads_take_one_line_where_there_is_room() {
    const HEADS: [&str; 5] = ["Max thickness", "Thickness position", "Max camber", "Camber position", "Leading-edge radius"];
    let mut h = three_mixed();
    let heights = |h: &mut Harness<'static, App>, width: f32| {
        h.set_size(egui::vec2(width, 950.0));
        h.run_steps(4);
        let column = h.state().mix.column_rect.unwrap();
        // (The mix column's facts say Max thickness too.)
        HEADS.map(|head| rects_of(h, head).into_iter().find(|r| !column.contains(r.center())).map(|r| r.height()))
    };
    let one = |height: &Option<f32>| height.is_some_and(|r| r < 1.5 * crate::theme::typeface::BASE_LINE);
    let wide = heights(&mut h, 1500.0);
    assert!(wide.iter().all(one), "{wide:?}");
    shot(&mut h, "mixing_heads_one_line");
    // The widest window that has not the room breaks them, all still there.
    let broken = (0..80).map(|k| 1500.0 - 10.0 * k as f32).map(|w| heights(&mut h, w)).find(|r| !r.iter().all(one)).unwrap();
    assert!(broken.iter().all(|r| r.is_some()) && !broken.iter().any(one), "{broken:?}");
    shot(&mut h, "mixing_heads_two_lines");
}

/// The mix takes every fit as it lies in the project and places none
/// itself: a run aligned moves its source and the mix with it, and one set
/// back to as read takes them back.
#[test]
fn the_mix_takes_the_fits_as_they_lie() {
    use spline_airfoil_designer::project::AlignTo;
    let mut h = three_mixed();
    let sources = |h: &mut Harness<'static, App>| h.state_mut().current_mix().unwrap().unwrap().sources.clone();
    let curves = |h: &mut Harness<'static, App>| h.state_mut().current_mix().unwrap().unwrap().curves.clone();
    let (read, mixed) = (sources(&mut h), curves(&mut h));
    let active = h.state().mix_active();
    for (source, &(_, n)) in read.iter().zip(&active) {
        assert_eq!(source, &h.state().projects.run(n).unwrap().result.curves(), "as fitted");
    }
    let key = h.state().mix.chosen[0].airfoil;
    let mut align = |to| {
        let app = h.state_mut();
        app.projects.file.as_mut().unwrap().align(&[key].into(), &Default::default(), to);
        app.projects.stamp += 1;
        h.run_steps(2);
        (sources(&mut h), curves(&mut h))
    };
    let (aligned, moved) = align(Some(AlignTo::Curve));
    assert_ne!(aligned[0], read[0]);
    assert_eq!(aligned[1..], read[1..]);
    assert_ne!(moved, mixed);
    assert_eq!(align(None), (read, mixed));
}

/// The column says which continuity the mix has at its junctions: of C3
/// fits C3, of G3 fits the shared point (G0), and then a notice over the
/// table names the fits to fit again with C3. The largest tangent angle and
/// Δκ say the same: 0 where the mix joins to rounding, else the jump.
#[test]
fn the_column_says_the_mix_s_continuity() {
    let mut h = three_mixed();
    let continuity = |h: &mut Harness<'static, App>| h.state_mut().current_mix().unwrap().unwrap().facts.continuity.clone();
    assert_eq!(continuity(&mut h), ["C3"]);
    assert!(says(&h, "Continuity") && says(&h, "C3"));
    assert!(h.query_by_label_contains("not joined with C3").is_none());
    let jumps = |h: &mut Harness<'static, App>| {
        let mix = h.state_mut().current_mix().unwrap().unwrap();
        let raw = spline_airfoil_designer::bspline_varpro::diagnostics::junctions(&mix.fit.curves())[0];
        ((raw.tangent_angle.to_degrees(), raw.curvature_jump), (mix.facts.tangent_angle.unwrap(), mix.facts.curvature_jump.unwrap()))
    };
    let (raw, shown) = jumps(&mut h);
    assert!(raw.0 > 0.0 || raw.1 > 0.0, "rounding noise: {raw:?}");
    assert_eq!(shown, (0.0, 0.0), "{raw:?}");
    assert!(says(&h, "Largest tangent angle") && says(&h, "0°") && says(&h, "Largest Δκ") && says(&h, "0"));
    shot(&mut h, "mixing_c3");
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().settings.geometric = true;
    h.run_steps(2);
    h.state_mut().fit_airfoils(false);
    finish(&mut h);
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    assert_eq!(continuity(&mut h), ["G0"]);
    assert!(says(&h, "G0"));
    let (raw, shown) = jumps(&mut h);
    assert!(shown.0 == raw.0 && shown.0 > 0.0 && shown.1 > 0.0, "{raw:?} {shown:?}");
    let text = |v: f64| spline_airfoil_designer::formatting::number(v, ".2e");
    assert!(says(&h, &(text(shown.0) + "°")) && says(&h, &text(shown.1)));
    assert!(h.query_by_label_contains("3 fits are not joined with C3").is_some());
    shot(&mut h, "mixing_rough");
}

/// An airfoil whose points lie off unit chord, not aligned either, has an
/// alert mark after its name, and the table's bar counts it: the mix takes
/// it as it lies.
#[test]
fn an_airfoil_off_unit_chord_is_marked() {
    let mut h = three_mixed();
    assert!(h.query_by_label("Not normalized and aligned").is_none());
    assert!(h.state_mut().current_mix().unwrap().unwrap().off_chord.iter().all(|off| !off));
    let key = h.state().mix.chosen[1].airfoil;
    let app = h.state_mut();
    let file = app.projects.file.as_mut().unwrap();
    let airfoil = file.airfoils.iter_mut().find(|a| a.key == key).unwrap();
    for p in &mut std::sync::Arc::make_mut(airfoil).outline.coordinates {
        *p *= 250.0;
    }
    app.projects.stamp += 1;
    h.run_steps(3);
    assert_eq!(h.state_mut().current_mix().unwrap().unwrap().off_chord, [false, true, false]);
    shot(&mut h, "mixing_off_chord");
    let marks = rects_of(&h, "Not normalized and aligned");
    assert_eq!(marks.len(), 1, "one row marked");
    let name = rects_of(&h, "naca0012").into_iter().find(|r| (r.center().y - marks[0].center().y).abs() < 2.0).expect("on 0012's row");
    assert!(marks[0].left() >= name.right(), "{:?} after {name:?}", marks[0]);
}

/// A project with a stored mix, opened again: the mix run's report has a
/// button that opens the mix to be adjusted, and the Mixing view, with
/// nothing chosen, lists the stored mixes
/// under the invitation, or with that list hidden in a menu.
#[test]
fn a_stored_mix_is_found_again_in_both_views() {
    let mut h = three_mixed();
    assert!(h.query_by_role_and_label(Role::Button, "Adjust a stored mix").is_none());
    assert!(h.state_mut().set_mix_weight(0, 0.5));
    h.run_steps(2);
    let mixed = weights(h.state());
    let (number, airfoil) = stored(&mut h);
    let name = h.state().projects.airfoil_name(airfoil).to_string();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mixed.splineairfoil");
    h.state_mut().projects.path = Some(path.clone());
    h.state_mut().on_save_project();
    h.run_steps(2);
    let adjusted = |h: &Harness<'static, App>| {
        let app = h.state();
        assert_eq!((app.mode, app.mix.adjusting.map(|a| a.run)), (Mode::Mixing, Some(number)));
        assert_eq!(weights(app), mixed);
    };
    // From the report of the mix shown.
    let mut h = crate::ui_tests::harness();
    assert!(h.state_mut().open_project(&path));
    h.run_steps(3);
    assert!(h.query_by_role_and_label(Role::Button, "Adjust mix").is_none(), "a fit's report has no such button");
    h.state_mut().select_run(Row::Run(number));
    h.run_steps(3);
    shot(&mut h, "mixing_stored_report");
    h.get_by_role_and_label(Role::Button, "Adjust mix").click();
    h.run_steps(3);
    adjusted(&h);
    // From the Mixing view with nothing chosen.
    let mut h = crate::ui_tests::harness();
    assert!(h.state_mut().open_project(&path));
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    assert!(h.query_by_role_and_label(Role::Button, "Adjust a stored mix").is_none(), "the list shows them");
    h.get_by_role_and_label(Role::Button, &format!("{name}, run {number}")).click();
    h.run_steps(3);
    adjusted(&h);
    // The list hidden: a menu of the invitation.
    h.state_mut().new_mix();
    h.state_mut().set_explorer_visible(false);
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Adjust a stored mix").click();
    h.run_steps(3);
    shot(&mut h, "mixing_stored_list");
    h.get_by_role_and_label(Role::Button, &format!("{name}, run {number}")).click();
    h.run_steps(3);
    adjusted(&h);
}

/// [`three_mixed`], saved in `dir` as library.asfproj: nothing but the mix
/// is unsaved.
fn three_mixed_saved(dir: &std::path::Path) -> (Harness<'static, App>, std::path::PathBuf) {
    let mut h = three_mixed();
    let path = dir.join("library.asfproj");
    h.state_mut().projects.path = Some(path.clone());
    h.state_mut().on_save_project();
    h.run_steps(2);
    assert!(!h.state().projects.modified, "{}", h.state().status);
    (h, path)
}

/// What the open question asks, and its accept button.
fn question(h: &Harness<'static, App>) -> Option<(String, String)> {
    match &h.state().dialog {
        Some(crate::dialogs::Dialog::Confirm(c)) => Some((c.message.clone(), c.accept.clone())),
        None => None,
        _ => panic!("another dialog"),
    }
}

/// The project as its file holds it.
fn in_file(path: &std::path::Path) -> spline_airfoil_designer::project::ProjectFile {
    spline_airfoil_designer::project::v3::open(std::fs::read(path).unwrap()).unwrap().finish().unwrap().project
}

/// Closing the window, New project and opening another ask about a mix
/// the project does not hold, also where nothing else is unsaved and
/// Fitting is shown: Save adds it, saves the project and goes on.
#[test]
fn a_mix_not_in_the_project_is_asked_about() {
    let dir = tempfile::tempdir().unwrap();
    let (mut h, path) = three_mixed_saved(dir.path());
    let name = h.state().mix_name();
    let asked = format!("Add the mix {name} to library.asfproj and save it? A mix that is not saved is lost.");
    for mode in [Mode::Mixing, Mode::Fitting] {
        h.state_mut().set_mode(mode);
        h.run_steps(2);
        assert!(!h.state_mut().confirm_close(), "the mix would be lost");
        assert_eq!(question(&h), Some((asked.clone(), "Save library.asfproj".into())));
        h.run_steps(3);
        shot(&mut h, "mixing_unsaved_close");
        h.get_by_label("Cancel").click();
        h.run_steps(3);
        assert_eq!(h.state().status, "Close cancelled.");
        assert!(h.state().dialog.is_none() && h.state().mix.chosen.len() == 3, "the mix stays");
    }
    h.state_mut().on_new_project();
    h.run_steps(3);
    let runs = h.state().projects.runs().len();
    h.get_by_label("Save library.asfproj").click();
    h.run_steps(3);
    assert_eq!(h.state().status, "New project");
    assert!(h.state().projects.file.is_none() && h.state().dialog.is_none());
    let saved = in_file(&path);
    assert_eq!(saved.runs.len(), runs + 1);
    assert!(saved.runs.last().unwrap().is_mix());
    assert_eq!(saved.airfoils.last().unwrap().outline.display_name(), name);
}

/// Only a mix the user made, that can be stored and that the project does
/// not hold is asked about: not one airfoil alone, one added, a stored one
/// adjusted but not changed, or one only the project changed under.
#[test]
fn a_mix_with_nothing_to_lose_is_not_asked_about() {
    let dir = tempfile::tempdir().unwrap();
    let (mut h, _) = three_mixed_saved(dir.path());
    assert!(h.state_mut().has_unsaved());
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    let save = |h: &mut Harness<'static, App>| {
        h.state_mut().on_save_project();
        h.run_steps(2);
        assert!(!h.state().projects.modified, "{}", h.state().status);
    };
    // Taken apart to one airfoil there is no mix to store; undone, it is
    // there again.
    h.state_mut().remove_chosen(0);
    h.state_mut().remove_chosen(0);
    assert!(!h.state_mut().has_unsaved());
    h.state_mut().mix_undo();
    h.state_mut().mix_undo();
    assert!(h.state_mut().has_unsaved());
    // Added and the project saved: nothing to ask, until it is changed.
    let (number, _) = stored(&mut h);
    save(&mut h);
    assert!(!h.state_mut().has_unsaved() && h.state_mut().confirm_close());
    assert!(h.state_mut().set_mix_weight(0, 0.6));
    assert!(h.state_mut().has_unsaved());
    h.state_mut().mix_undo();
    assert!(!h.state_mut().has_unsaved(), "the one in the project again");
    // An airfoil fitted again: the mix takes its newest fit, so it is not
    // the stored one any more, but the user did nothing to it.
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().switch_airfoil(keys[0]);
    h.state_mut().settings.control_points.value.set(9);
    h.state_mut().on_fit();
    finish(&mut h);
    save(&mut h);
    h.state_mut().refresh_mix();
    assert_eq!(h.state_mut().mix_in_project(), None);
    assert!(!h.state_mut().has_unsaved());
    // Adjust mix alone changes nothing, also where a fit it names is gone
    // and another is mixed in its place.
    h.state_mut().adjust_mix(number);
    h.run_steps(2);
    assert!(!h.state_mut().has_unsaved());
    let source = h.state().projects.run(number).unwrap().mix.as_ref().unwrap()[0].run.unwrap();
    h.state_mut().select_run(Row::Run(source));
    h.state_mut().delete_selected_runs();
    save(&mut h);
    h.state_mut().adjust_mix(number);
    h.run_steps(2);
    assert_eq!(h.state().mix.chosen[0].gone, Some(source));
    assert_eq!(h.state_mut().mix_in_project(), None);
    assert!(!h.state_mut().has_unsaved() && h.state_mut().confirm_close());
    // Kept as a new one by the user, it is in no project; and the stored
    // mix gone, the one here is all there is of it.
    h.state_mut().stop_adjusting();
    assert!(h.state_mut().has_unsaved());
    h.state_mut().mix_undo();
    assert!(!h.state_mut().has_unsaved());
    h.state_mut().select_run(Row::Run(number));
    h.state_mut().delete_selected_runs();
    save(&mut h);
    assert!(h.state_mut().has_unsaved());
}

/// A stored mix adjusted and changed, a lock too, is updated in place by
/// Save; where Update mix is refused, or while a fit runs, it is added.
/// With the project changed too there is one question for both, and a
/// project without a file is called the project.
#[test]
fn an_adjusted_mix_is_updated_by_save() {
    let dir = tempfile::tempdir().unwrap();
    let (mut h, path) = three_mixed_saved(dir.path());
    let (number, key) = stored(&mut h);
    h.state_mut().on_save_project();
    h.state_mut().adjust_mix(number);
    h.run_steps(2);
    let name = h.state().mix_name();
    assert!(h.state_mut().set_mix_locked(0, true));
    let alone = format!("Update run {number} with the mix {name} and save library.asfproj? A mix that is not saved is lost.");
    assert!(!h.state_mut().confirm_close());
    assert_eq!(question(&h).unwrap().0, alone);
    h.state_mut().dialog = None;
    // The project changed too: one question.
    assert!(h.state_mut().set_mix_weight(1, 0.5));
    h.state_mut().new_naca_airfoil("6409", 41, true);
    h.run_steps(2);
    assert!(h.state().projects.modified);
    h.state_mut().on_new_project();
    h.run_steps(3);
    let both = format!("Update run {number} with the mix {name} and save the changes to library.asfproj? Changes that are not saved are lost.");
    assert_eq!(question(&h).unwrap().0, both);
    shot(&mut h, "mixing_unsaved_update");
    let runs = h.state().projects.runs().len();
    h.get_by_label("Save library.asfproj").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none() && h.state().projects.file.is_none(), "one question: {}", h.state().status);
    let saved = in_file(&path);
    assert_eq!((saved.runs.len(), saved.airfoils.len()), (runs, 5));
    let run = saved.run(number).unwrap();
    assert_eq!((run.airfoil, run.mix.as_ref().unwrap()[1].weight, run.mix.as_ref().unwrap()[0].locked), (key, 0.5, true));

    // While a fit runs, and once the mix's airfoil has a fit of its own,
    // the stored mix is not replaced.
    assert!(h.state_mut().open_project(&path));
    h.run_steps(3);
    assert!(h.state().mix.chosen.is_empty());
    h.state_mut().adjust_mix(number);
    assert!(h.state_mut().set_mix_weight(1, 0.4));
    assert_eq!(h.state_mut().mix_to_keep(), Some(KeepMix::Update(number)));
    h.state_mut().switch_airfoil(key);
    h.state_mut().on_fit();
    assert!(h.state().fitting());
    assert_eq!(h.state_mut().mix_to_keep(), Some(KeepMix::Add));
    finish(&mut h);
    assert!(h.state_mut().update_why_not().is_some());
    assert_eq!(h.state_mut().mix_to_keep(), Some(KeepMix::Add));
    h.state_mut().projects.path = None;
    let name = h.state_mut().kept_mix_name(KeepMix::Add);
    assert!(!h.state_mut().confirm_close());
    let unnamed = format!("Add the mix {name} and save the changes to the project? Changes that are not saved are lost.");
    assert_eq!(question(&h), Some((unnamed, "Save the project".into())));
}

/// Closing cancels a running fit, so the mix is asked about and kept also
/// while one runs.
#[test]
fn a_mix_is_kept_while_a_fit_runs() {
    let dir = tempfile::tempdir().unwrap();
    let (mut h, path) = three_mixed_saved(dir.path());
    let runs = h.state().projects.runs().len();
    h.state_mut().on_fit();
    assert!(h.state().fitting() && h.state_mut().mix_why_not().is_some());
    assert!(!h.state_mut().confirm_close());
    assert!(question(&h).unwrap().0.starts_with("Add the mix "));
    assert!(h.state_mut().keep_mix(), "{}", h.state().status);
    assert_eq!(h.state().projects.runs().len(), runs + 1);
    assert_eq!(h.state_mut().mix_to_keep(), None);
    h.state_mut().dialog = None;
    h.state_mut().on_save_project();
    assert!(in_file(&path).runs.last().unwrap().is_mix());
    finish(&mut h);
}

/// Don't save lets the mix go with the project: the same file opened again
/// has airfoils of the same keys and names, and the mix is not back in it.
#[test]
fn dont_save_lets_the_mix_go() {
    let dir = tempfile::tempdir().unwrap();
    let (mut h, path) = three_mixed_saved(dir.path());
    let before = std::fs::read(&path).unwrap();
    assert!(!h.state_mut().open_project(&path));
    h.run_steps(3);
    assert!(question(&h).is_some());
    h.get_by_label("Don't save").click();
    h.run_steps(3);
    assert!(h.state().dialog.is_none() && h.state().projects.file.is_some());
    assert!(h.state().mix.chosen.is_empty() && !h.state().mix_can_undo());
    assert!(!h.state_mut().has_unsaved());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    // Closing: the window is told to close, and the close it asks for is
    // not asked about again.
    let keys: Vec<_> = h.state().projects.airfoils().iter().map(|a| a.key).collect();
    h.state_mut().set_mode(Mode::Mixing);
    for key in keys {
        h.state_mut().choose_airfoil(key);
    }
    assert!(!h.state_mut().confirm_close());
    h.run_steps(3);
    h.get_by_label("Don't save").click();
    h.run_steps(3);
    assert!(h.state_mut().confirm_close() && h.state().dialog.is_none());
}

/// What cannot be added or saved is not lost, and nothing goes on; nor
/// does what waited for a save the browser finishes later, if a mix was
/// made meanwhile.
#[test]
fn a_mix_that_cannot_be_kept_keeps_the_project_open() {
    let dir = tempfile::tempdir().unwrap();
    // No run number left to give.
    let (mut h, path) = three_mixed_saved(dir.path());
    let before = std::fs::read(&path).unwrap();
    let next = std::mem::replace(&mut h.state_mut().projects.file.as_mut().unwrap().next_run, u32::MAX);
    h.state_mut().on_new_project();
    h.run_steps(3);
    h.get_by_label("Save library.asfproj").click();
    h.run_steps(3);
    assert!(h.state().status.starts_with("The mix was not added: "), "{}", h.state().status);
    assert!(h.state().projects.file.is_some() && h.state().mix.chosen.len() == 3);
    assert!(h.state_mut().has_unsaved());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    // A file that cannot be written: the mix is in the project, unsaved.
    h.state_mut().projects.file.as_mut().unwrap().next_run = next;
    h.state_mut().projects.path = Some(dir.path().join("no folder").join("library.asfproj"));
    h.state_mut().on_new_project();
    h.run_steps(3);
    h.get_by_label("Save library.asfproj").click();
    h.run_steps(3);
    assert!(h.state().status.starts_with("Could not save library.asfproj: "), "{}", h.state().status);
    assert!(h.state().projects.modified && h.state().projects.runs().last().unwrap().is_mix());
    assert_eq!(h.state().mix.chosen.len(), 3);

    // The browser writes the file in its own time.
    let went_on = |h: &mut Harness<'static, App>| {
        let stamp = h.state().projects.stamp;
        h.state_mut().saved_later = Some(crate::actions::SavedLater { stamp, then: Some(Box::new(|app| app.status = "Went on".into())) });
    };
    went_on(&mut h);
    assert!(h.state_mut().set_mix_weight(0, 0.6));
    h.state_mut().project_saved(path.clone());
    assert!(!h.state().projects.modified);
    assert_ne!(h.state().status, "Went on", "the mix changed is not saved");
    h.state_mut().mix_undo();
    went_on(&mut h);
    h.state_mut().project_saved(path);
    assert_eq!(h.state().status, "Went on");
}

/// Presses Ctrl+Z (or Ctrl+Y) in the window.
fn undo_key(h: &mut Harness<'static, App>, undo: bool) {
    key(h, if undo { egui::Key::Z } else { egui::Key::Y }, egui::Modifiers::COMMAND);
    h.run_steps(3);
}

/// The numbers of the project's runs and the keys of its airfoils.
fn holds(app: &App) -> (Vec<u32>, Vec<spline_airfoil_designer::project::AirfoilKey>) {
    (app.projects.runs().iter().map(|r| r.number).collect(), app.projects.airfoils().iter().map(|a| a.key).collect())
}

/// Ctrl+Z right after Add to project takes the airfoil and its run out of
/// the project again, in order with the mix's own steps, and Ctrl+Y puts
/// them back under their numbers; the column's line, the selection, what is
/// shown and the modified mark follow.
#[test]
fn undo_takes_back_add_to_project() {
    let mut h = three_mixed();
    let start = weights(h.state());
    assert!(h.state_mut().set_mix_weight(0, 0.5));
    h.run_steps(2);
    let before = holds(h.state());
    let (number, key) = stored(&mut h);
    let name = h.state().projects.airfoil_name(key).to_string();
    let (after, stored_run) = (holds(h.state()), h.state().projects.run_arc(number).unwrap().clone());
    let line = format!("In the project as run {number}, {name}");
    assert!(h.query_by_label(&line).is_some(), "the column says where it is");
    // The mix run on screen and selected in Fitting.
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().select_run(Row::Run(number));
    h.run_steps(2);
    assert_eq!(h.state().projects.shown_run, Some(number));
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(2);
    h.state_mut().projects.modified = false;
    assert_eq!(h.state().mix_undo_text(), format!("&Undo add {name} to project"));
    undo_key(&mut h, true);
    let app = h.state();
    assert_eq!(holds(app), before, "{}", app.status);
    assert_eq!(app.status, format!("Took run {number}, {name}, out of the project"));
    assert!(app.projects.modified && app.projects.selected.is_empty() && app.projects.shown_run != Some(number));
    assert!(app.projects.current.is_some_and(|c| before.1.contains(&c)), "an airfoil of the project on screen");
    assert!(app.projects.deleted.is_empty(), "no deletion to restore");
    assert_ne!(weights(app), start, "the mix itself stays");
    assert!(h.query_by_label(&line).is_none());
    assert!(!h.get_by_role_and_label(Role::Button, "Add to project").accesskit_node().is_disabled());
    assert_eq!(h.state().mix_redo_text(), format!("&Redo add {name} to project"));
    // Then the mix's own step, and both again.
    undo_key(&mut h, true);
    assert_eq!(weights(h.state()), start);
    undo_key(&mut h, false);
    undo_key(&mut h, false);
    assert_eq!(holds(h.state()), after);
    assert_eq!(h.state().projects.run(number), Some(&*stored_run));
    assert_eq!(h.state().status, format!("Added {name} to the project as run {number}"));
    assert!(h.query_by_label(&line).is_some());
    assert!(h.get_by_role_and_label(Role::Button, "Add to project").accesskit_node().is_disabled());
    // Taken back and another added: its number is a new one, and there is
    // nothing to do again.
    undo_key(&mut h, true);
    assert!(h.state_mut().set_mix_weight(0, 0.7));
    h.run_steps(2);
    let (next, _) = stored(&mut h);
    assert_eq!(next, number + 1);
    assert!(!h.state().mix_can_redo());
    let item = format!("Undo add {} to project", h.state().mix_name());
    menu_item(&mut h, "Edit", &item);
    assert_eq!(holds(h.state()), before);
}

/// Undo after Update mix puts back the mix it replaced, redo the new one,
/// each with its outline, run and name.
#[test]
fn undo_takes_back_update_mix() {
    let mut h = three_mixed();
    h.state_mut().mix.name = "First".into();
    let (number, key) = stored(&mut h);
    let of = |h: &Harness<'static, App>| (h.state().projects.airfoil_arc(key).cloned(), h.state().projects.run_arc(number).cloned());
    let first = of(&h);
    h.state_mut().adjust_mix(number);
    assert!(h.state_mut().set_mix_weight(0, 0.6));
    h.state_mut().mix.name = "Second".into();
    h.run_steps(2);
    let after = holds(h.state());
    h.state_mut().update_mix();
    h.run_steps(2);
    let second = of(&h);
    assert_ne!(first, second);
    assert_eq!(h.state().mix_undo_text(), format!("&Undo update run {number}"));
    undo_key(&mut h, true);
    assert!(of(&h) == first, "{}", h.state().status);
    assert_eq!(h.state().status, format!("Put run {number}, First, back as it was before the update"));
    assert_eq!(h.state().mix.adjusting.map(|a| a.run), Some(number));
    assert!(!h.get_by_role_and_label(Role::Button, "Update mix").accesskit_node().is_disabled());
    undo_key(&mut h, false);
    assert!(of(&h) == second);
    assert_eq!(h.state().status, format!("Updated run {number}, Second"));
    assert_eq!(holds(h.state()), after);
    assert_eq!(h.state_mut().mix_in_project(), Some(number));
    // Back through the update, the weight and Adjust mix to the mix added,
    // and that out too: each step finds what the one after it left.
    for _ in 0..4 {
        undo_key(&mut h, true);
    }
    assert!(h.state().projects.run(number).is_none() && h.state().projects.airfoil_arc(key).is_none(), "{}", h.state().status);
}

/// Undo leaves what was made since where it is: an airfoil with fits of its
/// own, or with deleted ones that can be restored, stays with its mix, and
/// the status line says why; the steps before stay within reach. A mix the
/// user deleted is brought back by Restore deleted runs alone, once.
#[test]
fn undo_of_add_to_project_destroys_nothing_made_since() {
    let mut h = three_mixed();
    assert!(h.state_mut().set_mix_weight(0, 0.5));
    let (number, key) = stored(&mut h);
    let name = h.state().projects.airfoil_name(key).to_string();
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().switch_airfoil(key);
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(2);
    let kept = holds(h.state());
    let fitted = *kept.0.last().unwrap();
    undo_key(&mut h, true);
    assert_eq!(holds(h.state()), kept);
    assert_eq!(h.state().status, format!("Not undone: {name} has other runs now."));
    // The step before it is next; again, there is nothing to put back.
    assert_eq!(h.state().mix_undo_text(), "&Undo weights");
    undo_key(&mut h, false);
    assert_eq!(h.state().status, format!("Not redone: Run {number} is in the project already."));
    assert_eq!(holds(h.state()), kept);
    // The fit deleted: it can still be restored, so its airfoil stays.
    h.state_mut().projects.selected = [Row::Run(fitted)].into();
    h.state_mut().delete_selected_runs();
    undo_key(&mut h, true);
    assert_eq!(h.state().status, format!("Not undone: Edit > Restore deleted runs can still bring back runs of {name}."));
    h.state_mut().restore_deleted_runs();
    assert_eq!(holds(h.state()), kept);
    undo_key(&mut h, false);
    // The whole airfoil removed: neither way changes the project, and
    // restoring it brings each back once.
    h.state_mut().projects.selected = [Row::Airfoil(key)].into();
    h.state_mut().remove_selected_airfoils();
    let without = holds(h.state());
    undo_key(&mut h, true);
    assert_eq!(h.state().status, format!("Not undone: Run {number} is no longer in the project."));
    undo_key(&mut h, false);
    assert_eq!(h.state().status, format!("Not redone: Edit > Restore deleted runs can still bring back runs of {name}."));
    assert_eq!(holds(h.state()), without);
    h.state_mut().restore_deleted_runs();
    assert_eq!(holds(h.state()), kept);
}

/// A mix stored waits for a fit that runs: undo neither takes it out of
/// the project nor passes the step. Another project has none of these
/// steps.
#[test]
fn undo_of_add_to_project_waits_for_a_fit_and_ends_with_the_project() {
    let mut h = three_mixed();
    let (number, _) = stored(&mut h);
    let kept = holds(h.state());
    let undo = h.state().mix_undo_text();
    h.state_mut().on_fit();
    assert!(h.state().fitting());
    h.state_mut().mix_undo();
    assert_eq!((holds(h.state()), h.state().mix_undo_text()), (kept, undo));
    assert_eq!(h.state().status, crate::app::busy());
    finish(&mut h);
    // Saved and opened again: the same numbers, no step of this history.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mixed.splineairfoil");
    h.state_mut().projects.path = Some(path.clone());
    h.state_mut().on_save_project();
    h.run_steps(2);
    assert!(h.state_mut().open_project(&path));
    h.run_steps(3);
    let opened = holds(h.state());
    assert!(opened.0.contains(&number));
    assert!(!h.state().mix_can_undo() && !h.state().mix_can_redo());
    undo_key(&mut h, true);
    assert_eq!(holds(h.state()), opened);
    assert!(!h.state().projects.modified);
}

/// Add to project taken back leaves a mix the project does not hold:
/// closing asks about it again; taken again, it does not.
#[test]
fn a_mix_taken_back_is_asked_about_again() {
    let dir = tempfile::tempdir().unwrap();
    let (mut h, _) = three_mixed_saved(dir.path());
    assert_eq!(h.state_mut().mix_to_keep(), Some(KeepMix::Add));
    h.state_mut().add_mix_to_project();
    assert_eq!(h.state_mut().mix_to_keep(), None);
    undo_key(&mut h, true);
    assert_eq!(h.state_mut().mix_to_keep(), Some(KeepMix::Add));
    undo_key(&mut h, false);
    assert_eq!(h.state_mut().mix_to_keep(), None);
}

/// The notices of the shown run that offer Align to curve.
fn curve_notices(app: &App) -> usize {
    app.notices().iter().filter(|n| n.actions.iter().any(|(_, a)| *a == crate::report::NoticeAction::AlignToCurve)).count()
}

/// The report of a stored mix has no notice that its curve's chord lies
/// off (0, 0) to (1, 0), whether its sources are aligned or not: its
/// points are its own curve's. Where it lies is a fact of its Curve group.
/// It is aligned from the Edit menu as any run is, and reverted from its
/// report; a fit made to its outline is a fit, with the notice and without
/// the facts.
#[test]
fn a_stored_mix_says_where_it_lies_without_a_notice() {
    use crate::align::Scope;
    use spline_airfoil_designer::geometry::Chord;
    use spline_airfoil_designer::project::AlignTo;
    let mut h = three_mixed();
    let lies = |h: &mut Harness<'static, App>| -> Vec<String> {
        let facts = h.state_mut().report_facts("Curve").expect("the Curve group");
        ["Nose", "Chord length", "Chord angle"].iter().filter_map(|l| facts.iter().find(|f| f.0 == *l).map(|f| f.1.clone())).collect()
    };
    let at_unit = ["x 0, y 0", "1", "0°"];
    for to in [Some(AlignTo::Curve), Some(AlignTo::Data), None] {
        h.state_mut().set_mode(Mode::Mixing);
        h.state_mut().align(Scope::All, to);
        h.run_steps(2);
        let (number, key) = stored(&mut h);
        h.state_mut().set_mode(Mode::Fitting);
        h.state_mut().select_run(Row::Run(number));
        h.run_steps(3);
        let run = h.state().projects.run(number).unwrap().clone();
        assert_eq!((run.airfoil, run.transform), (key, None), "{to:?}");
        // Its own nose is off (0, 0), which a fit would be told of.
        let chord = run.curve_chord().unwrap();
        assert!(crate::report::chord_off(&chord, 1e-12).is_some(), "{to:?}: {chord:?}");
        assert!(chord.leading.norm() < 5e-3 && Chord::of(&h.state().airfoil.as_ref().unwrap().coordinates).is_some());
        assert_eq!(h.state().notices(), [], "{to:?}");
        let said = lies(&mut h);
        assert!(said.len() == 3 && said[..] != at_unit, "{to:?}: {said:?}");
        if to != Some(AlignTo::Curve) {
            continue;
        }
        h.state_mut().store.set_bool("report/open/Deviation", false);
        h.state_mut().store.set_bool("report/open/Curve", true);
        h.run_steps(3);
        shot(&mut h, "mixing_stored_lies");
        // Edit > Align > Align to curve, of the selection.
        h.get_by_label("Edit").click();
        h.run_steps(2);
        h.get_by_label("Align").click();
        h.run_steps(4);
        let item = rects_of(&h, "Align to curve");
        assert_eq!(item.len(), 2, "for all and for the selection");
        crate::ui_tests::click_at(&mut h, item[1].center().x, item[1].center().y);
        h.run_steps(3);
        let app = h.state();
        assert_eq!(app.projects.run(number).unwrap().aligned_to(), Some(AlignTo::Curve), "{}", app.status);
        assert_eq!(app.projects.run(number).unwrap().result, run.result, "stored as mixed");
        let on = Chord::of_curves(&app.fit.as_ref().unwrap().curves()).unwrap();
        assert!(on.leading.norm() < 1e-12 && (on.length() - 1.0).abs() < 1e-12, "{on:?}");
        assert_eq!(app.notices(), []);
        assert_eq!(lies(&mut h), at_unit);
        shot(&mut h, "mixing_stored_aligned");
        h.get_by_role_and_label(Role::Button, "Revert").click();
        h.run_steps(3);
        assert_eq!(h.state().projects.run(number).unwrap().transform, None);
        assert_eq!(h.state().notices(), []);
        assert_eq!(lies(&mut h), said);
        // A fit of the mix's outline.
        h.state_mut().on_fit();
        finish(&mut h);
        let fitted = h.state().projects.shown().unwrap().clone();
        assert!(fitted.airfoil == key && !fitted.is_mix());
        assert_eq!(curve_notices(h.state()), 1, "{:?}", h.state().notices());
        assert_eq!(lies(&mut h), Vec::<String>::new());
        // Selected together: the notice is of the run shown.
        for (first, second) in [(number, fitted.number), (fitted.number, number)] {
            h.state_mut().select_run(Row::Run(first));
            h.state_mut().projects.selected.insert(Row::Run(second));
            h.run_steps(3);
            let shown = h.state().projects.shown().unwrap().is_mix();
            assert_eq!(curve_notices(h.state()), usize::from(!shown));
        }
    }
}

/// Nothing solved a stored mix, so nothing says how a solver went: its
/// report has no Solver group and its info no such pairs; its cells of the
/// log are the en dash of a setting not used, which sort last either way,
/// pass no condition and are copied empty, and no lamp says that it did not
/// converge.
#[test]
fn a_stored_mix_says_nothing_of_a_solver() {
    use crate::runs::{column_named, run_attention, Attention};
    use spline_airfoil_designer::runs_table::Cell;
    const SOLVER: [&str; 4] = ["Iterations", "Evaluations", "Time", "Converged"];
    let mut h = three_mixed();
    let (number, key) = stored(&mut h);
    let fit = h.state().projects.runs().iter().find(|r| !r.is_mix()).unwrap().number;
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().explorer.open_airfoils.insert(key);
    // Closed, so that the Solver group's chart is in view.
    h.state_mut().store.set_bool("report/open/Deviation", false);
    // The report and the info: of a fit, then of the mix.
    for (run, solved) in [(fit, true), (number, false)] {
        h.state_mut().select_run(Row::Run(run));
        h.run_steps(3);
        assert_eq!(h.state_mut().report_facts("Solver").is_some(), solved);
        assert_eq!(h.state().convergence_seen.is_some(), solved);
        let curve = h.state_mut().report_facts("Curve").unwrap();
        for label in ["G0 at corners", "Smoothing"] {
            assert_eq!(curve.iter().any(|(l, _)| l == label), solved, "{label}: {curve:?}");
        }
        let info = h.state().info();
        for label in SOLVER.into_iter().chain(["G0 at corners"]) {
            assert_eq!(info.pairs.iter().any(|(l, _)| l == label), solved, "{label}: {:?}", info.pairs);
        }
        assert_eq!(info.pairs.iter().any(|(l, _)| l == "RMS deviation"), solved, "{:?}", info.pairs);
    }
    shot(&mut h, "mixing_stored_row");
    // The log's cells, and where they sort among the runs of one airfoil:
    // the mix and a fit of its outline.
    h.state_mut().on_fit();
    finish(&mut h);
    let shown = |app: &App| -> Vec<(Row, Vec<(Cell, String)>)> {
        app.run_rows().into_iter().filter(|(row, _)| matches!(row, Row::Run(n) if app.projects.run(*n).unwrap().airfoil == key)).collect()
    };
    for name in SOLVER {
        let column = column_named(name).unwrap();
        for ascending in [true, false] {
            h.state_mut().explorer.sort = (column, ascending);
            let rows = shown(h.state());
            assert_eq!(rows.len(), 2, "the mix and the fit of its outline");
            assert!(!rows[0].1[column].0.is_none(), "{name}");
            assert_eq!((rows[1].0, rows[1].1[column].clone()), (Row::Run(number), (Cell::Empty, String::new())), "{name}, {ascending}");
        }
    }
    // A condition is of a value: it leaves the mix out.
    let converged = column_named("Converged").unwrap();
    for (condition, left) in [("=yes", 1), ("=no", 0)] {
        let filters = &mut h.state_mut().explorer.filters;
        filters.excluded.insert(converged, Default::default());
        filters.said.insert(converged, condition.into());
        let rows = shown(h.state());
        assert!(rows.len() == left && rows.iter().all(|(row, _)| *row != Row::Run(number)), "{condition}: {rows:?}");
    }
    h.state_mut().explorer.filters.clear();
    // Copied, such a cell is empty.
    h.state_mut().projects.selected = [Row::Run(number)].into_iter().collect();
    h.run_steps(3);
    h.input_mut().events.push(egui::Event::Copy);
    h.step();
    let text = h.output().platform_output.commands.iter().find_map(|c| match c {
        egui::OutputCommand::CopyText(text) => Some(text.clone()),
        _ => None,
    });
    let text = text.expect("the row copied");
    let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split('\t').collect()).collect();
    assert_eq!(lines.len(), 2, "{text}");
    for name in SOLVER {
        assert_eq!(lines[1][lines[0].iter().position(|l| *l == name).unwrap()], "", "{name}");
    }
    // Whatever its file says of converging, a mix needs no attention for it.
    let mut run = h.state().projects.run(number).unwrap().clone();
    run.result.converged = false;
    assert_eq!(run_attention(&run), None);
    run.mix = None;
    assert_eq!(run_attention(&run), Some(Attention::NotConverged));
}

/// No text calls the curve of a stored mix fitted, which it was not: its
/// report aligned, its junctions (the group's head, a junction's block and
/// the chip on the profile), a jump there and the export dialogs, in both
/// languages. A fit's say it as before.
#[test]
fn a_stored_mix_is_not_said_to_be_fitted() {
    use crate::dialogs::Dialog;
    use crate::i18n::{Locale, ThreadLocale};
    use crate::report::{REVERT_TIP, SHOWN_ON_CURVE};
    use spline_airfoil_designer::project::AlignTo;
    let mut h = three_mixed();
    let mixed = h.state().mix_name();
    let (number, _) = stored(&mut h);
    let fit = h.state().projects.runs().iter().find(|r| !r.is_mix()).unwrap().number;
    // In Mixing the dialogs are of the mix, not of the run in Fitting.
    let dialogs = |h: &mut Harness<'static, App>, save: &str, export: &str| {
        h.state_mut().dialog = Some(Dialog::points_per_side(41));
        h.run_steps(3);
        assert!(says(h, save), "{save}");
        h.state_mut().dialog = Some(Dialog::cad(&h.state().store));
        h.run_steps(3);
        assert!(says(h, export), "{export}");
        h.state_mut().dialog = None;
        h.run_steps(3);
    };
    // The values in a closed group's head, which are painted.
    let head = |h: &Harness<'static, App>, text: &str| texts_in(h, h.state().regions.report.unwrap()).iter().any(|(t, _)| t == text);
    let save = format!("Save the curve of the mix {mixed} as coordinates in a .dat file.");
    dialogs(&mut h, &save, &format!("Export the curve of the mix {mixed} as exact B-splines."));
    h.state_mut().set_mode(Mode::Fitting);
    for group in ["Deviation", "Fairness", "Curve", "Shape", "Solver"] {
        h.state_mut().store.set_bool(&format!("report/open/{group}"), false);
    }
    for (run, mix) in [(number, true), (fit, false)] {
        h.state_mut().select_run(Row::Run(run));
        h.state_mut().align(crate::align::Scope::Selected, Some(AlignTo::Curve));
        h.state_mut().store.set_bool("report/open/Junctions", false);
        h.run_steps(3);
        // One text for both where it is true of both.
        assert!(says(&h, SHOWN_ON_CURVE) && h.query_by_role_and_label(Role::Button, "Revert").is_some());
        assert_eq!(crate::report::NoticeAction::Revert.tooltip(), Some(REVERT_TIP));
        assert!(head(&h, if mix { "1 junction, C3" } else { "1 junction, fitted C3" }));
        if mix {
            shot(&mut h, "mixing_stored_aligned_words");
        }
        h.state_mut().store.set_bool("report/open/Junctions", true);
        h.run_steps(3);
        let block = if mix { "Junction at the nose, C3" } else { "Junction at the nose, fitted C3" };
        assert_eq!(h.state_mut().report_facts("Junctions").unwrap()[0].0, block);
        assert!(h.state().main_plot.drawn.chips[0].2.starts_with(&format!("{block}: gap ")), "{}", h.state().main_plot.drawn.chips[0].2);
        let name = h.state().airfoil.as_ref().unwrap().display_name().to_string();
        let of = if mix { format!("the curve of the mix {name}") } else { format!("the fitted curve of {name}") };
        dialogs(&mut h, &format!("Save {of} as coordinates in a .dat file."), &format!("Export {of}, run {run}, as exact B-splines."));
        {
            let _german = ThreadLocale::new(Locale::De);
            let block = h.state_mut().report_facts("Junctions").unwrap()[0].0.clone();
            assert_eq!(block, if mix { "Übergang an der Nase, C3-stetig" } else { "Übergang an der Nase, C3-stetig angepasst" });
        }
        // The curvature jumps at the junction: a control point beside it
        // moved, the curve measured again.
        let shown = h.state_mut().fit.as_mut().unwrap();
        let section = &mut shown.section_control_points[0];
        let n = section.len();
        section[n - 3].y += 2e-3;
        shown.report = None;
        h.run_steps(3);
        let chip = h.state().main_plot.drawn.chips[0].2.clone();
        assert!(chip.starts_with(if mix { "Joined with C3, but the curvature jumps by " } else { "Fitted C3, but the curvature jumps by " }), "{chip}");
        h.state_mut().store.set_bool("report/open/Junctions", false);
        h.run_steps(3);
        assert!(head(&h, if mix { "1 junction, C3, jumps" } else { "1 junction, fitted C3, jumps" }));
    }
}

/// The messages that tell a mix from a fit, in both languages: whole
/// sentences for each, the fit's as before.
#[test]
fn the_words_of_a_mix_and_of_a_fit() {
    use crate::i18n::{tf, Locale, ThreadLocale};
    let jumps = |fitted: &str| {
        let args = [("count", 3.into()), ("fitted", fitted.into()), ("continuity", "C3, C2, C3".into()), ("jumped", 2.into())];
        ["plots-junctions-summary", "plots-junctions-summary-some-jump"].map(|id| tf(id, &args))
    };
    let said = |id: &str, mix: &str| {
        let args = [("mix", mix.into()), ("at", "1".into()), ("label", "C3".into()), ("continuity", "C3".into()), ("jump", "2".into()), ("name", "a".into()), ("run", "5".into())];
        tf(id, &args)
    };
    let english = ThreadLocale::new(Locale::En);
    assert_eq!(jumps("mix"), ["3 junctions, C3, C2, C3", "3 junctions, C3, C2, C3; 2 jump"]);
    assert_eq!(jumps("yes"), ["3 junctions, fitted C3, C2, C3", "3 junctions, fitted C3, C2, C3; 2 jump"]);
    assert_eq!(said("window-junction-fitted", "yes"), "Junction 1, C3");
    assert_eq!(said("window-junction-fitted", "no"), "Junction 1, fitted C3");
    assert_eq!(said("plots-caution-curvature-slope", "yes"), "Joined with C3, but the slope of the curvature, dκ/ds, jumps by 2 here.");
    assert_eq!(said("plots-caution-curvature-slope", "no"), "Fitted C3, but the slope of the curvature, dκ/ds, jumps by 2 here.");
    drop(english);
    let _german = ThreadLocale::new(Locale::De);
    assert_eq!(jumps("mix"), ["3 Übergänge, C3, C2, C3-stetig", "3 Übergänge, C3, C2, C3-stetig; 2 mit Sprung"]);
    assert_eq!(jumps("yes"), ["3 Übergänge, C3, C2, C3-stetig angepasst", "3 Übergänge, C3, C2, C3-stetig angepasst; 2 mit Sprung"]);
    assert_eq!(said("window-junction-fitted", "yes"), "Übergang 1, C3-stetig");
    assert_eq!(said("plots-caution-curvature", "yes"), "C3-stetig verbunden, aber die Krümmung springt hier um 2.");
    assert_eq!(said("plots-caution-curvature", "no"), "C3-stetig angepasst, aber die Krümmung springt hier um 2.");
    assert_eq!(said("dialogs-save-airfoil", "yes"), "Die Kurve der Mischung a als Koordinaten in einer .dat-Datei speichern.");
    assert_eq!(said("dialogs-save-airfoil", "no"), "Die angepasste Kurve von a als Koordinaten in einer .dat-Datei speichern.");
    assert_eq!(said("dialogs-cad-what-run", "yes"), "Die Kurve der Mischung a, Lauf 5, als exakte B-Splines exportieren.");
    assert_eq!(said("dialogs-cad-what-run", "no"), "Die angepasste Kurve von a, Lauf 5, als exakte B-Splines exportieren.");
    assert!(tf("plots-shown-aligned", &[("to", "curve".into())]).starts_with("An seiner Kurve ausgerichtet. "));
}

/// A stored mix was not fitted, so it has no fit settings: with it shown
/// the state line says so and no row is ticked, whatever the fields hold,
/// and Load settings is not available for it, with that reason, in the
/// head, the log, the Fit menu and the row menu; Enter and a double-click
/// say it and change nothing. A fit of its outline is a run as any.
#[test]
fn a_stored_mix_has_no_settings_to_compare_or_load() {
    let mut h = three_mixed();
    let (number, key) = stored(&mut h);
    let fit = h.state().projects.runs().iter().rev().find(|r| !r.is_mix()).unwrap().number;
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().explorer.open_airfoils.insert(key);
    let line = format!("Run {number} is a mix and has no fit settings");
    let loads = |h: &Harness<'static, App>| h.query_all_by_label("Load settings").map(|n| !n.accesskit_node().is_disabled()).collect::<Vec<_>>();
    // Its own row, and its airfoil's, whose best run it is.
    for row in [Row::Run(number), Row::Airfoil(key)] {
        for corners in [true, false] {
            h.state_mut().settings.corners = corners;
            h.state_mut().select_run(row);
            h.run_steps(3);
            assert_eq!(h.state().projects.shown_run, Some(number));
            assert!(says(&h, &line));
            assert_eq!(h.state().ticked(), Vec::<&str>::new());
            assert_eq!(loads(&h), [false, false], "the head's and the log's icon");
        }
        let before = h.state().settings.clone();
        h.state_mut().set_status("");
        h.state_mut().load_settings(row);
        assert_eq!((h.state().status.as_str(), &h.state().settings), (line.as_str(), &before));
    }
    h.state_mut().settings.corners = true;
    h.state_mut().select_run(Row::Run(number));
    h.run_steps(3);
    shot(&mut h, "mixing_stored_settings");
    let before = h.state().settings.clone();
    // Enter in the log, and a double-click on the row.
    h.ctx.memory_mut(|m| m.request_focus(crate::log::table_focus()));
    h.state_mut().set_status("");
    crate::ui_tests::key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    assert_eq!((h.state().status.as_str(), &h.state().settings), (line.as_str(), &before));
    h.state_mut().set_status("");
    let at = crate::ui_tests::run_cell(&h, &number.to_string()).expect("the mix's row").center();
    crate::ui_tests::double_click_at(&mut h, at.x, at.y);
    assert_eq!((h.state().status.as_str(), &h.state().settings), (line.as_str(), &before));
    // The row menu, then the Fit menu: their items beside the two icons.
    for pressed in [true, false] {
        h.input_mut().events.push(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: Default::default() });
        h.run_steps(1);
    }
    h.run_steps(2);
    assert_eq!(loads(&h), [false, false, false]);
    crate::ui_tests::key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.get_by_label("Fit").click();
    h.run_steps(3);
    assert_eq!(loads(&h), [false, false, false]);
    crate::ui_tests::key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    // A run that was fitted is compared and loaded as before.
    h.state_mut().select_run(Row::Run(fit));
    h.run_steps(3);
    assert!(says(&h, &format!("Same as run {fit}")));
    h.state_mut().settings.corners = false;
    h.run_steps(2);
    assert!(says(&h, &format!("Differs from run {fit} in corners")));
    assert_eq!(h.state().ticked(), ["corners"]);
    assert_eq!(loads(&h), [true, true]);
    // So is a fit of the mix's outline.
    h.state_mut().select_run(Row::Run(number));
    h.state_mut().on_fit();
    finish(&mut h);
    let own = h.state().projects.shown().unwrap().clone();
    assert!(own.airfoil == key && !own.is_mix());
    assert!(says(&h, &format!("Same as run {}", own.number)));
    h.state_mut().settings.corners = true;
    h.run_steps(2);
    assert_eq!(h.state().ticked(), ["corners"]);
    h.state_mut().load_settings(Row::Run(own.number));
    assert!(!h.state().settings.corners);
}

/// A mix is no point of a sweep over settings its stored ones happen to
/// equal, where it would stand for a fit that was never made.
#[test]
fn a_stored_mix_is_no_point_of_a_sweep() {
    use crate::settings::Axis;
    let mut h = three_mixed();
    let (number, _) = stored(&mut h);
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().select_run(Row::Run(number));
    let points = |h: &Harness<'static, App>| {
        let run = h.state().projects.run(number).unwrap();
        h.state().sweep_series(&run.spline_config, &run.optimization_config, &[Axis::ControlPoints], Axis::ControlPoints).len()
    };
    assert_eq!(points(&h), 0);
    // Its outline fitted with these very settings is one.
    h.state_mut().settings.corners = false;
    h.state_mut().on_fit();
    finish(&mut h);
    assert!(!h.state().projects.shown().unwrap().is_mix());
    assert_eq!(points(&h), 1);
}

/// A project opened goes on with the settings of its last run fitted, not
/// with those of a mix stored after it.
#[test]
fn a_project_opens_with_the_settings_of_its_last_fit() {
    let mut h = three_mixed();
    stored(&mut h);
    let fitted = h.state().projects.runs().iter().rev().find(|r| !r.is_mix()).unwrap().spline_config.clone();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mixed.splineairfoil");
    h.state_mut().projects.path = Some(path.clone());
    h.state_mut().on_save_project();
    h.run_steps(2);
    let mut h = crate::ui_tests::harness();
    assert_ne!(h.state().settings.spline_config().unwrap(), fitted, "the defaults");
    assert!(h.state_mut().open_project(&path));
    h.run_steps(3);
    assert!(h.state().projects.runs().last().unwrap().is_mix());
    assert_eq!(h.state().settings.spline_config().unwrap(), fitted);
}

/// Rests the pointer on `at` (points) past the tooltips' delay: the texts
/// of the tooltips shown, the first on top, none reaching past its tooltip
/// or the window.
fn tooltips_at(h: &mut Harness<'static, App>, at: egui::Pos2) -> Vec<String> {
    h.input_mut().events.push(egui::Event::PointerGone);
    h.run_steps(3);
    h.input_mut().events.push(egui::Event::PointerMoved(at));
    h.run_steps(8);
    let window = h.ctx.content_rect();
    let layers = h.ctx.memory(|m| m.areas().visible_layer_ids());
    let mut out = Vec::new();
    for layer in layers.into_iter().filter(|l| l.order == egui::Order::Tooltip) {
        let area = h.ctx.memory(|m| m.area_rect(layer.id)).expect("the tooltip's place");
        assert!(window.expand(0.5).contains_rect(area), "{area:?} in {window:?}");
        // Over what it covers, so painted last.
        let (text, at) = texts_in(h, area).pop().expect("the tooltip's text");
        assert!(area.expand(0.5).contains_rect(at), "{text:?} at {at:?} in {area:?}");
        out.push((text, area));
    }
    out.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
    assert!(out.windows(2).all(|w| w[0].1.bottom() <= w[1].1.top() + 0.5), "one under the other: {out:?}");
    out.into_iter().map(|t| t.0).collect()
}

/// Whether `text`, as painted starting in `rect`, ends in an ellipsis.
fn elided_in(h: &Harness<'static, App>, rect: egui::Rect, text: &str) -> bool {
    fn walk(shape: &egui::Shape, rect: egui::Rect, text: &str, out: &mut Option<bool>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, rect, text, out)),
            egui::Shape::Text(t) if t.galley.text() == text && rect.contains(t.galley.rect.translate(t.pos.to_vec2()).left_center()) => {
                *out = Some(t.galley.elided);
            }
            _ => {}
        }
    }
    let mut out = None;
    for clipped in &h.output().shapes {
        walk(&clipped.shape, rect, text, &mut out);
    }
    out.unwrap_or_else(|| panic!("{text:?} is not painted in {rect:?}"))
}

/// A mix's name longer than the Name field or the title is whole on hover,
/// typed or blended (the field's hint, which ends in an ellipsis), the
/// field's explanation and the mix's composition under it; one that fits
/// leaves the tooltips as they are. In both languages, at any zoom, at the
/// column's least width, with spaces, underscores or no place to break.
#[test]
fn a_long_mix_name_is_whole_on_hover() {
    use crate::i18n::{self, Language};
    let mut h = three_mixed();
    let place = |h: &Harness<'static, App>, label: &str| rect_of(h, label) / h.ctx.pixels_per_point();
    let names = [
        ("spaces", "Wing root of the long glider with a thick trailing edge ".repeat(6).trim_end().to_string()),
        ("underscores", "wing_root_of_the_long_glider_with_a_thick_trailing_edge".repeat(6)),
        ("unbroken", "wingrootofthelongglider".repeat(14)),
    ];
    for (language, label) in [(Language::English, "Name"), (Language::German, "Name")] {
        h.state_mut().set_language(language);
        for zoom in [0.8, 1.0, 1.25, 1.5, 2.0] {
            h.ctx.set_zoom_factor(zoom);
            for (kind, name) in &names {
                let case = format!("{language:?} at zoom {zoom}, {kind}");
                let said = format!("{}_{zoom}_{kind}", language.value());
                let shown = (zoom == 1.0 || *kind == "underscores" && zoom == 2.0) && (language == Language::English || *kind == "spaces");
                let file = |h: &mut Harness<'static, App>, name: &str| {
                    let app = h.state_mut();
                    for airfoil in &mut app.projects.file.as_mut().unwrap().airfoils {
                        std::sync::Arc::make_mut(airfoil).outline.filename = name.to_string();
                    }
                    app.mix.chosen.iter_mut().for_each(|c| c.name = name.to_string());
                    app.projects.touch();
                    h.run_steps(4);
                };
                let tip = i18n::t("mixing-name-tip");
                // Typed: in the field and in the title.
                h.state_mut().mix.name = name.clone();
                h.run_steps(4);
                let least = crate::theme::SettingsGrid::of(&h.ctx).sidebar_min();
                let column = h.state().mix.column_rect.unwrap();
                assert!((column.width() - least).abs() < 1.0, "the least width: {column:?} {least}");
                let field = place(&h, label);
                assert_eq!(tooltips_at(&mut h, field.center()), [name.clone(), tip.clone()], "{case}");
                // What a screen reader reads: the whole name, explained.
                let node = h.get_by_role_and_label(Role::TextInput, label);
                assert_eq!(node.accesskit_node().value().as_deref(), Some(name.as_str()), "{case}");
                assert_eq!(node.accesskit_node().description().as_deref(), Some(tip.as_str()), "{case}");
                if shown {
                    shot(&mut h, &format!("mix_name_typed_{said}"));
                }
                // The field's tooltip, which says the name too, closed.
                h.input_mut().events.push(egui::Event::PointerGone);
                h.run_steps(3);
                let title = place(&h, name);
                assert!(elided_in(&h, title.expand(0.5), name), "{case}");
                let composition = h.state().mix_composition();
                assert_eq!(tooltips_at(&mut h, title.left_center() + egui::vec2(20.0, 0.0)), [name.clone(), composition], "{case}");
                if shown {
                    shot(&mut h, &format!("mix_name_title_{said}"));
                }
                // Blended: the hint.
                h.state_mut().mix.name.clear();
                file(&mut h, name);
                let blended = h.state().blended_mix_name();
                assert_eq!(&blended, name, "blended of one name");
                let field = place(&h, label);
                assert!(elided_in(&h, field, &blended), "the hint ends in an ellipsis: {case}");
                assert_eq!(tooltips_at(&mut h, field.center()), [blended, tip.clone()], "{case}");
                if shown {
                    shot(&mut h, &format!("mix_name_blended_{said}"));
                }
                // One that fits, blended and typed.
                file(&mut h, "naca4012");
                assert!(!elided_in(&h, field, "naca4012"), "{case}");
                assert_eq!(tooltips_at(&mut h, field.center()), [tip.clone()], "{case}");
                h.state_mut().mix.name = "Wing root".into();
                h.run_steps(4);
                assert_eq!(tooltips_at(&mut h, field.center()), [tip.clone()], "{case}");
                let title = place(&h, "Wing root");
                let composition = h.state().mix_composition();
                assert_eq!(tooltips_at(&mut h, title.center()), [composition], "{case}");
            }
        }
    }
    // Typed into the field showing a long hint, the name starts anew and
    // scrolls with the cursor.
    h.state_mut().set_language(Language::English);
    h.ctx.set_zoom_factor(1.0);
    h.state_mut().mix.name.clear();
    h.run_steps(4);
    h.get_by_role_and_label(Role::TextInput, "Name").click();
    h.run_steps(2);
    let typed = &names[1].1;
    h.input_mut().events.push(egui::Event::Text(typed.clone()));
    h.run_steps(3);
    assert_eq!(&h.state().mix.name, typed);
    let field = place(&h, "Name");
    let window = h.ctx.content_rect();
    let left = egui::Rect::from_x_y_ranges(-1e5..=field.left(), field.y_range());
    let end = texts_in(&h, left).into_iter().find(|t| &t.0 == typed).expect("scrolled out at the left").1.right();
    assert!(window.contains_rect(field) && end <= field.right() && end > field.center().x, "its end in view: {end} in {field:?}");
}

/// A stored mix was fitted to no points (its outline is points of its own
/// curve), so nothing says how far it lies from them: its report has no
/// verdict and no Deviation group, nor has the report copied, its info no
/// such pairs; the legend strip has no Deviation, the profile draws none
/// though it is chosen, and the curvature takes the trace's whole room, so
/// nothing around it moves. Beside it, a fit of its outline has them all.
#[test]
fn a_stored_mix_shown_has_no_deviation() {
    use crate::trace::Channel;
    let mut h = three_mixed();
    let (number, key_of) = stored(&mut h);
    let fit = h.state().projects.runs().iter().find(|r| !r.is_mix()).unwrap().number;
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().explorer.open_airfoils.insert(key_of);
    h.state_mut().main_plot.deviation_on = true;
    let ppp = h.ctx.pixels_per_point();
    let in_legend = |h: &Harness<'static, App>, label: &str| -> Option<egui::Rect> {
        let legend = h.state().regions.legend;
        h.query_all_by_label(label).map(|n| n.rect() / ppp).find(|r| legend.contains(r.center()))
    };
    let places = |h: &Harness<'static, App>| {
        let r = &h.state().regions;
        let toggles = ["Curve", "Control polygon", "Knots", "Curvature comb", "Curvature points"].map(|l| in_legend(h, l).expect(l));
        (r.profile, r.legend, r.trace, r.log, toggles)
    };
    let channels = |h: &Harness<'static, App>| h.state().trace.drawn.channels.iter().map(|c| c.0).collect::<Vec<_>>();
    let copied = |h: &mut Harness<'static, App>| {
        let ctx = h.ctx.clone();
        assert!(h.state_mut().copy_report(&ctx));
        h.step();
        let text = h.output().platform_output.commands.iter().find_map(|c| match c {
            egui::OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        });
        text.expect("the report copied")
    };
    let show = |h: &mut Harness<'static, App>, run: u32| {
        h.state_mut().select_run(Row::Run(run));
        h.run_steps(4);
    };
    // A fit, then the mix, then a fit of the mix's outline.
    show(&mut h, fit);
    let around = places(&h);
    let check = |h: &mut Harness<'static, App>, mix: bool| {
        assert_eq!(h.state().verdict().is_none(), mix);
        assert_eq!(h.state_mut().report_facts("Deviation").is_none(), mix);
        assert_eq!(h.query_all_by_label_contains("Max deviation ").count() == 0, mix, "the report's sentence");
        for label in ["Max deviation", "RMS deviation"] {
            assert_eq!(h.state().info().pairs.iter().any(|(l, _)| l == label), !mix);
        }
        let text = copied(h);
        assert_eq!(!text.contains("deviation") && !text.contains("ounding"), mix, "{text}");
        assert!(text.contains("Degree\t"), "{text}");
        assert_eq!(in_legend(h, "Deviation").is_none(), mix);
        let plot = &h.state().main_plot;
        assert!(plot.deviation_on, "the choice is kept");
        assert_eq!(!plot.drawn.layers.contains(&"deviation") && plot.drawn.worst.is_none(), mix, "{:?}", plot.drawn.layers);
        assert_eq!(!plot.drawn.key.iter().any(|k| k.starts_with("Deviation")), mix, "{:?}", plot.drawn.key);
        assert_eq!(channels(h), if mix { vec![Channel::Curvature] } else { vec![Channel::Deviation, Channel::Curvature] });
        assert_eq!(h.state_mut().worst_point().is_none(), mix);
        // The readouts of a point, on the profile and in the trace.
        let at = h.state().main_plot.data_on_screen()[60];
        h.input_mut().events.push(egui::Event::PointerMoved(at));
        h.run_steps(3);
        let point = h.state().main_plot.drawn.hover.clone().expect("a point's readout");
        assert!(point.starts_with("Point ") && point.contains("Deviation") != mix, "{point}");
        let line = h.state().trace.drawn.readout.clone().expect("the trace's readout");
        assert!(line.contains('κ') && line.contains("deviation") != mix, "{line}");
        h.input_mut().events.push(egui::Event::PointerGone);
        h.run_steps(2);
    };
    check(&mut h, false);
    show(&mut h, number);
    check(&mut h, true);
    assert_eq!(places(&h), around, "nothing around it moves");
    shot(&mut h, "mixing_stored_fitting");
    // Z has no worst point to go to, and says why.
    h.state_mut().zoom_to_worst();
    assert_eq!(h.state().status, "A mix was not fitted to points, so it has no worst point");
    // With the curvature off, the channel says why it is empty.
    h.state_mut().trace.set(Channel::Curvature, false);
    h.run_steps(3);
    assert_eq!((channels(&h), &h.state().trace.drawn.messages[..]), (vec![Channel::Deviation], &[crate::trace::MIX.to_string()][..]));
    assert_eq!((h.state().trace.drawn.stems, h.state().trace.drawn.bands), (0, 0));
    assert!(h.state().trace.drawn.junctions.is_empty(), "no junction's line through the words");
    shot(&mut h, "mixing_stored_fitting_deviation_only");
    h.state_mut().trace.set(Channel::Curvature, true);
    // A fit of its outline is a fit.
    h.state_mut().on_fit();
    finish(&mut h);
    let fitted = h.state().projects.shown().unwrap().number;
    assert!(h.state().projects.run(fitted).unwrap().airfoil == key_of && fitted != number);
    show(&mut h, fitted);
    check(&mut h, false);
    assert_eq!(places(&h), around);
    // Compared, either with the other shown: only the fit says a deviation.
    for (shown, compared, lines) in [(number, fitted, 1), (fitted, number, 1)] {
        show(&mut h, shown);
        h.state_mut().projects.selected.insert(Row::Run(compared));
        h.run_steps(4);
        let plot = &h.state().main_plot;
        assert_eq!(plot.compared.len(), 1);
        assert_eq!(plot.compared[0].tooltip.contains("max deviation"), compared == fitted, "{}", plot.compared[0].tooltip);
        assert_eq!(h.state().trace.drawn.compared_lines, lines, "the curvature's alone");
    }
    shot(&mut h, "mixing_stored_compared");
}

/// The log's Max deviation, RMS deviation and Worst point of a stored mix
/// are the en dash of what does not apply: sorted last either way, passed
/// by no condition, in no runs chart. Its airfoil's row says the same while
/// it is the only run; a fit of its outline is the airfoil's best run,
/// however small the mix's rounding.
#[test]
fn a_stored_mix_is_not_ranked_by_its_deviation() {
    use crate::runs::{column_named, MAX_DEVIATION_COLUMN, RMS_DEVIATION_COLUMN};
    use spline_airfoil_designer::runs_table::Cell;
    let mut h = three_mixed();
    let (number, key_of) = stored(&mut h);
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().select_run(Row::Run(number));
    h.state_mut().explorer.open_airfoils.insert(key_of);
    h.run_steps(3);
    let cell = |h: &mut Harness<'static, App>, row: Row, column: usize| {
        let table = h.state_mut().table();
        table.rows[table.places[&row]].1[column].clone()
    };
    let none = (Cell::Empty, String::new());
    assert_eq!(h.state().projects.best_run_of(key_of).unwrap().number, number);
    assert_eq!(cell(&mut h, Row::Airfoil(key_of), MAX_DEVIATION_COLUMN), none);
    h.state_mut().on_fit();
    finish(&mut h);
    let fitted = h.state().projects.shown().unwrap().number;
    let stored_at = |h: &Harness<'static, App>, n: u32| h.state().projects.run(n).unwrap().result.report.as_ref().unwrap().max_deviation;
    assert!(stored_at(&h, number) < 1e-12 && stored_at(&h, number) < stored_at(&h, fitted), "its stored value stays as it was");
    assert_eq!(h.state().projects.best_run_of(key_of).unwrap().number, fitted);
    let best = cell(&mut h, Row::Airfoil(key_of), MAX_DEVIATION_COLUMN);
    assert_eq!(best, cell(&mut h, Row::Run(fitted), MAX_DEVIATION_COLUMN));
    assert!(matches!(best.0, Cell::Float(_)));
    for column in [MAX_DEVIATION_COLUMN, RMS_DEVIATION_COLUMN, column_named("Worst point").unwrap()] {
        assert_eq!(cell(&mut h, Row::Run(number), column), none);
        for ascending in [true, false] {
            h.state_mut().explorer.sort = (column, ascending);
            let table = h.state_mut().table();
            assert!(table.places[&Row::Run(number)] > table.places[&Row::Run(fitted)], "{column} {ascending}");
        }
    }
    let shown = |h: &Harness<'static, App>, n: u32| h.state().run_rows().iter().any(|(row, _)| *row == Row::Run(n));
    h.state_mut().explorer.filters.text = "<1".into();
    assert!(!shown(&h, number) && shown(&h, fitted));
    let filters = &mut h.state_mut().explorer.filters;
    filters.clear();
    filters.excluded.insert(MAX_DEVIATION_COLUMN, Default::default());
    filters.said.insert(MAX_DEVIATION_COLUMN, "<1".into());
    assert!(!shown(&h, number) && shown(&h, fitted));
    h.state_mut().explorer.filters.clear();
    h.state_mut().explorer.y_column = RMS_DEVIATION_COLUMN;
    h.state_mut().refresh_comparison();
    let runs = h.state().projects.runs().len();
    assert_eq!(h.state().comparison.points.len(), runs - 1, "the chart leaves the mix out");
}
