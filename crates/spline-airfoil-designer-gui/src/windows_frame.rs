//! The main window's title bar on Windows, which the app draws itself
//! (`title_bar.rs`). The window stays an ordinary one of Windows, with its
//! shadow, its animations and its borders; its procedure gives the strip
//! of the system's title bar to the app (WM_NCCALCSIZE) and says what each
//! place of the app's bar is (WM_NCHITTEST): the empty bar is a title bar,
//! which Windows moves, snaps, maximizes at a double click and opens the
//! window's menu on, and the three window buttons are Windows' own, so
//! Windows 11 shows its snap layouts over Maximize. A press on what Windows
//! holds does not reach egui: the buttons' look and what they do is here.

use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use eframe::egui;

const WM_NCDESTROY: u32 = 0x0082;
const WM_NCCALCSIZE: u32 = 0x0083;
const WM_NCHITTEST: u32 = 0x0084;
const WM_NCMOUSEMOVE: u32 = 0x00A0;
const WM_NCLBUTTONDOWN: u32 = 0x00A1;
const WM_NCLBUTTONUP: u32 = 0x00A2;
const WM_NCLBUTTONDBLCLK: u32 = 0x00A3;
const WM_NCRBUTTONDOWN: u32 = 0x00A4;
const WM_NCMOUSELEAVE: u32 = 0x02A2;
const WM_SYSCOMMAND: u32 = 0x0112;

const HTCLIENT: u32 = 1;
const HTCAPTION: u32 = 2;
const HTTOP: u32 = 12;

const GWLP_WNDPROC: i32 = -4;
const SM_CYSIZEFRAME: i32 = 33;
const SM_CXPADDEDBORDER: i32 = 92;

/// A button of the window, by its number among Windows' places of a window
/// (HTMINBUTTON, HTMAXBUTTON, HTCLOSE).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Button {
    Minimize = 8,
    Maximize = 9,
    Close = 20,
}

impl Button {
    const ALL: [Button; 3] = [Button::Minimize, Button::Maximize, Button::Close];

    fn of(place: usize) -> Option<Button> {
        Self::ALL.into_iter().find(|b| *b as usize == place)
    }

    /// The command of the window's menu that the button gives.
    fn command(self, maximized: bool) -> usize {
        match self {
            Button::Minimize => 0xF020,
            Button::Maximize if maximized => 0xF120,
            Button::Maximize => 0xF030,
            Button::Close => 0xF060,
        }
    }
}

/// Where the parts of the bar are, in pixels of the window's inside.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Places {
    pub bar: Rect,
    pub buttons: [(Option<Button>, Rect); 3],
    /// What of the bar takes the pointer itself: its menus, its icons.
    pub controls: Vec<Rect>,
}

/// From (x, y) to (x, y), the end left out.
pub type Rect = [i32; 4];

fn holds(rect: Rect, [x, y]: [i32; 2]) -> bool {
    (rect[0]..rect[2]).contains(&x) && (rect[1]..rect[3]).contains(&y)
}

impl Places {
    /// What stands at `at`: a button, a control's place (the inside of the
    /// window), the bar to hold the window by, or its upper `edge` pixels
    /// to size it by.
    fn at(&self, at: [i32; 2], edge: i32) -> u32 {
        if at[1] < edge && holds(self.bar, at) {
            return HTTOP;
        }
        if let Some((Some(button), _)) = self.buttons.iter().find(|(_, rect)| holds(*rect, at)) {
            return *button as u32;
        }
        if holds(self.bar, at) && !self.controls.iter().any(|&rect| holds(rect, at)) {
            return HTCAPTION;
        }
        HTCLIENT
    }
}

static PLACES: Mutex<Option<Places>> = Mutex::new(None);
/// The button under the pointer, by its number (0: none), and whether it
/// is pressed.
static UNDER: AtomicU32 = AtomicU32::new(0);
static PRESSED: AtomicU32 = AtomicU32::new(0);
/// The procedure the window had.
static HAD: AtomicIsize = AtomicIsize::new(0);
static CONTEXT: OnceLock<egui::Context> = OnceLock::new();

/// Says where the parts of the bar are, as this frame drew them.
pub fn set_places(places: Places) {
    *PLACES.lock().unwrap() = Some(places);
}

/// Whether the pointer is over `button`, and whether it is pressed.
pub fn state(button: Button) -> (bool, bool) {
    let under = UNDER.load(Relaxed) == button as u32;
    (under, under && PRESSED.load(Relaxed) == button as u32)
}

#[repr(C)]
struct TrackMouseEventArgs {
    size: u32,
    flags: u32,
    hwnd: isize,
    hover: u32,
}

#[repr(C)]
struct MonitorInfo {
    size: u32,
    monitor: Rect,
    work: Rect,
    flags: u32,
}

#[repr(C)]
struct AppBarData {
    size: u32,
    hwnd: isize,
    message: u32,
    edge: u32,
    rect: Rect,
    lparam: isize,
}

#[link(name = "user32")]
extern "system" {
    #[cfg(target_pointer_width = "64")]
    fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
    #[cfg(target_pointer_width = "32")]
    fn SetWindowLongW(hwnd: isize, index: i32, value: isize) -> isize;
    fn CallWindowProcW(procedure: isize, hwnd: isize, message: u32, wparam: usize, lparam: isize) -> isize;
    fn PostMessageW(hwnd: isize, message: u32, wparam: usize, lparam: isize) -> i32;
    fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, width: i32, height: i32, flags: u32) -> i32;
    fn IsZoomed(hwnd: isize) -> i32;
    fn ScreenToClient(hwnd: isize, point: *mut [i32; 2]) -> i32;
    fn GetDpiForWindow(hwnd: isize) -> u32;
    fn GetSystemMetricsForDpi(index: i32, dpi: u32) -> i32;
    fn TrackMouseEvent(args: *mut TrackMouseEventArgs) -> i32;
    fn MonitorFromWindow(hwnd: isize, flags: u32) -> isize;
    fn GetMonitorInfoW(monitor: isize, info: *mut MonitorInfo) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn SHAppBarMessage(message: u32, data: *mut AppBarData) -> usize;
}

/// Sets the window's procedure, giving the one it had.
unsafe fn set_procedure(hwnd: isize, procedure: isize) -> isize {
    #[cfg(target_pointer_width = "64")]
    return SetWindowLongPtrW(hwnd, GWLP_WNDPROC, procedure);
    #[cfg(target_pointer_width = "32")]
    return SetWindowLongW(hwnd, GWLP_WNDPROC, procedure);
}

/// Gives the title bar of the main window `hwnd` to the app, whose frames
/// `ctx` draws.
pub fn install(hwnd: isize, ctx: &egui::Context) {
    const NOSIZE_NOMOVE_NOZORDER_NOACTIVATE_FRAMECHANGED: u32 = 0x1 | 0x2 | 0x4 | 0x10 | 0x20;
    let _ = CONTEXT.set(ctx.clone());
    // SAFETY: `hwnd` is a window of this thread that outlives this call; the
    // procedure it had is called for every message until it is destroyed.
    unsafe {
        HAD.store(set_procedure(hwnd, procedure as *const () as isize), Relaxed);
        SetWindowPos(hwnd, 0, 0, 0, 0, 0, NOSIZE_NOMOVE_NOZORDER_NOACTIVATE_FRAMECHANGED);
    }
}

/// How thick the border is that sizes the window, outside its inside; a
/// maximized window reaches past its screen by it.
unsafe fn border(hwnd: isize) -> i32 {
    let dpi = GetDpiForWindow(hwnd);
    GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
}

/// Leaves the inside of a maximized window a pixel short of each edge of
/// its screen that a taskbar hides at: it could not come up over a window
/// that covers the edge.
unsafe fn leave_hidden_taskbars(hwnd: isize, inside: &mut Rect) {
    const NEAREST: u32 = 2;
    const GET_AUTOHIDE_BAR: u32 = 0xB;
    let mut info = MonitorInfo { size: size_of::<MonitorInfo>() as u32, monitor: [0; 4], work: [0; 4], flags: 0 };
    if GetMonitorInfoW(MonitorFromWindow(hwnd, NEAREST), &mut info) == 0 {
        return;
    }
    // Left, top, right, bottom, as in a rectangle.
    for edge in 0..4 {
        let mut data = AppBarData { size: size_of::<AppBarData>() as u32, hwnd: 0, message: 0, edge, rect: info.monitor, lparam: 0 };
        if SHAppBarMessage(GET_AUTOHIDE_BAR, &mut data) != 0 {
            inside[edge as usize] += if edge < 2 { 1 } else { -1 };
        }
    }
}

/// Has the next frame drawn, a menu or a popover open in the window closed
/// first where `press` (the pointer was pressed outside it).
fn redraw(press: bool) {
    if let Some(ctx) = CONTEXT.get() {
        if press {
            egui::Popup::close_all(ctx);
        }
        ctx.request_repaint();
    }
}

/// The pointer is over `button` now, or over none.
fn point_at(button: u32) {
    if UNDER.swap(button, Relaxed) != button {
        redraw(false);
    }
}

unsafe extern "system" fn procedure(hwnd: isize, message: u32, wparam: usize, lparam: isize) -> isize {
    let had = HAD.load(Relaxed);
    let pass = || CallWindowProcW(had, hwnd, message, wparam, lparam);
    match message {
        WM_NCCALCSIZE if wparam != 0 => {
            // SAFETY: Windows gives a rectangle to change first in what
            // `lparam` points to.
            let rect = lparam as *mut Rect;
            let top = (*rect)[1];
            let answer = pass();
            let maximized = IsZoomed(hwnd) != 0;
            (*rect)[1] = top + if maximized { border(hwnd) } else { 0 };
            if maximized {
                leave_hidden_taskbars(hwnd, &mut *rect);
            }
            answer
        }
        WM_NCHITTEST => {
            let place = pass();
            if place != HTCLIENT as isize {
                return place;
            }
            let mut at = [lparam as i16 as i32, (lparam >> 16) as i16 as i32];
            ScreenToClient(hwnd, &mut at);
            let edge = if IsZoomed(hwnd) != 0 { 0 } else { border(hwnd) / 2 };
            PLACES.lock().unwrap().as_ref().map_or(HTCLIENT, |places| places.at(at, edge)) as isize
        }
        WM_NCMOUSEMOVE => {
            const LEAVE_NONCLIENT: u32 = 0x2 | 0x10;
            let button = Button::of(wparam);
            if button.is_some() {
                TrackMouseEvent(&mut TrackMouseEventArgs { size: size_of::<TrackMouseEventArgs>() as u32, flags: LEAVE_NONCLIENT, hwnd, hover: 0 });
            }
            point_at(button.map_or(0, |b| b as u32));
            if button.is_some() { 0 } else { pass() }
        }
        WM_NCMOUSELEAVE => {
            point_at(0);
            PRESSED.store(0, Relaxed);
            pass()
        }
        // Windows would draw buttons of its own on a press.
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if Button::of(wparam).is_some() => {
            PRESSED.store(wparam as u32, Relaxed);
            redraw(true);
            0
        }
        WM_NCLBUTTONUP if Button::of(wparam).is_some() => {
            if let Some(button) = Button::of(wparam).filter(|b| PRESSED.swap(0, Relaxed) == *b as u32) {
                PostMessageW(hwnd, WM_SYSCOMMAND, button.command(IsZoomed(hwnd) != 0), 0);
            }
            redraw(false);
            0
        }
        WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN => {
            redraw(true);
            pass()
        }
        WM_NCDESTROY => {
            set_procedure(hwnd, had);
            pass()
        }
        _ => pass(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places() -> Places {
        Places {
            bar: [0, 0, 1000, 30],
            buttons: [(Some(Button::Minimize), [862, 0, 908, 30]), (Some(Button::Maximize), [908, 0, 954, 30]), (Some(Button::Close), [954, 0, 1000, 30])],
            controls: vec![[10, 0, 300, 30]],
        }
    }

    /// The empty bar holds the window, its buttons are Windows' own, its
    /// controls and what is under it are the app's, and its upper edge sizes
    /// a window that is not maximized.
    #[test]
    fn each_place_of_the_bar_is_what_it_shows() {
        let p = places();
        for (at, edge, place) in [
            ([500, 15], 4, HTCAPTION),
            ([5, 15], 4, HTCAPTION),
            ([20, 15], 4, HTCLIENT),
            ([500, 30], 4, HTCLIENT),
            ([870, 15], 4, 8),
            ([930, 15], 4, 9),
            ([999, 15], 4, 20),
            ([20, 2], 4, HTTOP),
            ([999, 0], 0, 20),
            ([20, 0], 0, HTCLIENT),
        ] {
            assert_eq!(p.at(at, edge), place, "{at:?}");
        }
    }

    /// The corners the window's own message data is read by.
    #[test]
    fn the_buttons_give_the_windows_menu_its_commands() {
        assert_eq!(Button::ALL.map(|b| b.command(false)), [0xF020, 0xF030, 0xF060]);
        assert_eq!(Button::ALL.map(|b| b.command(true)), [0xF020, 0xF120, 0xF060]);
        assert_eq!(Button::of(9), Some(Button::Maximize));
        assert_eq!(Button::of(HTCAPTION as usize), None);
    }

    /// A window of Windows given to the app: its inside reaches up to its
    /// upper edge, and the places of the bar answer for it.
    #[test]
    fn a_window_gives_its_title_bar_up() {
        #[link(name = "user32")]
        extern "system" {
            fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: isize, menu: isize, instance: isize, param: isize) -> isize;
            fn DestroyWindow(hwnd: isize) -> i32;
            fn SendMessageW(hwnd: isize, message: u32, wparam: usize, lparam: isize) -> isize;
            fn GetClientRect(hwnd: isize, rect: *mut Rect) -> i32;
            fn GetWindowRect(hwnd: isize, rect: *mut Rect) -> i32;
        }
        // With SS_NOTIFY, for a STATIC that the pointer does not pass through.
        const OVERLAPPED_WINDOW: u32 = 0x00CF_0000 | 0x100;
        let class: Vec<u16> = "STATIC".encode_utf16().chain([0]).collect();
        // SAFETY: a hidden window of this thread, destroyed at the end.
        unsafe {
            let hwnd = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), OVERLAPPED_WINDOW, 100, 100, 1000, 600, 0, 0, 0, 0);
            assert_ne!(hwnd, 0);
            let height = |hwnd| {
                let mut rect = [0; 4];
                GetClientRect(hwnd, &mut rect);
                rect[3]
            };
            let before = height(hwnd);
            install(hwnd, &egui::Context::default());
            let border = border(hwnd);
            assert_eq!(height(hwnd), 600 - border, "all but the lower border");
            assert!(height(hwnd) > before + 20, "the title bar is the app's");
            let mut outer = [0; 4];
            GetWindowRect(hwnd, &mut outer);
            set_places(places());
            let hit = |x: i32, y: i32| {
                let (x, y) = (outer[0] + border + x, outer[1] + y);
                SendMessageW(hwnd, WM_NCHITTEST, 0, ((y << 16) | (x & 0xFFFF)) as isize) as u32
            };
            assert_eq!(hit(500, 15), HTCAPTION);
            assert_eq!(hit(930, 15), Button::Maximize as u32);
            assert_eq!(hit(100, 15), HTCLIENT);
            // A press and a release on a button show it and give its command.
            SendMessageW(hwnd, WM_NCMOUSEMOVE, 9, 0);
            assert_eq!(state(Button::Maximize), (true, false));
            SendMessageW(hwnd, WM_NCLBUTTONDOWN, 9, 0);
            assert_eq!(state(Button::Maximize), (true, true));
            SendMessageW(hwnd, WM_NCLBUTTONUP, 9, 0);
            assert_eq!(state(Button::Maximize), (true, false));
            SendMessageW(hwnd, WM_NCMOUSEMOVE, HTCAPTION as usize, 0);
            assert_eq!(state(Button::Maximize), (false, false));
            DestroyWindow(hwnd);
        }
        *PLACES.lock().unwrap() = None;
    }
}
