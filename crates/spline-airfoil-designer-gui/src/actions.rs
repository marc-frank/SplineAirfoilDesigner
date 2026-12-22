//! Opening, creating, saving and exporting airfoils, fits and projects.

use std::cell::RefCell;
use std::path::{Component, Path, PathBuf, Prefix};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use web_time::Instant;

use spline_airfoil_designer::analysis::{default_tolerance_and_source, ToleranceSource};
use spline_airfoil_designer::batch::Batch;
use spline_airfoil_designer::bspline_varpro::airfoil::{resample, trailing_edge_segment, Naca4};
use spline_airfoil_designer::bspline_varpro::export::{self, merge_curves, Units};
use spline_airfoil_designer::formatting::file_stem;
use spline_airfoil_designer::geometry::{AirfoilData, Outline, Split};
use spline_airfoil_designer::io::{airfoil_data_text, decode, parse_airfoil_text, spline_data_text, LoadFrame, ParsedAirfoil, SplineFile};
use spline_airfoil_designer::models::FitResult;
use spline_airfoil_designer::project::v3::{self, Opened, ProjectWriter};
use spline_airfoil_designer::naming::{numbered, output_name, run_output_name};
use spline_airfoil_designer::project::{self, AirfoilKey, LoadedProject, ProjectAirfoil, ProjectFile, Run};
use spline_airfoil_designer::Result;

use crate::app::{App, Command};
use crate::dialogs::{CadChoice, Choice, Dialog, ReadReport, Unread};
use crate::explorer::Row;
use crate::i18n::{self, clause, count, FluentValue};

/// A message of `id` with its arguments, in the active language.
fn tf(id: &str, args: &[(&str, FluentValue<'_>)]) -> String {
    i18n::tf(id, args)
}

/// A whole number as it is written without grouping ("1600"), choosing
/// a plural as a number: what `format!("{n}")` gave.
fn plain(n: usize) -> FluentValue<'static> {
    FluentValue::from(n)
}

/// A button that names `name` while it is short, else its noun
/// ([`crate::dialogs::button_object`]), each a whole message: `with_name`
/// takes `$name`, `with_noun` is the button with the noun.
fn named_button(name: &str, with_name: &str, with_noun: &str) -> String {
    let short = name.is_empty() || !crate::dialogs::button_object(name, "").is_empty();
    if short {
        tf(with_name, &[("name", name.into())])
    } else {
        i18n::t(with_noun)
    }
}

/// The sentence after a question of removing or deleting rows.
fn restore_hint() -> String {
    i18n::t("actions-restore-hint")
}

/// The status verb the load window hands [`App::set_airfoil`], taken
/// apart: "Loaded", "Pasted" or "Created", the corrections made ("as
/// read", "with its correction", "with all 2 corrections", "with 1 of 2
/// corrections") and whether it loads "aligned", as
/// `crate::dialogs::ReadReport` puts them together, so the status is one
/// message in every language.
#[derive(Debug, PartialEq)]
struct LoadVerb {
    action: &'static str,
    corrections: &'static str,
    made: usize,
    all: usize,
    placed: &'static str,
}

/// The status after an airfoil loads, of the load window's `verb`:
/// "Loaded e387: 61 points", "Pasted t with 1 of 2 corrections,
/// aligned: 61 points".
fn airfoil_status(verb: &str, name: &str, points: &str) -> String {
    match LoadVerb::parse(verb) {
        Some(v) => tf(
            "actions-airfoil-status",
            &[
                ("action", v.action.into()),
                ("name", name.into()),
                ("corrections", v.corrections.into()),
                ("made", plain(v.made)),
                ("all", plain(v.all)),
                ("placed", v.placed.into()),
                ("points", points.into()),
            ],
        ),
        // A verb of no known form: as it is.
        None => {
            let (action, how) = verb.split_once(' ').unwrap_or((verb, ""));
            let how = if how.is_empty() { String::new() } else { format!(" {how}") };
            tf("actions-airfoil-status-other", &[("action", action.into()), ("name", name.into()), ("how", how.into()), ("points", points.into())])
        }
    }
}

impl LoadVerb {
    /// The verb taken apart: its token ("Loaded", "Pasted", "Created",
    /// never translated), then how the airfoil loads as the load window
    /// says it (`dialogs-load-how`), in the active language or in English.
    /// The how is matched whole against that message, so this works in
    /// every language.
    fn parse(verb: &str) -> Option<Self> {
        let (action, how) = verb.split_once(' ').unwrap_or((verb, ""));
        let action = match action {
            "Loaded" => "loaded",
            "Pasted" => "pasted",
            "Created" => "created",
            _ => return None,
        };
        let how = how.trim();
        let (corrections, made, all, placed) = if how.is_empty() { ("none", 0, 0, "none") } else { said_how(how).or_else(|| i18n::english(|| said_how(how)))? };
        Some(LoadVerb { action, corrections, made, all, placed })
    }
}

/// The corrections (`actions-airfoil-status`'s selector, `$made` of
/// `$all`) and the placing whose `dialogs-load-how` in the active language
/// is `how`: each form of the message is said with the numbers `how`
/// holds, and compared with it.
fn said_how(how: &str) -> Option<(&'static str, usize, usize, &'static str)> {
    let numbers: Vec<usize> = how.split(|c: char| !c.is_ascii_digit()).filter_map(|s| s.parse().ok()).collect();
    let n = |k: usize| numbers.get(k).copied();
    // The message's selector, this one's, and the numbers it says.
    let forms = [
        ("none", "none", Some((0, 0))),
        ("as-read", "read", Some((0, 0))),
        ("its", "its", Some((1, 1))),
        ("all", "all", n(0).map(|a| (a, a))),
        ("some", "some", n(0).zip(n(1))),
    ];
    for (key, corrections, counted) in forms {
        let Some((made, all)) = counted else { continue };
        for placed in ["none", "aligned"] {
            // Never both none: the load window then says no how at all.
            if (key, placed) == ("none", "none") {
                continue;
            }
            let args = [("corrections", key.into()), ("placed", placed.into()), ("made", made.into()), ("all", all.into())];
            if i18n::tf("dialogs-load-how", &args) == how {
                return Some((corrections, made, all, placed));
            }
        }
    }
    None
}

/// The text of a spline file of `fit`, as Save spline writes it: the
/// airfoil's `name`, the degree, each section's control points and knots,
/// and the continuity of each junction where it is known.
fn spline_text(fit: &FitResult, name: String, continuity: Option<Vec<String>>) -> Result<String> {
    let spline = SplineFile {
        name,
        degree: Some(fit.degree),
        control_points: fit.section_control_points.clone(),
        knots: Some(fit.all_knots()),
        continuity,
    };
    spline_data_text(&spline, Some(12))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
thread_local! {
    /// The folder a test's saves go to, in the picker's place.
    pub(crate) static SAVE_INTO: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    /// While set, the airfoil reader panics on this thread: a test's
    /// program error of the reader.
    pub(crate) static READER_TRIPS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The spline files File > Save splines of the selected runs writes.
pub struct SplinePlan {
    pub(crate) files: Vec<PlannedSpline>,
}

impl SplinePlan {
    /// The files' names, in order.
    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        self.files.iter().map(|f| f.name.as_str())
    }
}

/// A spline file to write: its name and the run it is of.
pub(crate) struct PlannedSpline {
    pub name: String,
    run: Arc<Run>,
    airfoil: Arc<ProjectAirfoil>,
}

impl PlannedSpline {
    /// The file's text, as Save spline writes the run when it is shown:
    /// its curve as shown, mapped by its transform where it has one.
    fn text(&self) -> Result<String> {
        let outline = &self.airfoil.outline;
        let name = if outline.name.is_empty() { outline.file_base().to_string() } else { outline.name.clone() };
        spline_text(&self.run.shown_result(), name, self.run.curve_continuity())
    }
}

/// The folder the splines of the selected runs are saved into: as the
/// status line names it, and the folder itself (on the desktop its path,
/// in the browser its id with web/fs.js).
pub(crate) struct SplineFolder {
    pub shown: String,
    #[cfg(not(target_arch = "wasm32"))]
    pub path: PathBuf,
    #[cfg(target_arch = "wasm32")]
    pub id: String,
}

/// Fewest pasted coordinates that make an airfoil.
const MIN_PASTED_POINTS: usize = 5;

/// How long a frame reads on in a project being opened, or writes on in
/// one being saved, before the window is drawn again: the bar moves ten
/// times a second.
pub const FILE_SLICE: Duration = Duration::from_millis(100);
/// The share of a project the first slice has to read or write for the
/// project to open or be saved without the dialog: such a project is open,
/// or saved, within a second. So too for airfoil files read and spline
/// files written together.
const AT_ONCE: f32 = 0.1;

/// Whether work given its first slice of time goes on behind the dialog
/// that shows how far it is: it is not done (`more`), and did less than a
/// tenth of it (`done`, the share done); else what is left is done at once.
fn behind_bar(more: bool, done: f32) -> bool {
    more && done < AT_ONCE
}

/// A project being read, a slice of time a frame, in the dialog that shows
/// how far the reading is.
pub struct Opening {
    opened: Opened,
    path: PathBuf,
    /// The file is one to list among the recent files.
    recent: bool,
    /// The file as it was when it was read; none in the browser, whose
    /// web/fs.js keeps its own.
    seen: Option<project::FileMark>,
}

impl Opening {
    /// Reads on for `slice`, a step at least; false when the file is read.
    pub fn read(&mut self, slice: Duration) -> bool {
        let start = Instant::now();
        loop {
            if !self.opened.advance() {
                return false;
            }
            if start.elapsed() >= slice {
                return true;
            }
        }
    }

    /// The share of the file that is read, 0 to 1.
    pub fn progress(&self) -> f32 {
        self.opened.progress()
    }

    /// The file's name.
    pub fn name(&self) -> String {
        self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }
}

/// Where a project being saved goes, chunk by chunk: on the desktop a
/// temporary file that replaces the project's file at the end, in the
/// browser the file the browser writes (or the parts of a download).
#[cfg(not(target_arch = "wasm32"))]
type ProjectSink = spline_airfoil_designer::project::FileSink;
#[cfg(target_arch = "wasm32")]
type ProjectSink = crate::web::SaveSink;

/// A project being saved: written a slice of time a frame, in the dialog
/// that shows how far the writing is. The bytes go to the file as they are
/// made, but the file takes its new content only at the end, so giving the
/// saving up (dropping it) leaves a file saved over as it was. The one
/// exception is a file chosen in the browser's save picker: Chrome and Edge
/// empty it as soon as it is chosen, so it is left empty, and the app says
/// so ([`SaveAnswer::GivenUp`]).
pub struct Saving {
    writer: ProjectWriter<ProjectSink>,
    path: PathBuf,
    /// The path becomes the project's file (Save project as).
    becomes: bool,
    /// Over the project's file also where something else wrote it since
    /// this window read it or last wrote it: the user said so.
    replace: bool,
    /// The project's mark of its last change to be saved
    /// ([`crate::explorer::Projects::change`]) when the saving began: what
    /// changed since is not in the file.
    change: u64,
    /// What goes on once the project is saved: the action that asked
    /// whether to save first.
    pub then: Option<Box<dyn FnOnce(&mut App)>>,
}

impl Saving {
    /// Writes on for `slice`; false when the bytes are whole, or the save
    /// was given up. It stops early while the file has not yet taken what
    /// was written (the browser writes in its own time, and holds what
    /// waits in memory), so it may write nothing in a frame.
    pub fn write(&mut self, slice: Duration) -> bool {
        let start = Instant::now();
        loop {
            if self.waits() {
                return true;
            }
            if !self.writer.advance() || self.given_up() {
                return false;
            }
            if start.elapsed() >= slice {
                return true;
            }
        }
    }

    /// The share of the project that is written, 0 to 1.
    pub fn progress(&self) -> f32 {
        self.writer.progress()
    }

    /// The file's name.
    pub fn name(&self) -> String {
        self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }

    /// The user gave the save up outside the app: in the browser, the
    /// picker that asked where to save was cancelled. The desktop asks
    /// before the saving begins.
    fn given_up(&self) -> bool {
        #[cfg(target_arch = "wasm32")]
        return self.writer.sink().cancelled();
        #[cfg(not(target_arch = "wasm32"))]
        false
    }

    /// The file has not yet taken enough of what was written for more to
    /// be written now: in the browser, while the picker is open or the
    /// disk is slower than the writer. The desktop writes each chunk
    /// before it goes on.
    fn waits(&self) -> bool {
        #[cfg(target_arch = "wasm32")]
        return self.writer.sink().busy();
        #[cfg(not(target_arch = "wasm32"))]
        false
    }
}

/// A save of the project that the browser answers later (it asks where to
/// save, and writes the file in its own time): from its beginning until the
/// browser says how it went ([`App::save_answered`]). Which save it is, the
/// project it is of and how that project was, and what goes on when it is
/// saved.
pub struct SavedLater {
    /// The browser's number of the save, which its answer carries.
    pub number: u64,
    /// The project saved ([`crate::explorer::Projects::id`]).
    pub project: u64,
    /// The project's mark of its last change to be saved
    /// ([`crate::explorer::Projects::change`]) when the saving began: what
    /// changed since is not in the file.
    pub change: u64,
    /// The action that asked whether to save first.
    pub then: Option<Box<dyn FnOnce(&mut App)>>,
}

/// How a save of the project went, as the browser says once it knows.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub enum SaveAnswer {
    /// The file `path` holds the project now.
    Written(PathBuf),
    /// Not saved over the file `path`: something else wrote it since the
    /// page read it or last wrote it (another tab, another program), and
    /// the file is as it was.
    Changed(PathBuf),
    /// The picker that asked where to save was cancelled.
    Cancelled,
    /// It failed: why, as the status line says it; `emptied` when a file
    /// the picker chose is left empty.
    Failed { why: String, emptied: bool },
    /// Given up before it ended (Cancel, or a failure the status line
    /// already says): what to say of a file the picker chose, which is
    /// left empty, if there is one.
    GivenUp { emptied: Option<String> },
}

/// Where a project comes from: a file, or the bytes of one the browser read.
enum ProjectSource {
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Path(PathBuf),
    /// Read by the browser; `path` when it can be written back.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    Bytes {
        name: String,
        bytes: Vec<u8>,
        path: Option<String>,
    },
}

/// Whether `a` and `b` are one file: on the desktop the same file however
/// the two paths spell it, as the system resolves them (`..`, a symbolic
/// link, on Windows a letter's case); in the browser the same path of a
/// file it keeps (`fsa/<id>/<name>`, crate::web), never a bare name,
/// which is all a download or a file read without a handle has.
fn same_file(a: &Path, b: &Path) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    return a == b || std::fs::canonicalize(a).is_ok_and(|a| std::fs::canonicalize(b).is_ok_and(|b| a == b));
    #[cfg(target_arch = "wasm32")]
    return a == b && crate::web::fsa_id(&a.to_string_lossy()).is_some();
}

/// A file name as messages say it: "library.splineairfoil".
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// An airfoil's points as messages say them: "161 points in 2 sections of
/// 81", "160 points in 2 sections of 81 and 80", "61 points".
pub(crate) fn points_words(a: &AirfoilData) -> String {
    let points = count(a.coordinates.len());
    let sizes: Vec<String> = a.sections.iter().map(|s| i18n::grouped(s.len())).collect();
    match &sizes[..] {
        [] | [_] => tf("actions-points", &[("points", points)]),
        [first, rest @ ..] if rest.iter().all(|s| s == first) => tf(
            "actions-points-in-equal-sections",
            &[("points", points), ("sections", plain(sizes.len())), ("size", first.as_str().into())],
        ),
        _ => tf("actions-points-in-sections", &[("points", points), ("sections", plain(sizes.len())), ("sizes", i18n::and_list(&sizes).into())]),
    }
}

/// Reads an airfoil's text as [`parse_airfoil_text`] does: a file's,
/// opened alone or with others, or a text pasted. A program error of the
/// reader (a panic, 17.2) is an error that says what the panic says, so
/// that nothing is read and the app goes on. In the browser a panic cannot
/// be caught and ends the app all the same.
fn read_airfoil_text(text: &str, name: Option<&str>) -> Result<Option<ParsedAirfoil>> {
    std::panic::catch_unwind(|| {
        #[cfg(all(test, not(target_arch = "wasm32")))]
        if READER_TRIPS.with(std::cell::Cell::get) {
            panic!("the reader tripped");
        }
        parse_airfoil_text(text, name)
    })
    .map_err(|panic| spline_airfoil_designer::Error(spline_airfoil_designer::batch::panic_message(&*panic)))
}

/// "Cannot open { $name }: { $reason }", the reason as a clause.
fn cannot_open(name: &str, why: &str) -> String {
    tf("actions-cannot-open", &[("name", name.into()), ("reason", clause(why).into())])
}

/// What a file of another type says: "Cannot open .x files. Open an
/// airfoil (.dat) or a project (.splineairfoil)." Projects of the old
/// extension (.asfproj) open too; the message names the one they are saved
/// with.
pub(crate) fn cannot_open_type(ext: &str) -> String {
    if ext.is_empty() {
        tf("actions-cannot-open-no-extension", &[("project", project::EXTENSION.into())])
    } else {
        tf("actions-cannot-open-type", &[("ext", ext.into()), ("project", project::EXTENSION.into())])
    }
}

/// Why a file of several is not loaded for its type: "Cannot open
/// notes.txt: it is not an airfoil file (.dat)."
fn not_an_airfoil(source: &str) -> String {
    tf("actions-not-an-airfoil", &[("name", source.into())])
}

/// Why an outline is not added: "Cannot open e387: ..." with why the
/// settings cannot cut it.
fn cannot_cut(outline: &Outline, why: &str) -> String {
    cannot_open(outline.display_name(), why)
}

/// What a folder without airfoil files says: "No airfoils in uiuc: the
/// folder holds no .dat files."
fn no_airfoils_in(folder: &str) -> String {
    tf("actions-no-airfoils-in", &[("folder", folder.into())])
}

/// What `folders` (several) without airfoil files say: "No airfoils in
/// the 2 folders: they hold no .dat files."
fn no_airfoils_in_folders(folders: usize) -> String {
    tf("actions-no-airfoils-in-folders", &[("count", plain(folders))])
}

/// Why a folder could not be read: "Cannot read the folder uiuc: access
/// is denied."
fn folder_unread(folder: &str, error: &str) -> String {
    tf("actions-folder-unread", &[("folder", folder.into()), ("reason", clause(error).into())])
}

/// A file the browser read, of several read together: its name, its bytes
/// or why they could not be read, and its path where it can be written
/// back (crate::web). `folder`: a folder that could not be read, in place
/// of its files.
pub struct ReadFile {
    pub name: String,
    pub bytes: std::result::Result<Vec<u8>, String>,
    pub path: Option<String>,
    pub folder: bool,
}

impl ReadFile {
    /// Why it was not read at all, the browser's `error`: "Cannot open
    /// a.dat: ...", "Cannot read the folder uiuc: ...".
    fn unread(&self, error: &str) -> String {
        if self.folder {
            folder_unread(&self.name, error)
        } else {
            cannot_open(&self.name, error)
        }
    }
}

/// A file of several to read for the load window: a file on disk (the
/// desktop), one the browser read, or one known already not to be read.
pub(crate) enum ToRead {
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Path(PathBuf),
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    Read(ReadFile),
    Unread(Unread),
}

impl ToRead {
    /// The file's name, as the load window lists it.
    fn name(&self) -> String {
        match self {
            ToRead::Path(path) => file_name(path),
            ToRead::Read(f) => f.name.clone(),
            ToRead::Unread(unread) => unread.source.clone(),
        }
    }

    /// The file read, to load aligned to its data or not, for the load
    /// window; why not.
    fn read(self, align: bool) -> std::result::Result<ReadReport, Unread> {
        let (source, stem, parsed, path) = match self {
            ToRead::Unread(unread) => return Err(unread),
            ToRead::Path(path) => {
                let source = file_name(&path);
                if extension(&path) != ".dat" {
                    return Err(Unread { reason: not_an_airfoil(&source), source });
                }
                let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                let parsed = spline_airfoil_designer::io::read_text(&path).and_then(|text| read_airfoil_text(&text, Some(&stem)));
                (source, stem, parsed, path.to_string_lossy().into_owned())
            }
            ToRead::Read(f) => {
                let source = f.name.clone();
                // Not read at all (a folder that could not be), or not an airfoil.
                let bytes = match &f.bytes {
                    Err(e) => return Err(Unread { reason: f.unread(e), source }),
                    Ok(_) if extension(Path::new(&f.name)) != ".dat" => return Err(Unread { reason: not_an_airfoil(&source), source }),
                    Ok(bytes) => bytes,
                };
                let stem = Path::new(&f.name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                (source, stem.clone(), read_airfoil_text(&decode(bytes), Some(&stem)), f.path.clone().unwrap_or_default())
            }
        };
        read_report(parsed, &stem, &path, "Loaded", align).map_err(|reason| Unread { source, reason })
    }
}

/// Airfoil files read together (Open, Open folder of airfoils, a drop, the
/// browser's picker) on their way to the load window: on the desktop by
/// threads of their own, in the browser a slice of time a frame, in the
/// dialog that shows how far the reading is. Cancel gives the reading up:
/// nothing is loaded, as the load window's Cancel loads nothing.
pub struct ReadingAirfoils {
    batch: Batch<ToRead, std::result::Result<ReadReport, Unread>>,
    /// The files' names, in the batch's order.
    names: Vec<String>,
    align: bool,
}

impl ReadingAirfoils {
    /// Reads on for `slice` (on the desktop, waits that long for the
    /// threads); false when every file is read.
    pub fn read(&mut self, slice: Duration) -> bool {
        self.batch.run_for(slice)
    }

    /// The share of the files that are read, 0 to 1.
    pub fn progress(&self) -> f32 {
        self.batch.progress()
    }

    /// How many files are read.
    pub fn count(&self) -> usize {
        self.batch.len()
    }

    /// Whether threads read them (the desktop): the window need not wait.
    pub fn in_background(&self) -> bool {
        self.batch.threaded()
    }
}

/// A spline file of Save splines of the selected runs to write: what it is
/// of, and on the desktop where it goes.
struct SplineTask {
    file: PlannedSpline,
    #[cfg(not(target_arch = "wasm32"))]
    path: PathBuf,
}

/// What became of a spline file: written (on the desktop), its name and
/// text to write (the browser writes them all together), or its name and
/// why it could not be.
#[cfg(not(target_arch = "wasm32"))]
type SplineWritten = std::result::Result<(), (String, String)>;
#[cfg(target_arch = "wasm32")]
type SplineWritten = std::result::Result<(String, String), (String, String)>;

impl SplineTask {
    fn write(self) -> SplineWritten {
        let name = self.file.name.clone();
        let text = self.file.text().map_err(|e| (name.clone(), e.0))?;
        #[cfg(not(target_arch = "wasm32"))]
        return std::fs::write(&self.path, text).map_err(|e| (name, e.to_string()));
        #[cfg(target_arch = "wasm32")]
        Ok((name, text))
    }
}

/// Why File > Export runs as Parquet waits: an export is still writing.
/// The English of [`exporting`], for code that needs a constant.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) const EXPORTING: &str = "The runs are still being exported";

/// Why File > Export runs as Parquet waits, in the active language.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn exporting() -> &'static str {
    i18n::s("actions-exporting")
}

/// The status while closing waits for an export of the runs to write its
/// file, in English ([`closing_after_export`] says it).
#[cfg(not(target_arch = "wasm32"))]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const CLOSING_AFTER_EXPORT: &str = "The window closes once the runs are exported";

/// The status while closing waits for an export of the runs.
#[cfg(not(target_arch = "wasm32"))]
fn closing_after_export() -> &'static str {
    i18n::s("actions-closing-after-export")
}

/// An export of the runs as Parquet, writing on its thread
/// ([`App::export_runs`]).
#[cfg(not(target_arch = "wasm32"))]
pub struct Exporting {
    pub(crate) path: PathBuf,
    pub(crate) thread: std::thread::JoinHandle<spline_airfoil_designer::Result<usize>>,
}

/// The splines of the selected runs being saved, in the dialog that shows
/// how far it is: on the desktop each file made and written by threads of
/// their own, in the browser each made a slice of time a frame and then
/// written together. A file is whole once written: Cancel keeps those
/// written (the browser has written none yet).
pub struct SavingSplines {
    batch: Batch<SplineTask, SplineWritten>,
    /// The files' names, in the batch's order.
    names: Vec<String>,
    folder: SplineFolder,
    /// Files there already that were skipped.
    skipped: usize,
}

impl SavingSplines {
    /// Writes on for `slice` (on the desktop, waits that long for the
    /// threads); false when every file is done.
    pub fn write(&mut self, slice: Duration) -> bool {
        self.batch.run_for(slice)
    }

    /// The share of the files that are done, 0 to 1.
    pub fn progress(&self) -> f32 {
        self.batch.progress()
    }

    /// How many files it writes.
    pub fn count(&self) -> usize {
        self.batch.len()
    }

    /// The folder, as the status line names it.
    pub fn folder(&self) -> &str {
        &self.folder.shown
    }

    /// Whether threads write them (the desktop): the window need not wait.
    pub fn in_background(&self) -> bool {
        self.batch.threaded()
    }
}

/// An airfoil file read, for the load window; why not, as the window or
/// the status line says it, where it could not be read or holds no
/// coordinates. `path` is empty for a file the browser read. `align`: to
/// load aligned to its data.
fn read_report(parsed: Result<Option<ParsedAirfoil>>, filename: &str, path: &str, verb: &str, align: bool) -> std::result::Result<ReadReport, String> {
    let source = Path::new(path).file_name().map_or_else(|| format!("{filename}.dat"), |f| f.to_string_lossy().into_owned());
    // A browser's path (fsa/<id>/<name>) ends in the name too.
    match parsed {
        Err(e) => Err(cannot_open(&source, &e.0)),
        Ok(None) => Err(tf("actions-no-coordinates", &[("name", source.as_str().into())])),
        Ok(Some(parsed)) => {
            let name = parsed.name.clone().unwrap_or_else(|| filename.to_string());
            Ok(ReadReport::placed_in(parsed, &source, filename, &name, path, verb, align))
        }
    }
}

/// A save that failed: "Could not save library.asfproj: the disk is
/// full. The file on disk is unchanged." (a project is written beside its
/// file and put in its place only when whole).
pub(crate) fn could_not_save(path: &Path, error: &str) -> String {
    let why = save_failed_reason(error).trim_end_matches('.');
    tf("actions-could-not-save-unchanged", &[("name", file_name(path).into()), ("reason", clause(why).into())])
}

/// The reason of a save the core says failed (`core-save-failed`, "Save
/// failed: { $reason }"), without the words around it, in the active
/// language or in English; any other error as it is.
fn save_failed_reason(error: &str) -> &str {
    // A character no reason holds, where the reason goes.
    const MARK: &str = "\u{E000}";
    let shape = || i18n::tf("core-save-failed", &[("reason", MARK.into())]);
    for shape in [shape(), i18n::english(shape)] {
        let Some((before, after)) = shape.split_once(MARK) else { continue };
        if let Some(reason) = error.strip_prefix(before).and_then(|r| r.strip_suffix(after)) {
            return reason;
        }
    }
    error
}

/// What a finished save says: "Saved C:\a.dat" (the browser downloads the
/// file: "Downloaded a.dat").
fn saved(path: &Path) -> String {
    let id = if cfg!(target_arch = "wasm32") { "actions-downloaded" } else { "actions-saved" };
    tf(id, &[("path", path.display().to_string().into())])
}

/// The file a pasted text names, if it names one the app opens. On Windows
/// only a path on a drive does ("C:\foils\e387.dat"): looking for a file
/// on a server (`\\host\share\e387.dat`) signs the user in to that
/// server, and a web page can put such a text on the clipboard. A file on a
/// server opens with the picker or by dropping it.
fn pasted_path(text: &str) -> Option<PathBuf> {
    let path = PathBuf::from(text.trim().trim_matches('"'));
    let on_a_drive = matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)));
    ((extension(&path) == ".dat" || is_project(&path)) && (on_a_drive || !cfg!(windows))).then_some(path)
}

/// Why a file is not opened while a fit runs.
fn fit_runs_open() -> &'static str {
    i18n::s("actions-fit-runs-open")
}

pub(crate) fn extension(path: &Path) -> String {
    path.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default()
}

/// The major number of a format version ("2.0.0": 2); 0 for a version
/// without one.
fn major_version(version: &str) -> u32 {
    version.split('.').next().and_then(|m| m.trim().parse().ok()).unwrap_or(0)
}

/// The files the app opens, by their extensions: airfoil coordinates and
/// projects, of the extension they are saved with and of the one versions
/// up to 0.2.1 saved. What is dropped on the window and what the side
/// bar's Open offers are these.
pub const OPENABLE: [&str; 3] = ["dat", project::EXTENSION, project::OLD_EXTENSION];

/// Whether the file at `path` is a project, by its extension
/// (`.splineairfoil` or `.asfproj`, in any case).
pub(crate) fn is_project(path: &Path) -> bool {
    project::is_project_file(path)
}

/// Whether the app opens the file at `path`, by its extension.
pub fn openable(path: &Path) -> bool {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).is_some_and(|e| OPENABLE.contains(&e.as_str()))
}

/// Keeps the load window's Align to data for the next load, in the place
/// of the two boxes of versions before.
pub(crate) fn keep_load_align(store: &mut crate::store::Store, align: bool) {
    for (key, on) in [("load/align", align), ("load/normalize", false)] {
        if store.bool(key, false) != on {
            store.set_bool(key, on);
        }
    }
}

impl App {
    /// File > Open, Ctrl+O, the side bar's Open and the empty window's
    /// first button: any file the app opens, an airfoil or a project;
    /// several airfoils wait in the load window together, a project opens
    /// alone.
    pub fn on_open(&mut self) {
        if self.refused(Command::Open) {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(paths) = self
            .file_dialog()
            .set_title(i18n::s("actions-dialog-open"))
            .set_directory(crate::parent::home())
            .add_filter(i18n::s("actions-filter-airfoils-and-projects"), &OPENABLE)
            .add_filter(i18n::s("actions-filter-airfoil-data"), &["dat"])
            .add_filter(i18n::s("actions-filter-spline-project"), &project::EXTENSIONS)
            .pick_files()
        {
            self.open_airfoil_paths(&paths);
        }
        #[cfg(target_arch = "wasm32")]
        crate::web::pick_files(i18n::s("actions-dialog-open"), i18n::s("actions-filter-airfoils-and-projects"), &OPENABLE);
    }

    /// File > Open folder of airfoils: every airfoil file of a folder (not
    /// its subfolders), sorted by name. In the browser where it can open
    /// folders (Chrome, Edge); the folder arrives later.
    pub fn on_open_folder(&mut self) {
        if self.refused(Command::OpenFolder) {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(folder) = self.file_dialog().set_title(i18n::s("actions-dialog-open-folder")).set_directory(crate::parent::home()).pick_folder() {
            self.open_airfoil_paths(&[folder]);
        }
        #[cfg(target_arch = "wasm32")]
        crate::web::pick_airfoil_folder();
    }

    /// Opens airfoil files and folders chosen or dropped together: a
    /// project among them opens alone; else every airfoil file, and those
    /// of each folder (sorted by name, not its subfolders), waits in the
    /// load window, as one file does alone. A file of another type is
    /// listed as one that could not be read.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn open_airfoil_paths(&mut self, paths: &[PathBuf]) {
        if self.refused_while_fitting(fit_runs_open()) {
            return;
        }
        if let Some(project) = paths.iter().find(|p| !p.is_dir() && is_project(p)) {
            return self.open_path(project);
        }
        // The files chosen by name, then each folder's.
        let (folders, mut files): (Vec<&PathBuf>, Vec<&PathBuf>) = paths.iter().partition(|p| p.is_dir());
        files.sort_by_key(|p| file_name(p));
        let mut listed: Vec<std::result::Result<PathBuf, Unread>> = files.into_iter().map(|p| Ok(p.clone())).collect();
        for folder in &folders {
            match spline_airfoil_designer::naming::airfoil_files(folder) {
                Ok(names) => listed.extend(names.into_iter().map(|n| Ok(folder.join(n)))),
                Err(e) => {
                    let source = file_name(folder);
                    listed.push(Err(Unread { reason: folder_unread(&source, &e.0), source }));
                }
            }
        }
        match &listed[..] {
            [] => match &folders[..] {
                [folder] => self.fail(no_airfoils_in(&file_name(folder))),
                _ => self.fail(no_airfoils_in_folders(folders.len())),
            },
            [Ok(path)] => self.open_path(path),
            [Err(u)] => self.fail(u.reason.clone()),
            _ => self.begin_reading(listed.into_iter().map(|l| l.map_or_else(ToRead::Unread, ToRead::Path)).collect()),
        }
    }

    /// Opens files the browser read together (chosen in its picker, of a
    /// folder, dropped): a project among them opens alone; else the airfoil
    /// files wait in the load window, one alone as it always did. `folders`:
    /// the folders chosen or dropped, which say so when they hold none.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn open_read_files(&mut self, mut files: Vec<ReadFile>, folders: &[String]) {
        if self.refused_while_fitting(fit_runs_open()) {
            return;
        }
        if let Some(k) = files.iter().position(|f| is_project(Path::new(&f.name))) {
            let f = files.swap_remove(k);
            return match &f.bytes {
                Ok(bytes) => self.open_bytes(&f.name, bytes, f.path.as_deref()),
                Err(e) => self.fail(f.unread(e)),
            };
        }
        match &files[..] {
            // Nothing chosen says nothing; folders without airfoils say so.
            [] => match folders {
                [] => {}
                [folder] => self.fail(no_airfoils_in(folder)),
                _ => self.fail(no_airfoils_in_folders(folders.len())),
            },
            [f] => match &f.bytes {
                Ok(bytes) => self.open_bytes(&f.name, bytes, f.path.as_deref()),
                Err(e) => self.fail(f.unread(e)),
            },
            _ => self.load_read_files(files),
        }
    }

    /// The load window for several files the browser read.
    fn load_read_files(&mut self, files: Vec<ReadFile>) {
        self.begin_reading(files.into_iter().map(ToRead::Read).collect());
    }

    /// Reads several airfoil files for the load window: at once where they
    /// are read within a second (as a project is opened), else in a dialog
    /// that shows how far the reading is and can cancel it. On the desktop
    /// threads read them, so the window is drawn meanwhile; the browser
    /// reads them between its frames.
    fn begin_reading(&mut self, files: Vec<ToRead>) {
        let align = self.load_align();
        let names = files.iter().map(ToRead::name).collect();
        let mut batch = Batch::new(files, move |file: ToRead| file.read(align));
        batch.spawn(self.work_threads);
        let mut reading = ReadingAirfoils { batch, names, align };
        if behind_bar(reading.read(self.file_slice), reading.progress()) {
            self.show_progress(tf("actions-opening-files", &[("count", count(reading.count()))]));
            self.dialog = Some(Dialog::ReadingAirfoils(reading));
            return;
        }
        self.finish_reading(reading);
    }

    /// The load window for the files read (what is left of them is read now).
    /// A file whose reading failed with a panic is listed as not read, with
    /// what the panic says.
    pub fn finish_reading(&mut self, reading: ReadingAirfoils) {
        let ReadingAirfoils { batch, names, align } = reading;
        let read = batch.finish().into_iter().zip(names).map(|(read, source)| {
            read.unwrap_or_else(|panic| Err(Unread { reason: cannot_open(&source, &panic), source }))
        });
        self.dialog = Some(Dialog::LoadMany(crate::dialogs::LoadMany::new(read.collect(), align)));
    }

    /// Whether the load window aligns airfoils at first: the user's last
    /// choice, off at first. Versions before had two boxes; either of them
    /// on was an airfoil placed, so it is on.
    pub(crate) fn load_align(&self) -> bool {
        self.store.bool("load/align", false) || self.store.bool("load/normalize", false)
    }

    /// Loads the files of the load window for several: every one that was
    /// read, with its own corrections checked, joins the project (one it
    /// holds already is not added twice), aligned to its data with `align`,
    /// and the first is shown with its latest fit. "Loaded 3 airfoils,
    /// aligned | 1 could not be read"; the message log says why of each.
    pub fn load_many(&mut self, files: Vec<std::result::Result<ReadReport, Unread>>, align: bool) {
        let mut failed = 0;
        let (mut outlines, mut paths) = (Vec::new(), Vec::new());
        for file in files {
            let mut r = match file {
                Ok(r) => r,
                Err(unread) => {
                    failed += 1;
                    self.log_error(unread.reason);
                    continue;
                }
            };
            let (coords, precision) = r.take_loads();
            let outline = Outline { coordinates: coords, filename: std::mem::take(&mut r.filename), name: std::mem::take(&mut r.name), precision };
            match self.cut_by_settings(&outline) {
                Ok(_) => {
                    outlines.push(outline);
                    paths.push(std::mem::take(&mut r.path));
                }
                Err(e) => {
                    failed += 1;
                    self.log_error(cannot_cut(&outline, &e.0));
                }
            }
        }
        let keys = self.add_outlines(outlines, &paths);
        if align {
            self.align_loaded(&keys);
        }
        let (first, loaded) = (keys.first().copied(), keys.len());
        // The box keeps its last choice, the first file loaded tops the
        // recent files: one write of the settings.
        self.store.set_many(|store| {
            keep_load_align(store, align);
            store.add_recents(paths.iter().filter(|p| !p.is_empty()).map(Path::new));
        });
        if let Some(key) = first {
            self.show_airfoil(key);
            if let Some(run) = self.projects.last_run_of(key).cloned() {
                self.show_run(&run);
            }
        }
        let status = tf("actions-loaded-airfoils", &[("count", count(loaded)), ("placed", if align { "aligned" } else { "none" }.into())]);
        if failed > 0 {
            let status = tf("actions-loaded-some-unread", &[("status", status.into()), ("count", count(failed))]);
            self.fail_after_logged(status);
        } else {
            self.set_status(status);
        }
    }

    /// Opens a file the browser read: an airfoil or a project.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn open_bytes(&mut self, name: &str, bytes: &[u8], path: Option<&str>) {
        if self.refused_while_fitting(fit_runs_open()) {
            return;
        }
        let ext = extension(Path::new(name));
        if is_project(Path::new(name)) {
            self.open_project_from(ProjectSource::Bytes { name: name.to_string(), bytes: bytes.to_vec(), path: path.map(String::from) });
        } else if ext == ".dat" {
            let stem = Path::new(name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let parsed = read_airfoil_text(&decode(bytes), Some(&stem));
            self.set_parsed_airfoil(parsed, &stem, path.unwrap_or(""));
        } else {
            self.fail(cannot_open_type(&ext));
        }
    }

    /// Opens an airfoil or project file (recent files, drag and drop).
    pub fn open_path(&mut self, path: &Path) {
        if self.refused_while_fitting(fit_runs_open()) {
            return;
        }
        // The browser reopens a file it was allowed to keep; it answers later.
        #[cfg(target_arch = "wasm32")]
        crate::web::reopen(&path.to_string_lossy());
        #[cfg(not(target_arch = "wasm32"))]
        {
            if !path.is_file() {
                self.store.remove_recent(&path.to_string_lossy());
                self.fail(tf("actions-not-found", &[("path", path.display().to_string().into())]));
                return;
            }
            if is_project(path) {
                self.open_project(path);
            } else {
                self.load_airfoil(path);
            }
        }
    }

    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    fn load_airfoil(&mut self, path: &Path) {
        let ext = extension(path);
        if ext != ".dat" {
            self.fail(cannot_open_type(&ext));
            return;
        }
        let filename = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let parsed = spline_airfoil_designer::io::read_text(path).and_then(|text| read_airfoil_text(&text, Some(&filename)));
        self.set_parsed_airfoil(parsed, &filename, &path.to_string_lossy());
    }

    /// Makes a read airfoil file the airfoil; `path` is empty for one the
    /// browser read.
    fn set_parsed_airfoil(&mut self, parsed: Result<Option<ParsedAirfoil>>, filename: &str, path: &str) {
        match read_report(parsed, filename, path, "Loaded", self.load_align()) {
            Ok(report) => self.offer(report),
            Err(e) => self.fail(e),
        }
    }

    /// Offers a read airfoil in the load window before it loads: whether it
    /// is aligned to its data (as last chosen) and, where the reader
    /// found mistakes, which corrections to make (all by default). The
    /// decimals are those the values use: a text without decimals (pasted,
    /// or a file) is of whole numbers, as in millimetres.
    fn offer(&mut self, report: ReadReport) {
        self.dialog = Some(Dialog::ReadReport(report));
    }

    /// Puts `outline` on screen as an airfoil of the project: added to it,
    /// or the one it holds already, with its latest fit, aligned to its
    /// data with `align` (a file's `path` goes to the recent files); false
    /// when the coordinates cannot be split.
    pub fn set_airfoil(&mut self, outline: Outline, path: &str, verb: &str, align: bool) -> bool {
        let key = match self.add_outline(outline, path) {
            Ok(key) => key,
            Err(e) => {
                self.fail(e);
                return false;
            }
        };
        if !path.is_empty() {
            self.store.add_recent(Path::new(path));
        }
        if align {
            self.align_loaded(&[key]);
        }
        self.show_airfoil(key);
        if let Some(run) = self.projects.last_run_of(key).cloned() {
            self.show_run(&run);
        }
        if let Some(a) = &self.airfoil {
            // "Loaded e387: ...", "Pasted t with 1 of 2 corrections: ...".
            let status = airfoil_status(verb, a.display_name(), &points_words(a));
            self.set_status(status);
        }
        true
    }

    /// Adds an outline to the project, or finds the one it holds already
    /// (a file's `path` is kept as its source), and opens its folder in the
    /// log, so its first fit shows there; why not, where the outline cannot
    /// be split by the settings. The airfoil is cut before anything
    /// changes, so a failure leaves the window as it was.
    fn add_outline(&mut self, outline: Outline, path: &str) -> std::result::Result<AirfoilKey, String> {
        if let Err(e) = self.cut_by_settings(&outline) {
            return Err(cannot_cut(&outline, &e.0));
        }
        let project = self.projects.file.get_or_insert_with(ProjectFile::default);
        let airfoils = project.airfoils.len();
        let key = project.add_airfoil(outline);
        // An airfoil new to the project is a change to it, to be saved.
        if project.airfoils.len() != airfoils {
            self.projects.changed();
        } else {
            self.projects.touch();
        }
        if !path.is_empty() {
            self.projects.sources.insert(key, path.to_string());
        }
        self.toggle_airfoil(key, true);
        Ok(key)
    }

    /// Adds outlines the settings cut to the project as [`Self::add_outline`]
    /// adds one, each with its file's path (empty for none), looked up at
    /// once among those it holds; their keys.
    fn add_outlines(&mut self, outlines: Vec<Outline>, paths: &[String]) -> Vec<AirfoilKey> {
        if outlines.is_empty() {
            return Vec::new();
        }
        let project = self.projects.file.get_or_insert_with(ProjectFile::default);
        let airfoils = project.airfoils.len();
        let keys = project.add_airfoils(outlines);
        if project.airfoils.len() != airfoils {
            self.projects.changed();
        } else {
            self.projects.touch();
        }
        for (&key, path) in keys.iter().zip(paths) {
            if !path.is_empty() {
                self.projects.sources.insert(key, path.clone());
            }
            self.toggle_airfoil(key, true);
        }
        keys
    }

    /// An outline cut as the next fit will cut it: for the sidebar's
    /// section count (at most one fewer than its points) and corners
    /// setting; settings that cannot be fitted yet leave it to the section
    /// count.
    pub(crate) fn cut_by_settings(&self, outline: &Outline) -> Result<AirfoilData> {
        let most = outline.coordinates.len().saturating_sub(1).max(1);
        let sections = self.settings.sections.value.value.min(most);
        let split = self.settings.spline_config().map_or(Split::from(sections), |c| Split { sections, ..c.split() });
        outline.cut(split)
    }

    /// Puts another airfoil of the project on screen, with its latest fit
    /// (the one that takes the place of a removed airfoil, a restored one).
    pub fn switch_airfoil(&mut self, key: AirfoilKey) {
        if self.refused_while_fitting(i18n::s("actions-fit-runs-switch")) {
            return;
        }
        if !self.show_airfoil(key) {
            return;
        }
        let last = self.projects.last_run_of(key).cloned();
        if let Some(run) = &last {
            self.show_run(run);
        }
        let Some(a) = &self.airfoil else { return };
        let run = last.map_or_else(|| "none".to_string(), |r| r.number.to_string());
        let status = tf(
            "actions-showing-airfoil",
            &[("name", a.display_name().to_string().into()), ("points", a.coordinates.len().to_string().into()), ("run", run.into())],
        );
        self.set_status(status);
    }

    /// The file the airfoil the window is about was read from, else the
    /// project's.
    pub fn airfoil_source(&self) -> String {
        let read = self.plotted().and_then(|key| self.projects.sources.get(&key)).cloned();
        read.or_else(|| self.projects.path.as_ref().map(|p| p.to_string_lossy().into_owned())).unwrap_or_default()
    }

    /// File > New project: an empty project.
    pub fn on_new_project(&mut self) {
        if self.refused(Command::NewProject) {
            return;
        }
        if !self.confirm_discard(i18n::s("actions-new-project-cancelled"), |app| app.on_new_project()) {
            return;
        }
        self.clear_airfoil();
        self.reset_project();
        self.set_status(i18n::s("actions-new-project"));
    }

    /// Edit > Remove airfoil from project: asks when it has runs, whether
    /// to remove it with them (the default) or to delete them and keep it.
    /// The buttons are those of Delete's question ([`Self::confirm_delete_runs`]),
    /// the text saying what goes with the airfoil, so the question keeps
    /// the width of every question.
    pub fn confirm_remove_airfoil(&mut self) {
        if self.refused(Command::RemoveAirfoil) {
            return;
        }
        let Some(key) = self.projects.current else { return };
        let k = self.projects.runs().iter().filter(|r| r.airfoil == key).count();
        if k == 0 {
            return self.remove_current_airfoil();
        }
        let name = self.projects.airfoil_name(key).to_string();
        let question = tf("actions-remove-airfoil-question", &[("name", name.as_str().into()), ("count", plain(k))]);
        self.ask_to_delete(
            i18n::t("actions-remove-airfoil-title"),
            format!("{question} {}", restore_hint()),
            named_button(&name, "actions-remove-named", "actions-remove-airfoil"),
            Box::new(|app: &mut App| app.remove_current_airfoil()),
            Some((tf("actions-delete-runs-button", &[("count", plain(k))]), Box::new(|app: &mut App| app.delete_runs_of_current_airfoil()))),
            Choice::Accept,
            Some((name.clone(), i18n::s("actions-noun-airfoil"))),
        );
    }

    /// Records this frame's program changes as quiet ones.
    pub fn accept_settings_quietly(&mut self) {
        self.history.on_change(self.settings.values(), true, web_time::Instant::now());
        self.history.commit(&self.settings.values());
        self.accept_settings();
        self.quiet = false;
    }

    /// Sets the tolerance from the airfoil when Auto is checked.
    /// Where it came from is Auto's note. Of the airfoil's points as they
    /// were read, which the fit is of, however they are shown.
    pub fn update_auto_tolerance(&mut self) {
        if !self.settings.auto_tolerance {
            return;
        }
        let stored = self.stored_outline().map(|o| (&o.coordinates, o.precision));
        if let Some((points, precision)) = stored.or_else(|| self.airfoil.as_ref().map(|a| (&a.coordinates, a.precision))) {
            self.set_auto_tolerance(default_tolerance_and_source(points, precision));
        }
    }

    /// The tolerance Auto gives an airfoil, and where it came from.
    pub(crate) fn set_auto_tolerance(&mut self, (tolerance, source): (f64, ToleranceSource)) {
        self.settings.tolerance = tolerance.max(1e-9);
        self.tolerance_source = Some(source);
    }

    /// Edit > Paste airfoil: a file on the clipboard, or coordinates as text.
    pub fn on_paste(&mut self) {
        if self.refused(Command::Paste) {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.paste_text(&arboard::Clipboard::new().and_then(|mut c| c.get_text()).unwrap_or_default());
        // The browser answers later (crate::web::Incoming::Text).
        #[cfg(target_arch = "wasm32")]
        crate::web::read_clipboard();
    }

    /// Pastes `text`: a file path, or coordinates.
    pub fn paste_text(&mut self, text: &str) {
        if self.refused(Command::Paste) {
            return;
        }
        if let Some(path) = pasted_path(text).filter(|path| path.is_file()) {
            return self.open_path(&path);
        }
        match read_airfoil_text(text, None) {
            Ok(Some(parsed)) if parsed.coords.len() >= MIN_PASTED_POINTS => {
                // The name is the airfoil's, kept in the project: English.
                let name = parsed.name.clone().unwrap_or_else(|| "Pasted airfoil".into());
                self.offer(ReadReport::placed_in(parsed, i18n::s("actions-pasted-source"), "", &name, "", "Pasted", self.load_align()));
            }
            // A program error of the reader counts as no coordinates, as
            // an exception of the reader did in the Python app (19.11.4).
            _ => self.fail(i18n::s("actions-no-coordinates-pasted")),
        }
    }

    /// File > New NACA airfoil.
    pub fn on_new_naca(&mut self) {
        if !self.refused(Command::NewNaca) {
            self.dialog = Some(Dialog::naca(&self.store));
        }
    }

    /// Makes the NACA airfoil `code` with `per_side` points a side and
    /// puts it on screen as an airfoil of the project (New NACA airfoil's
    /// Create).
    pub fn new_naca_airfoil(&mut self, code: &str, per_side: usize, closed: bool) {
        if self.refused(Command::NewNaca) {
            return;
        }
        let points = match Naca4::new(code, closed) {
            Ok(naca) => naca.points(per_side).into_iter().map(|p| p.map(|v| (v * 1e6).round_ties_even() / 1e6)).collect(),
            Err(e) => return self.fail(tf("actions-cannot-create-naca", &[("reason", spline_airfoil_designer::said::library(&e.to_string()).into())])),
        };
        let outline = Outline { coordinates: points, filename: format!("naca{code}"), name: format!("NACA {code}"), precision: 6 };
        self.set_airfoil(outline, "", "Created", false);
    }

    /// Asks where to save (the browser downloads `default` instead) and
    /// writes the text `make` returns for that file; `None` when cancelled.
    fn save_text_as(
        &mut self,
        title: &str,
        default: &str,
        filter: (&str, &[&str]),
        make: impl FnOnce(&Path) -> Result<String>,
    ) -> Option<Result<Option<PathBuf>>> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            #[cfg(test)]
            let into = SAVE_INTO.with(|f| f.borrow().clone());
            #[cfg(not(test))]
            let into: Option<PathBuf> = None;
            let path = match into {
                // A test names the folder; the picker would wait for a user.
                Some(folder) => folder.join(default),
                None => self
                    .file_dialog()
                    .set_title(title)
                    .set_directory(crate::parent::home())
                    .set_file_name(default)
                    .add_filter(filter.0, filter.1)
                    .save_file()?,
            };
            Some(make(&path).and_then(|text| {
                std::fs::write(&path, text).map_err(|e| spline_airfoil_designer::Error::new(e.to_string()))?;
                Ok(Some(path))
            }))
        }
        #[cfg(target_arch = "wasm32")]
        {
            // Chrome and Edge ask where (the answer arrives later); others download.
            let _ = title;
            let path = PathBuf::from(default);
            Some(make(&path).and_then(|text| {
                match crate::web::save_as(default, filter.0, filter.1, &text).map_err(spline_airfoil_designer::Error::new)? {
                    crate::web::Saving::Downloaded => Ok(Some(path)),
                    crate::web::Saving::Asked => Ok(None),
                }
            }))
        }
    }

    /// The fit File's exports write and its airfoil: in Fitting the fit
    /// on screen; in Mixing the mix as the project stores it, or of a
    /// draft would ([`App::mix_export`]). Why not, where there is none.
    fn exported(&mut self) -> std::result::Result<(FitResult, AirfoilData), String> {
        match self.mode {
            crate::mixing::Mode::Mixing => self.mix_export().map(|(fit, airfoil, _)| (fit, airfoil)),
            crate::mixing::Mode::Fitting => match (self.fit().cloned(), self.airfoil.clone()) {
                (Some(fit), Some(airfoil)) => Ok((fit, airfoil)),
                _ => Err(i18n::t("actions-no-fit-to-save")),
            },
        }
    }

    /// File > Save fitted airfoil: asks for the points per side first.
    pub fn on_save_airfoil(&mut self) {
        if self.refused(Command::SaveAirfoil) {
            return;
        }
        let airfoil = match self.exported() {
            Ok((_, airfoil)) => airfoil,
            Err(why) => return self.set_status(why),
        };
        let default = 20.max(airfoil.coordinates.len().div_ceil(2));
        self.dialog = Some(Dialog::points_per_side(default));
    }

    pub fn save_airfoil(&mut self, per_side: usize) {
        let Ok((fit, airfoil)) = self.exported() else { return };
        let default = format!("{}_fitted.dat", file_stem(airfoil.file_base(), "airfoil"));
        let make = |_: &Path| fitted_airfoil_text(&fit, &airfoil, per_side);
        match self.save_text_as(i18n::s("actions-dialog-save-airfoil"), &default, (i18n::s("actions-filter-airfoil-data"), &["dat"]), make) {
            None => self.set_status(i18n::s("actions-save-cancelled")),
            Some(Ok(Some(path))) => self.set_status(saved(&path)),
            Some(Ok(None)) => {}
            Some(Err(e)) => self.fail(tf("actions-could-not-save-file", &[("reason", clause(&e.0).into())])),
        }
    }

    /// File > Save spline.
    pub fn on_save_spline(&mut self) {
        if self.refused(Command::SaveSpline) {
            return;
        }
        if self.mode == crate::mixing::Mode::Mixing {
            return self.save_mix_spline();
        }
        let (Some(fit), Some(airfoil)) = (self.fit().cloned(), self.airfoil.clone()) else {
            return self.set_status(i18n::s("actions-no-fit-to-save"));
        };
        let stem = file_stem(airfoil.file_base(), "airfoil");
        let default = match self.shown() {
            Some(run) => run_output_name(&stem, run),
            None => match (self.settings.spline_config(), self.settings.optimization_config()) {
                (Ok(config), Ok(options)) => output_name(&stem, &config, &options, false, LoadFrame::default()),
                _ => format!("{stem}.deg{}.spline.dat", fit.degree),
            },
        };
        // A label a junction of the curve: of the run on screen, the
        // continuity it was fitted with; of a fit the project does not
        // hold, what the settings give the airfoil on screen. None where
        // they do not count the curve's junctions.
        let continuity = match self.shown() {
            Some(run) => run.curve_continuity(),
            None => match (self.settings.spline_config(), self.settings.optimization_config()) {
                (Ok(config), Ok(options)) => Some(self.junction_labels(&config, &options)),
                _ => None,
            },
        }
        .filter(|labels| labels.len() + 1 == fit.section_control_points.len());
        let name = if airfoil.name.is_empty() { airfoil.file_base().to_string() } else { airfoil.name.clone() };
        let make = |_: &Path| spline_text(&fit, name, continuity);
        match self.save_text_as(i18n::s("actions-dialog-save-spline"), &default, (i18n::s("actions-filter-spline-data"), &["spline.dat", "dat"]), make) {
            None => self.set_status(i18n::s("actions-save-cancelled")),
            Some(Ok(Some(path))) => self.set_status(saved(&path)),
            Some(Ok(None)) => {}
            Some(Err(e)) => self.fail(tf("actions-could-not-save-file", &[("reason", clause(&e.0).into())])),
        }
    }

    /// File > Save spline in Mixing: the mix's spline, named by the mix,
    /// with the continuity the run says its curve has.
    fn save_mix_spline(&mut self) {
        let (fit, airfoil, continuity) = match self.mix_export() {
            Ok(m) => m,
            Err(why) => return self.set_status(why),
        };
        let name = airfoil.name.clone();
        let default = format!("{}.deg{}.spline.dat", file_stem(&name, "mix"), fit.degree);
        let make = |_: &Path| spline_text(&fit, name, continuity);
        match self.save_text_as(i18n::s("actions-dialog-save-spline"), &default, (i18n::s("actions-filter-spline-data"), &["spline.dat", "dat"]), make) {
            None => self.set_status(i18n::s("actions-save-cancelled")),
            Some(Ok(Some(path))) => self.set_status(saved(&path)),
            Some(Ok(None)) => {}
            Some(Err(e)) => self.fail(tf("actions-could-not-save-file", &[("reason", clause(&e.0).into())])),
        }
    }

    /// File > Save splines of the selected runs: a spline file of each
    /// run the selected rows show (a search's row the fit it ended on, an
    /// airfoil's its best run), each once, into a folder chosen now. On the
    /// desktop the native folder picker; in the browser (Chrome, Edge)
    /// its picker, which answers later.
    pub fn on_save_selected_splines(&mut self) {
        if self.refused(Command::SaveSplines) {
            return;
        }
        let plan = self.spline_plan();
        if plan.files.is_empty() {
            return self.set_status(i18n::s("actions-select-runs-first"));
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let picked = self.file_dialog().set_title(i18n::s("actions-dialog-save-splines")).set_directory(crate::parent::home()).pick_folder();
            match picked {
                Some(folder) => self.save_splines_to(plan, folder),
                None => self.set_status(i18n::s("actions-save-cancelled")),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.splines_waiting = Some(plan);
            crate::web::pick_save_folder();
        }
    }

    /// The spline files of the selected rows of the view on screen
    /// ([`Self::selected_on_screen`]): the run each shows (a search's row
    /// the fit it ended on, an airfoil's its best run), each run once, in
    /// the view's order (the log's; in Mixing the list of the mixes'),
    /// named by spec 16 after the airfoil's file
    /// and the run's settings ([`spline_airfoil_designer::naming::run_output_name`]). A
    /// run that is aligned is written on its unit chord, which its name
    /// says ("normalized.aligned"). Names taken twice are numbered.
    pub(crate) fn spline_plan(&mut self) -> SplinePlan {
        self.refresh_on_screen();
        let rows = self.selected_on_screen();
        let mut seen = std::collections::HashSet::new();
        let (mut names, mut files) = (Vec::new(), Vec::new());
        for row in rows {
            let Some(run) = self.projects.run_of_row(row) else { continue };
            let (Some(run), Some(airfoil)) = (self.projects.run_arc(run.number), self.projects.airfoil_arc(run.airfoil)) else { continue };
            if !seen.insert(run.number) {
                continue;
            }
            let stem = file_stem(airfoil.outline.file_base(), "airfoil");
            names.push(run_output_name(&stem, &run));
            files.push(PlannedSpline { name: String::new(), run: run.clone(), airfoil: airfoil.clone() });
        }
        for (file, name) in files.iter_mut().zip(numbered(&names)) {
            file.name = name;
        }
        SplinePlan { files }
    }

    /// Saves the planned splines into `folder` (the desktop), asking
    /// first where files of their names are there already.
    /// What is in the folder is listed once: a file of a name is there
    /// where the listing has the name, or has it in other case and the
    /// folder takes it for the name (Windows and macOS tell names apart
    /// whatever their case).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn save_splines_to(&mut self, plan: SplinePlan, folder: PathBuf) {
        let listed: Vec<String> = std::fs::read_dir(&folder).map_or_else(|_| Vec::new(), |entries| entries.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect());
        let exact: std::collections::HashSet<&str> = listed.iter().map(String::as_str).collect();
        let lower: std::collections::HashSet<String> = listed.iter().map(|n| n.to_lowercase()).collect();
        let there = plan.names().map(|n| exact.contains(n) || (lower.contains(&n.to_lowercase()) && folder.join(n).exists())).collect();
        let folder = SplineFolder { shown: folder.display().to_string(), path: folder };
        self.ask_and_save_splines(plan, folder, there);
    }

    /// Writes the planned splines into `folder`; where some are there
    /// already (`there`, one per file) it asks once first: Replace them,
    /// Skip existing (the default) or Cancel.
    pub(crate) fn ask_and_save_splines(&mut self, plan: SplinePlan, folder: SplineFolder, there: Vec<bool>) {
        let k = there.iter().filter(|&&t| t).count();
        if k == 0 {
            return self.write_splines(plan, folder, &there, true);
        }
        let n = plan.files.len();
        let first = plan.files.iter().zip(&there).find(|(_, &t)| t).map(|(f, _)| f.name.clone()).unwrap_or_default();
        let shown = folder.shown.as_str();
        let message = match (k, n) {
            (1, 1) => tf("actions-spline-there", &[("name", first.as_str().into()), ("folder", shown.into())]),
            (1, _) => tf("actions-spline-there-of-several", &[("name", first.as_str().into()), ("folder", shown.into())]),
            _ if k == n => tf("actions-splines-all-there", &[("count", count(n)), ("folder", shown.into())]),
            _ => tf("actions-splines-some-there", &[("count", count(k)), ("total", count(n)), ("folder", shown.into())]),
        };
        let accept = match k {
            1 => named_button(&first, "actions-replace-named", "actions-replace-file"),
            _ => tf("actions-replace-files", &[("count", count(k))]),
        };
        let skip = Rc::new(RefCell::new(Some((plan, folder, there))));
        let replace = skip.clone();
        self.dialog = Some(Dialog::Confirm(crate::dialogs::Confirm {
            title: i18n::t("actions-save-splines-title"),
            message,
            accept,
            destructive: true,
            other: Some(i18n::t("actions-skip-existing")),
            other_destructive: false,
            otherwise: Some(Box::new(move |app: &mut App| {
                if let Some((plan, folder, there)) = skip.borrow_mut().take() {
                    app.write_splines(plan, folder, &there, false);
                }
            })),
            save_first: false,
            named: (k == 1).then(|| (first.clone(), i18n::s("actions-noun-file"))),
            default: crate::dialogs::Choice::Other,
            cancelled: i18n::t("actions-save-cancelled"),
            then: Box::new(move |app: &mut App| {
                if let Some((plan, folder, there)) = replace.borrow_mut().take() {
                    app.write_splines(plan, folder, &there, true);
                }
            }),
        }));
    }

    /// Writes each planned spline, as Save spline writes the shown run,
    /// over a file of its name where `replace`, else skipping those
    /// `there` says are there already: at once where they are written
    /// within a second, else in a dialog that shows how far the writing is
    /// and can cancel it.
    fn write_splines(&mut self, plan: SplinePlan, folder: SplineFolder, there: &[bool], replace: bool) {
        let mut skipped = 0;
        let mut tasks = Vec::new();
        for (file, &is_there) in plan.files.into_iter().zip(there) {
            if is_there && !replace {
                skipped += 1;
                continue;
            }
            #[cfg(not(target_arch = "wasm32"))]
            tasks.push(SplineTask { path: folder.path.join(&file.name), file });
            #[cfg(target_arch = "wasm32")]
            tasks.push(SplineTask { file });
        }
        let names = tasks.iter().map(|t| t.file.name.clone()).collect();
        let mut batch = Batch::new(tasks, SplineTask::write);
        batch.spawn(self.work_threads);
        let mut saving = SavingSplines { batch, names, folder, skipped };
        if behind_bar(saving.write(self.file_slice), saving.progress()) {
            self.show_progress(tf("actions-saving-splines", &[("count", count(saving.count())), ("folder", saving.folder().into())]));
            self.dialog = Some(Dialog::SavingSplines(saving));
            return;
        }
        self.finish_saving_splines(saving);
    }

    /// Writes what is left of the splines being saved and says what was
    /// saved (the browser writes them now, and says so later).
    pub fn finish_saving_splines(&mut self, saving: SavingSplines) {
        let SavingSplines { batch, names, folder, skipped } = saving;
        let (mut done, mut failed) = (Vec::new(), Vec::new());
        for (written, name) in batch.finish().into_iter().zip(names) {
            // A writing that failed with a panic failed, with what it says.
            match written.unwrap_or_else(|panic| Err((name, panic))) {
                Ok(file) => done.push(file),
                Err(failure) => failed.push(failure),
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.splines_saved(&folder.shown, done.len(), skipped, failed, 0);
        #[cfg(target_arch = "wasm32")]
        crate::web::write_files(&folder.id, &folder.shown, done, skipped, failed);
    }

    /// Cancel of the splines being saved: those written are kept, and the
    /// status line says how many, and how many were not saved. The browser
    /// writes them all together at the end, so none is.
    pub fn cancel_saving_splines(&mut self, saving: SavingSplines) {
        let count = saving.count();
        let SavingSplines { batch, folder, skipped, .. } = saving;
        let written = batch.stop();
        if cfg!(target_arch = "wasm32") {
            return self.set_status(i18n::s("actions-save-cancelled"));
        }
        let (mut saved, mut failed) = (0, Vec::new());
        for (_, w) in written {
            match w {
                Ok(_) => saved += 1,
                Err(failure) => failed.push(failure),
            }
        }
        let left = count - saved - failed.len();
        self.splines_saved(&folder.shown, saved, skipped, failed, left);
    }

    /// Says what was saved: "Saved 12 splines to C:\splines | skipped 3
    /// already there | cancelled, 40 not saved | 1 failed:
    /// naca0012.deg5.spline.dat: access is denied", each failure in the
    /// message log.
    pub(crate) fn splines_saved(&mut self, folder: &str, saved: usize, skipped: usize, failed: Vec<(String, String)>, cancelled: usize) {
        // Each part a statement of its own, joined by " | ".
        let mut parts = vec![tf("actions-splines-saved", &[("count", count(saved)), ("folder", folder.into())])];
        if skipped > 0 {
            parts.push(tf("actions-splines-skipped", &[("count", count(skipped))]));
        }
        if cancelled > 0 {
            parts.push(tf("actions-splines-cancelled", &[("count", count(cancelled))]));
        }
        let Some((name, why)) = failed.first() else {
            return self.set_status(parts.join(" | "));
        };
        parts.push(tf("actions-splines-failed", &[("count", count(failed.len())), ("name", name.as_str().into()), ("reason", clause(why).into())]));
        for (name, why) in &failed {
            self.log_error(tf("actions-could-not-save", &[("name", name.as_str().into()), ("reason", clause(why).into())]));
        }
        self.fail_after_logged(parts.join(" | "));
    }

    /// File > Export CAD (in Mixing: of the mix).
    pub fn on_export_cad(&mut self) {
        // While a fit runs the fit kept is the one before it, no longer the
        // one on screen.
        if self.refused(Command::ExportCad) {
            return;
        }
        if self.mode == crate::mixing::Mode::Mixing {
            if let Err(why) = self.mix_export() {
                return self.set_status(why);
            }
        }
        self.dialog = Some(Dialog::cad(&self.store));
    }

    pub fn export_cad(&mut self, choice: CadChoice) {
        let Ok((fit, airfoil)) = self.exported() else { return };
        self.store.set_int("cad_format", choice.format as i64);
        self.store.set_string("cad_units", choice.units);
        self.store.set_float("cad_scale", choice.scale);
        self.store.set_bool("cad_merge", choice.merge);
        self.store.set_bool("cad_close_te", choice.close_te);
        let (_, label, suffix) = crate::dialogs::CAD_FORMATS[choice.format];
        let default = format!("{}{suffix}", file_stem(airfoil.file_base(), "airfoil"));
        let make = |path: &Path| cad_text(&fit, &airfoil, &choice, path);
        match self.save_text_as(i18n::s("actions-dialog-export-cad"), &default, (label, &[suffix.trim_start_matches('.')]), make) {
            None => self.set_status(i18n::s("actions-export-cancelled")),
            Some(Ok(Some(path))) => self.set_status(tf("actions-exported", &[("path", path.display().to_string().into())])),
            Some(Ok(None)) => {}
            Some(Err(e)) => self.fail(tf("actions-could-not-export-curve", &[("reason", clause(&e.0).into())])),
        }
    }

    /// File > Export runs as Parquet (desktop): the log's table, a row a
    /// run and every column, hidden ones too, in the log's order, with
    /// real types ([`spline_airfoil_designer::runs_parquet`]).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn on_export_runs(&mut self) {
        if self.refused(Command::ExportRuns) {
            return;
        }
        // Named after the project's file, else as Save project as names it.
        let base = match (&self.projects.path, self.projects.airfoils()) {
            (Some(path), _) => path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
            (None, [only]) => only.outline.file_base().to_string(),
            (None, _) => String::new(),
        };
        let default = format!("{}_runs.parquet", file_stem(&base, "project"));
        let Some(path) = self
            .file_dialog()
            .set_title(i18n::s("actions-dialog-export-runs"))
            .set_directory(crate::parent::home())
            .set_file_name(default)
            .add_filter("Parquet", &["parquet"])
            .save_file()
        else {
            return self.set_status(i18n::s("actions-export-cancelled"));
        };
        self.export_runs(&path);
    }

    /// Writes the runs table to `path` (File > Export runs as Parquet) on a
    /// thread of its own, from a copy of the project as it is now (its
    /// lists share their runs): the window goes on meanwhile, and
    /// [`Self::tick_export`] says how it went. One export at a time.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn export_runs(&mut self, path: &Path) {
        if self.exporting.is_some() {
            return self.set_status(exporting());
        }
        let Some(file) = &self.projects.file else {
            return self.set_status(i18n::s("actions-no-runs-to-export"));
        };
        if file.runs.is_empty() {
            return self.set_status(i18n::s("actions-no-runs-to-export"));
        }
        let (file, order, path) = (file.clone(), self.explorer.grid.table_order(), path.to_path_buf());
        self.set_status(tf("actions-exporting-runs", &[("count", count(file.runs.len())), ("path", path.display().to_string().into())]));
        let to = path.clone();
        let thread = std::thread::spawn(i18n::carry(move || spline_airfoil_designer::runs_parquet::save(&file, &order, &to)));
        self.exporting = Some(Exporting { path, thread });
    }

    /// Takes in a finished export of the runs ([`Self::export_runs`]).
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn tick_export(&mut self, ctx: &eframe::egui::Context) {
        let Some(exporting) = &self.exporting else { return };
        if !exporting.thread.is_finished() {
            return ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        let Exporting { path, thread } = self.exporting.take().unwrap();
        let closing = std::mem::take(&mut self.close_after_export);
        match thread.join() {
            Ok(Ok(rows)) => {
                self.set_status(tf("actions-exported-runs", &[("count", count(rows)), ("path", path.display().to_string().into())]));
                // The window waited to close: it is told to close again, as
                // by its close button. A dialog open then keeps the window,
                // whose next close asks as any close does (`answer_close`).
                // Otherwise it closes without a question while nothing that
                // would be lost changed since the close was accepted; after
                // a change, unsaved changes are asked about first, as at any
                // close ([`Self::confirm_close`]).
                if closing {
                    ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
                }
                return;
            }
            Ok(Err(e)) => self.fail(tf("actions-could-not-export-runs", &[("reason", clause(&e.0).into())])),
            Err(_) => self.fail(i18n::t("actions-export-runs-crashed")),
        }
        self.close_accepted = None;
        // The window waited to close: it stays, shown, to say why.
        if closing {
            ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Focus);
        }
    }

    /// View > Fit report: the report of the shown fit, in the report
    /// column (shown again if it was hidden), or the sheet's Report tab
    /// where the column is folded. Without a fit the report says how to
    /// make one. Fitting's alone: Mixing has no report.
    pub fn on_report(&mut self) {
        if self.mode == crate::mixing::Mode::Mixing {
            return;
        }
        self.set_report_column(true);
        self.set_report_tab(0);
        // Where the column stands beside the profile the folded sheet keeps
        // its tab, so narrowing the window later shows the profile.
        if !self.regions.column_fits {
            self.sheet_tab = 1;
        }
    }

    // -----------------------------------------------------------------
    // Projects

    /// Whether something would be lost with the project: changes of it not
    /// saved, or a name typed for a stored mix that is not taken yet.
    pub fn has_unsaved(&self) -> bool {
        self.projects.file.is_some() && (self.projects.modified || (self.mix.entry.is_some() && self.name_pending()))
    }

    /// Whether leaving the app now would lose work, for the ways out that
    /// do not ask as the window's close does ([`crate::leaving`]: the
    /// browser's page, Cmd+Q on macOS, the end of a Windows session):
    /// changes not saved ([`Self::has_unsaved`]), a fit running, on the
    /// desktop runs being exported, whose file would be left unfinished,
    /// and in the browser a save of the project it has yet to answer
    /// ([`SavedLater`]): leaving the page gives it up, and a file the save
    /// picker chose, which the browser emptied when it was chosen, stays
    /// empty. A weight typed and not taken yet counts beside these
    /// ([`Self::weight_typed`]).
    pub fn leaving_loses_work(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if self.exporting.is_some() {
            return true;
        }
        self.fitting() || self.has_unsaved() || !self.saved_later.is_empty()
    }

    /// True when nothing unsaved is lost (or the user already said so).
    /// Otherwise asks, in the app's own dialog: Save (then goes on if it
    /// saved), Don't save (goes on) or Cancel (status `cancelled`); going
    /// on calls `retry`, which repeats the action that asked. The changes
    /// are runs, or airfoils added or removed: the question names neither.
    pub fn confirm_discard(&mut self, cancelled: &str, retry: impl FnOnce(&mut App) + 'static) -> bool {
        if std::mem::take(&mut self.discard_confirmed) || !self.has_unsaved() {
            return true;
        }
        let name = self
            .projects
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|n| !n.is_empty());
        let (message, accept, name) = match name {
            Some(name) => (
                tf("actions-save-changes-to", &[("name", name.as_str().into())]),
                named_button(&name, "actions-save-named", "actions-save-project"),
                name,
            ),
            // A project without a file: the button says "Save the project".
            None => (i18n::t("actions-save-changes-unnamed"), i18n::t("actions-save-the-project"), i18n::t("actions-the-project")),
        };
        self.dialog = Some(Dialog::Confirm(crate::dialogs::Confirm {
            title: i18n::t("actions-unsaved-changes"),
            message,
            accept,
            named: Some((name, i18n::s("actions-noun-project"))),
            destructive: false,
            other: Some(i18n::t("actions-dont-save")),
            other_destructive: true,
            otherwise: None,
            save_first: true,
            default: crate::dialogs::Choice::Accept,
            cancelled: cancelled.into(),
            then: Box::new(move |app: &mut App| {
                app.discard_confirmed = true;
                retry(app);
                app.discard_confirmed = false;
            }),
        }));
        false
    }

    /// What a close leaves behind: the project's changes not saved (its
    /// mark [`crate::explorer::Projects::change`], set anew with each of
    /// them and not by the measures the background measuring hands it) and
    /// the name typed for the mix.
    pub(crate) fn left_behind(&self) -> (u64, String) {
        (self.projects.change, self.mix.name.clone())
    }

    /// The window may close: unsaved runs confirmed, a running fit
    /// cancelled. A close accepted on what is left behind as it still is
    /// ([`Self::close_window`]) asks nothing again; after a change since,
    /// unsaved changes are asked about as at any close. While the runs are
    /// being exported it waits for
    /// the file (the export's thread would die with the window): the window
    /// stays, usable, and is told to close again once the file is written
    /// ([`Self::tick_export`]), or stays to show the error.
    pub fn confirm_close(&mut self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if self.close_after_export {
            self.set_status(closing_after_export());
            return false;
        }
        let accepted = self.close_accepted.take().is_some_and(|left| left == self.left_behind());
        if !accepted && !self.confirm_discard(i18n::s("actions-close-cancelled"), |app| app.close_now = true) {
            return false;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.exporting.is_some() {
            self.close_accepted = Some(self.left_behind());
            self.close_after_export = true;
            self.set_status(closing_after_export());
            return false;
        }
        if let Some(r) = &self.running {
            r.cancel();
        }
        true
    }

    /// Closes the main window, the user having said so (the unsaved-runs
    /// question answered): a running fit is cancelled, and the close that
    /// follows asks nothing again while nothing that would be lost changed
    /// since ([`Self::left_behind`], [`Self::confirm_close`]). While the
    /// runs are being exported it waits for the file first, as
    /// [`Self::confirm_close`] does.
    pub(crate) fn close_window(&mut self, ctx: &eframe::egui::Context) {
        self.close_accepted = Some(self.left_behind());
        #[cfg(not(target_arch = "wasm32"))]
        if self.exporting.is_some() {
            self.close_after_export = true;
            return self.set_status(closing_after_export());
        }
        if let Some(r) = &self.running {
            r.cancel();
        }
        ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
    }

    pub fn reset_project(&mut self) {
        self.projects = crate::explorer::Projects::new();
        self.projects.touch();
        self.forget_mix();
        self.measuring = None;
        self.explorer.forget_points();
        self.explorer.forget_open_rows();
        self.refresh_comparison();
    }

    /// Ctrl+Shift+O: a project only (File > Open takes either kind).
    pub fn on_open_project(&mut self) {
        if self.refused(Command::OpenProject) {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(path) = self
            .file_dialog()
            .set_title(i18n::s("actions-dialog-open-project"))
            .set_directory(crate::parent::home())
            .add_filter(i18n::s("actions-filter-spline-project"), &project::EXTENSIONS)
            .add_filter(i18n::s("actions-filter-all-files"), &["*"])
            .pick_file()
        {
            self.open_project(&path);
        }
        #[cfg(target_arch = "wasm32")]
        crate::web::pick_file(i18n::s("actions-dialog-open-project"), i18n::s("actions-filter-spline-project"), &project::EXTENSIONS);
    }

    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn open_project(&mut self, path: &Path) -> bool {
        self.open_project_from(ProjectSource::Path(path.to_path_buf()))
    }

    /// Reads the project and opens it: at once when it is read within a
    /// second, else in a dialog that shows how far the reading is and can
    /// cancel it. False when the project was not opened and will not be.
    fn open_project_from(&mut self, source: ProjectSource) -> bool {
        if self.refused_while_fitting(fit_runs_open()) {
            return false;
        }
        let (bytes, path, recent, seen) = match source {
            // Its mark before its bytes: a file written between the two
            // reads as changed when it is saved over, not as unchanged.
            #[cfg(not(target_arch = "wasm32"))]
            ProjectSource::Path(path) => {
                let seen = project::FileMark::of(&path);
                (std::fs::read(&path).map_err(|e| spline_airfoil_designer::Error::new(e.to_string())), path, true, seen)
            }
            #[cfg(target_arch = "wasm32")]
            ProjectSource::Path(path) => (std::fs::read(&path).map_err(|e| spline_airfoil_designer::Error::new(e.to_string())), path, true, None),
            ProjectSource::Bytes { name, bytes, path } => {
                let recent = path.is_some();
                (Ok(bytes), PathBuf::from(path.unwrap_or(name)), recent, None)
            }
        };
        // The reader of the file's format, which checks what it reads.
        let opened = match bytes.and_then(v3::open) {
            Ok(opened) => opened,
            Err(e) => {
                self.fail(cannot_open(&file_name(&path), &e.0));
                return false;
            }
        };
        let mut opening = Opening { opened, path, recent, seen };
        if behind_bar(opening.read(self.file_slice), opening.progress()) {
            self.show_progress(tf("actions-opening", &[("name", opening.name().into())]));
            self.dialog = Some(Dialog::Opening(opening));
            return true;
        }
        self.finish_opening(opening)
    }

    /// Opens the project that is read (what is left of it is read now).
    pub fn finish_opening(&mut self, opening: Opening) -> bool {
        // A fit started while the project was read (the Fit button behind
        // the dialog, where the dialog is inside the window): its run
        // belongs to the project that is open, which stays.
        if self.refused_while_fitting(fit_runs_open()) {
            return false;
        }
        let Opening { opened, path, recent, seen } = opening;
        match opened.finish() {
            Ok(loaded) => self.open_loaded(loaded, path, recent, seen),
            Err(e) => {
                self.fail(cannot_open(&file_name(&path), &e.0));
                false
            }
        }
    }

    /// Makes the project read the open one, after asking about unsaved runs
    /// (the project read waits for the answer). Where the answer saved the
    /// project over the file being opened, that file holds the project as
    /// it is, which stays open ([`Self::saved_over_opened`]). In the
    /// browser, where it saved the project to a file that may be the one
    /// being opened, that file is read again (`read_again`).
    fn open_loaded(&mut self, loaded: LoadedProject, path: PathBuf, recent: bool, seen: Option<project::FileMark>) -> bool {
        let held = Rc::new(RefCell::new(Some((loaded, path, recent, seen))));
        let again = held.clone();
        if !self.confirm_discard(i18n::s("actions-open-cancelled"), move |app| {
            if let Some((loaded, path, recent, seen)) = again.borrow_mut().take() {
                if app.saved_over_opened(&path, recent) {
                    return;
                }
                #[cfg(target_arch = "wasm32")]
                if app.read_again(&path) {
                    return;
                }
                app.open_loaded(loaded, path, recent, seen);
            }
        }) {
            return false;
        }
        let Some((loaded, path, recent, seen)) = held.take() else { return false };
        let path = path.as_path();
        let LoadedProject { project, warnings } = loaded;
        let (airfoil_count, run_count) = (project.airfoils.len(), project.runs.len());
        // The fitted run of the highest number: the work as it was left. A
        // mix has no settings to go on with.
        let last = project.runs.iter().rfind(|r| !r.is_mix()).map(|r| (**r).clone());
        let first_airfoil = project.airfoils.first().map(|a| a.key);
        self.clear_airfoil();
        self.projects = crate::explorer::Projects::new();
        self.forget_mix();
        self.explorer.forget_open_rows();
        self.projects.file = Some(project);
        self.projects.path = Some(path.to_path_buf());
        self.projects.seen = seen;
        self.projects.touch();
        // What its runs lack is measured in the background.
        self.start_measuring();
        // The table's first run is selected, as by a click on it: it shows
        // in the plots, on its airfoil, and in the info box. A project
        // without runs shows its first airfoil.
        let first = self.first_row();
        if let Some(key) = first.as_ref().map(|(_, run)| run.airfoil).or(first_airfoil) {
            self.show_airfoil(key);
        }
        // The sidebar has the settings of the last run fitted, as they were
        // set.
        if let Some(last) = &last {
            self.apply_run_settings(last);
        }
        // What the import of an older file changed on the way: each a line
        // of the message log (and of the console); the status line says
        // that they are there, after what was opened.
        for warning in &warnings {
            eprintln!("{warning}");
            self.messages.add(warning, crate::messages::Kind::Ordinary);
        }
        let status = tf(
            "actions-opened-project",
            &[("name", file_name(path).into()), ("airfoils", count(airfoil_count)), ("runs", count(run_count)), ("changes", plain(warnings.len()))],
        );
        self.set_status(status);
        self.explorer.forget_points();
        self.refresh_comparison();
        if let Some((row, _)) = first {
            self.select_run(row);
            // Its folders start closed, but those that hold the run shown
            // open (its airfoil's, a search's).
            if let Some(n) = self.shown_run() {
                self.open_to(crate::explorer::Row::Run(n));
            }
            // In view, wherever the table of the project before was
            // scrolled to.
            self.explorer.grid.reveal = true;
        }
        if recent {
            self.store.add_recent(path);
        }
        true
    }

    /// Whether the answer to the question about unsaved changes, asked
    /// before `path` opens, saved the project there: its file is `path`
    /// (its own, or the one Save as chose) and nothing is left unsaved.
    /// That file then holds the project as it is, not what was read before
    /// the question, so the project stays open as it is: the file tops the
    /// recent files where opening it would put it there, and the status
    /// says so. Where changes are left unsaved (Don't save), the project
    /// read opens, as the file has it.
    fn saved_over_opened(&mut self, path: &Path, recent: bool) -> bool {
        let Some(own) = self.projects.path.clone().filter(|own| !self.has_unsaved() && same_file(own, path)) else {
            return false;
        };
        if recent {
            self.store.add_recent(&own);
        }
        self.set_status(tf("actions-saved-open", &[("name", file_name(&own).into())]));
        true
    }

    /// Whether the browser reads the file being opened, `path`, again: the
    /// answer to the question about unsaved changes saved the project
    /// (nothing is left unsaved) to a file the page keeps
    /// (`fsa/<id>/<name>`), and `path` is another path of a file it keeps.
    /// The page gives a file a path of its own each time it is picked
    /// (File > Open, the picker of Save project as), so the two may be one
    /// file, which then holds the project as it was saved, not what was
    /// read before the question. The file is read again through its handle
    /// and opened as an entry of the recent files is (crate::web::reopen),
    /// with what it holds now. A file the page has no handle for (one
    /// dropped on it) cannot be read again: the project read opens.
    #[cfg(target_arch = "wasm32")]
    fn read_again(&mut self, path: &Path) -> bool {
        let kept = |p: &Path| crate::web::fsa_id(&p.to_string_lossy()).is_some();
        let saved_to_another = self.projects.path.as_deref().is_some_and(|own| kept(own) && own != path);
        if self.has_unsaved() || !saved_to_another || !kept(path) {
            return false;
        }
        crate::web::reopen(&path.to_string_lossy());
        true
    }

    /// File > Save project.
    pub fn on_save_project(&mut self) {
        if !self.refused(Command::SaveProject) {
            self.save_project_then(None);
        }
    }

    /// Saves the project to its file (asks where, for a project without
    /// one), then goes on with `then` once the file is written: at once,
    /// after the dialog that writes it, or when the browser has written it.
    /// Not saved (cancelled, or failed), nothing goes on.
    ///
    /// A project read from a file of an older format (1, 2 or 3) is saved
    /// over it only when the user says so: format 4 is what versions before
    /// 0.4 cannot open. Saved once, it is of format 4, and is not asked
    /// about again.
    ///
    /// A file that something else wrote since this window read it or last
    /// wrote it (another window, another program, a synchronised folder)
    /// is saved over only when the user says so
    /// ([`Self::ask_to_replace_changed`]): asked once the bytes are written
    /// and before they take the file's place, as the file can change while
    /// a question is open or the project is written; on the desktop also
    /// before anything is written.
    pub fn save_project_then(&mut self, then: Option<Box<dyn FnOnce(&mut App)>>) {
        let Some(path) = self.projects.path.clone().filter(|_| self.projects.file.is_some()) else {
            return self.save_project_as_then(then);
        };
        if self.changed_elsewhere(&path) {
            return self.ask_to_replace_changed(path, then);
        }
        self.save_over(path, then, false);
    }

    /// Whether something else wrote the project's file `path` since this
    /// window read it or last wrote it. A file that is gone is not changed.
    /// Never in the browser, whose web/fs.js keeps its own marks and
    /// answers [`SaveAnswer::Changed`].
    fn changed_elsewhere(&self, path: &Path) -> bool {
        self.projects.seen.is_some_and(|seen| project::FileMark::of(path).is_some_and(|now| now != seen))
    }

    /// Saves the project over its file `path`, a file of an older format
    /// once the user says so; `replace`: over a file something else wrote
    /// since, the user having said so, in the current format without
    /// asking about it.
    fn save_over(&mut self, path: PathBuf, then: Option<Box<dyn FnOnce(&mut App)>>, replace: bool) {
        let older = self.projects.file.as_ref().and_then(|f| f.read_version.as_deref()).is_some_and(|v| major_version(v) < major_version(v3::FORMAT_VERSION));
        if older && !replace {
            return self.ask_to_convert(path, then);
        }
        self.begin_saving(path, false, replace, then);
    }

    /// Before the project's file is saved over where something else wrote
    /// it since this window read it or last wrote it: Replace saves the
    /// project over it, Save as... asks for another file (the changed one
    /// stays as it is), Cancel, the default, saves nothing. Either save
    /// goes on with `then`.
    pub(crate) fn ask_to_replace_changed(&mut self, path: PathBuf, then: Option<Box<dyn FnOnce(&mut App)>>) {
        let name = file_name(&path);
        let then = Rc::new(RefCell::new(then));
        let elsewhere = then.clone();
        self.dialog = Some(Dialog::Confirm(crate::dialogs::Confirm {
            title: i18n::t("actions-save-project-title"),
            message: tf("actions-changed-question", &[("name", name.as_str().into())]),
            accept: named_button(&name, "actions-replace-named", "actions-replace-file"),
            named: Some((name.clone(), i18n::s("actions-noun-file"))),
            destructive: true,
            other: Some(i18n::t("actions-save-as")),
            other_destructive: false,
            otherwise: Some(Box::new(move |app: &mut App| app.save_project_as_then(elsewhere.borrow_mut().take()))),
            save_first: false,
            default: crate::dialogs::Choice::Cancel,
            cancelled: i18n::t("actions-save-cancelled"),
            then: Box::new(move |app: &mut App| app.save_over(path, then.borrow_mut().take(), true)),
        }));
    }

    /// Before a file of an older format is saved over: Convert saves the
    /// project to it, Save as... asks for another file (the old one stays
    /// as it is), Cancel saves nothing. Either save goes on with `then`.
    fn ask_to_convert(&mut self, path: PathBuf, then: Option<Box<dyn FnOnce(&mut App)>>) {
        let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
        let then = Rc::new(RefCell::new(then));
        let elsewhere = then.clone();
        self.dialog = Some(Dialog::Confirm(crate::dialogs::Confirm {
            title: i18n::t("actions-save-project-title"),
            message: tf("actions-convert-question", &[("name", name.as_str().into())]),
            accept: named_button(&name, "actions-convert-named", "actions-convert-project"),
            named: Some((name.clone(), i18n::s("actions-noun-project"))),
            destructive: true,
            other: Some(i18n::t("actions-save-as")),
            other_destructive: false,
            otherwise: Some(Box::new(move |app: &mut App| app.save_project_as_then(elsewhere.borrow_mut().take()))),
            save_first: false,
            default: crate::dialogs::Choice::Accept,
            cancelled: i18n::t("actions-save-cancelled"),
            then: Box::new(move |app: &mut App| app.begin_saving(path, false, false, then.borrow_mut().take())),
        }));
    }

    /// File > Save project as.
    pub fn on_save_project_as(&mut self) {
        self.save_project_as_then(None);
    }

    /// Save project as, then goes on with `then` once the file is written,
    /// as [`Self::save_project_then`] does. Where it is not available
    /// (no project), it changes nothing and says why ([`App::refused`]).
    fn save_project_as_then(&mut self, then: Option<Box<dyn FnOnce(&mut App)>>) {
        if self.refused(Command::SaveProjectAs) {
            return;
        }
        let Some((folder, default)) = self.save_as_proposal() else { return };
        // The browser asks where (Chrome, Edge) or downloads the file under
        // its default name.
        #[cfg(target_arch = "wasm32")]
        {
            let _ = folder;
            self.save_project_to(PathBuf::from(default), then);
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.ask_project_path(folder.unwrap_or_else(crate::parent::home), default, then);
    }

    /// What Save project as proposes: the folder (None: the home folder)
    /// and the file name, always with the extension projects are saved
    /// with. A project that has a file proposes its own name in its own
    /// folder (`library.asfproj` of an older version: `library.splineairfoil`
    /// beside it); one that has none is named after its airfoil while it
    /// has one, else `project`. None without a project.
    pub(crate) fn save_as_proposal(&self) -> Option<(Option<PathBuf>, String)> {
        let file = self.projects.file.as_ref()?;
        let own = self.projects.path.as_deref().and_then(|path| {
            let stem = path.file_stem()?.to_string_lossy().into_owned();
            // The browser's paths name a file it was given, in no folder
            // it can show: there the name alone is proposed.
            let folder = path.parent().filter(|f| cfg!(not(target_arch = "wasm32")) && f.is_dir()).map(Path::to_path_buf);
            Some((folder, stem))
        });
        let (folder, stem) = own.unwrap_or_else(|| {
            let base = match &file.airfoils[..] {
                [only] => only.outline.file_base(),
                _ => "",
            };
            (None, file_stem(base, "project"))
        });
        Some((folder, project::project_file_name(&stem)))
    }

    /// Asks where to save the project, then saves it there and goes on
    /// with `then` once it is written.
    #[cfg(not(target_arch = "wasm32"))]
    fn ask_project_path(&mut self, folder: PathBuf, default: String, then: Option<Box<dyn FnOnce(&mut App)>>) {
        let Some(chosen) = self
            .file_dialog()
            .set_title(i18n::s("actions-dialog-save-project-as"))
            .set_directory(folder)
            .set_file_name(default)
            .add_filter(i18n::s("actions-filter-spline-project"), &[project::EXTENSION])
            .save_file()
        else {
            return self.set_status(i18n::s("actions-save-cancelled"));
        };
        let path = with_project_extension(&chosen);
        if path != chosen {
            if path.exists() {
                let base = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.dialog = Some(Dialog::Confirm(crate::dialogs::Confirm {
                    title: i18n::t("actions-dialog-save-project-as"),
                    message: tf("actions-file-exists", &[("name", base.as_str().into())]),
                    accept: named_button(&base, "actions-replace-named", "actions-replace-file"),
                    named: Some((base.clone(), i18n::s("actions-noun-file"))),
                    destructive: true,
                    other: None,
                    other_destructive: false,
                    otherwise: None,
                    save_first: false,
                    default: crate::dialogs::Choice::Cancel,
                    cancelled: i18n::t("actions-save-cancelled"),
                    then: Box::new(move |app: &mut App| app.save_project_to(path, then)),
                }));
                return;
            }
        }
        self.save_project_to(path, then);
    }

    /// Saves the project to `path`, which becomes its file, then goes on
    /// with `then`.
    fn save_project_to(&mut self, path: PathBuf, then: Option<Box<dyn FnOnce(&mut App)>>) {
        self.begin_saving(path, true, false, then);
    }

    /// Saves the project to `path`: at once when it is written within a
    /// second, else in a dialog that shows how far the writing is and can
    /// cancel it. The file is of the project as it is now. `becomes`: the
    /// path becomes the project's file. `replace`: over the file also where
    /// something else wrote it since this window read it or last wrote it.
    /// `then` goes on once the file is written: at once, after the dialog,
    /// or when the browser says it wrote it; not saved, nothing goes on.
    fn begin_saving(&mut self, path: PathBuf, becomes: bool, replace: bool, then: Option<Box<dyn FnOnce(&mut App)>>) {
        if self.projects.file.is_none() {
            return;
        }
        self.take_name();
        // The file is opened first: one that cannot be written says so
        // before anything is written, and the browser asks where to save
        // while the click that asked still lets it.
        let sink = match open_sink(&path, replace) {
            Ok(sink) => sink,
            Err(e) => return self.fail(could_not_save(&path, &e.0)),
        };
        // A save the browser answers later is of this project as it is
        // now, from its beginning: its answer goes to it, whatever the
        // window shows by then.
        #[cfg(target_arch = "wasm32")]
        if let Some(number) = sink.number() {
            self.saved_later.push(SavedLater { number, project: self.projects.id, change: self.projects.change, then: None });
        }
        let Some(file) = self.projects.file.as_mut() else { return };
        let mut saving = Saving { writer: ProjectWriter::new(file, sink), path, becomes, replace, change: self.projects.change, then };
        // What is left of a save that will take under a second is written
        // now, but no faster than the file takes it: one the browser has
        // to catch up with goes on in the dialog.
        if saving.write(self.file_slice) && (saving.progress() < AT_ONCE || saving.write(Duration::MAX)) {
            self.show_progress(tf("actions-saving", &[("name", saving.name().into())]));
            self.dialog = Some(Dialog::Saving(saving));
            return;
        }
        self.finish_saving(saving);
    }

    /// Writes what is left of the project being saved and puts the file in
    /// place, then goes on with what waited for the save.
    pub fn finish_saving(&mut self, saving: Saving) {
        if saving.given_up() {
            return self.set_status(i18n::s("actions-save-cancelled"));
        }
        let Saving { writer, path, becomes, replace, change, then } = saving;
        // A project the reader would refuse is not saved: the error says
        // where it is wrong ("Save failed: <place>: <problem>."). Nor is
        // one the file did not take ("Save failed: <why>").
        let sink = match writer.finish() {
            Ok(sink) => sink,
            Err(e) => return self.fail(could_not_save(&path, &e.0)),
        };
        // Before the bytes take the file's place, as the browser's page
        // does (web/fs.js endSave).
        if !becomes && !replace && self.changed_elsewhere(&path) {
            return self.ask_to_replace_changed(path, then);
        }
        match end_saving(sink) {
            // The browser saves it and says so later (`save_answered`):
            // what waits for the save waits for that answer.
            Ok(Some(number)) => {
                if let Some(later) = self.saved_later.iter_mut().find(|l| l.number == number) {
                    later.then = then;
                }
            }
            Ok(None) => {
                if becomes {
                    self.projects.path = Some(path.clone());
                    self.store.add_recent(&path);
                }
                // The file as this window wrote it: the next save over it
                // asks only where something else wrote it since.
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.projects.seen = project::FileMark::of(&path);
                }
                self.saved_in_current_format();
                // A project that changed while it was written (a fit
                // ended) holds what the file does not.
                if self.projects.change == change {
                    self.projects.modified = false;
                }
                self.set_status(saved(&path));
                if let Some(then) = then.filter(|_| !self.has_unsaved()) {
                    then(self);
                }
            }
            Err(e) => self.fail(could_not_save(&path, &e.0)),
        }
    }

    /// The browser's answer to its save `number` of a project. The answer
    /// is of the project the save was of, as it was when the saving began
    /// ([`SavedLater`]): a project opened or made since is not saved by
    /// it, a change made since is not in the file, and what waited for
    /// the save goes on only where the project it was of is open and holds
    /// nothing the file does not. Written, the file is the project's file
    /// from now on, unless a later save of it was written first. A save
    /// that left a file empty leaves the project unsaved: that file may be
    /// the one that held it.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn save_answered(&mut self, number: u64, answer: SaveAnswer) {
        let later = self.saved_later.iter().position(|l| l.number == number).map(|i| self.saved_later.remove(i));
        // Of the open project: how it was when the saving began, and what
        // waits for the save. A save of another project leaves this one
        // as it is.
        let ours = later.filter(|l| l.project == self.projects.id).map(|l| (l.change, l.then));
        match answer {
            SaveAnswer::Written(path) => {
                self.store.add_recent(&path);
                self.set_status(tf("window-saved", &[("name", file_name(&path).into())]));
                let Some((change, then)) = ours else { return };
                if number > self.projects.written {
                    self.projects.written = number;
                    self.projects.path = Some(path);
                }
                self.saved_in_current_format();
                if self.projects.change == change {
                    self.projects.modified = false;
                }
                if let Some(then) = then.filter(|_| !self.has_unsaved()) {
                    then(self);
                }
            }
            // Not saved over a file something else wrote since: the open
            // project's save asks what to do, and what waited for it waits
            // for that answer.
            SaveAnswer::Changed(path) => match ours {
                Some((_, then)) => self.ask_to_replace_changed(path, then),
                None => self.fail(tf("actions-not-saved-changed", &[("name", file_name(&path).into())])),
            },
            SaveAnswer::Cancelled => self.set_status(i18n::t("window-save-cancelled")),
            SaveAnswer::Failed { why, emptied } => {
                if emptied && ours.is_some() {
                    self.projects.modified = true;
                }
                self.fail(why);
            }
            SaveAnswer::GivenUp { emptied: None } => {}
            SaveAnswer::GivenUp { emptied: Some(note) } => {
                if ours.is_some() {
                    self.projects.modified = true;
                }
                // Said after what the status line says of the save (it
                // was cancelled, or why it failed), which stays.
                let said = self.status.trim_end().to_string();
                let text = match said.as_str() {
                    "" => note,
                    s if s.ends_with('.') => format!("{s} {note}"),
                    s => format!("{s}. {note}"),
                };
                self.fail(text);
            }
        }
    }

    /// The project's file is of the format written now, whatever it was
    /// read from: a later Save does not ask before converting it.
    fn saved_in_current_format(&mut self) {
        if let Some(file) = self.projects.file.as_mut() {
            file.read_version = Some(v3::FORMAT_VERSION.to_string());
        }
    }

    /// Delete runs: confirm, then delete the selected runs. Where airfoils'
    /// rows are selected, one question for all of them: delete their runs
    /// and keep them (the default), or remove them with their runs.
    pub fn confirm_delete_runs(&mut self) {
        if let Some(why) = self.delete_runs_why_not() {
            return self.set_status(why);
        }
        let removal = self.removal();
        let delete = |app: &mut App| app.delete_selected_runs();
        let Some(&first) = removal.airfoils.first() else {
            // What goes, counted as the status counts it after: a search's
            // row stands for its fits, and the search goes with them.
            let (r, n) = (removal.other_runs, removal.other_searches);
            let (runs, searches) = (plain(r), plain(n));
            // One run alone is named, so that the question says which.
            let one = if (r, n) == (1, 0) {
                self.projects.selected.iter().find_map(|row| if let Row::Run(number) = row { Some(*number) } else { None })
            } else {
                None
            };
            let (title, message, button) = match (r, n) {
                (0, 0) => return,
                (0, _) => (
                    tf("actions-delete-searches-title", &[("count", searches.clone())]),
                    tf("actions-delete-searches-question", &[("searches", searches.clone())]),
                    tf("actions-delete-searches-button", &[("count", searches)]),
                ),
                (_, 0) => (
                    tf("actions-delete-runs-title", &[("count", runs.clone())]),
                    match one {
                        Some(number) => tf("actions-delete-run-question", &[("run", number.into())]),
                        None => tf("actions-delete-runs-question", &[("runs", runs.clone())]),
                    },
                    tf("actions-delete-runs-button", &[("count", runs)]),
                ),
                _ => (
                    tf("actions-delete-runs-title", &[("count", runs.clone())]),
                    tf("actions-delete-runs-and-searches-question", &[("runs", runs.clone()), ("searches", searches)]),
                    tf("actions-delete-runs-button", &[("count", runs)]),
                ),
            };
            // Singular for one, as "Remove airfoil" is.
            return self.ask_to_delete(title, format!("{message} {}", restore_hint()), button, Box::new(delete), None, Choice::Accept, None);
        };
        // A long name gives way to its noun on the button.
        let name = self.projects.airfoil_name(first).to_string();
        let a = removal.airfoils.len();
        let remove = match a {
            1 => named_button(&name, "actions-remove-named", "actions-remove-airfoil"),
            a => tf("actions-remove-airfoils", &[("count", plain(a))]),
        };
        let named = (a == 1).then(|| (name.clone(), i18n::s("actions-noun-airfoil")));
        let remove_them = Box::new(|app: &mut App| app.remove_selected_airfoils());
        let r = removal.runs();
        if r == 0 {
            // Airfoils without runs, and nothing else: no run to delete,
            // so removing them is all there is to ask about.
            // Cancel is the default: Delete then Enter never removes an
            // airfoil, also not one a deletion just emptied of runs. What
            // else goes: the searches of other airfoils left without fits.
            let title = tf("actions-remove-airfoils-title", &[("count", plain(a))]);
            let question = tf(
                "actions-remove-airfoils-question",
                &[("airfoils", plain(a)), ("name", name.as_str().into()), ("searches", plain(removal.other_searches))],
            );
            let message = format!("{question} {}", restore_hint());
            return self.ask_to_delete(title, message, remove, remove_them, None, Choice::Cancel, named);
        }
        // What else is selected is said apart (Logbook detail 14.3).
        let title = tf("actions-delete-runs-or-airfoils-title", &[("count", plain(a))]);
        let message = removal.delete_prompt(&name);
        let delete_runs = tf("actions-delete-runs-button", &[("count", plain(r))]);
        self.ask_to_delete(title, message, delete_runs, Box::new(delete), Some((remove, remove_them)), Choice::Accept, named);
    }

    /// Why the selected runs cannot be deleted now (Edit > Delete selected
    /// runs, Delete in the log): a fit runs, or none is selected.
    pub(crate) fn delete_runs_why_not(&self) -> Option<&'static str> {
        if self.fitting() {
            Some(crate::app::busy())
        } else if self.projects.selected.is_empty() {
            Some(i18n::s("window-select-runs-first"))
        } else {
            None
        }
    }

    /// The question before rows are deleted: `accept` does `then`; the
    /// `other` button, destructive too, does its own action; `default` is
    /// what Enter presses; `named`, the airfoil's name on a button and the
    /// noun for it ([`crate::dialogs::Confirm::named`]).
    fn ask_to_delete(
        &mut self,
        title: String,
        message: String,
        accept: String,
        then: Box<dyn FnOnce(&mut App)>,
        other: Option<(String, Box<dyn FnOnce(&mut App)>)>,
        default: Choice,
        named: Option<(String, &'static str)>,
    ) {
        let (other, otherwise) = other.map_or((None, None), |(label, action)| (Some(label), Some(action)));
        self.dialog = Some(Dialog::Confirm(crate::dialogs::Confirm {
            title,
            message,
            accept,
            destructive: true,
            other_destructive: other.is_some(),
            other,
            otherwise,
            save_first: false,
            default,
            cancelled: String::new(),
            then,
            named,
        }));
    }
}

/// The file a project chosen to be saved at `path` is written to: `path`
/// when it names a project (`.splineairfoil`, or `.asfproj` where the user
/// typed that), else `path` with `.splineairfoil` added. (The browser's
/// picker adds the extension itself.)
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn with_project_extension(path: &Path) -> PathBuf {
    if is_project(path) {
        return path.to_path_buf();
    }
    let mut name = path.as_os_str().to_os_string();
    name.push(".");
    name.push(project::EXTENSION);
    PathBuf::from(name)
}

/// Opens the file a project is saved to. The desktop writes a temporary
/// file beside `path`, refusing a read-only `path`. The browser writes over
/// a file it was given (Chrome, Edge), where something else wrote it since
/// the page read it or last wrote it only with `replace`, asks where to
/// save a new one there, and elsewhere gathers a download under the name
/// of `path`.
fn open_sink(path: &Path, replace: bool) -> Result<ProjectSink> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = replace;
        spline_airfoil_designer::project::FileSink::create(path)
    }
    #[cfg(target_arch = "wasm32")]
    crate::web::SaveSink::begin(&path.to_string_lossy(), i18n::s("actions-filter-spline-project"), &project::EXTENSIONS, replace)
        .map_err(spline_airfoil_designer::Error::new)
}

/// Puts the written file in place: None when it is done now, else the
/// number of the save, which the browser finishes later and answers
/// ([`App::save_answered`]).
fn end_saving(sink: ProjectSink) -> Result<Option<u64>> {
    #[cfg(not(target_arch = "wasm32"))]
    return sink.commit().map(|()| None);
    #[cfg(target_arch = "wasm32")]
    {
        let number = sink.number();
        let done = sink.end();
        Ok(number.filter(|_| !done))
    }
}

/// What Save fitted airfoil writes: `per_side` points a side of the fit's
/// curve, where the airfoil was loaded, in its units: with its decimals,
/// and at least those that resolve a millionth of the chord (6 at unit
/// chord, 4 for a chord of 250 mm).
pub(crate) fn fitted_airfoil_text(fit: &FitResult, airfoil: &AirfoilData, per_side: usize) -> Result<String> {
    let name = if airfoil.name.is_empty() { &airfoil.filename } else { &airfoil.name };
    let decimals = airfoil.precision.max(chord_decimals(airfoil.chord_frame().length));
    resample(&fit.curves(), per_side).and_then(|points| airfoil_data_text(&points, Some(name), Some(decimals)))
}

/// What Export CAD writes to `path` (its suffix names the format): the
/// fit's curves, merged and closed as `choice` says, scaled so that the
/// airfoil's chord is `choice.scale` long in its units.
pub(crate) fn cad_text(fit: &FitResult, airfoil: &AirfoilData, choice: &CadChoice, path: &Path) -> Result<String> {
    let mut curves = fit.curves();
    if choice.merge {
        curves = vec![merge_curves(&curves)?];
    }
    if choice.close_te {
        if let Some(segment) = trailing_edge_segment(&curves) {
            curves.push(segment);
        }
    }
    let units: Units = choice.units.parse()?;
    Ok(export::text(path, &curves, choice.scale / airfoil.chord_frame().length, units)?)
}

/// The decimals that resolve a millionth of a chord `chord` long: 6 at a
/// unit chord, fewer for a longer one.
fn chord_decimals(chord: f64) -> i32 {
    if chord.is_finite() && chord > 0.0 {
        ((6.0 - chord.log10()) - 1e-9).ceil().max(0.0) as i32
    } else {
        6
    }
}

/// A pasted text is looked for as a file on Windows only on a drive, in
/// every way Windows writes one; the ways it writes a place on a server or
/// a device, and a path without a drive, are none.
#[cfg(all(test, windows))]
#[test]
fn a_pasted_text_names_a_file_on_a_drive_only() {
    for text in [r"C:\foils\e387.dat", r#""C:\foils\e387.dat""#, "c:/foils/E387.DAT", r"\\?\C:\foils\wing.splineairfoil", "Z:\\wing.asfproj\r\n"] {
        assert!(pasted_path(text).is_some(), "{text}");
    }
    for text in [
        r"\\host\share\e387.dat",
        "//host/share/e387.dat",
        r"\/host/share\e387.dat",
        r"\\host@80\share\wing.splineairfoil",
        r"\\?\UNC\host\share\e387.dat",
        r"\\.\UNC\host\share\e387.dat",
        r"\??\UNC\host\share\e387.dat",
        r"\\?\GLOBALROOT\Device\Mup\host\share\e387.dat",
        r"\foils\e387.dat",
        "e387.dat",
        r"C:\foils\e387.txt",
        "e387\n1 0\n0 0\n",
    ] {
        assert_eq!(pasted_path(text), None, "{text}");
    }
}

/// A file whose reading ends in a panic is listed in the load window as
/// not read, with what the panic says, beside the files read; the window,
/// and the reading of the others, go on.
#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn a_file_whose_reader_panics_is_listed_as_not_read() {
    let mut h = crate::ui_tests::harness();
    h.run_steps(2);
    let naca = Naca4::new("2412", true).unwrap().points(41);
    let text = format!("naca2412\n{}", naca.iter().map(|p| format!("{} {}", p.x, p.y)).collect::<Vec<_>>().join("\n"));
    let file = |name: &str| ToRead::Read(ReadFile { name: name.into(), bytes: Ok(text.clone().into_bytes()), path: None, folder: false });
    let files = vec![file("good.dat"), file("trips.dat"), file("fine.dat")];
    let names = files.iter().map(ToRead::name).collect();
    let mut batch = Batch::new(files, |file: ToRead| {
        if file.name() == "trips.dat" {
            panic!("the reader tripped");
        }
        file.read(false)
    });
    batch.spawn(2);
    h.state_mut().finish_reading(ReadingAirfoils { batch, names, align: false });
    let Some(Dialog::LoadMany(window)) = &h.state().dialog else { panic!("the load window") };
    let listed: Vec<_> = window.files.iter().map(|f| f.as_ref().map(|r| r.source.clone()).map_err(|u| (u.source.clone(), u.reason.clone()))).collect();
    assert_eq!(listed.len(), 3);
    assert_eq!(listed[1], Err(("trips.dat".to_string(), "Cannot open trips.dat: the reader tripped".to_string())));
    assert!(listed[0].is_ok() && listed[2].is_ok(), "{listed:?}");
    h.run_steps(2);
}

/// An airfoil file opened alone, and a text pasted, whose reading ends in a
/// program error are not read either: the file's status says what the
/// panic says, the paste's that it holds no coordinates (as an exception
/// of the reader did in the Python app), nothing waits to load, and the
/// app goes on.
#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn a_file_alone_or_a_paste_whose_reader_panics_is_not_read() {
    let mut h = crate::ui_tests::harness();
    h.run_steps(2);
    let naca = Naca4::new("2412", true).unwrap().points(41);
    let text = format!("naca2412\n{}", naca.iter().map(|p| format!("{} {}", p.x, p.y)).collect::<Vec<_>>().join("\n"));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trips.dat");
    std::fs::write(&path, &text).unwrap();
    READER_TRIPS.with(|t| t.set(true));
    // As Open, a drop or the command line open one file.
    h.state_mut().open_airfoil_paths(&[path]);
    let alone = (h.state().dialog.is_none(), h.state().status.clone());
    h.state_mut().paste_text(&text);
    let pasted = (h.state().dialog.is_none(), h.state().status.clone());
    READER_TRIPS.with(|t| t.set(false));
    assert_eq!(alone, (true, "Cannot open trips.dat: the reader tripped".to_string()));
    assert_eq!(pasted, (true, "No airfoil coordinates on the clipboard: copy x y pairs, one point per line".to_string()));
    h.run_steps(2);
    // Read as it should be, the same file waits in the load window.
    h.state_mut().open_airfoil_paths(&[dir.path().join("trips.dat")]);
    assert!(matches!(h.state().dialog, Some(Dialog::ReadReport(_))));
}

#[cfg(test)]
mod i18n_tests {
    use super::*;
    use crate::i18n::{Locale, ThreadLocale};

    /// The status verbs of the load window, as `ReadReport::verb` makes
    /// them, with the status the app said before its texts were messages.
    fn verbs() -> Vec<String> {
        let mut verbs = Vec::new();
        for action in ["Loaded", "Pasted", "Created"] {
            for corrections in ["", " as read", " with its correction", " with all 2 corrections", " with 1 of 3 corrections", " with 12 of 1600 corrections"] {
                for placed in ["", "aligned"] {
                    let comma = if corrections.is_empty() || placed.is_empty() { "" } else { "," };
                    let space = if placed.is_empty() { "" } else { " " };
                    verbs.push(format!("{action}{corrections}{comma}{space}{placed}"));
                }
            }
        }
        verbs
    }

    #[test]
    fn the_airfoil_status_is_said_in_english_as_before() {
        let _en = ThreadLocale::new(Locale::En);
        for verb in verbs() {
            assert!(LoadVerb::parse(&verb).is_some(), "{verb}");
            let (action, how) = verb.split_once(' ').unwrap_or((&verb, ""));
            let how = if how.is_empty() { String::new() } else { format!(" {how}") };
            let before = format!("{action} e387{how}: 61 points");
            assert_eq!(airfoil_status(&verb, "e387", "61 points"), before);
        }
        assert_eq!(airfoil_status("Imported with care", "e387", "61 points"), "Imported e387 with care: 61 points");
        let v = LoadVerb::parse("Pasted with 1 of 3 corrections, aligned").unwrap();
        assert_eq!(v, LoadVerb { action: "pasted", corrections: "some", made: 1, all: 3, placed: "aligned" });
    }

    #[test]
    fn the_airfoil_status_is_one_german_sentence() {
        let _de = ThreadLocale::new(Locale::De);
        assert_eq!(airfoil_status("Loaded", "e387", "61 Punkte"), "e387 geladen: 61 Punkte");
        assert_eq!(airfoil_status("Pasted with 1 of 3 corrections, aligned", "t", "61 Punkte"), "t mit 1 von 3 Korrekturen eingefügt, ausgerichtet: 61 Punkte");
        assert_eq!(airfoil_status("Created aligned", "NACA 2412", "81 Punkte"), "NACA 2412 erstellt, ausgerichtet: 81 Punkte");
        assert_eq!(airfoil_status("Loaded as read", "e387", "61 Punkte"), "e387 ohne Korrekturen geladen: 61 Punkte");
    }

    /// The load window says how an airfoil loads in the window's language:
    /// the status still reads it, one whole sentence.
    #[test]
    fn the_load_windows_own_words_are_read_in_german() {
        let _de = ThreadLocale::new(Locale::De);
        let verb = |action: &str, corrections: &str, placed: &str, made: usize, all: usize| {
            let args = [("corrections", corrections.into()), ("placed", placed.into()), ("made", made.into()), ("all", all.into())];
            format!("{action} {}", i18n::tf("dialogs-load-how", &args))
        };
        assert_eq!(airfoil_status(&verb("Loaded", "all", "aligned", 2, 2), "e387", "61 Punkte"), "e387 mit allen 2 Korrekturen geladen, ausgerichtet: 61 Punkte");
        assert_eq!(airfoil_status(&verb("Pasted", "some", "none", 1, 3), "t", "61 Punkte"), "t mit 1 von 3 Korrekturen eingefügt: 61 Punkte");
        assert_eq!(airfoil_status(&verb("Created", "none", "aligned", 0, 0), "NACA 2412", "81 Punkte"), "NACA 2412 erstellt, ausgerichtet: 81 Punkte");
        assert_eq!(airfoil_status(&verb("Loaded", "as-read", "aligned", 0, 2), "e387", "61 Punkte"), "e387 ohne Korrekturen geladen, ausgerichtet: 61 Punkte");
        assert_eq!(airfoil_status(&verb("Loaded", "its", "none", 1, 1), "e387", "61 Punkte"), "e387 mit seiner Korrektur geladen: 61 Punkte");
    }

    /// A save the core says failed, in German or in English, is said
    /// without the core's own words around its reason.
    #[test]
    fn a_failed_save_is_said_in_german() {
        let _de = ThreadLocale::new(Locale::De);
        let unchanged = "b.splineairfoil konnte nicht gespeichert werden: Die Festplatte ist voll. Die Datei auf dem Datenträger ist unverändert.";
        let german = i18n::tf("core-save-failed", &[("reason", "Die Festplatte ist voll.".into())]);
        assert_ne!(german, "Save failed: Die Festplatte ist voll.");
        assert_eq!(could_not_save(Path::new("b.splineairfoil"), &german), unchanged);
        assert_eq!(could_not_save(Path::new("b.splineairfoil"), "Save failed: Die Festplatte ist voll."), unchanged);
        assert_eq!(could_not_save(Path::new("b.splineairfoil"), "Zugriff verweigert"), "b.splineairfoil konnte nicht gespeichert werden: Zugriff verweigert. Die Datei auf dem Datenträger ist unverändert.");
    }

    /// The questions before rows go, as they were said before their texts
    /// were messages.
    #[test]
    fn delete_and_remove_questions_keep_their_english() {
        let _en = ThreadLocale::new(Locale::En);
        let plural = |k: usize| if k == 1 { "" } else { "s" };
        for r in [0usize, 1, 2, 1600] {
            for n in [0usize, 1, 3] {
                let runs = format!("{r} run{}", plural(r));
                let searches = if n == 1 { "1 tolerance search".to_string() } else { format!("{n} tolerance searches") };
                let (runs_v, searches_v) = (plain(r), plain(n));
                match (r, n) {
                    (0, 0) => {}
                    (0, _) => {
                        assert_eq!(tf("actions-delete-searches-title", &[("count", searches_v.clone())]), format!("Delete tolerance search{}", if n == 1 { "" } else { "es" }));
                        assert_eq!(tf("actions-delete-searches-question", &[("searches", searches_v.clone())]), format!("Delete {searches} from the project?"));
                        assert_eq!(tf("actions-delete-searches-button", &[("count", searches_v)]), format!("Delete {searches}"));
                    }
                    (_, 0) => {
                        assert_eq!(tf("actions-delete-runs-title", &[("count", runs_v.clone())]), format!("Delete run{}", plural(r)));
                        assert_eq!(tf("actions-delete-runs-question", &[("runs", runs_v.clone())]), format!("Delete {runs} from the project?"));
                        assert_eq!(tf("actions-delete-runs-button", &[("count", runs_v)]), format!("Delete {runs}"));
                    }
                    _ => assert_eq!(
                        tf("actions-delete-runs-and-searches-question", &[("runs", runs_v), ("searches", searches_v)]),
                        format!("Delete {runs} and {searches} from the project?")
                    ),
                }
            }
        }
        for a in [1usize, 2, 5] {
            for n in [0usize, 1, 4] {
                let words = crate::explorer::Removal { airfoils: vec![AirfoilKey(0); a], own_runs: 0, other_runs: 0, other_searches: n }.words("e387");
                let question = tf("actions-remove-airfoils-question", &[("airfoils", plain(a)), ("name", "e387".into()), ("searches", plain(n))]);
                assert_eq!(question, format!("Remove {words} from the project?"));
            }
            assert_eq!(tf("actions-remove-airfoils-title", &[("count", plain(a))]), if a == 1 { "Remove airfoil" } else { "Remove airfoils" });
            assert_eq!(tf("actions-delete-runs-or-airfoils-title", &[("count", plain(a))]), if a == 1 { "Delete runs or airfoil" } else { "Delete runs or airfoils" });
        }
        for k in [1usize, 2, 1600] {
            let its = if k == 1 { "its run".to_string() } else { format!("its {k} runs") };
            assert_eq!(
                tf("actions-remove-airfoil-question", &[("name", "e387".into()), ("count", plain(k))]),
                format!("Remove e387 and {its} from the project, or delete {its} and keep the airfoil?")
            );
        }
        assert_eq!(restore_hint(), "Edit > Restore deleted runs brings them back.");
        assert_eq!(named_button("e387", "actions-remove-named", "actions-remove-airfoil"), "Remove e387");
        assert_eq!(named_button("2032c-il-aft-long-name", "actions-remove-named", "actions-remove-airfoil"), "Remove airfoil");
    }

    /// Counts, lists and the export's constants say what they said.
    #[test]
    fn counted_texts_keep_their_english() {
        let _en = ThreadLocale::new(Locale::En);
        assert_eq!(tf("actions-points", &[("points", count(1))]), "1 point");
        assert_eq!(tf("actions-points", &[("points", count(1600))]), "1,600 points");
        assert_eq!(
            tf("actions-points-in-sections", &[("points", count(160)), ("sections", plain(3)), ("sizes", i18n::and_list(&["81", "40", "39"]).into())]),
            "160 points in 3 sections of 81, 40 and 39"
        );
        assert_eq!(tf("actions-loaded-airfoils", &[("count", count(3)), ("placed", "aligned".into())]), "Loaded 3 airfoils, aligned");
        assert_eq!(tf("actions-loaded-airfoils", &[("count", count(1)), ("placed", "none".into())]), "Loaded 1 airfoil");
        for (changes, tail) in [(0, ""), (1, ". The message log lists the change its import made."), (2, ". The message log lists the changes its import made.")] {
            let opened = tf("actions-opened-project", &[("name", "a.splineairfoil".into()), ("airfoils", count(1)), ("runs", count(1200)), ("changes", plain(changes))]);
            assert_eq!(opened, format!("Opened a.splineairfoil with 1 airfoil and 1,200 runs{tail}"));
        }
        let showing = |run: &str| tf("actions-showing-airfoil", &[("name", "e387".into()), ("points", "1600".into()), ("run", run.into())]);
        assert_eq!(showing("none"), "Showing e387 (1600 points), not fitted yet");
        assert_eq!(showing("12"), "Showing e387 (1600 points), run 12");
        assert_eq!(cannot_open_type(""), "Cannot open files without an extension. Open an airfoil (.dat) or a project (.splineairfoil).");
        assert_eq!(cannot_open_type(".txt"), "Cannot open .txt files. Open an airfoil (.dat) or a project (.splineairfoil).");
        assert_eq!(no_airfoils_in_folders(2), "No airfoils in the 2 folders: they hold no .dat files.");
        assert_eq!(could_not_save(Path::new("a/b.splineairfoil"), "Save failed: The disk is full."), "Could not save b.splineairfoil: the disk is full. The file on disk is unchanged.");
        #[cfg(not(target_arch = "wasm32"))]
        {
            assert_eq!(exporting(), EXPORTING);
            assert_eq!(closing_after_export(), CLOSING_AFTER_EXPORT);
        }
    }

    /// Under the pseudo-locale every text of this module is a message.
    #[test]
    fn every_text_is_a_message() {
        let _p = ThreadLocale::pseudo();
        let texts = [
            airfoil_status("Pasted with its correction, aligned", "t", "61"),
            cannot_open_type(".txt"),
            not_an_airfoil("a.txt"),
            no_airfoils_in("uiuc"),
            folder_unread("uiuc", "Access is denied"),
            could_not_save(Path::new("b.splineairfoil"), "Disk full"),
            named_button("e387", "actions-save-named", "actions-save-project"),
            restore_hint(),
        ];
        for text in texts {
            let left = i18n::outside_markers(&text);
            assert!(!left.chars().any(char::is_alphabetic), "{text:?} leaves {left:?}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::chord_decimals;

    /// The decimals that resolve a millionth of the chord: 6 at a unit
    /// chord, 4 for 250 mm, 3 for exactly 1000, none for a chord past a
    /// million; 6 where there is no chord to measure.
    #[test]
    fn chord_decimals_resolve_a_millionth_of_the_chord() {
        assert_eq!(chord_decimals(1.0), 6);
        assert_eq!(chord_decimals(250.0), 4);
        assert_eq!(chord_decimals(0.2), 7);
        assert_eq!(chord_decimals(1000.0), 3);
        assert_eq!(chord_decimals(1001.0), 3);
        assert_eq!(chord_decimals(999.0), 4);
        assert_eq!(chord_decimals(1e7), 0);
        for none in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(chord_decimals(none), 6, "{none}");
        }
    }
}
