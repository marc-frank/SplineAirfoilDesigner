//! Settings kept between sessions: recent files, dialog choices, theme,
//! motion, the panels, the plot display choices, the sidebar's fit settings
//! (sweeps start off) and the run log's column order.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use eframe::egui;
use serde_json::{json, Map, Value};

/// The app's id: the folder of its settings and of eframe's own state
/// (crate::migrate), and the window's (Wayland's app_id, the name of the
/// Linux .desktop file; an AppImage's window has the id of its own entry).
#[cfg(not(target_arch = "wasm32"))]
pub const APP_ID: &str = "SplineAirfoilDesigner";

/// The settings of the app whose id is `app_id`: a file in the user's
/// configuration folder.
#[cfg(not(target_arch = "wasm32"))]
pub fn settings_file(app_id: &str) -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join(app_id).join("settings.json"))
}

/// The local storage key of the browser version's settings. It keeps the
/// app's earlier name (Airfoil Spline Fitter, up to 0.2.1): local storage
/// belongs to the site, which the new address shares
/// (marc-frank.github.io), so the page finds the settings kept under the
/// old one, and nobody sees the key.
#[cfg(target_arch = "wasm32")]
const WEB_KEY: &str = "AirfoilSplineFitter.settings";

/// How many recent files are kept.
const RECENT_FILES: usize = 10;

/// What went wrong with the settings kept, for the message log.
pub enum Trouble {
    /// They cannot be read now, so nothing is written over them.
    NotRead(std::io::Error),
    NotWritten(String),
    /// What was there is no settings: put aside under this name.
    PutAside(String),
}

/// A small JSON file in the user's configuration folder (the page's local
/// storage in the browser). Several windows of the app (tabs of the
/// browser) share it: each keeps the values it read at its start and those
/// it set, and writes only the values it changed into the file as it is
/// then ([`Self::save`]); the recent files are taken from the file before
/// each change of theirs.
pub struct Store {
    path: Option<PathBuf>,
    values: Map<String, Value>,
    /// The values this window changed and has not written yet.
    changed: BTreeSet<String>,
    /// What to say of the file ([`Self::take_troubles`]).
    troubles: Vec<Trouble>,
    /// The last write failed, and it was said.
    failing: bool,
    /// Inside `set_many`: the values are written once, at its end.
    holding: bool,
    /// How many times the values were written (under test, would have
    /// been): each write is the whole file, in the frame.
    pub writes: usize,
}

/// A path as the user knows it: a file the browser keeps
/// (`fsa/<id>/<name>`, crate::web) by its name.
pub fn shown_path(path: &str) -> &str {
    match path.strip_prefix("fsa/") {
        Some(rest) => rest.split_once('/').map_or(rest, |(_, name)| name),
        None => path,
    }
}

/// The text of the settings kept at `path`; `None` where there are none.
#[cfg(not(target_arch = "wasm32"))]
fn read_kept(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        read => read.map(Some),
    }
}

#[cfg(target_arch = "wasm32")]
fn read_kept(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    Ok(crate::web::load_settings(&path.to_string_lossy()).map(String::into_bytes))
}

/// Puts the settings kept at `path`, whose text is `text`, aside at `aside`.
#[cfg(not(target_arch = "wasm32"))]
fn put_aside(path: &Path, aside: &Path, _text: &[u8]) -> std::io::Result<()> {
    std::fs::rename(path, aside)
}

#[cfg(target_arch = "wasm32")]
fn put_aside(path: &Path, aside: &Path, text: &[u8]) -> std::io::Result<()> {
    crate::web::save_settings(&aside.to_string_lossy(), &String::from_utf8_lossy(text))
        .and_then(|()| crate::web::remove_settings(&path.to_string_lossy()))
        .map_err(std::io::Error::other)
}

#[cfg(not(target_arch = "wasm32"))]
fn write_kept(path: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        // Where it cannot be made, the write says why.
        let _ = std::fs::create_dir_all(dir);
    }
    spline_airfoil_designer::project::write_whole(path, text.as_bytes(), false).map_err(|e| e.0)
}

#[cfg(target_arch = "wasm32")]
fn write_kept(path: &Path, text: &str) -> Result<(), String> {
    crate::web::save_settings(&path.to_string_lossy(), text)
}

/// What tells a recent file from another: its path, in lower case where the
/// system's file names do not tell case apart (Windows, macOS).
fn recent_key(path: &str) -> String {
    if cfg!(any(windows, target_os = "macos")) {
        path.to_lowercase()
    } else {
        path.to_string()
    }
}

impl Store {
    pub fn open() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let path = settings_file(APP_ID);
        #[cfg(target_arch = "wasm32")]
        let path = Some(PathBuf::from(WEB_KEY));
        Self::at(path.filter(|_| !cfg!(test)))
    }

    /// The settings kept at `path`; without one, kept nowhere.
    fn at(path: Option<PathBuf>) -> Self {
        let mut store = Store { path, values: Map::new(), changed: BTreeSet::new(), troubles: Vec::new(), failing: false, holding: false, writes: 0 };
        match store.read() {
            Ok(kept) => store.values = kept.unwrap_or_default(),
            Err(e) => store.fails(Trouble::NotRead(e)),
        }
        store
    }

    /// The settings as they are kept now; `None` where there are none. A
    /// text that is no settings (cut short, or damaged) is put aside
    /// (`settings.json.bad`), as nothing is read of it and the next write
    /// would lose it.
    fn read(&mut self) -> std::io::Result<Option<Map<String, Value>>> {
        let Some(path) = &self.path else { return Ok(None) };
        let Some(text) = read_kept(path)? else { return Ok(None) };
        if let Ok(kept) = serde_json::from_slice(&text) {
            return Ok(Some(kept));
        }
        let mut aside = path.clone().into_os_string();
        aside.push(".bad");
        let aside = PathBuf::from(aside);
        put_aside(path, &aside, &text)?;
        let name = aside.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.troubles.push(Trouble::PutAside(name));
        Ok(None)
    }

    /// Writes the values this window changed into the settings as they are
    /// kept now, which another window may have written since; where none
    /// are kept, all the values this window has. Settings that cannot be
    /// read are not written over: what changed is written with the next
    /// change, once they can.
    fn save(&mut self) {
        if self.holding || self.changed.is_empty() {
            return;
        }
        self.writes += 1;
        let Some(path) = self.path.clone() else { return self.changed.clear() };
        let written = self.read().map_err(Trouble::NotRead).and_then(|kept| {
            let mut kept = kept.unwrap_or_else(|| self.values.clone());
            for key in &self.changed {
                match self.values.get(key) {
                    Some(value) => kept.insert(key.clone(), value.clone()),
                    None => kept.remove(key),
                };
            }
            write_kept(&path, &Value::Object(kept).to_string()).map_err(Trouble::NotWritten)
        });
        match written {
            Ok(()) => {
                self.changed.clear();
                self.failing = false;
            }
            Err(trouble) => self.fails(trouble),
        }
    }

    /// Notes that the settings could not be read or written: said once,
    /// not at every change until a write succeeds.
    fn fails(&mut self, trouble: Trouble) {
        if !std::mem::replace(&mut self.failing, true) {
            self.troubles.push(trouble);
        }
    }

    /// What went wrong with the settings since this was last asked.
    pub fn take_troubles(&mut self) -> Vec<Trouble> {
        std::mem::take(&mut self.troubles)
    }

    /// Sets several values with one write of the file, not one each.
    pub fn set_many(&mut self, set: impl FnOnce(&mut Store)) {
        let held = std::mem::replace(&mut self.holding, true);
        set(self);
        self.holding = held;
        self.save();
    }

    /// Sets a value: one that is as it was is not changed, so that it is
    /// not written over another window's.
    fn set(&mut self, key: &str, value: Value) {
        if self.values.get(key) != Some(&value) {
            self.values.insert(key.into(), value);
            self.changed.insert(key.into());
            self.save();
        }
    }

    pub fn string(&self, key: &str, default: &str) -> String {
        self.values.get(key).and_then(Value::as_str).unwrap_or(default).to_string()
    }

    pub fn set_string(&mut self, key: &str, value: &str) {
        self.set(key, json!(value));
    }

    pub fn int(&self, key: &str, default: i64) -> i64 {
        self.values.get(key).and_then(Value::as_i64).unwrap_or(default)
    }

    pub fn set_int(&mut self, key: &str, value: i64) {
        self.set(key, json!(value));
    }

    /// The size kept under `key` of a part of the window: what its rule was
    /// dragged to; none, its default.
    pub fn size(&self, key: &str) -> Option<f32> {
        Some(self.float(key, -1.0) as f32).filter(|size| *size > 0.0)
    }

    /// Gives `size`, kept under `key`, what was done to `rule`, the rule
    /// that sizes a part of the window ([`crate::widgets::drag_rule`]):
    /// dragged, `dragged_to` of the pointer, kept once it is let go; a
    /// double-click puts the default back.
    pub fn follow_rule(&mut self, key: &str, size: &mut Option<f32>, rule: &egui::Response, dragged_to: impl FnOnce(egui::Pos2) -> f32) {
        if rule.double_clicked() {
            *size = None;
            self.set_float(key, -1.0);
        } else if let Some(at) = rule.interact_pointer_pos().filter(|_| rule.dragged_by(egui::PointerButton::Primary)) {
            *size = Some(dragged_to(at));
        } else if let Some(size) = size.filter(|_| rule.drag_stopped()) {
            self.set_float(key, f64::from(size));
        }
    }

    pub fn float(&self, key: &str, default: f64) -> f64 {
        self.values.get(key).and_then(Value::as_f64).unwrap_or(default)
    }

    pub fn set_float(&mut self, key: &str, value: f64) {
        self.set(key, json!(value));
    }

    /// A stored JSON value as it is.
    pub fn value(&self, key: &str) -> Option<&Value> {
        self.values.get(key)
    }

    pub fn set_value(&mut self, key: &str, value: Value) {
        self.set(key, value);
    }

    pub fn bool(&self, key: &str, default: bool) -> bool {
        self.values.get(key).and_then(Value::as_bool).unwrap_or(default)
    }

    pub fn set_bool(&mut self, key: &str, value: bool) {
        self.set(key, json!(value));
    }

    /// Forgets a value (a key a newer one replaced).
    pub fn remove(&mut self, key: &str) {
        if self.values.remove(key).is_some() {
            self.changed.insert(key.into());
            self.save();
        }
    }

    /// The recent files, newest first ([`RECENT_FILES`] at most).
    pub fn recent_files(&self) -> Vec<String> {
        match self.values.get("recent_files") {
            Some(Value::Array(items)) => items.iter().filter_map(|v| v.as_str().map(String::from)).collect(),
            Some(Value::String(s)) => vec![s.clone()],
            _ => vec![],
        }
    }

    /// Takes the recent files as they are kept now, another window's among
    /// them, before they change; not where this window's own change is not
    /// written yet.
    fn refresh_recent(&mut self) {
        if self.changed.contains("recent_files") {
            return;
        }
        if let Ok(Some(mut kept)) = self.read() {
            match kept.remove("recent_files") {
                Some(files) => self.values.insert("recent_files".into(), files),
                None => self.values.remove("recent_files"),
            };
        }
    }

    pub fn set_recent_files(&mut self, files: &[String]) {
        #[cfg(target_arch = "wasm32")]
        crate::web::forget_others(files);
        self.set("recent_files", json!(files));
    }

    /// Puts a path at the top of the recent files (at most ten).
    pub fn add_recent(&mut self, path: &Path) {
        self.add_recents([path]);
    }

    /// Puts files at the top of the recent files, the first on top, as
    /// [`Self::add_recent`] of each from the last to the first would: the
    /// ten files listed are worked out once.
    pub fn add_recents<'a>(&mut self, paths: impl IntoIterator<Item = &'a Path>) {
        let mut files: Vec<String> = Vec::new();
        let mut keys = std::collections::HashSet::new();
        // The browser can reopen only files it was allowed to keep.
        let kept = paths.into_iter().filter(|path| !cfg!(target_arch = "wasm32") || path.starts_with("fsa/"));
        let new = kept.map(|path| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()).to_string_lossy().into_owned());
        let mut new = new.peekable();
        if new.peek().is_none() {
            return;
        }
        self.refresh_recent();
        for full in new.chain(self.recent_files()) {
            if files.len() == RECENT_FILES {
                break;
            }
            if keys.insert(recent_key(&full)) {
                files.push(full);
            }
        }
        self.set_recent_files(&files);
    }

    pub fn remove_recent(&mut self, path: &str) {
        self.refresh_recent();
        let key = recent_key(path);
        let files: Vec<String> = self.recent_files().into_iter().filter(|f| recent_key(f) != key).collect();
        self.set_recent_files(&files);
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    /// The settings are written whole before they take the place of those
    /// kept, so a write cut off cannot leave a file that does not parse and
    /// reads as every setting at its default (review finding 198).
    #[test]
    fn the_settings_file_is_replaced_whole() {
        let dir = tempfile::tempdir().unwrap();
        let (path, kept) = (dir.path().join("settings.json"), dir.path().join("kept"));
        std::fs::write(&path, "{}").unwrap();
        std::fs::hard_link(&path, &kept).unwrap();
        let mut store = at(&path);
        store.set_string("theme", "dark");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"theme\":\"dark\"}");
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), "{}", "the old file was not written into");
    }

    fn at(path: &Path) -> Store {
        Store::at(Some(path.to_path_buf()))
    }

    /// What it says went wrong, by kind.
    fn said(store: &mut Store) -> Vec<&'static str> {
        let kind = |t: &Trouble| match t {
            Trouble::NotRead(_) => "not read",
            Trouble::NotWritten(_) => "not written",
            Trouble::PutAside(name) => {
                assert_eq!(name, "settings.json.bad");
                "put aside"
            }
        };
        store.take_troubles().iter().map(kind).collect()
    }

    /// Two windows of the app keep the settings in one file: each writes
    /// the values it changed and leaves the other's, and the recent files
    /// are those of both (review finding 187).
    #[test]
    fn two_windows_keep_each_other_s_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let file = |name: &str| dir.path().join(name);
        let mut first = at(&path);
        first.set_many(|s| {
            s.set_bool("display/curve", true);
            s.set_bool("display/knots", true);
            s.set_string("old", "1");
        });
        first.add_recent(&file("a.dat"));
        let mut second = at(&path);
        first.set_string("ui/language", "de");
        first.add_recent(&file("b.dat"));
        first.set_bool("display/knots", false);
        first.remove("old");
        // A display choice of the other window, written with its others.
        second.set_many(|s| {
            s.set_bool("display/curve", false);
            s.set_bool("display/knots", true);
        });
        second.add_recent(&file("c.dat"));
        first.remove_recent(&file("a.dat").to_string_lossy());
        let next = at(&path);
        assert_eq!(next.string("ui/language", ""), "de");
        assert_eq!((next.bool("display/curve", true), next.bool("display/knots", true)), (false, false));
        assert_eq!(next.value("old"), None);
        let recent: Vec<String> = ["c.dat", "b.dat"].map(|n| file(n).to_string_lossy().into_owned()).to_vec();
        assert_eq!(next.recent_files(), recent);
        assert!(second.bool("display/knots", false), "a window keeps its own choices while it is open");
    }

    /// Settings that cannot be read as such are put aside, not written
    /// over.
    #[test]
    fn a_broken_settings_file_is_put_aside() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, "{\"theme/mode\":\"dark\",\"rec").unwrap();
        let mut store = at(&path);
        store.set_string("ui/language", "de");
        assert_eq!(said(&mut store), ["put aside"]);
        assert_eq!(std::fs::read_to_string(dir.path().join("settings.json.bad")).unwrap(), "{\"theme/mode\":\"dark\",\"rec");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"ui/language\":\"de\"}");
    }

    /// Settings that cannot be read now (another program holds the file;
    /// here a folder stands in its place) are not written over; what
    /// changed meanwhile is written once they can.
    #[test]
    fn settings_that_cannot_be_read_are_not_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let (path, held) = (dir.path().join("settings.json"), dir.path().join("held"));
        std::fs::create_dir(&path).unwrap();
        let mut store = at(&path);
        store.set_string("ui/language", "de");
        store.set_bool("naca_closed_te", false);
        assert_eq!(said(&mut store), ["not read"], "said once");
        assert!(path.is_dir());
        std::fs::rename(&path, &held).unwrap();
        std::fs::write(&path, "{\"theme/mode\":\"dark\"}").unwrap();
        store.set_int("naca_points", 41);
        let next = at(&path);
        assert_eq!((next.string("theme/mode", ""), next.string("ui/language", ""), next.int("naca_points", 0)), ("dark".into(), "de".into(), 41));
        // Said again when it fails again.
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        store.set_int("naca_points", 42);
        assert_eq!(said(&mut store), ["not read"]);
    }

    /// Two files whose names differ only in case are two files where the
    /// system's file names tell case apart, and one on Windows and macOS.
    #[test]
    fn recent_files_differ_by_case_where_files_do() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = at(&dir.path().join("settings.json"));
        let [upper, lower] = ["E387.dat", "e387.dat"].map(|n| dir.path().join(n).to_string_lossy().into_owned());
        store.add_recents([std::path::Path::new(&upper)]);
        store.add_recents([std::path::Path::new(&lower)]);
        let one = cfg!(any(windows, target_os = "macos"));
        assert_eq!(store.recent_files(), if one { vec![lower.clone()] } else { vec![lower.clone(), upper.clone()] });
        store.remove_recent(&upper);
        assert_eq!(store.recent_files(), if one { vec![] } else { vec![lower] });
    }
}
