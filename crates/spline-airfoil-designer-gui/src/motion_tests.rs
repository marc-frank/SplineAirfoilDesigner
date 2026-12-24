//! The movements of the window: what is chosen, opened or shown goes to its
//! place in the Transitions time, a frame a sixtieth of a second here, and
//! is there at once where that is 0.

use eframe::egui;
use egui_kittest::Harness;

use crate::app::{App, DEFAULT_TRANSITION_MS};
use crate::test_support::{fit_new_naca, leaves, menu_item, painted_text_shapes, popup_layers};
use crate::theme::size;
use crate::ui_tests::{click_at, fills, finish, rects_of, window};

/// A window whose clock goes on by a sixtieth of a second a frame, with a
/// fitted airfoil, whose transitions take `ms`.
fn moving(ms: u64) -> Harness<'static, App> {
    let mut h = window(Harness::builder().with_size([1500.0, 950.0]).with_step_dt(1.0 / 60.0));
    fit_new_naca(&mut h, "2412", 41);
    finish(&mut h);
    h.state_mut().transition_ms = ms;
    h.run_steps(30);
    h
}

/// How many frames a way of `ms` can take, the one it begins in and the one
/// it ends in with it.
fn frames(ms: u64) -> usize {
    (ms * 60 / 1000) as usize + 3
}

/// Runs frames and looks at what `at` says after each: it goes from
/// `before` to `after` without turning back or going past, is on its way at
/// least twice, slows down, and stays there after `ms`.
fn goes(h: &mut Harness<'static, App>, what: &str, ms: u64, before: f32, after: f32, at: impl Fn(&Harness<'static, App>) -> f32) {
    let mut places = vec![before];
    for _ in 0..frames(ms) + 3 {
        h.run_steps(1);
        places.push(at(h));
    }
    let toward = (after - before).signum();
    let steps: Vec<f32> = places.windows(2).map(|w| (w[1] - w[0]) * toward).collect();
    assert!(before != after && steps.iter().all(|s| *s >= -0.01), "{what} turns back: {places:?} from {before} to {after}");
    assert!((places[places.len() - 4..]).iter().all(|p| (p - after).abs() < 0.01), "{what} is there in time: {places:?} to {after}");
    let under_way = places.iter().filter(|p| (*p - before).abs() > 0.01 && (*p - after).abs() > 0.01).count();
    if ms == 0 {
        assert_eq!(under_way, 0, "{what} is there at once: {places:?}");
        return;
    }
    assert!(under_way >= 2, "{what} is seen to move: {places:?}");
    let first = steps.iter().position(|s| *s > 0.01).unwrap();
    let last = steps.iter().rposition(|s| *s > 0.01).unwrap();
    assert!(steps[first..=last].iter().copied().fold(0.0, f32::max) > steps[last], "{what} slows down: {places:?}");
}

/// The marker, in ink, of the choice whose option `name` is.
fn marker(h: &Harness<'static, App>, name: &str) -> egui::Rect {
    let row = rects_of(h, name)[0];
    let ink = h.state().palette.ink;
    let within = h.state().sidebar_rect;
    fills(h).into_iter().find(|(r, c)| *c == ink && within.contains_rect(*r) && r.width() > size::CONTROL_HEIGHT && (r.center().y - row.center().y).abs() < 1.0).expect("the marker").0
}

/// The marker of a choice slides to the option chosen and does not trail
/// behind the column as that scrolls.
#[test]
fn the_marker_of_a_choice_slides_to_the_option_chosen() {
    for ms in [DEFAULT_TRANSITION_MS, 0] {
        let mut h = moving(ms);
        let before = marker(&h, "Tolerance").left();
        let after = rects_of(&h, "Tolerance")[0].left() + size::TRACK_INSET;
        h.state_mut().settings.tolerance_goal = true;
        goes(&mut h, "the marker", ms, before, after, |h| marker(h, "Tolerance").left());
        h.set_size(egui::vec2(1500.0, 600.0));
        h.run_steps(30);
        let place = |h: &Harness<'static, App>| marker(h, "Tolerance").min - rects_of(h, "Tolerance")[0].min;
        let still = place(&h);
        let over = marker(&h, "Tolerance").center() + egui::vec2(0.0, 30.0);
        h.input_mut().events.push(egui::Event::PointerMoved(over));
        h.input_mut().events.push(crate::test_support::wheel_event(egui::vec2(0.0, -0.4)));
        for _ in 0..8 {
            h.run_steps(1);
            assert!((place(&h) - still).length() < 0.6, "{:?} in its row, not {still:?}", place(&h));
        }
    }
}

/// The side panels, the log, the trace and a section of the settings slide
/// open and shut, and what is beside them gives and takes the room.
#[test]
fn panels_and_sections_slide_open_and_shut() {
    type At = fn(&Harness<'static, App>) -> f32;
    type Set = fn(&mut App, bool);
    let parts: [(&str, Set, At); 5] = [
        ("the settings column", |app, on| app.set_sidebar_visible(on), |h| h.state().regions.sheet.left()),
        ("the report column", |app, on| app.set_report_column(on), |h| h.state().regions.profile.right()),
        ("the log", |app, on| app.set_explorer_visible(on), |h| h.state().regions.sheet.bottom()),
        ("the trace", |app, on| app.set_trace_folded(!on), |h| h.state().regions.legend.bottom()),
        ("the Curve section", |app, on| app.store.set_bool("settings/open/Curve", on), |h| rects_of(h, "Solver").into_iter().find(|r| h.state().sidebar_rect.contains(r.center())).unwrap().top()),
    ];
    for ms in [DEFAULT_TRANSITION_MS, 0] {
        let mut h = moving(ms);
        for (what, set, at) in parts {
            let open = at(&h);
            set(h.state_mut(), false);
            h.run_steps(40);
            let shut = at(&h);
            set(h.state_mut(), true);
            goes(&mut h, what, ms, shut, open, at);
            set(h.state_mut(), false);
            goes(&mut h, what, ms, open, shut, at);
            set(h.state_mut(), true);
            h.run_steps(40);
        }
    }
}

/// A menu fades in and grows out of the click that opened it, what is under
/// the pointer staying where it stays; and it is gone at once.
#[test]
fn a_menu_grows_from_where_it_was_clicked() {
    for ms in [DEFAULT_TRANSITION_MS, 0] {
        let mut h = moving(ms);
        let title = rects_of(&h, "File")[0].center();
        click_at(&mut h, title.x, title.y);
        let look = |h: &Harness<'static, App>| {
            // It grows once the shapes are laid out: where they are painted.
            let grown = h.output().shapes.iter().find(|c| leaves(std::slice::from_ref(c)).iter().any(|(s, _)| matches!(s, egui::Shape::Text(t) if t.galley.text() == "Open..."))).expect("the menu's item").transform_after_tessellation;
            let word = painted_text_shapes(h).find(|t| t.galley.text() == "Open...").expect("the menu's item");
            let ink = word.galley.job.sections[0].format.color;
            (grown * word.pos, word.galley.rows[0].visuals.mesh.vertices.iter().map(|v| v.color.a()).max().unwrap_or(ink.a()))
        };
        let node = |h: &Harness<'static, App>| crate::ui_tests::rects_of(h, "Open...")[0];
        let (first, place) = (look(&h), node(&h));
        h.run_steps(frames(ms));
        let last = look(&h);
        assert_eq!(last.1, 255, "all there");
        assert_eq!(node(&h), place, "what takes the click does not move");
        if ms > 0 {
            assert!(first.1 < 255, "it fades in: {first:?}");
            assert!((first.0 - title).length() < (last.0 - title).length(), "it grows from {title:?}: {first:?}, {last:?}");
        } else {
            assert_eq!(first, last);
        }
        assert!(menu_item(&h, "Open...").is_some());
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        assert!(popup_layers(&h).is_empty());
    }
}

/// How far the curve on screen is from `other`, at its farthest point.
fn apart(h: &Harness<'static, App>, other: &[Vec<egui::Pos2>]) -> f32 {
    let curve = &h.state().main_plot.drawn.curve;
    assert_eq!(curve.iter().map(Vec::len).collect::<Vec<_>>(), other.iter().map(Vec::len).collect::<Vec<_>>());
    curve.iter().flatten().zip(other.iter().flatten()).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max)
}

/// How far the curve on screen is from the curve `other`, wherever along it,
/// at its farthest point: two runs place their points differently.
fn off(h: &Harness<'static, App>, other: &[Vec<egui::Pos2>]) -> f32 {
    between(&h.state().main_plot.drawn.curve, other)
}

/// How far `line` is from `other`, wherever along it, at its farthest point.
fn between(line: &[Vec<egui::Pos2>], other: &[Vec<egui::Pos2>]) -> f32 {
    let nearest = |p: egui::Pos2| other.iter().flat_map(|s| s.windows(2)).map(|w| {
        let along = w[1] - w[0];
        let t = ((p - w[0]).dot(along) / along.length_sq().max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
        p.distance(w[0] + along * t)
    }).fold(f32::INFINITY, f32::min);
    line.iter().flatten().map(|p| nearest(*p)).fold(0.0, f32::max)
}

/// Another run chosen, the profile's curve and its comb go from the one
/// shown to the other, and the curve ends exactly where it would be without.
#[test]
fn the_curve_of_another_run_goes_there_from_the_one_shown() {
    use crate::explorer::Row;
    let mut ends = Vec::new();
    for ms in [DEFAULT_TRANSITION_MS, 0] {
        let mut h = moving(ms);
        h.state_mut().main_plot.comb_on = true;
        h.state_mut().new_naca_airfoil("4418", 41, true);
        h.run_steps(2);
        h.state_mut().on_fit();
        finish(&mut h);
        h.run_steps(40);
        let shown = h.state().shown_run().unwrap();
        h.state_mut().select_run(Row::Run(shown - 1));
        h.run_steps(40);
        let first = h.state().main_plot.drawn.curve.clone();
        h.state_mut().select_run(Row::Run(shown));
        h.run_steps(40);
        let second = h.state().main_plot.drawn.curve.clone();
        let whole = off(&h, &first);
        assert!(whole > 10.0, "{whole}");
        h.state_mut().select_run(Row::Run(shown - 1));
        let took = ms * 3 / 2;
        goes(&mut h, "the curve", took, whole, 0.0, |h| off(h, &first));
        // Back while it is still on its way: from where it is.
        h.state_mut().select_run(Row::Run(shown));
        let mut way = Vec::new();
        for k in 0..12 {
            if k == 4 {
                h.state_mut().select_run(Row::Run(shown - 1));
            }
            h.run_steps(1);
            way.push(off(&h, &second));
        }
        if ms > 0 {
            assert!(way[0] > 0.6 * whole && way[3] < 0.6 * whole, "it is on its way: {way:?} of {whole}");
            assert!((way[4] - way[3]).abs() < 0.25 * whole, "no jump: {way:?} of {whole}");
        }
        ends.push((first, second));
    }
    assert_eq!(ends[0], ends[1], "the same places with and without");
}

/// The trace goes along with the profile's curve: its curvature line and
/// its stems from those shown to the other run's, and they end exactly
/// where they would be without.
#[test]
fn the_trace_of_another_run_goes_there_from_the_one_shown() {
    use crate::explorer::Row;
    let mut ends = Vec::new();
    for ms in [DEFAULT_TRANSITION_MS, 0] {
        let mut h = moving(ms);
        h.state_mut().set_trace_folded(false);
        h.state_mut().settings.control_points.value.set(5);
        h.run_steps(2);
        h.state_mut().on_fit();
        finish(&mut h);
        h.run_steps(40);
        let shown = h.state().shown_run().unwrap();
        let line = |h: &Harness<'static, App>| h.state().trace.drawn.curve.clone();
        let tips = |h: &Harness<'static, App>| h.state().trace.drawn.tips.clone();
        let (second, second_tips) = (line(&h), tips(&h));
        h.state_mut().select_run(Row::Run(shown - 1));
        h.run_steps(40);
        let (first, first_tips) = (line(&h), tips(&h));
        let whole = between(&second, &first);
        assert!(whole > 2.0 && !first_tips.is_empty(), "{whole}, {}", first_tips.len());
        h.state_mut().select_run(Row::Run(shown));
        h.run_steps(40);
        assert_eq!((line(&h), tips(&h)), (second, second_tips), "it ends there");
        h.state_mut().select_run(Row::Run(shown - 1));
        let mut way = Vec::new();
        let mut last = tips(&h);
        let mut moved = 0;
        for k in 0..frames(ms * 3 / 2) + 2 {
            h.run_steps(1);
            if k == 5 {
                crate::ui_tests::shot(&mut h, &format!("trace_on_its_way_{ms}"));
            }
            way.push(between(&line(&h), &first));
            moved += usize::from(tips(&h) != last);
            last = tips(&h);
        }
        assert_eq!(way.iter().filter(|w| **w > 0.02 * whole && **w < 0.98 * whole).count() >= 5, ms > 0, "the line of {whole}: {way:?}");
        assert_eq!(moved >= 5, ms > 0, "the stems moved {moved} times");
        assert_eq!((line(&h), tips(&h)), (first.clone(), first_tips.clone()), "back where it was");
        ends.push((first, first_tips));
    }
    assert_eq!(ends[0], ends[1], "the same places with and without");
}

/// Where the text `name` of `within` is painted, its page on its way or not.
fn painted_at(h: &Harness<'static, App>, name: &str, within: fn(&App) -> egui::Rect) -> f32 {
    let within = within(h.state()).expand(size::PAGE_SLIDE);
    let texts = |c: &egui::epaint::ClippedShape| leaves(std::slice::from_ref(c)).into_iter().filter_map(|(s, _)| match s {
        egui::Shape::Text(t) if t.galley.text() == name => Some(c.transform_after_tessellation * t.pos),
        _ => None,
    }).collect::<Vec<_>>();
    h.output().shapes.iter().flat_map(texts).find(|pos| within.contains(*pos)).unwrap_or_else(|| panic!("{name:?} in {within:?}")).x
}

/// The page a tab chooses comes in from the side its tab lies on: Fitting
/// and Mixing in the settings column and beside it, Report and Points, the
/// log's rows, columns and chart. The tabs themselves stay.
#[test]
fn the_page_of_a_tab_slides_in_from_its_side() {
    use crate::mixing::Mode;
    type Set = fn(&mut App, bool);
    type Text = (&'static str, fn(&App) -> egui::Rect);
    // What chooses the right one of two (or the left), and a text of each.
    let pages: [(&str, Set, Text, Text); 4] = [
        ("the column", |app, right| app.set_mode(if right { Mode::Mixing } else { Mode::Fitting }), ("Curve", |app| app.sidebar_rect), ("Airfoils", |app| app.sidebar_rect)),
        ("the sheets", |app, right| app.set_mode(if right { Mode::Mixing } else { Mode::Fitting }), ("Report", |app| app.regions.report.unwrap()), ("Add airfoils to mix", |app| app.regions.sheet)),
        ("the report", |app, right| app.set_report_tab(usize::from(right)), ("Deviation", |app| app.regions.report.unwrap()), ("Control points", |app| app.regions.report.unwrap())),
        ("the log", |app, right| app.explorer.grid.set_columns_view(&mut app.store, right), ("Airfoil", |app| app.regions.log.unwrap()), ("Airfoil", |app| app.regions.log.unwrap())),
    ];
    for ms in [DEFAULT_TRANSITION_MS, 0] {
        let mut h = moving(ms);
        for (what, set, left, right) in pages {
            set(h.state_mut(), true);
            h.run_steps(40);
            let there = painted_at(&h, right.0, right.1);
            set(h.state_mut(), false);
            h.run_steps(40);
            let here = painted_at(&h, left.0, left.1);
            set(h.state_mut(), true);
            goes(&mut h, what, ms, there + size::PAGE_SLIDE, there, |h| painted_at(h, right.0, right.1));
            set(h.state_mut(), false);
            goes(&mut h, what, ms, here - size::PAGE_SLIDE, here, |h| painted_at(h, left.0, left.1));
            set(h.state_mut(), true);
            h.run_steps(4);
            crate::ui_tests::shot(&mut h, &format!("page_{}_{ms}", what.replace(' ', "_")));
            set(h.state_mut(), false);
            h.run_steps(40);
        }
    }
}

/// What is dragged does not trail behind: the mix's curve is where the
/// weights put it in the frame that takes them.
#[test]
fn a_dragged_weight_moves_the_curve_at_once() {
    let mut h = crate::mixing_tests::three_mixed();
    h.state_mut().transition_ms = DEFAULT_TRANSITION_MS;
    h.run_steps(60);
    let from = rects_of(&h, "Weight of naca2412 on the chart")[0].center();
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    h.input_mut().events.extend([egui::Event::PointerMoved(from), button(from, true)]);
    h.run_steps(2);
    let centre = h.state().mix_view.chart_rects.unwrap().1.center();
    let before = h.state().mix_view.plot.drawn.curve.clone();
    h.input_mut().events.push(egui::Event::PointerMoved(from + (centre - from) * 0.4));
    h.run_steps(2);
    let dragged = h.state().mix_view.plot.drawn.curve.clone();
    h.run_steps(30);
    assert_ne!(before, dragged, "the weight moved the curve");
    assert_eq!(dragged, h.state().mix_view.plot.drawn.curve, "it was there at once");
    h.input_mut().events.push(button(from, false));
    h.run_steps(2);
}

/// Autoscale glides back to the whole airfoil and ends exactly there.
#[test]
fn autoscale_glides_back() {
    for ms in [DEFAULT_TRANSITION_MS, 0] {
        let mut h = moving(ms);
        h.state_mut().zoom_ms = 0;
        h.run_steps(2);
        let whole = h.state().main_plot.drawn.curve.clone();
        let at = h.state().regions.profile.center();
        h.input_mut().events.push(egui::Event::PointerMoved(at));
        h.run_steps(1);
        h.input_mut().events.push(crate::test_support::wheel_event(egui::vec2(0.0, 6.0)));
        h.run_steps(20);
        let zoomed = apart(&h, &whole);
        assert!(zoomed > 50.0, "{zoomed}");
        h.state_mut().main_plot.view.autoscale();
        goes(&mut h, "the view", ms * 3 / 2, zoomed, 0.0, |h| apart(h, &whole));
    }
}

/// The row of a new run unfolds in the log: those under it make room.
#[test]
fn the_row_of_a_new_run_unfolds() {
    for ms in [DEFAULT_TRANSITION_MS, 0] {
        let mut h = moving(ms);
        // The newest at the top.
        h.state_mut().explorer.grid.sort = (0, false);
        h.run_steps(4);
        // The last run's own row in the log, by its number.
        let row = |h: &Harness<'static, App>, number: u32| {
            let log = h.state().regions.log.unwrap();
            let words = leaves(&h.output().shapes).into_iter().find_map(|(s, _)| match s {
                egui::Shape::Text(t) if t.galley.text() == number.to_string() && log.contains(t.pos) && t.pos.y > log.top() + size::LOG_FIXED - size::SCROLL_BAR => Some(t.pos.y),
                _ => None,
            });
            words.unwrap_or_else(|| panic!("run {number} in the log"))
        };
        let number = h.state().shown_run().unwrap();
        let before = row(&h, number);
        h.state_mut().settings.control_points.value.set(9);
        h.state_mut().on_fit();
        crate::test_support::step_until(&mut h, "the new run", |h| h.state().shown_run() != Some(number));
        h.run_steps(1);
        let first = row(&h, number);
        h.run_steps(40);
        let last = row(&h, number);
        assert!((last - before - size::ROW_HEIGHT).abs() < 0.01, "{before} to {last}");
        assert_eq!(first < last - 0.5, ms > 0, "{ms}: {before}, {first}, {last}");
    }
}

/// The time of the transitions is the user's: it is among the others in
/// Preferences, is kept, and is the reset icon's to begin with.
#[test]
fn the_transitions_time_is_kept() {
    use egui_kittest::kittest::Queryable;
    let mut h = moving(DEFAULT_TRANSITION_MS);
    assert_eq!(h.state().store.int("motion/transition_ms", -1), -1, "the default is not stored");
    h.state_mut().open_preferences();
    h.run_steps(20);
    assert!(h.query_by_label("Transitions").is_some());
    h.state_mut().set_motion([350, 650, 90]);
    assert_eq!(h.state().store.int("motion/transition_ms", -1), 90);
    h.run_steps(2);
    assert_eq!(h.state().transition_ms, 90);
}
