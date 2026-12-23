//! A program error (a panic) on the desktop is written down, and one that
//! ends the app is told. The Windows release has no console, so the window
//! vanished without a word before. Every panic, of any thread, is added to
//! `crash.txt` in the settings folder (beside `settings.json`) with its
//! thread and backtrace; the panics of a fit, of the airfoil reader, of
//! Save splines of the selected runs and of the export are caught where
//! they run and said in the window, and those of the background measuring
//! are caught and said nowhere else. Any other on the window's thread,
//! also one before the window opens, ends the app: `main` catches it once
//! the window is gone and says so in a message box of the system, which
//! names the file where it was written. An error that ends the window
//! without a panic, such as the graphics driver's while it draws, is
//! written down and told in the same way.

use std::any::Any;
use std::backtrace::Backtrace;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The file the panics are written to: in the settings folder.
pub fn file() -> Option<PathBuf> {
    crate::store::settings_file(crate::store::APP_ID).map(|f| f.with_file_name("crash.txt"))
}

/// The file the last panic or error was written to.
static WRITTEN: Mutex<Option<PathBuf>> = Mutex::new(None);

/// From now on every panic is also written to `file`, after it is said as
/// before (on the console, where there is one).
pub fn record_panics(file: Option<PathBuf>) {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        before(info);
        let thread = std::thread::current();
        let text = report(&info.to_string(), thread.name(), &Backtrace::force_capture().to_string());
        write_down(file.as_deref(), &text);
    }));
}

/// What is written of a panic: when, on which thread, what it says and
/// where, and the backtrace.
fn report(panic: &str, thread: Option<&str>, backtrace: &str) -> String {
    let when = spline_airfoil_designer::project::now_iso();
    format!("{when}, {} {}, thread {}\n{panic}\n{backtrace}\n\n", spline_airfoil_designer::APP_NAME, env!("CARGO_PKG_VERSION"), thread.unwrap_or("without a name"))
}

/// Adds `text` to the file at `path`, making its folder where needed.
fn append(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::OpenOptions::new().create(true).append(true).open(path)?.write_all(text.as_bytes())
}

/// The panic `panic` ended the app: tells it. (It is written down already,
/// [`record_panics`].)
pub fn panicked(panic: &(dyn Any + Send)) {
    tell(&spline_airfoil_designer::batch::panic_message(panic));
}

/// The error `error`, no panic, ended the window or kept it from opening:
/// writes it to `file` as a panic is, and tells it.
pub fn failed(error: &str, file: Option<PathBuf>) {
    write_down(file.as_deref(), &report(error, std::thread::current().name(), ""));
    tell(error);
}

/// Adds `text` to the file at `path` and remembers that it is there.
fn write_down(path: Option<&Path>, text: &str) {
    if let Some(path) = path.filter(|path| append(path, text).is_ok()) {
        *WRITTEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(path.into());
    }
}

/// Says in a message box of the system that `what` ended the app, and
/// where it is written down.
fn tell(what: &str) {
    let written = WRITTEN.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let said = match &written {
        Some(path) => crate::i18n::tf("actions-crashed", &[("path", path.display().to_string().into())]),
        None => crate::i18n::t("actions-crashed-unwritten"),
    };
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title(crate::i18n::t("actions-crashed-title"))
        .set_description(format!("{said}\n\n{what}"))
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A panic of any thread is written to the file, with its thread, what
    /// it says and where, and the backtrace; panics are added one after
    /// another.
    #[test]
    fn every_panic_is_written_to_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings").join("crash.txt");
        let before = std::panic::take_hook();
        record_panics(Some(path.clone()));
        for n in [1, 2] {
            let thread = std::thread::Builder::new().name(format!("panicking {n}")).spawn(move || panic!("the {n}. test panic"));
            assert!(thread.unwrap().join().is_err());
        }
        // The hook goes, the one before comes back.
        let _ = std::panic::take_hook();
        std::panic::set_hook(before);
        let text = std::fs::read_to_string(&path).unwrap();
        for n in [1, 2] {
            assert!(text.contains(&format!("thread panicking {n}\n")), "{text}");
            assert!(text.contains(&format!("the {n}. test panic")), "{text}");
        }
        assert!(text.contains("crash.rs"), "where it panicked: {text}");
        assert_eq!(WRITTEN.lock().unwrap().as_deref(), Some(path.as_path()));
        assert!(file().is_some_and(|f| f.ends_with("crash.txt")));
    }
}
