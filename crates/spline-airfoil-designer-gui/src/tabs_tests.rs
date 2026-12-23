//! The open projects and their tabs (`app/tabs.rs`, `app/title_bar.rs`), in
//! the window run headlessly.

use std::path::Path;

use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;

use crate::actions::{SaveAnswer, SAVE_INTO};
use crate::app::App;
use crate::dialogs::Dialog;
use crate::explorer::Row;
use crate::mixing::Mode;
use crate::test_support::{drop_file, finish_held, fit_new_naca, menu_item, start_held_fit, step_until};
use crate::theme::size;
use crate::ui_tests::{answer, browser_save, click_at, finish, harness, harness_of, key, shot};

type Window = Harness<'static, App>;

/// The tabs, by their names, the one shown marked with ">".
fn tabs(h: &Window) -> Vec<String> {
    let nodes: Vec<_> = h.query_all_by_role(egui::accesskit::Role::Tab).filter(|n| n.rect().top() < size::BAR_HEIGHT).collect();
    nodes.iter().map(|n| format!("{}{}", if n.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True) { ">" } else { "" }, n.accesskit_node().label().unwrap_or_default())).collect()
}

fn ids(h: &Window) -> Vec<u64> {
    h.state().open_projects().map(|p| p.id).collect()
}

/// Two projects of a fitted airfoil each, saved in `dir` as one.splineairfoil
/// (NACA 2412) and two.splineairfoil (NACA 0012), the second shown.
fn two_projects(dir: &Path) -> Window {
    let mut h = harness();
    for (name, code) in [("one", "2412"), ("two", "0012")] {
        if h.state().projects.file.is_some() {
            h.state_mut().on_new_project();
            h.run_steps(2);
        }
        fit_new_naca(&mut h, code, 41);
        save(&mut h, &dir.join(name));
    }
    h
}

fn save(h: &mut Window, path: &Path) {
    SAVE_INTO.with(|f| *f.borrow_mut() = Some(path.to_path_buf()));
    h.state_mut().on_save_project_as();
    h.run_steps(3);
    SAVE_INTO.with(|f| *f.borrow_mut() = None);
}

fn asks(h: &Window, name: &str) -> bool {
    matches!(&h.state().dialog, Some(Dialog::Confirm(c)) if c.message.starts_with(&format!("Save the changes to {name}?")))
}

/// Another project shown and this one again, it is as it was left: its
/// airfoil and its run on the sheet, the selected row, the filters, the
/// folders open in the log, the settings with their undo history, the mix.
#[test]
fn a_project_is_as_it_was_left() {
    let mut h = harness();
    fit_new_naca(&mut h, "2412", 41);
    h.state_mut().settings.control_points.value.set(14);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    let runs: Vec<u32> = h.state().projects.runs().iter().map(|r| r.number).collect();
    h.state_mut().select_run(Row::Run(runs[0]));
    h.run_steps(2);
    // (Changes 500 ms apart are steps of their own.)
    let values = h.state().settings.values();
    h.state_mut().history.commit(&values);
    h.state_mut().settings.control_points.value.set(17);
    h.run_steps(2);
    h.state_mut().explorer.grid.filters.text = "naca".into();
    h.state_mut().filters_changed();
    h.run_steps(2);
    let key_of = h.state().projects.current.unwrap();
    assert!(h.state_mut().choose_airfoil(key_of));
    let first = h.state().projects.id;
    let folders = h.state().explorer.open_airfoils.clone();
    assert!(!folders.is_empty());

    h.state_mut().on_new_project();
    h.run_steps(3);
    let app = h.state();
    assert_eq!(app.status, "New project");
    assert!(app.projects.file.is_none() && app.airfoil().is_none() && app.fit().is_none() && app.mix.chosen.is_empty());
    assert!(app.explorer.grid.filters.text.is_empty() && !app.history.can_undo());
    assert_eq!(tabs(&h), ["Unsaved project*", ">New project"]);
    h.state_mut().new_naca_airfoil("0012", 41, true);
    h.state_mut().settings.control_points.value.set(9);
    h.run_steps(3);
    let second = h.state().projects.id;
    assert_eq!(h.state().airfoil().unwrap().outline.name, "NACA 0012");

    key(&mut h, egui::Key::Tab, egui::Modifiers::CTRL);
    h.run_steps(3);
    let app = h.state();
    assert_eq!((app.projects.id, app.shown_run(), app.projects.current), (first, Some(runs[0]), Some(key_of)));
    assert_eq!(app.airfoil().unwrap().outline.name, "NACA 2412");
    assert_eq!(app.projects.selected, [Row::Run(runs[0])].into_iter().collect());
    assert_eq!((app.explorer.grid.filters.text.as_str(), &app.explorer.open_airfoils), ("naca", &folders));
    assert_eq!((app.settings.control_points.value.value, app.mix.chosen.len()), (17, 1));
    assert!(app.projects.modified);
    h.state_mut().undo();
    assert_eq!(h.state().settings.control_points.value.value, 14, "its own steps");

    key(&mut h, egui::Key::Tab, egui::Modifiers::CTRL | egui::Modifiers::SHIFT);
    h.run_steps(3);
    let app = h.state();
    assert_eq!((app.projects.id, app.settings.control_points.value.value), (second, 9));
    assert_eq!(app.airfoil().unwrap().outline.name, "NACA 0012");
    assert_eq!(ids(&h), [first, second]);
}

/// A project opens in a tab of its own, in the one shown where that is
/// empty, and asks nothing of the others. A file that is open shows its
/// tab; written by something else since, it is read anew, unless changes
/// would be lost.
#[test]
fn a_project_opens_in_a_tab_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let (one, two) = (dir.path().join("one.splineairfoil"), dir.path().join("two.splineairfoil"));
    drop(two_projects(dir.path()));
    let mut h = harness();
    h.run_steps(2);
    assert!(tabs(&h).is_empty(), "no project, no tab");
    assert!(h.state_mut().open_project(&one));
    h.run_steps(3);
    assert_eq!(tabs(&h), [">one.splineairfoil"]);
    h.state_mut().new_naca_airfoil("4412", 41, true);
    h.run_steps(2);
    assert!(h.state_mut().open_project(&two));
    h.run_steps(3);
    assert!(h.state().dialog.is_none());
    assert_eq!(tabs(&h), ["one.splineairfoil*", ">two.splineairfoil"]);
    // Open already.
    assert!(h.state_mut().open_project(&one));
    h.run_steps(3);
    assert_eq!(tabs(&h), [">one.splineairfoil*", "two.splineairfoil"]);
    assert_eq!((h.state().status.as_str(), h.state().projects.airfoils().len()), ("one.splineairfoil is already open", 2));
    // Written by something else: with changes here they stay, without the
    // file is read anew in its tab.
    std::fs::copy(&one, &two).unwrap();
    std::fs::copy(&two, &one).unwrap();
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    for path in [&one, &two] {
        std::fs::File::options().write(true).open(path).unwrap().set_modified(later).unwrap();
    }
    assert!(h.state_mut().open_project(&one));
    assert_eq!(h.state().projects.airfoils().len(), 2);
    assert!(h.state_mut().open_project(&two));
    h.run_steps(3);
    assert_eq!(tabs(&h), ["one.splineairfoil*", ">two.splineairfoil"]);
    assert_eq!(h.state().airfoil().unwrap().outline.name, "NACA 2412", "as the file is now");
}

/// Closing a project asks about its changes only, on its own tab; the one
/// beside it shows then. The last one closed leaves the window empty.
#[test]
fn closing_a_project_asks_about_its_own_changes() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = two_projects(dir.path());
    let [first, second] = ids(&h)[..] else { panic!("two projects") };
    h.state_mut().new_naca_airfoil("6409", 41, true);
    h.state_mut().show_project(first);
    h.run_steps(3);
    // Not shown, and unsaved: shown and asked about.
    h.state_mut().close_project(second);
    h.run_steps(3);
    assert!(asks(&h, "two.splineairfoil") && h.state().projects.id == second);
    answer(&mut h, "Cancel");
    assert_eq!((h.state().status.as_str(), ids(&h).len()), ("Cancelled: the project stays open", 2));
    // Not shown and saved: gone, the one shown stays.
    h.state_mut().close_project(first);
    h.run_steps(2);
    assert_eq!((h.state().status.as_str(), ids(&h)), ("Closed one.splineairfoil", vec![second]));
    // The last, by its key.
    key(&mut h, egui::Key::W, egui::Modifiers::COMMAND);
    h.run_steps(3);
    // Save, the default.
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(5);
    assert_eq!(h.state().status, "Closed two.splineairfoil");
    assert!(h.state().projects.file.is_none() && h.state().airfoil().is_none() && tabs(&h).is_empty());
    key(&mut h, egui::Key::W, egui::Modifiers::COMMAND);
    assert_eq!(h.state().status, "Project is already empty");
}

/// The window closes once every project with changes was asked about, the
/// one shown first. What the user agreed to lose is not asked again in that
/// close, but in the next where this one was cancelled.
#[test]
fn closing_the_window_asks_for_each_project() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = two_projects(dir.path());
    let first = ids(&h)[0];
    h.state_mut().new_naca_airfoil("6409", 41, true);
    h.state_mut().show_project(first);
    h.run_steps(2);
    assert!(h.state().leaving_loses_work(), "the one not shown has changes");
    h.state_mut().new_naca_airfoil("4412", 41, true);
    h.run_steps(2);
    for last in ["Cancel", "Don't save"] {
        h.state_mut().show_project(first);
        assert!(!h.state_mut().confirm_close());
        h.run_steps(3);
        assert!(asks(&h, "one.splineairfoil"));
        answer(&mut h, "Don't save");
        assert!(asks(&h, "two.splineairfoil") && h.state().close_accepted.is_none(), "{}", h.state().status);
        answer(&mut h, last);
    }
    assert!(h.state().close_accepted.is_some() && h.state().dialog.is_none(), "the close is accepted");
    assert_eq!(ids(&h).len(), 2);
}

/// The tabs stay while a fit runs: its runs are the project's it began in.
#[test]
fn the_tabs_stay_while_a_fit_runs() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = two_projects(dir.path());
    let [first, second] = ids(&h)[..] else { panic!("two projects") };
    h.state_mut().settings.control_points.value.set(13);
    h.run_steps(2);
    start_held_fit(&mut h);
    let why = "Cancel the fit first (Esc)";
    assert!(!h.state_mut().show_project(first));
    assert_eq!(h.state().status, format!("{why} to switch projects"));
    for (code, modifiers) in [(egui::Key::Tab, egui::Modifiers::CTRL), (egui::Key::W, egui::Modifiers::COMMAND)] {
        h.state_mut().set_status("");
        key(&mut h, code, modifiers);
        assert_eq!((h.state().status.as_str(), h.state().projects.id), (why, second), "{code:?}");
    }
    finish_held(&mut h);
    assert_eq!(h.state().projects.runs().len(), 2);
    assert!(h.state_mut().show_project(first));
}

/// Saved under the name of a project that is open in another tab, the file
/// is the saved one's: the other has none any more, and is unsaved.
#[test]
fn a_file_is_one_projects_alone() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = two_projects(dir.path());
    SAVE_INTO.with(|f| *f.borrow_mut() = Some(dir.path().join("one.splineairfoil")));
    h.state_mut().on_save_project_as();
    h.run_steps(3);
    if h.state().dialog.is_some() {
        answer(&mut h, "Replace file");
    }
    SAVE_INTO.with(|f| *f.borrow_mut() = None);
    h.run_steps(3);
    assert_eq!(tabs(&h), ["Unsaved project*", ">one.splineairfoil"], "{}", h.state().status);
}

/// The browser's answer to a save counts for the project it was of, shown
/// or not. What waited for it goes on with that project shown.
#[test]
fn a_late_answer_finds_its_project_in_another_tab() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = two_projects(dir.path());
    let [first, second] = ids(&h)[..] else { panic!("two projects") };
    h.state_mut().new_naca_airfoil("6409", 41, true);
    browser_save(&mut h, 1, None);
    h.state_mut().show_project(first);
    h.state_mut().save_answered(1, SaveAnswer::Written("fsa/1/later.splineairfoil".into()));
    h.run_steps(3);
    assert_eq!(tabs(&h), [">one.splineairfoil", "later.splineairfoil"]);
    h.state_mut().show_project(second);
    browser_save(&mut h, 2, Some(Box::new(|app| app.on_close_project())));
    h.state_mut().show_project(first);
    h.state_mut().save_answered(2, SaveAnswer::Written("fsa/1/later.splineairfoil".into()));
    h.run_steps(3);
    assert_eq!(tabs(&h), [">one.splineairfoil"]);
}

/// The bar's tabs with the pointer: a click shows a project, the cross and
/// the middle button close one, the plus begins one. A tab names its
/// project, its tooltip says what it holds.
#[test]
fn the_tabs_work_with_the_pointer() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = two_projects(dir.path());
    h.run_steps(3);
    let tab = |h: &Window, name: &str| h.query_all_by_role(egui::accesskit::Role::Tab).find(|n| n.accesskit_node().label().as_deref() == Some(name)).unwrap_or_else(|| panic!("{name}")).rect();
    let one = tab(&h, "one.splineairfoil");
    click_at(&mut h, one.left() + 12.0, one.center().y);
    h.run_steps(3);
    assert_eq!(tabs(&h), [">one.splineairfoil", "two.splineairfoil"]);
    assert_eq!((tab(&h, "one.splineairfoil"), one.height()), (one, size::CONTROL_HEIGHT), "the tabs stand still");
    h.run_steps(40);
    shot(&mut h, "tabs_two");
    let plus = h.get_by_label("New project").rect().center();
    click_at(&mut h, plus.x, plus.y);
    h.run_steps(3);
    assert_eq!(tabs(&h), ["one.splineairfoil", "two.splineairfoil", ">New project"]);
    let two = tab(&h, "two.splineairfoil").center();
    h.input_mut().events.push(egui::Event::PointerMoved(two));
    h.run_steps(1);
    for pressed in [true, false] {
        h.input_mut().events.push(egui::Event::PointerButton { pos: two, button: egui::PointerButton::Middle, pressed, modifiers: Default::default() });
        h.run_steps(1);
    }
    h.run_steps(3);
    assert_eq!(tabs(&h), ["one.splineairfoil", ">New project"]);
    let cross = h.get_by_label("Close New project").rect().center();
    click_at(&mut h, cross.x, cross.y);
    h.run_steps(3);
    assert_eq!(tabs(&h), [">one.splineairfoil"]);
}

/// Many projects share the bar: the names are cut, then a chevron lists
/// them all and the one shown stays among the tabs. Nothing covers another
/// thing, and the bar keeps a place to hold the window by, in German too.
#[test]
fn many_tabs_share_the_bar() {
    for german in [false, true] {
        for width in [1500.0, 1100.0, size::MIN_WINDOW[0]] {
            let mut h = harness_of(width, 700.0);
            if german {
                crate::i18n::set_language(crate::i18n::Language::German);
            }
            for code in ["2412", "0012", "4412", "6409", "2312", "4415"] {
                h.state_mut().begin_project();
                h.state_mut().new_naca_airfoil(code, 41, true);
                h.run_steps(2);
            }
            let third = ids(&h)[2];
            assert!(h.state_mut().show_project(third));
            h.run_steps(3);
            let bar: Vec<egui::Rect> = h.query_all_by_role(egui::accesskit::Role::Tab).map(|n| n.rect()).filter(|r| r.top() < size::BAR_HEIGHT).collect();
            let version = h.get_by_label(&format!("v{}", spline_airfoil_designer::VERSION)).rect();
            for pair in bar.windows(2) {
                assert!(pair[0].right() <= pair[1].left(), "{pair:?}");
            }
            let all = bar.len() == 6;
            assert!(bar.iter().all(|r| r.width() >= size::PROJECT_TAB_MIN - size::CONTROL_GAP - 0.5), "{width}: {bar:?}");
            if let Some(last) = bar.last() {
                assert!(last.right() + size::CONTROL_HEIGHT + size::BAR_HOLD <= version.left(), "{width}: {last:?} {version:?}");
                assert_eq!(tabs(&h).iter().filter(|t| t.starts_with('>')).count(), 1, "the one shown is there");
            }
            assert_eq!(all, width > 1200.0, "{width}: {} tabs", bar.len());
            let list = crate::i18n::s("window-open-projects");
            assert_eq!(h.query_by_label(list).is_some(), !all);
            shot(&mut h, &format!("tabs_many_{}_{width}", if german { "de" } else { "en" }));
            if !all && !german {
                h.get_by_label(list).click();
                h.run_steps(3);
                shot(&mut h, &format!("tabs_list_{width}"));
                let name = h.state().projects.title();
                assert!(menu_item(&h, &name).is_some());
                key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
            }
        }
    }
}

/// In Mixing too a project comes back with its mix.
#[test]
fn a_mix_comes_back_with_its_project() {
    let mut h = crate::mixing_tests::three_mixed();
    let (first, weights) = (h.state().projects.id, h.state().mix.chosen.iter().map(|c| c.weight).collect::<Vec<_>>());
    h.state_mut().on_new_project();
    h.run_steps(3);
    assert!(h.state().mode == Mode::Mixing && h.state().mix.chosen.is_empty());
    assert!(h.state_mut().show_project(first));
    h.run_steps(3);
    assert_eq!(h.state().mix.chosen.iter().map(|c| c.weight).collect::<Vec<_>>(), weights);
    step_until(&mut h, "the measures", |h| h.state().measuring.is_none());
}

/// Projects dropped together open in a tab each, by name, the last shown;
/// one open already keeps its tab. One that cannot be read keeps none of the
/// others from it, and is said at the end. Read behind the dialog, they
/// come one after the other, and Cancel gives up those still to come.
#[test]
fn projects_dropped_together_open_in_a_tab_each() {
    let dir = tempfile::tempdir().unwrap();
    drop(two_projects(dir.path()));
    let at = |name: &str| dir.path().join(name);
    std::fs::copy(at("one.splineairfoil"), at("three.asfproj")).unwrap();
    std::fs::write(at("broken.splineairfoil"), "{").unwrap();
    std::fs::write(at("wing.dat"), "").unwrap();
    let dropped = |h: &mut Window, names: &[&str]| {
        for name in names {
            drop_file(h, at(name));
        }
        h.run_steps(3);
    };
    let mut h = harness();
    dropped(&mut h, &["two.splineairfoil"]);
    dropped(&mut h, &["wing.dat", "two.splineairfoil", "three.asfproj", "broken.splineairfoil", "one.splineairfoil"]);
    assert_eq!(tabs(&h), [">two.splineairfoil", "one.splineairfoil", "three.asfproj"], "{}", h.state().status);
    assert!(h.state().status.starts_with("Cannot open broken.splineairfoil: "), "{}", h.state().status);

    // Read a step a frame.
    for cancelled in [false, true] {
        let mut h = harness();
        h.state_mut().file_slice = std::time::Duration::ZERO;
        dropped(&mut h, &["two.splineairfoil", "one.splineairfoil"]);
        assert!(matches!(h.state().dialog, Some(Dialog::Working(_))));
        if cancelled {
            step_until(&mut h, "the first", |h| h.state().projects.file.is_some());
            h.run_steps(2);
            answer(&mut h, "Cancel");
            assert_eq!((tabs(&h), h.state().status.as_str()), (vec![">one.splineairfoil".to_string()], "Open cancelled"));
        } else {
            step_until(&mut h, "both", |h| h.state().dialog.is_none());
            h.run_steps(2);
            assert_eq!(tabs(&h), ["one.splineairfoil", ">two.splineairfoil"]);
        }
    }
}

/// The app's name stands after its icon on Windows, where the bar is the
/// title bar, unless the projects' tabs need the room.
#[cfg(windows)]
#[test]
fn the_bar_names_the_app_where_the_tabs_leave_room() {
    let file = |h: &Window| h.get_all_by_label("File").map(|n| n.rect()).min_by(|a, b| a.top().total_cmp(&b.top())).unwrap().left();
    let mut h = harness_of(1500.0, 700.0);
    h.run_steps(3);
    let named = file(&h);
    shot(&mut h, "bar_named");
    for code in ["2412", "0012", "4412", "6409", "2312", "4415", "2415"] {
        h.state_mut().begin_project();
        h.state_mut().new_naca_airfoil(code, 41, true);
        h.run_steps(3);
    }
    let left = file(&h);
    assert!(left + 100.0 < named, "{left} {named}");
    shot(&mut h, "bar_not_named");
    // It stands still from frame to frame.
    for _ in 0..4 {
        h.run_steps(1);
        assert_eq!(file(&h), left);
    }
}
