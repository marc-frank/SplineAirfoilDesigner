//! What the pointer and the keys do to the table the log and the list of
//! the mixes share (`grid.rs`), in the real window.

use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;

use crate::app::App;
use crate::explorer::Row;
use crate::key_owner_tests::three_fits;
use crate::test_support::{leaves, menu_item, painted_text_shapes, right_click_at, text_rect};
use crate::ui_tests::{append_runs, click_at, drag, fills, key, naca_airfoils, rects_of, run_cell, small_project, strokes};

const NONE: egui::Modifiers = egui::Modifiers::NONE;

fn button(pos: egui::Pos2, button: egui::PointerButton, pressed: bool, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::PointerButton { pos, button, pressed, modifiers }
}

/// A click whose press and release fall into one frame.
fn click_in_one_frame(h: &mut Harness<'static, App>, pos: egui::Pos2) {
    h.input_mut().events.push(egui::Event::PointerMoved(pos));
    h.run_steps(1);
    for pressed in [true, false] {
        h.input_mut().events.push(button(pos, egui::PointerButton::Primary, pressed, NONE));
    }
    h.run_steps(3);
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

/// Where the head of `column` is.
fn head(h: &Harness<'static, App>, column: usize) -> egui::Rect {
    h.state().explorer.grid.sections.iter().find(|s| s.0 == column).expect("its head").1
}

/// Where the funnel of the head of `column` is.
fn funnel(h: &Harness<'static, App>, column: usize) -> egui::Pos2 {
    let head = head(h, column);
    egui::pos2(head.right() - crate::theme::size::FUNNEL_BOX / 2.0, head.center().y)
}

/// The column whose drop-down is open.
fn open(h: &Harness<'static, App>) -> Option<usize> {
    h.state().explorer.grid.popup.as_ref().map(|p| p.column)
}

fn has_keys(h: &Harness<'static, App>) -> bool {
    h.ctx.memory(|m| m.has_focus(crate::log::table_focus()))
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

/// A head dragged onto another takes its place, to the right as to the
/// left, and in the Columns view down as up; dropped on a pinned head it
/// comes first. Review finding 81.
#[test]
fn a_head_moves_to_where_it_is_dropped_in_either_direction() {
    let mut h = three_fits();
    for columns in [false, true] {
        h.state_mut().set_log_view(usize::from(columns));
        h.run_steps(3);
        let order = |h: &Harness<'static, App>| h.state().explorer.grid.shown_columns().1[..4].to_vec();
        let onto = |h: &mut Harness<'static, App>, from: usize, to: usize| {
            let (from, to) = (head(h, from).center(), head(h, to).center());
            drag(h, from, to);
        };
        let [a, b, c, d] = order(&h)[..] else { panic!() };
        onto(&mut h, a, c);
        assert_eq!(order(&h), [b, c, a, d], "forward, columns: {columns}");
        onto(&mut h, a, b);
        assert_eq!(order(&h), [a, b, c, d], "back, columns: {columns}");
        onto(&mut h, c, crate::runs::AIRFOIL_COLUMN);
        assert_eq!(order(&h), [c, a, b, d], "onto the Airfoil head, columns: {columns}");
        let kept = crate::grid::Grid::<Row>::kept(&crate::log::LOG, &h.state().store);
        assert_eq!(kept.order, h.state().explorer.grid.order);
    }
}

/// Esc while a head is dragged ends the drag and leaves the columns in
/// their order. Review finding 129.
#[test]
fn esc_while_a_head_is_dragged_leaves_the_order() {
    let mut h = three_fits();
    let before = h.state().explorer.grid.order.clone();
    let columns = h.state().explorer.grid.shown_columns().1;
    let (from, to) = (head(&h, columns[2]).center(), head(&h, columns[0]).center());
    h.input_mut().events.push(egui::Event::PointerMoved(from));
    h.run_steps(1);
    h.input_mut().events.push(button(from, egui::PointerButton::Primary, true, NONE));
    h.run_steps(1);
    for k in 1..=3 {
        h.input_mut().events.push(egui::Event::PointerMoved(from + (to - from) * (k as f32 / 3.0)));
        h.run_steps(1);
    }
    key(&mut h, egui::Key::Escape, NONE);
    h.input_mut().events.push(button(to, egui::PointerButton::Primary, false, NONE));
    h.run_steps(2);
    assert_eq!(h.state().explorer.grid.order, before);
}

/// A click in a column's drop-down, or in a row's menu, leaves the log the
/// keys, also where that reaches above the log: once it is closed, the log
/// has them. Review finding 104.
#[test]
fn a_click_in_a_drop_down_above_the_log_leaves_the_log_the_keys() {
    let mut h = three_fits();
    append_runs(&mut h, 12);
    h.state_mut().log_height = Some(crate::theme::size::LOG_FIXED + 2.0 * crate::theme::size::ROW_HEIGHT);
    h.run_steps(3);
    let at = funnel(&h, crate::runs::RUN_COLUMN);
    click_at(&mut h, at.x, at.y);
    let top = h.state().explorer.grid.table_rect.top() - crate::theme::size::BAR_HEIGHT;
    let sort = h.get_by_label("Sort descending").rect().center();
    assert!(sort.y < top, "the drop-down's header, at {sort:?}, is above the log, which begins at {top}");
    click_at(&mut h, sort.x, sort.y);
    assert_eq!((open(&h), h.state().explorer.grid.sort), (None, (crate::runs::RUN_COLUMN, false)));
    assert!(has_keys(&h), "the log has the keys");
    // The newest run's menu, which has no room below its row.
    click_run(&mut h, 15, egui::PointerButton::Secondary, NONE);
    let item = menu_item(&h, "Load settings").expect("the menu's item").rect().center();
    assert!(item.y < top, "the menu's item, at {item:?}, is above the log");
    click_at(&mut h, item.x, item.y);
    assert!(!egui::Popup::is_any_open(&h.ctx) && h.state().status.starts_with("Loaded the settings"), "{}", h.state().status);
    assert!(has_keys(&h), "the log has the keys");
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

/// In the Columns view a column's drop-down opens right of its name, from
/// the funnel, Alt+Down and the menu's Filter this column alike. Review
/// finding 106.
#[test]
fn in_the_columns_view_a_drop_down_opens_beside_the_name() {
    let mut h = three_fits();
    h.state_mut().set_log_view(1);
    h.run_steps(3);
    let column = crate::runs::column_named("Control points").unwrap();
    let place = |h: &mut Harness<'static, App>| {
        h.run_steps(3);
        assert_eq!(open(h), Some(column));
        let at = h.ctx.memory(|m| m.area_rect(egui::Id::unique("column_popup"))).expect("the drop-down");
        key(h, egui::Key::Escape, NONE);
        h.run_steps(2);
        assert_eq!(open(h), None);
        at
    };
    let at = funnel(&h, column);
    click_at(&mut h, at.x, at.y);
    let by_funnel = place(&mut h);
    assert!(by_funnel.left() >= head(&h, column).right(), "{by_funnel:?} right of the name");
    h.ctx.memory_mut(|m| m.request_focus(crate::log::head_id(column)));
    h.run_steps(2);
    key(&mut h, egui::Key::ArrowDown, egui::Modifiers::ALT);
    assert_eq!(place(&mut h), by_funnel, "Alt+Down");
    let at = head(&h, column).left_center() + egui::vec2(12.0, 0.0);
    right_click_at(&mut h, at);
    h.get_by_label_contains("Filter this column").click();
    assert_eq!(place(&mut h), by_funnel, "Filter this column");
}

/// Backspace held in the filter field empties its text and takes no
/// filter; pressed anew at the field's start it takes the last one, and
/// held on takes no other. Review finding 107.
#[test]
fn a_held_backspace_takes_no_filter_with_the_text() {
    let mut h = three_fits();
    h.state_mut().explorer.grid.filters.comparisons = crate::runs::parse_filter(">1e-9 <1");
    key(&mut h, egui::Key::F, egui::Modifiers::COMMAND);
    h.run_steps(2);
    h.input_mut().events.push(egui::Event::Text("var".into()));
    h.run_steps(2);
    let backspace = |h: &mut Harness<'static, App>, pressed: bool| {
        h.input_mut().events.push(egui::Event::Key { key: egui::Key::Backspace, physical_key: None, pressed, repeat: false, modifiers: NONE });
        h.run_steps(1);
    };
    let left = |h: &Harness<'static, App>| {
        let filters = &h.state().explorer.grid.filters;
        (filters.text.clone(), filters.comparisons.len())
    };
    for _ in 0..8 {
        backspace(&mut h, true);
    }
    assert_eq!(left(&h), (String::new(), 2));
    backspace(&mut h, false);
    for _ in 0..4 {
        backspace(&mut h, true);
    }
    assert_eq!(left(&h), (String::new(), 1));
}

/// A click whose press and release fall into one frame opens a column's
/// drop-down, from the funnel and from the filter's token, and closes it
/// again. Review finding 109.
#[test]
fn a_click_within_one_frame_opens_and_closes_a_drop_down() {
    let mut h = three_fits();
    let column = crate::runs::column_named("Control points").unwrap();
    let at = funnel(&h, column);
    for expected in [Some(column), None, Some(column), None] {
        click_in_one_frame(&mut h, at);
        assert_eq!(open(&h), expected);
    }
    let token = control_points_token(&mut h, column);
    for expected in [Some(column), None, Some(column), None] {
        click_in_one_frame(&mut h, token);
        assert_eq!(open(&h), expected);
    }
    let token = control_points_token(&mut h, column);
    h.state_mut().set_log_view(2);
    h.run_steps(3);
    click_at(&mut h, token.x, token.y);
    assert_eq!(open(&h), Some(column), "in the Chart");
}

/// A click on a funnel leaves the drop-down that is open, so it keeps the
/// condition typed there, also where its press and release fall into one
/// frame; on another column's it opens that one's.
#[test]
fn a_funnel_clicked_keeps_the_condition_typed() {
    let mut h = three_fits();
    let [column, other] = ["Control points", "Max deviation"].map(|name| crate::runs::column_named(name).unwrap());
    for (at, opened) in [(column, None), (other, Some(other))] {
        for one_frame in [true, false] {
            let at = funnel(&h, at);
            let anchor = head(&h, column);
            h.state_mut().explorer.grid.open_popup(column, anchor);
            h.run_steps(3);
            h.input_mut().events.push(egui::Event::Text("<12".into()));
            h.run_steps(2);
            if one_frame {
                click_in_one_frame(&mut h, at);
            } else {
                click_at(&mut h, at.x, at.y);
            }
            h.run_steps(2);
            assert_eq!(open(&h), opened, "one frame: {one_frame}");
            assert_eq!(h.state().explorer.grid.filters.said.get(&column).map(String::as_str), Some("<12"), "one frame: {one_frame}");
            assert_eq!(h.state_mut().table().passed, 2);
            h.state_mut().explorer.grid.close_popup();
            h.state_mut().change_filters(|filters| filters.clear());
            h.run_steps(3);
        }
    }
}

/// The click that leaves a drop-down ends on what it began on: on the row
/// of a run it selects that run, though the condition it keeps moves the
/// rows under the pointer, and hides them.
#[test]
fn a_click_that_leaves_a_drop_down_selects_the_run_it_is_on() {
    let mut h = three_fits();
    let column = crate::runs::column_named("Control points").unwrap();
    let table = h.state_mut().table();
    let runs: Vec<u32> = table.order.iter().filter_map(|row| if let Row::Run(n) = row { Some(*n) } else { None }).collect();
    let points = |h: &Harness<'static, App>, n: u32| h.state().projects.run(n).unwrap().spline_config.num_control_points;
    let (last, first) = (*runs.last().unwrap(), runs[0]);
    for (clicked, keeps) in [(last, points(&h, last)), (last, points(&h, first))] {
        let anchor = head(&h, column);
        h.state_mut().explorer.grid.open_popup(column, anchor);
        h.run_steps(3);
        h.input_mut().events.push(egui::Event::Text(format!("={keeps}")));
        h.run_steps(2);
        click_run(&mut h, clicked, egui::PointerButton::Primary, NONE);
        assert_eq!(open(&h), None);
        assert_eq!(h.state().shown_run(), Some(clicked), "={keeps}");
        assert_eq!(h.state_mut().table().passed, 1, "={keeps}");
        assert_eq!(selected(&h).len(), usize::from(keeps == points(&h, clicked)), "a run the filter hides leaves the selection");
        h.state_mut().change_filters(|filters| filters.clear());
        h.state_mut().select_run(Row::Run(runs[1]));
        h.run_steps(3);
    }
}

/// Sets the filter of Control points to 8 and 10; where its token is.
fn control_points_token(h: &mut Harness<'static, App>, column: usize) -> egui::Pos2 {
    let app = h.state_mut();
    app.explorer.grid.filters.excluded.insert(column, ["12".to_string()].into());
    app.filters_changed();
    h.run_steps(3);
    let said = h.state_mut().table().tokens[&column].clone();
    rects_of(h, &said).first().expect("the filter's token").center()
}

/// A click on the token of a column's filter opens the drop-down, and the
/// next one closes it, in the rows and in the Chart; there a click after
/// one elsewhere opens it at once, and so does Space on the token. Review
/// finding 130.
#[test]
fn a_filter_s_token_closes_its_open_drop_down() {
    let mut h = three_fits();
    let column = crate::runs::column_named("Control points").unwrap();
    let token = control_points_token(&mut h, column);
    for view in [0, 2] {
        h.state_mut().set_log_view(view);
        h.run_steps(3);
        for expected in [Some(column), None, Some(column)] {
            click_at(&mut h, token.x, token.y);
            assert_eq!(open(&h), expected, "view {view}");
        }
        click_at(&mut h, 700.0, 300.0);
        assert_eq!(open(&h), None, "a click elsewhere closes it");
        click_at(&mut h, token.x, token.y);
        assert_eq!(open(&h), Some(column), "view {view}");
        click_at(&mut h, 700.0, 300.0);
        let said = h.state_mut().table().tokens[&column].clone();
        h.get_by_label(&said).focus();
        h.run_steps(2);
        key(&mut h, egui::Key::Space, NONE);
        h.run_steps(2);
        assert_eq!(open(&h), Some(column), "Space on the token, view {view}");
        key(&mut h, egui::Key::Escape, NONE);
        h.run_steps(2);
    }
}

/// While a row's menu is open its row has the hover fill, wherever the
/// pointer is, in the rows and in the Columns view; not once it is closed.
/// Review finding 110.
#[test]
fn the_row_a_menu_is_for_has_the_hover_fill() {
    let mut h = three_fits();
    let hover = h.state().palette.hover;
    let filled = |h: &Harness<'static, App>, at: egui::Pos2| fills(h).iter().any(|(r, color)| *color == hover && r.contains(at));
    let table = h.state().explorer.grid.table_rect;
    // Two runs, in a cell of each.
    let row = |h: &Harness<'static, App>, n: &str| egui::pos2(table.left() + 40.0, run_cell(h, n).expect("its row").center().y);
    let (first, second) = (row(&h, "1"), row(&h, "2"));
    menu_at(&mut h, first, second, &filled);
    h.state_mut().set_log_view(1);
    h.run_steps(3);
    let below = h.state().explorer.grid.table_rect.top() + crate::grid::HEAD + 30.0;
    let column = |h: &Harness<'static, App>, n: &str| {
        let heads = rects_of(h, n).into_iter().find(|r| table.contains(r.center()) && r.top() < table.top() + crate::grid::HEAD);
        egui::pos2(heads.expect("its head").center().x, below)
    };
    let (first, second) = (column(&h, "1"), column(&h, "2"));
    menu_at(&mut h, first, second, &filled);
}

/// A right-click on the row at `first`, the pointer then over the one at
/// `second`, which is not filled; then Esc.
fn menu_at(h: &mut Harness<'static, App>, first: egui::Pos2, second: egui::Pos2, filled: &dyn Fn(&Harness<'static, App>, egui::Pos2) -> bool) {
    right_click_at(h, first);
    h.input_mut().events.push(egui::Event::PointerMoved(second));
    h.run_steps(2);
    assert!(egui::Popup::is_any_open(&h.ctx), "the menu is open");
    assert!(filled(h, first) && !filled(h, second), "the menu's row alone is filled");
    key(h, egui::Key::Escape, NONE);
    h.run_steps(2);
    h.input_mut().events.push(egui::Event::PointerMoved(egui::pos2(700.0, 300.0)));
    h.run_steps(2);
    assert!(!filled(h, first), "the menu is closed");
}

/// In the gutter the lamp stands clear of the shown run's bar, and its
/// grid on whole pixels, so its sides are sharp. Review finding 390.
#[test]
fn the_lamp_stands_clear_of_the_shown_runs_bar() {
    use crate::theme::size;
    let mut h = three_fits();
    {
        let app = h.state_mut();
        let run = app.projects.file.as_mut().unwrap().runs.last_mut().unwrap();
        std::sync::Arc::make_mut(run).result.cancelled = true;
        app.projects.touch();
        app.explorer.forget_points();
    }
    h.run_steps(4);
    crate::ui_tests::shot(&mut h, "lamp_and_bar");
    let row = run_cell(&h, "3").expect("run 3");
    let table = h.state().explorer.grid.table_rect;
    let bar = fills(&h).into_iter().map(|f| f.0).find(|r| r.width() == size::SHOWN_BAR && r.contains(egui::pos2(r.center().x, row.center().y)) && table.contains(r.center())).expect("the shown run's bar");
    // The hollow square of a cancelled run, whose corner is 1.5 in from its grid's.
    let lamp = h
        .output()
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Path(path) if path.points.len() == 5 && path.points.iter().all(|q| q.x < row.left() + 14.0 && (q.y - row.center().y).abs() < 6.0 && q.x > bar.left()) => Some(path.points[0]),
            _ => None,
        })
        .expect("its lamp");
    let origin = lamp - egui::vec2(1.5, 1.5);
    assert_eq!(origin, egui::pos2(origin.x.round(), origin.y.round()), "on whole pixels");
    assert!(origin.x >= bar.right() + 2.0, "{origin:?} after {bar:?}");
}

/// The round button of the new runs covers no cell: while it shows, the
/// rows (and the Columns view's columns) end before it. Once it is gone they
/// take its room again. Review finding 353.
#[test]
fn the_round_button_covers_no_cell() {
    use crate::theme::size;
    for (w, height) in [(880.0, 420.0), (1500.0, 950.0)] {
        for columns in [false, true] {
            let mut h = small_project(w, height);
            h.state_mut().set_log_view(usize::from(columns));
            h.state_mut().explorer.grid.scroll_to = [Some(0.0); 2];
            h.run_steps(4);
            append_runs(&mut h, 40);
            h.run_steps(4);
            let explorer = &h.state().explorer;
            let tip = crate::log::new_runs_text(&explorer.unseen, columns);
            let button = rects_of(&h, &tip).into_iter().next().expect("the round button");
            let table = explorer.grid.table_rect;
            let body = egui::Rect::from_min_max(table.min + egui::vec2(0.0, crate::grid::HEAD), table.max);
            assert!(body.contains_rect(button) && button.right() <= table.right() - if columns { 0.0 } else { size::SCROLL_BAR }, "{button:?} in {table:?}");
            for (shape, clip) in leaves(&h.output().shapes) {
                if let egui::Shape::Text(t) = shape {
                    let seen = text_rect(t).intersect(clip);
                    assert!(!(seen.is_positive() && seen.intersects(button)), "{w} columns {columns}: {:?} at {seen:?} under {button:?}", t.galley.text());
                }
            }
            crate::ui_tests::shot(&mut h, &format!("round_button_{w}_{columns}"));
            // The wheel scrolls the rows there as over them.
            if !columns {
                crate::ui_tests::hover_at(&mut h, button.center());
                let before = h.state().explorer.unseen.len();
                h.input_mut().events.push(crate::test_support::wheel_event(egui::vec2(0.0, -3.0)));
                h.run_steps(20);
                assert!(h.state().explorer.unseen.len() < before, "{w}: the wheel over the strip scrolls");
            }
            key(&mut h, egui::Key::End, egui::Modifiers::COMMAND);
            h.run_steps(6);
            assert!(h.state().explorer.unseen.is_empty() && rects_of(&h, &tip).is_empty(), "shown");
        }
    }
}

/// The room kept for the round button does not come and go: in the
/// lowest log, where that room is what makes the columns scroll
/// sideways, the bar under them leaves the button its height. Review finding
/// 353.
#[test]
fn the_round_buttons_room_does_not_flicker() {
    let mut h = small_project(1500.0, 950.0);
    h.state_mut().explorer.grid.scroll_to = [Some(0.0); 2];
    append_runs(&mut h, 40);
    let mut kept = 0;
    for width in (3400..3800).step_by(10) {
        h.set_size(egui::vec2(width as f32, 950.0));
        h.state_mut().log_height = Some(crate::theme::size::LOG_FIXED + crate::theme::size::ROW_HEIGHT);
        h.run_steps(3);
        let strips: Vec<f32> = (0..4).map(|_| { h.step(); h.state().explorer.grid.strip }).collect();
        assert!(strips.iter().all(|s| *s == strips[0]), "{width}: {strips:?}, {:?}", h.state().explorer.grid.table_rect);
        kept += usize::from(strips[0] > 0.0);
    }
    assert_eq!(kept, 40, "the button shows in the lowest log too");
}

/// A name of any length leaves the other columns room: the Airfoil column
/// ends where a head of theirs still fits beside it, its name cut with an
/// ellipsis and whole on hover, in the log and in the list of the mixes.
/// Review finding 349.
#[test]
fn a_long_name_leaves_the_other_columns_room() {
    use crate::runs::AIRFOIL_COLUMN;
    use crate::theme::size;
    let long = "a wing root section with a thick trailing edge, ".repeat(3);
    let mut h = small_project(880.0, 420.0);
    let mut outline = h.state().stored_outline().unwrap().clone();
    (outline.name, outline.filename) = ("long".into(), long.trim().to_string());
    outline.coordinates[1].y += 1e-6;
    h.state_mut().projects.file.as_mut().unwrap().add_airfoil(outline);
    h.state_mut().projects.touch();
    h.run_steps(4);
    // Right of the names, for the others, whose heads take more than 80.
    let room = |table: egui::Rect, sections: &[(usize, egui::Rect)]| {
        let name = sections.iter().find(|s| s.0 == AIRFOIL_COLUMN).expect("the pinned names").1;
        table.right() - size::SCROLL_BAR - name.right()
    };
    let grid = &h.state().explorer.grid;
    let left = room(grid.table_rect, &grid.sections);
    assert!(left >= 80.0, "{left} left by the names");
    let name = long.trim();
    let cut = |h: &Harness<'static, App>, table: egui::Rect| painted_text_shapes(h).filter(|t| t.galley.text().ends_with('…') && table.contains(t.pos)).map(text_rect).last().expect("the name, cut");
    let (table, at) = (grid.table_rect, cut(&h, grid.table_rect));
    crate::ui_tests::shot(&mut h, "long_name_log");
    assert!(table.contains(at.center()));
    let tips = crate::mixing_tests::tooltips_at(&mut h, at.center());
    assert!(tips.iter().any(|t| t.trim() == name), "{tips:?}");
    // The mixes, in a window of half the size (200 % zoom).
    let mut h = crate::mixing_tests::three_mixed();
    h.state_mut().mix.name = long.clone();
    h.set_size(egui::vec2(750.0, 475.0));
    h.run_steps(6);
    let grid = &h.state().mix_view.grid;
    let left = room(grid.table_rect, &grid.sections);
    assert!(left >= 80.0, "{left} left by the mixes' names");
    crate::ui_tests::shot(&mut h, "long_name_mixes");
}

/// The token the first filters fold into does nothing, so it is no button:
/// it takes no keys and keeps its fill under the pointer. Review finding
/// 351.
#[test]
fn the_folded_token_is_no_button() {
    let mut h = small_project(880.0, 420.0);
    for name in ["Control points", "Degree", "Sections"] {
        let column = crate::runs::column_named(name).unwrap();
        h.state_mut().explorer.grid.filters.excluded.insert(column, ["99".to_string()].into());
    }
    h.state_mut().filters_changed();
    h.run_steps(4);
    let folded = h.query_all_by_label_contains(" more").next().expect("the filters folded into one");
    assert_eq!(folded.accesskit_node().role(), egui::accesskit::Role::Label);
    let at = folded.rect().center();
    folded.focus();
    h.run_steps(3);
    let border = |(r, _, _): &(egui::Rect, f32, egui::Color32)| r.contains(at) && r.height() <= crate::theme::size::CONTROL_HEIGHT;
    assert!(!strokes(&h).iter().any(border), "it takes no keys");
    let ground = |h: &Harness<'static, App>| fills(h).into_iter().filter(|(r, _)| r.contains(at) && r.height() == crate::theme::size::CONTROL_HEIGHT).map(|f| f.1).last();
    let raised = h.state().palette.raised;
    assert_eq!(ground(&h), Some(raised));
    crate::ui_tests::hover_at(&mut h, at);
    assert_eq!(ground(&h), Some(raised), "under the pointer");
}

/// The Columns view compares closed airfoils by what their rows say: names
/// and deviations that differ are in ink, and Only differences keeps them.
/// An open airfoil's row, whose runs are listed, is not compared. Review
/// finding 352.
#[test]
fn closed_airfoils_are_compared_in_the_columns_view() {
    use crate::runs::{AIRFOIL_COLUMN, MAX_DEVIATION_COLUMN};
    let mut h = small_project(1500.0, 950.0);
    h.state_mut().set_log_view(1);
    h.state_mut().explorer.open_airfoils.clear();
    h.run_steps(3);
    let table = h.state_mut().table();
    assert!(table.order.iter().all(|r| matches!(r, Row::Airfoil(_))) && table.order.len() == 2);
    assert!(table.differs[AIRFOIL_COLUMN] && table.differs[MAX_DEVIATION_COLUMN]);
    let ink = h.state().palette.ink;
    for name in ["naca0012", "naca2412"] {
        let rect = h.state().explorer.grid.table_rect;
        let colours: Vec<_> = painted_text_shapes(&h).filter(|t| t.galley.text() == name && rect.contains(t.pos)).map(|t| t.galley.job.sections[0].format.color).collect();
        assert_eq!(colours, [ink], "{name}");
    }
    h.state_mut().set_only_differences(true);
    h.run_steps(3);
    let shown: Vec<usize> = h.state().explorer.grid.sections.iter().map(|s| s.0).collect();
    assert!(shown.contains(&AIRFOIL_COLUMN) && shown.contains(&MAX_DEVIATION_COLUMN), "{shown:?}");
    let blank = |c: usize| table.rows.iter().all(|(_, cells)| cells[c].0 == crate::runs::Cell::Blank);
    let blank = (0..table.differs.len()).filter(|&c| blank(c) && c != crate::runs::RUN_COLUMN);
    assert!(blank.clone().count() > 0 && blank.clone().all(|c| !table.differs[c]), "blank cells say no difference");
}

/// The sentence of an empty table is written whole or not at all, and so is
/// the button that clears the filters, however low the log is. Review
/// finding 382.
#[test]
fn a_low_empty_log_cuts_no_sentence() {
    use crate::theme::size;
    let (mut h, _) = naca_airfoils(&["2412"]);
    for filtered in [false, true] {
        if filtered {
            h.state_mut().explorer.grid.filters.text = "no such airfoil".into();
            h.state_mut().filters_changed();
        }
        let mut written = 0;
        for more in (0..100).step_by(3) {
            h.state_mut().log_height = Some(size::LOG_FIXED + size::ROW_HEIGHT + more as f32);
            h.run_steps(3);
            let table = h.state().explorer.grid.table_rect;
            let below = table.top() + size::HEAD_HEIGHT;
            for (shape, clip) in leaves(&h.output().shapes) {
                let egui::Shape::Text(t) = shape else { continue };
                let at = text_rect(t);
                if !table.contains(at.center()) || at.center().y < below || !(t.galley.text().contains("fit") || t.galley.text().contains("filter")) {
                    continue;
                }
                written += 1;
                assert!(clip.y_range().contains(at.top()) && clip.y_range().contains(at.bottom()), "{:?} at {at:?} is cut at {clip:?}", t.galley.text());
            }
        }
        assert!(written > 0, "with room the sentence is there, filtered: {filtered}");
    }
}

/// In a head of the Columns view the lamp stands before the run's number
/// (and a folder's chevron), with the gap of the rows' gutter. Review
/// finding 383.
#[test]
fn the_lamp_stands_beside_the_runs_number() {
    use crate::theme::size;
    let mut h = small_project(1500.0, 950.0);
    h.state_mut().set_log_view(1);
    h.run_steps(3);
    crate::ui_tests::shot(&mut h, "columns_lamps");
    let table = h.state().explorer.grid.table_rect;
    let p = h.state().palette.clone();
    let head = egui::Rect::from_min_size(table.min, egui::vec2(table.width(), size::HEAD_HEIGHT));
    let shapes = leaves(&h.output().shapes);
    let numbers: Vec<egui::Rect> = shapes.iter().filter_map(|(s, _)| match s { egui::Shape::Text(t) if t.galley.text().parse::<u32>().is_ok() => Some(text_rect(t)), _ => None }).filter(|r| head.contains(r.center())).collect();
    let lamps: Vec<egui::Rect> = shapes
        .iter()
        .filter_map(|(s, _)| match s {
            egui::Shape::Path(path) if path.fill == p.alert || path.stroke.color == egui::epaint::ColorMode::Solid(p.alert) => Some(egui::Rect::from_points(&path.points)),
            _ => None,
        })
        .filter(|r| head.contains(r.center()))
        .collect();
    let mut beside = 0;
    for number in &numbers {
        let nearest = lamps.iter().filter(|l| l.right() <= number.left() && number.left() - l.right() < 60.0).max_by(|a, b| a.right().total_cmp(&b.right()));
        if let Some(lamp) = nearest {
            // The lamp's glyph lies up to 2 inside its grid.
            let gap = number.left() - lamp.right();
            assert!((size::CELL_PADDING..=size::CELL_PADDING + 2.5).contains(&gap), "{gap} from {lamp:?} to {number:?}");
            beside += 1;
        }
    }
    assert!(beside >= 2, "{lamps:?} {numbers:?}");
}

/// The row of a compared run whose line on the profile is under the pointer
/// keeps the selected fill and wears an ink outline, in the rows as in the
/// Columns view. Review finding 350.
#[test]
fn the_row_of_the_line_under_the_pointer_stays_selected() {
    let mut h = small_project(1500.0, 950.0);
    for columns in [false, true] {
        h.state_mut().set_log_view(usize::from(columns));
        h.state_mut().select_run(Row::Run(1));
        h.run_steps(3);
        let order = h.state_mut().table().order.clone();
        for n in [2, 3] {
            h.state_mut().click_run(Row::Run(n), &order, egui::Modifiers::COMMAND);
        }
        h.run_steps(4);
        let spot = h.state().main_plot.drawn.compared_labels[0].0.center();
        crate::ui_tests::hover_at(&mut h, spot);
        h.run_steps(2);
        let Some(Row::Run(number)) = h.state().explorer.hovered_on_plot else { panic!("a compared line under the pointer") };
        let p = h.state().palette.clone();
        let table = h.state().explorer.grid.table_rect;
        let at = if columns {
            rects_of(&h, &number.to_string()).into_iter().find(|r| table.contains(r.center()) && r.top() < table.top() + crate::grid::HEAD).expect("its head").center()
        } else {
            run_cell(&h, &number.to_string()).expect("its row").center()
        };
        let ground = fills(&h).into_iter().filter(|(r, _)| r.contains(at) && table.contains_rect(r.shrink(1.0)) && r.area() < 0.5 * table.area()).map(|f| f.1).last();
        assert_eq!(ground, Some(p.selected), "columns: {columns}");
        let outlined: Vec<_> = strokes(&h).into_iter().filter(|(r, width, color)| *width == crate::theme::size::LINKED_BORDER && *color == p.ink && r.contains(at) && table.expand(1.0).contains(r.center_top())).collect();
        assert_eq!(outlined.len(), 1, "columns: {columns}: {outlined:?}");
        crate::ui_tests::shot(&mut h, &format!("linked_row_{columns}"));
        crate::ui_tests::hover_at(&mut h, egui::pos2(5.0, 5.0));
    }
}
