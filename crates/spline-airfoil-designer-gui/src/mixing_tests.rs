//! The Mixing view, driven headlessly as a user would (specification
//! 19.25): switching modes, choosing airfoils through the Add airfoil
//! list, the chart's drag, the notice of airfoils without a fit of the
//! group, the mix in the project as soon as two airfoils mix and changed
//! there with it, the Logbook's rules of the view; a stored mix saved,
//! reopened, adjusted, duplicated and deleted; Mix selected airfoils; the
//! exports of the mix; undo and redo of the mix and of the project with it.

use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use eframe::egui;

use crate::app::App;
use spline_airfoil_designer::models::Junction;
use spline_airfoil_designer::project::AirfoilKey;
use crate::explorer::Row;
use crate::mix_list::{MixRow, MADE_COLUMN, MIXES, THICKNESS_COLUMN};
use crate::mixing::Mode;
use crate::runs::{AIRFOIL_COLUMN, RUN_COLUMN};
use crate::theme::size;
use crate::test_support::{bar_control_height, drop_file, fit_new_naca, leaves, menu_item, painted_text_shapes, press_right, shots_folder, start_held_fit, text_rect, wheel_event};
use crate::ui_tests::{answer, click_at, copied_report, dialogs_in_own_windows, drag, finish, harness, key, naca_airfoils, rects_of, same_points, shot, three_airfoils};

/// What the tests ask of the mix on the sheet.
impl App {
    /// The fit the mix takes of chosen airfoil `i`.
    fn mix_fit(&self, i: usize) -> Option<u32> {
        self.mix.fit_of(&self.projects, i)
    }

    /// The run of the project that is this mix as it is now.
    fn mix_in_project(&mut self) -> Option<u32> {
        self.mix.in_project(&self.projects)
    }

    /// The place of the chosen airfoil lit.
    fn mix_hovered(&self) -> Option<usize> {
        self.mix_view.hovered.and_then(|key| self.mix.chosen.iter().position(|c| c.airfoil == key))
    }
}

/// The sum of the weights mixed.
fn mixed_sum(app: &App) -> f64 {
    app.mix_weights().iter().map(|m| m.2).sum()
}

/// Where the node named `label` is.
fn rect_of(h: &Harness<'static, App>, label: &str) -> egui::Rect {
    rects_of(h, label).into_iter().next().unwrap_or_else(|| panic!("no {label:?}"))
}

/// [`three_airfoils`] with 4415 fitted too, in Mixing, all three chosen.
pub(crate) fn three_mixed() -> Harness<'static, App> {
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

/// The newest fit of each of the three airfoils of [`three_mixed`] that
/// mixes with the others, whatever its continuity.
fn newest_mixable(h: &Harness<'static, App>) -> Vec<(usize, u32)> {
    let app = h.state();
    (0..3).map(|i| (i, app.mix.mixable(&app.projects, app.mix.chosen[i].airfoil)[0])).collect()
}

/// How many allocations a frame makes, with nothing left to settle.
fn frame_allocations(h: &mut Harness<'static, App>) -> usize {
    h.run_steps(30);
    crate::perf::allocations(|| h.step())
}

/// A frame costs as much with hundreds of fits of an airfoil mixed as with
/// a few: a row counts them, and writes the text of the one mixed alone,
/// until its chevron lists them; and the fits that would replace the rough
/// ones a notice speaks of are looked for once.
#[test]
fn a_frame_does_not_grow_with_the_fits_of_an_airfoil() {
    let mut h = three_mixed();
    // Rough fits: not joined as a mix keeps it.
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().settings.continuity.geometric = true;
    h.run_steps(2);
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    for &key in &keys {
        h.state_mut().switch_airfoil(key);
        h.state_mut().on_fit();
        finish(&mut h);
    }
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    let rough = newest_mixable(&h);
    // Only rough fits left, so all are looked at for a smooth one.
    let app = h.state_mut();
    app.set_mix_runs(&rough);
    let file = app.projects.file.as_mut().unwrap();
    file.runs.retain(|r| r.is_mix() || rough.iter().any(|(_, n)| *n == r.number));
    app.projects.touch();
    // Every row has a chevron from its second fit on.
    let mut frame_with = |fits: usize| {
        let app = h.state_mut();
        let file = app.projects.file.as_mut().unwrap();
        while file.runs.iter().filter(|r| !r.is_mix()).count() < 3 * fits {
            for (_, n) in &rough {
                let (number, run) = (file.take_run_number().unwrap(), file.run(*n).unwrap());
                let run = spline_airfoil_designer::project::Run { number, ..run.clone() };
                file.runs.push(std::sync::Arc::new(run));
            }
        }
        app.projects.touch();
        let count = frame_allocations(&mut h);
        assert!(h.query_by_label_contains("not joined with C3").is_some());
        assert_eq!(h.state().fit_items(0).len(), fits);
        count
    };
    let (few, many) = (frame_with(2), frame_with(202));
    assert!(many < few + 200, "{many} allocations a frame with 202 fits of each airfoil, {few} with 2");
}

/// Export CAD open in Mixing makes the mix it writes once, as it opens, not
/// on every frame for its chord: it adds no more to a frame, over the dialog
/// of Save fitted airfoil, than it does in Fitting, where no mix is made.
#[test]
fn export_cad_does_not_make_the_mix_on_every_frame() {
    let mut h = three_mixed();
    let making = crate::perf::allocations(|| assert!(h.state_mut().mix_export().is_ok()));
    let mut added = |mode: Mode| {
        h.state_mut().set_mode(mode);
        h.state_mut().dialog = Some(crate::dialogs::Dialog::points_per_side(41));
        let other = frame_allocations(&mut h);
        h.state_mut().dialog = None;
        h.state_mut().on_export_cad();
        assert!(matches!(h.state().dialog, Some(crate::dialogs::Dialog::Cad(..))));
        let cad = frame_allocations(&mut h);
        h.state_mut().dialog = None;
        cad.saturating_sub(other)
    };
    let (fitting, mixing) = (added(Mode::Fitting), added(Mode::Mixing));
    assert!(mixing < fitting + making / 2, "{mixing} allocations a frame, {fitting} in Fitting, {making} to make the mix");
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
    assert!(h.state().sidebar_rect.is_positive() && h.query_by_label("Fit spline").is_none(), "the mix column in the settings' place");
    assert!(h.query_by_label("Add airfoils to mix").is_some(), "the invitation");
    assert!(h.query_all_by_label("No project yet: open the airfoils to mix first (Ctrl+O)").count() > 0, "why Add airfoil is not available");
    shot(&mut h, "mixing_empty");
    key(&mut h, egui::Key::Num1, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(h.state().mode, Mode::Fitting);
    assert!(h.state().sidebar_rect.is_positive() && h.query_by_label("Fit spline").is_some(), "the settings column");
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
    let column = h.state().sidebar_rect;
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
    // The invitation's button and the column's both open the list.
    assert_eq!(h.query_all_by_role_and_label(Role::Button, "Add airfoil").count(), 2);
    h.query_all_by_role_and_label(Role::Button, "Add airfoil").next().unwrap().click();
    h.run_steps(3);
    assert!(h.query_by_role_and_label(Role::Button, "naca0012").is_some(), "the list is open");
    // The search has the keys: it narrows the list to 0012.
    h.input_mut().events.push(egui::Event::Text("0012".into()));
    h.run_steps(3);
    assert!(h.query_by_role_and_label(Role::Button, "naca2412").is_none(), "filtered out: the search has the keys");
    // The field's cross, inside its right end.
    let search = h.query_all_by_role(Role::TextInput).find(|n| n.accesskit_node().value().as_deref() == Some("0012")).expect("the search field").rect();
    let list_right = rect_of(&h, "naca0012").right();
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
    click_at(&mut h, list_right - 10.0, search.center().y);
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
    assert_eq!(app.mix_state_line(), format!("2 airfoils, degree {}, {} sections, C3", group.degree, group.sections));
    // Esc closes the list.
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(h.query_by_role_and_label(Role::Button, "naca4415").is_none());
    // Closed with a search, it opens again with all three. Review finding 455.
    let button = rect_of(&h, "Add airfoil");
    let filled = |h: &Harness<'static, App>| crate::ui_tests::fills(h).contains(&(button, h.state().palette.selected));
    assert!(!filled(&h), "closed");
    click_at(&mut h, button.center().x, button.center().y);
    h.run_steps(3);
    h.input_mut().events.push(egui::Event::Text("4415".into()));
    h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(750.0, 4.0)));
    h.run_steps(3);
    // Its button stays filled while it is open, wherever the pointer is.
    assert!(filled(&h), "open");
    assert!(h.query_by_role_and_label(Role::Button, "naca0012").is_none(), "searched");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    click_at(&mut h, button.center().x, button.center().y);
    h.run_steps(3);
    assert!(h.query_by_role_and_label(Role::Button, "naca0012").is_some(), "opened again unsearched");
}

/// Dragging a spoke's handle changes the weights, which keep a sum of 1,
/// and the mix's curve with them; the drag is one gesture.
#[test]
fn dragging_the_chart_changes_the_mix() {
    let mut h = three_mixed();
    let before: Vec<f64> = h.state().mix.chosen.iter().map(|c| c.weight).collect();
    let curve = h.state().mix_view.plot.sampled().to_vec();
    assert!(!curve.is_empty());
    let handle = rect_of(&h, "Weight of naca2412 on the chart");
    // Spoke 0 points up: dragged up, its weight grows.
    drag(&mut h, handle.center(), handle.center() - egui::vec2(0.0, 40.0));
    h.run_steps(3);
    let after: Vec<f64> = h.state().mix.chosen.iter().map(|c| c.weight).collect();
    assert!(after[0] > before[0] + 0.05, "{before:?} {after:?}");
    assert!((mixed_sum(h.state()) - 1.0).abs() < 1e-12, "{after:?}");
    assert_ne!(h.state().mix_view.plot.sampled(), curve.as_slice(), "the curve follows");
    // A typed weight: the unlocked others make room.
    assert!(h.state_mut().set_mix_weight(1, 0.25));
    assert_eq!(h.state().mix.chosen[1].weight, 0.25);
    assert!((mixed_sum(h.state()) - 1.0).abs() < 1e-12);
    // Locked, a weight stays while the others change; a third lock is
    // refused.
    assert!(h.state_mut().set_mix_locked(1, true));
    assert!(!h.state_mut().set_mix_locked(0, true));
    h.run_steps(2);
    // A lock that is not available still says whether it is on.
    let refused = h.get_by_role_and_label(Role::Button, "Lock the weight of naca2412");
    assert!(refused.accesskit_node().is_disabled());
    assert_eq!(refused.accesskit_node().toggled(), Some(egui::accesskit::Toggled::False));
    assert!(h.state_mut().equal_mix_weights());
    assert_eq!(h.state().mix.chosen[1].weight, 0.25);
    assert!((h.state().mix.chosen[0].weight - 0.375).abs() < 1e-12);
    h.run_steps(2);
    assert_eq!(h.state().mix.equal_why_not(&h.state().projects).as_deref(), Some("The unlocked weights are equal already"));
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
    let said = format!("1 of 3 airfoils has no fit with degree {} and {} sections joined with C3: naca4415", g.degree, g.sections);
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
    h.state_mut().set_mix_runs(&[(0, runs[0])]);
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

/// The run of the mix on the sheet and its airfoil, as the project holds
/// it, the same as the mix is now.
fn stored(h: &mut Harness<'static, App>) -> (u32, AirfoilKey) {
    h.run_steps(2);
    let entry = h.state().mix.entry.unwrap_or_else(|| panic!("not in the project: {}", h.state().status));
    assert_eq!(h.state_mut().mix_in_project(), Some(entry.run), "{}", h.state().status);
    (entry.run, entry.airfoil)
}

/// The name of run `number`'s airfoil.
fn name_of(h: &Harness<'static, App>, number: u32) -> String {
    h.state().projects.airfoil_name(h.state().projects.run(number).unwrap().airfoil).to_string()
}

/// The numbers of the project's mixes, the newest first, as listed.
fn mixes(h: &Harness<'static, App>) -> Vec<u32> {
    h.state().stored_mixes().into_iter().map(|m| m.0).collect()
}

/// Another mix beside the one on the sheet: New mix, then `keys` chosen.
fn another(h: &mut Harness<'static, App>, keys: &[AirfoilKey]) -> u32 {
    h.state_mut().new_mix();
    for &key in keys {
        assert!(h.state_mut().choose_airfoil(key));
    }
    stored(h).0
}

/// The rows of the list as they were drawn last.
fn listed(h: &Harness<'static, App>) -> Vec<MixRow> {
    h.state().mix_view.list.as_ref().expect("the list was drawn").order.clone()
}

/// The stored mixes the list showed last, by run.
fn listed_mixes(h: &Harness<'static, App>) -> Vec<u32> {
    listed(h).into_iter().filter_map(|row| if let MixRow::Stored(n) = row { Some(n) } else { None }).collect()
}

/// The selected rows of the list.
fn selected(h: &Harness<'static, App>) -> Vec<MixRow> {
    h.state().mix_view.selected.iter().copied().collect()
}

/// Where `row` of the list is.
fn row_rect(h: &Harness<'static, App>, row: MixRow) -> egui::Rect {
    let grid = &h.state().mix_view.grid;
    let at = listed(h).iter().position(|r| *r == row).unwrap_or_else(|| panic!("{row:?} is not listed"));
    let top = grid.table_rect.top() + crate::grid::HEAD + at as f32 * crate::grid::ROW - grid.scrolled;
    egui::Rect::from_min_size(egui::pos2(grid.table_rect.left(), top), egui::vec2(grid.table_rect.width(), crate::grid::ROW))
}

/// Clicks the window at `pos` with `button`.
fn press_at(h: &mut Harness<'static, App>, pos: egui::Pos2, button: egui::PointerButton) {
    h.input_mut().events.push(egui::Event::PointerMoved(pos));
    h.run_steps(1);
    for pressed in [true, false] {
        h.input_mut().events.push(egui::Event::PointerButton { pos, button, pressed, modifiers: egui::Modifiers::NONE });
        h.run_steps(1);
    }
    h.run_steps(2);
}

/// Clicks `row` of the list with `button`, `modifiers` held.
fn click_row(h: &mut Harness<'static, App>, row: MixRow, button: egui::PointerButton, modifiers: egui::Modifiers) {
    let pos = row_rect(h, row).left_center() + egui::vec2(60.0, 0.0);
    h.input_mut().events.push(egui::Event::PointerMoved(pos));
    h.input_mut().events.push(egui::Event::ModifiersChanged(modifiers));
    h.run_steps(1);
    for pressed in [true, false] {
        h.input_mut().events.push(egui::Event::PointerButton { pos, button, pressed, modifiers });
        h.run_steps(1);
    }
    h.input_mut().events.push(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    h.run_steps(3);
}

/// Clicks `item` of the menu of stored mix `number`'s row.
fn row_menu(h: &mut Harness<'static, App>, number: u32, item: &str) {
    click_row(h, MixRow::Stored(number), egui::PointerButton::Secondary, egui::Modifiers::NONE);
    menu_item(h, item).unwrap_or_else(|| panic!("no {item:?}")).click();
    h.run_steps(3);
}

/// Three mixes of two airfoils, the first with the weight 0.2 of naca2412
/// (beside naca0012, which has no camber), then 0.45 and 0.7, the last on
/// the sheet: their runs.
fn three_mixes() -> (Harness<'static, App>, [u32; 3]) {
    let (mut h, keys) = three_airfoils();
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    let numbers = [0.2, 0.45, 0.7].map(|weight| {
        another(&mut h, &keys[..2]);
        assert!(h.state_mut().set_mix_weight(0, weight));
        stored(&mut h).0
    });
    h.run_steps(6);
    (h, numbers)
}

/// One airfoil is no mix; the second makes one, which is in the project at
/// once as an airfoil with the mix as its run, named by its name; the third
/// changes it there, under its numbers. Fewer than two leave it as it was.
#[test]
fn two_airfoils_are_a_mix_in_the_project() {
    let (mut h, keys) = three_airfoils();
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().set_mode(Mode::Mixing);
    let before = holds(h.state());
    h.state_mut().choose_airfoil(keys[0]);
    h.run_steps(2);
    let g = h.state().mix_group().unwrap();
    let why = format!("Choose two airfoils or more with a fit of degree {} and {} sections joined with C3: their mix is in the project at once", g.degree, g.sections);
    assert_eq!(h.state_mut().mix_why_not(), Some(why.clone()));
    assert!(h.query_by_label(&why).is_some(), "the column says what is missing");
    assert_eq!(holds(h.state()), before);
    h.state_mut().choose_airfoil(keys[1]);
    let (number, key) = stored(&mut h);
    let name = name_of(&h, number);
    assert_eq!(holds(h.state()), ([before.0.clone(), vec![number]].concat(), [before.1.clone(), vec![key]].concat()));
    assert_eq!(h.state().status, format!("Added {name} to the project as run {number}"));
    assert_eq!(h.state().mix.undo_text(), "&Undo add naca0012");
    let after = holds(h.state());
    h.state_mut().choose_airfoil(keys[2]);
    assert_eq!(stored(&mut h), (number, key), "changed in place");
    assert_eq!(holds(h.state()), after);
    let app = h.state();
    let run = app.projects.run(number).unwrap();
    assert_eq!(run.sources().map(<[_]>::len), Some(3));
    let blended = spline_airfoil_designer::mixing::blend_name(&["naca2412", "naca0012", "naca4415"], &app.mix_weights().iter().map(|m| m.2).collect::<Vec<_>>());
    // The status line names it as it is called now (review finding 666).
    assert_eq!(h.state().status, format!("Updated mix {number}, {blended}"));
    assert_eq!((name_of(&h, number), h.state().mix_name()), (blended.clone(), blended), "its name follows");
    // The mix's airfoil is one more of the group, but not to mix itself.
    assert_eq!(h.state().mix_groups()[0].1, 4);
    assert_eq!(h.state().mix_add_refusal(key).as_deref(), Some("This is the mix itself"));
    assert!(!h.state_mut().choose_airfoil(key));
    // One left: the project keeps the mix of the two.
    h.state_mut().remove_chosen(0);
    let two = h.state().projects.run(number).unwrap().clone();
    assert_eq!(two.sources().map(<[_]>::len), Some(2));
    h.state_mut().remove_chosen(0);
    h.run_steps(2);
    assert_eq!(h.state().projects.run(number), Some(&two));
    assert_eq!(h.state_mut().mix_why_not(), Some(why));
    assert!(h.query_by_label(&format!("Run {number} stays as it was: a mix needs two airfoils")).is_some());
    // None left: an empty draft, the mix still in the project.
    h.state_mut().remove_chosen(0);
    h.run_steps(2);
    assert!(h.state().mix.is_empty() && h.state().projects.run(number) == Some(&two));
    h.state_mut().mix_undo();
    h.state_mut().mix_undo();
    assert_eq!(stored(&mut h).0, number);
}

/// The column's line names the mix's run after a check, and Show in
/// project shows the run in Fitting, its row selected in the log, also
/// where the log is hidden and a filter hides the row. Every change is in
/// the project with it: a weight, a lock, the name typed. Deleted in
/// Fitting, the view has an empty draft.
#[test]
fn every_change_is_in_the_project() {
    let mut h = three_mixed();
    let (number, key) = stored(&mut h);
    let held = holds(h.state());
    let words = |h: &Harness<'static, App>| format!("In the project as run {number}, {}", name_of(h, number));
    assert!(h.query_by_label(&words(&h)).is_some(), "the column says where the mix is");
    for gone in ["Add to project", "Update mix"] {
        assert!(h.query_by_label(gone).is_none(), "{gone}");
    }
    shot(&mut h, "mixing_in_project");
    let outline = h.state().projects.airfoil_arc(key).unwrap().outline.coordinates.clone();
    assert!(h.state_mut().set_mix_weight(0, 0.6));
    assert_eq!(stored(&mut h), (number, key));
    assert_eq!(h.state().projects.run(number).unwrap().sources().unwrap()[0].weight, 0.6);
    assert_ne!(h.state().projects.airfoil_arc(key).unwrap().outline.coordinates, outline, "the outline is the new mix's");
    assert!(h.query_by_label(&words(&h)).is_some());
    assert!(h.state_mut().set_mix_locked(0, true));
    assert_eq!(stored(&mut h), (number, key));
    assert!(h.state().projects.run(number).unwrap().sources().unwrap()[0].locked);
    // The name, once the field lets go of the keys.
    h.get_by_role_and_label(Role::TextInput, "Name").click();
    h.run_steps(2);
    h.state_mut().projects.modified = false;
    h.input_mut().events.push(egui::Event::Text("Wing root".into()));
    h.run_steps(2);
    assert_ne!(name_of(&h, number), "Wing root", "while it is typed");
    assert!(h.state().has_unsaved(), "but asked about");
    key_enter(&mut h);
    assert_eq!(name_of(&h, number), "Wing root");
    assert_eq!(h.state().mix.undo_text(), "&Undo name");
    assert_eq!(holds(h.state()), held, "one mix all along");
    // Shown in the project, the log hidden and filtered to nothing.
    h.state_mut().set_explorer_visible(false);
    h.state_mut().explorer.grid.filters.text = "nothing has this name".into();
    h.state_mut().filters_changed();
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Show in project").click();
    h.run_steps(3);
    let row = Row::Run(number);
    let app = h.state_mut();
    assert_eq!((app.mode, app.shown_run()), (Mode::Fitting, Some(number)));
    assert!(app.explorer_visible && app.projects.selected.iter().eq([&row]));
    assert!(app.table().order.contains(&row), "listed");
    shot(&mut h, "mixing_shown_in_project");
    // Deleted there, the mix is not in the project any more.
    h.state_mut().delete_selected_runs();
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(2);
    assert!(h.state().mix.is_empty());
}

/// Presses Enter in the field that has the keys.
fn key_enter(h: &mut Harness<'static, App>) {
    key(h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(2);
}

/// A drag of the chart changes the stored mix when it ends, not before, and
/// the column says nothing else meanwhile.
#[test]
fn a_drag_is_stored_when_it_ends() {
    let mut h = three_mixed();
    let (number, _) = stored(&mut h);
    let run = h.state().projects.run(number).unwrap().clone();
    let at = rect_of(&h, "Weight of naca2412 on the chart").center();
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    h.input_mut().events.extend([egui::Event::PointerMoved(at), button(at, true)]);
    h.run_steps(2);
    for k in 1..5 {
        h.input_mut().events.push(egui::Event::PointerMoved(at - egui::vec2(0.0, 10.0 * k as f32)));
        h.run_steps(1);
    }
    assert!(h.state().mix.dragging);
    assert_ne!(h.state().mix_weights()[0].2, run.sources().unwrap()[0].weight);
    assert_eq!(h.state().projects.run(number), Some(&run), "not while it is dragged");
    assert!(h.query_by_label_contains(&format!("In the project as run {number}")).is_some() && h.query_by_label("Update mix").is_none());
    h.input_mut().events.push(button(at - egui::vec2(0.0, 40.0), false));
    h.run_steps(3);
    assert!(!h.state().mix.dragging);
    assert_eq!(stored(&mut h).0, number);
    assert_ne!(h.state().projects.run(number), Some(&run));
    assert_eq!(h.state().mix.undo_text(), "&Undo weights");
}

/// Presses on the handle named `name` and drags it a little, the button
/// still down: where it was pressed.
fn hold_handle(h: &mut Harness<'static, App>, name: &str) -> egui::Pos2 {
    let at = press_handle(h, name);
    for k in 1..=4 {
        h.input_mut().events.push(egui::Event::PointerMoved(at + egui::vec2(3.0 * k as f32, 2.0 * k as f32)));
        h.run_steps(1);
    }
    assert!(h.state().mix.dragging, "{name}'s handle is held");
    at
}

/// Presses on the handle named `name` without moving it, the button still
/// down: where it was pressed. The chart holds the handle from the press.
fn press_handle(h: &mut Harness<'static, App>, name: &str) -> egui::Pos2 {
    let at = rect_of(h, &format!("Weight of {name} on the chart")).center();
    h.input_mut().events.extend([egui::Event::PointerMoved(at), pointer(at, true)]);
    h.run_steps(2);
    assert!(h.state().mix.dragging, "{name}'s handle is held");
    at
}

/// The primary button pressed or let go at `pos`.
fn pointer(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }
}

/// Ctrl+Z while a handle of the chart is held takes back the drag itself:
/// the drag ends as its own step, stored in the project as its end would
/// store it, and the chart lets go of the handle, so the rest of the press
/// moves nothing. Ctrl+Z again, the button still down, takes back the
/// airfoil added before, whose spoke was the one held, and Ctrl+Y brings
/// it back. Ctrl+Y while a handle is held keeps the drag as a step, which
/// leaves nothing to redo (review finding 138).
#[test]
fn undo_while_a_handle_is_held_takes_back_the_drag() {
    let mut h = three_mixed();
    let (number, _) = stored(&mut h);
    let run = h.state().projects.run(number).unwrap().clone();
    let before = chosen_weights(&h);
    let at = hold_handle(&mut h, "naca4415");
    let dragged = chosen_weights(&h);
    assert_ne!(dragged, before);
    key(&mut h, egui::Key::Z, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(h.state().mix.chosen.len(), 3, "the drag was taken back, not the airfoil added before it");
    assert_eq!(chosen_weights(&h), before);
    assert_eq!(h.state().projects.run(number), Some(&run), "the project's mix as before the drag");
    assert!(!h.state().mix.dragging, "the handle was let go");
    h.input_mut().events.push(egui::Event::PointerMoved(at + egui::vec2(30.0, 20.0)));
    h.run_steps(2);
    assert_eq!(chosen_weights(&h), before, "the rest of the press moves nothing");
    key(&mut h, egui::Key::Z, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(h.state().mix.chosen.len(), 2, "the airfoil added before");
    h.input_mut().events.push(egui::Event::PointerMoved(at));
    h.run_steps(2);
    key(&mut h, egui::Key::Y, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(chosen_weights(&h), before, "added again");
    h.input_mut().events.push(pointer(at, false));
    h.run_steps(2);
    key(&mut h, egui::Key::Y, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(chosen_weights(&h), dragged, "the drag is a step of its own");

    // naca4415 removed and the removal taken back: Ctrl+Y with its handle
    // held would remove it again.
    h.state_mut().remove_chosen(2);
    h.run_steps(2);
    h.state_mut().mix_undo();
    h.run_steps(2);
    assert_eq!(h.state().mix.chosen.len(), 3);
    let at = hold_handle(&mut h, "naca4415");
    let held = chosen_weights(&h);
    key(&mut h, egui::Key::Y, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(chosen_weights(&h), held, "the drag stays, as a step");
    assert!(!h.state().mix.dragging && !h.state().mix.can_redo());
    h.input_mut().events.push(pointer(at, false));
    h.run_steps(2);
    assert_eq!(chosen_weights(&h), held);
    h.state_mut().mix_undo();
    h.run_steps(2);
    assert_eq!(chosen_weights(&h), dragged, "Undo takes the drag back");
}

/// A press on a handle of the chart that has moved no weight is no step:
/// Ctrl+Z with the button still down takes back the step before the press
/// (the airfoil added last) and the chart lets go of the handle, and Ctrl+Y
/// with a handle held the same way takes that step again, as the press left
/// it to redo (review finding 138).
#[test]
fn a_press_on_a_handle_that_moved_no_weight_is_no_step() {
    let mut h = three_mixed();
    let before = chosen_weights(&h);
    let at = press_handle(&mut h, "naca4415");
    assert_eq!(chosen_weights(&h), before, "the press moved no weight");
    key(&mut h, egui::Key::Z, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(h.state().mix.chosen.len(), 2, "the airfoil added before the press was taken back");
    assert!(!h.state().mix.dragging, "the handle was let go");
    let two = chosen_weights(&h);
    let away = at + egui::vec2(30.0, 20.0);
    h.input_mut().events.push(egui::Event::PointerMoved(away));
    h.run_steps(2);
    assert_eq!(chosen_weights(&h), two, "the rest of the press moves nothing");
    h.input_mut().events.push(pointer(away, false));
    h.run_steps(2);
    assert!(h.state().mix.can_redo(), "the press left the step to redo");

    let away = press_handle(&mut h, "naca2412") + egui::vec2(30.0, 20.0);
    assert_eq!(chosen_weights(&h), two, "the press moved no weight");
    key(&mut h, egui::Key::Y, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(chosen_weights(&h), before, "the airfoil added again");
    assert!(!h.state().mix.dragging, "the handle was let go");
    h.input_mut().events.push(egui::Event::PointerMoved(away));
    h.run_steps(2);
    assert_eq!(chosen_weights(&h), before, "the rest of the press moves nothing");
    h.input_mut().events.push(pointer(away, false));
    h.run_steps(2);
    assert_eq!(chosen_weights(&h), before);
    assert!(!h.state().mix.can_redo());
}

/// Only the primary button takes a handle of the weights chart: a right or
/// middle click on a spoke's track, or a drag with either from a handle,
/// moves no weight, stores nothing and is no step (review finding 146).
#[test]
fn only_the_primary_button_moves_a_weight_on_the_chart() {
    let mut h = three_mixed();
    let (number, _) = stored(&mut h);
    let run = h.state().projects.run(number).unwrap().clone();
    let (before, undo) = (chosen_weights(&h), h.state().mix.undo_text());
    let handle = rect_of(&h, "Weight of naca2412 on the chart").center();
    let track = handle - egui::vec2(0.0, 25.0);
    for button in [egui::PointerButton::Secondary, egui::PointerButton::Middle] {
        press_at(&mut h, track, button);
        assert_eq!(chosen_weights(&h), before, "a {button:?} click on the track");
        let at = |pressed| egui::Event::PointerButton { pos: handle, button, pressed, modifiers: Default::default() };
        h.input_mut().events.extend([egui::Event::PointerMoved(handle), at(true)]);
        h.run_steps(2);
        for k in 1..=4 {
            h.input_mut().events.push(egui::Event::PointerMoved(handle - egui::vec2(0.0, 10.0 * k as f32)));
            h.run_steps(1);
        }
        h.input_mut().events.push(at(false));
        h.run_steps(2);
        assert_eq!(chosen_weights(&h), before, "a {button:?} drag from the handle");
    }
    assert_eq!(h.state().projects.run(number), Some(&run), "nothing stored");
    assert_eq!(h.state().mix.undo_text(), undo, "no step");
    // The primary button on the track takes the handle there.
    press_at(&mut h, track, egui::PointerButton::Primary);
    assert!(chosen_weights(&h)[0] > before[0] + 0.05, "{before:?} to {:?}", chosen_weights(&h));
}

/// A weight's handle dragged past the rim, where the others are 0, and back
/// where it began in the same drag gives the weights back as they were: the
/// others share what it leaves in the proportions they had when it was
/// taken, whatever way the pointer went (review finding 147).
#[test]
fn a_handle_dragged_to_the_rim_and_back_keeps_the_others_proportions() {
    let mut h = three_mixed();
    assert!(h.state_mut().set_mix_weight(0, 0.2));
    assert!(h.state_mut().set_mix_weight(1, 0.5));
    h.run_steps(3);
    let before = chosen_weights(&h);
    assert!((before[1] - 0.5).abs() < 1e-12 && (before[1] - before[2]).abs() > 0.1, "{before:?}");
    let at = press_handle(&mut h, "naca2412");
    let to = |h: &mut Harness<'static, App>, k: usize| {
        h.input_mut().events.push(egui::Event::PointerMoved(at - egui::vec2(0.0, 25.0 * k as f32)));
        h.run_steps(1);
    };
    for k in 1..=10 {
        to(&mut h, k);
    }
    let rim = chosen_weights(&h);
    assert_eq!(rim, [1.0, 0.0, 0.0], "at the rim");
    for k in (0..10).rev() {
        to(&mut h, k);
    }
    h.input_mut().events.push(pointer(at, false));
    h.run_steps(3);
    let after = chosen_weights(&h);
    assert!(before.iter().zip(&after).all(|(a, b)| (a - b).abs() < 1e-4), "{before:?} to the rim and back: {after:?}");
}

/// Ctrl+Y while a handle of the chart is held and nothing is left to redo
/// (the usual case) ends the drag first, as its end would: the drag is a
/// step of its own that Undo names, the chart lets go of the handle, so
/// the rest of the press moves no weight, and Redo then finds nothing to
/// take again, which the status line says.
#[test]
fn redo_with_nothing_to_redo_ends_a_held_drag_first() {
    let mut h = three_mixed();
    assert!(!h.state().mix.can_redo());
    let at = hold_handle(&mut h, "naca4415");
    let held = chosen_weights(&h);
    h.state_mut().status.clear();
    undo_key(&mut h, false);
    assert!(!h.state().mix.dragging, "the handle was let go");
    assert_eq!(h.state().mix.undo_text(), "&Undo weights", "the drag is a step of its own");
    assert_eq!(h.state().status, "Nothing to redo");
    assert_eq!(chosen_weights(&h), held);
    let away = at + egui::vec2(30.0, 20.0);
    h.input_mut().events.push(egui::Event::PointerMoved(away));
    h.run_steps(2);
    assert_eq!(chosen_weights(&h), held, "the rest of the press moves no weight");
    h.input_mut().events.push(pointer(away, false));
    h.run_steps(2);
    assert_eq!(chosen_weights(&h), held);
    assert_eq!(h.state().mix.undo_text(), "&Undo weights");
}

/// Ctrl+Z from the Name field takes back the name typed there, also where
/// the mix's history holds no step yet, and Ctrl+Y brings it again: the
/// field's own steps, so the mix has none to redo.
#[test]
fn undo_from_the_name_field_takes_back_the_name_typed() {
    let (mut h, _) = three_airfoils();
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    assert!(!h.state().mix.can_undo(), "nothing to undo before the name");
    h.get_by_role_and_label(Role::TextInput, "Name").click();
    h.run_steps(2);
    h.input_mut().events.push(egui::Event::Text("Wing root".into()));
    h.run_steps(2);
    assert_eq!(h.state().mix.name, "Wing root");
    h.state_mut().status.clear();
    undo_key(&mut h, true);
    assert_ne!(h.state().status, "Nothing to undo");
    assert_eq!(h.state().mix.name, "", "the name typed was taken back");
    assert_eq!(h.get_by_role_and_label(Role::TextInput, "Name").accesskit_node().value().as_deref().unwrap_or_default(), "");
    assert!(!h.state().mix.can_undo() && !h.state().mix.can_redo(), "no step of the mix");
    undo_key(&mut h, false);
    assert_eq!(h.state().mix.name, "Wing root", "taken again");
}

/// The weights as the user set them, in the order chosen.
fn chosen_weights(h: &Harness<'static, App>) -> Vec<f64> {
    h.state().mix.chosen.iter().map(|c| c.weight).collect()
}

/// A click into the weight field of `name`, then `text` typed over it
/// without Enter.
fn type_weight(h: &mut Harness<'static, App>, name: &str, text: &str) {
    let field = rect_of(h, &format!("Weight of {name}"));
    click_at(h, field.left() + 12.0, field.center().y);
    key(h, egui::Key::A, egui::Modifiers::COMMAND);
    h.input_mut().events.push(egui::Event::Text(text.into()));
    h.run_steps(2);
}

/// A click on the sheet, away from the column.
fn click_sheet(h: &mut Harness<'static, App>) {
    let at = h.state().regions.sheet.center();
    click_at(h, at.x, at.y);
}

/// A weight field that has the keys writes nothing back over a drag of the
/// chart. A number typed into it and not entered counts first: the drag
/// takes the keys from the field, which takes the number, and the others
/// make room from there (review finding 55).
#[test]
fn a_weight_field_with_the_keys_leaves_the_chart_s_drag() {
    let mut h = three_mixed();
    let field = rect_of(&h, "Weight of naca2412");
    click_at(&mut h, field.left() + 12.0, field.center().y);
    let rest = chosen_weights(&h);
    let handle = rect_of(&h, "Weight of naca2412 on the chart");
    drag(&mut h, handle.center(), handle.center() - egui::vec2(0.0, 40.0));
    h.run_steps(3);
    let dragged = chosen_weights(&h);
    assert!(dragged[0] > rest[0] + 0.05, "{rest:?} {dragged:?}");
    click_sheet(&mut h);
    assert_eq!(chosen_weights(&h), dragged, "the field wrote nothing back");
    // 0.5 typed for naca2412, then naca0012's handle dragged: 2412 and 4415
    // make room in the proportion the typed number left them, 2 to 1.
    assert!(h.state_mut().equal_mix_weights());
    h.run_steps(2);
    type_weight(&mut h, "naca2412", "0.5");
    assert!((chosen_weights(&h)[0] - 1.0 / 3.0).abs() < 1e-12, "still being typed");
    let handle = rect_of(&h, "Weight of naca0012 on the chart");
    drag(&mut h, handle.center(), handle.center() + egui::vec2(0.0, 40.0));
    h.run_steps(3);
    let w = chosen_weights(&h);
    assert!((w[1] - 0.25).abs() > 0.01, "the drag moved naca0012: {w:?}");
    assert!((w[0] / w[2] - 2.0).abs() < 1e-9, "the typed number counted first: {w:?}");
    assert!(h.get_by_label("Weight of naca0012 on the chart").is_focused(), "the drag took the keys to its handle");
}

/// A press on a spoke's track, off its handle, takes the handle there once
/// a number typed into a weight field and not entered is taken: a click
/// and a drag that begin on the track go on from the weight typed, as one
/// that begins on a handle does. A handle pressed as the pointer comes to
/// it moves nothing before the number is taken (review finding 55).
#[test]
fn a_press_on_a_track_takes_the_number_typed_first() {
    let mut h = three_mixed();
    let centre = rect_of(&h, "Center of the mix").center();
    let handle = rect_of(&h, "Weight of naca0012 on the chart").center();
    // naca0012's spoke, half as far again from the middle as its handle.
    let track = centre + (handle - centre) * 1.5;
    assert!((track - handle).length() > crate::theme::size::RADAR_HIT, "off the handle");
    let typed_first = |h: &Harness<'static, App>, what: &str| {
        let w = chosen_weights(h);
        assert!(w[1] > 0.45, "{what} moved naca0012 out: {w:?}");
        assert!((w[0] / w[2] - 2.0).abs() < 1e-9, "{what}: the typed number counted first: {w:?}");
        assert!(h.get_by_label("Weight of naca0012 on the chart").is_focused(), "{what} took the keys to its handle");
    };
    type_weight(&mut h, "naca2412", "0.5");
    click_at(&mut h, track.x, track.y);
    typed_first(&h, "a click");
    assert!(h.state_mut().equal_mix_weights());
    h.run_steps(2);
    type_weight(&mut h, "naca2412", "0.5");
    drag(&mut h, track, track + (handle - centre) * 0.2);
    typed_first(&h, "a drag");
    // The pointer comes to the handle and presses in one frame.
    assert!(h.state_mut().equal_mix_weights());
    h.run_steps(2);
    type_weight(&mut h, "naca2412", "0.5");
    let button = |pressed| egui::Event::PointerButton { pos: handle, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    h.input_mut().events.extend([egui::Event::PointerMoved(handle), button(true)]);
    h.run_steps(2);
    h.input_mut().events.push(button(false));
    h.run_steps(2);
    let w = chosen_weights(&h);
    assert!(w.iter().zip([0.5, 0.25, 0.25]).all(|(a, b)| (a - b).abs() < 1e-12), "the press moved nothing: {w:?}");
}

/// A tap whose press and release come in one frame takes the handle to
/// where it is on the spoke's track, in one step of the history; with a
/// number typed and not entered, that counts first (review finding 167).
#[test]
fn a_tap_within_a_frame_on_a_track_is_one_step() {
    let mut h = three_mixed();
    let centre = rect_of(&h, "Center of the mix").center();
    let handle = rect_of(&h, "Weight of naca0012 on the chart").center();
    let track = centre + (handle - centre) * 1.5;
    let tap = |h: &mut Harness<'static, App>, pos: egui::Pos2| {
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        h.input_mut().events.extend([egui::Event::PointerMoved(pos), button(true), button(false)]);
        h.run_steps(4);
    };
    let before = chosen_weights(&h);
    tap(&mut h, track);
    let after = chosen_weights(&h);
    assert!(after[1] > 0.45, "{after:?}");
    assert!(h.get_by_label("Weight of naca0012 on the chart").is_focused());
    key(&mut h, egui::Key::Z, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(chosen_weights(&h), before, "one step");
    type_weight(&mut h, "naca2412", "0.5");
    tap(&mut h, track);
    let w = chosen_weights(&h);
    assert!(w[1] > 0.45 && (w[0] / w[2] - 2.0).abs() < 1e-9, "the typed number counted first: {w:?}");
    assert!(h.get_by_label("Weight of naca0012 on the chart").is_focused());
}

/// Equal weights clicked while a weight field has the keys makes them
/// equal: after a click into the field, and after a number typed there and
/// not entered, which is taken first (review findings 54, 55).
#[test]
fn equal_weights_with_the_keys_in_a_weight_field() {
    let mut h = three_mixed();
    let equal = |h: &Harness<'static, App>| chosen_weights(h).iter().all(|w| (w - 1.0 / 3.0).abs() < 1e-12);
    assert!(h.state_mut().set_mix_weight(0, 0.6));
    h.run_steps(3);
    let field = rect_of(&h, "Weight of naca0012");
    click_at(&mut h, field.left() + 12.0, field.center().y);
    let button = rect_of(&h, "Equal weights");
    click_at(&mut h, button.center().x, button.center().y);
    h.run_steps(2);
    assert!(equal(&h), "{:?}", chosen_weights(&h));
    // naca2412 at the share Equal weights gives it, the others not: 0.7
    // typed there is taken before Equal weights makes them equal.
    for (c, w) in h.state_mut().mix.chosen.iter_mut().zip([1.0 / 3.0, 0.5, 1.0 / 6.0]) {
        c.weight = w;
    }
    h.run_steps(2);
    type_weight(&mut h, "naca2412", "0.7");
    click_at(&mut h, button.center().x, button.center().y);
    h.run_steps(2);
    assert!(equal(&h), "{:?}", chosen_weights(&h));
    click_sheet(&mut h);
    assert!(equal(&h), "nothing written back: {:?}", chosen_weights(&h));
}

/// What the rows' controls and the chart's handles do, worked as a user
/// does: a weight typed with Enter, Lock, Equal weights, an arrow key on a
/// handle, a drag of the handle in the middle, Remove. Each does it to the
/// airfoil it names, is stored in the mix's run, and is one step to undo.
#[test]
fn every_control_of_the_mix_is_one_stored_step() {
    type Mixed = Vec<(String, f64, bool)>;
    let mut h = three_mixed();
    let (number, _) = stored(&mut h);
    let mixed = |h: &Harness<'static, App>| h.state().mix.chosen.iter().map(|c| (c.name.clone(), c.weight, c.locked)).collect::<Mixed>();
    let in_run = |h: &Harness<'static, App>| h.state().projects.run(number).unwrap().sources().unwrap().iter().map(|s| (s.name.clone(), s.weight, s.locked)).collect::<Mixed>();
    let near = |a: &Mixed, b: &Mixed| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 1e-9 && a.2 == b.2);
    // Does `act`, which leaves `then` mixed, and back and again.
    let step = |h: &mut Harness<'static, App>, what: &str, act: &dyn Fn(&mut Harness<'static, App>), then: &[(&str, f64, bool)]| {
        let before = mixed(h);
        act(h);
        h.run_steps(3);
        let then: Mixed = then.iter().map(|&(name, weight, locked)| (name.into(), weight, locked)).collect();
        assert!(near(&mixed(h), &then), "{what}: {:?}", mixed(h));
        assert!(near(&in_run(h), &then), "{what}, stored: {:?}", in_run(h));
        undo_key(h, true);
        assert!(near(&mixed(h), &before) && near(&in_run(h), &before), "{what}, undone: {:?} {:?}", mixed(h), in_run(h));
        undo_key(h, false);
        assert!(near(&mixed(h), &then) && near(&in_run(h), &then), "{what}, again: {:?} {:?}", mixed(h), in_run(h));
    };
    let click = |label: &'static str| {
        move |h: &mut Harness<'static, App>| {
            let at = rect_of(h, label).center();
            click_at(h, at.x, at.y);
        }
    };
    let type_06 = |h: &mut Harness<'static, App>| {
        type_weight(h, "naca2412", "0.6");
        key_enter(h);
    };
    step(&mut h, "0.6 typed", &type_06, &[("naca2412", 0.6, false), ("naca0012", 0.2, false), ("naca4415", 0.2, false)]);
    step(&mut h, "Lock", &click("Lock the weight of naca0012"), &[("naca2412", 0.6, false), ("naca0012", 0.2, true), ("naca4415", 0.2, false)]);
    step(&mut h, "Equal weights", &click("Equal weights"), &[("naca2412", 0.4, false), ("naca0012", 0.2, true), ("naca4415", 0.4, false)]);
    let arrow = |h: &mut Harness<'static, App>| {
        click("Weight of naca2412 on the chart")(h);
        key(h, egui::Key::ArrowUp, egui::Modifiers::NONE);
    };
    step(&mut h, "Up on a handle", &arrow, &[("naca2412", 0.41, false), ("naca0012", 0.2, true), ("naca4415", 0.39, false)]);
    step(&mut h, "Unlock", &click("Lock the weight of naca0012"), &[("naca2412", 0.41, false), ("naca0012", 0.2, false), ("naca4415", 0.39, false)]);
    // The handle in the middle dragged up, towards naca2412: one step,
    // whatever weights it leaves.
    let before = mixed(&h);
    let at = rect_of(&h, "Center of the mix").center();
    drag(&mut h, at, at - egui::vec2(0.0, 20.0));
    h.run_steps(3);
    let dragged = mixed(&h);
    assert!(dragged[0].1 > before[0].1 + 0.01 && (mixed_sum(h.state()) - 1.0).abs() < 1e-9, "{before:?} {dragged:?}");
    assert!(near(&in_run(&h), &dragged), "{:?}", in_run(&h));
    undo_key(&mut h, true);
    assert!(near(&mixed(&h), &before) && near(&in_run(&h), &before), "one step: {:?}", mixed(&h));
    step(&mut h, "Remove", &click("Remove naca0012"), &[("naca2412", 0.41 / 0.8, false), ("naca4415", 0.39 / 0.8, false)]);
}

/// Going through the weight fields without typing, with the mouse or Tab,
/// changes nothing: a third shown as 0.333 stays a third, nothing is
/// stored and there is no step to undo. The text a weight reads as, typed
/// over it, is no change either (review finding 63).
#[test]
fn going_through_the_weight_fields_changes_nothing() {
    let mut h = three_mixed();
    h.state_mut().projects.modified = false;
    let (before, undo) = (chosen_weights(&h), h.state().mix.undo_text());
    let stored = h.state().mix.entry.and_then(|e| h.state().projects.run(e.run).cloned());
    let unchanged = |h: &Harness<'static, App>| {
        assert_eq!(chosen_weights(h), before);
        assert_eq!(h.state().mix.undo_text(), undo);
        assert!(!h.state().projects.modified);
        assert_eq!(h.state().mix.entry.and_then(|e| h.state().projects.run(e.run).cloned()), stored);
    };
    for name in ["naca2412", "naca0012", "naca4415"] {
        let field = rect_of(&h, &format!("Weight of {name}"));
        click_at(&mut h, field.left() + 12.0, field.center().y);
        click_sheet(&mut h);
    }
    unchanged(&h);
    let field = rect_of(&h, "Weight of naca2412");
    click_at(&mut h, field.left() + 12.0, field.center().y);
    for _ in 0..12 {
        key(&mut h, egui::Key::Tab, egui::Modifiers::NONE);
    }
    click_sheet(&mut h);
    unchanged(&h);
    type_weight(&mut h, "naca0012", "0.333");
    key_enter(&mut h);
    unchanged(&h);
}

/// A weight typed and not entered when Ctrl+1 is pressed is taken into its
/// own mix before Fitting comes, and into no other mix of the airfoil
/// (review finding 56).
#[test]
fn a_weight_typed_before_ctrl_1_stays_in_its_mix() {
    let mut h = three_mixed();
    let a = h.state().mix.entry.expect("stored").run;
    h.state_mut().duplicate_mix(a);
    h.run_steps(4);
    let b = h.state().mix.entry.expect("the duplicate").run;
    assert_ne!(a, b);
    let in_b = h.state().projects.run(b).unwrap().origin.clone();
    h.state_mut().adjust_mix(a);
    h.run_steps(4);
    type_weight(&mut h, "naca2412", "0.5");
    key(&mut h, egui::Key::Num1, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(h.state().mode, Mode::Fitting);
    let weight_of = |h: &Harness<'static, App>, run: u32| {
        let sources = h.state().projects.run(run).and_then(|r| r.sources()).unwrap_or_default().to_vec();
        sources.iter().find(|s| s.name == "naca2412").map(|s| s.weight)
    };
    assert!(weight_of(&h, a).is_some_and(|w| (w - 0.5).abs() < 1e-9), "taken into its own mix: {:?}", weight_of(&h, a));
    h.state_mut().adjust_mix(b);
    h.run_steps(5);
    assert_eq!(h.state().projects.run(b).unwrap().origin, in_b, "the other mix is as it was");
    assert!((chosen_weights(&h)[0] - 1.0 / 3.0).abs() < 1e-9, "{:?}", chosen_weights(&h));
}

/// Ctrl+E pressed while a weight is typed and not entered: the mix takes
/// the weight, then Export CAD opens, on the mix it writes, also where it
/// is a window of its own, which leaves the main window's field the keys
/// (review finding 803).
#[test]
fn ctrl_e_exports_the_weight_typed() {
    let mut h = three_mixed();
    dialogs_in_own_windows(&mut h);
    type_weight(&mut h, "naca2412", "0.5");
    assert!((chosen_weights(&h)[0] - 1.0 / 3.0).abs() < 1e-12, "still being typed");
    key(&mut h, egui::Key::E, egui::Modifiers::COMMAND);
    assert!(matches!(h.state().dialog, Some(crate::dialogs::Dialog::Cad(..))), "{}", h.state().status);
    assert!((chosen_weights(&h)[0] - 0.5).abs() < 1e-12, "{:?}", chosen_weights(&h));
}

/// The main window told to close, for one frame: whether it stays.
fn told_to_close(h: &mut Harness<'static, App>) -> bool {
    h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
    h.step();
    let stays = commanded(h, &egui::ViewportCommand::CancelClose);
    h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events.clear();
    stays
}

/// Whether the last frame gave the main window `command`.
fn commanded(h: &Harness<'static, App>, command: &egui::ViewportCommand) -> bool {
    h.output().viewport_output.get(&egui::ViewportId::ROOT).is_some_and(|v| v.commands.contains(command))
}

/// A weight typed and not entered is a change of the project for whatever
/// closes it or shows another: Ctrl+W and the window's close take it and
/// ask about unsaved changes, and Save writes the file with it (review
/// finding 804); Ctrl+Shift+N and a project dropped on the window take it
/// and leave its project unsaved in its tab.
#[test]
fn a_weight_typed_is_a_change_before_the_project_goes() {
    type Way = fn(&mut Harness<'static, App>, &std::path::Path);
    let ways: [(&str, bool, Way); 4] = [
        ("Ctrl+W", true, |h, _| key(h, egui::Key::W, egui::Modifiers::COMMAND)),
        ("the window's close", true, |h, _| assert!(told_to_close(h), "the window stays for the question")),
        ("Ctrl+Shift+N", false, |h, _| key(h, egui::Key::N, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT)),
        ("a project dropped", false, |h, other| drop_file(h, other)),
    ];
    for (way, asks, act) in ways {
        let dir = tempfile::tempdir().unwrap();
        let (mut h, path) = three_mixed_saved(dir.path());
        let (number, _) = stored(&mut h);
        let other = dir.path().join("other.asfproj");
        std::fs::copy(&path, &other).unwrap();
        type_weight(&mut h, "naca2412", "0.5");
        assert!(!h.state().has_unsaved(), "still being typed");
        let project = h.state().projects.id;
        act(&mut h, &other);
        h.run_steps(3);
        if asks {
            assert!(question(&h).is_some_and(|(q, _)| q.starts_with("Save the changes to library.asfproj?")), "{way}: {}", h.state().status);
            answer(&mut h, "Save library.asfproj");
        } else {
            assert!(question(&h).is_none() && h.state().projects.id != project && h.state().unsaved_aside(), "{way}: {}", h.state().status);
            assert!(h.state_mut().show_project(project));
            assert!((chosen_weights(&h)[0] - 0.5).abs() < 1e-12, "{way}: {:?}", chosen_weights(&h));
            h.state_mut().on_save_project();
            h.run_steps(2);
        }
        let sources = in_file(&path).run(number).unwrap().sources().unwrap().to_vec();
        let weight = sources.iter().find(|s| s.name == "naca2412").map(|s| s.weight);
        assert!(weight.is_some_and(|w| (w - 0.5).abs() < 1e-9), "{way}: {weight:?}");
    }
}

/// What asks as the app is left (the browser's page, Cmd+Q, the end of a
/// Windows session) counts a weight typed and not entered as a change not
/// saved. The window closed while it is minimized, when no field is drawn,
/// is shown, takes the weight and is told to close again, and then asks
/// (review finding 804).
#[test]
fn a_weight_typed_counts_as_work_while_no_field_is_drawn() {
    let dir = tempfile::tempdir().unwrap();
    let (mut h, _) = three_mixed_saved(dir.path());
    assert!(!h.state().has_unsaved() && !h.state().weight_typed(&h.ctx));
    type_weight(&mut h, "naca2412", "0.5");
    assert!(!h.state().has_unsaved() && h.state().weight_typed(&h.ctx));
    h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().minimized = Some(true);
    assert!(told_to_close(&mut h), "the window stays");
    assert!(commanded(&h, &egui::ViewportCommand::Minimized(false)), "and is shown");
    h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().minimized = Some(false);
    if !commanded(&h, &egui::ViewportCommand::Close) {
        h.step();
        assert!(commanded(&h, &egui::ViewportCommand::Close), "drawn, it is told to close again");
    }
    assert!((chosen_weights(&h)[0] - 0.5).abs() < 1e-12, "{:?}", chosen_weights(&h));
    assert!(told_to_close(&mut h), "the window stays for the question");
    assert!(question(&h).is_some());
}

/// Esc in a weight field drops the weight typed: the mix and its history
/// stay as they were (review finding 69). A lock clicked in a row above a
/// weight typed and not entered acts once the weight is taken: 0.5 typed
/// for naca0012, then naca2412 locked, leaves naca2412 locked at the 0.25
/// the typed weight left it (review finding 798).
#[test]
fn a_lock_acts_after_the_weight_typed_below_it() {
    let mut h = three_mixed();
    let (before, undo) = (chosen_weights(&h), h.state().mix.undo_text());
    type_weight(&mut h, "naca0012", "0.5");
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(2);
    assert_eq!((chosen_weights(&h), h.state().mix.undo_text()), (before.clone(), undo), "Esc took nothing");
    type_weight(&mut h, "naca0012", "0.5");
    let lock = rect_of(&h, "Lock the weight of naca2412");
    click_at(&mut h, lock.center().x, lock.center().y);
    h.run_steps(2);
    let w = chosen_weights(&h);
    assert!(h.state().mix.chosen[0].locked, "naca2412 locked");
    assert!((w[0] - 0.25).abs() < 1e-12 && (w[1] - 0.5).abs() < 1e-12 && (w[2] - 0.25).abs() < 1e-12, "the weight typed first, then the lock: {w:?}");
}

/// A weight field that its lock makes not available keeps nothing typed:
/// 1,000 kept in naca0012's weight after Tab goes once naca0012 is locked,
/// and the field shows the weight without the keys (review finding 64).
#[test]
fn a_locked_weight_keeps_nothing_it_cannot_read() {
    // The text of naca0012's weight field, and whether it has the keys.
    fn weight_field(h: &Harness<'static, App>) -> (String, bool) {
        let node = h.get_by_role_and_label(Role::TextInput, "Weight of naca0012");
        (node.accesskit_node().value().unwrap_or_default(), node.accesskit_node().is_focused())
    }
    let mut h = three_mixed();
    let before = chosen_weights(&h);
    let shown = weight_field(&h).0;
    type_weight(&mut h, "naca0012", "1,000");
    key(&mut h, egui::Key::Tab, egui::Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(weight_field(&h), ("1,000".to_string(), true), "Tab leaves the text and the keys");
    let lock = rect_of(&h, "Lock the weight of naca0012");
    click_at(&mut h, lock.center().x, lock.center().y);
    h.run_steps(2);
    assert!(h.state().mix.chosen[1].locked, "naca0012 locked");
    assert_eq!(weight_field(&h), (shown, false), "locked, the field shows its weight, without the keys");
    assert_eq!(chosen_weights(&h), before);
}

/// Update mix clicked while a weight typed into a row is not entered: the
/// weight is taken first, and the click stores the mix once, so one undo
/// takes the stored run back to what it was before the click (review
/// finding 799). Show in project likewise shows the run as stored with the
/// weight typed.
#[test]
fn the_mix_area_s_buttons_act_after_the_weight_typed() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    let (number, _) = stored(&mut h);
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().delete_rows(&[Row::Airfoil(keys[1])].into(), true);
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    let before = h.state().projects.run(number).unwrap().clone();
    type_weight(&mut h, "naca2412", "0.7");
    let button = rect_of(&h, "Update mix");
    click_at(&mut h, button.center().x, button.center().y);
    h.run_steps(2);
    let weight_of = |h: &Harness<'static, App>, name: &str| {
        let sources = h.state().projects.run(number).and_then(|r| r.sources()).unwrap_or_default().to_vec();
        sources.iter().find(|s| s.name == name).map(|s| s.weight)
    };
    assert_eq!(stored(&mut h).0, number, "updated in place");
    assert!(weight_of(&h, "naca2412").is_some_and(|w| (w - 0.7).abs() < 1e-9), "stored with the weight typed: {:?}", weight_of(&h, "naca2412"));
    assert!(weight_of(&h, "naca0012").is_none(), "without the airfoil deleted");
    h.state_mut().mix_undo();
    h.run_steps(3);
    assert_eq!(h.state().projects.run(number), Some(&before), "one click, one step: undone, the run is as it was");
    // Show in project with 0.6 typed: Fitting shows the run stored with it.
    h.state_mut().mix_redo();
    h.run_steps(3);
    type_weight(&mut h, "naca2412", "0.6");
    let button = rect_of(&h, "Show in project");
    click_at(&mut h, button.center().x, button.center().y);
    h.run_steps(3);
    assert_eq!(h.state().mode, Mode::Fitting);
    assert!(weight_of(&h, "naca2412").is_some_and(|w| (w - 0.6).abs() < 1e-9), "{:?}", weight_of(&h, "naca2412"));
    let app = h.state();
    assert_eq!(app.shown_run(), Some(number));
    let run = app.projects.run(number).unwrap();
    assert_eq!(app.fit().map(|f| &f.section_control_points), Some(&run.result.section_control_points), "the curve drawn is the run's as stored");
}

/// While a weight field of the mix column keeps a text it cannot read, what
/// stores, shows, saves or exports the mix does nothing, as Fit spline does
/// while a settings field keeps one: Update mix, Add to project and Show in
/// project, their buttons and the list's item, and File's saves and exports
/// by their keys and items. The text stays; once Esc drops it they act
/// (review finding 811).
#[test]
fn the_mix_waits_for_a_weight_it_cannot_read() {
    use crate::app::Command;
    let dir = tempfile::tempdir().unwrap();
    let into = tempfile::tempdir().unwrap();
    crate::actions::SAVE_INTO.with(|f| *f.borrow_mut() = Some(into.path().to_path_buf()));
    let (mut h, path) = three_mixed_saved(dir.path());
    let (number, _) = stored(&mut h);
    h.state_mut().mix_view.selected = [MixRow::Stored(number)].into();
    let on_disk = std::fs::read(&path).unwrap();
    h.state_mut().projects.modified = true;
    let unreadable = |h: &mut Harness<'static, App>| {
        type_weight(h, "naca2412", "1,000");
        key(h, egui::Key::Tab, egui::Modifiers::NONE);
        h.run_steps(2);
    };
    let dropped = |h: &mut Harness<'static, App>| {
        let field = rect_of(h, "Weight of naca2412");
        click_at(h, field.left() + 12.0, field.center().y);
        key(h, egui::Key::Escape, egui::Modifiers::NONE);
        h.run_steps(2);
    };
    let text = |h: &Harness<'static, App>| h.get_by_role_and_label(Role::TextInput, "Weight of naca2412").accesskit_node().value().unwrap_or_default();
    let click = |h: &mut Harness<'static, App>, label: &str| {
        let button = rect_of(h, label).center();
        click_at(h, button.x, button.y);
        h.run_steps(3);
    };
    let held = |h: &Harness<'static, App>, what: &str, run: Option<&spline_airfoil_designer::project::Run>| {
        let app = h.state();
        assert_eq!((app.mode, text(h).as_str()), (Mode::Mixing, "1,000"), "{what}: the text stays");
        assert!(app.dialog.is_none(), "{what} opens nothing");
        assert_eq!(app.projects.run(number), run, "{what} stores nothing");
        assert_eq!(app.projects.runs().len(), 4 + usize::from(run.is_some()), "{what} adds nothing");
        assert!(std::fs::read(&path).unwrap() == on_disk, "{what} saves nothing");
        assert_eq!(std::fs::read_dir(into.path()).unwrap().count(), 0, "{what} writes nothing");
    };
    // The mix as the project holds it: each command that writes, then the
    // keys and an item of the menu, then Show in project.
    let run = h.state().projects.run(number).unwrap().clone();
    unreadable(&mut h);
    held(&h, "Tab", Some(&run));
    let ctx = h.ctx.clone();
    for command in [Command::SaveProject, Command::SaveProjectAs, Command::SaveAirfoil, Command::SaveSpline, Command::SaveSplines, Command::ExportCad, Command::ExportRuns] {
        assert_eq!(command.why_not(h.state_mut()), None, "{command:?}");
        command.run(h.state_mut(), &ctx);
        h.run_steps(3);
        held(&h, &format!("{command:?}"), Some(&run));
    }
    let (ctrl, shift) = (egui::Modifiers::COMMAND, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT);
    for (k, modifiers) in [(egui::Key::S, ctrl), (egui::Key::S, shift), (egui::Key::E, ctrl)] {
        key(&mut h, k, modifiers);
        h.run_steps(3);
        held(&h, &format!("{modifiers:?} {k:?}"), Some(&run));
    }
    choose_item(&mut h, "File", "Save project");
    held(&h, "File > Save project", Some(&run));
    click(&mut h, "Show in project");
    held(&h, "Show in project", Some(&run));
    row_menu(&mut h, number, "Show in project");
    held(&h, "the list's Show in project", Some(&run));
    // naca4415 gone: Update mix. The keys elsewhere, the text still holds
    // it back.
    let gone = h.state().mix.chosen[2].airfoil;
    h.state_mut().delete_rows(&[Row::Airfoil(gone)].into(), true);
    h.run_steps(3);
    unreadable(&mut h);
    click_sheet(&mut h);
    click(&mut h, "Update mix");
    assert_eq!((h.state().projects.run(number), text(&h).as_str()), (Some(&run), "1,000"), "Update mix stores nothing");
    // Dropped, each acts.
    dropped(&mut h);
    assert_ne!(text(&h), "1,000");
    click(&mut h, "Update mix");
    assert_ne!(h.state().projects.run(number), Some(&run), "Update mix stored it");
    // Its run deleted and the mix brought back, a draft: Add to project.
    h.state_mut().delete_rows(&[Row::Run(number)].into(), false);
    h.run_steps(3);
    h.state_mut().mix_undo();
    h.run_steps(3);
    assert!(h.state().mix.entry.is_none());
    unreadable(&mut h);
    click(&mut h, "Add to project");
    assert_eq!((h.state().mix.entry, text(&h).as_str()), (None, "1,000"), "Add to project adds nothing");
    dropped(&mut h);
    click(&mut h, "Add to project");
    stored(&mut h);
    key(&mut h, egui::Key::S, ctrl);
    h.run_steps(3);
    assert!(std::fs::read(&path).unwrap() != on_disk, "Ctrl+S saved: {}", h.state().status);
    crate::actions::SAVE_INTO.with(|f| *f.borrow_mut() = None);
}

/// Ctrl+Z with a weight typed and not entered takes back that number alone:
/// the step of the mix before it stays until Ctrl+Z is pressed again, and a
/// text another weight field keeps stays too (review finding 842).
#[test]
fn undo_with_a_weight_typed_leaves_the_step_before_it() {
    let mut h = three_mixed();
    let equal = chosen_weights(&h);
    assert!(h.state_mut().set_mix_weight(0, 0.5));
    h.run_steps(2);
    let (set, words) = (chosen_weights(&h), h.state().mix.undo_text());
    let text = |h: &Harness<'static, App>, name: &str| h.get_by_role_and_label(Role::TextInput, &format!("Weight of {name}")).accesskit_node().value().unwrap_or_default();
    let shown = text(&h, "naca2412");
    type_weight(&mut h, "naca0012", "1,000");
    type_weight(&mut h, "naca2412", "0.7");
    undo_key(&mut h, true);
    assert_eq!(text(&h, "naca2412"), shown, "the number typed was taken back");
    assert_eq!((chosen_weights(&h), h.state().mix.undo_text()), (set, words), "the step before it stays");
    assert_eq!(text(&h, "naca0012"), "1,000", "the other field's text stays");
    undo_key(&mut h, true);
    assert_eq!(chosen_weights(&h), equal, "pressed again, it takes back the step");
}

/// A lock taken or let go while another spline group is looked at leaves
/// the weights as set: back in the mix's own group they are those of the
/// run, which has the lock too, so Update mix is not offered (review
/// finding 823). While looking, the lock is the sheet's too, and the
/// weights shown add up to 1.
#[test]
fn a_lock_in_another_group_leaves_the_weights() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    assert!(h.state_mut().set_mix_weight(0, 0.6));
    let (number, key) = stored(&mut h);
    let first = h.state().mix_group().unwrap();
    // naca6409 added; it, 0012 and 4415 fitted with 3 sections.
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().new_naca_airfoil("6409", 41, true);
    h.run_steps(2);
    let added = h.state().projects.airfoils().iter().map(|a| a.key).find(|k| !keys.contains(k) && *k != key).unwrap();
    h.state_mut().settings.sections.value.set(3);
    for k in [keys[1], keys[2], added] {
        h.state_mut().switch_airfoil(k);
        h.state_mut().on_fit();
        finish(&mut h);
    }
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(2);
    assert!(h.state_mut().choose_airfoil(added));
    let set = chosen_weights(&h);
    let run = h.state().projects.run(number).unwrap().clone();
    let other = h.state().mix_groups().into_iter().map(|(g, _)| g).find(|g| *g != first).expect("a second group");
    for on in [true, false] {
        h.state_mut().set_mix_group(other);
        h.run_steps(2);
        let lock = rect_of(&h, "Lock the weight of naca0012").center();
        click_at(&mut h, lock.x, lock.y);
        h.run_steps(2);
        assert_eq!(chosen_weights(&h), set, "the weights set stay");
        assert!((mixed_sum(h.state()) - 1.0).abs() < 1e-12);
        assert_eq!(h.state().mix_weights()[0].3, on, "naca0012 on the sheet");
        h.state_mut().set_mix_group(first);
        h.run_steps(2);
        let mut sources = run.sources().unwrap().to_vec();
        sources[1].locked = on;
        assert_eq!(h.state().mix.sources(&h.state().projects), sources, "the mix as it was, but for the lock");
        assert_eq!(h.state().projects.run(number).unwrap().sources(), Some(&sources[..]), "the run has the lock");
        assert_eq!(stored(&mut h), (number, key));
        assert!(h.query_by_role_and_label(Role::Button, "Update mix").is_none());
    }
}

/// The weights set need not add up to 1 in the mix's own group: Mix selected
/// airfoils gives an airfoil without a fit of it a share, and an airfoil
/// mixed can go from the project. A lock taken or let go, in that group or
/// while another is looked at, leaves the weights the own group shows, so
/// the mix stays its run (review finding 823). Locks that the own group
/// releases hold back no lock there.
#[test]
fn a_lock_keeps_the_weights_of_the_own_group_with_an_airfoil_left_out() {
    let (mut h, _) = three_airfoils();
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().new_naca_airfoil("6409", 41, true);
    h.run_steps(2);
    let keys: Vec<_> = h.state().projects.airfoils().iter().map(|a| a.key).collect();
    h.state_mut().projects.selected = keys.iter().map(|&k| Row::Airfoil(k)).collect();
    h.state_mut().mix_selected_airfoils();
    let (number, key) = stored(&mut h);
    let first = h.state().mix_group().unwrap();
    let place = |h: &Harness<'static, App>, k: usize| h.state().mix.chosen.iter().position(|c| c.airfoil == keys[k]).unwrap();
    let shown = |h: &Harness<'static, App>| h.state().mix_weights().iter().map(|m| m.2).collect::<Vec<_>>();
    let thirds = shown(&h);
    assert!(thirds.len() == 3 && thirds.iter().all(|w| (w - 1.0 / 3.0).abs() < 1e-12), "{thirds:?}");
    // All but naca2412 fitted with 3 sections.
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().settings.sections.value.set(3);
    for &k in &keys[1..4] {
        h.state_mut().switch_airfoil(k);
        h.state_mut().on_fit();
        finish(&mut h);
    }
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(2);
    let other = h.state().mix_groups().into_iter().map(|(g, _)| g).find(|g| *g != first).expect("a second group");
    let start = weights(h.state());
    for group in [other, first] {
        for on in [true, false] {
            h.state_mut().set_mix_group(group);
            h.run_steps(2);
            let i = place(&h, 1);
            assert!(h.state_mut().set_mix_locked(i, on));
            h.state_mut().set_mix_group(first);
            assert_eq!(shown(&h), thirds, "{group:?}, {on}");
            assert_eq!(stored(&mut h), (number, key));
            assert_eq!(h.state().projects.run(number).unwrap().sources().unwrap().iter().filter(|s| s.locked).count(), usize::from(on));
        }
        // From the weights as they were set again.
        while weights(h.state()) != start {
            h.state_mut().mix_undo();
        }
    }
    // naca2412 locked, then naca4415 where the own group is not looked at:
    // the run keeps its one lock, and back there the sheet shows none.
    let (i, j) = (place(&h, 0), place(&h, 2));
    h.state_mut().set_mix_group(first);
    assert!(h.state_mut().set_mix_locked(i, true));
    h.state_mut().set_mix_group(other);
    assert!(h.state_mut().set_mix_locked(j, true));
    h.state_mut().set_mix_group(first);
    h.run_steps(2);
    assert!(h.state().mix_weights().iter().all(|m| !m.3));
    let lock = rect_of(&h, "Lock the weight of naca2412").center();
    click_at(&mut h, lock.x, lock.y);
    assert_eq!(shown(&h), thirds);
    assert_eq!(stored(&mut h), (number, key), "naca2412 locked again, as in the run");
}

/// The locks the user set count for the lock rule also where another group
/// looked at leaves too few unlocked, so that all are released on the
/// sheet: of three mixed there with two locked no other can be locked, and
/// the locks set stay.
#[test]
fn locks_released_in_another_group_still_count() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().new_naca_airfoil("6409", 41, true);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().settings.sections.value.set(3);
    for &k in &keys {
        h.state_mut().switch_airfoil(k);
        h.state_mut().on_fit();
        finish(&mut h);
    }
    let added = h.state().projects.airfoils().iter().find(|a| a.outline.display_name() == "naca6409").unwrap().key;
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(2);
    let first = h.state().mix_group().unwrap();
    assert!(h.state_mut().choose_airfoil(added));
    assert!(h.state_mut().set_mix_locked(0, true) && h.state_mut().set_mix_locked(1, true));
    let set = weights(h.state());
    let other = h.state().mix_groups().into_iter().map(|(g, _)| g).find(|g| *g != first).expect("a second group");
    h.state_mut().set_mix_group(other);
    h.run_steps(2);
    let mixed = h.state().mix_weights();
    assert!(mixed.len() == 3 && mixed.iter().all(|m| !m.3), "all released: {mixed:?}");
    for name in ["naca2412", "naca0012", "naca4415"] {
        let label = format!("Lock the weight of {name}");
        let lock = h.get_by_label(&label);
        assert!(lock.accesskit_node().is_disabled(), "{name}");
    }
    assert!((0..3).all(|i| !h.state_mut().set_mix_locked(i, true)));
    assert_eq!(weights(h.state()), set, "as set");
    h.state_mut().set_mix_group(first);
    h.run_steps(2);
    assert_eq!(h.state().mix_weights().iter().map(|m| (m.2, m.3)).collect::<Vec<_>>(), set);
}

/// The Logbook's rules hold in the Mixing view: every button and field 26
/// tall, the mix column's controls equally wide, ending on the control
/// column's edge, and the airfoils' rows in columns, ending on the slot's
/// right edge.
#[test]
fn the_mixing_view_keeps_the_rules() {
    use crate::theme::{size, ThemeMode};
    let mut h = three_mixed();
    stored(&mut h);
    for mode in [ThemeMode::Dark, ThemeMode::Light] {
        h.state_mut().set_theme(Some(mode), None);
        h.run_steps(3);
        let mut seen = 0;
        for role in [Role::Button, Role::TextInput, Role::ComboBox] {
            for node in h.query_all_by_role(role) {
                let (rect, name) = (node.rect(), node.accesskit_node().label().unwrap_or_default());
                // The trace's title is words that open its quantities, not
                // a field (in Fitting, too).
                if role == Role::ComboBox && crate::overlays::Quantity::ALL.iter().any(|q| q.name() == name) {
                    continue;
                }
                // The heads of the list's columns are the table's.
                if role == Role::Button && name.contains(" column") {
                    continue;
                }
                let height = match () {
                    _ if rect.top() < size::BAR_HEIGHT => bar_control_height(&name),
                    // The two share a field's height.
                    _ if ["Increase", "Decrease"].contains(&name.as_str()) => size::CONTROL_HEIGHT / 2.0,
                    _ => size::CONTROL_HEIGHT,
                };
                assert_eq!(rect.height(), height, "{role:?} {name:?} at {rect:?}");
                seen += 1;
            }
        }
        assert!(seen > 20, "only {seen} controls");
    }
    // The column: the group's dropdown and the name in the control
    // column, equally wide, ending where Show in project does.
    let column = h.state().sidebar_rect;
    let combo = rect_of(&h, "Spline group");
    let name = h.get_by_role_and_label(Role::TextInput, "Name").rect();
    let ppp = h.ctx.pixels_per_point();
    let name = egui::Rect::from_min_max((name.min.to_vec2() / ppp).to_pos2(), (name.max.to_vec2() / ppp).to_pos2());
    let add = rect_of(&h, "Show in project");
    assert!(column.contains_rect(combo) && column.contains_rect(name) && column.contains_rect(add));
    assert!((combo.left() - name.left()).abs() < 0.5 && (combo.right() - name.right()).abs() < 0.5, "{combo:?} {name:?}");
    assert!((combo.right() - add.right()).abs() < 0.5, "{combo:?} {add:?}");
    // The chart across the column, under the Weights head and Equal
    // weights in the slot.
    let tabs = rect_of(&h, "Fitting");
    assert!((add.left() - (column.left() + size::INSET)).abs() < 0.5 && add.left() <= tabs.left() + size::CELL_PADDING + 0.5, "{add:?} {tabs:?}");
    let hide = rect_of(&h, "Hide the sidebar");
    assert!((add.right() + size::CONTROL_GAP - hide.left()).abs() < 0.5, "Show in project ends where the slot begins: {add:?} {hide:?}");
    let equal = rect_of(&h, "Equal weights");
    assert!((equal.left() - hide.left()).abs() < 0.5 && (equal.right() - hide.right()).abs() < 0.5, "Equal weights in the slot: {equal:?} {hide:?}");
    let (chart, drawn) = h.state().mix_view.chart_rects.expect("the chart");
    assert!((chart.left() - add.left()).abs() < 0.5 && (chart.right() - hide.right()).abs() < 0.5, "the chart from the label column to the slot: {chart:?}");
    // The top spoke's name apart from the head (review finding 359).
    assert!(chart.top() - equal.bottom() >= size::LABEL_GAP, "{chart:?} {equal:?}");
    assert!(drawn.top() - chart.top() < 1.0 && chart.bottom() - drawn.bottom() < 1.5, "no room left above or under it: {drawn:?} in {chart:?}");
    // A short window: the chart gives way, so the column does not scroll
    // and its controls keep Show in project's edges.
    h.set_size(egui::vec2(1100.0, 780.0));
    h.run_steps(4);
    let (short, _) = h.state().mix_view.chart_rects.expect("the chart");
    assert!(short.height() < chart.height(), "{short:?} {chart:?}");
    let (combo, add) = (rect_of(&h, "Spline group"), rect_of(&h, "Show in project"));
    assert!((combo.right() - add.right()).abs() < 0.5, "no scroll bar: {combo:?} {add:?}");
    let column = h.state().sidebar_rect;
    let facts = rects_of(&h, "Max thickness").into_iter().find(|r| column.contains_rect(*r)).unwrap();
    assert!(facts.bottom() < add.top(), "the facts in view over the foot: {facts:?} {add:?}");
    h.set_size(egui::vec2(1500.0, 950.0));
    h.run_steps(4);
    // A row's weight field is named by its airfoil; the Mix group's
    // values are labels of the toolkit's (selectable), not painted text.
    assert!(h.query_by_role_and_label(Role::TextInput, "Weight of naca0012").is_some(), "the weight field named");
    let facts = h.state_mut().current_mix().unwrap().unwrap().facts.clone();
    let maxima = facts.shape.maxima.unwrap();
    let (t, x) = (maxima.max_thickness, maxima.max_thickness_x);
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
    let (hide, add_icon, column) = (rect_of(&h, "Hide the sidebar"), rect_of(&h, "Add airfoil"), h.state().sidebar_rect);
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
    // The mix in the project names its fits: a newer one does not follow.
    assert_eq!(h.state().mix.chosen[0].run, Some(items[0].0));
}

/// An airfoil added to a mix brings its newest finished fit: a fit
/// cancelled after its first steps, newer though it is, is mixed only where
/// every fit the airfoil has of the group counts as cancelled, or where it
/// is chosen; its menu lists it after the finished one and says that it
/// was cancelled, as the row's tooltip does (review finding 148).
#[test]
fn a_cancelled_fit_is_mixed_by_default_only_where_all_are_cancelled() {
    let mut h = harness();
    for code in ["0012", "2412"] {
        fit_new_naca(&mut h, code, 201);
    }
    let keys: Vec<AirfoilKey> = h.state().projects.airfoils().iter().map(|a| a.key).collect();
    let finished = h.state().projects.runs().last().unwrap().number;
    // naca2412 fitted again with more control points, cancelled after its
    // first steps.
    h.state_mut().settings.control_points.value.set(60);
    h.run_steps(2);
    start_held_fit(&mut h);
    h.state_mut().cancel_now();
    finish(&mut h);
    let cancelled = h.state().projects.runs().last().filter(|r| r.result.cancelled).map(|r| r.number).expect("a cancelled run");
    h.state_mut().set_mode(Mode::Mixing);
    for &key in &keys {
        assert!(h.state_mut().choose_airfoil(key));
    }
    h.run_steps(3);
    assert_eq!(h.state().mix_fit(1), Some(finished), "the finished fit, not the cancelled one");
    let items = h.state().fit_items(1);
    assert_eq!(items.iter().map(|i| i.0).collect::<Vec<_>>(), [finished, cancelled]);
    assert!(!items[0].1.contains("cancelled") && items[1].1.ends_with(", cancelled"), "{items:?}");
    // Chosen, it is mixed, and the tooltip of its row says so.
    h.state_mut().set_mix_runs(&[(1, cancelled)]);
    h.run_steps(2);
    assert_eq!(h.state().mix_fit(1), Some(cancelled));
    let name = rect_of(&h, "naca2412");
    h.input_mut().events.push(egui::Event::PointerMoved(name.center()));
    // Past the tooltip's delay.
    h.run_steps(40);
    assert!(h.query_by_label_contains(&items[1].1).is_some(), "the tooltip names the cancelled fit");
}

/// The texts the last frame painted that start in `rect` (points), each
/// with where it stands.
pub(crate) fn texts_in(h: &Harness<'static, App>, rect: egui::Rect) -> Vec<(String, egui::Rect)> {
    let mut out: Vec<_> = painted_text_shapes(h).map(|t| (t.galley.text().to_string(), text_rect(t))).collect();
    out.retain(|(text, at)| !text.is_empty() && rect.contains(at.left_center()));
    out
}

/// The Spline dropdown says the group's degree, sections and continuity whole, at the
/// column's default and least width, in both languages and at any zoom;
/// its list says with each group, at the right, how many airfoils have a
/// fit of it, cut nowhere and named whole for a screen reader.
#[test]
fn the_spline_dropdown_is_not_cut() {
    use crate::i18n::Language;
    let mut h = three_mixed();
    // A second group, of one airfoil; the mix is an airfoil of the first.
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().settings.degree.value.set(4);
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().set_mode(Mode::Mixing);
    // A node's place in points, as the shapes are, at any zoom.
    let place = |h: &Harness<'static, App>, label: &str| rect_of(h, label) / h.ctx.pixels_per_point();
    let english = ("Spline group", "Degree 5, 2 sections, C3", [("Degree 5, 2 sections, C3", "4 airfoils"), ("Degree 4, 2 sections, C3", "1 airfoil")]);
    let german = ("Splinegruppe", "Grad 5, 2 Abschnitte, C3", [("Grad 5, 2 Abschnitte, C3", "4 Profile"), ("Grad 4, 2 Abschnitte, C3", "1 Profil")]);
    for (language, (name, closed, items)) in [(Language::English, english), (Language::German, german)] {
        h.state_mut().set_language(language);
        for zoom in [0.8, 1.0, 1.25, 1.5, 2.0] {
            h.ctx.set_zoom_factor(zoom);
            h.run_steps(4);
            let least = crate::theme::SettingsGrid::of(&h.ctx).sidebar_min();
            let column = h.state().sidebar_rect;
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
                assert!((row.right() - count.right() - crate::theme::size::CELL_PADDING).abs() < 1.0, "the count at the right edge: {row:?} {count:?}");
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
    let listed = |h: &Harness<'static, App>| h.query_by_label("Degree 5, 2 sections, C3, 4 airfoils").is_some();
    assert!(listed(&h), "the list is open");
    h.get_by_role_and_label(Role::Button, "Degree 4, 2 sections, C3, 1 airfoil").click();
    h.run_steps(3);
    assert_eq!(h.state().mix_group().map(|g| (g.degree, g.sections)), Some((4, 2)));
    assert_eq!(h.get_by_role_and_label(Role::ComboBox, "Spline group").accesskit_node().value().as_deref(), Some("Degree 4, 2 sections, C3"));
    assert!(!listed(&h), "the list is closed");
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
                            for continuity in [None, Some(Junction::C3), Some(Junction::G3)] {
                                let group = spline_airfoil_designer::mixing::MixGroup { degree, sections, continuity };
                                said.push(crate::mix::group_words("mixing-group", group, &[]));
                            }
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
/// airfoils, a row under the pointer, a new mix and a narrow window
/// (`SPLINE_AIRFOIL_DESIGNER_SHOTS`).
#[test]
#[ignore = "screenshots only: run with SPLINE_AIRFOIL_DESIGNER_SHOTS"]
fn mixing_view_shots() {
    shots_folder();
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
    h.state_mut().new_mix();
    h.run_steps(4);
    shot(&mut h, "mixing_new_light");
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

/// A row of the airfoils mixed under the pointer lights its source's line on the
/// profile (in ink, labelled) and its spoke; a spoke under the pointer
/// lights its row and line, and so does the source's line itself.
#[test]
fn a_row_spoke_or_line_under_the_pointer_lights_the_others() {
    let mut h = three_mixed();
    h.run_steps(2);
    assert_eq!(h.state().mix_view.plot.compared.len(), 3, "the sources drawn");
    assert!(h.state().mix_view.plot.compared_ink.is_none() && h.state().mix_view.plot.drawn.compared_labels.is_empty(), "no labels while none is lit");
    let row = rect_of(&h, "naca0012");
    h.input_mut().events.push(egui::Event::PointerMoved(row.center()));
    h.run_steps(3);
    let app = h.state();
    assert_eq!(app.mix_hovered(), Some(1));
    assert_eq!(app.mix_view.plot.compared_ink, Some(1), "its line in ink");
    assert_eq!(app.mix_view.lit_spoke, Some(1), "its spoke");
    assert_eq!(app.mix_view.plot.drawn.compared_labels.len(), 1, "its line labelled");
    // A spoke's handle.
    let handle = rect_of(&h, "Weight of naca4415 on the chart");
    h.input_mut().events.push(egui::Event::PointerMoved(handle.center()));
    h.run_steps(3);
    assert_eq!(h.state().mix_hovered(), Some(2));
    assert_eq!(h.state().mix_view.plot.compared_ink, Some(2));
    // The line of a source, where it stands apart from the mix.
    let drawn = &h.state().mix_view.plot.drawn;
    let mix: Vec<egui::Pos2> = drawn.curve.iter().flatten().copied().collect();
    let away = |q: &egui::Pos2| mix.iter().map(|m| m.distance(*q)).fold(f32::INFINITY, f32::min);
    let at = drawn.compared[0].iter().flatten().copied().max_by(|a, b| away(a).total_cmp(&away(b))).unwrap();
    assert!(away(&at) > 3.0, "the source apart from the mix at {at:?}");
    h.input_mut().events.push(egui::Event::PointerMoved(at));
    h.run_steps(3);
    assert_eq!(h.state().mix_view.plot.drawn.compared_hover, Some(0));
    assert_eq!(h.state().mix_hovered(), Some(0), "its row lit");
    assert_eq!(h.state().mix_view.lit_spoke, Some(0), "its spoke lit");
}

/// The mix's name is blended from its airfoils' names by weight (the
/// field's hint) until one is typed; it sticks while the weights change,
/// is one step of the mix's history however many letters it has, and the
/// field emptied it is blended again. A stored mix adjusted starts from its
/// stored name, or goes on blending; Mix selected airfoils empties it.
#[test]
fn the_mix_s_name_is_blended_until_typed() {
    let mut h = three_mixed();
    let blended = h.state().blended_mix_name();
    assert!(!blended.is_empty());
    assert_eq!(h.state().mix_name(), blended);
    let field = h.get_by_role_and_label(Role::TextInput, "Name");
    assert_eq!(field.accesskit_node().value().as_deref().unwrap_or_default(), "", "empty: the hint shows the blended name");
    field.click();
    h.run_steps(2);
    h.input_mut().events.push(egui::Event::Text("Wing root".into()));
    h.run_steps(3);
    assert_eq!(h.state().mix.name, "Wing root");
    assert_eq!(h.state().mix_name(), "Wing root");
    assert!(h.query_by_label("Wing root").is_some(), "the title shows it");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(h.state().mix.undo_text(), "&Undo name");
    let (number, _) = stored(&mut h);
    let run = h.state().projects.run(number).unwrap().clone();
    assert_eq!(h.state().projects.airfoil_name(run.airfoil), "Wing root");
    assert!(h.state_mut().set_mix_weight(0, 0.6));
    h.run_steps(2);
    assert_eq!(h.state().mix_name(), "Wing root", "kept while the weights change");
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
    assert_eq!(h.state().projects.airfoil_name(run.airfoil), h.state().blended_mix_name());
    h.state_mut().adjust_mix(run.number);
    h.run_steps(2);
    assert_eq!(h.state().mix.name, "", "opened again it goes on blending");
    h.state_mut().mix_undo();
    assert_eq!(h.state().projects.airfoil_name(run.airfoil), "Wing root", "{}", h.state().status);
    h.state_mut().adjust_mix(run.number);
    h.run_steps(2);
    assert_eq!(h.state().mix.name, "Wing root", "adjusting starts from the stored name");
    assert_eq!(h.get_by_role_and_label(Role::TextInput, "Name").accesskit_node().value().as_deref(), Some("Wing root"));
    // Mix selected airfoils, from Fitting's log: a new mix, its name
    // blended again.
    h.state_mut().mix.name = "Typed".into();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    h.state_mut().set_mode(Mode::Fitting);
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
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    h.state_mut().mix.name = "Root blend".into();
    let (root, root_key) = stored(&mut h);
    let tip = another(&mut h, &keys[..2]);
    h.state_mut().mix.name = "Tip blend".into();
    assert_eq!(stored(&mut h).0, tip);
    h.state_mut().adjust_mix(root);
    assert!(h.state_mut().set_mix_weight(0, 0.5));
    h.run_steps(2);
    h.state_mut().adjust_mix(tip);
    h.run_steps(2);
    assert_eq!(h.state().mix.name, "Tip blend");
    assert_eq!(h.state().mix.undo_text(), format!("&Undo adjust mix {tip}"));
    h.state_mut().mix_undo();
    h.run_steps(2);
    assert_eq!(h.state().mix.entry.map(|e| e.run), Some(root));
    assert_eq!(h.state().mix.name, "Root blend", "the name of the mix put back");
    assert_eq!(h.get_by_role_and_label(Role::TextInput, "Name").accesskit_node().value().as_deref(), Some("Root blend"));
    h.state_mut().mix_redo();
    assert_eq!(h.state().mix.name, "Tip blend");
    h.state_mut().mix_undo();
    // Mix selected airfoils (from Fitting's log), undone: the stored name.
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().projects.selected = keys.iter().map(|&k| Row::Airfoil(k)).collect();
    h.state_mut().mix_selected_airfoils();
    assert_eq!(h.state().mix.name, "");
    assert_eq!(h.state().mix.undo_text(), "&Undo mix selected airfoils");
    h.state_mut().mix_undo();
    assert_eq!(h.state().mix.name, "Root blend");
    assert_eq!(h.state().projects.airfoil_name(root_key), "Root blend");
    // Another project: the name typed is let go.
    h.state_mut().mix.name = "Typed".into();
    h.state_mut().reset_project();
    assert_eq!(h.state().mix.name, "");
}

/// New mix, the plus in the bar over the list, adds an entry to the list: a draft with nothing chosen, in
/// the same group, that becomes a mix of its own; the one before stays as
/// it is, also where it was changed last. Undo goes back to it.
#[test]
fn new_mix_adds_an_entry_to_the_list() {
    let mut h = three_mixed();
    let group = h.state().mix_group();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    assert!(h.state_mut().set_mix_weight(0, 0.7));
    h.state_mut().mix.name = "Root blend".into();
    let (root, _) = stored(&mut h);
    let first = h.state().projects.run(root).unwrap().clone();
    assert_eq!(listed(&h), [MixRow::Stored(root)]);
    h.get_by_role_and_label(Role::Button, "New mix").click();
    h.run_steps(3);
    let app = h.state();
    assert!(app.mix.is_empty());
    assert_eq!((app.mix.name.as_str(), app.mix_group()), ("", group));
    assert_eq!(app.status, "New mix");
    assert_eq!(app.mix.undo_text(), "&Undo new mix");
    assert_eq!(app.projects.run(root), Some(&first), "the one before stays");
    assert!(h.query_by_label("Add airfoils to mix").is_some(), "the invitation");
    let plus = h.get_by_role_and_label(Role::Button, "New mix");
    assert!(plus.accesskit_node().is_disabled(), "a new one already");
    let plus = plus.rect();
    let (bin, hide) = (rect_of(&h, "Delete mix"), rect_of(&h, "Hide the mixes"));
    let table = h.state().regions.log.unwrap();
    assert!(table.contains_rect(plus) && plus.bottom() <= table.top() + crate::theme::size::BAR_HEIGHT, "in the list's bar: {plus:?} {table:?}");
    assert!(plus.right() < bin.left() && bin.right() < hide.left(), "{plus:?} {bin:?} {hide:?}");
    let list = h.state().regions.log.unwrap();
    assert_eq!(listed(&h), [MixRow::Draft, MixRow::Stored(root)], "the new entry over the old");
    assert!(list.contains_rect(row_rect(&h, MixRow::Draft)) && rect_of(&h, "Draft").intersects(row_rect(&h, MixRow::Draft)));
    assert_eq!(selected(&h), [MixRow::Draft]);
    shot(&mut h, "mixing_new_mix_started");
    // Again: the same empty draft.
    h.state_mut().new_mix();
    assert_eq!(h.state().mix.undo_text(), "&Undo new mix");
    for &key in &keys[..2] {
        assert!(h.state_mut().choose_airfoil(key));
    }
    let (second, _) = stored(&mut h);
    assert_eq!(mixes(&h), [second, root]);
    assert_eq!(listed(&h), [MixRow::Stored(second), MixRow::Stored(root)]);
    assert_eq!(h.state().projects.run(root), Some(&first));
    shot(&mut h, "mixing_new_mix");
    // Back: the second airfoil, the first, New mix.
    for _ in 0..3 {
        h.state_mut().mix_undo();
    }
    assert_eq!(stored(&mut h).0, root);
    assert_eq!((mixes(&h), h.state().projects.run(root)), (vec![root], Some(&first)));
    assert!((h.state().mix_weights()[0].2 - 0.7).abs() < 1e-9);
}

/// The bin lets a draft go: the next mix of the list opens, as it is sorted
/// (where the filters hide them all, the newest), or an empty draft where
/// the project has none.
#[test]
fn a_draft_is_let_go_by_its_bin() {
    let (mut h, keys) = three_airfoils();
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    assert!(h.get_by_role_and_label(Role::Button, "Delete mix").accesskit_node().is_disabled(), "nothing to let go");
    h.state_mut().choose_airfoil(keys[0]);
    h.run_steps(2);
    let bin = |h: &mut Harness<'static, App>| {
        h.get_by_role_and_label(Role::Button, "Delete mix").click();
        h.run_steps(3);
    };
    bin(&mut h);
    assert!(h.state().mix.is_empty());
    let older = another(&mut h, &keys[..2]);
    let newest = another(&mut h, &keys[..2]);
    let let_go = |h: &mut Harness<'static, App>| {
        h.state_mut().new_mix();
        h.run_steps(2);
        bin(h);
        stored(h).0
    };
    assert_eq!(let_go(&mut h), newest);
    h.state_mut().mix_view.grid.sort = (RUN_COLUMN, true);
    assert_eq!(let_go(&mut h), older, "the first of the list");
    h.state_mut().new_mix();
    h.state_mut().mix_view.grid.filters.text = "no such mix".into();
    h.run_steps(2);
    bin(&mut h);
    assert_eq!(stored(&mut h).0, newest, "none is listed");
}

/// The bin in the list's bar deletes the mix on the sheet, and the airfoil
/// with it, without a question, as the Delete key does, and a row's menu its
/// own; the one under it is opened where it was on the sheet. Undo brings each back, where it
/// was and as it was.
#[test]
fn a_mix_is_deleted_from_the_list() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    let (first, _) = stored(&mut h);
    let second = another(&mut h, &keys[..2]);
    let third = another(&mut h, &keys[1..]);
    assert_eq!(mixes(&h), [third, second, first]);
    let all = holds(h.state());
    let project = h.state().projects.file.clone().unwrap();
    // By its row's menu, the last of these buttons.
    let delete = |h: &mut Harness<'static, App>, number: u32| row_menu(h, number, "Delete mix");
    // One that is not on the sheet: the sheet stays.
    let name = name_of(&h, second);
    delete(&mut h, second);
    assert_eq!(mixes(&h), [third, first]);
    assert_eq!(stored(&mut h).0, third);
    assert_eq!(h.state().status, format!("Deleted mix {second}, {name}. Undo (Ctrl+Z) brings it back"));
    assert!(h.state().dialog.is_none() && h.state().projects.modified);
    assert_eq!(h.state().projects.airfoils().len(), all.1.len() - 1);
    assert_eq!(h.state().mix.undo_text(), format!("&Undo delete {name}"));
    undo_key(&mut h, true);
    assert_eq!(h.state().status, format!("Restored mix {second}, {name}"));
    assert_eq!(h.state().projects.file.as_ref().unwrap().runs, project.runs);
    assert_eq!(h.state().projects.file.as_ref().unwrap().airfoils, project.airfoils);
    undo_key(&mut h, false);
    assert_eq!(mixes(&h), [third, first]);
    undo_key(&mut h, true);
    // The one on the sheet: the next under it is opened.
    key(&mut h, egui::Key::Delete, egui::Modifiers::NONE);
    h.run_steps(3);
    assert_eq!(mixes(&h), [second, first]);
    assert_eq!(stored(&mut h).0, second);
    undo_key(&mut h, true);
    assert_eq!(stored(&mut h).0, third);
    h.get_by_role_and_label(Role::Button, "Delete mix").click();
    h.run_steps(3);
    assert_eq!(mixes(&h), [second, first]);
    assert_eq!(stored(&mut h).0, second);
    // The last of the list: the one over it. By the menu.
    h.state_mut().adjust_mix(first);
    h.run_steps(2);
    click_row(&mut h, MixRow::Stored(first), egui::PointerButton::Secondary, egui::Modifiers::NONE);
    shot(&mut h, "mixing_list_menu");
    menu_item(&h, "Delete mix").expect("the item").click();
    h.run_steps(3);
    assert_eq!(mixes(&h), [second]);
    assert_eq!(stored(&mut h).0, second);
    delete(&mut h, second);
    assert!(mixes(&h).is_empty() && h.state().mix.is_empty());
    assert_eq!(holds(h.state()).0.len(), all.0.len() - 3);
    // And all of it back.
    let mut steps = 0;
    while h.state().mix.undo_text().contains("delete") || h.state().mix.undo_text().contains("adjust") {
        undo_key(&mut h, true);
        steps += 1;
        assert!(steps < 100, "the undo comes to an end");
    }
    assert_eq!((holds(h.state()), mixes(&h)), (all, vec![third, second, first]));
    assert_eq!(stored(&mut h).0, third);
}

/// Delete with the keys in a field edits its text (the mix's name, the
/// list's filter); else it deletes the selected mixes, not the one on the
/// sheet.
#[test]
fn delete_edits_a_field_s_text_or_deletes_the_selected_mixes() {
    let mut h = three_mixed();
    let (number, _) = stored(&mut h);
    h.get_by_role_and_label(Role::TextInput, "Name").click();
    h.run_steps(2);
    key(&mut h, egui::Key::Delete, egui::Modifiers::NONE);
    assert_eq!(mixes(&h), [number]);
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    // The filter's text is edited too.
    key(&mut h, egui::Key::F, egui::Modifiers::COMMAND);
    h.run_steps(2);
    key(&mut h, egui::Key::Delete, egui::Modifiers::NONE);
    assert_eq!(mixes(&h), [number]);
    // The selected mix, not the one on the sheet.
    h.state_mut().duplicate_mix(number);
    let (copy, _) = stored(&mut h);
    h.run_steps(2);
    click_row(&mut h, MixRow::Stored(number), egui::PointerButton::Primary, egui::Modifiers::COMMAND);
    click_row(&mut h, MixRow::Stored(copy), egui::PointerButton::Primary, egui::Modifiers::COMMAND);
    assert_eq!((selected(&h), stored(&mut h).0), (vec![MixRow::Stored(number)], copy));
    key(&mut h, egui::Key::Delete, egui::Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(mixes(&h), [copy], "{}", h.state().status);
}

/// With the list of the mixes hidden (Ctrl+Shift+E) its keys still do what
/// the Edit menu's items that name them do, as the log's do: Ctrl+C copies
/// the selected mixes and Delete deletes them, as one step that Undo takes
/// back; the list stays hidden. With none selected, each says why.
#[test]
fn the_list_s_keys_work_while_it_is_hidden() {
    let (mut h, [first, second, third]) = three_mixes();
    click_row(&mut h, MixRow::Stored(first), egui::PointerButton::Primary, egui::Modifiers::COMMAND);
    assert_eq!(selected(&h), vec![MixRow::Stored(first), MixRow::Stored(third)]);
    key(&mut h, egui::Key::E, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT);
    h.run_steps(2);
    assert!(!h.state().explorer_visible);
    h.input_mut().events.push(egui::Event::Copy);
    h.run_steps(1);
    let text = h.output().platform_output.commands.iter().find_map(|c| if let egui::OutputCommand::CopyText(t) = c { Some(t.clone()) } else { None });
    assert_eq!(text.map(|t| t.lines().count()), Some(3), "the heads and the two mixes are copied");
    assert_eq!(h.state().status, "Copied 2 mixes");
    key(&mut h, egui::Key::Delete, egui::Modifiers::NONE);
    h.run_steps(2);
    assert_eq!(mixes(&h), [second]);
    assert_eq!(h.state().status, "Deleted 2 mixes. Undo (Ctrl+Z) brings them back");
    assert!(!h.state().explorer_visible, "the list stays hidden");
    undo_key(&mut h, true);
    assert_eq!(mixes(&h), [third, second, first]);
    // Nothing selected: the keys say so, as the items do in their tooltips.
    h.state_mut().mix_view.selected.clear();
    for press in [egui::Event::Copy, egui::Event::Key { key: egui::Key::Delete, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }] {
        h.state_mut().status.clear();
        h.input_mut().events.push(press);
        h.run_steps(2);
        assert_eq!(h.state().status, "Select mixes in the list first");
    }
    assert_eq!(mixes(&h), [third, second, first]);
}

/// While the list is hidden a click anywhere is outside it, as a click
/// outside the list shown is: a word selected then is what Ctrl+C copies,
/// not the selected mixes too, until Esc gives the list its keys again.
#[test]
fn a_word_selected_while_the_list_is_hidden_is_what_ctrl_c_copies() {
    let (mut h, [first, _second, third]) = three_mixes();
    click_row(&mut h, MixRow::Stored(first), egui::PointerButton::Primary, egui::Modifiers::COMMAND);
    assert_eq!(selected(&h), vec![MixRow::Stored(first), MixRow::Stored(third)]);
    key(&mut h, egui::Key::E, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT);
    h.run_steps(2);
    assert!(!h.state().explorer_visible);
    // A word of the status line selected.
    let said = crate::i18n::s("actions-export-cancelled");
    h.state_mut().set_status(said);
    h.run_steps(2);
    let at = rect_of(&h, said).left_center() + egui::vec2(8.0, 0.0);
    crate::ui_tests::double_click_at(&mut h, at.x, at.y);
    h.run_steps(2);
    assert_eq!(crate::ui_tests::copied(&mut h), ["Export"]);
    assert_eq!(h.state().status, said, "the mixes are not copied");
    // Esc gives the hidden list its keys again: Ctrl+C copies the mixes.
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(2);
    let texts = crate::ui_tests::copied(&mut h);
    assert!(texts.len() == 1 && texts[0].lines().count() == 3, "the heads and the two mixes: {texts:?}");
    assert_eq!(h.state().status, "Copied 2 mixes");
    assert!(!h.state().explorer_visible, "the list stays hidden");
}

/// Duplicate mix makes a copy of its own, numbered, on the sheet: changing
/// it leaves the first as it is.
#[test]
fn a_mix_is_duplicated() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    h.state_mut().mix.name = "Root".into();
    let (first, _) = stored(&mut h);
    let of_first = h.state().projects.run(first).unwrap().clone();
    let other = another(&mut h, &keys[..2]);
    h.state_mut().duplicate_mix(first);
    let (copy, _) = stored(&mut h);
    assert_eq!(mixes(&h), [copy, other, first]);
    assert_eq!((name_of(&h, copy).as_str(), h.state().mix.name.as_str()), ("Root (2)", "Root (2)"));
    assert_eq!(h.state().projects.run(copy).unwrap().sources(), of_first.sources());
    assert!(h.state_mut().set_mix_weight(0, 0.8));
    assert_eq!(stored(&mut h).0, copy);
    assert_eq!(h.state().projects.run(first), Some(&of_first));
    h.state_mut().mix_undo();
    h.state_mut().duplicate_mix(copy);
    assert_eq!(h.state().mix.undo_text(), "&Undo duplicate mix");
    h.state_mut().mix_undo();
    h.state_mut().mix_undo();
    assert_eq!(stored(&mut h).0, other);
    assert_eq!(mixes(&h), [other, first]);
}

/// Duplicate mix copies the mix as the project stores it, also where the
/// run of a source is gone since: the copy has the stored curve, outline
/// and sources under the name numbered, and on the sheet it says what is
/// gone as the first one does; the first stays as it was (review finding
/// 145).
#[test]
fn a_duplicate_keeps_the_stored_curve_where_a_source_s_run_is_gone() {
    let mut h = three_mixed();
    let (number, key) = stored(&mut h);
    let first = h.state().projects.run(number).unwrap().clone();
    let points = h.state().projects.airfoil_arc(key).unwrap().outline.coordinates.clone();
    let (airfoil, old) = (h.state().mix.chosen[0].airfoil, h.state().mix.chosen[0].run.unwrap());
    // The first source fitted again with other settings, its run deleted.
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().switch_airfoil(airfoil);
    h.run_steps(2);
    h.state_mut().settings.control_points.value.set(7);
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().delete_rows(&[Row::Run(old)].into(), false);
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    h.state_mut().duplicate_mix(number);
    h.run_steps(3);
    let copy = h.state().mix.entry.expect("the copy on the sheet").run;
    assert_ne!(copy, number);
    let run = h.state().projects.run(copy).unwrap().clone();
    assert_eq!((&run.result.section_control_points, &run.result.section_knots), (&first.result.section_control_points, &first.result.section_knots), "the stored curve");
    assert_eq!(run.sources(), first.sources(), "the sources as stored");
    assert_eq!(h.state().projects.airfoil_arc(run.airfoil).unwrap().outline.coordinates, points, "the stored outline");
    let name = name_of(&h, copy);
    assert_eq!(name, format!("{} (2)", name_of(&h, number)));
    assert_eq!(h.state().projects.run(number), Some(&first), "the first stays");
    assert_eq!((h.state().mix.chosen[0].run, h.state().mix.chosen[0].source.as_ref().and_then(|s| s.run)), (None, Some(old)));
    assert!(h.query_by_label_contains(&format!("that run {copy} mixed is no longer in the project")).is_some(), "the notice");
    assert_eq!(h.state().status, format!("Added {name} to the project as run {copy}"));
    assert_eq!(h.state().mix.undo_text(), "&Undo duplicate mix");
}

/// Duplicate mix copies the stored mix also where the airfoil of a source
/// is gone: the copy lists it as gone, as the first does, and is stored
/// even where fewer than two airfoils are left to mix (review finding 145).
#[test]
fn a_duplicate_keeps_the_stored_curve_where_a_source_s_airfoil_is_gone() {
    let mut h = three_mixed();
    let keys: Vec<AirfoilKey> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    let (number, _) = stored(&mut h);
    let first = h.state().projects.run(number).unwrap().clone();
    for (gone, left) in [(keys[1], 2), (keys[2], 1)] {
        h.state_mut().set_mode(Mode::Fitting);
        h.state_mut().delete_rows(&[Row::Airfoil(gone)].into(), true);
        h.state_mut().set_mode(Mode::Mixing);
        h.run_steps(3);
        let before = mixes(&h);
        h.state_mut().duplicate_mix(number);
        h.run_steps(3);
        let copy = h.state().mix.entry.unwrap_or_else(|| panic!("no copy on the sheet: {}", h.state().status)).run;
        assert_eq!(mixes(&h), [vec![copy], before].concat());
        let run = h.state().projects.run(copy).unwrap();
        assert_eq!((&run.result.section_control_points, run.sources()), (&first.result.section_control_points, first.sources()), "{left} left");
        assert_eq!((h.state().mix.chosen.len(), h.state().mix.missing.len()), (left, 3 - left));
        assert_eq!(h.state().projects.run(number), Some(&first));
    }
}

/// While a name is typed for a stored mix nothing else of it differs: the
/// column's foot goes on saying where the project holds it, and offers no
/// Update mix.
#[test]
fn a_name_being_typed_keeps_the_foot() {
    let mut h = three_mixed();
    let (number, _) = stored(&mut h);
    let words = format!("In the project as run {number}, {}", name_of(&h, number));
    assert!(h.query_by_label(&words).is_some());
    h.get_by_role_and_label(Role::TextInput, "Name").click();
    h.run_steps(2);
    h.input_mut().events.push(egui::Event::Text("R".into()));
    h.run_steps(2);
    assert!(h.state().mix.name_pending());
    assert!(h.query_by_label(&words).is_some(), "only a name not taken yet differs");
    assert!(h.query_by_role_and_label(Role::Button, "Update mix").is_none());
    key_enter(&mut h);
    assert!(h.query_by_label(&format!("In the project as run {number}, R")).is_some());
}

/// Duplicate mix is named so in Edit whatever mix was on the sheet, and
/// Mix selected airfoils so where it mixes what the sheet did.
#[test]
fn undo_names_a_duplicate_of_a_mix_not_on_the_sheet() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    let (first, _) = stored(&mut h);
    let second = another(&mut h, &keys[..2]);
    row_menu(&mut h, first, "Duplicate mix");
    h.run_steps(2);
    assert!(![first, second].contains(&h.state().mix.entry.unwrap().run));
    assert_eq!(h.state().mix.undo_text(), "&Undo duplicate mix");
    h.state_mut().mix_undo();
    h.run_steps(2);
    assert_eq!(h.state().mix.entry.unwrap().run, second);
    assert_eq!(h.state().mix.redo_text(), "&Redo duplicate mix");
    h.state_mut().mix_redo();
    h.run_steps(2);
    assert_eq!(h.state().mix.undo_text(), "&Undo duplicate mix");
    for airfoils in [&keys[..2], &keys[..2]] {
        h.state_mut().set_mode(Mode::Fitting);
        h.state_mut().projects.selected = airfoils.iter().map(|&k| Row::Airfoil(k)).collect();
        h.state_mut().mix_selected_airfoils();
        h.run_steps(2);
        assert_eq!(h.state().mix.undo_text(), "&Undo mix selected airfoils");
    }
}

/// Duplicate mix takes a name being typed first, as every step of the mix
/// does, and numbers the copy from it: the first has the name typed, the
/// copy that name numbered, and no two airfoils share a name (review
/// finding 145).
#[test]
fn a_duplicate_takes_the_name_typed_first() {
    let mut h = three_mixed();
    h.state_mut().mix.name = "Root".into();
    let (first, _) = stored(&mut h);
    // Typed and not taken yet: the name the copy of "Root" would be given.
    h.state_mut().mix.name = "Root (2)".into();
    assert!(h.state().mix.name_pending());
    h.state_mut().duplicate_mix(first);
    h.run_steps(2);
    let copy = h.state().mix.entry.expect("the copy on the sheet").run;
    assert_ne!(copy, first);
    assert_eq!((name_of(&h, first).as_str(), name_of(&h, copy).as_str()), ("Root (2)", "Root (3)"));
    let names: Vec<String> = h.state().projects.airfoils().iter().map(|a| a.outline.display_name().to_string()).collect();
    let mut unique = names.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), names.len(), "{names:?}");
    assert_eq!(h.state().mix.undo_text(), "&Undo duplicate mix");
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
    assert_eq!(h.state().mix_view.plot.comb_on, !comb);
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
    assert_eq!(h.state().mix_view.grid.sections.len(), 8);
    h.get_by_label("Hide the mixes").click();
    h.run_steps(3);
    assert!(!h.state().explorer_visible && h.state().regions.log.is_none());
    assert!(h.query_by_role_and_label(Role::TextInput, "Weight of naca0012").is_some());

    assert!(h.query_by_label("Show the run log").is_none(), "named for the mixes in Mixing");
    h.get_by_label("Show the mixes").click();
    h.run_steps(3);
    assert!(h.state().explorer_visible && h.state().regions.log.is_some());
    key(&mut h, egui::Key::E, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT);
    h.run_steps(3);
    assert!(!h.state().explorer_visible);
}

/// The panel under the sheet has one name: the run log, and in Mixing the
/// mixes. View's item, its access key in both languages, shows and hides
/// it. Review finding 587.
#[test]
fn views_item_names_the_run_log_and_in_mixing_the_mixes() {
    use crate::i18n::Language;
    use egui::Key;
    let mut h = three_mixed();
    for (language, view, log, mixes) in [
        (Language::English, Key::V, ("Run log", Key::L), ("Mixes", Key::X)),
        (Language::German, Key::N, ("Laufprotokoll", Key::L), ("Mischungen", Key::C)),
    ] {
        crate::i18n::set_language(language);
        for (mode, (name, letter)) in [(Mode::Fitting, log), (Mode::Mixing, mixes)] {
            h.state_mut().set_mode(mode);
            h.run_steps(3);
            for shown in [false, true] {
                key(&mut h, view, egui::Modifiers::ALT);
                h.run_steps(2);
                assert!(h.query_all_by_role_and_label(Role::Button, name).next().is_some(), "{language:?} {mode:?}: no {name}");
                key(&mut h, letter, egui::Modifiers::NONE);
                h.run_steps(3);
                assert_eq!(h.state().explorer_visible, shown, "{language:?} {mode:?}: {letter:?}");
            }
        }
    }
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
fn choose_item(h: &mut Harness<'static, App>, menu: &str, item: &str) {
    h.get_by_label(menu).click();
    h.run_steps(2);
    menu_item(h, item).unwrap_or_else(|| panic!("no {item:?}")).click();
    h.run_steps(3);
}

/// A stored mix names its sources' runs, with their weights and locks;
/// the project saves as format 4 and opens again with them; Runs > Adjust
/// mix on its run opens it in Mixing with its weights and locks.
#[test]
fn a_stored_mix_is_saved_reopened_and_adjusted() {
    let mut h = three_mixed();
    assert!(h.state_mut().set_mix_weight(0, 0.5));
    assert!(h.state_mut().set_mix_locked(0, true));
    let (number, _) = stored(&mut h);
    let mixed = weights(h.state());
    let runs: Vec<u32> = h.state().mix_active().iter().map(|&(_, n)| n).collect();
    let run = h.state().projects.run(number).unwrap().clone();
    let sources = run.sources().expect("a mix run").to_vec();
    assert_eq!(sources.iter().map(|s| s.run).collect::<Vec<_>>(), runs.iter().map(|&n| Some(n)).collect::<Vec<_>>());
    assert_eq!(sources.iter().map(|s| (s.weight, s.locked)).collect::<Vec<_>>(), mixed);
    // Saved: format 4, with the references.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mixed.splineairfoil");
    h.state_mut().projects.path = Some(path.clone());
    h.state_mut().on_save_project();
    h.run_steps(2);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("{\"format_version\":4,"), "{}", &text[..60]);
    assert_eq!(in_file(&path).run(run.number).and_then(|r| r.sources()), Some(&sources[..]));
    // Opened in another window, the mix run shown in Fitting: Runs >
    // Adjust mix.
    let mut h = crate::ui_tests::harness();
    assert!(h.state_mut().open_project(&path));
    h.run_steps(3);
    assert!(h.state().adjust_why_not().is_some(), "no mix run shown or selected");
    h.state_mut().select_run(Row::Run(run.number));
    h.run_steps(2);
    assert_eq!(h.state().mix_run_target(), Some(run.number));
    choose_item(&mut h, "Runs", "Adjust mix");
    let app = h.state();
    assert_eq!(app.mode, Mode::Mixing);
    assert_eq!(weights(app), mixed, "the weights and locks as stored");
    assert_eq!(app.mix_active().iter().map(|&(_, n)| n).collect::<Vec<_>>(), runs, "the runs it was mixed of");
    assert!(app.mix_state_line().starts_with("3 airfoils"), "{}", app.mix_state_line());
    assert!(app.status.starts_with(&format!("Adjusting mix {}", run.number)), "{}", app.status);
    assert!(h.query_by_label(&format!("Run {number}, 3 airfoils")).is_some(), "the title's words");
    assert_eq!(stored(&mut h).0, number);
    assert!(!h.state().has_unsaved(), "opening it changes nothing");
    shot(&mut h, "mixing_adjusted");
}

/// A mix whose airfoil has a fit of its own, or is being fitted, is not
/// changed in place: the first change is a new mix, numbered, which the
/// status line explains, and the next ones are of that.
#[test]
fn a_mix_that_stays_is_changed_as_a_new_one() {
    let mut h = three_mixed();
    let (number, key) = stored(&mut h);
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().switch_airfoil(key);
    h.state_mut().on_fit();
    assert!(h.state().fitting());
    let run = h.state().projects.run(number).unwrap().clone();
    let name = name_of(&h, number);
    // While it is fitted: neither changed nor deleted.
    h.state_mut().delete_mix(number);
    assert_eq!(h.state().status, format!("{name} is being fitted"));
    h.state_mut().set_mode(Mode::Mixing);
    assert!(h.state_mut().set_mix_weight(0, 0.602));
    let second = h.state().mix.entry.unwrap().run;
    assert_ne!(second, number);
    assert_eq!(h.state().projects.run(number), Some(&run));
    let app = h.state();
    let added = app.projects.airfoil_name(app.mix.entry.unwrap().airfoil);
    assert_eq!(app.status, format!("Added {added} to the project as run {second}. Run {number} stays as it was: {name} is being fitted."));
    finish(&mut h);
    // Fitted: its outline is no longer only the mix's.
    h.state_mut().adjust_mix(number);
    h.run_steps(3);
    assert_eq!(h.state_mut().mix_in_project(), Some(number), "unchanged it is in the project as it is");
    assert!(h.state_mut().set_mix_weight(0, 0.334));
    h.run_steps(2);
    let (third, _) = stored(&mut h);
    assert!(third != number && third != second);
    let why = format!("Run {number} stays as it was: {name} has runs besides its mix, fitted to the outline that updating the mix would replace.");
    assert!(h.state().status.ends_with(&why), "{}", h.state().status);
    assert_eq!(h.state().projects.run(number), Some(&run));
    let listed = mixes(&h).len();
    assert!(h.state_mut().set_mix_weight(0, 0.335));
    assert_eq!((stored(&mut h).0, mixes(&h).len()), (third, listed));
    // Deleted, the mix goes and its airfoil stays with its fit.
    h.state_mut().delete_mix(number);
    assert!(h.state().projects.run(number).is_none() && h.state().projects.airfoil_arc(key).is_some());
    h.state_mut().mix_undo();
    assert_eq!(h.state().projects.run(number), Some(&run));
}

/// Another group looked at, which leaves airfoils out, changes no weight,
/// lock or fit the user set, and stores nothing: the run stays as it was
/// and the column offers Update mix. Back in the first group, at once or by
/// way of another mix, the mix is as it was, and in the project as it is.
#[test]
fn another_group_looked_at_keeps_the_weights() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    assert!(h.state_mut().set_mix_weight(0, 0.5));
    assert!(h.state_mut().set_mix_locked(0, true));
    // naca2412's older fit, picked by hand.
    let older = *h.state().mix_fits_of(keys[0]).last().unwrap();
    assert_ne!(h.state().mix_fit(0), Some(older));
    h.state_mut().set_mix_runs(&[(0, older)]);
    let (number, _) = stored(&mut h);
    let run = h.state().projects.run(number).unwrap().clone();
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
    assert_eq!(stored(&mut h).0, number);
    let other = h.state().mix_groups().into_iter().map(|(g, _)| g).find(|g| *g != first).expect("a second group");
    h.state_mut().set_mix_group(other);
    h.run_steps(2);
    // Two mixed: the lock goes for them, and they share the whole.
    let two = h.state().mix_weights();
    assert_eq!(two.len(), 2);
    assert!(two.iter().all(|m| !m.3) && (two[0].2 + two[1].2 - 1.0).abs() < 1e-12, "{two:?}");
    assert_eq!(weights(h.state()), before, "what the user set stays");
    assert_eq!(h.state().projects.run(number), Some(&run), "nothing stored");
    assert!(h.query_by_role_and_label(Role::Button, "Update mix").is_some(), "the column offers to store the mix of this group");
    let (update, show) = (rect_of(&h, "Update mix"), rect_of(&h, "Show in project"));
    assert_eq!(show.top() - update.bottom(), 8.0, "stacked buttons");
    assert_eq!(h.state().mix.undo_text(), "&Undo spline group");
    // Straight back: the fit picked is mixed again.
    h.state_mut().set_mix_group(first);
    h.run_steps(2);
    assert_eq!(weights(h.state()), before);
    assert_eq!(h.state().mix_weights(), mixed, "the mix as it was");
    assert_eq!(h.state().mix_fit(0), Some(older));
    assert_eq!(stored(&mut h).0, number);
    // Again, and another mix opened in between: 4415, its weight and the
    // lock are still in the mix.
    h.state_mut().set_mix_group(other);
    h.run_steps(2);
    another(&mut h, &keys[..2]);
    h.state_mut().adjust_mix(number);
    h.run_steps(2);
    assert_eq!(h.state().mix_group(), Some(first));
    assert_eq!((weights(h.state()), h.state().mix_fit(0)), (before, Some(older)));
    assert_eq!(h.state().projects.run(number), Some(&run));
    assert_eq!(stored(&mut h).0, number);
}

/// Edit's Undo names the step the user took, also in another group than the
/// run's, where storing the step puts the group's fits in place of those
/// picked for the run's group: a weight (which releases the lock two
/// airfoils cannot have), Equal weights, Update mix and a fit picked there.
/// Each taken back, the fits picked for the run's group are back.
#[test]
fn undo_names_the_step_taken_in_another_group() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    assert!(h.state_mut().set_mix_weight(0, 0.5));
    assert!(h.state_mut().set_mix_locked(0, true));
    let (number, _) = stored(&mut h);
    let first = h.state().mix_group().unwrap();
    // 2412 fitted with 3 sections, 0012 twice.
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().settings.sections.value.set(3);
    for (key, points) in [(keys[0], 8), (keys[1], 8), (keys[1], 9)] {
        h.state_mut().switch_airfoil(key);
        h.state_mut().settings.control_points.value.set(points);
        h.state_mut().on_fit();
        finish(&mut h);
    }
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(2);
    let other = h.state().mix_groups().into_iter().map(|(g, _)| g).find(|g| *g != first).expect("a second group");
    let picked: Vec<_> = h.state().mix.chosen.iter().map(|c| c.run).collect();
    assert!(picked.iter().all(Option::is_some));
    h.state_mut().set_mix_group(other);
    h.run_steps(2);
    let older = *h.state().mix_fits_of(keys[1]).last().unwrap();
    assert_ne!(h.state().mix_fit(1), Some(older));
    type Step = Box<dyn Fn(&mut App)>;
    let steps: [(Step, String); 4] = [
        (Box::new(|app| assert!(app.set_mix_weight(0, 0.3))), "weights".into()),
        (Box::new(|app| assert!(app.equal_mix_weights())), "weights".into()),
        (Box::new(App::update_mix), format!("update mix {number}")),
        (Box::new(move |app| app.set_mix_runs(&[(1, older)])), "fit of naca0012".into()),
    ];
    for (step, words) in steps {
        step(h.state_mut());
        h.run_steps(2);
        assert_eq!(h.state().mix.undo_text(), format!("&Undo {words}"));
        assert_eq!(h.state().projects.run(number).unwrap().sources().unwrap().len(), 2, "stored of this group");
        h.state_mut().mix_undo();
        h.run_steps(2);
        assert_eq!(h.state().mix.redo_text(), format!("&Redo {words}"));
        assert_eq!(h.state().mix.undo_text(), "&Undo spline group");
        assert_eq!(h.state().mix.chosen.iter().map(|c| c.run).collect::<Vec<_>>(), picked, "picked for the run's group");
    }
    h.state_mut().set_mix_group(first);
    assert_eq!(stored(&mut h).0, number);
}

/// A stored mix changes its curve only by a change of what it mixes or by
/// Update mix. Where a source was removed or deleted since, a new name and a
/// lock are written into the run as it is stored: its curve, outline
/// points, weights, the fits it names and its date stay, and Update mix
/// stays offered until it is clicked.
#[test]
fn a_name_or_a_lock_keeps_the_stored_curve() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    assert!(h.state_mut().set_mix_weight(0, 0.5));
    let (number, key) = stored(&mut h);
    let run = h.state().projects.run(number).unwrap().clone();
    let points = h.state().projects.airfoil_arc(key).unwrap().outline.coordinates.clone();
    let kept = |h: &Harness<'static, App>, run: &spline_airfoil_designer::project::Run| {
        let now = h.state().projects.run(number).unwrap();
        assert_eq!((&now.result, &now.cut, &now.timestamp), (&run.result, &run.cut, &run.timestamp), "the curve as stored");
        assert_eq!(h.state().projects.airfoil_arc(key).unwrap().outline.coordinates, points);
    };
    // naca0012 removed from the project: a new name.
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().delete_rows(&[Row::Airfoil(keys[1])].into_iter().collect(), true);
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    h.get_by_role_and_label(Role::TextInput, "Name").click();
    h.run_steps(2);
    h.input_mut().events.push(egui::Event::Text("Root".into()));
    h.run_steps(2);
    key_enter(&mut h);
    assert_eq!(name_of(&h, number), "Root");
    kept(&h, &run);
    assert_eq!(h.state().projects.run(number).unwrap().sources(), run.sources(), "its three sources");
    assert_eq!(h.state().mix.undo_text(), "&Undo name");
    assert!(h.query_by_role_and_label(Role::Button, "Update mix").is_some());
    // Restored, the mix is the stored one under its new name.
    h.state_mut().restore_deleted_runs();
    h.run_steps(3);
    assert_eq!(stored(&mut h), (number, key));
    // naca2412's fit deleted, its older one standing in: a lock.
    let source = h.state().mix_active()[0].1;
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().delete_rows(&[Row::Run(source)].into_iter().collect(), false);
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    assert!(h.state_mut().set_mix_locked(2, true));
    h.run_steps(2);
    kept(&h, &run);
    let mut sources = run.sources().unwrap().to_vec();
    sources[2].locked = true;
    assert_eq!(h.state().projects.run(number).unwrap().sources(), Some(&sources[..]), "the lock alone");
    assert_eq!((h.state().mix.chosen[0].run, h.state().mix.chosen[0].source.as_ref().and_then(|s| s.run)), (None, Some(source)), "the notice stays");
    assert_eq!(h.state_mut().mix_in_project(), None);
    // Update mix stores the mix as it is now.
    h.get_by_role_and_label(Role::Button, "Update mix").click();
    h.run_steps(3);
    assert_eq!(stored(&mut h), (number, key));
    let updated = h.state().projects.run(number).unwrap().clone();
    assert_ne!(updated.result, run.result);
    assert_eq!(updated.sources().unwrap()[0].run, h.state().mix_fit(0));
    h.state_mut().mix_undo();
    h.run_steps(3);
    kept(&h, &run);
    assert_eq!(h.state().projects.run(number).unwrap().sources(), Some(&sources[..]));
}

/// A name or a lock written into a stored mix while another group is looked
/// at is the run's own, not the mix's on the sheet: a lock that would leave
/// the run fewer than two weights unlocked stays on the sheet, and an
/// emptied name is the blend of the run's sources as stored, also where
/// its airfoil is being fitted and the name goes to a copy of the run.
/// Opened again, or back in the run's group, the mix is in the project as
/// it is.
#[test]
fn a_name_or_a_lock_in_another_group_is_the_run_s() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    assert!(h.state_mut().set_mix_weight(0, 0.5));
    assert!(h.state_mut().set_mix_locked(0, true));
    h.state_mut().mix.name = "Root".into();
    let (number, key) = stored(&mut h);
    assert_eq!(name_of(&h, number), "Root");
    let first = h.state().mix_group().unwrap();
    // naca6409 added; it, 0012 and 4415 fitted with 3 sections: a group
    // 2412 has no fit of, and 6409 has none of the run's.
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().new_naca_airfoil("6409", 41, true);
    h.run_steps(2);
    let added = h.state().projects.airfoils().iter().map(|a| a.key).find(|k| !keys.contains(k) && *k != key).unwrap();
    h.state_mut().settings.sections.value.set(3);
    for k in [keys[1], keys[2], added] {
        h.state_mut().switch_airfoil(k);
        h.state_mut().on_fit();
        finish(&mut h);
    }
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(2);
    assert!(h.state_mut().choose_airfoil(added));
    assert_eq!(stored(&mut h), (number, key), "6409 is left out of the run's group");
    let run = h.state().projects.run(number).unwrap().clone();
    let sources = run.sources().unwrap().to_vec();
    let names: Vec<&str> = sources.iter().map(|s| s.name.as_str()).collect();
    let blend = spline_airfoil_designer::mixing::blend_name(&names, &sources.iter().map(|s| s.weight).collect::<Vec<_>>());
    let words = |h: &Harness<'static, App>| format!("In the project as run {number}, {}", name_of(h, number));
    let other = h.state().mix_groups().into_iter().map(|(g, _)| g).find(|g| *g != first).expect("a second group");
    h.state_mut().set_mix_group(other);
    h.run_steps(2);
    // 0012 locked, which the sheet allows: the run would keep one weight
    // unlocked.
    assert_eq!(h.state().mix_active().iter().map(|&(i, _)| i).collect::<Vec<_>>(), [1, 2, 3]);
    assert!(h.state_mut().set_mix_locked(1, true));
    h.run_steps(2);
    assert!(h.state().mix.chosen[1].locked);
    assert_eq!(h.state().projects.run(number), Some(&run), "the lock stays on the sheet");
    h.state_mut().adjust_mix(number);
    assert_eq!(stored(&mut h), (number, key));
    assert!(h.query_by_label(&words(&h)).is_some());
    // The name emptied in the other group: the run's blend.
    h.state_mut().set_mix_group(other);
    h.run_steps(2);
    assert_ne!(h.state().blended_mix_name(), blend, "the mix on the sheet blends into another name");
    h.state_mut().mix.name.clear();
    h.run_steps(2);
    assert_eq!(name_of(&h, number), blend);
    assert_eq!(h.state().projects.run(number), Some(&run));
    h.state_mut().set_mix_group(first);
    assert_eq!(stored(&mut h), (number, key));
    assert!(h.query_by_label(&words(&h)).is_some());
    // Named again and emptied while its airfoil is fitted: a copy of the
    // run, under the run's blend.
    h.state_mut().set_mix_group(other);
    h.state_mut().mix.name = "Tip".into();
    h.run_steps(2);
    assert_eq!(name_of(&h, number), "Tip");
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().switch_airfoil(key);
    h.state_mut().on_fit();
    assert!(h.state().fitting());
    h.state_mut().set_mode(Mode::Mixing);
    h.state_mut().mix.name.clear();
    h.state_mut().take_name();
    let copy = h.state().mix.entry.unwrap().run;
    assert_ne!(copy, number);
    assert_eq!((name_of(&h, copy), h.state().projects.run(copy).unwrap().sources()), (blend.clone(), run.sources()));
    assert_eq!(h.state().status, format!("Added {blend} to the project as run {copy}. Run {number} stays as it was: Tip is being fitted."));
    finish(&mut h);
}

/// A name typed for a stored mix while fewer than two of its airfoils are
/// left to mix, in another group looked at or with its sources removed from
/// the project, is written into its run as stored at once, its curve and
/// sources staying: back in the run's group, or with the sources restored,
/// the mix is in the project as it is, under the new name.
#[test]
fn a_name_with_one_airfoil_to_mix_is_the_run_s() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    assert!(h.state_mut().set_mix_weight(0, 0.5));
    let (number, key) = stored(&mut h);
    let run = h.state().projects.run(number).unwrap().clone();
    let first = h.state().mix_group().unwrap();
    let words = |h: &Harness<'static, App>| format!("In the project as run {number}, {}", name_of(h, number));
    // naca0012 fitted with 3 sections: a group no other airfoil has a fit of.
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().switch_airfoil(keys[1]);
    h.state_mut().settings.sections.value.set(3);
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(2);
    let other = h.state().mix_groups().into_iter().map(|(g, _)| g).find(|g| *g != first).expect("a second group");
    h.state_mut().set_mix_group(other);
    h.run_steps(2);
    assert_eq!(h.state().mix_active().len(), 1);
    assert!(h.query_by_label(&format!("Run {number} stays as it was: a mix needs two airfoils")).is_some());
    h.get_by_role_and_label(Role::TextInput, "Name").click();
    h.run_steps(2);
    h.input_mut().events.push(egui::Event::Text("Root".into()));
    h.run_steps(2);
    key_enter(&mut h);
    assert_eq!(name_of(&h, number), "Root", "written at once");
    assert_eq!(h.state().projects.run(number), Some(&run), "the run as stored");
    assert_eq!(h.state().mix.undo_text(), "&Undo name");
    h.state_mut().set_mix_group(first);
    assert_eq!(stored(&mut h), (number, key));
    assert!(h.query_by_label(&words(&h)).is_some());
    // naca0012 and naca4415 removed, the name emptied: the blend of the
    // run's sources, which the mix is again once they are restored.
    let sources = run.sources().unwrap().to_vec();
    let names: Vec<&str> = sources.iter().map(|s| s.name.as_str()).collect();
    let blend = spline_airfoil_designer::mixing::blend_name(&names, &sources.iter().map(|s| s.weight).collect::<Vec<_>>());
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().delete_rows(&[Row::Airfoil(keys[1]), Row::Airfoil(keys[2])].into_iter().collect(), true);
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    assert_eq!(h.state().mix_active().len(), 1);
    h.state_mut().mix.name.clear();
    h.run_steps(2);
    assert_eq!(name_of(&h, number), blend);
    assert_eq!(h.state().projects.run(number), Some(&run));
    h.state_mut().restore_deleted_runs();
    h.run_steps(3);
    assert_eq!(stored(&mut h), (number, key));
    assert!(h.query_by_label(&words(&h)).is_some());
}

/// Fit all airfoils leaves out the airfoils that are only a mix (their
/// outline is points of the mix's curve) and counts the others, so a lock or
/// a name stores a mix in place after it. Fitted on request, the mix's
/// airfoil has a run besides its mix: a lock and a name, which keep its
/// points, still store it in place. Besides the mixes the project must
/// hold two airfoils for Fit all.
#[test]
fn fit_all_leaves_out_the_mixes() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    let (number, key) = stored(&mut h);
    let of_mix = |h: &Harness<'static, App>| h.state().projects.runs().iter().filter(|r| r.airfoil == key).map(|r| r.number).collect::<Vec<_>>();
    h.state_mut().set_mode(Mode::Fitting);
    h.run_steps(2);
    assert_eq!(h.state().projects.airfoils().len(), 4);
    assert_eq!(h.state().fit_all_label(), "Fit &all 3 airfoils");
    h.state_mut().fit_airfoils(false);
    finish(&mut h);
    assert!(h.state().status.starts_with("Fitted 3 airfoils in "), "{}", h.state().status);
    assert_eq!(of_mix(&h), [number], "the mix's airfoil is not fitted");
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    let listed = mixes(&h);
    assert!(h.state_mut().set_mix_locked(0, true));
    assert_eq!((stored(&mut h), mixes(&h)), ((number, key), listed.clone()));
    h.state_mut().mix.name = "Root".into();
    assert_eq!((stored(&mut h), mixes(&h)), ((number, key), listed.clone()));
    assert_eq!(name_of(&h, number), "Root");
    // Fitted on request.
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().projects.selected = [Row::Airfoil(key)].into_iter().collect();
    h.state_mut().fit_airfoils(true);
    finish(&mut h);
    assert_eq!(of_mix(&h).len(), 2);
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    assert!(h.state_mut().set_mix_locked(0, false));
    assert_eq!((stored(&mut h), mixes(&h)), ((number, key), listed.clone()));
    assert!(!h.state().projects.run(number).unwrap().sources().unwrap()[0].locked);
    h.state_mut().mix.name = "Tip".into();
    assert_eq!((stored(&mut h), mixes(&h)), ((number, key), listed.clone()));
    assert_eq!(name_of(&h, number), "Tip");
    h.state_mut().mix_undo();
    h.run_steps(3);
    assert_eq!(name_of(&h, number), "Root", "taken back beside the fit");
    // The airfoils mixed removed: one airfoil besides the mixes (the first
    // mix's, fitted), then none.
    let second = another(&mut h, &keys[..2]);
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().delete_rows(&keys.iter().map(|&k| Row::Airfoil(k)).collect(), true);
    h.run_steps(2);
    assert_eq!(h.state().projects.airfoils().len(), 2);
    assert_eq!(h.state().fit_all_why_not(), Some("The project holds one airfoil besides its mixes"));
    assert_eq!(h.state().fit_all_label(), "Fit &all airfoils");
    h.state_mut().projects.selected = [Row::Run(second)].into_iter().collect();
    assert_eq!(h.state().fit_selected_why_not(), None, "on request");
    let fit = of_mix(&h).into_iter().find(|&n| n != number).unwrap();
    h.state_mut().delete_rows(&[Row::Run(fit)].into_iter().collect(), false);
    h.run_steps(2);
    assert_eq!(h.state().fit_all_why_not(), Some("The project holds only mixes"));
}

/// A mix whose source airfoil is removed in Fitting stays as it was: the
/// view lists the source as missing, says that the mix differs and offers
/// to store it without; restored, the source is back in its place, its fit
/// and weight with it. Only its run deleted, the newest fit stands in.
#[test]
fn what_is_gone_from_the_project_comes_back() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    assert!(h.state_mut().set_mix_weight(0, 0.5));
    let (number, _) = stored(&mut h);
    let (run, chosen) = (h.state().projects.run(number).unwrap().clone(), h.state().mix.chosen.clone());
    let changed = format!("This mix differs from run {number} as the project has it");
    let source = chosen[0].run.unwrap();
    for rows in [vec![Row::Airfoil(keys[1])], vec![Row::Run(source)]] {
        h.state_mut().set_mode(Mode::Fitting);
        h.state_mut().delete_rows(&rows.iter().copied().collect(), matches!(rows[0], Row::Airfoil(_)));
        h.state_mut().set_mode(Mode::Mixing);
        h.run_steps(3);
        let app = h.state();
        if let Row::Airfoil(_) = rows[0] {
            assert_eq!(app.mix.missing.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["naca0012"]);
            assert_eq!(app.mix.chosen.len(), 2);
            shot(&mut h, "mixing_source_gone");
        } else {
            assert_eq!((app.mix.chosen[0].run, app.mix.chosen[0].source.as_ref().and_then(|s| s.run)), (None, Some(source)));
        }
        assert_eq!(h.state().projects.run(number), Some(&run), "the stored mix stays");
        assert_eq!(h.state_mut().mix_in_project(), None);
        assert!(h.query_by_label(&changed).is_some() && h.query_by_role_and_label(Role::Button, "Update mix").is_some());
        h.state_mut().restore_deleted_runs();
        h.run_steps(3);
        assert_eq!(h.state().mix.chosen, chosen);
        assert!(h.state().mix.missing.is_empty());
        assert_eq!(stored(&mut h).0, number);
    }
    // Stored without: a step of its own.
    h.state_mut().delete_rows(&[Row::Airfoil(keys[1])].into(), true);
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Update mix").click();
    h.run_steps(3);
    assert_eq!(stored(&mut h).0, number);
    assert_eq!(h.state().projects.run(number).unwrap().sources().unwrap().len(), 2);
    assert_eq!(h.state().status, format!("Updated mix {number}, {}", name_of(&h, number)));
    assert_eq!(h.state().mix.undo_text(), format!("&Undo update mix {number}"));
    // The mix run deleted in Fitting: an empty draft, no row or notice of
    // what it named.
    h.state_mut().delete_rows(&[Row::Run(number)].into(), false);
    h.run_steps(3);
    assert!(h.state().mix.is_empty());
    assert!(h.query_by_label_contains("naca0012").is_none());
    // Undone, the mix before is a draft the project does not hold, which a
    // button adds to it.
    h.state_mut().mix_undo();
    h.run_steps(3);
    assert!(h.state().mix.entry.is_none() && h.state().mix.chosen.len() == 2, "{}", h.state().status);
    assert!(h.query_by_label("This mix is not in the project").is_some());
    h.get_by_role_and_label(Role::Button, "Add to project").click();
    let (again, _) = stored(&mut h);
    assert_ne!(again, number);
}

/// An airfoil chosen before it had a fit makes the draft a mix once it is
/// fitted: it is in the project then, with the step that chose it.
#[test]
fn a_draft_is_stored_once_its_airfoils_are_fitted() {
    let (mut h, keys) = three_airfoils();
    h.state_mut().set_mode(Mode::Mixing);
    h.state_mut().choose_airfoil(keys[0]);
    h.state_mut().choose_airfoil(keys[2]);
    h.run_steps(3);
    assert!(h.state().mix.entry.is_none() && mixes(&h).is_empty());
    h.state_mut().switch_airfoil(keys[2]);
    h.state_mut().on_fit();
    finish(&mut h);
    h.run_steps(2);
    let (number, _) = stored(&mut h);
    assert_eq!(h.state().mix.undo_text(), "&Undo add naca4415");
    h.state_mut().mix_undo();
    h.run_steps(3);
    assert!(h.state().projects.run(number).is_none() && h.state().mix.chosen.len() == 1);
    h.state_mut().mix_redo();
    assert_eq!(stored(&mut h).0, number);
}

/// Edit > Undo names the step it takes back: what the program changed
/// since (an airfoil gone from the project) is no part of it.
#[test]
fn undo_names_the_step_it_takes_back() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    assert!(h.state_mut().set_mix_locked(0, true));
    h.run_steps(2);
    let (number, _) = stored(&mut h);
    assert_eq!(h.state().mix.undo_text(), "&Undo lock naca2412");
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().switch_airfoil(keys[2]);
    h.state_mut().remove_current_airfoil();
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    assert_eq!(h.state().mix.chosen.len(), 2);
    assert_eq!(h.state().mix.undo_text(), "&Undo lock naca2412");
    h.state_mut().mix_undo();
    h.run_steps(2);
    assert_eq!(weights(h.state()).iter().filter(|w| w.1).count(), 0, "the lock taken back");
    assert_eq!(h.state().mix.chosen.len(), 2, "4415 stays gone");
    assert_eq!(h.state().mix.missing.len(), 1);
    assert!(!h.state().projects.run(number).unwrap().sources().unwrap()[0].locked, "in the project too");
}

/// The sources' lines on the mix's profile, as sampled.
fn sources_drawn(app: &App) -> Vec<Vec<Vec<spline_airfoil_designer::Vec2>>> {
    app.mix_view.plot.compared.iter().map(|c| c.sampled.clone()).collect()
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

/// A mix changed replaces the outline its airfoil's deleted runs were fitted
/// to: they are forgotten, so Edit > Restore deleted runs cannot put a fit
/// of the old outline on the new one.
#[test]
fn a_mix_changed_forgets_the_deleted_runs_of_its_airfoil() {
    let mut h = three_mixed();
    let (number, key) = stored(&mut h);
    // The mix's airfoil fitted in Fitting, then the fit deleted: the
    // mix can be changed in place again.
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
    assert_eq!(stored(&mut h).0, number);
    assert!(h.state().projects.deleted.is_empty(), "the fit of the old outline is forgotten");
    h.state_mut().restore_deleted_runs();
    h.run_steps(2);
    assert!(h.state().projects.run(fitted).is_none(), "not restored onto the new outline");
    assert_eq!(h.state().projects.runs().iter().filter(|r| r.airfoil == key).count(), 1);
}

/// The names of stored mixes stay unique: a second mix of the same airfoils
/// and weights is another airfoil, numbered, and keeps its number while its
/// name is blended; a name typed that another airfoil has is numbered, and
/// the field says so.
#[test]
fn stored_mixes_keep_unique_names() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    let (number, _) = stored(&mut h);
    let name = name_of(&h, number);
    let second = another(&mut h, &keys);
    assert_ne!(second, number);
    assert_eq!(name_of(&h, second), format!("{name} (2)"));
    assert_eq!(h.state().mix_name(), format!("{name} (2)"), "the title as the list");
    // The first gone, its name is free: the second is not renamed for it.
    h.state_mut().delete_mix(number);
    assert_eq!(stored(&mut h).0, second);
    h.state_mut().adjust_mix(second);
    h.run_steps(2);
    assert_eq!(h.state().mix.name, "", "a blended name, numbered");
    h.state_mut().mix.name = "naca0012".into();
    assert_eq!(stored(&mut h).0, second);
    assert_eq!((name_of(&h, second).as_str(), h.state().mix.name.as_str()), ("naca0012 (2)", "naca0012 (2)"));
    h.state_mut().mix.name = "Root".into();
    assert_eq!(stored(&mut h).0, second);
    assert_eq!(name_of(&h, second), "Root");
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
    h.state_mut().set_mix_runs(&[(0, older)]);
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
    assert_eq!((app.mix.chosen[0].fit_gone(), app.mix_fit(0)), (true, Some(newest)));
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
    // True of an airfoil gone as of one without a fit. Review finding 665.
    let remove = rect_of(&h, "Remove them").center();
    assert_eq!(tooltips_at(&mut h, remove), ["Take the airfoils left out off the list"]);
    h.get_by_role_and_label(Role::Button, "Remove them").click();
    h.run_steps(3);
    assert!(h.state().mix.missing.is_empty() && h.query_by_label_contains(missing).is_none());
    // Undo names what was taken off, though the mix was stored with it
    // (review finding 617).
    assert_eq!(h.state().mix.undo_text(), "&Undo remove naca0012");
    // Its fit chosen, the fit gone is no longer noted.
    h.state_mut().set_mix_runs(&[(0, newest)]);
    h.run_steps(2);
    assert!(h.query_by_label_contains(&gone).is_none());
}

/// Runs > Mix selected airfoils: the selected airfoils (a selected run's
/// airfoil mixing that run) in Mixing, with equal weights, in the group
/// most of them have a fit of; not available with nothing selected, nor
/// in Mixing, which does not show the log.
#[test]
fn mix_selected_airfoils_from_the_log() {
    let (mut h, keys) = three_airfoils();
    h.run_steps(2);
    let runs_of = |h: &Harness<'static, App>, key: AirfoilKey| h.state().projects.runs().iter().filter(|r| r.airfoil == key).map(|r| r.number).collect::<Vec<_>>();
    // The older of the two fits of naca2412.
    let older = runs_of(&h, keys[0])[0];
    assert!(older < runs_of(&h, keys[0])[1]);
    assert_eq!(h.state_mut().mix_selected_why_not().as_deref(), Some("Select airfoils or runs in the log first"));
    h.state_mut().projects.selected = [Row::Run(older), Row::Airfoil(keys[1]), Row::Airfoil(keys[2])].into_iter().collect();
    h.run_steps(2);
    choose_item(&mut h, "Runs", "Mix selected airfoils");
    let app = h.state();
    assert_eq!(app.mode, Mode::Mixing);
    let mut chosen: Vec<_> = app.mix.chosen.iter().map(|c| c.airfoil).collect();
    chosen.sort();
    assert_eq!(chosen, keys);
    let i = app.mix.chosen.iter().position(|c| c.airfoil == keys[0]).unwrap();
    assert_eq!((app.mix.chosen[i].run, app.mix_fit(i)), (Some(older), Some(older)), "the selected run, not the newest");
    assert_eq!(app.mix_active().len(), 2, "4415 has no fit");
    assert!(app.mix_weights().iter().all(|m| m.2 == 0.5));
    // The two that are, not the three selected (review finding 619).
    let g = app.mix_group().unwrap();
    assert_eq!(app.status, format!("Mixing 2 airfoils; 1 has no fit with degree {} and {} sections joined with C3", g.degree, g.sections));
    // Only an unfitted airfoil selected: nothing to mix.
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().projects.selected = [Row::Airfoil(keys[2])].into_iter().collect();
    assert_eq!(h.state_mut().mix_selected_why_not().as_deref(), Some("The selected airfoils have no fits to mix yet: fit them first"));
}

/// The spline group mixed is the one most of the selected airfoils have a
/// fit of, though the project has more airfoils with fits of another: of a
/// selected run's airfoil only that run counts.
#[test]
fn mix_selected_airfoils_takes_the_group_most_of_them_have() {
    let (mut h, keys) = three_airfoils();
    h.state_mut().on_fit();
    finish(&mut h);
    // Every airfoil has a fit of 2 sections; naca0012 and naca4415 get one
    // of 3 as well.
    h.state_mut().settings.sections.value.set(3);
    let selected: Vec<Row> = [keys[1], keys[2]]
        .into_iter()
        .map(|key| {
            h.state_mut().switch_airfoil(key);
            h.state_mut().on_fit();
            finish(&mut h);
            Row::Run(h.state().projects.runs().iter().map(|r| r.number).max().unwrap())
        })
        .collect();
    h.state_mut().projects.selected = selected.iter().copied().chain([Row::Airfoil(keys[0])]).collect();
    h.state_mut().mix_selected_airfoils();
    h.run_steps(2);
    let app = h.state();
    assert_eq!(app.mix_groups()[0].0.sections, 2, "the project's first group");
    assert_eq!(app.mix_group().map(|g| g.sections), Some(3));
    let mixed: Vec<Row> = (0..3).filter_map(|i| app.mix_fit(i)).map(Row::Run).collect();
    assert_eq!(mixed.len(), 2, "naca2412 has no fit of it");
    assert!(selected.iter().all(|row| mixed.contains(row)), "{mixed:?} of {selected:?}");
}

/// A mix holds as many airfoils as are selected, in the log's order as it
/// is sorted: the unfitted join it left out of the mix.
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
    let unfitted: Vec<_> = keys[..3].to_vec();
    // The log sorted by the airfoils' names, the last first.
    let project = h.state_mut().airfoils_in_log_order();
    h.state_mut().explorer.grid.sort = (AIRFOIL_COLUMN, false);
    h.run_steps(2);
    let order = h.state_mut().airfoils_in_log_order();
    assert!(order != project && order != keys, "sorted the other way");
    h.state_mut().projects.selected = keys.iter().map(|&k| Row::Airfoil(k)).collect();
    h.state_mut().mix_selected_airfoils();
    h.run_steps(2);
    let app = h.state();
    let chosen: Vec<_> = app.mix.chosen.iter().map(|c| c.airfoil).collect();
    assert_eq!(chosen, order);
    assert_eq!(app.mix_active().len(), codes.len() - unfitted.len());
    assert!(app.mix_active().iter().all(|(i, _)| !unfitted.contains(&chosen[*i])));
    let g = app.mix_group().unwrap();
    assert_eq!(app.status, format!("Mixing 12 airfoils; 3 have no fit with degree {} and {} sections joined with C3", g.degree, g.sections));
}

/// In Mixing, Save fitted airfoil, Save spline and Export CAD write the
/// mix, named by it. What leaves the program says that it is a mix: the
/// proposed names have "mix" in them, and a title line names the airfoils
/// mixed with their weights (review finding 170). Without a mix they say
/// why, as Add to project does.
#[test]
fn the_mix_is_exported() {
    let dir = tempfile::tempdir().unwrap();
    crate::actions::SAVE_INTO.with(|f| *f.borrow_mut() = Some(dir.path().to_path_buf()));
    let mut h = three_mixed();
    assert!(h.state_mut().set_mix_weight(0, 0.6));
    let (number, _) = stored(&mut h);
    // What each file must hold: the curves of the mix the project stores,
    // which are not those of the fit Fitting holds.
    let mix = h.state().projects.run(number).unwrap().shown_result().into_owned();
    let mixed = mix.curves();
    assert!(!same_points(&mix.section_control_points, &h.state().fit().unwrap().section_control_points));
    let name = h.state().mix_name();
    let title = format!("{name}: mix of naca2412 0.600, naca0012 0.200, naca4415 0.200");
    let stem = spline_airfoil_designer::formatting::file_stem(&name, "mix");
    h.state_mut().save_airfoil(41);
    let dat = dir.path().join(format!("{stem}_mix.dat"));
    assert_eq!(h.state().status, format!("Saved {}", dat.display()));
    let parsed = spline_airfoil_designer::io::parse_airfoil_text(&std::fs::read_to_string(&dat).unwrap(), None).unwrap();
    assert_eq!(parsed.name.as_deref(), Some(title.as_str()));
    assert_eq!(parsed.read_points.len(), 81);
    for q in &parsed.read_points {
        let off = mixed.iter().map(|c| spline_airfoil_designer::bspline_varpro::diagnostics::project(&[*q], c)[0].1).fold(f64::INFINITY, f64::min);
        assert!(off < 1e-6, "{q:?} is {off} off the mix");
    }
    h.state_mut().on_save_spline();
    let degree = h.state_mut().current_mix().unwrap().unwrap().fit.degree;
    // Named as Fitting names the run it would be.
    let (run, _) = h.state_mut().mix_export().unwrap();
    let (n, s) = (run.spline_config.num_control_points, run.spline_config.num_sections);
    let spline = dir.path().join(format!("{stem}.deg{degree}.n{n}.s{s}.C3.mix.spline.dat"));
    let read = spline_airfoil_designer::io::parse_spline_data(&spline).unwrap_or_else(|e| panic!("{e:?}: {}", h.state().status));
    assert_eq!((read.name.as_str(), read.degree), (title.as_str(), Some(degree)));
    assert_eq!(read.continuity, Some(vec!["C3".to_string()]), "the mix of C3 fits is C3");
    assert!(same_points(&read.control_points, &mix.section_control_points), "{:?}", read.control_points);
    let (knots, own) = (read.knots.unwrap(), mixed.iter().map(|c| &c.knots).collect::<Vec<_>>());
    assert!(knots.len() == own.len() && knots.iter().zip(own).all(|(a, b)| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-10)), "{knots:?}");
    // STEP, IGES and DXF: the text Export CAD makes of the stored mix.
    let airfoil = h.state_mut().mix_export().unwrap().1;
    for (format, (_, _, suffix)) in crate::dialogs::CAD_FORMATS.iter().enumerate() {
        let choice = || crate::dialogs::CadChoice { format, units: "mm", scale: 100.0, merge: false, close_te: false };
        let path = dir.path().join(format!("{stem}_mix{suffix}"));
        let text = || crate::actions::cad_text(&mix, &airfoil, &choice(), &path).unwrap();
        if format == 0 {
            assert!(text().contains(&format!("PRODUCT('{name}','{name}',")), "the part has the mix's name");
        }
        // STEP and IGES say the second they were written in: again where a
        // second ended meanwhile.
        loop {
            let before = text();
            h.state_mut().export_cad(choice());
            if text() == before {
                assert!(std::fs::read_to_string(&path).unwrap() == before, "{suffix}: {}", h.state().status);
                break;
            }
        }
    }
    // Ctrl+E asks how to export the mix.
    key(&mut h, egui::Key::E, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert!(h.state().dialog.is_some(), "the CAD dialog: {}", h.state().status);
    // Its factor is of the mix's chord, not of the airfoil's in Fitting.
    for p in &mut h.state_mut().airfoil_mut().unwrap().outline.coordinates {
        *p *= 1000.0;
    }
    h.run_steps(2);
    let chord = h.state_mut().mix_export().unwrap().1.outline.chord_frame().length;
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

/// In Mixing the exports of a stored mix write its run as the project
/// stores it, as Fitting writes that run: aligned in the project, aligned,
/// and under the same names (review finding 199).
/// Where the mix on the sheet is not its run (an airfoil it mixed is gone),
/// they wait for Update mix and say so; updated, they write the run
/// (review finding 185).
#[test]
fn the_exports_of_mixing_write_the_stored_run() {
    use spline_airfoil_designer::project::AlignTo;
    let dir = tempfile::tempdir().unwrap();
    crate::actions::SAVE_INTO.with(|f| *f.borrow_mut() = Some(dir.path().to_path_buf()));
    let mut h = three_mixed();
    let keys: Vec<AirfoilKey> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    let (number, _) = stored(&mut h);
    {
        let app = h.state_mut();
        app.projects.file.as_mut().unwrap().align(&Default::default(), &[number].into(), Some(AlignTo::Curve));
        app.projects.touch();
    }
    h.run_steps(2);
    assert!(h.state().projects.run(number).unwrap().transform.is_some(), "the run aligned to its curve");
    assert_eq!(h.state_mut().mix_in_project(), Some(number), "aligned, the run is the mix still");
    let saved = |h: &Harness<'static, App>| {
        let status = h.state().status.clone();
        let path = status.strip_prefix("Saved ").unwrap_or_else(|| panic!("{status}")).to_string();
        let text = std::fs::read_to_string(&path).unwrap();
        (path, text)
    };
    let write = |h: &mut Harness<'static, App>| {
        h.state_mut().save_airfoil(41);
        let dat = saved(h);
        h.state_mut().on_save_spline();
        (dat, saved(h))
    };
    let mixing = write(&mut h);
    h.state_mut().show_in_project(number);
    h.run_steps(3);
    assert_eq!(h.state().shown_run(), Some(number));
    assert_eq!(write(&mut h), mixing, "the same files from Fitting");
    // An airfoil of the mix gone: the mix on the sheet is not its run.
    h.state_mut().delete_rows(&[Row::Airfoil(keys[1])].into(), true);
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    let why = format!("Update mix first: the exports write run {number} as the project holds it");
    assert_eq!(h.state_mut().mix_why_not(), Some(why.clone()));
    h.state_mut().on_save_spline();
    assert_eq!(h.state().status, why);
    h.get_by_label("File").click();
    h.run_steps(2);
    assert!(h.get_by_role_and_label(Role::Button, "Save spline (.spline.dat)...").accesskit_node().is_disabled());
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(2);
    // Updated, they write the run as it is now.
    h.state_mut().update_mix();
    h.run_steps(2);
    let (exported, airfoil) = h.state_mut().mix_export().unwrap();
    let fit = exported.shown_result().into_owned();
    let file = h.state().projects.file.as_ref().unwrap();
    let run = file.run(number).unwrap();
    assert_eq!(run.sources().map(<[_]>::len), Some(2), "updated");
    assert_eq!((fit.section_control_points, airfoil.outline.coordinates), (run.shown_result().section_control_points.clone(), file.sections_of(run).unwrap().outline.coordinates));
    crate::actions::SAVE_INTO.with(|f| *f.borrow_mut() = None);
}

/// A name typed into the Name field, not taken yet, holds no export back:
/// Export stays available while it is typed, and an export takes the name
/// first, as the field letting go of the keys would, and writes the run
/// under it.
#[test]
fn an_export_takes_the_name_typed_first() {
    let dir = tempfile::tempdir().unwrap();
    crate::actions::SAVE_INTO.with(|f| *f.borrow_mut() = Some(dir.path().to_path_buf()));
    let mut h = three_mixed();
    let (number, _) = stored(&mut h);
    h.get_by_role_and_label(Role::TextInput, "Name").click();
    h.run_steps(2);
    h.input_mut().events.push(egui::Event::Text("Wing root".into()));
    h.run_steps(2);
    assert_ne!(name_of(&h, number), "Wing root", "while it is typed");
    assert_eq!(h.state_mut().mix_why_not(), None);
    assert!(!h.get_by_role_and_label(Role::Button, "Export").accesskit_node().is_disabled());
    h.state_mut().on_save_spline();
    let status = h.state().status.clone();
    let path = status.strip_prefix("Saved ").unwrap_or_else(|| panic!("{status}"));
    let read = spline_airfoil_designer::io::parse_spline_data(std::path::Path::new(path)).unwrap();
    assert_eq!(name_of(&h, number), "Wing root");
    assert!(read.name.starts_with("Wing root: mix of naca2412 0."), "{}", read.name);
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
    assert_eq!(h.state().mix.undo_text(), "&Undo weights");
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
    choose_item(&mut h, "Edit", "Undo remove naca0012");
    assert_eq!(h.state().mix.chosen.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["naca2412", "naca0012", "naca4415"]);
    assert_eq!(weights(h.state()), dragged);
    assert_eq!(h.state().mix.redo_text(), "&Redo remove naca0012");
    choose_item(&mut h, "Edit", "Redo remove naca0012");
    assert_eq!(h.state().mix.chosen.len(), 2);
    // Five steps back (three airfoils chosen, the drag, the removal):
    // nothing chosen.
    for _ in 0..5 {
        h.state_mut().mix_undo();
    }
    assert!(h.state().mix.chosen.is_empty());
    assert!(!h.state().mix.can_undo());
    // In Fitting, Undo is the settings' again, also with steps of the mix
    // to undo.
    h.state_mut().mix_redo();
    assert_eq!(h.state().mix.undo_text(), "&Undo add naca2412");
    h.state_mut().set_mode(Mode::Fitting);
    h.run_steps(2);
    let count = h.state().settings.control_points.value.value;
    h.state_mut().settings.control_points.value.set(count + 5);
    h.run_steps(2);
    choose_item(&mut h, "Edit", &format!("Undo control points {count} to {}", count + 5));
    assert_eq!(h.state().settings.control_points.value.value, count);
    assert_eq!(h.state().mix.chosen.len(), 1, "the mix stays");
}

/// The list of the mixes and the tooltip of an airfoil mixed say the
/// measures the run's report holds, as the report column does; of a run
/// whose report lacks them (an older file's) the list has blank cells until
/// the background measuring has given them to it (review finding 498).
#[test]
fn the_list_and_the_rows_say_the_measures_of_the_reports() {
    use spline_airfoil_designer::analysis::Report;
    let (mut h, keys) = three_airfoils();
    h.state_mut().set_mode(Mode::Mixing);
    for key in &keys[..2] {
        assert!(h.state_mut().choose_airfoil(*key));
    }
    let (number, _) = stored(&mut h);
    let edit = |h: &mut Harness<'static, App>, number: u32, change: fn(&mut Report)| {
        let projects = &mut h.state_mut().projects;
        let run = projects.file.as_mut().unwrap().runs.iter_mut().find(|r| r.number == number).unwrap();
        change(std::sync::Arc::make_mut(run).result.report.as_mut().unwrap());
        projects.touch();
        h.run_steps(2);
    };
    let list = |h: &Harness<'static, App>| texts_in(h, h.state().regions.log.unwrap()).into_iter().map(|(t, _)| t).collect::<Vec<_>>();
    let set = |r: &mut Report| {
        r.shape.as_mut().unwrap().max_thickness = 0.345;
        r.fairness.as_mut().unwrap().leading_edge_radius = Some(0.0777);
    };
    let measured = list(&h);
    edit(&mut h, number, set);
    let said = list(&h);
    assert!(["34.5%", "0.0777"].iter().all(|t| said.iter().any(|s| s == t)), "{said:?}");
    // Its first airfoil's fit.
    let fit = h.state().mix_fit(0).unwrap();
    edit(&mut h, fit, set);
    let name = rect_of(&h, "naca2412").center();
    let tip = tooltips_at(&mut h, name).join("\n");
    assert!(tip.contains("Max thickness 34.5%") && tip.contains("0.0777"), "{tip}");
    h.input_mut().events.push(egui::Event::PointerGone);
    // As a file written before they were measured has them.
    edit(&mut h, number, |r| (r.shape, r.shape_measured, r.fairness) = (None, false, None));
    let said = list(&h);
    assert!(said.contains(&number.to_string()) && !said.iter().any(|t| t.ends_with('%')), "blank: {said:?}");
    h.state_mut().start_measuring();
    crate::test_support::wait_measured(&mut h);
    h.run_steps(2);
    assert_eq!(list(&h), measured, "as the mix was stored with them");
}

/// A mix of an older file whose report lacks measures, out of the project
/// while the others got theirs, is measured once Undo takes it back
/// (review finding 498).
#[test]
fn a_mix_taken_back_gets_the_measures_it_lacks() {
    use crate::mix::Shape;
    let (mut h, keys) = three_airfoils();
    h.state_mut().set_mode(Mode::Mixing);
    for key in &keys[..2] {
        assert!(h.state_mut().choose_airfoil(*key));
    }
    let (number, _) = stored(&mut h);
    let shape = |h: &Harness<'static, App>| h.state().projects.run(number).and_then(Shape::of_run);
    let measured = shape(&h).expect("stored with its measures");
    let projects = &mut h.state_mut().projects;
    let run = projects.file.as_mut().unwrap().runs.iter_mut().find(|r| r.number == number).unwrap();
    let report = std::sync::Arc::make_mut(run).result.report.as_mut().unwrap();
    (report.shape, report.shape_measured, report.fairness) = (None, false, None);
    projects.touch();
    h.state_mut().start_measuring();
    h.state_mut().delete_mix(number);
    crate::test_support::wait_measured(&mut h);
    h.state_mut().mix_undo();
    assert!(h.state().projects.run(number).is_some() && shape(&h).is_none(), "back as it was deleted");
    crate::test_support::wait_measured(&mut h);
    assert_eq!(shape(&h), Some(measured));
}

/// Whether a label says `text`, as the values of a row do.
fn says(h: &Harness<'static, App>, text: &str) -> bool {
    h.query_all_by_role(Role::Label).any(|n| n.accesskit_node().value().as_deref() == Some(text))
}

/// The list of the mixes says what each is made of, where it is thickest
/// and most cambered, and its leading-edge radius; the name of an airfoil
/// mixed says the same of its fit on hover.
#[test]
fn the_list_says_what_each_mix_is_and_measures() {
    use spline_airfoil_designer::bspline_varpro::airfoil::{leading_edge_radius, thickness_and_camber};
    use spline_airfoil_designer::formatting::number;
    let (mut h, keys) = three_airfoils();
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    let list = |h: &Harness<'static, App>| texts_in(h, h.state().regions.log.unwrap()).into_iter().map(|(t, _)| t).collect::<Vec<_>>();
    let empty = list(&h);
    assert!(["New mix", "No airfoils chosen"].iter().all(|t| empty.iter().any(|said| said == t)), "the draft: {empty:?}");
    for key in &keys[..2] {
        assert!(h.state_mut().choose_airfoil(*key));
    }
    let shape = crate::mix::Shape::of_run(h.state().projects.run(h.state().mix_fit(0).unwrap()).unwrap());
    assert_eq!(shape.unwrap().lines().len(), 5);
    // Three mixes: the newest first.
    for (k, weight) in [0.2, 0.45, 0.7].into_iter().enumerate() {
        if k > 0 {
            another(&mut h, &keys[..2]);
        }
        assert!(h.state_mut().set_mix_weight(0, weight));
        stored(&mut h);
    }
    h.run_steps(6);
    let percent = |v: f64| format!("{}%", number(100.0 * v, ".1f"));
    let said = list(&h);
    let numbers: Vec<u32> = h.state().projects.runs().iter().filter(|r| r.is_mix()).map(|r| r.number).collect();
    assert_eq!(numbers.len(), 3);
    assert_eq!(listed_mixes(&h), numbers.iter().rev().copied().collect::<Vec<_>>(), "the newest first");
    assert!(numbers.iter().all(|n| said.contains(&n.to_string())), "{said:?}");
    assert!(said.iter().any(|t| t == "3 mixes"), "{said:?}");
    for number_of in &numbers {
        let run = h.state().projects.run(*number_of).unwrap().clone();
        let curves = spline_airfoil_designer::mixing::as_it_lies(&run);
        let shape = thickness_and_camber(&curves).unwrap();
        let weight = run.sources().unwrap()[0].weight;
        let made = format!("naca2412 {weight:.3}, naca0012 {:.3}", 1.0 - weight);
        for text in [made, percent(shape.max_thickness), percent(shape.max_thickness_x), percent(shape.max_camber), number(leading_edge_radius(&curves), ".4f")] {
            assert!(said.contains(&text), "{text}: {said:?}");
        }
    }
    assert_eq!(crate::mixing::radius_text(0.0, ".4f"), "sharp");
    // A camber of 0 has no place, in the Mix group and the report either.
    assert_eq!(crate::mixing::share_at_chord(0.02, 0.4, 3), "2.000% at 40.0% chord");
    assert_eq!(crate::mixing::share_at_chord(0.0, 0.5, 1), "0.0%");
    shot(&mut h, "mixing_list_of_three");
}

/// A click on a mix in the list opens it to be adjusted, selected in the
/// list; the one before stays as it was changed last, and a click on the
/// one open already does nothing.
#[test]
fn a_click_on_a_mix_in_the_list_opens_it() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    let (first, _) = stored(&mut h);
    let second = another(&mut h, &keys[..2]);
    let click = |h: &mut Harness<'static, App>, n: u32| click_row(h, MixRow::Stored(n), egui::PointerButton::Primary, egui::Modifiers::NONE);
    click(&mut h, first);
    assert_eq!(stored(&mut h).0, first);
    assert!((h.state().mix_weights()[0].2 - 1.0 / 3.0).abs() < 1e-9);
    assert!(h.state().status.starts_with(&format!("Adjusting mix {first}")), "{}", h.state().status);
    assert!(h.state_mut().set_mix_weight(0, 0.8));
    h.run_steps(2);
    let undo = h.state().mix.undo_text();
    click(&mut h, first);
    assert_eq!((stored(&mut h).0, h.state().mix.undo_text()), (first, undo));
    click(&mut h, second);
    assert_eq!(stored(&mut h).0, second);
    assert_eq!(h.state().projects.run(first).unwrap().sources().unwrap()[0].weight, 0.8, "the change stays");
    click(&mut h, first);
    assert!((h.state().mix_weights()[0].2 - 0.8).abs() < 1e-9);
    // A right-click: Show in project.
    row_menu(&mut h, second, "Show in project");
    assert_eq!((h.state().mode, h.state().shown_run()), (Mode::Fitting, Some(second)));
}

/// The list has the log's table: a click on a head sorts by its column, and
/// the filter field, reached by Ctrl+F, leaves the mixes that match, a
/// comparison by the max thickness; the draft and the sheet stay. Another
/// mix opened that the filters hide clears them.
#[test]
fn the_list_sorts_and_filters() {
    let (mut h, [first, second, third]) = three_mixes();
    assert_eq!(listed_mixes(&h), [third, second, first]);
    let head = |h: &Harness<'static, App>, column: usize| h.state().mix_view.grid.sections.iter().find(|s| s.0 == column).expect("its head").1;
    let click_head = |h: &mut Harness<'static, App>, column: usize| {
        let at = head(h, column);
        click_at(h, at.left() + 12.0, at.center().y);
        h.run_steps(2);
    };
    const CAMBER: usize = THICKNESS_COLUMN + 2;
    click_head(&mut h, CAMBER);
    assert_eq!(h.state().mix_view.grid.sort, (CAMBER, true));
    assert_eq!(listed_mixes(&h), [first, second, third], "the least cambered first");
    click_head(&mut h, CAMBER);
    assert_eq!(listed_mixes(&h), [third, second, first]);
    assert_eq!(h.state().explorer.grid.sort, (RUN_COLUMN, true), "the log's is its own");
    // Numbers as the percent they show: a condition on the camber.
    h.state_mut().mix_view.grid.filters.said.insert(CAMBER, ">0.5".into());
    h.state_mut().mix_view.grid.filters.excluded.insert(CAMBER, Default::default());
    h.run_steps(2);
    assert_eq!(listed_mixes(&h), [third, second]);
    assert!(h.query_by_label("2 of 3 mixes").is_some() && h.query_by_label("Max camber > 0.5").is_some(), "its token");
    h.state_mut().mix_view.grid.filters.clear();
    // Typed: the keys go to the field and back to the list.
    key(&mut h, egui::Key::F, egui::Modifiers::COMMAND);
    h.run_steps(1);
    h.input_mut().events.push(egui::Event::Text("0.45".into()));
    h.run_steps(3);
    assert_eq!(listed_mixes(&h), [second], "what it is mixed of");
    shot(&mut h, "mixing_list_filtered");
    h.input_mut().events.push(egui::Event::Text(" >99".into()));
    h.run_steps(1);
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.query_by_label("Max thickness > 99").is_some(), "the comparison is a token");
    assert!(listed(&h).is_empty() && h.query_by_label("No mix matches these filters.").is_some());
    assert_eq!(stored(&mut h).0, third, "the sheet keeps its mix");
    assert!(h.get_by_role_and_label(Role::Button, "Delete mix").accesskit_node().is_disabled(), "none listed is selected");
    shot(&mut h, "mixing_list_no_match");
    // Another mix: it shows.
    h.state_mut().duplicate_mix(first);
    h.run_steps(3);
    let (copy, _) = stored(&mut h);
    assert!(!h.state().mix_view.grid.filters.is_set());
    assert_eq!(selected(&h), [MixRow::Stored(copy)]);
    assert!(listed_mixes(&h).contains(&copy));
}

/// The list's columns hide and move as the log's, kept between sessions
/// under its own name; the run always shows.
#[test]
fn the_list_s_columns_are_kept() {
    let (mut h, _) = three_mixes();
    let app = h.state_mut();
    app.mix_view.grid.set_hidden(&mut app.store, THICKNESS_COLUMN, true);
    app.mix_view.grid.set_hidden(&mut app.store, RUN_COLUMN, true);
    h.run_steps(2);
    let shown = h.state().mix_view.grid.shown_columns();
    assert_eq!(shown.0, [RUN_COLUMN, AIRFOIL_COLUMN]);
    assert!(!shown.1.contains(&THICKNESS_COLUMN));
    assert!(h.state().explorer.grid.hidden.is_empty(), "the log's are its own");
    // Airfoils dragged before the first of the others.
    let at = |h: &Harness<'static, App>, column: usize| h.state().mix_view.grid.sections.iter().find(|s| s.0 == column).unwrap().1.center();
    let (from, to) = (at(&h, MADE_COLUMN), at(&h, shown.1[0]));
    drag(&mut h, from, to);
    assert_eq!(h.state().mix_view.grid.shown_columns().1[0], MADE_COLUMN);
    let kept = crate::grid::Grid::<MixRow>::kept(&MIXES, &h.state().store);
    assert_eq!(kept.shown_columns(), h.state().mix_view.grid.shown_columns());
    shot(&mut h, "mixing_list_columns");
    let app = h.state_mut();
    app.mix_view.grid.reset_order(&mut app.store);
    assert_eq!(h.state().mix_view.grid.order, (MIXES.order)());
}

/// The corner of the list's Columns view has the menu of the log's, which
/// sorts by the mixes' numbers. Review finding 111.
#[test]
fn the_corner_of_the_list_sorts_by_number() {
    let (mut h, [first, second, third]) = three_mixes();
    key(&mut h, egui::Key::P, egui::Modifiers::NONE);
    h.state_mut().mix_view.grid.sort = (MADE_COLUMN, true);
    h.run_steps(3);
    let corner = h.state().mix_view.grid.table_rect.min + egui::vec2(3.0, 3.0);
    crate::test_support::right_click_at(&mut h, corner);
    h.get_by_label("Sort by number").click();
    h.run_steps(3);
    assert_eq!(h.state().mix_view.list.as_ref().unwrap().order, [first, second, third].map(MixRow::Stored));
}

/// P pivots the list as it does the log: a column a mix, its sheet's mix
/// the same, the airfoils it is made of a line each. Left and Right and a
/// click open a mix, Only differences leaves the rows that differ, R and
/// the Runs menu bring the rows back, and the log's view is its own.
#[test]
fn the_list_pivots_to_a_column_a_mix() {
    let (mut h, [first, second, third]) = three_mixes();
    key(&mut h, egui::Key::P, egui::Modifiers::NONE);
    h.run_steps(3);
    let kept = |h: &Harness<'static, App>| h.state().store.bool("mixes/columns_view", false);
    assert!(h.state().mix_view.grid.columns_view && kept(&h) && !h.state().explorer.grid.columns_view);
    assert!(crate::grid::Grid::<MixRow>::kept(&MIXES, &h.state().store).columns_view);
    shot(&mut h, "mixing_list_pivoted");
    let table = h.state().mix_view.grid.table_rect;
    let names = h.state().mix_view.grid.names.x;
    let heads = egui::Rect::from_min_size(table.min + egui::vec2(names, 0.0), egui::vec2(table.width() - names, crate::grid::HEAD));
    let mut numbers = texts_in(&h, heads);
    numbers.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
    assert_eq!(numbers.iter().map(|t| t.0.clone()).collect::<Vec<_>>(), [third, second, first].map(|n| n.to_string()));
    // What each is made of: an airfoil a line, the weights under each other.
    let column = |h: &Harness<'static, App>, k: usize| {
        let mut heads = texts_in(h, heads);
        heads.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
        heads[k].1.center()
    };
    let made = h.state().mix_view.grid.sections.iter().find(|s| s.0 == MADE_COLUMN).unwrap().1;
    let cells = egui::Rect::from_min_max(egui::pos2(table.left() + names, made.top()), egui::pos2(table.right(), made.bottom()));
    let parts = texts_in(&h, cells);
    let of_first: Vec<_> = parts.iter().filter(|t| (t.1.center().x - column(&h, 2).x).abs() < 40.0).collect();
    assert_eq!(of_first.iter().map(|t| t.0.as_str()).collect::<Vec<_>>(), ["naca2412 0.200", "naca0012 0.800"]);
    assert!((of_first[0].1.right() - of_first[1].1.right()).abs() < 1.0 && of_first[0].1.bottom() <= of_first[1].1.top() + 1.0, "{of_first:?}");
    // The keys go along the mixes, and open them.
    let at = column(&h, 2);
    press_at(&mut h, at, egui::PointerButton::Primary);
    assert_eq!((stored(&mut h).0, selected(&h)), (first, vec![MixRow::Stored(first)]), "a click on its head");
    key(&mut h, egui::Key::ArrowLeft, egui::Modifiers::NONE);
    h.run_steps(3);
    assert_eq!(stored(&mut h).0, second);
    key(&mut h, egui::Key::ArrowDown, egui::Modifiers::NONE);
    h.run_steps(3);
    assert_eq!(stored(&mut h).0, second, "Down is no move there");
    key(&mut h, egui::Key::Home, egui::Modifiers::NONE);
    h.run_steps(3);
    assert_eq!(stored(&mut h).0, third);
    // A right-click on a column has the row's menu.
    let at = egui::pos2(column(&h, 1).x, made.center().y);
    press_at(&mut h, at, egui::PointerButton::Secondary);
    assert!(h.query_all_by_role_and_label(Role::Button, "Delete mix").count() == 2 && h.query_by_label("Duplicate mix").is_some());
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(2);
    // Only differences: the rows that say the same for all are gone.
    let rows = |h: &Harness<'static, App>| h.state().mix_view.grid.sections.iter().map(|s| s.0).collect::<Vec<_>>();
    let all = rows(&h);
    h.get_by_label("Only differences").click();
    h.run_steps(3);
    let differs = h.state().mix_view.list.as_ref().unwrap().differs.clone();
    assert!(h.state().store.bool("mixes/only_differences", false) && !h.state().explorer.grid.only_differences);
    assert_eq!(rows(&h), all.iter().copied().filter(|&c| differs[c]).collect::<Vec<_>>());
    assert!(rows(&h).contains(&MADE_COLUMN));
    // One stored mix listed has no other to differ from.
    h.state_mut().mix_view.grid.filters.excluded.insert(RUN_COLUMN, [second, third].map(|n| n.to_string()).into());
    h.run_steps(3);
    assert_eq!(rows(&h), all);
    h.state_mut().mix_view.grid.filters.clear();
    h.run_steps(3);
    // A new mix is a column before the others.
    h.state_mut().new_mix();
    h.run_steps(3);
    assert_eq!(listed(&h)[0], MixRow::Draft);
    assert!(h.query_all_by_label("Draft").count() > 0);
    shot(&mut h, "mixing_list_pivoted_draft");
    // The Runs menu has the views, but the Chart, which is the runs'.
    h.get_by_label("Runs").click();
    h.run_steps(3);
    assert!(h.get_by_role_and_label(Role::Button, "Chart").accesskit_node().is_disabled());

    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(2);
    key(&mut h, egui::Key::R, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(!h.state().mix_view.grid.columns_view && !kept(&h));
    // Hidden, the list comes back with the key that asks for a view of it.
    h.state_mut().set_explorer_visible(false);
    h.run_steps(2);
    key(&mut h, egui::Key::P, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().explorer_visible && h.state().mix_view.grid.columns_view);
}

/// The view scrolled down as columns leaves the rows where they were: each
/// view keeps its own place.
#[test]
fn each_view_of_the_list_keeps_its_place() {
    let (mut h, [first, ..]) = three_mixes();
    // More rows than the list has room for.
    for _ in 0..12 {
        h.state_mut().duplicate_mix(first);
        h.run_steps(1);
    }
    h.set_size(egui::vec2(900.0, 560.0));
    h.run_steps(3);
    let place = |h: &Harness<'static, App>| (h.state().mix_view.grid.scrolled, h.state().mix_view.grid.scrolled_across);
    // The rows a little down and across.
    h.state_mut().mix_view.grid.scroll_to = [Some(40.0), Some(10.0)];
    h.run_steps(3);
    let rows = place(&h);
    assert_eq!(rows, (10.0, 40.0));
    key(&mut h, egui::Key::P, egui::Modifiers::NONE);
    h.run_steps(3);
    h.state_mut().mix_view.grid.scroll_to[1] = Some(1000.0);
    h.run_steps(3);
    let columns = place(&h);
    assert!(columns.1 > 0.0 && columns != rows, "the rows of the pivoted list scroll down: {columns:?}");
    shot(&mut h, "mixing_list_pivoted_small");
    for (view, at) in [("the rows", rows), ("the columns", columns)] {
        key(&mut h, egui::Key::P, egui::Modifiers::NONE);
        h.run_steps(3);
        assert_eq!(place(&h), at, "{view}");
    }
}

/// Ctrl and Shift select several mixes, the sheet keeping its own; Ctrl+C
/// copies them under the heads, and Delete deletes them all as one step,
/// which Undo takes back. The mix on the sheet gone with them, the one
/// under it as the list is sorted is opened.
#[test]
fn several_mixes_are_copied_and_deleted() {
    let (mut h, [first, second, third]) = three_mixes();
    let before = h.state().projects.file.clone().unwrap();
    let ctrl = egui::Modifiers::COMMAND;
    let primary = egui::PointerButton::Primary;
    click_row(&mut h, MixRow::Stored(first), primary, ctrl);
    assert_eq!((selected(&h), stored(&mut h).0), (vec![MixRow::Stored(first), MixRow::Stored(third)], third));
    assert!(h.query_by_label("3 mixes").is_some() && h.query_by_label(", 2 selected").is_some());
    shot(&mut h, "mixing_list_several");
    h.input_mut().events.push(egui::Event::Copy);
    h.run_steps(1);
    let text = h.output().platform_output.commands.iter().find_map(|c| if let egui::OutputCommand::CopyText(t) = c { Some(t.clone()) } else { None }).expect("copied");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "Number\tMix\tMax thickness\tThickness position\tMax camber\tCamber position\tLeading-edge radius\tAirfoils");
    assert!(lines.len() == 3 && lines[1].starts_with(&format!("{third}\t")) && lines[2].ends_with("naca2412 0.200, naca0012 0.800"), "{lines:?}");
    assert_eq!(h.state().status, "Copied 2 mixes");
    // The row menu of one of them is for both.
    click_row(&mut h, MixRow::Stored(first), egui::PointerButton::Secondary, egui::Modifiers::NONE);
    assert!(h.query_by_role_and_label(Role::Button, "Delete 2 mixes").is_some());
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(2);
    key(&mut h, egui::Key::Delete, egui::Modifiers::NONE);
    h.run_steps(3);
    assert_eq!(mixes(&h), [second]);
    assert_eq!((stored(&mut h).0, selected(&h)), (second, vec![MixRow::Stored(second)]));
    assert_eq!(h.state().status, "Deleted 2 mixes. Undo (Ctrl+Z) brings them back");
    assert_eq!(h.state().mix.undo_text(), "&Undo delete 2 mixes");
    undo_key(&mut h, true);
    assert_eq!(h.state().status, "Restored 2 mixes");
    assert_eq!(h.state().projects.file.as_ref().unwrap().runs, before.runs);
    assert_eq!(h.state().projects.file.as_ref().unwrap().airfoils, before.airfoils);
    assert_eq!(stored(&mut h).0, third);
    undo_key(&mut h, false);
    assert_eq!(mixes(&h), [second]);
    undo_key(&mut h, true);
    // A range by Shift, and all by Ctrl+A.
    h.run_steps(2);
    click_row(&mut h, MixRow::Stored(second), primary, egui::Modifiers::SHIFT);
    assert_eq!(selected(&h), [MixRow::Stored(second), MixRow::Stored(third)]);
    key(&mut h, egui::Key::A, ctrl);
    assert_eq!(selected(&h).len(), 3);
    h.get_by_role_and_label(Role::Button, "Delete mix").click();
    h.run_steps(3);
    assert!(mixes(&h).is_empty() && h.state().mix.is_empty());
    undo_key(&mut h, true);
    assert_eq!(mixes(&h), [third, second, first]);
    // Sorted the other way, the next is the one under it there.
    h.state_mut().mix_view.grid.sort = (RUN_COLUMN, true);
    h.state_mut().adjust_mix(second);
    h.run_steps(3);
    key(&mut h, egui::Key::Delete, egui::Modifiers::NONE);
    h.run_steps(3);
    assert_eq!(stored(&mut h).0, third);
}

/// The list has the keys: Up and Down open the next mix, one step of the
/// history however many are looked through; with Shift they select, with
/// Ctrl they move without selecting, and Enter opens the current mix.
#[test]
fn the_keys_walk_the_list() {
    let (mut h, [first, second, third]) = three_mixes();
    let press = |h: &mut Harness<'static, App>, k: egui::Key, m: egui::Modifiers| {
        key(h, k, m);
        h.run_steps(2);
    };
    let none = egui::Modifiers::NONE;
    let undo = h.state().mix.undo_text();
    press(&mut h, egui::Key::ArrowDown, none);
    assert_eq!((stored(&mut h).0, selected(&h)), (second, vec![MixRow::Stored(second)]));
    press(&mut h, egui::Key::ArrowDown, none);
    assert_eq!(stored(&mut h).0, first);
    press(&mut h, egui::Key::ArrowDown, none);
    assert_eq!(stored(&mut h).0, first, "the last");
    assert_eq!(h.state().mix.undo_text(), format!("&Undo adjust mix {first}"));
    undo_key(&mut h, true);
    assert_eq!((stored(&mut h).0, h.state().mix.undo_text()), (third, undo), "one step");
    press(&mut h, egui::Key::ArrowDown, egui::Modifiers::SHIFT);
    assert_eq!((selected(&h), stored(&mut h).0), (vec![MixRow::Stored(second), MixRow::Stored(third)], third));
    press(&mut h, egui::Key::ArrowDown, egui::Modifiers::COMMAND);
    assert_eq!(selected(&h).len(), 2, "moved without selecting");
    press(&mut h, egui::Key::Enter, none);
    assert_eq!((stored(&mut h).0, selected(&h)), (first, vec![MixRow::Stored(first)]));
}

/// In Mixing, Edit's and Runs' items for rows are the list's: they copy and
/// delete the selected mixes, filter them and hide their columns, and what
/// only the log has is not available.
#[test]
fn the_menus_are_the_list_s_in_mixing() {
    let (mut h, [first, second, _]) = three_mixes();
    choose_item(&mut h, "Edit", "Delete selected mixes");
    assert_eq!(mixes(&h), [second, first]);
    choose_item(&mut h, "Runs", "Invert filter");
    assert!(h.state().mix_view.grid.filters.invert && !h.state().explorer.grid.filters.invert);
    choose_item(&mut h, "Runs", "Clear all filters");
    assert!(!h.state().mix_view.grid.filters.is_set());
    h.state_mut().set_explorer_visible(false);
    choose_item(&mut h, "Runs", "Filter mixes");
    h.run_steps(3);
    assert!(h.state().explorer_visible);
    assert_eq!(h.state().mix_view.grid.filter_id, h.ctx.memory(|m| m.focused()));
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.get_by_label("Runs").click();
    h.run_steps(3);
    assert!(h.get_by_role_and_label(Role::Button, "Chart").accesskit_node().is_disabled(), "the log's alone");
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(2);
    choose_item(&mut h, "Runs", "Columns");
    assert!(h.state().mix_view.grid.columns_view && !h.state().explorer.grid.columns_view);
    choose_item(&mut h, "Runs", "Only differences");
    assert!(h.state().mix_view.grid.only_differences && !h.state().explorer.grid.only_differences);
    choose_item(&mut h, "Runs", "Rows");
    assert!(!h.state().mix_view.grid.columns_view);
}

/// The heads stand on one line each where the list has the room for all its
/// columns so, else on up to two; columns that still do not fit are
/// scrolled to.
#[test]
fn a_narrow_list_scrolls_across() {
    let (mut h, _) = three_mixes();
    let wide = h.state().mix_view.grid.shown_columns();
    // (The heads are not in the mix column, whose facts say Max thickness.)
    let heads = |h: &Harness<'static, App>| {
        let table = h.state().mix_view.grid.table_rect;
        let painted = texts_in(h, egui::Rect::from_min_size(table.min, egui::vec2(table.width(), crate::grid::HEAD)));
        painted.into_iter().map(|t| t.0).collect::<Vec<_>>()
    };
    let (one, two) = (["Max thickness", "Leading-edge radius"], ["thickness", "Leading-edge"]);
    assert!(one.iter().all(|t| heads(&h).iter().any(|x| x == t)), "{:?}", heads(&h));
    shot(&mut h, "mixing_heads_one_line");
    h.set_size(egui::vec2(1150.0, 900.0));
    h.run_steps(4);
    assert!(two.iter().all(|t| heads(&h).iter().any(|x| x == t)), "{:?}", heads(&h));
    shot(&mut h, "mixing_heads_two_lines");
    h.set_size(egui::vec2(760.0, 700.0));
    h.run_steps(4);
    assert_eq!(h.state().mix_view.grid.shown_columns(), wide, "no column goes");
    let last = |h: &Harness<'static, App>| h.state().mix_view.grid.sections.iter().find(|s| s.0 == MADE_COLUMN).map(|s| s.1);
    let table = h.state().mix_view.grid.table_rect;
    assert!(last(&h).is_none_or(|r| r.right() > table.right()), "past the edge");
    h.state_mut().mix_view.grid.scroll_across_to(1e4);
    h.run_steps(3);
    shot(&mut h, "mixing_list_narrow");
    assert!(last(&h).is_some_and(|r| r.right() <= table.right() + 0.5), "{:?} {} {table:?}", last(&h), h.state().mix_view.grid.scrolled_across);
    // A little wider, the list stays at its end with no empty frame.
    h.set_size(egui::vec2(860.0, 700.0));
    h.run_steps(1);
    let table = h.state().mix_view.grid.table_rect;
    assert!(last(&h).is_some_and(|r| (r.right() - table.right()).abs() < 1.0), "{:?} {table:?}", last(&h));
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
/// fits C3, of G3 fits the shared point (G0), and then a notice names the
/// fits to fit again with C3, or mixes the ones fitted so already. Fits made
/// since the mix was stored change nothing of it by themselves. The largest tangent angle and
/// Δκ say the same: 0 where the mix joins to rounding, else the jump.
#[test]
fn the_column_says_the_mix_s_continuity() {
    let mut h = three_mixed();
    let continuity = |h: &mut Harness<'static, App>| h.state_mut().current_mix().unwrap().unwrap().facts.continuity.clone();
    assert_eq!(continuity(&mut h), [Junction::C3]);
    assert!(says(&h, "Per junction") && says(&h, "C3"));
    assert!(h.query_by_label_contains("not joined with C3").is_none());
    let jumps = |h: &mut Harness<'static, App>| {
        let mix = h.state_mut().current_mix().unwrap().unwrap();
        let raw = spline_airfoil_designer::bspline_varpro::diagnostics::junctions(&mix.fit.curves())[0];
        ((raw.tangent_angle.to_degrees(), raw.curvature_jump), (mix.facts.tangent_angle.unwrap(), mix.facts.curvature_jump.unwrap()))
    };
    let (raw, shown) = jumps(&mut h);
    assert_eq!(shown, (0.0, 0.0), "{raw:?}");
    assert!(says(&h, "Largest tangent angle") && says(&h, "0°") && says(&h, "Largest Δκ") && says(&h, "0"));
    shot(&mut h, "mixing_c3");
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().settings.continuity.geometric = true;
    h.run_steps(2);
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    let (number, _) = stored(&mut h);
    for &key in &keys {
        h.state_mut().switch_airfoil(key);
        h.state_mut().on_fit();
        finish(&mut h);
    }
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    assert_eq!(continuity(&mut h), [Junction::C3], "the mix as it was");
    assert_eq!(stored(&mut h).0, number);
    let c3 = h.state().mix_group().unwrap();
    let g3 = spline_airfoil_designer::mixing::MixGroup { continuity: Some(Junction::G3), ..c3 };
    let newest = newest_mixable(&h);
    h.state_mut().set_mix_runs(&newest);
    h.run_steps(3);
    assert_eq!(h.state().mix_group(), Some(g3), "the group of the fits mixed");
    assert_eq!(continuity(&mut h), [Junction::G0]);
    assert!(says(&h, "G0"));
    let (raw, shown) = jumps(&mut h);
    assert!(shown.0 == raw.0 && shown.0 > 0.0 && shown.1 > 0.0, "{raw:?} {shown:?}");
    let text = |v: f64| spline_airfoil_designer::formatting::number(v, ".2e");
    assert!(says(&h, &(text(shown.0) + "°")) && says(&h, &text(shown.1)));
    assert!(h.query_by_label_contains("3 fits are not joined with C3").is_some());
    shot(&mut h, "mixing_rough");
    h.get_by_role_and_label(Role::Button, "Mix their smooth fits").click();
    h.run_steps(3);
    assert_eq!(continuity(&mut h), [Junction::C3]);
    assert!(h.query_by_label_contains("not joined with C3").is_none());
    assert_eq!(h.state().mix_group(), Some(c3), "in their group again");
    assert_eq!(stored(&mut h).0, number);
}

/// Puts the points of the second airfoil mixed, naca0012, off unit chord:
/// its key.
fn off_unit_chord(h: &mut Harness<'static, App>) -> AirfoilKey {
    let key = h.state().mix.chosen[1].airfoil;
    let app = h.state_mut();
    let file = app.projects.file.as_mut().unwrap();
    let airfoil = file.airfoils.iter_mut().find(|a| a.key == key).unwrap();
    for p in &mut std::sync::Arc::make_mut(airfoil).outline.coordinates {
        *p *= 250.0;
    }
    app.projects.stamp += 1;
    h.run_steps(3);
    key
}

/// An airfoil whose points lie off unit chord, not aligned either, has an
/// alert mark after its name, and a line by the rows counts it: the mix
/// takes it as it lies.
#[test]
fn an_airfoil_off_unit_chord_is_marked() {
    let mut h = three_mixed();
    assert!(h.query_by_label("Align naca0012").is_none() && h.query_by_label_contains("not aligned").is_none());
    assert!(h.state_mut().current_mix().unwrap().unwrap().off_chord.iter().all(|off| !off));
    off_unit_chord(&mut h);
    assert_eq!(h.state_mut().current_mix().unwrap().unwrap().off_chord, [false, true, false]);
    assert!(h.query_by_label("1 not aligned").is_some());
    shot(&mut h, "mixing_off_chord");
    let marks = rects_of(&h, "Align naca0012");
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
        assert_eq!((app.mode, app.mix.entry.map(|e| e.run)), (Mode::Mixing, Some(number)));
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
    click_row(&mut h, MixRow::Stored(number), egui::PointerButton::Primary, egui::Modifiers::NONE);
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

/// [`three_mixed`], saved in `dir` as library.asfproj: nothing is unsaved.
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
        Some(crate::dialogs::Dialog::Confirm(c)) => Some((c.message.clone(), c.accept.label.clone())),
        None => None,
        _ => panic!("another dialog"),
    }
}

/// The project as its file holds it.
fn in_file(path: &std::path::Path) -> spline_airfoil_designer::project::ProjectFile {
    spline_airfoil_designer::project::v3::project_of(std::fs::read(path).unwrap()).unwrap()
}

/// A mix is of the project like everything in it: saved with it, nothing
/// is asked; changed since, a name still typed too, the ordinary question
/// is, and Save writes the mix as it is.
#[test]
fn a_mix_is_saved_with_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let (mut h, path) = three_mixed_saved(dir.path());
    let (number, _) = stored(&mut h);
    assert!(in_file(&path).run(number).is_some_and(|r| r.is_mix()));
    assert!(!h.state().has_unsaved() && h.state_mut().confirm_close());
    let asked = "Save the changes to library.asfproj? Changes that are not saved are lost.";
    assert!(h.state_mut().set_mix_weight(0, 0.6));
    for mode in [Mode::Mixing, Mode::Fitting] {
        h.state_mut().set_mode(mode);
        h.run_steps(2);
        assert!(!h.state_mut().confirm_close());
        assert_eq!(question(&h), Some((asked.into(), "Save library.asfproj".into())));
        h.run_steps(3);
        h.get_by_label("Cancel").click();
        h.run_steps(3);
        assert_eq!(h.state().status, "Close cancelled");
    }
    // A name being typed is asked about, and saved as far as it is.
    h.state_mut().on_save_project();
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, "Name").click();
    h.run_steps(2);
    h.input_mut().events.push(egui::Event::Text("Wing root".into()));
    h.run_steps(2);
    assert!(!h.state().projects.modified && h.state().has_unsaved());
    h.state_mut().on_close_project();
    h.run_steps(3);
    answer(&mut h, "Save library.asfproj");
    assert_eq!(h.state().status, "Closed library.asfproj");
    assert!(h.state().projects.file.is_none() && h.state().mix.is_empty());
    let saved = in_file(&path);
    let run = saved.run(number).unwrap();
    assert_eq!(run.sources().unwrap()[0].weight, 0.6);
    assert_eq!(saved.airfoil(run.airfoil).unwrap().outline.display_name(), "Wing root");
}

/// Don't save lets the changes of the mix go with the project: the same
/// file opened again has airfoils and runs of the same numbers, and the
/// mix on the sheet is not taken for one of them.
#[test]
fn dont_save_lets_the_mix_go() {
    let dir = tempfile::tempdir().unwrap();
    let (mut h, path) = three_mixed_saved(dir.path());
    let before = std::fs::read(&path).unwrap();
    assert!(h.state_mut().set_mix_weight(0, 0.6));
    h.state_mut().on_close_project();
    h.run_steps(3);
    assert!(question(&h).is_some());
    answer(&mut h, "Don't save");
    assert!(h.state().projects.file.is_none() && h.state().mix.is_empty());
    assert!(h.state_mut().open_project(&path));
    h.run_steps(3);
    assert!(h.state().dialog.is_none() && h.state().projects.file.is_some());
    assert!(h.state().mix.is_empty() && !h.state().mix.can_undo());
    assert!(!h.state().has_unsaved());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(mixes(&h).len(), 1);
}

/// A mix that cannot be stored says why, is not tried again each frame, and
/// its changes stay on the sheet, with the button that stores them.
#[test]
fn a_mix_that_cannot_be_stored_says_why() {
    let (mut h, keys) = three_airfoils();
    h.state_mut().set_mode(Mode::Mixing);
    h.state_mut().choose_airfoil(keys[0]);
    // No run number left to give.
    let next = std::mem::replace(&mut h.state_mut().projects.file.as_mut().unwrap().next_run, u32::MAX);
    h.state_mut().choose_airfoil(keys[1]);
    assert!(h.state().status.starts_with("The mix was not added: "), "{}", h.state().status);
    h.state_mut().set_status("");
    h.run_steps(3);
    assert_eq!(h.state().status, "", "said once");
    assert!(h.state().mix.entry.is_none() && h.state().mix.chosen.len() == 2);
    h.state_mut().projects.file.as_mut().unwrap().next_run = next;
    h.get_by_role_and_label(Role::Button, "Add to project").click();
    stored(&mut h);
}

/// What waited for a save the browser finishes later goes on only where the
/// mix did not change meanwhile; else the question comes again.
#[test]
fn a_mix_changed_while_the_browser_saves_is_not_saved() {
    let dir = tempfile::tempdir().unwrap();
    let (mut h, path) = three_mixed_saved(dir.path());
    for (number, changed) in [(1, true), (2, false)] {
        crate::ui_tests::browser_save(&mut h, number, Some(Box::new(|app| app.on_close_project())));
        if changed {
            assert!(h.state_mut().set_mix_weight(0, 0.6));
        }
        h.state_mut().save_answered(number, crate::actions::SaveAnswer::Written(path.clone()));
        assert_eq!((h.state().projects.modified, question(&h).is_some()), (changed, changed));
        assert_eq!(h.state().projects.file.is_none(), !changed);
        h.state_mut().dialog = None;
        h.state_mut().projects.modified = false;
    }
}

/// Presses Ctrl+Z (or Ctrl+Y) in the window.
fn undo_key(h: &mut Harness<'static, App>, undo: bool) {
    key(h, if undo { egui::Key::Z } else { egui::Key::Y }, egui::Modifiers::COMMAND);
    h.run_steps(3);
}

/// The numbers of the project's runs and the keys of its airfoils.
fn holds(app: &App) -> (Vec<u32>, Vec<AirfoilKey>) {
    (app.projects.runs().iter().map(|r| r.number).collect(), app.projects.airfoils().iter().map(|a| a.key).collect())
}

/// Ctrl+Z steps the mix in the project back with the one on the sheet, to
/// where it was not there yet, and Ctrl+Y again, under its numbers; the
/// column's line, the selection, what is shown and the modified mark follow.
#[test]
fn undo_takes_the_project_along() {
    let (mut h, keys) = three_airfoils();
    h.state_mut().set_mode(Mode::Mixing);
    let before = holds(h.state());
    for &key in &keys[..2] {
        h.state_mut().choose_airfoil(key);
    }
    let (number, key) = stored(&mut h);
    let of = |h: &Harness<'static, App>| (h.state().projects.airfoil_arc(key).cloned(), h.state().projects.run_arc(number).cloned());
    let (after, first, name) = (holds(h.state()), of(&h), name_of(&h, number));
    assert!(h.state_mut().set_mix_weight(0, 0.8));
    h.state_mut().mix.name = "Second".into();
    let (_, second) = (stored(&mut h), of(&h));
    // The mix run on screen and selected in Fitting.
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().select_run(Row::Run(number));
    h.run_steps(2);
    assert_eq!(h.state().shown_run(), Some(number));
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(2);
    h.state_mut().projects.modified = false;
    undo_key(&mut h, true);
    assert_ne!(name_of(&h, number), "Second");
    undo_key(&mut h, true);
    assert!(of(&h) == first, "{}", h.state().status);
    assert_eq!(stored(&mut h), (number, key));
    assert!(h.state().projects.modified);
    assert_eq!(h.state().mix.undo_text(), "&Undo add naca0012");
    undo_key(&mut h, true);
    let app = h.state();
    assert_eq!(holds(app), before, "{}", app.status);
    assert_eq!(app.status, format!("Took run {number}, {name}, out of the project"));
    assert!(app.projects.selected.is_empty() && app.shown_run() != Some(number));
    assert!(app.projects.current.is_some_and(|c| before.1.contains(&c)), "an airfoil of the project on screen");
    assert!(app.projects.deleted.is_empty(), "no deletion to restore");
    assert_eq!(app.mix.chosen.len(), 1);
    assert_eq!(app.mix.redo_text(), "&Redo add naca0012");
    undo_key(&mut h, false);
    assert_eq!((holds(h.state()), of(&h) == first), (after.clone(), true));
    assert_eq!(h.state().status, format!("Added {name} to the project as run {number}"));
    undo_key(&mut h, false);
    undo_key(&mut h, false);
    assert!(of(&h) == second && !h.state().mix.can_redo());
    assert_eq!(stored(&mut h), (number, key));
    // Taken back and another added: its number is a new one, and there is
    // nothing to do again.
    for _ in 0..3 {
        undo_key(&mut h, true);
    }
    h.state_mut().choose_airfoil(keys[1]);
    let (next, _) = stored(&mut h);
    assert_eq!(next, number + 1);
    assert!(!h.state().mix.can_redo());
    choose_item(&mut h, "Edit", "Undo add naca0012");
    assert_eq!(holds(h.state()), before);
}

/// Undo leaves what was made since where it is: an airfoil with fits of its
/// own, or with deleted ones that can be restored, stays with its mix, and
/// the status line says why; the steps before stay within reach. A mix the
/// user deleted in Fitting is brought back by Restore deleted runs alone,
/// once.
#[test]
fn undo_destroys_nothing_made_since() {
    let (mut h, keys) = three_airfoils();
    h.state_mut().set_mode(Mode::Mixing);
    for &key in &keys[..2] {
        h.state_mut().choose_airfoil(key);
    }
    let (number, key) = stored(&mut h);
    let name = name_of(&h, number);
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
    assert_eq!(h.state().status, format!("Not undone: {name} has other runs now"));
    // The step before it is next; again, there is nothing to put back.
    assert_eq!(h.state().mix.undo_text(), "&Undo add naca2412");
    undo_key(&mut h, false);
    assert_eq!(h.state().status, format!("Not redone: run {number} is in the project already"));
    assert_eq!((holds(h.state()), stored(&mut h).0), (kept.clone(), number));
    // The fit deleted: it can still be restored, so its airfoil stays.
    h.state_mut().projects.selected = [Row::Run(fitted)].into();
    h.state_mut().delete_selected_runs();
    undo_key(&mut h, true);
    assert_eq!(h.state().status, format!("Not undone: Edit > Restore can still bring back runs of {name}"));
    h.state_mut().restore_deleted_runs();
    assert_eq!(holds(h.state()), kept);
    undo_key(&mut h, false);
    // The whole airfoil removed: neither way changes the project, and
    // restoring it brings each back once.
    h.state_mut().projects.selected = [Row::Airfoil(key)].into();
    h.state_mut().remove_selected_airfoils();
    let without = holds(h.state());
    undo_key(&mut h, true);
    assert_eq!(h.state().status, format!("Not undone: run {number} is no longer in the project"));
    undo_key(&mut h, false);
    assert_eq!(h.state().status, format!("Not redone: Edit > Restore can still bring back runs of {name}"));
    assert_eq!(holds(h.state()), without);
    h.state_mut().restore_deleted_runs();
    assert_eq!(holds(h.state()), kept);
}

/// While a fit runs undo goes on, but for a step of the mix whose airfoil is
/// the one fitted: that waits, and the step is not passed. Another project
/// has none of these steps.
#[test]
fn undo_waits_for_the_fit_of_its_airfoil_and_ends_with_the_project() {
    let mut h = three_mixed();
    let (number, key) = stored(&mut h);
    let start = h.state().projects.run(number).unwrap().clone();
    assert!(h.state_mut().set_mix_weight(0, 0.6));
    h.state_mut().on_fit();
    assert!(h.state().fitting() && h.state().projects.current != Some(key));
    h.state_mut().mix_undo();
    assert_eq!(h.state().projects.run(number), Some(&start));
    h.state_mut().mix_redo();
    finish(&mut h);
    h.state_mut().switch_airfoil(key);
    h.state_mut().on_fit();
    let undo = h.state().mix.undo_text();
    let held = h.state().projects.run(number).unwrap().clone();
    h.state_mut().mix_undo();
    assert_eq!((h.state().projects.run(number), h.state().mix.undo_text()), (Some(&held), undo));
    assert_eq!(h.state().status, crate::app::busy());
    finish(&mut h);
    // Saved, closed and opened again: the same numbers, no step of this
    // history.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mixed.splineairfoil");
    h.state_mut().projects.path = Some(path.clone());
    h.state_mut().on_save_project();
    h.run_steps(2);
    h.state_mut().on_close_project();
    assert!(h.state_mut().open_project(&path));
    h.run_steps(3);
    let opened = holds(h.state());
    assert!(opened.0.contains(&number));
    assert!(!h.state().mix.can_undo() && !h.state().mix.can_redo());
    undo_key(&mut h, true);
    assert_eq!(holds(h.state()), opened);
    assert!(!h.state().projects.modified);
}

/// The history keeps 200 steps; what older ones stored is let go, and the
/// steps kept still take the project along.
#[test]
fn a_long_history_lets_its_oldest_stores_go() {
    let mut h = three_mixed();
    let (number, _) = stored(&mut h);
    for k in 0..230 {
        assert!(h.state_mut().set_mix_weight(0, 0.3 + 0.002 * k as f64));
    }
    let mut steps = 0;
    while h.state().mix.can_undo() {
        h.state_mut().mix_undo();
        steps += 1;
        assert!(steps < 1000, "the undo comes to an end");
    }
    assert_eq!(steps, 199);
    let (held, made) = h.state().mix.stores_held();
    assert!(made > 230 && held <= steps, "{held} of {made} stores held for {steps} steps");
    assert_eq!(stored(&mut h).0, number);
    assert!((h.state().mix_weights()[0].2 - 0.36).abs() < 1e-9, "{:?}", h.state().mix_weights());
}

/// The report of a stored mix does not offer to align it where its curve's
/// chord lies off (0, 0) to (1, 0), whether its sources are aligned or not: its
/// points are its own curve's. Where it lies is a fact of its Curve group.
/// It is aligned from the Edit menu as any run is, and reverted from its
/// report; a fit made to its outline is a fit, with the offer and without
/// the facts.
#[test]
fn a_stored_mix_says_where_it_lies_without_an_offer() {
    use crate::align::Scope;
    use spline_airfoil_designer::geometry::Chord;
    use spline_airfoil_designer::project::AlignTo;
    let mut h = three_mixed();
    let lies = |h: &mut Harness<'static, App>| -> Vec<String> {
        let facts = h.state_mut().report_facts("Curve").expect("the Curve group");
        ["Nose", "Chord length", "Chord angle"].iter().filter_map(|l| facts.iter().find(|f| f.0 == *l).map(|f| f.1.clone())).collect()
    };
    let at_unit = ["x 0, y 0", "1", "0°"];
    let sources: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    for to in [Some(AlignTo::Curve), Some(AlignTo::Data), None] {
        h.state_mut().set_mode(Mode::Mixing);
        h.state_mut().align(Scope::All, to);
        h.run_steps(2);
        let number = another(&mut h, &sources);
        let key = h.state().mix.entry.unwrap().airfoil;
        h.state_mut().set_mode(Mode::Fitting);
        // Its airfoil's folder open, so that the log lists the run selected
        // (19.17.3).
        h.state_mut().open_to(Row::Run(number));
        h.state_mut().select_run(Row::Run(number));
        h.run_steps(3);
        let run = h.state().projects.run(number).unwrap().clone();
        assert_eq!((run.airfoil, run.transform), (key, None), "{to:?}");
        // Its own nose is off (0, 0), which a fit would be told of.
        let chord = run.curve_chord().unwrap();
        assert!(crate::report::chord_off(&chord, 1e-12).is_some(), "{to:?}: {chord:?}");
        assert!(chord.leading.norm() < 5e-3 && Chord::of(&h.state().airfoil().unwrap().outline.coordinates).is_some());
        assert_eq!((h.state().notices(), h.state().align_offer()), (vec![], None), "{to:?}");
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
        let on = Chord::of_curves(&app.fit().unwrap().curves()).unwrap();
        assert!(on.leading.norm() < 1e-12 && (on.length() - 1.0).abs() < 1e-12, "{on:?}");
        assert_eq!(app.align_offer(), None);
        assert_eq!(lies(&mut h), at_unit);
        shot(&mut h, "mixing_stored_aligned");
        h.get_by_role_and_label(Role::Button, "Revert").click();
        h.run_steps(3);
        assert_eq!(h.state().projects.run(number).unwrap().transform, None);
        assert_eq!(h.state().align_offer(), None);
        assert_eq!(lies(&mut h), said);
        // A fit of the mix's outline.
        h.state_mut().on_fit();
        finish(&mut h);
        let fitted = h.state().shown().unwrap().clone();
        assert!(fitted.airfoil == key && !fitted.is_mix());
        assert!(h.state().align_offer().is_some());
        assert_eq!(lies(&mut h), Vec::<String>::new());
        // Selected together: the offer is of the run shown.
        for (first, second) in [(number, fitted.number), (fitted.number, number)] {
            h.state_mut().select_run(Row::Run(first));
            h.state_mut().projects.selected.insert(Row::Run(second));
            h.run_steps(3);
            let shown = h.state().shown().unwrap().is_mix();
            assert_eq!(h.state().align_offer().is_some(), !shown);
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
    const SOLVER: [&str; 3] = ["Evaluations", "Time", "Converged"];
    let mut h = three_mixed();
    let (number, key) = stored(&mut h);
    let fit = h.state().projects.runs().iter().find(|r| !r.is_mix()).unwrap().number;
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().explorer.open_airfoils.insert(key);
    // Tall and with Deviation closed, so that the Solver group's chart is
    // in view.
    h.set_size(egui::vec2(1500.0, 1100.0));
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
            h.state_mut().explorer.grid.sort = (column, ascending);
            let rows = shown(h.state());
            assert_eq!(rows.len(), 2, "the mix and the fit of its outline");
            assert!(!rows[0].1[column].0.is_none(), "{name}");
            assert_eq!((rows[1].0, rows[1].1[column].clone()), (Row::Run(number), (Cell::Empty, String::new())), "{name}, {ascending}");
        }
    }
    // A condition is of a value: it leaves the mix out.
    let converged = column_named("Converged").unwrap();
    for (condition, left) in [("=yes", 1), ("=no", 0)] {
        let filters = &mut h.state_mut().explorer.grid.filters;
        filters.excluded.insert(converged, Default::default());
        filters.said.insert(converged, condition.into());
        let rows = shown(h.state());
        assert!(rows.len() == left && rows.iter().all(|(row, _)| *row != Row::Run(number)), "{condition}: {rows:?}");
    }
    h.state_mut().explorer.grid.filters.clear();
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
    run.origin = spline_airfoil_designer::project::Origin::Fit { options: Default::default(), history: vec![] };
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
    let shown_on_curve = crate::i18n::tf("plots-shown-aligned", &[("to", "curve".into())]);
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
        h.state_mut().dialog = Some(Dialog::cad(&h.state().store, 1.0));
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
        // Its airfoil's folder open, so that the log lists the run selected
        // (19.17.3).
        h.state_mut().open_to(Row::Run(run));
        h.state_mut().select_run(Row::Run(run));
        h.state_mut().align(crate::align::Scope::Selected, Some(AlignTo::Curve));
        h.state_mut().store.set_bool("report/open/Junctions", false);
        h.run_steps(3);
        // One text for both where it is true of both.
        assert!(says(&h, &shown_on_curve) && h.query_by_role_and_label(Role::Button, "Revert").is_some());
        assert_eq!(crate::report::NoticeAction::Revert.tooltip(), Some(crate::i18n::s("report-revert-tip")));
        assert!(head(&h, if mix { "1 junction, C3" } else { "1 junction, fitted C3" }));
        if mix {
            shot(&mut h, "mixing_stored_aligned_words");
        }
        h.state_mut().store.set_bool("report/open/Junctions", true);
        h.run_steps(3);
        let block = if mix { "Junction at the nose, C3" } else { "Junction at the nose, fitted C3" };
        assert_eq!(h.state_mut().report_facts("Junctions").unwrap()[0].0, block);
        assert!(h.state().main_plot.drawn.chips[0].2.starts_with(&format!("{block}: gap\u{a0}")), "{}", h.state().main_plot.drawn.chips[0].2);
        let name = h.state().airfoil().unwrap().outline.display_name().to_string();
        let of = if mix { format!("the curve of the mix {name}") } else { format!("the fitted curve of {name}") };
        dialogs(&mut h, &format!("Save {of}, run {run}, as coordinates in a .dat file."), &format!("Export {of}, run {run}, as exact B-splines."));
        {
            let _german = ThreadLocale::new(Locale::De);
            let block = h.state_mut().report_facts("Junctions").unwrap()[0].0.clone();
            assert_eq!(block, if mix { "Übergang an der Nase, C3-stetig" } else { "Übergang an der Nase, C3-stetig angepasst" });
        }
        // The curvature jumps at the junction: a control point beside it
        // moved, the curve measured again.
        let shown = h.state_mut().fit_mut().unwrap();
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
            assert_eq!(h.state().shown_run(), Some(number));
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
    press_right(&mut h, at);
    h.run_steps(2);
    assert_eq!(loads(&h), [false, false, false]);
    assert!(menu_item(&h, "Load settings").is_some(), "one of the three is the menu's");
    crate::ui_tests::key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.get_by_label("Fit").click();
    h.run_steps(3);
    assert_eq!(loads(&h), [false, false, false]);
    assert!(menu_item(&h, "Load settings").is_some(), "one of the three is the menu's");
    crate::ui_tests::key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    // A run that was fitted is compared and loaded as before.
    h.state_mut().select_run(Row::Run(fit));
    h.run_steps(3);
    assert!(says(&h, &format!("Same as run {fit}")));
    let smoothing = h.state().settings.smoothing.value;
    h.state_mut().settings.smoothing.value = 1e-10;
    h.run_steps(2);
    assert!(says(&h, &format!("Differs from run {fit} in smoothing")));
    assert_eq!(h.state().ticked(), ["smoothing"]);
    assert_eq!(loads(&h), [true, true]);
    // So is a fit of the mix's outline.
    h.state_mut().select_run(Row::Run(number));
    h.state_mut().on_fit();
    finish(&mut h);
    let own = h.state().shown().unwrap().clone();
    assert!(own.airfoil == key && !own.is_mix());
    assert!(says(&h, &format!("Same as run {}", own.number)));
    h.state_mut().settings.smoothing.value = smoothing;
    h.run_steps(2);
    assert_eq!(h.state().ticked(), ["smoothing"]);
    h.state_mut().load_settings(Row::Run(own.number));
    assert_eq!(h.state().settings.smoothing.value, 1e-10);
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
        h.state().sweep_series(&run.spline_config, &spline_airfoil_designer::mixing::mix_options(&run.result), &[Axis::ControlPoints], Axis::ControlPoints).len()
    };
    assert_eq!(points(&h), 0);
    // Its outline fitted with these very settings is one.
    h.state_mut().settings.corners = false;
    h.state_mut().on_fit();
    finish(&mut h);
    assert!(!h.state().shown().unwrap().is_mix());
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
pub(crate) fn tooltips_at(h: &mut Harness<'static, App>, at: egui::Pos2) -> Vec<String> {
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
    let found = painted_text_shapes(h).filter(|t| t.galley.text() == text && rect.contains(text_rect(t).left_center())).last();
    found.unwrap_or_else(|| panic!("{text:?} is not painted in {rect:?}")).galley.elided
}

/// A mix's name longer than the Name field or the title is whole on hover,
/// typed or blended (the field's hint, which ends in an ellipsis), the
/// field's explanation under it in a tooltip of its own and the mix's
/// composition under it in the title's one tooltip; one that fits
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
                let column = h.state().sidebar_rect;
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
                let bar = h.state().regions.title;
                let title = rects_of(&h, name).into_iter().map(|r| r / h.ctx.pixels_per_point()).find(|r| bar.contains(r.center())).expect("the title");
                assert!(elided_in(&h, title.expand(0.5), name), "{case}");
                let composition = h.state().mix_composition().join(", ");
                assert_eq!(tooltips_at(&mut h, title.left_center() + egui::vec2(20.0, 0.0)), [format!("{name}\n{composition}")], "{case}");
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
                let bar = h.state().regions.title;
                let title = rects_of(&h, "Wing root").into_iter().map(|r| r / h.ctx.pixels_per_point()).find(|r| bar.contains(r.center())).expect("the title");
                let composition = h.state().mix_composition().join(", ");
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
        // (The log's head of the column is a button.)
        let sentence = h.query_all_by_role(Role::Label).any(|n| n.accesskit_node().value().is_some_and(|v| v.contains("Max deviation ")));
        assert_eq!(!sentence, mix, "the report's sentence");
        let text = copied_report(h);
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
    assert_eq!((channels(&h), &h.state().trace.drawn.messages[..]), (vec![Channel::Deviation], &[crate::i18n::s("plots-trace-mix").to_string()][..]));
    assert_eq!((h.state().trace.drawn.stems, h.state().trace.drawn.bands), (0, 0));
    assert!(h.state().trace.drawn.junctions.is_empty(), "no junction's line through the words");
    shot(&mut h, "mixing_stored_fitting_deviation_only");
    h.state_mut().trace.set(Channel::Curvature, true);
    // A fit of its outline is a fit.
    h.state_mut().on_fit();
    finish(&mut h);
    let fitted = h.state().shown().unwrap().number;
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
        assert_eq!(h.state().trace.drawn.compared.len(), lines, "the curvature's alone");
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
    assert_eq!(h.state().best_run_of(key_of).unwrap().number, number);
    assert_eq!(cell(&mut h, Row::Airfoil(key_of), MAX_DEVIATION_COLUMN), none);
    h.state_mut().on_fit();
    finish(&mut h);
    let fitted = h.state().shown().unwrap().number;
    let stored_at = |h: &Harness<'static, App>, n: u32| h.state().projects.run(n).unwrap().result.report.as_ref().unwrap().max_deviation;
    assert!(stored_at(&h, number) < 1e-12 && stored_at(&h, number) < stored_at(&h, fitted), "its stored value stays as it was");
    assert_eq!(h.state().best_run_of(key_of).unwrap().number, fitted);
    let best = cell(&mut h, Row::Airfoil(key_of), MAX_DEVIATION_COLUMN);
    assert_eq!(best, cell(&mut h, Row::Run(fitted), MAX_DEVIATION_COLUMN));
    assert!(matches!(best.0, Cell::Float(_)));
    for column in [MAX_DEVIATION_COLUMN, RMS_DEVIATION_COLUMN, column_named("Worst point").unwrap()] {
        assert_eq!(cell(&mut h, Row::Run(number), column), none);
        for ascending in [true, false] {
            h.state_mut().explorer.grid.sort = (column, ascending);
            let table = h.state_mut().table();
            assert!(table.places[&Row::Run(number)] > table.places[&Row::Run(fitted)], "{column} {ascending}");
        }
    }
    let shown = |h: &Harness<'static, App>, n: u32| h.state().run_rows().iter().any(|(row, _)| *row == Row::Run(n));
    h.state_mut().explorer.grid.filters.text = "<1".into();
    assert!(!shown(&h, number) && shown(&h, fitted));
    let filters = &mut h.state_mut().explorer.grid.filters;
    filters.clear();
    filters.excluded.insert(MAX_DEVIATION_COLUMN, Default::default());
    filters.said.insert(MAX_DEVIATION_COLUMN, "<1".into());
    assert!(!shown(&h, number) && shown(&h, fitted));
    h.state_mut().explorer.grid.filters.clear();
    h.state_mut().explorer.y_column = RMS_DEVIATION_COLUMN;
    h.state_mut().refresh_comparison();
    let runs = h.state().projects.runs().len();
    assert_eq!(h.state().comparison.points.len(), runs - 1, "the chart leaves the mix out");
}

/// How long storing a change of a mix takes in the library, and the frame
/// after it, on a copy.
/// `SPLINE_AIRFOIL_DESIGNER_LIBRARY=<a project file> cargo test --release --
/// --ignored --nocapture a_mix_is_stored_in_the_library`.
#[test]
#[ignore]
fn a_mix_is_stored_in_the_library() {
    let (mut h, _dir) = crate::test_support::library_harness();
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    let group = h.state().mix_group().unwrap();
    let keys: Vec<_> = h.state().projects.airfoils().iter().map(|a| a.key).filter(|&k| !h.state().mix_fits_of(k).is_empty()).take(4).collect();
    println!("{} runs, {} airfoils, {group:?}", h.state().projects.runs().len(), h.state().projects.airfoils().len());
    for key in keys {
        assert!(h.state_mut().choose_airfoil(key));
        h.run_steps(2);
    }
    stored(&mut h);
    for k in 0..5 {
        let start = std::time::Instant::now();
        assert!(h.state_mut().set_mix_weight(0, 0.3 + 0.05 * k as f64));
        let store = start.elapsed();
        h.step();
        let frame = start.elapsed() - store;
        h.step();
        println!("stored in {store:.1?}, the frame after {frame:.1?}, the next {:.1?}", start.elapsed() - store - frame);
    }
    stored(&mut h);
}

/// Mixed airfoils, the last toggle under the mix's profile, hides the lines
/// of the airfoils mixed and shows them again; the mix and the view stay,
/// and the choice is kept between sessions.
#[test]
fn the_mixed_airfoils_are_hidden() {
    let mut h = three_mixed();
    let lines = |h: &Harness<'static, App>| (h.state().mix_view.plot.drawn.compared.len(), h.state().mix_view.plot.drawn.curve.len());
    let view = |h: &Harness<'static, App>| h.state().mix_view.plot.drawn.curve.clone();
    let (shown, at) = (lines(&h), view(&h));
    assert_eq!(shown, (3, 2));
    let legend = h.state().regions.legend;
    assert!(legend.contains_rect(rect_of(&h, "Mixed airfoils")));
    h.get_by_label("Mixed airfoils").click();
    h.run_steps(3);
    assert_eq!((lines(&h), view(&h)), ((0, 2), at.clone()));
    shot(&mut h, "mixing_sources_hidden");
    h.state_mut().mix_view.plot.show_compared = true;
    h.state_mut().load_display();
    assert!(!h.state().mix_view.plot.show_compared, "kept");
    h.run_steps(2);
    h.get_by_label("Mixed airfoils").click();
    h.run_steps(3);
    assert_eq!((lines(&h), view(&h)), (shown, at));
    // Fitting's strip has none.
    h.state_mut().set_mode(Mode::Fitting);
    h.run_steps(3);
    assert!(h.query_by_label("Mixed airfoils").is_none());
}

/// Every display choice kept is read back at the next start, and Mixing's
/// profile shows what Fitting's does.
#[test]
fn every_display_choice_is_read_back_and_mixings_profile_takes_it() {
    use serde_json::{json, Value};
    let mut h = three_mixed();
    h.state_mut().set_mode(Mode::Fitting);
    h.run_steps(2);
    // Another value of each than the one it has.
    let changed = |(key, value): (&'static str, Value)| match (key, &value) {
        ("display/runs_x", _) => (key, json!("Sorted")),
        ("display/runs_y", _) => (key, json!("Max deviation")),
        (_, Value::Bool(on)) => (key, json!(!on)),
        ("display/loss_log", _) => (key, json!(3)),
        ("display/comb_height" | "display/deviation_scale", _) => (key, json!(value.as_f64().unwrap() + 1.0)),
        _ => (key, json!(value.as_u64().unwrap() + 1)),
    };
    let first = h.state_mut().display();
    let others: Vec<(&str, Value)> = first.iter().cloned().map(changed).collect();
    assert!(first.iter().zip(&others).all(|(a, b)| a != b), "{first:?}");
    for (key, value) in &others {
        h.state_mut().store.set_value(key, value.clone());
    }
    h.state_mut().load_display();
    assert_eq!(h.state_mut().display(), others);
    // A value it cannot be leaves a choice as it is.
    for (key, _) in &others {
        h.state_mut().store.set_value(key, json!([]));
    }
    h.state_mut().load_display();
    assert_eq!(h.state_mut().display(), others);
    // The profile Mixing draws, read as Fitting's.
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    let app = h.state_mut();
    std::mem::swap(&mut app.main_plot, &mut app.mix_view.plot);
    let sources = |(key, _): &(&str, Value)| *key == "display/mix_sources";
    let mixing: Vec<_> = app.display().into_iter().filter(|c| !sources(c)).collect();
    assert_eq!(mixing, others.into_iter().filter(|c| !sources(c)).collect::<Vec<_>>());
}

/// The curvature of the mix runs under its profile in Fitting's trace, with
/// the airfoils mixed beside it as on the profile: lit with their row, gone
/// with the toggle. The probe is one in both and keeps its place while the
/// weights change. What shows and how tall is Fitting's.
#[test]
fn the_trace_shows_the_mix() {
    use crate::trace::Channel;
    let mut h = three_mixed();
    h.state_mut().set_motion(0, 0);
    h.run_steps(3);
    let trace = h.state().regions.trace.expect("under the legend strip");
    assert!(trace.top() >= h.state().regions.legend.bottom() - 0.5);
    let drawn = h.state().mix_view.trace.drawn.clone();
    assert_eq!(drawn.channels.iter().map(|c| c.0).collect::<Vec<_>>(), [Channel::Curvature], "a mix has no deviation");
    assert!(drawn.curvature_points > 100 && !drawn.dashed, "{}", drawn.curvature_points);
    assert_eq!((drawn.compared.len(), drawn.data_dots), (3, 0), "the airfoils mixed");
    assert!(!h.state().mix_view.plot.drawn.layers.contains(&"data"), "its outline is not drawn as data");
    // The junction's chip says where it is.
    let tip = h.state().mix_junctions()[0].tip.clone();
    assert!(tip.starts_with("Junction at the nose, C3: gap\u{a0}0, angle\u{a0}0°"), "{tip}");
    assert_eq!(drawn.junctions.len(), 1);
    shot(&mut h, "mixing_trace");
    // A row under the pointer: its line in ink.
    let name = h.state().mix.chosen[0].name.clone();
    let row = rect_of(&h, &format!("Remove {name}"));
    let inked = |h: &Harness<'static, App>| {
        let (area, ink) = (h.state().regions.trace.unwrap(), h.state().palette.ink);
        let lines = leaves(&h.output().shapes).into_iter().filter_map(|(shape, _)| match shape {
            egui::Shape::LineSegment { points, stroke } if stroke.color == ink && stroke.width == crate::theme::size::COMPARED_LINE => Some(points),
            _ => None,
        });
        lines.filter(|l| l.iter().all(|q| area.contains(*q))).count()
    };
    let before = inked(&h);
    h.input_mut().events.push(egui::Event::PointerMoved(row.center()));
    h.run_steps(3);
    assert!(inked(&h) > before + 10, "{name}'s dashes in ink: {} of {before}", inked(&h));
    shot(&mut h, "mixing_trace_lit");
    // The curve under the pointer moves the probe in both, a click pins it.
    let curve = h.state().mix_view.plot.drawn.curve[0].clone();
    let at = curve[curve.len() / 3];
    h.input_mut().events.push(egui::Event::PointerMoved(at));
    h.run_steps(3);
    let i = h.state().mix_view.probe.hover.expect("the curve under the pointer moves the probe");
    assert!(h.state().mix_view.plot.drawn.probe.is_some() && h.state().mix_view.trace.drawn.hairline.is_some());
    click_at(&mut h, at.x, at.y);
    h.run_steps(2);
    let (pinned, station) = h.state().mix_view.probe.pin.expect("pinned");
    assert_eq!(pinned, i);
    let readout = h.state().mix_view.trace.drawn.readout.clone().unwrap();
    assert!(readout.contains("κ") && !readout.contains("deviation"), "{readout}");
    // Other weights: the same place, another curvature.
    assert!(h.state_mut().set_mix_weight(0, 0.6));
    h.run_steps(3);
    assert_eq!(h.state().mix_view.probe.pin.unwrap().1, station);
    assert_ne!(h.state().mix_view.trace.drawn.readout.clone().unwrap(), readout);
    shot(&mut h, "mixing_trace_pinned");
    assert!(h.state().probe.pin.is_none(), "Fitting's probe is its own");
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(h.state().mix_view.probe.pin.is_none(), "Esc lets it go");
    // F6: the profile, then the trace.
    for id in [h.state().mix_view.plot.drawn.id, h.state().mix_view.trace.drawn.id] {
        key(&mut h, egui::Key::F6, egui::Modifiers::NONE);
        h.run_steps(2);
        assert_eq!(h.ctx.memory(|m| m.focused()), id);
    }
    // Without the airfoils mixed.
    h.state_mut().mix_view.plot.show_compared = false;
    h.run_steps(3);
    assert_eq!(h.state().mix_view.trace.drawn.compared.len(), 0);
    // Folded with Fitting's.
    h.get_by_label(crate::i18n::s("window-hide-trace")).click();
    h.run_steps(3);
    assert!(h.state().trace_folded && h.state().regions.trace.is_none() && h.state().mix_view.trace.drawn.id.is_none());
    h.get_by_label(crate::i18n::s("window-show-trace")).click();
    h.run_steps(3);
    assert_eq!(h.state().regions.trace, Some(trace));
    // With the deviation alone there is nothing to show of a mix.
    h.state_mut().trace.set(Channel::Curvature, false);
    h.run_steps(3);
    assert!(h.state().regions.trace.is_none() && h.query_by_label(crate::i18n::s("window-hide-trace")).is_none());
}

/// While a weight is dragged the trace keeps the shape it measured for up
/// to a tenth of a second; once the shape is measured anew the lines of the
/// airfoils mixed stand on its stations too (review finding 315).
#[test]
fn the_sources_lines_follow_the_shape_after_a_drag() {
    let mut h = three_mixed();
    let at = hold_handle(&mut h, "naca4415");
    // A frame a sixtieth of a second of the window's clock after the last:
    // the shape of an earlier step is kept.
    for k in 5..9 {
        let now = h.ctx.input(|i| i.time);
        h.input_mut().time = Some(now + 1.0 / 60.0);
        h.input_mut().events.push(egui::Event::PointerMoved(at + egui::vec2(3.0 * k as f32, 2.0 * k as f32)));
        h.step();
    }
    assert!(!h.state().mix_view.trace.shape_is_current(), "a shape kept");
    h.input_mut().time = None;
    h.run_steps(3);
    let trace = &h.state().mix_view.trace;
    assert!(trace.drawn.compared.len() == 3 && trace.shape_is_current());
    assert!(trace.compared_is_current(), "the sources' lines on the stations of the mix's shape");
}

/// A source's curvature in the trace stands beside the mix's at the places
/// mixed: of one airfoil mixed alone the two lines are one.
#[test]
fn the_trace_sets_the_sources_beside_the_places_mixed() {
    let mut h = three_mixed();
    let of = |h: &Harness<'static, App>, k: usize| h.state().mix_view.plot.compared[k].clone();
    let at = h.state().mix_view.plot.data().to_vec();
    assert_eq!(of(&h, 0).feet.len(), at.len());
    let weights: Vec<f64> = h.state().mix_weights().iter().map(|m| m.2).collect();
    for (i, q) in at.iter().enumerate().step_by(37) {
        let mixed = weights.iter().enumerate().fold(spline_airfoil_designer::Vec2::new(0.0, 0.0), |sum, (k, w)| {
            let run = of(&h, k);
            let (c, u) = run.feet[i];
            sum + run.curves[c].point(u) * *w
        });
        assert!((mixed - *q).norm() < 1e-12, "{i}");
    }
    // The trace's lines on screen, with the whole weight on one airfoil:
    // how far its line leaves the mix's curvature at most.
    for k in 0..3 {
        assert!(h.state_mut().set_mix_weight(k, 1.0));
        h.run_steps(3);
        let drawn = &h.state().mix_view.trace.drawn;
        let mix: Vec<[egui::Pos2; 2]> = drawn.curve.iter().flat_map(|part| part.windows(2)).map(|w| [w[0], w[1]]).collect();
        let off = |j: usize| {
            let line = &drawn.compared.iter().find(|line| line.0 == j).expect("the airfoil's line").2;
            assert!(line.len() > 100, "{}", line.len());
            let to_mix = |q: &egui::Pos2| mix.iter().map(|&[a, b]| crate::theme::nearest_on_segment(*q, a, b).distance(*q)).fold(f32::INFINITY, f32::min);
            line.iter().map(to_mix).fold(0.0, f32::max)
        };
        for j in 0..3 {
            assert_eq!(off(j) < 1.0, j == k, "airfoil {j} with {k} mixed alone: {}", off(j));
        }
    }
}

/// In a sheet too short for it under the profile the trace is a tab, as in
/// Fitting.
#[test]
fn a_short_sheet_has_the_trace_as_a_tab() {
    let mut h = three_mixed();
    h.state_mut().set_motion(0, 0);
    h.set_size(egui::vec2(1200.0, 520.0));
    h.run_steps(4);
    assert!(h.state().regions.trace_tab && h.state().regions.trace.is_none());
    h.get_by_label("Trace").click();
    h.run_steps(3);
    let r = h.state().regions;
    assert!(r.trace.is_some_and(|t| t.top() == r.title.bottom() && r.sheet.bottom() - t.bottom() < 2.0), "all of the sheet: {:?} in {:?}", r.trace, r.sheet);
    assert!(h.state().mix_view.trace.drawn.curvature_points > 100);
    shot(&mut h, "mixing_trace_tab");
    h.get_by_label("Profile").click();
    h.run_steps(3);
    assert!(h.state().regions.trace.is_none() && h.state().regions.profile.height() > 1.0);
    // With room for the trace under the profile the tab is gone, and the
    // sheet is back on the profile: short again, it shows the profile, as
    // Fitting's does (review finding 454).
    h.get_by_label("Trace").click();
    h.run_steps(3);
    h.set_size(egui::vec2(1500.0, 950.0));
    h.run_steps(4);
    assert!(!h.state().regions.trace_tab && h.state().regions.trace.is_some());
    h.set_size(egui::vec2(1200.0, 520.0));
    h.run_steps(4);
    assert!(h.state().regions.trace_tab && h.state().regions.trace.is_none(), "the profile, not the Trace tab");
}

/// In Mixing the menu items of what only Fitting shows (its airfoil, the
/// log's selection, the settings column, the report) are not available,
/// also with runs selected in the log, and Ctrl+R does what Fit report
/// does there: nothing. Save splines of the selected runs acts on the mix
/// selected in the list of the mixes. Review finding 140.
#[test]
fn mixing_s_menu_items_act_on_what_mixing_shows() {
    let (mut h, numbers) = three_mixes();
    let fits: Vec<u32> = h.state().projects.runs().iter().filter(|r| !r.is_mix()).map(|r| r.number).collect();
    // The fits selected in the log, which lists them: their airfoils open.
    h.state_mut().fold_all(crate::explorer::Folders::Airfoils, true);
    h.state_mut().projects.selected = fits.iter().map(|&n| Row::Run(n)).collect();
    h.state_mut().mix_view.selected = [MixRow::Stored(numbers[1])].into_iter().collect();
    h.state_mut().set_report_column(false);
    h.run_steps(3);
    assert_eq!(h.state().mode, Mode::Mixing);
    let fit_selected = h.state().fit_selected_label().replace('&', "");
    let items = [
        (egui::Key::E, "Remove airfoil from project"),
        (egui::Key::I, "Load settings"),
        (egui::Key::I, "Restore default settings"),
        (egui::Key::I, fit_selected.as_str()),
        (egui::Key::V, "Fit report"),
    ];
    for (menu, item) in items {
        key(&mut h, menu, egui::Modifiers::ALT);
        h.run_steps(2);
        assert!(!crate::key_owner_tests::available(&h, item), "{item} is Fitting's");
        key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
        h.run_steps(2);
    }
    key(&mut h, egui::Key::R, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert!(!h.state().report_column, "Ctrl+R showed no report column");
    let plan: Vec<String> = h.state_mut().spline_plan().names().map(String::from).collect();
    assert!(plan.len() == 1 && plan[0].contains(".mix."), "Save splines writes the mix selected in the list, not the log's runs: {plan:?}");
    assert!(h.state().projects.runs().len() > fits.len(), "nothing was removed");
    // Align's group for the selection aligns the mix selected in the list,
    // not the runs selected in the log.
    use spline_airfoil_designer::project::AlignTo;
    let aligned = |h: &Harness<'static, App>, n: u32| h.state().projects.run(n).unwrap().aligned_to();
    assert!(fits.iter().chain([&numbers[1]]).all(|&n| aligned(&h, n) != Some(AlignTo::Curve)), "none aligned to its curve yet");
    let before: Vec<_> = fits.iter().map(|&n| aligned(&h, n)).collect();
    h.state_mut().align(crate::align::Scope::Selected, Some(AlignTo::Curve));
    h.run_steps(2);
    assert_eq!(fits.iter().map(|&n| aligned(&h, n)).collect::<Vec<_>>(), before, "the runs selected in the log stay as they were");
    assert_eq!(aligned(&h, numbers[1]), Some(AlignTo::Curve), "the mix selected in the list is aligned: {}", h.state().status);
    // With no mix selected in the list Save splines says what it takes
    // there, whatever runs the log has selected.
    h.state_mut().mix_view.selected.clear();
    assert_eq!(h.state().projects.selected.len(), fits.len(), "the log's selection stays");
    let save = crate::app::Command::SaveSplines.why_not(h.state_mut());
    assert_eq!(save.as_deref(), Some("Select mixes in the list first"));
}

/// In Mixing a menu opened by its key holds the arrows as in Fitting: Down
/// moves in the menu, not in the list of the mixes behind it; closed, the
/// menu gives the keys up to the list, which holds them by default.
/// Review finding 75.
#[test]
fn a_menu_opened_by_its_key_gives_the_keys_up_to_the_list_of_the_mixes() {
    let (mut h, numbers) = three_mixes();
    let first = [MixRow::Stored(numbers[0])].into_iter().collect::<std::collections::BTreeSet<_>>();
    h.state_mut().mix_view.selected = first.clone();
    h.ctx.memory_mut(|m| m.request_focus(MIXES.focus()));
    h.run_steps(3);
    assert!(h.ctx.memory(|m| m.has_focus(MIXES.focus())), "the list of the mixes has the keys");
    key(&mut h, egui::Key::E, egui::Modifiers::ALT);
    h.run_steps(2);
    assert!(h.query_by_label("Preferences...").is_some(), "Alt+E opened Edit");
    for _ in 0..2 {
        key(&mut h, egui::Key::ArrowDown, egui::Modifiers::NONE);
        h.run_steps(2);
    }
    assert_eq!(h.state().mix_view.selected, first, "the list behind the menu did not move");
    let focused = h.ctx.memory(|m| m.focused());
    assert!(focused.is_some() && focused != Some(MIXES.focus()) && h.query_by_label("Preferences...").is_some(), "an item of the open menu has the keys");
    key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(!egui::Popup::is_any_open(&h.ctx), "Esc closed the menu");
    assert!(h.ctx.memory(|m| m.has_focus(MIXES.focus())), "the list of the mixes has the keys again");
}

/// An airfoil's row lit from the chart stands out from the frame it is on:
/// it is raised, and its icon buttons, under the pointer or on, a step
/// further (review finding 328).
#[test]
fn a_lit_row_is_raised_on_the_frame() {
    let mut h = three_mixed();
    h.state_mut().set_mix_locked(1, true);
    h.run_steps(3);
    let p = h.state().palette.clone();
    let filled = |h: &Harness<'static, App>, at: egui::Rect, color: egui::Color32| {
        crate::ui_tests::fills(h).iter().any(|(r, c)| *c == color && r.contains_rect(at.shrink(1.0)))
    };
    let name = crate::i18n::tf("mixing-lock", &[("name", "naca0012".into())]);
    let lock = rect_of(&h, &name);
    assert!(filled(&h, lock, p.raised) && !filled(&h, lock, p.selected), "on, on a row that is not lit");
    let named = rect_of(&h, "naca0012").center();
    h.input_mut().events.push(egui::Event::PointerMoved(named));
    h.run_steps(3);
    assert_eq!(h.state().mix_hovered(), Some(1));
    let weight = rect_of(&h, "Weight of naca0012");
    let row = egui::Rect::from_min_max(egui::pos2(h.state().sidebar_rect.left() + 4.0, weight.top()), lock.right_bottom());
    assert!(filled(&h, row, p.raised), "the row is raised");
    assert!(filled(&h, lock, p.selected), "its lock, on, a step further");
}

/// A text cut short at the end of its last line is whole on hover once,
/// and one that is whole on screen has no tooltip: the status line and the
/// line above Fit spline, each cut and whole, and the mix column's state
/// line, whole (review finding 50).
#[test]
fn a_line_cut_short_is_whole_on_hover_once() {
    let (mut h, _) = three_airfoils();
    h.set_size(egui::vec2(1000.0, 800.0));
    let status = "word ".repeat(80);
    h.state_mut().set_status(status.trim());
    h.run_steps(3);
    let said = |h: &mut Harness<'static, App>, text: &str| {
        let at = rect_of(h, text).left_center() + egui::vec2(4.0, 0.0);
        tooltips_at(h, at)
    };
    assert_eq!(said(&mut h, status.trim()), [status.trim()], "the status line, cut short");
    let plan = h.state().plan_line();
    assert_eq!(said(&mut h, &plan), Vec::<String>::new(), "whole on screen: {plan}");
    // Each of 36 junctions named: more than the line's rows hold.
    h.state_mut().settings.sections.value.set(37);
    h.run_steps(2);
    h.state_mut().settings.per_junction = [Some(Junction::G2), Some(Junction::G1)].repeat(18);
    h.run_steps(2);
    let long = h.state().plan_line();
    assert!(long.contains("G2, G1, G2"), "{long}");
    assert_eq!(said(&mut h, &long), [long.as_str()], "cut at its last row");
    let short = "word";
    h.state_mut().set_status(short);
    h.run_steps(2);
    assert_eq!(said(&mut h, short), Vec::<String>::new());
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    let line = h.state().mix_state_line();
    assert_eq!(said(&mut h, &line), Vec::<String>::new(), "whole on screen: {line}");
}

/// The bar over the list of the mixes gives way as the log's does, being
/// one bar: the count drops ", 2 selected" before it goes, and says on
/// hover what each part counts (review finding 453).
#[test]
fn the_count_of_the_mixes_shortens_before_it_goes_and_explains_itself() {
    let (mut h, numbers) = three_mixes();
    h.state_mut().mix_view.selected = numbers[..2].iter().map(|&n| MixRow::Stored(n)).collect();
    h.run_steps(3);
    let mut seen: Vec<&str> = Vec::new();
    let mut tip = Vec::new();
    for width in (500..=1500).rev().step_by(20) {
        h.set_size(egui::vec2(width as f32, 900.0));
        h.run_steps(2);
        let (full, short) = (says(&h, ", 2 selected"), says(&h, "3 mixes"));
        let now = if full { "full" } else if short { "short" } else { "none" };
        if seen.last() != Some(&now) {
            seen.push(now);
        }
        if now == "short" && tip.is_empty() {
            let at = rect_of(&h, "3 mixes").center();
            tip = tooltips_at(&mut h, at);
        }
    }
    assert_eq!(seen, ["full", "short", "none"]);
    assert_eq!(tip, ["3 mixes in the project. 2 rows are selected."]);
}

/// The keys start from the row with the focus border in the list of the
/// mixes too: with no current row, that is the mix on the sheet, and Down
/// opens the one below it. Review finding 80.
#[test]
fn the_list_s_keys_start_from_the_mix_on_the_sheet() {
    let (mut h, [_, second, third]) = three_mixes();
    assert_eq!(listed_mixes(&h)[..2], [third, second]);
    h.state_mut().mix_view.grid.current = None;
    key(&mut h, egui::Key::ArrowDown, egui::Modifiers::NONE);
    h.run_steps(3);
    assert_eq!((stored(&mut h).0, selected(&h)), (second, vec![MixRow::Stored(second)]));
}

/// With the only fit of the project deleted, an airfoil chosen for the
/// draft says on its name and its lock that there are no fits to mix
/// (review finding 53).
#[test]
fn a_dimmed_airfoil_says_that_no_fit_is_left() {
    let (mut h, keys) = naca_airfoils(&["2412"]);
    h.state_mut().on_fit();
    finish(&mut h);
    let number = h.state().shown_run().expect("the fit's run");
    h.state_mut().set_mode(Mode::Mixing);
    assert!(h.state_mut().choose_airfoil(keys[0]));
    h.run_steps(3);
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().select_run(Row::Run(number));
    h.state_mut().delete_selected_runs();
    h.run_steps(2);
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    assert_eq!(h.state().mix.chosen.len(), 1);
    assert_eq!(h.state().mix_group(), None);
    let why = "No fits to mix yet: fit the airfoils in Fitting first";
    let column = h.state().sidebar_rect;
    for label in ["naca2412", "Lock the weight of naca2412"] {
        let at = rects_of(&h, label).into_iter().find(|r| column.contains(r.center())).unwrap_or_else(|| panic!("no {label:?}"));
        assert_eq!(tooltips_at(&mut h, at.center()), [why], "{label}");
    }
}

/// A name cut in the Add airfoil list is whole on hover, over the reason
/// where the airfoil cannot be added; one that is not cut and can be added
/// has no tooltip (review finding 34).
#[test]
fn a_name_cut_in_the_add_list_is_whole_on_hover() {
    let (mut h, keys) = three_airfoils();
    let long = "a name far too long for the list of the airfoils, ending in";
    {
        let app = h.state_mut();
        let file = app.projects.file.as_mut().unwrap();
        for (k, key) in [(0, keys[0]), (2, keys[2])] {
            let at = file.airfoils.iter().position(|a| a.key == key).unwrap();
            std::sync::Arc::make_mut(&mut file.airfoils[at]).outline.filename = format!("{long} {k}");
        }
        app.projects.changed();
        app.set_mode(Mode::Mixing);
    }
    h.run_steps(3);
    h.query_all_by_role_and_label(Role::Button, "Add airfoil").next().unwrap().click();
    h.run_steps(3);
    let tips = |h: &mut Harness<'static, App>, name: &str| {
        let at = h.get_by_role_and_label(Role::Button, name).rect().center();
        tooltips_at(h, at)
    };
    assert_eq!(tips(&mut h, &format!("{long} 0")), [format!("{long} 0")]);
    let cannot = tips(&mut h, &format!("{long} 2")).join("\n");
    assert!(cannot.starts_with(&format!("{long} 2\nNo fit with degree")), "{cannot}");
    assert!(tips(&mut h, "naca0012").is_empty(), "nothing more to say");
    // A click still adds it.
    h.get_by_role_and_label(Role::Button, &format!("{long} 0")).click();
    h.run_steps(3);
    assert_eq!(h.state().mix.chosen.iter().map(|c| c.airfoil).collect::<Vec<_>>(), [keys[0]]);
}

/// The mix column's chart gives up height so that the column need not
/// scroll; where the column has to scroll with the smallest chart too, the
/// chart has its full height (review finding 37). Whatever the window's
/// height, to a fraction of a point, a column whose chart gave way has
/// nothing to scroll (review finding 36).
#[test]
fn the_chart_gives_way_only_where_that_keeps_the_column_from_scrolling() {
    let mut h = three_mixed();
    h.set_size(egui::vec2(1100.0, 1400.0));
    h.run_steps(4);
    let chart = |h: &Harness<'static, App>| h.state().mix_view.chart_rects.expect("the chart").0.height();
    let full = chart(&h);
    let (mut gave_way, mut scrolls) = (0, 0);
    for step in 0..160 {
        let height = 900.0 - 0.3 * (step % 4) as f32 - 10.0 * (step / 4) as f32;
        h.set_size(egui::vec2(1100.0, height));
        h.run_steps(3);
        let spare = h.state().mix_view.spare;
        if spare < 0.0 {
            assert_eq!(chart(&h), full, "{spare} left at {height}: full height in a column that scrolls");
            scrolls += 1;
        } else {
            gave_way += usize::from(chart(&h) < full);
        }
    }
    assert!(gave_way > 0 && scrolls > 0, "{gave_way} {scrolls}");
}

/// A view of the Mixing profile the user zoomed stays for another mix of
/// about the same size in it, and is fitted to one it would not show: of
/// airfoils in millimetres after a unit chord (review finding 41).
#[test]
fn a_zoomed_mix_plot_is_fitted_to_a_mix_it_would_not_show() {
    use spline_airfoil_designer::bspline_varpro::airfoil::Naca4;
    let (mut h, unit) = three_airfoils();
    h.state_mut().zoom_ms = 0;
    for (name, code) in [("one", "2412"), ("two", "4415")] {
        let coordinates = Naca4::new(code, true).unwrap().points(41).iter().map(|p| *p * 250.0).collect();
        let outline = spline_airfoil_designer::geometry::Outline { coordinates, filename: format!("{name}.dat"), name: name.into(), precision: 6 };
        assert!(h.state_mut().set_airfoil(outline, "", crate::actions::Loading::plain(crate::actions::Origin::Created)));
        h.run_steps(2);
        h.state_mut().on_fit();
        finish(&mut h);
    }
    fit_new_naca(&mut h, "0015", 41);
    let keys: Vec<AirfoilKey> = h.state().projects.airfoils().iter().map(|a| a.key).filter(|k| !unit.contains(k)).collect();
    h.state_mut().set_mode(Mode::Mixing);
    another(&mut h, &unit[..2]);
    let frame = crate::plots::profile_frame(h.state().regions.profile, h.state().mix_view.plot.left_gutter());
    h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(frame.right() - 30.0, frame.center().y)));
    h.run_steps(1);
    h.input_mut().events.push(wheel_event(egui::vec2(0.0, 9.0)));
    h.run_steps(3);
    let zoomed = h.state().mix_view.plot.view.shown.unwrap();
    assert!(!h.state().mix_view.plot.view.follow);
    another(&mut h, &[unit[0], keys[2]]);
    h.run_steps(3);
    assert_eq!(h.state().mix_view.plot.view.shown.unwrap(), zoomed, "a mix of about the size stays in the user's view");
    another(&mut h, &keys[..2]);
    h.run_steps(3);
    let view = &h.state().mix_view.plot.view;
    let shown = view.shown.unwrap();
    assert!(view.follow && shown.min()[0] < 0.0 && shown.max()[0] > 249.0, "{shown:?}");
}

/// The row the keys are at gone from the list by a filter, Enter opens the
/// mix that has the focus border, not the hidden one, and the filter stays.
/// Review finding 114.
#[test]
fn enter_opens_no_mix_a_filter_hides() {
    let (mut h, [_, second, third]) = three_mixes();
    key(&mut h, egui::Key::ArrowDown, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(h.state().mix_view.grid.current, Some(MixRow::Stored(second)), "moved without opening");
    h.state_mut().mix_view.grid.filters.text = "0.70".into();
    h.run_steps(3);
    assert_eq!(listed_mixes(&h), [third]);
    key(&mut h, egui::Key::Enter, egui::Modifiers::NONE);
    h.run_steps(3);
    assert_eq!(stored(&mut h).0, third);
    assert_eq!(h.state().mix_view.grid.filters.text, "0.70");
}

/// Adjust mix in the menu of the row whose mix is on the sheet is not
/// available and says why; on another row it is. Review finding 115.
#[test]
fn adjust_mix_says_that_the_mix_is_on_the_sheet() {
    let (mut h, [_, second, third]) = three_mixes();
    for (number, available) in [(third, false), (second, true)] {
        click_row(&mut h, MixRow::Stored(number), egui::PointerButton::Secondary, egui::Modifiers::NONE);
        let item = menu_item(&h, "Adjust mix").expect("the item");
        assert_eq!(!item.accesskit_node().is_disabled(), available, "run {number}");
        let at = item.rect().center();
        if !available {
            assert_eq!(tooltips_at(&mut h, at), ["This mix is on the sheet"]);
        }
        key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
        h.run_steps(2);
    }
}

/// Ctrl+A leaves the draft out, and so does the Shift+click after it: the
/// range begins at the first mix selected. Review finding 131.
#[test]
fn a_range_after_ctrl_a_begins_at_the_first_mix_selected() {
    let (mut h, [first, second, third]) = three_mixes();
    h.state_mut().new_mix();
    h.run_steps(3);
    assert_eq!(listed(&h)[0], MixRow::Draft);
    key(&mut h, egui::Key::A, egui::Modifiers::COMMAND);
    h.run_steps(2);
    assert_eq!(selected(&h), [first, second, third].map(MixRow::Stored));
    click_row(&mut h, MixRow::Stored(second), egui::PointerButton::Primary, egui::Modifiers::SHIFT);
    assert_eq!(selected(&h), [second, third].map(MixRow::Stored));
}

/// Two airfoils are added with typing and Enter alone: the word that found
/// the first is gone from the search, which keeps the keys. Where Enter
/// adds nothing the word stays. Review finding 86.
#[test]
fn airfoils_are_added_with_typing_and_enter_alone() {
    let (mut h, keys) = three_airfoils();
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    h.query_all_by_role_and_label(Role::Button, "Add airfoil").next().unwrap().click();
    h.run_steps(3);
    let mut chosen = vec![];
    // 4415 has no fit to mix: its word stays, and the next is typed after it.
    for (word, found) in [("2412", Some(keys[0])), ("0012", Some(keys[1])), ("4415", None), ("x", None)] {
        h.input_mut().events.push(egui::Event::Text(word.into()));
        h.run_steps(2);
        key_enter(&mut h);
        h.run_steps(2);
        chosen.extend(found);
        assert_eq!(h.state().mix.chosen.iter().map(|c| c.airfoil).collect::<Vec<_>>(), chosen, "{word}");
    }
    let texts: Vec<String> = h.query_all_by_role(Role::TextInput).filter_map(|n| n.accesskit_node().value()).collect();
    assert!(texts.iter().any(|t| t == "4415x"), "{texts:?}");
}

/// Show in project waits for a fit that runs, as it goes to Fitting: the
/// button at the column's foot and the item of a row's menu are not
/// available and say why. Review finding 116.
#[test]
fn show_in_project_waits_for_the_fit() {
    let (mut h, [first, ..]) = three_mixes();
    {
        let s = &mut h.state_mut().settings;
        s.tolerance_goal = true;
        s.auto_tolerance = false;
        s.tolerance = 1e-12;
    }
    start_held_fit(&mut h);
    let button = h.get_by_role_and_label(Role::Button, "Show in project");
    assert!(button.accesskit_node().is_disabled(), "the column's button");
    let at = button.rect().center();
    assert_eq!(tooltips_at(&mut h, at), [crate::app::busy()]);
    click_row(&mut h, MixRow::Stored(first), egui::PointerButton::Secondary, egui::Modifiers::NONE);
    assert!(h.state().fitting());
    let item = menu_item(&h, "Show in project").expect("the item");
    assert!(item.accesskit_node().is_disabled(), "the row's menu");
    h.state_mut().cancel_now();
    finish(&mut h);
}

/// Edit > Undo and Redo keep the & of an airfoil's name: single, it would
/// mark an access key. Review finding 132.
#[test]
fn undo_and_redo_name_an_airfoil_with_an_ampersand() {
    let (mut h, keys) = three_airfoils();
    {
        let app = h.state_mut();
        let file = app.projects.file.as_mut().unwrap();
        let at = file.airfoils.iter().position(|a| a.key == keys[0]).unwrap();
        std::sync::Arc::make_mut(&mut file.airfoils[at]).outline.filename = "B&W".into();
        app.projects.changed();
        app.set_mode(Mode::Mixing);
    }
    h.run_steps(3);
    assert!(h.state_mut().choose_airfoil(keys[0]));
    h.run_steps(3);
    for (item, then) in [("Undo add B&W", egui::Key::Z), ("Redo add B&W", egui::Key::Y)] {
        h.get_by_label("Edit").click();
        h.run_steps(2);
        assert!(menu_item(&h, item).is_some(), "{item}: {} {}", h.state().mix.undo_text(), h.state().mix.redo_text());
        key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
        key(&mut h, then, egui::Modifiers::COMMAND);
        h.run_steps(3);
    }
}

/// A handle of the chart taken with the pointer has the keys, as its
/// tooltip says: after a press or a drag the arrow keys move it, also where
/// a field had the keys before. Review finding 118.
#[test]
fn a_handle_taken_with_the_pointer_has_the_arrow_keys() {
    let mut h = three_mixed();
    let weight = |h: &Harness<'static, App>, k: usize| h.state().mix.chosen[k].weight;
    let handle = rect_of(&h, "Weight of naca2412 on the chart").center();
    drag(&mut h, handle, handle - egui::vec2(0.0, 40.0));
    h.run_steps(3);
    let dragged = weight(&h, 0);
    key(&mut h, egui::Key::ArrowUp, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!((weight(&h, 0) - dragged - 0.01).abs() < 1e-12, "{dragged} -> {}", weight(&h, 0));
    // From a weight field that has the keys, by a click on another handle.
    let field = h.get_by_role_and_label(Role::TextInput, "Weight of naca4415").rect().center();
    click_at(&mut h, field.x, field.y);
    let at = rect_of(&h, "Weight of naca0012 on the chart").center();
    let before = weight(&h, 1);
    click_at(&mut h, at.x, at.y);
    h.run_steps(2);
    assert_eq!(weight(&h, 1), before, "a click moves nothing");
    key(&mut h, egui::Key::ArrowDown, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!((weight(&h, 1) - before + 0.01).abs() < 1e-12, "{before} -> {}", weight(&h, 1));
    // The centre handle: Home gives equal weights.
    let at = rect_of(&h, "Center of the mix").center();
    click_at(&mut h, at.x, at.y);
    key(&mut h, egui::Key::Home, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!((0..3).all(|k| (weight(&h, k) - 1.0 / 3.0).abs() < 1e-12), "{:?}", weights(h.state()));
}

/// A handle of the chart with the keys keeps only its own: after a drag the
/// window's keys work as from the profile. P pivots the list of the mixes,
/// Ctrl+Z takes the drag back, F1 opens Keyboard shortcuts, Ctrl+1 goes to
/// Fitting, where the handle has the keys no more.
#[test]
fn a_handle_with_the_keys_leaves_the_window_its_own() {
    let mut h = three_mixed();
    let before = chosen_weights(&h);
    let handle = rect_of(&h, "Weight of naca2412 on the chart").center();
    drag(&mut h, handle, handle - egui::vec2(0.0, 40.0));
    h.run_steps(3);
    assert_ne!(chosen_weights(&h), before);
    let focused = |h: &Harness<'static, App>| h.ctx.memory(|m| m.focused()).is_some_and(|id| h.state().is_chart_handle(id));
    assert!(focused(&h));
    assert!(!h.state().mix_view.grid.columns_view);
    key(&mut h, egui::Key::P, egui::Modifiers::NONE);
    h.run_steps(2);
    assert!(h.state().mix_view.grid.columns_view, "P");
    undo_key(&mut h, true);
    assert_eq!(chosen_weights(&h), before, "Ctrl+Z");
    assert!(focused(&h), "none of them took the keys from the handle");
    key(&mut h, egui::Key::F1, egui::Modifiers::NONE);
    h.run_steps(3);
    assert!(h.state().shortcuts.is_some(), "F1");
    h.state_mut().shortcuts = None;
    h.run_steps(2);
    let handle = rect_of(&h, "Weight of naca2412 on the chart").center();
    click_at(&mut h, handle.x, handle.y);
    assert!(focused(&h));
    key(&mut h, egui::Key::Num1, egui::Modifiers::COMMAND);
    h.run_steps(3);
    assert_eq!(h.state().mode, Mode::Fitting);
    assert!(!focused(&h));
}


/// In Mixing the Runs menu makes mixes: New mix, not available while the
/// open mix is a draft, and Duplicate mix, a copy of the one stored mix
/// selected in the list; the bridges to Mixing are Fitting's items. Review
/// finding 95.
#[test]
fn runs_in_mixing_has_new_mix_and_duplicate_mix() {
    let (mut h, numbers) = three_mixes();
    h.state_mut().mix_view.selected = [MixRow::Stored(numbers[1])].into_iter().collect();
    h.run_steps(3);
    let available = |h: &mut Harness<'static, App>, item: &str| {
        key(h, egui::Key::R, egui::Modifiers::ALT);
        h.run_steps(2);
        assert_eq!(h.query_all_by_role_and_label(Role::Button, "Adjust mix").count() + h.query_all_by_role_and_label(Role::Button, "Mix selected airfoils").count(), 0);
        let available = crate::key_owner_tests::available(h, item);
        key(h, egui::Key::Escape, egui::Modifiers::NONE);
        h.run_steps(2);
        available
    };
    let runs = h.state().projects.runs().len();
    choose_item(&mut h, "Runs", "Duplicate mix");
    let copy = h.state().mix.entry.expect("the copy is open").run;
    assert_eq!(h.state().projects.runs().len(), runs + 1);
    let weights = |h: &Harness<'static, App>, n: u32| h.state().projects.run(n).unwrap().sources().unwrap().iter().map(|s| s.weight).collect::<Vec<_>>();
    assert_eq!(weights(&h, copy), weights(&h, numbers[1]), "a copy of the mix selected");
    h.state_mut().mix_view.selected = numbers[..2].iter().map(|&n| MixRow::Stored(n)).collect();
    h.run_steps(2);
    assert!(!available(&mut h, "Duplicate mix"), "two selected");
    assert!(available(&mut h, "New mix"));
    choose_item(&mut h, "Runs", "New mix");
    assert!(h.state().mix.entry.is_none(), "a draft");
    assert!(!available(&mut h, "New mix"), "a draft is a new mix already");
}

/// The report copied of a stored mix names it as it is called now, also
/// where the mix was renamed after its report was made. Review finding 42.
#[test]
fn a_renamed_mix_s_report_is_copied_under_its_new_name() {
    let (mut h, numbers) = three_mixes();
    let copied = |h: &mut Harness<'static, App>| {
        h.state_mut().set_mode(Mode::Fitting);
        h.state_mut().select_run(Row::Run(numbers[1]));
        h.run_steps(4);
        assert_eq!(h.state().shown_run(), Some(numbers[1]));
        crate::ui_tests::copied_report(h)
    };
    assert!(!copied(&mut h).contains("Wing root"));
    h.state_mut().adjust_mix(numbers[1]);
    h.run_steps(3);
    h.state_mut().mix.name = "Wing root".into();
    h.run_steps(4);
    let text = copied(&mut h);
    assert!(text.lines().take(2).any(|l| l.contains("Wing root")), "{text}");
}

/// The profile of a mix says at each junction how the sections join, as
/// the trace under it and the same run in Fitting do (review finding 358).
#[test]
fn the_mix_profile_names_its_junctions() {
    let mut h = three_mixed();
    let (number, _) = stored(&mut h);
    let texts = |plot: &crate::plots::MainPlot| plot.drawn.chips.iter().map(|c| c.1.clone()).collect::<Vec<_>>();
    let mixed = texts(&h.state().mix_view.plot);
    assert!(!mixed.is_empty());
    assert_eq!(h.state().mix_view.trace.drawn.junctions.iter().map(|j| j.1.clone()).collect::<Vec<_>>(), mixed);
    shot(&mut h, "mix_profile_chips");
    h.state_mut().show_in_project(number);
    h.run_steps(4);
    assert_eq!(texts(&h.state().main_plot), mixed);
}

/// A name in bold that is cut is whole in an ordinary tooltip, in the font
/// of all others and only one, with what else it says under the name: the
/// title row, the report's title and the settings' airfoil (review finding
/// 385).
#[test]
fn a_cut_name_is_whole_in_one_ordinary_tooltip() {
    let mut h = harness();
    let name = "Wing root of the long glider with a thick trailing edge ".repeat(4).trim_end().to_string();
    let coordinates = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("2412", true).unwrap().points(41);
    let outline = spline_airfoil_designer::geometry::Outline { coordinates, filename: name.clone(), name: name.clone(), precision: 6 };
    assert!(h.state_mut().set_airfoil(outline, "", crate::actions::Loading::plain(crate::actions::Origin::Created)));
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    h.run_steps(3);
    let r = h.state().regions;
    let places = [("the title row", r.title), ("the report", r.report.unwrap()), ("the settings", h.state().sidebar_rect)];
    for (what, place) in places {
        let (title, at) = texts_in(&h, place).into_iter().find(|(t, _)| t.starts_with("Wing root")).unwrap_or_else(|| panic!("no name in {what}"));
        assert!(elided_in(&h, at.expand(0.5), &title), "{what}: cut");
        let tips = tooltips_at(&mut h, at.left_center() + egui::vec2(20.0, 0.0));
        assert!(tips.len() == 1 && tips[0].starts_with(&title), "{what}: {tips:?}");
        // The tooltip is painted last, over the name.
        let mut fonts = Vec::new();
        for t in painted_text_shapes(&h).filter(|t| t.galley.text() == tips[0]) {
            fonts.extend(t.galley.job.sections.iter().map(|s| s.format.font_id.clone()));
        }
        assert!(fonts.last() == Some(&egui::FontId::proportional(crate::theme::typeface::BASE)), "{what}: {fonts:?}");
        h.input_mut().events.push(egui::Event::PointerGone);
        h.run_steps(3);
    }
}

/// Stacked buttons stand 8 apart: in the invitation of either view, as
/// Update mix and Show in project do in the mix column (review
/// finding 360).
#[test]
fn stacked_buttons_stand_8_apart() {
    let gaps = |h: &Harness<'static, App>, labels: &[&str]| -> Vec<f32> {
        let sheet = h.state().regions.sheet;
        let of = |label: &&str| rects_of(h, label).into_iter().find(|r| sheet.contains_rect(*r)).unwrap_or_else(|| panic!("no {label:?}"));
        let rects: Vec<egui::Rect> = labels.iter().map(of).collect();
        rects.windows(2).map(|w| w[1].top() - w[0].bottom()).collect()
    };
    let mut h = harness();
    h.run_steps(3);
    assert_eq!(gaps(&h, &["Open an airfoil or a project", "Paste airfoil", "New NACA airfoil"]), [8.0, 8.0]);
    // A project with a stored mix, a new mix begun and the log hidden.
    let mut h = three_mixed();
    stored(&mut h);
    h.state_mut().new_mix();
    h.state_mut().set_explorer_visible(false);
    h.run_steps(3);
    assert_eq!(gaps(&h, &["Add airfoil", "Adjust a stored mix"]), [8.0]);
}

/// The tooltip under the pointer at `at`: its text and where it is.
fn tooltip_at(h: &mut Harness<'static, App>, at: egui::Pos2) -> (String, egui::Rect) {
    let texts = tooltips_at(h, at);
    assert_eq!(texts.len(), 1, "{texts:?}");
    let layers = h.ctx.memory(|m| m.areas().visible_layer_ids());
    let layer = layers.into_iter().find(|l| l.order == egui::Order::Tooltip).unwrap();
    (texts[0].clone(), h.ctx.memory(|m| m.area_rect(layer.id)).unwrap())
}

/// A locked spoke under the pointer lights its row and its line in the
/// profile as any other, on its handle and on its track, and holds nothing
/// when pressed (review finding 311). The tip of a handle, why a locked one
/// does not move, opens beside it and is its description for a screen
/// reader; a track's opens at the pointer (review finding 312).
#[test]
fn a_locked_spoke_is_lit_and_a_handle_s_tip_is_beside_it() {
    let mut h = three_mixed();
    h.get_by_label("Lock the weight of naca2412").click();
    h.run_steps(3);
    let active = h.state().mix_weights();
    let row = active.iter().find(|m| h.state().mix.chosen[m.0].name == "naca2412").unwrap().0;
    let centre = rect_of(&h, "Center of the mix").center();
    let (locked, moving) = (rect_of(&h, "Weight of naca2412 on the chart"), rect_of(&h, "Weight of naca0012 on the chart"));
    let beside = |tip: egui::Rect, handle: egui::Rect| tip.distance_to_pos(handle.center()) <= 2.0 * size::RADAR_HIT;
    let (text, tip) = tooltip_at(&mut h, locked.center());
    assert_eq!(text, "Locked: unlock its weight to move it");
    assert!(beside(tip, locked), "{tip:?} for {locked:?}");
    assert_eq!(h.state().mix_hovered(), Some(row), "its row is lit");
    shot(&mut h, "mix_locked_spoke_lit");
    let (text, tip) = tooltip_at(&mut h, moving.center());
    assert_ne!(text, "Locked: unlock its weight to move it");
    assert!(beside(tip, moving), "{tip:?} for {moving:?}");
    // Off its handle, on its spoke.
    let (rect, _) = h.state().mix_view.chart_rects.unwrap();
    let middle = {
        // The disc's middle: the spokes of three equal weights are even
        // about it, and the locked weight has not moved.
        let handles = ["naca2412", "naca0012", "naca4415"].map(|n| rect_of(&h, &format!("Weight of {n} on the chart")).center().to_vec2());
        ((handles[0] + handles[1] + handles[2]) / 3.0).to_pos2()
    };
    assert!(rect.contains(middle) && middle.distance(centre) < 1.0);
    let track = locked.center() + (locked.center() - middle) * 0.6;
    let (text, tip) = tooltip_at(&mut h, track);
    assert_eq!(text, "Locked: unlock its weight to move it");
    assert!(tip.distance_to_pos(track) <= 2.0 * size::RADAR_HIT, "{tip:?} at {track:?}");
    assert_eq!(h.state().mix_hovered(), Some(row));
    let before = h.state().mix_weights();
    drag(&mut h, track, track + egui::vec2(30.0, 30.0));
    assert_eq!(h.state().mix_weights(), before, "nothing moves");
    // Read out, whether the pointer is there or not.
    h.input_mut().events.push(egui::Event::PointerGone);
    h.run_steps(3);
    let described = |name: &str| h.get_by_label(&format!("Weight of {name} on the chart")).accesskit_node().description();
    assert_eq!(described("naca2412").as_deref(), Some("Locked: unlock its weight to move it"));
    assert!(described("naca0012").is_some_and(|d| !d.contains("Locked")));
}

/// The mix is made again only when a fit mixed or a weight changes: another
/// change of the project (a fit added, a name) leaves it as it is, drawn as
/// it was, with the runs as the project holds them now (review finding 434).
#[test]
fn a_change_of_the_project_elsewhere_makes_no_mix_again() {
    let mut h = three_mixed();
    h.run_steps(3);
    let keys = |h: &mut Harness<'static, App>| {
        h.run_steps(2);
        let mix = h.state_mut().current_mix().unwrap().unwrap();
        (mix.key, mix.sources_key)
    };
    let before = keys(&mut h);
    h.state_mut().projects.changed();
    assert_eq!(keys(&mut h), before, "nothing it mixes changed");
    // A fit mixed that has the same curve, but is another run of the project.
    let source = h.state().mix_active()[0].1;
    let edit = |h: &mut Harness<'static, App>, change: &dyn Fn(&mut spline_airfoil_designer::project::Run)| {
        let app = h.state_mut();
        let run = app.projects.file.as_mut().unwrap().runs.iter_mut().find(|r| r.number == source).unwrap();
        change(std::sync::Arc::make_mut(run));
        app.projects.changed();
    };
    edit(&mut h, &|run| run.timestamp = "2026-12-23T10:00:00+01:00".into());
    assert_eq!(keys(&mut h), before, "the same curve");
    assert_eq!(h.state_mut().current_mix().unwrap().unwrap().runs[0].timestamp, "2026-12-23T10:00:00+01:00");
    // Another weight: the same sources, another mix.
    assert!(h.state_mut().set_mix_weight(0, 0.6));
    let weighed = keys(&mut h);
    assert!(weighed.0 != before.0 && weighed.1 == before.1, "{before:?} to {weighed:?}");
    // Another curve under the same number: other sources, too.
    edit(&mut h, &|run| run.result.section_control_points[0][1].y += 0.001);
    let refitted = keys(&mut h);
    assert!(refitted.0 != weighed.0 && refitted.1 != weighed.1, "{weighed:?} to {refitted:?}");
}

/// A corner that every airfoil mixed has is one of the mix: its chip says so
/// on the sheet, and the mix stored marks it (review finding 169).
#[test]
fn a_corner_of_every_airfoil_is_one_of_the_mix() {
    let mut h = three_mixed();
    let entry = h.state().mix.entry.unwrap().run;
    let mark = |h: &mut Harness<'static, App>, corners: usize| {
        let numbers: Vec<u32> = h.state().mix_active().iter().map(|m| m.1).collect();
        let app = h.state_mut();
        for (k, number) in numbers.into_iter().enumerate() {
            let run = app.projects.file.as_mut().unwrap().runs.iter_mut().find(|r| r.number == number).unwrap();
            std::sync::Arc::make_mut(run).cut.as_mut().unwrap().seams[0].corner = k < corners;
        }
        app.projects.changed();
        h.run_steps(2);
    };
    for (corners, chip, weight) in [(2, "C3", 0.5), (3, "C3, corner", 0.4)] {
        mark(&mut h, corners);
        assert_eq!(h.state().mix_junctions().iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), [chip]);
        assert!(h.state_mut().set_mix_weight(0, weight));
        h.state_mut().change_mix(|mix, work| mix.store_changed(work, crate::mix::Changed::Mix));
        let run = h.state().projects.run(entry).unwrap();
        assert_eq!(run.sources().unwrap()[0].weight, weight, "stored");
        assert_eq!((run.cut.as_ref().unwrap().seams[0].corner, run.spline_config.split_at_corners), (corners == 3, corners == 3));
    }
}

/// Undo of the deletion of several mixes, and Redo, bring the log and the
/// runs chart up to date once, not once for each mix (review finding 435).
#[test]
fn several_mixes_come_back_with_one_refresh() {
    let (mut h, numbers) = three_mixes();
    h.state_mut().delete_mixes(&numbers, false);
    h.run_steps(2);
    assert_eq!(mixes(&h), Vec::<u32>::new());
    let refreshes = |h: &mut Harness<'static, App>, step: fn(&mut App)| {
        crate::perf::take();
        step(h.state_mut());
        crate::perf::count("refresh_comparison")
    };
    assert_eq!(refreshes(&mut h, App::mix_undo), 1, "Undo");
    let mut back = mixes(&h);
    back.sort();
    assert_eq!(back, numbers);
    assert_eq!(h.state().status, "Restored 3 mixes");
    assert_eq!(refreshes(&mut h, App::mix_redo), 1, "Redo");
    assert_eq!(mixes(&h), Vec::<u32>::new());
}

/// Ctrl+Z and Ctrl+Y in the Name field are the field's own: they take back
/// and bring again what was typed since it got the keys, and no step of the
/// mix. The keys gone, what is left in it is one step (review finding 139).
#[test]
fn undo_in_the_name_field_steps_through_the_text_alone() {
    let mut h = three_mixed();
    assert!(h.state_mut().set_mix_weight(0, 0.6));
    let (number, _) = stored(&mut h);
    let run = h.state().projects.run(number).unwrap().clone();
    let weights = chosen_weights(&h);
    let undo = h.state().mix.undo_text();
    h.get_by_role_and_label(Role::TextInput, "Name").click();
    h.run_steps(2);
    h.input_mut().events.push(egui::Event::Text("Root".into()));
    h.run_steps(2);
    for _ in 0..3 {
        undo_key(&mut h, true);
        assert_eq!(h.state().mix.name, "");
        assert_eq!((chosen_weights(&h), h.state().mix.undo_text()), (weights.clone(), undo.clone()), "no step of the mix");
        assert_eq!(h.state().projects.run(number), Some(&run));
    }
    undo_key(&mut h, false);
    assert_eq!(h.state().mix.name, "Root");
    key_enter(&mut h);
    assert_eq!(name_of(&h, number), "Root");
    assert_eq!(h.state().mix.undo_text(), "&Undo name");
    // With the keys again: the text typed before is a step of the mix, not
    // of the field, and one mix's name is not brought into another.
    h.state_mut().mix.name = "Tip".into();
    h.run_steps(3);
    h.get_by_role_and_label(Role::TextInput, "Name").click();
    h.run_steps(3);
    undo_key(&mut h, true);
    assert_eq!(h.state().mix.name, "Tip");
}

/// Keys that act on the mix in the very frame the project changed in find
/// it up to date with the project (review finding 150).
#[test]
fn a_key_as_the_project_changes_finds_the_mix_up_to_date() {
    let mut h = three_mixed();
    let (number, _) = stored(&mut h);
    h.state_mut().status.clear();
    h.state_mut().projects.changed();
    key(&mut h, egui::Key::E, egui::Modifiers::COMMAND);
    assert!(!h.state().status.starts_with("No fits to mix yet"), "{}", h.state().status);
    h.state_mut().dialog = None;
    h.run_steps(3);
    // A name typed, taken before the frame brings the mix up to date.
    h.state_mut().mix.name = "Root".into();
    h.state_mut().projects.changed();
    h.state_mut().set_mode(Mode::Fitting);
    assert_eq!(name_of(&h, number), "Root");
    assert_eq!(h.state().mix.undo_text(), "&Undo name");
}

/// A mix deleted, its name given to another meanwhile and then restored
/// takes a free name, which the status line says: the project holds no two
/// mixes of one name by itself (review finding 151).
#[test]
fn a_restored_mix_takes_a_free_name() {
    let (mut h, [first, second, _]) = three_mixes();
    let old = "Root".to_string();
    h.state_mut().adjust_mix(first);
    h.state_mut().mix.name = old.clone();
    h.run_steps(3);
    assert_eq!(name_of(&h, first), old);
    let key = h.state().projects.run(first).unwrap().airfoil;
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().delete_rows(&[Row::Airfoil(key)].into(), true);
    h.state_mut().adjust_mix(second);
    h.state_mut().mix.name = old.clone();
    h.run_steps(3);
    assert_eq!(name_of(&h, second), old);
    h.state_mut().restore_deleted_runs();
    h.run_steps(3);
    let new = format!("{old} (2)");
    assert_eq!((name_of(&h, first), name_of(&h, second)), (new.clone(), old.clone()));
    assert_eq!(h.state().status, format!("Restored {old} and its run. Renamed to {new}, as another airfoil has the old name"));
    // Its name free, it comes back under it.
    h.state_mut().delete_rows(&[Row::Airfoil(key)].into(), true);
    h.state_mut().restore_deleted_runs();
    assert_eq!(name_of(&h, first), new);
    assert_eq!(h.state().status, format!("Restored {new} and its run"));
}

/// A tolerance search run again keeps the numbers of its fits, so that a mix
/// of one still names it (review finding 141).
#[test]
fn a_search_run_again_keeps_the_mixes_of_its_fits() {
    let (mut h, keys) = naca_airfoils(&["2412", "4415"]);
    {
        let s = &mut h.state_mut().settings;
        s.tolerance_goal = true;
        s.auto_tolerance = false;
        s.tolerance = 1e-5;
        s.control_points.value.set(8);
    }
    h.run_steps(2);
    for &key in &keys {
        h.state_mut().switch_airfoil(key);
        h.state_mut().on_fit();
        finish(&mut h);
    }
    let fits = |h: &Harness<'static, App>| -> Vec<(u32, AirfoilKey, Vec<usize>)> {
        h.state().projects.runs().iter().filter(|r| r.search.is_some()).map(|r| (r.number, r.airfoil, r.result.section_counts())).collect()
    };
    let before = fits(&h);
    assert!(before.len() >= 4, "searches of several fits: {before:?}");
    h.state_mut().set_mode(Mode::Mixing);
    for &key in &keys {
        assert!(h.state_mut().choose_airfoil(key));
    }
    let (number, _) = stored(&mut h);
    let run = h.state().projects.run(number).unwrap().clone();
    h.state_mut().set_mode(Mode::Fitting);
    // One fit of the search gone: it comes back under a new number.
    let ended_on = h.state().projects.searches()[0].ended_on;
    let gone = before.iter().find(|f| f.1 == keys[0] && Some(f.0) != ended_on).unwrap().clone();
    h.state_mut().delete_rows(&[Row::Run(gone.0)].into(), false);
    h.state_mut().switch_airfoil(keys[0]);
    h.state_mut().on_fit();
    finish(&mut h);
    let after = fits(&h);
    assert!(after.windows(2).all(|w| w[0].0 < w[1].0), "by number: {after:?}");
    assert_eq!(after.len(), before.len());
    for fit in &before {
        assert_eq!(after.contains(fit), *fit != gone, "{fit:?} in {after:?}");
    }
    assert!(after.iter().any(|f| f.2 == gone.2 && f.1 == keys[0] && f.0 > number));
    assert_eq!(h.state().projects.searches()[0].ended_on, ended_on);
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    assert!(h.state().mix.chosen.iter().all(|c| !c.fit_gone()));
    assert_eq!(h.state_mut().mix_in_project(), Some(number));
    assert_eq!(h.state().projects.run(number), Some(&run));
}

/// While other airfoils are fitted a mix that is on Fitting's sheet is
/// changed in place and deleted: only the airfoils of the job are being
/// fitted. The end of the job shows the airfoil as the project then holds
/// it (review finding 152).
#[test]
fn a_mix_on_the_sheet_is_changed_while_others_are_fitted() {
    for delete in [false, true] {
        let mut h = three_mixed();
        let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
        let (number, key) = stored(&mut h);
        let listed = mixes(&h).len();
        h.state_mut().set_mode(Mode::Fitting);
        h.state_mut().switch_airfoil(key);
        assert_eq!(h.state().shown_run(), Some(number));
        h.state_mut().projects.selected = keys[..2].iter().map(|&k| Row::Airfoil(k)).collect();
        h.state_mut().fit_airfoils(true);
        assert!(h.state().fitting() && h.state().projects.of_current(key));
        h.state_mut().set_mode(Mode::Mixing);
        if delete {
            h.state_mut().delete_mix(number);
            assert!(h.state().projects.run(number).is_none(), "{}", h.state().status);
        } else {
            assert!(h.state_mut().set_mix_weight(0, 0.6));
            assert_eq!((h.state().mix.entry.unwrap().run, mixes(&h).len()), (number, listed), "{}", h.state().status);
        }
        h.state_mut().set_mode(Mode::Fitting);
        finish(&mut h);
        assert!(h.state().status.starts_with("Fitted 2 airfoils in "), "{}", h.state().status);
        let app = h.state();
        let shown = app.shown().expect("a run is shown").clone();
        assert!(app.projects.of_current(shown.airfoil));
        assert_eq!(app.airfoil().unwrap().outline.coordinates, app.projects.file.as_ref().unwrap().sections_of(&shown).unwrap().outline.coordinates);
        assert_eq!(app.fit().unwrap().section_control_points, shown.shown_result().section_control_points);
        if delete {
            assert!(keys[..2].contains(&shown.airfoil), "one that was fitted");
        } else {
            assert_eq!(shown.number, number);
        }
    }
}

/// A mix that comes on the sheet has its measures, which are its report's,
/// when the list of the mixes decides whether its filters hide it: one a numeric condition lets
/// through keeps the filter, one an inverted condition rules out clears it
/// (review finding 143).
#[test]
fn a_new_mix_is_measured_before_the_filters_are_judged() {
    let (mut h, [_, second, third]) = three_mixes();
    const CAMBER: usize = THICKNESS_COLUMN + 2;
    let filter = |h: &mut Harness<'static, App>, said: &str| {
        let filters = &mut h.state_mut().mix_view.grid.filters;
        filters.said.insert(CAMBER, said.into());
        filters.excluded.insert(CAMBER, Default::default());
        h.run_steps(2);
    };
    filter(&mut h, ">0.5");
    assert_eq!(listed_mixes(&h), [third, second]);
    h.state_mut().duplicate_mix(third);
    h.run_steps(3);
    let (copy, _) = stored(&mut h);
    assert!(h.state().mix_view.grid.filters.is_set(), "it passes");
    assert_eq!(listed_mixes(&h), [copy, third, second]);
    assert_eq!(selected(&h), [MixRow::Stored(copy)]);
    // The other way round: the condition, once measured, hides it.
    h.state_mut().mix_view.grid.filters.clear();
    h.state_mut().mix_view.grid.filters.invert = true;
    filter(&mut h, ">0.5");
    h.run_steps(3);
    assert!(!listed_mixes(&h).contains(&copy), "{:?}", listed_mixes(&h));
    h.state_mut().duplicate_mix(third);
    h.run_steps(3);
    let (again, _) = stored(&mut h);
    assert!(listed_mixes(&h).contains(&again) && !h.state().mix_view.grid.filters.is_set(), "cleared");
}

/// The weights a mix is made of are written as they are typed, with three
/// decimals: in the list, the title's tooltip and the report (review
/// finding 153).
#[test]
fn weights_are_written_as_typed() {
    let (mut h, [_, _, third]) = three_mixes();
    assert!(h.state_mut().set_mix_weight(0, 0.504));
    h.run_steps(3);
    let made = ["naca2412 0.504", "naca0012 0.496"];
    assert_eq!(h.state().mix_composition(), made);
    assert!(texts_in(&h, h.state().regions.log.unwrap()).iter().any(|t| t.0 == made.join(", ")), "the list");
    h.state_mut().show_in_project(third);
    h.run_steps(3);
    assert!(h.query_by_label_contains(&format!(": {}.", made.join(", "))).is_some(), "the report");
}

/// The mark of an airfoil off unit chord is a button with the three choices
/// of Edit > Align for that airfoil alone, whatever is selected in the log
/// (review finding 154).
#[test]
fn an_airfoil_off_unit_chord_is_aligned_from_its_row() {
    let mut h = three_mixed();
    let key = off_unit_chord(&mut h);
    let others: Vec<_> = h.state().projects.airfoils().iter().filter(|a| a.key != key).map(|a| (a.key, a.align)).collect();
    h.state_mut().projects.selected = h.state().projects.airfoils().iter().map(|a| Row::Airfoil(a.key)).collect();
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Align naca0012").click();
    h.run_steps(3);
    shot(&mut h, "mixing_off_chord_menu");
    let item = crate::i18n::s("actions-align-menu-data").replace('&', "");
    menu_item(&h, &item).expect("the choice").click();
    h.run_steps(4);
    let align = |h: &Harness<'static, App>, key| h.state().projects.airfoil_arc(key).unwrap().align;
    assert_eq!(align(&h, key), Some(spline_airfoil_designer::project::AlignTo::Data));
    assert!(others.iter().all(|&(k, was)| align(&h, k) == was), "the others stay");
    assert!(h.state_mut().current_mix().unwrap().unwrap().off_chord.iter().all(|off| !off));
    assert!(h.query_by_role_and_label(Role::Button, "Align naca0012").is_none(), "no mark any more");
}

/// Where the mix on the sheet is another than its run, the title says so,
/// as the column's foot does; with fewer than two airfoils mixed the Mix
/// group measures nothing (review finding 144).
#[test]
fn the_title_says_that_the_mix_differs_from_its_run() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    let (number, _) = stored(&mut h);
    let none = "Add two airfoils with a fit of the group to measure their mix";
    assert!(h.query_by_label(&format!("Run {number}, 3 airfoils")).is_some());
    h.state_mut().delete_rows(&[Row::Airfoil(keys[1])].into(), true);
    h.run_steps(3);
    assert!(h.query_by_label(&format!("Differs from run {number}, 2 airfoils")).is_some());
    assert!(h.query_by_label(&format!("Run {number}, 2 airfoils")).is_none());
    assert!(h.query_by_label("Max thickness").is_some() && !painted(&h, none));
    h.state_mut().delete_rows(&[Row::Airfoil(keys[2])].into(), true);
    h.run_steps(3);
    assert!(h.query_by_label(&format!("Differs from run {number}, 1 airfoil")).is_some());
    let column = h.state().sidebar_rect;
    assert!(!h.query_all_by_label("Max thickness").any(|n| column.contains_rect(n.rect())) && painted(&h, none), "no facts of one airfoil");
    h.state_mut().restore_deleted_runs();
    h.state_mut().restore_deleted_runs();
    h.run_steps(3);
    assert!(h.query_by_label(&format!("Run {number}, 3 airfoils")).is_some());
    // While a handle is held the run follows at the drag's end.
    hold_handle(&mut h, "naca2412");
    assert!(h.query_by_label(&format!("Run {number}, 3 airfoils")).is_some());
}

/// Whether the mix column paints `text`, on one line or several.
fn painted(h: &Harness<'static, App>, text: &str) -> bool {
    texts_in(h, h.state().sidebar_rect).iter().any(|t| t.0.split_whitespace().eq(text.split_whitespace()))
}

/// A drag of the chart held while the column is hidden, the mode switched or
/// the project saved ends there, as its end would: a step of its own, stored
/// in the project (review finding 155).
#[test]
fn a_drag_held_as_the_column_is_hidden_is_stored() {
    for way in ["column", "mode", "save"] {
        let mut h = three_mixed();
        let (number, _) = stored(&mut h);
        let start = h.state().projects.run(number).unwrap().clone();
        let before = chosen_weights(&h);
        let dir = tempfile::tempdir().unwrap();
        h.state_mut().projects.path = Some(dir.path().join("mixed.splineairfoil"));
        h.state_mut().projects.modified = false;
        let at = hold_handle(&mut h, "naca4415");
        assert!(h.state().has_unsaved(), "a drag held counts");
        let held = chosen_weights(&h);
        assert_ne!(held, before);
        match way {
            "column" => key(&mut h, egui::Key::B, egui::Modifiers::COMMAND),
            "mode" => key(&mut h, egui::Key::Num1, egui::Modifiers::COMMAND),
            _ => key(&mut h, egui::Key::S, egui::Modifiers::COMMAND),
        }
        h.run_steps(2);
        assert!(!h.state().mix.dragging, "{way}");
        h.input_mut().events.push(pointer(at, false));
        h.run_steps(2);
        assert_eq!(h.state().projects.modified, way != "save", "{way}");
        if !h.state().sidebar_visible {
            key(&mut h, egui::Key::B, egui::Modifiers::COMMAND);
        }
        h.state_mut().set_mode(Mode::Mixing);
        h.run_steps(3);
        assert_eq!(chosen_weights(&h), held, "{way}");
        assert_eq!(stored(&mut h).0, number);
        let stored_weights: Vec<f64> = h.state().projects.run(number).unwrap().sources().unwrap().iter().map(|s| s.weight).collect();
        assert_eq!(stored_weights, held, "{way}");
        undo_key(&mut h, true);
        assert_eq!(h.state().projects.run(number), Some(&start), "{way}: only the drag is taken back");
        assert_eq!(h.state().mix.chosen.len(), 3);
    }
}

/// The only fit of a mixed airfoil deleted, nothing is mixed in its place:
/// the notices say that the airfoil has no fit, and nothing else; restored,
/// the fit is mixed again (review finding 615).
#[test]
fn a_deleted_fit_without_another_is_not_said_to_be_replaced() {
    let mut h = three_mixed();
    let (number, _) = stored(&mut h);
    let only = h.state().mix_fit(2).unwrap();
    h.state_mut().delete_rows(&[Row::Run(only)].into(), false);
    h.run_steps(3);
    assert!(h.state().mix.chosen[2].fit_gone());
    assert!(h.query_by_label_contains("1 of 3 airfoils has no fit with degree ").is_some());
    assert!(h.query_by_label_contains("mixed in its place").is_none(), "nothing is");
    // The airfoil with another fit is.
    let first = h.state().mix_fit(0).unwrap();
    h.state_mut().delete_rows(&[Row::Run(first)].into(), false);
    h.run_steps(3);
    let gone = format!("The fit of naca2412 that run {number} mixed is no longer in the project: its newest fit of the group is mixed in its place");
    assert!(h.query_by_label_contains(&gone).is_some());
    h.state_mut().restore_deleted_runs();
    h.state_mut().restore_deleted_runs();
    h.run_steps(3);
    assert_eq!((h.state().mix_fit(0), h.state().mix_fit(2)), (Some(first), Some(only)));
}

/// With nothing chosen the invitation on the sheet is the one request: the
/// column says once that no airfoil is chosen, and nothing in the place of
/// the chart, the rows and the facts, nor at its foot. "Add another" is said
/// with one airfoil (review finding 616).
#[test]
fn an_empty_mix_is_invited_once() {
    let (mut h, keys) = three_airfoils();
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    shot(&mut h, "mixing_nothing_chosen");
    assert!(h.query_by_label("Add airfoils to mix").is_some());
    let said = |h: &Harness<'static, App>| -> String { texts_in(h, h.state().sidebar_rect).into_iter().map(|t| t.0.split_whitespace().collect::<Vec<_>>().join(" ") + "\n").collect() };
    let column = said(&h);
    assert_eq!(column.matches("No airfoils chosen").count(), 1, "{column}");
    for request in ["needs two airfoils", "Add two airfoils", "Choose two airfoils"] {
        assert!(!column.contains(request), "{column}");
    }
    let equal = rect_of(&h, "Equal weights").center();
    assert_eq!(tooltips_at(&mut h, equal), ["A mix needs two airfoils"]);
    // One: another is asked for.
    h.state_mut().choose_airfoil(keys[0]);
    h.run_steps(3);
    assert!(painted(&h, "A mix needs two airfoils: add another"), "{}", said(&h));
    assert_eq!(tooltips_at(&mut h, equal), ["A mix needs two airfoils: add another"]);
    // One without a fit of the group: none is mixed, and its notice says why.
    h.state_mut().remove_chosen(0);
    h.state_mut().choose_airfoil(keys[2]);
    h.run_steps(3);
    assert!(!said(&h).contains("add another"), "{}", said(&h));
}

/// Two fits that do not mix (their parameters run over other lengths): the
/// Mix group and the foot give the reason, and do not ask for two airfoils
/// (review finding 616).
#[test]
fn a_mix_that_fails_gives_its_reason() {
    let mut h = three_mixed();
    let (number, _) = stored(&mut h);
    let source = h.state().mix_fit(1).unwrap();
    {
        let app = h.state_mut();
        let file = app.projects.file.as_mut().unwrap();
        let run = file.runs.iter_mut().find(|r| r.number == source).unwrap();
        std::sync::Arc::make_mut(run).result.section_knots.iter_mut().flatten().for_each(|k| *k *= 2.0);
        app.projects.touch();
    }
    h.run_steps(3);
    let why = h.state_mut().mix_why_not().expect("no mix");
    assert!(why.starts_with("These fits do not mix: "), "{why}");
    let column = h.state().sidebar_rect;
    let texts: Vec<String> = texts_in(&h, column).into_iter().map(|t| t.0.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
    assert_eq!(texts.iter().filter(|t| **t == why).count(), 2, "the Mix group and the foot: {texts:?}");
    assert!(!texts.iter().any(|t| t.contains("two airfoils")), "{texts:?}");
    assert!(h.state().projects.run(number).is_some());
}

/// The foot of a mix that differs from its run says that and no cause: so it
/// is true of another group looked at too. A name typed that another airfoil
/// has got since is no difference (review finding 562).
#[test]
fn the_foot_of_a_mix_that_differs_is_true_of_every_cause() {
    let mut h = three_mixed();
    h.state_mut().mix.name = "naca0018".into();
    let (number, _) = stored(&mut h);
    let differs = format!("This mix differs from run {number} as the project has it");
    // Another airfoil takes the name typed.
    h.state_mut().new_naca_airfoil("0018", 41, true);
    h.run_steps(3);
    assert_eq!(h.state().projects.airfoils().iter().filter(|a| a.outline.display_name() == "naca0018").count(), 2);
    assert!(h.query_by_label(&format!("In the project as run {number}, naca0018")).is_some());
    assert!(h.query_by_role_and_label(Role::Button, "Update mix").is_none());
    // Only the weights differ, as after an undo the project refused.
    let chosen = &mut h.state_mut().mix.chosen;
    (chosen[0].weight, chosen[1].weight) = (chosen[0].weight + 0.1, chosen[1].weight - 0.1);
    h.run_steps(3);
    assert!(h.query_by_label(&differs).is_some());
    assert!(h.query_by_role_and_label(Role::Button, "Update mix").is_some());
}

/// Deletes `rows` in Fitting, airfoils from the project, and goes back to
/// Mixing.
fn deleted_in_fitting(h: &mut Harness<'static, App>, rows: &[Row]) {
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().delete_rows(&rows.iter().copied().collect(), rows.iter().any(|r| matches!(r, Row::Airfoil(_))));
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
}

/// The airfoils in the list of the mix on the sheet, and the names of its
/// sources that are gone.
fn listed_sources(h: &Harness<'static, App>) -> (Vec<AirfoilKey>, Vec<String>) {
    let mix = &h.state().mix;
    (mix.chosen.iter().map(|c| c.airfoil).collect(), mix.missing.iter().map(|m| m.name.clone()).collect())
}

/// A mix deleted in Fitting leaves an empty draft in Mixing, its typed name
/// with it: no step of the history, so one Undo brings back what it mixed,
/// and what could be taken again still can (review finding 156).
#[test]
fn a_named_mix_deleted_in_fitting_makes_no_step() {
    let mut h = three_mixed();
    h.state_mut().mix.name = "Root".into();
    let (number, _) = stored(&mut h);
    assert!(h.state_mut().set_mix_locked(0, true));
    assert!(h.state_mut().set_mix_locked(0, false));
    h.state_mut().mix_undo();
    h.run_steps(2);
    assert!(h.state().mix.can_redo());
    deleted_in_fitting(&mut h, &[Row::Run(number)]);
    assert!(h.state().mix.is_empty() && h.state().mix.name.is_empty());
    assert_eq!(h.state().mix.undo_text(), "&Undo new mix");
    assert!(h.state().mix.can_redo(), "what could be taken again is kept");
    h.state_mut().mix_undo();
    h.run_steps(3);
    assert_eq!((h.state().mix.chosen.len(), h.state().mix.name.as_str()), (3, "Root"), "one step back");
}

/// A source that is itself a mix, renamed since, is listed as gone under
/// the name it had last when it is deleted, and is back in its place when it
/// is restored, also under another name (review finding 157).
#[test]
fn a_renamed_source_deleted_is_listed_and_comes_back() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    let (first, first_key) = {
        let run = another(&mut h, &keys[..2]);
        (run, h.state().projects.run(run).unwrap().airfoil)
    };
    let second = another(&mut h, &[first_key, keys[2]]);
    let stored_name = name_of(&h, first);
    h.state_mut().adjust_mix(first);
    h.state_mut().mix.name = "Root".into();
    assert_eq!(stored(&mut h).0, first);
    assert_ne!(stored_name, "Root");
    h.state_mut().adjust_mix(second);
    h.run_steps(3);
    assert_eq!(listed_sources(&h), (vec![first_key, keys[2]], vec![]));
    h.state_mut().delete_mix(first);
    h.run_steps(3);
    assert_eq!(listed_sources(&h), (vec![keys[2]], vec!["Root".to_string()]));
    assert!(h.query_by_label_contains("Root is no longer in the project: left out of the mix").is_some());
    h.state_mut().mix_undo();
    h.run_steps(3);
    assert_eq!(listed_sources(&h), (vec![first_key, keys[2]], vec![]));
    // Deleted in Fitting, its name taken by another meanwhile.
    deleted_in_fitting(&mut h, &[Row::Airfoil(first_key)]);
    assert_eq!(listed_sources(&h), (vec![keys[2]], vec!["Root".to_string()]));
    another(&mut h, &keys[1..]);
    h.state_mut().mix.name = "Root".into();
    stored(&mut h);
    h.state_mut().adjust_mix(second);
    h.run_steps(3);
    h.state_mut().restore_deleted_runs();
    h.run_steps(3);
    assert_eq!(name_of(&h, first), "Root (2)");
    assert_eq!(listed_sources(&h), (vec![first_key, keys[2]], vec![]), "found by its run");
}

/// Of two sources whose airfoils have one name, the one that is gone is the
/// one listed, and its lock is its own (review finding 157).
#[test]
fn of_two_sources_of_one_name_the_one_gone_is_listed() {
    let (mut h, keys) = three_airfoils();
    fit_new_naca(&mut h, "0012", 61);
    let twin = h.state().projects.airfoils().last().unwrap().key;
    assert_eq!(h.state().projects.airfoil_name(twin), h.state().projects.airfoil_name(keys[1]));
    h.state_mut().set_mode(Mode::Mixing);
    another(&mut h, &[keys[0], keys[1], twin]);
    assert!(h.state_mut().set_mix_weight(0, 0.5));
    assert!(h.state_mut().set_mix_weight(1, 0.2));
    let (number, _) = stored(&mut h);
    let weights = weights(h.state());
    assert!(h.state_mut().set_mix_locked(2, true));
    stored(&mut h);
    let locks = |h: &Harness<'static, App>| h.state().projects.run(number).unwrap().sources().unwrap().iter().map(|s| s.locked).collect::<Vec<_>>();
    assert_eq!(locks(&h), [false, false, true]);
    assert!(h.state_mut().set_mix_locked(2, false));
    deleted_in_fitting(&mut h, &[Row::Airfoil(twin)]);
    assert_eq!(listed_sources(&h), (keys[..2].to_vec(), vec!["naca0012".to_string()]));
    assert_eq!(h.state().mix.missing[0].weight, weights[2].0, "the second of the two");
    h.state_mut().restore_deleted_runs();
    h.run_steps(3);
    assert_eq!(listed_sources(&h), (vec![keys[0], keys[1], twin], vec![]));
    assert_eq!(stored(&mut h).0, number);
}

/// A source's airfoil removed and made again is the mix's again by its name,
/// on the sheet as in the mix opened anew; the one removed, restored, takes
/// its place back (review finding 157).
#[test]
fn an_airfoil_made_again_is_the_mix_s_again() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    let (number, _) = stored(&mut h);
    let chosen = h.state().mix.chosen.clone();
    deleted_in_fitting(&mut h, &[Row::Airfoil(keys[1])]);
    assert_eq!(listed_sources(&h), (vec![keys[0], keys[2]], vec!["naca0012".to_string()]));
    h.state_mut().set_mode(Mode::Fitting);
    fit_new_naca(&mut h, "0012", 41);
    let again = h.state().projects.airfoils().last().unwrap().key;
    assert_ne!(again, keys[1]);
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    let on_sheet = listed_sources(&h);
    assert_eq!(on_sheet, (vec![keys[0], again, keys[2]], vec![]));
    let gone = format!("The fit of naca0012 that run {number} mixed is no longer in the project");
    assert!(h.query_by_label_contains(&gone).is_some());
    h.state_mut().new_mix();
    h.state_mut().adjust_mix(number);
    h.run_steps(3);
    assert_eq!(listed_sources(&h), on_sheet, "opened anew");
    h.state_mut().restore_deleted_runs();
    h.run_steps(3);
    assert_eq!(h.state().mix.chosen, chosen);
    assert_eq!(stored(&mut h).0, number);
}

/// A copy of a copy takes the next number, not a second one, whether the
/// name is typed or blended (review finding 158).
#[test]
fn a_copy_of_a_copy_takes_the_next_number() {
    for name in ["Root", ""] {
        let mut h = three_mixed();
        h.state_mut().mix.name = name.into();
        let (first, _) = stored(&mut h);
        let name = name_of(&h, first);
        h.state_mut().duplicate_mix(first);
        for k in 2..4 {
            let (copy, _) = stored(&mut h);
            assert_eq!(name_of(&h, copy), format!("{name} ({k})"));
            h.state_mut().duplicate_mix(copy);
        }
    }
}

/// Adjust mix of the mix that is on the sheet as the project holds it, or of
/// one it would show the same, goes to it without a step, so Undo takes back
/// the last change; where the sheet shows another group it is a step that
/// brings back the mix's own (review finding 160).
#[test]
fn adjust_mix_of_the_mix_on_the_sheet_is_no_step() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    assert!(h.state_mut().set_mix_weight(0, 0.5));
    let (number, _) = stored(&mut h);
    assert!(h.state_mut().set_mix_weight(0, 0.7));
    h.state_mut().mix_undo();
    h.run_steps(2);
    for gone in [false, true] {
        if gone {
            deleted_in_fitting(&mut h, &[Row::Airfoil(keys[1])]);
        }
        h.get_by_role_and_label(Role::Button, "Show in project").click();
        h.run_steps(3);
        assert_eq!(h.state().mode, Mode::Fitting);
        h.get_by_role_and_label(Role::Button, "Adjust mix").click();
        h.run_steps(3);
        assert_eq!((h.state().mode, h.state().mix.undo_text().as_str()), (Mode::Mixing, "&Undo weights"), "gone: {gone}");
        assert!(h.state().mix.can_redo(), "gone: {gone}");
        assert!(h.state().status.starts_with(&format!("Adjusting mix {number}, ")), "{}", h.state().status);
    }
    h.state_mut().restore_deleted_runs();
    h.run_steps(3);
    // Another group looked at: the mix's own again, one step.
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().switch_airfoil(keys[1]);
    h.state_mut().settings.sections.value.set(3);
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(2);
    let own = h.state().mix_group().unwrap();
    let other = h.state().mix_groups().into_iter().map(|(g, _)| g).find(|g| *g != own).expect("a second group");
    h.state_mut().set_mix_group(other);
    h.state_mut().adjust_mix(number);
    assert_eq!((h.state().mix_group(), h.state().mix.undo_text()), (Some(own), format!("&Undo adjust mix {number}")));
    h.state_mut().mix_undo();
    assert_eq!(h.state().mix_group(), Some(other));
}

/// The notice that a source's fit is gone and its newest is mixed stands
/// also after the project is saved and opened again (review finding 161).
#[test]
fn a_fit_gone_is_noted_after_a_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let (mut h, path) = three_mixed_saved(dir.path());
    let key = h.state().mix.chosen[0].airfoil;
    let older = h.state().mix_fits_of(key)[1];
    h.state_mut().set_mix_runs(&[(0, older)]);
    let (number, _) = stored(&mut h);
    deleted_in_fitting(&mut h, &[Row::Run(older)]);
    let notice = format!("The fit of naca2412 that run {number} mixed is no longer in the project: its newest fit of the group is mixed in its place");
    assert!(h.query_by_label_contains(&notice).is_some());
    h.state_mut().on_save_project();
    h.run_steps(2);
    let mut h = harness();
    crate::test_support::open_and_wait(&mut h, &path);
    h.state_mut().adjust_mix(number);
    h.run_steps(3);
    assert!(h.query_by_label_contains(&notice).is_some(), "after the reopen");
    // Its fit chosen, the notice goes.
    let newest = h.state().mix_fit(0).unwrap();
    h.state_mut().set_mix_runs(&[(0, newest)]);
    h.run_steps(2);
    assert!(h.query_by_label_contains(&notice).is_none());
}

/// A source whose fit is gone does not take the airfoil of another source
/// that has its name: it is listed, left out of the mix, with the notice
/// that says why, as while the mix stays on the sheet; that its newest fit is
/// mixed is not said where it has none (review finding 162).
#[test]
fn a_source_does_not_take_another_s_airfoil_of_its_name() {
    let (mut h, keys) = three_airfoils();
    fit_new_naca(&mut h, "0012", 61);
    let twin = h.state().projects.airfoils().last().unwrap().key;
    h.state_mut().set_mode(Mode::Mixing);
    let sources = vec![keys[0], keys[1], twin];
    let number = another(&mut h, &sources);
    let other = another(&mut h, &[keys[0], twin]);
    let fit = h.state().mix_fits_of(keys[1])[0];
    deleted_in_fitting(&mut h, &[Row::Run(fit)]);
    let left_out = |h: &Harness<'static, App>| {
        assert_eq!(listed_sources(h), (sources.clone(), vec![]));
        assert_eq!(h.state().mix_unfitted(), [1]);
        assert!(h.query_by_label_contains("1 of 3 airfoils has no fit with degree").is_some());
        assert!(h.query_by_label_contains("is mixed in its place").is_none());
    };
    h.state_mut().adjust_mix(number);
    h.run_steps(3);
    left_out(&h);
    // The fit deleted while the mix is on the sheet.
    h.state_mut().restore_deleted_runs();
    h.run_steps(3);
    assert!(h.state().mix_unfitted().is_empty());
    deleted_in_fitting(&mut h, &[Row::Run(fit)]);
    left_out(&h);
    // Its airfoil gone too: listed as gone.
    h.state_mut().adjust_mix(other);
    deleted_in_fitting(&mut h, &[Row::Airfoil(keys[1])]);
    h.state_mut().adjust_mix(number);
    h.run_steps(3);
    assert_eq!(listed_sources(&h), (vec![keys[0], twin], vec!["naca0012".to_string()]));
}

/// A blended name stays a blended one in a mix opened with a source gone: the
/// Name field stays empty, and the name follows the airfoils when the mix is
/// updated (review finding 163).
#[test]
fn a_blended_name_stays_blended_where_a_source_is_gone() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    let (number, _) = stored(&mut h);
    let old = name_of(&h, number);
    another(&mut h, &[keys[0], keys[2]]);
    assert!(h.state_mut().set_mix_weight(0, 0.9));
    deleted_in_fitting(&mut h, &[Row::Airfoil(keys[1])]);
    h.state_mut().adjust_mix(number);
    h.run_steps(3);
    assert_eq!(h.state().mix.name, "", "nobody typed it");
    h.get_by_role_and_label(Role::Button, "Update mix").click();
    h.run_steps(3);
    assert_eq!(stored(&mut h).0, number);
    let now = name_of(&h, number);
    assert!(now != old && now.starts_with(&h.state().blended_mix_name()), "{now}");
}

/// A mix made of the one on the sheet, also by another mix, cannot be added
/// to it: the list says why (review finding 165).
#[test]
fn a_mix_made_of_the_mix_is_not_added_to_it() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    let first = another(&mut h, &keys[..2]);
    let of = |h: &Harness<'static, App>, n: u32| h.state().projects.run(n).unwrap().airfoil;
    let (first_key, mut made) = (of(&h, first), vec![]);
    for from in [first_key, keys[0]] {
        let last = made.last().copied().unwrap_or(from);
        let next = another(&mut h, &[last, keys[2]]);
        made.push(of(&h, next));
    }
    h.state_mut().adjust_mix(first);
    h.run_steps(3);
    let before = h.state().projects.run(first).cloned();
    for &key in &made {
        assert_eq!(h.state().mix_add_refusal(key).as_deref(), Some("Made of this mix"));
        assert!(!h.state_mut().choose_airfoil(key));
    }
    assert_eq!(h.state().mix.chosen.len(), 2);
    assert_eq!(h.state().projects.run(first), before.as_ref());
    // The other way they are sources.
    h.state_mut().new_mix();
    assert_eq!(h.state().mix_add_refusal(made[0]), None);
}

/// The smooth fits a notice offers are none made of the mix on the sheet,
/// also where another mix, opened just before it, is offered them (review
/// finding 165).
#[test]
fn a_smooth_fit_made_of_the_mix_is_not_offered() {
    let mut h = three_mixed();
    let keys: Vec<_> = h.state().mix.chosen.iter().map(|c| c.airfoil).collect();
    let airfoil_of = |h: &Harness<'static, App>, n: u32| h.state().projects.run(n).unwrap().airfoil;
    let first = another(&mut h, &keys[..2]);
    let first_key = airfoil_of(&h, first);
    let made = another(&mut h, &[first_key, keys[2]]);
    let made_key = airfoil_of(&h, made);
    // A newer fit of its airfoil, joined with G0.
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().switch_airfoil(made_key);
    h.state_mut().settings.continuity.geometric = true;
    h.state_mut().on_fit();
    finish(&mut h);
    let rough = h.state().shown_run().unwrap();
    h.state_mut().set_mode(Mode::Mixing);
    let other = another(&mut h, &[keys[0], made_key]);
    h.state_mut().set_mix_runs(&[(1, rough)]);
    assert_eq!(stored(&mut h).0, other);
    h.state_mut().adjust_mix(first);
    let any = h.state().mix_group().unwrap().any();
    h.state_mut().set_mix_group(any);
    assert!(h.state_mut().choose_airfoil(made_key));
    assert_eq!(stored(&mut h).0, first);
    assert_eq!(h.state().mix_fit(2), Some(rough));
    for (number, offered) in [(other, true), (first, false)] {
        h.state_mut().adjust_mix(number);
        h.run_steps(3);
        assert!(h.query_by_label_contains("not joined with C3").is_some(), "run {number}");
        assert_eq!(h.query_by_label("Mix their smooth fits").is_some(), offered, "run {number}");
    }
}

/// A refusal is said, not reported as an error: with only an empty draft in
/// the list, Delete says there is no mix to delete, and Update mix with
/// nothing mixed why not, with no error chime and nothing counted in the
/// message log. Review finding 354.
#[test]
fn a_refused_delete_or_update_of_a_mix_is_no_error() {
    use crate::messages::Kind;
    let (mut h, keys) = three_airfoils();
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    crate::chime::asked_for();
    let plain = |h: &Harness<'static, App>, said: &str| {
        let app = h.state();
        assert_eq!((app.status.as_str(), app.status_kind, app.messages.unseen_errors()), (said, Kind::Ordinary, 0));
        assert_eq!(crate::chime::asked_for(), []);
    };
    h.ctx.memory_mut(|m| m.request_focus(MIXES.focus()));
    h.run_steps(2);
    key(&mut h, egui::Key::A, egui::Modifiers::COMMAND);
    h.run_steps(2);
    key(&mut h, egui::Key::Delete, egui::Modifiers::NONE);
    h.run_steps(3);
    plain(&h, "No mix to delete");
    h.state_mut().set_status("");
    h.state_mut().change_mix(|mix, work| mix.update(work));
    let said = h.state().status.clone();
    assert!(!said.is_empty(), "why it cannot be updated");
    plain(&h, &said);
    // A mix of an airfoil being fitted.
    for key in keys {
        h.state_mut().choose_airfoil(key);
    }
    let (number, airfoil) = stored(&mut h);
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().switch_airfoil(airfoil);
    crate::test_support::start_held_fit(&mut h);
    let why = h.state().delete_mix_why_not(number).expect("its airfoil is being fitted");
    h.state_mut().set_mode(Mode::Mixing);
    h.state_mut().delete_mix(number);
    plain(&h, &why);
    assert!(h.state().projects.run(number).is_some(), "it stays");
    h.state_mut().cancel_now();
    finish(&mut h);
}

/// The view choice is a dropdown only where that makes room for the count:
/// in a window too narrow for the count even so, the segments stand as they
/// do without a count. Review finding 355.
#[test]
fn the_view_choice_is_a_dropdown_only_where_the_count_shows() {
    let (mut h, keys) = three_airfoils();
    h.state_mut().set_mode(Mode::Mixing);
    let mut dropdowns = 0;
    for width in (880..1300).step_by(20) {
        h.set_size(egui::vec2(width as f32, 420.0));
        for airfoils in [0, 2] {
            while h.state().mix.chosen.len() < airfoils {
                let next = keys[h.state().mix.chosen.len()];
                h.state_mut().choose_airfoil(next);
            }
            if airfoils == 0 {
                h.state_mut().new_mix();
            }
            h.run_steps(4);
            let log = h.state().regions.log.unwrap();
            let top = egui::Rect::from_min_size(log.min, egui::vec2(log.width(), size::BAR_HEIGHT));
            let segments = rects_of(&h, "Columns").iter().any(|r| top.contains(r.center()));
            let counted = texts_in(&h, top).iter().any(|t| t.0.chars().next().is_some_and(|c| c.is_ascii_digit()));
            if !segments {
                dropdowns += 1;
                assert!(counted, "{width}: a dropdown and no count, {:?}", texts_in(&h, top));
            }
        }
    }
    shot(&mut h, "mixes_bar");
    assert!(dropdowns > 0, "a width where only a dropdown leaves the count its room");
}

/// The chevron of an airfoil's fits is a drop-down's: it points the way the
/// menu will open, down or, at the window's foot, up, and back toward the
/// button while it is open. Review finding 356.
#[test]
fn the_fits_chevron_points_the_way_its_menu_opens() {
    use crate::ui_tests::chevron_points_up;
    let mut seen = std::collections::BTreeSet::new();
    let mut h = three_mixed();
    // Twelve fits: a menu that has no room below in a lower window.
    {
        let app = h.state_mut();
        let file = app.projects.file.as_mut().unwrap();
        for _ in 0..10 {
            let (number, run) = (file.take_run_number().unwrap(), (*file.runs[0]).clone());
            file.runs.push(std::sync::Arc::new(spline_airfoil_designer::project::Run { number, ..run }));
        }
        app.projects.touch();
    }
    let label = "Fit of naca2412";
    for height in (330..950).step_by(20).rev() {
        h.set_size(egui::vec2(1500.0, height as f32));
        h.run_steps(4);
        let column = h.state().regions.body;
        let Some(button) = rects_of(&h, label).into_iter().next().filter(|r| r.right() <= column.left() && r.bottom() < height as f32 - size::STATUS_HEIGHT) else { continue };
        let closed = chevron_points_up(&h, button);
        if closed.is_none() {
            // Scrolled out of its column's view.
            continue;
        }
        click_at(&mut h, button.center().x, button.center().y);
        h.run_steps(3);
        if !egui::Popup::is_any_open(&h.ctx) {
            // The button's middle is under the foot of its list.
            continue;
        }
        let menu = h.ctx.memory(|m| m.areas().visible_layer_ids()).into_iter().filter(|l| l.order == egui::Order::Foreground).filter_map(|l| h.ctx.memory(|m| m.area_rect(l.id))).last().expect("the menu");
        let above = menu.center().y < button.center().y;
        assert_eq!((closed, chevron_points_up(&h, button)), (Some(above), Some(!above)), "{height}");
        if seen.insert(above) {
            shot(&mut h, &format!("mix_fits_{above}"));
        }
        key(&mut h, egui::Key::Escape, egui::Modifiers::NONE);
        h.run_steps(3);
    }
    assert_eq!(seen.len(), 2, "below and above, {seen:?}");
}
