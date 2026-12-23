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
