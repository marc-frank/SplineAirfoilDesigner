//! The main window: menus, layout, status bar and the frame loop.

use web_time::Instant;

use eframe::egui::{self, Align, Key, KeyboardShortcut, Layout, Modifiers, RichText, Ui};
use spline_airfoil_designer::geometry::AirfoilData;
use spline_airfoil_designer::models::FitResult;

use crate::align::Scope;
use crate::dialogs::Dialog;
use crate::report::ReportPanel;
use crate::explorer::{ExplorerState, Folders, Projects};
use crate::fitting::Running;
use crate::history::History;
use crate::job::LiveMode;
use crate::plots::{ComparisonPlot, LossPlot, MainPlot};
use crate::settings::{Settings, Values};
use crate::store::Store;
use crate::theme::{self, size, typeface, Glyph, Palette, ThemeMode};
use crate::widgets;

mod commands;
mod shown;
pub(crate) use commands::{Command, Entry};
pub(crate) use shown::Show;

/// The browser version (packaging/web): no Exit.
const WEB: bool = cfg!(target_arch = "wasm32");

/// File > Export runs as Parquet, which the browser leaves out.
/// File > Save splines of the selected runs.
#[cfg(test)]
pub(crate) const SAVE_SPLINES: &str = "Save splines of the selected runs...";

/// A shortcut a browser keeps to itself (a new window): no page is told of
/// the keys, so the browser version's menu does not name it.
fn browsers_own(shortcut: &'static str) -> &'static str {
    if WEB {
        ""
    } else {
        shortcut
    }
}

/// Whether files and folders can be kept and written back: always on the
/// desktop, in Chrome and Edge in the browser (recent files, folders).
fn keeps_files() -> bool {
    #[cfg(target_arch = "wasm32")]
    return crate::web::files_supported();
    #[cfg(not(target_arch = "wasm32"))]
    true
}

pub const DEFAULT_SCROLL_MS: u64 = 350;
pub const DEFAULT_ZOOM_MS: u64 = 650;
pub const MAX_MOTION_MS: u64 = 1000;

/// The application window.
pub struct App {
    pub palette: Palette,
    pub theme_mode: ThemeMode,
    pub temperature: i32,
    pub language: crate::i18n::Language,
    pub scroll_ms: u64,
    pub zoom_ms: u64,
    #[cfg(windows)]
    pub wheel: std::sync::Arc<std::sync::Mutex<crate::logitech::Wheel>>,
    /// The browser asks for reduced motion (`prefers-reduced-motion`):
    /// the glides and the opening of a section take no time.
    pub reduced_motion: bool,
    applied: Option<(ThemeMode, i32, u64)>,
    pub store: Store,
    pub settings: Settings,
    /// The settings as of the end of the previous frame.
    before: Settings,
    pub history: History<Values>,
    /// Changes made now are the program's, not the user's (no undo step).
    pub quiet: bool,
    /// Where an automatic tolerance came from (Auto's note).
    pub tolerance_source: Option<spline_airfoil_designer::analysis::ToleranceSource>,
    /// The rows of the settings column as last drawn: each label and its
    /// parts of the grid (the tests find the fields by them).
    pub settings_rows: Vec<(String, crate::theme::GridRow)>,
    /// The airfoil on screen: the project's `current` one, cut and placed
    /// for what the sheet shows (written with it, [`shown`]).
    pub airfoil: Option<AirfoilData>,
    /// The curve on the sheet ([`App::fit`]); [`App::show`] alone sets it,
    /// with the run it is and the failure.
    fit: Option<FitResult>,
    /// The run on the sheet, by its number ([`App::shown_run`]).
    shown_run: Option<u32>,
    /// The error of the fit that failed, which the sheet shows until
    /// another value is shown ([`App::fit_failed`]).
    failed: Option<String>,
    /// The status line's message and what it is (crate::messages).
    pub status: String,
    pub status_kind: crate::messages::Kind,
    /// The session's messages: the message log.
    pub messages: crate::messages::Messages,
    pub running: Option<Running>,
    pub live_mode: LiveMode,
    pub main_plot: MainPlot,
    /// The trace under the profile (section 6).
    pub trace: crate::trace::Trace,
    /// Z zoomed the profile and the trace to the worst point: their views
    /// before, which a second Z puts back.
    pub worst_zoom: Option<(Option<egui_plot::PlotBounds>, (f64, f64))>,
    /// The runs compared with the shown one (crate::compare).
    pub comparing: crate::compare::Comparing,
    /// What the runs chart's sweep was drawn from ([`App::sweep_chart_key`]).
    pub sweep_key: Option<String>,
    /// The last sweep, as the chart drew it when it ended, for the
    /// settings it ran with ([`App::sweep_chart`]).
    pub kept_sweep: Option<(String, crate::fitting::SweepChart)>,
    /// The probe the profile, the trace and the Points table share.
    pub probe: crate::trace::Probe,
    /// The convergence chart: the history of what the sheet shows, or of
    /// the job that runs.
    pub loss: LossPlot,
    pub comparison: ComparisonPlot,
    pub projects: Projects,
    pub explorer: ExplorerState,
    pub explorer_visible: bool,
    pub sidebar_visible: bool,
    /// Fitting or Mixing (View > Fitting, View > Mixing; the left column's
    /// tabs); kept between sessions.
    pub mode: crate::mixing::Mode,
    /// The mix of the session (crate::mixing).
    pub mix: crate::mixing::MixState,
    /// Where the sidebar was on the last frame (its fields are settings).
    pub sidebar_rect: egui::Rect,
    /// Put the sidebar back to its default width on the next frame.
    pub reset_sidebar: bool,
    /// Where the regions of the body were on the last frame.
    pub regions: crate::sheet::Regions,
    /// The drop overlay's line as last drawn: what a drop of the files
    /// dragged over the window would do (none while nothing is dragged).
    pub drop_said: Option<String>,
    /// What of the report's convergence chart was in view on the last
    /// frame.
    pub convergence_seen: Option<egui::Rect>,
    /// The report column is wanted (View > Report column); it shows where
    /// it leaves the profile room enough.
    pub report_column: bool,
    /// The report's tab: Report or Points.
    pub report_tab: usize,
    /// The Points tab's table: the data or the control points.
    pub point_kind: usize,
    /// The folded sheet's tab: the profile, the report or the points.
    pub sheet_tab: usize,
    /// The report column's width as the user dragged it.
    pub report_width: Option<f32>,
    /// The log's height as the user dragged it.
    pub log_height: Option<f32>,
    /// The sheet is folded to its title row (the rule dragged up past its
    /// minimum).
    pub sheet_folded: bool,
    /// Each trace channel's height as the user dragged the rule above the
    /// trace (none: the steps the sheet's height picks).
    pub trace_height: Option<f32>,
    /// The trace is folded by the legend strip's chevron: not drawn and
    /// not a tab, its room the profile's; View > Trace keeps its channels.
    pub trace_folded: bool,
    /// A submenu button its access key chose: it opens on the next frame.
    open_submenu: Option<egui::Id>,
    /// The title of the bar's menu that Alt and its letter opened: it takes
    /// the keys as the menu opens (the arrows then move them to the menu's
    /// items), and gives them up, if it still has them, as the menu closes.
    menu_by_key: Option<egui::Id>,
    /// Whether a text field had the keys as the last frame ended: Esc is
    /// then the field's, though egui has taken the focus away for it by the
    /// time the window reads its keys.
    text_had_keys: bool,
    /// Ctrl+Enter was pressed, or Fit spline clicked: fit once the sidebar
    /// has taken its fields.
    pub(crate) fit_requested: bool,
    /// Fit all airfoils (false) or Fit the selected airfoils (true) was
    /// chosen, from the Fit menu or Fit spline's chevron: fit once the
    /// sidebar has taken its fields.
    fit_airfoils_requested: Option<bool>,
    /// A notice's Fit again was clicked, of the run of this row: its
    /// settings are loaded and fitted once the sidebar has taken its
    /// fields, or neither while a number field of the window's panels
    /// keeps a text it cannot read.
    pub(crate) fit_again_requested: Option<crate::explorer::Row>,
    /// The key of this command was pressed: it runs once a field being
    /// typed in has taken its text ([`App::key_command`]).
    command_requested: Option<Command>,
    /// The window was told to close while it was not drawn and a field
    /// held a number typed: it is told again once the field has taken it.
    close_when_drawn: bool,
    /// Ctrl+B was pressed: the left column hides or shows once a field
    /// being typed in has taken its text.
    column_toggle_requested: bool,
    /// Ctrl+1 or Ctrl+2 was pressed: the mode switches once a field being
    /// typed in has taken its text.
    mode_requested: Option<crate::mixing::Mode>,
    /// The rules' adjustments of the latest edit of the settings: the row's
    /// key and its note ("Raised to 5 for G3"), until the next edit.
    pub adjusted: Vec<(&'static str, String)>,
    /// The user chose to lose the unsaved runs for the action now repeated.
    pub discard_confirmed: bool,
    /// How long a frame reads on in a project being opened (or writes on
    /// in one being saved, and waits for airfoil files being read or spline
    /// files being written).
    pub file_slice: std::time::Duration,
    /// How many threads read airfoil files, and write spline files, many
    /// at a time: those that measure runs (`crate::measuring`); none in
    /// the browser, where the window does it between its frames (and the
    /// tests that count the frames).
    pub work_threads: usize,
    /// The user answered the unsaved-runs question of closing: close.
    pub close_now: bool,
    /// What the user agreed to leave when a close was accepted (nothing
    /// to ask, or the unsaved-runs question answered), as
    /// [`App::left_behind`] gives it: the close that follows asks nothing
    /// again while it is the same ([`App::confirm_close`]).
    pub close_accepted: Option<(u64, String)>,
    /// What a dialog's answer does once its window is gone: a native file
    /// picker opened while the dialog's window still stood would leave it
    /// on screen, frozen, beside the picker. The passes left to wait.
    pub after_dialog: Option<(u8, Box<dyn FnOnce(&mut App)>)>,
    /// The window title as last set: setting it draws a frame, so it is
    /// set only when it changes.
    title_set: Option<String>,
    /// The display choices last written to the settings file.
    saved_display: Option<Display>,
    /// The sidebar settings last written to the settings file.
    saved_settings: Values,
    /// A fit `on_fit` prepared: it starts on the next frame.
    pub preparing: Option<Box<(spline_airfoil_designer::models::SplineConfig, spline_airfoil_designer::models::OptimizationConfig, AirfoilData)>>,
    pub dialog: Option<Dialog>,
    /// Preferences, while open (not modal).
    pub preferences: Option<crate::dialogs::Preferences>,
    /// Keyboard shortcuts, while open (not modal).
    pub shortcuts: Option<crate::dialogs::Shortcuts>,
    /// The report of the shown fit, for the report column.
    pub report_panel: Option<ReportPanel>,
    /// The main window, which owns the native file pickers (none under test).
    #[cfg(not(target_arch = "wasm32"))]
    pub parent: Option<crate::parent::ParentWindow>,
    /// The saves of the project the browser has yet to answer, in the
    /// order they began.
    pub saved_later: Vec<crate::actions::SavedLater>,
    /// The splines of the selected runs, waiting for the browser's folder
    /// picker to answer.
    #[cfg(target_arch = "wasm32")]
    pub splines_waiting: Option<crate::actions::SplinePlan>,
    /// The measuring of what the open project's runs lack.
    pub measuring: Option<crate::measuring::Measuring>,
    /// File > Export runs as Parquet, writing on its thread.
    #[cfg(not(target_arch = "wasm32"))]
    pub exporting: Option<crate::actions::Exporting>,
    /// The window was told to close while the runs were being exported:
    /// it closes once the file is written.
    #[cfg(not(target_arch = "wasm32"))]
    pub close_after_export: bool,
    /// The check for a newer release, and the one it found.
    #[cfg(not(target_arch = "wasm32"))]
    pub updates: crate::update::Updates,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::fonts::install(&cc.egui_ctx);
        #[cfg(target_arch = "wasm32")]
        {
            crate::web::set_context(&cc.egui_ctx);
            // The wheel as on the desktop (`raw_input_hook`), and a fitting
            // worker ready before the first fit.
            cc.egui_ctx.options_mut(|o| o.input_options.line_scroll_speed = widgets::LINE_SCROLL);
            crate::job::warm();
        }
        spline_airfoil_designer::formatting::set_decimal_point(crate::locale::decimal_point());
        let store = Store::open();
        let theme_mode = ThemeMode::from_value(&store.string("theme/mode", "system"));
        let temperature = store.int("theme/temperature", 0).clamp(-100, 100) as i32;
        let language = crate::i18n::Language::from_value(&store.string("ui/language", "system"));
        crate::i18n::set_language(language);
        let scroll_ms = (store.int("motion/scroll_ms", DEFAULT_SCROLL_MS as i64).clamp(0, MAX_MOTION_MS as i64)) as u64;
        let zoom_ms = (store.int("motion/zoom_ms", DEFAULT_ZOOM_MS as i64).clamp(0, MAX_MOTION_MS as i64)) as u64;
        #[cfg(target_arch = "wasm32")]
        let reduced_motion = crate::web::reduces_motion();
        #[cfg(not(target_arch = "wasm32"))]
        let reduced_motion = false;
        // Reduced motion sets both glides to 0 (the user's own stay stored).
        let (scroll_ms, zoom_ms) = if reduced_motion { (0, 0) } else { (scroll_ms, zoom_ms) };
        let mut explorer = ExplorerState::new(crate::grid::Grid::kept(&crate::log::LOG, &store));
        explorer.grid.columns_view = crate::log::kept_columns_view(&store);
        explorer.chart = store.bool("explorer/chart", false);

        explorer.profiles = store.bool("explorer/profiles", true);
        let mix = crate::mixing::MixState::new(crate::grid::Grid::kept(&crate::mix_list::MIXES, &store));
        let (explorer_visible, sidebar_visible) = (store.bool("panels/explorer", true), store.bool("panels/sidebar", true));
        let mode = crate::mixing::Mode::from_value(&store.string("panels/mode", "fitting"));
        let stored_size = |key: &str| Some(store.float(key, -1.0) as f32).filter(|w| *w > 0.0);
        let (report_width, log_height) = (stored_size("panels/report_width"), stored_size("panels/log_height"));
        let report_column = store.bool("panels/report", true);
        let report_tab = store.int("report/tab", 0).clamp(0, 1) as usize;
        let point_kind = store.int("report/points", 0).clamp(0, 1) as usize;
        let sheet_folded = store.bool("panels/sheet_folded", false);
        let (trace_height, trace_folded) = (stored_size("panels/trace_height"), store.bool("panels/trace_folded", false));
        let mut settings = Settings::default();
        if let Some(kept) = store.value("sidebar") {
            settings.restore(&Values::from_json(kept, &settings.values()));
        }
        let saved_settings = settings.values();
        #[cfg(windows)]
        let wheel = crate::windows_wheel::install(&cc.egui_ctx);
        crate::motion::install(&cc.egui_ctx, scroll_ms);
        let mut app = App {
            palette: Palette::new(true, temperature),
            theme_mode,
            temperature,
            language,
            scroll_ms,
            zoom_ms,
            #[cfg(windows)]
            wheel,
            reduced_motion,
            applied: None,
            store,
            history: History::new(settings.values()),
            before: settings.clone(),
            settings,
            quiet: false,
            tolerance_source: None,
            settings_rows: Vec::new(),
            airfoil: None,
            fit: None,
            shown_run: None,
            status: String::new(),
            status_kind: crate::messages::Kind::Ordinary,
            messages: Default::default(),
            running: None,
            live_mode: LiveMode::Moderate,
            main_plot: MainPlot::default(),
            trace: Default::default(),
            worst_zoom: None,
            comparing: Default::default(),
            sweep_key: None,
            kept_sweep: None,
            probe: Default::default(),
            failed: None,
            loss: LossPlot::new(),
            comparison: ComparisonPlot::default(),
            projects: Projects::new(),
            explorer,
            explorer_visible,
            sidebar_visible,
            mode,
            mix,
            sidebar_rect: egui::Rect::NOTHING,
            reset_sidebar: false,
            regions: Default::default(),
            drop_said: None,
            convergence_seen: None,
            report_column,
            report_tab,
            point_kind,
            sheet_tab: 0,
            report_width,
            log_height,
            sheet_folded,
            trace_height,
            trace_folded,
            open_submenu: None,
            menu_by_key: None,
            text_had_keys: false,
            fit_requested: false,
            fit_airfoils_requested: None,
            fit_again_requested: None,
            command_requested: None,
            close_when_drawn: false,
            column_toggle_requested: false,
            mode_requested: None,
            adjusted: Vec::new(),
            discard_confirmed: false,
            file_slice: crate::actions::FILE_SLICE,
            #[cfg(not(target_arch = "wasm32"))]
            work_threads: crate::measuring::threads(),
            #[cfg(target_arch = "wasm32")]
            work_threads: 0,
            close_now: false,
            close_accepted: None,
            after_dialog: None,
            title_set: None,
            saved_display: None,
            saved_settings,
            preparing: None,
            dialog: None,
            preferences: None,
            shortcuts: None,
            report_panel: None,
            #[cfg(not(target_arch = "wasm32"))]
            parent: crate::parent::ParentWindow::of(cc),
            saved_later: Vec::new(),
            #[cfg(target_arch = "wasm32")]
            splines_waiting: None,
            measuring: None,
            #[cfg(not(target_arch = "wasm32"))]
            exporting: None,
            #[cfg(not(target_arch = "wasm32"))]
            close_after_export: false,
            #[cfg(not(target_arch = "wasm32"))]
            updates: Default::default(),
        };
        app.load_display();
        #[cfg(not(target_arch = "wasm32"))]
        app.start_updates(&cc.egui_ctx);
        app.refresh_comparison();
        app
    }

    /// The plot and view choices as kept between sessions.
    fn display(&self) -> Display {
        let m = &self.main_plot;
        Display {
            curve: m.show_curve,
            curve_density: m.curve_density,
            polygon: m.show_polygon,
            knots: m.show_knots,
            extrema: m.show_extrema,
            comb: m.comb_on,
            comb_quantity: m.comb.quantity,
            comb_linear: m.comb.law == crate::plots::CombLaw::Linear,
            comb_auto: m.comb.auto,
            comb_height: m.comb.height,
            comb_density: m.comb.density,
            deviation: m.deviation_on,
            deviation_auto: m.deviation_auto,
            deviation_scale: m.deviation_scale,
            trace_deviation: self.trace.deviation,
            trace_curvature: self.trace.curvature,
            trace_last: self.trace.last == crate::trace::Channel::Curvature,
            trace_data_curvature: self.trace.data_curvature,
            mix_sources: self.mix.plot.show_compared,
            live: self.live_mode as usize,
            loss_x: self.loss.x_axis,
            loss_log: self.loss.log_mode,
            runs_x: self.explorer.x_axis.name(),
            runs_y: crate::runs::COLUMNS[self.explorer.y_column].name,
        }
    }

    /// The display choices of the last session (defaults where none).
    pub(crate) fn load_display(&mut self) {
        let d = self.display();
        let s = &self.store;
        let m = &mut self.main_plot;
        let densities = crate::plots::CURVE_DENSITIES;
        m.show_curve = s.bool("display/curve", d.curve);
        m.curve_density = s.int("display/curve_density", d.curve_density as i64).clamp(densities.0 as i64, densities.1 as i64) as usize;
        m.show_polygon = s.bool("display/polygon", d.polygon);
        m.show_knots = s.bool("display/knots", d.knots);
        m.show_extrema = s.bool("display/extrema", d.extrema);
        m.comb_on = s.bool("display/comb", d.comb);
        m.comb.quantity = (s.int("display/comb_quantity", d.comb_quantity as i64).max(0) as usize).min(crate::overlays::QUANTITIES.len() - 1);
        // As their fields take them (dialogs::comb_toggle).
        let (heights, densities) = (crate::dialogs::COMB_HEIGHTS, crate::dialogs::COMB_DENSITIES);
        m.comb.law = if s.bool("display/comb_linear", d.comb_linear) { crate::plots::CombLaw::Linear } else { crate::plots::CombLaw::Compressed };
        m.comb.auto = s.bool("display/comb_auto", d.comb_auto);
        let height = s.float("display/comb_height", d.comb_height);
        m.comb.height = if height.is_finite() { height.clamp(heights.0, heights.1) } else { d.comb_height };
        m.comb.density = s.int("display/comb_density", d.comb_density as i64).clamp(densities.0 as i64, densities.1 as i64) as usize;
        m.deviation_on = s.bool("display/deviation", d.deviation);
        m.deviation_auto = s.bool("display/deviation_auto", d.deviation_auto);
        m.deviation_scale = s.float("display/deviation_scale", d.deviation_scale);
        if !(m.deviation_scale.is_finite() && m.deviation_scale > 0.0) {
            m.deviation_scale = d.deviation_scale;
        }
        self.trace.deviation = s.bool("display/trace_deviation", d.trace_deviation);
        self.trace.curvature = s.bool("display/trace_curvature", d.trace_curvature);
        let last = s.bool("display/trace_last", d.trace_last);
        self.trace.last = if last { crate::trace::Channel::Curvature } else { crate::trace::Channel::Deviation };
        self.trace.data_curvature = s.bool("display/trace_data_curvature", d.trace_data_curvature);
        self.mix.plot.show_compared = s.bool("display/mix_sources", d.mix_sources);
        self.live_mode = LiveMode::ALL[s.int("display/live", d.live as i64).clamp(0, 2) as usize];
        self.loss.x_axis = s.int("display/loss_x", d.loss_x as i64).clamp(0, 1) as usize;
        self.loss.log_mode = s.int("display/loss_log", d.loss_log as i64).clamp(0, 3) as usize;
        let column = |name: String, default: usize| crate::runs::COLUMNS.iter().position(|c| c.name == name).unwrap_or(default);
        self.explorer.x_axis = crate::runs::XAxis::named(&s.string("display/runs_x", d.runs_x)).unwrap_or(self.explorer.x_axis);
        self.explorer.y_column = column(s.string("display/runs_y", d.runs_y), self.explorer.y_column);
        self.saved_display = Some(self.display());
    }

    /// Writes the sidebar settings when one changed (sweeps are not kept).
    fn save_settings(&mut self) {
        let values = self.settings.values();
        if values != self.saved_settings {
            self.store.set_value("sidebar", values.to_json());
            self.saved_settings = values;
        }
    }

    /// Writes the display choices when one changed.
    fn save_display(&mut self) {
        let d = self.display();
        if self.saved_display.as_ref() == Some(&d) {
            return;
        }
        // One write of the settings file for all of them.
        self.store.set_many(|s| {
            s.set_bool("display/curve", d.curve);
            s.set_int("display/curve_density", d.curve_density as i64);
            s.set_bool("display/polygon", d.polygon);
            s.set_bool("display/knots", d.knots);
            s.set_bool("display/extrema", d.extrema);
            s.set_bool("display/comb", d.comb);
            s.set_int("display/comb_quantity", d.comb_quantity as i64);
            s.set_bool("display/comb_linear", d.comb_linear);
            s.set_bool("display/comb_auto", d.comb_auto);
            s.set_float("display/comb_height", d.comb_height);
            s.set_int("display/comb_density", d.comb_density as i64);
            s.set_bool("display/deviation", d.deviation);
            s.set_bool("display/deviation_auto", d.deviation_auto);
            s.set_float("display/deviation_scale", d.deviation_scale);
            s.set_bool("display/trace_deviation", d.trace_deviation);
            s.set_bool("display/trace_curvature", d.trace_curvature);
            s.set_bool("display/trace_last", d.trace_last);
            s.set_bool("display/trace_data_curvature", d.trace_data_curvature);
            s.set_bool("display/mix_sources", d.mix_sources);
            s.set_int("display/live", d.live as i64);
            s.set_int("display/loss_x", d.loss_x as i64);
            s.set_int("display/loss_log", d.loss_log as i64);
            s.set_string("display/runs_x", d.runs_x);
            s.set_string("display/runs_y", d.runs_y);
        });
        self.saved_display = Some(d);
    }

    pub fn fitting(&self) -> bool {
        self.running.is_some() || self.preparing.is_some()
    }

    /// Says `text` on the status line, and keeps it in the message log: an
    /// ordinary message, in pencil.
    pub fn set_status(&mut self, text: impl Into<String>) {
        self.say(text.into(), crate::messages::Kind::Ordinary);
    }

    /// A job's progress ("[2/40] Fitting e387..."): the status line says
    /// it, the message log does not keep it, so the steps of a long job do
    /// not push out the failures it logged.
    pub fn show_progress(&mut self, text: impl Into<String>) {
        self.status = text.into();
        self.status_kind = crate::messages::Kind::Ordinary;
    }

    /// An error: the status line says it after the alert cross, in ink, the
    /// message log counts it until it is opened, and the error chime sounds.
    pub fn fail(&mut self, text: impl Into<String>) {
        self.say(text.into(), crate::messages::Kind::Error);
        crate::chime::error();
    }

    /// An error kept in the message log only, one line each, while a job
    /// goes on (an airfoil of several that failed); the job's end says how
    /// many.
    pub fn log_error(&mut self, text: impl Into<String>) {
        self.messages.add(&text.into(), crate::messages::Kind::Error);
    }

    /// A message of the kind it is: ordinary, a problem, or an error.
    pub fn say_kind(&mut self, text: impl Into<String>, kind: crate::messages::Kind) {
        match kind {
            crate::messages::Kind::Error => self.fail(text),
            kind => self.say(text.into(), kind),
        }
    }

    /// The end of a job whose failures the message log already lists, one
    /// line each: an error, the chime, but not counted again.
    pub fn fail_after_logged(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.messages.add_seen(&text, crate::messages::Kind::Error, true);
        self.status = text;
        self.status_kind = crate::messages::Kind::Error;
        crate::chime::error();
    }

    fn say(&mut self, text: String, kind: crate::messages::Kind) {
        self.messages.add(&text, kind);
        self.status = text;
        self.status_kind = kind;
    }

    /// The theme and motion settings in effect, before anything is drawn.
    /// Both of egui's styles, light and dark, are built from the palettes
    /// up front, so a switch of the mode (by the user or by the system)
    /// only picks the other one and never draws a frame of the wrong
    /// widgets; the palette for painting is read from the mode egui shows.
    /// A change made in the app (Edit > Preferences) is applied here, at the
    /// start of the next pass: egui gave this pass's root `ui` the style
    /// before it, so the root takes the new one too, and nothing drawn in
    /// this pass mixes the two.
    fn apply_theme(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let key = (self.theme_mode, self.temperature, self.scroll_ms);
        if self.applied != Some(key) {
            self.applied = Some(key);
            theme::install(&ctx, self.temperature);
            let seconds = self.scroll_ms as f32 / 1000.0;
            ctx.all_styles_mut(|s| s.scroll_animation.duration = egui::Rangef::new(seconds * 0.3, seconds));
            crate::motion::set_scroll_ms(&ctx, self.scroll_ms);
            ctx.set_theme(self.theme_mode.preference());
            ui.set_style(ctx.global_style());
        }
        let dark = ctx.theme() == egui::Theme::Dark;
        if self.palette.dark != dark || self.palette != Palette::new(dark, self.temperature) {
            self.palette = Palette::new(dark, self.temperature);
        }
    }

    pub fn set_theme(&mut self, mode: Option<ThemeMode>, temperature: Option<i32>) {
        if let Some(m) = mode {
            self.theme_mode = m;
            self.store.set_string("theme/mode", m.value());
        }
        if let Some(t) = temperature {
            self.temperature = t.clamp(-100, 100);
            self.store.set_int("theme/temperature", self.temperature as i64);
        }
    }

    pub fn set_language(&mut self, language: crate::i18n::Language) {
        self.language = language;
        self.store.set_string("ui/language", language.value());
        crate::i18n::set_language(language);
    }

    pub fn set_motion(&mut self, scroll_ms: u64, zoom_ms: u64) {
        self.scroll_ms = scroll_ms.min(MAX_MOTION_MS);
        self.zoom_ms = zoom_ms.min(MAX_MOTION_MS);
        self.store.set_int("motion/scroll_ms", self.scroll_ms as i64);
        self.store.set_int("motion/zoom_ms", self.zoom_ms as i64);
    }

    /// Settles the settings after this frame's edits: the rules and the undo
    /// history. A new section count changes nothing else; the next fit splits.
    fn settle_settings(&mut self) {
        if self.settings.values() == self.before.values() {
            return;
        }
        let before = self.before.clone();
        let notes = self.settings.settle_noting(&before);
        self.note_adjustments(notes);
        let quiet = self.quiet || self.fitting();
        self.history.on_change(self.settings.values(), quiet, Instant::now());
        self.before = self.settings.clone();
    }

    /// The rules' adjustments of the latest edit: each under the field it
    /// changed until the next edit, and announced on the status line (the
    /// field can be scrolled out of view), which the message log keeps.
    fn note_adjustments(&mut self, notes: Vec<(&'static str, String)>) {
        for (key, note) in &notes {
            let field = match *key {
                "degree" => "Degree",
                "count" if self.settings.tolerance_mode() => "Start count",
                "count" => "Control points",
                "sections" => "Sections",
                _ => "Continuity",
            };
            let (field, note) = (crate::i18n::label(field), crate::i18n::clause(note));
            self.set_status(crate::i18n::tf("window-adjusted", &[("field", field.into()), ("note", note.into())]));
        }
        self.adjusted = notes;
    }

    /// Makes `change` one undo step of its own, however long it takes: a
    /// pending change of the user settles first as its own step.
    pub fn as_one_step(&mut self, change: impl FnOnce(&mut Self)) {
        self.settle_settings();
        self.history.commit(&self.settings.values());
        change(self);
        // The sidebar's rules run for what changed, as for any change.
        let before = self.before.clone();
        let notes = self.settings.settle_noting(&before);
        self.note_adjustments(notes);
        let values = self.settings.values();
        let quiet = self.quiet || self.fitting();
        self.history.on_change(values.clone(), quiet, Instant::now());
        self.history.commit(&values);
        self.before = self.settings.clone();
    }

    /// Takes the settings as they are as settled, without rules or a step.
    pub fn accept_settings(&mut self) {
        self.before = self.settings.clone();
    }

    pub fn undo(&mut self) {
        if let Some(values) = self.history.undo(&self.settings.values()) {
            self.restore(&values);
        }
    }

    pub fn redo(&mut self) {
        if let Some(values) = self.history.redo(&self.settings.values()) {
            self.restore(&values);
        }
    }

    /// Why Restore default settings is not available: while a fit runs,
    /// or where the fields already hold the defaults.
    pub(crate) fn restore_defaults_why_not(&self) -> Option<&'static str> {
        if self.fitting() {
            Some(busy())
        } else if self.settings.holds_defaults() {
            Some(crate::i18n::s("window-at-defaults"))
        } else {
            None
        }
    }

    /// Restore default settings (the settings head's icon, Fit > Restore
    /// default settings): every fit setting to the value the window starts
    /// with, as one undo step with the rules after, as a run's settings
    /// are loaded. Live preview and the airfoil are not fit settings.
    pub fn restore_default_settings(&mut self) {
        if self.refused_while_fitting(crate::i18n::s("window-cancel-to-restore-defaults")) {
            return;
        }
        self.as_one_step(|app| {
            app.settings.restore_defaults();
            app.update_auto_tolerance();
        });
        self.set_status(crate::i18n::t("window-restored-defaults"));
    }

    /// Edit > Undo as it names the step it takes back: "Undo control
    /// points 25 to 30"; "Undo" when there is none.
    pub fn undo_text(&self) -> String {
        let current = self.settings.values();
        let step = self.history.undo_step(&current).map(|(from, to)| self.step_words(to, from)).unwrap_or_default();
        if step.is_empty() {
            crate::i18n::t("window-undo")
        } else {
            crate::i18n::tf("window-undo-step", &[("step", step.into())])
        }
    }

    /// Edit > Redo as it names the step it takes again.
    pub fn redo_text(&self) -> String {
        let step = self.history.redo_step().map(|(from, to)| self.step_words(from, to)).unwrap_or_default();
        if step.is_empty() {
            crate::i18n::t("window-redo")
        } else {
            crate::i18n::tf("window-redo-step", &[("step", step.into())])
        }
    }

    /// Edit > Restore deleted runs as it names what it brings back: the
    /// last deletion's runs ("Restore 3 deleted runs"), or its airfoil.
    pub fn restore_text(&self) -> String {
        match self.projects.deleted.last() {
            // One message a language, its access key on the right word.
            Some(d) => d.restore_label(),
            None => crate::i18n::t("window-restore-deleted"),
        }
    }

    /// Chooses how often the plots follow a running fit; kept between
    /// sessions, and in effect for the fit that runs.
    pub fn set_live_mode(&mut self, mode: LiveMode) {
        self.live_mode = mode;
        if let Some(live) = self.running.as_ref().map(|r| r.live()) {
            live.set_mode(mode);
        }
    }

    /// A step of the settings from `from` to `to` in words.
    fn step_words(&self, from: &Values, to: &Values) -> String {
        let (mut a, mut b) = (self.settings.clone(), self.settings.clone());
        a.restore(from);
        b.restore(to);
        crate::sidebar::step_words(&a, &b)
    }

    fn restore(&mut self, values: &Values) {
        // An undo takes back the cause and the adjustment as one step.
        self.adjusted.clear();
        self.settings.restore(values);
        // With Auto checked the tolerance is the airfoil's on screen, not
        // the one stored with the step (of the airfoil open then).
        self.update_auto_tolerance();
        self.history.restored(self.settings.values());
        self.before = self.settings.clone();
    }

    /// Keeps a side panel's width between sessions, once the mouse lets go
    /// of its edge (not on every frame of a drag).
    pub fn remember_width(&mut self, ctx: &egui::Context, key: &str, width: f32) {
        if ctx.input(|i| i.pointer.any_down()) || width <= 0.0 {
            return;
        }
        let stored = self.store.float(key, -1.0) as f32;
        if (stored - width).abs() > 0.5 {
            self.store.set_float(key, f64::from(width));
        }
    }

    /// Shows or hides the project explorer; kept between sessions.
    pub fn set_explorer_visible(&mut self, visible: bool) {
        self.explorer_visible = visible;
        self.store.set_bool("panels/explorer", visible);
    }

    /// Folds or unfolds the trace (the legend strip's chevron); kept
    /// between sessions.
    pub fn set_trace_folded(&mut self, folded: bool) {
        self.trace_folded = folded;
        self.store.set_bool("panels/trace_folded", folded);
    }

    /// Shows or hides the sidebar; kept between sessions.
    pub fn set_sidebar_visible(&mut self, visible: bool) {
        self.sidebar_visible = visible;
        if !visible {
            self.sidebar_rect = egui::Rect::NOTHING;
        }
        self.store.set_bool("panels/sidebar", visible);
    }

    /// Whether a widget has the keys for its own use, so the window's keys
    /// (Delete, undo and redo, paste, the Points table's Ctrl+A and Ctrl+C,
    /// the recent files' 1 to 5) leave them to it. The profile is not
    /// typing: it keeps only its own keys (the arrows, + and -, 0), and a
    /// click that picks a point leaves the window's keys working.
    pub(crate) fn typing(&self, ctx: &egui::Context) -> bool {
        let own = |id: egui::Id| {
            let plots = [self.main_plot.drawn.id, self.mix.plot.drawn.id, self.trace.drawn.id, self.mix.trace.drawn.id];
            plots.contains(&Some(id)) || id == crate::log::table_focus() || id == crate::mix_list::MIXES.focus()
        };
        ctx.memory(|m| m.focused()).is_some_and(|id| !own(id))
    }

    /// Whether the control that has the keys is in the left column shown:
    /// the settings column in Fitting, the mix column in Mixing.
    fn keys_in_left_column(&self, ctx: &egui::Context) -> bool {
        let column = match self.mode {
            crate::mixing::Mode::Fitting => Some(self.sidebar_rect),
            crate::mixing::Mode::Mixing => self.mix.column_rect,
        };
        let focused = ctx.memory(|m| m.focused()).and_then(|id| ctx.read_response(id));
        self.sidebar_visible && column.zip(focused).is_some_and(|(c, r)| c.contains(r.rect.center()))
    }

    /// Whether a weight of a stored mix is typed and not taken yet: a
    /// change of the project not saved, for the ways out that let no field
    /// take it first ([`crate::leaving`]).
    pub(crate) fn weight_typed(&self, ctx: &egui::Context) -> bool {
        self.mode == crate::mixing::Mode::Mixing && self.mix.entry.is_some() && self.keys_in_left_column(ctx) && widgets::number_typed(ctx)
    }

    /// The key of `command`: a field being typed in gives up the keys and
    /// takes its text as it is drawn, and the command runs at the end of
    /// the frame, on what the fields then hold. Where it is not available
    /// the field keeps the keys and the status line says why.
    fn key_command(&mut self, ctx: &egui::Context, command: Command) {
        if !self.refused(command) {
            if self.typing(ctx) {
                widgets::give_up_keys(ctx);
            }
            self.command_requested = Some(command);
        }
    }

    /// Whether a column's drop-down is open, of the log or of the list of
    /// the mixes.
    pub(crate) fn column_popup_open(&self) -> bool {
        self.explorer.grid.popup_open() || self.mix.grid.popup_open()
    }

    /// Whether a menu or a popover is open (as last drawn), other than a
    /// settings popover of the legend strip: Esc is its, to close it, and
    /// the window's letters and the tables' keys wait. A settings popover
    /// of the legend strip stays open while the window is used, and of the
    /// window's keys only Esc is its ([`crate::dialogs::legend_popover_open`]).
    pub(crate) fn popover_open(&self, ctx: &egui::Context) -> bool {
        self.messages.open || self.column_popup_open() || egui::Popup::is_any_open(ctx)
    }

    /// The keys of the table of the mode, the log or the list of the
    /// mixes, while it is hidden (Ctrl+Shift+E), as the menu items that
    /// name them do: its view keys and Ctrl+F and / show it and act there;
    /// Delete and Ctrl+C are Edit's Delete and Copy, of its selected rows.
    /// Ctrl+A, which selects what the table lists, waits for it to be
    /// shown. None of them while Preferences or Keyboard shortcuts has the
    /// keys (`window_keys`).
    fn hidden_table_keys(&mut self, ctx: &egui::Context, window_keys: bool) {
        // Hidden, the table has no place on screen: every press is outside
        // it and takes its keys elsewhere, as a press outside the table
        // shown does, until Esc or, once it is shown, a click in it returns
        // them.
        let fitting_view = self.mode == crate::mixing::Mode::Fitting;
        if fitting_view {
            self.log_takes_keys(ctx, egui::Rect::NOTHING);
        } else {
            self.mixes_take_keys(ctx, egui::Rect::NOTHING);
        }
        if window_keys || !self.table_keys_free(ctx) {
            return;
        }
        let shows = if fitting_view { self.log_view_keys(ctx) } else { self.mixes_view_keys(ctx) };
        if shows {
            self.set_explorer_visible(true);
        }
        if ctx.input(|i| i.key_pressed(Key::Delete)) {
            Command::Delete.run(self, ctx);
        }
        // Ctrl+C is the table's unless the keys are elsewhere: with the
        // report's Points table, or where a press outside the table shown,
        // or any press since it was hidden, left them (a word selected
        // there is what Ctrl+C copies).
        let elsewhere = if fitting_view { self.explorer.points_have_keys || self.explorer.grid.keys_elsewhere } else { self.mix.grid.keys_elsewhere };
        if !elsewhere && ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
            Command::Copy.run(self, ctx);
        }
    }

    /// Whether Esc is the window's, to cancel the running fit, let go of
    /// the pinned point or stop comparing: not while a text field had the
    /// keys (Esc is the field's: it drops what was typed, the filter its
    /// text), a menu or popover is open (Esc closes it; the legend strip's
    /// settings popovers too, which [`Self::popover_open`] leaves out so
    /// that the window's other keys work beside them), or Preferences or
    /// Keyboard shortcuts has the keys (`window_keys`).
    fn esc_is_windows(&self, ctx: &egui::Context, window_keys: bool) -> bool {
        !self.text_had_keys && !window_keys && !self.popover_open(ctx) && !crate::dialogs::legend_popover_open(ctx)
    }

    /// Whether the window's own key `key` (Z, F8, the letters of the log
    /// and of the list of the mixes) was pressed with `modifiers`; the
    /// press is used up. Not with Alt, as Alt and a letter opens a menu of
    /// the bar (`pressed_without_alt`), and not while a menu or popover
    /// holds the keys ([`Self::popover_open`]; a settings popover of the
    /// legend strip does not), as a menu's letters choose its items.
    pub(crate) fn window_key(&self, ctx: &egui::Context, modifiers: Modifiers, key: Key) -> bool {
        !self.popover_open(ctx) && ctx.input_mut(|i| pressed_without_alt(i, modifiers, key))
    }

    /// Whether the keys of a table, the log's or the list of the mixes',
    /// are free for it: no field is typed in, no dialog is open, and no
    /// menu or popover holds the keys ([`Self::popover_open`]; a settings
    /// popover of the legend strip does not). A row's menu holds them:
    /// Delete and Ctrl+C would act on the selection and Enter on the shown
    /// run, not on the row the menu is for.
    pub(crate) fn table_keys_free(&self, ctx: &egui::Context) -> bool {
        !self.typing(ctx) && self.dialog.is_none() && !self.popover_open(ctx)
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let ctrl = |key| KeyboardShortcut::new(Modifiers::COMMAND, key);
        let ctrl_shift = |key| KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, key);
        let typing = self.typing(ctx);
        let pressed = |s: KeyboardShortcut| ctx.input_mut(|i| i.consume_shortcut(&s));
        // The keys of File's and Edit's items, and Fit spline's, do what
        // the item does, or say why not as its tooltip does (`Command`).
        // Those that write, replace or leave what a field being typed in
        // belongs to act once it has taken its text (`key_command`). With
        // Shift first: Ctrl+O would take Ctrl+Shift+O too.
        if pressed(ctrl_shift(Key::O)) {
            self.key_command(ctx, Command::OpenProject);
        }
        if pressed(ctrl_shift(Key::N)) {
            self.key_command(ctx, Command::NewProject);
        }
        if pressed(ctrl_shift(Key::E)) {
            self.set_explorer_visible(!self.explorer_visible);
        }
        // Ctrl+B hides or shows the left column; Ctrl+1 and Ctrl+2 switch
        // the mode (the browser keeps them, for its tabs). As for Ctrl+S, a
        // field they take off the screen gives up the keys and takes its
        // text when it is drawn; the column hides or gives way after that.
        // That is a field of the column for Ctrl+B, any of the window's for
        // a mode; one that stays (the log's filter, Keyboard shortcuts' or
        // Preferences' own) keeps the keys.
        let own_window = crate::dialogs::modeless_has_keys(ctx, crate::dialogs::SHORTCUTS)
            || crate::dialogs::modeless_has_keys(ctx, crate::dialogs::PREFERENCES);
        let (in_column, in_view) = (typing && !own_window && self.keys_in_left_column(ctx), typing && !own_window);
        if pressed(ctrl(Key::B)) {
            if in_column {
                widgets::give_up_keys(ctx);
            }
            self.column_toggle_requested = true;
        }
        for (k, mode) in [(Key::Num1, crate::mixing::Mode::Fitting), (Key::Num2, crate::mixing::Mode::Mixing)] {
            if pressed(ctrl(k)) && self.mode != mode {
                if in_view {
                    widgets::give_up_keys(ctx);
                }
                self.mode_requested = Some(mode);
            }
        }
        // In Mixing the keys of the fitting body (its plots, the log, the
        // settings' undo, Fit spline) have nothing on screen to act on.
        let fitting_view = self.mode == crate::mixing::Mode::Fitting;
        if pressed(ctrl(Key::N)) {
            self.key_command(ctx, Command::NewNaca);
        }
        if pressed(ctrl(Key::O)) {
            self.key_command(ctx, Command::Open);
        }
        if pressed(ctrl_shift(Key::S)) {
            self.key_command(ctx, Command::SaveProjectAs);
        } else if pressed(ctrl(Key::S)) {
            self.key_command(ctx, Command::SaveProject);
        }
        // As File > Export CAD; in Mixing it exports the mix.
        if pressed(ctrl(Key::E)) {
            self.key_command(ctx, Command::ExportCad);
        }
        // As View > Fit report: Fitting's alone.
        if pressed(ctrl(Key::R)) && fitting_view {
            self.on_report();
        }
        // Ctrl+, : Edit > Preferences, opened or brought to the front.
        if pressed(ctrl(Key::Comma)) {
            Command::Preferences.run(self, ctx);
        }
        // F1: Keyboard shortcuts takes the keys, opened or brought to the
        // front; F1 in it closes it. Not while a field is being typed in
        // (the shortcuts' own filter aside).
        use crate::dialogs::{modeless_has_keys, PREFERENCES, SHORTCUTS};
        let in_shortcuts = modeless_has_keys(ctx, SHORTCUTS);
        if (!typing || in_shortcuts) && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F1)) {
            if in_shortcuts {
                self.shortcuts = None;
            } else {
                self.shortcuts_to_front();
            }
        }
        // F6 gives the profile the keys: arrows pan, + and - zoom, 0
        // autoscales; again, the trace, where it is drawn: Left and Right
        // step its hairline, 0 to 3 its presets. Each where it is drawn: in
        // the Trace tab the trace alone.
        let (plot, trace) = if fitting_view { (&self.main_plot, &self.trace) } else { (&self.mix.plot, &self.mix.trace) };
        let on_profile = if fitting_view { self.sheet_tab == crate::sheet::TAB_PROFILE } else { self.sheet_tab != crate::sheet::TAB_TRACE || !self.regions.trace_tab };
        let profile = plot.drawn.id.filter(|_| plot.has_data() && on_profile);
        let trace = trace.drawn.id.filter(|_| trace.drawn.rect.is_some_and(|r| r.height() > 0.0));
        let stops: Vec<egui::Id> = profile.into_iter().chain(trace).collect();
        if !stops.is_empty() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F6)) {
            let focused = ctx.memory(|m| m.focused());
            let next = match stops.iter().position(|id| Some(*id) == focused) {
                Some(k) if k + 1 < stops.len() => stops[k + 1],
                _ => stops[0],
            };
            ctx.memory_mut(|m| m.request_focus(next));
        }
        // F8 and Shift+F8: the next or previous run that needs attention;
        // Z: the profile and the trace to the shown run's worst point and
        // back. From anywhere but a field being typed in (the log, the
        // profile and the trace hold the keys for their own use only) or an
        // open menu, and not with Alt (`window_key`).
        if !typing && fitting_view {
            if self.window_key(ctx, Modifiers::SHIFT, Key::F8) {
                self.next_attention(false);
            } else if self.window_key(ctx, Modifiers::NONE, Key::F8) {
                self.next_attention(true);
            }
            if self.window_key(ctx, Modifiers::NONE, Key::Z) {
                self.zoom_to_worst();
            }
        }
        // Ctrl+Enter fits, also from a settings field, but not when the
        // field cannot read its text (it keeps the text and the keys).
        if fitting_view && pressed(ctrl(Key::Enter)) {
            self.key_command(ctx, Command::FitSpline);
        }
        // Esc closes the topmost thing first: a text field that had the
        // keys, an open menu or popover (the message log, a column's
        // drop-down, a settings popover of the legend strip), or Preferences
        // or Keyboard shortcuts while it has the keys, takes it; only then
        // does it cancel the running job (`esc_is_windows`).
        let window_keys = modeless_has_keys(ctx, PREFERENCES) || in_shortcuts;
        let esc = self.esc_is_windows(ctx, window_keys);
        if self.fitting() && esc && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.on_cancel();
        }
        // Else it lets go of a pinned probe, and only then stops
        // comparing (the log gets the keys back).
        let pinned = self.probe.pin.is_some() || self.explorer.point_selection.is_some();
        let free = esc && !self.fitting() && !typing && !self.modal_open() && self.dialog.is_none();
        if free && ctx.input(|i| i.key_pressed(Key::Escape)) {
            if !fitting_view {
                self.mix.probe.choose(None);
            } else if pinned {
                self.probe.choose(None);
            } else if self.comparing.any() {
                self.stop_comparing();
            }
        }
        // The keys of the log, in Mixing of the list of the mixes, work
        // while it is hidden too, as the menu items that name them do.
        // Here, after the Esc that cancels a fit is taken: that Esc does not
        // return the keys to the table, as it does not to the table shown,
        // which is drawn after this.
        if !self.explorer_visible {
            self.hidden_table_keys(ctx, window_keys);
        }
        // Undo and redo reach the settings also from a focused settings
        // field (the field keeps its own text undo otherwise).
        let in_settings =
            ctx.memory(|m| m.focused()).and_then(|id| ctx.read_response(id)).is_some_and(|r| self.sidebar_rect.contains(r.rect.center()));
        if fitting_view && (!typing || in_settings) {
            let (redo, undo) = (pressed(ctrl_shift(Key::Z)) || pressed(ctrl(Key::Y)), pressed(ctrl(Key::Z)));
            if redo || undo {
                (if redo { Command::Redo } else { Command::Undo }).run(self, ctx);
            }
        }
        // In Mixing they step through the mix's history, also from a
        // weight field or a handle of the chart that has the keys (as from
        // a settings field), not from the Add airfoil list's search or a
        // window of its own; a fit running does not stop them.
        // The filter of the list of the mixes has a text undo of its own.
        let in_filter = self.mix.grid.filter_id.is_some_and(|id| ctx.memory(|m| m.has_focus(id)));
        if !fitting_view && !window_keys && !self.popover_open(ctx) && !in_filter {
            let (redo, undo) = (pressed(ctrl_shift(Key::Z)) || pressed(ctrl(Key::Y)), pressed(ctrl(Key::Z)));
            if redo || undo {
                (if redo { Command::Redo } else { Command::Undo }).run(self, ctx);
            }
        }
        if !typing {
            let pasted = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Paste(text) => Some(text.clone()),
                    _ => None,
                })
            });
            // The browser hands the pasted text over with the event; the
            // desktop reads the clipboard (which may hold a file).
            #[cfg(target_arch = "wasm32")]
            if let Some(text) = pasted {
                self.paste_text(&text);
            }
            #[cfg(not(target_arch = "wasm32"))]
            if pasted.is_some() {
                Command::Paste.run(self, ctx);
            }
        }
    }

    /// What the browser brought since the last frame (crate::web).
    #[cfg(target_arch = "wasm32")]
    fn incoming(&mut self, item: crate::web::Incoming) {
        use crate::web::Incoming;
        match item {
            Incoming::File { name, bytes, path } => self.open_bytes(&name, &bytes, path.as_deref()),
            Incoming::Files { files, folders } => self.open_read_files(files, &folders),
            Incoming::Text(text) => self.paste_text(&text),
            Incoming::Saved { path } => {
                self.set_status(crate::i18n::tf("window-saved", &[("name", crate::web::name_of(&path).to_string().into())]));
            }
            Incoming::Cancelled => self.set_status(crate::i18n::t("window-save-cancelled")),
            // Booked to the save it answers, and so to the project that
            // save was of.
            Incoming::ProjectSave { save, answer } => self.save_answered(save, answer),
            Incoming::Failed(text) => self.fail(text),
            Incoming::SaveFolder { id, name, names } => {
                let Some(plan) = self.splines_waiting.take() else { return };
                let names: std::collections::HashSet<String> = names.iter().map(|n| n.to_lowercase()).collect();
                let there = plan.names().map(|n| names.contains(&n.to_lowercase())).collect();
                self.ask_and_save_splines(plan, crate::actions::SplineFolder { shown: name, id }, there);
            }
            Incoming::SplinesWritten { folder, saved, skipped, failed } => self.splines_saved(&folder, saved, skipped, failed, 0),
        }
    }

    /// Files and folders dropped on the window: a project among them
    /// opens alone; else every airfoil file, and those of each folder,
    /// waits in the load window (one alone as it always did). A drop is
    /// never ignored silently: while a fit runs, or when none of them is
    /// one the app opens, the status line says why.
    fn dropped_files(&mut self, ctx: &egui::Context) {
        let files: Vec<_> = ctx.input(|i| i.raw.dropped_files.clone());
        let Some(first) = files.first() else { return };
        if self.refused_while_fitting(crate::i18n::s("window-drop-busy-open-file")) {
            return;
        }
        // The browser hands a folder over as a file by its name; web/fs.js
        // read what is in it as it was dropped, and names it.
        #[cfg(target_arch = "wasm32")]
        let folders = crate::web::take_dropped_folders();
        #[cfg(target_arch = "wasm32")]
        let folder = |p: &std::path::Path| folders.iter().any(|f| std::path::Path::new(&f.name) == p);
        #[cfg(not(target_arch = "wasm32"))]
        let folder = |p: &std::path::Path| p.is_dir();
        let opens = |f: &egui::DroppedFileHandle| folder(f.path()) || crate::actions::openable(f.path());
        if !files.iter().any(opens) {
            // As Open says of a file of another type.
            self.fail(crate::actions::cannot_open_type(&crate::actions::extension(first.path())));
            return;
        }
        // The browser reads the files later and hands them over (crate::web).
        #[cfg(target_arch = "wasm32")]
        crate::web::read_dropped(files, folders);
        #[cfg(not(target_arch = "wasm32"))]
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            let paths: Vec<std::path::PathBuf> = files.iter().map(|f| f.path().to_path_buf()).collect();
            self.open_airfoil_paths(&paths);
        }
    }

    /// What dropping `files`, dragged over the window, would do: the drop
    /// overlay's line (Logbook section 11). The browser names no file
    /// before it is dropped.
    pub(crate) fn drop_line(&self, files: &[egui::HoveredFile]) -> Option<String> {
        if files.is_empty() {
            return None;
        }
        if self.fitting() {
            return Some(crate::i18n::t("window-drop-busy"));
        }
        use crate::i18n::{t, tf};
        let name = |p: &std::path::Path| crate::actions::file_name(p).to_string();
        let paths: Vec<&std::path::Path> = files.iter().filter_map(|f| f.path.as_deref()).collect();
        if paths.len() < files.len() {
            return Some(match files.len() {
                1 => t("window-drop-file"),
                n => tf("window-drop-unnamed", &[("count", n.into())]),
            });
        }
        let project = paths.iter().find(|p| !p.is_dir() && crate::actions::is_project(p));
        let folders: Vec<&&std::path::Path> = paths.iter().filter(|p| p.is_dir()).collect();
        let airfoils = paths.iter().filter(|p| !p.is_dir() && crate::actions::extension(p) == ".dat").count();
        Some(match (project, &folders[..], airfoils) {
            (Some(p), _, _) if files.len() == 1 => tf("window-drop-name", &[("name", name(p).into())]),
            (Some(p), _, _) => tf("window-drop-project-of", &[("count", files.len().into()), ("name", name(p).into())]),
            (None, [], 0) => crate::actions::cannot_open_type(&crate::actions::extension(paths[0])),
            (None, [], 1) => match paths.iter().find(|p| crate::actions::extension(p) == ".dat") {
                Some(p) if files.len() == 1 => tf("window-drop-name", &[("name", name(p).into())]),
                _ => t("window-drop-one-airfoil"),
            },
            (None, [], n) => tf("window-drop-airfoils", &[("count", crate::i18n::count(n))]),
            (None, [folder], 0) => tf("window-drop-folder", &[("name", name(folder).into())]),
            (None, _, _) => tf("window-drop-mixed", &[("count", files.len().into())]),
        })
    }

    /// The drop overlay while files are dragged over the window: a 2-point
    /// inset frame round the body (ink; pencil while a fit runs, when a
    /// drop opens nothing) and one line centred on the sheet, on a level-1
    /// box so the plots under it do not cross it.
    fn drop_overlay(&mut self, ctx: &egui::Context) {
        let files = ctx.input(|i| i.raw.hovered_files.clone());
        self.drop_said = if self.modal_open() { None } else { self.drop_line(&files) };
        let Some(line) = self.drop_said.clone() else { return };
        let p = &self.palette;
        let refused = self.fitting() || !files.iter().any(|f| f.path.as_deref().is_none_or(|p| p.is_dir() || crate::actions::openable(p)));
        let color = if refused { p.pencil } else { p.ink };
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("drop_overlay")));
        let body = self.regions.body;
        painter.rect_stroke(body, 0.0, egui::Stroke::new(2.0, color), egui::StrokeKind::Inside);
        let sheet = if self.regions.sheet.is_positive() { self.regions.sheet } else { body };
        let font = egui::FontId::proportional(typeface::BASE);
        let galley = painter.layout(line, font, p.ink, (sheet.width() - 4.0 * size::INSET).max(size::NOTICE_MIN_WIDTH));
        let pad = egui::vec2(2.0 * size::CONTROL_GAP, size::CONTROL_GAP);
        let rect = egui::Rect::from_center_size(sheet.center(), galley.size() + 2.0 * pad);
        let shadow = ctx.global_style().visuals.popup_shadow;
        painter.add(shadow.as_shape(rect, egui::CornerRadius::same(size::MENU_RADIUS)));
        painter.rect(rect, egui::CornerRadius::same(size::MENU_RADIUS), p.sheet, egui::Stroke::new(1.0, p.rule), egui::StrokeKind::Inside);
        painter.galley(rect.min + pad, galley, p.ink);
    }

    fn menu_bar(&mut self, ui: &mut Ui) {
        // Bar items with 10 px beside and 4 px above their text, 4 px apart.
        let bar = egui::style::StyleModifier::new(|style| {
            egui::containers::menu::menu_style(style);
            style.spacing.button_padding = egui::Vec2::from(size::MENU_TITLE_PAD);
            style.spacing.item_spacing.x = size::CONTROL_GAP;
        });
        let items = menu_items_style(&self.palette);
        let p = self.palette.clone();
        let mut titles = Vec::new();
        egui::MenuBar::new().style(bar).config(egui::containers::menu::MenuConfig::new().style(items)).ui(ui, |ui| {
            ui.add_space(size::CONTROL_GAP);
            titles.push(bar_menu(ui, crate::i18n::s("menu-file"), |ui| self.file_menu(ui, &p)));
            titles.push(bar_menu(ui, crate::i18n::s("menu-edit"), |ui| self.edit_menu(ui, &p)));
            titles.push(bar_menu(ui, crate::i18n::s("menu-view"), |ui| self.view_menu(ui, &p)));
            titles.push(bar_menu(ui, crate::i18n::s("menu-fit"), |ui| self.fit_menu(ui, &p)));
            titles.push(bar_menu(ui, crate::i18n::s("menu-runs"), |ui| self.runs_menu(ui, &p)));
            titles.push(bar_menu(ui, crate::i18n::s("menu-help"), |ui| {
                // The browser's page is the latest release: nothing to check.
                let all = [
                    (crate::i18n::s("menu-shortcuts"), "F1"),
                    (crate::i18n::s("menu-about"), ""),
                    (crate::i18n::s("menu-check-updates"), ""),
                    (crate::i18n::s("menu-check-on-start"), ""),
                ];
                let entries = &all[..if WEB { 2 } else { all.len() }];
                let m = MenuLayout::of(ui, entries);
                if m.item(ui, &p, entries[0], true, Some(self.shortcuts.is_some())) {
                    self.toggle_shortcuts();
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    menu_separator(ui);
                    if m.item(ui, &p, entries[2], true, None) {
                        self.check_for_updates(ui.ctx());
                    }
                    if m.item(ui, &p, entries[3], true, Some(self.updates.on_start)) {
                        self.set_update_check(!self.updates.on_start);
                    }
                }
                menu_separator(ui);
                if m.item(ui, &p, entries[1], true, None) {
                    self.dialog = Some(Dialog::about());
                }
            }));
            // The right end of the bar: the version of this copy, always
            // there and quiet (the third text grey); a click on it checks
            // for a newer release. A newer release that is known is
            // offered left of it.
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(size::CONTROL_GAP);
                let this = format!("v{}", spline_airfoil_designer::VERSION);
                let name = format!("{} {}", spline_airfoil_designer::APP_NAME, spline_airfoil_designer::VERSION);
                // In the browser the page is the release: nothing to check.
                #[cfg(target_arch = "wasm32")]
                ui.label(RichText::new(this).color(p.pencil)).on_hover_text(name);
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let latest = self.updates.latest.as_ref().map(|release| release.version.clone());
                    let tip = match &latest {
                        Some(version) => crate::i18n::tf("window-version-tip-newer", &[("name", name.as_str().into()), ("version", version.as_str().into())]),
                        None => crate::i18n::tf("window-version-tip", &[("name", name.as_str().into())]),
                    };
                    if ui.add(egui::Button::new(RichText::new(this).color(p.pencil))).on_hover_text(tip).clicked() {
                        self.check_for_updates(ui.ctx());
                    }
                    if let Some(version) = latest {
                        let tip = crate::i18n::tf("window-update-tip", &[("app", spline_airfoil_designer::APP_NAME.into()), ("version", version.as_str().into())]);
                        if ui.button(crate::i18n::tf("window-update-button", &[("version", version.as_str().into())])).on_hover_text(tip).clicked() {
                            self.open_update();
                        }
                    }
                }
            });
        });
        // Alt and a menu's access key opens the menu, in place of one that
        // is open (an open menu's items take their letters only without
        // Alt). Its title takes the keys: a field being typed in lets go of
        // them and takes what was typed before an item acts, and the arrows
        // move in the menu, not in the log behind it.
        for (title, button) in &titles {
            let pressed = access_key_code(title).is_some_and(|key| ui.input_mut(|i| i.consume_key(Modifiers::ALT, key)));
            if pressed {
                egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(button));
                button.request_focus();
                self.menu_by_key = Some(button.id);
                ui.ctx().request_repaint();
            }
        }
        // Closed (an item chosen, Esc, a click elsewhere), it gives the keys
        // up to what holds them by default (the log; in Mixing the list of
        // the mixes).
        if let Some(id) = self.menu_by_key {
            let open = titles.iter().any(|(_, b)| b.id == id && egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(b)));
            if !open {
                self.menu_by_key = None;
                ui.memory_mut(|m| m.surrender_focus(id));
            }
        }
    }

    /// File: opening (any file the app opens, a folder, a recent file),
    /// starting anew, the project, what is written out of it, Exit.
    fn file_menu(&mut self, ui: &mut Ui, p: &Palette) {
        let c = Entry::Command;
        let recent = self.fitting().then_some(busy()).or(unless(keeps_files(), no_files()));
        let mut entries = vec![
            c(Command::Open),
            c(Command::OpenFolder),
            Entry::Submenu(crate::i18n::s("menu-open-recent"), recent, Self::recent_menu),
            Entry::Rule,
            c(Command::NewNaca),
            c(Command::NewProject),
            Entry::Rule,
            c(Command::SaveProject),
            c(Command::SaveProjectAs),
            Entry::Rule,
            c(Command::SaveAirfoil),
            c(Command::SaveSpline),
            c(Command::SaveSplines),
            c(Command::ExportCad),
        ];
        // The browser has no Export runs as Parquet: it leaves the entry out.
        #[cfg(not(target_arch = "wasm32"))]
        entries.push(c(Command::ExportRuns));
        entries.extend([Entry::Rule, c(Command::Exit)]);
        self.command_menu(ui, p, &entries);
    }

    /// Edit: Undo and Redo naming their step, Restore deleted runs with
    /// its count, the selected runs (in Mixing the selected mixes), the
    /// airfoil, Align, and Preferences last.
    fn edit_menu(&mut self, ui: &mut Ui, p: &Palette) {
        let c = Entry::Command;
        let entries = [
            c(Command::Undo),
            c(Command::Redo),
            c(Command::RestoreDeleted),
            Entry::Rule,
            c(Command::Copy),
            c(Command::Delete),
            Entry::Rule,
            c(Command::Paste),
            c(Command::RemoveAirfoil),
            Entry::Rule,
            // What the airfoils and their runs are shown on, all or selected.
            Entry::Submenu(crate::i18n::s("menu-align"), self.align_why_not(Scope::All), Self::align_edit_menu),
            Entry::Rule,
            c(Command::Preferences),
        ];
        self.command_menu(ui, p, &entries);
    }

    /// Fit: Fit spline, Fit all airfoils, Fit the selected airfoils,
    /// Cancel, Load settings, Restore default settings and Live preview.
    fn fit_menu(&mut self, ui: &mut Ui, p: &Palette) {
        let fitting = self.fitting();
        let (all, selected) = (self.fit_all_label(), self.fit_selected_label());
        let fit_spline = Command::FitSpline.text(self);
        // Enter in the log loads the settings; in Mixing it opens a mix.
        // Load settings and Restore default settings set the settings
        // column, which Mixing does not show.
        let in_fitting = self.mode == crate::mixing::Mode::Fitting;
        let load_key = if in_fitting { "Enter" } else { "" };
        let fitting_only = unless(in_fitting, crate::i18n::s("menu-fitting-only"));
        let entries = [
            (fit_spline.as_ref(), Command::FitSpline.key(self.mode)),
            (all.as_str(), ""),
            (selected.as_str(), ""),
            (crate::i18n::s("menu-cancel-fit"), "Esc"),
            (crate::i18n::s("menu-load-settings"), load_key),
            (crate::i18n::s("menu-restore-defaults"), ""),
            (crate::i18n::s("menu-live-preview"), ""),
        ];
        let m = MenuLayout::of(ui, &entries).with_submenus();
        let fit = Command::FitSpline.why_not(self);
        if m.item_why(ui, p, entries[0], fit.as_deref()) {
            Command::FitSpline.run(self, ui.ctx());
        }
        self.fit_airfoils_items(ui, p, &m, (entries[1], entries[2]));
        menu_separator(ui);
        if m.item_why(ui, p, entries[3], unless(fitting, crate::i18n::s("window-no-fit-running"))) {
            self.on_cancel();
        }
        // The run Enter in the log loads the settings of.
        let target = self.settings_row();
        let mix = target.and_then(|row| self.mix_without_settings(row));
        let load = if fitting && in_fitting { Some(busy()) } else { fitting_only.or(mix.as_deref()).or(unless(target.is_some(), crate::i18n::s("window-select-run-first"))) };
        if m.item_why(ui, p, entries[4], load) {
            if let Some(row) = target {
                self.load_settings(row);
            }
        }
        if m.item_why(ui, p, entries[5], fitting_only.or(self.restore_defaults_why_not())) {
            self.restore_default_settings();
        }
        menu_separator(ui);
        self.submenu(ui, p, &m, entries[6].0, None, Self::live_menu);
    }

    /// The items Fit all airfoils and Fit the selected airfoils, of the Fit
    /// menu and of Fit spline's chevron: each not available with its reason
    /// (`fit_all_why_not`, `fit_selected_why_not`). Chosen, the fits start
    /// at the end of the frame, as Fit spline's: the fields, drawn after
    /// these menus, take what was typed into them first.
    pub(crate) fn fit_airfoils_items(&mut self, ui: &mut Ui, p: &Palette, m: &MenuLayout, (all, selected): ((&str, &str), (&str, &str))) {
        if m.item_why(ui, p, all, self.fit_all_why_not()) {
            self.fit_airfoils_requested = Some(false);
        }
        if m.item_why(ui, p, selected, self.fit_selected_why_not()) {
            self.fit_airfoils_requested = Some(true);
        }
    }

    /// Fit > Live preview: how often the plots follow a running fit.
    fn live_menu(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let entries = [(crate::i18n::s("window-live-minimal"), ""), (crate::i18n::s("window-live-moderate"), ""), (crate::i18n::s("window-live-detailed"), "")];
        let m = MenuLayout::of(ui, &entries);
        for (k, mode) in LiveMode::ALL.into_iter().enumerate() {
            if m.item(ui, &p, entries[k], true, Some(self.live_mode == mode)) {
                self.set_live_mode(mode);
            }
        }
    }

    /// Runs: the log's filter, the runs that need attention, the bridges
    /// to Mixing (Adjust mix, Mix selected airfoils), the log's views and
    /// its columns. In Mixing the filter, the Rows and Columns views and the
    /// columns are the list of the mixes', and what only the log has is not
    /// available.
    fn runs_menu(&mut self, ui: &mut Ui, p: &Palette) {
        let mixing = self.mode == crate::mixing::Mode::Mixing;
        let in_fitting = unless(!mixing, crate::i18n::s("menu-fitting-only"));
        let (columns_view, only_differences) = if mixing {
            (self.mix.grid.columns_view, self.mix.grid.only_differences)
        } else {
            (self.explorer.grid.columns_view, self.explorer.grid.only_differences)
        };
        let view = if self.explorer.chart && !mixing { 2 } else { usize::from(columns_view) };
        let [airfoils, searches] = [Folders::Airfoils, Folders::Searches].map(|folders| self.any_open(folders));
        let entries = [
            (crate::i18n::s(if mixing { "mixing-menu-filter" } else { "menu-filter-runs" }), "Ctrl+F"),
            (crate::i18n::s("menu-clear-filters"), ""),
            (crate::i18n::s("menu-invert-filter"), ""),
            (crate::i18n::s("menu-next-attention"), "F8"),
            (crate::i18n::s("menu-prev-attention"), "Shift+F8"),
            (crate::i18n::s("mixing-menu-adjust"), ""),
            (crate::i18n::s("mixing-menu-mix-selected"), ""),
            (crate::i18n::s("menu-rows"), "R"),
            (crate::i18n::s("menu-columns"), "P"),
            (crate::i18n::s("menu-chart"), "C"),
            (crate::i18n::s(if airfoils == Some(true) { "menu-close-all-airfoils" } else { "menu-open-all-airfoils" }), ""),
            (crate::i18n::s(if searches == Some(true) { "menu-close-all-searches" } else { "menu-open-all-searches" }), ""),
            (crate::i18n::s("menu-only-differences"), ""),
            (crate::i18n::s("menu-shown-columns"), ""),
        ];
        let m = MenuLayout::of(ui, &entries).with_submenus();
        if m.item_why(ui, p, entries[0], None) {
            self.set_explorer_visible(true);
            *(if mixing { &mut self.mix.grid.focus_filter } else { &mut self.explorer.grid.focus_filter }) = true;
        }
        let filters = if mixing { &mut self.mix.grid.filters } else { &mut self.explorer.grid.filters };
        let mut changed = false;
        if m.item_why(ui, p, entries[1], unless(filters.is_set(), crate::i18n::s("window-no-filter-set"))) {
            filters.clear();
            changed = true;
        }
        if m.item(ui, p, entries[2], true, Some(filters.invert)) {
            filters.invert = !filters.invert;
            changed = true;
        }
        if changed && !mixing {
            self.filters_changed();
        }
        menu_separator(ui);
        let attention = in_fitting.or(unless(self.has_attention(), crate::log::no_attention()));
        for (k, forward) in [(3, true), (4, false)] {
            if m.item_why(ui, p, entries[k], attention) {
                self.set_explorer_visible(true);
                self.next_attention(forward);
            }
        }
        menu_separator(ui);
        // The bridges to Mixing: the mix run shown or selected, adjusted;
        // the selected airfoils, mixed.
        let adjust = self.adjust_why_not();
        if m.item_why(ui, p, entries[5], adjust.as_deref()) {
            if let Some(number) = self.mix_run_target() {
                self.adjust_mix(number);
            }
        }
        let selected = self.mix_selected_why_not();
        if m.item_why(ui, p, entries[6], selected.as_deref()) {
            self.mix_selected_airfoils();
        }
        menu_separator(ui);
        for k in 0..3 {
            // The Chart is the runs' alone.
            if m.item_check(ui, p, entries[7 + k], in_fitting.filter(|_| k == 2), Some(view == k)) {
                self.set_explorer_visible(true);
                if mixing {
                    self.mix.grid.set_columns_view(&mut self.store, k == 1);
                } else {
                    self.set_log_view(k);
                }
            }
        }
        menu_separator(ui);
        // The folders, which the Chart does not list: all opened, or closed
        // where one is open.
        let folders = [(entries[10], Folders::Airfoils, airfoils, "menu-no-airfoil-with-runs"), (entries[11], Folders::Searches, searches, "menu-no-searches")];
        for (entry, folders, open, none) in folders {
            let why = in_fitting.or(unless(view != 2, crate::i18n::s("menu-rows-columns-only"))).or(unless(open.is_some(), crate::i18n::s(none)));
            if m.item_why(ui, p, entry, why) {
                self.set_explorer_visible(true);
                self.fold_all(folders, open == Some(false));
            }
        }
        menu_separator(ui);
        let columns = unless(view == 1, crate::i18n::s("menu-columns-only-differences"));
        if m.item_check(ui, p, entries[12], columns, Some(only_differences)) {
            if mixing {
                self.mix.grid.set_only_differences(&mut self.store, !only_differences);
            } else {
                self.set_only_differences(!only_differences);
            }
        }
        self.submenu(ui, p, &m, entries[13].0, None, Self::shown_columns_menu);
    }

    /// Runs > Shown columns, of the log or in Mixing of the list of the mixes.
    fn shown_columns_menu(&mut self, ui: &mut Ui) {
        if self.mode == crate::mixing::Mode::Mixing {
            self.mix.grid.shown_columns_menu(ui, &self.palette, &mut self.store);
        } else {
            self.explorer.grid.shown_columns_menu(ui, &self.palette, &mut self.store);
        }
    }

    /// View: the report, the panels and the trace.
    fn view_menu(&mut self, ui: &mut Ui, p: &Palette) {
        use crate::mixing::Mode;
        let entries = [
            (crate::i18n::s("menu-fit-report"), "Ctrl+R"),
            (crate::i18n::s("menu-sidebar"), "Ctrl+B"),
            (crate::i18n::s("menu-explorer"), "Ctrl+Shift+E"),
            (crate::i18n::s("menu-trace"), ""),
            (crate::i18n::s("menu-report-column"), ""),
            (Mode::Fitting.menu_item(), browsers_own("Ctrl+1")),
            (Mode::Mixing.menu_item(), browsers_own("Ctrl+2")),
        ];
        let m = MenuLayout::of(ui, &entries).with_submenus();
        // The modes, the one shown checked.
        for (k, mode) in Mode::ALL.into_iter().enumerate() {
            if m.item(ui, p, entries[5 + k], true, Some(self.mode == mode)) {
                self.set_mode(mode);
            }
        }
        menu_separator(ui);
        // The report is Fitting's: Mixing has none.
        if m.item_why(ui, p, entries[0], unless(self.mode == Mode::Fitting, crate::i18n::s("menu-fitting-only"))) {
            self.on_report();
        }
        menu_separator(ui);
        if m.item(ui, p, entries[1], true, Some(self.sidebar_visible)) {
            self.set_sidebar_visible(!self.sidebar_visible);
        }
        if m.item(ui, p, entries[2], true, Some(self.explorer_visible)) {
            self.set_explorer_visible(!self.explorer_visible);
        }
        self.submenu(ui, p, &m, entries[3].0, None, Self::trace_menu);
        // Where the window is too narrow for it, the choice is kept for a
        // wider window and the sheet's Report tab holds the report.
        let narrow = unless(self.regions.column_fits, crate::i18n::s("menu-window-too-narrow-report"));
        if m.item_check(ui, p, entries[4], narrow, Some(self.report_column)) {
            self.set_report_column(!self.report_column);
        }
    }

    /// A menu's entry `entry` that opens a submenu of `contents`, also by
    /// its access key; `why_not` disables it and says why.
    pub(crate) fn submenu(&mut self, ui: &mut Ui, p: &Palette, m: &MenuLayout, entry: &str, why_not: Option<&str>, contents: fn(&mut Self, &mut Ui)) {
        ui.add_enabled_ui(why_not.is_none(), |ui| {
            let id = ui.next_auto_id();
            if self.open_submenu == Some(id) {
                // Chosen by its access key: as if Enter were pressed on it.
                self.open_submenu = None;
                ui.memory_mut(|m| m.request_focus(id));
                ui.input_mut(|i| {
                    i.events.push(egui::Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE })
                });
            }
            // The entry draws itself as an item does; the button is the
            // submenu's way in.
            let button = egui::Button::new("").frame(false).min_size(egui::vec2(m.width, MenuLayout::ROW));
            let (button, _) = egui::containers::menu::SubMenuButton::from_button(button).ui(ui, |ui| contents(self, ui));
            button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, why_not.is_none(), access_key(entry).0));
            let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&button));
            m.paint(ui, p, button.rect, &button, (entry, ""), why_not.is_none(), None, open);
            Glyph::ChevronRight.paint(
                ui.painter(),
                egui::pos2(button.rect.left() + m.chevron_x, button.rect.center().y),
                size::GLYPH,
                if why_not.is_none() { p.pencil } else { p.disabled },
            );
            if let Some(why) = why_not {
                button.on_disabled_hover_text(why);
            } else if access_key_pressed(ui, entry) {
                self.open_submenu = Some(button.id);
                ui.ctx().request_repaint();
            }
        });
    }

    /// View > Trace: its two channels, each on or off.
    fn trace_menu(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let entries = [(crate::i18n::s("menu-trace-deviation"), ""), (crate::i18n::s("menu-trace-curvature"), "")];
        let m = MenuLayout::of(ui, &entries);
        let mixing = self.mode == crate::mixing::Mode::Mixing;
        for (k, channel) in crate::trace::Channel::ALL.into_iter().enumerate() {
            let on = self.trace.is_on(channel);
            // A mix has no data points, so no deviation.
            let why = unless(!mixing || channel == crate::trace::Channel::Curvature, crate::i18n::s("menu-fitting-only"));
            if m.item_check(ui, &p, entries[k], why, Some(on)) {
                self.trace.set(channel, !on);
                // A channel turned on is to be seen: a folded trace unfolds.
                if !on {
                    self.set_trace_folded(false);
                }
            }
        }
    }

    fn recent_menu(&mut self, ui: &mut Ui) {
        let p = self.palette.clone();
        let files = self.store.recent_files();
        // The first nine are numbered, the number their access key.
        let texts: Vec<String> = files
            .iter()
            .enumerate()
            .map(|(i, file)| {
                let name = std::path::Path::new(file).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let name = name.replace('&', "&&");
                if i < 9 {
                    format!("&{} {name}", i + 1)
                } else {
                    name
                }
            })
            .collect();
        let clear = crate::i18n::s("window-clear-recent");
        let mut entries: Vec<(&str, &str)> = texts.iter().map(|t| (t.as_str(), "")).collect();
        entries.push((clear, ""));
        if files.is_empty() {
            entries.insert(0, (crate::i18n::s("window-no-recent-files"), ""));
        }
        let m = MenuLayout::of(ui, &entries);
        if files.is_empty() {
            m.item_why(ui, &p, entries[0], Some(crate::i18n::s("menu-recent-files-hint")));
            return;
        }
        for (k, file) in files.iter().enumerate() {
            if m.item_tip(ui, &p, entries[k], &crate::store::shown_path(file)) {
                self.open_path(std::path::Path::new(file));
            }
        }
        menu_separator(ui);
        if m.item(ui, &p, (clear, ""), true, None) {
            self.store.set_recent_files(&[]);
        }
    }

    fn title(&self) -> String {
        match &self.projects.file {
            None => spline_airfoil_designer::APP_NAME.to_string(),
            Some(_) => format!("{}{} - {}", self.projects.name(), if self.projects.modified { "*" } else { "" }, spline_airfoil_designer::APP_NAME),
        }
    }

}

/// The plot and view choices kept between sessions: the plot toggles and
/// their settings, the live preview, the convergence axes and the runs
/// plot's columns.
#[derive(Debug, Clone, PartialEq)]
struct Display {
    curve: bool,
    curve_density: usize,
    polygon: bool,
    knots: bool,
    extrema: bool,
    comb: bool,
    comb_quantity: usize,
    comb_linear: bool,
    comb_auto: bool,
    comb_height: f64,
    comb_density: usize,
    deviation: bool,
    deviation_auto: bool,
    deviation_scale: f64,
    trace_deviation: bool,
    trace_curvature: bool,
    trace_last: bool,
    trace_data_curvature: bool,
    mix_sources: bool,
    live: usize,
    loss_x: usize,
    loss_log: usize,
    runs_x: &'static str,
    runs_y: &'static str,
}

// The reasons and tips below in English, as the tests name them; the
// functions after them say them in the active language.

/// Why a menu item is not available while a fit runs ([`busy`]).
#[cfg(test)]
pub(crate) const BUSY: &str = "Cancel the fit first (Esc)";
/// Why Restore default settings is not available where it has nothing to do.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const AT_DEFAULTS: &str = "These fields hold the default settings";
/// What Restore default settings does ([`restore_defaults_tip`]).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const RESTORE_DEFAULTS_TIP: &str = "Set every fit setting to its default (Ctrl+Z takes it back)";
/// Why an item on the project is not, without one ([`no_project`]).
#[cfg(test)]
pub(crate) const NO_PROJECT: &str = "No project yet: open an airfoil first (Ctrl+O)";

/// Why a menu item is not available while a fit runs.
pub(crate) fn busy() -> &'static str {
    crate::i18n::s("window-busy")
}

/// What Restore default settings does.
pub(crate) fn restore_defaults_tip() -> &'static str {
    crate::i18n::s("window-restore-defaults-tip")
}

/// Why an item on the project is not, without one.
pub(crate) fn no_project() -> &'static str {
    crate::i18n::s("window-no-project")
}

/// Why an item on folders and files is not, in a browser that cannot.
pub(crate) fn no_files() -> &'static str {
    crate::i18n::s("window-no-files")
}

/// `why` unless `ok`: a menu item's reason for not being available.
fn unless(ok: bool, why: &str) -> Option<&str> {
    (!ok).then_some(why)
}

/// The style of a menu: the level-1 surface (sheet, a rule outline, 4
/// corners, the theme's level-1 shadow), 4 above and below its items.
pub(crate) fn menu_items_style(p: &Palette) -> egui::style::StyleModifier {
    let (sheet, rule, raised, selected) = (p.sheet, p.rule, p.raised, p.selected);
    egui::style::StyleModifier::new(move |style| {
        egui::containers::menu::menu_style(style);
        // An item's text centred in the control height.
        style.spacing.button_padding = egui::vec2(size::MENU_TEXT_X, (size::CONTROL_HEIGHT - typeface::BASE_LINE) / 2.0);
        style.spacing.item_spacing.y = 0.0;
        style.spacing.menu_margin = egui::Margin::symmetric(0, size::MENU_MARGIN);
        style.visuals.window_fill = sheet;
        style.visuals.window_stroke = egui::Stroke::new(1.0, rule);
        style.visuals.menu_corner_radius = egui::CornerRadius::same(size::MENU_RADIUS);
        style.visuals.widgets.hovered.weak_bg_fill = raised;
        style.visuals.widgets.active.weak_bg_fill = selected;
        style.visuals.widgets.open.weak_bg_fill = raised;
    })
}

/// The columns of a menu (Logbook 8.8): a check column of 16 at the left,
/// the text after it, the shortcuts right-aligned at one shared edge at
/// least 32 from the longest text, in pencil; a submenu's chevron at the
/// right. Items are 26 tall.
pub(crate) struct MenuLayout {
    width: f32,
    /// The widest text.
    text: f32,
    shortcut_right: f32,
    chevron_x: f32,
}

impl MenuLayout {
    const PAD_LEFT: f32 = size::MENU_PAD_LEFT;
    const CHECK_COLUMN: f32 = size::MENU_CHECK_COLUMN;
    const TEXT_X: f32 = size::MENU_TEXT_X;
    const PAD_RIGHT: f32 = size::MENU_PAD_RIGHT;
    /// The shortcut column stands this far from the longest text at least.
    const SHORTCUT_GAP: f32 = size::MENU_SHORTCUT_GAP;
    pub(crate) const ROW: f32 = size::CONTROL_HEIGHT;

    pub(crate) fn of(ui: &Ui, entries: &[(&str, &str)]) -> Self {
        let font = egui::FontId::proportional(typeface::BASE);
        let width = |t: &str| crate::fonts::layout_width(ui, &access_key(t).0, &font);
        let text = entries.iter().map(|(t, _)| width(t)).fold(0.0, f32::max);
        let shortcut = entries.iter().map(|(_, s)| crate::fonts::layout_width(ui, &crate::i18n::shortcut(s), &font)).fold(0.0, f32::max);
        let shortcuts = if shortcut > 0.0 { Self::SHORTCUT_GAP + shortcut } else { 0.0 };
        let width = (Self::TEXT_X + text + shortcuts + Self::PAD_RIGHT).ceil();
        MenuLayout { width, text, shortcut_right: width - Self::PAD_RIGHT, chevron_x: width - Self::PAD_RIGHT - size::GLYPH / 2.0 }
    }

    /// Room for a submenu's chevron at the right, in the shortcut column
    /// (an entry that opens a submenu has no shortcut).
    pub(crate) fn with_submenus(mut self) -> Self {
        self.width = self.width.max((Self::TEXT_X + self.text + size::LABEL_GAP + size::GLYPH + Self::PAD_RIGHT).ceil());
        self.shortcut_right = self.width - Self::PAD_RIGHT;
        self.chevron_x = self.shortcut_right - size::GLYPH / 2.0;
        self
    }

    /// A row that names the items under it, in pencil.
    pub(crate) fn heading(&self, ui: &mut Ui, p: &Palette, text: &str) {
        let (rect, response) = ui.allocate_exact_size(egui::vec2(self.width, Self::ROW), egui::Sense::hover());
        let at = egui::pos2(rect.left() + Self::TEXT_X, rect.center().y);
        ui.painter().text(at, egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(typeface::BASE), p.pencil);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    }

    /// An item (checked or not when `check` is given), available or not;
    /// true when chosen, which closes the menu.
    pub(crate) fn item(&self, ui: &mut Ui, p: &Palette, entry: (&str, &str), enabled: bool, check: Option<bool>) -> bool {
        self.show(ui, p, entry, if enabled { None } else { Some("") }, check, None)
    }

    /// An item that says in its tooltip why it is not available.
    pub(crate) fn item_why(&self, ui: &mut Ui, p: &Palette, entry: (&str, &str), why_not: Option<&str>) -> bool {
        self.show(ui, p, entry, why_not, None, None)
    }

    /// A checked or unchecked item that says why it is not available.
    pub(crate) fn item_check(&self, ui: &mut Ui, p: &Palette, entry: (&str, &str), why_not: Option<&str>, check: Option<bool>) -> bool {
        self.show(ui, p, entry, why_not, check, None)
    }

    /// An item with a tooltip.
    pub(crate) fn item_tip(&self, ui: &mut Ui, p: &Palette, entry: (&str, &str), tip: &str) -> bool {
        self.show(ui, p, entry, None, None, Some(tip))
    }

    fn show(&self, ui: &mut Ui, p: &Palette, entry: (&str, &str), why_not: Option<&str>, check: Option<bool>, tip: Option<&str>) -> bool {
        let enabled = why_not.is_none();
        let width = self.width;
        let (rect, response) = ui.allocate_exact_size(egui::vec2(width, Self::ROW), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
        self.paint(ui, p, rect, &response, entry, enabled, check, false);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, access_key(entry.0).0));
        let clicked = enabled && (response.clicked() || access_key_pressed(ui, entry.0));
        match (why_not, tip) {
            (Some(why), _) if !why.is_empty() => {
                response.on_hover_text(why);
            }
            (None, Some(tip)) => {
                response.on_hover_text(tip);
            }
            _ => {}
        }
        if clicked {
            ui.close();
        }
        clicked
    }

    /// Paints an item: raised under the pointer or with the keys (and open,
    /// a submenu's), the selected fill pressed; the check, the text with
    /// its access key, the shortcut in pencil; all in disabled grey when
    /// not available.
    #[allow(clippy::too_many_arguments)]
    fn paint(&self, ui: &Ui, p: &Palette, rect: egui::Rect, response: &egui::Response, (text, shortcut): (&str, &str), enabled: bool, check: Option<bool>, open: bool) {
        if enabled {
            let fill = if response.is_pointer_button_down_on() {
                Some(p.selected)
            } else if response.hovered() || response.has_focus() || open {
                Some(p.raised)
            } else {
                None
            };
            if let Some(fill) = fill {
                ui.painter().rect_filled(rect, 0.0, fill);
            }
        }
        let (ink, pencil) = if enabled { (p.ink, p.pencil) } else { (p.disabled, p.disabled) };
        if check == Some(true) {
            let at = egui::pos2(rect.left() + Self::PAD_LEFT + Self::CHECK_COLUMN / 2.0, rect.center().y + 0.5);
            Glyph::Check.paint(ui.painter(), at, size::CHECK_BOX, ink);
        }
        paint_access_text(ui, egui::pos2(rect.left() + Self::TEXT_X, rect.center().y), text, ink);
        if !shortcut.is_empty() {
            let font = egui::FontId::proportional(typeface::BASE);
            let at = egui::pos2(rect.left() + self.shortcut_right, rect.center().y);
            // In the active language's key names ("Strg+O").
            ui.painter().text(at, egui::Align2::RIGHT_CENTER, crate::i18n::shortcut(shortcut), font, pencil);
        }
    }
}

/// A menu text with its access key marked by `&` ("E&xit"; "&&" is an
/// ampersand): the text without the marks, and the access key with its
/// index among the text's characters.
fn access_key(text: &str) -> (String, Option<(usize, char)>) {
    let mut plain = String::new();
    let mut key = None;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '&' {
            plain.push(c);
            continue;
        }
        match chars.next() {
            Some('&') => plain.push('&'),
            Some(k) => {
                key = key.or(Some((plain.chars().count(), k)));
                plain.push(k);
            }
            None => {}
        }
    }
    (plain, key)
}

/// The key that presses an entry's access key.
fn access_key_code(text: &str) -> Option<Key> {
    access_key(text).1.and_then(|(_, c)| Key::from_name(&c.to_uppercase().to_string()))
}

/// Underlines the access key of a menu text laid out from `left_center`,
/// 1 px below the baseline as Qt draws it (always, in this window's style).
fn underline_access_key(ui: &Ui, left_center: egui::Pos2, text: &str, color: egui::Color32) {
    let (plain, Some((index, _))) = access_key(text) else { return };
    let galley = ui.painter().layout_no_wrap(plain, egui::FontId::proportional(typeface::BASE), color);
    let Some(row) = galley.rows.first() else { return };
    let Some(glyph) = row.glyphs.get(index) else { return };
    let top = left_center.y - galley.size().y / 2.0;
    let baseline = (top + row.pos.y + glyph.pos.y).round();
    let left = (left_center.x + row.pos.x + glyph.pos.x).round();
    let line = egui::Rect::from_min_size(egui::pos2(left, baseline + 1.0), egui::vec2(glyph.advance_width.round(), 1.0));
    ui.painter().rect_filled(line, 0.0, color);
}

/// Paints a menu text from `left_center`, its access key underlined.
fn paint_access_text(ui: &Ui, left_center: egui::Pos2, text: &str, color: egui::Color32) {
    let font = egui::FontId::proportional(typeface::BASE);
    ui.painter().text(left_center, egui::Align2::LEFT_CENTER, access_key(text).0, font, color);
    underline_access_key(ui, left_center, text, color);
}

/// A menu button (or submenu or entry button) showing `text` without its
/// marks: the access key's underline goes on top, the label to assistive
/// technology.
fn underline_button(ui: &Ui, response: &egui::Response, text: &str, centered: bool) {
    let plain = access_key(text).0;
    let color = if ui.is_enabled() { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
    let width = ui.painter().layout_no_wrap(plain.clone(), egui::FontId::proportional(typeface::BASE), color).size().x;
    let rect = response.rect;
    let left = if centered { rect.center().x - width / 2.0 } else { rect.left() + ui.spacing().button_padding.x };
    underline_access_key(ui, egui::pos2(left, rect.center().y), text, color);
}

/// Whether the access key of an entry of the open menu was pressed alone;
/// the key press is used up. With Alt it is a menu's of the bar, which
/// opens in place of this one (`menu_bar`).
fn access_key_pressed(ui: &Ui, text: &str) -> bool {
    let Some(key) = access_key_code(text) else { return false };
    ui.input_mut(|i| pressed_without_alt(i, Modifiers::NONE, key))
}

/// Whether `key` was pressed with `modifiers` and without Alt; the presses
/// are used up, one with Alt is left (Alt and a letter is the menu bar's).
/// Alt is the press's own: a key event carries the modifiers held as it
/// went down, on the desktop and in the browser, where the frame's
/// (`InputState::modifiers`) are those after its last change, without Alt
/// where Alt was let go in the frame of the press. `consume_key` alone
/// would take a press with Alt too, as it lets an extra Alt pass.
fn pressed_without_alt(i: &mut egui::InputState, modifiers: Modifiers, key: Key) -> bool {
    let before = i.events.len();
    i.events.retain(|event| !matches!(event, egui::Event::Key { key: k, pressed: true, modifiers: held, .. } if *k == key && !held.alt && held.matches_logically(modifiers)));
    i.events.len() != before
}

/// A menu of the menu bar: its title (the access key marked) as wide as Qt
/// makes it; the title and the title's response.
fn bar_menu<'t>(ui: &mut Ui, title: &'t str, content: impl FnOnce(&mut Ui)) -> (&'t str, egui::Response) {
    let font = egui::FontId::proportional(typeface::BASE);
    let plain = access_key(title).0;
    let width = crate::fonts::layout_width(ui, &plain, &font) + 2.0 * ui.spacing().button_padding.x;
    let button = egui::Button::new(plain).min_size(egui::vec2(width, 0.0));
    let (response, _) = egui::containers::menu::MenuButton::from_button(button).ui(ui, content);
    underline_button(ui, &response, title, true);
    (title, response)
}

/// A menu separator: a 1-point rule across the menu, 4 above and below.
pub(crate) fn menu_separator(ui: &mut Ui) {
    ui.add(egui::Separator::default().spacing(size::MENU_SEPARATOR).grow(0.0));
}

impl eframe::App for App {
    /// The browser's wheel events as the desktop's, before anything reads them.
    /// The app itself, for the page's code that reaches it between frames
    /// (crate::web::follow_job_while_hidden).
    #[cfg(target_arch = "wasm32")]
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }

    #[cfg(target_arch = "wasm32")]
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        widgets::wheel_as_desktop(&mut raw_input.events);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let _frame_span = crate::perf::span("frame");
        let ctx = ui.ctx().clone();
        // Behind a dialog (a window of its own) the main window takes no input.
        if self.modal_open() && !ctx.embed_viewports() {
            crate::motion::cancel_scroll(&ctx);
            ctx.input_mut(|i| {
                i.pointer = Default::default();
                i.events.clear();
                i.keys_down.clear();
                i.smooth_scroll_delta = egui::Vec2::ZERO;
            });
        }
        self.apply_theme(ui);
        self.run_after_dialog(&ctx);
        // The log's rows as the project, the filters and the folders are
        // now, before a key or an item of the menus acts on the selection:
        // a row the log no longer lists has left it (`keep_listed`). The
        // sheet would make them anew later in this frame anyway.
        if self.mode == crate::mixing::Mode::Fitting {
            drop(self.table());
        }
        // A dialog is modal: the window behind it takes no shortcut and no
        // dropped file. (Where the dialog is a window of its own the main
        // window has no input at all, above; inside the main window, as in
        // the browser, its keys and drops would still arrive here: Ctrl+Enter
        // would fit behind a project being opened, a file dropped behind
        // "Remove airfoil?" would be the one removed.)
        let live = !self.modal_open();
        if live {
            self.shortcuts(&ctx);
        }
        #[cfg(target_arch = "wasm32")]
        let arrived = crate::web::take();
        #[cfg(target_arch = "wasm32")]
        let files = arrived.iter().any(|item| matches!(item, crate::web::Incoming::File { .. } | crate::web::Incoming::Files { .. }));
        #[cfg(not(target_arch = "wasm32"))]
        let files = false;
        // Files dropped, or handed over by the browser, may open another
        // project, and the window's close leaves this one: a field being
        // typed in takes its text first, as for a key.
        let dropped = live && ctx.input(|i| !i.raw.dropped_files.is_empty());
        if live && (dropped || files || ctx.input(|i| i.viewport().close_requested())) {
            widgets::give_up_keys(&ctx);
        }
        widgets::click_takes_keys(&ctx);
        let title = self.title();
        if self.title_set.as_ref() != Some(&title) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title_set = Some(title);
        }
        // A mix let go with its project takes what was typed into the
        // number fields and not taken with it, its weight fields' and the
        // others': the next project's mix of an airfoil of the same key
        // finds none of it.
        if std::mem::take(&mut self.mix.forget_typed) {
            widgets::forget_edits(&ctx);
        }

        let p = self.palette.clone();
        let menu = egui::Panel::top("menu").exact_size(size::MENU_BAR_HEIGHT).frame(egui::Frame::new().fill(p.frame)).show(ui, |ui| {
            ui.spacing_mut().interact_size.y = size::MENU_BAR_HEIGHT - 1.0;
            self.menu_bar(ui)
        });
        let r = menu.response.rect;
        ui.painter().hline(r.x_range(), r.bottom() - 0.5, egui::Stroke::new(1.0, p.rule));
        self.status_bar(ui);
        let mixing = self.mode == crate::mixing::Mode::Mixing;
        if mixing {
            self.begin_mix_frame();
        }
        let sidebar = crate::perf::span("sidebar");
        match (self.sidebar_visible, mixing) {
            (true, false) => self.sidebar(ui),
            (true, true) => self.mix_column(ui),
            (false, _) => self.sidebar_rail(ui),
        }
        drop(sidebar);
        if mixing {
            self.mix_body(ui);
        } else {
            self.body(ui);
        }
        self.drop_overlay(&ctx);
        if mixing {
            self.mix_column_popup(&ctx);
        } else {
            self.column_popup(&ctx);
        }
        self.paint_scrim(&ctx);
        let had_modal = self.modal_open();
        self.show_dialogs(&ctx);
        // A dialog window that closes hands the keys back to the main
        // window (Windows would activate whatever window is next).
        if had_modal && !self.modal_open() && !ctx.embed_viewports() {
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
        }

        // Whether Esc in the next frame is a text field's (egui takes the
        // focus away for Esc before the window reads its keys).
        self.text_had_keys = ctx.text_edit_focused();
        let settle = crate::perf::span("settle+store");
        self.settle_settings();
        self.save_settings();
        self.save_display();
        drop(settle);
        // What a key or a button asked for, now that the column's fields
        // have taken what was typed into them (the frame drawn next, at
        // once, shows the column hidden or the other mode).
        if std::mem::take(&mut self.column_toggle_requested) {
            self.set_sidebar_visible(!self.sidebar_visible);
            ctx.request_repaint();
        }
        if let Some(mode) = self.mode_requested.take() {
            self.set_mode(mode);
            ctx.request_repaint();
        }
        if let Some(command) = self.command_requested.take() {
            command.run(self, &ctx);
            ctx.request_repaint();
        }
        // The fits asked for, now that the fields have taken what was typed
        // into them. None starts where Enter was a field's that cannot read
        // its text, nor while a number field of the window's panels (the
        // settings column, in Mixing the mix column) keeps such a text: it
        // stays there, with its reason, and a notice's Fit again loads no
        // settings either, so it does all it says or nothing.
        let held = widgets::refused(&ctx) || widgets::holds_unreadable(&ctx, egui::LayerId::background());
        let (fit, airfoils, again) = (std::mem::take(&mut self.fit_requested), self.fit_airfoils_requested.take(), self.fit_again_requested.take());
        if !held {
            if let Some(row) = again {
                self.load_settings(row);
                if !self.fitting() {
                    self.on_fit();
                }
            } else if fit {
                self.on_fit();
            }
            if let Some(selected) = airfoils {
                self.fit_airfoils(selected);
            }
        }
        if dropped {
            self.dropped_files(&ctx);
            ctx.request_repaint();
        }
        #[cfg(target_arch = "wasm32")]
        for item in arrived {
            // Files that arrive while a dialog is open (picked before it
            // opened: the browser reads them in its own time) wait until it
            // closes, as one being read or written, or a question, is not
            // to be replaced by them; so does the question about a file
            // changed since it was read.
            use crate::web::Incoming;
            let changed = matches!(item, Incoming::ProjectSave { answer: crate::actions::SaveAnswer::Changed(_), .. });
            if self.modal_open() && (changed || matches!(item, Incoming::File { .. } | Incoming::Files { .. })) {
                crate::web::put_back(item);
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                continue;
            }
            self.incoming(item);
            ctx.request_repaint();
        }
        let now = Instant::now();
        let current = self.settings.values();
        self.history.tick(now, &current);
        if let Some(left) = self.history.time_left(now) {
            ctx.request_repaint_after(left);
        }
        if self.fitting() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        crate::leaving::set(self.leaving_loses_work() || self.weight_typed(&ctx));
        if std::mem::take(&mut self.close_when_drawn) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if std::mem::take(&mut self.close_now) {
            self.close_window(&ctx);
        } else if !main_hidden(&ctx) {
            self.answer_close(&ctx, false);
        }
    }

    /// Every frame before `ui`, and also while the main window is
    /// minimized or covered, when eframe draws nothing and calls this
    /// alone: the running job is followed (a sweep, or the fits of several
    /// airfoils, goes on to its next fit), the update check is taken in,
    /// and a close of the
    /// hidden window is answered.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let _logic = crate::perf::span("logic");
        self.tick_job(ctx);
        self.tick_measuring(ctx);
        #[cfg(not(target_arch = "wasm32"))]
        self.tick_updates();
        #[cfg(not(target_arch = "wasm32"))]
        self.tick_export(ctx);
        if self.fitting() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        if main_hidden(ctx) {
            #[cfg(windows)]
            self.wheel.lock().unwrap().stop();
            self.answer_close(ctx, true);
        }
        // Also while the window is hidden, when `ui` is not called: a sweep
        // that goes on there adds runs to save.
        crate::leaving::set(self.leaving_loses_work() || self.weight_typed(ctx));
    }
}

impl App {
    /// Follows the measuring of what the project's runs lack
    /// ([`crate::measuring`]): what it measured goes into the project's
    /// runs, which the log then shows. It does not make the project
    /// unsaved.
    pub(crate) fn tick_measuring(&mut self, ctx: &egui::Context) {
        let Some(measuring) = self.measuring.as_mut() else { return };
        let measured = measuring.poll();
        let finished = measuring.finished();
        if !measured.is_empty() {
            let projects = &mut self.projects;
            if let Some(file) = projects.file.as_mut() {
                // The deleted runs too, so that restored they have it.
                let aside = projects.deleted.iter_mut().flat_map(crate::explorer::Deleted::runs_mut);
                // The log is made again only for what it shows: a shape is
                // not among its columns, and a run that took only its shape
                // keeps its row's cells.
                let mut moved = Vec::new();
                if measuring.adopt(measured, &mut file.runs, aside, &mut moved).curvature {
                    projects.touch();
                }
                self.explorer.row_cells.borrow_mut().moved(&moved);
            }
        }
        if finished {
            self.measuring = None;
        } else if cfg!(target_arch = "wasm32") || !measuring.begun() {
            // It measures a share of each frame, or waits for frames to
            // begin.
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    /// Starts measuring what the open project's runs lack, in place of
    /// any measuring of a project before.
    pub(crate) fn start_measuring(&mut self) {
        self.measuring = self.projects.file.as_ref().and_then(crate::measuring::Measuring::start);
    }
}

impl App {
    /// Does `then` once the modal dialog that answered is gone: on the
    /// desktop, after the pass in which its window is no longer drawn (and
    /// so destroyed); in the browser, where the dialog is drawn inside the
    /// window and a picker must follow the click, at once.
    pub fn after_dialog(&mut self, then: impl FnOnce(&mut App) + 'static) {
        if cfg!(target_arch = "wasm32") {
            then(self);
        } else {
            self.after_dialog = Some((2, Box::new(then)));
        }
    }

    fn run_after_dialog(&mut self, ctx: &egui::Context) {
        let Some((passes, then)) = self.after_dialog.take() else { return };
        if passes > 0 {
            self.after_dialog = Some((passes - 1, then));
            ctx.request_repaint();
        } else {
            then(self);
        }
    }
}

/// Whether the main window is minimized or covered (eframe then draws it
/// not at all; with a dialog window shown it still runs `ui`).
fn main_hidden(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().visible() == Some(false))
}

impl App {
    /// The main window was told to close (its title bar's X, the taskbar's
    /// Close window, Alt+F4). Behind a modal dialog the dialog answers
    /// first: the window stays and the dialog comes to the front, so what
    /// it is doing (a project being read or saved, a question) is neither
    /// dropped nor replaced. Otherwise unsaved changes are asked about,
    /// unless a close the user accepted stands ([`Self::confirm_close`]). A
    /// window minimized or covered is shown again (`shown_again`) for the
    /// dialog or the question, and for a field that holds a number typed,
    /// which takes it as it is drawn; then the window is told to close
    /// again. (Drawn, the fields have taken what was typed by now.)
    fn answer_close(&mut self, ctx: &egui::Context, shown_again: bool) {
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        let stays = if self.modal_open() {
            crate::dialogs::raise_modal(ctx);
            // A close accepted before the dialog opened is not this one: it
            // is dropped, unless the window still waits to make it once the
            // runs are exported.
            #[cfg(not(target_arch = "wasm32"))]
            let waits = self.close_after_export;
            #[cfg(target_arch = "wasm32")]
            let waits = false;
            if !waits {
                self.close_accepted = None;
            }
            true
        } else if shown_again && widgets::number_typed(ctx) {
            widgets::give_up_keys(ctx);
            self.close_when_drawn = true;
            true
        } else {
            !self.confirm_close()
        };
        if stays {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if shown_again {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            ctx.request_repaint();
        }
    }
}
