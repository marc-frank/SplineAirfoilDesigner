//! macOS: Cmd+Q (the Quit item of the application menu winit makes), Quit
//! in the Dock and logging out end the application through
//! NSApplication's `terminate:`, which asks its delegate's
//! `applicationShouldTerminate:` first. winit's delegate has no such
//! method, so the application ended without the window's question about
//! unsaved changes. [`hold_quit`] gives the delegate that method: while
//! leaving would lose work ([`crate::leaving`]) it keeps the application
//! and asks the window to close instead, as its close button does, so the
//! window asks or waits; otherwise the application ends at once.

use std::sync::OnceLock;

use eframe::egui;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{sel, MainThreadMarker};
use objc2_app_kit::{NSApplication, NSApplicationTerminateReply};

/// The window to close in the application's place.
static WINDOW: OnceLock<egui::Context> = OnceLock::new();

/// `applicationShouldTerminate:` of the application's delegate.
extern "C-unwind" fn should_terminate(_this: *mut AnyObject, _cmd: Sel, _sender: *mut AnyObject) -> NSApplicationTerminateReply {
    if !crate::leaving::loses_work() {
        return NSApplicationTerminateReply::TerminateNow;
    }
    if let Some(ctx) = WINDOW.get() {
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close);
        ctx.request_repaint();
    }
    NSApplicationTerminateReply::TerminateCancel
}

/// Adds `applicationShouldTerminate:` to the application's delegate (where
/// it has none); the main window of `ctx` is the one it closes in the
/// application's place. Called once the event loop has made the delegate,
/// on the main thread; `terminate:` asks the delegate for the method when
/// it is sent.
pub fn hold_quit(ctx: &egui::Context) {
    let _ = WINDOW.set(ctx.clone());
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    let Some(delegate) = app.delegate() else { return };
    let object: &AnyObject = (*delegate).as_ref();
    let class: *const AnyClass = object.class();
    let method = should_terminate as extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> NSApplicationTerminateReply;
    // SAFETY: the function takes the receiver, the selector and the sender
    // and returns an NSUInteger, as the types "Q@:@" say; a method of the
    // name that the class has already stays as it is.
    unsafe {
        let imp: Imp = std::mem::transmute::<extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> NSApplicationTerminateReply, Imp>(method);
        objc2::ffi::class_addMethod(class.cast_mut(), sel!(applicationShouldTerminate:), imp, c"Q@:@".as_ptr());
    }
}
