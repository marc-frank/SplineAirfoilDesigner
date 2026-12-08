//! Comparing runs (explorer design, section 21). The compared runs are the
//! selected rows other than the shown run that hold a fit of the shown
//! run's airfoil: runs, and searches through the fit they ended on. At
//! most three are drawn beside the shown run, the three nearest its row in
//! the log (on a tie the one above); selecting is comparing, so there is
//! no command of its own, and "Stop comparing" (Esc) selects the shown run
//! alone. While a fit runs the selected runs of its airfoil stay drawn
//! behind the live curve.

use std::hash::{Hash, Hasher};
use std::rc::Rc;

use spline_fitter::formatting::number;

use crate::app::App;
use crate::explorer::Row;
use crate::plots::ComparedRun;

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
    /// The compared rows in all, drawn or not.
    pub total: usize,
    /// Selected rows of other airfoils: not compared.
    pub other_airfoils: usize,
    /// The shown run's name ("run 9412"), where one is shown.
    pub shown: Option<String>,
}

impl Comparing {
    /// Whether runs are compared.
    pub fn any(&self) -> bool {
        self.total > 0
    }

    /// "run 9410", "run 9410 and run 9411", "run 9410, run 9411 and run
    /// 9413".
    fn drawn_names(&self) -> String {
        let names: Vec<&str> = self.rows.iter().map(|(_, n)| n.as_str()).collect();
        match names.as_slice() {
            [] => String::new(),
            [one] => one.to_string(),
            [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        }
    }

    /// The title row's words after the run, long and short: ", compared
    /// with run 9410 and run 9411" (past three, ", compared with 3 of 7
    /// selected runs") and ", 2 compared".
    pub fn title_words(&self) -> Option<(String, String)> {
        if !self.any() {
            return None;
        }
        let long = if self.total > self.rows.len() {
            format!(", compared with {} of {} selected runs", self.rows.len(), self.total)
        } else {
            format!(", compared with {}", self.drawn_names())
        };
        Some((long, format!(", {} compared", self.total)))
    }

    /// The title row's tooltip: those drawn and why, and the selected runs
    /// of other airfoils.
    pub fn title_tooltip(&self) -> String {
        let shown = self.shown.clone().unwrap_or_else(|| "the shown run".into());
        let mut text = if self.total > self.rows.len() {
            format!("Drawn beside it: {}, the {} nearest {shown} in the log.", self.drawn_names(), self.rows.len())
        } else {
            format!("Drawn beside it: {}.", self.drawn_names())
        };
        match self.other_airfoils {
            0 => {}
            1 => text += " 1 selected run is of another airfoil and is not drawn.",
            n => text += &format!(" {n} selected runs are of other airfoils and are not drawn."),
        }
        text
    }

    /// The report column's reading line: "3 runs selected. This is the
    /// report of run 9412, the one on the sheet; run 9410 and run 9411 are
    /// drawn beside it. Pivot (P) lists how they differ."
    pub fn report_line(&self, selected: usize) -> Option<String> {
        let shown = self.shown.as_ref().filter(|_| self.any())?;
        let verb = if self.rows.len() == 1 { "is" } else { "are" };
        Some(format!(
            "{selected} runs selected. This is the report of {shown}, the one on the sheet; {} {verb} drawn beside it. Pivot (P) lists how they differ.",
            self.drawn_names()
        ))
    }
}

/// A row's name: "run 9410", "search 3".
fn row_name(row: Row) -> String {
    match row {
        Row::Run(n) => format!("run {n}"),
        Row::Search(s) => format!("search {s}"),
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
        (self.projects.stamp, self.projects.shown_run, self.projects.current, fitting, Rc::as_ptr(&table) as usize).hash(&mut h);
        (plot.data_stamp(), plot.curve_density, plot.show_curve).hash(&mut h);
        self.projects.selected.iter().for_each(|r| r.hash(&mut h));
        let key = h.finish();
        if self.comparing.key == Some(key) {
            return;
        }
        let mut comparing = Comparing { key: Some(key), ..Default::default() };
        // While a fit runs no run is on the sheet: every selected run of
        // its airfoil is compared, nearest the current row.
        let shown = if fitting { None } else { self.projects.shown_run };
        comparing.shown = shown.map(|n| format!("run {n}"));
        let at = shown
            .and_then(|_| self.shown_place(&table))
            .or_else(|| self.explorer.current.and_then(|c| table.places.get(&c).copied()))
            .unwrap_or(0);
        let mut candidates: Vec<(usize, Row)> = vec![];
        if let Some(airfoil) = self.projects.current {
            for &row in &self.projects.selected {
                let Some(run) = self.projects.run_of_row(row) else { continue };
                if Some(run.number) == shown {
                    continue;
                }
                if run.airfoil != airfoil {
                    comparing.other_airfoils += 1;
                    continue;
                }
                if let Some(&place) = table.places.get(&row) {
                    candidates.push((place, row));
                }
            }
        }
        comparing.total = candidates.len();
        // The nearest the shown row; on a tie the one above.
        candidates.sort_by_key(|&(place, _)| (place.abs_diff(at), place));
        candidates.truncate(DRAWN);
        candidates.sort_by_key(|&(place, _)| place);
        let data = self.main_plot.data().to_vec();
        let density = self.main_plot.curve_density;
        let mut drawn = vec![];
        for &(_, row) in &candidates {
            let Some(run) = self.projects.run_of_row(row) else { continue };
            let name = row_name(row);
            let label = if run.result.cancelled { format!("{name}, cancelled") } else { name.clone() };
            let counts: Vec<usize> = run.result.section_control_points.iter().map(Vec::len).collect();
            let deviation = run.result.report.as_ref().map(|r| format!(", max deviation {}", number(r.max_deviation, ".3e"))).unwrap_or_default();
            let mut title = name.clone();
            title[..1].make_ascii_uppercase();
            let tooltip = format!("{title}: {} control points{deviation}. Click to show it.", crate::sidebar::count_text(&counts));
            let curves = if self.main_plot.show_curve { run.result.curves() } else { vec![] };
            drawn.push(ComparedRun::of(label, tooltip, curves, &data, density));
            comparing.rows.push((row, name));
        }
        self.main_plot.compared_note = (comparing.total > comparing.rows.len()).then(|| format!("{} of {} selected runs drawn", comparing.rows.len(), comparing.total));
        self.main_plot.compared = Rc::new(drawn);
        self.comparing = comparing;
    }

    /// Stop comparing (the title row's x icon, Esc): only the shown run
    /// stays selected.
    pub(crate) fn stop_comparing(&mut self) {
        let shown = self.projects.shown_run;
        let table = self.table();
        let row = shown.and_then(|_| self.shown_place(&table)).map(|i| table.order[i]);
        self.projects.selected.clear();
        if let Some(row) = row {
            self.projects.selected.insert(row);
            self.explorer.current = Some(row);
            self.explorer.anchor = Some(row);
        }
        self.mark_selection();
        self.set_status("Stopped comparing");
    }

    /// A click on a compared run's line on the profile: that run is shown;
    /// the selection stays, so the one shown before is compared now.
    pub(crate) fn show_compared(&mut self, k: usize) {
        let Some(&(row, _)) = self.comparing.rows.get(k) else { return };
        if self.fitting() {
            self.set_status("Cancel the fit (Esc) to show another run");
            return;
        }
        let Some(run) = self.projects.run_of_row(row).cloned() else { return };
        self.show_run(&run);
        self.explorer.current = Some(row);
        self.explorer.reveal = true;
        self.mark_selection();
    }

    /// The compared run drawn in ink: the one whose row is under the
    /// pointer in the log.
    pub(crate) fn compared_ink(&self) -> Option<usize> {
        let row = self.explorer.hovered_row?;
        self.comparing.rows.iter().position(|(r, _)| *r == row)
    }
}
