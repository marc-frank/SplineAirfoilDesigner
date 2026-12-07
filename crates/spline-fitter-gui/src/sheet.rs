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
    /// The report column, the 1-point rule at its left included; none
    /// while it is folded into the title row or hidden.
    pub report: Option<Rect>,
    /// Whether the report column has room beside the profile (shown or
    /// hidden by the user): View > Fit report picks the sheet's Report tab
    /// only where it has not.
    pub column_fits: bool,
    /// The log; none while it is hidden.
    pub log: Option<Rect>,
    /// The rule between the sheet and the log.
    pub rule: Option<Rect>,
}

impl Default for Regions {
    fn default() -> Self {
        let none = Rect::NOTHING;
        Regions {
            body: none,
            sheet: none,
            title: none,
            profile: none,
            legend: none,
            report: None,
            column_fits: false,
            log: None,
            rule: None,
        }
    }
}

/// The tabs of the sheet's title row while the report column is folded.
pub const SHEET_TABS: [&str; 3] = ["Profile", "Report", "Points"];

/// The verdict's lamp glyph in the title row.
const LAMP: f32 = 10.0;

/// The log's height by default for a body this tall: about 48 % of it, in
/// whole rows.
pub fn default_log_height(body: f32) -> f32 {
    let rows = ((size::LOG_SHARE * body - size::LOG_FIXED) / size::ROW_HEIGHT).floor().max(1.0);
    size::LOG_FIXED + rows * size::ROW_HEIGHT
}

/// The least and the most height of the log in a body this tall while the
/// sheet is not folded: one row, and what leaves the sheet its minimum.
fn log_range(body: f32) -> (f32, f32) {
    let least = size::LOG_FIXED + size::ROW_HEIGHT;
    (least, (body - size::SHEET_MIN_HEIGHT - 1.0).max(least))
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
                        // Kept within what the log can be, so a drag past
                        // the window's edge is remembered as the least.
                        let (least, most) = log_range(body.height());
                        self.log_height = Some((body.bottom() - at.y).clamp(least, most));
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
        let log = if self.sheet_folded {
            body.height() - size::BAR_HEIGHT - 1.0
        } else {
            let (least, most) = log_range(body.height());
            self.log_height.unwrap_or_else(|| default_log_height(body.height())).clamp(least, most)
        };
        let log = log.min(body.height() - size::BAR_HEIGHT - 1.0).max(0.0);
        let sheet = Rect::from_min_size(body.min, egui::vec2(body.width(), body.height() - log - 1.0));
        let rule = Rect::from_min_size(egui::pos2(body.left(), sheet.bottom()), egui::vec2(body.width(), 1.0));
        let log = Rect::from_min_max(egui::pos2(body.left(), rule.bottom()), body.max);
        (sheet, rule, log)
    }

    /// The report column's width in a sheet `sheet` wide, in a window
    /// `window` wide; none where it does not fit. Its default is 280, or
    /// 320 in windows of 1440 and more. It shows while the smaller of the
    /// user's width and the default leaves the profile 640 (section 5: a
    /// window of 1262 at the least settings column), and then has the
    /// user's width as far as the profile keeps its 640: a column dragged
    /// wide narrows in a smaller window before it folds. The 1-point rule at
    /// its left is part of it.
    pub fn report_column_width(&self, sheet: f32, window: f32) -> Option<f32> {
        let default = if window >= size::REPORT_WIDE_WINDOW { size::REPORT_WIDE } else { size::REPORT_NARROW };
        let wanted = self.report_width.unwrap_or(default).clamp(size::REPORT_MIN, size::REPORT_MAX);
        let room = sheet - size::PROFILE_MIN_WIDTH;
        (room >= wanted.min(default)).then(|| wanted.min(room))
    }

    /// The sheet in `rect`: the report column at its right when it leaves
    /// the profile 640, else its tabs in the title row.
    fn sheet(&mut self, ui: &mut Ui, rect: Rect, window: f32, regions: &mut Regions) {
        let p = self.palette.clone();
        regions.sheet = rect;
        let fits = self.report_column_width(rect.width(), window);
        regions.column_fits = fits.is_some();
        let column = fits.filter(|_| self.report_column);
        let left = if let Some(width) = column {
            let report = Rect::from_min_max(egui::pos2(rect.right() - width, rect.top()), rect.max);
            let line = Rect::from_min_max(report.min, egui::pos2(report.left() + 1.0, rect.bottom()));
            regions.report = Some(report);
            self.report_side(ui, report.with_min_x(line.right()));
            let response = widgets::drag_rule(ui, &p, egui::Id::unique("report_rule"), line);
            if response.double_clicked() {
                self.report_width = None;
                self.store.set_float("panels/report_width", -1.0);
            } else if response.dragged() {
                if let Some(at) = response.interact_pointer_pos() {
                    let most = (rect.width() - size::PROFILE_MIN_WIDTH).min(size::REPORT_MAX);
                    self.report_width = Some((rect.right() - at.x).clamp(size::REPORT_MIN, most.max(size::REPORT_MIN)));
                }
            } else if response.drag_stopped() {
                if let Some(w) = self.report_width {
                    self.store.set_float("panels/report_width", f64::from(w));
                }
            }
            Rect::from_min_max(rect.min, egui::pos2(report.left(), rect.bottom()))
        } else {
            rect
        };
        let title = Rect::from_min_size(left.min, egui::vec2(left.width(), size::BAR_HEIGHT.min(left.height())));
        regions.title = title;
        self.title_row(ui, title, column.is_none(), fits.is_some());
        ui.painter().hline(title.x_range(), title.bottom() - 0.5, egui::Stroke::new(1.0, p.rule));
        let below = Rect::from_min_max(egui::pos2(left.left(), title.bottom()), left.max);
        if below.height() < 1.0 {
            return;
        }
        // Folded, the title row's tabs choose what the sheet shows.
        if column.is_none() && self.sheet_tab != 0 {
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
        let gap = size::LABEL_GAP;
        let room = (rect.width() - 2.0 * size::INSET - right.inner - gap).max(0.0);
        let mut left = row.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_size(row.max_rect().min, egui::vec2(room, row.max_rect().height())))
                .layout(Layout::left_to_right(Align::Center)),
        );
        left.spacing_mut().item_spacing.x = gap;
        let name = match &self.airfoil {
            Some(a) => a.display_name().to_string(),
            None => "No airfoil".to_string(),
        };
        let title_font = crate::fonts::bold_id(typeface::TITLE);
        let base = egui::FontId::proportional(typeface::BASE);
        let run = self.run_words();
        // Folded, the tabs keep their room and the verdict joins the run.
        // Where the row is still too narrow the run drops first, then the
        // verdict keeps only its lamp and first word, and only then is the
        // name cut short (section 7.2).
        let verdict = if folded {
            // An older project's run gets its worst point measured here too.
            self.ensure_report_panel();
            self.verdict()
        } else {
            None
        };
        let tabs = if folded { widgets::caption_tabs_width(&left, &SHEET_TABS) + gap } else { 0.0 };
        let texts = (room - tabs).max(0.0);
        let width = |text: &str, font: &egui::FontId| if text.is_empty() { 0.0 } else { crate::fonts::layout_width(&left, text, font) + gap };
        let name_width = crate::fonts::layout_width(&left, &name, &title_font);
        let run_width = width(&run, &base);
        let lamp = verdict.as_ref().and_then(|v| v.lamp).map_or(0.0, |_| LAMP + size::CONTROL_GAP);
        let short = verdict.as_ref().map(|v| v.short.clone()).unwrap_or_default();
        let first = short.split_whitespace().next().unwrap_or_default().to_string();
        let (show_run, short) = if name_width + run_width + lamp + width(&short, &base) <= texts {
            (true, short)
        } else if name_width + lamp + width(&short, &base) <= texts {
            (false, short)
        } else {
            (false, first)
        };
        let verdict_width = verdict.as_ref().map_or(0.0, |_| lamp + width(&short, &base));
        let name_room = (texts - verdict_width - if show_run { run_width } else { 0.0 }).max(0.0);
        left.scope(|ui| {
            ui.set_max_width(name_room);
            ui.add(egui::Label::new(RichText::new(name).font(title_font).color(p.ink)).truncate());
        });
        if show_run && !run.is_empty() {
            left.add(egui::Label::new(RichText::new(run).color(p.pencil)).truncate());
        }
        if !folded {
            return;
        }
        if let Some(v) = verdict {
            let shown = left.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
                if let Some(lamp) = v.lamp {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(LAMP, size::CONTROL_HEIGHT), Sense::hover());
                    let color = if lamp == Glyph::LampCancelled { p.pencil } else { p.alert };
                    lamp.paint(ui.painter(), r.center(), LAMP, color);
                }
                ui.add(egui::Label::new(RichText::new(&short).color(p.ink)).truncate());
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
    /// fit, the row scrolls sideways, with the wheel too, and a thin bar
    /// along its bottom edge says there is more.
    fn legend_strip(&mut self, ui: &mut Ui, rect: Rect) {
        let p = self.palette.clone();
        ui.painter().rect_filled(rect.with_min_y(rect.top() + 1.0), 0.0, p.frame);
        let inner = rect.shrink2(egui::vec2(size::CONTROL_GAP, 0.0)).with_min_y(rect.top() + 1.0);
        let mut strip = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(Layout::left_to_right(Align::Center)));
        strip.set_clip_rect(inner.intersect(ui.clip_rect()));
        // The strip only scrolls sideways: the wheel's turn does that.
        if strip.rect_contains_pointer(inner) {
            strip.input_mut(|i| {
                if i.smooth_scroll_delta.x == 0.0 {
                    i.smooth_scroll_delta = egui::vec2(i.smooth_scroll_delta.y, 0.0);
                }
            });
        }
        // The bar floats in the 2 points under the toggles, always drawn
        // while the strip overflows, and widens under the pointer to be
        // dragged. Its colours are the scroll thumb's; the toggles keep
        // their own.
        let visuals = strip.visuals().clone();
        crate::theme::scroll_handles(&mut strip, &p);
        strip.visuals_mut().extreme_bg_color = p.frame;
        strip.spacing_mut().scroll = egui::style::ScrollStyle {
            floating: true,
            floating_width: 2.0,
            floating_allocated_width: 0.0,
            bar_outer_margin: 0.0,
            dormant_background_opacity: 0.0,
            active_background_opacity: 0.0,
            interact_background_opacity: 1.0,
            dormant_handle_opacity: 1.0,
            active_handle_opacity: 1.0,
            interact_handle_opacity: 1.0,
            ..strip.spacing().scroll
        };
        egui::ScrollArea::horizontal()
            .id_salt("legend_strip")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show(&mut strip, |ui| {
                *ui.visuals_mut() = visuals;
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
