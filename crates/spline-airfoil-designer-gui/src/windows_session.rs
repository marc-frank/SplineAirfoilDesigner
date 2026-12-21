//! The end of a Windows session (signing out, restarting, shutting down,
//! and an installer's Restart Manager closing the app): Windows first asks
//! every top-level window with WM_QUERYENDSESSION and ends the process of
//! one that agrees. Neither eframe nor winit answers it, so the default
//! answer agreed even where leaving would lose work. The main window's
//! procedure answers here instead: while leaving would lose work
//! ([`crate::leaving`]) it refuses, names the reason Windows shows beside
//! the app ("Unsaved changes"), and tells the window to close, as its close
//! button does. In signing out, restarting or shutting down, Windows
//! meanwhile lists the app with that reason over the whole screen. A window
//! that closes while Windows still waits (a fit cancelled, the export's
//! file written) lets the session go on ending; the app's question about
//! changes not saved is answered after Cancel in that list, which calls the
//! end of the session off. A session that is ended by force
//! (ENDSESSION_CRITICAL) cannot be held.

const WM_CLOSE: u32 = 0x0010;
const WM_QUERYENDSESSION: u32 = 0x0011;
const WM_ENDSESSION: u32 = 0x0016;
const WM_NCDESTROY: u32 = 0x0082;
const ENDSESSION_CRITICAL: isize = 0x4000_0000;
const GWLP_WNDPROC: i32 = -4;

type Procedure = unsafe extern "system" fn(isize, u32, usize, isize) -> isize;

/// Whether leaving would lose work, as the procedure asks it.
type LosesWork = fn() -> bool;

#[link(name = "user32")]
extern "system" {
    #[cfg(target_pointer_width = "64")]
    fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
    #[cfg(target_pointer_width = "32")]
    fn SetWindowLongW(hwnd: isize, index: i32, value: isize) -> isize;
    fn CallWindowProcW(procedure: isize, hwnd: isize, message: u32, wparam: usize, lparam: isize) -> isize;
    fn SetPropW(hwnd: isize, name: *const u16, data: isize) -> i32;
    fn GetPropW(hwnd: isize, name: *const u16) -> isize;
    fn RemovePropW(hwnd: isize, name: *const u16) -> isize;
    fn PostMessageW(hwnd: isize, message: u32, wparam: usize, lparam: isize) -> i32;
    fn ShutdownBlockReasonCreate(hwnd: isize, reason: *const u16) -> i32;
    fn ShutdownBlockReasonDestroy(hwnd: isize) -> i32;
}

/// Sets the window's procedure, giving the one it had.
unsafe fn set_procedure(hwnd: isize, procedure: isize) -> isize {
    #[cfg(target_pointer_width = "64")]
    return SetWindowLongPtrW(hwnd, GWLP_WNDPROC, procedure);
    #[cfg(target_pointer_width = "32")]
    return SetWindowLongW(hwnd, GWLP_WNDPROC, procedure);
}

/// A name for a window property, as Windows takes it.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The window's properties that hold the question whether leaving would
/// lose work and the procedure the window had.
fn names() -> (Vec<u16>, Vec<u16>) {
    (wide("SplineAirfoilDesigner.loses_work"), wide("SplineAirfoilDesigner.procedure"))
}

/// Has the main window `hwnd` answer the end of a session: while
/// `loses_work` says so ([`crate::leaving::loses_work`] for the app), it
/// holds the session and tells the window to close, as its close button
/// does.
pub fn install(hwnd: isize, loses_work: LosesWork) {
    let (question, procedure_name) = names();
    // SAFETY: `hwnd` is a window of this thread that outlives this call;
    // its properties go when it is destroyed (WM_NCDESTROY), and the
    // procedure it had is called for every message.
    unsafe {
        SetPropW(hwnd, question.as_ptr(), loses_work as usize as isize);
        let had = set_procedure(hwnd, procedure as Procedure as isize);
        SetPropW(hwnd, procedure_name.as_ptr(), had);
    }
}

unsafe extern "system" fn procedure(hwnd: isize, message: u32, wparam: usize, lparam: isize) -> isize {
    let (question, procedure_name) = names();
    let had = GetPropW(hwnd, procedure_name.as_ptr());
    let asked = GetPropW(hwnd, question.as_ptr());
    // SAFETY: where set, the property holds the function `install` was given.
    let loses_work = (asked != 0).then(|| std::mem::transmute::<isize, LosesWork>(asked));
    match message {
        WM_QUERYENDSESSION if lparam & ENDSESSION_CRITICAL == 0 && loses_work.is_some_and(|loses_work| loses_work()) => {
            let reason = wide(&crate::i18n::t("actions-unsaved-changes"));
            ShutdownBlockReasonCreate(hwnd, reason.as_ptr());
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
            return 0;
        }
        // The session ends, or goes on: the reason is no more.
        WM_ENDSESSION => {
            ShutdownBlockReasonDestroy(hwnd);
        }
        WM_NCDESTROY => {
            set_procedure(hwnd, had);
            RemovePropW(hwnd, procedure_name.as_ptr());
            RemovePropW(hwnd, question.as_ptr());
        }
        _ => {}
    }
    CallWindowProcW(had, hwnd, message, wparam, lparam)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// Whether the test's window would lose work.
    static LOSES_WORK: AtomicBool = AtomicBool::new(false);

    fn loses_work() -> bool {
        LOSES_WORK.load(Ordering::Relaxed)
    }

    #[repr(C)]
    struct Message {
        hwnd: isize,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        point: [i32; 2],
        private: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn CreateWindowExW(
            ex_style: u32,
            class: *const u16,
            name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            parent: isize,
            menu: isize,
            instance: isize,
            param: isize,
        ) -> isize;
        fn DestroyWindow(hwnd: isize) -> i32;
        fn SendMessageW(hwnd: isize, message: u32, wparam: usize, lparam: isize) -> isize;
        fn PeekMessageW(message: *mut Message, hwnd: isize, first: u32, last: u32, remove: u32) -> i32;
    }

    /// Whether a close was posted to `hwnd` (taken from the queue).
    fn close_posted(hwnd: isize) -> bool {
        let mut m = Message { hwnd: 0, message: 0, wparam: 0, lparam: 0, time: 0, point: [0; 2], private: 0 };
        // SAFETY: reads this thread's queue into `m`.
        unsafe { PeekMessageW(&mut m, hwnd, WM_CLOSE, WM_CLOSE, 1) != 0 }
    }

    /// The end of a session asks the window: while leaving would lose work
    /// it holds the session and tells the window to close, as its close
    /// button does; else, and when the end is forced, the window agrees as
    /// before.
    #[test]
    fn the_end_of_a_session_is_held_for_a_close_while_work_would_be_lost() {
        let (class, name) = (wide("STATIC"), wide("session"));
        // SAFETY: a hidden window of this thread, destroyed at the end.
        let hwnd = unsafe { CreateWindowExW(0, class.as_ptr(), name.as_ptr(), 0, 0, 0, 10, 10, 0, 0, 0, 0) };
        assert_ne!(hwnd, 0, "a window");
        install(hwnd, loses_work);
        let ask = |lparam: isize| unsafe { SendMessageW(hwnd, WM_QUERYENDSESSION, 0, lparam) };
        assert_ne!(ask(0), 0, "nothing to lose: the session may end");
        assert!(!close_posted(hwnd));
        LOSES_WORK.store(true, Ordering::Relaxed);
        assert_eq!(ask(0), 0, "work to lose: the session waits");
        assert!(close_posted(hwnd), "and the window is told to close");
        assert_ne!(ask(ENDSESSION_CRITICAL), 0, "a forced end cannot be held");
        assert!(!close_posted(hwnd));
        // The session goes on: the reason given is taken back.
        unsafe { SendMessageW(hwnd, WM_ENDSESSION, 0, 0) };
        assert_ne!(unsafe { DestroyWindow(hwnd) }, 0);
    }
}
