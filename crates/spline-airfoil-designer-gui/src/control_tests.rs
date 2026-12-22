//! What the shared controls of `widgets.rs` do in the real window.

use eframe::egui;
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;

use crate::app::App;
use crate::mixing::Mode;
use crate::mixing_tests::tooltips_at;
use crate::ui_tests::{finish, harness_of, naca_airfoils, rects_of, three_airfoils};

/// The tooltips at `at`, their texts together.
fn tip_at(h: &mut Harness<'static, App>, at: egui::Pos2) -> String {
    tooltips_at(h, at).join("\n")
}

/// Where the control of the settings row `label` is.
fn control(h: &Harness<'static, App>, label: &str) -> egui::Rect {
    h.state().settings_rows.iter().find(|(l, _)| l == label).map(|(_, r)| r.control).unwrap_or_else(|| panic!("no settings row {label:?}"))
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
