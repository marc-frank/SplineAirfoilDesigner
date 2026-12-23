//! Window tests of the left column, one frame for both modes
//! ([`crate::column`]), and of the report column's content, shown and
//! copied ([`crate::report`]).

use eframe::egui;
use egui_kittest::Harness;

use crate::app::App;
use crate::explorer::Row;
use crate::mixing::Mode;
use crate::test_support::{fit_new_naca, wheel_event};
use crate::ui_tests::{copied_report, double_click_at, drag, finish, harness, harness_of, key, painted_text_colors, painted_texts, three_airfoils};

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
    h.input_mut().events.push(wheel_event(egui::vec2(0.0, -3.0)));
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
/// the mix column too: Spline group, while the project has no fit. Review finding
/// 501.
#[test]
fn the_spline_label_dims_while_there_are_no_fits() {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 41, true);
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    let color = |h: &Harness<'static, App>, label: &str| painted_text_colors(h).into_iter().find(|(t, _)| t == label).unwrap_or_else(|| panic!("no {label}")).1;
    let p = h.state().palette.clone();
    assert_eq!((color(&h, "Spline group"), color(&h, "Name")), (p.disabled, p.ink));
    h.state_mut().set_mode(Mode::Fitting);
    h.state_mut().on_fit();
    finish(&mut h);
    h.state_mut().set_mode(Mode::Mixing);
    h.run_steps(3);
    assert_eq!((color(&h, "Spline group"), color(&h, "Name")), (p.ink, p.ink));
}

/// A line of the copied report: a fact's label and value.
fn has_fact(text: &str, (label, value): &(String, String)) -> bool {
    let line = format!("{label}\t{value}");
    text.lines().any(|l| l == line || l.strip_prefix(&line).is_some_and(|rest| rest.starts_with(" (") && rest.ends_with(')')))
}

/// Copy writes what the Report tab shows: the title and the lines under it,
/// every fact of its groups in the tab's own words and digits, the note in
/// parentheses, then the junctions as a table. Thickness and camber have
/// three decimals, and a sharp leading edge is said, in both. Review
/// finding 462.
#[test]
fn copy_writes_the_report_column() {
    let mut h = harness();
    fit_new_naca(&mut h, "2412", 81);
    for sharp in [false, true] {
        if sharp {
            let mut report = h.state().fit().unwrap().report.clone().unwrap();
            report.fairness.as_mut().unwrap().leading_edge_radius = Some(0.0);
            h.state_mut().keep_report(report);
            h.run_steps(3);
        }
        let text = copied_report(&mut h);
        let (_, title) = h.state_mut().report_head();
        let mut head = vec![title];
        head.extend(h.state_mut().report_sub());
        assert_eq!(text.lines().take(head.len()).collect::<Vec<_>>(), head, "{text}");
        assert!(head[0] == "Run 1" && head[1].starts_with("naca2412"), "{head:?}");
        for group in ["Deviation", "Fairness", "Curve", "Shape", "Solver"] {
            for fact in h.state_mut().report_facts(group).unwrap() {
                assert!(has_fact(&text, &fact), "{fact:?} in {text}");
            }
        }
        let shape = h.state_mut().report_facts("Shape").unwrap();
        for label in ["Max thickness", "Max camber"] {
            let value = &shape.iter().find(|(l, _)| l == label).unwrap().1;
            assert_eq!(value.split('%').next().unwrap().split('.').nth(1).map(str::len), Some(3), "{value}");
        }
        assert_eq!(shape.iter().any(|(l, v)| l == "Leading-edge radius" && v == "sharp"), sharp, "{shape:?}");
        // The worst point, the note of the largest deviation.
        assert!(text.lines().any(|l| l.starts_with("Max deviation\t") && l.contains(" (at ")), "{text}");
        // The junctions last: their heads across, a line a junction.
        let junctions = h.state_mut().report_facts("Junctions").unwrap();
        let table: Vec<&str> = text.split("\n\n").nth(1).expect("a table").lines().collect();
        assert_eq!(table[0], "Junctions\tGap\tTangent angle\tΔκ\tΔ dκ/ds");
        let row: Vec<String> = std::iter::once(junctions[0].0.clone()).chain(junctions[1..].iter().map(|f| f.1.clone())).collect();
        assert_eq!(table[1..], [row.join("\t")], "{text}");
    }
}

/// naca2412 with a tolerance search, its row selected: the harness and the
/// search's number.
fn a_search_selected() -> (Harness<'static, App>, u32) {
    let mut h = harness();
    h.state_mut().new_naca_airfoil("2412", 81, true);
    h.run_steps(2);
    {
        let s = &mut h.state_mut().settings;
        (s.tolerance_goal, s.auto_tolerance, s.tolerance) = (true, false, 1e-5);
    }
    h.run_steps(2);
    h.state_mut().on_fit();
    finish(&mut h);
    let search = h.state().projects.searches().last().expect("a search").number;
    h.state_mut().select_run(Row::Search(search));
    h.run_steps(3);
    (h, search)
}

/// The Search group of a search's report gives its target, the count it
/// started from and its result alone, and its closed head shows the result; the copy has them, and the tolerance. Review findings
/// 364, 492 and 809.
#[test]
fn the_search_group_keeps_three_facts() {
    let (mut h, search) = a_search_selected();
    let start = h.state().projects.search(search).unwrap().spline_config.num_control_points.to_string();
    let facts = h.state_mut().report_facts("Search").expect("the Search group");
    let expected = [("Target", "Max deviation"), ("Start count", start.as_str()), ("Result", "within the tolerance")];
    assert_eq!(facts, expected.map(|(l, v)| (l.to_string(), v.to_string())));
    assert!(crate::report::GROUPS.iter().any(|(name, open)| *name == "Search" && !open), "one of the report's groups");
    assert!(!h.state().group_open("Search"));
    assert!(painted_texts(&h).iter().any(|t| t == "within the tolerance"), "the closed head's values");
    let text = copied_report(&mut h);
    assert!(text.starts_with(&format!("Search {search}\n")), "{text}");
    for fact in &facts {
        assert!(has_fact(&text, fact), "{fact:?} in {text}");
    }
    assert!(text.lines().any(|l| l == "Tolerance\t1e-05, met"), "{text}");
}

/// The Solver group of a search's row and the convergence chart in it are of
/// the same fits, those the project holds: a fit deleted leaves both. Review
/// finding 806.
#[test]
fn the_solver_group_counts_the_fits_its_chart_shows() {
    let (mut h, search) = a_search_selected();
    let fits = |h: &Harness<'static, App>| h.state().projects.file.as_ref().unwrap().fits_of(search).cloned().collect::<Vec<_>>();
    let all = fits(&h);
    assert!(all.len() >= 3, "{} fits", all.len());
    let check = |h: &mut Harness<'static, App>, held: usize| {
        let runs = fits(h);
        assert_eq!(runs.len(), held);
        let evaluations: usize = runs.iter().map(|r| r.result.num_evaluations).sum();
        let seconds: f64 = runs.iter().map(|r| r.result.elapsed_seconds).sum();
        let facts = h.state_mut().report_facts("Solver").expect("the Solver group");
        let time = spline_airfoil_designer::formatting::format_duration(seconds);
        let expected = [("Fits", held.to_string()), ("Evaluations", evaluations.to_string()), ("Time", time)];
        assert_eq!(facts[..3], expected.map(|(l, v)| (l.to_string(), v)));
        assert_eq!(h.state().loss().len(), evaluations, "the chart's records");
    };
    check(&mut h, all.len());
    h.state_mut().delete_rows(&[Row::Run(all[0].number)].into_iter().collect(), false);
    h.state_mut().select_run(Row::Search(search));
    h.run_steps(3);
    check(&mut h, all.len() - 1);
}

/// The Solver group of a fit gives one count, its evaluations, and the chart
/// in it is over them; the log has a column of them and none of iterations,
/// which were always as many. Review finding 631.
#[test]
fn a_fit_counts_its_evaluations_alone() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness_of(1500.0, 1900.0);
    fit_new_naca(&mut h, "2412", 41);
    let facts = h.state_mut().report_facts("Solver").expect("the Solver group");
    assert_eq!(facts.iter().map(|(l, _)| l.as_str()).collect::<Vec<_>>(), ["Evaluations", "Time", "Converged"]);
    let records: Vec<usize> = h.state().projects.runs().last().expect("the run").history().iter().map(|r| r.iteration).collect();
    assert_eq!(facts[0].1, records.len().to_string());
    assert_eq!(records, (1..=records.len()).collect::<Vec<_>>());
    assert!(h.query_by_label("RMS error over Evaluations").is_some());
    assert!(crate::runs::column_named("Evaluations").is_some() && crate::runs::column_named("Iterations").is_none());
}

/// A group's head in the report is raised under the pointer across the
/// column, as a section's in the settings is. Review finding 457.
#[test]
fn the_report_s_heads_are_raised_as_the_settings_are() {
    use egui_kittest::kittest::Queryable;
    let mut h = harness_of(1500.0, 1900.0);
    fit_new_naca(&mut h, "2412", 41);
    let raised = h.state().palette.raised;
    let (settings, report) = (h.state().sidebar_rect, h.state().regions.report.expect("the report column"));
    for (column, name) in [(settings, "Solver"), (report, "Solver"), (report, "Curve")] {
        let head = h.query_all_by_label(name).map(|n| n.rect()).find(|r| column.contains_rect(*r)).expect("the head");
        crate::ui_tests::hover_at(&mut h, head.center());
        let fill = crate::ui_tests::fills(&h).into_iter().find(|(r, c)| *c == raised && r.contains(head.center()));
        let (fill, _) = fill.unwrap_or_else(|| panic!("{name} at {head:?} is raised"));
        // A row's fill, in from both sides of the column.
        let across = column.x_range().shrink(crate::theme::size::ROW_INSET);
        assert_eq!(fill.x_range(), across, "{name}: {fill:?} in {column:?}");
        assert_eq!(fill.height(), crate::theme::size::CONTROL_HEIGHT, "{name}");
    }
}

/// Each word of the two choices under the convergence chart fits its cell,
/// with the report column at its least width, in both languages. Review
/// finding 367.
#[test]
fn the_charts_choices_fit_the_narrowest_report_column() {
    use crate::i18n::Language;
    use egui_kittest::kittest::{NodeT, Queryable};
    let mut h = harness_of(1500.0, 1900.0);
    fit_new_naca(&mut h, "2412", 41);
    h.state_mut().report_width = Some(crate::theme::size::REPORT_MIN);
    if !h.state().group_open("Solver") {
        h.state_mut().set_group_open("Solver", true);
    }
    for language in [Language::English, Language::German] {
        h.state_mut().set_language(language);
        h.run_steps(4);
        let column = h.state().regions.report.expect("the report column");
        assert_eq!(column.width(), crate::theme::size::REPORT_MIN);
        for choices in [&["plots-loss-x-evaluations", "plots-loss-x-time"][..], &["plots-loss-log-none", "plots-loss-log-x", "plots-loss-log-y", "plots-loss-log-both"]] {
            for name in choices {
                let word = crate::i18n::t(name);
                let cell = h
                    .query_all_by_label(&word)
                    .filter(|n| n.accesskit_node().role() == egui::accesskit::Role::Button)
                    .map(|n| n.rect())
                    .find(|r| column.contains_rect(*r))
                    .unwrap_or_else(|| panic!("{word} in the report column"));
                let (_, at) = crate::mixing_tests::texts_in(&h, cell.expand(20.0)).into_iter().find(|(t, at)| *t == word && cell.contains(at.center())).expect("its word");
                assert!(cell.x_range().contains(at.left()) && cell.x_range().contains(at.right()), "{language:?}: {word} {at:?} in {cell:?}");
            }
        }
        crate::ui_tests::shot(&mut h, &format!("chart_choices_{}", language.value()));
    }
    h.state_mut().set_language(Language::English);
}
