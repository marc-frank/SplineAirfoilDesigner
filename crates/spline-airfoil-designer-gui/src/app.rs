//! The main window: menus, layout, status bar and the frame loop.

use std::borrow::Cow;

use web_time::Instant;

use eframe::egui::{self, Align, Key, KeyboardShortcut, Layout, Modifiers, RichText, Ui};
use spline_airfoil_designer::geometry::AirfoilData;
use spline_airfoil_designer::models::FitResult;

use crate::align::Scope;
use crate::dialogs::Dialog;
use crate::report::ReportPanel;
use crate::runs::Filters;
use crate::explorer::{ExplorerState, Folders, Projects};
use crate::fitting::Running;
use crate::grid::{Grid, GridAct, RowKey};
use crate::history::History;
use crate::i18n::s;
use crate::job::LiveMode;
use crate::menu::{self, pressed_without_alt, Menu};
use crate::mixing::Mode;
use crate::plots::{ComparisonPlot, LossPlot, MainPlot};
use crate::settings::{Settings, Values};
use crate::store::Store;
use crate::theme::{self, size, typeface, Palette, ThemeMode};
use crate::trace::Channel;
use crate::widgets;

mod commands;
mod shown;
pub(crate) use commands::Command;
pub(crate) use shown::Show;

/// The browser version (packaging/web): no Exit.
const WEB: bool = cfg!(target_arch = "wasm32");

/// File > Save splines of the selected runs.
#[cfg(test)]
pub(crate) const SAVE_SPLINES: &str = "Save splines of the selected runs...";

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

/// What the drop overlay says of the files dragged over the window
/// ([`App::drop_overlay`]).
pub struct DropSaid {
    /// The files it is said of, and whether a fit ran.
    files: Vec<egui::HoveredFile>,
    fitting: bool,
    pub line: String,
    /// The drop would open something.
    opens: bool,
}

/// Ctrl+V as the window sees it. The toolkit takes the key's press and
/// tells the window of the text it pastes; with no text on the clipboard,
/// as where files were copied, it tells of none. V's release it always
/// tells: one before which the window was told of neither a press nor a
/// text is such a paste.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct PasteKeys {
    /// Ctrl was held since V was last let go of.
    ctrl: bool,
    /// The window was told of a press of V, or of the text pasted.
    told: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl PasteKeys {
    /// Whether this frame ends a Ctrl+V the window was not told of. A
    /// window without the keys forgets what it saw.
    fn untold(&mut self, i: &egui::InputState) -> bool {
        if !i.focused {
            *self = Self::default();
            return false;
        }
        self.ctrl |= i.modifiers.command;
        let mut untold = false;
        for event in &i.events {
            match event {
                egui::Event::Paste(_) | egui::Event::Key { key: Key::V, pressed: true, .. } => self.told = true,
                egui::Event::Key { key: Key::V, pressed: false, modifiers, .. } => {
                    untold |= !self.told && (self.ctrl || modifiers.command);
                    *self = Self { ctrl: i.modifiers.command, told: false };
                }
                _ => {}
            }
        }
        untold
    }
}

/// Z's zoom to a worst point (`App::zoom_to_worst`).
#[derive(Clone, Copy)]
pub struct WorstZoom {
    /// The run whose worst point it is of; none for a fit the project did
    /// not keep.
    pub run: Option<u32>,
    /// The views of the profile and the trace before the first Z, which the
    /// next Z on that run puts back.
    pub profile: Option<egui_plot::PlotBounds>,
    pub trace: (f64, f64),
}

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
    /// The cut the next fit makes, as made last ([`App::next_cut`]).
    pub(crate) next_cut: std::cell::RefCell<Option<std::rc::Rc<crate::sidebar::NextCut>>>,
    /// The fits and the combinations left out of the last sweep counted,
    /// for the settings it is of ([`App::plan_line`]).
    pub(crate) sweep_counted: std::cell::RefCell<Option<(Settings, (usize, usize))>>,
    /// The rows of the settings column as last drawn: each label and its
    /// parts of the grid (the tests find the fields by them).
    pub settings_rows: Vec<(String, crate::theme::GridRow)>,
    /// The airfoil on screen: the project's `current` one, cut and placed
    /// for what the sheet shows ([`App::airfoil`], written with it in
    /// [`shown`]).
    airfoil: Option<AirfoilData>,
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
    /// Z zoomed the profile and the trace to a worst point (`App::zoomed_to_worst`
    /// reads it).
    pub worst_zoom: Option<WorstZoom>,
    /// The runs compared with the shown one (crate::compare).
    pub comparing: crate::compare::Comparing,
    /// What the runs chart's sweep was drawn from ([`App::sweep_chart_key`]).
    pub sweep_key: Option<String>,
    /// The last sweep as it ended, for the settings it ran with
    /// ([`App::sweep_chart`]).
    pub kept_sweep: Option<(String, crate::fitting::SweepChart)>,
    /// The probe the profile, the trace and the Points table share.
    pub probe: crate::trace::Probe,
    /// The convergence chart: the history of what the sheet shows, or of
    /// the job that runs ([`App::loss`], written with it in [`shown`]).
    loss: LossPlot,
    pub comparison: ComparisonPlot,
    pub projects: Projects,
    pub explorer: ExplorerState,
    pub explorer_visible: bool,
    pub sidebar_visible: bool,
    /// Fitting or Mixing (View > Fitting, View > Mixing; the left column's
    /// tabs); kept between sessions.
    pub mode: crate::mixing::Mode,
    /// The mix of the session (crate::mixing).
    pub mix: crate::mix::Mix,
    /// What the Mixing view shows of it.
    pub mix_view: crate::mixing::MixView,
    /// Where the left column was on the last frame, in either mode; nowhere
    /// while it is hidden.
    pub sidebar_rect: egui::Rect,
    /// The left column's width as the user dragged it.
    pub sidebar_width: Option<f32>,
    /// Where the regions of the body were on the last frame.
    pub regions: crate::sheet::Regions,
    /// What a drop of the files dragged over the window would do, as the
    /// drop overlay last said it (none while nothing is dragged).
    pub drop_said: Option<DropSaid>,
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
    /// What the window saw of Ctrl+V since V was last let go of.
    #[cfg(not(target_arch = "wasm32"))]
    paste_keys: PasteKeys,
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
        let mix_view = crate::mixing::MixView::new(crate::grid::Grid::kept(&crate::mix_list::MIXES, &store));
        let (explorer_visible, sidebar_visible) = (store.bool("panels/explorer", true), store.bool("panels/sidebar", true));
        let mode = crate::mixing::Mode::from_value(&store.string("panels/mode", "fitting"));
        let (report_width, log_height) = (store.size("panels/report_width"), store.size("panels/log_height"));
        let sidebar_width = store.size("panels/sidebar_width");
        let report_column = store.bool("panels/report", true);
        let report_tab = store.int("report/tab", 0).clamp(0, 1) as usize;
        let point_kind = store.int("report/points", 0).clamp(0, 1) as usize;
        let sheet_folded = store.bool("panels/sheet_folded", false);
        let (trace_height, trace_folded) = (store.size("panels/trace_height"), store.bool("panels/trace_folded", false));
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
            next_cut: Default::default(),
            sweep_counted: Default::default(),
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
            mix: Default::default(),
            mix_view,
            sidebar_rect: egui::Rect::NOTHING,
            sidebar_width,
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
            menu_by_key: None,
            text_had_keys: false,
            fit_requested: false,
            fit_airfoils_requested: None,
            fit_again_requested: None,
            command_requested: None,
            close_when_drawn: false,
            column_toggle_requested: false,
            #[cfg(not(target_arch = "wasm32"))]
            paste_keys: PasteKeys::default(),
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
            comb_quantity: m.comb.quantity.order(),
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
            mix_sources: self.mix_view.plot.show_compared,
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
        m.comb.quantity = crate::overlays::Quantity::of_order(s.int("display/comb_quantity", d.comb_quantity as i64));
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
        self.mix_view.plot.show_compared = s.bool("display/mix_sources", d.mix_sources);
        self.live_mode = LiveMode::ALL[s.int("display/live", d.live as i64).clamp(0, 2) as usize];
        let column = |name: String, default: usize| crate::runs::COLUMNS.iter().position(|c| c.name == name).unwrap_or(default);
        self.explorer.x_axis = crate::runs::XAxis::named(&s.string("display/runs_x", d.runs_x)).unwrap_or(self.explorer.x_axis);
        self.explorer.y_column = column(s.string("display/runs_y", d.runs_y), self.explorer.y_column);
        let loss_x = s.int("display/loss_x", d.loss_x as i64).clamp(0, 1) as usize;
        let loss_log = s.int("display/loss_log", d.loss_log as i64).clamp(0, 3) as usize;
        self.set_loss_axes(loss_x, loss_log);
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

    /// A line of the message log for each trouble with the settings kept:
    /// they could not be read or written, or were damaged.
    fn say_settings_troubles(&mut self) {
        use crate::store::Trouble;
        for trouble in self.store.take_troubles() {
            let (id, args) = match trouble {
                Trouble::NotRead(e) => ("actions-settings-not-read", ("reason", crate::i18n::clause(&spline_airfoil_designer::said::io_error(e).0).into())),
                Trouble::NotWritten(why) => ("actions-settings-not-written", ("reason", crate::i18n::clause(&why).into())),
                Trouble::PutAside(name) => ("actions-settings-put-aside", ("name", name.into())),
            };
            self.log_error(crate::i18n::tf(id, &[args]));
        }
    }

    /// Writes the display choices that changed, in one write of the settings
    /// file.
    fn save_display(&mut self) {
        let d = self.display();
        let Some(was) = self.saved_display.replace(d.clone()).filter(|was| *was != d) else { return };
        self.store.set_many(|s| {
            for ((key, value), (_, was)) in d.kept().into_iter().zip(was.kept()) {
                if value != was {
                    s.set_value(key, value);
                }
            }
        });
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
        if self.palette != Palette::new(dark, self.temperature) {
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
        // The rules' notes under the settings are kept as they were said, in
        // the language left.
        self.adjusted.clear();
    }

    /// Sets how long scrolling and zooming glide. Only a time that changes
    /// is stored: with reduced motion both are 0 while the user's own stay
    /// stored.
    pub fn set_motion(&mut self, scroll_ms: u64, zoom_ms: u64) {
        for (key, now, set) in [("motion/scroll_ms", &mut self.scroll_ms, scroll_ms), ("motion/zoom_ms", &mut self.zoom_ms, zoom_ms)] {
            let set = set.min(MAX_MOTION_MS);
            if *now != set {
                *now = set;
                self.store.set_int(key, set as i64);
            }
        }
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
        self.take_step(true);
    }

    pub fn redo(&mut self) {
        self.take_step(false);
    }

    /// Takes a step of the settings back (`back`) or again, and says which.
    fn take_step(&mut self, back: bool) {
        let (step, now) = (self.next_step(back), self.settings.values());
        let to = if back { self.history.undo(&now) } else { self.history.redo(&now) };
        if let Some(values) = to {
            self.restore(&values);
            self.set_status(crate::history::step_taken(back, &step));
        }
    }

    /// The step of the settings Undo (`back`) or Redo takes, in words;
    /// empty where there is none.
    fn next_step(&self, back: bool) -> String {
        let current = self.settings.values();
        let step = if back { self.history.undo_step(&current).map(|(from, to)| (to, from)) } else { self.history.redo_step() };
        step.map(|(from, to)| self.step_words(from, to)).unwrap_or_default()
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
        if self.refused_while_fitting("defaults") {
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
        crate::history::step_text(true, &self.next_step(true))
    }

    /// Edit > Redo as it names the step it takes again.
    pub fn redo_text(&self) -> String {
        crate::history::step_text(false, &self.next_step(false))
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

    /// Shows or hides the run log, or the mixes in Mixing; kept between sessions.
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

    /// Shows or hides the sidebar; kept between sessions. Hidden, the mix
    /// column settles first what is pending in it ([`Self::settle_mix`]).
    pub fn set_sidebar_visible(&mut self, visible: bool) {
        if !visible {
            self.settle_mix();
        }
        self.sidebar_visible = visible;
        if !visible {
            self.sidebar_rect = egui::Rect::NOTHING;
        }
        self.store.set_bool("panels/sidebar", visible);
    }

    /// Whether a widget has the keys for its own use, so the window's keys
    /// that controls use too (Delete, letters and digits, the Points
    /// table's Ctrl+A and Ctrl+C) leave them to it. F1, F8, paste, undo and
    /// redo are a text field's alone (`shortcuts`). The profile is not
    /// typing: it keeps only its own keys (the arrows, + and -, 0), and a
    /// click that picks a point leaves the window's keys working. Nor is
    /// the Points table, nor a handle of the mix's chart, which a press or
    /// a drag gives the keys.
    pub(crate) fn typing(&self, ctx: &egui::Context) -> bool {
        let own = |id: egui::Id| {
            let plots = [self.main_plot.drawn.id, self.mix_view.plot.drawn.id, self.trace.drawn.id, self.mix_view.trace.drawn.id];
            plots.contains(&Some(id)) || id == crate::log::table_focus() || id == crate::mix_list::MIXES.focus() || id == crate::explorer::points_focus() || self.is_chart_handle(id)
        };
        ctx.memory(|m| m.focused()).is_some_and(|id| !own(id))
    }

    /// Whether the control that has the keys is in the left column shown:
    /// the settings column in Fitting, the mix column in Mixing. Not one of
    /// Preferences or Keyboard shortcuts, which in the browser are inside
    /// the window and can lie over the column.
    fn keys_in_left_column(&self, ctx: &egui::Context) -> bool {
        !crate::dialogs::own_window_has_keys(ctx) && ctx.memory(|m| m.focused()).and_then(|id| ctx.read_response(id)).is_some_and(|r| self.sidebar_rect.contains(r.rect.center()))
    }

    /// Whether a weight of a stored mix is typed and not taken yet: a
    /// change of the project not saved, for the ways out that let no field
    /// take it first ([`crate::leaving`]).
    pub(crate) fn weight_typed(&self, ctx: &egui::Context) -> bool {
        self.mode == crate::mixing::Mode::Mixing && self.mix.entry.is_some() && self.keys_in_left_column(ctx) && widgets::number_typed(ctx)
    }

    /// Whether a weight field of the mix column keeps a text it cannot
    /// read: what stores the mix, shows it in the project, or saves or
    /// exports waits for it, as the fits do for a field of the settings
    /// column ([`widgets::holds_unreadable`]). The text stays in its field,
    /// with its reason.
    pub(crate) fn holds_unreadable_weight(&self, ctx: &egui::Context) -> bool {
        self.mode == crate::mixing::Mode::Mixing && widgets::holds_unreadable(ctx, egui::LayerId::background())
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
        self.explorer.grid.popup_open() || self.mix_view.grid.popup_open()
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
        // Hidden, the table has no place on screen: every press on the
        // window is outside it and takes its keys elsewhere, as a press
        // outside the table shown does, until Esc or, once it is shown, a
        // click in it returns them.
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
        // or on the window since it was hidden, left them (a word selected
        // there is what Ctrl+C copies).
        let elsewhere = if fitting_view { self.explorer.points_have_keys || self.explorer.grid.keys_elsewhere } else { self.mix_view.grid.keys_elsewhere };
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
    /// and of the list of the mixes, the digits of the recent files) was
    /// pressed with `modifiers`; the press is used up. Not with Alt, as Alt
    /// and a letter opens a menu of the bar (`pressed_without_alt`), and not while a menu or popover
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
        !self.typing(ctx) && !self.modal_open() && !self.popover_open(ctx)
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let ctrl = |key| KeyboardShortcut::new(Modifiers::COMMAND, key);
        let ctrl_shift = |key| KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, key);
        // `typing` for the keys a control may use, `field` for those that
        // only a text field does: F1, F8, paste, undo and redo.
        let (typing, field) = (self.typing(ctx), ctx.text_edit_focused());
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
        let window_keys = crate::dialogs::own_window_has_keys(ctx);
        let (in_column, in_view) = (typing && self.keys_in_left_column(ctx), typing && !window_keys);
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
        let in_shortcuts = crate::dialogs::modeless_has_keys(ctx, crate::dialogs::SHORTCUTS);
        if (!field || in_shortcuts) && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F1)) {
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
        let (plot, trace) = if fitting_view { (&self.main_plot, &self.trace) } else { (&self.mix_view.plot, &self.mix_view.trace) };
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
        // back. F8 from anywhere but a field being typed in or a window of
        // its own, Z only where no control has the keys (the log, the
        // profile, the trace and the Points table hold them for their own
        // use only); neither from an open menu nor with Alt (`window_key`).
        if !field && !window_keys && fitting_view {
            if self.window_key(ctx, Modifiers::SHIFT, Key::F8) {
                self.next_attention(false);
            } else if self.window_key(ctx, Modifiers::NONE, Key::F8) {
                self.next_attention(true);
            }
            if !typing && self.window_key(ctx, Modifiers::NONE, Key::Z) {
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
        let esc = self.esc_is_windows(ctx, window_keys);
        if self.fitting() && esc && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.on_cancel();
        }
        // Else it lets go of a pinned probe, and only then stops
        // comparing (the log gets the keys back).
        let pinned = self.probe.pin.is_some() || self.explorer.point_selection.is_some();
        let free = esc && !self.fitting() && !typing && !self.modal_open();
        if free && ctx.input(|i| i.key_pressed(Key::Escape)) {
            if !fitting_view {
                self.mix_view.probe.choose(None);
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
        if fitting_view && !window_keys && (!field || self.keys_in_left_column(ctx)) {
            let (redo, undo) = (pressed(ctrl_shift(Key::Z)) || pressed(ctrl(Key::Y)), pressed(ctrl(Key::Z)));
            if redo || undo {
                (if redo { Command::Redo } else { Command::Undo }).run(self, ctx);
            }
        }
        // In Mixing they step through the mix's history, also from a
        // weight field or a handle of the chart that has the keys (as from
        // a settings field), not from the Add airfoil list's search or a
        // window of its own; a fit running does not stop them. A text field
        // (the mix's name, the filter of the list) has a text undo of its
        // own.
        if !fitting_view && !window_keys && !self.popover_open(ctx) && !widgets::text_field_has_keys(ctx) {
            let (redo, undo) = (pressed(ctrl_shift(Key::Z)) || pressed(ctrl(Key::Y)), pressed(ctrl(Key::Z)));
            if redo || undo {
                (if redo { Command::Redo } else { Command::Undo }).run(self, ctx);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let untold_paste = ctx.input(|i| self.paste_keys.untold(i));
        if !field && !window_keys {
            let pasted = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Paste(text) => Some(text.clone()),
                    _ => None,
                })
            });
            // The browser hands the pasted text over with the event; the
            // desktop reads the clipboard (which may hold files).
            #[cfg(target_arch = "wasm32")]
            if let Some(text) = pasted {
                self.paste_text(&text);
            }
            #[cfg(not(target_arch = "wasm32"))]
            if pasted.is_some() || untold_paste {
                Command::Paste.run(self, ctx);
            }
        }
    }

    /// Whether taking `item` in may open a dialog: files, the clipboard's
    /// text and the folder for the splines do, as do the question about a
    /// file changed since it was read, and a save an action waits for,
    /// which may ask again.
    #[cfg(target_arch = "wasm32")]
    fn may_open_a_dialog(&self, item: &crate::web::Incoming) -> bool {
        use crate::actions::SaveAnswer;
        use crate::web::Incoming;
        match item {
            Incoming::Files { .. } | Incoming::Text(_) | Incoming::SaveFolder { .. } => true,
            Incoming::ProjectSave { save, answer } => match answer {
                SaveAnswer::Changed(_) => true,
                SaveAnswer::Written(_) => self.saved_later.iter().any(|l| l.number == *save && l.then.is_some()),
                SaveAnswer::Cancelled | SaveAnswer::Failed { .. } | SaveAnswer::GivenUp { .. } => false,
            },
            Incoming::FileWritten { .. } | Incoming::Gone { .. } | Incoming::Failed(_) | Incoming::SplinesWritten { .. } => false,
        }
    }

    /// What the browser brought since the last frame (crate::web).
    #[cfg(target_arch = "wasm32")]
    fn incoming(&mut self, item: crate::web::Incoming) {
        use crate::web::Incoming;
        match item {
            Incoming::Files { files, folders } => self.open_read_files(files, &folders),
            Incoming::Text(text) => self.paste_text(&text),
            Incoming::FileWritten { words, written } => self.file_written(words, written),
            // Booked to the save it answers, and so to the project that
            // save was of.
            Incoming::ProjectSave { save, answer } => self.save_answered(save, answer),
            Incoming::Gone { path } => {
                self.store.remove_recent(&path);
                self.fail(crate::i18n::tf("actions-web-file-not-found", &[("name", crate::web::name_of(&path).into())]));
            }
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
        if files.is_empty() || self.refused_while_fitting("open") {
            return;
        }
        // The browser hands a folder over as a file by its name; web/fs.js
        // read what is in it as it was dropped, and names it.
        #[cfg(target_arch = "wasm32")]
        let folders = crate::web::take_dropped_folders();
        // The browser reads the files later and hands them over (crate::web).
        #[cfg(target_arch = "wasm32")]
        {
            let folder = |p: &std::path::Path| folders.iter().any(|f| std::path::Path::new(&f.name) == p);
            if !files.iter().any(|f| folder(f.path()) || crate::actions::openable(f.path())) {
                // As Open says of a file of another type.
                self.fail(crate::actions::cannot_open_type(&crate::actions::extension(files[0].path())));
                return;
            }
            crate::web::read_dropped(files, folders);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            let paths: Vec<std::path::PathBuf> = files.iter().map(|f| f.path().to_path_buf()).collect();
            self.open_airfoil_paths(&paths);
        }
    }

    /// What dropping `files`, dragged over the window, would do: the drop
    /// overlay's line (Logbook section 11), and whether it opens anything.
    /// The browser names no file before it is dropped. Each path is looked
    /// at once, as asking whether it is a folder can take a while (a network
    /// drive, thousands of files).
    fn drop_line(&self, files: &[egui::HoveredFile]) -> (String, bool) {
        if self.fitting() {
            return (busy_to("open"), false);
        }
        use crate::i18n::{t, tf};
        let name = |p: &std::path::Path| crate::actions::file_name(p).to_string();
        let paths: Vec<&std::path::Path> = files.iter().filter_map(|f| f.path.as_deref()).collect();
        if paths.len() < files.len() {
            let line = match files.len() {
                1 => t("window-drop-file"),
                n => tf("window-drop-unnamed", &[("count", crate::i18n::count(n))]),
            };
            return (line, true);
        }
        let (mut project, mut folders, mut airfoils) = (None, vec![], 0);
        for &path in &paths {
            if path.is_dir() {
                folders.push(path);
            } else if crate::actions::is_project(path) {
                project = project.or(Some(path));
            } else if crate::actions::extension(path) == ".dat" {
                airfoils += 1;
            }
        }
        let line = match (project, &folders[..], airfoils) {
            (Some(p), _, _) if files.len() == 1 => tf("window-drop-name", &[("name", name(p).into())]),
            (Some(p), _, _) => tf("window-drop-project-of", &[("count", crate::i18n::count(files.len())), ("name", name(p).into())]),
            // The type of the first by name, which the drop says too.
            (None, [], 0) => {
                let first = paths.iter().min_by_key(|p| name(p)).map_or_else(String::new, |p| crate::actions::extension(p));
                return (crate::actions::cannot_open_type(&first), false);
            }
            (None, [], 1) if files.len() == 1 => tf("window-drop-name", &[("name", name(paths[0]).into())]),
            (None, [], 1) => t("window-drop-one-airfoil"),
            (None, [], n) => tf("window-drop-airfoils", &[("count", crate::i18n::count(n))]),
            (None, [folder], 0) => tf("window-drop-folder", &[("name", name(folder).into())]),
            (None, _, _) => tf("window-drop-mixed", &[("count", crate::i18n::count(files.len()))]),
        };
        (line, true)
    }

    /// The drop overlay while files are dragged over the window: a 2-point
    /// inset frame round the body (ink; pencil while a fit runs, when a
    /// drop opens nothing) and one line centred on the sheet, on a level-1
    /// box so the plots under it do not cross it. What it says is worked out
    /// once for the files dragged, and again when a fit starts or ends.
    fn drop_overlay(&mut self, ctx: &egui::Context) {
        if self.modal_open() {
            self.drop_said = None;
            return;
        }
        let fitting = self.fitting();
        let said = self.drop_said.take().filter(|said| said.fitting == fitting && ctx.input(|i| i.raw.hovered_files == said.files));
        self.drop_said = said.or_else(|| {
            let files = ctx.input(|i| i.raw.hovered_files.clone());
            let (line, opens) = (!files.is_empty()).then(|| self.drop_line(&files))?;
            Some(DropSaid { files, fitting, line, opens })
        });
        let Some(said) = &self.drop_said else { return };
        let p = &self.palette;
        let (line, color) = (said.line.clone(), if said.opens { p.ink } else { p.pencil });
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
        let p = self.palette.clone();
        let mut titles = Vec::new();
        let mut chosen = None;
        egui::MenuBar::new().style(bar).config(egui::containers::menu::MenuConfig::new().style(menu::style())).ui(ui, |ui| {
            ui.add_space(size::CONTROL_GAP);
            let menus: [(&str, fn(&mut Self) -> Menu<Act>); 6] = [
                ("menu-file", Self::file_menu),
                ("menu-edit", Self::edit_menu),
                ("menu-view", Self::view_menu),
                ("menu-fit", Self::fit_menu),
                ("menu-runs", Self::runs_menu),
                ("menu-help", Self::help_menu),
            ];
            for (title, menu) in menus {
                let (button, act) = menu::bar_menu(ui, &p, s(title), || menu(self));
                titles.push((s(title), button));
                chosen = act.or(chosen.take());
            }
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
        if let Some(act) = chosen {
            act(self, ui.ctx());
        }
        // Alt and a menu's access key opens the menu, in place of one that
        // is open (an open menu's items take their letters only without
        // Alt). Its title takes the keys: a field being typed in lets go of
        // them and takes what was typed before an item acts, and the arrows
        // move in the menu, not in the log behind it. None opens behind a
        // dialog.
        let live = !self.modal_open();
        #[cfg(target_arch = "wasm32")]
        crate::web::set_menu_letters(&titles.iter().filter_map(|(title, _)| menu::access_key_code(title)).map(|key| key.name().to_lowercase()).collect::<Vec<_>>());
        for (title, button) in &titles {
            let pressed = live && menu::access_key_code(title).is_some_and(|key| ui.input_mut(|i| i.consume_key(Modifiers::ALT, key)));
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
    fn file_menu(&mut self) -> Menu<Act> {
        let recent = self.fitting().then_some(busy()).or(unless(keeps_files(), no_files()));
        let menu = Menu::new()
            .commands(self, &[Command::Open, Command::OpenFolder])
            .submenu(s("menu-open-recent"), self.recent_menu())
            .why_not(recent)
            .rule()
            .commands(self, &[Command::NewNaca, Command::NewProject])
            .rule()
            .commands(self, &[Command::SaveProject, Command::SaveProjectAs])
            .rule()
            .commands(self, Command::EXPORTS)
            .commands(self, &[Command::SaveSplines]);
        // The browser has no Export runs as Parquet: it leaves the entry out.
        #[cfg(not(target_arch = "wasm32"))]
        let menu = menu.commands(self, &[Command::ExportRuns]);
        menu.rule().commands(self, &[Command::Exit])
    }

    /// Edit: Undo and Redo naming their step, Restore deleted runs with
    /// its count, the selected runs (in Mixing the selected mixes), the
    /// airfoil, Align, and Preferences last.
    fn edit_menu(&mut self) -> Menu<Act> {
        Menu::new()
            .commands(self, &[Command::Undo, Command::Redo, Command::RestoreDeleted])
            .rule()
            .commands(self, &[Command::Copy, Command::Delete])
            .rule()
            .commands(self, &[Command::Paste, Command::RemoveAirfoil])
            .rule()
            // What the airfoils and their runs are shown on, all or selected.
            .submenu(s("menu-align"), self.align_edit_menu())
            .why_not(self.align_why_not(Scope::All))
            .rule()
            .commands(self, &[Command::Preferences])
    }

    /// Fit: Fit spline, Fit all airfoils, Fit the selected airfoils,
    /// Cancel, Load settings, Restore default settings and Live preview.
    fn fit_menu(&mut self) -> Menu<Act> {
        let fitting = self.fitting();
        // Enter in the log does the same; in Mixing it opens a mix.
        // Load settings and Restore default settings set the settings
        // column, which Mixing does not show.
        let in_fitting = self.mode == Mode::Fitting;
        let load_key = if in_fitting { "Enter" } else { "" };
        let fitting_only = unless(in_fitting, s("menu-fitting-only"));
        let load = self.settings_to_load();
        let load_tip = self.load_settings_tip(&load);
        let target = load.as_ref().ok().copied();
        let load_why_not = fitting_only.map(str::to_string).or(load.err());
        let live = ["window-live-minimal", "window-live-moderate", "window-live-detailed"].map(s);
        let live = Menu::choice(live, LiveMode::ALL.iter().position(|mode| *mode == self.live_mode));
        let menu = Menu::new().commands(self, &[Command::FitSpline]);
        self.fit_airfoils_items(menu)
            .rule()
            .act(s("menu-cancel-fit"), "Esc", |app, _| app.on_cancel())
            .why_not(unless(fitting, s("window-no-fit-running")))
            .act(s("menu-load-settings"), load_key, move |app, _| {
                if let Some(row) = target {
                    app.load_settings(row);
                }
            })
            .tip(load_tip)
            .why_not(load_why_not)
            .act(s("menu-restore-defaults"), "", |app, _| app.restore_default_settings())
            .why_not(fitting_only.or(self.restore_defaults_why_not()))
            .rule()
            // How often the plots follow a running fit.
            .submenu(s("menu-live-preview"), live.map(&|k| act(move |app, _| app.set_live_mode(LiveMode::ALL[k]))))
    }

    /// `menu` with the items Fit all airfoils and Fit the selected airfoils,
    /// of the Fit menu and of Fit spline's chevron: each not available with
    /// its reason (`fit_all_why_not`, `fit_selected_why_not`). Chosen, the
    /// fits start at the end of the frame, as Fit spline's: the fields, drawn
    /// after these menus, take what was typed into them first.
    pub(crate) fn fit_airfoils_items(&self, menu: Menu<Act>) -> Menu<Act> {
        menu.act(self.fit_all_label(), "", |app, _| app.fit_airfoils_requested = Some(false))
            .why_not(self.fit_all_why_not())
            .act(self.fit_selected_label(), "", |app, _| app.fit_airfoils_requested = Some(true))
            .why_not(self.fit_selected_why_not())
    }

    /// Runs: the log's filter, the runs that need attention, the bridges
    /// to Mixing (Adjust mix, Mix selected airfoils), the log's views and
    /// its columns. In Mixing the filter, the Rows and Columns views and the
    /// columns are the list of the mixes', New mix and Duplicate mix stand
    /// in the bridges' place, and what only the log has is not available.
    /// What acts on the table shows it where it is hidden.
    fn runs_menu(&mut self) -> Menu<Act> {
        let mixing = self.mode == Mode::Mixing;
        let in_fitting = unless(!mixing, s("menu-fitting-only"));
        let (filters, columns_view, only_differences) = if mixing {
            (&self.mix_view.grid.filters, self.mix_view.grid.columns_view, self.mix_view.grid.only_differences)
        } else {
            (&self.explorer.grid.filters, self.explorer.grid.columns_view, self.explorer.grid.only_differences)
        };
        let menu = Menu::new()
            .on_table(s(if mixing { "mixing-menu-filter" } else { "menu-filter-runs" }), "Ctrl+F", move |app, _| {
                *(if mixing { &mut app.mix_view.grid.focus_filter } else { &mut app.explorer.grid.focus_filter }) = true;
            })
            .on_table(s("menu-clear-filters"), "", |app, _| app.change_filters(|filters| filters.clear()))
            .why_not(filters.clear_why_not())
            .on_table(s("menu-invert-filter"), "", |app, _| app.change_filters(|filters| filters.invert = !filters.invert))
            .check(filters.invert)
            .rule();
        let attention = in_fitting.map(str::to_string).or_else(|| self.attention_why_not());
        let menu = menu
            .on_table(s("menu-next-attention"), "F8", |app, _| app.next_attention(true))
            .why_not(attention.clone())
            .on_table(s("menu-prev-attention"), "Shift+F8", |app, _| app.next_attention(false))
            .why_not(attention)
            .rule();
        let menu = if mixing {
            // Another mix: an empty one, or a copy of the one selected.
            let selected = self.one_picked_mix();
            menu.act(s("mixing-menu-new"), "", |app, _| app.new_mix())
                .why_not(self.new_mix_why_not())
                .act(s("mixing-menu-duplicate-selected"), "", move |app, _| {
                    if let Some(number) = selected {
                        app.duplicate_mix(number);
                    }
                })
                .why_not(unless(selected.is_some(), s("mixing-duplicate-why")))
        } else {
            // The bridges to Mixing: the mix run shown or selected, adjusted;
            // the selected airfoils, mixed.
            menu.act(s("mixing-menu-adjust"), "", |app, _| {
                if let Some(number) = app.mix_run_target() {
                    app.adjust_mix(number);
                }
            })
            .why_not(self.adjust_why_not())
            .act(s("mixing-menu-mix-selected"), "", |app, _| app.mix_selected_airfoils())
            .why_not(self.mix_selected_why_not())
        };
        let view = if self.explorer.chart && !mixing { 2 } else { usize::from(columns_view) };
        let show_view = |k: usize| {
            move |app: &mut App, _: &egui::Context| {
                if mixing {
                    app.mix_view.grid.set_columns_view(&mut app.store, k == 1);
                } else {
                    app.set_log_view(k);
                }
            }
        };
        let menu = menu
            .rule()
            .on_table(s("menu-rows"), "R", show_view(0))
            .check(view == 0)
            .on_table(s("menu-columns"), "P", show_view(1))
            .check(view == 1)
            // The Chart is the runs' alone.
            .on_table(s("menu-chart"), "C", show_view(2))
            .check(view == 2)
            .why_not(in_fitting)
            .rule();
        // The folders, which the Chart does not list: all opened, or closed
        // where one is open.
        let folders = [
            (Folders::Airfoils, "menu-open-all-airfoils", "menu-close-all-airfoils", "menu-no-airfoil-with-runs"),
            (Folders::Searches, "menu-open-all-searches", "menu-close-all-searches", "menu-no-searches"),
        ];
        let menu = folders.into_iter().fold(menu, |menu, (folders, open_all, close_all, none)| {
            let open = self.any_open(folders);
            let why = in_fitting.or(unless(view != 2, s("menu-rows-columns-only"))).or(unless(open.is_some(), s(none)));
            menu.on_table(s(if open == Some(true) { close_all } else { open_all }), "", move |app, _| app.fold_all(folders, open == Some(false)))
            .why_not(why)
        });
        let columns = if mixing {
            grid_menu(self.mix_view.grid.shown_columns_menu(), |app| (&mut app.mix_view.grid, &mut app.store))
        } else {
            grid_menu(self.explorer.grid.shown_columns_menu(), |app| (&mut app.explorer.grid, &mut app.store))
        };
        menu.rule()
            .on_table(s("menu-only-differences"), "", move |app, _| {
                if mixing {
                    app.mix_view.grid.set_only_differences(&mut app.store, !only_differences);
                } else {
                    app.set_only_differences(!only_differences);
                }
            })
            .check(only_differences)
            .why_not(unless(view == 1, s("menu-columns-only-differences")))
            .submenu(s("menu-shown-columns"), columns)
    }

    /// Changes the filters of the log, in Mixing of the list of the mixes
    /// (which reads its own as it is drawn).
    fn change_filters(&mut self, change: impl FnOnce(&mut Filters)) {
        if self.mode == Mode::Mixing {
            change(&mut self.mix_view.grid.filters);
        } else {
            change(&mut self.explorer.grid.filters);
            self.filters_changed();
        }
    }

    /// View: the modes, the report, the panels and the trace.
    fn view_menu(&mut self) -> Menu<Act> {
        let mode = |mode: Mode| act(move |app, _| app.set_mode(mode));
        let mixing = self.mode == Mode::Mixing;
        let (sidebar, explorer, report) = (self.sidebar_visible, self.explorer_visible, self.report_column);
        // The trace's two channels, each on or off.
        let trace = Channel::ALL.into_iter().zip(["menu-trace-deviation", "menu-trace-curvature"]).fold(Menu::new(), |menu, (channel, text)| {
            let on = self.trace.is_on(channel);
            menu.act(s(text), "", move |app, _| {
                app.trace.set(channel, !on);
                // A channel turned on is to be seen: a folded trace unfolds.
                if !on {
                    app.set_trace_folded(false);
                }
            })
            .check(on)
            // A mix has no data points, so no deviation.
            .why_not(unless(!mixing || channel == Channel::Curvature, s("menu-fitting-only")))
        });
        Menu::new()
            // The modes, the one shown checked.
            .item(Mode::Fitting.menu_item(), crate::keys::shown("Ctrl+1"), mode(Mode::Fitting))
            .check(!mixing)
            .item(Mode::Mixing.menu_item(), crate::keys::shown("Ctrl+2"), mode(Mode::Mixing))
            .check(mixing)
            .rule()
            // The report is Fitting's: Mixing has none.
            .act(s("menu-fit-report"), "Ctrl+R", |app, _| app.on_report())
            .why_not(unless(!mixing, s("menu-fitting-only")))
            .rule()
            .act(s("menu-sidebar"), "Ctrl+B", move |app, _| app.set_sidebar_visible(!sidebar))
            .check(sidebar)
            .act(s(if mixing { "mixing-menu-mixes" } else { "menu-log" }), "Ctrl+Shift+E", move |app, _| app.set_explorer_visible(!explorer))
            .check(explorer)
            .submenu(s("menu-trace"), trace)
            // Where the window is too narrow for it, the choice is kept for a
            // wider window and the sheet's Report tab holds the report.
            .act(s("menu-report-column"), "", move |app, _| app.set_report_column(!report))
            .check(report)
            .why_not(unless(self.regions.column_fits, s("menu-window-too-narrow-report")))
    }

    fn help_menu(&mut self) -> Menu<Act> {
        let menu = Menu::new().act(s("menu-shortcuts"), "F1", |app, _| app.shortcuts_to_front()).rule();
        // The browser's page is the latest release: nothing to check.
        #[cfg(not(target_arch = "wasm32"))]
        let menu = {
            let on_start = self.updates.on_start;
            menu.act(s("menu-check-updates"), "", |app, ctx| app.check_for_updates(ctx))
                .act(s("menu-check-on-start"), "", move |app, _| app.set_update_check(!on_start))
                .check(on_start)
                .rule()
        };
        menu.act(s("menu-about"), "", |app, _| app.dialog = Some(Dialog::about()))
    }

    fn recent_menu(&self) -> Menu<Act> {
        let files = self.store.recent_files();
        if files.is_empty() {
            return Menu::new().act(s("window-no-recent-files"), "", |_, _| {}).why_not(Some(s("menu-recent-files-hint")));
        }
        let menu = files.into_iter().enumerate().fold(Menu::new(), |menu, (i, file)| {
            let name = crate::actions::file_name(std::path::Path::new(&file)).replace('&', "&&");
            // The first nine are numbered, the number their access key.
            let text = if i < 9 { format!("&{} {name}", i + 1) } else { name };
            let shown = crate::store::shown_path(&file).to_string();
            menu.act(text, "", move |app, _| app.open_path(std::path::Path::new(&file))).tip(shown)
        });
        menu.rule().act(s("window-clear-recent"), "", |app, _| app.store.set_recent_files(&[]))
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

impl Display {
    /// Each choice with the key it is kept under.
    fn kept(&self) -> [(&'static str, serde_json::Value); 24] {
        let d = self;
        [
            ("display/curve", d.curve.into()),
            ("display/curve_density", d.curve_density.into()),
            ("display/polygon", d.polygon.into()),
            ("display/knots", d.knots.into()),
            ("display/extrema", d.extrema.into()),
            ("display/comb", d.comb.into()),
            ("display/comb_quantity", d.comb_quantity.into()),
            ("display/comb_linear", d.comb_linear.into()),
            ("display/comb_auto", d.comb_auto.into()),
            ("display/comb_height", d.comb_height.into()),
            ("display/comb_density", d.comb_density.into()),
            ("display/deviation", d.deviation.into()),
            ("display/deviation_auto", d.deviation_auto.into()),
            ("display/deviation_scale", d.deviation_scale.into()),
            ("display/trace_deviation", d.trace_deviation.into()),
            ("display/trace_curvature", d.trace_curvature.into()),
            ("display/trace_last", d.trace_last.into()),
            ("display/trace_data_curvature", d.trace_data_curvature.into()),
            ("display/mix_sources", d.mix_sources.into()),
            ("display/live", d.live.into()),
            ("display/loss_x", d.loss_x.into()),
            ("display/loss_log", d.loss_log.into()),
            ("display/runs_x", d.runs_x.into()),
            ("display/runs_y", d.runs_y.into()),
        ]
    }
}

// The reasons and tips below in English, as the tests name them; the
// functions after them say them in the active language.

/// Why a menu item is not available while a fit runs ([`busy`]).
#[cfg(test)]
pub(crate) const BUSY: &str = "Cancel the fit first (Esc)";
/// Why Restore default settings is not available where it has nothing to do.
#[cfg(test)]
pub(crate) const AT_DEFAULTS: &str = "These fields hold the default settings";
/// What Restore default settings does ([`restore_defaults_tip`]).
#[cfg(test)]
pub(crate) const RESTORE_DEFAULTS_TIP: &str = "Set every fit setting to its default (Ctrl+Z takes it back)";
/// Why an item on the project is not, without one ([`no_project`]).
#[cfg(test)]
pub(crate) const NO_PROJECT: &str = "No project yet: open an airfoil first (Ctrl+O)";

/// Why a menu item is not available while a fit runs.
pub(crate) fn busy() -> &'static str {
    crate::i18n::s("window-busy")
}

/// The same for what no item names, saying what to cancel the fit for: a
/// `purpose` of the message, "open" (a file), "airfoil" or "run" (to show
/// another), "defaults" (to restore the settings).
pub(crate) fn busy_to(purpose: &'static str) -> String {
    crate::i18n::tf("window-busy-to", &[("purpose", purpose.into())])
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
fn unless(ok: bool, why: &'static str) -> Option<&'static str> {
    (!ok).then_some(why)
}

/// What an item of the window's menus does.
pub(crate) type Act = Box<dyn FnOnce(&mut App, &egui::Context)>;

pub(crate) fn act(does: impl FnOnce(&mut App, &egui::Context) + 'static) -> Act {
    Box::new(does)
}

impl Menu<Act> {
    /// An item that does `does`, `key` its shortcut ("" for none).
    pub(crate) fn act(self, text: impl Into<Cow<'static, str>>, key: &'static str, does: impl FnOnce(&mut App, &egui::Context) + 'static) -> Self {
        self.item(text, key, act(does))
    }

    /// An item that does `does` to the table of the mode, the log or the
    /// list of the mixes, which is shown first where it is hidden: what it
    /// changes is seen.
    fn on_table(self, text: impl Into<Cow<'static, str>>, key: &'static str, does: impl FnOnce(&mut App, &egui::Context) + 'static) -> Self {
        self.act(text, key, move |app, ctx| {
            app.set_explorer_visible(true);
            does(app, ctx);
        })
    }
}

/// A menu of the grid that `of` finds, as one of the window's, the grid
/// shown first where it is hidden ([`Menu::on_table`]).
fn grid_menu<R: RowKey>(menu: Menu<GridAct<R>>, of: fn(&mut App) -> (&mut Grid<R>, &mut Store)) -> Menu<Act> {
    menu.map(&|does| {
        act(move |app, _| {
            app.set_explorer_visible(true);
            let (grid, store) = of(app);
            does(grid, store);
        })
    })
}

impl eframe::App for App {
    /// The app itself, for the page's code that reaches it between frames
    /// (crate::web::follow_job_while_hidden).
    #[cfg(target_arch = "wasm32")]
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }

    /// The browser's wheel events as the desktop's, before anything reads them.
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
        // In Mixing the mix is brought up to date with the project, on
        // which its commands decide.
        match self.mode {
            crate::mixing::Mode::Fitting => drop(self.table()),
            crate::mixing::Mode::Mixing => self.refresh_mix(),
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
        } else {
            #[cfg(not(target_arch = "wasm32"))]
            {
                self.paste_keys = PasteKeys::default();
            }
        }
        #[cfg(target_arch = "wasm32")]
        let arrived = crate::web::take();
        #[cfg(target_arch = "wasm32")]
        let files = arrived.iter().any(|item| matches!(item, crate::web::Incoming::Files { .. }));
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
            // eframe sets no title in the browser.
            #[cfg(target_arch = "wasm32")]
            crate::web::set_title(&title);
            #[cfg(not(target_arch = "wasm32"))]
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title_set = Some(title);
        }
        // A mix let go with its project takes what was typed into the
        // number fields and not taken with it, its weight fields' and the
        // others': the next project's mix of an airfoil of the same key
        // finds none of it.
        if std::mem::take(&mut self.mix_view.forget_typed) {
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
        self.column_edge(ui);
        self.drop_overlay(&ctx);
        if mixing {
            self.mix_column_popup(&ctx);
        } else {
            self.column_popup(&ctx);
        }
        self.paint_scrim(&ctx);
        let had_dialog = self.dialog.is_some();
        self.show_dialogs(&ctx);
        // A dialog window that closes hands the keys back to the main
        // window (Windows would activate whatever window is next).
        if had_dialog && self.dialog.is_none() && !ctx.embed_viewports() {
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
        }

        // Whether Esc in the next frame is a text field's (egui takes the
        // focus away for Esc before the window reads its keys).
        self.text_had_keys = ctx.text_edit_focused();
        let settle = crate::perf::span("settle+store");
        self.settle_settings();
        self.save_settings();
        self.save_display();
        self.say_settings_troubles();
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
            // What may open a dialog of its own waits while one is open
            // (asked for before that opened: the browser answers in its own
            // time), as one being read or written, or a question, is not to
            // be replaced.
            if self.modal_open() && self.may_open_a_dialog(&item) {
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
        let (finished, begun) = (measuring.finished(), measuring.begun());
        let mut curvature = false;
        if !measured.is_empty() {
            let projects = &mut self.projects;
            if let Some(file) = projects.file.as_mut() {
                // The deleted runs too, so that restored they have it.
                let aside = projects.deleted.iter_mut().flat_map(crate::explorer::Deleted::runs_mut);
                // The log is made again only for what it shows: a shape is
                // not among its columns, and a run that took only its shape
                // keeps its row's cells.
                let mut moved = Vec::new();
                let took = measuring.adopt(measured, &mut file.runs, aside, &mut moved);
                curvature = took.curvature;
                if took.shape {
                    projects.shapes_measured();
                }
                if curvature {
                    projects.touch();
                }
                self.explorer.row_cells.borrow_mut().moved(&moved);
            }
        }
        // The runs measured are points of a chart of their measures now. (A
        // fit's end draws the chart, which is the fit's own while it runs.)
        if curvature && !self.fitting() {
            self.runs_redrawn();
        }
        if finished {
            self.measuring = None;
        } else if cfg!(target_arch = "wasm32") || !begun {
            // It measures a share of each frame, or waits for frames to
            // begin.
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    /// Starts measuring what the open project's runs lack, in place of
    /// any measuring begun before.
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
