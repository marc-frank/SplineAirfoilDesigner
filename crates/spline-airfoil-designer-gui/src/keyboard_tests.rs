//! What the keyboard reaches and what a screen reader is told, in the real
//! window: every Tab stop has a name, lists and tables are walked to their
//! ends by the keys, and what only a field uses is dead only in a field.

use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;

use crate::app::App;
use crate::dialogs::Dialog;
use crate::mixing::Mode;
use crate::ui_tests::{append_runs, copied, drag, finish, harness, key, rects_of, small_project, three_airfoils};
use egui::accesskit::{Role, Toggled};

const NONE: egui::Modifiers = egui::Modifiers::NONE;
const SHIFT: egui::Modifiers = egui::Modifiers::SHIFT;

/// The control with the keys: its id, its place and the part of it shown.
fn focused(h: &Harness<'static, App>) -> Option<(egui::Id, egui::Rect, egui::Rect)> {
    let id = h.ctx.memory(|m| m.focused())?;
    let r = h.ctx.read_response(id)?;
    Some((id, r.rect, r.interact_rect))
}

/// The role and the name a screen reader is given of the control with the
/// keys.
fn spoken(h: &Harness<'static, App>) -> Option<(Role, String)> {
    let n = h.root().children_recursive().find(|n| n.accesskit_node().is_focused())?;
    let n = n.accesskit_node();
    Some((n.role(), n.label().or(n.value()).unwrap_or_default().to_string()))
}

/// Walks by Tab until it comes round: the role and name of each stop.
fn walk(h: &mut Harness<'static, App>) -> Vec<(Role, String)> {
    h.ctx.memory_mut(|m| if let Some(id) = m.focused() { m.surrender_focus(id) });
    let (mut seen, mut stops): (Vec<egui::Id>, Vec<(Role, String)>) = (Vec::new(), Vec::new());
    for _ in 0..300 {
        key(h, egui::Key::Tab, NONE);
        h.run_steps(1);
        let Some(id) = h.ctx.memory(|m| m.focused()) else { continue };
        if seen.contains(&id) {
            return stops;
        }
        seen.push(id);
        stops.push(spoken(h).unwrap_or((Role::Unknown, String::new())));
    }
    panic!("Tab does not come round: {stops:?}");
}

/// Every shape painted last, in the order painted.
fn shapes(h: &Harness<'static, App>) -> Vec<egui::Shape> {
    fn flat(shape: &egui::Shape, out: &mut Vec<egui::Shape>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| flat(s, out)),
            other => out.push(other.clone()),
        }
    }
    let mut out = Vec::new();
    h.output().shapes.iter().for_each(|c| flat(&c.shape, &mut out));
    out
}

/// A menu's item that can be checked says whether it is; one that cannot
/// says nothing of it. Review finding 398.
#[test]
fn a_menu_item_says_whether_it_is_checked() {
    let mut h = small_project(1500.0, 950.0);
    for shown in [true, false] {
        h.state_mut().set_explorer_visible(shown);
        h.run_steps(2);
        key(&mut h, egui::Key::V, egui::Modifiers::ALT);
        h.run_steps(3);
        let state = |label: &str| h.get_by_role_and_label(Role::Button, label).accesskit_node().toggled();
        assert_eq!(state("Project explorer"), Some(if shown { Toggled::True } else { Toggled::False }));
        assert_eq!((state("Fitting"), state("Mixing")), (Some(Toggled::True), Some(Toggled::False)));
        key(&mut h, egui::Key::Escape, NONE);
        h.run_steps(2);
    }
    key(&mut h, egui::Key::F, egui::Modifiers::ALT);
    h.run_steps(3);
    // (The side bar's Open icon has the item's name.)
    assert!(h.get_all_by_role_and_label(Role::Button, "Open...").all(|n| n.accesskit_node().toggled().is_none()));
}

/// The load window's preview marks the points left out with crosses and the
/// mistakes left in with rings. Review finding 414.
#[test]
fn the_preview_tells_points_left_out_by_shape() {
    let mut h = harness();
    // The leading edge written twice.
    h.state_mut().paste_text("t\n1 0\n0.75 0.03\n0.5 0.05\n0.25 0.055\n0.1 0.04\n0 0\n0 0\n0.1 -0.04\n0.25 -0.055\n0.5 -0.05\n0.75 -0.03\n1 0\n");
    h.run_steps(4);
    let (alert, pencil) = (h.state().palette.alert, h.state().palette.pencil);
    let mark = |stroke: &egui::Stroke, color| stroke.width == 1.5 && stroke.color == color;
    let marks = |h: &Harness<'static, App>, color| {
        let shapes = shapes(h);
        let rings = shapes.iter().filter(|s| matches!(s, egui::Shape::Circle(c) if mark(&c.stroke, color))).count();
        let strokes = shapes.iter().filter(|s| matches!(s, egui::Shape::LineSegment { stroke, .. } if mark(stroke, color))).count();
        (rings, strokes)
    };
    assert_eq!(marks(&h, alert), (0, 2), "one cross of two strokes on the point left out");
    if let Some(Dialog::ReadReport(r)) = &mut h.state_mut().dialog {
        r.accept[0] = false;
    }
    h.run_steps(2);
    assert_eq!(marks(&h, alert), (0, 0));
    assert_eq!(marks(&h, pencil).0, 1, "a ring on the mistake left in");
}
