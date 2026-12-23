//! What the window says, in English and German: that its dialogs, menus and
//! statuses say what is so, in the window's language, and have the room.

use eframe::egui;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

use crate::app::{App, Command};
use crate::dialogs::{CadChoice, Dialog};
use crate::explorer::Row;
use crate::i18n::Language;
use crate::key_owner_tests::{long_fit, three_fits};
use crate::mixing_tests::{texts_in, tooltips_at};
use crate::runs::XAxis;
use crate::ui_tests::{dialogs_in_own_windows, finish, harness, naca_airfoils, own_window_buttons, own_windows_as_asked, rects_of, shot, sweep_counts, three_airfoils};

fn select(h: &mut Harness<'static, App>, rows: impl IntoIterator<Item = Row>) {
    h.state_mut().projects.selected = rows.into_iter().collect();
    h.state_mut().refresh_comparison();
    h.run_steps(3);
}

/// The dialog open over the window.
fn dialog_rect(h: &Harness<'static, App>) -> egui::Rect {
    h.ctx.memory(|m| m.areas().top_layer_id(egui::Order::Foreground).and_then(|l| m.area_rect(l.id))).expect("a dialog")
}

/// The library refuses a CAD export in the window's language: here a chord
/// so long that an airfoil beside the origin has no finite coordinates.
/// Review finding 601.
#[test]
fn a_refused_cad_export_gives_its_reason_in_german() {
    let dir = tempfile::tempdir().unwrap();
    crate::actions::SAVE_INTO.with(|f| *f.borrow_mut() = Some(dir.path().to_path_buf()));
    let (mut h, _) = naca_airfoils(&["2412"]);
    let mut beside = h.state().stored_outline().unwrap().clone();
    beside.coordinates.iter_mut().for_each(|q| q.x += 5.0);
    assert!(h.state_mut().set_airfoil(beside, "", crate::actions::Loading::plain(crate::actions::Origin::Created)));
    h.state_mut().set_language(Language::German);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    for format in 0..3 {
        h.state_mut().export_cad(CadChoice { format, units: "mm", scale: 1e308, merge: false, close_te: false });
        let status = h.state().status.clone();
        assert!(status.contains("nicht") && !status.contains("Cannot"), "{status}");
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0, "nothing written");
    crate::actions::SAVE_INTO.with(|f| *f.borrow_mut() = None);
}

/// Save splines of the selected runs, Copy and Delete say what is missing:
/// a run in the project, a selection, or a run of what is selected; in
/// Mixing a stored mix. Review finding 602.
#[test]
fn what_acts_on_selected_runs_says_what_is_missing() {
    let why = |h: &mut Harness<'static, App>, c: Command| c.why_not(h.state_mut());
    let of_selected = [Command::SaveSplines, Command::Copy, Command::Delete];
    let no_runs = Some("No runs yet: fit an airfoil first".to_string());
    let mut h = harness();
    h.run_steps(2);
    assert_eq!(of_selected.map(|c| why(&mut h, c)), [no_runs.clone(), no_runs.clone(), no_runs.clone()], "an empty project");
    let (mut h, ids) = naca_airfoils(&["2412", "0012"]);
    select(&mut h, []);
    assert_eq!(of_selected.map(|c| why(&mut h, c)), [no_runs.clone(), no_runs.clone(), no_runs.clone()], "no airfoil fitted");
    // Selected, an airfoil's row can be copied and the airfoil removed.
    select(&mut h, [Row::Airfoil(ids[0])]);
    assert_eq!(of_selected.map(|c| why(&mut h, c)), [no_runs, None, None]);
    h.state_mut().on_fit();
    finish(&mut h);
    let fitted = h.state().projects.current.unwrap();
    let other = ids.iter().copied().find(|k| *k != fitted).unwrap();
    select(&mut h, []);
    let first = Some("Select runs in the log first".to_string());
    assert_eq!(of_selected.map(|c| why(&mut h, c)), [first.clone(), first.clone(), first]);
    select(&mut h, [Row::Airfoil(other)]);
    assert_eq!(why(&mut h, Command::SaveSplines).as_deref(), Some("The selected airfoils have no run yet"));
    // The command says it on the status line and opens no picker.
    h.state_mut().on_save_selected_splines();
    assert_eq!(h.state().status, "The selected airfoils have no run yet");
    select(&mut h, [Row::Airfoil(other), Row::Airfoil(fitted)]);
    assert_eq!(why(&mut h, Command::SaveSplines), None, "one of them has a run");
    h.state_mut().set_mode(crate::mixing::Mode::Mixing);
    h.run_steps(3);
    assert_eq!(why(&mut h, Command::SaveSplines).as_deref(), Some("No mixes in the project yet"));
}

/// The note of a rule under a setting does not stay in the language it was
/// written in. Review finding 657.
#[test]
fn a_change_of_language_drops_the_notes_under_the_settings() {
    let (mut h, _) = naca_airfoils(&["2412"]);
    h.state_mut().settings.continuity.order = 3;
    h.run_steps(2);
    h.state_mut().settings.degree.value.set(2);
    h.run_steps(3);
    let noted = h.state().adjusted.clone();
    assert!(!noted.is_empty() && h.query_by_label(&noted[0].1).is_some(), "{noted:?}");
    h.state_mut().set_language(Language::German);
    h.run_steps(3);
    assert!(h.query_by_label(&noted[0].1).is_none(), "{noted:?} in a German window");
}

/// What does the same as a menu's item is named by the item's own text,
/// its access key's mark left out, in both languages. Review finding 603.
#[test]
fn a_button_is_named_as_the_menu_item_it_repeats() {
    let en = crate::i18n::ThreadLocale::new(crate::i18n::Locale::En);
    assert_eq!(crate::i18n::unmarked("menu-load-settings"), "Load settings");
    assert_eq!(crate::i18n::unmarked("menu-open"), "Open...");
    assert_eq!(crate::i18n::unmarked("mixing-menu-duplicate-selected"), "Duplicate mix");
    drop(en);
    let _de = crate::i18n::ThreadLocale::new(crate::i18n::Locale::De);
    assert_eq!(crate::i18n::unmarked("menu-open"), "Öffnen...");
}
