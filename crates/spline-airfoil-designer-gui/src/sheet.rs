//! The body of the window right of the settings column: the sheet (its
//! title row, the profile and the legend strip, with the report column at
//! its right where there is room) over the log, a draggable rule between
//! them. Every size follows from the window and the user's drags, measured
//! anew on every frame (design language, The frame).

use eframe::egui::{self, Align, Layout, Rect, RichText, Sense, Ui};

use spline_airfoil_designer::analysis::{deviation_text, keeps_within};
use spline_airfoil_designer::formatting::number;
use spline_airfoil_designer::models::ToleranceMetric;

use crate::app::{App, Command, WorstZoom};
use crate::menu::{self, Menu};
use crate::mixing::Mode;
use crate::plots::{MainPlot, ProfileFacts, Swatch, WorstPoint};
use crate::runs::Attention;
use crate::trace::{Channel, Corridor, Probe, ProbeSelection, State, Trace, TraceFacts};
use crate::theme::{size, typeface, Glyph, Palette};
use crate::widgets;

use crate::i18n;

/// Where the parts of a sheet's row `rect` stand: its texts begin at the
/// inset, and its last icon ends where the legend strip's does.
pub(crate) fn bar_row(rect: Rect) -> Rect {
    Rect::from_min_max(rect.min + egui::vec2(size::INSET, 2.0), rect.max - egui::vec2(size::LABEL_GAP, 2.0))
}

/// The title row of a sheet, of either view: the icons and the tabs of the
/// right `end` first, from the right, so that they stand where they are
/// whatever the texts at the left say and those take what they leave.
/// Returns where the texts go and how wide they may be.
pub(crate) fn title_frame(ui: &mut Ui, rect: Rect, end: impl FnOnce(&mut Ui)) -> (Ui, f32) {
    let inner = bar_row(rect);
    let mut row = ui.new_child(egui::UiBuilder::new().id_salt("title_row").max_rect(inner).layout(Layout::left_to_right(Align::Center)));
    row.set_clip_rect(rect.intersect(ui.clip_rect()));
    row.spacing_mut().item_spacing.x = size::LABEL_GAP;
    let right = row.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
        end(ui);
        ui.min_rect().width()
    });
    let room = (inner.width() - right.inner - size::LABEL_GAP).max(0.0);
    let left = Rect::from_min_size(inner.min, egui::vec2(room, inner.height()));
    (row.new_child(egui::UiBuilder::new().max_rect(left).layout(Layout::left_to_right(Align::Center))), room)
}

/// The name in a sheet's title row, in Title Bold, cut short past `room`,
/// on the line the row's Base texts stand on; `tip` on hover, under the
/// whole name where it is cut.
pub(crate) fn title_name(ui: &mut Ui, p: &Palette, name: String, room: f32, tip: &str) {
    let font = crate::fonts::bold_id(typeface::TITLE);
    // Each text is centred in the row, a larger one's line lower.
    let up = crate::fonts::line_below_centre(ui, &font) - crate::fonts::line_below_centre(ui, &egui::FontId::proportional(typeface::BASE));
    let mut at = ui.available_rect_before_wrap().translate(egui::vec2(0.0, -up));
    at.set_width(room);
    let label = widgets::cut_label(&mut ui.new_child(egui::UiBuilder::new().max_rect(at)), RichText::new(name).font(font).color(p.ink), tip);
    ui.allocate_space(egui::vec2(label.rect.width(), size::CONTROL_HEIGHT));
}

/// The tabs of a sheet's title row: Trace where the trace does not fit
/// (`trace_tab`), Report and Points while the report column is folded,
/// after Profile; none where the profile is alone.
pub(crate) fn sheet_tabs(trace_tab: bool, folded: bool) -> Vec<usize> {
    let tabs: Vec<usize> = TAB_IDS.into_iter().filter(|t| match *t { TAB_TRACE => trace_tab, TAB_REPORT | TAB_POINTS => folded, _ => true }).collect();
    if tabs.len() > 1 { tabs } else { vec![] }
}

/// How many times the tolerance a deviation is, in the worst point's
/// callout: as [`crate::plots::times_text`] says it, with more figures
/// where it would read 1 and the ratio is not.
pub(crate) fn times_words(ratio: f64) -> String {
    let text = crate::plots::times_text(ratio);
    if text != "1" || ratio == 1.0 {
        return text;
    }
    (3..=17).map(|n| number(ratio, &format!(".{n}g"))).find(|text| text != "1").unwrap_or(text)
}

fn sheet_tab_names(tabs: &[usize]) -> Vec<&'static str> {
    tabs.iter().map(|id| i18n::s(SHEET_TABS[TAB_IDS.iter().position(|t| t == id).unwrap()])).collect()
}

/// The profile, the legend strip under it and, where it has `channels`, the
/// trace at the bottom of `below`, the sheet under its title row; unfolding,
/// `open` of the trace is in view, the rest of it past the bottom.
fn profile_rects(below: Rect, channels: &[(Channel, f32)], open: f32, regions: &mut Regions) -> (Rect, Rect, Option<Rect>) {
    let strip = size::BAR_HEIGHT.min(below.height());
    let trace = crate::trace::height(channels);
    let profile = below.with_max_y(below.bottom() - strip - trace * open);
    let legend = Rect::from_x_y_ranges(below.x_range(), profile.bottom()..=profile.bottom() + strip);
    regions.profile = profile;
    regions.legend = legend;
    (profile, legend, (trace > 0.0).then(|| Rect::from_min_size(legend.left_bottom(), egui::vec2(below.width(), trace))))
}

/// The width of an empty sheet's invitation in `rect`.
pub(crate) fn invitation_width(rect: Rect) -> f32 {
    size::INVITATION_WIDTH.min(rect.width() - 2.0 * size::INSET).max(0.0)
}

/// An empty sheet's invitation, of either view: a block `height` tall
/// centred on `rect`, which it fills, begun with its `heading`. Returns
/// where the rest goes.
pub(crate) fn invitation_block(ui: &mut Ui, p: &Palette, rect: Rect, heading: &str, height: f32) -> Ui {
    let width = invitation_width(rect);
    let top = (rect.center().y - height / 2.0).max(rect.top() + size::INSET);
    let block = Rect::from_min_size(egui::pos2(rect.center().x - width / 2.0, top), egui::vec2(width, height));
    let mut inside = ui.new_child(egui::UiBuilder::new().id_salt("invitation").max_rect(block).layout(Layout::top_down(Align::Min)));
    inside.set_clip_rect(rect.intersect(ui.clip_rect()));
    inside.spacing_mut().item_spacing.y = size::CONTROL_GAP;
    inside.label(RichText::new(heading).size(typeface::DISPLAY).color(p.ink));
    inside.add_space(size::INSET - size::CONTROL_GAP);
    inside
}

/// The recent files the empty window offers.
const RECENT_SHOWN: usize = 5;

/// Where the regions of the body were drawn on the last frame (the tests
/// read them).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Regions {
    pub body: Rect,
    pub sheet: Rect,
    pub title: Rect,
    pub profile: Rect,
    pub legend: Rect,
    /// The trace under the legend strip; none where it does not fit (or
    /// is hidden), and in the folded sheet's Trace tab where it is shown.
    pub trace: Option<Rect>,
    /// The trace is wanted and does not fit under the profile: a tab of
    /// the title row.
    pub trace_tab: bool,
    /// The rule above the trace, dragged to set each channel's height;
    /// none where the trace is not under the profile.
    pub trace_rule: Option<Rect>,
    /// The report column; none while it is folded into the title row or
    /// hidden.
    pub report: Option<Rect>,
    /// Whether the report column has room beside the profile (shown or
    /// hidden by the user): View > Fit report picks the sheet's Report tab
    /// only where it has not.
    pub column_fits: bool,
    /// The log; none while it is hidden.
    pub log: Option<Rect>,
    /// The gap between the sheet and the log, dragged to set the log's
    /// height.
    pub rule: Option<Rect>,
    /// The notice floating over the profile while the report column is
    /// folded.
    pub notice: Option<Rect>,
    /// The empty window's invitation says what a drop of the files dragged
    /// over the window does ([`App::drop_overlay`]).
    pub drop_said: bool,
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
            trace: None,
            trace_tab: false,
            trace_rule: None,
            report: None,
            column_fits: false,
            log: None,
            rule: None,
            notice: None,
            drop_said: false,
        }
    }
}

/// The trace of a sheet: its channels as drawn, how many of them its rule
/// sets the height of, and how much of it has unfolded.
pub(crate) struct SheetTrace {
    channels: Vec<(Channel, f32)>,
    sized: usize,
    open: f32,
}

impl SheetTrace {
    /// Of a sheet without a trace.
    pub(crate) fn none() -> Self {
        SheetTrace { channels: vec![], sized: 0, open: 1.0 }
    }
}

/// The tabs of the sheet's title row, in their order: Profile, then
/// Trace where the trace does not fit under the profile, then Report and
/// Points while the report column is folded; the messages that name them.
pub(crate) const SHEET_TABS: [&str; 4] = ["tab-profile", "tab-trace", "tab-report", "tab-points"];
/// What `sheet_tab` holds for each tab (the report's tabs keep 1 and 2).
pub const TAB_PROFILE: usize = 0;
pub const TAB_REPORT: usize = 1;
pub const TAB_POINTS: usize = 2;
pub const TAB_TRACE: usize = 3;
/// The tabs of `SHEET_TABS`, by what `sheet_tab` holds for them.
const TAB_IDS: [usize; 4] = [TAB_PROFILE, TAB_TRACE, TAB_REPORT, TAB_POINTS];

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
    (least, (body - size::SHEET_MIN_HEIGHT - size::SHEET_GAP).max(least))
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
    /// The airfoils mixed, in Mixing only.
    Sources,
}

impl PlotToggle {
    const ALL: [PlotToggle; 7] =
        [PlotToggle::Curve, PlotToggle::Polygon, PlotToggle::Knots, PlotToggle::Comb, PlotToggle::Extrema, PlotToggle::Deviation, PlotToggle::Sources];

    /// Whether it has an arrow that opens its settings.
    fn has_settings(self) -> bool {
        matches!(self, PlotToggle::Curve | PlotToggle::Comb | PlotToggle::Extrema | PlotToggle::Deviation)
    }

    fn text(self) -> &'static str {
        match self {
            PlotToggle::Curve => crate::i18n::s("toggle-curve"),
            PlotToggle::Polygon => crate::i18n::s("toggle-polygon"),
            PlotToggle::Knots => crate::i18n::s("toggle-knots"),
            PlotToggle::Comb => crate::i18n::s("toggle-comb"),
            PlotToggle::Extrema => crate::i18n::s("toggle-points"),
            PlotToggle::Deviation => crate::i18n::s("toggle-deviation"),
            PlotToggle::Sources => crate::i18n::s("toggle-sources"),
        }
    }
}

impl App {
    /// The body: the sheet over the log, or the sheet alone while the log
    /// is hidden (Ctrl+Shift+E).
    pub fn body(&mut self, ui: &mut Ui) {
        // Hidden, the log follows no run into view.
        if !self.explorer_visible {
            self.explorer.follow.frame_done(false);
        }
        let pinned = self.probe.pinned();
        let log = |app: &mut Self, ui: &mut Ui, log: Rect| {
            let _s = crate::perf::span("log");
            app.log_band(ui, log);
        };
        let selection = self.view_body(ui, log, |app, ui, rect, regions| {
            // A press outside the table gives up its clipboard shortcuts
            // even if the Points tab is folded away.
            if ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|q| !app.explorer.points_rect.contains(q))) {
                app.explorer.points_have_keys = false;
            }
            app.explorer.points_rect = Rect::NOTHING;
            app.sheet(ui, rect, regions);
            if !app.main_plot.has_data() && app.explorer.point_selection.is_some() {
                app.probe.choose(None);
            }
        });
        match selection {
            Some(ProbeSelection::Point(i)) => self.pick_point(i, self.regions.report.is_some()),
            Some(ProbeSelection::Clear) => {
                self.explorer.point_selection = None;
                self.explorer.points_scroll_to = None;
                self.explorer.points_have_keys = false;
            }
            None => {
                // A remap selects the new row without taking the keys
                // from the log or changing which tab is open.
                if let Some(i) = self.probe.pinned().filter(|_| self.point_kind == 0) {
                    if self.explorer.point_selection.is_none_or(|(_, (end, _))| Some(i) != pinned && end != i) {
                        self.select_point_row(i);
                    }
                }
            }
        }
        self.point_keys(ui);
    }

    /// The body of either view: the `sheet` over the `table`
    /// ([`Self::split_body`]), then the probe of its plots. The point chosen
    /// on them, for the view to select.
    pub(crate) fn view_body(&mut self, ui: &mut Ui, table: impl FnOnce(&mut Self, &mut Ui, Rect), sheet: impl FnOnce(&mut Self, &mut Ui, Rect, &mut Regions)) -> Option<ProbeSelection> {
        let frame = egui::Frame::new().fill(self.palette.frame);
        let shown = egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            // The sheets stand on the frame, a gap from the window's edge.
            let whole = ui.max_rect();
            let body = whole.with_max_x((whole.right() - size::SHEET_GAP).max(whole.left()));
            let mut regions = Regions { body, ..Default::default() };
            self.convergence_seen = None;
            // The log says again which row is under the pointer.
            self.explorer.grid.hovered_row = None;
            let probed = self.page.show(ui, whole, self.palette.frame, |ui| {
                let rect = self.split_body(ui, body, &mut regions, table);
                let (_, _, probe) = self.on_sheet();
                let probed = (probe.pinned(), probe.hover);
                let _s = crate::perf::span("sheet");
                sheet(self, ui, rect, &mut regions);
                probed
            });
            self.regions = regions;
            let fitting = self.mode == Mode::Fitting && self.fitting();
            let (trace, plot, probe) = self.on_sheet();
            probe.settle();
            // Resolve a pin by station before checking its index. The
            // next outline may have fewer points, even with no trace open.
            if probe.pinned().is_some() && regions.trace.is_none() && plot.has_data() {
                trace.measure(ui, plot, probe, fitting, false);
            }
            if !plot.has_data() && probe.pinned().is_some() {
                probe.choose(None);
            }
            let selection = probe.take_selection();
            if selection.is_some() || probed != (probe.pinned(), probe.hover) {
                ui.ctx().request_repaint();
            }
            selection
        });
        shown.inner
    }

    /// The trace, the profile and their probe on the sheet: the shown run's,
    /// in Mixing the mix's.
    fn on_sheet(&mut self) -> (&mut Trace, &mut MainPlot, &mut Probe) {
        match self.mode {
            Mode::Fitting => (&mut self.trace, &mut self.main_plot, &mut self.probe),
            Mode::Mixing => (&mut self.mix_view.trace, &mut self.mix_view.plot, &mut self.mix_view.probe),
        }
    }

    /// The body split as both views split it: the sheet over the table
    /// below it (the log in Fitting, the list of the mixes in Mixing), drawn by
    /// `table`, past the gap between them (dragged, the table's height
    /// is the user's and kept; dragged above the sheet's minimum, the sheet
    /// folds to its title row; a double-click gives the default back). The
    /// sheet's room; the body's whole while the table is hidden
    /// (Ctrl+Shift+E), which slides past the body's bottom.
    fn split_body(&mut self, ui: &mut Ui, body: Rect, regions: &mut Regions, table: impl FnOnce(&mut Self, &mut Ui, Rect)) -> Rect {
        let open = crate::motion::opening(ui.ctx(), egui::Id::unique("table_open"), self.explorer_visible);
        if open <= 0.0 {
            return body;
        }
        let p = self.palette.clone();
        let (sheet, rule, log) = self.split(body);
        let down = egui::vec2(0.0, (1.0 - open) * (body.bottom() - rule.top()));
        let (sheet, rule, log) = (sheet.with_max_y(sheet.bottom() + down.y), rule.translate(down), log.translate(down));
        let clip = ui.clip_rect();
        ui.set_clip_rect(clip.intersect(body));
        widgets::sheet(ui, &p, log, |ui| table(self, ui, log));
        ui.set_clip_rect(clip);
        if !self.explorer_visible {
            return sheet;
        }
        regions.rule = Some(rule);
        regions.log = Some(log);
        // After the table, so its grab wins over the table's top pixels.
        let response = widgets::drag_rule(ui, &p, egui::Id::unique("sheet_log_rule"), rule);
        // Kept within what the log can be, so a drag past the window's edge
        // is remembered as the least.
        let (least, most) = log_range(body.height());
        self.store.follow_rule("panels/log_height", &mut self.log_height, &response, |at| (body.bottom() - at.y - size::SHEET_GAP / 2.0).clamp(least, most));
        if response.double_clicked() {
            self.sheet_folded = false;
        } else if let Some(at) = response.interact_pointer_pos().filter(|_| response.dragged_by(egui::PointerButton::Primary)) {
            self.sheet_folded = at.y - body.top() < size::SHEET_MIN_HEIGHT;
        }
        if response.double_clicked() || response.drag_stopped() {
            self.store.set_bool("panels/sheet_folded", self.sheet_folded);
        }
        sheet
    }

    /// The sheet, the gap and the log in `body`: the log by the user's
    /// drag or its default, whole rows, never past the sheet's minimum
    /// (unless the sheet was folded to its title row).
    fn split(&self, body: Rect) -> (Rect, Rect, Rect) {
        let log = if self.sheet_folded {
            body.height() - size::BAR_HEIGHT - size::SHEET_GAP
        } else {
            let (least, most) = log_range(body.height());
            self.log_height.unwrap_or_else(|| self.default_log(body.height())).clamp(least, most)
        };
        let log = log.min(body.height() - size::BAR_HEIGHT - size::SHEET_GAP).max(0.0);
        let sheet = Rect::from_min_size(body.min, egui::vec2(body.width(), body.height() - log - size::SHEET_GAP));
        let rule = Rect::from_min_size(egui::pos2(body.left(), sheet.bottom()), egui::vec2(body.width(), size::SHEET_GAP));
        let log = Rect::from_min_max(egui::pos2(body.left(), rule.bottom()), body.max);
        (sheet, rule, log)
    }

    /// The log's height by default: about 48 % of the body in whole rows,
    /// and with the trace hidden (View > Trace), the rows the trace would
    /// take as well.
    fn default_log(&self, body: f32) -> f32 {
        let log = default_log_height(body);
        if !self.trace.wanted().is_empty() {
            return log;
        }
        let sheet = body - log - size::SHEET_GAP;
        let trace = crate::trace::height(&crate::trace::channels(sheet, &Channel::ALL, Channel::Deviation));
        log + (trace / size::ROW_HEIGHT).floor() * size::ROW_HEIGHT
    }

    /// The trace's channels in a sheet `sheet` tall, at the height the
    /// user dragged, and whether it is wanted but does not fit (a tab of
    /// the title row then). Folded, it has neither: View > Trace's choice
    /// is kept, and its room is the profile's. In Mixing, whose mix has no
    /// deviation, only with the curvature on.
    fn trace_channels(&self, sheet: f32, folded: bool) -> (Vec<(Channel, f32)>, bool) {
        let mixing = self.mode == Mode::Mixing;
        let none = folded || (mixing && !self.trace.is_on(Channel::Curvature));
        let wanted = if none { vec![] } else { self.trace.wanted() };
        let shown = mixing || self.airfoil().is_some() || self.main_plot.has_data();
        let channels = if shown {
            crate::trace::dragged(sheet, crate::trace::channels(sheet, &wanted, self.trace.last), self.trace_height)
        } else {
            vec![]
        };
        let tab = shown && !wanted.is_empty() && channels.is_empty();
        (channels, tab)
    }

    /// The channels as drawn: in Mixing, whose mix has no deviation, the
    /// curvature (where View > Trace has it on) takes the room of them all,
    /// so the trace and all around it stay where they are from Fitting to
    /// Mixing.
    pub(crate) fn drawn_channels(&self, channels: Vec<(Channel, f32)>) -> Vec<(Channel, f32)> {
        if channels.is_empty() || self.mode != Mode::Mixing || !self.trace.is_on(Channel::Curvature) {
            return channels;
        }
        vec![(Channel::Curvature, channels.iter().map(|c| c.1).sum())]
    }

    /// The trace of a sheet `sheet` tall, of either view: its channels as
    /// drawn, how many the rule above it sets the height of, and how much of
    /// it has unfolded; whether it is a tab, which `regions` are told. The
    /// Trace tab gone, the sheet is back on the profile.
    pub(crate) fn sheet_trace(&mut self, ctx: &egui::Context, sheet: f32, regions: &mut Regions) -> SheetTrace {
        let open = crate::motion::opening(ctx, egui::Id::unique("trace_open"), !self.trace_folded);
        let (channels, trace_tab) = self.trace_channels(sheet, open <= 0.0);
        regions.trace_tab = trace_tab;
        if self.sheet_tab == TAB_TRACE && !trace_tab {
            self.sheet_tab = TAB_PROFILE;
        }
        let sized = channels.len();
        SheetTrace { channels: self.drawn_channels(channels), sized, open }
    }

    /// The report column's width in a sheet `sheet` wide, in a window
    /// `window` wide; none where it does not fit. Its default is 280, or
    /// 320 in windows of 1440 and more. It shows while the smaller of the
    /// user's width and the default leaves the profile 640 past the gap between
    /// them (a window of 1278 at the least settings column), and then has the
    /// user's width as far as the profile keeps its 640: a column dragged wide
    /// narrows in a smaller window before it folds.
    pub fn report_column_width(&self, sheet: f32, window: f32) -> Option<f32> {
        let default = if window >= size::REPORT_WIDE_WINDOW { size::REPORT_WIDE } else { size::REPORT_NARROW };
        let wanted = self.report_width.unwrap_or(default).clamp(size::REPORT_MIN, size::REPORT_MAX);
        let room = sheet - size::PROFILE_MIN_WIDTH - size::SHEET_GAP;
        (room >= wanted.min(default)).then(|| wanted.min(room))
    }

    /// The sheet in `rect`: the report column at its right when it leaves
    /// the profile 640, else its tabs in the title row.
    fn sheet(&mut self, ui: &mut Ui, rect: Rect, regions: &mut Regions) {
        let p = self.palette.clone();
        regions.sheet = rect;
        // The runs compared with the shown one, drawn in ink while their
        // row is under the pointer in the log.
        let compared_span = crate::perf::span("compared");
        self.refresh_compared();
        self.main_plot.compared_ink = self.compared_ink();
        drop(compared_span);
        self.explorer.hovered_on_plot = None;
        self.main_plot.notice = None;
        let fits = self.report_column_width(rect.width(), ui.ctx().content_rect().width());
        regions.column_fits = fits.is_some();
        let column = fits.filter(|_| self.report_column);
        // It slides in from past the window's edge, and out there.
        let open = crate::motion::opening(ui.ctx(), egui::Id::unique("report_open"), column.is_some());
        let mut left = rect;
        if let Some(width) = fits.filter(|_| open > 0.0) {
            let at = rect.right() - width + (1.0 - open) * (width + size::SHEET_GAP);
            let report = Rect::from_min_size(egui::pos2(at, rect.top()), egui::vec2(width, rect.height()));
            left.max.x = report.left() - size::SHEET_GAP;
            let _s = crate::perf::span("report");
            widgets::sheet(ui, &p, report, |ui| self.report_side(ui, report));
            if column.is_some() {
                regions.report = Some(report);
                let gap = Rect::from_min_max(left.right_top(), report.left_bottom());
                let response = widgets::drag_rule(ui, &p, egui::Id::unique("report_rule"), gap);
                let most = (rect.width() - size::PROFILE_MIN_WIDTH - size::SHEET_GAP).min(size::REPORT_MAX).max(size::REPORT_MIN);
                self.store.follow_rule("panels/report_width", &mut self.report_width, &response, |at| (rect.right() - at.x - size::SHEET_GAP / 2.0).clamp(size::REPORT_MIN, most));
            }
        }
        let trace = self.sheet_trace(ui.ctx(), rect.height(), regions);
        // A tab that is gone shows the profile.
        let report_tab = matches!(self.sheet_tab, TAB_REPORT | TAB_POINTS);
        if column.is_some() && report_tab {
            self.sheet_tab = TAB_PROFILE;
        }
        widgets::sheet(ui, &p, left, |ui| self.main_sheet(ui, left, rect.height(), trace, (column.is_none(), fits.is_some()), regions));
    }

    /// The sheet itself in `rect`, `sheet` tall: its title row, and what its
    /// tab shows; whether the report column is `folded` into it, and whether
    /// it has room beside it.
    fn main_sheet(&mut self, ui: &mut Ui, rect: Rect, sheet: f32, trace: SheetTrace, (folded, column_fits): (bool, bool), regions: &mut Regions) {
        let trace_tab = regions.trace_tab;
        let title_row = |app: &mut Self, ui: &mut Ui, title| app.title_row(ui, title, folded, column_fits, trace_tab);
        self.sheet_page(ui, rect, regions, title_row, |app, ui, below, regions| app.sheet_below(ui, below, sheet, trace, regions));
    }

    /// What the tab of the sheet shows in `below` its title row, of a sheet
    /// `sheet` tall.
    fn sheet_below(&mut self, ui: &mut Ui, below: Rect, sheet: f32, trace: SheetTrace, regions: &mut Regions) {
        // Folded, the title row's tabs choose what the sheet shows.
        if matches!(self.sheet_tab, TAB_REPORT | TAB_POINTS) {
            self.trace.hide();
            self.report_tab_content(ui, below);
            return;
        }
        // Nothing loaded: the invitation in place of the profile and its
        // legend strip.
        if self.airfoil().is_none() && !self.main_plot.has_data() {
            regions.profile = below;
            self.trace.hide();
            regions.drop_said = self.invitation(ui, below) && self.drop_said.is_some();
            return;
        }
        let facts_span = crate::perf::span("profile_facts");
        let tolerance = self.profile_tolerance();
        self.main_plot.set_tolerance(tolerance);
        let facts = self.profile_facts(tolerance);
        drop(facts_span);
        self.sheet_plots(ui, below, sheet, trace, facts, Self::trace_facts, regions);
    }

    /// The title row of the sheet in `rect`, of either view, as `title_row`
    /// draws it, and in the room below it what `add` draws, the page of the
    /// row's tab; nothing where the sheet is folded to its title row.
    pub(crate) fn sheet_page<R>(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        regions: &mut Regions,
        title_row: impl FnOnce(&mut Self, &mut Ui, Rect),
        add: impl FnOnce(&mut Self, &mut Ui, Rect, &mut Regions) -> R,
    ) -> Option<R> {
        let title = Rect::from_min_size(rect.min, egui::vec2(rect.width(), size::BAR_HEIGHT.min(rect.height())));
        regions.title = title;
        {
            let _s = crate::perf::span("title_row");
            title_row(self, ui, title);
        }
        let below = rect.with_min_y(title.bottom());
        if below.height() < 1.0 {
            // Nothing drawn that F6 could give the keys to.
            let (trace, plot, _) = self.on_sheet();
            plot.not_drawn();
            trace.hide();
            return None;
        }
        let place = TAB_IDS.iter().position(|t| *t == self.sheet_tab).unwrap_or(0);
        let page = crate::motion::page(ui.ctx(), egui::Id::unique("sheet_page"), place, place as f32);
        Some(page.show(ui, below, self.palette.sheet, |ui| add(self, ui, below, regions)))
    }

    /// The plots of a sheet `sheet` tall, of either view, in `below` its
    /// title row: the trace alone as its tab, else the profile over the
    /// legend strip and, where it has `channels` ([`Self::sheet_trace`]),
    /// the trace. `trace_facts`: what the trace shows, of the profile's
    /// `facts`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn sheet_plots(
        &mut self,
        ui: &mut Ui,
        below: Rect,
        sheet: f32,
        SheetTrace { channels, sized, open }: SheetTrace,
        facts: ProfileFacts,
        trace_facts: impl FnOnce(&mut Self, ProfileFacts) -> TraceFacts,
        regions: &mut Regions,
    ) {
        if self.sheet_tab == TAB_TRACE {
            let facts = trace_facts(self, facts);
            return self.trace_tab(ui, below, facts, regions);
        }
        let (profile, legend, trace) = profile_rects(below, &channels, open, regions);
        if profile.height() > 1.0 {
            self.show_profile(ui, profile, &facts, regions);
        }
        {
            let _s = crate::perf::span("legend");
            self.legend_strip(ui, legend, facts.worst.as_ref().is_some_and(|w| w.beyond));
        }
        if let Some(trace) = trace {
            let facts = trace_facts(self, facts);
            let clip = ui.clip_rect();
            ui.set_clip_rect(clip.intersect(below));
            self.trace_under(ui, trace, (&channels, sized), facts, sheet, regions);
            ui.set_clip_rect(clip);
        } else {
            self.on_sheet().0.hide();
        }
    }

    /// The profile of either view in `rect`, with its probe's ring: the
    /// pointer on a data point or the curve moves the probe, a click there
    /// pins it (in Fitting it also selects the point in the Points tab).
    fn show_profile(&mut self, ui: &mut Ui, rect: Rect, facts: &ProfileFacts, regions: &mut Regions) {
        let p = self.palette.clone();
        // The report column folded, its notice floats over the profile's
        // top-left margin, never pushing the plot: the plot keeps its band
        // clear above the airfoil.
        if self.mode == Mode::Fitting && regions.report.is_none() {
            regions.notice = self.floating_notice(ui, rect);
            self.main_plot.notice = regions.notice;
        }
        let span = crate::perf::span("profile");
        let zoom_ms = self.zoom_ms;
        let mut inside = ui.new_child(egui::UiBuilder::new().id_salt("profile").max_rect(rect).layout(Layout::top_down(Align::Min)));
        inside.set_clip_rect(rect.intersect(ui.clip_rect()));
        let (trace, plot, probe) = self.on_sheet();
        let at = probe.shown().filter(|i| *i < plot.data_len());
        plot.probe = at.map(|i| plot.point_of(i));
        plot.probe_pinned = at.is_some() && at == probe.pinned();
        plot.show(&mut inside, &p, zoom_ms, facts);
        if let Some(i) = plot.drawn.probe_hover {
            probe.hovered(i);
        }
        if plot.drawn.probe_clicked {
            probe.choose(plot.drawn.probe_hover.map(|i| (i, trace.station_of(i, plot))));
        }
        let (hover, clicked, worst) = (plot.drawn.compared_hover, plot.drawn.compared_clicked, plot.drawn.worst_clicked);
        drop(span);
        self.compared_under_pointer(hover, clicked);
        // A click on the worst point's target, or on the triangle that
        // points to it, goes there as Z does.
        if worst {
            self.go_to_worst();
        }
    }

    /// The trace's tab, in `below` the title row, of either view: its
    /// channels share all of its height down to the axis row.
    fn trace_tab(&mut self, ui: &mut Ui, below: Rect, facts: TraceFacts, regions: &mut Regions) {
        let wanted = self.trace.wanted();
        let h = ((below.height() - size::TRACE_AXIS) / wanted.len().max(1) as f32).floor().max(0.0);
        let channels = self.drawn_channels(wanted.into_iter().map(|c| (c, h)).collect());
        let trace = Rect::from_min_size(below.min, egui::vec2(below.width(), crate::trace::height(&channels).min(below.height())));
        regions.trace = Some(trace);
        // The place chosen shows on the profile, so the sheet turns to it.
        if self.show_trace(ui, trace, &channels, facts) {
            self.set_sheet_tab(TAB_PROFILE);
            ui.ctx().request_repaint();
        }
    }

    /// The trace in `rect` under the legend strip, of either view, in a
    /// sheet `sheet` tall: its `channels` as drawn, and the rule above it
    /// that sets the height of as many as there are room for.
    fn trace_under(&mut self, ui: &mut Ui, rect: Rect, (channels, sized): (&[(Channel, f32)], usize), facts: TraceFacts, sheet: f32, regions: &mut Regions) {
        regions.trace = Some(rect);
        {
            let _s = crate::perf::span("trace");
            self.show_trace(ui, rect, channels, facts);
        }
        // The rule after the trace, so its grab wins over the trace's top
        // pixels, as the log's rule does over the log.
        let line = Rect::from_min_size(rect.min, egui::vec2(rect.width(), 1.0));
        regions.trace_rule = Some(line);
        self.trace_rule(ui, line, sheet, rect.bottom(), sized);
    }

    /// The shown run's first notice that offers something, over the top-left
    /// margin of `profile`: level 1 (sheet, a rule outline, a menu's
    /// corners, the level-1 shadow), at most 520 wide and three lines, whole on hover. Where it stands: the
    /// profile keeps the data below it. None where the profile is too
    /// narrow or too short to hold it whole.
    fn floating_notice(&mut self, ui: &mut Ui, profile: Rect) -> Option<Rect> {
        let notice = self.notices().into_iter().find(|n| !n.actions.is_empty())?.alone();
        let p = self.palette.clone();
        let margin = size::LABEL_GAP;
        // At most 520 wide with its frame: the frame's margins and rule
        // come off the text's width.
        let pad = 2.0 * size::CONTROL_GAP;
        // Inside the plot's axes, at its top left: the axes stay readable.
        let area = crate::plots::profile_frame(profile, self.main_plot.left_gutter()).intersect(profile);
        let width = (area.width() - 2.0 * margin).min(size::NOTICE_MAX_WIDTH) - 2.0 * (pad + 1.0);
        if width < size::NOTICE_MIN_WIDTH {
            return None;
        }
        // Whole in its half of the plot's frame, or not at all: the airfoil
        // has the rest, and the legend strip and the trace are not covered.
        let tall = crate::report::notice_height(ui, &notice, width, Some(3)) + 2.0 * (pad + 1.0);
        if margin + tall + size::CONTROL_GAP > crate::plots::notice_room(area) {
            return None;
        }
        let at = area.min + egui::vec2(margin, margin);
        let mut action = None;
        // A part of the sheet: over the plots, which are of the same order,
        // and under every window inside the main one (the browser's
        // Preferences and Keyboard shortcuts).
        let area = egui::Area::new(egui::Id::unique("floating_notice")).order(egui::Order::Background).fixed_pos(at).show(ui.ctx(), |ui| {
            let frame = widgets::popover_frame(ui.style(), pad);
            frame.show(ui, |ui| {
                ui.set_max_width(width);
                action = crate::report::notice_block(ui, &p, &notice, Some(3));
            });
        });
        if let Some(action) = action {
            self.notice_action(action);
        }
        Some(area.response.rect)
    }

    /// The trace in `rect` with `channels`, of the shown run (in Mixing, of
    /// the mix); whether "Show this place on the profile" was chosen.
    fn show_trace(&mut self, ui: &mut Ui, rect: Rect, channels: &[(Channel, f32)], mut facts: TraceFacts) -> bool {
        let p = self.palette.clone();
        facts.popup_open = self.popover_open(ui.ctx()) || self.modal_open();
        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(Layout::top_down(Align::Min)));
        inside.set_clip_rect(rect.intersect(ui.clip_rect()));
        let zoom_ms = self.zoom_ms;
        let (trace, plot, probe) = self.on_sheet();
        let show_place = trace.show(&mut inside, &p, rect, channels, plot, probe, &facts, zoom_ms);
        let (hover, clicked) = (trace.drawn.compared_hover, trace.drawn.compared_clicked);
        self.compared_under_pointer(hover, clicked);
        show_place
    }

    /// A compared run's line under the pointer, on the profile or in the
    /// trace: its row in the log is outlined (in Mixing the source's row and
    /// spoke are lit); a click shows it.
    fn compared_under_pointer(&mut self, hover: Option<usize>, clicked: Option<usize>) {
        let Some(k) = hover else { return };
        match self.mode {
            Mode::Fitting => self.explorer.hovered_on_plot = self.comparing.rows.get(k).map(|(r, _)| *r),
            Mode::Mixing => self.mix_view.hover_now = self.mix_active().get(k).map(|&(i, _)| self.mix.chosen[i].airfoil),
        }
        if let Some(k) = clicked {
            self.show_compared(k);
        }
    }

    /// The draggable rule `line` above the trace, whose bottom is at
    /// `bottom`, in a sheet `sheet` tall: dragged, each of its `n` channels
    /// takes an equal share of the room down to the axis row, within
    /// `trace::channel_range`, and that is remembered; a double-click
    /// gives the steps the sheet's height picks back.
    fn trace_rule(&mut self, ui: &mut Ui, line: Rect, sheet: f32, bottom: f32, n: usize) {
        let p = self.palette.clone();
        let response = widgets::drag_rule(ui, &p, egui::Id::unique("trace_rule"), line);
        let (least, most) = crate::trace::channel_range(sheet, n);
        self.store.follow_rule("panels/trace_height", &mut self.trace_height, &response, |at| ((bottom - at.y - size::TRACE_AXIS) / n.max(1) as f32).floor().clamp(least, most));
    }

    /// What the trace shows of the shown run beside its curve: its state,
    /// the corridor of its goal, the data's rounding and the junctions'
    /// chips (the profile's).
    fn trace_facts(&mut self, profile: ProfileFacts) -> TraceFacts {
        let state = if self.fit_failed().is_some() {
            State::Failed
        } else if self.fitting() {
            State::Fitting
        } else if !self.main_plot.has_curve() {
            State::NotFitted
        } else if self.fit().is_some_and(|f| f.cancelled) {
            State::Cancelled
        } else {
            State::Fitted
        };
        let corridor_of = |t: Option<f64>, metric: ToleranceMetric, rms: Option<f64>| match t.filter(|t| t.is_finite() && *t > 0.0) {
            Some(t) if metric == ToleranceMetric::RmsDeviation => Corridor::Rms { tolerance: t, rms },
            Some(t) => Corridor::Max(t),
            None => Corridor::None,
        };
        let mut facts = TraceFacts { state, missed: profile.missed, junctions: profile.junctions, selected_points: profile.selected_points, has_runs: self.has_runs(), ..Default::default() };
        // In chords, as the deviation; 0 decimals are whole numbers.
        facts.rounding = self.stored_outline().map(|o| spline_airfoil_designer::analysis::precision_floor_in_chords(o.precision, o.chord_frame().length));
        match state {
            State::Fitting => {
                if let Some(running) = &self.running {
                    let options = running.configs().1;
                    facts.corridor = corridor_of(options.tolerance, options.tolerance_metric, None);
                }
            }
            State::Fitted | State::Cancelled if self.ensure_report_panel() => {
                let run = self.reported_run().map(|(_, r)| r);
                if let Some(report) = self.fit().and_then(|f| f.report.clone()) {
                    if let Some((t, metric)) = self.tolerance_of(&report, run) {
                        facts.corridor = corridor_of(Some(t), metric, Some(report.rms_deviation));
                    }
                    facts.rounding = report.precision_floor.or(facts.rounding);
                }
            }
            _ => {}
        }
        facts
    }

    /// The title row: the airfoil and the run at the left, then (folded)
    /// the short verdict; at the right the tabs, the Export icon, and the
    /// icon that shows a hidden report column where it fits.
    fn title_row(&mut self, ui: &mut Ui, rect: Rect, folded: bool, column_fits: bool, trace_tab: bool) {
        let p = self.palette.clone();
        let (mut left, room) = title_frame(ui, rect, |ui| {
            if folded
                && !self.report_column
                && column_fits
                && widgets::flat_icon_button(ui, &p, Glyph::ChevronLeft, i18n::s("window-show-report-column")).clicked()
            {
                self.set_report_column(true);
            }
            self.export_menu(ui, i18n::s("sheet-export-tip"));
            // The copy icon is the Report and the Points tab's; its place
            // stays empty on the others, so the tabs stay where they are.
            if folded {
                if matches!(self.sheet_tab, TAB_REPORT | TAB_POINTS) {
                    self.copy_icon(ui);
                } else {
                    ui.allocate_space(egui::Vec2::splat(size::CONTROL_HEIGHT));
                }
            }
            self.title_tabs(ui, &sheet_tabs(trace_tab, folded));
            // While a fit runs the selected runs stay beside the live curve,
            // and Esc is Cancel's.
            if self.comparing.any() && !self.fitting() {
                ui.add_space(size::LABEL_GAP - size::CONTROL_GAP);
                let stop = i18n::s("window-stop-comparing");
                let tip = format!("{stop}\n{}", self.comparing.title_tooltip());
                if widgets::named_icon_button(ui, &p, Glyph::Cross, true, widgets::spoken(stop), &tip).clicked() {
                    self.stop_comparing();
                }
            }
        });
        let gap = size::LABEL_GAP;
        let name = self.stored_outline().map_or_else(|| i18n::t("window-no-airfoil"), |o| o.display_name().to_string());
        let base = egui::FontId::proportional(typeface::BASE);
        let run = self.run_words();
        // Folded, the verdict joins the run.
        let verdict = if folded {
            // An older project's run gets its worst point measured here too.
            self.ensure_report_panel();
            self.verdict()
        } else {
            None
        };
        let width = |text: &str| if text.is_empty() { 0.0 } else { crate::fonts::layout_width(&left, text, &base).ceil() + gap };
        let name_width = crate::fonts::layout_width(&left, &name, &crate::fonts::bold_id(typeface::TITLE)).ceil();
        // Compared runs follow the run: "compared with run 9410 and run
        // 9411", where too narrow ", 2 compared".
        let compared = self.comparing.title_words().filter(|_| !run.is_empty());
        let runs: Vec<String> = match &compared {
            Some((long, short)) => vec![format!("{run}{long}"), format!("{run}{short}")],
            None => vec![run],
        };
        let lamp = verdict.as_ref().and_then(|v| v.lamp).map_or(0.0, |_| size::LAMP + size::CONTROL_GAP);
        // Where the row is too narrow a verdict that needs nothing of the
        // user goes before the run's words are cut short; for one with a
        // lamp the run makes room, then it says its shortest form; only
        // then is the name cut short.
        let verdict = verdict.and_then(|v| {
            let before = if v.lamp.is_some() { 0.0 } else { runs.last().map_or(0.0, |r| width(r)) };
            let whole = name_width + before + lamp + width(&v.short) <= room;
            Some((if whole { v.short.clone() } else { v.shortest.clone()? }, v))
        });
        let verdict_width = verdict.as_ref().map_or(0.0, |(words, _)| lamp + width(words));
        // The run's words have what the name and the verdict leave, cut
        // short; none where that is less than a few letters.
        let run_room = room - verdict_width - name_width - gap;
        let run = runs.iter().find(|r| width(r) - gap <= run_room).or(runs.last()).filter(|r| !r.is_empty() && (width(r) - gap <= run_room || run_room >= size::LEAST_WORDS));
        let run_width = run.map_or(0.0, |r| (width(r) - gap).min(run_room) + gap);
        title_name(&mut left, &p, name, (room - verdict_width - run_width).max(0.0), "");
        if let Some(run) = run {
            let tip = if compared.is_some() { self.comparing.title_tooltip() } else { String::new() };
            left.scope(|ui| {
                ui.set_max_width(run_width - gap);
                widgets::cut_label(ui, RichText::new(run).color(p.pencil), &tip);
            });
        }
        if let Some((words, v)) = verdict {
            let shown = left.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = size::CONTROL_GAP;
                if let Some(lamp) = v.lamp {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(size::LAMP, size::CONTROL_HEIGHT), Sense::hover());
                    lamp.paint_lamp(ui.painter(), &p, r.center());
                }
                ui.add(egui::Label::new(RichText::new(words).color(p.ink)).truncate());
            });
            shown.response.on_hover_text(&v.full);
        }
    }

    /// The title row's `tabs` ([`sheet_tabs`]) at the left of what `ui`, its
    /// right end, holds; a click chooses one.
    pub(crate) fn title_tabs(&mut self, ui: &mut Ui, tabs: &[usize]) {
        if tabs.is_empty() {
            return;
        }
        let names = sheet_tab_names(tabs);
        // As far from the icons as from the words.
        ui.add_space(size::LABEL_GAP - size::CONTROL_GAP);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(widgets::caption_tabs_width(ui, &names), size::CONTROL_HEIGHT), Sense::hover());
        let mut row = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center)));
        let mut tab = tabs.iter().position(|t| *t == self.sheet_tab).unwrap_or(0);
        if widgets::caption_tabs(&mut row, &self.palette.clone(), &mut tab, &names) {
            self.set_sheet_tab(tabs[tab]);
        }
    }

    /// The shown run in words for the title row: "run 17", "run 17 of
    /// search 3", "fitting", "not fitted yet", or "no run shown" where the
    /// airfoil has other runs.
    fn run_words(&self) -> String {
        if self.fitting() {
            return i18n::t("window-run-fitting");
        }
        if self.airfoil().is_none() || self.fit_failed().is_some() {
            return String::new();
        }
        match self.shown() {
            Some(run) => match run.search {
                Some(s) => i18n::tf("window-run-of-search", &[("run", run.number.to_string().into()), ("search", s.to_string().into())]),
                None => i18n::tf("window-ref-run", &[("run", run.number.to_string().into())]),
            },
            None if self.fit().is_some() => String::new(),
            None if self.has_runs() => i18n::t("window-no-run-shown"),
            None => i18n::t("window-not-fitted-yet"),
        }
    }

    /// Whether the airfoil on screen has a run, shown or not.
    fn has_runs(&self) -> bool {
        self.projects.current.is_some_and(|key| self.projects.last_run_of(key).is_some())
    }

    /// Chooses the sheet's tab: the profile, the report's Report or Points
    /// tab (`TAB_REPORT`, `TAB_POINTS`) or the trace (`TAB_TRACE`).
    /// The sheet comes into view for it ([`Self::unfold_sheet`]).
    pub fn set_sheet_tab(&mut self, tab: usize) {
        self.unfold_sheet();
        self.sheet_tab = tab.min(TAB_TRACE);
        if matches!(self.sheet_tab, TAB_REPORT | TAB_POINTS) {
            self.set_report_tab(self.sheet_tab - 1);
        }
    }

    /// Brings the sheet back from the title row it is folded to, for a
    /// place on it that was asked for. While the log is hidden the sheet
    /// has the whole body, so nothing is hidden: the fold is kept for the
    /// log's return.
    pub(crate) fn unfold_sheet(&mut self) {
        if self.sheet_folded && self.explorer_visible {
            self.sheet_folded = false;
            self.store.set_bool("panels/sheet_folded", false);
        }
    }

    /// The Export icon and its menu: the three ways out for the shown fit
    /// (in Mixing, the mix), File's, in its order
    /// ([`Command::EXPORTS`]). Where they are not available it is dimmed,
    /// its tooltip their reason; else `tip` says what it does.
    pub(crate) fn export_menu(&mut self, ui: &mut Ui, tip: &str) {
        let p = self.palette.clone();
        let why = Command::ExportCad.why_not(self);
        let button = widgets::named_icon_button(ui, &p, Glyph::Export, why.is_none(), i18n::s("window-export"), why.as_deref().unwrap_or(tip));
        let popup = egui::Popup::menu(&button).align(egui::RectAlign::BOTTOM_END);
        if let Some(act) = menu::popup(popup, &p, || Menu::new().commands(self, Command::EXPORTS)) {
            act(self, ui.ctx());
        }
    }

    /// The legend strip: the plot's toggles in one row, each its swatch and
    /// name; where the names do not all fit, every toggle shows its swatch
    /// alone, its name in its tooltip (never a mix, never a second row).
    /// At its right end, while View > Trace has a channel on, the chevron
    /// that folds the trace under it and unfolds it again. In Mixing it has
    /// the same toggles on the mix's profile (their
    /// choices shared with Fitting's) but Deviation, which a mix has no
    /// data points for, with one that shows the airfoils mixed in its
    /// place; its trace is there with the curvature on. Fitting's strip of
    /// a stored mix has no Deviation either, the others staying as they are.
    /// `missed`: the run shown misses its tolerance, which Deviation's
    /// swatch shows.
    fn legend_strip(&mut self, ui: &mut Ui, rect: Rect, missed: bool) {
        let mixing = self.mode == Mode::Mixing;
        let p = self.palette.clone();
        let mut inner = rect.shrink2(egui::vec2(size::LABEL_GAP, 0.0));
        let gap = size::CONTROL_GAP;
        let foldable = if mixing { self.trace.is_on(Channel::Curvature) } else { !self.trace.wanted().is_empty() };
        if foldable {
            let chevron = Rect::from_min_max(egui::pos2(inner.right() - size::CONTROL_HEIGHT, inner.top()), inner.max);
            // Apart from the toggles, as the log's own chevron is from the
            // actions on runs.
            inner.max.x = chevron.left() - size::LABEL_GAP;
            let mut end = ui.new_child(egui::UiBuilder::new().max_rect(chevron).layout(Layout::right_to_left(Align::Center)));
            end.set_clip_rect(chevron.intersect(ui.clip_rect()));
            let (glyph, tip) = if self.trace_folded { (Glyph::ChevronUp, i18n::s("window-show-trace")) } else { (Glyph::ChevronDown, i18n::s("window-hide-trace")) };
            if widgets::flat_icon_button(&mut end, &p, glyph, tip).clicked() {
                self.set_trace_folded(!self.trace_folded);
            }
        }
        let left_out = if mixing { PlotToggle::Deviation } else { PlotToggle::Sources };
        let toggles: Vec<PlotToggle> = PlotToggle::ALL.into_iter().filter(|t| *t != left_out).collect();
        let width = |names: bool| {
            let widths: f32 = toggles
                .iter()
                .map(|t| widgets::legend_toggle_width(ui, t.text(), names) + if t.has_settings() { 1.0 + size::SPLIT_ARROW } else { 0.0 })
                .sum();
            widths + gap * (toggles.len() - 1) as f32
        };
        let names = width(true) <= inner.width();
        let mut strip = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(Layout::left_to_right(Align::Center)));
        strip.set_clip_rect(inner.intersect(ui.clip_rect()));
        strip.spacing_mut().item_spacing.x = gap;
        for toggle in toggles {
            self.plot_toggle(&mut strip, toggle, names, mixing, missed);
        }
    }

    /// Whether the profile's display toggles have a curve to draw on: a
    /// fit shown, or one running (its live curve may come any moment).
    /// Without, every toggle is disabled (design language, The frame); the
    /// arrows of those with settings stay live, so the settings can be chosen
    /// first.
    pub(crate) fn overlays_live(&self) -> bool {
        self.fitting() || self.main_plot.has_curve()
    }

    /// One of the plot's display toggles: of the mix's profile in Mixing,
    /// live while there is a mix to draw on.
    fn plot_toggle(&mut self, ui: &mut Ui, toggle: PlotToggle, names: bool, mixing: bool, missed: bool) {
        let p = self.palette.clone();
        let live = if mixing { self.mix_view.plot.has_curve() } else { self.overlays_live() };
        let plot = if mixing { &mut self.mix_view.plot } else { &mut self.main_plot };
        let radius = egui::CornerRadius::same(size::CONTROL_RADIUS);
        let plain = |ui: &mut Ui, swatch: Swatch, on: bool, tip: &str| {
            let paint = |painter: &egui::Painter, centre, look| swatch.paint(painter, &p, centre, look);
            ui.add_enabled_ui(live, |ui| widgets::legend_toggle(ui, &p, toggle.text(), names, on, tip, radius, paint)).inner.clicked()
        };
        match toggle {
            PlotToggle::Curve => crate::dialogs::curve_toggle(ui, &p, plot, live, names),
            PlotToggle::Polygon => {
                let tip = crate::i18n::s("sheet-control-polygon-tip");
                if plain(ui, Swatch::Polygon, plot.show_polygon, tip) {
                    plot.show_polygon = !plot.show_polygon;
                }
            }
            PlotToggle::Knots => {
                if plain(ui, Swatch::Knots, plot.show_knots, crate::i18n::s("sheet-knots-tip")) {
                    plot.show_knots = !plot.show_knots;
                    plot.refresh_knots();
                }
            }
            PlotToggle::Comb => crate::dialogs::comb_toggle(ui, &p, plot, live, names),
            PlotToggle::Extrema => crate::dialogs::extrema_toggle(ui, &p, plot, live, &mut self.trace.data_curvature, names, mixing),
            PlotToggle::Deviation => crate::dialogs::deviation_toggle(ui, &p, plot, missed, live, names),
            PlotToggle::Sources => {
                if plain(ui, Swatch::Sources, plot.show_compared, crate::i18n::s("sheet-sources-tip")) {
                    plot.show_compared = !plot.show_compared;
                }
            }
        }
    }

    /// The largest-deviation tolerance the profile judges against: the
    /// deviation's reference, its pencil or alert, the tolerance line, the
    /// key and the worst point all take this one. With a fit shown it is
    /// the shown run's own (none where the run had no largest-deviation
    /// tolerance), so the next fit's settings never judge it; before the
    /// first fit and while fitting it follows the settings, drawn from the
    /// data as soon as the goal is a largest deviation.
    pub(crate) fn profile_tolerance(&mut self) -> Option<f64> {
        let positive = |t: &f64| t.is_finite() && *t > 0.0;
        if self.fit_failed().is_some() {
            return None;
        }
        if !self.fitting() && self.ensure_report_panel() {
            let run = self.reported_run().map(|(_, r)| r);
            let report = self.fit().and_then(|f| f.report.as_ref())?;
            return self.tolerance_of(report, run).filter(|(_, m)| *m == ToleranceMetric::MaxDeviation).map(|(t, _)| t).filter(positive);
        }
        let s = &self.settings;
        let goal = s.tolerance_mode() && s.tolerance_metric == ToleranceMetric::MaxDeviation;
        Some(s.tolerance).filter(|t| goal && positive(t))
    }

    /// What the profile shows of the shown run beside its curve: the
    /// junctions' chips, whose chord its chord line is, the worst point and
    /// the points selected in the Points tab.
    fn profile_facts(&mut self, tolerance: Option<f64>) -> ProfileFacts {
        let mut facts = ProfileFacts { decimals: self.plotted_decimals().unwrap_or(4), ..Default::default() };
        let zoomed = self.zoomed_to_worst();
        facts.on_curve_chord = !self.fitting() && self.shown().is_some_and(|run| run.aligned_to() == Some(spline_airfoil_designer::project::AlignTo::Curve));
        let points = self.main_plot.data().len();
        // The rows selected in the Points tab: a line a point, under a
        // title line a section of control points. The table is made anew
        // first where its points changed: the rows were of the last ones.
        if self.explorer.point_selection.is_some() {
            let _ = self.point_table(self.point_kind + 1);
        }
        if let Some(((a, _), (c, _))) = self.explorer.point_selection {
            let lines = a.min(c)..=a.max(c);
            if self.point_kind == 0 {
                facts.selected_points = lines.filter(|&i| i < points).collect();
            } else if let Some(fit) = self.fit().filter(|_| !self.fitting()) {
                let mut line = 0;
                for section in &fit.section_control_points {
                    line += 1;
                    for q in section {
                        if lines.contains(&line) {
                            facts.selected_controls.push(*q);
                        }
                        line += 1;
                    }
                }
            }
        }
        // While a fit runs its junctions are those it is fitted with.
        if let Some(running) = &self.running {
            let cut = self.stored_outline().and_then(|outline| running.cut(outline));
            for (k, (label, corner)) in running.junctions().iter().enumerate() {
                let at = cut.as_ref().and_then(|a| crate::report::junction_place(a, k)).unwrap_or_else(|| (k + 1).to_string());
                facts.junctions.push(crate::plots::JunctionChip::new(&at, &label.to_string(), *corner, None, false, None));
            }
            return facts;
        }
        if self.fitting() || self.fit_failed().is_some() || !self.ensure_report_panel() {
            return facts;
        }
        facts.missed = self.attention() == Some(Attention::Missed);
        let run = self.reported_run().map(|(_, r)| r);
        let Some(fit) = self.fit() else { return facts };
        let Some(report) = fit.report.as_ref() else { return facts };
        // The junctions: their fitted continuity, a corner said so, and
        // a jump that contradicts it.
        for j in self.junction_facts(fit, run) {
            let Some(label) = &j.fitted else { break };
            let measured = j.measured.as_ref().map(|[_, texts @ ..]| texts);
            facts.junctions.push(crate::plots::JunctionChip::new(&j.at, &label.to_string(), j.corner, measured, false, j.caution.as_deref()));
        }
        // The worst point: always on a miss, else with the deviation.
        if let Some(i) = report.worst_point.filter(|&i| i < points) {
            // The profile's one tolerance (see `profile_tolerance`), where
            // the run missed it.
            let beyond = facts.missed && tolerance.is_some_and(|t| !keeps_within(report.max_deviation, t));
            let md = deviation_text(report.max_deviation, tolerance);
            let callout = match tolerance {
                Some(t) => {
                    let times = times_words(report.max_deviation / t);
                    i18n::tf("window-callout-times", &[("deviation", md.into()), ("times", times.into())])
                }
                None => i18n::tf("window-callout", &[("deviation", md.into())]),
            };
            // Z marks it while the profile is still zoomed to it.
            if beyond || self.main_plot.deviation_on || zoomed.is_some_and(|z| z.run == self.shown_run()) {
                facts.worst = Some(WorstPoint { index: i, beyond, callout });
            }
        }
        facts
    }

    /// The shown run's worst point, where it has one.
    pub(crate) fn worst_point(&mut self) -> Option<usize> {
        if self.fitting() || self.fit_failed().is_some() || !self.ensure_report_panel() {
            return None;
        }
        let points = self.airfoil().map_or(0, |a| a.outline.coordinates.len());
        self.fit()?.report.as_ref()?.worst_point.filter(|&i| i < points)
    }

    /// Z's zoom, while the profile is still zoomed: once it follows its
    /// data again (autoscaled, or fitted to another airfoil) the views from
    /// before are dropped.
    fn zoomed_to_worst(&mut self) -> Option<WorstZoom> {
        if self.main_plot.view.follow {
            self.worst_zoom = None;
        }
        self.worst_zoom
    }

    /// Z: the profile zooms to the shown run's worst point (its width a
    /// twentieth of the autoscaled one) and the trace to the stretch of the
    /// outline round it inside the profile's new view; a second Z on that
    /// run puts both back, but where the view was moved off the point it
    /// goes there again. Either way they come into view.
    pub(crate) fn zoom_to_worst(&mut self) {
        if let Some(zoom) = self.zoomed_to_worst().filter(|z| z.run == self.shown_run() && self.worst_in_view()) {
            self.show_plots();
            self.worst_zoom = None;
            self.main_plot.put_back(zoom.profile);
            self.trace.put_back(zoom.trace, self.zoom_ms);
            return;
        }
        self.go_to_worst();
    }

    /// Whether the worst point is in the profile's view, or on the Trace
    /// tab in the trace's. (Where the run has none, no view was moved off
    /// it.)
    fn worst_in_view(&mut self) -> bool {
        let Some(i) = self.worst_point() else { return true };
        if self.sheet_tab == TAB_TRACE {
            let (lo, hi) = self.trace.view_back();
            return self.trace.station_of(i, &self.main_plot).is_none_or(|s| (lo..=hi).contains(&s));
        }
        self.main_plot.view_back().is_none_or(|view| self.main_plot.data_in(&view).contains(&i))
    }

    /// Brings the profile, or the trace where the sheet is on its tab, into
    /// view: from the Report and the Points tab the sheet turns to the
    /// profile.
    fn show_plots(&mut self) {
        self.set_sheet_tab(if self.sheet_tab == TAB_TRACE { TAB_TRACE } else { TAB_PROFILE });
    }

    /// The profile zoomed to the worst point, and the trace to the stretch
    /// of the outline round it inside that view; the views before the first such zoom are kept for
    /// Z to put back. With no worst point the status line says why.
    pub(crate) fn go_to_worst(&mut self) {
        let Some(i) = self.worst_point() else {
            let why = if self.airfoil().is_none() {
                "window-worst-no-airfoil"
            } else if self.fitting() {
                "window-worst-fitting"
            } else if self.fit_failed().is_some() {
                "window-worst-failed"
            } else if self.has_runs() {
                "window-worst-no-run"
            } else {
                "window-worst-unfitted"
            };
            self.set_status(i18n::t(why));
            return;
        };
        self.show_plots();
        // Zoomed already, on this run or another: the views to go back to stay.
        let (profile, trace) = match self.zoomed_to_worst() {
            Some(zoom) => (zoom.profile, zoom.trace),
            None => (self.main_plot.view_back(), self.trace.view_back()),
        };
        let Some(bounds) = self.main_plot.zoom_on(i, size::WORST_ZOOM) else { return };
        let inside = self.main_plot.data_in(&bounds);
        self.trace.zoom_to_points(i, &inside, self.zoom_ms);
        self.worst_zoom = Some(WorstZoom { run: self.shown_run(), profile, trace });
    }

    /// Selects data point `i` in the Points tab, as a click on the profile
    /// does: the whole row, scrolled into view; the report column shows the
    /// tab where it stands beside the profile.
    pub(crate) fn pick_point(&mut self, i: usize, column: bool) {
        self.probe.pin = Some((i, self.trace.station_of(i, &self.main_plot)));
        self.set_point_kind(0);
        self.select_point_row(i);
        self.explorer.points_have_keys = true;
        if column {
            self.set_report_tab(1);
        }
    }

    fn select_point_row(&mut self, i: usize) {
        // Rebuild a changed table before recording its selection.
        let _ = self.point_table(1);
        self.explorer.point_selection = Some(((i, 0), (i, 2)));
        self.explorer.points_scroll_to = Some(i);
    }

    /// The empty window's invitation, centred on the sheet: "Start with an
    /// airfoil", the three ways to start with their keys, the drop line and
    /// up to five recent files, which the keys 1 to 5 open while no field
    /// has the keys and no menu is open ([`Self::window_key`]). While files
    /// are dragged over the window the drop line says what a drop does.
    /// Whether that line is in view.
    fn invitation(&mut self, ui: &mut Ui, rect: Rect) -> bool {
        let p = self.palette.clone();
        let mut recent: Vec<String> = self.store.recent_files().into_iter().take(RECENT_SHOWN).collect();
        let width = invitation_width(rect);
        let lines = 24.0 + size::INSET + 3.0 * size::CONTROL_HEIGHT + 2.0 * size::STACKED_BUTTONS + size::INSET + typeface::BASE_LINE;
        // As many recent files as have room, whole (and their keys).
        let head = size::WIDE_GAP + typeface::BASE_LINE + size::CONTROL_GAP;
        let room = rect.height() - 2.0 * size::INSET - lines - head;
        recent.truncate((room / size::ROW_HEIGHT).floor().max(0.0) as usize);
        let list = if recent.is_empty() { 0.0 } else { head + recent.len() as f32 * size::ROW_HEIGHT };
        let mut ui = invitation_block(ui, &p, rect, i18n::s("window-invitation"), lines + list);
        ui.spacing_mut().item_spacing.y = size::STACKED_BUTTONS;
        if widgets::key_button(&mut ui, &p, i18n::s("window-start-open"), "Ctrl+O", width).clicked() {
            self.on_open();
        }
        if widgets::key_button(&mut ui, &p, &i18n::unmarked("menu-paste-airfoil"), "Ctrl+V", width).clicked() {
            self.on_paste();
        }
        if widgets::key_button(&mut ui, &p, i18n::s("window-start-naca"), "Ctrl+N", width).clicked() {
            self.on_new_naca();
        }
        ui.spacing_mut().item_spacing.y = size::CONTROL_GAP;
        ui.add_space(size::INSET - size::STACKED_BUTTONS);
        let invited = i18n::s("window-start-drop");
        let (line, color) = self.drop_said.as_ref().map_or((invited, p.pencil), |said| (said.line.as_str(), p.ink));
        let room = ui.available_width();
        let tall = |line: &str| ui.painter().layout(line.to_string(), egui::FontId::proportional(typeface::BASE), color, room).size().y;
        let more = tall(line) - tall(invited);
        let drop = ui.label(RichText::new(line).color(color)).rect;
        let in_view = ui.clip_rect().contains_rect(drop);
        if recent.is_empty() {
            return in_view;
        }
        // What the line dragged files get takes more, the gap under it gives:
        // the recent files stay where they are.
        ui.add_space((size::WIDE_GAP - size::CONTROL_GAP - more).max(0.0));
        widgets::caption(&mut ui, &p, i18n::s("window-recent-files"));
        let keys = [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3, egui::Key::Num4, egui::Key::Num5];
        // Not behind a dialog, which in the browser is drawn inside this
        // window and does not clear its input.
        let free = !self.typing(ui.ctx()) && !self.modal_open();
        for (k, file) in recent.iter().enumerate() {
            let shown = crate::store::shown_path(file);
            let path = std::path::Path::new(shown);
            let name = crate::actions::file_name(path);
            let folder = path.parent().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            let (row, response) = ui.allocate_exact_size(egui::vec2(width, size::ROW_HEIGHT), Sense::click());
            if response.hovered() {
                ui.painter().rect_filled(row, egui::CornerRadius::same(size::CONTROL_RADIUS), p.hover);
            }
            // With the keys, a border in the edge grey, as a field's.
            if response.has_focus() {
                ui.painter().add(crate::widgets::focus_border(&p, row, egui::CornerRadius::same(size::CONTROL_RADIUS), p.sheet));
            }
            let font = egui::FontId::proportional(typeface::BASE);
            let middle = row.center().y;
            let key = format!("{}", k + 1);
            ui.painter().text(egui::pos2(row.left() + size::CONTROL_GAP, middle), egui::Align2::LEFT_CENTER, &key, font.clone(), p.pencil);
            let at = row.left() + size::WIDE_GAP + size::CONTROL_GAP;
            let galley = ui.painter().layout_no_wrap(name.clone(), font.clone(), p.ink);
            let name_width = galley.size().x;
            ui.painter().galley(egui::pos2(at, middle - galley.size().y / 2.0), galley, p.ink);
            let room = row.right() - (at + name_width + size::LABEL_GAP);
            if room > 0.0 && !folder.is_empty() {
                let folder = widgets::cut_path(&ui, &folder, &font, room);
                ui.painter().text(egui::pos2(at + name_width + size::LABEL_GAP, middle), egui::Align2::LEFT_CENTER, folder, font, p.pencil);
            }
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
            let response = response.on_hover_text(shown).on_hover_cursor(egui::CursorIcon::PointingHand);
            let pressed = free && self.window_key(ui.ctx(), egui::Modifiers::NONE, keys[k]);
            if response.clicked() || pressed {
                self.open_path(std::path::Path::new(file));
                break;
            }
        }
        in_view
    }
}
