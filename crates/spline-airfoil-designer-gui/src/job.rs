//! Fits on a worker thread with a live preview the window polls.
//!
//! The worker never touches the window. It records the error history,
//! publishes the latest curves, and, in the Detailed live
//! mode, waits until the window has drawn each step. It wakes the window
//! for each such step and when the fit has ended ([`Live::wake`]), so
//! neither waits for the window's next look, 50 ms apart.
//!
//! In the browser the worker is a web worker (crates/spline-airfoil-designer-worker):
//! the fit goes to it as a message and its updates and result come back as
//! messages, which the window feeds through the same monitor each frame.
//! One worker is kept between fits (starting one takes 30 to 300 ms, as
//! long as a fit), started with the page. A web worker cannot be asked to
//! stop, so Cancel ends it, keeps what it reported as a fit stopped on the
//! desktop keeps it ([`cut_short`]) and starts the next one. The Detailed
//! mode cannot hold the worker at each step there and draws as often as it
//! can.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
#[cfg(not(target_arch = "wasm32"))]
use std::thread::JoinHandle;
use std::time::Duration;
use web_time::Instant;

use eframe::egui;
use spline_airfoil_designer::analysis::{fit_report_for, Report};
use spline_airfoil_designer::geometry::{AirfoilData, Cut};
use spline_airfoil_designer::models::{FitResult, OptimizationConfig, OptimizerType, SplineConfig, ToleranceMetric};
#[cfg(not(target_arch = "wasm32"))]
use spline_airfoil_designer::optimize::run_optimization;
use spline_airfoil_designer::optimize::{stopped_search, Monitor, RawResult, SearchFit, Update, UpdateKind};
use spline_airfoil_designer::project::wire;
use spline_airfoil_designer::run_log::ErrorLog;
use spline_airfoil_designer::{Result, Vec2};

/// How often the plots follow a running fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LiveMode {
    /// Only at the end.
    Minimal,
    /// Once a second.
    #[default]
    Moderate,
    /// Every iteration (slower).
    Detailed,
}

impl LiveMode {
    pub const ALL: [LiveMode; 3] = [Self::Minimal, Self::Moderate, Self::Detailed];
    pub const LABELS: [&'static str; 3] = ["Minimal", "Moderate", "Detailed"];
}

const MODERATE_INTERVAL: Duration = Duration::from_secs(1);

/// The curves of the latest step.
#[derive(Debug, Clone, PartialEq)]
pub struct Preview {
    pub control_points: Vec<Vec<Vec2>>,
    pub knots: Vec<Vec<f64>>,
    pub degree: usize,
}

/// A finished fit of a tolerance search: its control points per section
/// and its value of the tolerance's metric.
#[derive(Debug, Clone, PartialEq)]
pub struct Refit {
    pub counts: Vec<usize>,
    pub error: f64,
}

impl Refit {
    /// Its point in the runs plot, `[control points, error]`: the control
    /// points as the table's column plots them, the most of any section.
    pub fn point(&self) -> [f64; 2] {
        [self.counts.iter().copied().max().unwrap_or(0) as f64, self.error]
    }
}

/// What the worker shares with the window.
#[derive(Default)]
struct Published {
    preview: Option<Preview>,
    fresh: bool,
    drawn: bool,
}

/// State shared between the window and a running fit.
pub struct Live {
    pub cancel: AtomicBool,
    mode: AtomicUsize,
    log: Mutex<ErrorLog>,
    published: Mutex<Published>,
    drawn: Condvar,
    /// The finished fits of a tolerance search.
    refits: Mutex<Vec<Refit>>,
    /// Evaluations so far, a search's those of all its fits.
    evaluations: AtomicUsize,
    /// The window that follows the fit, from its first look at it on.
    window: OnceLock<egui::Context>,
    /// The worker thread has ended, or is about to with its result made.
    #[cfg(not(target_arch = "wasm32"))]
    ended: AtomicBool,
}

impl Live {
    pub fn new(run_name: &str, mode: LiveMode) -> Arc<Self> {
        Arc::new(Live {
            cancel: AtomicBool::new(false),
            mode: AtomicUsize::new(mode as usize),
            log: Mutex::new(ErrorLog::new(run_name)),
            published: Mutex::new(Published::default()),
            drawn: Condvar::new(),
            refits: Mutex::new(Vec::new()),
            evaluations: AtomicUsize::new(0),
            window: OnceLock::new(),
            #[cfg(not(target_arch = "wasm32"))]
            ended: AtomicBool::new(false),
        })
    }

    pub fn set_mode(&self, mode: LiveMode) {
        self.mode.store(mode as usize, Ordering::Relaxed);
    }

    pub(crate) fn mode(&self) -> LiveMode {
        LiveMode::ALL[self.mode.load(Ordering::Relaxed)]
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// The finished refits so far.
    pub fn refits(&self) -> Vec<Refit> {
        self.refits.lock().unwrap().clone()
    }

    /// How many evaluations the job has taken so far, a search in all its
    /// fits.
    pub fn evaluations(&self) -> usize {
        self.evaluations.load(Ordering::Relaxed)
    }

    /// The error history: `(iteration, seconds, error)`.
    pub fn history(&self) -> Vec<(usize, f64, f64)> {
        self.log.lock().unwrap().history().collect()
    }

    pub fn log(&self) -> ErrorLog {
        self.log.lock().unwrap().clone()
    }

    /// The latest step if it is new, marking it taken.
    fn take(&self) -> Option<Option<Preview>> {
        let mut p = self.published.lock().unwrap();
        if !p.fresh {
            return None;
        }
        p.fresh = false;
        Some(p.preview.clone())
    }

    /// Has the window look at the fit at once. Before its first look it
    /// has no need: that finds whatever was published until then.
    fn wake(&self) {
        if let Some(window) = self.window.get() {
            window.request_repaint();
        }
    }

    /// Releases a worker waiting for the drawing of its step.
    fn mark_drawn(&self) {
        self.published.lock().unwrap().drawn = true;
        self.drawn.notify_all();
    }
}

/// The monitor a worker hands to the optimizer.
struct Progress {
    live: Arc<Live>,
    start: Instant,
    iteration: usize,
}

impl Monitor for Progress {
    fn update(&mut self, u: &Update) -> bool {
        // A fit that is reported is finished, also after Cancel.
        if u.kind == UpdateKind::Refit {
            let counts = u.control_points.iter().map(Vec::len).collect();
            self.live.refits.lock().unwrap().push(Refit { counts, error: u.error });
            return self.live.cancelled();
        }
        if self.live.cancelled() {
            return true;
        }
        self.iteration += 1;
        self.live.evaluations.store(u.evaluations, Ordering::Relaxed);
        let elapsed = self.start.elapsed().as_secs_f64();
        self.live.log.lock().unwrap().log(self.iteration, u.evaluations, u.error, elapsed);
        let preview = Preview { control_points: u.control_points.to_vec(), knots: u.knots.to_vec(), degree: u.degree };
        let mut p = self.live.published.lock().unwrap();
        *p = Published { preview: Some(preview), fresh: true, drawn: false };
        if self.live.mode() == LiveMode::Detailed && !cfg!(target_arch = "wasm32") {
            self.live.wake();
            while !p.drawn {
                let (guard, _) = self.live.drawn.wait_timeout(p, Duration::from_millis(50)).unwrap();
                p = guard;
                if self.live.cancelled() {
                    return true;
                }
            }
        }
        false
    }
}

/// Held by the worker thread: says that it has ended, also by a panic,
/// and wakes the window.
#[cfg(not(target_arch = "wasm32"))]
struct Ending(Arc<Live>);

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Ending {
    fn drop(&mut self) {
        self.0.ended.store(true, Ordering::Release);
        self.0.wake();
    }
}

/// What a finished fit hands back.
pub struct Outcome {
    pub raw: RawResult,
    pub fit: FitResult,
    /// The earlier fits of a tolerance search, each with its report.
    pub earlier: Vec<FitResult>,
    /// The fit was cancelled, or the search it is the result of
    /// ([`RawResult::cancelled`]).
    pub cancelled: bool,
    pub elapsed: f64,
}

/// The browser: starts the fitting worker, so the first fit finds it ready.
#[cfg(target_arch = "wasm32")]
pub fn warm() {
    browser::warm();
}

/// A fit running on a worker thread.
pub struct FitJob {
    pub live: Arc<Live>,
    pub config: SplineConfig,
    pub options: OptimizationConfig,
    /// Where the outline was cut for the fit: the run keeps it.
    pub cut: Cut,
    /// The airfoil's name, as its messages say it.
    pub name: String,
    /// The control points each section gets, of a fixed-count fit (a
    /// section at a corner takes of the count what its points determine).
    pub counts: Option<Vec<usize>>,
    #[cfg(not(target_arch = "wasm32"))]
    handle: Option<JoinHandle<Result<Outcome>>>,
    #[cfg(target_arch = "wasm32")]
    handle: Option<browser::WorkerFit>,
    last_draw: Option<Instant>,
    /// Refits of a tolerance search already in the runs plot.
    pub shown_refits: usize,
}

impl FitJob {
    /// Starts fitting `airfoil`. How far it is shows in the Fit area
    /// (`Running::progress`), not on the status line.
    pub fn start(config: SplineConfig, options: OptimizationConfig, airfoil: AirfoilData, live: Arc<Live>) -> Self {
        let monitor = Progress { live: live.clone(), start: Instant::now(), iteration: 0 };
        let cut = airfoil.cut();
        let name = airfoil.display_name().to_string();
        let counts = options.tolerance.is_none().then(|| spline_airfoil_designer::optimize::fitted_counts(&config, &options, &airfoil).ok()).flatten();
        let (c, o, a) = (config.clone(), options.clone(), airfoil);
        #[cfg(not(target_arch = "wasm32"))]
        let handle = {
            let ending = Ending(live.clone());
            std::thread::Builder::new()
                .name("spline-airfoil-designer-work".into())
                .spawn(crate::i18n::carry(move || {
                    let _ending = ending;
                    work(c, o, a, monitor)
                }))
                .expect("the worker thread starts")
        };
        #[cfg(target_arch = "wasm32")]
        let handle = browser::WorkerFit::start(c, o, a, monitor);
        FitJob { live, config, options, cut, name, counts, handle: Some(handle), last_draw: None, shown_refits: 0 }
    }

    /// A job of `config` and `options` on `airfoil` that has ended with
    /// `outcome`, as a test hands it to the window.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub fn ended(config: SplineConfig, options: OptimizationConfig, airfoil: &AirfoilData, live: Arc<Live>, outcome: Result<Outcome>) -> Self {
        live.ended.store(true, Ordering::Release);
        let handle = std::thread::spawn(move || outcome);
        let (cut, name) = (airfoil.cut(), airfoil.display_name().to_string());
        FitJob { live, config, options, cut, name, counts: None, handle: Some(handle), last_draw: None, shown_refits: 0 }
    }

    /// The browser's job of `config` and `options` on `airfoil`, ended by
    /// Cancel once its worker had sent `sent`: each message taken as the
    /// browser's window takes it, then what Cancel keeps ([`cut_short`]).
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub fn cancelled_in_browser(config: SplineConfig, options: OptimizationConfig, airfoil: &AirfoilData, live: Arc<Live>, sent: &[String]) -> Self {
        let mut monitor = Progress { live: live.clone(), start: Instant::now(), iteration: 0 };
        let mut arrived = wire::Arrived::default();
        for text in sent {
            if let Ok(wire::Message::Update(u)) = wire::parse(text) {
                let u = arrived.take(u);
                monitor.update(&u.as_update());
            }
        }
        live.cancel.store(true, Ordering::Relaxed);
        let outcome = cut_short(&options, airfoil, &arrived, monitor.iteration, monitor.start.elapsed().as_secs_f64());
        Self::ended(config, options, airfoil, live, outcome)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn finished(&self) -> bool {
        self.live.ended.load(Ordering::Acquire)
    }

    /// The browser: takes what the worker sent; true once it has finished
    /// (or was ended by Cancel).
    #[cfg(target_arch = "wasm32")]
    pub fn finished(&self) -> bool {
        self.handle.as_ref().is_none_or(|h| h.poll())
    }

    #[cfg(target_arch = "wasm32")]
    pub fn join(&mut self) -> Result<Outcome> {
        let handle = self.handle.take().expect("joined once");
        handle.poll();
        handle.take().unwrap_or_else(|| Err(spline_airfoil_designer::Error::new(crate::i18n::t("actions-fit-stopped"))))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn join(&mut self) -> Result<Outcome> {
        let handle = self.handle.take().expect("joined once");
        self.live.mark_drawn();
        match handle.join() {
            Ok(result) => result,
            Err(panic) => {
                let message = Some(spline_airfoil_designer::batch::panic_message(&*panic)).filter(|m| !m.is_empty());
                Err(spline_airfoil_designer::Error::new(message.unwrap_or_else(|| crate::i18n::t("actions-fit-stopped"))))
            }
        }
    }

    /// The tick of `window`: a preview to draw, if due.
    pub fn tick(&mut self, window: &egui::Context, mode: LiveMode) -> Option<Preview> {
        // Before the look, so nothing published after it is missed.
        self.live.window.get_or_init(|| window.clone());
        let preview = self.live.take()?;
        let now = Instant::now();
        let due = match mode {
            LiveMode::Detailed => true,
            LiveMode::Moderate => self.last_draw.is_none_or(|t| now - t >= MODERATE_INTERVAL),
            LiveMode::Minimal => false,
        };
        self.live.mark_drawn();
        if due {
            self.last_draw = Some(now);
            return preview;
        }
        None
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn work(config: SplineConfig, options: OptimizationConfig, airfoil: AirfoilData, mut monitor: Progress) -> Result<Outcome> {
    let start = Instant::now();
    let raw = run_optimization(&config, &options, &airfoil, &mut monitor)?;
    outcome(&options, &airfoil, raw, None, start.elapsed().as_secs_f64())
}

/// A finished fit with its report (and its earlier fits' reports): those
/// measured where it ran (`measured`, the browser's worker's, one for the
/// fit and each earlier fit), else measured here ([`RawResult::reports`]).
/// What a report echoes of the fit and its settings is filled here
/// ([`spline_airfoil_designer::analysis::Report::echo`]).
fn outcome(options: &OptimizationConfig, airfoil: &AirfoilData, raw: RawResult, measured: Option<Vec<Report>>, elapsed: f64) -> Result<Outcome> {
    let measured = measured.filter(|m| m.len() == 1 + raw.earlier.len()).map_or_else(|| raw.reports(options, airfoil), Ok)?;
    let mut measured = measured.into_iter();
    let mut fit_of = |r: &RawResult, elapsed: f64| -> Result<FitResult> {
        let mut fit = r.fit_result(elapsed)?;
        let mut report = measured.next().expect("a report for each fit");
        report.echo(&fit, Some(airfoil.precision), airfoil.chord_frame().length, options.tolerance, options.tolerance_metric);
        fit.report = Some(report);
        Ok(fit)
    };
    let fit = fit_of(&raw, elapsed)?;
    let earlier = raw.earlier.iter().map(|r| fit_of(r, r.seconds.unwrap_or(0.0))).collect::<Result<_>>()?;
    let cancelled = raw.cancelled();
    Ok(Outcome { raw, fit, earlier, cancelled, elapsed })
}

/// What a fit the browser's window ended mid-way keeps of what its worker
/// reported (`arrived`), as a fit stopped on the desktop keeps it, cut
/// short after `elapsed` seconds: of a tolerance search the fits it
/// finished, whole ([`stopped_search`]: the fewest control points that
/// meet the tolerance, else the closest, as its result, the others as its
/// earlier fits); where it finished none, the fit it was in, as the search's
/// only fit. That fit, and a fit of a fixed count, is the best step that
/// came whole ([`wire::Arrived::best_step`]), after `iterations` iterations; as a search's fit, its count
/// is the most control points of a section and its deviations and run-back
/// are those its report measures. An error before the first step.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub(crate) fn cut_short(options: &OptimizationConfig, airfoil: &AirfoilData, arrived: &wire::Arrived, iterations: usize, elapsed: f64) -> Result<Outcome> {
    let before_first_step = || spline_airfoil_designer::Error::new(crate::i18n::t("actions-cancelled-before-first-step"));
    // The best step that came whole: its curves with their own numbers.
    let step = arrived.best_step().map(|u| RawResult {
        section_control_points: u.control_points.clone(),
        degree: u.degree,
        section_knots: Some(u.knots.clone()),
        error: u.error,
        rms_error: u.error,
        iterations,
        evaluations: arrived.evaluations(),
        success: false,
        stopped: true,
        // What the library says of a fit stopped on the desktop, so a
        // cancelled run holds the same on either.
        message: spline_airfoil_designer::bspline_varpro::STOPPED.into(),
        seconds: None,
        earlier: vec![],
        search: None,
    });
    let Some(tolerance) = options.tolerance.filter(|_| options.optimizer == OptimizerType::VarPro) else {
        return outcome(options, airfoil, step.ok_or_else(before_first_step)?, None, elapsed);
    };
    let partial = match step {
        Some(raw) if arrived.finished().is_empty() => {
            let report = fit_report_for(&airfoil.sections, &raw.fit_result(elapsed)?, Some(airfoil.precision), options.tolerance, options.tolerance_metric);
            let deviation = match options.tolerance_metric {
                ToleranceMetric::MaxDeviation => report.max_deviation,
                ToleranceMetric::RmsDeviation => report.rms_deviation,
            };
            let count = raw.section_control_points.iter().map(Vec::len).max().unwrap_or(0);
            let run_back = report.run_back.flatten().map_or(0.0, |(_, distance)| distance);
            Some(SearchFit { raw: RawResult { seconds: Some(elapsed), ..raw }, count, deviation, max_deviation: report.max_deviation, run_back })
        }
        _ => None,
    };
    let raw = stopped_search(arrived.finished().to_vec(), partial, tolerance, arrived.evaluations(), elapsed).ok_or_else(before_first_step)?;
    outcome(options, airfoil, raw, None, elapsed)
}

/// The browser's fit: a web worker and what it sent so far.
#[cfg(target_arch = "wasm32")]
mod browser {
    use std::cell::RefCell;
    use std::rc::Rc;

    use spline_airfoil_designer::project::wire::Message;
    use wasm_bindgen::prelude::*;

    use super::*;

    /// A fitting worker (crates/spline-airfoil-designer-worker, built by Trunk next to
    /// the page) and what it sent. It answers one fit after another.
    struct Line {
        worker: web_sys::Worker,
        channel: Rc<RefCell<Channel>>,
        _listeners: [Closure<dyn FnMut(web_sys::MessageEvent)>; 2],
    }

    /// The worker's script (web/fit-worker_loader.js), beside the page.
    const LOADER: &str = "./fit-worker_loader.js";

    /// Why a fit has no worker.
    fn did_not_start(error: String) -> String {
        crate::i18n::tf("actions-worker-did-not-start", &[("error", error.into())])
    }

    #[derive(Default)]
    struct Channel {
        /// It said that it listens ([`wire::READY`]).
        ready: bool,
        /// A fit to give it once it listens.
        request: Option<String>,
        inbox: Vec<String>,
        /// It did not start, ended with an error or is of another release:
        /// not to be used (again).
        failed: bool,
    }

    thread_local! {
        /// The worker waiting for the next fit.
        static IDLE: RefCell<Option<Line>> = const { RefCell::new(None) };
    }

    /// Starts the worker that the next fit takes, unless one waits already.
    pub fn warm() {
        if IDLE.with(|idle| idle.borrow().is_none()) {
            if let Ok(line) = Line::open() {
                IDLE.with(|idle| *idle.borrow_mut() = Some(line));
            }
        }
    }

    /// Hands `text` to the fit: at the next frame, or at once while the
    /// page is hidden, which draws none.
    fn arrived(channel: &RefCell<Channel>, text: String) {
        channel.borrow_mut().inbox.push(text);
        crate::web::repaint();
        crate::web::follow_job_while_hidden();
    }

    /// The worker is not to be used again, and the fit it has, or that
    /// waits for it, ends with `why`.
    fn fail(channel: &RefCell<Channel>, why: String) {
        channel.borrow_mut().failed = true;
        let error: Result<wire::Finished> = Err(spline_airfoil_designer::Error::new(why));
        arrived(channel, wire::done(&error));
    }

    /// A worker that is not kept is ended.
    impl Drop for Line {
        fn drop(&mut self) {
            self.worker.terminate();
        }
    }

    impl Line {
        fn open() -> std::result::Result<Line, JsValue> {
            let worker = web_sys::Worker::new(LOADER)?;
            let channel: Rc<RefCell<Channel>> = Rc::default();
            let (sender, c) = (worker.clone(), channel.clone());
            let onmessage = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |event: web_sys::MessageEvent| {
                let text = event.data().as_string().unwrap_or_default();
                match text.strip_prefix(wire::READY) {
                    Some(version) if version.trim_start() == spline_airfoil_designer::VERSION => {
                        let mut c = c.borrow_mut();
                        c.ready = true;
                        if let Some(request) = c.request.take() {
                            let _ = sender.post_message(&JsValue::from_str(&request));
                        }
                    }
                    // The server has another release than the page is of: its
                    // worker may read the page's messages otherwise.
                    Some(_) => fail(&c, crate::i18n::t("actions-worker-of-another-version")),
                    None => arrived(&c, text),
                }
            });
            let c = channel.clone();
            // An error in the worker, or that its files could not be
            // fetched or run (web/fit-worker_loader.js).
            let onerror = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |event: web_sys::MessageEvent| {
                let ready = c.borrow().ready;
                let why = if ready {
                    crate::i18n::t("actions-fit-stopped")
                } else {
                    // No message where the loader itself did not arrive.
                    let said = Some(crate::web::text_field(&event, "message")).filter(|m| !m.is_empty());
                    did_not_start(said.unwrap_or_else(|| LOADER.into()))
                };
                fail(&c, why);
            });
            worker.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));
            worker.set_onerror(Some(onerror.as_ref().unchecked_ref()));
            Ok(Line { worker, channel, _listeners: [onmessage, onerror] })
        }

        /// Gives it a fit: now, or once it listens.
        fn fit(&self, request: String) {
            let mut c = self.channel.borrow_mut();
            c.inbox.clear();
            if c.ready {
                let _ = self.worker.post_message(&JsValue::from_str(&request));
            } else {
                c.request = Some(request);
            }
        }
    }

    pub struct WorkerFit {
        /// The worker while it fits; `None` once it has answered (it then
        /// waits for the next fit) or was ended.
        line: RefCell<Option<Line>>,
        state: RefCell<State>,
    }

    struct State {
        monitor: Progress,
        options: OptimizationConfig,
        airfoil: AirfoilData,
        arrived: wire::Arrived,
        done: Option<Result<Outcome>>,
    }

    impl WorkerFit {
        /// Gives the fit to the waiting worker, or to a new one.
        pub fn start(config: SplineConfig, options: OptimizationConfig, airfoil: AirfoilData, monitor: Progress) -> Self {
            let request = wire::request(&config, &options, &airfoil);
            let mut state = State { monitor, options, airfoil, arrived: wire::Arrived::default(), done: None };
            let waiting = IDLE.with(|idle| idle.borrow_mut().take()).filter(|line| !line.channel.borrow().failed);
            let line = match waiting.map_or_else(Line::open, Ok) {
                Ok(line) => {
                    line.fit(request);
                    Some(line)
                }
                Err(e) => {
                    state.done = Some(Err(spline_airfoil_designer::Error::new(did_not_start(format!("{e:?}")))));
                    None
                }
            };
            WorkerFit { line: RefCell::new(line), state: RefCell::new(state) }
        }

        /// The worker has answered: it waits for the next fit.
        fn release(&self) {
            if let Some(line) = self.line.borrow_mut().take() {
                if line.channel.borrow().failed {
                    drop(line);
                    warm();
                } else {
                    IDLE.with(|idle| *idle.borrow_mut() = Some(line));
                }
            }
        }

        /// Ends the worker mid-fit and starts the next one.
        fn end(&self) {
            if self.line.borrow_mut().take().is_some() {
                warm();
            }
        }

        /// Feeds what arrived through the monitor; true once finished.
        pub fn poll(&self) -> bool {
            let mut s = self.state.borrow_mut();
            let messages: Vec<String> = self.line.borrow().as_ref().map(|line| std::mem::take(&mut line.channel.borrow_mut().inbox)).unwrap_or_default();
            let mut answered = false;
            for text in messages {
                if s.done.is_some() {
                    break;
                }
                match wire::parse(&text) {
                    Ok(Message::Update(u)) => {
                        // Updates between two drawings carry no curves: the
                        // last ones hold, with their degree.
                        let u = s.arrived.take(u);
                        s.monitor.update(&u.as_update());
                    }
                    Ok(Message::Done(result)) => {
                        let elapsed = s.monitor.start.elapsed().as_secs_f64();
                        let done = result
                            .map_err(spline_airfoil_designer::Error::new)
                            .and_then(|f| outcome(&s.options, &s.airfoil, f.raw, Some(f.reports), elapsed));
                        s.done = Some(done);
                        answered = true;
                    }
                    Err(e) => s.done = Some(Err(e)),
                }
            }
            if answered {
                self.release();
            } else if s.done.is_some() {
                // An answer that could not be read: not a worker to keep.
                self.end();
            }
            if s.done.is_none() && s.monitor.live.cancelled() {
                // Cancel: end the worker and keep what it reported, as a
                // fit stopped on the desktop keeps it.
                self.end();
                let elapsed = s.monitor.start.elapsed().as_secs_f64();
                s.done = Some(cut_short(&s.options, &s.airfoil, &s.arrived, s.monitor.iteration, elapsed));
            }
            s.done.is_some()
        }

        pub fn take(&self) -> Option<Result<Outcome>> {
            self.state.borrow_mut().done.take()
        }
    }

    impl Drop for WorkerFit {
        fn drop(&mut self) {
            // Still fitting: nobody waits for the answer.
            self.end();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fitting thread wakes the window that follows it: in Detailed for
    /// each step, which it waits with until the window has looked, and in
    /// every mode when it has ended, which the window then finds. (The
    /// window looked every 50 ms, so a sweep lost up to that after each fit
    /// and Detailed drew 20 steps a second at most.)
    #[test]
    fn the_fit_wakes_the_window() {
        use spline_airfoil_designer::geometry::Outline;
        let points = spline_airfoil_designer::bspline_varpro::airfoil::Naca4::new("2412", true).unwrap().points(41);
        let outline = Outline { coordinates: points, filename: "naca2412".into(), name: "NACA 2412".into(), precision: 6 };
        let config = SplineConfig::default();
        let airfoil = outline.cut(config.split()).unwrap();
        for mode in LiveMode::ALL {
            let window = egui::Context::default();
            let (woken, wakes) = std::sync::mpsc::channel();
            window.set_request_repaint_callback(move |_| woken.send(()).unwrap());
            let mut job = FitJob::start(config.clone(), OptimizationConfig::default(), airfoil.clone(), Live::new("test", mode));
            let (mut steps, mut ended) = (0, false);
            // As the window: a look at the fit in each frame, and the next
            // frame only once one is asked for.
            while !ended {
                let mut frame = window.run_ui(egui::RawInput::default(), |_| {
                    steps += usize::from(job.tick(&window, mode).is_some());
                    ended = job.finished();
                });
                frame.textures_delta.clear();
                if !ended && !frame.viewport_output[&egui::ViewportId::ROOT].repaint_delay.is_zero() {
                    wakes.recv_timeout(Duration::from_secs(60)).expect("the fit wakes the window");
                }
            }
            assert!(job.join().is_ok());
            if mode == LiveMode::Detailed {
                assert_eq!(steps, job.live.history().len(), "every step is drawn");
            }
        }
    }

    /// A search's step is published with the control points of each
    /// section, which the live curve draws; its refits are counted for the
    /// runs plot. How far it is shows in the Fit area, not as text.
    #[test]
    fn a_tolerance_search_publishes_its_control_points() {
        let live = Live::new("test", LiveMode::Moderate);
        let mut progress = Progress { live: live.clone(), start: Instant::now(), iteration: 0 };
        let points = |n| vec![Vec2::new(0.0, 0.0); n];
        let mut update = |sections: Vec<Vec<Vec2>>, kind| {
            let u = Update { kind, control_points: &sections, knots: &[], degree: 5, error: 1e-4, evaluations: 3, fit: None };
            assert!(!progress.update(&u));
            live.take().flatten().map(|p| p.control_points.iter().map(Vec::len).collect::<Vec<_>>())
        };
        assert_eq!(update(vec![points(23)], UpdateKind::Evaluation), Some(vec![23]));
        assert_eq!(update(vec![points(10), points(12)], UpdateKind::Evaluation), Some(vec![10, 12]));
        assert_eq!(update(vec![points(11), points(11)], UpdateKind::Refit), None, "a refit is no step to draw");
        // Each section's control points: in the runs plot the most of any.
        assert_eq!(update(vec![points(13), points(12)], UpdateKind::Refit), None);
        let refits = live.refits();
        assert_eq!(refits.iter().map(|r| r.counts.clone()).collect::<Vec<_>>(), [vec![11, 11], vec![13, 12]]);
        assert_eq!(refits.iter().map(Refit::point).collect::<Vec<_>>(), [[11.0, 1e-4], [13.0, 1e-4]]);
        assert_eq!(live.evaluations(), 3);
    }

    /// A fit of a search that is reported once Cancel was pressed is finished:
    /// it is counted among the search's fits, and the search is still asked to
    /// stop.
    #[test]
    fn a_fit_reported_after_cancel_is_counted() {
        let live = Live::new("naca2412", LiveMode::Moderate);
        let mut monitor = Progress { live: live.clone(), start: Instant::now(), iteration: 0 };
        let points = vec![vec![Vec2::zeros(); 5]];
        let mut report = || monitor.update(&Update { kind: UpdateKind::Refit, control_points: &points, knots: &[], degree: 3, error: 1e-3, evaluations: 7, fit: None });
        assert!(!report());
        live.cancel.store(true, Ordering::Relaxed);
        assert!(report());
        assert_eq!(live.refits(), vec![Refit { counts: vec![5], error: 1e-3 }; 2]);
    }
}
