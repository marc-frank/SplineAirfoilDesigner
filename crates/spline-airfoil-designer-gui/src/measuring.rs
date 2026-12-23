//! Measuring in the background what the runs of a project lack.
//!
//! A run's report keeps every measure it was fitted with, and a project file
//! keeps them all, so a project saved by this version opens with nothing to
//! measure. One of an older file may lack some (the inflections, the
//! junctions' sizes, the worst point, how far the curve runs back on
//! itself), or the whole report, which is made as a fit's is, or hold
//! curvature measures of an older measuring, which are taken again
//! (`FairnessReport::version`), and the import of formats 1 and 2, and the
//! reading of format 3.0, leave out the curvature measures and the shape,
//! which they took otherwise
//! ([`spline_airfoil_designer::project`]'s import and format 3's reader).
//! The log and the list of the mixes sort and filter by them, so they are
//! measured once the project is open (from its third frame, so its first
//! are drawn as fast as without), without holding the window, each
//! run whole (a few milliseconds). What was measured goes into the
//! project every few seconds and at the end, so the log fills in as it
//! comes, and a save on the way keeps what the project has by then. It does
//! not make the project unsaved: without a save the next opening measures
//! it again. The report of a run shown meanwhile measures what it lacks
//! itself (crate::report).
//!
//! The measuring works on copies of what it measures (each run's curve and
//! report), not on the project's runs: those stay the project's alone, so
//! the window gives each its measures in place, without copying it (a run
//! with its loss history is large, and a library has thousands). A run
//! deleted before its measures came gets them where it waits to be
//! restored (Edit > Restore deleted runs).
//!
//! The measuring is a [`Batch`], a run a task: a run whose measuring panics
//! stays as it was, and the others go on. On the desktop the measuring runs
//! on threads of its own, as many as the processor has cores less one (not
//! its hardware threads), so that the window keeps a core of its own: with a
//! measuring thread on every hardware thread but one, the window shared a
//! core with one. A priority below the window's was tried and left out:
//! beside another busy program it made the library's measuring three times
//! as long (267 s against 86 s) and spared only the one long frame, 0.5 s
//! against 0.9 s. Where there are no threads (the browser) the window
//! measures a few runs each frame, as long as the frame's share allows.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use web_time::Instant;

use spline_airfoil_designer::analysis::{fit_report_for, Adopted, Report};
use spline_airfoil_designer::batch::Batch;
use spline_airfoil_designer::geometry::AirfoilData;
use spline_airfoil_designer::models::{FitResult, ToleranceMetric};
use spline_airfoil_designer::project::{AirfoilKey, ProjectAirfoil, ProjectFile, Run};

/// How often what was measured so far goes into the project.
const DELIVER_EVERY: Duration = Duration::from_secs(5);

/// How many frames the window draws before the measuring begins: the
/// opened project's first frames (its log made, its first run shown) are
/// not slowed by it.
const FRAMES_BEFORE: u8 = 3;

/// Without threads, how long a frame measures at most (it measures one run
/// at least).
const FRAME_SHARE: Duration = Duration::from_millis(6);

/// A run to measure, as it was when the measuring began: its number, its
/// airfoil and its curve, which tell it from a run fitted again since, and
/// what is measured of it. Copied from the run, not shared with it (see the
/// module's description).
struct Item {
    number: u32,
    airfoil: AirfoilKey,
    result: FitResult,
    lacks: Lacks,
}

/// What a run lacks.
enum Lacks {
    /// Some measures of its report, taken on its airfoil's points.
    Measures(Arc<ProjectAirfoil>),
    /// Its report: made as a fit's is, on the run's own cut and against
    /// the tolerance it was fitted to.
    Report(Box<AirfoilData>, Option<f64>, ToleranceMetric),
}

impl Item {
    /// What there is to measure of `run`, a run of `project`; `None` where
    /// it lacks nothing.
    fn of(project: &ProjectFile, run: &Run) -> Option<Self> {
        let lacks = match &run.result.report {
            Some(report) if report.lacks_curvature() || report.lacks_shape() => {
                Lacks::Measures(project.airfoil_arc(run.airfoil)?.clone())
            }
            Some(_) => return None,
            None => {
                let (tolerance, metric) = project.tolerance_of(run);
                Lacks::Report(Box::new(project.fitted_sections_of(run).ok()?), tolerance, metric)
            }
        };
        Some(Item { number: run.number, airfoil: run.airfoil, result: run.result.clone(), lacks })
    }

    /// The run's report with all it lacks measured.
    fn measure(&self) -> Report {
        match &self.lacks {
            Lacks::Measures(airfoil) => {
                let mut report = self.result.report.clone().expect("a report that lacks measures");
                report.complete(&airfoil.outline.coordinates, &self.result.curves(), self.result.degree);
                report
            }
            Lacks::Report(airfoil, tolerance, metric) => {
                fit_report_for(&airfoil.sections, &self.result, Some(airfoil.outline.precision), *tolerance, *metric)
            }
        }
    }

    /// Whether `run` is the run it was copied from, its curve as it was:
    /// one fitted again since is not.
    fn is(&self, run: &Run) -> bool {
        let (r, was) = (&run.result, &self.result);
        run.number == self.number
            && run.airfoil == self.airfoil
            && r.degree == was.degree
            && r.section_control_points == was.section_control_points
            && r.section_knots == was.section_knots
    }
}

/// What a poll of the measuring gives: the reports it measured, to give to
/// the project's runs ([`Measuring::adopt`]).
#[must_use]
pub struct Delivery(Vec<(usize, Report)>);

impl Delivery {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// The measuring of the runs of a project that lack measures. Dropped, it
/// stops after the runs being measured, as its batch does.
pub struct Measuring {
    items: Arc<Vec<Item>>,
    /// The runs, by their places in `items`: each gives its report with all
    /// it lacked.
    batch: Batch<usize, Report>,
    /// Every run is measured, and what was measured given to the project.
    finished: bool,
    /// Frames to wait before it begins ([`FRAMES_BEFORE`]); 0 once begun.
    waiting: u8,
    last_delivery: Instant,
}

impl Measuring {
    /// The measuring of the runs of `project` that lack measures, to begin
    /// after the window's next few frames ([`Self::poll`]); `None` when
    /// none lacks any.
    pub fn start(project: &ProjectFile) -> Option<Self> {
        let items: Vec<Item> = project.runs.iter().filter_map(|r| Item::of(project, r)).collect();
        if items.is_empty() {
            return None;
        }
        let items = Arc::new(items);
        let measured = items.clone();
        let batch = Batch::new((0..items.len()).collect(), move |i: usize| measured[i].measure());
        Some(Measuring { items, batch, finished: false, waiting: FRAMES_BEFORE, last_delivery: Instant::now() })
    }

    /// How many runs it measures.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether it has begun.
    #[cfg(test)]
    pub fn begun(&self) -> bool {
        self.waiting == 0
    }

    /// Whether the window should draw its frames without waiting: it
    /// measures a share of each, or waits for frames to begin.
    pub fn needs_frames(&self) -> bool {
        !self.batch.threaded()
    }

    /// Whether every run is measured and what was measured given to the
    /// project.
    pub fn finished(&self) -> bool {
        self.finished
    }

    /// Called once a frame: counts the frames it waits for, then begins (on
    /// the desktop its threads start, see the module's description).
    /// Measures on this thread where there are no others, within the
    /// frame's share; then, every few seconds and at the end, what was
    /// measured since the last time.
    pub fn poll(&mut self) -> Delivery {
        if self.waiting > 0 {
            self.waiting -= 1;
            #[cfg(not(target_arch = "wasm32"))]
            if self.waiting == 0 {
                self.batch.spawn(threads());
            }
            return Delivery(Vec::new());
        }
        if !self.batch.threaded() {
            self.batch.run_for(FRAME_SHARE);
        }
        let ended = self.batch.done() == self.batch.len();
        if !ended && self.last_delivery.elapsed() < DELIVER_EVERY {
            return Delivery(Vec::new());
        }
        self.last_delivery = Instant::now();
        self.finished = ended;
        Delivery(self.batch.take())
    }

    /// Gives the runs the measures `delivery` holds for them, each to the
    /// run it was measured of, its curve as it was (one fitted again since
    /// takes none): of `runs`, the project's (by number), else of `aside`,
    /// the deleted runs that may be restored. Says what they took: the log
    /// of runs shows the curvature measures and the worst point, not the
    /// shape. A run that took nothing the log shows and was moved to another
    /// allocation (as the log's cells, made of it, hold it weakly) goes into
    /// `moved`, with where it was: its cells stay as they are.
    pub fn adopt<'a>(
        &self,
        delivery: Delivery,
        runs: &mut [Arc<Run>],
        aside: impl Iterator<Item = &'a mut Arc<Run>>,
        moved: &mut Vec<(*const Run, Arc<Run>)>,
    ) -> Adopted {
        let mut took = Adopted::default();
        let mut aside: Option<HashMap<u32, &mut Arc<Run>>> = Some(aside.map(|r| (r.number, r)).collect());
        for (i, report) in delivery.0 {
            let item = &self.items[i];
            let run = match runs.binary_search_by_key(&item.number, |r| r.number) {
                Ok(k) => Some(&mut runs[k]),
                Err(_) => aside.as_mut().and_then(|a| a.get_mut(&item.number)).map(|r| &mut **r),
            };
            let Some(run) = run.filter(|r| item.is(r)) else { continue };
            // The project's run is its own: this changes it in place (or,
            // where the log holds it weakly, moves it, uncopied).
            let was = Arc::as_ptr(run);
            let these = match &mut Arc::make_mut(run).result.report {
                Some(own) => own.adopt(&report),
                none => {
                    *none = Some(report);
                    Adopted { curvature: true, shape: true }
                }
            };
            if !these.curvature && Arc::as_ptr(run) != was {
                moved.push((was, run.clone()));
            }
            took.curvature |= these.curvature;
            took.shape |= these.shape;
        }
        took
    }
}

/// How many threads measure: as many as the processor has cores less one
/// (a core is two hardware threads where it has two), one at least.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn threads() -> usize {
    let logical = std::thread::available_parallelism().map_or(1, |n| n.get());
    (physical_cores().unwrap_or(logical).min(logical)).saturating_sub(1).max(1)
}

/// The processor's cores (not its hardware threads), where the system says.
#[cfg(not(target_arch = "wasm32"))]
fn physical_cores() -> Option<usize> {
    #[cfg(windows)]
    {
        windows_cores()
    }
    #[cfg(target_os = "linux")]
    {
        // Each core once: its package and core ids.
        let info = std::fs::read_to_string("/proc/cpuinfo").ok()?;
        let mut cores = std::collections::HashSet::new();
        let (mut package, mut core) = (None, None);
        for line in info.lines().chain([""]) {
            let value = || line.split(':').nth(1).map(|v| v.trim().to_string());
            if line.starts_with("physical id") {
                package = value();
            } else if line.starts_with("core id") {
                core = value();
            } else if line.trim().is_empty() {
                if let (Some(p), Some(c)) = (package.take(), core.take()) {
                    cores.insert((p, c));
                }
            }
        }
        (!cores.is_empty()).then_some(cores.len())
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        None
    }
}

/// The cores Windows counts: one record of each, of the processor
/// relationship.
#[cfg(windows)]
fn windows_cores() -> Option<usize> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLogicalProcessorInformationEx(relationship: i32, buffer: *mut u8, length: *mut u32) -> i32;
    }
    // RelationProcessorCore.
    const CORE: i32 = 0;
    let mut length = 0u32;
    // SAFETY: a null buffer asks for the length it needs.
    unsafe { GetLogicalProcessorInformationEx(CORE, std::ptr::null_mut(), &mut length) };
    if length == 0 {
        return None;
    }
    let mut buffer = vec![0u8; length as usize];
    // SAFETY: the buffer is as long as the call said.
    if unsafe { GetLogicalProcessorInformationEx(CORE, buffer.as_mut_ptr(), &mut length) } == 0 {
        return None;
    }
    // Records of varying size: each starts with its relationship (u32) and
    // its size (u32).
    let (mut at, mut cores) = (0usize, 0usize);
    while at + 8 <= length as usize {
        let size = u32::from_ne_bytes(buffer[at + 4..at + 8].try_into().ok()?) as usize;
        if size == 0 {
            break;
        }
        cores += 1;
        at += size;
    }
    (cores > 0).then_some(cores)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use spline_airfoil_designer::analysis::FAIRNESS_VERSION;

    /// A project whose runs lack measures (as the import of formats 1 and
    /// 2 leaves them, and the reading of format 3.0), or hold curvature
    /// measures of an older measuring, gets them all, as the fits' own
    /// reports have them, in place: no run is copied; a run fitted again
    /// meanwhile keeps its own; a run deleted meanwhile gets them where it
    /// waits to be restored; a project that lacks nothing starts no
    /// measuring.
    #[test]
    fn the_runs_get_what_they_lack() {
        let mut h = crate::ui_tests::harness();
        for points in [8, 10, 12] {
            h.state_mut().new_naca_airfoil("2412", 41, true);
            h.run_steps(2);
            h.state_mut().settings.control_points.value.set(points);
            h.run_steps(2);
            h.state_mut().on_fit();
            crate::ui_tests::finish(&mut h);
        }
        let mut project = h.state().projects.file.clone().unwrap();
        drop(h);
        let full: Vec<Report> = project.runs.iter().map(|r| r.result.report.clone().unwrap()).collect();
        assert!(Measuring::start(&project).is_none(), "nothing to measure");
        for (i, run) in project.runs.iter_mut().enumerate() {
            let report = Arc::make_mut(run).result.report.as_mut().unwrap();
            // The first run's curvature measures as an older measuring
            // took them, the others' none.
            match (i, report.fairness.as_mut()) {
                (0, Some(f)) => (f.version, f.max_curvature) = (FAIRNESS_VERSION - 1, f.max_curvature / 2.0),
                _ => report.fairness = None,
            }
            report.shape = None;
            report.shape_measured = false;
            report.worst_point = None;
            report.run_back = None;
        }
        let mut m = Measuring::start(&project).unwrap();
        assert_eq!(m.len(), 3);
        let measured = to_the_end(&mut m);
        // Of the second run fitted again since: its own report stays.
        let mut refit = project.runs[1].as_ref().clone();
        refit.result.section_control_points[0][1].y += 1e-3;
        refit.result.report = Some(Report { fairness: None, ..full[1].clone() });
        project.runs[1] = Arc::new(refit);
        // The third deleted.
        let mut deleted = vec![project.runs.pop().unwrap()];
        let before: Vec<*const Run> = project.runs.iter().chain(&deleted).map(Arc::as_ptr).collect();
        let mut moved = Vec::new();
        assert_eq!(m.adopt(measured, &mut project.runs, deleted.iter_mut(), &mut moved), Adopted { curvature: true, shape: true });
        assert!(moved.is_empty());
        assert_eq!(project.runs[0].result.report.as_ref(), Some(&full[0]));
        assert_eq!(project.runs[1].result.report.as_ref().unwrap().fairness, None);
        assert_eq!(deleted[0].result.report.as_ref(), Some(&full[2]));
        let after: Vec<*const Run> = project.runs.iter().chain(&deleted).map(Arc::as_ptr).collect();
        assert_eq!(before, after, "each run took its measures in place");
    }

    /// A run whose measuring panics, a broken curve's, stays as it was and
    /// holds nothing up: the others get what they lack, and the measuring
    /// ends.
    #[test]
    fn a_run_that_cannot_be_measured_holds_nothing_up() {
        let mut h = crate::ui_tests::harness();
        crate::test_support::fit_new_naca(&mut h, "2412", 41);
        let mut project = h.state().projects.file.clone().unwrap();
        drop(h);
        let full = project.runs[0].result.report.clone();
        let run = Arc::make_mut(&mut project.runs[0]);
        let report = run.result.report.as_mut().unwrap();
        (report.fairness, report.shape, report.shape_measured) = (None, None, false);
        let mut broken = run.clone();
        broken.number += 1;
        broken.result.section_knots.iter_mut().for_each(Vec::clear);
        project.runs.insert(0, Arc::new(Run { number: 0, ..broken.clone() }));
        project.runs.push(Arc::new(broken));
        let before = project.runs.clone();
        let mut m = Measuring::start(&project).unwrap();
        let measured = to_the_end(&mut m);
        let _ = m.adopt(measured, &mut project.runs, std::iter::empty(), &mut Vec::new());
        assert_eq!(project.runs[1].result.report, full);
        assert_eq!((&project.runs[0], &project.runs[2]), (&before[0], &before[2]));
    }

    /// Without threads the frames measure, a run each at least: the one run
    /// has its measures after the first.
    #[test]
    fn without_threads_the_frames_measure() {
        let mut h = crate::ui_tests::harness();
        crate::test_support::fit_new_naca(&mut h, "2412", 41);
        let mut project = h.state().projects.file.clone().unwrap();
        drop(h);
        let full = project.runs[0].result.report.clone();
        let report = Arc::make_mut(&mut project.runs[0]).result.report.as_mut().unwrap();
        (report.fairness, report.shape, report.shape_measured) = (None, None, false);
        let mut m = Measuring::start(&project).unwrap();
        // Begun, but no thread started.
        m.waiting = 0;
        assert!(m.needs_frames());
        let measured = m.poll();
        assert!(m.finished());
        let _ = m.adopt(measured, &mut project.runs, std::iter::empty(), &mut Vec::new());
        assert_eq!(project.runs[0].result.report, full);
    }

    /// The runs get what was measured of them every few seconds, long before
    /// the last is measured, their curvature measures and their shapes, and
    /// nothing between. Review finding 885.
    #[test]
    fn what_is_measured_is_handed_over_every_few_seconds() {
        let mut h = crate::ui_tests::harness();
        crate::test_support::fit_new_naca(&mut h, "2412", 41);
        let mut project = h.state().projects.file.clone().unwrap();
        drop(h);
        let full = project.runs[0].result.report.clone();
        let mut lacking = project.runs[0].as_ref().clone();
        let report = lacking.result.report.as_mut().unwrap();
        (report.fairness, report.run_back, report.shape, report.shape_measured) = (None, None, None, false);
        // Far more than a frame's share measures.
        project.runs = (1..=300).map(|number| Arc::new(Run { number, ..lacking.clone() })).collect();
        let mut m = Measuring::start(&project).unwrap();
        // Begun, but no thread started: each poll measures a frame's share.
        m.waiting = 0;
        assert!(m.poll().is_empty(), "not due yet");
        m.last_delivery = Instant::now().checked_sub(DELIVER_EVERY).unwrap();
        let some = m.poll();
        assert!(!some.is_empty() && !m.finished(), "some are measured, and handed over");
        assert!(m.poll().is_empty(), "the next when they are due again");
        let _ = m.adopt(some, &mut project.runs, std::iter::empty(), &mut Vec::new());
        assert_eq!(project.runs[0].result.report, full);
        assert!(project.runs[299].result.report.as_ref().unwrap().lacks_curvature());
    }

    /// Polls the measuring until it has ended, and gives all it measured.
    fn to_the_end(m: &mut Measuring) -> Delivery {
        let began = Instant::now();
        let mut measured = Vec::new();
        while !m.finished() {
            assert!(began.elapsed() < Duration::from_secs(20), "the measuring ends");
            measured.extend(m.poll().0);
            std::thread::sleep(Duration::from_millis(1));
        }
        Delivery(measured)
    }

    /// The measuring leaves the window a core of its own: fewer threads
    /// than the processor has cores, where it has more than one.
    #[test]
    fn the_measuring_leaves_a_core_to_the_window() {
        let logical = std::thread::available_parallelism().map_or(1, |n| n.get());
        let cores = physical_cores();
        #[cfg(windows)]
        assert!(cores.is_some_and(|c| c >= 1 && c <= logical), "{cores:?} of {logical}");
        let threads = threads();
        assert!(threads >= 1);
        if let Some(c) = cores.filter(|c| *c > 1) {
            assert_eq!(threads, c - 1);
        }
        println!("{threads} measuring threads, {cores:?} cores, {logical} hardware threads");
    }
}
