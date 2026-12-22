//! What the pointer and the keys do to the table the log and the list of
//! the mixes share (`grid.rs`), in the real window.

use eframe::egui;
use egui_kittest::Harness;

use crate::app::App;
use crate::explorer::Row;
use crate::key_owner_tests::three_fits;
use crate::ui_tests::{append_runs, key, run_cell};

const NONE: egui::Modifiers = egui::Modifiers::NONE;

fn button(pos: egui::Pos2, button: egui::PointerButton, pressed: bool, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::PointerButton { pos, button, pressed, modifiers }
}

/// A click on the row of run `number`, `modifiers` held.
fn click_run(h: &mut Harness<'static, App>, number: u32, with: egui::PointerButton, modifiers: egui::Modifiers) {
    let at = run_cell(h, &number.to_string()).unwrap_or_else(|| panic!("run {number} is not in view")).center();
    h.input_mut().events.extend([egui::Event::ModifiersChanged(modifiers), egui::Event::PointerMoved(at)]);
    h.run_steps(1);
    for pressed in [true, false] {
        h.input_mut().events.push(button(at, with, pressed, modifiers));
        h.run_steps(1);
    }
    h.input_mut().events.push(egui::Event::ModifiersChanged(NONE));
    h.run_steps(2);
}

fn selected(h: &Harness<'static, App>) -> Vec<Row> {
    h.state().projects.selected.iter().copied().collect()
}

/// The keys start from the row with the focus border: after a fit, with no
/// row clicked, that is the shown run's. Up goes to the run above it, Left
/// to its airfoil, Shift+Up selects from it, and in the Columns view Left
/// goes to the run before it. Review finding 80.
#[test]
fn the_keys_start_from_the_row_with_the_focus_border() {
    let after_the_fits = |columns: bool| {
        let mut h = three_fits();
        h.state_mut().set_log_view(usize::from(columns));
        h.ctx.memory_mut(|m| m.request_focus(crate::log::table_focus()));
        h.run_steps(3);
        assert_eq!((h.state().explorer.grid.current, h.state().shown_run()), (None, Some(3)), "no row was clicked");
        h
    };
    let mut h = after_the_fits(false);
    key(&mut h, egui::Key::ArrowUp, NONE);
    h.run_steps(2);
    assert_eq!((selected(&h), h.state().shown_run()), (vec![Row::Run(2)], Some(2)));
    let mut h = after_the_fits(false);
    key(&mut h, egui::Key::ArrowUp, egui::Modifiers::SHIFT);
    h.run_steps(2);
    assert_eq!(selected(&h), [Row::Run(2), Row::Run(3)]);
    let mut h = after_the_fits(false);
    key(&mut h, egui::Key::ArrowLeft, NONE);
    h.run_steps(2);
    assert!(matches!(h.state().explorer.grid.current, Some(Row::Airfoil(_))), "{:?}", h.state().explorer.grid.current);
    let mut h = after_the_fits(true);
    key(&mut h, egui::Key::ArrowLeft, NONE);
    h.run_steps(2);
    assert_eq!((selected(&h), h.state().shown_run()), (vec![Row::Run(2)], Some(2)));
}

/// Shift+click where the row clicked last is gone, or a filter hides it,
/// selects the row clicked, and the next Shift+click extends from there.
/// Review finding 105.
#[test]
fn shift_click_starts_anew_where_its_first_row_is_not_listed() {
    let primary = egui::PointerButton::Primary;
    let mut h = three_fits();
    append_runs(&mut h, 2);
    h.run_steps(2);
    click_run(&mut h, 2, primary, NONE);
    let app = h.state_mut();
    app.explorer.grid.filters.excluded.insert(crate::runs::RUN_COLUMN, ["2".to_string()].into());
    app.filters_changed();
    h.run_steps(2);
    assert_eq!(selected(&h), [], "run 2 is out of sight");
    click_run(&mut h, 3, primary, egui::Modifiers::SHIFT);
    assert_eq!(selected(&h), [Row::Run(3)]);
    click_run(&mut h, 5, primary, egui::Modifiers::SHIFT);
    assert_eq!(selected(&h), [Row::Run(3), Row::Run(4), Row::Run(5)]);
}
