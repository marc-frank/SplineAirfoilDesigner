//! Dialogs (design language, Dialogs), the Preferences and Keyboard shortcuts
//! windows, and the legend strip's toggles with their popovers.
//!
//! Every dialog is built from one kit. On the desktop a dialog is a window
//! of its own, centred on the main window, which lays the scrim over itself
//! while a modal one is open; its title is in the system's title bar. In
//! the browser (and under test, where there is one window) it is an
//! `egui::Modal` over the scrim, with its title as its first line. Placed
//! as it opens, it keeps its top and grows downward. The body is a
//! sentence, a form with labels 112 wide, and the buttons at the right,
//! the default first in Windows order. Enter presses the default, Esc
//! closes, and the first control takes the focus; Preferences and Keyboard
//! shortcuts, which leave the main window live, take Enter and Esc only
//! while they have the keys.

use std::time::Duration;
use web_time::Instant;

use eframe::egui::{self, Align, Layout, RichText, Ui};
use spline_airfoil_designer::formatting::{fixed, grouped, number, one_line, tab_row};
use spline_airfoil_designer::io::{Finding, LoadFrame, ParsedAirfoil};
use spline_airfoil_designer::geometry::Outline;
use spline_airfoil_designer::Vec2;

use crate::actions::{Loading, Origin};
use crate::app::{App, DEFAULT_SCROLL_MS, DEFAULT_ZOOM_MS};
use crate::i18n::{self, FluentValue};
use crate::overlays::Quantity;
use crate::plain_table::{self, Checks, Column, PlainTable, Row};
use crate::plots::{MainPlot, View};
use crate::store::Store;
use crate::theme::{size, typeface, Glyph, Palette, ThemeMode};
use crate::widgets::{self, form_row, muted, Field, IntOptions, Tip};

/// CAD formats: the segment's name, the file dialog's filter (the format
/// in full, then its files) and the suffix.
pub const CAD_FORMATS: [(&str, &str, &str); 3] = [("STEP", "STEP AP214 (*.step)", ".step"), ("IGES", "IGES 5.3 (*.igs)", ".igs"), ("DXF", "DXF R2000 (*.dxf)", ".dxf")];
const CAD_UNITS: [&str; 3] = ["mm", "m", "inch"];

/// A unit of Export CAD as its segment shows it: the symbols as they are,
/// the inch in words of the language (the kept value stays "inch").
fn unit_label(unit: &'static str) -> &'static str {
    match unit {
        "inch" => i18n::s("dialogs-cad-unit-inch"),
        other => other,
    }
}

/// Where a file or folder name goes in a message that the progress
/// dialogs cut around it ([`around_name`]).
const NAME_SLOT: &str = "\u{E000}";

/// A message with a name in it, as the text before the name and the text
/// after it (the dialog cuts the name in the middle where it is long, and
/// keeps the words around it whole): the message is formatted with
/// [`NAME_SLOT`] for its `$name`-like argument, given in `args`.
fn around_name<'a>(id: &str, args: &[(&'a str, FluentValue<'a>)]) -> (String, String) {
    let text = i18n::tf(id, args);
    match text.split_once(NAME_SLOT) {
        Some((before, after)) => (before.to_string(), after.to_string()),
        None => (text, String::new()),
    }
}

/// The Export CAD choices.
#[derive(Debug, Clone, PartialEq)]
pub struct CadChoice {
    pub format: usize,
    pub units: &'static str,
    pub scale: f64,
    pub merge: bool,
    pub close_te: bool,
}

/// A question before an action: the accept button, mostly an `other` one,
/// and Cancel. Which of the two was pressed goes to `answer`; Cancel or
/// closing leaves things as they are with the status `cancelled`.
/// [`Self::new`] fills in what most questions have.
pub struct Confirm {
    pub title: String,
    pub message: String,
    pub accept: Reply,
    pub other: Option<Reply>,
    /// The button Enter answers with: mostly the accept button; Cancel
    /// before replacing a file (as Qt's question defaulted to No); Skip
    /// existing (the other) before saving splines where some of the files
    /// are there already.
    pub default: Choice,
    pub cancelled: String,
    /// What the button pressed does: never asked with [`Choice::Cancel`].
    pub answer: Box<dyn FnOnce(&mut App, Choice)>,
}

impl Confirm {
    /// A question with one button beside Cancel, its default, which says
    /// nothing when it is cancelled.
    pub fn new(title: String, message: String, accept: Reply, answer: impl FnOnce(&mut App, Choice) + 'static) -> Self {
        Confirm { title, message, accept, other: None, default: Choice::Accept, cancelled: String::new(), answer: Box::new(answer) }
    }
}

/// A button of a [`Confirm`] question that does something. One that
/// deletes or overwrites what cannot be had back otherwise is destructive,
/// and names its object ("Delete 3 runs", "Convert python.asfproj").
pub struct Reply {
    pub label: String,
    /// The label with the object's noun in the place of its name, which the
    /// button takes where the buttons would not fit the question's width
    /// (the sentence names the object in full): "Remove airfoil" beside
    /// "Delete 12 runs".
    pub noun: Option<String>,
    pub destructive: bool,
}

impl Reply {
    pub fn new(label: String) -> Self {
        Reply { label, noun: None, destructive: false }
    }

    /// A button that names `name` while it is short, else by its noun
    /// ("Save project" for "Save airfoil_library_2026.splineairfoil";
    /// design language, Dialogs), each a whole message: `with_name` takes
    /// `$name`, `with_noun` has the noun.
    pub fn naming(name: &str, with_name: &str, with_noun: &str) -> Self {
        const LONGEST: usize = 16;
        let noun = i18n::t(with_noun);
        if name.chars().count() <= LONGEST {
            Reply { noun: Some(noun), ..Reply::new(i18n::tf(with_name, &[("name", name.into())])) }
        } else {
            Reply::new(noun)
        }
    }

    pub fn destructive(self) -> Self {
        Reply { destructive: true, ..self }
    }
}

/// A button of a [`Confirm`] question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Accept,
    Other,
    /// Asked before a file is replaced on the desktop only.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Cancel,
}

/// The load window: an airfoil that was read, before it loads (every
/// file opened, dropped or pasted). A check box aligns it to its data as
/// it loads (remembered, off at first), and a preview shows the points
/// where they will show; the points load as they were read either way
/// ([`spline_airfoil_designer::project::ProjectAirfoil::align`]). Where the reader found mistakes it lists them,
/// a check box per mistake choosing which corrections to make (all by
/// default), and the preview rings the points they remove: Load corrected
/// loads the airfoil with them, Load as read with none. Without mistakes
/// Load loads it. Cancel leaves the window as it was.
pub struct ReadReport {
    /// The file (or "The pasted airfoil") that was read.
    pub source: String,
    pub parsed: ParsedAirfoil,
    /// One per finding: make its correction.
    pub accept: Vec<bool>,
    /// The airfoil loads aligned to its data.
    pub align: bool,
    /// The finding the preview is zoomed to.
    pub selected: Option<usize>,
    /// The row of the table that takes the keys: the finding last selected.
    current: usize,
    pub view: View,
    /// What `App::set_airfoil` takes besides.
    pub filename: String,
    pub name: String,
    pub path: String,
    pub origin: Origin,
    /// Every point read, where it shows with the corrections and the
    /// alignment chosen ([`ParsedAirfoil::placement`]), and the points kept
    /// there: worked out again when either changes.
    placed: PlacedPoints,
}

/// The points of a [`ReadReport`] where they go, and what they are of.
#[derive(Default)]
struct PlacedPoints {
    of: Option<(Vec<bool>, bool)>,
    /// Every point read, placed; the findings' indices point into it.
    points: Vec<Vec2>,
    /// The points kept, placed, and the decimals of those as read.
    loads: Vec<Vec2>,
    precision: i32,
}

impl ReadReport {
    /// The load window's report of `parsed`, read from `source`, placed as
    /// it was read.
    #[cfg(test)]
    pub fn new(parsed: ParsedAirfoil, source: &str, filename: &str, name: &str, path: &str, origin: Origin) -> Self {
        Self::placed_in(parsed, source, filename, name, path, origin, false)
    }

    /// The load window's report of `parsed`, read from `source`, to load
    /// aligned to its data with `align`.
    pub fn placed_in(parsed: ParsedAirfoil, source: &str, filename: &str, name: &str, path: &str, origin: Origin, align: bool) -> Self {
        let mut report = ReadReport {
            source: source.to_string(),
            accept: vec![true; parsed.cleanup.findings.len()],
            parsed,
            align,
            selected: None,
            current: 0,
            view: View::default(),
            filename: one_line(filename),
            name: name.to_string(),
            path: path.to_string(),
            origin,
            placed: PlacedPoints::default(),
        };
        report.place();
        report
    }

    /// The same, aligned to its data or not.
    pub fn aligned(mut self, align: bool) -> Self {
        self.align = align;
        self.place();
        self
    }

    pub fn findings(&self) -> &[Finding] {
        &self.parsed.cleanup.findings
    }

    /// The decimals the mistakes table writes coordinates with: those of the
    /// points kept with every correction, or of all the points read where
    /// these have more (a mistyped value shows its own). The latter alone can
    /// be fewer than the outline's: a mark in e-notation caps them
    /// ([`ParsedAirfoil::read_precision`]).
    pub fn table_decimals(&self) -> usize {
        self.parsed.read_precision().max(self.parsed.precision).clamp(0, 12) as usize
    }

    /// What the preview frames: the points that load, and of the removed
    /// ones those within the size of their box from it, so that a mark far
    /// off does not shrink the airfoil to a dot.
    fn frame(&self) -> Option<egui_plot::PlotBounds> {
        let loads = crate::plots::bounds_of(self.loads().iter().map(|q| [q.x, q.y]))?;
        let (lo, hi) = (loads.min(), loads.max());
        let size = loads.width().max(loads.height());
        let near = |q: &[f64; 2]| (0..2).all(|k| lo[k] - size <= q[k] && q[k] <= hi[k] + size);
        crate::plots::bounds_of(self.placed_points().iter().map(|q| [q.x, q.y]).filter(near))
    }

    /// Whether the reader found mistakes: the window lists them.
    pub fn has_mistakes(&self) -> bool {
        !self.findings().is_empty()
    }

    /// The window's title.
    pub fn title(&self) -> &'static str {
        if self.has_mistakes() {
            i18n::s("dialogs-read-title-mistakes")
        } else if self.origin == Origin::Pasted {
            i18n::s("dialogs-read-title-paste")
        } else {
            i18n::s("dialogs-read-title-open")
        }
    }

    /// Every point read, where it goes as the airfoil loads now.
    pub fn placed_points(&self) -> &[Vec2] {
        &self.placed.points
    }

    /// The points kept, where they show once loaded.
    pub fn loads(&self) -> &[Vec2] {
        &self.placed.loads
    }

    /// The points that load, as they were read with the corrections
    /// checked, and their decimals: those of the preview where it shows
    /// them so already, else worked out now.
    pub fn take_loads(&mut self) -> (Vec<Vec2>, i32) {
        if self.align || self.placed.of.as_ref() != Some(&(self.accept.clone(), false)) {
            return self.parsed.with_corrections(&self.accept, LoadFrame::default());
        }
        // Taken: worked out again where they are asked for again.
        self.placed.of = None;
        (std::mem::take(&mut self.placed.loads), self.placed.precision)
    }

    /// Places the points again where the corrections or the alignment
    /// changed. Where that moves them, the preview follows: zoomed to the
    /// mistake it shows, else the whole airfoil.
    fn place(&mut self) {
        let of = (self.accept.clone(), self.align);
        if self.placed.of.as_ref() == Some(&of) {
            return;
        }
        let (loads, placement, precision) = self.parsed.placed(&self.accept, LoadFrame::aligned(self.align));
        let points: Vec<Vec2> = self.parsed.read_points.iter().map(|&q| placement.apply(q)).collect();
        let moved = self.placed.of.is_some() && points != self.placed.points;
        self.placed = PlacedPoints { loads, precision, points, of: Some(of) };
        if moved {
            match self.selected {
                Some(i) => self.zoom_to(i),
                None => self.view.follow = true,
            }
        }
    }

    /// Selects finding `i` and zooms the preview to it; of the selected one,
    /// lets it go and shows the whole airfoil.
    pub fn toggle_selected(&mut self, i: usize) {
        self.place();
        self.selected = if self.selected == Some(i) { None } else { Some(i) };
        self.current = i;
        match self.selected {
            Some(i) => self.zoom_to(i),
            None => self.view.follow = true,
        }
    }

    /// Zooms the preview to finding `i`: its points and the neighbours
    /// within a tenth of the airfoil, at least 2 % of the airfoil across;
    /// where no other point is that near, with the points beside it in the
    /// file; a tenth of that more on each side, so that a mistake at the
    /// edge of what is framed (a point that sticks out of the outline) stays
    /// clear of the frame and what stands on it. The points are where they
    /// load.
    fn zoom_to(&mut self, i: usize) {
        let points = &self.placed.points;
        let xy = |k: usize| [points[k].x, points[k].y];
        let Some(all) = crate::plots::bounds_of(points.iter().map(|q| [q.x, q.y])) else { return };
        let span = all.width().max(all.height());
        let f = &self.parsed.cleanup.findings[i];
        let own = crate::plots::bounds_of(f.removes.iter().map(|&k| xy(k))).expect("a finding removes points");
        let centre = own.center();
        let near = |k: usize| ((points[k].x - centre.x).hypot(points[k].y - centre.y)) <= 0.1 * span;
        let (first, last) = (f.removes[0], *f.removes.last().unwrap());
        let neighbours = (first.saturating_sub(3)..=(last + 3).min(points.len() - 1)).filter(|&k| near(k));
        let boxed = |with: &[usize]| {
            let b = crate::plots::bounds_of(f.removes.iter().chain(with).map(|&k| xy(k))).expect("not empty");
            let c = b.center();
            let (w, h) = (b.width().max(0.02 * span) / 2.0, b.height().max(0.02 * span) / 2.0);
            egui_plot::PlotBounds::from_min_max([c.x - w, c.y - h], [c.x + w, c.y + h])
        };
        let mut b = boxed(&neighbours.collect::<Vec<_>>());
        // A mistake far from every other point (a mistyped point inside the
        // airfoil) would show alone, with nothing to say where it belongs:
        // then with the points beside it in the file's order, the outline
        // it leaves and comes back to.
        let inside = |k: usize| points[k].x >= b.min()[0] && points[k].x <= b.max()[0] && points[k].y >= b.min()[1] && points[k].y <= b.max()[1];
        if !(0..points.len()).any(|k| !f.removes.contains(&k) && inside(k)) {
            let beside: Vec<usize> = first.checked_sub(1).into_iter().chain((last + 1 < points.len()).then_some(last + 1)).collect();
            b = boxed(&beside);
        }
        let pad = |lo: f64, hi: f64| (lo - 0.1 * (hi - lo), hi + 0.1 * (hi - lo));
        let ((x0, x1), (y0, y1)) = (pad(b.min()[0], b.max()[0]), pad(b.min()[1], b.max()[1]));
        self.view.show_part(egui_plot::PlotBounds::from_min_max([x0, y0], [x1, y1]), self.frame());
    }

    /// How it loads with the corrections chosen and the alignment.
    pub(crate) fn loading(&self) -> Loading {
        Loading { origin: self.origin, made: self.accept.iter().filter(|a| **a).count(), all: self.accept.len(), aligned: self.align }
    }
}

/// The load window's title for several files.
fn load_many_title() -> &'static str {
    i18n::s("dialogs-load-many-title")
}

/// The title of the dialog that shows how far the files for it are read.
/// Not the load window's: a dialog keeps its place by its title, and the
/// load window opens anew, centred at its own size.
fn reading_airfoils_title() -> &'static str {
    i18n::s("dialogs-reading-airfoils-title")
}

/// A file of several that could not be read at all: listed with why, and
/// not loaded.
pub struct Unread {
    /// The file's name.
    pub source: String,
    /// Why, a sentence that names the file.
    pub reason: String,
}

/// The load window for several files (opened together, a folder, a drop):
/// the list of the files at its left, then for the file selected in it what
/// the load window shows of one file, its preview and its mistakes with
/// their check boxes (each file keeps its own checks). Align to data is of
/// every file. Load loads every file that was read, Cancel none.
pub struct LoadMany {
    /// Every file, as listed: read, or why it could not be.
    pub files: Vec<Result<ReadReport, Unread>>,
    /// The file the window shows.
    pub selected: usize,
    /// Every airfoil loads aligned to its data.
    pub align: bool,
    /// The height of the column right of the list, the tallest drawn yet:
    /// the list is as tall.
    column: f32,
    /// The list's rows and the widths of its columns, made once: the
    /// files do not change while the window is open.
    list: Option<FileList>,
    /// The line under the list ([`Self::told`]), made once too.
    told: Option<String>,
}

/// The rows of the load window's list, and the widths of its points and
/// mistakes columns (as wide as their widest text).
struct FileList {
    lines: Vec<FileLine>,
    points_width: f32,
    mistakes_width: f32,
}

/// A row of the load window's list: the file's name, its points and the
/// count of its mistakes as they are drawn, its tooltip, and whether it was
/// read.
struct FileLine {
    name: String,
    points: String,
    mistakes: String,
    tip: String,
    read: bool,
}

impl LoadMany {
    /// The window for `files`, every one aligned to its data or none.
    pub fn new(files: Vec<Result<ReadReport, Unread>>, align: bool) -> Self {
        let files = files.into_iter().map(|f| f.map(|r| r.aligned(align))).collect();
        let mut many = LoadMany { files, selected: 0, align, column: 0.0, list: None, told: None };
        many.told = many.told();
        many
    }

    /// How many of the files were read: the airfoils Load loads.
    pub fn readable(&self) -> usize {
        self.files.iter().filter(|f| f.is_ok()).count()
    }

    /// Shows file `i` (in range), placed as every file is.
    pub fn select(&mut self, i: usize) {
        self.selected = i.min(self.files.len().saturating_sub(1));
        let align = self.align;
        if let Some(Ok(r)) = self.files.get_mut(self.selected) {
            if r.align != align {
                r.align = align;
                r.place();
            }
        }
    }

    /// The file shown, where it was read.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn report(&self) -> Option<&ReadReport> {
        self.files.get(self.selected).and_then(|f| f.as_ref().ok())
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn report_mut(&mut self) -> Option<&mut ReadReport> {
        self.files.get_mut(self.selected).and_then(|f| f.as_mut().ok())
    }

    /// How many of the files have mistakes and how many were not read, of
    /// the whole list, which may be longer than what shows of it: "3 files
    /// have mistakes, 1 was not read"; nothing where neither.
    fn told(&self) -> Option<String> {
        let mistakes = self.files.iter().filter(|f| f.as_ref().is_ok_and(|r| !r.findings().is_empty())).count();
        let unread = self.files.len() - self.readable();
        let id = match (mistakes, unread) {
            (0, 0) => return None,
            (_, 0) => "dialogs-files-with-mistakes",
            (0, _) => "dialogs-files-not-read",
            _ => "dialogs-files-with-mistakes-and-not-read",
        };
        Some(i18n::tf(id, &[("mistakes", i18n::count(mistakes)), ("unread", i18n::count(unread))]))
    }

    /// The window's Load button: "Load 3 airfoils".
    pub fn load_label(&self) -> String {
        i18n::tf("dialogs-load-airfoils", &[("count", i18n::count(self.readable()))])
    }
}

/// New NACA airfoil: the digits, the points a side, the trailing edge; the
/// decoded airfoil's outline, drawn once per digits and trailing edge.
pub struct Naca {
    pub code: String,
    pub per_side: usize,
    pub closed: bool,
    outline: Option<((String, bool), Vec<egui::Pos2>)>,
}

/// The Preferences window (design language, Dialogs): Appearance, Motion and
/// Runs. Changes apply at once; it is not modal, so the theme is judged on the
/// window itself.
pub struct Preferences {
    /// A temperature dragged to, applied a moment later.
    pending: Option<(i32, Instant)>,
    slider: i32,
    /// Asked for again while open: it comes to the front, its first
    /// control taking the keys.
    raise: bool,
}

/// The Keyboard shortcuts window: its filter, and whether it was asked
/// for again while open (it comes to the front with the keys).
#[derive(Default)]
pub struct Shortcuts {
    pub filter: String,
    raise: bool,
}

/// An open dialog.
pub enum Dialog {
    Confirm(Confirm),
    ReadReport(ReadReport),
    /// The load window for several files.
    LoadMany(LoadMany),
    Naca(Naca),
    /// Export CAD: the choices, and the chord of the airfoil it writes, in
    /// the units of its points. (Neither the airfoil nor the mix changes
    /// while the dialog is open.)
    Cad(CadChoice, f64),
    PointsPerSide { value: usize },
    /// About SplineAirfoilDesigner: whether its font licence is shown.
    About { licence: bool },
    /// A project being read: how far it is, and Cancel.
    Opening(crate::actions::Opening),
    /// A project being saved: how far it is, and Cancel.
    Saving(crate::actions::Saving),
    /// Airfoil files being read for the load window: how far it is, and
    /// Cancel.
    ReadingAirfoils(crate::actions::ReadingAirfoils),
    /// The splines of the selected runs being saved: how far it is, and
    /// Cancel.
    SavingSplines(crate::actions::SavingSplines),
    /// A newer release: what changed, and its download.
    #[cfg(not(target_arch = "wasm32"))]
    Update(crate::update::UpdateDialog),
    /// Cancel asked of a job of several fits (a sweep, the fits of several
    /// airfoils, a tolerance search): how far it is, Cancel sweep (Cancel
    /// fitting, Cancel search) or Keep fitting. The job goes on while it
    /// asks; it closes when the job ends.
    CancelJob,
}

impl Dialog {
    pub fn naca(store: &Store) -> Self {
        Dialog::Naca(Naca {
            code: store.string("naca_code", "2412"),
            per_side: store.int("naca_points", 81).clamp(10, NACA_POINTS as i64) as usize,
            closed: store.bool("naca_closed_te", true),
            outline: None,
        })
    }

    pub fn cad(store: &Store, chord: f64) -> Self {
        let units = store.string("cad_units", "mm");
        let choice = CadChoice {
            format: (store.int("cad_format", 0).clamp(0, 2)) as usize,
            units: CAD_UNITS.into_iter().find(|u| *u == units).unwrap_or("mm"),
            scale: store.float("cad_scale", 1.0).max(1e-6),
            merge: store.bool("cad_merge", false),
            close_te: store.bool("cad_close_te", true),
        };
        Dialog::Cad(choice, chord)
    }

    pub fn points_per_side(value: usize) -> Self {
        Dialog::PointsPerSide { value }
    }

    pub fn about() -> Self {
        Dialog::About { licence: false }
    }
}

impl Preferences {
    pub fn new(app: &App) -> Self {
        Preferences { pending: None, slider: app.temperature, raise: false }
    }
}

/// What a dialog's buttons asked for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Answer {
    /// None was pressed.
    Open,
    /// The first: what the dialog is for.
    Accept,
    /// One between: another way.
    Other,
    /// The last: Cancel or Close.
    Reject,
}

/// The licence of the B612 typeface, which travels with it: shown in the
/// About window, so every copy of the app carries it, a lone executable too.
pub const FONT_LICENCE: &str = include_str!("../assets/fonts/OFL-B612.txt");

/// [`FONT_LICENCE`] as the About window wraps it: the lines of a paragraph,
/// which the file breaks at a width of its own, are joined. A rule and a
/// heading (a first line without a small letter) stay lines of their own.
pub fn font_licence() -> &'static str {
    static SHOWN: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        let mut shown = String::new();
        // Whether the line before is blank or a rule, and whether the next
        // starts a line.
        let (mut above, mut starts) = (true, true);
        for line in FONT_LICENCE.lines() {
            let rule = !line.contains(char::is_alphabetic);
            if !shown.is_empty() {
                shown.push(if starts || rule { '\n' } else { ' ' });
            }
            shown.push_str(line);
            starts = rule || above && !line.contains(char::is_lowercase);
            above = rule;
        }
        shown
    });
    &SHOWN
}

/// The app's one line, in the About window.
fn about_line() -> &'static str {
    i18n::s("dialogs-about-line")
}
/// Where the source is.
pub const SOURCE: &str = "https://github.com/marc-frank/SplineAirfoilDesigner";

/// Whether a dialog keeps the main window waiting (a modal one, over the
/// scrim) or lets it be used (Preferences, Keyboard shortcuts).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Host {
    Modal,
    Modeless,
}

/// How a dialog opens: its title, width and host, whether its first
/// control takes the focus (a dialog without a form gives it to a button
/// itself, by `focus_here` before it), and whether it is to come to the
/// front and take the keys again (a window open already, asked for again).
/// `key` is what the dialog keeps its state by (its place, its focus):
/// the title, or a name that stays when the language changes, for a
/// window the main window asks about ([`modeless_has_keys`]).
struct Spec<'a> {
    title: &'a str,
    key: &'a str,
    width: f32,
    host: Host,
    focus_first: bool,
    raise: bool,
}

impl<'a> Spec<'a> {
    fn modal(title: &'a str, width: f32) -> Self {
        Spec { title, key: title, width, host: Host::Modal, focus_first: true, raise: false }
    }

    /// A window that leaves the main window live, titled `title`, kept by
    /// `key`.
    fn modeless(key: &'a str, title: &'a str, width: f32) -> Self {
        Spec { title, key, width, host: Host::Modeless, focus_first: true, raise: false }
    }

    fn focus_later(mut self) -> Self {
        self.focus_first = false;
        self
    }

    fn raised(mut self, raise: bool) -> Self {
        self.raise = raise;
        self
    }
}

/// The keys of the windows that leave the main window live (their titles
/// in English, which they keep in every language).
pub const PREFERENCES: &str = "Preferences";
pub const SHORTCUTS: &str = "Keyboard shortcuts";

/// Where a dialog keeps the pass it was last shown in.
fn shown_id(title: &str) -> egui::Id {
    egui::Id::unique(("dialog_shown", title))
}

/// Where a dialog keeps the place it was given when it opened.
fn placed_id(title: &str) -> egui::Id {
    egui::Id::unique(("dialog_placed", title))
}

/// Where a modeless window inside the main window keeps whether its own
/// widget had the keys at the end of its last frame.
fn had_keys_id(title: &str) -> egui::Id {
    egui::Id::unique(("dialog", title)).with("had_keys")
}

/// Where the dialog being drawn says whether Enter is its own: always for
/// a modal dialog or a window of its own; for a modeless window inside the
/// main window, which shares the main window's keys, only while one of its
/// widgets has them.
fn enter_ours_id() -> egui::Id {
    egui::Id::unique("dialog_enter_ours")
}

/// Whether the dialog was shown in the pass before this one (or in this
/// one): it is open, not opening.
fn shown_lately(ctx: &egui::Context, title: &str) -> bool {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<u64>(shown_id(title))).is_some_and(|seen| seen + 1 >= pass)
}

/// Forgets what a dialog decided when it opened (where it is, which control
/// had the focus first): opened again, it decides them anew.
fn forget_opening(ctx: &egui::Context, title: &str) {
    ctx.data_mut(|d| {
        d.remove::<u8>(opened_id(title));
        d.remove::<(f32, bool)>(placed_id(title));
        d.remove::<Placed>(placed_id(title));
        d.remove::<u64>(shown_id(title));
        d.remove::<bool>(had_keys_id(title));
    });
}

/// Whether Preferences or Keyboard shortcuts, inside the main window (the
/// browser; under test), has the keys: the main window then leaves Esc and
/// F1 to it. (On the desktop each is a window of its own, with its own
/// keys.)
pub fn modeless_has_keys(ctx: &egui::Context, title: &str) -> bool {
    ctx.embed_viewports() && shown_lately(ctx, title) && ctx.data(|d| d.get_temp::<bool>(had_keys_id(title))).unwrap_or(false)
}

/// Whether one of the two windows that leave the main window live has the
/// keys inside it ([`modeless_has_keys`]).
pub fn own_window_has_keys(ctx: &egui::Context) -> bool {
    modeless_has_keys(ctx, PREFERENCES) || modeless_has_keys(ctx, SHORTCUTS)
}

/// Where the height a dialog's body may take is kept for its content.
fn room_id() -> egui::Id {
    egui::Id::unique("dialog_room")
}

/// The height a dialog's body may take: the main window's, less what the
/// dialog keeps free around it. Parts that scroll (release notes, a
/// licence, the mistakes' preview) take what is left of it.
fn room(ui: &Ui) -> f32 {
    ui.ctx().data(|d| d.get_temp(room_id())).unwrap_or(f32::INFINITY)
}

/// A dialog as its spec says: its `content`, then its `foot`, the row of
/// buttons, which returns the answer. Closing the window or Escape rejects.
fn open_dialog(ctx: &egui::Context, p: &Palette, spec: Spec, content: impl FnOnce(&mut Ui), foot: impl FnOnce(&mut Ui) -> Answer) -> Answer {
    let main_height = ctx.input(|i| i.viewport().inner_rect.map(|r| r.height())).unwrap_or_else(|| ctx.content_rect().height());
    let inset = size::INSET;
    let title = spec.key.to_string();
    // Not shown in the pass before: it opens now, and finds its place and
    // its first control anew. Asked for again while open, it gives its
    // first control the keys again.
    let opens = !shown_lately(ctx, &title);
    if opens {
        forget_opening(ctx, &title);
        // The main window takes no input behind a modal dialog: a menu
        // open there would keep reading its items' letters.
        if spec.host == Host::Modal {
            egui::Popup::close_all(ctx);
        }
    } else if spec.raise {
        ctx.data_mut(|d| d.remove::<u8>(opened_id(&title)));
    }
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(shown_id(&title), pass));
    let answer = if ctx.embed_viewports() {
        // The keys pressed before it was there, as the Enter that chose the
        // menu item that opens it, are the main window's, not an answer.
        if opens {
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { .. })));
        }
        // The title as the first line, and the gap under it.
        let title = typeface::TITLE_LINE + size::LABEL_GAP;
        let room = ctx.content_rect().height() - size::DIALOG_CLEARANCE - 2.0 * inset - title;
        ctx.data_mut(|d| d.insert_temp(room_id(), room));
        embedded(ctx, p, spec, content, foot)
    } else {
        ctx.data_mut(|d| d.insert_temp(room_id(), main_height - size::DIALOG_CLEARANCE - 2.0 * inset));
        in_window(ctx, p, spec, content, foot)
    };
    ctx.data_mut(|d| d.insert_temp(enter_ours_id(), true));
    if !matches!(answer, Answer::Open) {
        // Opened again, it is placed and focused again.
        forget_opening(ctx, &title);
    }
    answer
}

/// The frame of a dialog drawn inside the window: the sheet, a rule border,
/// the dialog radius and the level-2 shadow.
fn dialog_frame(ctx: &egui::Context, p: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.sheet)
        .stroke(egui::Stroke::new(1.0, p.rule))
        .corner_radius(egui::CornerRadius::same(size::DIALOG_RADIUS))
        .shadow(ctx.global_style().visuals.window_shadow)
        .inner_margin(egui::Margin::same(size::INSET as i8))
}

/// The body of a dialog, `width` wide: its spacing, the focus for its
/// first control, its content and, a group's gap under it, its foot.
fn body(ui: &mut Ui, spec: &Spec, content: impl FnOnce(&mut Ui), foot: impl FnOnce(&mut Ui) -> Answer) -> Answer {
    ui.set_width(spec.width - 2.0 * size::INSET);
    ui.spacing_mut().item_spacing.y = size::CONTROL_GAP;
    if spec.focus_first {
        focus_here(ui, spec.key);
    }
    content(ui);
    group_gap(ui);
    foot(ui)
}

/// A dialog inside the main window (the browser; under test): a modal over
/// the scrim, or a window that leaves the main window live. Its content
/// scrolls where the main window is too low for it; its foot stays under it.
fn embedded(ctx: &egui::Context, p: &Palette, spec: Spec, content: impl FnOnce(&mut Ui), foot: impl FnOnce(&mut Ui) -> Answer) -> Answer {
    let id = egui::Id::unique(("dialog", spec.key));
    let frame = dialog_frame(ctx, p);
    let titled = |ui: &mut Ui| {
        // The title, Title Bold at the left, then the body 8 below it.
        let title = RichText::new(spec.title).font(crate::fonts::bold_id(typeface::TITLE)).color(p.ink);
        ui.add(egui::Label::new(title).selectable(false));
        ui.add_space(size::LABEL_GAP - ui.spacing().item_spacing.y);
        // The foot as tall as it was drawn last: some hold a reason too.
        let foot_id = id.with("foot");
        let under = size::INSET + ui.data(|d| d.get_temp(foot_id)).unwrap_or(size::CONTROL_HEIGHT);
        let most = (room(ui) - under).max(0.0);
        let area = egui::ScrollArea::vertical().id_salt("dialog_body").max_height(most).min_scrolled_height(most).auto_shrink([false, true]);
        let foot = |ui: &mut Ui| {
            let top = ui.cursor().top();
            let answer = foot(ui);
            let tall = ui.min_rect().bottom() - top;
            ui.data_mut(|d| d.insert_temp(foot_id, tall));
            answer
        };
        let scrolling = |ui: &mut Ui| {
            area.show(ui, |ui| {
                content(ui);
                widgets::keys_into_view(ui);
            });
        };
        body(ui, &spec, scrolling, foot)
    };
    // Placed once: centred as it opens (the first frame only measures it),
    // then its top stays where it is and it grows or shrinks downward, so
    // nothing moves under the caret or the pointer as its content changes
    // (egui keeps it inside the window).
    let screen = ctx.content_rect();
    let placed_id = placed_id(spec.key);
    let placed: Option<(f32, bool)> = ctx.data(|d| d.get_temp(placed_id));
    let mut sizing = false;
    let (mut answer, rect) = match spec.host {
        Host::Modal => {
            let area = match placed {
                Some((top, _)) => egui::Modal::default_area(id).anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, top - screen.top())),
                None => egui::Modal::default_area(id),
            };
            let shown = egui::Modal::new(id).area(area).backdrop_color(p.scrim).frame(frame).show(ctx, |ui| {
                sizing = ui.is_sizing_pass();
                titled(ui)
            });
            (shown.inner, Some(shown.response.rect))
        }
        Host::Modeless => {
            let window = egui::Window::new(spec.title).id(id).title_bar(false).auto_sized().collapsible(false).frame(frame);
            let window = match placed {
                None => window.pivot(egui::Align2::CENTER_CENTER).current_pos(screen.center()),
                Some((top, false)) => window.pivot(egui::Align2::CENTER_TOP).current_pos(egui::pos2(screen.center().x, top)),
                // Where it is, or where it was dragged to.
                Some((_, true)) => window.pivot(egui::Align2::CENTER_TOP),
            };
            if let (true, Some(_)) = (spec.raise, placed) {
                ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, id));
            }
            let had_keys = had_keys_id(spec.key);
            let shown = window.show(ctx, |ui| {
                sizing = ui.is_sizing_pass();
                // Esc closes it while it has the keys: egui takes the
                // focus away on Esc before the window is drawn, so
                // whether it had them is kept from the frame before.
                let had = ui.ctx().data(|d| d.get_temp::<bool>(had_keys)).unwrap_or(false);
                let escape = had && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
                // Enter, likewise, is its own only while it has the keys
                // (a field that takes Enter gives them up as it does).
                let enter = had || widget_has_keys(ui);
                ui.ctx().data_mut(|d| d.insert_temp(enter_ours_id(), enter));
                let answer = titled(ui);
                let ours = widget_has_keys(ui);
                ui.ctx().data_mut(|d| d.insert_temp(had_keys, ours));
                if escape { Answer::Reject } else { answer }
            });
            let rect = shown.as_ref().map(|s| s.response.rect);
            (shown.and_then(|s| s.inner).unwrap_or(Answer::Open), rect)
        }
    };
    match (placed, rect) {
        (None, Some(rect)) if !sizing => {
            ctx.data_mut(|d| d.insert_temp(placed_id, (rect.top(), false)));
        }
        (Some((top, false)), _) => {
            ctx.data_mut(|d| d.insert_temp(placed_id, (top, true)));
        }
        _ => {}
    }
    if spec.host == Host::Modal && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        answer = Answer::Reject;
    }
    answer
}

/// Whether the widget with the keys is one of this `ui`'s layer (a window
/// inside the main window has the keys).
fn widget_has_keys(ui: &Ui) -> bool {
    layer_with_keys(ui.ctx()) == Some(ui.layer_id())
}

/// The layer of the widget with the keys. (Its layer alone: on a click
/// elsewhere, reading a control's response takes the keys from it, also
/// where they were given to it since.)
pub(crate) fn layer_with_keys(ctx: &egui::Context) -> Option<egui::LayerId> {
    let id = ctx.memory(|m| m.focused())?;
    ctx.viewport(|v| v.this_pass.widgets.get(id).or_else(|| v.prev_pass.widgets.get(id)).map(|w| w.layer_id))
}

/// A dialog in a window of its own, `width` wide; its height follows the
/// content. Its first frame measures it, hidden; then it shows, centred on
/// the main window, and takes the keys. From then on it stays where the
/// user puts it and grows downward, moving up only by what of its growth
/// would reach past the main window's lower end ([`moved_up`]). A modal
/// one stays in front of the main window (which takes no input behind it,
/// so a click there brings the dialog back to the front); one asked for
/// again comes to the front.
fn in_window(ctx: &egui::Context, p: &Palette, spec: Spec, content: impl FnOnce(&mut Ui), foot: impl FnOnce(&mut Ui) -> Answer) -> Answer {
    let width = spec.width;
    let placed_id = placed_id(spec.key);
    let placed: Option<Placed> = ctx.data(|d| d.get_temp(placed_id));
    let (main_inner, main_outer, main_focused, main_minimized, main_scale) = ctx.input(|i| {
        let v = i.viewport();
        (v.inner_rect, v.outer_rect, v.focused == Some(true), v.minimized == Some(true), v.native_pixels_per_point)
    });
    let main_height = main_inner.map_or_else(|| ctx.content_rect().height(), |r| r.height());
    // No taskbar button of its own: the dialog belongs to the main window.
    let mut builder = egui::ViewportBuilder::default()
        .with_title(spec.title)
        .with_resizable(false)
        .with_minimize_button(false)
        .with_maximize_button(false)
        .with_taskbar(false);
    builder = match placed {
        // Hidden while the main window is minimized, shown with it again.
        Some(placed) => {
            let builder = builder.with_inner_size([width, placed.height]).with_visible(!main_minimized);
            match placed.at {
                // Until it is shown, the place it opens at, and none after:
                // a place asked for would take it back from where the user
                // dragged it. It is in the main window's points; the dialog's
                // window takes it in its own, which differ on a monitor of
                // another scale.
                Some(at) => builder.with_position(at * scale_ratio(main_scale, placed.scale)),
                None => builder,
            }
        }
        // Measured hidden in a window as tall as the dialog may grow: a part
        // that scrolls takes the height it will have (egui keeps a scroll
        // area within the room the window gives it), so the dialog is
        // centred at its own height, not grown downward from a short one.
        None => builder.with_inner_size([width, (main_height - size::DIALOG_CLEARANCE).max(size::DIALOG_TEXT_MIN)]).with_visible(false),
    };
    let (title, modal, raise) = (spec.key, spec.host == Host::Modal, spec.raise);
    let mut parts = Some((content, foot));
    let sheet = p.sheet;
    ctx.show_viewport_immediate(egui::ViewportId::from_hash_of(("dialog", title)), builder, |ui, _class| {
        // Closed by its window's X, it closes as by its Close or Cancel
        // button: the control with the keys gives them up before the
        // content is drawn, so a number field takes what was typed into it
        // (Preferences applies it; a dialog that cancels drops it with
        // itself). It closes also while a field holds a text it cannot
        // read, which holds back Preferences' Close (its default button):
        // the text goes with the dialog.
        let closing = ui.input(|i| i.viewport().close_requested());
        if closing {
            widgets::give_up_keys(ui.ctx());
        }
        widgets::click_takes_keys(ui.ctx());
        let mut answer = Answer::Open;
        let frame = egui::Frame::new().fill(sheet).inner_margin(egui::Margin::same(size::INSET as i8));
        let used = frame
            .show(ui, |ui| {
                if let Some((content, foot)) = parts.take() {
                    answer = body(ui, &spec, content, foot);
                }
                ui.min_rect().height()
            })
            .inner;
        let height = (used + 2.0 * size::INSET).ceil();
        let scale = ui.input(|i| i.viewport().native_pixels_per_point);
        let next = match placed {
            // Measured: centred on the main window, shown from the next frame.
            None => Placed { at: centred_on(main_inner, main_outer, egui::vec2(width, height)), height, shown: false, scale },
            Some(placed) => Placed { at: placed.at.filter(|_| main_minimized), height, shown: !main_minimized, scale },
        };
        if let Some(grows) = placed.filter(|placed| placed.at.is_none()).map(|placed| height - placed.height) {
            let (inner, outer) = ui.input(|i| (i.viewport().inner_rect, i.viewport().outer_rect));
            if let (Some(inner), Some(outer), Some(main)) = (inner, outer, main_outer) {
                // The main window's place in the dialog window's points.
                let main = main * scale_ratio(main_scale, scale);
                let up = moved_up(outer, height + outer.height() - inner.height(), grows, main);
                if up > 0.0 {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::OuterPosition(outer.min - egui::vec2(0.0, up)));
                }
            }
        }
        if placed != Some(next) {
            ui.ctx().data_mut(|d| d.insert_temp(placed_id, next));
            ui.ctx().request_repaint();
        }
        // Shown for the first time, or asked for again: it takes the keys
        // (not while hidden, being measured).
        let first_shown = placed.is_some_and(|placed| !placed.shown) && !main_minimized;
        let raised = modal && ui.ctx().data_mut(|d| d.remove_temp::<bool>(raise_modal_id())).is_some();
        if placed.is_some() && ((modal && main_focused) || raise || raised || first_shown) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if closing {
            answer = Answer::Reject;
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            answer = Answer::Reject;
        }
        answer
    })
}

fn raise_modal_id() -> egui::Id {
    egui::Id::unique("raise_modal_dialog")
}

/// Brings the modal dialog's window to the front on its next frame (the
/// main window was told to close behind it).
pub fn raise_modal(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(raise_modal_id(), true));
}

/// A dialog in a window of its own: the outer top left it opens at, until
/// it is shown (where the main window's place is known), the height
/// measured, and whether it has been shown.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Placed {
    at: Option<egui::Pos2>,
    height: f32,
    shown: bool,
    /// The dialog window's own scale (its monitor's), as last drawn.
    scale: Option<f32>,
}

/// What a place in the main window's points is multiplied by to be the
/// same place in the points of a window of scale `dialog` (1 where either
/// scale is not known).
fn scale_ratio(main: Option<f32>, dialog: Option<f32>) -> f32 {
    match (main, dialog) {
        (Some(m), Some(d)) if m > 0.0 && d > 0.0 => m / d,
        _ => 1.0,
    }
}

/// How far up a dialog's window at `outer`, `height` tall with its frame
/// once it has grown by `grows`, moves to end no lower than the main
/// window at `main`: by no more than it grows, so that one the user put
/// past that end stays as far past it, and not above the main window's top.
fn moved_up(outer: egui::Rect, height: f32, grows: f32, main: egui::Rect) -> f32 {
    let past = outer.top() + height - main.bottom();
    past.min(grows).min(outer.top() - main.top()).max(0.0)
}

/// The outer position that centres a window of `inner` size on the main
/// window, whose inner and outer rectangles are given (screen points). The
/// dialog's frame is taken to be as wide as the main window's.
fn centred_on(main_inner: Option<egui::Rect>, main_outer: Option<egui::Rect>, inner: egui::Vec2) -> Option<egui::Pos2> {
    let (main_inner, main_outer) = (main_inner?, main_outer?);
    let border = main_inner.min - main_outer.min;
    Some((main_inner.center() - inner / 2.0 - border).round())
}

/// Where a dialog keeps how many frames it has been open (up to three).
fn opened_id(title: &str) -> egui::Id {
    egui::Id::unique(("dialog_opened", title))
}

/// The anchor [`focus_here`] places, which has the focus until the control
/// after it takes it.
fn anchor_id(title: &str) -> egui::Id {
    opened_id(title).with("anchor")
}

/// Gives the control after this point the focus when the dialog opens
/// (Qt's dialogs give their first control the focus): an anchor here takes
/// the focus on the first frame and passes it on to the next control on
/// the second. A text field that takes it selects its text.
fn focus_here(ui: &mut Ui, title: &str) {
    let id = opened_id(title);
    let frames = ui.ctx().data(|d| d.get_temp::<u8>(id)).unwrap_or(0);
    if frames >= 3 {
        return;
    }
    // A window's first frame only measures it: nothing takes the focus.
    if ui.is_sizing_pass() {
        ui.ctx().request_repaint();
        return;
    }
    // The move is asked for before the anchor registers: the widget after
    // it then takes the focus.
    let anchor_id = anchor_id(title);
    if frames == 1 && ui.memory(|m| m.has_focus(anchor_id)) {
        ui.memory_mut(|m| m.move_focus(egui::FocusDirection::Next));
    }
    let anchor = egui::Rect::from_min_size(ui.cursor().min, egui::Vec2::ZERO);
    let anchor = ui.interact(anchor, anchor_id, egui::Sense::focusable_noninteractive());
    if frames == 0 {
        anchor.request_focus();
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, frames + 1));
    ui.ctx().request_repaint();
}

/// A button of a dialog: its label (the action and its object), whether it
/// is destructive or not available, and the width it keeps at least (a
/// label that changes with the form keeps the width of its longest form).
#[derive(Clone, Copy)]
struct Button<'a> {
    label: &'a str,
    destructive: bool,
    enabled: bool,
    width: f32,
    tooltip: &'a str,
}

impl<'a> Button<'a> {
    fn new(label: &'a str) -> Self {
        Button { label, destructive: false, enabled: true, width: 0.0, tooltip: "" }
    }

    fn destructive(mut self, destructive: bool) -> Self {
        self.destructive = destructive;
        self
    }

    fn enabled(mut self, enabled: bool, why_not: &'a str) -> Self {
        self.enabled = enabled;
        if !enabled {
            self.tooltip = why_not;
        }
        self
    }

    fn at_least(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    fn width(&self, ui: &Ui) -> f32 {
        button_width(ui, self.label).max(self.width)
    }
}

/// A button's width: its label, 12 each side, and at least 72.
fn button_width(ctx: &egui::Context, label: &str) -> f32 {
    widgets::push_button_width(ctx, label).max(size::DIALOG_BUTTON_MIN)
}

/// A question's width: `size::DIALOG_CONFIRM`, or what its row of buttons
/// needs where that is more.
fn question_width<'a>(ctx: &egui::Context, labels: impl IntoIterator<Item = &'a str>) -> f32 {
    let row = labels.into_iter().map(|l| button_width(ctx, l) + size::DIALOG_BUTTON_GAP).sum::<f32>() - size::DIALOG_BUTTON_GAP;
    (row + 2.0 * size::INSET).ceil().max(size::DIALOG_CONFIRM)
}

/// Paints a dialog button (design language, Dialogs): no fill and a 1-point
/// rule border, its label in ink; destructive, an alert border and label, the
/// alert tint under the pointer. The one Enter presses (the button with the
/// focus; else the dialog's default, unless the control with the keys answers
/// Enter itself) has a border of 1.5, ink or alert: its own border shows the
/// focus, no ring. True when pressed: clicked, or Enter while it is the default
/// and the control with the keys does not answer Enter itself
/// ([`widgets::answers_enter`]: a button, a link, an icon or a field's chevron
/// takes it as a click; a check box leaves it to the default). A window that
/// leaves the main window live takes Enter only while one of its own widgets
/// has the keys: elsewhere Enter is the main window's (or a dialog's over it).
/// The default does not act while a number field of the dialog holds a text it
/// cannot read ([`widgets::holds_unreadable`]): the field keeps it, with its
/// reason.
fn dialog_button(ui: &mut Ui, p: &Palette, button: &Button, default: bool) -> bool {
    let enabled = button.enabled && ui.is_enabled();
    let width = button.width(ui);
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, size::CONTROL_HEIGHT), sense);
    let focused = response.has_focus();
    widgets::answers_enter(ui, &response);
    let other = widgets::enter_answered_by_another(ui, response.id);
    let is_default = enabled && (focused || (default && !other));
    let (pressed, hovered) = (response.is_pointer_button_down_on(), response.hovered());
    let (fill, border, label) = match (enabled, button.destructive) {
        (false, _) => (None, p.rule, p.disabled),
        (true, true) if pressed => (Some(p.alert_pressed), p.alert, p.alert),
        (true, true) if hovered => (Some(p.alert_tint), p.alert, p.alert),
        (true, true) => (None, p.alert, p.alert),
        (true, false) if pressed => (Some(p.selected), p.edge, p.ink),
        (true, false) if hovered => (Some(p.hover), p.edge, p.ink),
        (true, false) => (None, p.rule, p.ink),
    };
    let (border, stroke) = match (is_default, button.destructive) {
        (true, true) => (p.alert, size::DEFAULT_BORDER),
        (true, false) => (p.ink, size::DEFAULT_BORDER),
        _ => (border, 1.0),
    };
    let radius = egui::CornerRadius::same(size::CONTROL_RADIUS);
    let painter = ui.painter();
    if let Some(fill) = fill {
        painter.rect_filled(rect, radius, fill);
    }
    painter.rect_stroke(rect, radius, egui::Stroke::new(stroke, border), egui::StrokeKind::Inside);
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, button.label, egui::FontId::proportional(typeface::BASE), label);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, button.label));
    let response = response.tip(if enabled { "" } else { button.tooltip });
    let enter_ours = ui.ctx().data(|d| d.get_temp::<bool>(enter_ours_id())).unwrap_or(true);
    let held = default && widgets::holds_unreadable(ui.ctx(), ui.layer_id());
    enabled && !held && (response.clicked() || (is_default && !focused && enter_ours && ui.input(|i| i.key_pressed(egui::Key::Enter))))
}

/// The buttons of a dialog, right-aligned in Windows order (the action
/// asked for, the alternatives, Cancel or Close), 8 apart; `default` is
/// the one Enter presses. `focus`: the dialog's title, when the default
/// button takes the focus as the dialog opens (a dialog without a form).
/// The last button closes the dialog, also where it is the only one; the
/// first of several accepts.
fn buttons(ui: &mut Ui, p: &Palette, row: &[Button], default: Option<usize>, focus: Option<&str>) -> Answer {
    let mut answer = Answer::Open;
    let size = egui::vec2(ui.available_width(), size::CONTROL_HEIGHT);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = size::DIALOG_BUTTON_GAP;
        let widths: f32 = row.iter().map(|b| b.width(ui)).sum::<f32>() + size::DIALOG_BUTTON_GAP * row.len().saturating_sub(1) as f32;
        ui.add_space((ui.available_width() - widths).max(0.0));
        for (k, button) in row.iter().enumerate() {
            if let (Some(title), true) = (focus, Some(k) == default) {
                focus_here(ui, title);
            }
            if dialog_button(ui, p, button, Some(k) == default) {
                answer = match k {
                    _ if k + 1 == row.len() => Answer::Reject,
                    0 => Answer::Accept,
                    _ => Answer::Other,
                };
            }
        }
    });
    answer
}

/// The sentence that says what is happening or being asked: Reading, ink,
/// at most 440 wide (about 64 characters a line).
fn sentence(ui: &mut Ui, p: &Palette, text: &str) {
    sentence_in(ui, p, text, 0);
}

/// A sentence that keeps the room of `lines` lines however many it takes,
/// so the form under it stays where it is as it changes (New NACA
/// airfoil's, said as the digits are typed).
fn sentence_in(ui: &mut Ui, p: &Palette, text: &str, lines: usize) {
    let width = ui.available_width().min(size::DIALOG_MEASURE);
    let text = RichText::new(text).size(typeface::READING).line_height(Some(typeface::READING_LINE)).color(p.ink);
    let room = egui::vec2(width, lines as f32 * typeface::READING_LINE);
    ui.allocate_ui_with_layout(egui::vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_min_size(room);
        ui.add(egui::Label::new(text).wrap());
    });
}

/// The gap between a dialog's groups: the sentence, the form, the buttons.
fn group_gap(ui: &mut Ui) {
    ui.add_space(size::INSET - ui.spacing().item_spacing.y);
}

/// A row of a dialog's form: the label in a column of 112, then the
/// control, which has the rest of the row.
fn row<R>(ui: &mut Ui, p: &Palette, label: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    widgets::labelled_row(ui, p, label, size::DIALOG_LABEL, true, control)
}

/// A note under a control: Micro, in pencil, 2 under it, in the control
/// column.
fn note(ui: &mut Ui, p: &Palette, text: &str) {
    ui.add_space(2.0 - ui.spacing().item_spacing.y);
    // As tall as its lines, not as a control (`Ui::horizontal`).
    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 0.0), Layout::left_to_right(Align::Min), |ui| {
        ui.add_space(size::DIALOG_LABEL + size::LABEL_GAP);
        ui.add(egui::Label::new(RichText::new(text).size(typeface::MICRO).line_height(Some(typeface::MICRO_LINE)).color(p.pencil)).wrap());
    });
}

/// Why the default button is not available: Micro pencil at the right,
/// over the buttons. Its line is kept while the button is available too,
/// so the buttons stay where they are under the pointer.
fn reason(ui: &mut Ui, p: &Palette, text: Option<&str>) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), typeface::MICRO_LINE), egui::Sense::hover());
    if let Some(text) = text {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(Layout::right_to_left(Align::Center)));
        child.label(RichText::new(text).size(typeface::MICRO).line_height(Some(typeface::MICRO_LINE)).color(p.pencil));
    }
}

/// The frame of a document scrolled in a dialog (release notes, a
/// licence): the sheet in a rule border, 8 round the text.
fn document_frame(p: &Palette) -> egui::Frame {
    egui::Frame::new().fill(p.sheet).stroke(egui::Stroke::new(1.0, p.rule)).inner_margin(size::LABEL_GAP)
}

/// A part of a dialog that scrolls, in `frame`: as tall as the window
/// leaves over the `below` that stands under it, `most` at most and
/// [`size::DIALOG_TEXT_MIN`] at least, from its first frame on; shorter
/// where its content is. `at_top`: it shows its top, whatever is asked to
/// scroll into view. While the dialog has the keys, Page Up and Page Down
/// move it by what is in view less a row, and Home and End to its ends,
/// unless a text field has the caret, whose keys these are.
fn scrolled(ui: &mut Ui, frame: egui::Frame, below: f32, most: f32, at_top: bool, add: impl FnOnce(&mut Ui)) {
    let left = room(ui) - ui.min_rect().height() - below - frame.total_margin().sum().y;
    let height = left.clamp(size::DIALOG_TEXT_MIN, most);
    let mut area = egui::ScrollArea::vertical().max_height(height).min_scrolled_height(height).auto_shrink([false, true]);
    if at_top {
        area = area.vertical_scroll_offset(0.0);
    }
    let ours = ui.data(|d| d.get_temp(enter_ours_id())).unwrap_or(true);
    let ends = ours && !ui.ctx().text_edit_focused();
    frame.show(ui, |ui| {
        area.show(ui, |ui| {
            add(ui);
            let (page, all) = (height - size::ROW_HEIGHT, ui.min_rect().height());
            let keys = [(egui::Key::PageUp, ours, page), (egui::Key::PageDown, ours, -page), (egui::Key::Home, ends, all), (egui::Key::End, ends, -all)];
            widgets::scroll_by_keys(ui, keys.into_iter().filter(|(_, takes, _)| *takes).map(|(key, _, by)| (key, by)));
        })
    });
}

/// A group head inside a dialog: Base Bold, 26 tall; the rect of its row,
/// for a tool at its right.
fn group_head(ui: &mut Ui, p: &Palette, title: &str) -> egui::Rect {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), size::CONTROL_HEIGHT), egui::Sense::hover());
    ui.painter().text(rect.left_center(), egui::Align2::LEFT_CENTER, title, crate::fonts::bold_id(typeface::BASE), p.ink);
    rect
}

/// `before`, then a file name, then `after`, in `font`, the name cut in
/// the middle where the whole does not fit `width`: the extension and the
/// last 8 characters of the stem stay ("Reading airfoil_libr…26_final
/// .splineairfoil"), so names that differ at their end stay apart.
fn cut_name(ui: &Ui, before: &str, name: &str, after: &str, font: &egui::FontId, width: f32) -> String {
    let whole = |name: &str| format!("{before}{name}{after}");
    if crate::fonts::layout_width(ui, &whole(name), font) <= width {
        return whole(name);
    }
    let chars: Vec<char> = name.chars().collect();
    let dot = name.rfind('.').filter(|&k| k > 0).map_or(chars.len(), |k| name[..k].chars().count());
    let kept = dot.saturating_sub(8);
    let tail: String = chars[kept..].iter().collect();
    let with = |n: usize| whole(&format!("{}…{tail}", chars[..n].iter().collect::<String>()));
    // The most characters of the stem's start that fit.
    let (mut lo, mut hi) = (0, kept);
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if crate::fonts::layout_width(ui, &with(mid), font) <= width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    with(lo)
}

/// `before`, then a folder's path, then `after`, in `font`, the path cut
/// from the left at a separator where the whole does not fit `width`
/// ([`widgets::cut_path`]: "Writing 30 spline files to …\Airfoils\splines").
fn cut_folder(ui: &Ui, before: &str, path: &str, after: &str, font: &egui::FontId, width: f32) -> String {
    let room = width - crate::fonts::layout_width(ui, &format!("{before}{after}"), font);
    format!("{before}{}{after}", widgets::cut_path(ui, path, font, room))
}

/// How a text that names something is cut to a width: [`cut_name`] or
/// [`cut_folder`].
type Cut = fn(&Ui, &str, &str, &str, &egui::FontId, f32) -> String;

/// The next frame of a dialog of work not done: at once where the window
/// does the work, a slice of time a frame; where threads do it, in a
/// slice's time, so the bar moves as often while the window waits idle.
fn repaint_while_working(ctx: &egui::Context, background: bool, slice: Duration) {
    if background {
        ctx.request_repaint_after(slice);
    } else {
        ctx.request_repaint();
    }
}

/// The dialog of work that shows how far it is (opening and saving a
/// project, reading airfoil files, saving spline files): what it is doing,
/// `doing` (the text before the object, the object, which `cut` shortens
/// where it is long, and the text after it), the bar at the share done, what
/// Cancel leaves (`leaves`, the text around a file name), and Cancel. The
/// work goes on while it is open.
fn progress_dialog(ctx: &egui::Context, p: &Palette, title: &str, cut: Cut, doing: (&str, &str, &str), leaves: (&str, &str, &str), share: f32) -> Answer {
    open_dialog(ctx, p, Spec::modal(title, size::DIALOG_CONFIRM).focus_later(), |ui| {
        let reading = egui::FontId::proportional(typeface::READING);
        let line = cut(ui, doing.0, doing.1, doing.2, &reading, ui.available_width());
        ui.add(egui::Label::new(RichText::new(line).size(typeface::READING).color(p.ink)).truncate()).on_hover_text(doing.1);
        ui.add_space(size::LABEL_GAP - ui.spacing().item_spacing.y);
        progress_row(ui, p, share);
        let base = egui::FontId::proportional(typeface::BASE);
        let line = cut_name(ui, leaves.0, leaves.1, leaves.2, &base, ui.available_width());
        ui.add(egui::Label::new(RichText::new(line).color(p.pencil)).truncate());
    }, |ui| {
        buttons(ui, p, &[Button::new(i18n::s("dialogs-cancel"))], Some(0), Some(title))
    })
}

/// A determinate bar with its percentage at the right (design language,
/// Components: Progress): whole percent, 99% at most while the work is not
/// done.
pub(crate) fn progress_row(ui: &mut Ui, p: &Palette, share: f32) {
    let percent = ((share.clamp(0.0, 1.0) * 100.0).floor() as i32).min(99);
    let label = i18n::tf("dialogs-percent", &[("percent", percent.into())]);
    let font = egui::FontId::proportional(typeface::BASE);
    let label_width = crate::fonts::layout_width(ui, &i18n::tf("dialogs-percent", &[("percent", 100.into())]), &font);
    ui.horizontal(|ui| {
        ui.set_min_height(typeface::READING_LINE);
        ui.spacing_mut().item_spacing.x = size::LABEL_GAP;
        ui.allocate_ui_with_layout(egui::vec2(ui.available_width() - label_width - size::LABEL_GAP, typeface::READING_LINE), Layout::left_to_right(Align::Center), |ui| {
            widgets::progress_bar(ui, p, share, &label);
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(label).color(p.ink)));
    });
}

/// The NACA digits decoded, as the dialog's sentence says them: the camber
/// in percent of the chord at its position in tenths of it, and the
/// thickness, by `Naca4`'s own rule (no camber without its position).
pub fn decode(code: &str) -> String {
    if code.chars().count() != 4 || !code.chars().all(|c| c.is_ascii_digit()) {
        return i18n::t("dialogs-naca-type-digits");
    }
    let digit = |i: usize| code.as_bytes()[i] - b'0';
    let (m, position, t) = (digit(0), digit(1), u32::from(digit(2)) * 10 + u32::from(digit(3)));
    let id = match (m, position, t) {
        (0, 0, 0) => "dialogs-naca-flat",
        (_, _, 0) if m > 0 && position > 0 => "dialogs-naca-camber-line",
        (_, _, 0) => "dialogs-naca-flat",
        (0, 0, _) => "dialogs-naca-symmetric",
        (0, _, _) => "dialogs-naca-symmetric-position",
        // Two lines at most (the dialog keeps their room): the position is
        // named as the digit it is.
        (_, 0, _) => "dialogs-naca-symmetric-camber",
        _ => "dialogs-naca-cambered",
    };
    i18n::tf(
        id,
        &[
            ("code", code.into()),
            ("camber", m.to_string().into()),
            ("position", (10 * u32::from(position)).to_string().into()),
            ("thickness", t.to_string().into()),
        ],
    )
}

/// The points a side a fitted or NACA airfoil is made with, said under the
/// field: the total (the two sides share the leading edge) and the spacing.
fn points_note(per_side: usize) -> String {
    i18n::tf("dialogs-points-note", &[("count", i18n::count((2 * per_side).saturating_sub(1)))])
}

/// The version line of the About window, and the name and the version as
/// its copy icon copies them.
fn version_texts() -> (String, String) {
    let app = spline_airfoil_designer::APP_NAME;
    let version = spline_airfoil_designer::VERSION;
    if cfg!(target_arch = "wasm32") {
        let args = [("app", app.into()), ("version", version.into())];
        return (i18n::tf("dialogs-version-browser", &args), i18n::tf("dialogs-version-browser-copy", &args));
    }
    let system = match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    };
    let bits = if cfg!(target_pointer_width = "64") { "64" } else { "32" };
    let args = [("app", app.into()), ("version", version.into()), ("system", system.into()), ("bits", bits.into())];
    (i18n::tf("dialogs-version-desktop", &args), i18n::tf("dialogs-version-desktop-copy", &args))
}

/// Opens a web address: in the system's browser, or a tab of the page's.
fn open_address(ctx: &egui::Context, address: &str) -> Result<(), String> {
    #[cfg(target_arch = "wasm32")]
    {
        ctx.open_url(egui::OpenUrl::new_tab(address));
        Ok(())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = ctx;
        #[cfg(test)]
        if crate::parent::REFUSED.get() {
            return Err("Access denied.".into());
        }
        if cfg!(test) {
            return Ok(());
        }
        crate::update::open_address(address)
    }
}

/// A control of text alone (a link, a disclosure) `width` wide: it has no
/// frame, so its rect reaches a cell's padding past the text each side,
/// into the gap before it, for the focus border on it (a field's, the
/// edge grey, covering nothing of the text); the text stays
/// where the layout puts it. The rect, its response and the text's left
/// edge.
fn text_control(ui: &mut Ui, width: f32) -> (egui::Rect, egui::Response, f32) {
    debug_assert!(ui.layout().is_horizontal(), "a text control stands in a row");
    let room = size::CELL_PADDING;
    ui.add_space(-room);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width + 2.0 * room, size::CONTROL_HEIGHT), egui::Sense::click());
    ui.add_space(-room);
    (rect, response, rect.left() + room)
}

/// A link: Base ink, underlined; its address in the tooltip.
fn link(ui: &mut Ui, p: &Palette, text: &str, address: &str) -> bool {
    let galley = ui.painter().layout_no_wrap(text.to_string(), egui::FontId::proportional(typeface::BASE), p.ink);
    let (rect, response, left) = text_control(ui, galley.size().x);
    let at = egui::pos2(left, rect.center().y - galley.size().y / 2.0);
    let underline = at.y + galley.size().y;
    let under = egui::Rangef::new(left, left + galley.size().x);
    ui.painter().galley(at, galley, p.ink);
    ui.painter().hline(under, underline.round() - 0.5, egui::Stroke::new(1.0, if response.hovered() { p.ink } else { p.pencil }));
    if response.has_focus() {
        ui.painter().add(widgets::focus_border(p, rect, widgets::control_radius(), p.frame));
    }
    widgets::answers_enter(ui, &response);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, text));
    response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(address).clicked()
}

/// A text button with a disclosure chevron ("Show the license"): pencil,
/// ink under the pointer; true when clicked.
fn disclosure(ui: &mut Ui, p: &Palette, text: &str, open: bool) -> bool {
    let font = egui::FontId::proportional(typeface::BASE);
    let width = size::GLYPH + size::CONTROL_GAP + crate::fonts::layout_width(ui, text, &font);
    let (rect, response, left) = text_control(ui, width);
    let color = if response.hovered() { p.ink } else { p.pencil };
    let glyph = if open { Glyph::ChevronDown } else { Glyph::ChevronRight };
    glyph.paint(ui.painter(), egui::pos2(left + size::GLYPH / 2.0, rect.center().y), size::GLYPH, color);
    ui.painter().text(egui::pos2(left + size::GLYPH + size::CONTROL_GAP, rect.center().y), egui::Align2::LEFT_CENTER, text, font, color);
    if response.has_focus() {
        ui.painter().add(widgets::focus_border(p, rect, widgets::control_radius(), p.frame));
    }
    widgets::answers_enter(ui, &response);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, text));
    response.clicked()
}

impl App {
    /// Whether a modal dialog is open, or what it answered still waits for
    /// its window to go ([`App::after_dialog`]): the main window then takes
    /// no input. Preferences and Keyboard shortcuts leave it live.
    pub fn modal_open(&self) -> bool {
        self.dialog.is_some() || self.after_dialog.is_some()
    }

    /// Edit > Preferences (Ctrl+,): opens Preferences; open already, it
    /// comes to the front with its first control taking the keys.
    pub fn open_preferences(&mut self) {
        match &mut self.preferences {
            Some(open) => open.raise = true,
            None => self.preferences = Some(Preferences::new(self)),
        }
    }

    /// Help > Keyboard shortcuts, and F1 from the main window: Keyboard
    /// shortcuts takes the keys, opened or brought to the front (F1 in it
    /// closes it).
    pub fn shortcuts_to_front(&mut self) {
        match &mut self.shortcuts {
            Some(open) => open.raise = true,
            None => self.shortcuts = Some(Shortcuts::default()),
        }
    }

    /// The scrim over the main window while a modal dialog is open in a
    /// window of its own (inside the window the modal brings its own).
    pub fn paint_scrim(&self, ctx: &egui::Context) {
        if self.modal_open() && !ctx.embed_viewports() {
            let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("scrim"));
            ctx.layer_painter(layer).rect_filled(ctx.content_rect(), 0.0, self.palette.scrim);
        }
    }

    /// The windows that leave the main window live, then the modal dialog.
    pub fn show_dialogs(&mut self, ctx: &egui::Context) {
        self.show_preferences(ctx);
        self.show_shortcuts(ctx);
        self.show_modal(ctx);
    }

    fn show_modal(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else { return };
        // As `open_dialog` closes an open menu: left open, the log would
        // scroll with the dialog's keys and take its Esc.
        self.messages.set_open(false);
        let p = self.palette.clone();
        let keep = match &mut dialog {
            Dialog::Naca(naca) => self.naca_dialog(ctx, &p, naca),
            Dialog::Cad(choice, chord) => self.cad_dialog(ctx, &p, choice, *chord),
            Dialog::LoadMany(many) => self.load_many_dialog(ctx, &p, many),
            Dialog::Confirm(c) => {
                let replies: Vec<&Reply> = std::iter::once(&c.accept).chain(&c.other).collect();
                let cancel = i18n::s("dialogs-cancel");
                let wide = question_width(ctx, replies.iter().map(|r| r.label.as_str()).chain([cancel])) > size::DIALOG_CONFIRM;
                let mut row: Vec<Button> =
                    replies.iter().map(|&r| Button::new(r.noun.as_deref().filter(|_| wide).unwrap_or(&r.label)).destructive(r.destructive)).collect();
                row.push(Button::new(cancel));
                let width = question_width(ctx, row.iter().map(|b| b.label));
                let answer = open_dialog(ctx, &p, Spec::modal(&c.title, width).focus_later(), |ui| {
                    sentence(ui, &p, &c.message);
                }, |ui| {
                    let default = match c.default {
                        Choice::Accept => 0,
                        Choice::Other if c.other.is_some() => 1,
                        Choice::Other | Choice::Cancel => row.len() - 1,
                    };
                    buttons(ui, &p, &row, Some(default), Some(&c.title))
                });
                match answer {
                    Answer::Open => true,
                    Answer::Accept | Answer::Other => {
                        let Dialog::Confirm(c) = dialog else { unreachable!() };
                        let choice = if answer == Answer::Accept { Choice::Accept } else { Choice::Other };
                        // It may open a file picker.
                        self.after_dialog(move |app| (c.answer)(app, choice));
                        return;
                    }
                    Answer::Reject => {
                        if !c.cancelled.is_empty() {
                            self.set_status(c.cancelled.clone());
                        }
                        false
                    }
                }
            }
            Dialog::CancelJob => {
                // Asked while the job runs: its end answers it.
                let Some((title, message)) = self.running.as_ref().and_then(|r| r.cancel_question()) else { return };
                let keep = i18n::s("dialogs-keep-fitting");
                let answer = open_dialog(ctx, &p, Spec::modal(title, question_width(ctx, [title, keep])).focus_later(), |ui| {
                    sentence(ui, &p, &message);
                }, |ui| {
                    // Keep fitting is the default, and Esc's: a second Esc
                    // does not end the job.
                    buttons(ui, &p, &[Button::new(title), Button::new(keep)], Some(1), Some(title))
                });
                match answer {
                    Answer::Open | Answer::Other => true,
                    Answer::Accept => {
                        self.cancel_now();
                        false
                    }
                    Answer::Reject => false,
                }
            }
            Dialog::ReadReport(report) => {
                // The first control takes the focus: the table's head, else
                // Align to data (after the preview, which is no control).
                let spec = Spec::modal(report.title(), size::DIALOG_TABLE);
                let mistakes = report.has_mistakes();
                let spec = if mistakes { spec } else { spec.focus_later() };
                let answer = open_dialog(ctx, &p, spec, |ui| {
                    read_report_content(self, ui, &p, report, true);
                }, |ui| {
                    let cancel = Button::new(i18n::s("dialogs-cancel"));
                    let row: &[Button] = if mistakes {
                        &[Button::new(i18n::s("dialogs-load-corrected")), Button::new(i18n::s("dialogs-load-as-read")), cancel]
                    } else {
                        &[Button::new(i18n::s("dialogs-load")), cancel]
                    };
                    buttons(ui, &p, row, Some(0), None)
                });
                match answer {
                    Answer::Open => true,
                    Answer::Reject => {
                        self.set_status(i18n::s("dialogs-airfoil-not-loaded"));
                        false
                    }
                    Answer::Accept | Answer::Other => {
                        let Dialog::ReadReport(mut r) = dialog else { unreachable!() };
                        // Load as read makes no correction.
                        if answer == Answer::Other {
                            r.accept.iter_mut().for_each(|a| *a = false);
                        }
                        // The box keeps its last choice for the next load.
                        crate::actions::keep_load_align(&mut self.store, r.align);
                        let (coordinates, precision) = r.take_loads();
                        let outline = Outline { coordinates, filename: std::mem::take(&mut r.filename), name: std::mem::take(&mut r.name), precision };
                        self.set_airfoil(outline, &r.path, r.loading());
                        return;
                    }
                }
            }
            Dialog::About { licence } => {
                let title = i18n::tf("dialogs-about-title", &[("app", spline_airfoil_designer::APP_NAME.into())]);
                let answer = open_dialog(ctx, &p, Spec::modal(&title, size::DIALOG_WIDE).focus_later(), |ui| {
                    about_content(self, ui, &p, licence);
                }, |ui| {
                    buttons(ui, &p, &[Button::new(i18n::s("dialogs-close"))], Some(0), Some(&title))
                });
                !matches!(answer, Answer::Reject)
            }
            Dialog::PointsPerSide { value } => {
                let what = self.exported_sentence("dialogs-save-airfoil", "dialogs-save-airfoil-run");
                let answer = open_dialog(ctx, &p, Spec::modal(i18n::s("dialogs-save-airfoil-title"), size::DIALOG_CONFIRM), |ui| {
                    sentence(ui, &p, &what);
                    group_gap(ui);
                    row(ui, &p, i18n::s("dialogs-points-per-side"), |ui| {
                        let f = Field::new(ui.available_width(), i18n::s("dialogs-points-per-side-tip"));
                        widgets::int_field(ui, &p, "points_per_side", value, (3, 100_000), f, IntOptions::default());
                    });
                    note(ui, &p, &points_note(*value));
                }, |ui| {
                    buttons(ui, &p, &[Button::new(i18n::s("dialogs-choose-file")), Button::new(i18n::s("dialogs-cancel"))], Some(0), None)
                });
                match answer {
                    Answer::Accept => {
                        let n = *value;
                        self.after_dialog(move |app| app.save_airfoil(n));
                        false
                    }
                    Answer::Reject => {
                        self.set_status(i18n::s("actions-save-cancelled"));
                        false
                    }
                    Answer::Open | Answer::Other => true,
                }
            }
            Dialog::Opening(opening) => {
                // Reads on, then shows how far it is.
                let more = opening.read(self.file_slice);
                let leaves = (i18n::s("dialogs-project-leaves"), "", "");
                let name = opening.name();
                let (before, after) = around_name("dialogs-reading", &[("name", NAME_SLOT.into())]);
                match progress_dialog(ctx, &p, i18n::s("dialogs-open-project-title"), cut_name, (&before, &name, &after), leaves, opening.progress()) {
                    Answer::Reject => {
                        self.set_status(i18n::s("actions-open-cancelled"));
                        false
                    }
                    _ if more => {
                        ctx.request_repaint();
                        true
                    }
                    _ => {
                        let Dialog::Opening(opening) = dialog else { unreachable!() };
                        self.finish_opening(opening);
                        return;
                    }
                }
            }
            Dialog::Saving(saving) => {
                // Writes on, then shows how far it is.
                let more = saving.write(self.file_slice);
                let name = saving.name();
                let (before, after) = around_name("dialogs-writing", &[("name", NAME_SLOT.into())]);
                let (leaves_before, leaves_after) = around_name("dialogs-save-leaves", &[("name", NAME_SLOT.into())]);
                let doing = (before.as_str(), name.as_str(), after.as_str());
                let leaves = (leaves_before.as_str(), name.as_str(), leaves_after.as_str());
                match progress_dialog(ctx, &p, i18n::s("dialogs-save-project-title"), cut_name, doing, leaves, saving.progress()) {
                    Answer::Reject => {
                        self.set_status(i18n::s("actions-save-cancelled"));
                        false
                    }
                    _ if more => {
                        ctx.request_repaint();
                        true
                    }
                    _ => {
                        let Dialog::Saving(saving) = dialog else { unreachable!() };
                        self.finish_saving(saving);
                        return;
                    }
                }
            }
            Dialog::ReadingAirfoils(reading) => {
                // Reads on, then shows how far it is; read, the load window
                // takes its place. Threads that read (the desktop) are not
                // waited for: the window looks again in a slice's time.
                let background = reading.in_background();
                let more = reading.read(if background { Duration::ZERO } else { self.file_slice });
                let n = i18n::count(reading.count());
                let files = i18n::tf("dialogs-files", &[("count", n.clone())]);
                let (before, after) = around_name("dialogs-reading-files", &[("count", n), ("files", NAME_SLOT.into())]);
                let leaves = (i18n::s("dialogs-project-leaves"), "", "");
                match progress_dialog(ctx, &p, reading_airfoils_title(), cut_name, (&before, &files, &after), leaves, reading.progress()) {
                    Answer::Reject => {
                        self.set_status(i18n::s("dialogs-airfoils-not-loaded"));
                        false
                    }
                    _ if more => {
                        repaint_while_working(ctx, background, self.file_slice);
                        true
                    }
                    _ => {
                        let Dialog::ReadingAirfoils(reading) = dialog else { unreachable!() };
                        self.finish_reading(reading);
                        return;
                    }
                }
            }
            Dialog::SavingSplines(saving) => {
                // Writes on, then shows how far it is; threads that write
                // (the desktop) are not waited for.
                let background = saving.in_background();
                let more = saving.write(if background { Duration::ZERO } else { self.file_slice });
                let (before, after) = around_name("dialogs-writing-splines", &[("count", i18n::count(saving.count())), ("folder", NAME_SLOT.into())]);
                // The browser writes them all at the end.
                let leaves = if cfg!(target_arch = "wasm32") { i18n::s("dialogs-splines-leave-none") } else { i18n::s("dialogs-splines-leave-written") };
                match progress_dialog(ctx, &p, i18n::s("dialogs-save-splines-title"), cut_folder, (&before, saving.folder(), &after), (leaves, "", ""), saving.progress()) {
                    Answer::Reject => {
                        let Dialog::SavingSplines(saving) = dialog else { unreachable!() };
                        self.cancel_saving_splines(saving);
                        return;
                    }
                    _ if more => {
                        repaint_while_working(ctx, background, self.file_slice);
                        true
                    }
                    _ => {
                        let Dialog::SavingSplines(saving) = dialog else { unreachable!() };
                        self.finish_saving_splines(saving);
                        return;
                    }
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            Dialog::Update(update) => self.update_dialog(ctx, &p, update),
        };
        if keep && self.dialog.is_none() {
            self.dialog = Some(dialog);
        }
    }

    /// The load window for several files: the list of them, the file
    /// selected in it as the load window shows one, the box that aligns
    /// them all; Load {n} airfoils, Cancel. The list takes the keys first;
    /// Enter loads, also on a check box.
    fn load_many_dialog(&mut self, ctx: &egui::Context, p: &Palette, many: &mut LoadMany) -> bool {
        let none_read = i18n::s("dialogs-none-read");
        let (load, readable) = (many.load_label(), many.readable());
        let answer = open_dialog(ctx, p, Spec::modal(load_many_title(), size::DIALOG_LOAD_MANY).focus_later(), |ui| {
            load_many_content(self, ui, p, many);
        }, |ui| {
            if readable == 0 {
                reason(ui, p, Some(none_read));
            }
            let row = [Button::new(&load).enabled(readable > 0, none_read), Button::new(i18n::s("dialogs-cancel"))];
            buttons(ui, p, &row, Some(0), None)
        });
        match answer {
            Answer::Open | Answer::Other => true,
            Answer::Reject => {
                self.set_status(i18n::s("dialogs-airfoils-not-loaded"));
                false
            }
            Answer::Accept => {
                let files = std::mem::take(&mut many.files);
                self.load_many(files, many.align);
                false
            }
        }
    }

    /// New NACA airfoil (design language, Dialogs): the digits decoded as they
    /// are typed, the profile they make, Create when there are four.
    fn naca_dialog(&mut self, ctx: &egui::Context, p: &Palette, naca: &mut Naca) -> bool {
        let valid = naca.code.len() == 4 && naca.code.chars().all(|c| c.is_ascii_digit());
        let create_code = |code: &str| i18n::tf("dialogs-naca-create", &[("code", code.into())]);
        let create = if valid { create_code(&naca.code) } else { i18n::t("dialogs-naca-create-airfoil") };
        let answer = open_dialog(ctx, p, Spec::modal(i18n::s("dialogs-naca-title"), size::DIALOG_NARROW), |ui| {
            // Two lines kept, the longest it says: the form stays put.
            sentence_in(ui, p, &decode(&naca.code), 2);
            ui.add_space(size::LABEL_GAP - ui.spacing().item_spacing.y);
            naca_profile(ui, p, naca, valid);
            group_gap(ui);
            row(ui, p, i18n::s("dialogs-naca-digits"), |ui| {
                let tip = i18n::s("dialogs-naca-digits-tip");
                let width = widgets::spin_width(ui, &["0000"]);
                widgets::text_field(ui, p, "naca_code", &mut naca.code, width, "").on_hover_text(tip);
                // Digits only, four at most: a pasted name with its digits keeps them.
                if naca.code.chars().any(|c| !c.is_ascii_digit()) || naca.code.len() > 4 {
                    naca.code = naca.code.chars().filter(char::is_ascii_digit).take(4).collect();
                }
            });
            row(ui, p, i18n::s("dialogs-points-per-side"), |ui| {
                let f = Field::new(ui.available_width(), i18n::s("dialogs-points-per-side-tip"));
                widgets::int_field(ui, p, "naca_points", &mut naca.per_side, (10, NACA_POINTS), f, IntOptions::default());
            });
            note(ui, p, &points_note(naca.per_side));
            row(ui, p, i18n::s("dialogs-trailing-edge"), |ui| {
                let items = [
                    (true, i18n::s("dialogs-naca-closed"), i18n::s("dialog-naca-closed-tip")),
                    (false, i18n::s("dialogs-naca-open"), i18n::s("dialog-naca-open-tip")),
                ];
                widgets::segmented_by_labels(ui, p, &mut naca.closed, &items);
            });
        }, |ui| {
            let why = i18n::s("dialogs-naca-why");
            reason(ui, p, (!valid).then_some(why));
            let widest = button_width(ui, &create_code("0000")).max(button_width(ui, i18n::s("dialogs-naca-create-airfoil")));
            buttons(ui, p, &[Button::new(&create).enabled(valid, why).at_least(widest), Button::new(i18n::s("dialogs-cancel"))], Some(0), None)
        });
        match answer {
            Answer::Accept if valid => {
                self.store.set_many(|store| {
                    store.set_string("naca_code", &naca.code);
                    store.set_int("naca_points", naca.per_side as i64);
                    store.set_bool("naca_closed_te", naca.closed);
                });
                let (code, n, c) = (naca.code.clone(), naca.per_side, naca.closed);
                self.new_naca_airfoil(&code, n, c);
                false
            }
            Answer::Open | Answer::Accept | Answer::Other => true,
            Answer::Reject => false,
        }
    }

    /// The first sentence of the export dialogs: what they write, as
    /// `App::exported` gives it. Message `of_run` where the curve is a
    /// run's, else `id`, with the airfoil's name (in Mixing the mix's) and
    /// whether the curve is a mix's, which was not fitted.
    fn exported_sentence(&self, id: &str, of_run: &str) -> String {
        if self.mode == crate::mixing::Mode::Mixing {
            return i18n::tf(id, &[("name", self.mix_name().into()), ("mix", "yes".into())]);
        }
        let name = self.airfoil().map(|a| a.outline.display_name()).unwrap_or_default();
        let mix = crate::report::mix_arg(self.shown());
        match self.shown_run() {
            Some(run) => i18n::tf(of_run, &[("name", name.into()), ("run", run.to_string().into()), mix]),
            None => i18n::tf(id, &[("name", name.into()), mix]),
        }
    }

    /// Export CAD (design language, Dialogs): the format as a segmented choice,
    /// the chord it is written with, and what that multiplies: `chord` is that
    /// of the airfoil as it is.
    fn cad_dialog(&mut self, ctx: &egui::Context, p: &Palette, choice: &mut CadChoice, chord: f64) -> bool {
        let what = self.exported_sentence("dialogs-cad-what", "dialogs-cad-what-run");
        let answer = open_dialog(ctx, p, Spec::modal(i18n::s("dialogs-cad-title"), size::DIALOG_FORM), |ui| {
            sentence(ui, p, &what);
            group_gap(ui);
            row(ui, p, i18n::s("dialogs-cad-format"), |ui| {
                let items: Vec<(usize, &str, &str)> = CAD_FORMATS.iter().enumerate().map(|(k, f)| (k, f.0, f.1)).collect();
                widgets::segmented_by_labels(ui, p, &mut choice.format, &items);
            });
            let (_, filter, suffix) = CAD_FORMATS[choice.format];
            let full = filter.split(" (").next().unwrap_or(filter);
            note(ui, p, &i18n::tf("dialogs-cad-format-note", &[("format", full.into()), ("suffix", suffix.into())]));
            row(ui, p, i18n::s("dialogs-cad-units"), |ui| {
                let items: Vec<(&'static str, &str, &str)> = CAD_UNITS.iter().map(|u| (*u, unit_label(u), "")).collect();
                widgets::segmented_by_labels(ui, p, &mut choice.units, &items);
            });
            row(ui, p, i18n::s("dialogs-cad-chord"), |ui| {
                let f = Field::new(ui.available_width(), i18n::s("dialog-cad-scale-tip"));
                widgets::scientific_field(ui, p, "cad_scale", &mut choice.scale, (1e-6, f64::INFINITY), 1.0, f);
            });
            note(ui, p, &i18n::tf("dialogs-cad-multiplied", &[("factor", number(choice.scale / chord, ".4g").into())]));
            row(ui, p, i18n::s("dialogs-cad-sections"), |ui| {
                widgets::checkbox(ui, p, &mut choice.merge, i18n::s("dialogs-cad-merge")).on_hover_text(i18n::s("dialogs-cad-merge-tip"));
            });
            row(ui, p, i18n::s("dialogs-trailing-edge"), |ui| {
                widgets::checkbox(ui, p, &mut choice.close_te, i18n::s("dialogs-cad-close-te"));
            });
        }, |ui| {
            buttons(ui, p, &[Button::new(i18n::s("dialogs-cad-export")), Button::new(i18n::s("dialogs-cancel"))], Some(0), None)
        });
        match answer {
            Answer::Accept => {
                let c = choice.clone();
                self.after_dialog(move |app| app.export_cad(c));
                false
            }
            Answer::Reject => {
                self.set_status(i18n::s("actions-export-cancelled"));
                false
            }
            Answer::Open | Answer::Other => true,
        }
    }

    /// Update (design language, Dialogs; the desktop): what changed, the
    /// download with its bar, and a failure inside with the fix.
    #[cfg(not(target_arch = "wasm32"))]
    fn update_dialog(&mut self, ctx: &egui::Context, p: &Palette, update: &mut crate::update::UpdateDialog) -> bool {
        use crate::update::Failure;
        // A download that runs: whether it ended, then how far it is.
        let ended = update.download.as_mut().and_then(|d| d.poll());
        let downloading = update.download.is_some() && ended.is_none();
        let mut stop = false;
        let title = i18n::s("dialogs-update-title");
        let answer = open_dialog(ctx, p, Spec::modal(title, size::DIALOG_DOCUMENT).focus_later(), |ui| {
            let line = i18n::tf(
                "dialogs-update-available",
                &[
                    ("app", spline_airfoil_designer::APP_NAME.into()),
                    ("version", update.release.version.to_string().into()),
                    ("current", spline_airfoil_designer::VERSION.into()),
                ],
            );
            sentence(ui, p, &line);
            group_gap(ui);
            // What changed: the release's notes, as a document, as tall as
            // the window leaves.
            let no_file = update.release.file.is_none();
            let below = 2.0 * size::INSET
                + size::CONTROL_HEIGHT
                + if update.failed.is_some() || downloading { 3.0 * typeface::READING_LINE } else { 0.0 }
                + if no_file { typeface::READING_LINE + size::INSET } else { 0.0 };
            scrolled(ui, document_frame(p), below, size::DIALOG_TEXT, false, |ui| {
                ui.set_width(ui.available_width());
                if update.release.notes.trim().is_empty() {
                    ui.label(RichText::new(i18n::s("dialogs-update-no-notes")).color(p.pencil));
                } else {
                    crate::update::notes_ui(ui, p, &update.release.notes);
                }
            });
            if no_file {
                group_gap(ui);
                sentence(ui, p, i18n::s("dialogs-update-no-file"));
            }
            if let Some(failed) = &update.failed {
                group_gap(ui);
                ui.horizontal_top(|ui| {
                    let (lamp, _) = ui.allocate_exact_size(egui::vec2(size::GLYPH, typeface::READING_LINE), egui::Sense::hover());
                    Glyph::Cross.paint_lamp(ui.painter(), p, lamp.center());
                    ui.add(egui::Label::new(RichText::new(failed.text()).size(typeface::READING).color(p.ink)).wrap().selectable(true));
                });
            }
            if let Some(download) = update.download.as_ref().filter(|_| downloading) {
                group_gap(ui);
                let base = egui::FontId::proportional(typeface::BASE);
                let (before, after) = around_name("dialogs-downloading", &[("name", NAME_SLOT.into())]);
                let line = cut_name(ui, &before, download.name(), &after, &base, ui.available_width());
                ui.add(egui::Label::new(RichText::new(line).color(p.ink)).truncate());
                progress_row(ui, p, download.progress());
            }
        }, |ui| {
            if downloading {
                stop = buttons(ui, p, &[Button::new(i18n::s("dialogs-cancel"))], Some(0), None) == Answer::Reject;
                return Answer::Open;
            }
            let (again, page_label, later) = (i18n::s("dialogs-try-again"), i18n::s("dialogs-open-release-page"), i18n::s("dialogs-later"));
            let label = update.release.file.as_ref().map_or(page_label, |file| file.kind.button());
            let row: Vec<Button> = match &update.failed {
                Some(Failure::Download(_)) => vec![Button::new(again), Button::new(page_label), Button::new(later)],
                Some(Failure::Page(_)) => vec![Button::new(again), Button::new(later)],
                None => vec![Button::new(label), Button::new(later)],
            };
            buttons(ui, p, &row, Some(0), Some(title))
        });
        match (answer, ended) {
            // Closed: a download that runs is given up with it.
            (Answer::Reject, _) => false,
            (_, Some(Ok(path))) => {
                let release = update.release.clone();
                self.finish_update(release, path);
                false
            }
            (_, Some(Err(e))) => {
                update.download = None;
                update.failed = Some(Failure::Download(i18n::tf("dialogs-download-failed", &[("reason", i18n::clause(&e).into())])));
                true
            }
            (Answer::Accept, _) => match &update.failed {
                Some(Failure::Page(_)) => self.open_release_page(update),
                _ => self.start_update(update),
            },
            (Answer::Other, _) => self.open_release_page(update),
            (Answer::Open, _) => {
                if stop {
                    // Cancel stops the download; the window stays.
                    update.download = None;
                } else if downloading {
                    ctx.request_repaint_after(Duration::from_millis(100));
                }
                true
            }
        }
    }

    /// Preferences (design language, Dialogs): Appearance, Motion and Runs,
    /// applied as they change; Close is the only button.
    fn show_preferences(&mut self, ctx: &egui::Context) {
        let Some(mut prefs) = self.preferences.take() else { return };
        let p = self.palette.clone();
        let mut mode = self.theme_mode;
        let mut language = self.language;
        let (mut scroll, mut zoom) = (self.scroll_ms as usize, self.zoom_ms as usize);
        let mut profiles = self.explorer.profiles;
        let raise = std::mem::take(&mut prefs.raise);
        let title = PREFERENCES;
        let answer = open_dialog(ctx, &p, Spec::modeless(title, i18n::s("dialogs-prefs-title"), size::DIALOG_WIDE).focus_later().raised(raise), |ui| {
            // `why_not`: there is nothing to reset.
            let reset = |ui: &mut Ui, head: egui::Rect, name: &str, tip: &str, why_not: Option<&str>| {
                let at = egui::Rect::from_min_size(egui::pos2(head.right() - size::CONTROL_HEIGHT, head.top()), egui::Vec2::splat(size::CONTROL_HEIGHT));
                let r = widgets::on_top(ui, at, name, |ui| widgets::named_icon_button(ui, &p, Glyph::Reset, why_not.is_none(), name, why_not.unwrap_or(tip)));
                widgets::answers_enter(ui, &r);
                r.clicked()
            };
            let appearance = group_head(ui, &p, crate::i18n::s("prefs-appearance"));
            focus_here(ui, title);
            row(ui, &p, crate::i18n::s("prefs-mode"), |ui| {
                let items: Vec<(ThemeMode, &str, &str)> = ThemeMode::ALL
                    .iter()
                    .map(|m| (*m, m.label(), if *m == ThemeMode::System { i18n::s("dialogs-prefs-mode-system-tip") } else { "" }))
                    .collect();
                widgets::segmented_by_labels(ui, &p, &mut mode, &items);
            });
            row(ui, &p, i18n::s("dialogs-prefs-temperature"), |ui| {
                let cool = crate::i18n::s("prefs-cool");
                let warm = crate::i18n::s("prefs-warm");
                ui.label(RichText::new(cool).color(p.pencil));
                let width = (ui.available_width() - 2.0 * ui.spacing().item_spacing.x - crate::fonts::layout_width(ui, warm, &egui::FontId::proportional(typeface::BASE))).min(size::SLIDER_WIDTH);
                let r = widgets::temperature_slider(ui, &p, &mut prefs.slider, width).on_hover_text(crate::i18n::s("prefs-temperature-tip"));
                if r.changed() {
                    prefs.pending = Some((prefs.slider, Instant::now()));
                }
                ui.label(RichText::new(warm).color(p.pencil));
            });
            let readout = match prefs.slider {
                0 => crate::i18n::t("prefs-neutral"),
                t if t < 0 => i18n::tf("dialogs-prefs-cool-by", &[("amount", (-t).to_string().into())]),
                t => i18n::tf("dialogs-prefs-warm-by", &[("amount", t.to_string().into())]),
            };
            note(ui, &p, &readout);
            let neutral = (prefs.slider == 0).then(|| i18n::s("prefs-neutral-why"));
            if reset(ui, appearance, crate::i18n::s("prefs-neutral"), crate::i18n::s("prefs-neutral-tip"), neutral) {
                prefs.slider = 0;
                prefs.pending = Some((0, Instant::now() - Duration::from_millis(100)));
            }
            row(ui, &p, crate::i18n::s("prefs-language"), |ui| {
                ui.push_id("language", |ui| {
                    let items: Vec<(crate::i18n::Language, &str, &str)> = crate::i18n::Language::ALL
                        .iter()
                        .map(|l| (*l, l.label(), if *l == crate::i18n::Language::System { crate::i18n::s("prefs-language-system-tip") } else { "" }))
                        .collect();
                    widgets::segmented_by_labels(ui, &p, &mut language, &items);
                });
            });
            group_gap(ui);
            let motion = group_head(ui, &p, i18n::s("dialogs-prefs-motion"));
            let ms = IntOptions { step: 25, suffix: crate::i18n::s("prefs-ms-suffix"), zero: Some(crate::i18n::s("prefs-off")) };
            row(ui, &p, crate::i18n::s("prefs-scrolling"), |ui| {
                let f = Field::new(ui.available_width(), i18n::s("dialogs-prefs-scroll-ms-tip"));
                widgets::int_field(ui, &p, "scroll_ms", &mut scroll, (0, 1000), f, ms);
            });
            row(ui, &p, crate::i18n::s("prefs-zooming"), |ui| {
                let f = Field::new(ui.available_width(), i18n::s("dialogs-prefs-zoom-ms-tip"));
                widgets::int_field(ui, &p, "zoom_ms", &mut zoom, (0, 1000), f, ms);
            });
            let defaults = (DEFAULT_SCROLL_MS as usize, DEFAULT_ZOOM_MS as usize);
            let unchanged = ((scroll, zoom) == defaults).then(|| i18n::s("prefs-motion-default-why"));
            if reset(ui, motion, crate::i18n::s("prefs-default"), crate::i18n::s("prefs-motion-default-tip"), unchanged) {
                (scroll, zoom) = defaults;
            }
            group_gap(ui);
            group_head(ui, &p, crate::i18n::s("prefs-runs"));
            row(ui, &p, i18n::s("dialogs-prefs-profiles"), |ui| {
                widgets::checkbox(ui, &p, &mut profiles, i18n::s("dialogs-prefs-profiles-show")).on_hover_text(i18n::s("log-profiles-tip"));
            });
        }, |ui| {
            buttons(ui, &p, &[Button::new(i18n::s("dialogs-close"))], Some(0), None)
        });
        if mode != self.theme_mode {
            self.set_theme(Some(mode), None);
        }
        if language != self.language {
            self.set_language(language);
        }
        if (scroll as u64, zoom as u64) != (self.scroll_ms, self.zoom_ms) {
            self.set_motion(scroll as u64, zoom as u64);
        }
        if profiles != self.explorer.profiles {
            self.set_log_profiles(profiles);
        }
        let closing = matches!(answer, Answer::Reject);
        let due = prefs.pending.is_some_and(|(_, t)| t.elapsed() >= Duration::from_millis(60));
        if let (true, Some((v, _))) = (due || closing, prefs.pending) {
            if v != self.temperature {
                self.set_theme(None, Some(v));
            }
            prefs.pending = None;
        } else if prefs.pending.is_some() {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        if !closing && self.preferences.is_none() {
            self.preferences = Some(prefs);
        }
    }

    /// Keyboard shortcuts (design language, Dialogs): every key, grouped by
    /// where it works, with a field that finds a key or an action. Not modal;
    /// F1 again closes it.
    fn show_shortcuts(&mut self, ctx: &egui::Context) {
        let Some(mut window) = self.shortcuts.take() else { return };
        let p = self.palette.clone();
        let mut toggled = false;
        let raise = std::mem::take(&mut window.raise);
        let answer = open_dialog(ctx, &p, Spec::modeless(SHORTCUTS, i18n::s("dialogs-shortcuts-title"), size::DIALOG_DOCUMENT).raised(raise), |ui| {
            // F1 in its own window closes it too.
            toggled = !ctx.embed_viewports() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F1));
            let (_, cleared) = widgets::clearable_field(ui, &p, "shortcuts_filter", &mut window.filter, ui.available_width(), crate::i18n::s("keys-search-hint"));
            if cleared {
                window.filter.clear();
            }
            group_gap(ui);
            let found = crate::keys::matching(&window.filter);
            let below = size::INSET + size::CONTROL_HEIGHT;
            // It opens at the top of the list, whatever the focus moving to
            // the filter as it opens asks.
            let opening = ctx.data(|d| d.get_temp::<u8>(opened_id(SHORTCUTS))).unwrap_or(0) < 3;
            scrolled(ui, egui::Frame::NONE, below, size::SHORTCUTS_LIST, opening, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if found.is_empty() {
                    ui.label(RichText::new(i18n::tf("dialogs-shortcuts-none", &[("filter", window.filter.trim().into())])).color(p.pencil));
                }
                let font = egui::FontId::proportional(typeface::BASE);
                for (k, (group, keys)) in found.iter().enumerate() {
                    if k > 0 {
                        ui.add_space(size::INSET);
                    }
                    group_head(ui, &p, group);
                    for (action, key) in keys {
                        // The key at the right; the action wraps in what is
                        // left of the row, so a long one never runs into it.
                        let width = ui.available_width();
                        let right = width - size::SCROLL_BAR - size::CONTROL_GAP;
                        let key_galley = ui.painter().layout_no_wrap(key.to_string(), font.clone(), p.pencil);
                        let room = (right - key_galley.size().x - size::CONTROL_GAP).max(size::DIALOG_LABEL);
                        let action_galley = ui.painter().layout(action.to_string(), font.clone(), p.ink, room);
                        let lines = action_galley.size().y + size::ROW_HEIGHT - typeface::BASE_LINE;
                        let (rect, response) = ui.allocate_exact_size(egui::vec2(width, lines.max(size::ROW_HEIGHT)), egui::Sense::hover());
                        let pad = (size::ROW_HEIGHT - typeface::BASE_LINE) / 2.0;
                        ui.painter().galley(egui::pos2(rect.left(), rect.top() + pad), action_galley, p.ink);
                        ui.painter().galley(egui::pos2(rect.left() + right - key_galley.size().x, rect.top() + pad), key_galley, p.pencil);
                        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, i18n::tf("dialogs-shortcut-row", &[("action", action.to_string().into()), ("key", key.to_string().into())])));
                    }
                }
            });
        }, |ui| {
            buttons(ui, &p, &[Button::new(i18n::s("dialogs-close"))], Some(0), None)
        });
        if !(toggled || matches!(answer, Answer::Reject)) && self.shortcuts.is_none() {
            self.shortcuts = Some(window);
        }
    }
}

/// The decoded airfoil's profile, as large as fits in 280 by 60, true to
/// scale so that its thickness and camber are seen as they are: the outline
/// in a thin ink line, the chord as a thin chain line in the rule grey.
/// Without four digits the room stays with only the chord across it, so
/// nothing below it moves.
fn naca_profile(ui: &mut Ui, p: &Palette, naca: &mut Naca, valid: bool) {
    let [w, h] = size::NACA_PROFILE;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
    let chain = crate::theme::Line::Chain;
    if !valid {
        chain.draw(ui.painter(), &[rect.left_center(), rect.right_center()], egui::Stroke::new(chain.width(), p.rule));
        return;
    }
    let key = (naca.code.clone(), naca.closed);
    if naca.outline.as_ref().is_none_or(|(k, _)| *k != key) {
        // At most 200 points a side, whatever the field says: the drawing
        // is 280 wide.
        let points = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new(&naca.code, naca.closed).map(|n| n.points(200)).unwrap_or_default();
        naca.outline = Some((key, crate::profiles::fitted(&points, egui::vec2(w, h), 1.0)));
    }
    let Some((_, outline)) = &naca.outline else { return };
    if outline.len() < 2 {
        return;
    }
    let points: Vec<egui::Pos2> = outline.iter().map(|q| rect.min + q.to_vec2()).collect();
    // The chord: from the leading edge (the leftmost point) to the trailing edge.
    let leading = points.iter().copied().min_by(|a, b| a.x.total_cmp(&b.x)).unwrap_or(rect.left_center());
    let trailing = egui::pos2((points[0].x + points[points.len() - 1].x) / 2.0, (points[0].y + points[points.len() - 1].y) / 2.0);
    chain.draw(ui.painter(), &[leading, trailing], egui::Stroke::new(chain.width(), p.rule));
    ui.painter().add(egui::Shape::line(points, egui::Stroke::new(crate::theme::Line::Thin.width(), p.ink)));
}

/// About SplineAirfoilDesigner: the name, the version, the one line, the
/// licence, the source, and the embedded fonts with their licence; a copy
/// icon at the right of the version line copies it.
fn about_content(app: &mut App, ui: &mut Ui, p: &Palette, licence: &mut bool) {
    // Inside the main window the title, "About SplineAirfoilDesigner", is
    // the first line and names it; in a window of its own the name is.
    if !ui.ctx().embed_viewports() {
        let name = RichText::new(spline_airfoil_designer::APP_NAME).font(crate::fonts::bold_id(typeface::TITLE)).color(p.ink);
        ui.add(egui::Label::new(name));
    }
    let (version, text) = version_texts();
    let line = ui.label(RichText::new(&version).color(p.pencil)).rect;
    // The copy icon at the block's right, centred on the line it copies.
    let right = ui.max_rect().right();
    let copy = egui::Rect::from_center_size(egui::pos2(right - size::CONTROL_HEIGHT / 2.0, line.center().y), egui::Vec2::splat(size::CONTROL_HEIGHT));
    // What it copies, as the tooltip says it: the name and the version.
    let tip = i18n::tf("dialogs-copy-version", &[("text", text.as_str().into())]);
    let copied = widgets::on_top(ui, copy, "copy_version", |ui| widgets::copy_button(ui, p, None, &tip));
    widgets::answers_enter(ui, &copied);
    if copied.clicked() && app.copied(ui.ctx(), text, i18n::s("dialogs-copied-version")) {
        widgets::mark_copied(ui.ctx(), &copied);
    }
    group_gap(ui);
    sentence(ui, p, about_line());
    group_gap(ui);
    let fact = |ui: &mut Ui, name: &str, text: &str| {
        row(ui, p, name, |ui| {
            let value = ui.label(RichText::new(text).color(p.ink));
            widgets::value_of_row(ui, value)
        });
    };
    fact(ui, i18n::s("dialogs-licence"), env!("CARGO_PKG_LICENSE"));
    row(ui, p, i18n::s("dialogs-source"), |ui| {
        if link(ui, p, SOURCE.trim_start_matches("https://"), SOURCE) {
            if let Err(why) = open_address(ui.ctx(), SOURCE) {
                let args = [("reason", i18n::clause(&why).into()), ("address", SOURCE.into())];
                app.fail(i18n::tf("dialogs-page-failed", &args));
            }
        }
    });
    fact(ui, i18n::s("dialogs-fonts"), i18n::s("dialogs-fonts-b612"));
    ui.horizontal(|ui| {
        ui.add_space(size::DIALOG_LABEL + size::LABEL_GAP);
        if disclosure(ui, p, if *licence { i18n::s("dialogs-hide-licence") } else { i18n::s("dialogs-show-licence") }, *licence) {
            *licence = !*licence;
        }
    });
    if *licence {
        scrolled(ui, document_frame(p), 2.0 * size::INSET + size::CONTROL_HEIGHT, size::DIALOG_TEXT, false, |ui| {
            ui.add(egui::Label::new(RichText::new(font_licence()).color(p.ink)).wrap().selectable(true));
        });
    }
}

/// The load window's body: what was read; where the reader found mistakes,
/// the table of them with a check box each; the preview of the points where
/// they show, ringing those the checked corrections remove; in the window
/// for one file (`alone`) the box that aligns the airfoil, which takes the
/// focus as the window opens where the file has no mistakes; and the note
/// on its chord. Clicking a row zooms the preview to it; clicking it again
/// shows the whole airfoil.
fn read_report_content(app: &mut App, ui: &mut Ui, p: &Palette, report: &mut ReadReport, alone: bool) {
    report.place();
    // The note under the preview (two lines), the box and the note on the
    // chord (with several files the box last, before it the line on all the
    // files and a gap), then the buttons.
    let note_height = 2.0 * typeface::MICRO_LINE;
    let apart = if alone { 0.0 } else { ui.spacing().item_spacing.y + typeface::MICRO_LINE + size::INSET };
    let boxes = size::INSET + size::CONTROL_HEIGHT + size::CONTROL_GAP + 2.0 + typeface::MICRO_LINE + apart;
    let after = size::INSET + note_height + size::CONTROL_GAP + boxes + size::INSET + size::CONTROL_HEIGHT;
    let least = crate::plots::chart_height(ui, &report.view, &preview_axes(report), ui.available_width());
    if report.has_mistakes() {
        mistakes_table(app, ui, p, report, after, least);
        // A correction checked or not moves what loads.
        report.place();
    } else {
        let args = [
            ("source", report.source.as_str().into()),
            ("count", i18n::count(report.parsed.read_points.len())),
            ("decimals", report.parsed.read_precision().into()),
        ];
        sentence(ui, p, &with_lines_left_out(i18n::tf("dialogs-read-holds", &args), &report.parsed.skipped_lines));
        group_gap(ui);
    }

    // The preview, of the points where they load.
    let points = report.placed_points().to_vec();
    let xy = |i: &usize| [points[*i].x, points[*i].y];
    if report.view.follow {
        report.view.fit(report.frame());
    }
    let removed: Vec<usize> = report.findings().iter().zip(&report.accept).filter(|(_, a)| **a).flat_map(|(f, _)| f.removes.iter().copied()).collect();
    let kept_back: Vec<usize> = report.findings().iter().zip(&report.accept).filter(|(_, a)| !**a).flat_map(|(f, _)| f.removes.iter().copied()).collect();
    let selected: Vec<usize> = report.selected.map_or(vec![], |i| report.findings()[i].removes.clone());
    let mut loads = vec![true; points.len()];
    removed.iter().for_each(|&i| loads[i] = false);
    let line: Vec<[f64; 2]> = (0..points.len()).filter(|&i| loads[i]).map(|i| xy(&i)).collect();
    let preview = (room(ui) - ui.min_rect().height() - after + size::INSET).clamp(least, size::PREVIEW_MAX);
    let axes = preview_axes(report);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), preview), egui::Sense::hover());
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    crate::plots::show_plot(&mut child, p, "read_report_preview", &mut report.view, &axes, app.zoom_ms, |c| {
        use crate::plots::Marker;
        // Drawing order: the outline that is loaded, the data, then the
        // marks: a cross on a point left out, a ring on a mistake left in.
        c.polyline(line.iter().copied(), egui::Stroke::new(crate::theme::Line::Thin.width(), p.edge), crate::theme::Line::Thin);
        c.markers(points.iter().map(|q| [q.x, q.y]), Marker::Circle, size::DATA_RING, p.edge, egui::Stroke::NONE);
        let ring = |stroke: egui::Color32, width: f32| egui::Stroke::new(width, stroke);
        c.markers(kept_back.iter().map(xy), Marker::Circle, size::EXTREMUM_DOT + 1.0, egui::Color32::TRANSPARENT, ring(p.pencil, 1.5));
        c.markers(removed.iter().map(xy), Marker::Cross, size::EXTREMUM_DOT + 1.0, egui::Color32::TRANSPARENT, ring(p.alert, 1.5));
        c.markers(selected.iter().map(xy), Marker::Circle, size::MARKED_RING, egui::Color32::TRANSPARENT, ring(p.ink, 1.5));
    });
    ui.painter().rect_stroke(rect, 0.0, egui::Stroke::new(1.0, p.rule), egui::StrokeKind::Inside);
    if report.has_mistakes() {
        muted(
            ui,
            p,
            i18n::s("dialogs-preview-mistakes"),
        );
    } else {
        muted(ui, p, i18n::s("dialogs-preview-plain"));
    }
    group_gap(ui);

    // Aligned or not: by default where the file has it. The box of several
    // files is not this file's.
    if !alone {
        muted(ui, p, &chord_words(report.loads()));
        return;
    }
    if !report.has_mistakes() {
        focus_here(ui, report.title());
    }
    let before = report.align;
    align_row(ui, p, &mut report.align, i18n::s("dialogs-align"), i18n::s("dialogs-align-tip"));
    if report.align != before {
        report.place();
    }
    note(ui, p, &chord_words(report.loads()));
}

/// The axes of the load window's preview: x/c and y/c where what loads is
/// at unit chord and level.
fn preview_axes(report: &ReadReport) -> crate::plots::Axes<'static> {
    let unit = spline_airfoil_designer::geometry::ChordFrame::at_unit_chord(report.loads());
    crate::plots::Axes {
        x_label: if unit { i18n::s("plots-axis-xc") } else { i18n::s("plots-axis-x") },
        y_label: if unit { i18n::s("plots-axis-yc") } else { i18n::s("plots-axis-y") },
        log_x: false,
        log_y: false,
        x_ticks: None,
        whole_x: false,
        y_ticks: None,
        whole_y: false,
        equal_aspect: true,
        marker_pad: crate::plots::marker_pad(size::MARKED_RING, 1.5),
        profile: false,
        key: &[],
    }
}

/// The row under the label Points whose box, `text`, aligns the airfoil or
/// the airfoils to their data as they load.
fn align_row(ui: &mut Ui, p: &Palette, align: &mut bool, text: &str, tip: &str) {
    row(ui, p, i18n::s("dialogs-points"), |ui| widgets::checkbox(ui, p, align, text).on_hover_text(tip));
}

/// What the chord of the points that load is: "The chord is 250 long and
/// level", "The chord is 1 long and turned 3.2 degrees".
fn chord_words(points: &[Vec2]) -> String {
    let Some(chord) = spline_airfoil_designer::geometry::Chord::of(points) else {
        return i18n::t("dialogs-no-chord");
    };
    let length = number(chord.length(), ".4g");
    let d = chord.direction();
    let degrees = d.y.atan2(d.x).to_degrees();
    if degrees.abs() < 0.05 {
        i18n::tf("dialogs-chord-level", &[("length", length.into())])
    } else {
        i18n::tf("dialogs-chord-turned", &[("length", length.into()), ("degrees", number(degrees, ".1f").into())])
    }
}

/// The body of the load window for several files: the list at the left, as
/// tall as the column beside it; in that column the file selected as the
/// load window shows one file (what was read, its mistakes, its preview,
/// its chord), or why it could not be read. Under both, how many files have
/// mistakes and how many were not read, and the box that aligns every file.
fn load_many_content(app: &mut App, ui: &mut Ui, p: &Palette, many: &mut LoadMany) {
    // The list keeps 6 rows under its head at least.
    let least = size::CONTROL_HEIGHT + 6.0 * size::ROW_HEIGHT;
    let height = many.column.max(least);
    let column = ui
        .horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = size::INSET;
            ui.allocate_ui_with_layout(egui::vec2(size::LOAD_LIST, height), Layout::top_down(Align::Min), |ui| {
                ui.set_width(size::LOAD_LIST);
                files_list(ui, p, many, height);
            });
            ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = size::CONTROL_GAP;
                let (align, selected) = (many.align, many.selected);
                match many.files.get_mut(selected) {
                    Some(Ok(report)) => {
                        if report.align != align {
                            report.align = align;
                            report.place();
                        }
                        // Each file its own table and preview.
                        ui.push_id(("load_many", selected), |ui| read_report_content(app, ui, p, report, false));
                    }
                    Some(Err(unread)) => {
                        let reason = unread.reason.trim_end().trim_end_matches('.');
                        sentence(ui, p, &i18n::tf("dialogs-unread", &[("reason", reason.into())]));
                    }
                    None => {}
                }
                ui.min_rect().height()
            })
            .inner
        })
        .inner;
    // The list ends with the tallest column shown yet, from the next frame:
    // the buttons stay where they are as other files are selected.
    if column > many.column + 0.5 {
        many.column = column;
        ui.ctx().request_repaint();
    }
    if let Some(told) = &many.told {
        muted(ui, p, told);
    }
    group_gap(ui);
    align_row(ui, p, &mut many.align, i18n::s("dialogs-align-all"), i18n::s("dialogs-align-all-tip"));
}

/// The list of the load window for several files, `height` tall with its
/// head: per file its name, its points and the count of its mistakes where
/// it has any (in alert), or that it was not read. A click or the keys
/// select a file; its tooltip says it all.
fn files_list(ui: &mut Ui, p: &Palette, many: &mut LoadMany, height: f32) {
    let heads = [i18n::s("dialogs-file"), i18n::s("dialogs-points"), i18n::s("dialogs-mistakes")];
    if many.list.is_none() {
        let lines: Vec<FileLine> = many
            .files
            .iter()
            .map(|f| match f {
                Ok(r) => {
                    let (points, mistakes) = (r.parsed.read_points.len(), r.findings().len());
                    let tip = match mistakes {
                        0 => i18n::tf("dialogs-file-tip", &[("source", r.source.as_str().into()), ("count", i18n::count(points))]),
                        m => i18n::tf(
                            "dialogs-file-tip-mistakes",
                            &[("source", r.source.as_str().into()), ("count", i18n::count(points)), ("mistakes", i18n::count(m))],
                        ),
                    };
                    let mistakes = if mistakes == 0 { String::new() } else { grouped(mistakes) };
                    FileLine { name: r.source.clone(), points: grouped(points), mistakes, tip, read: true }
                }
                Err(u) => FileLine { name: u.source.clone(), points: String::new(), mistakes: String::new(), tip: u.reason.clone(), read: false },
            })
            .collect();
        let points_width = plain_table::numbers_width(ui, heads[1], lines.iter().map(|l| l.points.as_str()));
        let mistakes_width = plain_table::numbers_width(ui, heads[2], lines.iter().map(|l| l.mistakes.as_str()));
        many.list = Some(FileList { lines, points_width, mistakes_width });
    }
    let list = many.list.as_ref().expect("made above");
    let columns = [
        Column { head: heads[0], width: None },
        Column { head: heads[1], width: Some(list.points_width) },
        Column { head: heads[2], width: Some(list.mistakes_width) },
    ];
    // The list takes the keys as the window opens: its first row.
    focus_here(ui, load_many_title());
    let table = PlainTable { id: "load_many_list", columns: &columns, rows: list.lines.len(), view: height - plain_table::HEAD, current: many.selected, selected: true };
    let chosen = table.show(ui, p, None, |ui, i, room| {
        let line = &list.lines[i];
        let name = cut_name(ui, "", &line.name, "", &egui::FontId::proportional(typeface::BASE), room);
        let last = if line.read { (line.mistakes.clone(), p.alert) } else { (i18n::t("dialogs-not-read"), p.pencil) };
        Row { cells: vec![(name, p.ink), (line.points.clone(), p.ink), last], name: line.name.clone(), tip: &line.tip }
    });
    if let Some(i) = chosen {
        many.select(i);
    }
}

/// `text`, the load window's first sentence, and after it, where the file
/// has lines after its first point that hold digits but give no point
/// (`skipped`, their numbers), how many it has and the first of them.
fn with_lines_left_out(text: String, skipped: &[usize]) -> String {
    match skipped.first() {
        None => text,
        Some(&first) => {
            let args = [("count", i18n::count(skipped.len())), ("first", first.into())];
            format!("{text} {}", i18n::tf("dialogs-skipped-lines", &args))
        }
    }
}

/// The mistakes part of the load window: the sentence and the table, as
/// many rows as leave the preview its least (3 at least, 6 at most).
fn mistakes_table(app: &mut App, ui: &mut Ui, p: &Palette, report: &mut ReadReport, after: f32, preview_min: f32) {
    const ROW: f32 = size::ROW_HEIGHT;
    const MAX_ROWS: usize = 6;
    const FEWEST_ROWS: usize = 3;
    let mistakes = report.findings().len();
    let removed: usize = report.findings().iter().zip(&report.accept).filter(|(_, a)| **a).map(|(f, _)| f.removed()).sum();
    let all = report.parsed.read_points.len();
    let args = [("source", report.source.as_str().into()), ("count", i18n::count(mistakes)), ("removed", i18n::count(removed)), ("all", i18n::count(all))];
    let message = i18n::tf(if removed == 0 { "dialogs-mistakes-none-checked" } else { "dialogs-mistakes-checked" }, &args);
    sentence(ui, p, &with_lines_left_out(message, &report.parsed.skipped_lines));
    group_gap(ui);

    // The table, its preview and what is under it share what the window
    // leaves: the table shows 6 rows, fewer (3 at least) where the preview
    // would otherwise be smaller than its least.
    let left = room(ui) - ui.min_rect().height() - plain_table::HEAD - size::INSET - after;
    let rows_fit = ((left - preview_min) / ROW).floor().max(0.0) as usize;
    let rows_shown = mistakes.min(rows_fit.clamp(FEWEST_ROWS, MAX_ROWS));

    let decimals = report.table_decimals();
    let rows: Vec<[String; 4]> = report
        .findings()
        .iter()
        .map(|f| [f.line.map_or(String::new(), |l| l.to_string()), fixed(f.point.x, decimals), fixed(f.point.y, decimals), f.description()])
        .collect();
    let column = |c: usize, head: &'static str| Column { head, width: Some(plain_table::numbers_width(ui, head, rows.iter().map(|r| r[c].as_str()))) };
    let columns = [column(0, i18n::s("dialogs-line")), column(1, "x"), column(2, "y"), Column { head: i18n::s("dialogs-mistake"), width: None }];
    let table = PlainTable {
        id: "read_report",
        columns: &columns,
        rows: rows.len(),
        view: ROW * rows_shown as f32,
        current: report.current,
        selected: report.selected.is_some(),
    };
    let checks = Checks { checked: &mut report.accept, all_tip: i18n::s("dialogs-make-all-tip"), one_tip: i18n::s("dialogs-make-one-tip") };
    let chosen = table.show(ui, p, Some(checks), |_, i, _| Row {
        cells: rows[i].iter().map(|text| (text.clone(), p.ink)).collect(),
        name: rows[i].iter().filter(|text| !text.is_empty()).cloned().collect::<Vec<_>>().join(" "),
        tip: i18n::s("dialogs-show-in-preview-tip"),
    });
    // Ctrl+C copies the row shown in the preview, tab separated as the
    // rows of the run log's tables.
    if let Some(row) = report.selected.and_then(|i| rows.get(i)) {
        if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
            app.copied(ui.ctx(), tab_row(row), i18n::s("dialogs-copied-mistake"));
        }
    }
    group_gap(ui);
    if let Some(i) = chosen {
        report.toggle_selected(i);
    }
}


/// The texts of a toggle with settings, and how it shows in the legend
/// strip: its swatch, and its name where every name fits.
struct SplitToggle<'a> {
    text: &'a str,
    tooltip: &'a str,
    arrow_tooltip: &'a str,
    id: &'a str,
    swatch: crate::plots::Swatch,
    show_name: bool,
    /// Whether there is a curve for it to draw on: without, the toggle is
    /// disabled, its arrow and settings stay live.
    live: bool,
}

/// Whether the settings drop-down of a toggle (`id`) is open.
pub fn settings_open(ctx: &egui::Context, id: &str) -> bool {
    ctx.data(|d| d.get_temp::<bool>(egui::Id::unique(id))).unwrap_or(false)
}

/// The legend strip's toggles with a settings popover: Curve, Curvature
/// comb, Deviation and Curvature points.
const LEGEND_POPOVERS: [&str; 4] = ["curve_settings", "comb_settings", "deviation_settings", "extrema_settings"];

/// Whether a settings popover of the legend strip is open where it was
/// drawn in the last frame. Its open state is kept as its own, not as
/// egui's one open popup, so `App::popover_open` does not see it; Esc
/// closes it and is not the window's then. One kept open while the strip
/// is not drawn (another tab of the sheet) holds no key.
pub fn legend_popover_open(ctx: &egui::Context) -> bool {
    LEGEND_POPOVERS.iter().any(|id| {
        let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique(id));
        settings_open(ctx, id) && ctx.memory(|m| m.areas().visible_last_frame(&layer))
    })
}

/// Where a popover of the legend strip opens: the strip stands under the
/// profile, so upward, over the profile, its left edge on its arrow's.
/// Where that does not fit, egui takes the first other place that does:
/// above with its right edge on the arrow's, then below, then beside.
const POPOVER_ALIGN: egui::RectAlign = egui::RectAlign::TOP_START;

/// Whether the popover `popup_id` of the arrow `arrow` stands above it
/// (`open`, where it is) or opens upward, so its chevron points by it
/// ([`widgets::menu_above`]). Before it was first shown its size is
/// unknown and egui places it as a point, as here.
fn popover_above(popup_id: egui::Id, open: bool, arrow: &egui::Response) -> bool {
    let place = widgets::MenuPlace { align: POPOVER_ALIGN, alternatives: None, estimate: 0.0 };
    widgets::menu_above(popup_id, open, arrow, place)
}

/// A toggle of the legend strip with a popover of settings above it;
/// returns whether it was toggled and whether a setting changed.
fn split_toggle(
    ui: &mut Ui,
    p: &crate::theme::Palette,
    toggle: SplitToggle,
    on: &mut bool,
    content: impl FnOnce(&mut Ui) -> bool,
) -> (bool, bool) {
    let SplitToggle { text, tooltip: tip, arrow_tooltip: arrow_tip, id, swatch, show_name, live } = toggle;
    let mut toggled = false;
    let mut changed = false;
    ui.horizontal(|ui| {
        // The toggle and its arrow, a point apart.
        ui.spacing_mut().item_spacing.x = 1.0;
        let left = egui::CornerRadius { nw: size::CONTROL_RADIUS, sw: size::CONTROL_RADIUS, ne: 0, se: 0 };
        let r = ui.add_enabled_ui(live, |ui| widgets::legend_toggle(ui, p, text, show_name, *on, tip, left, |painter, centre, look| swatch.paint(painter, p, centre, look))).inner;
        if r.clicked() {
            *on = !*on;
            toggled = true;
        }
        let right = egui::CornerRadius { nw: 0, sw: 0, ne: size::CONTROL_RADIUS, se: size::CONTROL_RADIUS };
        // The popover stays open while the rest of the window is used; its
        // arrow or Escape closes it. Whether it is open is kept here, not
        // as egui's one open popup: a combo box inside it opens a list,
        // which would take that place and close it.
        let popup_id = egui::Id::unique(id);
        let mut open = settings_open(ui.ctx(), id);
        let arrow = widgets::legend_arrow(ui, p, *on && live, open, arrow_tip, right, |arrow| popover_above(popup_id, open, arrow));
        if arrow.clicked() {
            open = !open;
        }
        let popup = egui::Popup::from_response(&arrow)
            .id(popup_id)
            .align(POPOVER_ALIGN)
            .frame(widgets::popover_frame(ui.style(), size::INSET))
            .close_behavior(egui::PopupCloseBehavior::IgnoreClicks);
        // Until the popover was first laid out, where it opens is not
        // known, nor which way the arrow points: it is laid out once,
        // unseen and untouchable, and the arrow points its way from the
        // next frame on.
        let measured = egui::AreaState::load(ui.ctx(), popup_id).is_some_and(|s| s.size.is_some());
        let popup = if open || measured {
            popup.open_bool(&mut open)
        } else {
            ui.ctx().request_repaint();
            popup.open(true).sizing_pass(true)
        };
        popup.show(|ui| changed = content(ui));
        ui.ctx().data_mut(|d| d.insert_temp(popup_id, open));
    });
    (toggled, changed)
}

/// The Curve toggle of `plot` and its sampling density; `live` where it
/// has a curve to draw on.
pub fn curve_toggle(ui: &mut Ui, p: &Palette, plot: &mut MainPlot, live: bool, show_name: bool) {
    use crate::plots::CURVE_DENSITIES;
    let mut density = plot.curve_density as f64;
    let toggle = SplitToggle {
        text: crate::i18n::s("toggle-curve"),
        tooltip: i18n::s("dialogs-overlay-curve-tip"),
        arrow_tooltip: i18n::s("dialogs-overlay-curve-settings"),
        id: "curve_settings",
        swatch: crate::plots::Swatch::Curve,
        show_name,
        live,
    };
    let (toggled, changed) = split_toggle(ui, p, toggle, &mut plot.show_curve, |ui| {
        let mut changed = false;
        form_row(ui, p, i18n::s("dialogs-density"), true, |ui| {
            let fmt = |v: f64| format!("{}", v.round() as i64);
            let parse = |t: &str| widgets::parse_scientific(t).map(f64::round);
            let step = |v: f64, k: i32| widgets::ladder_step(v, k, 1.0);
            let f = widgets::NumberFormat { format: &fmt, parse: &parse, step: &step };
            let range = (CURVE_DENSITIES.0 as f64, CURVE_DENSITIES.1 as f64);
            changed |= widgets::number_field(
                ui,
                p,
                "curve_density",
                &mut density,
                range,
                Field::new(
                    widgets::spin_width(ui, &[&fmt(range.0), &fmt(range.1)]),
                    i18n::s("dialogs-overlay-curve-density-tip"),
                ),
                &f,
            );
        });
        changed
    });
    plot.curve_density = (density.round() as usize).clamp(CURVE_DENSITIES.0, CURVE_DENSITIES.1);
    if toggled || changed {
        plot.refresh_curve();
    }
}

/// A popover's controls are all this wide: the widest of its fields.
fn popover_width(ui: &Ui) -> f32 {
    widgets::spin_width(ui, &["1000.0000", "1e+09"]).max(widgets::combo_width(ui, &Quantity::ALL.map(Quantity::name)))
}

/// The most points a side a NACA airfoil is made with: as many as the
/// points a fitted airfoil is saved with at most. Without an end, a slip of
/// the hand asked for more points than the memory holds, which ends the app.
pub const NACA_POINTS: usize = 100_000;

/// What the comb's Scale and Density fields take; a kept setting outside
/// is brought inside when it is read.
pub const COMB_HEIGHTS: (f64, f64) = (0.0, 1000.0);
pub const COMB_DENSITIES: (usize, usize) = (5, 2000);

/// The Curvature comb toggle and its settings: the quantity, the law
/// (compressed or linear), the scale (automatic, or fixed in chords where
/// the quantity is 1) and the density.
pub fn comb_toggle(ui: &mut Ui, p: &Palette, plot: &mut MainPlot, live: bool, show_name: bool) {
    use crate::plots::CombLaw;
    let mut settings = plot.comb;
    let tip = plot.comb_tip(i18n::s("dialogs-overlay-comb-tip"));
    let toggle = SplitToggle {
        text: crate::i18n::s("toggle-comb"),
        tooltip: &tip,
        arrow_tooltip: i18n::s("dialogs-overlay-comb-settings"),
        id: "comb_settings",
        swatch: crate::plots::Swatch::Comb,
        show_name,
        live,
    };
    let (toggled, changed) = split_toggle(ui, p, toggle, &mut plot.comb_on, |ui| {
        let mut changed = false;
        let width = popover_width(ui);
        form_row(ui, p, i18n::s("dialogs-quantity"), true, |ui| {
            let mut order = settings.quantity.order();
            changed |= widgets::named_combo(ui, p, "comb_quantity", i18n::s("dialogs-quantity"), &mut order, &Quantity::ALL.map(Quantity::name), width, "");
            settings.quantity = Quantity::ALL[order];
        });
        form_row(ui, p, i18n::s("dialogs-law"), true, |ui| {
            let laws = [
                (CombLaw::Compressed, i18n::s("dialogs-compressed"), i18n::s("dialogs-overlay-comb-compressed-tip")),
                (CombLaw::Linear, i18n::s("dialogs-linear"), i18n::s("dialogs-overlay-comb-linear-tip")),
            ];
            changed |= widgets::segmented(ui, p, &mut settings.law, &laws, width);
        });
        form_row(ui, p, i18n::s("dialogs-scale"), true, |ui| {
            let scales = [
                (true, i18n::s("dialogs-auto"), i18n::s("dialogs-overlay-comb-auto-tip")),
                (false, i18n::s("dialogs-fixed"), i18n::s("dialogs-overlay-comb-fixed-tip")),
            ];
            changed |= widgets::segmented(ui, p, &mut settings.auto, &scales, width);
        });
        form_row(ui, p, i18n::s("dialogs-fixed-scale"), !settings.auto, |ui| {
            let tip = i18n::s("dialogs-overlay-comb-scale-tip");
            ui.add_enabled_ui(!settings.auto, |ui| {
                changed |= widgets::scientific_field(ui, p, "comb_height", &mut settings.height, COMB_HEIGHTS, 0.01, Field::new(width, tip));
            });
        });
        form_row(ui, p, i18n::s("dialogs-density"), true, |ui| {
            changed |= widgets::int_field(ui, p, "comb_density", &mut settings.density, COMB_DENSITIES, Field::new(width, i18n::s("dialogs-comb-teeth-tip")), IntOptions::default())
        });
        changed
    });
    let measured = (plot.comb.quantity, plot.comb.density) != (settings.quantity, settings.density);
    plot.comb = settings;
    if toggled || (changed && plot.comb_on && measured) {
        plot.refresh_comb();
    }
}

/// The deviation scales the Scale field takes.
pub const DEVIATION_SCALES: (f64, f64) = (0.001, 1e9);

/// The Deviation toggle and its scale: automatic (a deviation as large as
/// the reference is 14 points long) or fixed (so many times its size).
pub fn deviation_toggle(ui: &mut Ui, p: &Palette, plot: &mut MainPlot, missed: bool, live: bool, show_name: bool) {
    let mut scale = plot.deviation_scale;
    let mut auto = plot.deviation_auto;
    let tip = plot.deviation_tip(i18n::s("dialogs-overlay-deviation-tip"));
    let toggle = SplitToggle {
        text: crate::i18n::s("toggle-deviation"),
        tooltip: &tip,
        arrow_tooltip: i18n::s("dialogs-overlay-deviation-settings"),
        id: "deviation_settings",
        swatch: crate::plots::Swatch::Deviation { missed },
        show_name,
        live,
    };
    let (toggled, _) = split_toggle(ui, p, toggle, &mut plot.deviation_on, |ui| {
        let mut changed = false;
        let width = popover_width(ui);
        form_row(ui, p, i18n::s("dialogs-scale"), true, |ui| {
            let scales = [
                (true, i18n::s("dialogs-auto"), i18n::s("dialogs-overlay-deviation-auto-tip")),
                (false, i18n::s("dialogs-fixed"), i18n::s("dialogs-overlay-deviation-fixed-tip")),
            ];
            changed |= widgets::segmented(ui, p, &mut auto, &scales, width);
        });
        form_row(ui, p, i18n::s("dialogs-fixed-scale"), !auto, |ui| {
            let tip = i18n::s("dialogs-overlay-deviation-scale-tip");
            ui.add_enabled_ui(!auto, |ui| {
                changed |= widgets::scientific_field(ui, p, "deviation_scale", &mut scale, DEVIATION_SCALES, 1.0, Field::new(width, tip));
            });
        });
        changed
    });
    plot.deviation_scale = scale;
    plot.deviation_auto = auto;
    if toggled {
        plot.refresh_deviation();
    }
}

/// The Curvature points toggle: the curvature extrema the report counts
/// and the inflections, on the profile and in the trace; its arrow opens
/// the option of the data's own curvature in the trace (`data_curvature`).
pub fn extrema_toggle(ui: &mut Ui, p: &Palette, plot: &mut MainPlot, live: bool, data_curvature: &mut bool, show_name: bool, mixing: bool) {
    let toggle = SplitToggle {
        text: crate::i18n::s("toggle-points"),
        tooltip: i18n::s("dialogs-overlay-points-tip"),
        arrow_tooltip: i18n::s("dialogs-overlay-points-settings"),
        id: "extrema_settings",
        swatch: crate::plots::Swatch::Points,
        show_name,
        live,
    };
    let (toggled, _) = split_toggle(ui, p, toggle, &mut plot.show_extrema, |ui| {
        // A mix has no data points whose curvature to draw.
        ui.add_enabled_ui(!mixing, |ui| {
            widgets::checkbox(ui, p, data_curvature, crate::trace::data_curvature_label())
                .tip(i18n::s(if mixing { "menu-fitting-only" } else { "dialogs-overlay-data-curvature-tip" }))
                .changed()
        })
        .inner
    });
    if toggled {
        plot.refresh_extrema();
    }
}

#[cfg(test)]
mod tests {
    use super::{decode, scale_ratio};
    use eframe::egui;

    /// The NACA dialog's sentence says what `Naca4` makes of the digits,
    /// for every code: symmetric (or without camber) exactly where the
    /// sides mirror each other, without thickness exactly where they meet.
    #[test]
    fn the_naca_digits_are_decoded_as_made() {
        use spline_airfoil_designer::bspline_varpro::airfoil::Naca4;
        for k in 0..10_000 {
            let code = format!("{k:04}");
            let said = decode(&code);
            assert!(said.starts_with(&format!("NACA {code}: ")), "{said}");
            let points = Naca4::new(&code, true).unwrap().points(21);
            let n = points.len();
            let mirrored = (0..n).all(|i| (points[i].y + points[n - 1 - i].y).abs() < 1e-12);
            let flat = (0..n).all(|i| (points[i].y - points[n - 1 - i].y).abs() < 1e-12);
            assert_eq!(mirrored, said.contains("symmetric") || said.contains("no camber"), "{said}");
            assert_eq!(flat, said.contains("no thickness"), "{said}");
        }
        assert_eq!(decode("2412"), "NACA 2412: 2% camber at 40% chord, 12% thick.");
        assert_eq!(decode("4012"), "NACA 4012: symmetric, 12% thick. Camber of 4% needs a second digit of 1 to 9.");
        assert_eq!(decode("241"), "The digits are the camber, its position and the thickness.");
    }

    /// The New NACA airfoil dialog's profile is as thick as the section is:
    /// its height over its chord is the thickness the last two digits say,
    /// also where the section is so thick that its height is what fits
    /// (review finding 297).
    #[test]
    fn the_naca_preview_is_true_to_scale() {
        use crate::theme::size;
        let ctx = egui::Context::default();
        crate::theme::install(&ctx, 0);
        for (code, thickness) in [("0006", 0.06), ("0012", 0.12), ("0024", 0.24), ("0040", 0.4)] {
            let store = crate::store::Store::open();
            let super::Dialog::Naca(mut naca) = super::Dialog::naca(&store) else { panic!("the NACA dialog") };
            naca.code = code.into();
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| super::naca_profile(ui, &crate::theme::Palette::new(false, 0), &mut naca, true));
            output.textures_delta.clear();
            let outline = egui::Rect::from_points(&naca.outline.as_ref().expect("drawn").1);
            let [w, h] = size::NACA_PROFILE;
            assert!((outline.height() / outline.width() - thickness).abs() < 0.003, "{code}: {outline:?}");
            assert!((outline.width() - w).abs() < 0.5 || (outline.height() - h).abs() < 0.5, "{code} fills its room: {outline:?}");
        }
    }

    /// A path too long for its place is cut from the left at a separator, a
    /// dot in it or not, a file name in the middle, keeping its extension
    /// and the last 8 characters of its stem.
    #[test]
    fn long_paths_and_names_are_cut_where_they_stay_readable() {
        use super::{cut_folder, cut_name};
        use crate::fonts::layout_width;
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let base = egui::FontId::proportional(crate::theme::typeface::BASE);
            let path = r"C:\Users\first.last\AppData\Local\Temp\airfoils\uiuc";
            assert_eq!(cut_folder(ui, "Writing to ", path, " now", &base, 1000.0), format!("Writing to {path} now"), "it fits");
            // Room for part of "Local": the cut goes on to the separator.
            let width = layout_width(ui, r"Writing to …cal\Temp\airfoils\uiuc now", &base);
            let cut = cut_folder(ui, "Writing to ", path, " now", &base, width);
            assert_eq!(cut, r"Writing to …\Temp\airfoils\uiuc now");
            assert!(layout_width(ui, &cut, &base) <= width, "{cut}");
            let name = "airfoil_library_2026_final.asfproj";
            let whole = format!("Reading {name}");
            assert_eq!(cut_name(ui, "Reading ", name, "", &base, 1000.0), whole);
            let width = layout_width(ui, &whole, &base) - 20.0;
            let cut = cut_name(ui, "Reading ", name, "", &base, width);
            assert!(cut.starts_with("Reading airfoil_") && cut.ends_with("…26_final.asfproj"), "{cut}");
            assert!(layout_width(ui, &cut, &base) <= width, "{cut}");
            let whole = format!("Cancel leaves {name} as it was.");
            let width = layout_width(ui, &whole, &base) - 20.0;
            let cut = cut_name(ui, "Cancel leaves ", name, " as it was.", &base, width);
            assert!(cut.starts_with("Cancel leaves airfoil_") && cut.ends_with("…26_final.asfproj as it was."), "{cut}");
        });
        // No painter takes the fonts' texture here.
        output.textures_delta.clear();
    }

    /// A dialog's place in the main window's points, in the points of a
    /// dialog window on a monitor of another scale: the same pixels. The
    /// main window at 100 % beside a 150 % primary monitor where the dialog
    /// is made: 1500 points there are 1000 of the dialog's.
    #[test]
    fn a_dialog_is_placed_in_its_own_monitor_s_points() {
        let at = egui::pos2(1500.0, 300.0);
        assert_eq!(at * scale_ratio(Some(1.0), Some(1.5)), egui::pos2(1000.0, 200.0));
        assert_eq!(at * scale_ratio(Some(1.5), Some(1.5)), at);
        assert_eq!(at * scale_ratio(None, Some(1.5)), at, "unknown: as it is");
    }
}

#[cfg(test)]
mod language_tests {
    //! The dialogs' texts in the languages: English as it always was,
    //! German whole, and nothing that bypasses the catalog.
    use super::{around_name, chord_words, decode, points_note, NAME_SLOT};
    use crate::i18n::{self, Locale, ThreadLocale};
    use spline_airfoil_designer::Vec2;

    /// A thin outline from the trailing edge round the nose at (0, 0) and
    /// back, `chord` long, its trailing edge `rise` above the nose.
    fn outline(chord: f64, rise: f64) -> Vec<Vec2> {
        [(1.0, rise), (0.5, 0.05), (0.0, 0.0), (0.5, -0.05), (1.0, rise)].iter().map(|&(x, y)| Vec2::new(chord * x, chord * y)).collect()
    }

    #[test]
    fn the_dialog_texts_read_in_english_as_they_always_did() {
        let _en = ThreadLocale::new(Locale::En);
        assert_eq!(points_note(81), "161 points in all, closer toward the leading and trailing edges");
        assert_eq!(points_note(1), "1 point in all, closer toward the leading and trailing edges");
        assert_eq!(around_name("dialogs-reading", &[("name", NAME_SLOT.into())]), ("Reading ".to_string(), String::new()));
        assert_eq!(around_name("dialogs-save-leaves", &[("name", NAME_SLOT.into())]), ("Cancel leaves ".to_string(), " as it was.".to_string()));
        let splines = around_name("dialogs-writing-splines", &[("count", i18n::count(1600)), ("folder", NAME_SLOT.into())]);
        assert_eq!(splines, ("Writing 1,600 spline files to ".to_string(), String::new()));
        assert_eq!(chord_words(&outline(250.0, 0.0)), "The chord is 250 long and level.");
    }

    #[test]
    fn the_dialog_texts_read_in_german() {
        let _de = ThreadLocale::new(Locale::De);
        assert_eq!(decode("2412"), "NACA 2412: 2\u{a0}% Wölbung bei 40\u{a0}% der Profiltiefe, 12\u{a0}% Dicke.");
        assert_eq!(decode("0012"), "NACA 0012: symmetrisch, 12\u{a0}% Dicke.");
        assert_eq!(points_note(1), "1 Punkt insgesamt, zur Vorder- und Hinterkante hin dichter");
        let (before, after) = around_name("dialogs-reading-files", &[("count", i18n::count(3)), ("files", NAME_SLOT.into())]);
        assert_eq!((before.as_str(), after.as_str()), ("", " werden gelesen"));
    }

    /// Every text these functions make comes from the catalog: in the
    /// pseudo locale nothing but data stands outside the markers.
    #[test]
    fn the_dialog_texts_all_come_from_the_catalog() {
        let _p = ThreadLocale::pseudo();
        let leftover = |text: &str| i18n::outside_markers(text).chars().filter(|c| c.is_alphabetic()).collect::<String>();
        for code in ["0000", "2410", "0010", "0012", "0412", "2012", "2412", "24"] {
            assert_eq!(leftover(&decode(code)), "", "{code}");
        }
        assert_eq!(leftover(&points_note(81)), "");
        assert_eq!(leftover(&chord_words(&outline(1.0, 0.0))), "");
        assert_eq!(leftover(&chord_words(&outline(1.0, 0.1))), "");
        assert_eq!(leftover(&chord_words(&[])), "");
    }
}
