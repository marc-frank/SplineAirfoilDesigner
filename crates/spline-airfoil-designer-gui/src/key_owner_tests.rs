//! Who a key belongs to, in the real window: a text field that has the
//! keys first, then an open menu or popover, then the window and its
//! tables. Each test presses a key that more
//! than one part of the window could take.

use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;

use crate::app::{App, Command};
use crate::dialogs::Dialog;
use crate::explorer::Row;
use crate::mixing::Mode;
use crate::test_support::{cancelled, menu_item, right_click_at, start_held_fit};
use crate::ui_tests::{answer, click_at, drag, finish, harness, harness_of, key, naca_airfoils, rects_of, run_cell};

const NONE: egui::Modifiers = egui::Modifiers::NONE;

/// A key pressed as a keyboard presses it: the key, and the text it types
/// where it types one (a letter or digit without Ctrl or Alt).
fn press(h: &mut Harness<'static, App>, k: egui::Key, modifiers: egui::Modifiers) {
    h.input_mut().events.push(egui::Event::ModifiersChanged(modifiers));
    h.input_mut().events.push(egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers });
    let mut name = k.name().chars();
    if let (Some(c), None) = (name.next(), name.next()) {
        if !modifiers.alt && !modifiers.ctrl && !modifiers.command {
            let text = if modifiers.shift { c.to_uppercase().collect() } else { c.to_lowercase().collect() };
            h.input_mut().events.push(egui::Event::Text(text));
        }
    }
    h.input_mut().events.push(egui::Event::Key { key: k, physical_key: None, pressed: false, repeat: false, modifiers });
    h.run_steps(1);
    h.input_mut().events.push(egui::Event::ModifiersChanged(NONE));
    h.run_steps(1);
}

/// Types `text` into what has the keys.
fn type_text(h: &mut Harness<'static, App>, text: &str) {
    h.input_mut().events.push(egui::Event::Text(text.into()));
    h.run_steps(2);
}

/// naca2412 fitted with 8, 10 and 12 control points: runs 1, 2 and 3, the
/// last shown.
pub(crate) fn three_fits() -> Harness<'static, App> {
    let (mut h, _) = naca_airfoils(&["2412"]);
    for n in [8usize, 10, 12] {
        h.state_mut().settings.control_points.value.set(n);
        h.run_steps(2);
        h.state_mut().on_fit();
        finish(&mut h);
    }
    h
}

/// Compares runs 1, 2 and 3: all three selected.
pub(crate) fn compare_three(h: &mut Harness<'static, App>) {
    h.state_mut().projects.selected = [Row::Run(1), Row::Run(2), Row::Run(3)].into_iter().collect();
    h.state_mut().refresh_comparison();
    h.run_steps(3);
    assert!(h.state().comparing.any(), "three runs compared");
}

/// Whether a node of the window is labelled `label`.
fn shows(h: &Harness<'static, App>, label: &str) -> bool {
    h.query_by_label(label).is_some()
}

/// Whether text was copied to the clipboard in the last frame.
fn copied(h: &Harness<'static, App>) -> bool {
    h.output().platform_output.commands.iter().any(|c| matches!(c, egui::OutputCommand::CopyText(_)))
}

/// Ctrl+C as a keyboard sends it: the key and the copy event.
fn ctrl_c(h: &mut Harness<'static, App>) -> bool {
    let ctrl = egui::Modifiers { ctrl: true, command: true, ..NONE };
    h.input_mut().events.push(egui::Event::ModifiersChanged(ctrl));
    h.input_mut().events.push(egui::Event::Key { key: egui::Key::C, physical_key: None, pressed: true, repeat: false, modifiers: ctrl });
    h.input_mut().events.push(egui::Event::Copy);
    h.run_steps(1);
    let copied = copied(h);
    h.input_mut().events.push(egui::Event::ModifiersChanged(NONE));
    h.run_steps(1);
    copied
}

/// A key pressed and released with Alt, as a hand does it: Alt down
/// first, up last. Whether the window was told to close meanwhile.
fn alt(h: &mut Harness<'static, App>, k: egui::Key) -> bool {
    let closes = |h: &Harness<'static, App>| h.output().viewport_output.values().any(|v| v.commands.contains(&egui::ViewportCommand::Close));
    let mut closed = false;
    h.input_mut().events.push(egui::Event::ModifiersChanged(egui::Modifiers::ALT));
    h.run_steps(1);
    closed |= closes(h);
    for pressed in [true, false] {
        h.input_mut().events.push(egui::Event::Key { key: k, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::ALT });
        h.run_steps(1);
        closed |= closes(h);
    }
    h.input_mut().events.push(egui::Event::ModifiersChanged(NONE));
    h.run_steps(1);
    closed | closes(h)
}

/// A key pressed and released with Alt in one frame, Alt let go before
/// the frame is drawn (a quick roll of the keys, or a slow frame): the
/// frame's last modifiers are without Alt, the press's own with it.
/// Whether the window was told to close meanwhile.
fn alt_in_one_frame(h: &mut Harness<'static, App>, k: egui::Key) -> bool {
    let closes = |h: &Harness<'static, App>| h.output().viewport_output.values().any(|v| v.commands.contains(&egui::ViewportCommand::Close));
    h.input_mut().events.push(egui::Event::ModifiersChanged(egui::Modifiers::ALT));
    for pressed in [true, false] {
        h.input_mut().events.push(egui::Event::Key { key: k, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::ALT });
    }
    h.input_mut().events.push(egui::Event::ModifiersChanged(NONE));
    h.run_steps(1);
    let closed = closes(h);
    h.run_steps(1);
    closed | closes(h)
}

/// The control of the settings row `label`.
fn control(h: &Harness<'static, App>, label: &str) -> egui::Rect {
    h.state().settings_rows.iter().find(|(l, _)| l == label).map(|(_, r)| r.control).unwrap_or_else(|| panic!("no settings row {label:?}"))
}

/// Stop comparing, and its Esc, are there while no fit runs: the selected
/// runs stay beside the live curve, and Esc cancels the fit. Review
/// finding 100.
#[test]
fn stop_comparing_waits_for_the_fit() {
    let mut h = three_fits();
    compare_three(&mut h);
    let icon = "Stop comparing";
    assert!(shows(&h, icon));
    start_held_fit(&mut h);
    assert!(h.state().comparing.any() && !shows(&h, icon), "three runs compared with the live curve");
    h.state_mut().cancel_now();
    finish(&mut h);
}

/// Esc with a settings popover of the legend strip open closes the
/// popover, and the fit running goes on; the next Esc cancels it.
/// Review finding 72.
#[test]
fn esc_closes_a_legend_popover_and_leaves_the_fit_running() {
    let (mut h, _) = naca_airfoils(&["2412"]);
    start_held_fit(&mut h);
    let arrow = rects_of(&h, "Curvature comb settings").into_iter().next().expect("the comb's arrow in the legend strip");
    click_at(&mut h, arrow.center().x, arrow.center().y);
    assert!(crate::dialogs::settings_open(&h.ctx, "comb_settings"), "the comb's settings are open");
    key(&mut h, egui::Key::Escape, NONE);
    assert!(!crate::dialogs::settings_open(&h.ctx, "comb_settings"), "Esc closed the popover");
    assert!(h.state().fitting() && !cancelled(&h), "the fit runs on: {}", h.state().status);
    key(&mut h, egui::Key::Escape, NONE);
    finish(&mut h);
    assert!(h.state().status.starts_with("Cancelled "), "the next Esc cancels the fit: {}", h.state().status);
}

/// A settings popover of the legend strip holds the keys as every popover
/// does: Z and Delete wait while it is open. A click elsewhere closes it,
/// and they are the window's again, Delete also where the log does not
/// have the keys. Review findings 72, 73, 85.
#[test]
fn a_legend_popover_holds_the_keys_until_a_click_elsewhere() {
    let mut h = three_fits();
    h.state_mut().projects.selected = [Row::Run(2)].into_iter().collect();
    h.run_steps(2);
    let arrow = rects_of(&h, "Curvature comb settings").into_iter().next().expect("the comb's arrow in the legend strip");
    click_at(&mut h, arrow.center().x, arrow.center().y);
    assert!(crate::dialogs::legend_popover_open(&h.ctx), "the comb's settings are open");
    key(&mut h, egui::Key::Z, NONE);
    key(&mut h, egui::Key::Delete, NONE);
    h.run_steps(2);
    assert!(h.state().worst_zoom.is_none() && h.state().dialog.is_none(), "the keys are the popover's");
    let title = h.state().regions.title;
    click_at(&mut h, title.center().x, title.center().y);
    assert!(!crate::dialogs::legend_popover_open(&h.ctx), "a click elsewhere closed the popover");
    key(&mut h, egui::Key::Z, NONE);
    h.run_steps(2);
    assert!(h.state().worst_zoom.is_some(), "Z zoomed to the worst point");
    assert!(!h.ctx.memory(|m| m.has_focus(crate::log::table_focus())), "the log does not have the keys: a click on the sheet does not give them to it");
    key(&mut h, egui::Key::Delete, NONE);
    h.run_steps(2);
    match &h.state().dialog {
        Some(Dialog::Confirm(c)) => assert!(c.message.starts_with("Delete run 2 of naca2412?"), "{}", c.message),
        _ => panic!("Delete asks"),
    }
}

/// Esc in the log's filter clears what was typed there, and the
/// comparison of the selected runs goes on. Review finding 74.
#[test]
fn esc_in_the_filter_clears_it_and_the_comparison_stays() {
    let mut h = three_fits();
    compare_three(&mut h);
    key(&mut h, egui::Key::F, egui::Modifiers::COMMAND);
    h.run_steps(2);
    type_text(&mut h, "varpro");
    assert_eq!(h.state().explorer.grid.filters.text, "varpro");
    key(&mut h, egui::Key::Escape, NONE);
    h.run_steps(2);
    let app = h.state();
    assert_eq!(app.explorer.grid.filters.text, "", "Esc cleared the filter");
    assert!(app.comparing.any() && app.projects.selected.len() == 3, "still comparing: {:?}, {}", app.projects.selected, app.status);
}

/// Esc in the log's filter while a fit runs clears the filter, and a
/// second Esc in the empty filter gives the log the keys back; the fit
/// runs on. Then Esc, no field having the keys, cancels it. Review
/// finding 74.
#[test]
fn esc_in_the_filter_leaves_the_running_fit() {
    let (mut h, _) = naca_airfoils(&["2412"]);
    start_held_fit(&mut h);
    key(&mut h, egui::Key::F, egui::Modifiers::COMMAND);
    type_text(&mut h, "var");
    assert_eq!(h.state().explorer.grid.filters.text, "var");
    key(&mut h, egui::Key::Escape, NONE);
    assert_eq!(h.state().explorer.grid.filters.text, "", "Esc cleared the filter");
    key(&mut h, egui::Key::Escape, NONE);
    assert!(h.state().fitting() && !cancelled(&h), "the filter's Esc cancelled nothing: {}", h.state().status);
    assert!(h.ctx.memory(|m| m.has_focus(crate::log::table_focus())), "the empty filter gave the log the keys");
    key(&mut h, egui::Key::Escape, NONE);
    finish(&mut h);
    assert!(h.state().status.starts_with("Cancelled "), "Esc from the log cancels the fit: {}", h.state().status);
}

/// Esc in a settings field drops what was typed into it; the comparison
/// goes on. Review finding 74.
#[test]
fn esc_in_a_settings_field_leaves_the_comparison() {
    let mut h = three_fits();
    compare_three(&mut h);
    let field = control(&h, "Control points");
    click_at(&mut h, field.left() + 20.0, field.center().y);
    type_text(&mut h, "3");
    key(&mut h, egui::Key::Escape, NONE);
    h.run_steps(2);
    let app = h.state();
    assert!(app.comparing.any() && app.projects.selected.len() == 3, "still comparing: {:?}", app.projects.selected);
    assert_eq!(app.settings.control_points.value.value, 12, "Esc dropped the 3 typed");
}

/// With the log hidden, Alt+R opens the Runs menu and leaves the log
/// hidden: Alt and a letter is the menus'. Review finding 73.
#[test]
fn alt_r_opens_the_runs_menu_with_the_log_hidden() {
    let mut h = three_fits();
    h.state_mut().set_explorer_visible(false);
    h.ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
    h.run_steps(3);
    key(&mut h, egui::Key::R, egui::Modifiers::ALT);
    h.run_steps(3);
    assert!(!h.state().explorer_visible, "the log stays hidden");
    assert!(shows(&h, "Shown columns"), "the Runs menu is open");
}

/// Alt+R with Alt let go in the frame of the press opens Runs as well:
/// whether a key came with Alt is the press's own, not the frame's last
/// state, and the log stays hidden. Review finding 73.
#[test]
fn alt_let_go_in_the_frame_of_the_press_still_opens_the_menu() {
    let mut h = three_fits();
    h.state_mut().set_explorer_visible(false);
    h.ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
    h.run_steps(3);
    alt_in_one_frame(&mut h, egui::Key::R);
    h.run_steps(3);
    assert!(!h.state().explorer_visible, "the log stays hidden");
    assert!(shows(&h, "Shown columns"), "the Runs menu is open");
}

/// Z zooms the profile to the worst point and back; in German, Z in the
/// open Datei menu is the menu's (Zuletzt geöffnet), and the profile does
/// not zoom. Review finding 73.
#[test]
fn a_letter_in_an_open_menu_is_the_menu_s() {
    let mut h = three_fits();
    h.ctx.memory_mut(|m| m.request_focus(crate::log::table_focus()));
    h.run_steps(2);
    key(&mut h, egui::Key::Z, NONE);
    h.run_steps(2);
    assert!(h.state().worst_zoom.is_some(), "Z zooms to the worst point");
    key(&mut h, egui::Key::Z, NONE);
    h.run_steps(2);
    assert!(h.state().worst_zoom.is_none(), "Z again zooms back");
    h.state_mut().set_language(crate::i18n::Language::German);
    h.run_steps(3);
    alt(&mut h, egui::Key::D);
    h.run_steps(2);
    assert!(shows(&h, "Beenden"), "Alt+D opened Datei");
    key(&mut h, egui::Key::Z, NONE);
    h.run_steps(3);
    let zoomed = h.state().worst_zoom.is_some();
    h.state_mut().set_language(crate::i18n::Language::English);
    assert!(!zoomed, "Z in the open menu left the profile as it was");
}

/// In German, Alt+B over the open Datei menu opens Bearbeiten: an item
/// takes its letter only without Alt, so Beenden does not quit. In
/// English, Alt+F over the open Fit menu opens File and fits nothing.
/// Review finding 77.
#[test]
fn alt_and_another_menu_s_letter_opens_that_menu() {
    let (mut h, _) = naca_airfoils(&["2412"]);
    h.state_mut().set_language(crate::i18n::Language::German);
    h.run_steps(3);
    let first = alt(&mut h, egui::Key::D);
    h.run_steps(2);
    assert!(!first && shows(&h, "Beenden"), "Alt+D opened Datei");
    let closed = alt(&mut h, egui::Key::B);
    h.run_steps(2);
    let (beenden, optionen) = (shows(&h, "Beenden"), shows(&h, "Optionen..."));
    h.state_mut().set_language(crate::i18n::Language::English);
    h.run_steps(3);
    assert!(!closed, "Alt+B chose no item: the window was not told to close");
    assert!(optionen && !beenden, "Alt+B opened Bearbeiten in place of Datei");
    key(&mut h, egui::Key::Escape, NONE);
    h.run_steps(2);
    alt(&mut h, egui::Key::I);
    h.run_steps(2);
    assert!(shows(&h, "Fit all airfoils"), "Alt+I opened Fit");
    alt(&mut h, egui::Key::F);
    h.run_steps(3);
    assert!(!h.state().fitting() && h.state().projects.runs().is_empty(), "Alt+F started no fit");
    assert!(shows(&h, "Open folder of airfoils...") && !shows(&h, "Fit all airfoils"), "Alt+F opened File in place of Fit");
}

/// In German, with Datei open, Alt+B whose Alt is let go in the frame of
/// the press opens Bearbeiten too and chooses no item: Beenden does not
/// quit. Review finding 77.
#[test]
fn alt_let_go_in_the_frame_of_another_menu_s_letter_chooses_no_item() {
    let (mut h, _) = naca_airfoils(&["2412"]);
    h.state_mut().set_language(crate::i18n::Language::German);
    h.run_steps(3);
    alt(&mut h, egui::Key::D);
    h.run_steps(2);
    assert!(shows(&h, "Beenden"), "Alt+D opened Datei");
    let closed = alt_in_one_frame(&mut h, egui::Key::B);
    h.run_steps(2);
    let (beenden, optionen) = (shows(&h, "Beenden"), shows(&h, "Optionen..."));
    h.state_mut().set_language(crate::i18n::Language::English);
    h.run_steps(3);
    assert!(!closed, "Alt+B chose no item: the window was not told to close");
    assert!(optionen && !beenden, "Alt+B opened Bearbeiten in place of Datei");
}

/// Down in a menu opened with Alt and its letter moves in the menu, not
/// in the log behind it; once the menu is closed the log has the keys
/// again. Review finding 75.
#[test]
fn the_arrows_of_a_menu_opened_by_its_key_stay_in_the_menu() {
    let mut h = three_fits();
    h.ctx.memory_mut(|m| m.request_focus(crate::log::table_focus()));
    h.run_steps(2);
    let before = (h.state().projects.selected.clone(), h.state().shown_run());
    alt(&mut h, egui::Key::E);
    h.run_steps(2);
    assert!(shows(&h, "Preferences..."), "Alt+E opened Edit");
    for _ in 0..2 {
        key(&mut h, egui::Key::ArrowDown, NONE);
        h.run_steps(2);
    }
    let after = (h.state().projects.selected.clone(), h.state().shown_run());
    assert_eq!(after, before, "the log behind the menu did not move");
    let focused = h.ctx.memory(|m| m.focused());
    assert!(focused.is_some() && focused != Some(crate::log::table_focus()) && shows(&h, "Preferences..."), "an item of the open menu has the keys");
    key(&mut h, egui::Key::Escape, NONE);
    h.run_steps(3);
    assert!(!egui::Popup::is_any_open(&h.ctx), "Esc closed the menu");
    assert!(h.ctx.memory(|m| m.has_focus(crate::log::table_focus())), "the log has the keys again");
}

/// A number typed into a field and not entered is taken before an item of
/// a menu opened and chosen by its keys acts: Alt+I, F fits with it, and
/// the F is not typed into the field. Review finding 75.
#[test]
fn a_number_typed_is_taken_before_a_menu_item_chosen_by_its_keys() {
    let (mut h, _) = naca_airfoils(&["2412"]);
    let field = control(&h, "Control points");
    click_at(&mut h, field.left() + 20.0, field.center().y);
    key(&mut h, egui::Key::A, egui::Modifiers::COMMAND);
    type_text(&mut h, "14");
    alt(&mut h, egui::Key::I);
    h.run_steps(2);
    assert!(shows(&h, "Fit all airfoils"), "Alt+I opened Fit");
    press(&mut h, egui::Key::F, NONE);
    h.run_steps(2);
    assert!(h.state().fitting() || !h.state().projects.runs().is_empty(), "F chose Fit spline");
    finish(&mut h);
    let fitted = h.state().projects.runs().last().map(|r| r.spline_config.num_control_points);
    assert_eq!(fitted, Some(14), "the fit has the 14 typed");
    assert_eq!(h.state().settings.control_points.value.value, 14);
}

/// With a row's menu open (run 2's, run 1 selected), the keys are the
/// menu's: Delete asks nothing, Ctrl+C copies nothing, C does not switch
/// the log to its Chart and Down does not move in the log. Review
/// finding 85.
#[test]
fn keys_with_a_row_menu_open_leave_the_log_alone() {
    let mut h = three_fits();
    h.state_mut().projects.selected = [Row::Run(1)].into_iter().collect();
    h.run_steps(3);
    let cell = run_cell(&h, "2").expect("run 2 is listed");
    right_click_at(&mut h, cell.center());
    assert!(egui::Popup::is_any_open(&h.ctx), "run 2's menu is open");
    key(&mut h, egui::Key::Delete, NONE);
    h.run_steps(2);
    assert!(h.state().dialog.is_none(), "Delete asked nothing");
    assert!(!ctrl_c(&mut h), "Ctrl+C copied nothing");
    key(&mut h, egui::Key::C, NONE);
    h.run_steps(2);
    assert!(!h.state().explorer.chart, "C left the log's view");
    key(&mut h, egui::Key::ArrowDown, NONE);
    h.run_steps(2);
    assert_eq!(h.state().projects.selected, [Row::Run(1)].into_iter().collect(), "the selection stays");
    key(&mut h, egui::Key::Escape, NONE);
    h.run_steps(3);
    assert!(!egui::Popup::is_any_open(&h.ctx), "Esc closed the menu");
    assert_eq!(h.state().projects.runs().len(), 3, "no run was deleted");
}

/// The question before one run is deleted names it and its airfoil, and so
/// do its button and the status after, also where another airfoil is on
/// screen. Several are counted. Review findings 85 and 600.
#[test]
fn the_question_before_one_run_is_deleted_names_it() {
    let mut h = three_fits();
    h.state_mut().new_naca_airfoil("0012", 41, true);
    h.run_steps(2);
    h.state_mut().projects.selected = [Row::Run(2)].into_iter().collect();
    h.run_steps(2);
    h.state_mut().confirm_delete_runs();
    h.run_steps(2);
    match &h.state().dialog {
        Some(Dialog::Confirm(c)) => {
            assert!(c.message.starts_with("Delete run 2 of naca2412? "), "{}", c.message);
            assert_eq!((c.title.as_str(), c.accept.label.as_str()), ("Delete run", "Delete run 2"));
        }
        _ => panic!("Delete asks"),
    }
    answer(&mut h, "Delete run 2");
    assert_eq!(h.state().status, "Deleted run 2 of naca2412. Edit > Restore undoes this.");
    h.state_mut().projects.selected = [Row::Run(1), Row::Run(3)].into_iter().collect();
    h.state_mut().confirm_delete_runs();
    h.run_steps(2);
    answer(&mut h, "Delete 2 runs");
    assert_eq!(h.state().status, "Deleted 2 runs. Edit > Restore undoes this.");
}

/// Selected runs that a filter hides drop out of the selection, so no
/// command acts on them: Copy and Delete have nothing to act on. A closed
/// airfoil's runs drop out too. Review finding 84 (the owner's decision).
#[test]
fn runs_the_log_does_not_list_drop_out_of_the_selection() {
    let (mut h, keys) = naca_airfoils(&["2412", "4415"]);
    for n in [8usize, 10] {
        h.state_mut().settings.control_points.value.set(n);
        h.run_steps(2);
        h.state_mut().on_fit();
        finish(&mut h);
    }
    let all: Vec<Row> = h.state().projects.runs().iter().map(|r| Row::Run(r.number)).collect();
    assert_eq!(all.len(), 2);
    h.state_mut().projects.selected = all.iter().copied().collect();
    h.run_steps(2);
    key(&mut h, egui::Key::F, egui::Modifiers::COMMAND);
    type_text(&mut h, "nothing-matches-this");
    h.run_steps(2);
    assert!(h.state().projects.selected.is_empty(), "the hidden runs left the selection: {:?}", h.state().projects.selected);
    h.state_mut().confirm_delete_runs();
    h.run_steps(2);
    assert!(h.state().dialog.is_none() && h.state().projects.runs().len() == 2, "Delete has nothing to delete");
    assert!(h.state_mut().spline_plan().files.is_empty(), "nor Save splines anything to save");
    // The filter cleared, the airfoil's folder closed: its runs drop out.
    h.state_mut().change_filters(|filters| filters.clear());
    h.ctx.memory_mut(|m| m.request_focus(crate::log::table_focus()));
    h.run_steps(2);
    h.state_mut().projects.selected = all.iter().copied().collect();
    h.run_steps(2);
    assert_eq!(h.state().projects.selected.len(), 2, "both listed and selected");
    h.state_mut().toggle_airfoil(keys[1], false);
    h.run_steps(3);
    assert!(h.state().projects.selected.iter().all(|r| !all.contains(r)), "the closed folder's runs left the selection: {:?}", h.state().projects.selected);
}

/// A run that Edit > Restore deleted runs brings back where the filter
/// hides it is not selected, so Delete, Copy and Save splines agree that
/// there is nothing to act on; and a selected run that the filter hides
/// once the project has changed (its airfoil given another name) leaves
/// the selection too. Review finding 84 (the owner's decision).
#[test]
fn runs_a_restore_or_a_project_change_hides_are_not_selected() {
    let mut h = three_fits();
    h.state_mut().projects.selected = [Row::Run(3)].into_iter().collect();
    h.run_steps(2);
    h.state_mut().delete_selected_runs();
    h.run_steps(2);
    assert_eq!(h.state().projects.runs().len(), 2, "run 3 deleted");
    key(&mut h, egui::Key::F, egui::Modifiers::COMMAND);
    type_text(&mut h, "nothing-matches-this");
    h.state_mut().restore_deleted_runs();
    h.run_steps(3);
    assert_eq!(h.state().projects.runs().len(), 3, "run 3 is back");
    assert!(h.state().projects.selected.is_empty(), "the restored run the filter hides is not selected: {:?}", h.state().projects.selected);
    h.state_mut().confirm_delete_runs();
    h.run_steps(2);
    assert!(h.state().dialog.is_none(), "Delete has nothing to delete");
    assert!(h.state_mut().spline_plan().files.is_empty(), "Save splines has nothing to save");
    let (table, ctx) = (h.state_mut().table(), h.ctx.clone());
    assert!(!h.state_mut().copy_selected_runs(&ctx, &table), "Copy has nothing to copy");
    // The filter set to the airfoil's name lists run 2, selected; the
    // airfoil given another name, the filter hides it.
    h.state_mut().explorer.grid.filters.text = "2412".into();
    h.state_mut().filters_changed();
    h.state_mut().projects.selected = [Row::Run(2)].into_iter().collect();
    h.run_steps(2);
    assert!(h.state_mut().table().places.contains_key(&Row::Run(2)), "the filter lists run 2");
    let file = h.state_mut().projects.file.as_mut().expect("a project");
    let airfoil = std::sync::Arc::make_mut(&mut file.airfoils[0]);
    (airfoil.outline.name, airfoil.outline.filename) = ("renamed".into(), "renamed".into());
    h.state_mut().projects.touch();
    h.run_steps(3);
    assert!(h.state().projects.selected.is_empty(), "the run the filter hides now left the selection: {:?}", h.state().projects.selected);
}

/// Whether the item `label` of the open menu is available.
pub(crate) fn available(h: &Harness<'static, App>, label: &str) -> bool {
    let node = menu_item(h, label).unwrap_or_else(|| panic!("no item {label:?}"));
    !node.accesskit_node().is_disabled()
}

/// A dialog that opens with a key does not take that key for its own: a
/// menu item chosen with Enter opens its question each time it is chosen,
/// not only the first time in the session (inside the window, as in the
/// browser, the dialog is drawn in the frame of the key press).
#[test]
fn the_enter_that_opens_a_dialog_does_not_answer_it() {
    let (mut h, _) = naca_airfoils(&["2412", "0012"]);
    // With a run, whose removal is asked about.
    h.state_mut().on_fit();
    finish(&mut h);
    for round in 1..=3 {
        h.get_by_label("Edit").click();
        h.run_steps(3);
        h.get_by_label("Remove airfoil from project").focus();
        h.run_steps(2);
        key(&mut h, egui::Key::Enter, NONE);
        h.run_steps(3);
        assert!(matches!(h.state().dialog, Some(Dialog::Confirm(_))), "round {round}: the question is open");
        assert_eq!(h.state().projects.airfoils().len(), 2, "round {round}");
        key(&mut h, egui::Key::Escape, NONE);
        h.run_steps(4);
        assert!(h.state().dialog.is_none(), "round {round}: Esc cancels it");
    }
    // Enter pressed in the question open is its own.
    h.state_mut().confirm_remove_airfoil();
    h.run_steps(4);
    key(&mut h, egui::Key::Enter, NONE);
    h.run_steps(5);
    assert!(h.state().dialog.is_none(), "Enter answers the question that is open");
}

/// Behind a dialog inside the window (the browser) the menus are closed: Alt
/// and a menu's letter opens none, and a menu that was open as the dialog
/// opened is closed, so its letters choose nothing.
#[test]
fn no_menu_opens_or_stays_open_behind_a_dialog() {
    let (mut h, _) = naca_airfoils(&["2412"]);
    h.state_mut().on_fit();
    finish(&mut h);
    let runs = h.state().projects.runs().len();
    let cad = |h: &Harness<'static, App>| matches!(h.state().dialog, Some(Dialog::Cad(..)));
    // The Fit menu is open as Ctrl+E opens Export CAD.
    alt(&mut h, egui::Key::I);
    h.run_steps(2);
    assert!(egui::Popup::is_any_open(&h.ctx), "Alt+I opened Fit");
    key(&mut h, egui::Key::E, egui::Modifiers::COMMAND);
    h.run_steps(3);
    assert!(cad(&h), "Ctrl+E opened Export CAD");
    assert!(!egui::Popup::is_any_open(&h.ctx), "the menu closed");
    // Alt+I over the dialog.
    alt(&mut h, egui::Key::I);
    h.run_steps(2);
    assert!(!egui::Popup::is_any_open(&h.ctx), "no menu opens over the dialog");
    key(&mut h, egui::Key::F, NONE);
    h.run_steps(2);
    assert!(cad(&h) && !h.state().fitting() && h.state().projects.runs().len() == runs, "no item ran");
    // The dialog gone, the menus open again.
    key(&mut h, egui::Key::Escape, NONE);
    h.run_steps(3);
    alt(&mut h, egui::Key::I);
    h.run_steps(2);
    assert!(egui::Popup::is_any_open(&h.ctx));
}

/// Preferences inside the window (the browser), dragged over the settings
/// column, is not the column: Ctrl+Z in it undoes no fit setting.
#[test]
fn undo_in_preferences_over_the_settings_column_is_not_the_settings() {
    let (mut h, _) = naca_airfoils(&["2412"]);
    h.state_mut().settings.control_points.value.set(17);
    h.run_steps(3);
    let column = h.state().sidebar_rect;
    h.state_mut().open_preferences();
    h.run_steps(5);
    let title = h.get_by_role(egui::accesskit::Role::Window).rect().center_top() + egui::vec2(0.0, crate::theme::size::INSET + 6.0);
    let focused = |h: &Harness<'static, App>| h.ctx.memory(|m| m.focused()).and_then(|id| h.ctx.read_response(id)).expect("a control of Preferences has the keys").rect;
    let by = column.center() - focused(&h).center();
    drag(&mut h, title, title + egui::vec2(by.x, 0.0));
    h.run_steps(3);
    assert!(column.contains(focused(&h).center()), "{:?} over {column:?}", focused(&h));
    key(&mut h, egui::Key::Z, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(h.state().settings.control_points.value.value, 17, "no setting undone");
    // Preferences closed, the same key is the settings'.
    h.state_mut().preferences = None;
    h.run_steps(3);
    key(&mut h, egui::Key::Z, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_ne!(h.state().settings.control_points.value.value, 17);
}

/// A modal dialog inside the window (the browser) has the keys though the
/// message log was open as it opened: Down moves the row of the load
/// window's files and Esc closes the window. Review finding 892.
#[test]
fn the_message_log_closes_as_a_dialog_opens() {
    let (_dir, files) = crate::ui_tests::airfoil_folder();
    let mut h = harness();
    h.run_steps(2);
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Messages").click();
    h.run_steps(3);
    assert!(h.state().messages.open);
    h.state_mut().open_airfoil_paths(&files);
    h.run_steps(4);
    assert_eq!(crate::ui_tests::load_many_window(&h).selected, 0);
    assert!(!h.state().messages.open, "nothing stays open behind it");
    key(&mut h, egui::Key::ArrowDown, NONE);
    h.run_steps(2);
    assert_eq!(crate::ui_tests::load_many_window(&h).selected, 1, "Down is the list's");
    key(&mut h, egui::Key::Escape, NONE);
    h.run_steps(3);
    assert!(h.state().dialog.is_none(), "the first Esc closes the dialog");
}

/// The notice that floats over the profile comes up under Preferences and
/// Keyboard shortcuts, which are inside the window in the browser.
#[test]
fn the_floating_notice_comes_up_under_the_windows() {
    let mut h = harness_of(1100.0, 950.0);
    h.state_mut().new_naca_airfoil("4415", 41, true);
    h.state_mut().set_report_column(false);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    {
        let s = &mut h.state_mut().settings;
        (s.tolerance_goal, s.auto_tolerance, s.tolerance) = (true, false, 1e-9);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    let notice = h.state().regions.notice.expect("the run that missed its tolerance has a notice");
    let missed = h.state().shown_run().expect("a run is shown");
    let plain = h.state().projects.runs().iter().map(|r| r.number).find(|n| *n != missed).expect("the first run");
    h.state_mut().select_run(Row::Run(plain));
    h.run_steps(3);
    assert_eq!(h.state().regions.notice, None, "the first run has none");
    h.state_mut().shortcuts_to_front();
    h.run_steps(5);
    let window = egui::Id::unique(("dialog", crate::dialogs::SHORTCUTS));
    let over = h.ctx.memory(|m| m.area_rect(window)).expect("Keyboard shortcuts is open").intersect(notice);
    assert!(over.is_positive(), "it lies over the notice's place: {over:?}");
    h.state_mut().select_run(Row::Run(missed));
    h.run_steps(4);
    assert!(h.state().regions.notice.is_some());
    assert_eq!(h.ctx.layer_id_at(over.center()).map(|l| l.id), Some(window), "Keyboard shortcuts is above the notice");
}

/// A duration changed in Preferences is stored alone: the other, 0 while the
/// browser asks for reduced motion, stays stored as the user set it.
#[test]
fn a_duration_changed_leaves_the_other_stored_as_it_was() {
    let mut h = harness();
    h.state_mut().set_motion([200, 300, 0]);
    // As a page that is opened with reduced motion begins.
    (h.state_mut().scroll_ms, h.state_mut().zoom_ms) = (0, 0);
    let stored = |h: &Harness<'static, App>| (h.state().store.int("motion/scroll_ms", -1), h.state().store.int("motion/zoom_ms", -1));
    h.state_mut().set_motion([100, 0, 0]);
    assert_eq!((h.state().scroll_ms, h.state().zoom_ms), (100, 0));
    assert_eq!(stored(&h), (100, 300));
    // The Default button sets both, and stores both.
    h.state_mut().set_motion([crate::app::DEFAULT_SCROLL_MS, crate::app::DEFAULT_ZOOM_MS, 0]);
    assert_eq!(stored(&h), (crate::app::DEFAULT_SCROLL_MS as i64, crate::app::DEFAULT_ZOOM_MS as i64));
}

/// The digits of the start page's recent files are the window's: with a
/// menu open they open none behind it, nor with Alt. Review finding 839.
#[test]
fn a_digit_with_a_menu_open_opens_no_recent_file() {
    let mut h = harness();
    h.state_mut().store.set_recent_files(&["Z:/no/such/one.dat".to_string()]);
    h.run_steps(3);
    let status = h.state().status.clone();
    h.get_by_label("File").click();
    h.run_steps(3);
    assert!(egui::Popup::is_any_open(&h.ctx), "the File menu");
    press(&mut h, egui::Key::Num1, NONE);
    assert_eq!(h.state().status, status, "with the menu open");
    key(&mut h, egui::Key::Escape, NONE);
    h.run_steps(3);
    assert!(!egui::Popup::is_any_open(&h.ctx));
    alt(&mut h, egui::Key::Num1);
    assert_eq!(h.state().status, status, "with Alt");
    press(&mut h, egui::Key::Num1, NONE);
    assert_ne!(h.state().status, status, "alone it opens the file");
}

/// In Mixing, which shows neither the airfoil Fitting has on screen nor its
/// settings, the Fit menu's three fits say that they are Fitting's, also
/// while a fit runs. Review finding 833.
#[test]
fn the_fits_of_the_fit_menu_are_fitting_s_alone() {
    let (mut h, _) = naca_airfoils(&["2412", "4415"]);
    h.state_mut().projects.selected = [Row::Airfoil(h.state().projects.airfoils()[0].key)].into_iter().collect();
    let whys = |h: &mut Harness<'static, App>| {
        let app = h.state_mut();
        [Command::FitSpline.why_not(app), app.fit_all_why_not().map(str::to_string), app.fit_selected_why_not().map(str::to_string)]
    };
    assert_eq!(whys(&mut h), [None, None, None], "in Fitting");
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    let only = || Some("Only available in Fitting".to_string());
    assert_eq!(whys(&mut h), [only(), only(), only()], "in Mixing");
    // The menu's items: not available, and their letters fit nothing.
    alt(&mut h, egui::Key::I);
    h.run_steps(2);
    for item in ["Fit spline", "Fit all 2 airfoils"] {
        assert!(h.get_by_label(item).accesskit_node().is_disabled(), "{item}");
    }
    press(&mut h, egui::Key::F, NONE);
    h.run_steps(2);
    assert!(!h.state().fitting() && h.state().projects.runs().is_empty(), "no fit started");
    key(&mut h, egui::Key::Escape, NONE);
    h.state_mut().set_mode(Mode::Fitting);
    start_held_fit(&mut h);
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(2);
    assert_eq!(whys(&mut h), [only(), only(), only()], "in Mixing while a fit runs");
}
