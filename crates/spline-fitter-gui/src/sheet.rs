//! The body of the window right of the settings column: the sheet (its
//! title row, the profile and the legend strip, with the report column at
//! its right where there is room) over the log, a draggable rule between
//! them. Every size follows from the window and the user's drags, measured
//! anew on every frame (Logbook, section 5).

use eframe::egui::{self, Align, Layout, Rect, RichText, Sense, Ui};

use crate::app::App;
use crate::theme::{size, typeface, Glyph};
use crate::widgets;

/// Where the regions of the body were drawn on the last frame (the tests
/// read them).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Regions {
    pub body: Rect,
    pub sheet: Rect,
    pub title: Rect,
    pub profile: Rect,
    pub legend: Rect,
    /// The report column; none while it is folded into the title row.
    pub report: Option<Rect>,
    /// The log; none while it is hidden.
    pub log: Option<Rect>,
    /// The rule between the sheet and the log.
    pub rule: Option<Rect>,
}

impl Default for Regions {
    fn default() -> Self {
        let none = Rect::NOTHING;
        Regions { body: none, sheet: none, title: none, profile: none, legend: none, report: None, log: None, rule: None }
    }
}

/// The tabs of the sheet's title row while the report column is folded.
pub const SHEET_TABS: [&str; 3] = ["Profile", "Report", "Points"];

/// The log's height by default for a body this tall: about 48 % of it, in
/// whole rows.
pub fn default_log_height(body: f32) -> f32 {
    let rows = ((size::LOG_SHARE * body - size::LOG_FIXED) / size::ROW_HEIGHT).floor().max(1.0);
    size::LOG_FIXED + rows * size::ROW_HEIGHT
}

/// The display toggles of the legend strip.
#[derive(Debug, Clone, Copy, PartialEq)]
enum PlotToggle {
    Curve,
    Polygon,
    Knots,
    Comb,
    Extrema,
    Deviation,
}

impl PlotToggle {
    const ALL: [PlotToggle; 6] =
        [PlotToggle::Curve, PlotToggle::Polygon, PlotToggle::Knots, PlotToggle::Comb, PlotToggle::Extrema, PlotToggle::Deviation];

    fn text(self) -> &'static str {
        match self {
            PlotToggle::Curve => crate::dialogs::CURVE_TOGGLE,
            PlotToggle::Polygon => "Control polygon",
            PlotToggle::Knots => "Knots",
            PlotToggle::Comb => crate::dialogs::COMB_TOGGLE,
            PlotToggle::Extrema => "Curvature points",
            PlotToggle::Deviation => crate::dialogs::DEVIATION_TOGGLE,
        }
    }
}

impl App {
    /// The body: the sheet over the log, or the sheet alone while the log
    /// is hidden (Ctrl+Shift+E).
    pub fn body(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        egui::CentralPanel::default().frame(egui::Frame::new().fill(p.frame)).show(ui, |ui| {
            let body = ui.max_rect();
            let window = ui.ctx().content_rect().width();
            let mut regions = Regions { body, ..Default::default() };
            self.convergence_seen = None;
            let sheet = if self.explorer_visible {
                let (sheet, rule, log) = self.split(body);
                regions.rule = Some(rule);
                regions.log = Some(log);
                self.log_band(ui, log);
                let response = widgets::drag_rule(ui, &p, egui::Id::unique("sheet_log_rule"), rule);
                if response.double_clicked() {
                    // Back to the share it starts with.
                    self.log_height = None;
                    self.sheet_folded = false;
                    self.store.set_float("panels/log_height", -1.0);
                    self.store.set_bool("panels/sheet_folded", false);
                } else if response.dragged() {
                    if let Some(at) = response.interact_pointer_pos() {
                        let sheet = at.y - body.top();
                        self.sheet_folded = sheet < size::SHEET_MIN_HEIGHT;
                        self.log_height = Some(body.bottom() - at.y);
                    }
                } else if response.drag_stopped() {
                    if let Some(h) = self.log_height {
                        self.store.set_float("panels/log_height", f64::from(h));
                    }
                    self.store.set_bool("panels/sheet_folded", self.sheet_folded);
                }
                sheet
            } else {
                body
            };
            self.sheet(ui, sheet, window, &mut regions);
            self.regions = regions;
        });
    }

    /// The sheet, the rule and the log in `body`: the log by the user's
    /// drag or its default, whole rows, never past the sheet's minimum
    /// (unless the sheet was folded to its title row).
    fn split(&self, body: Rect) -> (Rect, Rect, Rect) {
        let least = size::LOG_FIXED + size::ROW_HEIGHT;
        let log = if self.sheet_folded {
            body.height() - size::BAR_HEIGHT - 1.0
        } else {
            let most = (body.height() - size::SHEET_MIN_HEIGHT - 1.0).max(least);
            self.log_height.unwrap_or_else(|| default_log_height(body.height())).clamp(least, most)
        };
        let log = log.min(body.height() - size::BAR_HEIGHT - 1.0).max(0.0);
        let sheet = Rect::from_min_size(body.min, egui::vec2(body.width(), body.height() - log - 1.0));
        let rule = Rect::from_min_size(egui::pos2(body.left(), sheet.bottom()), egui::vec2(body.width(), 1.0));
        let log = Rect::from_min_max(egui::pos2(body.left(), rule.bottom()), body.max);
        (sheet, rule, log)
    }

    /// The width of the report column in a window this wide: the user's,
    /// else 280, or 320 in windows of 1440 and more.
    pub fn report_width(&self, window: f32) -> f32 {
        let default = if window >= size::REPORT_WIDE_WINDOW { size::REPORT_WIDE } else { size::REPORT_NARROW };
        self.report_width.unwrap_or(default).clamp(size::REPORT_MIN, size::REPORT_MAX)
    }

    /// The sheet in `rect`: the report column at its right when it leaves
    /// the profile 640, else its tabs in the title row.
    fn sheet(&mut self, ui: &mut Ui, rect: Rect, window: f32, regions: &mut Regions) {
        let p = self.palette.clone();
        regions.sheet = rect;
        let width = self.report_width(window);
        let column = self.report_column && rect.width() - width - 1.0 >= size::PROFILE_MIN_WIDTH;
        let left = if column {
            let report = Rect::from_min_max(egui::pos2(rect.right() - width, rect.top()), rect.max);
            let line = Rect::from_min_max(egui::pos2(report.left() - 1.0, rect.top()), egui::pos2(report.left(), rect.bottom()));
            regions.report = Some(report);
            self.report_side(ui, report);
            let response = widgets::drag_rule(ui, &p, egui::Id::unique("report_rule"), line);
            if response.double_clicked() {
                self.report_width = None;
                self.store.set_float("panels/report_width", -1.0);
            } else if response.dragged() {
                if let Some(at) = response.interact_pointer_pos() {
                    let most = (rect.width() - 1.0 - size::PROFILE_MIN_WIDTH).min(size::REPORT_MAX);
                    self.report_width = Some((rect.right() - at.x).clamp(size::REPORT_MIN, most.max(size::REPORT_MIN)));
                }
            } else if response.drag_stopped() {
                if let Some(w) = self.report_width {
                    self.store.set_float("panels/report_width", f64::from(w));
                }
            }
            Rect::from_min_max(rect.min, egui::pos2(line.left(), rect.bottom()))
        } else {
            rect
        };
        let title = Rect::from_min_size(left.min, egui::vec2(left.width(), size::BAR_HEIGHT.min(left.height())));
        regions.title = title;
        self.title_row(ui, title, !column, rect.width() >= width + 1.0 + size::PROFILE_MIN_WIDTH);
        ui.painter().hline(title.x_range(), title.bottom() - 0.5, egui::Stroke::new(1.0, p.rule));
        let below = Rect::from_min_max(egui::pos2(left.left(), title.bottom()), left.max);
        if below.height() < 1.0 {
            return;
        }
        // Folded, the title row's tabs choose what the sheet shows.
        if !column && self.sheet_tab != 0 {
            self.report_tab_content(ui, below);
            return;
        }
        let strip = size::BAR_HEIGHT.min(below.height());
        let profile = Rect::from_min_max(below.min, egui::pos2(below.right(), below.bottom() - strip));
        let legend = Rect::from_min_max(egui::pos2(below.left(), profile.bottom()), below.max);
        regions.profile = profile;
        regions.legend = legend;
        if profile.height() > 1.0 {
            // The tolerance line follows the settings: shown as soon as the
            // goal is a largest deviation, drawn from the data, not the fit.
            let s = &self.settings;
            let goal = s.tolerance_mode() && s.tolerance_metric == spline_fitter::models::ToleranceMetric::MaxDeviation;
            self.main_plot.set_tolerance(Some(s.tolerance).filter(|t| goal && t.is_finite() && *t > 0.0));
            ui.painter().rect_filled(profile, 0.0, p.sheet);
            let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(profile).layout(Layout::top_down(Align::Min)));
            inside.set_clip_rect(profile.intersect(ui.clip_rect()));
            self.main_plot.show(&mut inside, &p, self.zoom_ms);
        }
        ui.painter().hline(legend.x_range(), legend.top() + 0.5, egui::Stroke::new(1.0, p.rule));
        self.legend_strip(ui, legend);
    }

    /// The title row: the airfoil and the run at the left, then (folded)
    /// the short verdict and the tabs; at the right the Export icon, and
    /// the icon that shows a hidden report column where it fits.
    fn title_row(&mut self, ui: &mut Ui, rect: Rect, folded: bool, column_fits: bool) {
        let p = self.palette.clone();
        ui.painter().rect_filled(rect, 0.0, p.frame);
        let mut row = ui.new_child(
            egui::UiBuilder::new().max_rect(rect.shrink2(egui::vec2(size::INSET, 2.0))).layout(Layout::left_to_right(Align::Center)),
        );
        row.set_clip_rect(rect.intersect(ui.clip_rect()));
        row.spacing_mut().item_spacing.x = size::LABEL_GAP;
        // The right end first, so the texts at the left take what it leaves.
        let right = row.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
            if folded
                && !self.report_column
                && column_fits
                && widgets::flat_icon_button(ui, &p, Glyph::ChevronLeft, "Show the report column").clicked()
            {
                self.set_report_column(true);
            }
            if folded && self.sheet_tab != 0 {
                self.copy_icon(ui);
            }
            self.export_menu(ui);
            ui.min_rect().width()
        });
        let used = right.inner + size::LABEL_GAP;
        let room = (rect.width() - 2.0 * size::INSET - used).max(0.0);
        let mut left = row.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_size(row.max_rect().min, egui::vec2(room, row.max_rect().height())))
                .layout(Layout::left_to_right(Align::Center)),
        );
        left.spacing_mut().item_spacing.x = size::LABEL_GAP;
        let name = match &self.airfoil {
            Some(a) => a.display_name().to_string(),
            None => "No airfoil".to_string(),
        };
        left.add(egui::Label::new(RichText::new(name).font(crate::fonts::bold_id(typeface::TITLE)).color(p.ink)).truncate());
        let run = self.run_words();
        if !run.is_empty() {
            left.add(egui::Label::new(RichText::new(run).color(p.pencil)).truncate());
        }
        if !folded {
            return;
        }
        if let Some(v) = self.verdict() {
            let shown = left.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
                if let Some(lamp) = v.lamp {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, size::CONTROL_HEIGHT), Sense::hover());
                    let color = if lamp == Glyph::LampCancelled { p.pencil } else { p.alert };
                    lamp.paint(ui.painter(), r.center(), 10.0, color);
                }
                ui.add(egui::Label::new(RichText::new(&v.short).color(p.ink)).truncate());
            });
            shown.response.on_hover_text(&v.full);
        }
        let mut tab = self.sheet_tab;
        if widgets::caption_tabs(&mut left, &p, &mut tab, &SHEET_TABS) {
            self.set_sheet_tab(tab);
        }
    }

    /// The shown run in words for the title row: "run 17", "run 17 of
    /// search 3", "fitting" or "not fitted yet".
    fn run_words(&self) -> String {
        if self.fitting() {
            return "fitting".into();
        }
        if self.airfoil.is_none() {
            return String::new();
        }
        match self.projects.shown() {
            Some(run) => match run.search {
                Some(s) => format!("run {} of search {s}", run.number),
                None => format!("run {}", run.number),
            },
            None if self.fit.is_some() => String::new(),
            None => "not fitted yet".into(),
        }
    }

    /// Chooses the folded sheet's tab: the profile, or the report's Report
    /// or Points tab.
    pub fn set_sheet_tab(&mut self, tab: usize) {
        self.sheet_tab = tab.min(SHEET_TABS.len() - 1);
        if self.sheet_tab > 0 {
            self.set_report_tab(self.sheet_tab - 1);
        }
    }

    /// The Export icon and its menu: the three ways out for the shown fit,
    /// dimmed with none.
    fn export_menu(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let has_fit = self.fit.is_some() && !self.fitting();
        let tip = if has_fit { "Export the shown fit" } else { "Export the shown fit: fit the airfoil first" };
        let button = widgets::named_icon_button(ui, &p, Glyph::Export, has_fit, "Export", tip);
        let entries =
            [("Export CAD (STEP, IGES, DXF)...", "Ctrl+E"), ("Save spline (.spline.dat)...", ""), ("Save fitted airfoil (.dat)...", "")];
        let style = crate::app::menu_items_style(&p);
        egui::Popup::menu(&button).style(style).align(egui::RectAlign::BOTTOM_END).show(|ui| {
            let m = crate::app::MenuLayout::of(ui, &entries, false);
            if m.item(ui, &p, entries[0], has_fit, None) {
                self.on_export_cad();
            }
            if m.item(ui, &p, entries[1], has_fit, None) {
                self.on_save_spline();
            }
            if m.item(ui, &p, entries[2], has_fit, None) {
                self.on_save_airfoil();
            }
        });
    }

    /// The legend strip: the plot's toggles in one row; where they do not
    /// fit, the row scrolls sideways.
    fn legend_strip(&mut self, ui: &mut Ui, rect: Rect) {
        let p = self.palette.clone();
        ui.painter().rect_filled(rect.with_min_y(rect.top() + 1.0), 0.0, p.frame);
        let inner = rect.shrink2(egui::vec2(size::CONTROL_GAP, 0.0)).with_min_y(rect.top() + 1.0);
        let mut strip = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(Layout::left_to_right(Align::Center)));
        strip.set_clip_rect(inner.intersect(ui.clip_rect()));
        egui::ScrollArea::horizontal()
            .id_salt("legend_strip")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(&mut strip, |ui| {
                ui.set_min_height(inner.height());
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
                    for toggle in PlotToggle::ALL {
                        self.plot_toggle(ui, toggle);
                    }
                });
            });
    }

    /// One of the plot's display toggles.
    fn plot_toggle(&mut self, ui: &mut Ui, toggle: PlotToggle) {
        let p = self.palette.clone();
        let plot = &mut self.main_plot;
        match toggle {
            PlotToggle::Curve => crate::dialogs::curve_toggle(self, ui),
            PlotToggle::Polygon => {
                let tip = "Display the control points of every section\nand the lines joining them.";
                if widgets::toggle_button(ui, &p, toggle.text(), plot.show_polygon, tip).clicked() {
                    plot.show_polygon = !plot.show_polygon;
                }
            }
            PlotToggle::Knots => {
                if widgets::toggle_button(ui, &p, toggle.text(), plot.show_knots, "Mark the curve points at the knots of every section.")
                    .clicked()
                {
                    plot.show_knots = !plot.show_knots;
                    plot.refresh_knots();
                }
            }
            PlotToggle::Comb => crate::dialogs::comb_toggle(self, ui),
            PlotToggle::Extrema => {
                let tip = "Mark the curvature extrema the fit report counts (dots)\nand the inflections, where the curvature changes sign (rings).";
                if widgets::toggle_button(ui, &p, toggle.text(), plot.show_extrema, tip).clicked() {
                    plot.show_extrema = !plot.show_extrema;
                    plot.refresh_extrema();
                }
            }
            PlotToggle::Deviation => crate::dialogs::deviation_toggle(self, ui),
        }
    }
}
