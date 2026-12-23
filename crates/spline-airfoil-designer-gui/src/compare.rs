//! Comparing runs (explorer design, section 21). The compared runs are the
//! selected rows other than the shown run that hold a fit of the shown
//! run's airfoil: runs, and searches through the fit they ended on; where
//! that fit's own row is selected too, it is that one run. At
//! most three are drawn beside the shown run, the three nearest its row in
//! the log (on a tie the one above; with no run shown the first three);
//! selecting is comparing, so there is no command of its own, and "Stop
//! comparing" (Esc) selects the shown run alone. While a fit runs the
//! selected runs of its airfoil stay drawn behind the live curve (of
//! several airfoils fitted, the one being fitted), of more than three
//! those nearest the run shown before it. With several rows selected the
//! report names them and the runs compared over the shown run's report
//! ([`App::selection_line`]).

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use spline_airfoil_designer::formatting::number;
use spline_airfoil_designer::project::Run;

use crate::app::App;
use crate::explorer::Row;
use crate::i18n::{self, count, FluentValue};
use crate::plots::ComparedRun;

/// A whole number as `format!("{n}")` writes it, choosing a plural.
fn plain(n: usize) -> FluentValue<'static> {
    FluentValue::from(n)
}

/// At most this many compared runs are drawn.
pub const DRAWN: usize = 3;

/// The comparison as last worked out.
#[derive(Debug, Clone, Default)]
pub struct Comparing {
    /// What it was worked out for.
    key: Option<u64>,
    /// The compared rows drawn, in the log's order, with their names
    /// ("run 9410", "search 3").
    pub rows: Vec<(Row, String)>,
    /// The compared runs in all, drawn or not.
    pub total: usize,
    /// Selected runs of other airfoils: not compared.
    pub other_airfoils: usize,
    /// The run whose row in the log those drawn are the nearest: the shown
    /// run, while a fit runs the one shown before it. None where no run is
    /// shown or the log lists none of its rows: the first are drawn.
    pub near: Option<u32>,
}

impl Comparing {
    /// Whether runs are compared.
    pub fn any(&self) -> bool {
        self.total > 0
    }

    /// "run 9410", "run 9410 and run 9411", "run 9410, run 9411 and run
    /// 9413".
    fn drawn_names(&self) -> String {
        i18n::and_list(&self.rows.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>())
    }

    /// The title row's words after the run, long and short: ", compared
    /// with run 9410 and run 9411" (past three, ", compared with 3 of 7
    /// selected runs") and ", 2 compared".
    pub fn title_words(&self) -> Option<(String, String)> {
        if !self.any() {
            return None;
        }
        let long = if self.total > self.rows.len() {
            i18n::tf("actions-compared-with-some", &[("drawn", plain(self.rows.len())), ("total", plain(self.total))])
        } else {
            i18n::tf("actions-compared-with", &[("names", self.drawn_names().into())])
        };
        Some((long, i18n::tf("actions-compared-count", &[("count", plain(self.total))])))
    }

    /// The title row's tooltip: those drawn and why, and the selected runs
    /// of other airfoils.
    pub fn title_tooltip(&self) -> String {
        let names = self.drawn_names();
        let mut text = if self.total > self.rows.len() {
            let args = [("names", names.into()), ("count", plain(self.rows.len()))];
            match self.near {
                Some(run) => i18n::tf("actions-drawn-nearest-run", &[&args[..], &[("run", run.to_string().into())]].concat()),
                None => i18n::tf("actions-drawn-first", &args),
            }
        } else {
            i18n::tf("actions-drawn-beside", &[("names", names.into())])
        };
        // A sentence of its own.
        if self.other_airfoils > 0 {
            text += " ";
            text += &i18n::tf("actions-drawn-others", &[("count", plain(self.other_airfoils))]);
        }
        text
    }
}

/// Whether `row` holds `run`: its own row, or the search or the airfoil
/// whose row holds it as a folder holds its rows.
fn holds(row: Row, run: &Run) -> bool {
    match row {
        Row::Run(n) => n == run.number,
        Row::Search(s) => run.search == Some(s),
        Row::Airfoil(key) => run.airfoil == key,
    }
}

/// A row's name: "run 9410", "search 3".
fn row_name(row: Row) -> String {
    match row {
        Row::Run(n) => i18n::tf("actions-compared-run", &[("number", n.to_string().into())]),
        Row::Search(s) => i18n::tf("actions-compared-search", &[("number", s.to_string().into())]),
        Row::Airfoil(_) => i18n::t("actions-compared-airfoil"),
    }
}

/// A row's kind and number, for a message that names it at the start of a
/// sentence ("Run 9410: ...").
fn row_kind(row: Row) -> (&'static str, String) {
    match row {
        Row::Run(n) => ("run", n.to_string()),
        Row::Search(s) => ("search", s.to_string()),
        Row::Airfoil(_) => ("airfoil", String::new()),
    }
}

impl App {
    /// Works the comparison out anew where the selection, the shown run,
    /// the runs or the data changed, and hands the profile and the trace
    /// the compared runs' curves.
    pub(crate) fn refresh_compared(&mut self) {
        let table = self.table();
        let fitting = self.fitting();
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let plot = &self.main_plot;
        (self.projects.stamp, self.shown_run(), self.plotted(), fitting, Rc::as_ptr(&table) as usize).hash(&mut h);
        (plot.data_stamp(), plot.curve_density, plot.show_curve).hash(&mut h);
        // The names are in the language of the window.
        i18n::active().tag().hash(&mut h);
        self.projects.selected.iter().for_each(|r| r.hash(&mut h));
        let key = h.finish();
        if self.comparing.key == Some(key) {
            return;
        }
        let mut comparing = Comparing { key: Some(key), ..Default::default() };
        let latest = self.shown_run();
        let place = latest.and_then(|_| self.shown_place(&table));
        comparing.near = latest.filter(|_| place.is_some());
        // While a fit runs no run is on the sheet: every selected run of
        // its airfoil is compared, the one shown before it too.
        let shown = latest.filter(|_| !fitting);
        // By run, as two rows can hold one: a run's own row, which the
        // selection has before the searches', names it.
        let mut candidates: BTreeMap<u32, (usize, Row)> = BTreeMap::new();
        let mut others: BTreeSet<u32> = BTreeSet::new();
        if let Some(airfoil) = self.plotted() {
            for &row in &self.projects.selected {
                // An airfoil's row stands for its runs, not for one run.
                if matches!(row, Row::Airfoil(_)) {
                    continue;
                }
                let Some(run) = self.run_of_row(row) else { continue };
                if Some(run.number) == shown {
                    continue;
                }
                if run.airfoil != airfoil {
                    others.insert(run.number);
                    continue;
                }
                if let Some(&place) = table.places.get(&row) {
                    candidates.entry(run.number).or_insert((place, row));
                }
            }
        }
        (comparing.total, comparing.other_airfoils) = (candidates.len(), others.len());
        let mut candidates: Vec<(usize, Row)> = candidates.into_values().collect();
        // The nearest the shown run's row, on a tie the one above; without
        // one the first in the log.
        let at = place.unwrap_or(0);
        candidates.sort_by_key(|&(place, _)| (place.abs_diff(at), place));
        candidates.truncate(DRAWN);
        candidates.sort_by_key(|&(place, _)| place);
        let data = self.main_plot.data().to_vec();
        let density = self.main_plot.curve_density;
        // The compared curves are drawn on the data on screen, in its
        // frame: the chord the shown run is aligned to, if any (each curve
        // as fitted, mapped as the data are), so each lies on the points
        // it fitted however it is aligned itself.
        let frame = self.chord_on_screen();
        let mut drawn = vec![];
        for &(_, row) in &candidates {
            let Some(run) = self.run_of_row(row) else { continue };
            let name = row_name(row);
            let label = if run.result.cancelled { i18n::tf("actions-compared-cancelled", &[("name", name.as_str().into())]) } else { name.clone() };
            let counts: Vec<usize> = run.result.section_control_points.iter().map(Vec::len).collect();
            // A mix was fitted to no points: it has no deviation to say.
            let deviation = run.result.report.as_ref().filter(|_| !run.is_mix()).map_or_else(|| "none".to_string(), |r| number(r.max_deviation, ".3e"));
            let (kind, n) = row_kind(row);
            let tooltip = i18n::tf(
                "actions-compared-tip",
                &[
                    ("kind", kind.into()),
                    ("number", n.into()),
                    ("counts", crate::sidebar::count_text(&counts).into()),
                    ("deviation", deviation.into()),
                ],
            );
            let curves = match &frame {
                None => run.result.curves(),
                Some(chord) => {
                    let mut mapped = run.result.clone();
                    mapped.place(|p| chord.place(p));
                    mapped.curves()
                }
            };
            let mut compared = ComparedRun { of_mix: run.is_mix(), ..ComparedRun::of(label, tooltip, curves, &data, density) };
            // Curve off takes the curves from the profile, as the shown
            // run's; the trace measures them as before.
            if !self.main_plot.show_curve {
                compared.sampled.clear();
            }
            drawn.push(compared);
            comparing.rows.push((row, name));
        }
        self.main_plot.compared_note = (comparing.total > comparing.rows.len())
            .then(|| i18n::tf("actions-compared-note", &[("drawn", plain(comparing.rows.len())), ("total", plain(comparing.total))]));
        self.main_plot.compared = Rc::new(drawn);
        self.comparing = comparing;
    }

    /// Stop comparing (the title row's x icon, Esc): only the shown run
    /// stays selected.
    pub(crate) fn stop_comparing(&mut self) {
        let shown = self.shown_run();
        let table = self.table();
        let row = shown.and_then(|_| self.shown_place(&table)).map(|i| table.order[i]);
        self.projects.selected.clear();
        if let Some(row) = row {
            self.projects.selected.insert(row);
            self.explorer.grid.current = Some(row);
            self.explorer.grid.anchor = Some(row);
        }
        self.mark_selection();
        self.set_status(i18n::s("actions-stopped-comparing"));
    }

    /// A click on a compared run's line, on the profile or in the trace: that
    /// run is shown; the selection stays, so the one shown before is compared
    /// now.
    pub(crate) fn show_compared(&mut self, k: usize) {
        let Some(&(row, _)) = self.comparing.rows.get(k) else { return };
        if self.fitting() {
            self.set_status(i18n::s("actions-fit-runs-show-run"));
            return;
        }
        let Some(run) = self.run_of_row(row).cloned() else { return };
        self.show_run(&run);
        self.explorer.grid.current = Some(row);
        self.explorer.grid.reveal = true;
        self.mark_selection();
    }

    /// What is selected, by kind, in the log's words: "3 runs selected",
    /// "2 runs and 1 search selected".
    pub(crate) fn selection_words(&self) -> String {
        let (mut runs, mut searches, mut airfoils) = (0, 0, 0);
        for row in &self.projects.selected {
            match row {
                Row::Run(_) => runs += 1,
                Row::Search(_) => searches += 1,
                Row::Airfoil(_) => airfoils += 1,
            }
        }
        let kinds: Vec<String> = [(runs, "actions-selected-runs"), (searches, "actions-selected-searches"), (airfoils, "actions-selected-airfoils")]
            .into_iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, id)| i18n::tf(id, &[("count", count(n))]))
            .collect();
        i18n::tf("actions-selected", &[("items", i18n::and_list(&kinds).into())])
    }

    /// With several rows selected, the report's first line: what is
    /// selected and what of it the plots draw beside their own curve
    /// (the shown run, or the fit running), the compared runs as the
    /// title row names them: "3 runs selected; the plots compare run 4
    /// with run 7 and run 9". The shown run is marked "(not selected)"
    /// where no selected row holds it; past three the nearest in the log
    /// are named; selected runs of other airfoils are counted. None with
    /// one row selected or none: the report's title names the run.
    pub(crate) fn selection_line(&mut self) -> Option<String> {
        if self.projects.selected.len() < 2 {
            return None;
        }
        self.refresh_compared();
        // The plots' own curve: the fit running, the shown run, or a fit
        // that is no run of the log; none after a failed fit.
        let (own, run) = if self.fitting() {
            ("fit", String::new())
        } else if self.fit_failed().is_some() {
            ("none", String::new())
        } else if let Some(run) = self.shown() {
            let held = self.projects.selected.iter().any(|&row| holds(row, run));
            (if held { "run" } else { "unselected" }, run.number.to_string())
        } else if self.fit().is_some() {
            ("fit", String::new())
        } else {
            ("none", String::new())
        };
        let c = &self.comparing;
        let nearest = match c.near {
            _ if c.total <= c.rows.len() => "none",
            Some(_) => "nearest",
            None => "first",
        };
        let args = [
            ("own", FluentValue::from(own)),
            ("run", run.into()),
            ("names", c.drawn_names().into()),
            ("drawn", plain(c.rows.len())),
            ("total", plain(c.total)),
            ("nearest", nearest.into()),
        ];
        // With no run shown the plots show the airfoil's points; where it
        // is not selected, and all selected is of other airfoils, that is
        // why they show none of it.
        let on_sheet = self.plotted();
        let airfoil_of = |row: &Row| match *row {
            Row::Run(n) => self.projects.run(n).map(|r| r.airfoil),
            Row::Search(n) => self.projects.search(n).map(|s| s.airfoil),
            Row::Airfoil(key) => Some(key),
        };
        let points_of = on_sheet.filter(|&key| self.projects.selected.contains(&Row::Airfoil(key))).and_then(|key| self.projects.airfoil_arc(key));
        let all_others = c.other_airfoils > 0 && self.projects.selected.iter().all(|row| airfoil_of(row) != on_sheet);
        let mut others = c.other_airfoils;
        let plots = match (own, c.rows.len(), points_of) {
            ("none", 0, Some(airfoil)) => {
                let fitted = self.projects.runs().iter().any(|r| r.airfoil == airfoil.key);
                i18n::tf("actions-plots-show-points", &[("name", airfoil.outline.display_name().into()), ("fitted", if fitted { "yes" } else { "no" }.into())])
            }
            ("none", 0, None) if all_others => {
                others = 0;
                i18n::t("actions-plots-show-none-of-others")
            }
            ("none", 0, None) => i18n::t("actions-plots-show-none"),
            ("none", 1, _) => i18n::tf("actions-plots-show", &args),
            ("none", ..) => i18n::tf("actions-plots-compare", &args),
            (_, 0, _) => i18n::tf("actions-plots-show-own-alone", &args),
            _ => i18n::tf("actions-plots-compare-own", &args),
        };
        // Each a clause of its own, joined by "; ".
        let mut line = vec![self.selection_words(), plots];
        if others > 0 {
            line.push(i18n::tf("actions-plots-others", &[("count", count(others))]));
        }
        Some(line.join("; "))
    }

    /// The compared run drawn in ink: the one a row under the pointer in
    /// the log holds, its own or that of the search that ended on it.
    pub(crate) fn compared_ink(&self) -> Option<usize> {
        let row = self.explorer.grid.hovered_row.filter(|row| !matches!(row, Row::Airfoil(_)))?;
        let number = |row: Row| self.run_of_row(row).map(|r| r.number);
        let hovered = number(row)?;
        self.comparing.rows.iter().position(|(r, _)| number(*r) == Some(hovered))
    }
}

#[cfg(test)]
mod i18n_tests {
    use super::*;
    use crate::i18n::{Locale, ThreadLocale};

    fn comparing(drawn: &[u32], total: usize, others: usize, near: Option<u32>) -> Comparing {
        let rows = drawn.iter().map(|&n| (Row::Run(n), row_name(Row::Run(n)))).collect();
        Comparing { rows, total, other_airfoils: others, near, ..Default::default() }
    }

    /// The title row's words and tooltip say what they said before their
    /// texts were messages.
    #[test]
    fn the_title_row_keeps_its_english() {
        let _en = ThreadLocale::new(Locale::En);
        let c = comparing(&[2, 3, 24], 3, 0, Some(1));
        assert_eq!(c.title_words().unwrap(), (", compared with run 2, run 3 and run 24".to_string(), ", 3 compared".to_string()));
        assert_eq!(c.title_tooltip(), "Drawn beside it: run 2, run 3 and run 24.");
        let c = comparing(&[2, 3, 24], 4, 1, Some(1));
        assert_eq!(c.title_words().unwrap().0, ", compared with 3 of 4 selected runs");
        assert_eq!(
            c.title_tooltip(),
            "Drawn beside it: run 2, run 3 and run 24, the 3 nearest run 1 in the log. 1 selected run is of another airfoil and is not drawn."
        );
        let c = comparing(&[2, 3, 24], 1004, 1200, None);
        assert_eq!(
            c.title_tooltip(),
            "Drawn beside it: run 2, run 3 and run 24, the first 3 in the log. 1200 selected runs are of other airfoils and are not drawn."
        );
        assert_eq!(row_name(Row::Search(3)), "search 3");
        let tip = |kind: &str, deviation: &str| {
            i18n::tf("actions-compared-tip", &[("kind", kind.into()), ("number", "9".into()), ("counts", "2 × 11".into()), ("deviation", deviation.into())])
        };
        assert_eq!(tip("run", "1.234e-05"), "Run 9: 2 × 11 control points, max deviation 1.234e-05. Click to show it.");
        assert_eq!(tip("search", "none"), "Search 9: 2 × 11 control points. Click to show it.");
    }

    /// The report's selection line, clause by clause.
    #[test]
    fn the_selection_line_keeps_its_english() {
        let _en = ThreadLocale::new(Locale::En);
        let plots = |id: &str, own: &str, names: &str, nearest: &str| {
            let args = [
                ("own", FluentValue::from(own.to_string())),
                ("run", "4".into()),
                ("names", names.to_string().into()),
                ("drawn", plain(3)),
                ("total", plain(1200)),
                ("nearest", nearest.to_string().into()),
            ];
            i18n::tf(id, &args)
        };
        assert_eq!(plots("actions-plots-show-own-alone", "fit", "", "none"), "the plots show the fit alone");
        assert_eq!(plots("actions-plots-show-own-alone", "unselected", "", "none"), "the plots show run 4 (not selected) alone");
        assert_eq!(plots("actions-plots-compare-own", "run", "run 7 and run 9", "none"), "the plots compare run 4 with run 7 and run 9");
        assert_eq!(plots("actions-plots-compare-own", "run", "run 7, run 8 and run 9", "nearest"), "the plots compare run 4 with run 7, run 8 and run 9, the nearest 3 of 1200 in the log");
        assert_eq!(plots("actions-plots-compare", "none", "run 7 and run 9", "none"), "the plots compare run 7 and run 9");
        assert_eq!(plots("actions-plots-compare", "none", "run 7, run 8 and run 9", "first"), "the plots compare run 7, run 8 and run 9, the first 3 of 1200 in the log");
        assert_eq!(plots("actions-plots-show", "none", "run 7", "none"), "the plots show run 7");
        assert_eq!(i18n::tf("actions-plots-others", &[("count", count(1))]), "1 of another airfoil is not drawn");
        assert_eq!(i18n::tf("actions-plots-others", &[("count", count(1200))]), "1,200 of other airfoils are not drawn");
        let kinds = [i18n::tf("actions-selected-runs", &[("count", count(2))]), i18n::tf("actions-selected-searches", &[("count", count(1))])];
        assert_eq!(i18n::tf("actions-selected", &[("items", i18n::and_list(&kinds).into())]), "2 runs and 1 search selected");
    }

    #[test]
    fn the_comparison_is_said_in_german() {
        let _de = ThreadLocale::new(Locale::De);
        let c = comparing(&[2, 3, 24], 3, 0, Some(1));
        assert_eq!(c.title_words().unwrap().0, ", verglichen mit Lauf 2, Lauf 3 und Lauf 24");
        assert_eq!(row_name(Row::Search(3)), "Suche 3");
    }
}
