//! Project files (`.asfproj`): airfoils and the fit runs made on them.
//!
//! UTF-8 JSON with two-space indentation, a list of numbers on one line,
//! floats in shortest round-trip form and non-finite numbers as the strings
//! `"Infinity"`/`"NaN"`. Projects of format 1 (one airfoil, as the Python
//! application wrote them) are read; format 2 is written.
//!
//! This module holds the project as the application keeps it and writes
//! its files safely; `legacy` reads the text of formats 1 and 2 and writes
//! that of format 2, and [`wire`] carries a fit to the browser version's
//! worker and back. [`model`] and [`v3`] are the project of format 3 and
//! its file, which the application moves to next; [`import`] brings a file
//! of format 1 or 2 into that project.

use std::path::Path;

use crate::geometry::{AirfoilData, Seam};
use crate::models::{FitResult, IterationRecord, OptimizationConfig, SplineConfig};
use crate::{Error, Result};

pub mod import;
mod legacy;
pub mod model;
pub mod v3;
pub mod wire;

#[cfg(not(target_arch = "wasm32"))]
pub use legacy::save_project;
pub use legacy::{
    load_project, parse_project, project_text, project_text_to_save, Json, LoadedProject, ProjectReader, ProjectWriter, OLD_TOLERANCE_SMOOTHING,
};

/// 1.1: a tolerance run's `smoothing_weight` is the weight it was fitted
/// with; before, tolerance fits ignored it and used
/// [`OLD_TOLERANCE_SMOOTHING`].
/// 1.2: tolerance searches (`tolerance_searches`), whose fits are
/// fixed-count runs with a `search` key; readers of 1.0 see those runs as
/// plain fixed-count runs.
/// 2.0: several airfoils (`airfoils`, each with an `airfoil_id`; every run
/// and search names its `airfoil`), without the copies format 1 carried
/// (`airfoil.sections`, `airfoil.num_sections`, `result.degree`,
/// `metadata.format_version`), a list of numbers on one line and the loss
/// history as three lists.
pub const FORMAT_VERSION: &str = "2.0.0";

/// Where and when a project was written.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectMetadata {
    pub format_version: String,
    pub created: String,
    pub modified: String,
    pub app_version: String,
    pub platform: String,
}

impl ProjectMetadata {
    /// Metadata of a project created now (or at `created`).
    pub fn new(created: Option<String>) -> Self {
        let now = now_iso();
        ProjectMetadata {
            format_version: FORMAT_VERSION.into(),
            created: created.unwrap_or_else(|| now.clone()),
            modified: now,
            app_version: crate::VERSION.into(),
            platform: platform(),
        }
    }
}

/// One fit with its settings.
#[derive(Debug, Clone, PartialEq)]
pub struct OptimizationRun {
    pub run_id: String,
    /// 1, 2, ... in the order runs were added; 0 until numbered.
    pub number: usize,
    /// The airfoil it fitted (its id in the project).
    pub airfoil: String,
    pub timestamp: String,
    pub spline_config: SplineConfig,
    pub optimization_config: OptimizationConfig,
    pub result: FitResult,
    pub loss_history: Vec<IterationRecord>,
    /// The tolerance search this run is a fit of (its `search_id`).
    pub search: Option<String>,
}

impl OptimizationRun {
    /// Control points per section, as the sidebar sets them. Where the
    /// sections differ: of a run cut at corners, the most of any section
    /// (one at a corner takes what its points determine of the count); of
    /// tolerance runs of older projects, of the chain.
    pub fn control_points_per_section(&self) -> usize {
        let most = self.result.section_control_points.iter().map(Vec::len).max();
        match most {
            Some(most) if self.spline_config.split_at_corners => most,
            _ => self.result.control_points_per_section(),
        }
    }
}

/// A tolerance search: its settings (the start count, the tolerance) and
/// how it ended. Its fits are runs of their own, fixed-count runs that name
/// it, each exactly the run its count makes on its own.
#[derive(Debug, Clone, PartialEq)]
pub struct ToleranceSearch {
    pub search_id: String,
    /// 1, 2, ... in the order searches were added.
    pub number: usize,
    /// The airfoil it fitted (its id in the project).
    pub airfoil: String,
    pub timestamp: String,
    /// The sidebar's settings: `num_control_points` is the start count.
    pub spline_config: SplineConfig,
    /// With the tolerance.
    pub optimization_config: OptimizationConfig,
    /// The run it ended on.
    pub result_run: String,
    /// Control points per section of that run.
    pub control_points: usize,
    pub max_deviation: f64,
    pub met: bool,
    pub message: String,
    pub fits: usize,
    pub evaluations: usize,
    pub elapsed_seconds: f64,
    pub cancelled: bool,
}

impl ToleranceSearch {
    pub fn tolerance(&self) -> f64 {
        self.optimization_config.tolerance.unwrap_or(f64::NAN)
    }
}

impl OptimizationRun {
    pub fn new(
        airfoil: &str,
        spline_config: SplineConfig,
        optimization_config: OptimizationConfig,
        result: FitResult,
        loss_history: Vec<IterationRecord>,
    ) -> Self {
        OptimizationRun {
            run_id: new_id(),
            number: 0,
            airfoil: airfoil.to_string(),
            timestamp: now_iso(),
            spline_config,
            optimization_config,
            result,
            loss_history,
            search: None,
        }
    }
}

/// An airfoil of a project. Its split is the one it was last fitted with.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectAirfoil {
    /// What its runs and searches name it by.
    pub id: String,
    pub data: AirfoilData,
}

/// Airfoils, their runs and their tolerance searches.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectFile {
    pub metadata: ProjectMetadata,
    pub airfoils: Vec<ProjectAirfoil>,
    pub runs: Vec<OptimizationRun>,
    pub searches: Vec<ToleranceSearch>,
}

impl Default for ProjectFile {
    fn default() -> Self {
        ProjectFile { metadata: ProjectMetadata::new(None), airfoils: vec![], runs: vec![], searches: vec![] }
    }
}

impl ProjectFile {
    /// A project of one airfoil, and that airfoil's id.
    pub fn new(airfoil: AirfoilData) -> (Self, String) {
        let mut project = ProjectFile::default();
        let id = project.add_airfoil(airfoil);
        (project, id)
    }

    pub fn airfoil(&self, id: &str) -> Option<&AirfoilData> {
        self.airfoils.iter().find(|a| a.id == id).map(|a| &a.data)
    }

    /// The junctions of an airfoil of the project cut for `config`, when
    /// that gives `junctions` of them: as the airfoil is kept, when it is
    /// cut for that section count and with or without corners as `config`
    /// says (in a project written while corners cut the outline themselves,
    /// also at corners beside the layout's junctions), else cut anew.
    fn seams_of(&self, airfoil: &str, config: &SplineConfig, junctions: usize) -> Option<Vec<Seam>> {
        let kept = self.airfoil(airfoil)?;
        let as_kept = kept.split.sections == config.num_sections && kept.split.corners == config.split_at_corners && kept.seams.len() == junctions;
        if as_kept {
            return Some(kept.seams.clone());
        }
        let seams = kept.resplit(config.split()).ok()?.seams;
        (seams.len() == junctions).then_some(seams)
    }

    /// The settings as a run that fitted an airfoil of the project with
    /// them, into a curve of `junctions` junctions, saves them: with the
    /// continuity as fitted ([`SplineConfig::as_fitted`]). As they are
    /// where the project does not tell how the airfoil was cut.
    pub fn config_as_fitted(&self, airfoil: &str, config: &SplineConfig, junctions: usize) -> SplineConfig {
        self.seams_of(airfoil, config, junctions).map_or_else(|| config.clone(), |seams| config.as_fitted(&seams))
    }

    /// The continuity at each junction of a run's curve, from the start of
    /// the outline on: `G0` (`C0`) at the corner the run joined, else what
    /// its settings give that junction. Nothing for a curve of one section.
    /// Where the project does not tell how the run's airfoil was cut, the
    /// junctions are those of the settings alone.
    pub fn junction_continuity(&self, run: &OptimizationRun) -> Vec<String> {
        let config = &run.spline_config;
        let junctions = run.result.section_control_points.len().saturating_sub(1);
        let specs = match self.seams_of(&run.airfoil, config, junctions) {
            Some(seams) => config.seam_specs(&seams),
            None => config.junction_specs(),
        };
        if specs.len() == junctions {
            specs
        } else {
            vec![]
        }
    }

    pub fn airfoil_mut(&mut self, id: &str) -> Option<&mut AirfoilData> {
        self.airfoils.iter_mut().find(|a| a.id == id).map(|a| &mut a.data)
    }

    /// The id of the airfoil with these points, names and decimals, however
    /// it is split.
    pub fn find_airfoil(&self, airfoil: &AirfoilData) -> Option<&str> {
        let same = |a: &AirfoilData| {
            a.coordinates == airfoil.coordinates && a.name == airfoil.name && a.filename == airfoil.filename && a.precision == airfoil.precision
        };
        self.airfoils.iter().find(|a| same(&a.data)).map(|a| a.id.as_str())
    }

    /// Adds an airfoil and returns its id; one the project holds already
    /// ([`Self::find_airfoil`]) stays as it is.
    pub fn add_airfoil(&mut self, airfoil: AirfoilData) -> String {
        if let Some(id) = self.find_airfoil(&airfoil) {
            return id.to_string();
        }
        let id = new_id();
        self.airfoils.push(ProjectAirfoil { id: id.clone(), data: airfoil });
        id
    }

    /// The runs of an airfoil, in the order they were added.
    pub fn airfoil_runs<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a OptimizationRun> + 'a {
        self.runs.iter().filter(move |r| r.airfoil == id)
    }

    pub fn search(&self, id: &str) -> Option<&ToleranceSearch> {
        self.searches.iter().find(|s| s.search_id == id)
    }

    /// The runs of a search, in the order they were added.
    pub fn search_runs<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a OptimizationRun> + 'a {
        self.runs.iter().filter(move |r| r.search.as_deref() == Some(id))
    }
}

/// Numbers the runs without a number (`<= 0`) after the largest one (or
/// `after`); returns the last number.
pub fn number_runs(runs: &mut [OptimizationRun], after: usize) -> usize {
    let mut last = runs.iter().map(|r| r.number).max().unwrap_or(0).max(after);
    for run in runs.iter_mut().filter(|r| r.number == 0) {
        last += 1;
        run.number = last;
    }
    last
}

/// A new run, search or airfoil id.
pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Numbers the searches without a number after the largest one.
pub fn number_searches(searches: &mut [ToleranceSearch]) {
    let mut last = searches.iter().map(|s| s.number).max().unwrap_or(0);
    for s in searches.iter_mut().filter(|s| s.number == 0) {
        last += 1;
        s.number = last;
    }
}

/// Local time with its UTC offset, always to the microsecond:
/// `2026-12-07T10:13:02.114502+01:00`. The offset makes dates of different
/// time zones (and either side of a clock change) comparable; dates read
/// from older projects have none.
pub fn now_iso() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.6f%:z").to_string()
}

fn platform() -> String {
    match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "Darwin",
        "linux" => "Linux",
        _ if cfg!(target_arch = "wasm32") => "Web",
        other => other,
    }
    .to_string()
}

// ---------------------------------------------------------------------------
// Files

/// Says why `path` cannot be written over, when it is read-only.
#[cfg(not(target_arch = "wasm32"))]
pub fn check_writable(path: &Path) -> Result<()> {
    if let Ok(meta) = std::fs::metadata(path) {
        if meta.permissions().readonly() {
            crate::bail!("{} is read-only.", path.display());
        }
    }
    Ok(())
}

/// Writes the text of a project to `path` atomically (a temporary file in
/// the target directory replaces the target). A failure leaves an existing
/// file untouched.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_project_text(text: &str, path: &Path) -> Result<()> {
    let io = |e: std::io::Error| Error::new(e.to_string());
    check_writable(path)?;
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut temp = tempfile::Builder::new().prefix(".").suffix(".tmp").tempfile_in(dir).map_err(io)?;
    use std::io::Write;
    temp.write_all(text.as_bytes()).map_err(io)?;
    temp.as_file().sync_all().map_err(io)?;
    if let Ok(meta) = std::fs::metadata(path) {
        temp.as_file().set_permissions(meta.permissions()).map_err(io)?;
    }
    temp.persist(path).map_err(|e| io(e.error))?;
    Ok(())
}

/// The text of a project file (without a byte order mark).
pub fn read_project_text(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).map_err(|e| Error::new(e.to_string()))?;
    let mut text = String::from_utf8(bytes).map_err(|e| Error::new(format!("The file is not a project file: {}.", e.utf8_error())))?;
    if text.starts_with('\u{feff}') {
        text.drain(..'\u{feff}'.len_utf8());
    }
    Ok(text)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::models::ToleranceMetric;
    use crate::Vec2;

    /// A project of one airfoil and one run.
    pub(crate) fn project() -> ProjectFile {
        let pts = bspline_varpro::airfoil::Naca4::new("0012", true).unwrap().points(11);
        let airfoil = AirfoilData::new(pts, 2, "naca0012", "NACA 0012", 6).unwrap();
        let result = FitResult {
            section_control_points: vec![vec![Vec2::new(1.0, 0.0), Vec2::new(0.1, 0.06)], vec![Vec2::new(0.1, 0.06), Vec2::new(1.0, 0.0)]],
            degree: 5,
            final_error: 1.5e-7,
            num_iterations: 3,
            num_evaluations: 4,
            elapsed_seconds: 0.25,
            converged: true,
            cancelled: false,
            section_knots: vec![vec![0.0, 0.0, 1.0, 1.0]; 2],
            report: None,
            rms_error: 1e-7,
            message: String::new(),
        };
        let (mut p, id) = ProjectFile::new(airfoil);
        p.runs.push(OptimizationRun::new(
            &id,
            SplineConfig::default(),
            OptimizationConfig::default(),
            result,
            vec![IterationRecord { iteration: 1, error: 0.5, elapsed_seconds: 0.0 }],
        ));
        number_runs(&mut p.runs, 0);
        p
    }

    /// The project with a tolerance search of one fit.
    pub(crate) fn with_search(mut p: ProjectFile) -> ProjectFile {
        let mut run = p.runs[0].clone();
        run.run_id = "fit-of-search".into();
        run.number = 0;
        run.search = Some("s1".into());
        p.runs.push(run);
        number_runs(&mut p.runs, 0);
        p.searches.push(ToleranceSearch {
            search_id: "s1".into(),
            number: 1,
            airfoil: p.airfoils[0].id.clone(),
            timestamp: "2026-11-19T10:00:00".into(),
            spline_config: SplineConfig::default(),
            optimization_config: OptimizationConfig {
                tolerance: Some(1e-4),
                tolerance_metric: ToleranceMetric::RmsDeviation,
                ..OptimizationConfig::default()
            },
            result_run: "fit-of-search".into(),
            control_points: 2,
            max_deviation: 9e-5,
            met: true,
            message: "Within tolerance 0.0001.".into(),
            fits: 1,
            evaluations: 4,
            elapsed_seconds: 0.25,
            cancelled: false,
        });
        p
    }

    /// A project of two airfoils, three runs and a search.
    pub(crate) fn larger_project() -> ProjectFile {
        let mut p = with_search(project());
        let other = AirfoilData::new(bspline_varpro::airfoil::Naca4::new("2412", true).unwrap().points(11), 2, "naca2412", "NACA 2412", 6).unwrap();
        let second = p.add_airfoil(other);
        let mut run = p.runs[0].clone();
        run.run_id = new_id();
        run.number = 0;
        run.airfoil = second;
        p.runs.push(run);
        number_runs(&mut p.runs, 0);
        p
    }

    /// A date of now is local time with its UTC offset and six fraction
    /// digits (also on a whole second), and names the instant it was taken.
    #[test]
    fn now_iso_has_an_offset() {
        let before = chrono::Utc::now();
        let date = now_iso();
        let after = chrono::Utc::now();
        let form = regex::Regex::new(r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{6}[+-]\d\d:\d\d$").unwrap();
        assert!(form.is_match(&date), "{date}");
        let instant = chrono::DateTime::parse_from_rfc3339(&date).unwrap();
        // To the microsecond: the clocks read after it are not before it.
        let micros = |t: chrono::DateTime<chrono::Utc>| t.timestamp_micros();
        assert!((micros(before)..=micros(after)).contains(&instant.timestamp_micros()), "{date}");
        assert_eq!(instant.offset().local_minus_utc(), chrono::Local::now().offset().local_minus_utc(), "{date}");
    }

    /// The continuity of a run's junctions is that of its curve: the
    /// settings' where the outline has no corner there, none for one section.
    #[test]
    fn a_run_has_the_continuity_of_its_curve() {
        let mut p = project();
        let run = p.runs[0].clone();
        assert!(run.spline_config.split_at_corners);
        assert_eq!(p.junction_continuity(&run), ["G3"]);
        // Per junction, and parametric.
        let mut listed = run.clone();
        listed.spline_config.junction_continuity = vec!["C1".into()];
        assert_eq!(p.junction_continuity(&listed), ["C1"]);
        // One section: no junction, whatever the settings say.
        let mut one = run.clone();
        one.result.section_control_points.truncate(1);
        assert!(p.junction_continuity(&one).is_empty());
        // Sections the airfoil is not cut into (a corner the run found in
        // an airfoil that is another now): not told.
        let mut three = run.clone();
        three.result.section_control_points.push(three.result.section_control_points[0].clone());
        assert!(p.junction_continuity(&three).is_empty());
        // Without its airfoil: what the settings give.
        p.airfoils.clear();
        assert_eq!(p.junction_continuity(&run), ["G3"]);
    }
}
