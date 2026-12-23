//! Project files (`.splineairfoil`, and `.asfproj` of the versions up to
//! 0.2.1): airfoils and the fit runs made on them.
//!
//! The application keeps a project as [`ProjectFile`] has it: flat lists of
//! airfoils, runs and searches, each run and search with the cut it was
//! fitted on. It writes files of format 4 and reads those of formats 3 and
//! 4 ([`v3`]). Files of formats 1 and 2, which the Python application and
//! release 0.2 wrote, are read by the reader of release 0.2 (`legacy`) and
//! brought into the project by [`import`]; [`wire`] carries a fit to the
//! browser version's worker and back, in the JSON of format 2. This module
//! writes a file safely ([`FileSink`]).

use std::path::Path;

#[cfg(not(target_arch = "wasm32"))]
use crate::{said::io_error, Result};

pub mod import;
mod legacy;
pub(crate) mod model;
mod places;
mod said;
mod store_step;
pub mod v3;
pub mod wire;

pub use model::{AirfoilKey, AlignTo, Aligned, LoadedProject, MixSource, Origin, ProjectAirfoil, ProjectFile, Run, Search, SearchOutcomeStored, Transform};
pub use store_step::{StoreKind, StoreStep};

/// The extension a project is saved with: `library.splineairfoil`.
pub const EXTENSION: &str = "splineairfoil";

/// The extension of the projects that versions up to 0.2.1 saved (as
/// Airfoil Spline Fitter), which still open: their content is the same.
pub const OLD_EXTENSION: &str = "asfproj";

/// The extensions a project file opens by, the one it is saved with first.
pub const EXTENSIONS: [&str; 2] = [EXTENSION, OLD_EXTENSION];

/// Whether the file at `path` is a project by its extension, in any case
/// (`.splineairfoil`, `.asfproj`). A project chosen as one (File > Open
/// project) opens whatever its name; this is how the app tells projects
/// from airfoils among files dropped, pasted or opened together.
pub fn is_project_file(path: &Path) -> bool {
    path.extension().is_some_and(|e| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// The name a project is saved under, of a file name without its
/// extension: `library` -> `library.splineairfoil`.
pub fn project_file_name(stem: &str) -> String {
    format!("{stem}.{EXTENSION}")
}

/// Local time with its UTC offset, always to the microsecond:
/// `2026-12-07T10:13:02.114502+01:00`. The offset makes dates of different
/// time zones (and either side of a clock change) comparable; dates read
/// from older projects have none.
pub fn now_iso() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.6f%:z").to_string()
}

/// The instant a date of a project names, in microseconds since 1970, so
/// that dates sort by when they were taken, not by their text: a date with
/// its UTC offset ([`now_iso`]) names one. A date of an older project has
/// none; it was local time where it was written, and is read as local time
/// here (of an hour a clock change repeats, the first). None for a text
/// that is no date.
pub fn date_instant(date: &str) -> Option<i64> {
    use chrono::{Local, NaiveDateTime, Offset, TimeZone};
    if let Ok(instant) = chrono::DateTime::parse_from_rfc3339(date) {
        return Some(instant.timestamp_micros());
    }
    let naive = NaiveDateTime::parse_from_str(date, "%Y-%m-%dT%H:%M:%S%.f").ok()?;
    match Local.from_local_datetime(&naive).earliest() {
        Some(local) => Some(local.timestamp_micros()),
        // An hour a clock change skips, which no clock showed: at the
        // offset of the time it names.
        None => {
            let offset = Local.offset_from_utc_datetime(&naive).fix().local_minus_utc();
            Some(naive.and_utc().timestamp_micros() - i64::from(offset) * 1_000_000)
        }
    }
}

fn platform() -> String {
    match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "Darwin",
        "linux" => "Linux",
        _ if cfg!(target_arch = "wasm32") => "Web",
        other => other,
    }
    .to_string()
}

// ---------------------------------------------------------------------------
// Files

/// Says that the file at `path` is read-only, when this user may not write
/// it: a save puts a new file in its place, for which the system asks only
/// for rights in the folder.
#[cfg(not(target_arch = "wasm32"))]
fn check_writable(path: &Path) -> Result<()> {
    // Opened for writing, not emptied or written.
    let refused = |e: std::io::Error| e.kind() == std::io::ErrorKind::PermissionDenied;
    if path.is_file() && std::fs::OpenOptions::new().write(true).open(path).is_err_and(refused) {
        crate::bail!("{}", crate::i18n::tf("core-file-read-only", &[("path", path.display().to_string().into())]));
    }
    Ok(())
}

/// The file that saving to `path` writes: where a symbolic link leads, and
/// with its whole path, which on Windows is of the form that may be longer
/// than 260 characters. As given where the system cannot tell.
#[cfg(not(target_arch = "wasm32"))]
fn resolved(path: &Path) -> Result<std::path::PathBuf> {
    if path.is_symlink() {
        return std::fs::canonicalize(path).map_err(io_error);
    }
    let whole = std::fs::canonicalize(path).ok().or_else(|| {
        // A file not there yet, in a folder that is.
        let folder = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
        Some(std::fs::canonicalize(folder).ok()?.join(path.file_name()?))
    });
    Ok(whole.unwrap_or_else(|| path.to_path_buf()))
}

/// Waits until `file` is on the disk.
#[cfg(not(target_arch = "wasm32"))]
fn flush(file: &std::fs::File) -> std::io::Result<()> {
    let flushed = file.sync_all();
    // On Apple systems that is a full flush of the drive (F_FULLFSYNC),
    // which network file systems may not know: a plain fsync does there.
    #[cfg(target_vendor = "apple")]
    if let Err(e) = &flushed {
        use rustix::io::Errno;
        if matches!(Errno::from_io_error(e), Some(Errno::NOTSUP | Errno::NOTTY | Errno::INVAL)) {
            return Ok(rustix::fs::fsync(file)?);
        }
    }
    flushed
}

/// What a project's file is like on the disk: the time it last changed
/// and its length. Taken when a window reads the file and after it writes
/// it, it tells whether something else wrote the file since: another
/// window of the app, another program, a synchronised folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileMark {
    modified: std::time::SystemTime,
    len: u64,
}

impl FileMark {
    /// The file at `path` as it is now; none where there is no file or
    /// the file system keeps no time of its last change, and in the
    /// browser.
    pub fn of(path: &Path) -> Option<FileMark> {
        let meta = std::fs::metadata(path).ok()?;
        Some(FileMark { modified: meta.modified().ok()?, len: meta.len() })
    }
}

/// A file being saved, a chunk at a time, so that the whole text of a
/// large project is never held in memory. The chunks go to a temporary
/// file beside the target (`.<name>.XXXXXX.tmp`, of a long name its start),
/// which replaces the target only when [`Self::commit`] is called: until
/// then the target is as it was, or is not there. Dropping the sink without
/// committing it (Cancel, a failure) removes the temporary file. Where the
/// target is a symbolic link, the file it leads to is replaced and the link
/// stays.
#[cfg(not(target_arch = "wasm32"))]
pub struct FileSink {
    temp: tempfile::NamedTempFile,
    path: std::path::PathBuf,
}

#[cfg(not(target_arch = "wasm32"))]
impl FileSink {
    /// Begins saving to `path`. A target this user may not write is refused
    /// here, before anything is written, as is a folder where no file can
    /// be made.
    pub fn create(path: &Path) -> Result<Self> {
        check_writable(path)?;
        let path = resolved(path)?;
        let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let prefix = temp_prefix(&path);
        // Opened here, not by `tempfile_in`, whose error names the hidden
        // file and holds the system's code no more, and which on Unix makes
        // a file for the user alone: this one is for whom the user's umask
        // says, as any file made.
        let mut options = std::fs::OpenOptions::new();
        options.read(true).write(true).create_new(true);
        let temp = tempfile::Builder::new().prefix(&prefix).suffix(".tmp").make_in(dir, |p| options.open(p)).map_err(io_error)?;
        Ok(FileSink { temp, path })
    }

    /// Puts the written file in the target's place in one step, on disk
    /// first and with the target's permissions, so that a crash leaves
    /// either the old file or the new one whole. A failure leaves the
    /// target as it was and removes the temporary file.
    pub fn commit(self) -> Result<()> {
        flush(self.temp.as_file()).map_err(io_error)?;
        self.put()
    }

    /// Puts the written file in the target's place, as [`Self::commit`]
    /// does but without waiting for the disk.
    fn put(self) -> Result<()> {
        let FileSink { temp, path } = self;
        if let Ok(meta) = std::fs::metadata(&path) {
            temp.as_file().set_permissions(meta.permissions()).map_err(io_error)?;
        }
        temp.persist(&path).map_err(|e| io_error(e.error))?;
        Ok(())
    }
}

/// Writes `bytes` to `path` so that the file there is replaced only once
/// they are written whole ([`FileSink`]): a write that fails leaves it as
/// it was. `flush`: it waits until they are on the disk, so that not even
/// a power cut leaves the file cut short; without it for files written by
/// the thousand or many times in a session.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_whole(path: &Path, bytes: &[u8], flush: bool) -> Result<()> {
    let mut sink = FileSink::create(path)?;
    v3::Sink::write(&mut sink, bytes)?;
    if flush {
        sink.commit()
    } else {
        sink.put()
    }
}

/// The start of the temporary file's name: a dot and the target's name,
/// so that a file left by a crash says what it was for. Of a long name only
/// the first 64 bytes are taken: the temporary name then stays well inside
/// the 255 a file system allows, however long the target's name is.
#[cfg(not(target_arch = "wasm32"))]
fn temp_prefix(path: &Path) -> String {
    const NAME_BYTES: usize = 64;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut end = name.len().min(NAME_BYTES);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    format!(".{}.", &name[..end])
}

/// The writer hands its bytes over in chunks of about a megabyte, so they
/// go to the file as they come, without a buffer of their own.
#[cfg(not(target_arch = "wasm32"))]
impl v3::Sink for FileSink {
    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        use std::io::Write;
        self.temp.as_file_mut().write_all(bytes).map_err(io_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Projects are told by either extension, in any case; a spline file or
    /// an airfoil is no project, nor is a name that only ends in the word.
    #[test]
    fn projects_have_either_extension() {
        for name in ["library.splineairfoil", "library.asfproj", "C:/data/Library.SplineAirfoil", "old.ASFPROJ", "a.b.splineairfoil"] {
            assert!(is_project_file(Path::new(name)), "{name}");
        }
        for name in ["library.dat", "a.deg5.spline.dat", "splineairfoil", "library_splineairfoil", "library.asfproj.bak", "library"] {
            assert!(!is_project_file(Path::new(name)), "{name}");
        }
        assert_eq!(project_file_name("library"), "library.splineairfoil");
        assert!(is_project_file(Path::new(&project_file_name("e387"))));
    }

    /// A file written whole takes the place of the one there, which is never
    /// opened for writing: another name of the old file (a hard link) keeps
    /// what it held. One that cannot be written is left as it was, and no
    /// temporary file stays (review finding 198).
    #[test]
    fn a_file_written_whole_replaces_the_one_there() {
        let dir = tempfile::tempdir().unwrap();
        let (path, kept) = (dir.path().join("wing.step"), dir.path().join("kept"));
        for flush in [false, true] {
            std::fs::write(&path, "old").unwrap();
            std::fs::hard_link(&path, &kept).unwrap();
            write_whole(&path, b"new", flush).unwrap();
            assert_eq!((std::fs::read(&path).unwrap(), std::fs::read(&kept).unwrap()), (b"new".to_vec(), b"old".to_vec()));
            std::fs::remove_file(&kept).unwrap();
        }
        assert!(write_whole(&dir.path().join("gone").join("a.dat"), b"new", false).is_err());
        let folder = dir.path().join("folder");
        std::fs::create_dir(&folder).unwrap();
        assert!(write_whole(&folder, b"new", false).is_err(), "a folder has the name");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2, "wing.step and the folder alone");
    }

    /// On Linux and macOS a new file is one others may read as the umask
    /// says, a file there keeps its permissions, and a symbolic link stays
    /// one: the file it leads to is written (review finding 198).
    #[cfg(unix)]
    #[test]
    fn a_file_written_whole_has_the_permissions_of_any_file_and_follows_a_link() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        let (made, path, link) = (dir.path().join("made"), dir.path().join("wing.step"), dir.path().join("link"));
        std::fs::write(&made, "any file").unwrap();
        write_whole(&path, b"new", false).unwrap();
        assert_eq!(mode(&path), mode(&made));
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
        std::os::unix::fs::symlink(&path, &link).unwrap();
        write_whole(&link, b"newer", false).unwrap();
        assert!(link.is_symlink());
        assert_eq!((std::fs::read(&path).unwrap(), mode(&path)), (b"newer".to_vec(), 0o640));
    }

    /// A file at a path longer than the 260 characters most Windows calls
    /// take is saved over, as it opens, and so is a new one beside it
    /// (review finding 214).
    #[test]
    fn a_file_at_a_long_path_is_saved() {
        let dir = tempfile::tempdir().unwrap();
        let mut folder = dir.path().to_path_buf();
        while folder.as_os_str().len() < 200 {
            folder.push("a folder of airfoils");
        }
        std::fs::create_dir_all(&folder).unwrap();
        for length in [250, 300] {
            let name = "w".repeat(length - folder.as_os_str().len() - 1 - ".splineairfoil".len());
            let path = folder.join(project_file_name(&name));
            assert_eq!(path.as_os_str().len(), length);
            for text in ["new", "written over"] {
                write_whole(&path, text.as_bytes(), true).unwrap();
                assert_eq!(std::fs::read_to_string(&path).unwrap(), text, "{length}");
            }
        }
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);
    }

    /// On Linux and macOS a file this user may not write is refused, also
    /// where others may write it and the folder would let it be replaced
    /// (review finding 213). (As root, who may write any file, this fails.)
    #[cfg(unix)]
    #[test]
    fn a_file_this_user_may_not_write_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wing.splineairfoil");
        std::fs::write(&path, "a colleague's").unwrap();
        for mode in [0o464, 0o444] {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
            assert_eq!(write_whole(&path, b"mine", true).unwrap_err().0, format!("{} is read-only.", path.display()), "{mode:o}");
            assert_eq!(std::fs::read(&path).unwrap(), b"a colleague's");
        }
    }

    /// A file's mark changes where something writes it, in its length or
    /// in its time; it stays as long as nothing does, and a file that is
    /// not there has none.
    #[test]
    fn a_file_written_again_has_another_mark() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wing.splineairfoil");
        assert_eq!(FileMark::of(&path), None);
        std::fs::write(&path, "one").unwrap();
        let first = FileMark::of(&path).unwrap();
        assert_eq!(FileMark::of(&path), Some(first));
        std::fs::write(&path, "three").unwrap();
        assert_ne!(FileMark::of(&path), Some(first), "longer");
        let second = FileMark::of(&path).unwrap();
        let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        file.set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(86_400)).unwrap();
        assert_ne!(FileMark::of(&path), Some(second), "as long, written at another time");
    }

    /// A project saved under the new extension opens again as it was, and
    /// a file saved under the old one (the golden file) opens from its file
    /// the same way: the extension is only the name.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_project_saved_as_splineairfoil_and_an_asfproj_both_open() {
        let read = |path: &Path| match v3::open(std::fs::read(path).unwrap()).unwrap() {
            v3::Opened::Current(reader) => reader.finish().unwrap().project,
            v3::Opened::Older(_) => panic!("not of format 4"),
        };
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("golden.asfproj");
        std::fs::write(&old, include_bytes!("../../tests/fixtures/format4.splineairfoil")).unwrap();
        let opened = read(&old);
        let new = dir.path().join(project_file_name("golden"));
        let mut writer = v3::ProjectWriter::unstamped(&opened, FileSink::create(&new).unwrap());
        while writer.advance() {}
        writer.finish().unwrap().commit().unwrap();
        assert!(is_project_file(&old) && is_project_file(&new));
        assert_eq!(std::fs::read(&new).unwrap(), std::fs::read(&old).unwrap(), "the same content under the new name");
        assert_eq!(read(&new), opened);
    }

    /// A date of now is local time with its UTC offset and six fraction
    /// digits (also on a whole second), and names the instant it was taken.
    #[test]
    fn now_iso_has_an_offset() {
        let before = chrono::Utc::now();
        let date = now_iso();
        let after = chrono::Utc::now();
        let form = regex::Regex::new(r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{6}[+-]\d\d:\d\d$").unwrap();
        assert!(form.is_match(&date), "{date}");
        let instant = chrono::DateTime::parse_from_rfc3339(&date).unwrap();
        // To the microsecond: the clocks read after it are not before it.
        let micros = |t: chrono::DateTime<chrono::Utc>| t.timestamp_micros();
        assert!((micros(before)..=micros(after)).contains(&instant.timestamp_micros()), "{date}");
        assert_eq!(instant.offset().local_minus_utc(), chrono::Local::now().offset().local_minus_utc(), "{date}");
    }

    /// Dates with their offsets name the instants they were taken at, also
    /// either side of a clock change, where the text says otherwise; a date
    /// of an older project, without an offset, is local time.
    #[test]
    fn dates_name_their_instants() {
        use chrono::TimeZone;
        // Half past two in summer time, then ten past two in winter time,
        // forty minutes later.
        let summer = date_instant("2026-10-25T02:30:00.000000+02:00").unwrap();
        let winter = date_instant("2026-10-25T02:10:00.000000+01:00").unwrap();
        assert_eq!(winter - summer, 40 * 60 * 1_000_000);
        let noon = chrono::Local.with_ymd_and_hms(2026, 7, 1, 12, 0, 0).unwrap().timestamp_micros();
        assert_eq!(date_instant("2026-07-01T12:00:00.204118"), Some(noon + 204_118));
        assert_eq!(date_instant("2026-07-01T12:00:00"), Some(noon));
        let now = now_iso();
        assert_eq!(date_instant(&now), Some(chrono::DateTime::parse_from_rfc3339(&now).unwrap().timestamp_micros()));
        assert_eq!(date_instant(""), None);
        assert_eq!(date_instant("yesterday"), None);
    }
}
