//! SplineAirfoilDesigner: fit B-spline chains to airfoil coordinates.
//!
//! A desktop application, and a web page built from the same code
//! (packaging/web: Trunk builds it to WebAssembly for GitHub Pages).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod align;
mod app;
mod axes;
mod chain;
mod chime;
mod column;
mod compare;
#[cfg(not(target_arch = "wasm32"))]
mod crash;
mod dialogs;
mod explorer;
mod fitting;
mod fonts;
mod grid;
#[cfg(test)]
mod grid_tests;
mod history;
mod i18n;
mod job;
mod keys;
#[cfg(test)]
mod column_tests;
#[cfg(test)]
mod control_tests;
#[cfg(test)]
mod keyboard_tests;
#[cfg(test)]
mod key_owner_tests;
#[cfg(test)]
mod plot_tests;
#[cfg(test)]
mod language_sweep;
mod leaving;
mod locale;
mod log;
#[cfg(windows)]
mod logitech;
#[cfg(target_os = "macos")]
mod macos;
mod measuring;
mod menu;
mod messages;
mod mix;
mod mix_list;
mod mix_rows;
mod mix_sheet;
mod mixing;
#[cfg(test)]
mod mixing_tests;
#[cfg(test)]
mod motion_tests;
#[cfg(not(target_arch = "wasm32"))]
mod migrate;
mod motion;
mod overlays;
mod parent;
mod perf;
#[cfg(test)]
mod perf_tests;
mod plain_table;
mod plots;
mod profiles;
mod radar;
mod report;
mod runs;
mod settings;
mod sheet;
mod sidebar;
mod store;
mod theme;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod title_tests;
mod trace;
#[cfg(test)]
mod tabs_tests;
#[cfg(test)]
mod ui_tests;
#[cfg(not(target_arch = "wasm32"))]
mod update;
#[cfg(target_arch = "wasm32")]
mod web;
mod widgets;
#[cfg(test)]
mod wording_tests;
#[cfg(windows)]
mod windows_frame;
#[cfg(windows)]
mod windows_session;
#[cfg(windows)]
mod windows_wheel;

#[cfg(not(target_arch = "wasm32"))]
use eframe::egui;

/// The app's icon, `side` pixels square (none: as drawn).
#[cfg(not(target_arch = "wasm32"))]
fn icon(side: Option<u32>) -> Option<egui::IconData> {
    let image = image::load_from_memory(include_bytes!("../assets/app_icon.png")).ok()?;
    let image = side.map_or_else(|| image.clone(), |side| image.resize_exact(side, side, image::imageops::FilterType::Lanczos3)).into_rgba8();
    let (width, height) = image.dimensions();
    Some(egui::IconData { rgba: image.into_raw(), width, height })
}

/// The files named on the command line, which the app opens once it has
/// started: a project or airfoil opened from the file manager (the
/// installers register the project extensions), or
/// `SplineAirfoilDesigner wing.splineairfoil`. Each is taken as a path,
/// relative ones from the folder the app was started in; the process
/// number older macOS passes (`-psn_...`) is none.
#[cfg(not(target_arch = "wasm32"))]
fn files_to_open(args: impl IntoIterator<Item = std::ffi::OsString>) -> Vec<std::path::PathBuf> {
    args.into_iter()
        .filter(|a| !a.to_string_lossy().starts_with("-psn_"))
        .map(|a| std::path::absolute(&a).unwrap_or_else(|_| a.into()))
        .collect()
}

/// From now on a DLL loaded by its bare name is one of Windows' own, never
/// one that lies beside the program (in a Downloads folder, a stranger's).
/// Those the program is linked with are loaded before `main`: build.rs has
/// the same rule for them.
#[cfg(windows)]
fn dlls_of_windows_only() {
    #[link(name = "kernel32")]
    extern "system" {
        fn SetDefaultDllDirectories(flags: u32) -> i32;
    }
    const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;
    // SAFETY: a flag Windows knows since version 8; nothing is read or
    // written.
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    #[cfg(windows)]
    dlls_of_windows_only();
    // Every panic is written down, from the start.
    crash::record_panics(crash::file());
    // A panic on this thread, the window's, ends the app: it is told once
    // the window is gone (or where it never opened), and the app ends as it
    // would have.
    let ended = std::panic::catch_unwind(open_window).unwrap_or_else(|panic| {
        crash::panicked(&*panic);
        std::panic::resume_unwind(panic)
    });
    // So does an error of the window, such as the graphics driver's.
    if let Err(error) = &ended {
        crash::failed(&error.to_string(), crash::file());
    }
    ended
}

/// Carries the files of the app's earlier name over, then opens the window
/// with the files of the command line and runs it until it closes.
#[cfg(not(target_arch = "wasm32"))]
fn open_window() -> eframe::Result {
    // Before eframe opens its own state and the app its settings.
    migrate::carry_over(&migrate::files());
    let files = files_to_open(std::env::args_os().skip(1));
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(spline_airfoil_designer::APP_NAME)
        .with_app_id(store::APP_ID)
        .with_maximized(true)
        .with_min_inner_size(theme::size::MIN_WINDOW)
        .with_drag_and_drop(true);
    if let Some(icon) = icon(None) {
        viewport = viewport.with_icon(icon);
    }
    // An AppImage has a menu entry of its own (packaging/linux/AppRun), which
    // names the window's id. Set as the window is made, it leaves eframe's
    // state in the folder of the app's id.
    let entry = std::env::var("SPLINE_AIRFOIL_DESIGNER_WINDOW_ID").ok();
    let window_builder = entry.map(|id| -> eframe::WindowBuilderHook { Box::new(move |window| window.with_app_id(id)) });
    let options = eframe::NativeOptions { viewport, window_builder, persist_window: false, ..Default::default() };
    eframe::run_native(
        spline_airfoil_designer::APP_NAME,
        options,
        Box::new(move |cc| {
            // Cmd+Q, Quit in the Dock and logging out close the window,
            // which asks, where leaving would lose work.
            #[cfg(target_os = "macos")]
            macos::hold_quit(&cc.egui_ctx);
            // So does the end of a Windows session (signing out, restarting).
            #[cfg(windows)]
            if let Some(window) = parent::window_of(cc) {
                windows_session::install(window, leaving::loses_work);
                windows_frame::install(window, &cc.egui_ctx);
            }
            let mut app = app::App::new(cc);
            // As files dropped together open: the projects among them,
            // else the airfoils, one alone or several in the load window.
            if !files.is_empty() {
                app.open_airfoil_paths(&files);
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    /// No file beside the program is taken for a DLL of Windows, neither
    /// for one the program is linked with nor for one loaded by its bare
    /// name later. The tests' own program, linked as the app is, runs once
    /// more from a folder with such files in it.
    #[cfg(windows)]
    #[test]
    fn no_dll_beside_the_program_is_loaded() {
        #[link(name = "kernel32")]
        extern "system" {
            fn LoadLibraryW(name: *const u16) -> isize;
            fn SetErrorMode(mode: u32) -> u32;
        }
        const COPY: &str = "SPLINE_AIRFOIL_DESIGNER_DLL_TEST";
        // A DLL of Windows that the program is not linked with.
        const LATER: &str = "cabinet.dll";
        if std::env::var_os(COPY).is_some() {
            super::dlls_of_windows_only();
            let name: Vec<u16> = LATER.encode_utf16().chain([0]).collect();
            // SAFETY: the name ends in a null.
            assert_ne!(unsafe { LoadLibraryW(name.as_ptr()) }, 0, "{LATER}: {}", std::io::Error::last_os_error());
            return;
        }
        let folder = tempfile::tempdir().unwrap();
        let copy = folder.path().join("copy.exe");
        std::fs::copy(std::env::current_exe().unwrap(), &copy).unwrap();
        for name in ["dwmapi.dll", "uxtheme.dll", "hid.dll", "cfgmgr32.dll", "opengl32.dll", "mmdevapi.dll", LATER] {
            std::fs::write(folder.path().join(name), "no program code").unwrap();
        }
        // SAFETY: a file that is no program is an error, here and in the
        // copy, not a message box of the system.
        unsafe { SetErrorMode(0x8003) };
        let ran = std::process::Command::new(&copy).args(["--exact", "tests::no_dll_beside_the_program_is_loaded"]).env(COPY, "1").output().unwrap();
        assert!(ran.status.success(), "{:?}\n{}", ran.status, String::from_utf8_lossy(&ran.stdout));
        assert!(String::from_utf8_lossy(&ran.stdout).contains("1 passed"), "the copy ran no test");
    }

    /// The command line's files are paths, made absolute; the process
    /// number of older macOS is passed over.
    #[test]
    fn files_on_the_command_line_are_opened() {
        let here = std::env::current_dir().unwrap();
        let absolute = here.join("library.asfproj");
        let args = ["wing.splineairfoil".into(), "-psn_0_12345".into(), absolute.clone().into_os_string()];
        assert_eq!(super::files_to_open(args), [here.join("wing.splineairfoil"), absolute]);
        assert!(super::files_to_open(Vec::<std::ffi::OsString>::new()).is_empty());
    }
}

/// The web page: the app in the page's canvas (crates/spline-airfoil-designer-gui/index.html).
#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::JsCast;

    wasm_bindgen_futures::spawn_local(async {
        let document = web_sys::window().and_then(|w| w.document()).expect("a web page");
        let canvas: web_sys::HtmlCanvasElement =
            document.get_element_by_id("app").expect("the page has a canvas with id app").unchecked_into();
        let runner = eframe::WebRunner::new();
        web::keep_runner(runner.clone());
        web::work_offline();
        let started = runner.start(canvas, eframe::WebOptions::default(), Box::new(|cc| Ok(Box::new(app::App::new(cc))))).await;
        // Replace the loading text with the app, or with what went wrong.
        if let Some(loading) = document.get_element_by_id("loading") {
            match started {
                Ok(()) => loading.remove(),
                Err(e) => {
                    // In the user's language, also where the app did not
                    // get as far as setting it.
                    crate::i18n::set_language(crate::i18n::Language::from_value(&crate::store::Store::open().string("ui/language", "system")));
                    loading.set_text_content(Some(&crate::i18n::tf("actions-could-not-start", &[("error", format!("{e:?}").into())])));
                }
            }
        }
    });
}
