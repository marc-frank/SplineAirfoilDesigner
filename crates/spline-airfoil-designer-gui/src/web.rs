//! The browser version's file access (packaging/web, GitHub Pages).
//!
//! A web page cannot open or write files by path. The browser's pickers
//! answer later: what they bring lands in an inbox the window empties each
//! frame. In Chrome and Edge the File System Access API (web/fs.js) gives
//! files and folders that can be written back and reopened: the app knows
//! them by the path `fsa/<id>/<name>`. Elsewhere opening uses the file
//! picker and saving hands the text to the browser as a download.

use std::cell::RefCell;

use wasm_bindgen::{JsCast, JsValue};

use crate::actions::{ReadFile, SaveAnswer, Words, Written};
use crate::i18n::tf;

/// What arrived for the window.
pub enum Incoming {
    /// Files read together: chosen together in the picker, dropped
    /// together, or the airfoil files of a folder (`folder`, its name); or
    /// a recent file alone.
    Files { files: Vec<ReadFile>, folders: Vec<String> },
    /// The clipboard's text.
    Text(String),
    /// How the writing of a file went that the browser asked the place of
    /// ([`save_text`]), in the words of the action that wrote it; also that
    /// the picker of the folder for the splines was cancelled.
    FileWritten { words: Words, written: Written },
    /// How the save `save` of the project went ([`SaveSink::number`]),
    /// whether it ended or was given up.
    ProjectSave { save: u64, answer: SaveAnswer },
    /// The file of an entry of the recent files is gone.
    Gone { path: String },
    /// Something failed.
    Failed(String),
    /// A folder was chosen to save the splines of the selected runs into
    /// (Chrome, Edge): its id with web/fs.js, its name, and the names of
    /// what is in it already.
    SaveFolder { id: String, name: String, names: Vec<String> },
    /// The splines of the selected runs were written into the folder
    /// `folder` (its name): how many, how many were skipped as there
    /// already, and the files that failed with why.
    SplinesWritten { folder: String, saved: usize, skipped: usize, failed: Vec<(String, String)> },
}

/// The path of a file or folder picked through web/fs.js.
fn fsa_path(id: &str, name: &str) -> String {
    format!("fsa/{id}/{name}")
}

/// The id in such a path.
pub fn fsa_id(path: &str) -> Option<&str> {
    path.strip_prefix("fsa/")?.split('/').next()
}

/// Whether files and folders can be written back (Chrome, Edge).
pub fn files_supported() -> bool {
    call_sync("supported", &[]).and_then(|v| v.as_bool()).unwrap_or(false)
}

fn files() -> Option<JsValue> {
    js_sys::Reflect::get(&web_sys::window()?.into(), &"splineAirfoilDesignerFiles".into()).ok().filter(|v| v.is_object())
}

fn call_sync(name: &str, args: &[JsValue]) -> Option<JsValue> {
    let files = files()?;
    let f: js_sys::Function = js_sys::Reflect::get(&files, &name.into()).ok()?.dyn_into().ok()?;
    f.apply(&files, &args.iter().collect::<js_sys::Array>()).ok()
}

/// Calls a function of web/fs.js and waits for its promise.
async fn call(name: &str, args: Vec<JsValue>) -> Result<JsValue, String> {
    let promise = call_sync(name, &args).ok_or_else(|| tf("actions-web-cannot", &[("name", name.into())]))?;
    wasm_bindgen_futures::JsFuture::from(js_sys::Promise::resolve(&promise)).await.map_err(|e| why(&e))
}

/// Why web/fs.js or the browser failed, as the app says it: the browser's
/// own words, but web/fs.js's in the active language. A failed save that
/// left a file the picker chose empty (`{ why, emptied }`) says that too.
fn why(e: &JsValue) -> String {
    if let Some(text) = e.as_string() {
        return script_text(&text);
    }
    let emptied = text_field(e, "emptied");
    if e.is_object() && !emptied.is_empty() {
        let why = script_text(&text_field(e, "why"));
        let why = format!("{}.", why.strip_suffix('.').unwrap_or(&why));
        return format!("{why} {}", left_empty(&emptied));
    }
    format!("{e:?}")
}

/// What web/fs.js says in English, in the active language.
fn script_text(text: &str) -> String {
    match text {
        "the browser did not allow writing to the folder" => crate::i18n::t("actions-web-no-write-folder"),
        _ => {
            let not_allowed = [("the browser did not allow writing ", "actions-web-no-write-file"), ("the browser did not allow reading ", "actions-web-no-read-file")];
            let said = not_allowed.iter().find_map(|(words, id)| Some(tf(id, &[("name", text.strip_prefix(words)?.into())])));
            said.unwrap_or_else(|| text.to_string())
        }
    }
}

/// What is said of a file the save picker chose, once its save did not
/// end: Chrome and Edge empty it as soon as it is chosen.
fn left_empty(name: &str) -> String {
    tf("actions-web-left-empty", &[("name", name.into())])
}

fn field(value: &JsValue, key: &str) -> JsValue {
    js_sys::Reflect::get(value, &key.into()).unwrap_or(JsValue::UNDEFINED)
}

pub fn text_field(value: &JsValue, key: &str) -> String {
    field(value, key).as_string().unwrap_or_default()
}

fn bytes(value: &JsValue) -> Vec<u8> {
    js_sys::Uint8Array::new(value).to_vec()
}

/// The bytes of one file of several, or why web/fs.js could not read it.
fn bytes_or_why(value: &JsValue) -> Result<Vec<u8>, String> {
    value.as_string().map_or_else(|| Ok(bytes(value)), |why| Err(script_text(&why)))
}

fn extensions(list: &[&str]) -> JsValue {
    list.iter().map(|e| JsValue::from_str(e)).collect::<js_sys::Array>().into()
}

/// A recent file `{ id, name, bytes }` as it arrives.
fn deliver_file(value: &JsValue) {
    let (id, name) = (text_field(value, "id"), text_field(value, "name"));
    let path = Some(fsa_path(&id, &name));
    let file = ReadFile { name, bytes: Ok(bytes(&field(value, "bytes"))), path, folder: false };
    deliver(Incoming::Files { files: vec![file], folders: Vec::new() });
}

thread_local! {
    static INBOX: RefCell<Vec<Incoming>> = const { RefCell::new(Vec::new()) };
    static CONTEXT: RefCell<Option<eframe::egui::Context>> = const { RefCell::new(None) };
    static RUNNER: RefCell<Option<eframe::WebRunner>> = const { RefCell::new(None) };
}

/// Remembers the page's runner, through which the app is reached while no
/// frame is drawn (`follow_job_while_hidden`).
pub fn keep_runner(runner: eframe::WebRunner) {
    RUNNER.with(|r| *r.borrow_mut() = Some(runner));
}

/// A browser draws no frame of a page that is hidden (another tab in
/// front, the window minimised), and the app follows its fit with its
/// frames: a sweep, or the fits of several airfoils, stood still after the
/// fit that ran, until
/// the page was looked at again. While the page is hidden, what the
/// fitting worker sent, or that it failed, is taken in here, right after
/// its message or its error: the fit that ended is kept and the next one
/// started. Nothing is drawn.
pub fn follow_job_while_hidden() {
    let hidden = web_sys::window().and_then(|w| w.document()).is_some_and(|d| d.hidden());
    if !hidden {
        return;
    }
    // After the worker's event has been dealt with, not within it: the
    // worker it came from may be ended by what follows.
    wasm_bindgen_futures::spawn_local(async {
        let Some(ctx) = CONTEXT.with(|c| c.borrow().clone()) else { return };
        RUNNER.with(|r| {
            if let Some(mut app) = r.borrow().as_ref().and_then(|runner| runner.app_mut::<crate::app::App>()) {
                app.tick_job(&ctx);
            }
        });
    });
}

/// Remembers the window, so an answer arriving later repaints it.
pub fn set_context(ctx: &eframe::egui::Context) {
    CONTEXT.with(|c| *c.borrow_mut() = Some(ctx.clone()));
}

fn deliver(item: Incoming) {
    INBOX.with(|i| i.borrow_mut().push(item));
    repaint();
}

/// Draws the window again (something arrived for it).
pub fn repaint() {
    CONTEXT.with(|c| {
        if let Some(ctx) = &*c.borrow() {
            ctx.request_repaint();
        }
    });
}

/// Puts what arrived back, for a later frame to take.
pub fn put_back(item: Incoming) {
    INBOX.with(|i| i.borrow_mut().push(item));
}

/// Everything that arrived since the last call.
pub fn take() -> Vec<Incoming> {
    INBOX.with(|i| std::mem::take(&mut *i.borrow_mut()))
}

/// Asks the browser's file picker for a file with one of `exts`, or for
/// `several`; they arrive together as `Files`.
pub fn pick_files(title: &str, filter: &str, exts: &[&str], several: bool) {
    if files_supported() {
        let args = vec![JsValue::from_str(filter), extensions(exts), JsValue::from_bool(several)];
        wasm_bindgen_futures::spawn_local(async move {
            match call("open", args).await {
                Ok(v) if js_sys::Array::is_array(&v) => {
                    let mut files: Vec<ReadFile> = js_sys::Array::from(&v)
                        .iter()
                        .map(|f| {
                            let (id, name) = (text_field(&f, "id"), text_field(&f, "name"));
                            ReadFile { path: Some(fsa_path(&id, &name)), bytes: bytes_or_why(&field(&f, "bytes")), name, folder: false }
                        })
                        .collect();
                    // By name, as the desktop lists files chosen together.
                    files.sort_by(|a, b| a.name.cmp(&b.name));
                    deliver(Incoming::Files { files, folders: Vec::new() });
                }
                Ok(_) => {}
                Err(e) => deliver(Incoming::Failed(tf("actions-web-open-failed", &[("reason", crate::i18n::clause(&e).into())]))),
            }
        });
        return;
    }
    let dialog = rfd::AsyncFileDialog::new().set_title(title).add_filter(filter, exts);
    wasm_bindgen_futures::spawn_local(async move {
        let handles = if several { dialog.pick_files().await } else { dialog.pick_file().await.map(|file| vec![file]) };
        let Some(handles) = handles else { return };
        let mut files = Vec::new();
        for file in handles {
            files.push(ReadFile { name: file.file_name(), bytes: Ok(file.read().await), path: None, folder: false });
        }
        files.sort_by(|a, b| a.name.cmp(&b.name));
        deliver(Incoming::Files { files, folders: Vec::new() });
    });
}

/// The airfoil files `[[name, bytes or why not], ...]` web/fs.js read of a
/// folder, sorted by name. The browser keeps no handle of each: they are not among
/// the recent files.
fn folder_files(list: &JsValue) -> Vec<ReadFile> {
    let mut files: Vec<ReadFile> = js_sys::Array::from(list)
        .iter()
        .map(|pair| {
            let pair = js_sys::Array::from(&pair);
            ReadFile { name: pair.get(0).as_string().unwrap_or_default(), bytes: bytes_or_why(&pair.get(1)), path: None, folder: false }
        })
        .collect();
    files.sort_by(|a, b| a.name.cmp(&b.name));
    files
}

/// Asks for a folder of airfoils (Chrome, Edge) and reads its airfoil
/// files (not its subfolders'); they arrive as `Files`.
pub fn pick_airfoil_folder() {
    wasm_bindgen_futures::spawn_local(async move {
        match call("openFolder", vec![]).await {
            Ok(v) if v.is_object() => {
                let files = folder_files(&field(&v, "files"));
                deliver(Incoming::Files { files, folders: vec![text_field(&v, "name")] });
            }
            Ok(_) => {}
            Err(e) => deliver(Incoming::Failed(tf("actions-web-open-folder-failed", &[("reason", crate::i18n::clause(&e).into())]))),
        }
    });
}

/// Asks for a folder to save the splines of the selected runs into
/// (Chrome, Edge); it arrives as `SaveFolder`, or as
/// `FileWritten`, cancelled.
pub fn pick_save_folder() {
    wasm_bindgen_futures::spawn_local(async move {
        deliver(match call("pickSaveFolder", vec![]).await {
            Ok(v) if v.is_object() => {
                let names = js_sys::Array::from(&field(&v, "names")).iter().filter_map(|n| n.as_string()).collect();
                Incoming::SaveFolder { id: text_field(&v, "id"), name: text_field(&v, "name"), names }
            }
            Ok(_) => Incoming::FileWritten { words: Words::Save, written: Written::Cancelled },
            Err(e) => Incoming::Failed(tf("actions-web-choose-folder-failed", &[("reason", crate::i18n::clause(&e).into())])),
        });
    });
}

/// Writes `files` (name, text) into the folder `id` picked by
/// [`pick_save_folder`], each over a file of its name; what was written
/// arrives as `SplinesWritten`, with `skipped` and the failures `failed`
/// already known added.
pub fn write_files(id: &str, folder: &str, files: Vec<(String, String)>, skipped: usize, mut failed: Vec<(String, String)>) {
    let list: js_sys::Array = files
        .iter()
        .map(|(name, text)| JsValue::from(js_sys::Array::of2(&JsValue::from_str(name), &JsValue::from_str(text))))
        .collect();
    let args = vec![JsValue::from_str(id), list.into()];
    let (folder, count) = (folder.to_string(), files.len());
    wasm_bindgen_futures::spawn_local(async move {
        let saved = match call("writeFiles", args).await {
            Ok(v) => {
                let before = failed.len();
                failed.extend(js_sys::Array::from(&v).iter().map(|pair| {
                    let pair = js_sys::Array::from(&pair);
                    (pair.get(0).as_string().unwrap_or_default(), script_text(&pair.get(1).as_string().unwrap_or_default()))
                }));
                count - (failed.len() - before)
            }
            Err(e) => {
                failed.extend(files.into_iter().map(|(name, _)| (name, e.clone())));
                0
            }
        };
        deliver(Incoming::SplinesWritten { folder, saved, skipped, failed });
    });
}

/// Opens a recent file again (the browser may ask for permission). One
/// that is gone arrives as `Gone`.
pub fn reopen(path: &str) {
    let Some(id) = fsa_id(path) else { return };
    let (args, path) = (vec![JsValue::from_str(id)], path.to_string());
    wasm_bindgen_futures::spawn_local(async move {
        match call("reopen", args).await {
            Ok(v) if v.is_object() => deliver_file(&v),
            Ok(_) => deliver(Incoming::Gone { path }),
            Err(e) => deliver(Incoming::Failed(tf("actions-web-open-failed", &[("reason", crate::i18n::clause(&e).into())]))),
        }
    });
}

/// The project read of the file `path` is the open one: a save over it
/// asks where something else writes the file from now on (web/fs.js).
pub fn opened(path: &str) {
    if let Some(id) = fsa_id(path) {
        let _ = call_sync("opened", &[JsValue::from_str(id)]);
    }
}

/// Lets web/fs.js forget the stored files that are not among `recent`.
pub fn forget_others(recent: &[String]) {
    let ids: js_sys::Array = recent.iter().filter_map(|path| fsa_id(path)).map(JsValue::from_str).collect();
    let _ = call_sync("forgetOthers", &[ids.into()]);
}

/// The file name of a path.
pub fn name_of(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_string()
}

/// Saves `text` (a file other than a project) as a project is saved
/// ([`SaveSink`]): None where the browser asks for the place, whose answer
/// arrives as `FileWritten` with `words`, else how the download went.
pub fn save_text(words: Words, name: &str, filter: &str, exts: &[&str], text: &str) -> Option<Written> {
    use spline_airfoil_designer::project::v3::Sink;
    let failed = |why| Some(Written::Failed { name: name.to_string(), why });
    let mut sink = match SaveSink::begin(name, filter, exts, true) {
        Ok(sink) => sink,
        Err(why) => return failed(why),
    };
    if let Err(e) = sink.write(text.as_bytes()) {
        return failed(e.0);
    }
    let promise = sink.finish();
    if sink.download {
        return match promise {
            Some(_) => Some(Written::Downloaded(name.to_string())),
            None => failed(crate::i18n::t("actions-web-download-refused")),
        };
    }
    let name = name.to_string();
    wasm_bindgen_futures::spawn_local(async move {
        let written = match answered(promise).await {
            Ok(v) if v.is_object() => Written::To(text_field(&v, "name")),
            Ok(_) => Written::Cancelled,
            // The file chosen, once there is one, else the name proposed.
            Err(e) => Written::Failed { name: Some(text_field(&e, "emptied")).filter(|n| !n.is_empty()).unwrap_or(name), why: why(&e) },
        };
        deliver(Incoming::FileWritten { words, written });
    });
    None
}

/// What web/fs.js answers once a save has ended.
async fn answered(promise: Option<JsValue>) -> Result<JsValue, JsValue> {
    let promise = promise.ok_or_else(|| JsValue::from_str(&crate::i18n::t("actions-web-cannot-save")))?;
    wasm_bindgen_futures::JsFuture::from(js_sys::Promise::resolve(&promise)).await
}

/// A file being saved in the browser, a chunk at a time
/// (web/fs.js beginSave, writeChunk, endSave, abortSave). In Chrome and Edge
/// the chunks go to the file's writable stream, which takes the file's
/// place only when it is closed at the end; elsewhere they are gathered as
/// the parts of a download. No text of the whole project is made, in Rust
/// or in JavaScript, and the writing waits while more than [`Self::HELD`]
/// bytes wait for the file. Dropped before its end (Cancel, a failure), the
/// save is aborted: a file saved over stays as it was, but a file chosen
/// in the picker was emptied by the browser when it was chosen and stays
/// empty. Every save of a project but a download is answered later, by its
/// number (`Incoming::ProjectSave`): how it ended, or that it was given up.
pub struct SaveSink {
    /// The save's token with web/fs.js.
    token: JsValue,
    /// The token as a number: no other save of the page has it.
    number: u64,
    /// The path saved to, as the app knows it.
    path: String,
    /// Gathered for a download, which ends at once.
    download: bool,
    /// The picker that asked where to save was cancelled.
    cancelled: bool,
    /// The bytes handed over that the file has not taken yet, as last told.
    waiting: std::cell::Cell<f64>,
    ended: bool,
}

impl SaveSink {
    /// Begins saving to `path`: over the file a path `fsa/<id>/<name>`
    /// names, else, where the browser can, to a place its picker asks for
    /// now (the picker answers later), else as the download of the name.
    /// A file something else wrote since the page read it or last wrote it
    /// is saved over only with `replace`: else it stays as it was, which
    /// arrives as [`SaveAnswer::Changed`].
    pub fn begin(path: &str, filter: &str, exts: &[&str], replace: bool) -> Result<Self, String> {
        let id = fsa_id(path).map_or(JsValue::NULL, JsValue::from_str);
        let download = id.is_null() && !files_supported();
        let args = [id, JsValue::from_str(&name_of(path)), JsValue::from_str(filter), extensions(exts), JsValue::from_bool(replace)];
        let token = call_sync("beginSave", &args).filter(|t| t.as_f64().is_some()).ok_or_else(|| crate::i18n::t("actions-web-cannot-save"))?;
        let number = token.as_f64().unwrap_or_default() as u64;
        Ok(SaveSink { token, number, path: path.to_string(), download, cancelled: false, waiting: std::cell::Cell::new(0.0), ended: false })
    }

    /// At most this many bytes wait in JavaScript's memory for the file
    /// (two of the writer's chunks), so that a slow disk, or the picker
    /// left open, does not gather the whole project there.
    const HELD: f64 = (2 << 20) as f64;

    /// The picker that asked where to save was cancelled: what is written
    /// goes nowhere.
    pub fn cancelled(&self) -> bool {
        self.cancelled
    }

    /// The number the answer to the save carries (`Incoming::ProjectSave`);
    /// None for a download, which ends at once and is not answered.
    pub fn number(&self) -> Option<u64> {
        (!self.download).then_some(self.number)
    }

    /// More than [`Self::HELD`] bytes wait for the file: nothing more is
    /// written until it has taken them.
    pub fn busy(&self) -> bool {
        if self.waiting.get() <= Self::HELD {
            return false;
        }
        // A save that was cancelled or failed waits for nothing; the next
        // chunk finds out which.
        let waiting = call_sync("saveWaiting", std::slice::from_ref(&self.token)).and_then(|v| v.as_f64()).unwrap_or(0.0);
        self.waiting.set(waiting);
        waiting > Self::HELD
    }

    /// Tells web/fs.js that the bytes are whole: its promise of how the
    /// save ended, or None where it could not be told or the download could
    /// not be made.
    fn finish(&mut self) -> Option<JsValue> {
        self.ended = true;
        call_sync("endSave", std::slice::from_ref(&self.token))
    }

    /// Ends the save of a project: true when it is done now (a download), false when
    /// the browser writes the file in its own time and then answers the
    /// save's number with [`SaveAnswer::Written`], `Changed`, `Cancelled`
    /// or `Failed`; an error where the download could not be made.
    pub fn end(mut self) -> Result<bool, String> {
        let promise = self.finish();
        let Some(save) = self.number() else {
            return promise.map(|_| true).ok_or_else(|| crate::i18n::t("actions-web-download-refused"));
        };
        let path = std::mem::take(&mut self.path);
        wasm_bindgen_futures::spawn_local(async move {
            let answer = match answered(promise).await {
                Ok(v) if field(&v, "changed").as_bool() == Some(true) => SaveAnswer::Changed(path.into()),
                Ok(v) if v.is_object() => SaveAnswer::Written(fsa_path(&text_field(&v, "id"), &text_field(&v, "name")).into()),
                Ok(_) => SaveAnswer::Cancelled,
                // A file the picker chose is left empty (`{ why, emptied }`),
                // which `why` says; else as every failed save is said.
                Err(e) => {
                    let (why, emptied) = (why(&e), text_field(&e, "emptied"));
                    if emptied.is_empty() {
                        SaveAnswer::Failed { why: crate::actions::could_not_save(path.as_ref(), &why), emptied: false }
                    } else {
                        let args = [("name", emptied.into()), ("reason", crate::i18n::clause(&why).into())];
                        SaveAnswer::Failed { why: tf("actions-could-not-save", &args), emptied: true }
                    }
                }
            };
            deliver(Incoming::ProjectSave { save, answer });
        });
        Ok(false)
    }
}

impl spline_airfoil_designer::project::v3::Sink for SaveSink {
    fn write(&mut self, bytes: &[u8]) -> spline_airfoil_designer::Result<()> {
        if self.cancelled {
            return Ok(());
        }
        // A copy into JavaScript's memory: the writer reuses its buffer.
        let chunk: JsValue = js_sys::Uint8Array::from(bytes).into();
        match call_sync("writeChunk", &[self.token.clone(), chunk]) {
            Some(v) if v.as_f64().is_some() => {
                self.waiting.set(v.as_f64().unwrap_or(0.0));
                Ok(())
            }
            Some(v) if v.as_bool() == Some(false) => {
                self.cancelled = true;
                Ok(())
            }
            Some(v) => Err(spline_airfoil_designer::Error::new(v.as_string().map_or_else(|| crate::i18n::t("actions-web-file-not-taken"), |t| script_text(&t)))),
            None => Err(spline_airfoil_designer::Error::new(crate::i18n::t("actions-web-cannot-save"))),
        }
    }
}

impl Drop for SaveSink {
    fn drop(&mut self) {
        if self.ended {
            return;
        }
        // The answer comes once the picker has answered: what to say of a
        // file it chose, which is left empty. A download is not answered.
        let number = self.number();
        let given_up = move |emptied: Option<String>| {
            if let Some(save) = number {
                deliver(Incoming::ProjectSave { save, answer: SaveAnswer::GivenUp { emptied: emptied.map(|name| left_empty(&name)) } });
            }
        };
        let Some(promise) = call_sync("abortSave", std::slice::from_ref(&self.token)) else { return given_up(None) };
        wasm_bindgen_futures::spawn_local(async move {
            // The name of the file left empty, if any.
            let emptied = wasm_bindgen_futures::JsFuture::from(js_sys::Promise::resolve(&promise)).await.ok().and_then(|v| v.as_string());
            given_up(emptied.filter(|n| !n.is_empty()));
        });
    }
}

/// A folder of the last drop, which web/fs.js read as it was dropped
/// (egui hands over a folder as a file that cannot be read): its name and
/// the promise of its airfoil files.
pub struct DroppedFolder {
    pub name: String,
    read: JsValue,
}

/// The folders of the last drop, taken once (web/fs.js).
pub fn take_dropped_folders() -> Vec<DroppedFolder> {
    let Some(list) = call_sync("takeDroppedFolders", &[]).filter(js_sys::Array::is_array) else { return Vec::new() };
    js_sys::Array::from(&list)
        .iter()
        .map(|pair| {
            let pair = js_sys::Array::from(&pair);
            DroppedFolder { name: pair.get(0).as_string().unwrap_or_default(), read: pair.get(1) }
        })
        .collect()
}

/// Reads the files dropped on the page together, by name, and the airfoil
/// files of each of the `folders` among them; they arrive together as
/// `Files`, the files first, then each folder's (or why it could not be
/// read).
pub fn read_dropped(dropped: Vec<eframe::egui::DroppedFileHandle>, folders: Vec<DroppedFolder>) {
    wasm_bindgen_futures::spawn_local(async move {
        let mut names = Vec::new();
        let mut of_folders = Vec::new();
        for DroppedFolder { name, read } in folders {
            match wasm_bindgen_futures::JsFuture::from(js_sys::Promise::resolve(&read)).await {
                Ok(list) => of_folders.extend(folder_files(&list)),
                Err(e) => {
                    let why = why(&e);
                    of_folders.push(ReadFile { name: name.clone(), bytes: Err(why), path: None, folder: true });
                }
            }
            names.push(name);
        }
        let mut files = Vec::new();
        for file in &dropped {
            let name = file.path().to_string_lossy().into_owned();
            if !names.contains(&name) {
                files.push(ReadFile { bytes: file.bytes_async().await, name, path: None, folder: false });
            }
        }
        files.sort_by(|a, b| a.name.cmp(&b.name));
        files.extend(of_folders);
        deliver(Incoming::Files { files, folders: names });
    });
}

/// Reads the clipboard's text (the browser may ask the user first).
pub fn read_clipboard() {
    wasm_bindgen_futures::spawn_local(async {
        deliver(match call("readClipboard", vec![]).await {
            Ok(text) => Incoming::Text(text.as_string().unwrap_or_default()),
            Err(_) => Incoming::Failed(crate::i18n::t("actions-web-clipboard-unread")),
        });
    });
}

/// The browser's stored settings (the page's local storage).
pub fn load_settings(key: &str) -> Option<String> {
    web_sys::window()?.local_storage().ok()??.get_item(key).ok()?
}

pub fn save_settings(key: &str, value: &str) -> Result<(), String> {
    storage()?.set_item(key, value).map_err(|e| why(&e))
}

/// Forgets the settings stored under `key`.
pub fn remove_settings(key: &str) -> Result<(), String> {
    storage()?.remove_item(key).map_err(|e| why(&e))
}

fn storage() -> Result<web_sys::Storage, String> {
    let window = web_sys::window().ok_or_else(|| crate::i18n::t("actions-web-no-window"))?;
    window.local_storage().map_err(|e| why(&e))?.ok_or_else(|| crate::i18n::t("actions-web-no-storage"))
}

/// Whether the browser asks for reduced motion (`prefers-reduced-motion:
/// reduce`): the glides and the opening of a section then take no time.
pub fn reduces_motion() -> bool {
    web_sys::window().and_then(|w| w.match_media("(prefers-reduced-motion: reduce)").ok().flatten()).is_some_and(|m| m.matches())
}

/// The browser's language, as `de-DE`.
pub fn language() -> String {
    web_sys::window().and_then(|w| w.navigator().language()).unwrap_or_default()
}

/// The decimal sign the browser writes numbers with: the `decimal` part
/// of 1.5 as `Intl.NumberFormat` writes it in the browser's locale.
pub fn decimal_sign() -> Option<String> {
    let format = js_sys::Intl::NumberFormat::new(&js_sys::Array::new(), &js_sys::Object::new());
    format.format_to_parts(1.5).iter().find_map(|part| {
        let field = |name: &str| js_sys::Reflect::get(&part, &name.into()).ok().and_then(|v| v.as_string());
        (field("type").as_deref() == Some("decimal")).then(|| field("value")).flatten()
    })
}

/// Lets the browser keep the files of this version, to start the app from
/// them offline (web/sw.js).
pub fn work_offline() {
    call_sync("workOffline", &[JsValue::from_str(spline_airfoil_designer::VERSION)]);
}

/// The letters that open the menus of the bar with Alt: web/fs.js keeps
/// them from the browser.
pub fn set_menu_letters(letters: &[String]) {
    thread_local! {
        static LAST: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }
    if LAST.with(|l| *l.borrow() == letters) {
        return;
    }
    LAST.with(|l| *l.borrow_mut() = letters.to_vec());
    if let Some(window) = web_sys::window() {
        let list: js_sys::Array = letters.iter().map(|l| JsValue::from_str(l)).collect();
        let _ = js_sys::Reflect::set(&window, &"splineAirfoilDesignerMenuLetters".into(), &list);
    }
}

/// The title of the page, which its tab shows.
pub fn set_title(title: &str) {
    if let Some(document) = web_sys::window().and_then(|w| w.document()) {
        document.set_title(title);
    }
}

/// Whether leaving the page loses work ([`crate::leaving`]):
/// the page then asks first (index.html listens for `beforeunload`).
pub fn set_unsaved(unsaved: bool) {
    thread_local! {
        static LAST: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    }
    if LAST.with(|l| l.replace(Some(unsaved))) == Some(unsaved) {
        return;
    }
    if let Some(window) = web_sys::window() {
        let _ = js_sys::Reflect::set(&window, &"splineAirfoilDesignerUnsaved".into(), &unsaved.into());
    }
}
