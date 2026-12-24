//! What the window says, in English and German: that its dialogs, menus and
//! statuses say what is so, in the window's language, and have the room.

use eframe::egui;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

use crate::app::{App, Command};
use crate::dialogs::{CadChoice, Dialog};
use crate::explorer::Row;
use crate::i18n::Language;
use crate::key_owner_tests::three_fits;
use crate::mixing_tests::{texts_in, tooltips_at};
use crate::runs::XAxis;
use crate::messages::Kind;
use crate::test_support::start_held_fit;
use crate::theme::Glyph;
use crate::ui_tests::{dialogs_in_own_windows, finish, harness, key, naca_airfoils, own_window_buttons, own_windows_as_asked, rects_of, shot, small_project, sweep_counts, three_airfoils};
use spline_airfoil_designer::project::AirfoilKey;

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

/// Save splines of the selected runs and Copy say what is missing: a run
/// in the project, a selection, or a run of what is selected; in Mixing a
/// stored mix. Review finding 602. Delete, which takes airfoils too, asks
/// for either. Review finding 585.
#[test]
fn what_acts_on_selected_runs_says_what_is_missing() {
    let why = |h: &mut Harness<'static, App>, c: Command| c.why_not(h.state_mut());
    let of_selected = [Command::SaveSplines, Command::Copy, Command::Delete];
    let no_runs = Some("No runs yet: fit an airfoil first".to_string());
    let mut h = harness();
    h.run_steps(2);
    let no_airfoil = Some(crate::app::no_project().to_string());
    assert_eq!(of_selected.map(|c| why(&mut h, c)), [no_runs.clone(), no_runs.clone(), no_airfoil], "an empty project");
    let either = Some("Select runs or airfoils in the log first".to_string());
    let (mut h, ids) = naca_airfoils(&["2412", "0012"]);
    select(&mut h, []);
    assert_eq!(of_selected.map(|c| why(&mut h, c)), [no_runs.clone(), no_runs.clone(), either.clone()], "no airfoil fitted");
    // Selected, an airfoil's row can be copied and the airfoil removed.
    select(&mut h, [Row::Airfoil(ids[0])]);
    assert_eq!(of_selected.map(|c| why(&mut h, c)), [no_runs, None, None]);
    h.state_mut().on_fit();
    finish(&mut h);
    let fitted = h.state().projects.current.unwrap();
    let other = ids.iter().copied().find(|k| *k != fitted).unwrap();
    select(&mut h, []);
    let first = Some("Select runs in the log first".to_string());
    assert_eq!(of_selected.map(|c| why(&mut h, c)), [first.clone(), first, either]);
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

/// With airfoils selected that are not fitted the report names the one the
/// plots show; with runs of other airfoils alone it gives the reason once.
/// Review finding 604.
#[test]
fn the_selection_line_names_the_airfoil_shown_without_a_run() {
    let (mut h, ids) = three_airfoils();
    // naca4415, not fitted, is on the sheet.
    assert!(h.state().fit().is_none() && h.state().projects.current == Some(ids[2]));
    let line = |h: &mut Harness<'static, App>| h.state_mut().selection_line().unwrap();
    select(&mut h, [Row::Airfoil(ids[1]), Row::Airfoil(ids[2])]);
    assert_eq!(line(&mut h), "2 airfoils selected; the plots show naca4415, not fitted yet");
    h.state_mut().set_language(Language::German);
    assert_eq!(line(&mut h), "2 Profile ausgewählt; die Diagramme zeigen naca4415, noch nicht angepasst");
    h.state_mut().set_language(Language::English);
    // Of other airfoils alone: rows, then runs, then one with the airfoil.
    select(&mut h, [Row::Airfoil(ids[0]), Row::Airfoil(ids[1])]);
    assert_eq!(line(&mut h), "2 airfoils selected; the plots show none of them");
    h.state_mut().set_language(Language::German);
    assert_eq!(line(&mut h), "2 Profile ausgewählt; die Diagramme zeigen nichts davon");
    h.state_mut().set_language(Language::English);
    for key in &ids[..2] {
        h.state_mut().toggle_airfoil(*key, true);
    }
    select(&mut h, [Row::Run(1), Row::Run(2), Row::Run(3)]);
    assert_eq!(line(&mut h), "3 runs selected; the plots show none of them, as they are of other airfoils");
    select(&mut h, [Row::Run(1), Row::Airfoil(ids[2])]);
    assert_eq!(line(&mut h), "1 run and 1 airfoil selected; the plots show naca4415, not fitted yet; 1 of another airfoil is not drawn");
    // Fitted before, but no run of it shown: nothing says it is not fitted.
    h.state_mut().show(crate::app::Show::Airfoil(ids[1]));
    select(&mut h, [Row::Airfoil(ids[1]), Row::Airfoil(ids[2])]);
    assert_eq!(line(&mut h), "2 airfoils selected; the plots show naca0012");
}

/// While a fit runs the three runs compared are the nearest the run shown
/// before it, wherever the log's current row is, and the tooltip names that
/// run; with no run shown they are the first in the log. Review finding 658.
#[test]
fn the_runs_compared_are_the_nearest_the_run_the_text_names() {
    let mut h = three_fits();
    for n in [9usize, 11, 13] {
        h.state_mut().settings.control_points.value.set(n);
        h.run_steps(2);
        h.state_mut().on_fit();
        finish(&mut h);
    }
    let table = h.state_mut().table();
    let listed: Vec<Row> = table.order.iter().copied().filter(|r| matches!(r, Row::Run(_))).collect();
    assert_eq!(listed.len(), 6);
    let [first, .., last] = listed[..] else { unreachable!() };
    let Row::Run(shown) = last else { unreachable!() };
    h.state_mut().select_run(last);
    h.run_steps(2);
    h.state_mut().explorer.grid.current = Some(first);
    select(&mut h, listed.clone());
    h.state_mut().explorer.grid.current = Some(first);
    start_held_fit(&mut h);
    let drawn = |h: &Harness<'static, App>| h.state().comparing.rows.iter().map(|r| r.0).collect::<Vec<_>>();
    assert_eq!(drawn(&h), listed[3..], "the run shown before, and the nearest it");
    let tip = h.state().comparing.title_tooltip();
    assert!(tip.ends_with(&format!(", the 3 nearest run {shown} in the log.")), "{tip}");
    h.state_mut().cancel_now();
    finish(&mut h);
    h.state_mut().show(crate::app::Show::Failed("no".into(), Vec::new()));
    select(&mut h, listed.clone());
    h.state_mut().explorer.grid.current = Some(last);
    h.state_mut().projects.touch();
    h.run_steps(2);
    assert_eq!(drawn(&h), listed[..3]);
    let tip = h.state().comparing.title_tooltip();
    assert!(tip.ends_with(", the first 3 in the log."), "{tip}");
    let line = h.state_mut().selection_line().unwrap();
    assert!(line.ends_with(", the first 3 of 6 in the log"), "{line}");
}

/// Export CAD calls the chord of the airfoil it writes the chord. Review
/// finding 559.
#[test]
fn export_cad_asks_for_the_chord() {
    let mut h = three_fits();
    for (language, chord, scale) in [(Language::English, "Chord", "Scale"), (Language::German, "Profiltiefe", "Maßstab")] {
        h.state_mut().set_language(language);
        h.state_mut().on_export_cad();
        h.run_steps(4);
        assert_eq!([chord, scale].map(|label| texts_in(&h, dialog_rect(&h)).iter().filter(|(t, _)| t == label).count()), [1, 0], "{language:?}");
        shot(&mut h, &format!("export_cad_chord_{}", language.value()));
        h.state_mut().dialog = None;
        h.run_steps(2);
    }
}

/// Every question holds its row of buttons in its window, in English and German, however
/// many files, runs and airfoils it counts. Review finding 605.
#[test]
fn every_question_is_as_wide_as_its_buttons() {
    fn fits(h: &mut Harness<'static, App>, what: &str) {
        assert!(matches!(h.state().dialog, Some(Dialog::Confirm(_) | Dialog::CancelJob)), "{what}: no question, {}", h.state().status);
        h.run_steps(5);
        shot(h, &format!("question_{}", what.replace([' ', ','], "_")));
        dialogs_in_own_windows(h);
        h.run_steps(5);
        let (width, buttons) = own_window_buttons();
        assert!(buttons.len() >= 2, "{what}: {buttons:?}");
        let inset = crate::theme::size::INSET;
        for (label, at) in &buttons {
            assert!(at.min >= inset - 0.5 && at.max <= width - inset + 0.5, "{what}: {label} at {at:?} in a window {width} wide");
        }
        h.state_mut().dialog = None;
        h.run_steps(2);
        h.ctx.set_embed_viewports(true);
        h.run_steps(1);
    }
    own_windows_as_asked();
    let dir = tempfile::tempdir().unwrap();
    let (mut h, ids) = three_airfoils();
    // 1,303 runs and 133 airfoils: copies of those there are.
    {
        let file = h.state_mut().projects.file.as_mut().unwrap();
        let (run, airfoil) = (file.runs[0].clone(), file.airfoils[2].clone());
        let next = file.runs.iter().map(|r| r.number).max().unwrap() + 1;
        for k in 0..1_300 {
            let mut copy = (*run).clone();
            copy.number = next + k;
            file.runs.push(std::sync::Arc::new(copy));
        }
        for k in 0..130 {
            let mut copy = (*airfoil).clone();
            copy.key = spline_airfoil_designer::project::AirfoilKey(1000 + k);
            file.airfoils.push(std::sync::Arc::new(copy));
        }
        h.state_mut().projects.changed();
    }
    h.run_steps(3);
    for (language, name) in [(Language::English, "en"), (Language::German, "de")] {
        h.state_mut().set_language(language);
        h.run_steps(2);
        let airfoils: Vec<Row> = h.state().projects.airfoils().iter().map(|a| Row::Airfoil(a.key)).collect();
        for (what, rows) in [("one airfoil", vec![Row::Airfoil(ids[0])]), ("an airfoil without runs", vec![Row::Airfoil(ids[2])]), ("all airfoils", airfoils)] {
            select(&mut h, rows);
            h.state_mut().confirm_delete_runs();
            fits(&mut h, &format!("{name} delete {what}"));
        }
        h.state_mut().toggle_airfoil(ids[0], true);
        h.state_mut().switch_airfoil(ids[0]);
        h.state_mut().confirm_remove_airfoil();
        fits(&mut h, &format!("{name} remove airfoil"));
        h.state_mut().confirm_discard("", |_| {});
        fits(&mut h, &format!("{name} unsaved changes"));
        // Some, and all, of several spline files are there already.
        for (total, there) in [(3, 1), (3, 2), (3, 3), (1_300, 1_200)] {
            h.state_mut().projects.selected = h.state().projects.runs().iter().map(|r| Row::Run(r.number)).collect();
            let mut plan = h.state_mut().spline_plan();
            assert!(plan.files.len() >= total);
            plan.files.truncate(total);
            let folder = crate::actions::SplineFolder { shown: dir.path().display().to_string(), path: dir.path().to_path_buf() };
            h.state_mut().ask_and_save_splines(plan, folder, (0..total).map(|k| k < there).collect());
            fits(&mut h, &format!("{name} {there} of {total} files"));
        }
    }
    // The questions before a job of several fits is cancelled.
    let (mut h, _) = naca_airfoils(&["2412"]);
    for (language, name) in [(Language::English, "en"), (Language::German, "de")] {
        h.state_mut().set_language(language);
        sweep_counts(&mut h, 30, 60);
        h.state_mut().on_fit();
        h.run_steps(1);
        h.state_mut().dialog = Some(Dialog::CancelJob);
        fits(&mut h, &format!("{name} cancel sweep"));
        h.state_mut().cancel_now();
        finish(&mut h);
    }
}

/// Save fitted airfoil names the run whose curve it writes, as Export CAD
/// does. Review finding 606.
#[test]
fn save_fitted_airfoil_names_its_run() {
    let mut h = three_fits();
    h.state_mut().select_run(Row::Run(2));
    for (language, dat, cad) in [
        (Language::English, "Save the fitted curve of naca2412, run 2, as coordinates in a .dat file.", "Export the fitted curve of naca2412, run 2, as exact B-splines."),
        (Language::German, "Die angepasste Kurve von naca2412, Lauf 2, als Koordinaten in einer .dat-Datei speichern.", "Die angepasste Kurve von naca2412, Lauf 2, als exakte B-Splines exportieren."),
    ] {
        h.state_mut().set_language(language);
        h.state_mut().on_save_airfoil();
        h.run_steps(4);
        assert!(h.query_by_label(dat).is_some(), "{dat}");
        h.state_mut().on_export_cad();
        h.run_steps(4);
        assert!(h.query_by_label(cad).is_some(), "{cad}");
        h.state_mut().dialog = None;
        h.run_steps(2);
    }
}

/// The load window of a pasted airfoil speaks of no file. Review finding
/// 659.
#[test]
fn a_pasted_airfoil_with_mistakes_is_no_file() {
    let mut h = harness();
    h.run_steps(2);
    h.state_mut().paste_text("t\n1 0\n0.75 0.03\n0.5 0.05\n0.25 0.055\n0.1 0.04\n0 0\n0 0\n0.1 -0.04\n0.25 -0.055\n0.5 -0.05\n0.75 -0.03\n1 0\n");
    for (language, title) in [(Language::English, "Mistakes in the airfoil"), (Language::German, "Fehler im Profil")] {
        h.state_mut().set_language(language);
        h.run_steps(4);
        assert!(h.query_by_label(title).is_some(), "{title}");
    }
}

/// The Update window says where the release has no file for this computer.
/// Review finding 660.
#[test]
fn the_update_window_says_where_no_file_is_for_this_computer() {
    use crate::update::{Kind, Release, ReleaseFile, UpdateDialog};
    let mut h = harness();
    h.run_steps(2);
    let file = ReleaseFile { name: "9.9.9.msi".into(), url: "https://example.invalid/9.9.9.msi".into(), size: 4_700_000, kind: Kind::Msi };
    for (language, said) in [(Language::English, "This release has no file for this computer."), (Language::German, "Diese Version enthält keine Datei für diesen Computer.")] {
        h.state_mut().set_language(language);
        for file in [None, Some(file.clone())] {
            let none = file.is_none();
            let release = Release { version: "9.9.9".into(), notes: "- A line of the notes\n".repeat(80), file };
            h.state_mut().dialog = Some(Dialog::Update(UpdateDialog { release, download: None, failed: None }));
            h.run_steps(4);
            assert_eq!(h.query_by_label(said).is_some(), none, "{said}");
            shot(&mut h, &format!("update_file_{}_{none}", language.value()));
            let window = dialog_rect(&h);
            assert!(h.ctx.content_rect().shrink(crate::theme::size::DIALOG_CLEARANCE / 2.0 - 1.0).contains_rect(window), "{window:?}");
        }
    }
}

/// The reset icons of Preferences say why they are not available. Review
/// finding 661.
#[test]
fn the_reset_icons_of_preferences_say_why_they_are_dimmed() {
    let mut h = harness();
    h.state_mut().set_theme(None, Some(0));
    h.state_mut().set_motion([crate::app::DEFAULT_SCROLL_MS, crate::app::DEFAULT_ZOOM_MS, crate::app::DEFAULT_TRANSITION_MS]);
    h.state_mut().open_preferences();
    h.run_steps(4);
    let icon = |h: &Harness<'static, App>, name: &str| rects_of(h, name).into_iter().find(|r| r.width() == r.height()).unwrap().center();
    let (neutral, default) = (icon(&h, "Neutral"), icon(&h, "Default"));
    assert_eq!(tooltips_at(&mut h, neutral), ["The grays are neutral"]);
    assert_eq!(tooltips_at(&mut h, default), ["These are the default times"]);
    h.state_mut().preferences = None;
    h.state_mut().set_theme(None, Some(25));
    h.state_mut().set_motion([100, 100, 0]);
    h.state_mut().open_preferences();
    h.run_steps(3);
    assert_eq!(tooltips_at(&mut h, neutral), ["Reset to neutral grays"]);
    assert_eq!(tooltips_at(&mut h, default), ["Reset to 350 milliseconds scrolling, 650 milliseconds zooming, and 175 milliseconds transitions"]);
}

/// Restoring says what comes back in the words the removal said it in.
/// Review finding 560.
#[test]
fn restoring_says_what_the_removal_said() {
    let (mut h, ids) = three_airfoils();
    let remove_and_restore = |h: &mut Harness<'static, App>, rows: &[Row]| {
        select(h, rows.iter().copied());
        h.state_mut().remove_selected_airfoils();
        h.run_steps(2);
        let removed = h.state().status.clone();
        let item = Command::RestoreDeleted.text(h.state()).to_string();
        h.state_mut().restore_deleted_runs();
        h.run_steps(2);
        (removed, item, h.state().status.clone())
    };
    let after = " from the project. Edit > Restore undoes this.";
    for (rows, words, item, back) in [
        (vec![Row::Airfoil(ids[2])], "naca4415", "Restore &deleted naca4415", "naca4415"),
        (vec![Row::Airfoil(ids[1])], "naca0012 and its run", "Restore 1 &deleted run", "naca0012 and its run"),
        (vec![Row::Airfoil(ids[0]), Row::Airfoil(ids[1])], "2 airfoils and their 3 runs", "Restore 3 &deleted runs", "2 airfoils and their 3 runs"),
        (vec![Row::Airfoil(ids[1]), Row::Run(1)], "naca0012 and its run, and 1 other run,", "Restore 2 &deleted runs", "naca0012 and its run, and 1 other run"),
    ] {
        h.state_mut().toggle_airfoil(ids[0], true);
        h.run_steps(2);
        let said = remove_and_restore(&mut h, &rows);
        assert_eq!(said, (format!("Removed {words}{after}"), item.to_string(), format!("Restored {back}")));
    }
    // Two airfoils without runs: the menu names both too.
    h.state_mut().new_naca_airfoil("4412", 41, true);
    h.run_steps(2);
    let new = h.state().projects.current.unwrap();
    let said = remove_and_restore(&mut h, &[Row::Airfoil(ids[2]), Row::Airfoil(new)]);
    assert_eq!(said, (format!("Removed 2 airfoils{after}"), "Restore 2 &deleted airfoils".to_string(), "Restored 2 airfoils".to_string()));
    h.state_mut().set_language(Language::German);
    let said = remove_and_restore(&mut h, &[Row::Airfoil(ids[0]), Row::Airfoil(ids[1])]);
    assert_eq!(said.2, "2 Profile und ihre 3 Läufe wiederhergestellt");
}

/// A search deleted with a run is said when both come back, and its row
/// can be saved as the run it shows. Review findings 560, 602.
#[test]
fn restoring_names_the_searches_that_come_back() {
    let (mut h, _) = naca_airfoils(&["2412"]);
    h.state_mut().on_fit();
    finish(&mut h);
    {
        let s = &mut h.state_mut().settings;
        (s.tolerance_goal, s.auto_tolerance, s.tolerance) = (true, false, 2e-5);
    }
    h.run_steps(3);
    h.state_mut().on_fit();
    finish(&mut h);
    let search = Row::Search(h.state().projects.searches()[0].number);
    let runs = h.state().projects.runs().len();
    select(&mut h, [search]);
    assert_eq!(Command::SaveSplines.why_not(h.state_mut()), None, "the fit the search ended on");
    select(&mut h, [Row::Run(1), search]);
    h.state_mut().delete_selected_runs();
    h.run_steps(2);
    let what = format!("{runs} runs and 1 tolerance search");
    assert_eq!(h.state().status, format!("Deleted {what}. Edit > Restore undoes this."));
    h.state_mut().restore_deleted_runs();
    h.run_steps(2);
    assert_eq!(h.state().status, format!("Restored {what}"));
    assert_eq!((h.state().projects.runs().len(), h.state().projects.searches().len()), (runs, 1));
}

/// A column's name inside a sentence of the runs chart keeps its symbols:
/// only the first letter turns lower case, and only of a plain word. Every
/// column of the log. Review finding 607.
#[test]
fn a_columns_name_in_a_sentence_keeps_its_symbols() {
    let mut h = three_fits();
    for (k, column) in crate::runs::COLUMNS.iter().enumerate() {
        let app = h.state_mut();
        (app.explorer.x_axis, app.explorer.y_column) = (XAxis::Sorted, k);
        app.explorer.forget_points();
        app.refresh_comparison();
        let name = crate::log::column_label(k);
        let mut letters = name.chars();
        let (first, second) = (letters.next().unwrap(), letters.next().unwrap());
        let expected = if second.is_lowercase() { format!("{}{}", first.to_lowercase(), &name[first.len_utf8()..]) } else { name.to_string() };
        assert_eq!(app.comparison.x_label, format!("Runs sorted by {expected}"), "{}", column.name);
    }
}

/// Load settings says that it loaded, and the tolerance as the settings
/// column writes it. Review finding 608.
#[test]
fn load_settings_says_that_it_loaded_them() {
    let (mut h, _) = naca_airfoils(&["2412"]);
    {
        let s = &mut h.state_mut().settings;
        (s.tolerance_goal, s.auto_tolerance, s.tolerance) = (true, false, 2e-5);
    }
    h.run_steps(3);
    h.state_mut().on_fit();
    finish(&mut h);
    let search = h.state().projects.searches()[0].number;
    let run = h.state().projects.runs()[0].number;
    for (language, of_search, of_run) in [
        (Language::English, "Loaded the settings of search 1 (tolerance 2e-05, from ", "Loaded the settings of run 1 (VarPro LM, degree 5, "),
        (Language::German, "Einstellungen von Suche 1 geladen (Toleranz 2e-05, ab ", "Einstellungen von Lauf 1 geladen (VarPro LM, Grad 5, "),
    ] {
        h.state_mut().set_language(language);
        h.state_mut().load_settings(Row::Search(search));
        assert!(h.state().status.starts_with(of_search), "{}", h.state().status);
        h.state_mut().load_settings(Row::Run(run));
        assert!(h.state().status.starts_with(of_run), "{}", h.state().status);
    }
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

/// Every item of the menu bar's menus has an access key that egui knows,
/// one of its own within its menu, and so has every menu in the bar, in
/// both languages, Fitting and Mixing. Review finding 570.
#[test]
fn every_item_of_the_menus_has_an_access_key_of_its_own() {
    let (mut h, _) = three_airfoils();
    let keys_of = |menu: &str, texts: &[&str]| {
        let mut taken = std::collections::HashMap::new();
        for text in texts {
            let key = crate::menu::access_key_code(text).unwrap_or_else(|| panic!("{menu}: {text} has no key"));
            if let Some(other) = taken.insert(key, text.to_string()) {
                panic!("{menu}: {text} and {other} share {key:?}");
            }
        }
    };
    for language in [Language::English, Language::German] {
        for mode in [crate::mixing::Mode::Fitting, crate::mixing::Mode::Mixing] {
            h.state_mut().set_language(language);
            h.state_mut().set_mode(mode);
            h.run_steps(2);
            keys_of("the bar", &App::MENUS.map(|(title, _)| crate::i18n::s(title)));
            for (title, menu) in App::MENUS {
                keys_of(crate::i18n::s(title), &menu(h.state_mut()).texts());
            }
        }
    }
}

/// Adds an airfoil `name` with 3 points before its nose and 20 behind it
/// (the nose in both), which can be cut into 5 sections, and into 7, but not
/// into 6.
fn add_lopsided(h: &mut Harness<'static, App>, name: &str) -> AirfoilKey {
    let lower = (1..20).map(|k| f64::from(k) / 19.0).map(|x| [x, -0.2 * x * (1.0 - x)]);
    let points = [[1.0, 0.0], [0.4, 0.05], [0.0, 0.0]].into_iter().chain(lower);
    let outline = spline_airfoil_designer::geometry::Outline {
        coordinates: points.map(|[x, y]| spline_airfoil_designer::Vec2::new(x, y)).collect(),
        filename: name.into(),
        name: name.into(),
        precision: 6,
    };
    assert!(h.state_mut().set_airfoil(outline, "", crate::actions::Loading::plain(crate::actions::Origin::Created)));
    h.run_steps(2);
    h.state().projects.current.expect("on the sheet")
}

fn errors(h: &Harness<'static, App>) -> Vec<String> {
    h.state().messages.shown(true).map(|m| m.text.clone()).collect()
}

/// An airfoil with too few points on one side for its sections is refused
/// with a count that works, as is every count below it, by Fit spline and,
/// in the airfoil's name, by a sweep of it. Review finding 609.
#[test]
fn too_few_points_on_a_side_come_with_the_sections_to_lower_to() {
    let mut h = harness();
    add_lopsided(&mut h, "lopsided");
    h.state_mut().settings.control_points.value.set(6);
    h.state_mut().settings.sections.value.set(8);
    h.run_steps(2);
    h.state_mut().on_fit();
    assert_eq!(h.state().status, "lopsided has too few points on one side of its leading edge for 8 sections. Lower Sections to 5 or fewer.");
    let outline = h.state().stored_outline().unwrap().clone();
    assert!((1..=5).all(|count| outline.cut(count).is_ok()) && outline.cut(6).is_err());
    h.state_mut().set_language(Language::German);
    h.state_mut().on_fit();
    assert_eq!(h.state().status, "lopsided hat auf einer Seite der Vorderkante zu wenige Punkte für 8 Abschnitte. „Abschnitte“ auf höchstens 5 verringern.");
    h.state_mut().set_language(Language::English);
    // A sweep of the sections.
    {
        let s = &mut h.state_mut().settings;
        s.tolerance_goal = false;
        s.degree.value.set(2);
        s.continuity.order = 1;
        s.control_points.value.set(3);
        s.sections.value.set(5);
        s.sections.toggle(true);
        s.sections.end.set(6);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    let said = "6 sections: lopsided has too few points on one side of its leading edge for 6 sections. Lower Sections to 5 or fewer.";
    assert!(errors(&h).iter().any(|e| e == said), "{:?}", errors(&h));
}

/// The end of a job of several fits says of the lines of the message log
/// whether it lists them all: also one said again, which joins the line it
/// repeats; and it counts an airfoil a step of which failed before the job
/// was cancelled inside it. Review finding 610.
#[test]
fn a_jobs_end_counts_the_lines_of_its_failures() {
    let mut h = harness();
    let first = add_lopsided(&mut h, "a");
    add_lopsided(&mut h, "b");
    h.state_mut().switch_airfoil(first);
    h.state_mut().settings.control_points.value.set(6);
    h.state_mut().settings.sections.value.set(8);
    h.run_steps(2);
    h.state_mut().on_fit();
    assert_eq!(errors(&h).len(), 1);
    h.state_mut().fit_airfoils(false);
    finish(&mut h);
    let status = h.state().status.clone();
    assert!(status.starts_with("Fitted 0 airfoils in ") && status.ends_with(" (2 failed). The message log lists them."), "{status}");
    assert_eq!(errors(&h).len(), 3, "a's line, b's and the end: {:?}", errors(&h));
    // A sweep of 6 and 7 sections: the first cannot be cut, and Cancel comes
    // in the fit of the second.
    {
        let s = &mut h.state_mut().settings;
        s.tolerance_goal = false;
        s.degree.value.set(2);
        s.continuity.order = 1;
        s.control_points.value.set(3);
        s.sections.value.set(6);
        s.sections.toggle(true);
        s.sections.end.set(7);
    }
    h.state_mut().live_mode = crate::job::LiveMode::Detailed;
    h.run_steps(2);
    h.state_mut().fit_airfoils(false);
    h.state().running.as_ref().expect("the second step runs").cancel();
    finish(&mut h);
    let status = h.state().status.clone();
    assert!(status.starts_with("Cancelled after ") && status.ends_with(": 0 of 2 airfoils fitted (1 failed). The message log lists them."), "{status}");
}

/// A sweep whose airfoil cannot be cut at a thousand steps in a row goes
/// through them and fits the next that can: each says why in the message
/// log, and the chart is drawn once for all of them. (Each step called
/// itself for the next, and a few hundred in a row overflowed the stack.)
/// Review finding 891.
#[test]
fn a_sweep_passes_a_thousand_steps_that_cannot_be_cut() {
    let mut h = harness();
    add_lopsided(&mut h, "lopsided");
    {
        let s = &mut h.state_mut().settings;
        s.tolerance_goal = false;
        s.degree.value.set(2);
        s.continuity.order = 1;
        s.control_points.value.set(3);
        // Fit spline starts only with an airfoil that the first box's count
        // cuts; the sweep begins at the smaller of the two.
        s.sections.value.set(7);
        s.sections.toggle(true);
        s.sections.end.set(6);
        s.smoothing.value = 1e-11;
        s.smoothing.toggle(true);
        (s.smoothing.end, s.smoothing.step) = (1e-8, 1e-11);
    }
    h.run_steps(2);
    assert!(h.state().plan_line().starts_with("2,000 fits: "), "{}", h.state().plan_line());
    crate::perf::take();
    h.state_mut().on_fit();
    assert_eq!(crate::perf::count("draw_sweep_chart"), 2, "the plan, and the steps that failed");
    let running = h.state().running.as_ref().expect("the first step of 7 sections runs");
    assert_eq!((running.configs().0.num_sections, running.configs().1.smoothing_weight), (7, 1e-11));
    let errors = errors(&h);
    assert_eq!(errors.len(), crate::messages::KEPT);
    assert!(errors[0].starts_with("6 sections, smoothing 1e-08: "), "{}", errors[0]);
    running.cancel();
    finish(&mut h);
}

/// Fit all with a sweep says at its end how many combinations it left out,
/// as Fit spline does. Review finding 611.
#[test]
fn fit_all_says_what_its_sweep_left_out() {
    let (mut h, _) = naca_airfoils(&["2412", "0012"]);
    h.state_mut().settings.sections.value.set(1);
    h.state_mut().settings.degree.value.set(2);
    h.run_steps(2);
    sweep_counts(&mut h, 10, 11);
    {
        let s = &mut h.state_mut().settings;
        s.sections.toggle(true);
        s.sections.end.set(3);
    }
    h.run_steps(2);
    h.state_mut().fit_airfoils(false);
    finish(&mut h);
    let status = h.state().status.clone();
    let left_out = ". Left out 4 combinations with too few control points for their degree and junctions, or too low a degree for their continuity.";
    assert!(status.starts_with("Fitted 2 airfoils in ") && status.ends_with(left_out), "{status}");
}

/// Fit all and a sweep whose fits missed the tolerance end as a problem that
/// counts them, as a single fit that missed it does, and so does one with a
/// fit that did not converge. Review finding 612.
#[test]
fn several_fits_that_missed_the_tolerance_end_as_a_problem() {
    use crate::chime::{asked_for, Chime};
    let mut h = harness();
    for code in ["2412", "0012"] {
        h.state_mut().new_naca_airfoil(code, 13, true);
        h.run_steps(2);
    }
    {
        let s = &mut h.state_mut().settings;
        (s.tolerance_goal, s.auto_tolerance, s.tolerance) = (true, false, 1e-9);
    }
    h.run_steps(2);
    asked_for();
    h.state_mut().fit_airfoils(false);
    finish(&mut h);
    let status = h.state().status.clone();
    assert!(status.starts_with("Fitted 2 airfoils in ") && status.ends_with(", 2 missed the tolerance"), "{status}");
    assert_eq!(h.state().status_kind, Kind::Problem(Glyph::LampMissed));
    assert_eq!(asked_for(), [Chime::Completion], "as a single fit that missed");
    // Both with a sweep of the degree: the runs are counted.
    {
        let s = &mut h.state_mut().settings;
        s.degree.value.set(4);
        s.degree.toggle(true);
        s.degree.end.set(5);
    }
    h.run_steps(2);
    h.state_mut().fit_airfoils(false);
    finish(&mut h);
    let status = h.state().status.clone();
    assert!(status.starts_with("Fitted 2 airfoils in ") && status.ends_with(", 4 runs missed the tolerance"), "{status}");
    h.state_mut().on_fit();
    finish(&mut h);
    let status = h.state().status.clone();
    assert!(status.starts_with("Fitted 2 runs in ") && status.contains(", 2 missed the tolerance. Lowest RMS deviation "), "{status}");
    assert_eq!(h.state().status_kind, Kind::Problem(Glyph::LampMissed));
}

/// F8 with every run that needs attention hidden by the filters says so, and
/// so do the items of the Runs menu; also where the one listed is the
/// current. Review finding 561.
#[test]
fn f8_says_when_the_filters_hide_what_needs_attention() {
    use egui_kittest::kittest::NodeT;
    let f8 = |h: &mut Harness<'static, App>| {
        key(h, egui::Key::F8, egui::Modifiers::NONE);
        h.run_steps(2);
        h.state().status.clone()
    };
    let mut h = small_project(1500.0, 950.0);
    let number = |h: &Harness<'static, App>, kind| h.state().projects.runs().iter().find(|r| crate::runs::run_attention(r) == Some(kind)).unwrap().number;
    let missed = number(&h, crate::runs::Attention::Missed);
    // Only runs that need nothing.
    let hide = (missed..missed + 3).map(|n| n.to_string()).collect();
    h.state_mut().explorer.grid.filters.excluded.insert(crate::runs::RUN_COLUMN, hide);
    h.state_mut().filters_changed();
    h.run_steps(2);
    let hidden = "The filters hide 2 runs that need attention";
    assert_eq!(f8(&mut h), hidden);
    h.get_by_label("Runs").click();
    h.run_steps(3);
    for item in ["Next run that needs attention", "Previous run that needs attention"] {
        let at = h.get_by_label_contains(item).rect().center();
        assert!(h.get_by_label_contains(item).accesskit_node().is_disabled(), "{item}");
        assert_eq!(tooltips_at(&mut h, at), [hidden], "{item}");
    }
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.state_mut().set_language(Language::German);
    h.state_mut().next_attention(true);
    assert_eq!(h.state().status, "Die Filter blenden 2 auffällige Läufe aus");
    h.state_mut().set_language(Language::English);
    // The missed one listed and current: the other is hidden.
    h.state_mut().explorer.grid.filters.excluded.get_mut(&crate::runs::RUN_COLUMN).unwrap().remove(&missed.to_string());
    h.state_mut().filters_changed();
    h.run_steps(2);
    assert!(f8(&mut h).starts_with(&format!("Run {missed} missed its tolerance: 1 of 1 ")), "{}", h.state().status);
    assert_eq!(f8(&mut h), "The filters hide 1 run that needs attention");
    // Without the filters it is listed.
    h.state_mut().change_filters(|filters| filters.clear());
    h.run_steps(2);
    assert!(f8(&mut h).ends_with(" of 2 that need attention"), "{}", h.state().status);
}

/// While the first fit of a project runs the log says whose run will appear,
/// not to start it: of several airfoils the one being fitted. The empty
/// report offers to pick a run only where there is one. Review finding 614.
#[test]
fn the_empty_log_says_what_is_being_fitted() {
    let (mut h, ids) = naca_airfoils(&["2412", "0012"]);
    h.set_size(egui::vec2(1500.0, 950.0));
    h.run_steps(3);
    assert!(h.query_by_label_contains("Fit the airfoil (Ctrl+Enter).").is_some());
    assert!(h.query_by_label_contains("pick a run").is_none(), "no run to pick");
    h.state_mut().live_mode = crate::job::LiveMode::Detailed;
    // naca0012 is on the sheet, naca2412 fitted first, as the log has them.
    h.state_mut().explorer.grid.sort = (crate::runs::RUN_COLUMN, true);
    assert_eq!(h.state().projects.current, Some(ids[1]));
    h.state_mut().fit_airfoils(false);
    h.run_steps(2);
    assert!(h.state().fitting());
    for view in [0, 1] {
        h.state_mut().set_log_view(view);
        h.run_steps(2);
        assert!(h.query_by_label("The run of naca2412 appears here when it is done.").is_some(), "view {view}");
        assert!(h.query_by_label_contains("and its run appears here").is_none(), "view {view}");
    }
    h.state().running.as_ref().unwrap().cancel();
    finish(&mut h);
    assert_eq!(h.state().projects.runs().len(), 1);
    h.state_mut().switch_airfoil(ids[1]);
    h.run_steps(3);
    assert!(h.query_by_label_contains("Fit the airfoil (Ctrl+Enter) or pick a run.").is_some());
}

/// One thing has one name in German: a fit's time, the mix in Mixing, the
/// scale of the comb and the deviation. Review findings 576, 635.
#[test]
fn german_has_one_word_for_one_thing() {
    let _de = crate::i18n::ThreadLocale::new(crate::i18n::Locale::De);
    let t = crate::i18n::t;
    assert_eq!([t("plots-fact-time"), t("plots-loss-x-time")], [t("core-column-time"), t("core-column-time")]);
    assert_eq!(t("mixing-label-mix"), t("mixing-head-mix"));
    assert!(t("dialogs-fixed-scale").ends_with(&t("dialogs-scale")));
    for id in ["dialogs-overlay-comb-tip", "dialogs-overlay-deviation-tip"] {
        assert!(t(id).contains(&t("dialogs-scale")), "{id}");
    }
}

/// The newest runs deleted and restored are no new runs to the log's round
/// button; a run made after is. Review finding 663.
#[test]
fn restored_runs_are_not_announced_as_new() {
    let mut h = small_project(1500.0, 950.0);
    let last = h.state().projects.runs().last().unwrap().number;
    h.state_mut().delete_rows(&[Row::Run(last), Row::Run(last - 1)].into(), false);
    let _ = h.state_mut().table();
    h.state_mut().restore_deleted_runs();
    let _ = h.state_mut().table();
    assert!(h.state().projects.run(last).is_some());
    assert!(h.state().explorer.unseen.is_empty(), "{:?}", h.state().explorer.unseen);
    crate::ui_tests::append_runs(&mut h, 1);
    let _ = h.state_mut().table();
    assert_eq!(h.state().explorer.unseen.values().sum::<usize>(), 1);
}

/// A column's name inside a German sentence stands in quotes, as it keeps
/// its capital; the limit's own name there has a small letter. Review
/// finding 577.
#[test]
fn a_columns_name_in_a_german_sentence_is_quoted() {
    use spline_airfoil_designer::models::ToleranceMetric;
    let mut h = three_fits();
    h.state_mut().set_language(Language::German);
    let app = h.state_mut();
    (app.explorer.x_axis, app.explorer.y_column) = (XAxis::Sorted, crate::runs::MAX_DEVIATION_COLUMN);
    app.explorer.forget_points();
    app.refresh_comparison();
    assert_eq!(app.comparison.x_label, "Läufe sortiert nach „Maximale Abweichung“");
    let point = crate::explorer::point_words("runlog-chart-point", 9, &[11, 11], crate::log::column_label(crate::runs::MAX_DEVIATION_COLUMN), "1.2e-05".into());
    assert_eq!(point, "Lauf 9: 2 × 11 Kontrollpunkte, „Maximale Abweichung“ 1.2e-05");
    let mut then = app.settings.clone();
    then.tolerance_goal = true;
    then.tolerance_metric = ToleranceMetric::MaxDeviation;
    let mut now = then.clone();
    now.tolerance = 2.0 * then.tolerance;
    assert_eq!(crate::sidebar::differences(&now, &then).into_iter().map(|d| d.name).collect::<Vec<_>>(), ["maximale Abweichung"]);
    now = then.clone();
    now.tolerance_metric = ToleranceMetric::RmsDeviation;
    assert_eq!(crate::sidebar::differences(&now, &then)[0].used, "maximale Abweichung");
}

/// The example of the filter of the mixes is one the filter reads as a
/// comparison, in both languages. Review finding 572.
#[test]
fn the_mixes_filter_reads_its_own_example() {
    let mut h = crate::mixing_tests::three_mixed();
    for (language, hint) in [(Language::English, "Filter mixes: "), (Language::German, "Mischungen filtern: ")] {
        h.state_mut().set_language(language);
        h.run_steps(4);
        let field = texts_in(&h, h.ctx.content_rect()).into_iter().find(|(t, _)| t.starts_with(hint)).expect("the filter's field").1;
        let tip = tooltips_at(&mut h, field.center()).join("\n");
        let example = tip.split("(>12, ").nth(1).and_then(|rest| rest.split(')').next()).unwrap_or_else(|| panic!("no example: {tip}"));
        let read = crate::runs::parse_filter(example);
        assert!(matches!(read[..], [crate::runs::Term::Numeric { value, .. }] if value == 9.5), "{example} read as {read:?}");
    }
}

/// A status of one sentence has no full stop, in both languages, and takes
/// one where more follows. Review finding 578.
#[test]
fn a_status_of_one_sentence_has_no_full_stop() {
    use crate::i18n::{count, tf, with_locale, Locale};
    for locale in [Locale::En, Locale::De] {
        with_locale(locale, || {
            let args = [("run", 3.into()), ("folder", "uiuc".into()), ("count", count(2))];
            for id in [
                "actions-open-cancelled",
                "actions-save-cancelled",
                "actions-export-cancelled",
                "actions-close-cancelled",
                "actions-run-aligned",
                "actions-run-reverted",
                "actions-no-airfoils-in",
                "actions-no-airfoils-in-folders",
                "window-restored-defaults",
                "fitting-sweep-cancelled-none",
                "fitting-sweep-none",
            ] {
                let said = tf(id, &args);
                assert!(!said.ends_with('.'), "{said}");
            }
        });
    }
    // What a sweep left out follows its status.
    let (mut h, _) = naca_airfoils(&["2412"]);
    h.state_mut().live_mode = crate::job::LiveMode::Detailed;
    h.state_mut().settings.sections.value.set(1);
    h.state_mut().settings.degree.value.set(2);
    h.run_steps(2);
    sweep_counts(&mut h, 10, 11);
    h.state_mut().settings.sections.toggle(true);
    h.state_mut().settings.sections.end.set(3);
    h.run_steps(2);
    h.state_mut().on_fit();
    h.state().running.as_ref().expect("the sweep runs").cancel();
    finish(&mut h);
    let status = &h.state().status;
    assert!(status.starts_with("Cancelled the sweep before a fit finished. Left out "), "{status}");
}

/// The font's license is shown with the lines of a paragraph joined, its
/// headings and rules on lines of their own, and no word of it lost.
/// Review finding 646.
#[test]
fn the_font_license_is_joined_within_its_paragraphs() {
    let file = crate::dialogs::FONT_LICENCE;
    let shown = crate::dialogs::font_licence();
    assert!(file.split_whitespace().eq(shown.split_whitespace()), "every word in its order");
    for line in [
        "SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007",
        "PREAMBLE",
        "DISCLAIMER",
        "\"Reserved Font Name\" refers to any names specified as such after the copyright statement(s).",
    ] {
        assert!(shown.lines().any(|l| l == line), "{line}: {shown}");
    }
    assert!(shown.lines().any(|l| l.starts_with("The goals of the Open Font License (OFL) are") && l.ends_with("in partnership with others.")), "{shown}");
    // The paragraph in capitals after its heading, the file's last.
    let last: Vec<&str> = shown.lines().skip_while(|l| *l != "DISCLAIMER").filter(|l| !l.is_empty()).collect();
    assert_eq!(last.len(), 2, "{last:?}");
}

/// The question before a job is cancelled counts the fits that were kept,
/// not those that failed; before the first it promises to keep none. In
/// both languages. Review finding 583.
#[test]
fn the_cancel_question_counts_the_fits_kept() {
    let question = |h: &Harness<'static, App>| h.state().running.as_ref().and_then(|r| r.cancel_question()).expect("a job of several fits").1;
    let mut h = harness();
    let first = add_lopsided(&mut h, "a");
    add_lopsided(&mut h, "b");
    h.state_mut().switch_airfoil(first);
    // 5, 6 and 7 sections: no airfoil can be cut into 6.
    let sweep = |h: &mut Harness<'static, App>| {
        let s = &mut h.state_mut().settings;
        s.sections.value.set(5);
        s.sections.toggle(true);
        s.sections.end.set(7);
        h.run_steps(2);
    };
    {
        let s = &mut h.state_mut().settings;
        s.tolerance_goal = false;
        s.degree.value.set(2);
        s.continuity.order = 1;
        s.control_points.value.set(3);
    }
    h.state_mut().live_mode = crate::job::LiveMode::Detailed;
    sweep(&mut h);
    h.state_mut().on_fit();
    assert_eq!(question(&h), "None of the 3 runs is fitted yet. Cancelling stops the sweep.");
    while errors(&h).is_empty() {
        h.step();
    }
    assert_eq!(question(&h), "1 of 3 runs is fitted. Cancelling stops the sweep; the runs fitted so far are kept.");
    finish(&mut h);
    // Of both airfoils: a's first is fitted, its second fails.
    sweep(&mut h);
    let failed = errors(&h).len();
    h.state_mut().fit_airfoils(false);
    assert_eq!(question(&h), "None of the 6 runs is fitted yet. Cancelling stops the job.");
    h.state_mut().set_language(Language::German);
    assert_eq!(question(&h), "Keiner der 6 Läufe ist bisher angepasst. Abbrechen beendet den Vorgang.");
    h.state_mut().set_language(Language::English);
    while errors(&h).len() == failed {
        h.step();
    }
    assert_eq!(question(&h), "1 of 6 runs is fitted. Cancelling stops the rest; the runs fitted so far are kept.");
    finish(&mut h);
}

/// A value left out in English stays left out in German, and its box in the
/// column's drop-down is the one that brings its rows back. Review finding
/// 626.
#[test]
fn a_value_left_out_stays_left_out_in_another_language() {
    let mut h = small_project(1500.0, 950.0);
    let converged = crate::runs::column_named("Converged").unwrap();
    let not = h.state().projects.runs().iter().find(|r| !r.result.converged).unwrap().number;
    let listed = |h: &mut Harness<'static, App>, row: Row| h.state_mut().table().rows.iter().any(|(r, _)| *r == row);
    let airfoils: Vec<_> = h.state().projects.airfoils().iter().map(|a| a.key).collect();
    h.state_mut().explorer.open_airfoils.extend(airfoils);
    h.state_mut().explorer.grid.filters.excluded.insert(converged, ["no".to_string()].into());
    h.state_mut().explorer.grid.filters.excluded.insert(crate::runs::RUN_COLUMN, ["Search 1".to_string()].into());
    for language in [Language::English, Language::German] {
        h.state_mut().set_language(language);
        h.state_mut().filters_changed();
        h.run_steps(3);
        assert!(!listed(&mut h, Row::Run(not)), "{language:?}");
    }
    let token = h.state_mut().table().tokens[&crate::runs::RUN_COLUMN].clone();
    assert_eq!(token, "Lauf: nicht Suche 1");
    let search = h.state_mut().column_values(crate::runs::RUN_COLUMN).into_iter().find(|v| v.text == "Suche 1").unwrap();
    assert_eq!(search.key(), "Search 1");
    let head = h.state().explorer.grid.sections.iter().find(|(c, _)| *c == converged).unwrap().1;
    h.state_mut().explorer.grid.open_popup(converged, head);
    h.run_steps(3);
    let toggled = |h: &Harness<'static, App>, name: &str| {
        use egui_kittest::kittest::NodeT;
        h.get_by_role_and_label(egui::accesskit::Role::CheckBox, name).accesskit_node().toggled()
    };
    assert_eq!(toggled(&h, "nein"), Some(egui::accesskit::Toggled::False));
    assert_eq!(toggled(&h, "ja"), Some(egui::accesskit::Toggled::True));
    h.get_by_role_and_label(egui::accesskit::Role::CheckBox, "nein").click();
    h.run_steps(3);
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(listed(&mut h, Row::Run(not)));
    assert!(!h.state().explorer.grid.filters.excluded.contains_key(&converged));
}

/// The report's Deviation group writes each deviation that misses the
/// tolerance under it with the figures that show it above, four at least
/// (three a section and in the closed head), and the tolerance with those
/// that show it below; the deviation the tolerance does not limit has its
/// four. Review finding 899.
#[test]
fn the_deviation_group_shows_a_narrow_miss() {
    use spline_airfoil_designer::models::ToleranceMetric;
    let mut h = small_project(1500.0, 950.0);
    let number = h.state().projects.runs().iter().find(|r| r.options().is_some_and(|o| o.tolerance == Some(1e-9))).unwrap().number;
    let mut said = |metric: ToleranceMetric, tolerance: f64, max: f64, rms: f64| {
        {
            let projects = &mut h.state_mut().projects;
            let run = projects.file.as_mut().unwrap().runs.iter_mut().find(|r| r.number == number).unwrap();
            let run = std::sync::Arc::make_mut(run);
            let options = run.options_mut().unwrap();
            (options.tolerance, options.tolerance_metric) = (Some(tolerance), metric);
            let report = run.result.report.as_mut().unwrap();
            (report.tolerance, report.tolerance_metric) = (Some(tolerance), metric);
            (report.max_deviation, report.rms_deviation) = (max, rms);
            report.section_max_deviation = vec![max, max / 2.0];
            projects.touch();
        }
        h.state_mut().select_run(Row::Run(number));
        h.run_steps(3);
        let facts = h.state_mut().report_facts("Deviation").unwrap();
        let of = |label: &str| facts.iter().find(|f| f.0.contains(label)).unwrap_or_else(|| panic!("{label} in {facts:?}")).1.clone();
        let copied = crate::ui_tests::copied_report(&mut h);
        assert!(copied.contains(&of("Max deviation")) && copied.contains(&of("RMS deviation")), "{copied}");
        h.state_mut().store.set_bool("report/open/Deviation", false);
        h.run_steps(3);
        let heads = crate::ui_tests::painted_texts(&h).into_iter().filter(|t| t.starts_with("max ")).collect::<Vec<_>>();
        [of("Max deviation"), of("RMS deviation"), of("Max per section"), of("olerance"), heads.join("; ")]
    };
    let max = ToleranceMetric::MaxDeviation;
    assert_eq!(said(max, 1e-6, 1.0004e-6, 1.0004e-6), ["1.0004e-06", "1.000e-06", "1.0004e-06, 5.00e-07", "1e-06, not met", "max 1.0004e-06"]);
    assert_eq!(said(max, 1e-6, 1.004e-6, 5e-7), ["1.004e-06", "5.000e-07", "1.004e-06, 5.02e-07", "1e-06, not met", "max 1.004e-06"]);
    // A tolerance of more figures than three is not rounded up to the miss.
    assert_eq!(said(max, 3.0478e-5, 3.0485e-5, 1e-5), ["3.049e-05", "1.000e-05", "3.05e-05, 1.52e-05", "3.048e-05, not met", "max 3.05e-05"]);
    // Met: as many as ever.
    assert_eq!(said(max, 1e-6, 9.9996e-7, 5e-7), ["1.000e-06", "5.000e-07", "1.00e-06, 5.00e-07", "1e-06, met", "max 1.00e-06"]);
    assert_eq!(said(ToleranceMetric::RmsDeviation, 1e-6, 1.0004e-6, 1.0004e-6), ["1.000e-06", "1.0004e-06", "1.00e-06, 5.00e-07", "1e-06, not met", "max 1.00e-06"]);
}

/// The report of a run that missed its own tolerance by less than three
/// figures show: the verdict's deviation reads above the tolerance, and the
/// line under the title does not say that the fit keeps to it. Its measures
/// that round to zero have no minus sign, and its junctions' continuity is
/// named as the log names it. Review findings 622 to 625.
#[test]
fn the_report_of_a_narrow_miss_says_so() {
    let mut h = small_project(1500.0, 950.0);
    let number = h.state().projects.runs().iter().find(|r| r.options().is_some_and(|o| o.tolerance == Some(1e-9))).unwrap().number;
    {
        let projects = &mut h.state_mut().projects;
        let run = projects.file.as_mut().unwrap().runs.iter_mut().find(|r| r.number == number).unwrap();
        let run = std::sync::Arc::make_mut(run);
        run.options_mut().unwrap().tolerance = Some(1e-5);
        let report = run.result.report.as_mut().unwrap();
        report.tolerance = Some(1e-5);
        (report.max_deviation, report.rms_deviation) = (1.004e-5, 1.004e-5);
        let shape = report.shape.as_mut().unwrap();
        (shape.max_camber, shape.max_camber_x) = (-4e-7, -1e-5);
        projects.touch();
    }
    h.state_mut().select_run(Row::Run(number));
    h.run_steps(3);
    let verdict = h.state().verdict().unwrap();
    assert_eq!(verdict.short, "Missed 1e-05: 1.004e-05");
    assert!(verdict.full.contains("1.004e-05"), "{}", verdict.full);
    let what = h.state_mut().report_what().unwrap();
    assert!(what.starts_with("A tolerance fit of ") && what.ends_with(" control points, for 1e-05."), "{what}");
    let shape = h.state_mut().report_facts("Shape").unwrap();
    assert!(shape.iter().any(|(_, v)| v.starts_with("0.000%")) && !shape.iter().any(|(_, v)| v.contains('-')), "{shape:?}");
    let curve = h.state_mut().report_facts("Curve").unwrap();
    let labels: Vec<&str> = curve.iter().map(|(l, _)| l.as_str()).collect();
    assert!(labels.contains(&"Per junction") && !labels.contains(&"Continuity"), "{labels:?}");
    // One that keeps to it says that it does.
    {
        let projects = &mut h.state_mut().projects;
        let run = projects.file.as_mut().unwrap().runs.iter_mut().find(|r| r.number == number).unwrap();
        let report = std::sync::Arc::make_mut(run).result.report.as_mut().unwrap();
        (report.max_deviation, report.rms_deviation) = (9.996e-6, 9.996e-6);
        projects.touch();
    }
    h.state_mut().select_run(Row::Run(number));
    h.run_steps(3);
    assert!(h.state().verdict().unwrap().short.starts_with("Within 1e-05"), "{}", h.state().verdict().unwrap().short);
    let what = h.state_mut().report_what().unwrap();
    assert!(!what.contains("control points, for 1e-05."), "{what}");
    h.state_mut().set_language(Language::German);
    assert!(h.state().verdict().unwrap().short.starts_with("Innerhalb von 1e-05"), "{}", h.state().verdict().unwrap().short);
}
