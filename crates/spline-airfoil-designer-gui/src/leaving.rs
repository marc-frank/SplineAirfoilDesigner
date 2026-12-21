//! Whether leaving the app now would lose work: one flag for the ways out
//! that do not pass the window's own close (`App::answer_close`), which
//! asks about unsaved changes and waits for an export. The app sets it each
//! frame ([`set`]); the browser asks before the page is left while it is
//! set (index.html, `beforeunload`); on macOS Cmd+Q, Quit in the Dock and
//! logging out close the window as its close button does while it is set
//! (`macos.rs`), and end the app at once while it is not; on Windows the
//! end of the session (signing out, restarting, shutting down) is held
//! while it is set, and the window is told to close, as by its close
//! button (`windows_session.rs`).

use std::sync::atomic::{AtomicBool, Ordering};

static LOSES_WORK: AtomicBool = AtomicBool::new(false);

/// Sets whether leaving now would lose work.
pub fn set(loses: bool) {
    LOSES_WORK.store(loses, Ordering::Relaxed);
    #[cfg(target_arch = "wasm32")]
    crate::web::set_unsaved(loses);
}

/// Whether leaving now would lose work, as the app set it last.
#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
pub fn loses_work() -> bool {
    LOSES_WORK.load(Ordering::Relaxed)
}
