//! The Mixing view, driven headlessly as a user would (specification
//! 19.25): switching modes, choosing airfoils through the Add airfoil
//! list, the chart's drag, the notice of airfoils without a fit of the
//! group, Add to project, and the Logbook's rules of the view.

use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use eframe::egui;

use crate::app::App;
use crate::mixing::Mode;
use crate::ui_tests::{drag, finish, harness, key, naca_airfoils, rects_of, shot, three_airfoils};

/// The sum of the weights mixed.
fn mixed_sum(app: &App) -> f64 {
    app.mix_active().iter().map(|&(i, _)| app.mix.chosen[i].weight).sum()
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
    h.get_by_role_and_label(Role::Button, "Add airfoil").click();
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
    assert!(h.query_by_label("A mix needs two airfoils: add another").is_some(), "the note in the chart's place");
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
    assert_eq!(h.state().lock_why_not(0).as_deref(), Some("Two weights stay unlocked, so that the others can move"));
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
    let said = format!("1 of 3 airfoils have no fit with degree {} and {} sections: naca4415", g.degree, g.sections);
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
/// named by its airfoils and weights; without two airfoils it says why.
#[test]
fn add_to_project_stores_the_mix() {
    let mut h = three_mixed();
    let airfoils = h.state().projects.airfoils().len();
    assert_eq!(h.state_mut().mix_why_not(), None);
    let name = h.state().mix_name();
    assert!(name.starts_with("Mix of naca2412 0.33, naca0012 0.33, naca4415 0.3"), "{name}");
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

/// The Logbook's rules hold in the Mixing view: every button and field 26
/// tall, the mix column's controls equally wide, ending on the control
/// column's edge, and the rows' controls in columns, ending on the
/// block's right edge.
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
    // The column: the group's dropdown and Add to project share their
    // edges, at the grid's control column's right.
    let column = h.state().mix.column_rect.unwrap();
    let combo = rect_of(&h, "Spline group");
    let add = rect_of(&h, "Add to project");
    assert!(column.contains_rect(combo) && column.contains_rect(add));
    assert!((combo.left() - add.left()).abs() < 0.5 && (combo.right() - add.right()).abs() < 0.5, "{combo:?} {add:?}");
    let tabs = rect_of(&h, "Fitting");
    assert!((add.left() - (column.left() + size::INSET)).abs() < 0.5 && add.left() <= tabs.left() + size::CELL_PADDING + 0.5, "{add:?} {tabs:?}");
    let hide = rect_of(&h, "Hide the sidebar");
    assert!((add.right() + size::CONTROL_GAP - hide.left()).abs() < 0.5, "Add to project ends where the slot begins: {add:?} {hide:?}");
    // The rows: each control in its column, remove on the right edge.
    let removes: Vec<egui::Rect> = ["naca2412", "naca0012", "naca4415"].iter().map(|n| rect_of(&h, &format!("Remove {n}"))).collect();
    let locks: Vec<egui::Rect> = ["naca2412", "naca0012", "naca4415"].iter().map(|n| rect_of(&h, &format!("Lock the weight of {n}"))).collect();
    let fits: Vec<egui::Rect> = ["naca2412", "naca0012", "naca4415"].iter().map(|n| rect_of(&h, &format!("Fit of {n}"))).collect();
    let add_icon = rect_of(&h, "Add airfoil");
    for k in 0..3 {
        assert!((removes[k].right() - add_icon.right()).abs() < 0.5, "remove ends on the block's edge: {:?} {add_icon:?}", removes[k]);
        assert!((locks[k].left() - locks[0].left()).abs() < 0.5 && (fits[k].left() - fits[0].left()).abs() < 0.5);
        assert!((fits[k].width() - fits[0].width()).abs() < 0.5);
        assert!(locks[k].right() + size::CONTROL_GAP <= removes[k].left() + 0.5);
    }
}

/// Screenshots of the Mixing view, light and dark, with 3 and with 6
/// airfoils (`SPLINE_AIRFOIL_DESIGNER_SHOTS`).
#[test]
fn mixing_view_shots() {
    use crate::theme::ThemeMode;
    let mut h = three_mixed();
    for (mode, name) in [(ThemeMode::Light, "light"), (ThemeMode::Dark, "dark")] {
        h.state_mut().set_theme(Some(mode), None);
        h.run_steps(4);
        shot(&mut h, &format!("mixing_3_{name}"));
    }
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
}
