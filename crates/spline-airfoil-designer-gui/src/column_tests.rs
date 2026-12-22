//! Window tests of the left column, one frame for both modes
//! ([`crate::column`]).

use eframe::egui;
use egui_kittest::Harness;

use crate::app::App;
use crate::mixing::Mode;
use crate::ui_tests::{double_click_at, drag, finish, harness, harness_of, key, painted_text_colors, painted_texts, three_airfoils};

const NONE: egui::Modifiers = egui::Modifiers::NONE;

/// The left column's width, as the body beside it begins there.
fn width(h: &Harness<'static, App>) -> f32 {
    h.state().regions.body.left()
}

/// The least width of the column in the language shown, its default.
fn least(h: &Harness<'static, App>) -> f32 {
    crate::theme::SettingsGrid::of(&h.ctx).sidebar_min()
}

/// Tab scrolls the control it goes to into view, in the mix column as in
/// the settings column. Review finding 458.
#[test]
fn tab_brings_a_control_of_the_left_column_into_view_in_both_modes() {
    for mode in [Mode::Fitting, Mode::Mixing] {
        let (mut h, keys) = three_airfoils();
        h.state_mut().on_fit();
        finish(&mut h);
        h.state_mut().set_mode(mode);
        for k in keys.into_iter().filter(|_| mode == Mode::Mixing) {
            h.state_mut().choose_airfoil(k);
        }
        h.set_size(egui::vec2(1000.0, 420.0));
        h.run_steps(5);
        let mut stops = std::collections::HashSet::new();
        for _ in 0..60 {
            key(&mut h, egui::Key::Tab, NONE);
            h.run_steps(2);
            let Some(at) = h.ctx.memory(|m| m.focused()).and_then(|id| h.ctx.read_response(id)) else { continue };
            if at.rect.right() < width(&h) - 4.0 && at.rect.top() > 60.0 {
                assert!(at.interact_rect.expand(0.5).contains_rect(at.rect), "{mode:?}: {:?} shows {:?}", at.rect, at.interact_rect);
                stops.insert(at.id);
            }
        }
        // In Mixing the three rows' lock and remove among them.
        assert!(stops.len() >= 12, "{mode:?}: {} controls", stops.len());
    }
}

/// Each mode's column stays scrolled where it was left. Review finding
/// 458.
#[test]
fn a_look_at_mixing_leaves_the_settings_scrolled_where_they_were() {
    let mut h = harness_of(1000.0, 420.0);
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.run_steps(3);
    let goal = |h: &Harness<'static, App>| h.state().settings_rows.iter().find(|(l, _)| l == "Goal").expect("the Goal row").1.label.top();
    let at_top = goal(&h);
    h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(100.0, 200.0)));
    h.input_mut().events.push(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, -3.0), modifiers: NONE, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel });
    h.run_steps(60);
    let scrolled = goal(&h);
    assert!(scrolled < at_top - 20.0, "{scrolled} from {at_top}");
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    h.state_mut().set_mode(Mode::Fitting);
    h.run_steps(3);
    assert_eq!(goal(&h), scrolled);
}

/// The column has the least width of the language shown until its edge is
/// dragged, in both modes: nothing is stored of a default, so German's
/// wider one is not kept in English. Dragged, its width is one for both
/// modes and kept; a double-click on the edge gives the default back.
/// Review finding 484.
#[test]
fn the_left_column_keeps_a_width_only_once_dragged() {
    use crate::i18n::Language;
    for mode in [Mode::Fitting, Mode::Mixing] {
        let mut h = harness();
        h.state_mut().set_mode(mode);
        h.run_steps(3);
        let kept = |h: &Harness<'static, App>| Some(h.state().store.float("panels/sidebar_width", -1.0) as f32).filter(|w| *w > 0.0);
        let english = least(&h);
        assert_eq!((width(&h), kept(&h)), (english, None), "{mode:?}");
        h.state_mut().set_language(Language::German);
        h.run_steps(4);
        let german = least(&h);
        assert!(german > english + 4.0, "{german} over {english}");
        assert_eq!((width(&h), kept(&h)), (german, None), "{mode:?}");
        h.state_mut().set_language(Language::English);
        h.run_steps(4);
        assert_eq!((width(&h), kept(&h)), (english, None), "{mode:?}");
        // Dragged and let go, then the other mode.
        drag(&mut h, egui::pos2(english, 500.0), egui::pos2(english + 40.0, 500.0));
        h.run_steps(2);
        let wide = width(&h);
        assert!((wide - english - 40.0).abs() < 2.0 && kept(&h) == Some(wide), "{mode:?}: {wide}, {:?}", kept(&h));
        h.state_mut().set_mode(if mode == Mode::Fitting { Mode::Mixing } else { Mode::Fitting });
        h.run_steps(3);
        assert_eq!(width(&h), wide);
        double_click_at(&mut h, wide, 500.0);
        h.run_steps(4);
        assert_eq!((width(&h), kept(&h)), (english, None), "{mode:?}: the default");
    }
}

/// The label of a control that is not available is in the disabled grey in
/// the mix column too: Spline, while the project has no fit. Review finding
/// 501.
#[test]
fn the_spline_label_dims_while_there_are_no_fits() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    let color = |h: &Harness<'static, App>, label: &str| painted_text_colors(h).into_iter().find(|(t, _)| t == label).unwrap_or_else(|| panic!("no {label}")).1;
    let p = h.state().palette.clone();
    assert_eq!((color(&h, "Spline"), color(&h, "Name")), (p.disabled, p.ink));
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    assert_eq!((color(&h, "Spline"), color(&h, "Name")), (p.ink, p.ink));
}
