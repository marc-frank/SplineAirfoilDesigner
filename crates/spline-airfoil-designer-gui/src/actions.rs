//! Opening, creating, saving and exporting airfoils, fits and projects.

use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::Arc;
use std::time::Duration;

use web_time::Instant;

use spline_airfoil_designer::analysis::{default_tolerance_and_source, ToleranceSource};
use spline_airfoil_designer::batch::Batch;
use spline_airfoil_designer::bspline_varpro::airfoil::{resample, trailing_edge_segment, Naca4};
use spline_airfoil_designer::bspline_varpro::export::{self, merge_curves, Units};
use spline_airfoil_designer::formatting::{file_stem, grouped};
use spline_airfoil_designer::geometry::{AirfoilData, Outline, Split};
use spline_airfoil_designer::io::{airfoil_data_text, decode, parse_airfoil_text, spline_data_text, LoadFrame, ParsedAirfoil, SplineFile};
use spline_airfoil_designer::models::{FitResult, Junction};
use spline_airfoil_designer::project::v3::{self, Opened, ProjectWriter};
use spline_airfoil_designer::naming::{numbered, output_name, run_output_name, title_line};
use spline_airfoil_designer::project::{self, AirfoilKey, LoadedProject, ProjectAirfoil, ProjectFile, Run};
use spline_airfoil_designer::said::io_error;
use spline_airfoil_designer::Result;

use crate::app::{App, Command, Left};
use crate::dialogs::{around_name, cut_folder, cut_name, reading_airfoils_title, CadChoice, Choice, Confirm, Dialog, ReadReport, Reply, Unread, WorkWords, NAME_SLOT};
use crate::i18n::{self, clause, count, followed_by, tf};

/// The sentence after a question of removing or deleting rows.
fn restore_hint() -> String {
    i18n::t("actions-restore-hint")
}

/// How an airfoil comes to the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Loaded,
    Pasted,
    Created,
}

/// How [`App::set_airfoil`] puts an airfoil in the project, as its status
/// says it: where it comes from, how many of `all` the corrections found
/// were `made`, and whether it is aligned to its data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Loading {
    pub origin: Origin,
    pub made: usize,
    pub all: usize,
    pub aligned: bool,
}

impl Loading {
    /// An airfoil without mistakes, as it is.
    pub fn plain(origin: Origin) -> Self {
        Loading { origin, made: 0, all: 0, aligned: false }
    }
}

/// The question before splines are saved where `k` of the `n` files are in
/// `folder` already, `first` the first of them.
fn splines_there(first: &str, k: usize, n: usize, folder: &str) -> String {
    match (k, n) {
        (1, 1) => tf("actions-spline-there", &[("name", first.into()), ("folder", folder.into())]),
        (1, _) => tf("actions-spline-there-of-several", &[("name", first.into()), ("folder", folder.into()), ("left", count(n - k))]),
        (2, 2) => tf("actions-splines-both-there", &[("folder", folder.into())]),
        _ if k == n => tf("actions-splines-all-there", &[("count", count(n)), ("folder", folder.into())]),
        _ => tf("actions-splines-some-there", &[("count", count(k)), ("total", count(n)), ("folder", folder.into()), ("left", count(n - k))]),
    }
}

/// The status after an airfoil loads: "Loaded e387: 61 points", "Pasted t
/// with 1 of 2 corrections, aligned: 61 points".
fn airfoil_status(how: Loading, name: &str, points: &str) -> String {
    let action = match how.origin {
        Origin::Loaded => "loaded",
        Origin::Pasted => "pasted",
        Origin::Created => "created",
    };
    let corrections = match how.made {
        _ if how.all == 0 => "none",
        0 => "read",
        1 if how.all == 1 => "its",
        2 if how.all == 2 => "both",
        m if m == how.all => "all",
        _ => "some",
    };
    tf(
        "actions-airfoil-status",
        &[
            ("action", action.into()),
            ("name", name.into()),
            ("corrections", corrections.into()),
            ("made", count(how.made)),
            ("all", count(how.all)),
            ("placed", if how.aligned { "aligned" } else { "none" }.into()),
            ("points", points.into()),
        ],
    )
}

/// The text of a spline file of `fit`, as Save spline writes it: the
/// airfoil's `name`, the degree, each section's control points and knots,
/// and the continuity of each junction where it is known.
fn spline_text(fit: &FitResult, name: String, continuity: Option<Vec<Junction>>) -> Result<String> {
    let spline = SplineFile {
        name,
        degree: Some(fit.degree),
        control_points: fit.section_control_points.clone(),
        knots: Some(fit.all_knots()),
        continuity: continuity.map(|junctions| junctions.iter().map(Junction::to_string).collect()),
    };
    spline_data_text(&spline, Some(12))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
thread_local! {
    /// What a test's save pickers answer with, as they are not shown: a
    /// folder, for the name proposed in it, or a file named as typed.
    pub(crate) static SAVE_INTO: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
    /// While set, the airfoil reader panics on this thread: a test's
    /// program error of the reader.
    pub(crate) static READER_TRIPS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The desktop's native file pickers. Each remembers the folder it was last
/// used in, under its name in the settings (`folder/ExportCad`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) enum Picker {
    Open,
    OpenFolder,
    OpenProject,
    SaveProject,
    SaveAirfoil,
    SaveSpline,
    SaveSplines,
    ExportCad,
    ExportRuns,
}

/// What a save picker asks for, on the desktop ([`App::ask_where`]).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
struct SaveAs<'a> {
    picker: Picker,
    title: &'static str,
    /// The file name proposed.
    default: String,
    /// The filter: its words, and the extensions it lists. A name typed
    /// without one of them gets the first.
    filter: (&'static str, &'a [&'a str]),
    /// Other extensions that name such a file, taken where they are typed.
    also: &'a [&'a str],
    /// The words that say how it went.
    words: Words,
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
    pub run: Arc<Run>,
    airfoil: Arc<ProjectAirfoil>,
}

impl PlannedSpline {
    /// The file's text, as Save spline writes the run when it is shown:
    /// its curve as shown, mapped by its transform where it has one.
    fn text(&self) -> Result<String> {
        let outline = &self.airfoil.outline;
        let name = title_line(&outline.name, outline.file_base(), Some(&self.run));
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

/// Work on files, done a slice of time a frame: a project read or written,
/// airfoil files read, spline files written. [`App::begin_work`] begins it;
/// where it takes longer, one dialog ([`Dialog::Working`]) shows how far it
/// is and can cancel it. Dropped, it is given up.
pub trait FileWork {
    /// Works on for `slice`; false when nothing is left to do.
    fn go_on(&mut self, slice: Duration) -> bool;

    /// The share of it that is done, 0 to 1.
    fn progress(&self) -> f32;

    /// Whether threads do it: the window need not wait for them.
    fn in_background(&self) -> bool {
        false
    }

    /// What the status line says while the dialog is open.
    fn status(&self) -> String;

    /// What the dialog says.
    fn words(&self) -> WorkWords;

    /// Done: what follows.
    fn finish(self: Box<Self>, app: &mut App);

    /// Cancel of the dialog: gives up what is not done, and says so.
    fn cancel(self: Box<Self>, app: &mut App);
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
    /// Those opened together with it. (Cancel gives them up with it.)
    queue: Queue,
}

/// Projects opened together, one after the other: those still to read, and
/// why others could not be opened.
struct Queue {
    rest: std::vec::IntoIter<ProjectSource>,
    failed: Vec<String>,
}

impl FileWork for Opening {
    /// Reads on, a step at least.
    fn go_on(&mut self, slice: Duration) -> bool {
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

    fn progress(&self) -> f32 {
        self.opened.progress()
    }

    fn status(&self) -> String {
        tf("actions-opening", &[("name", file_name(&self.path).into())])
    }

    fn words(&self) -> WorkWords {
        let (before, after) = around_name("dialogs-reading", &[("name", NAME_SLOT.into())]);
        WorkWords {
            title: i18n::s("dialogs-open-project-title"),
            doing: [before, file_name(&self.path), after],
            cut: cut_name,
            leaves: [i18n::t("dialogs-project-leaves"), String::new(), String::new()],
        }
    }

    fn finish(self: Box<Self>, app: &mut App) {
        app.finish_opening(*self);
    }

    fn cancel(self: Box<Self>, app: &mut App) {
        app.set_status(i18n::s("actions-open-cancelled"));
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
    /// whether to save first, repeated ([`App::confirm_discard`]).
    pub then: Option<Box<dyn FnOnce(&mut App)>>,
}

impl FileWork for Saving {
    /// Writes on; nothing is left when the bytes are whole, or the save
    /// was given up. It stops early while the file has not yet taken what
    /// was written (the browser writes in its own time, and holds what
    /// waits in memory), so it may write nothing in a frame.
    fn go_on(&mut self, slice: Duration) -> bool {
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

    fn progress(&self) -> f32 {
        self.writer.progress()
    }

    fn status(&self) -> String {
        tf("actions-saving", &[("name", file_name(&self.path).into())])
    }

    fn words(&self) -> WorkWords {
        let (before, after) = around_name("dialogs-writing", &[("name", NAME_SLOT.into())]);
        let (leaves, as_it_was) = around_name("dialogs-save-leaves", &[("name", NAME_SLOT.into())]);
        WorkWords {
            title: i18n::s("dialogs-save-project-title"),
            doing: [before, file_name(&self.path), after],
            cut: cut_name,
            leaves: [leaves, file_name(&self.path), as_it_was],
        }
    }

    fn finish(self: Box<Self>, app: &mut App) {
        app.finish_saving(*self);
    }

    fn cancel(self: Box<Self>, app: &mut App) {
        app.set_status(i18n::s("actions-save-cancelled"));
    }
}

impl Saving {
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
    /// The action that asked whether to save first, repeated
    /// ([`App::confirm_discard`]).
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

/// The words a file written ends with: those of the action that wrote it,
/// one of File's Save or of its Export items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Words {
    Save,
    Export,
}

impl Words {
    /// The status when no place was chosen.
    fn cancelled(self) -> &'static str {
        i18n::s(match self {
            Words::Save => "actions-save-cancelled",
            Words::Export => "actions-export-cancelled",
        })
    }
}

/// How the writing of a file went, other than a project's: at once on the
/// desktop and of a download, later where the browser asks where to save.
pub enum Written {
    /// The file is written: its path, or its name where the browser gave
    /// no path.
    To(String),
    /// Handed to the browser as a download of this name.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    Downloaded(String),
    /// The picker that asked where to save was cancelled.
    Cancelled,
    /// The file of this name could not be written, and why.
    Failed { name: String, why: String },
}

/// Where a project comes from: a file, or the bytes of one the browser read.
enum ProjectSource {
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Path(PathBuf),
    /// Read by the browser; `path` when it can be written back.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    Bytes {
        name: String,
        bytes: std::result::Result<Vec<u8>, String>,
        path: Option<String>,
    },
}

/// Whether `a` and `b` are one file: on the desktop the same file however
/// the two paths spell it, as the system resolves them (`..`, a symbolic
/// link, on Windows a letter's case); in the browser the same path of a
/// file it keeps (`fsa/<id>/<name>`, crate::web), never a bare name,
/// which is all a download or a file read without a handle has.
pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    return a == b || std::fs::canonicalize(a).is_ok_and(|a| std::fs::canonicalize(b).is_ok_and(|b| a == b));
    #[cfg(target_arch = "wasm32")]
    return a == b && crate::web::fsa_id(&a.to_string_lossy()).is_some();
}

/// A file name as messages say it: "library.splineairfoil".
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// A file's name without its extension: an airfoil's from its file.
fn stem(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// An airfoil's points as messages say them: "161 points in 2 sections of
/// 81", "160 points in 2 sections of 81 and 80", "61 points".
pub(crate) fn points_words(a: &AirfoilData) -> String {
    let points = count(a.outline.coordinates.len());
    let sizes: Vec<String> = a.sections.iter().map(|s| grouped(s.len())).collect();
    match &sizes[..] {
        [] | [_] => tf("actions-points", &[("points", points)]),
        [first, rest @ ..] if rest.iter().all(|s| s == first) => tf(
            "actions-points-in-equal-sections",
            &[("points", points), ("sections", count(sizes.len())), ("size", first.as_str().into())],
        ),
        _ => tf("actions-points-in-sections", &[("points", points), ("sections", count(sizes.len())), ("sizes", i18n::and_list(&sizes).into())]),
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
/// notes.txt: it is not an airfoil file (.dat)"
fn not_an_airfoil(source: &str) -> String {
    tf("actions-not-an-airfoil", &[("name", source.into())])
}

/// Why an outline is not added: "Cannot open e387: ..." with why it is
/// no airfoil.
fn cannot_cut(outline: &Outline, why: &str) -> String {
    cannot_open(outline.display_name(), why)
}

/// What a folder without airfoil files says: "No airfoils in uiuc: the
/// folder holds no .dat files"
fn no_airfoils_in(folder: &str) -> String {
    tf("actions-no-airfoils-in", &[("folder", folder.into())])
}

/// What `folders` (several) without airfoil files say: "No airfoils in
/// the 2 folders: they hold no .dat files"
fn no_airfoils_in_folders(folders: usize) -> String {
    tf("actions-no-airfoils-in-folders", &[("count", count(folders))])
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

    /// Whether it is a project, by its name.
    fn is_project(&self) -> bool {
        match self {
            ToRead::Path(path) => is_project(path),
            ToRead::Read(f) => is_project(Path::new(&f.name)),
            ToRead::Unread(_) => false,
        }
    }

    /// The project it is, to be read.
    fn project(self) -> Option<ProjectSource> {
        match self {
            ToRead::Path(path) => Some(ProjectSource::Path(path)),
            ToRead::Read(ReadFile { name, bytes, path, .. }) => Some(ProjectSource::Bytes { name, bytes, path }),
            ToRead::Unread(_) => None,
        }
    }

    /// Whether it is a file that is there, of a type the app does not open.
    fn other_type(&self) -> bool {
        match self {
            ToRead::Path(path) => !openable(path) && path.is_file(),
            ToRead::Read(f) => !openable(Path::new(&f.name)) && !f.folder,
            ToRead::Unread(_) => false,
        }
    }

    /// The airfoil file read, opened alone or with others, for the load
    /// window, to load aligned to its data or not; why not.
    fn read(self, align: bool) -> std::result::Result<ReadReport, Unread> {
        let source = self.name();
        self.report(&source, align).map_err(|reason| Unread { source, reason })
    }

    /// [`Self::read`] of the file `source`: why it could not be read or
    /// holds no coordinates, as the window or the status line says it.
    fn report(self, source: &str, align: bool) -> std::result::Result<ReadReport, String> {
        let airfoil = extension(Path::new(source)) == ".dat";
        // The path is empty for a file the browser keeps no handle of.
        let (text, path) = match &self {
            ToRead::Unread(unread) => return Err(unread.reason.clone()),
            ToRead::Path(path) => (airfoil.then(|| spline_airfoil_designer::io::read_text(path)), path.to_string_lossy().into_owned()),
            ToRead::Read(f) => match &f.bytes {
                Err(e) => return Err(f.unread(e)),
                Ok(bytes) => (airfoil.then(|| Ok(decode(bytes))), f.path.clone().unwrap_or_default()),
            },
        };
        let text = text.ok_or_else(|| not_an_airfoil(source))?;
        let stem = stem(Path::new(source));
        match text.and_then(|text| read_airfoil_text(&text, Some(&stem))) {
            Err(e) => Err(cannot_open(source, &e.0)),
            Ok(None) => Err(tf("actions-no-coordinates", &[("name", source.into())])),
            Ok(Some(parsed)) => {
                let name = parsed.name.clone().unwrap_or_else(|| stem.clone());
                Ok(ReadReport::placed_in(parsed, source, &stem, &name, &path, Origin::Loaded, align))
            }
        }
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

impl FileWork for ReadingAirfoils {
    fn go_on(&mut self, slice: Duration) -> bool {
        self.batch.run_for(slice)
    }

    fn progress(&self) -> f32 {
        self.batch.progress()
    }

    fn in_background(&self) -> bool {
        self.batch.threaded()
    }

    fn status(&self) -> String {
        tf("actions-opening-files", &[("count", count(self.batch.len()))])
    }

    fn words(&self) -> WorkWords {
        let n = count(self.batch.len());
        let (before, after) = around_name("dialogs-reading-files", &[("count", n.clone()), ("files", NAME_SLOT.into())]);
        WorkWords {
            title: reading_airfoils_title(),
            doing: [before, tf("dialogs-files", &[("count", n)]), after],
            cut: cut_name,
            leaves: [i18n::t("dialogs-project-leaves"), String::new(), String::new()],
        }
    }

    /// The load window takes the dialog's place.
    fn finish(self: Box<Self>, app: &mut App) {
        app.finish_reading(*self);
    }

    fn cancel(self: Box<Self>, app: &mut App) {
        app.set_status(i18n::s("dialogs-airfoils-not-loaded"));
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
        return project::write_whole(&self.path, text.as_bytes(), false).map_err(|e| (name, e.0));
        #[cfg(target_arch = "wasm32")]
        Ok((name, text))
    }
}

/// Why File > Export runs as Parquet waits: an export is still writing.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn exporting() -> &'static str {
    i18n::s("actions-exporting")
}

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

impl FileWork for SavingSplines {
    fn go_on(&mut self, slice: Duration) -> bool {
        self.batch.run_for(slice)
    }

    fn progress(&self) -> f32 {
        self.batch.progress()
    }

    fn in_background(&self) -> bool {
        self.batch.threaded()
    }

    fn status(&self) -> String {
        tf("actions-saving-splines", &[("count", count(self.batch.len())), ("folder", self.folder.shown.as_str().into())])
    }

    fn words(&self) -> WorkWords {
        let (before, after) = around_name("dialogs-writing-splines", &[("count", count(self.batch.len())), ("folder", NAME_SLOT.into())]);
        // The browser writes them all at the end.
        let leaves = if cfg!(target_arch = "wasm32") { "dialogs-splines-leave-none" } else { "dialogs-splines-leave-written" };
        WorkWords {
            title: i18n::s("dialogs-save-splines-title"),
            doing: [before, self.folder.shown.clone(), after],
            cut: cut_folder,
            leaves: [i18n::t(leaves), String::new(), String::new()],
        }
    }

    fn finish(self: Box<Self>, app: &mut App) {
        app.finish_saving_splines(*self);
    }

    fn cancel(self: Box<Self>, app: &mut App) {
        app.cancel_saving_splines(*self);
    }
}

/// A save that failed: "Could not save library.asfproj: the disk is
/// full. The file on disk is unchanged." (a project is written beside its
/// file and put in its place only when whole), or where no file is there,
/// that the project is not saved there and to choose another place.
pub(crate) fn could_not_save(path: &Path, error: &str) -> String {
    let why = error.trim_end_matches('.');
    // In the browser every picked file is there: its picker makes it.
    #[cfg(target_arch = "wasm32")]
    let there = path.to_str().and_then(crate::web::fsa_id).is_some();
    #[cfg(not(target_arch = "wasm32"))]
    let there = path.is_file();
    let id = if there { "actions-could-not-save-unchanged" } else { "actions-could-not-save-elsewhere" };
    tf(id, &[("name", file_name(path).into()), ("reason", clause(why).into())])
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
    (openable(&path) && (on_a_drive || !cfg!(windows))).then_some(path)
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

/// The tolerance Auto gives an airfoil of these points and decimals, and
/// where it came from: never below 1e-9.
pub(crate) fn auto_tolerance_of(points: &[spline_airfoil_designer::Vec2], precision: i32) -> (f64, ToleranceSource) {
    let (tolerance, source) = default_tolerance_and_source(points, precision);
    (tolerance.max(1e-9), source)
}

impl App {
    /// File > Open, Ctrl+O, the side bar's Open and the empty window's
    /// first button: any file the app opens, an airfoil or a project;
    /// several airfoils wait in the load window together, projects open in a
    /// tab each.
    pub fn on_open(&mut self) {
        if self.refused(Command::Open) {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(paths) = self
            .picker(Picker::Open, i18n::s("actions-dialog-open"))
            .add_filter(i18n::s("actions-filter-airfoils-and-projects"), &OPENABLE)
            .add_filter(i18n::s("actions-filter-airfoil-data"), &["dat"])
            .add_filter(i18n::s("actions-filter-spline-project"), &project::EXTENSIONS)
            .pick_files()
        {
            if let Some(first) = paths.first() {
                self.picked(Picker::Open, first);
            }
            self.open_airfoil_paths(&paths);
        }
        #[cfg(target_arch = "wasm32")]
        crate::web::pick_files(i18n::s("actions-dialog-open"), i18n::s("actions-filter-airfoils-and-projects"), &OPENABLE, true);
    }

    /// File > Open folder of airfoils: every airfoil file of a folder (not
    /// its subfolders), sorted by name. In the browser where it can open
    /// folders (Chrome, Edge); the folder arrives later.
    pub fn on_open_folder(&mut self) {
        if self.refused(Command::OpenFolder) {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(folder) = self.picker(Picker::OpenFolder, i18n::s("actions-dialog-open-folder")).pick_folder() {
            self.picked(Picker::OpenFolder, &folder);
            self.open_airfoil_paths(&[folder]);
        }
        #[cfg(target_arch = "wasm32")]
        crate::web::pick_airfoil_folder();
    }

    /// Opens airfoil files and folders chosen or dropped together
    /// ([`Self::open_together`]): the files, sorted by name, then those of
    /// each folder (sorted by name, not its subfolders).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn open_airfoil_paths(&mut self, paths: &[PathBuf]) {
        let (folders, mut files): (Vec<&PathBuf>, Vec<&PathBuf>) = paths.iter().partition(|p| p.is_dir());
        files.sort_by_key(|p| file_name(p));
        let mut listed: Vec<ToRead> = files.into_iter().map(|p| ToRead::Path(p.clone())).collect();
        for folder in &folders {
            match spline_airfoil_designer::naming::airfoil_files(folder) {
                Ok(names) => listed.extend(names.into_iter().map(|n| ToRead::Path(folder.join(n)))),
                Err(e) => {
                    let source = file_name(folder);
                    listed.push(ToRead::Unread(Unread { reason: folder_unread(&source, &e.0), source }));
                }
            }
        }
        let folders: Vec<String> = folders.into_iter().map(|p| file_name(p)).collect();
        self.open_together(listed, &folders);
    }

    /// Opens files the browser read together (chosen in its picker, of a
    /// folder, dropped, a recent file): as [`Self::open_together`].
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn open_read_files(&mut self, files: Vec<ReadFile>, folders: &[String]) {
        self.open_together(files.into_iter().map(ToRead::Read).collect(), folders);
    }

    /// Opens files chosen, dropped or read together: the projects among
    /// them, and nothing else then; else the airfoil files wait in the load window, as one
    /// does alone. A file of another type is listed as one that could not
    /// be read; files of other types alone, or with folders that hold no
    /// airfoils, open nothing. `folders`: the folders among what was chosen,
    /// which say so when they hold none.
    fn open_together(&mut self, files: Vec<ToRead>, folders: &[String]) {
        if self.refused_while_fitting("open") {
            return;
        }
        let (projects, mut files): (Vec<ToRead>, Vec<ToRead>) = files.into_iter().partition(ToRead::is_project);
        if !projects.is_empty() {
            self.open_in_turn(projects.into_iter().filter_map(ToRead::project).collect());
            return;
        }
        if let Some(first) = files.first().filter(|_| files.iter().all(ToRead::other_type)) {
            return self.fail(cannot_open_type(&extension(Path::new(&first.name()))));
        }
        match (files.len(), folders) {
            // Nothing chosen says nothing; folders without airfoils say so.
            (0, []) => {}
            (0, [folder]) => self.fail(no_airfoils_in(folder)),
            (0, _) => self.fail(no_airfoils_in_folders(folders.len())),
            (1, _) => self.offer_file(files.remove(0)),
            _ => self.begin_reading(files),
        }
    }

    /// Reads one airfoil file and offers it in the load window, or says why
    /// it could not be read.
    fn offer_file(&mut self, file: ToRead) {
        match file.read(self.load_align()) {
            Ok(report) => self.offer(report),
            Err(unread) => self.fail(unread.reason),
        }
    }

    /// Begins work on files with its first slice of time. Work of which that
    /// did a tenth or more takes under a second: what is left is done now,
    /// but no faster than the file takes it (a save the browser has to
    /// catch up with). The work, done, for what follows; none where it goes
    /// on in the dialog that shows how far it is.
    fn begin_work<W: FileWork + 'static>(&mut self, mut work: W) -> Option<W> {
        if work.go_on(self.file_slice) && (work.progress() < AT_ONCE || work.go_on(Duration::MAX)) {
            self.show_progress(work.status());
            self.dialog = Some(Dialog::Working(Box::new(work)));
            return None;
        }
        Some(work)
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
        if let Some(reading) = self.begin_work(ReadingAirfoils { batch, names, align }) {
            self.finish_reading(reading);
        }
    }

    /// The load window for the files read (what is left of them is read now).
    /// A file whose reading failed with a panic is listed as not read, with
    /// what the panic says.
    fn finish_reading(&mut self, reading: ReadingAirfoils) {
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
    /// aligned, 2 of them corrected. 1 could not be read."; the message log
    /// names each one corrected, and says why of each not read.
    pub fn load_many(&mut self, files: Vec<std::result::Result<ReadReport, Unread>>, align: bool) {
        // The log keeps the latest messages: the errors after the rest.
        let (mut corrected, mut failed) = (Vec::new(), Vec::new());
        let (mut outlines, mut paths) = (Vec::new(), Vec::new());
        for file in files {
            let mut r = match file {
                Ok(r) => r,
                Err(unread) => {
                    failed.push(unread.reason);
                    continue;
                }
            };
            r.align = align;
            let (coords, precision) = r.take_loads();
            let outline = Outline { coordinates: coords, filename: std::mem::take(&mut r.filename), name: std::mem::take(&mut r.name), precision };
            match outline.cut(1) {
                Ok(_) => {
                    if r.accept.contains(&true) {
                        let points = tf("actions-points", &[("points", count(outline.coordinates.len()))]);
                        corrected.push(airfoil_status(r.loading(), outline.display_name(), &points));
                    }
                    outlines.push(outline);
                    paths.push(std::mem::take(&mut r.path));
                }
                Err(e) => failed.push(cannot_cut(&outline, &e.0)),
            }
        }
        for text in &corrected {
            self.messages.add(text, crate::messages::Kind::Ordinary);
        }
        let unread = failed.len();
        for reason in failed {
            self.log_error(reason);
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
            self.show_latest(key);
        }
        let mut status = tf("actions-loaded-airfoils", &[("count", count(loaded)), ("placed", if align { "aligned" } else { "none" }.into())]);
        if !corrected.is_empty() {
            status = tf("actions-loaded-corrected", &[("status", status.into()), ("count", count(loaded)), ("corrected", count(corrected.len()))]);
        }
        if unread > 0 {
            let status = tf("actions-loaded-some-unread", &[("status", status.into()), ("count", count(unread))]);
            self.fail_after_logged(status);
        } else {
            self.set_status(status);
        }
    }

    /// Opens an airfoil or project file: a recent file. One that
    /// is no airfoil by its name is opened as a project, by its content, as
    /// Open project opened it: a recent project may have any name.
    pub fn open_path(&mut self, path: &Path) {
        if self.refused_while_fitting("open") {
            return;
        }
        // The browser reopens a file it was allowed to keep; it answers later.
        #[cfg(target_arch = "wasm32")]
        crate::web::reopen(&path.to_string_lossy());
        #[cfg(not(target_arch = "wasm32"))]
        {
            if extension(path) != ".dat" {
                self.open_project(path);
            } else if let Some(gone) = self.not_found(path) {
                self.fail(gone);
            } else {
                self.offer_file(ToRead::Path(path.to_path_buf()));
            }
        }
    }

    /// What the status line says of the file `path` where it is not there:
    /// it is no recent file any more.
    #[cfg(not(target_arch = "wasm32"))]
    fn not_found(&mut self, path: &Path) -> Option<String> {
        if path.is_file() {
            return None;
        }
        self.store.remove_recent(&path.to_string_lossy());
        Some(tf("actions-not-found", &[("path", path.display().to_string().into())]))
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
    /// data where `how` says so (a file's `path` goes to the recent files);
    /// false when the coordinates are no airfoil.
    pub fn set_airfoil(&mut self, outline: Outline, path: &str, how: Loading) -> bool {
        // Asked before anything changes, so a failure leaves the window as
        // it was. An outline that makes an airfoil in one section is added
        // though the settings cannot cut it: the fit says why it cannot,
        // and the settings can change until then.
        if let Err(e) = outline.cut(1) {
            self.fail(cannot_cut(&outline, &e.0));
            return false;
        }
        let key = self.add_outlines(vec![outline], &[path.to_string()])[0];
        if !path.is_empty() {
            self.store.add_recent(Path::new(path));
        }
        if how.aligned {
            self.align_loaded(&[key]);
        }
        self.show_latest(key);
        if let Some(a) = self.airfoil() {
            let status = airfoil_status(how, a.outline.display_name(), &points_words(a));
            self.set_status(status);
        }
        true
    }

    /// Adds outlines that make an airfoil, at least in one section, to the
    /// project, or finds those it holds already, looked up at once; their
    /// keys. The path of each one's file (empty for none) is kept as its
    /// source, and its folder opens in the log, so its first fit shows
    /// there.
    fn add_outlines(&mut self, outlines: Vec<Outline>, paths: &[String]) -> Vec<AirfoilKey> {
        if outlines.is_empty() {
            return Vec::new();
        }
        let project = self.projects.file.get_or_insert_with(ProjectFile::default);
        let airfoils = project.airfoils.len();
        let keys = project.add_airfoils(outlines);
        // An airfoil new to the project is a change to it, to be saved.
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
        if self.refused_while_fitting("airfoil") {
            return;
        }
        self.show_latest(key);
    }

    /// Shows an airfoil of the project, with its latest run where it has one.
    fn show_latest(&mut self, key: AirfoilKey) {
        if self.show_airfoil(key) {
            if let Some(run) = self.projects.last_run_of(key).cloned() {
                self.show_run(&run);
            }
        }
    }

    /// The file the airfoil the window is about was read from, else the
    /// project's.
    pub fn airfoil_source(&self) -> String {
        let read = self.plotted().and_then(|key| self.projects.sources.get(&key)).cloned();
        read.or_else(|| self.projects.path.as_ref().map(|p| p.to_string_lossy().into_owned())).unwrap_or_default()
    }

    /// File > New project: an empty project, in a tab of its own.
    pub fn on_new_project(&mut self) {
        if self.refused(Command::NewProject) {
            return;
        }
        self.begin_project();
        self.set_status(i18n::s("actions-new-project"));
    }

    /// File > Close project: the one shown.
    pub fn on_close_project(&mut self) {
        if !self.refused(Command::CloseProject) {
            self.close_project(self.projects.id);
        }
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
        let question = tf("actions-remove-airfoil-question", &[("name", name.as_str().into()), ("count", count(k))]);
        self.ask_to_delete(
            i18n::t("actions-remove-airfoil-title"),
            format!("{question} {}", restore_hint()),
            Reply::naming(&name, "actions-remove-named", "actions-remove-airfoil"),
            Some(Reply::new(tf("actions-delete-runs-button", &[("count", count(k))]))),
            Choice::Accept,
            |app, choice| match choice {
                Choice::Other => app.delete_runs_of_current_airfoil(),
                _ => app.remove_current_airfoil(),
            },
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
        if let Some(auto) = self.auto_tolerance() {
            self.set_auto_tolerance(auto);
        }
    }

    /// The tolerance Auto gives the airfoil on screen, and where it came
    /// from.
    pub(crate) fn auto_tolerance(&self) -> Option<(f64, ToleranceSource)> {
        let stored = self.stored_outline().map(|o| (&o.coordinates, o.precision));
        let (points, precision) = stored.or_else(|| self.airfoil().map(|a| (&a.outline.coordinates, a.outline.precision)))?;
        Some(auto_tolerance_of(points, precision))
    }

    /// Takes the tolerance Auto gives an airfoil ([`auto_tolerance_of`]).
    pub(crate) fn set_auto_tolerance(&mut self, (tolerance, source): (f64, ToleranceSource)) {
        self.settings.tolerance = tolerance;
        self.tolerance_source = Some(source);
    }

    /// Edit > Paste airfoil: files and folders on the clipboard, as a drop
    /// of them opens, else its text ([`App::paste_text`]). In the browser
    /// the text alone.
    pub fn on_paste(&mut self) {
        if self.refused(Command::Paste) {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        match crate::parent::clipboard() {
            Ok((files, text)) if files.is_empty() => self.paste_text(&text),
            Ok((files, _)) => self.open_airfoil_paths(&files),
            Err(why) => self.fail(tf("actions-clipboard-unread", &[("reason", clause(&why).into())])),
        }
        // The browser answers later (crate::web::Incoming::Text or Failed).
        #[cfg(target_arch = "wasm32")]
        crate::web::read_clipboard();
    }

    /// Puts `text` on the clipboard, and the status says `said`; false,
    /// and it says why, where the clipboard did not take it.
    pub(crate) fn copied(&mut self, ctx: &eframe::egui::Context, text: String, said: impl Into<String>) -> bool {
        let copied = crate::parent::copy_text(ctx, text);
        match &copied {
            Ok(()) => self.set_status(said),
            Err(why) => self.fail(tf("actions-copy-failed", &[("reason", clause(why).into())])),
        }
        copied.is_ok()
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
                self.offer(ReadReport::placed_in(parsed, i18n::s("actions-pasted-source"), "", &name, "", Origin::Pasted, self.load_align()));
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
    /// Create). A point that rounds to the one before it is left out.
    pub fn new_naca_airfoil(&mut self, code: &str, per_side: usize, closed: bool) {
        if self.refused(Command::NewNaca) {
            return;
        }
        let mut points = match Naca4::new(code, closed) {
            Ok(naca) => naca.rounded(per_side, 6),
            Err(e) => return self.fail(tf("actions-cannot-create-naca", &[("reason", i18n::clause(&spline_airfoil_designer::said::library(&e)).into())])),
        };
        points.dedup();
        let outline = Outline { coordinates: points, filename: format!("naca{code}"), name: format!("NACA {code}"), precision: 6 };
        self.set_airfoil(outline, "", Loading::plain(Origin::Created));
    }

    /// The native file picker `picker`, titled `title`, where it starts
    /// ([`Self::picker_folder`]).
    #[cfg(not(target_arch = "wasm32"))]
    fn picker(&self, picker: Picker, title: &str) -> rfd::FileDialog {
        self.file_dialog().set_title(title).set_directory(self.picker_folder(picker))
    }

    /// The folder `picker` starts in: the one it was last used in; else
    /// that of the file the airfoil was read from, or of the project's (of
    /// the project's first where it picks a project); else the home folder.
    /// A folder that is gone is passed over.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn picker_folder(&self, picker: Picker) -> PathBuf {
        let last = PathBuf::from(self.store.string(&format!("folder/{picker:?}"), ""));
        let mut files = [PathBuf::from(self.airfoil_source()), self.projects.path.clone().unwrap_or_default()];
        if matches!(picker, Picker::OpenProject | Picker::SaveProject) {
            files.reverse();
        }
        let near = files.iter().filter_map(|f| f.parent()).map(Path::to_path_buf);
        std::iter::once(last).chain(near).find(|f| f.is_dir()).unwrap_or_else(crate::parent::home)
    }

    /// Keeps the folder of `path`, chosen in `picker` (itself where it is a
    /// folder), as the one the picker starts in next.
    #[cfg(not(target_arch = "wasm32"))]
    fn picked(&mut self, picker: Picker, path: &Path) {
        let folder = if path.is_dir() { path } else { path.parent().unwrap_or(path) };
        self.store.set_string(&format!("folder/{picker:?}"), &folder.to_string_lossy());
    }

    /// Asks where to save, then does `then` with the file chosen. The
    /// pickers of Windows and macOS add the extension to a name typed
    /// without it and ask before a file is replaced; those of Linux give
    /// the name as it was typed. So one without an extension of its kind
    /// gets it here, and the question comes where that names a file that is
    /// there already.
    #[cfg(not(target_arch = "wasm32"))]
    fn ask_where(&mut self, ask: SaveAs<'_>, then: impl FnOnce(&mut App, PathBuf) + 'static) {
        let SaveAs { picker, title, default, filter, also, words } = ask;
        #[cfg(test)]
        let answer = SAVE_INTO.with(|f| f.borrow().clone());
        #[cfg(not(test))]
        let answer: Option<PathBuf> = None;
        let chosen = match answer {
            Some(folder) if folder.is_dir() => Some(folder.join(default)),
            Some(typed) => Some(typed),
            None => self.picker(picker, title).set_file_name(default).add_filter(filter.0, filter.1).save_file(),
        };
        let Some(chosen) = chosen else { return self.file_written(words, Written::Cancelled) };
        self.picked(picker, &chosen);
        let path = with_extension(&chosen, filter.1, also);
        if path == chosen || !path.exists() {
            return then(self, path);
        }
        let name = file_name(&path);
        self.dialog = Some(Dialog::Confirm(Confirm {
            default: Choice::Cancel,
            cancelled: words.cancelled().into(),
            ..Confirm::new(
                title.into(),
                tf("actions-file-exists", &[("name", name.as_str().into())]),
                Reply::naming(&name, "actions-replace-named", "actions-replace-file").destructive(),
                move |app, _| then(app, path),
            )
        }));
    }

    /// Asks where to save (a browser that cannot ask downloads the file
    /// under its proposed name), writes the text `make` returns for that
    /// file and says how it went ([`Self::file_written`]).
    fn save_text_as(&mut self, ask: SaveAs<'_>, make: impl FnOnce(&Path) -> Result<String> + 'static) {
        let words = ask.words;
        #[cfg(not(target_arch = "wasm32"))]
        self.ask_where(ask, move |app, path| {
            let written = match make(&path).and_then(|text| project::write_whole(&path, text.as_bytes(), true)) {
                Ok(()) => Written::To(path.display().to_string()),
                Err(e) => Written::Failed { name: file_name(&path), why: e.0 },
            };
            app.file_written(words, written);
        });
        #[cfg(target_arch = "wasm32")]
        {
            // Chrome and Edge ask where (the answer arrives later); others download.
            let name = ask.default;
            let written = match make(Path::new(&name)) {
                Ok(text) => crate::web::save_text(words, &name, ask.filter.0, ask.filter.1, &text),
                Err(e) => Some(Written::Failed { name, why: e.0 }),
            };
            if let Some(written) = written {
                self.file_written(words, written);
            }
        }
    }

    /// Says how the writing of a file went, in the words of the action that
    /// wrote it: "Exported C:\wing.step", "Save cancelled".
    pub(crate) fn file_written(&mut self, words: Words, written: Written) {
        let export = words == Words::Export;
        match written {
            Written::To(path) => self.set_status(tf(if export { "actions-exported" } else { "actions-saved" }, &[("path", path.into())])),
            Written::Downloaded(name) => self.set_status(tf(if export { "actions-exported" } else { "actions-downloaded" }, &[("path", name.into())])),
            Written::Cancelled => self.set_status(words.cancelled()),
            Written::Failed { name, why } => {
                let id = if export { "actions-could-not-export" } else { "actions-could-not-save" };
                self.fail(tf(id, &[("name", name.into()), ("reason", clause(&why).into())]));
            }
        }
    }

    /// The fit File's exports write, its airfoil and the run it is of: in
    /// Fitting the fit on screen, of no run where the project does not hold
    /// it; in Mixing the mix as the project stores it, or of a draft would
    /// ([`App::mix_export`]). Why not, where there is none.
    fn exported(&mut self) -> std::result::Result<(FitResult, AirfoilData, Option<Run>), String> {
        match self.mode {
            crate::mixing::Mode::Mixing => self.mix_export().map(|(run, airfoil)| (run.shown_result().into_owned(), airfoil, Some(run))),
            crate::mixing::Mode::Fitting => match (self.fit().cloned(), self.airfoil().cloned()) {
                (Some(fit), Some(airfoil)) => Ok((fit, airfoil, self.shown().cloned())),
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
            Ok((_, airfoil, _)) => airfoil,
            Err(why) => return self.set_status(why),
        };
        let default = 20.max(airfoil.outline.coordinates.len().div_ceil(2));
        self.dialog = Some(Dialog::points_per_side(default));
    }

    pub fn save_airfoil(&mut self, per_side: usize) {
        let Ok((fit, airfoil, run)) = self.exported() else { return };
        let made = if run.as_ref().is_some_and(Run::is_mix) { "mix" } else { "fitted" };
        let default = format!("{}_{made}.dat", file_stem(airfoil.outline.file_base(), "airfoil"));
        let title = title_line(&airfoil.outline.name, &airfoil.outline.filename, run.as_ref());
        let ask = SaveAs {
            picker: Picker::SaveAirfoil,
            title: i18n::s("actions-dialog-save-airfoil"),
            default,
            filter: (i18n::s("actions-filter-airfoil-data"), &["dat"]),
            also: &[],
            words: Words::Save,
        };
        self.save_text_as(ask, move |_| fitted_airfoil_text(&fit, &airfoil, &title, per_side));
    }

    /// File > Save spline: of the fit on screen, in Mixing of the mix.
    pub fn on_save_spline(&mut self) {
        if self.refused(Command::SaveSpline) {
            return;
        }
        let (fit, airfoil, run) = match self.exported() {
            Ok(exported) => exported,
            Err(why) => return self.set_status(why),
        };
        let stem = file_stem(airfoil.outline.file_base(), "airfoil");
        let default = match &run {
            Some(run) => run_output_name(&stem, run),
            None => match (self.settings.spline_config(), self.settings.optimization_config()) {
                (Ok(config), Ok(options)) => output_name(&stem, &config, &options, false, LoadFrame::default()),
                _ => format!("{stem}.deg{}.spline.dat", fit.degree),
            },
        };
        // A label a junction of the curve: of a run, the continuity its
        // curve has; of a fit the project does not
        // hold, what the settings give the airfoil on screen. None where
        // they do not count the curve's junctions.
        let continuity = match &run {
            Some(run) => run.curve_continuity(),
            None => match (self.settings.spline_config(), self.settings.optimization_config()) {
                (Ok(config), Ok(options)) => Some(self.junction_labels(&config, &options)),
                _ => None,
            },
        }
        .filter(|labels| labels.len() + 1 == fit.section_control_points.len());
        let name = title_line(&airfoil.outline.name, airfoil.outline.file_base(), run.as_ref());
        let ask = SaveAs {
            picker: Picker::SaveSpline,
            title: i18n::s("actions-dialog-save-spline"),
            default,
            filter: (i18n::s("actions-filter-spline-data"), &["spline.dat", "dat"]),
            also: &[],
            words: Words::Save,
        };
        self.save_text_as(ask, move |_| spline_text(&fit, name, continuity));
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
        #[cfg(not(target_arch = "wasm32"))]
        {
            match self.picker(Picker::SaveSplines, i18n::s("actions-dialog-save-splines")).pick_folder() {
                Some(folder) => {
                    self.picked(Picker::SaveSplines, &folder);
                    self.save_splines_to(plan, folder);
                }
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
            let Some(run) = self.run_of_row(row) else { continue };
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
    /// whatever their case). A folder that cannot be listed to its end is
    /// asked for each name; a file it does not tell of counts as there.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn save_splines_to(&mut self, plan: SplinePlan, folder: PathBuf) {
        let listed: std::io::Result<Vec<String>> = std::fs::read_dir(&folder).and_then(|entries| entries.map(|e| Ok(e?.file_name().to_string_lossy().into_owned())).collect());
        let exists = |n: &str| folder.join(n).try_exists().unwrap_or(true);
        let there = match &listed {
            Ok(listed) => {
                let exact: std::collections::HashSet<&str> = listed.iter().map(String::as_str).collect();
                let lower: std::collections::HashSet<String> = listed.iter().map(|n| n.to_lowercase()).collect();
                plan.names().map(|n| exact.contains(n) || (lower.contains(&n.to_lowercase()) && exists(n))).collect()
            }
            Err(_) => plan.names().map(exists).collect(),
        };
        let folder = SplineFolder { shown: folder.display().to_string(), path: folder };
        self.ask_and_save_splines(plan, folder, there);
    }

    /// Writes the planned splines into `folder`; where some are there
    /// already (`there`, one per file) it asks once first: Replace them,
    /// Skip existing (the default) or Cancel. Where all are there, skipping
    /// would save nothing: Replace or Cancel (the default).
    pub(crate) fn ask_and_save_splines(&mut self, plan: SplinePlan, folder: SplineFolder, there: Vec<bool>) {
        let k = there.iter().filter(|&&t| t).count();
        if k == 0 {
            return self.write_splines(plan, folder, &there, true);
        }
        let n = plan.files.len();
        let first = plan.files.iter().zip(&there).find(|(_, &t)| t).map(|(f, _)| f.name.clone()).unwrap_or_default();
        let message = splines_there(&first, k, n, &folder.shown);
        let accept = match k {
            1 => Reply::naming(&first, "actions-replace-named", "actions-replace-file"),
            _ => Reply::new(tf("actions-replace-files", &[("count", count(k))])),
        };
        let some_new = k < n;
        self.dialog = Some(Dialog::Confirm(Confirm {
            other: some_new.then(|| Reply::new(i18n::t("actions-skip-existing"))),
            default: if some_new { Choice::Other } else { Choice::Cancel },
            cancelled: i18n::t("actions-save-cancelled"),
            ..Confirm::new(i18n::t("actions-save-splines-title"), message, accept.destructive(), move |app, choice| {
                app.write_splines(plan, folder, &there, choice == Choice::Accept);
            })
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
        if let Some(saving) = self.begin_work(SavingSplines { batch, names, folder, skipped }) {
            self.finish_saving_splines(saving);
        }
    }

    /// Writes what is left of the splines being saved and says what was
    /// saved (the browser writes them now, and says so later).
    fn finish_saving_splines(&mut self, saving: SavingSplines) {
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
    fn cancel_saving_splines(&mut self, saving: SavingSplines) {
        let SavingSplines { batch, folder, skipped, .. } = saving;
        let count = batch.len();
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

    /// Says what was saved: "Saved 12 splines to C:\splines. Skipped 3
    /// already there. Cancelled, 40 not saved. 1 failed:
    /// naca0012.deg5.spline.dat: access is denied.", each failure in the
    /// message log.
    pub(crate) fn splines_saved(&mut self, folder: &str, saved: usize, skipped: usize, failed: Vec<(String, String)>, cancelled: usize) {
        // Each further part a sentence of its own after the first.
        let mut said = tf("actions-splines-saved", &[("count", count(saved)), ("folder", folder.into())]);
        if skipped > 0 {
            said = followed_by(&said, &tf("actions-splines-skipped", &[("count", count(skipped))]));
        }
        if cancelled > 0 {
            said = followed_by(&said, &tf("actions-splines-cancelled", &[("count", count(cancelled))]));
        }
        let Some((name, why)) = failed.first() else {
            return self.set_status(said);
        };
        said = followed_by(&said, &tf("actions-splines-failed", &[("count", count(failed.len())), ("name", name.as_str().into()), ("reason", clause(why).into())]));
        for (name, why) in &failed {
            self.log_error(tf("actions-could-not-save", &[("name", name.as_str().into()), ("reason", clause(why).into())]));
        }
        self.fail_after_logged(said);
    }

    /// File > Export CAD (in Mixing: of the mix).
    pub fn on_export_cad(&mut self) {
        // While a fit runs the fit kept is the one before it, no longer the
        // one on screen.
        if self.refused(Command::ExportCad) {
            return;
        }
        match self.exported() {
            Ok((_, airfoil, _)) => self.dialog = Some(Dialog::cad(&self.store, airfoil.outline.chord_frame().length)),
            Err(why) => self.set_status(why),
        }
    }

    pub fn export_cad(&mut self, choice: CadChoice) {
        let Ok((fit, airfoil, run)) = self.exported() else { return };
        self.store.set_many(|store| {
            store.set_int("cad_format", choice.format as i64);
            store.set_string("cad_units", choice.units);
            store.set_float("cad_scale", choice.scale);
            store.set_bool("cad_merge", choice.merge);
            store.set_bool("cad_close_te", choice.close_te);
        });
        let (_, label, suffix) = crate::dialogs::CAD_FORMATS[choice.format];
        let made = if run.as_ref().is_some_and(Run::is_mix) { "_mix" } else { "" };
        let default = format!("{}{made}{suffix}", file_stem(airfoil.outline.file_base(), "airfoil"));
        let ask = SaveAs {
            picker: Picker::ExportCad,
            title: i18n::s("actions-dialog-export-cad"),
            default,
            filter: (label, &[suffix.trim_start_matches('.')]),
            also: &[["stp"], ["iges"], ["dxf"]][choice.format],
            words: Words::Export,
        };
        self.save_text_as(ask, move |path| cad_text(&fit, &airfoil, &choice, path));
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
            (Some(path), _) => stem(path),
            (None, [only]) => only.outline.file_base().to_string(),
            (None, _) => String::new(),
        };
        let default = format!("{}_runs.parquet", file_stem(&base, "project"));
        let ask = SaveAs {
            picker: Picker::ExportRuns,
            title: i18n::s("actions-dialog-export-runs"),
            default,
            filter: ("Parquet", &["parquet"]),
            also: &[],
            words: Words::Export,
        };
        self.ask_where(ask, |app, path| app.export_runs(&path));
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
        // Where the column stands beside the profile the sheet keeps its
        // tab, so narrowing the window later shows the profile.
        if self.regions.column_fits {
            self.unfold_sheet();
            self.set_report_tab(0);
        } else {
            self.set_sheet_tab(crate::sheet::TAB_REPORT);
        }
    }

    // -----------------------------------------------------------------
    // Projects

    /// Whether something would be lost with the project: changes of it not
    /// saved, or a name typed for a stored mix that is not taken yet, or a
    /// handle of its chart held.
    pub fn has_unsaved(&self) -> bool {
        self.projects.file.is_some() && (self.projects.modified || (self.mix.entry.is_some() && (self.mix.name_pending() || self.mix.dragging)))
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
        self.fitting() || self.has_unsaved() || self.unsaved_aside() || !self.saved_later.is_empty()
    }

    /// True when nothing unsaved is lost (or the user already said so).
    /// Otherwise asks, in the app's own dialog: Save (then goes on if it
    /// saved), Don't save (goes on) or Cancel (status `cancelled`); going
    /// on calls `retry`, which repeats the action that asked, and so asks
    /// again about a change made while the project was saved. The changes
    /// are runs, or airfoils added or removed: the question names neither.
    /// Without changes it asks while the browser has yet to answer a save of
    /// the project ([`Self::ask_to_wait_for_save`]).
    pub fn confirm_discard(&mut self, cancelled: &str, retry: impl FnOnce(&mut App) + 'static) -> bool {
        if std::mem::take(&mut self.discard_confirmed) {
            return true;
        }
        if !self.has_unsaved() {
            return self.saving_later().is_none() || self.ask_to_wait_for_save(cancelled, retry);
        }
        let (message, accept) = match self.projects.path.as_deref().map(file_name) {
            Some(name) => (tf("actions-save-changes-to", &[("name", name.as_str().into())]), Reply::naming(&name, "actions-save-named", "actions-save-project")),
            // A project without a file: the button says "Save the project".
            None => (
                i18n::t("actions-save-changes-unnamed"),
                Reply { noun: Some(i18n::t("actions-save-project")), ..Reply::new(i18n::t("actions-save-the-project")) },
            ),
        };
        self.dialog = Some(Dialog::Confirm(Confirm {
            other: Some(Reply::new(i18n::t("actions-dont-save")).destructive()),
            cancelled: cancelled.into(),
            ..Confirm::new(i18n::t("actions-unsaved-changes"), message, accept, move |app, choice| match choice {
                Choice::Other => {
                    app.discard_confirmed = true;
                    retry(app);
                    app.discard_confirmed = false;
                }
                // It goes on once the file is written, which may be behind
                // the saving's bar, after the question before converting an
                // older file, or when the browser has written it; not
                // saved, it does not.
                _ => app.save_project_then(Some(Box::new(retry))),
            })
        }));
        false
    }

    /// The last save of the open project that the browser has yet to answer.
    fn saving_later(&mut self) -> Option<&mut SavedLater> {
        let project = self.projects.id;
        self.saved_later.iter_mut().rev().find(|l| l.project == project)
    }

    /// Asks whether an action that closes the project waits for the save the
    /// browser has yet to answer: a file the save picker chose is empty until
    /// then, and it may be the project's own. Wait goes on by `retry` once
    /// the project is saved (at once where the browser answered while the
    /// question stood), Don't wait at once. Always false: it has asked.
    fn ask_to_wait_for_save(&mut self, cancelled: &str, retry: impl FnOnce(&mut App) + 'static) -> bool {
        self.dialog = Some(Dialog::Confirm(Confirm {
            other: Some(Reply::new(i18n::t("actions-dont-wait")).destructive()),
            cancelled: cancelled.into(),
            ..Confirm::new(i18n::t("actions-save-unfinished"), i18n::t("actions-wait-question"), Reply::new(i18n::t("actions-wait")), move |app, choice| {
                if choice == Choice::Other {
                    app.discard_confirmed = true;
                    retry(app);
                    app.discard_confirmed = false;
                } else if let Some(later) = app.saving_later() {
                    later.then = Some(Box::new(retry));
                    app.set_status(i18n::s("actions-waiting-for-save"));
                } else {
                    retry(app);
                }
            })
        }));
        false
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
        if !accepted && !self.confirm_leaving(i18n::s("actions-close-cancelled"), vec![], Self::close_if_confirmed) {
            return false;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.exporting.is_some() {
            self.close_accepted = Some(self.left_behind());
            self.close_after_export = true;
            self.set_status(closing_after_export());
            return false;
        }
        self.leave_fit();
        true
    }

    /// The question of a close answered: the window closes once nothing is
    /// left to ask about.
    fn close_if_confirmed(&mut self, given_up: Vec<Left>) {
        if self.confirm_leaving(i18n::s("actions-close-cancelled"), given_up, Self::close_if_confirmed) {
            self.close_now = true;
        }
    }

    /// Lets go of the running fit, or of the one about to start, as the
    /// window closes: it stops, and its end adds nothing to the project
    /// that is being left.
    pub(crate) fn leave_fit(&mut self) {
        if let Some(r) = self.running.take() {
            r.cancel();
        }
        self.preparing = None;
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
        self.leave_fit();
        ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
    }

    /// An empty project in place of the open one, of which nothing is
    /// left: its airfoil and curve in the plots, its mix, the plan of a
    /// sweep that was cancelled, the measuring of its runs, its open rows.
    pub fn reset_project(&mut self) {
        self.clear_airfoil();
        self.projects = crate::explorer::Projects::new();
        self.projects.touch();
        self.forget_mix();
        self.measuring = None;
        self.kept_sweep = None;
        self.explorer.forget_open_rows();
        self.runs_redrawn();
    }

    /// Ctrl+Shift+O: projects only (File > Open takes either kind).
    pub fn on_open_project(&mut self) {
        if self.refused(Command::OpenProject) {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(paths) = self
            .picker(Picker::OpenProject, i18n::s("actions-dialog-open-project"))
            .add_filter(i18n::s("actions-filter-spline-project"), &project::EXTENSIONS)
            .add_filter(i18n::s("actions-filter-all-files"), &["*"])
            .pick_files()
        {
            if let Some(first) = paths.first() {
                self.picked(Picker::OpenProject, first);
            }
            self.open_in_turn(paths.into_iter().map(ProjectSource::Path).collect());
        }
        #[cfg(target_arch = "wasm32")]
        crate::web::pick_files(i18n::s("actions-dialog-open-project"), i18n::s("actions-filter-spline-project"), &project::EXTENSIONS, true);
    }

    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub fn open_project(&mut self, path: &Path) -> bool {
        self.open_in_turn(vec![ProjectSource::Path(path.to_path_buf())])
    }

    /// Reads the projects one after the other and opens each in its tab: at
    /// once when one is read within a second, else in a dialog that shows
    /// how far the reading is and can cancel it with those after it. Those
    /// that cannot be opened keep none of the others from it, and are said
    /// at the end. False where one is not open or being read.
    fn open_in_turn(&mut self, projects: Vec<ProjectSource>) -> bool {
        !self.refused_while_fitting("open") && self.open_next(Queue { rest: projects.into_iter(), failed: Vec::new() })
    }

    fn open_next(&mut self, mut queue: Queue) -> bool {
        while let Some(source) = queue.rest.next() {
            match self.read_project(source) {
                Ok(None) => {}
                Ok(Some((opened, path, recent, seen))) => {
                    return match self.begin_work(Opening { opened, path, recent, seen, queue }) {
                        Some(opening) => self.finish_opening(opening),
                        None => true,
                    };
                }
                Err(reason) => queue.failed.push(reason),
            }
        }
        // The message log lists them all, the status line says the last.
        let Some(last) = queue.failed.pop() else { return true };
        for reason in queue.failed {
            self.log_error(reason);
        }
        self.fail(last);
        false
    }

    /// Begins to read a project: its reader, its path, whether it is one for
    /// the recent files, and the file as it was. None where its file is open
    /// already: its tab shows, and it is read anew only where something else
    /// wrote it since and nothing is lost. An error, in the status line's
    /// words, where it cannot be read.
    #[allow(clippy::type_complexity)]
    fn read_project(&mut self, source: ProjectSource) -> std::result::Result<Option<(Opened, PathBuf, bool, Option<project::FileMark>)>, String> {
        let file = match &source {
            ProjectSource::Path(path) => Some(path.clone()),
            ProjectSource::Bytes { path, .. } => path.clone().map(PathBuf::from),
        };
        if let Some(id) = file.as_ref().and_then(|path| self.project_of_file(path)) {
            self.show_project(id);
            let path = self.projects.path.clone().unwrap_or_default();
            if self.has_unsaved() || !self.changed_elsewhere(&path) {
                self.store.add_recent(&path);
                self.set_status(tf("actions-already-open", &[("name", file_name(&path).into())]));
                return Ok(None);
            }
        }
        let (bytes, path, recent, seen) = match source {
            // Its mark before its bytes: a file written between the two
            // reads as changed when it is saved over, not as unchanged.
            #[cfg(not(target_arch = "wasm32"))]
            ProjectSource::Path(path) => {
                if let Some(gone) = self.not_found(&path) {
                    return Err(gone);
                }
                let seen = project::FileMark::of(&path);
                (std::fs::read(&path).map_err(io_error), path, true, seen)
            }
            #[cfg(target_arch = "wasm32")]
            ProjectSource::Path(path) => (std::fs::read(&path).map_err(io_error), path, true, None),
            ProjectSource::Bytes { name, bytes, path } => {
                let recent = path.is_some();
                (bytes.map_err(spline_airfoil_designer::Error::new), PathBuf::from(path.unwrap_or(name)), recent, None)
            }
        };
        // The reader of the file's format, which checks what it reads.
        match bytes.and_then(v3::open) {
            Ok(opened) => Ok(Some((opened, path, recent, seen))),
            Err(e) => Err(cannot_open(&file_name(&path), &e.0)),
        }
    }

    /// Opens the project that is read (what is left of it is read now), then
    /// those after it.
    fn finish_opening(&mut self, opening: Opening) -> bool {
        let Opening { opened, path, recent, seen, mut queue } = opening;
        match opened.finish() {
            Ok(loaded) => {
                if !self.open_loaded(loaded, path, recent, seen) {
                    return false;
                }
            }
            Err(e) => queue.failed.push(cannot_open(&file_name(&path), &e.0)),
        }
        self.open_next(queue)
    }

    /// Opens the project read in a tab of its own, in the one shown where
    /// that is empty; a project whose file it is, read anew as something
    /// else wrote it, in that one's place. Not while a fit runs: its run
    /// belongs to the project that is shown.
    fn open_loaded(&mut self, loaded: LoadedProject, path: PathBuf, recent: bool, seen: Option<project::FileMark>) -> bool {
        if self.refused_while_fitting("open") {
            return false;
        }
        match self.project_of_file(&path) {
            Some(id) if self.show_project(id) && !self.has_unsaved() => self.reset_project(),
            _ => self.begin_project(),
        }
        let path = path.as_path();
        let LoadedProject { project, warnings } = loaded;
        let (airfoil_count, run_count) = (project.airfoils.len(), project.runs.len());
        // The fitted run of the highest number: the work as it was left. A
        // mix has no settings to go on with.
        let last = project.runs.iter().rfind(|r| !r.is_mix()).map(|r| (**r).clone());
        let first_airfoil = project.airfoils.first().map(|a| a.key);
        self.projects.file = Some(project);
        self.projects.path = Some(path.to_path_buf());
        self.projects.seen = seen;
        // The browser keeps its own marks.
        #[cfg(target_arch = "wasm32")]
        crate::web::opened(&path.to_string_lossy());
        self.projects.touch();
        // What its runs lack is measured in the background.
        self.start_measuring();
        // The table's first run is selected, as by a click on it: it shows
        // in the plots, on its airfoil, and in the report column. A project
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
        // that they are there, or how many of them the log keeps, after
        // what was opened.
        let first_message = self.messages.next_number();
        for warning in &warnings {
            eprintln!("{warning}");
            self.messages.add(warning, crate::messages::Kind::Ordinary);
        }
        let (kept, all) = self.messages.kept_since(first_message, crate::messages::Kind::Ordinary);
        let args = [
            ("name", file_name(path).into()),
            ("airfoils", count(airfoil_count)),
            ("runs", count(run_count)),
            ("changes", count(warnings.len())),
            ("listed", if warnings.is_empty() { "none" } else if all { "all" } else { "last" }.into()),
            ("kept", count(kept)),
        ];
        let status = tf("actions-opened-project", &args);
        self.set_status(status);
        self.runs_redrawn();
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
        self.dialog = Some(Dialog::Confirm(Confirm {
            other: Some(Reply::new(i18n::t("actions-save-as"))),
            default: Choice::Cancel,
            cancelled: i18n::t("actions-save-cancelled"),
            ..Confirm::new(
                i18n::t("actions-save-project-title"),
                tf("actions-changed-question", &[("name", name.as_str().into())]),
                Reply::naming(&name, "actions-replace-named", "actions-replace-file").destructive(),
                move |app, choice| match choice {
                    Choice::Other => app.save_project_as_then(then),
                    _ => app.save_over(path, then, true),
                },
            )
        }));
    }

    /// Before a file of an older format is saved over: Convert saves the
    /// project to it, Save as... asks for another file (the old one stays
    /// as it is), Cancel saves nothing. Either save goes on with `then`.
    fn ask_to_convert(&mut self, path: PathBuf, then: Option<Box<dyn FnOnce(&mut App)>>) {
        let name = file_name(&path);
        self.dialog = Some(Dialog::Confirm(Confirm {
            other: Some(Reply::new(i18n::t("actions-save-as"))),
            cancelled: i18n::t("actions-save-cancelled"),
            ..Confirm::new(
                i18n::t("actions-save-project-title"),
                tf("actions-convert-question", &[("name", name.as_str().into())]),
                Reply::naming(&name, "actions-convert-named", "actions-convert-project").destructive(),
                move |app, choice| match choice {
                    Choice::Other => app.save_project_as_then(then),
                    _ => app.begin_saving(path, false, false, then),
                },
            )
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
        let Some(default) = self.save_as_proposal() else { return };
        // The browser asks where (Chrome, Edge) or downloads the file under
        // its default name.
        #[cfg(target_arch = "wasm32")]
        self.begin_saving(PathBuf::from(default), true, false, then);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let ask = SaveAs {
                picker: Picker::SaveProject,
                title: i18n::s("actions-dialog-save-project-as"),
                default,
                filter: (i18n::s("actions-filter-spline-project"), &[project::EXTENSION]),
                also: &[project::OLD_EXTENSION],
                words: Words::Save,
            };
            self.ask_where(ask, move |app, path| app.begin_saving(path, true, false, then));
        }
    }

    /// The file name Save project as proposes, always with the extension
    /// projects are saved with. A project that has a file proposes its own
    /// name (`library.asfproj` of an older version: `library.splineairfoil`);
    /// one that has none is named after its airfoil while it has one, else
    /// `project`. None without a project.
    pub(crate) fn save_as_proposal(&self) -> Option<String> {
        let file = self.projects.file.as_ref()?;
        let own = self.projects.path.as_deref().and_then(Path::file_stem).map(|stem| stem.to_string_lossy().into_owned());
        let stem = own.unwrap_or_else(|| {
            let base = match &file.airfoils[..] {
                [only] => only.outline.file_base(),
                _ => "",
            };
            file_stem(base, "project")
        });
        Some(project::project_file_name(&stem))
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
        self.settle_mix();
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
        let saving = Saving { writer: ProjectWriter::new(file, sink), path, becomes, replace, change: self.projects.change, then };
        if let Some(saving) = self.begin_work(saving) {
            self.finish_saving(saving);
        }
    }

    /// Writes what is left of the project being saved and puts the file in
    /// place, then goes on with what waited for the save.
    fn finish_saving(&mut self, saving: Saving) {
        if saving.given_up() {
            return self.set_status(i18n::s("actions-save-cancelled"));
        }
        let Saving { writer, path, becomes, replace, change, then } = saving;
        // A project the reader would refuse is not saved: the error says
        // where it is wrong ("<place>: <problem>."). Nor is one the
        // file did not take.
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
                    self.take_file(self.projects.id, &path);
                    self.store.add_recent(&path);
                }
                // The file as this window wrote it: the next save over it
                // asks only where something else wrote it since.
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.projects.seen = project::FileMark::of(&path);
                }
                self.projects.in_current_format();
                // A project that changed while it was written (a fit
                // ended) holds what the file does not.
                if self.projects.change == change {
                    self.projects.modified = false;
                }
                self.set_status(saved(&path));
                if let Some(then) = then {
                    then(self);
                }
            }
            Err(e) => self.fail(could_not_save(&path, &e.0)),
        }
    }

    /// The browser's answer to its save `number` of a project. The answer
    /// is of the project the save was of, as it was when the saving began
    /// ([`SavedLater`]), shown or not: another is not saved by it, a change
    /// made since is not in the file. What waited for the save goes on with
    /// that project shown, and asks again where it holds what the file does
    /// not; where it cannot be shown (closed since, or a fit runs), nothing
    /// goes on. Written, the file is the project's file from now on, unless
    /// a later save of it was written first. A save that left a file empty
    /// leaves the project unsaved: that file may be the one that held it.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    pub fn save_answered(&mut self, number: u64, answer: SaveAnswer) {
        let later = self.saved_later.iter().position(|l| l.number == number).map(|i| self.saved_later.remove(i));
        let (id, change, then) = later.map_or((0, 0, None), |l| (l.project, l.change, l.then));
        let goes_on = then.is_some() || matches!(answer, SaveAnswer::Changed(_));
        let shown = goes_on && self.show_project(id);
        match answer {
            SaveAnswer::Written(path) => {
                self.store.add_recent(&path);
                self.set_status(tf("actions-saved", &[("path", file_name(&path).into())]));
                let Some(project) = self.project_mut(id) else { return };
                let latest = number > project.written;
                if latest {
                    project.written = number;
                    project.path = Some(path.clone());
                }
                project.in_current_format();
                if project.change == change {
                    project.modified = false;
                }
                if latest {
                    self.take_file(id, &path);
                }
                if let Some(then) = then.filter(|_| shown) {
                    then(self);
                }
            }
            // Not saved over a file something else wrote since: the
            // project's save asks what to do, and what waited for it waits
            // for that answer.
            SaveAnswer::Changed(path) if shown => self.ask_to_replace_changed(path, then),
            SaveAnswer::Changed(path) => self.fail(tf("actions-not-saved-changed", &[("name", file_name(&path).into())])),
            SaveAnswer::Cancelled => self.set_status(i18n::s("actions-save-cancelled")),
            SaveAnswer::Failed { why, emptied } => {
                if let Some(project) = self.project_mut(id).filter(|_| emptied) {
                    project.modified = true;
                }
                self.fail(why);
            }
            SaveAnswer::GivenUp { emptied: None } => {}
            SaveAnswer::GivenUp { emptied: Some(note) } => {
                if let Some(project) = self.project_mut(id) {
                    project.modified = true;
                }
                // Said after what the status line says of the save (it
                // was cancelled, or why it failed), which stays.
                self.fail(i18n::followed_by(&self.status, &note));
            }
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
        let delete = |app: &mut App, _| app.delete_selected_runs();
        let Some(&first) = removal.airfoils.first() else {
            // What goes, counted as the status counts it after: a search's
            // row stands for its fits, and the search goes with them.
            let (r, n) = (removal.other_runs, removal.other_searches);
            let (runs, searches) = (count(r), count(n));
            // One alone is named, so that the question says which.
            let one = self.only_one(&self.projects.selected);
            let (title, message, button) = match (one, r, n) {
                (None, 0, 0) => return,
                (Some(one), ..) => (
                    tf(one.id("actions-delete-runs-title", "actions-delete-searches-title"), &[("count", count(1))]),
                    one.said("actions-delete-run-question", "actions-delete-search-question"),
                    one.said("actions-delete-run-button", "actions-delete-search-button"),
                ),
                (None, 0, _) => (
                    tf("actions-delete-searches-title", &[("count", searches.clone())]),
                    tf("actions-delete-searches-question", &[("searches", searches.clone())]),
                    tf("actions-delete-searches-button", &[("count", searches)]),
                ),
                (None, _, 0) => (
                    tf("actions-delete-runs-title", &[("count", runs.clone())]),
                    tf("actions-delete-runs-question", &[("runs", runs.clone())]),
                    tf("actions-delete-runs-button", &[("count", runs)]),
                ),
                _ => (
                    tf("actions-delete-runs-title", &[("count", runs.clone())]),
                    tf("actions-delete-runs-and-searches-question", &[("runs", runs.clone()), ("searches", searches)]),
                    tf("actions-delete-runs-button", &[("count", runs)]),
                ),
            };
            // Singular for one, as "Remove airfoil" is.
            return self.ask_to_delete(title, format!("{message} {}", restore_hint()), Reply::new(button), None, Choice::Accept, delete);
        };
        let name = self.projects.airfoil_name(first).to_string();
        let a = removal.airfoils.len();
        let remove = match a {
            1 => Reply::naming(&name, "actions-remove-named", "actions-remove-airfoil"),
            a => Reply::new(tf("actions-remove-airfoils", &[("count", count(a))])),
        };
        let r = removal.runs();
        if r == 0 {
            // Airfoils without runs, and nothing else: no run to delete,
            // so removing them is all there is to ask about.
            // Cancel is the default: Delete then Enter never removes an
            // airfoil, also not one a deletion just emptied of runs. What
            // else goes: the searches of other airfoils left without fits.
            let title = tf("actions-remove-airfoils-title", &[("count", count(a))]);
            let message = removal.remove_prompt(&name);
            return self.ask_to_delete(title, message, remove, None, Choice::Cancel, |app, _| app.remove_selected_airfoils());
        }
        // What else is selected is said apart.
        let title = tf("actions-delete-runs-or-airfoils-title", &[("count", count(a))]);
        let message = removal.delete_prompt(&name);
        let delete_runs = Reply::new(tf("actions-delete-runs-button", &[("count", count(r))]));
        self.ask_to_delete(title, message, delete_runs, Some(remove), Choice::Accept, |app, choice| match choice {
            Choice::Other => app.remove_selected_airfoils(),
            _ => app.delete_selected_runs(),
        });
    }

    /// What is missing where nothing is selected in the log for a command
    /// on the selected runs: a run in the project, else the selection.
    pub(crate) fn select_runs_first(&self) -> &'static str {
        i18n::s(if self.projects.runs().is_empty() { "window-no-runs-yet" } else { "window-select-runs-first" })
    }

    /// Why File > Save splines of the selected runs has no file to write: no
    /// run in the project (in Mixing no stored mix), none selected, or
    /// airfoils selected that were not fitted.
    pub(crate) fn save_splines_why_not(&mut self) -> Option<&'static str> {
        self.refresh_on_screen();
        let rows = self.selected_on_screen();
        if self.mode == crate::mixing::Mode::Mixing {
            let id = if self.stored_mixes().is_empty() { "mixing-none-yet" } else { "mixing-select-mixes-first" };
            return rows.is_empty().then(|| i18n::s(id));
        }
        if rows.is_empty() || self.projects.runs().is_empty() {
            return Some(self.select_runs_first());
        }
        rows.iter().all(|&row| self.run_of_row(row).is_none()).then(|| i18n::s("window-selected-no-runs"))
    }

    /// Why the selected rows, runs, searches or airfoils, cannot be deleted
    /// now (Edit > Delete selected, Delete in the log): a fit runs, the
    /// project has no airfoil, or nothing is selected.
    pub(crate) fn delete_runs_why_not(&self) -> Option<&'static str> {
        if self.fitting() {
            Some(crate::app::busy())
        } else if self.projects.airfoils().is_empty() {
            Some(crate::app::no_project())
        } else if self.projects.selected.is_empty() {
            Some(i18n::s("fitting-select-first"))
        } else {
            None
        }
    }

    /// The question before rows are deleted: both its buttons are
    /// destructive; `default` is what Enter presses. Cancelled, it says
    /// nothing.
    fn ask_to_delete(&mut self, title: String, message: String, accept: Reply, other: Option<Reply>, default: Choice, answer: impl FnOnce(&mut App, Choice) + 'static) {
        let other = other.map(Reply::destructive);
        self.dialog = Some(Dialog::Confirm(Confirm { other, default, ..Confirm::new(title, message, accept.destructive(), answer) }));
    }
}

/// The file one chosen to be saved at `path` is written to: `path` where
/// its name ends in one of the extensions of its kind (`exts`, or `also`,
/// in any case), else `path` with the first of `exts` added.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn with_extension(path: &Path, exts: &[&str], also: &[&str]) -> PathBuf {
    let name = file_name(path).to_lowercase();
    if exts.iter().chain(also).any(|e| name.strip_suffix(e).is_some_and(|stem| stem.len() > 1 && stem.ends_with('.'))) {
        return path.to_path_buf();
    }
    let mut named = path.as_os_str().to_os_string();
    named.push(".");
    named.push(exts[0]);
    PathBuf::from(named)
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
        let done = sink.end().map_err(spline_airfoil_designer::Error::new)?;
        Ok(number.filter(|_| !done))
    }
}

/// What Save fitted airfoil writes: `per_side` points a side of the fit's
/// curve, where the airfoil was loaded, in its units: with its decimals,
/// at least those that resolve a millionth of the chord (6 at unit chord,
/// 4 for a chord of 250 mm), and as many more, up to 16, as it takes that
/// no point is written as the one before it. `title` is its title line.
pub(crate) fn fitted_airfoil_text(fit: &FitResult, airfoil: &AirfoilData, title: &str, per_side: usize) -> Result<String> {
    let points = resample(&fit.curves(), per_side)?;
    let mut decimals = airfoil.outline.precision.max(chord_decimals(airfoil.outline.chord_frame().length));
    loop {
        let text = airfoil_data_text(&points, Some(title), Some(decimals))?;
        if decimals >= 16 || text.lines().zip(text.lines().skip(1)).all(|(line, next)| line != next) {
            return Ok(text);
        }
        decimals += 1;
    }
}

/// What Export CAD writes to `path` (its suffix names the format): the
/// fit's curves, merged and closed as `choice` says, scaled so that the
/// airfoil's chord is `choice.scale` long in its units. STEP and IGES name
/// the part after the airfoil: its name, else its file's.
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
    let outline = &airfoil.outline;
    let name = [outline.name.as_str(), &outline.filename].into_iter().find(|s| !s.is_empty()).unwrap_or("airfoil");
    Ok(export::text(path, &curves, name, choice.scale / outline.chord_frame().length, units)?)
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

    fn how(origin: Origin, made: usize, all: usize, aligned: bool) -> Loading {
        Loading { origin, made, all, aligned }
    }

    #[test]
    fn the_airfoil_status_is_said_in_english_as_before() {
        let _en = ThreadLocale::new(Locale::En);
        let corrections = [
            (0, 0, ""),
            (0, 1, " as read"),
            (0, 3, " as read"),
            (1, 1, " with its correction"),
            (2, 2, " with both corrections"),
            (3, 3, " with all 3 corrections"),
            (1, 3, " with 1 of 3 corrections"),
            (12, 1600, " with 12 of 1,600 corrections"),
        ];
        for (origin, action) in [(Origin::Loaded, "Loaded"), (Origin::Pasted, "Pasted"), (Origin::Created, "Created")] {
            for (made, all, said) in corrections {
                assert_eq!(airfoil_status(how(origin, made, all, false), "e387", "61 points"), format!("{action} e387{said}: 61 points"));
                let comma = if said.is_empty() { "" } else { "," };
                assert_eq!(airfoil_status(how(origin, made, all, true), "e387", "61 points"), format!("{action} e387{said}{comma} aligned: 61 points"));
            }
        }
    }

    #[test]
    fn the_airfoil_status_is_one_german_sentence() {
        let _de = ThreadLocale::new(Locale::De);
        for (loading, name, said) in [
            (how(Origin::Loaded, 0, 0, false), "e387", "e387 geladen: 61 Punkte"),
            (how(Origin::Pasted, 1, 3, true), "t", "t mit 1 von 3 Korrekturen eingefügt, ausgerichtet: 61 Punkte"),
            (how(Origin::Pasted, 1, 3, false), "t", "t mit 1 von 3 Korrekturen eingefügt: 61 Punkte"),
            (how(Origin::Created, 0, 0, true), "NACA 2412", "NACA 2412 erstellt, ausgerichtet: 61 Punkte"),
            (how(Origin::Loaded, 0, 2, false), "e387", "e387 ohne Korrekturen geladen: 61 Punkte"),
            (how(Origin::Loaded, 0, 2, true), "e387", "e387 ohne Korrekturen geladen, ausgerichtet: 61 Punkte"),
            (how(Origin::Loaded, 2, 2, true), "e387", "e387 mit beiden Korrekturen geladen, ausgerichtet: 61 Punkte"),
            (how(Origin::Loaded, 1, 1, false), "e387", "e387 mit seiner Korrektur geladen: 61 Punkte"),
        ] {
            assert_eq!(airfoil_status(loading, name, "61 Punkte"), said);
        }
    }

    /// Two files are "both", and one left to save is "the other one".
    /// Review finding 641.
    #[test]
    fn the_question_about_splines_there_reads_right_at_one_and_two() {
        let said = |k, n| splines_there("a.spline.dat", k, n, "out").split_once("out").map(|(there, ask)| (there.to_string(), ask.to_string())).unwrap();
        let of = |there: &str, ask: &str| (there.to_string(), ask.to_string());
        {
            let _en = ThreadLocale::new(Locale::En);
            assert_eq!(said(1, 1), of("a.spline.dat is already in ", ". Replace it?"));
            assert_eq!(said(1, 2), of("a.spline.dat is already in ", ". Replace it, or skip it and save the other one?"));
            assert_eq!(said(1, 3), of("a.spline.dat is already in ", ". Replace it, or skip it and save the others?"));
            assert_eq!(said(2, 2), of("Both spline files are already in ", ". Replace them?"));
            assert_eq!(said(1600, 1600), of("All 1,600 spline files are already in ", ". Replace them?"));
            assert_eq!(said(2, 3), of("2 of the 3 spline files are already in ", ". Replace them, or skip them and save the other one?"));
            assert_eq!(said(2, 1600), of("2 of the 1,600 spline files are already in ", ". Replace them, or skip them and save the others?"));
        }
        let _de = ThreadLocale::new(Locale::De);
        assert_eq!(said(2, 2), of("Beide Spline-Dateien sind bereits in ", " vorhanden. Ersetzen?"));
        assert_eq!(said(2, 3), of("2 der 3 Spline-Dateien sind bereits in ", " vorhanden. Ersetzen oder überspringen und die andere speichern?"));
        assert_eq!(said(1, 3).1, " vorhanden. Ersetzen oder überspringen und die übrigen speichern?");
    }

    #[test]
    fn a_failed_save_is_said_in_german() {
        let _de = ThreadLocale::new(Locale::De);
        assert_eq!(
            could_not_save(Path::new("b.splineairfoil"), "Die Festplatte ist voll."),
            "b.splineairfoil konnte nicht gespeichert werden: Die Festplatte ist voll. Das Projekt ist dort nicht gespeichert. Mit „Projekt speichern unter“ (Strg+Umschalt+S) einen anderen Ort wählen."
        );
    }

    /// The questions before rows go, as they were said before their texts
    /// were messages. One run or one search alone is named instead of counted
    /// ([`crate::explorer::One`]).
    #[test]
    fn delete_and_remove_questions_keep_their_english() {
        let _en = ThreadLocale::new(Locale::En);
        let plural = |k: usize| if k == 1 { "" } else { "s" };
        for r in [0usize, 1, 2, 1600] {
            for n in [0usize, 1, 3] {
                let runs = format!("{} run{}", grouped(r), plural(r));
                let searches = if n == 1 { "1 tolerance search".to_string() } else { format!("{n} tolerance searches") };
                let (runs_v, searches_v) = (count(r), count(n));
                match (r, n) {
                    (0, 0) | (0, 1) | (1, 0) => {}
                    (0, _) => {
                        assert_eq!(tf("actions-delete-searches-title", &[("count", searches_v.clone())]), "Delete tolerance searches");
                        assert_eq!(tf("actions-delete-searches-question", &[("searches", searches_v.clone())]), format!("Delete {searches} from the project?"));
                        assert_eq!(tf("actions-delete-searches-button", &[("count", searches_v)]), format!("Delete {searches}"));
                    }
                    (_, 0) => {
                        assert_eq!(tf("actions-delete-runs-title", &[("count", runs_v.clone())]), "Delete runs");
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
            assert_eq!(tf("actions-remove-airfoils-title", &[("count", count(a))]), if a == 1 { "Remove airfoil" } else { "Remove airfoils" });
            assert_eq!(tf("actions-delete-runs-or-airfoils-title", &[("count", count(a))]), if a == 1 { "Delete runs or remove airfoil" } else { "Delete runs or remove airfoils" });
        }
        for k in [1usize, 2, 1600] {
            let its = if k == 1 { "its run".to_string() } else { format!("its {} runs", grouped(k)) };
            assert_eq!(
                tf("actions-remove-airfoil-question", &[("name", "e387".into()), ("count", count(k))]),
                format!("Remove e387 and {its} from the project, or delete {its} and keep the airfoil?")
            );
        }
        assert_eq!(restore_hint(), "Edit > Restore undoes this.");
        assert_eq!(Reply::naming("e387", "actions-remove-named", "actions-remove-airfoil").label, "Remove e387");
        assert_eq!(Reply::naming("2032c-il-aft-long-name", "actions-remove-named", "actions-remove-airfoil").label, "Remove airfoil");
    }

    /// Counts, lists and the export's constants say what they said.
    #[test]
    fn counted_texts_keep_their_english() {
        let _en = ThreadLocale::new(Locale::En);
        assert_eq!(tf("actions-points", &[("points", count(1))]), "1 point");
        assert_eq!(tf("actions-points", &[("points", count(1600))]), "1,600 points");
        assert_eq!(
            tf("actions-points-in-sections", &[("points", count(160)), ("sections", count(3)), ("sizes", i18n::and_list(&["81", "40", "39"]).into())]),
            "160 points in 3 sections of 81, 40 and 39"
        );
        assert_eq!(tf("actions-loaded-airfoils", &[("count", count(3)), ("placed", "aligned".into())]), "Loaded 3 airfoils, aligned");
        assert_eq!(tf("actions-loaded-airfoils", &[("count", count(1)), ("placed", "none".into())]), "Loaded 1 airfoil");
        let corrected = |loaded, corrected| tf("actions-loaded-corrected", &[("status", "Loaded".into()), ("count", count(loaded)), ("corrected", count(corrected))]);
        assert_eq!((corrected(24, 3), corrected(1, 1)), ("Loaded, 3 of them corrected".to_string(), "Loaded, corrected".to_string()));
        for (changes, tail) in [(0, ""), (1, ". The message log lists the change its import made."), (2, ". The message log lists the changes its import made.")] {
            let opened = tf("actions-opened-project", &[("name", "a.splineairfoil".into()), ("airfoils", count(1)), ("runs", count(1200)), ("changes", count(changes)), ("listed", if changes == 0 { "none" } else { "all" }.into()), ("kept", count(changes))]);
            assert_eq!(opened, format!("Opened a.splineairfoil with 1 airfoil and 1,200 runs{tail}"));
        }
        assert_eq!(cannot_open_type(""), "Cannot open files without an extension. Open an airfoil (.dat) or a project (.splineairfoil).");
        assert_eq!(cannot_open_type(".txt"), "Cannot open .txt files. Open an airfoil (.dat) or a project (.splineairfoil).");
        assert_eq!(no_airfoils_in_folders(2), "No airfoils in the 2 folders: they hold no .dat files");
        assert_eq!(
            could_not_save(Path::new("a/b.splineairfoil"), "The disk is full."),
            "Could not save b.splineairfoil: the disk is full. The project is not saved there. Choose another place with Save project as (Ctrl+Shift+S)."
        );
    }

    /// Under the pseudo-locale every text of this module is a message.
    #[test]
    fn every_text_is_a_message() {
        let _p = ThreadLocale::pseudo();
        let texts = [
            airfoil_status(how(Origin::Pasted, 1, 1, true), "t", "61"),
            cannot_open_type(".txt"),
            not_an_airfoil("a.txt"),
            no_airfoils_in("uiuc"),
            folder_unread("uiuc", "Access is denied"),
            could_not_save(Path::new("b.splineairfoil"), "Disk full"),
            Reply::naming("e387", "actions-save-named", "actions-save-project").label,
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

    /// Where the import of a project changed more than the message log
    /// keeps, the status line says how many of the changes it lists. Review
    /// finding 610.
    #[test]
    fn opening_a_project_says_how_many_changes_the_log_lists() {
        for (changes, tail) in [(1, " The message log lists the change its import made."), (199, " The message log lists the changes its import made."), (250, " The message log lists the last 199 of the 250 changes its import made.")] {
            let mut h = crate::ui_tests::harness();
            h.run_steps(2);
            let loaded = super::LoadedProject { project: Default::default(), warnings: (1..=changes).map(|k| format!("Run {k} was changed")).collect() };
            assert!(h.state_mut().open_loaded(loaded, std::path::PathBuf::from("old.splineairfoil"), false, None));
            let status = &h.state().status;
            assert_eq!(*status, format!("Opened old.splineairfoil with 0 airfoils and 0 runs.{tail}"));
            assert_eq!(h.state().messages.shown(false).filter(|m| m.text.ends_with("was changed")).count(), changes.min(199));
        }
    }
}
