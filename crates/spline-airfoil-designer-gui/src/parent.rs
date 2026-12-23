//! The main window as the owner of the native file pickers: Windows shows
//! an owned dialog over its owner and keeps it in front. The browser has no
//! native window or clipboard access by name: there the functions below do
//! without.

#[cfg(not(target_arch = "wasm32"))]
pub use native::*;
#[cfg(target_arch = "wasm32")]
pub use web::*;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::path::PathBuf;

    use raw_window_handle::{
        DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle, WindowHandle,
    };
    use rfd::FileDialog;

    use crate::app::App;

    /// The main window's handles, taken when the app starts. The window lives
    /// as long as the app, so the handles stay valid.
    pub struct ParentWindow {
        window: RawWindowHandle,
        display: RawDisplayHandle,
    }

    impl ParentWindow {
        /// The main window's handles, or none where there is no native window.
        pub fn of(cc: &eframe::CreationContext<'_>) -> Option<Self> {
            let window = cc.window_handle().ok()?.as_raw();
            let display = cc.display_handle().ok()?.as_raw();
            Some(ParentWindow { window, display })
        }
    }

    impl HasWindowHandle for ParentWindow {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            // SAFETY: the main window outlives the app that holds this handle.
            Ok(unsafe { WindowHandle::borrow_raw(self.window) })
        }
    }

    impl HasDisplayHandle for ParentWindow {
        fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
            // SAFETY: as above, the display outlives the app.
            Ok(unsafe { DisplayHandle::borrow_raw(self.display) })
        }
    }

    /// The main window's handle on Windows, where there is one.
    #[cfg(windows)]
    pub fn window_of(cc: &eframe::CreationContext<'_>) -> Option<isize> {
        match cc.window_handle().ok()?.as_raw() {
            RawWindowHandle::Win32(window) => Some(window.hwnd.get()),
            _ => None,
        }
    }

    /// A native file picker owned by the main window, if there is one.
    pub fn file_dialog(parent: Option<&ParentWindow>) -> FileDialog {
        match parent {
            Some(parent) => FileDialog::new().set_parent(parent),
            None => FileDialog::new(),
        }
    }

    /// The user's home folder, where the file pickers start with no better
    /// folder known.
    pub fn home() -> PathBuf {
        dirs::home_dir().unwrap_or_default()
    }

    /// Puts `text` on the clipboard. Under test it is handed to the
    /// toolkit, which the test reads: a test leaves the clipboard of the
    /// computer it runs on alone.
    pub fn copy_text(ctx: &eframe::egui::Context, text: String) -> Result<(), String> {
        if cfg!(test) {
            #[cfg(test)]
            if REFUSED.get() {
                return Err(clipboard_refused(arboard::Error::ClipboardOccupied));
            }
            ctx.copy_text(text);
            return Ok(());
        }
        arboard::Clipboard::new().and_then(|mut c| c.set_text(text)).map_err(clipboard_refused)
    }

    /// The text read, empty where the clipboard holds none.
    fn text_or_why(read: Result<String, arboard::Error>) -> Result<String, String> {
        match read {
            Err(arboard::Error::ContentNotAvailable) => Ok(String::new()),
            read => read.map_err(clipboard_refused),
        }
    }

    /// Why the clipboard could not be used.
    fn clipboard_refused(error: arboard::Error) -> String {
        match error {
            arboard::Error::ClipboardOccupied => crate::i18n::t("actions-clipboard-in-use"),
            e => spline_airfoil_designer::said::system(&e.to_string()),
        }
    }

    #[cfg(test)]
    thread_local! {
        /// The clipboard of a test, its files and its text: a test does
        /// not read the clipboard of the computer it runs on.
        pub static CLIPBOARD: std::cell::RefCell<(Vec<PathBuf>, String)> = const { std::cell::RefCell::new((Vec::new(), String::new())) };
    }

    #[cfg(test)]
    thread_local! {
        /// Whether a test's system refuses what the window asks of it: a
        /// text for the clipboard, a web address to open.
        pub static REFUSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    #[cfg(test)]
    pub fn clipboard() -> Result<(Vec<PathBuf>, String), String> {
        Ok(CLIPBOARD.with_borrow(Clone::clone))
    }

    /// The files on the clipboard, or its text where it holds none, empty
    /// where it holds no text either; why not, where it cannot be read.
    #[cfg(not(test))]
    pub fn clipboard() -> Result<(Vec<PathBuf>, String), String> {
        let mut clipboard = arboard::Clipboard::new().map_err(clipboard_refused)?;
        match clipboard.get().file_list() {
            Ok(files) if !files.is_empty() => Ok((files, String::new())),
            _ => Ok((Vec::new(), text_or_why(clipboard.get_text())?)),
        }
    }

    impl App {
        /// A native file picker in front of the main window, centred on it.
        pub fn file_dialog(&self) -> FileDialog {
            file_dialog(self.parent.as_ref())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::text_or_why;

        /// A clipboard that holds no text reads as empty; one that cannot
        /// be read says why.
        #[test]
        fn a_clipboard_that_cannot_be_read_says_why() {
            assert_eq!(text_or_why(Ok("0 1".into())), Ok("0 1".into()));
            assert_eq!(text_or_why(Err(arboard::Error::ContentNotAvailable)), Ok(String::new()));
            assert_eq!(text_or_why(Err(arboard::Error::ClipboardOccupied)), Err("Another program is using the clipboard".into()));
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    /// Puts `text` on the clipboard (through the page). A page not served
    /// over https has none.
    pub fn copy_text(ctx: &eframe::egui::Context, text: String) -> Result<(), String> {
        if !web_sys::window().is_some_and(|w| w.is_secure_context()) {
            return Err(crate::i18n::t("actions-web-no-clipboard"));
        }
        ctx.copy_text(text);
        Ok(())
    }
}
