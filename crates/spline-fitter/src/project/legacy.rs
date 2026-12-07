//! The text of project files of formats 1 and 2: the stepped reader with
//! its JSON tree, the decoders and the migrations of older projects, and the
//! writer of format 2.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use bspline_varpro::numfmt::shortest;
use bspline_varpro::KnotPlacement;

use super::{
    new_id, now_iso, number_runs, number_searches, read_project_text, OptimizationRun, ProjectAirfoil, ProjectFile, ProjectMetadata,
    ToleranceSearch, FORMAT_VERSION,
};
use crate::analysis::{FairnessReport, JunctionReport, Report, ShapeReport};
use crate::geometry::{AirfoilData, Seam, Split};
use crate::models::{
    placement_from_value, placement_value, ContinuityMode, FitResult, IterationRecord, OptimizationConfig, OptimizerType, Parameterization,
    SplineConfig, ToleranceMetric,
};
use crate::{bail, Error, Result, Vec2};

/// The smoothing weight of tolerance fits in projects before format 1.1.
pub const OLD_TOLERANCE_SMOOTHING: f64 = 1e-7;

// ---------------------------------------------------------------------------
// JSON values with the distinctions the file format keeps

/// A JSON value that keeps integers and floats apart and allows
/// non-finite floats.
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

fn obj(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn float(v: f64) -> Json {
    Json::Float(v)
}

fn int(v: usize) -> Json {
    Json::Int(v as i64)
}

fn opt_float(v: Option<f64>) -> Json {
    v.map_or(Json::Null, Json::Float)
}

fn string(s: &str) -> Json {
    Json::Str(s.to_string())
}

fn points(p: &[Vec2]) -> Json {
    Json::Array(p.iter().map(|p| Json::Array(vec![float(p.x), float(p.y)])).collect())
}

fn floats(v: &[f64]) -> Json {
    Json::Array(v.iter().map(|&x| float(x)).collect())
}

fn ints(v: &[usize]) -> Json {
    Json::Array(v.iter().map(|&x| int(x)).collect())
}

impl Json {
    /// Text as Python's `json.dumps(indent=2, ensure_ascii=False)` writes it,
    /// but a list that holds no list or object (a point, a knot vector) on
    /// one line.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, 0);
        out
    }

    fn write(&self, out: &mut String, depth: usize) {
        let indent = |out: &mut String, d: usize| {
            out.push('\n');
            out.push_str(&"  ".repeat(d));
        };
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Int(i) => out.push_str(&i.to_string()),
            // Non-finite numbers are written as strings, so a project is standard JSON.
            Json::Float(f) if f.is_nan() => out.push_str("\"NaN\""),
            Json::Float(f) if f.is_infinite() => out.push_str(if *f > 0.0 { "\"Infinity\"" } else { "\"-Infinity\"" }),
            Json::Float(f) => out.push_str(&shortest(*f)),
            Json::Str(s) => out.push_str(&serde_json::to_string(s).unwrap()),
            Json::Object(items) if items.is_empty() => out.push_str("{}"),
            Json::Array(items) if items.iter().all(|i| !matches!(i, Json::Array(_) | Json::Object(_))) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    item.write(out, depth);
                }
                out.push(']');
            }
            Json::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    indent(out, depth + 1);
                    item.write(out, depth + 1);
                }
                indent(out, depth);
                out.push(']');
            }
            Json::Object(items) => {
                out.push('{');
                for (i, (key, value)) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    indent(out, depth + 1);
                    out.push_str(&serde_json::to_string(key).unwrap());
                    out.push_str(": ");
                    value.write(out, depth + 1);
                }
                indent(out, depth);
                out.push('}');
            }
        }
    }

    /// Parses JSON text, also accepting the bare `NaN`, `Infinity` and
    /// `-Infinity` of older projects.
    pub fn parse(text: &str) -> std::result::Result<Json, String> {
        // Only a text with an N or an I can hold a bare NaN or Infinity.
        let value: serde_json::Result<serde_json::Value> = if text.bytes().any(|b| b == b'N' || b == b'I') {
            serde_json::from_str(&mark_non_finite(text))
        } else {
            serde_json::from_str(text)
        };
        value.map(Json::from_value).map_err(|e| e.to_string())
    }

    fn from_value(value: serde_json::Value) -> Json {
        use serde_json::Value;
        match value {
            Value::Null => Json::Null,
            Value::Bool(b) => Json::Bool(b),
            Value::Number(n) => n.as_i64().map_or_else(|| Json::Float(n.as_f64().unwrap_or(f64::NAN)), Json::Int),
            Value::String(s) => match s.as_str() {
                NAN_MARK => Json::Float(f64::NAN),
                INF_MARK => Json::Float(f64::INFINITY),
                NEG_INF_MARK => Json::Float(f64::NEG_INFINITY),
                _ => Json::Str(s),
            },
            Value::Array(items) => Json::Array(items.into_iter().map(Json::from_value).collect()),
            Value::Object(map) => Json::Object(map.into_iter().map(|(k, v)| (k, Json::from_value(v))).collect()),
        }
    }

    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(items) => items.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    fn is_null(&self) -> bool {
        matches!(self, Json::Null)
    }
}

const NAN_MARK: &str = "\u{0}NaN";
const INF_MARK: &str = "\u{0}Infinity";
const NEG_INF_MARK: &str = "\u{0}-Infinity";

/// The text with bare `NaN` / `Infinity` / `-Infinity` (outside strings)
/// replaced by marker strings standard JSON can hold.
fn mark_non_finite(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_string = false;
    let mut escaped = false;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if in_string {
            in_string = escaped || c != '"';
            escaped = !escaped && c == '\\';
        } else if c == '"' {
            in_string = true;
        } else {
            let replacement = [("-Infinity", NEG_INF_MARK), ("Infinity", INF_MARK), ("NaN", NAN_MARK)]
                .into_iter()
                .find(|(token, _)| rest.starts_with(token));
            if let Some((token, mark)) = replacement {
                out.push_str(&serde_json::to_string(mark).unwrap());
                rest = &rest[token.len()..];
                continue;
            }
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

// ---------------------------------------------------------------------------
// Encoding

/// An airfoil: its points and where they are split (the sections follow
/// from the two).
fn encode_airfoil(a: &AirfoilData) -> Json {
    let mut json = obj(vec![
        ("name", string(&a.name)),
        ("filename", string(&a.filename)),
        ("precision", Json::Int(a.precision as i64)),
        ("coordinates", points(&a.coordinates)),
        ("junction_indices", ints(&a.junction_indices)),
    ]);
    // An airfoil cut at its corners says what each junction is; one cut
    // by the section count alone has only the junction indices.
    if a.split.corners {
        if let Json::Object(fields) = &mut json {
            fields.push(("split_at_corners".into(), Json::Bool(true)));
            fields.push(("layout_sections".into(), int(a.split.sections)));
            fields.push(("section_points".into(), int(a.split.least)));
            fields.push(("corner_junctions".into(), Json::Array(a.seams.iter().map(|s| Json::Bool(s.corner)).collect())));
            fields.push(("layout_junctions".into(), Json::Array(a.seams.iter().map(|s| s.layout.map_or(Json::Null, int)).collect())));
        }
    }
    json
}

fn encode_spline_config(c: &SplineConfig) -> Json {
    let mut json = obj(vec![
        ("degree", int(c.degree)),
        ("num_control_points", int(c.num_control_points)),
        ("num_sections", int(c.num_sections)),
        ("continuity", string(c.continuity.name())),
        ("geometric_continuity", Json::Bool(c.geometric_continuity)),
        ("junction_continuity", Json::Array(c.junction_continuity.iter().map(|s| string(s)).collect())),
    ]);
    // Written only when set: settings without it keep the layout of format
    // 1.0, and are read as they were made, without it.
    if let Json::Object(fields) = &mut json {
        if c.split_at_corners {
            fields.push(("split_at_corners".into(), Json::Bool(true)));
        }
        if c.bezier {
            fields.push(("bezier".into(), Json::Bool(true)));
        }
    }
    json
}

fn encode_optimization_config(c: &OptimizationConfig) -> Json {
    let mut json = obj(vec![
        ("optimizer", string(c.optimizer.value())),
        ("smoothing_weight", float(c.smoothing_weight)),
        ("optimize_le_position", Json::Bool(c.optimize_le_position)),
        ("parameterization", string(c.parameterization.value())),
        ("tolerance", opt_float(c.tolerance)),
        ("knot_placement", string(placement_value(c.knot_placement))),
        ("min_knot_gap", float(c.min_knot_gap)),
        // Kept for older readers: data parameters given by the caller, never set.
        ("custom_parameters", Json::Null),
    ]);
    // Written only when not the default, so other projects keep the layout
    // of format 1.0.
    if c.tolerance_metric != ToleranceMetric::MaxDeviation {
        if let Json::Object(fields) = &mut json {
            fields.push(("tolerance_metric".into(), string(c.tolerance_metric.value())));
        }
    }
    json
}

fn encode_report(r: &Report) -> Json {
    let mut fields = vec![
        ("max_deviation", float(r.max_deviation)),
        ("rms_deviation", float(r.rms_deviation)),
        ("section_max_deviation", floats(&r.section_max_deviation)),
        ("control_points", int(r.control_points)),
        ("section_control_points", ints(&r.section_control_points)),
        ("section_interior_knots", ints(&r.section_interior_knots)),
        ("degree", int(r.degree)),
        ("tolerance", opt_float(r.tolerance)),
        ("precision_floor", opt_float(r.precision_floor)),
    ];
    if r.tolerance_metric != ToleranceMetric::MaxDeviation {
        fields.push(("tolerance_metric", string(r.tolerance_metric.value())));
    }
    if let Some(f) = &r.fairness {
        fields.extend([
            ("curvature_extrema", int(f.curvature_extrema)),
            ("roughness", float(f.roughness)),
            ("max_curvature_slope", float(f.max_curvature_slope)),
            ("max_curvature", float(f.max_curvature)),
            (
                "junctions",
                Json::Array(
                    f.junctions
                        .iter()
                        .map(|j| {
                            obj(vec![
                                ("gap", float(j.gap)),
                                ("tangent_angle_deg", float(j.tangent_angle_deg)),
                                ("curvature_jump", float(j.curvature_jump)),
                                ("curvature_slope_jump", float(j.curvature_slope_jump)),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("leading_edge_radius", opt_float(f.leading_edge_radius)),
        ]);
    }
    let shape = r.shape.as_ref();
    if r.shape_measured {
        fields.extend([
            ("max_thickness", opt_float(shape.map(|s| s.max_thickness))),
            ("max_thickness_x", opt_float(shape.map(|s| s.max_thickness_x))),
            ("max_camber", opt_float(shape.map(|s| s.max_camber))),
            ("max_camber_x", opt_float(shape.map(|s| s.max_camber_x))),
        ]);
    }
    obj(fields)
}

/// Whether every section's knots are, bit for bit, the open uniform ones
/// its control points would be given.
fn open_uniform(r: &FitResult) -> bool {
    let same = |a: &[f64], b: &[f64]| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits());
    crate::models::open_uniform_sections(r.degree, &r.section_control_points)
        .is_ok_and(|uniform| uniform.len() == r.section_knots.len() && uniform.iter().zip(&r.section_knots).all(|(u, k)| same(u, k)))
}

/// A run's result. Direct LSQ gives no knots of its own, and this format
/// writes none for it (null: open uniform), as it always has.
fn encode_fit_result(r: &FitResult, optimizer: OptimizerType) -> Json {
    let knots = if optimizer == OptimizerType::DirectLsq && open_uniform(r) {
        Json::Null
    } else {
        Json::Array(r.section_knots.iter().map(|v| floats(v)).collect())
    };
    obj(vec![
        ("final_error", float(r.final_error)),
        ("num_iterations", int(r.num_iterations)),
        ("num_evaluations", int(r.num_evaluations)),
        ("elapsed_seconds", float(r.elapsed_seconds)),
        ("converged", Json::Bool(r.converged)),
        ("cancelled", Json::Bool(r.cancelled)),
        ("section_knots", knots),
        ("report", r.report.as_ref().map_or(Json::Null, encode_report)),
        ("rms_error", float(r.rms_error)),
    ])
}

fn encode_run(run: &OptimizationRun) -> Json {
    let mut fields = vec![
        ("run_id", string(&run.run_id)),
        ("number", int(run.number)),
        ("airfoil", string(&run.airfoil)),
        ("timestamp", string(&run.timestamp)),
        ("spline_config", encode_spline_config(&run.spline_config)),
        ("optimization_config", encode_optimization_config(&run.optimization_config)),
        ("result", encode_fit_result(&run.result, run.optimization_config.optimizer)),
        (
            "loss_history",
            obj(vec![
                ("iter", Json::Array(run.loss_history.iter().map(|r| int(r.iteration)).collect())),
                ("error", Json::Array(run.loss_history.iter().map(|r| float(r.error)).collect())),
                ("time", Json::Array(run.loss_history.iter().map(|r| float(r.elapsed_seconds)).collect())),
            ]),
        ),
        ("section_control_points", Json::Array(run.result.section_control_points.iter().map(|s| points(s)).collect())),
    ];
    if let Some(search) = &run.search {
        fields.push(("search", string(search)));
    }
    obj(fields)
}

fn encode_search(s: &ToleranceSearch) -> Json {
    obj(vec![
        ("search_id", string(&s.search_id)),
        ("number", int(s.number)),
        ("airfoil", string(&s.airfoil)),
        ("timestamp", string(&s.timestamp)),
        ("spline_config", encode_spline_config(&s.spline_config)),
        ("optimization_config", encode_optimization_config(&s.optimization_config)),
        ("result_run", string(&s.result_run)),
        ("control_points", int(s.control_points)),
        ("max_deviation", float(s.max_deviation)),
        ("met", Json::Bool(s.met)),
        ("message", string(&s.message)),
        ("fits", int(s.fits)),
        ("evaluations", int(s.evaluations)),
        ("elapsed_seconds", float(s.elapsed_seconds)),
        ("cancelled", Json::Bool(s.cancelled)),
    ])
}

/// An airfoil of a project as its file has it.
fn encode_project_airfoil(a: &ProjectAirfoil) -> Json {
    let mut json = encode_airfoil(&a.data);
    if let Json::Object(fields) = &mut json {
        fields.insert(0, ("airfoil_id".into(), string(&a.id)));
    }
    json
}

/// The members of a project file before its lists.
fn encode_head(p: &ProjectFile) -> Json {
    let m = &p.metadata;
    // This format, whatever format the project was read from.
    obj(vec![
        ("format_version", string(FORMAT_VERSION)),
        (
            "metadata",
            obj(vec![
                ("created", string(&m.created)),
                ("modified", string(&m.modified)),
                ("app_version", string(&m.app_version)),
                ("platform", string(&m.platform)),
            ]),
        ),
    ])
}

/// The lists of a project file, in the order it has them after its head.
const WRITTEN_LISTS: [&str; 3] = ["airfoils", "optimization_runs", "tolerance_searches"];

/// How far the text of a project is written: the file's head, then the
/// items of its lists one by one.
#[derive(Debug, Clone, Copy, Default)]
struct Written {
    /// 0: the head is next; 1 to 3: a list of `WRITTEN_LISTS`; then done.
    part: usize,
    /// The next item of that list.
    item: usize,
    /// Items written, of all lists.
    items: usize,
}

impl Written {
    fn done(&self) -> bool {
        self.part > WRITTEN_LISTS.len()
    }
}

/// Writes the text of a project on by one step: the file's head, or an
/// item of a list (an airfoil, a run, a search); false when the text is
/// whole. A list without items is written with the step before it. The
/// steps together write what `Json::to_text` writes of the whole file as
/// one object.
fn write_step(p: &ProjectFile, at: &mut Written, out: &mut String) -> bool {
    if at.done() {
        return false;
    }
    let counts = [p.airfoils.len(), p.runs.len(), p.searches.len()];
    let open = |out: &mut String, part: usize| {
        out.push_str(",\n  ");
        out.push_str(&serde_json::to_string(WRITTEN_LISTS[part - 1]).unwrap());
        out.push_str(": [");
    };
    const END: &str = "\n}";
    match at.part {
        0 => {
            let head = encode_head(p).to_text();
            out.push_str(&head[..head.len() - END.len()]);
            at.part = 1;
        }
        part => {
            if at.item == 0 {
                open(out, part);
            } else {
                out.push(',');
            }
            out.push_str("\n    ");
            let item = match part {
                1 => encode_project_airfoil(&p.airfoils[at.item]),
                2 => encode_run(&p.runs[at.item]),
                _ => encode_search(&p.searches[at.item]),
            };
            item.write(out, 2);
            at.item += 1;
            at.items += 1;
            if at.item == counts[part - 1] {
                out.push_str("\n  ]");
                at.part += 1;
                at.item = 0;
            }
        }
    }
    while !at.done() && counts[at.part - 1] == 0 {
        open(out, at.part);
        out.push(']');
        at.part += 1;
    }
    if at.done() {
        out.push_str(END);
    }
    !at.done()
}

/// The text of a project file.
pub fn project_text(project: &ProjectFile) -> String {
    let (mut at, mut text) = (Written::default(), String::new());
    while write_step(project, &mut at, &mut text) {}
    text
}

/// A project as it is saved now: `modified` set to now, in this format.
fn stamp_to_save(project: &mut ProjectFile) {
    project.metadata.modified = now_iso();
    // Loading brought older runs to this format.
    project.metadata.format_version = FORMAT_VERSION.into();
}

/// The text of a project as it is saved now: `modified` set to now, in
/// this format.
pub fn project_text_to_save(project: &mut ProjectFile) -> String {
    stamp_to_save(project);
    project_text(project)
}

/// Makes the text of a project to save in steps, so that a window can show
/// how far the writing is and can give it up: the counterpart of
/// [`ProjectReader`]. A step ([`Self::advance`]) writes one airfoil, run or
/// search. The text is of the project as it was when the writer was made
/// (it keeps a copy), whatever happens to the project meanwhile, and is the
/// text [`project_text_to_save`] makes.
pub struct ProjectWriter {
    project: ProjectFile,
    at: Written,
    text: String,
}

impl ProjectWriter {
    /// Of the project as it is saved now: its `modified` is set to now.
    pub fn new(project: &mut ProjectFile) -> Self {
        stamp_to_save(project);
        ProjectWriter { project: project.clone(), at: Written::default(), text: String::new() }
    }

    /// The share of the project's airfoils, runs and searches that is
    /// written, 0 to 1.
    pub fn progress(&self) -> f32 {
        let p = &self.project;
        let items = p.airfoils.len() + p.runs.len() + p.searches.len();
        if self.at.done() || items == 0 {
            1.0
        } else {
            (self.at.items as f64 / items as f64) as f32
        }
    }

    /// Writes on by one step; false when the text is whole.
    pub fn advance(&mut self) -> bool {
        write_step(&self.project, &mut self.at, &mut self.text)
    }

    /// The whole text (what is left of it is written now).
    pub fn finish(mut self) -> String {
        while self.advance() {}
        self.text
    }
}

/// Writes a project atomically, with `modified` set to now. A failure
/// leaves an existing file untouched.
#[cfg(not(target_arch = "wasm32"))]
pub fn save_project(project: &mut ProjectFile, path: &Path) -> Result<()> {
    super::write_project_text(&project_text_to_save(project), path)
}

// ---------------------------------------------------------------------------
// Decoding

/// Reads one part of a project, naming it in errors. The worker's messages
/// are read with it too.
pub(super) struct Part<'a> {
    pub(super) json: &'a Json,
    pub(super) place: &'a str,
}

impl<'a> Part<'a> {
    pub(super) fn error(&self, message: impl std::fmt::Display) -> Error {
        Error::new(format!("{}: {message}.", self.place))
    }

    pub(super) fn field(&self, key: &str) -> Result<&'a Json> {
        match self.json {
            Json::Object(_) => self.json.get(key).ok_or_else(|| self.error(format_args!("the '{key}' field is missing"))),
            _ => Err(self.error("it is not an object")),
        }
    }

    pub(super) fn optional(&self, key: &str) -> Option<&'a Json> {
        self.json.get(key).filter(|v| !v.is_null())
    }

    /// A number; also the strings "NaN", "Infinity" and "-Infinity".
    pub(super) fn number_of(&self, key: &str, v: &Json) -> Result<f64> {
        match v {
            Json::Int(i) => Ok(*i as f64),
            Json::Float(f) => Ok(*f),
            Json::Str(s) if s == "NaN" => Ok(f64::NAN),
            Json::Str(s) if s == "Infinity" => Ok(f64::INFINITY),
            Json::Str(s) if s == "-Infinity" => Ok(f64::NEG_INFINITY),
            _ => Err(self.error(format_args!("'{key}' is not a number"))),
        }
    }

    pub(super) fn float(&self, key: &str) -> Result<f64> {
        self.number_of(key, self.field(key)?)
    }

    pub(super) fn float_or(&self, key: &str, default: f64) -> Result<f64> {
        self.optional(key).map_or(Ok(default), |v| self.number_of(key, v))
    }

    pub(super) fn opt_float(&self, key: &str) -> Result<Option<f64>> {
        self.optional(key).map(|v| self.number_of(key, v)).transpose()
    }

    pub(super) fn count_of(&self, key: &str, v: &Json) -> Result<usize> {
        match v {
            Json::Int(i) if *i >= 0 => Ok(*i as usize),
            Json::Float(f) if *f >= 0.0 && f.fract() == 0.0 => Ok(*f as usize),
            _ => Err(self.error(format_args!("'{key}' is not a count"))),
        }
    }

    pub(super) fn count(&self, key: &str) -> Result<usize> {
        self.count_of(key, self.field(key)?)
    }

    pub(super) fn count_or(&self, key: &str, default: usize) -> Result<usize> {
        self.optional(key).map_or(Ok(default), |v| self.count_of(key, v))
    }

    pub(super) fn bool_or(&self, key: &str, default: bool) -> Result<bool> {
        match self.optional(key) {
            None => Ok(default),
            Some(Json::Bool(b)) => Ok(*b),
            Some(_) => Err(self.error(format_args!("'{key}' is not true or false"))),
        }
    }

    pub(super) fn text_of(&self, key: &str, v: &'a Json) -> Result<&'a str> {
        match v {
            Json::Str(s) => Ok(s),
            _ => Err(self.error(format_args!("'{key}' is not a text"))),
        }
    }

    pub(super) fn text(&self, key: &str) -> Result<&'a str> {
        self.text_of(key, self.field(key)?)
    }

    pub(super) fn text_or(&self, key: &str, default: &'a str) -> Result<&'a str> {
        self.optional(key).map_or(Ok(default), |v| self.text_of(key, v))
    }

    pub(super) fn list_of(&self, key: &str, v: &'a Json) -> Result<&'a [Json]> {
        match v {
            Json::Array(items) => Ok(items),
            _ => Err(self.error(format_args!("'{key}' is not a list"))),
        }
    }

    pub(super) fn list(&self, key: &str) -> Result<&'a [Json]> {
        self.list_of(key, self.field(key)?)
    }

    pub(super) fn points_of(&self, key: &str, v: &'a Json) -> Result<Vec<Vec2>> {
        self.list_of(key, v)?
            .iter()
            .map(|p| {
                let xy = self.list_of(key, p)?;
                if xy.len() < 2 {
                    return Err(self.error(format_args!("a point of '{key}' has fewer than two coordinates")));
                }
                Ok(Vec2::new(self.number_of(key, &xy[0])?, self.number_of(key, &xy[1])?))
            })
            .collect()
    }

    pub(super) fn sections(&self, key: &str) -> Result<Vec<Vec<Vec2>>> {
        self.list(key)?.iter().map(|s| self.points_of(key, s)).collect()
    }

    pub(super) fn floats_of(&self, key: &str, v: &'a Json) -> Result<Vec<f64>> {
        self.list_of(key, v)?.iter().map(|x| self.number_of(key, x)).collect()
    }

    pub(super) fn counts(&self, key: &str) -> Result<Vec<usize>> {
        self.list(key)?.iter().map(|x| self.count_of(key, x)).collect()
    }
}

/// An airfoil; its sections are built from the coordinates and the junction
/// indices (the `sections` and `num_sections` of format 1 are not read).
/// One cut at its corners says what each junction is; without that every
/// junction is one of the layout, in order.
pub(super) fn decode_airfoil(json: &Json, place: &str) -> Result<AirfoilData> {
    let part = Part { json, place };
    let coordinates = part.points_of("coordinates", part.field("coordinates")?)?;
    let junction_indices = part.counts("junction_indices")?;
    let n = coordinates.len();
    // Without points there is no section to make (and no last point).
    if n < 2 {
        return Err(part.error("'coordinates' holds fewer than two points"));
    }
    let inside = junction_indices.iter().all(|&j| 1 <= j && j + 2 <= n);
    if !inside || junction_indices.windows(2).any(|w| w[1] <= w[0]) {
        return Err(part.error("the junction indices do not split the coordinates"));
    }
    let starts = std::iter::once(0).chain(junction_indices.iter().copied());
    let ends = junction_indices.iter().copied().chain(std::iter::once(n - 1));
    let sections = starts.zip(ends).map(|(a, b)| coordinates[a..=b].to_vec()).collect();
    let (seams, split) = if part.bool_or("split_at_corners", false)? {
        let corners = part
            .list("corner_junctions")?
            .iter()
            .map(|v| match v {
                Json::Bool(b) => Ok(*b),
                _ => Err(part.error("'corner_junctions' holds something other than true or false")),
            })
            .collect::<Result<Vec<bool>>>()?;
        let layout = part
            .list("layout_junctions")?
            .iter()
            .map(|v| if v.is_null() { Ok(None) } else { part.count_of("layout_junctions", v).map(Some) })
            .collect::<Result<Vec<Option<usize>>>>()?;
        let layout_sections = part.count("layout_sections")?;
        let seams: Vec<Seam> = corners.iter().zip(&layout).map(|(&corner, &layout)| Seam { corner, layout }).collect();
        let of_layout: Vec<usize> = layout.iter().flatten().copied().collect();
        let fits = corners.len() == junction_indices.len()
            && layout.len() == junction_indices.len()
            && seams.iter().all(|s| s.corner || s.layout.is_some())
            && of_layout.windows(2).all(|w| w[0] < w[1])
            && of_layout.iter().all(|&k| k + 1 < layout_sections);
        if !fits {
            return Err(part.error("the corner and layout junctions do not describe the junction indices"));
        }
        (seams, Split::at_corners(layout_sections, part.count_or("section_points", 0)?))
    } else {
        let seams = (0..junction_indices.len()).map(|k| Seam { corner: false, layout: Some(k) }).collect();
        (seams, Split::from(junction_indices.len() + 1))
    };
    Ok(AirfoilData {
        sections,
        coordinates,
        junction_indices,
        seams,
        split,
        filename: part.text_or("filename", "")?.to_string(),
        name: part.text_or("name", "")?.to_string(),
        precision: part.float_or("precision", 6.0)? as i32,
    })
}

pub(super) fn decode_spline_config(json: &Json, place: &str) -> Result<SplineConfig> {
    decode_spline_config_said(json, place).map(|(config, _)| config)
}

/// Spline settings, and the continuity the file names where it is none of
/// G0 to G3, which is read as G1: for the import to say so.
fn decode_spline_config_said(json: &Json, place: &str) -> Result<(SplineConfig, Option<String>)> {
    let part = Part { json, place };
    let named = part.text("continuity")?;
    let continuity = ContinuityMode::parse_or_default(named);
    let unknown = (!ContinuityMode::ALL.iter().any(|m| m.name().eq_ignore_ascii_case(named))).then(|| named.to_string());
    let geometric = match part.optional("geometric_continuity") {
        Some(Json::Bool(b)) => *b,
        Some(_) => return Err(part.error("'geometric_continuity' is not true or false")),
        // Older projects stored "continuity_type": "GEOMETRIC" or "PARAMETRIC".
        None => part.text_or("continuity_type", "")?.eq_ignore_ascii_case("GEOMETRIC"),
    };
    let junctions = match part.optional("junction_continuity") {
        None => vec![],
        Some(v) => part
            .list_of("junction_continuity", v)?
            .iter()
            .map(|s| part.text_of("junction_continuity", s).map(String::from))
            .collect::<Result<_>>()?,
    };
    let config = SplineConfig {
        degree: part.count("degree")?,
        num_control_points: part.count("num_control_points")?,
        num_sections: part.count_or("num_sections", 2)?,
        continuity,
        geometric_continuity: geometric,
        junction_continuity: junctions,
        bezier: part.bool_or("bezier", false)?,
        split_at_corners: part.bool_or("split_at_corners", false)?,
    }
    .validated()
    .map_err(|e| part.error(e.0.trim_end_matches('.')))?;
    Ok((config, unknown))
}

/// Settings of a run; also returns a warning for a retired or unknown optimizer.
pub(super) fn decode_optimization_config(json: &Json, place: &str) -> Result<(OptimizationConfig, Option<String>)> {
    let part = Part { json, place };
    let stored = part.text("optimizer")?;
    let (optimizer, known) = OptimizerType::from_value(stored);
    let warning = (stored.to_lowercase() != optimizer.value()).then(|| {
        let verb = if known { "was retired" } else { "is unknown" };
        format!("Optimizer '{stored}' {verb}; showing the run as {}.", optimizer.display_name())
    });
    let tolerance = part.opt_float("tolerance")?;
    let default_placement = if tolerance.is_none() { "uniform" } else { "free" };
    let knot_placement: KnotPlacement =
        placement_from_value(part.text_or("knot_placement", default_placement)?).map_err(|e| part.error(e.0.trim_end_matches('.')))?;
    let config = OptimizationConfig {
        optimizer,
        optimize_le_position: part.bool_or("optimize_le_position", false)?,
        smoothing_weight: part.float_or("smoothing_weight", 1e-3)?,
        parameterization: Parameterization::from_value(part.text_or("parameterization", "centripetal")?).map_err(|e| part.error(e.0))?,
        tolerance,
        tolerance_metric: ToleranceMetric::from_value(part.text_or("tolerance_metric", "max_deviation")?).map_err(|e| part.error(e.0))?,
        knot_placement,
        // Projects from before this setting were fitted with 0.001.
        min_knot_gap: part.float_or("min_knot_gap", 1e-3)?,
    };
    Ok((config.validated().map_err(|e| part.error(e.0))?, warning))
}

fn decode_report(json: &Json, place: &str) -> Result<Report> {
    let part = Part { json, place };
    let fairness = match part.optional("max_curvature") {
        None => None,
        Some(_) => Some(FairnessReport {
            curvature_extrema: part.count("curvature_extrema")?,
            roughness: part.float("roughness")?,
            max_curvature_slope: part.float("max_curvature_slope")?,
            max_curvature: part.float("max_curvature")?,
            junctions: match part.optional("junctions") {
                None => vec![],
                Some(list) => part
                    .list_of("junctions", list)?
                    .iter()
                    .map(|j| {
                        let p = Part { json: j, place };
                        Ok(JunctionReport {
                            gap: p.float("gap")?,
                            tangent_angle_deg: p.float("tangent_angle_deg")?,
                            curvature_jump: p.float("curvature_jump")?,
                            curvature_slope_jump: p.float("curvature_slope_jump")?,
                        })
                    })
                    .collect::<Result<_>>()?,
            },
            leading_edge_radius: part.opt_float("leading_edge_radius")?,
        }),
    };
    let shape_measured = part.json.get("max_thickness").is_some();
    let shape = match part.opt_float("max_thickness")? {
        None => None,
        Some(max_thickness) => Some(ShapeReport {
            max_thickness,
            max_thickness_x: part.float("max_thickness_x")?,
            max_camber: part.float("max_camber")?,
            max_camber_x: part.float("max_camber_x")?,
        }),
    };
    Ok(Report {
        max_deviation: part.float("max_deviation")?,
        rms_deviation: part.float("rms_deviation")?,
        section_max_deviation: part.floats_of("section_max_deviation", part.field("section_max_deviation")?)?,
        control_points: part.count("control_points")?,
        section_control_points: part.counts("section_control_points")?,
        section_interior_knots: part.counts("section_interior_knots")?,
        degree: part.count("degree")?,
        tolerance: part.opt_float("tolerance")?,
        tolerance_metric: ToleranceMetric::from_value(part.text_or("tolerance_metric", "max_deviation")?).map_err(|e| part.error(e.0))?,
        precision_floor: part.opt_float("precision_floor")?,
        fairness,
        shape,
        shape_measured,
    })
}

/// The result of a run; its degree is the run's spline degree (the `degree`
/// of format 1 is not read). Without knots (null: open uniform) its sections
/// get the open uniform ones, and without an RMS error (Python's runs that
/// did not measure it) the final error is it.
fn decode_fit_result(json: &Json, place: &str, control_points: Vec<Vec<Vec2>>, degree: usize) -> Result<FitResult> {
    let part = Part { json, place };
    let section_knots = match part.optional("section_knots") {
        // A section with no more control points than its degree has no open
        // uniform knots; it gets none, and `FitResult::check` refuses it
        // when the project is opened, naming the run by its number.
        None => control_points.iter().map(|p| bspline_varpro::open_uniform_knots(degree, p.len()).unwrap_or_default()).collect(),
        Some(v) => part.list_of("section_knots", v)?.iter().map(|k| part.floats_of("section_knots", k)).collect::<Result<_>>()?,
    };
    let final_error = part.float("final_error")?;
    Ok(FitResult {
        section_control_points: control_points,
        degree,
        final_error,
        num_iterations: part.count("num_iterations")?,
        num_evaluations: part.count("num_evaluations")?,
        elapsed_seconds: part.float("elapsed_seconds")?,
        converged: part.bool_or("converged", true)?,
        cancelled: part.bool_or("cancelled", false)?,
        section_knots,
        report: part.optional("report").map(|r| decode_report(r, place)).transpose()?,
        rms_error: part.opt_float("rms_error")?.unwrap_or(final_error),
        // Not kept by this format.
        message: String::new(),
    })
}

/// The loss history: three lists of one length, or the records of format 1.
fn decode_history(json: &Json, place: &str) -> Result<Vec<IterationRecord>> {
    let part = Part { json, place };
    let history = part.field("loss_history")?;
    if !matches!(history, Json::Object(_)) {
        return part
            .list_of("loss_history", history)?
            .iter()
            .map(|r| {
                let p = Part { json: r, place };
                Ok(IterationRecord { iteration: p.count("iter")?, error: p.float("error")?, elapsed_seconds: p.float_or("time", 0.0)? })
            })
            .collect();
    }
    let lists = Part { json: history, place };
    let iterations = lists.counts("iter")?;
    let errors = lists.floats_of("error", lists.field("error")?)?;
    let times = lists.floats_of("time", lists.field("time")?)?;
    if errors.len() != iterations.len() || times.len() != iterations.len() {
        return Err(part.error("its lists differ in length"));
    }
    Ok(iterations
        .into_iter()
        .zip(errors)
        .zip(times)
        .map(|((iteration, error), elapsed_seconds)| IterationRecord { iteration, error, elapsed_seconds })
        .collect())
}

/// A run; one of format 1 names no airfoil (`airfoil` is empty).
/// What the fit settings of a project written while fits could grow say of
/// it (`grow_control_points`), if they say it.
fn decode_grew(options: &Json, place: &str) -> Result<Option<bool>> {
    let part = Part { json: options, place };
    part.optional("grow_control_points").map(|_| part.bool_or("grow_control_points", false)).transpose()
}

/// A tolerance fit that grew started from the fewest control points,
/// whatever count was set: that is its start count now, as a search of
/// today has one. A project of format 1 that does not say grew its
/// tolerance fits (Python's default); a later one that does not say is of
/// today, and did not.
fn start_where_it_grew_from(config: &mut SplineConfig, options: &OptimizationConfig, grew: Option<bool>, major: u32) {
    if options.tolerance.is_some() && grew.unwrap_or(major == 1) {
        config.num_control_points = config.minimum_control_points();
    }
}

/// A run, with what the fit settings say of it (`grow_control_points`) and
/// the continuity it names that is none.
type RunRead = (OptimizationRun, Option<bool>, Option<String>);

/// A search, with what its settings say as a run's do.
type SearchRead = (ToleranceSearch, Option<bool>, Option<String>);

fn decode_run(json: &Json, place: &str, warnings: &mut Vec<String>) -> Result<RunRead> {
    let run = Part { json, place };
    let control_points = Part { json, place: &format!("{place} control points") }.sections("section_control_points")?;
    let (spline_config, unknown) = decode_spline_config_said(run.field("spline_config")?, &format!("{place} spline settings"))?;
    let (optimization_config, warning) = decode_optimization_config(run.field("optimization_config")?, &format!("{place} fit settings"))?;
    warnings.extend(warning);
    let grew = decode_grew(run.field("optimization_config")?, &format!("{place} fit settings"))?;
    let result = decode_fit_result(run.field("result")?, &format!("{place} result"), control_points, spline_config.degree)?;
    let loss_history = decode_history(json, &format!("{place} loss history"))?;
    let run = OptimizationRun {
        run_id: run.text("run_id")?.to_string(),
        number: run.count_or("number", 0)?,
        airfoil: run.text_or("airfoil", "")?.to_string(),
        timestamp: run.text("timestamp")?.to_string(),
        spline_config,
        optimization_config,
        result,
        loss_history,
        search: run.optional("search").map(|v| run.text_of("search", v).map(str::to_string)).transpose()?,
    };
    Ok((run, grew, unknown))
}

fn decode_search(json: &Json, place: &str, warnings: &mut Vec<String>) -> Result<SearchRead> {
    let s = Part { json, place };
    let (spline_config, unknown) = decode_spline_config_said(s.field("spline_config")?, &format!("{place} spline settings"))?;
    let (optimization_config, warning) = decode_optimization_config(s.field("optimization_config")?, &format!("{place} fit settings"))?;
    warnings.extend(warning);
    if optimization_config.tolerance.is_none() {
        return Err(s.error("the search has no tolerance"));
    }
    let grew = decode_grew(s.field("optimization_config")?, &format!("{place} fit settings"))?;
    let search = ToleranceSearch {
        search_id: s.text("search_id")?.to_string(),
        number: s.count_or("number", 0)?,
        airfoil: s.text_or("airfoil", "")?.to_string(),
        timestamp: s.text_or("timestamp", "")?.to_string(),
        spline_config,
        optimization_config,
        result_run: s.text("result_run")?.to_string(),
        control_points: s.count("control_points")?,
        max_deviation: s.float("max_deviation")?,
        met: s.bool_or("met", false)?,
        message: s.text_or("message", "")?.to_string(),
        fits: s.count_or("fits", 0)?,
        evaluations: s.count_or("evaluations", 0)?,
        elapsed_seconds: s.float_or("elapsed_seconds", 0.0)?,
        cancelled: s.bool_or("cancelled", false)?,
    };
    Ok((search, grew, unknown))
}

/// A project read from a file, with warnings about retired settings.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedProject {
    pub project: ProjectFile,
    pub warnings: Vec<String>,
}

/// Reads a project file. Errors name the part that is wrong.
pub fn load_project(path: &Path) -> Result<LoadedProject> {
    ProjectReader::new(read_project_text(path)?).read()
}

/// Reads the text of a project file.
pub fn parse_project(text: &str) -> Result<LoadedProject> {
    ProjectReader::new(text.to_string()).read()
}

/// The runs, searches or airfoils of a list of the file, decoded one after
/// the other. The first that cannot be decoded is the list's error; those
/// after it are not decoded.
struct Items<T> {
    noun: &'static str,
    decode: fn(&Json, &str, &mut Vec<String>) -> Result<T>,
    items: Vec<T>,
    failed: Option<Error>,
    warnings: Vec<String>,
}

impl<T> Items<T> {
    fn new(noun: &'static str, decode: fn(&Json, &str, &mut Vec<String>) -> Result<T>) -> Self {
        Items { noun, decode, items: Vec::new(), failed: None, warnings: Vec::new() }
    }

    /// Decodes the list's next item; the item when it could be.
    fn add(&mut self, json: &Json) -> Option<&T> {
        if self.failed.is_some() {
            return None;
        }
        let place = format!("{} {}", self.noun, self.items.len() + 1);
        match (self.decode)(json, &place, &mut self.warnings) {
            Ok(item) => {
                self.items.push(item);
                self.items.last()
            }
            Err(e) => {
                self.failed = Some(e);
                None
            }
        }
    }

    fn all(mut self, list: &[Json]) -> Self {
        for json in list {
            self.add(json);
        }
        self
    }

    fn done(self, warnings: &mut Vec<String>) -> Result<Vec<T>> {
        warnings.extend(self.warnings);
        self.failed.map_or(Ok(self.items), Err)
    }
}

fn runs_of_list() -> Items<RunRead> {
    Items::new("Run", decode_run)
}

fn searches_of_list() -> Items<SearchRead> {
    Items::new("Search", decode_search)
}

fn airfoils_of_list() -> Items<ProjectAirfoil> {
    Items::new("Airfoil", |json, place, _| {
        let id = Part { json, place }.text("airfoil_id")?.to_string();
        Ok(ProjectAirfoil { id, data: decode_airfoil(json, place)? })
    })
}

/// The lists of a project file that are read an item at a time.
#[derive(Clone, Copy, PartialEq)]
enum List {
    Runs,
    Searches,
    Airfoils,
}

const LISTS: [(&str, List); 3] = [("optimization_runs", List::Runs), ("tolerance_searches", List::Searches), ("airfoils", List::Airfoils)];

/// Where a [`ProjectReader`] is in its text.
#[derive(Clone, Copy)]
enum At {
    /// Before the file's opening brace.
    Start,
    /// Before a member of the file (its first one, or one after a comma) or
    /// the closing brace.
    Member { first: bool },
    /// Before an item of a list or its closing bracket.
    Item { list: List, first: bool },
    /// After the closing brace.
    End,
    Done,
}

/// The index after the white space from `i` on.
pub(super) fn skip_space(bytes: &[u8], i: usize) -> usize {
    i + bytes[i.min(bytes.len())..].iter().take_while(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r')).count()
}

/// The end of the JSON value that begins at `start`: of a string, of an
/// object or list (its matching bracket) or of a number or word. None when
/// the text ends before it. What the value holds is not looked at.
pub(super) fn value_end(bytes: &[u8], start: usize) -> Option<usize> {
    // From the opening quote to after the closing one.
    let string_end = |mut i: usize| -> Option<usize> {
        i += 1;
        loop {
            match *bytes.get(i)? {
                b'"' => return Some(i + 1),
                b'\\' => i += 2,
                _ => i += 1,
            }
        }
    };
    match *bytes.get(start)? {
        b'"' => string_end(start),
        b'{' | b'[' => {
            let (mut i, mut depth) = (start, 0usize);
            loop {
                match *bytes.get(i)? {
                    b'"' => {
                        i = string_end(i)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(i + 1);
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
        }
        _ => {
            let length = bytes[start..].iter().take_while(|b| !matches!(b, b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r')).count();
            (length > 0).then_some(start + length)
        }
    }
}

/// Reads the text of a project file in steps, so that a window can show
/// how far the reading is and can give it up. A step ([`Self::advance`])
/// reads one run, search or airfoil of the file's lists, or another member
/// of the file whole; [`Self::finish`] then makes the project of them, or
/// says what is wrong with the file. What is wrong does not depend on the
/// steps: a text that is not the JSON object the steps take it for is read
/// whole by `finish`, and an item that cannot be decoded is its list's
/// error only there.
pub struct ProjectReader {
    text: String,
    pos: usize,
    at: At,
    /// The members read whole: all but the lists of runs, searches and
    /// airfoils.
    members: Vec<(String, Json)>,
    runs: Option<Items<RunRead>>,
    searches: Option<Items<SearchRead>>,
    airfoils: Option<Items<ProjectAirfoil>>,
    /// The text is not what the steps take it for.
    whole: bool,
    check: Option<fn(&AirfoilData) -> Result<()>>,
    /// The first airfoil's error from `check`.
    unfit: Option<Error>,
    /// Sent here by the dispatch of format 3 ([`super::v3::open`]), which
    /// reads a file that begins with a format_version of major 3 itself:
    /// one of major 3 found here did not come first.
    dispatched: bool,
    /// Read for the import into the project of format 3
    /// ([`super::import`]), which keeps the settings as they were set and
    /// repairs the links between runs and searches itself, saying so.
    importing: bool,
}

impl ProjectReader {
    pub fn new(text: String) -> Self {
        ProjectReader {
            text,
            pos: 0,
            at: At::Start,
            members: Vec::new(),
            runs: None,
            searches: None,
            airfoils: None,
            whole: false,
            check: None,
            unfit: None,
            dispatched: false,
            importing: false,
        }
    }

    /// The reader of a file the dispatch of format 3 sent here, as not of
    /// that format.
    pub(super) fn dispatched(mut self) -> Self {
        self.dispatched = true;
        self
    }

    /// The reader of a file to be imported into the project of format 3:
    /// its runs keep the continuity that was set, not the one fitted (which
    /// format 3 derives from each run's cut), and the searches no run names
    /// and the runs naming a search the file does not hold are left as the
    /// file has them, for the import to leave out and to unlink with a
    /// warning. A continuity of no known name, read as G1 as always, is
    /// said in a warning.
    pub(super) fn importing(mut self) -> Self {
        self.importing = true;
        self
    }

    /// Also checks every airfoil of the project, as it is read: the first
    /// airfoil's error is [`Self::finish`]'s when the file itself is right.
    pub fn checking(mut self, check: fn(&AirfoilData) -> Result<()>) -> Self {
        self.check = Some(check);
        self
    }

    /// The share of the text that is read, 0 to 1.
    pub fn progress(&self) -> f32 {
        if self.text.is_empty() {
            1.0
        } else {
            (self.pos as f64 / self.text.len() as f64) as f32
        }
    }

    /// Reads on by one step; false when the text is read.
    pub fn advance(&mut self) -> bool {
        if self.step().is_none() {
            self.whole = true;
            self.at = At::Done;
        }
        if matches!(self.at, At::Done) {
            self.pos = self.text.len();
            return false;
        }
        true
    }

    /// Reads the whole text and makes the project of it.
    pub fn read(mut self) -> Result<LoadedProject> {
        while self.advance() {}
        self.finish()
    }

    /// One step; None where the text is not what a JSON object's is.
    fn step(&mut self) -> Option<()> {
        let bytes = self.text.as_bytes();
        let is = |i: usize, byte: u8| (bytes.get(i) == Some(&byte)).then_some(());
        match self.at {
            At::Start => {
                let i = skip_space(bytes, self.pos);
                is(i, b'{')?;
                self.pos = i + 1;
                self.at = At::Member { first: true };
            }
            At::Member { first } => {
                let mut i = skip_space(bytes, self.pos);
                if is(i, b'}').is_some() {
                    self.pos = i + 1;
                    self.at = At::End;
                    return Some(());
                }
                if !first {
                    is(i, b',')?;
                    i = skip_space(bytes, i + 1);
                }
                is(i, b'"')?;
                let end = value_end(bytes, i)?;
                let key: String = serde_json::from_str(&self.text[i..end]).ok()?;
                let colon = skip_space(bytes, end);
                is(colon, b':')?;
                let start = skip_space(bytes, colon + 1);
                // A member named again takes the place of the earlier one.
                self.members.retain(|(k, _)| *k != key);
                let list = LISTS.iter().find(|(name, _)| *name == key).map(|(_, list)| *list);
                match list {
                    Some(List::Runs) => self.runs = None,
                    Some(List::Searches) => self.searches = None,
                    Some(List::Airfoils) => self.airfoils = None,
                    None => {}
                }
                match list.filter(|_| is(start, b'[').is_some()) {
                    Some(list) => {
                        match list {
                            List::Runs => self.runs = Some(runs_of_list()),
                            List::Searches => self.searches = Some(searches_of_list()),
                            List::Airfoils => self.airfoils = Some(airfoils_of_list()),
                        }
                        self.pos = start + 1;
                        self.at = At::Item { list, first: true };
                    }
                    None => {
                        let end = value_end(bytes, start)?;
                        let json = Json::parse(&self.text[start..end]).ok()?;
                        self.members.push((key, json));
                        self.pos = end;
                        self.at = At::Member { first: false };
                    }
                }
            }
            At::Item { list, first } => {
                let mut i = skip_space(bytes, self.pos);
                if is(i, b']').is_some() {
                    self.pos = i + 1;
                    self.at = At::Member { first: false };
                    return Some(());
                }
                if !first {
                    is(i, b',')?;
                    i = skip_space(bytes, i + 1);
                }
                let end = value_end(bytes, i)?;
                let json = Json::parse(&self.text[i..end]).ok()?;
                match list {
                    List::Runs => {
                        self.runs.as_mut()?.add(&json);
                    }
                    List::Searches => {
                        self.searches.as_mut()?.add(&json);
                    }
                    List::Airfoils => {
                        let airfoil = self.airfoils.as_mut()?.add(&json);
                        if let (Some(a), Some(check), true) = (airfoil, self.check, self.unfit.is_none()) {
                            self.unfit = check(&a.data).err();
                        }
                    }
                }
                self.pos = end;
                self.at = At::Item { list, first: false };
            }
            At::End => {
                (skip_space(bytes, self.pos) == bytes.len()).then_some(())?;
                self.at = At::Done;
            }
            At::Done => {}
        }
        Some(())
    }

    /// The project of the text read. Errors name the part that is wrong.
    pub fn finish(mut self) -> Result<LoadedProject> {
        while self.advance() {}
        let ProjectReader { text, members, runs, searches, airfoils, whole, check, unfit, dispatched, importing, .. } = self;
        // The lists were read in steps, or are in the text read whole.
        let (json, runs, searches, airfoils, unfit) = if whole {
            let json = Json::parse(&text).map_err(|e| Error::new(format!("The file is not a project file: {e}.")))?;
            (json, None, None, None, None)
        } else {
            (Json::Object(members), runs, searches, airfoils, unfit)
        };
        drop(text);
        if !matches!(json, Json::Object(_)) {
            bail!("The file is not a project file: it holds no project.");
        }
        let version = match json.get("format_version") {
            // Only the first files, written by the Python app, had no version: a file without
            // one is of format 1.0.0, and gets that format's migrations.
            None => "1.0.0".to_string(),
            Some(Json::Str(s)) => s.clone(),
            Some(other) => other.to_text(),
        };
        let major: u32 = version
            .split('.')
            .next()
            .and_then(|m| m.trim().parse().ok())
            .ok_or_else(|| Error::new(format!("Project file version {} is not valid.", bspline_varpro::numfmt::quoted(&version))))?;
        if major > 2 {
            if major == 3 && dispatched {
                bail!("A project of format 3 must begin with its format_version.");
            }
            bail!("Project file version {version} is not supported. Please update the application.");
        }
        let minor: u32 = version.split('.').nth(1).and_then(|m| m.trim().parse().ok()).unwrap_or(0);
        let mut warnings = Vec::new();
        let root = Part { json: &json, place: "Run list" };
        let runs = match (runs, root.optional("optimization_runs")) {
            (Some(read), _) => Some(read),
            (None, Some(v)) => Some(runs_of_list().all(root.list_of("optimization_runs", v)?)),
            (None, None) => None,
        };
        let mut unknown: Vec<(usize, String)> = vec![];
        let mut runs: Vec<OptimizationRun> = runs
            .map_or(Ok(vec![]), |r| r.done(&mut warnings))?
            .into_iter()
            .enumerate()
            .map(|(i, (mut run, grew, named))| {
                start_where_it_grew_from(&mut run.spline_config, &run.optimization_config, grew, major);
                unknown.extend(named.map(|n| (i, n)));
                run
            })
            .collect();
        number_runs(&mut runs, 0);
        // A continuity that is none was always read as G1; the import says
        // so, by the number the file gives the run.
        if importing {
            for (i, named) in unknown.drain(..) {
                warnings.push(format!("Run {}: continuity '{named}' is unknown; it is now G1.", runs[i].number));
            }
        }
        if major == 1 && minor < 1 {
            for run in runs.iter_mut().filter(|r| r.optimization_config.tolerance.is_some()) {
                run.optimization_config.smoothing_weight = OLD_TOLERANCE_SMOOTHING;
            }
        }
        let empty = Json::Object(vec![]);
        let m = Part { json: json.get("metadata").unwrap_or(&empty), place: "Metadata" };
        let metadata = ProjectMetadata {
            format_version: version.clone(),
            created: m.text_or("created", "")?.to_string(),
            modified: m.text_or("modified", "")?.to_string(),
            app_version: m.text_or("app_version", "")?.to_string(),
            platform: m.text_or("platform", "")?.to_string(),
        };
        let searches = match (searches, root.optional("tolerance_searches")) {
            (Some(read), _) => Some(read),
            (None, Some(v)) => Some(searches_of_list().all(root.list_of("tolerance_searches", v)?)),
            (None, None) => None,
        };
        let mut searches: Vec<ToleranceSearch> = searches
            .map_or(Ok(vec![]), |s| s.done(&mut warnings))?
            .into_iter()
            .enumerate()
            .map(|(k, (mut search, grew, named))| {
                start_where_it_grew_from(&mut search.spline_config, &search.optimization_config, grew, major);
                unknown.extend(named.map(|n| (k, n)));
                search
            })
            .collect();
        // A search keeps only runs it names; a run naming no search is a run
        // of its own. (The import does both itself, and says so.)
        if !importing {
            let named: HashSet<&str> = runs.iter().filter_map(|r| r.search.as_deref()).collect();
            searches.retain(|s| named.contains(s.search_id.as_str()));
        }
        if !importing {
            let kept: HashSet<&str> = searches.iter().map(|s| s.search_id.as_str()).collect();
            for run in &mut runs {
                if run.search.as_deref().is_some_and(|id| !kept.contains(id)) {
                    run.search = None;
                }
            }
        }
        number_searches(&mut searches);
        if importing {
            for (k, named) in unknown {
                warnings.push(format!("Search {}: continuity '{named}' is unknown; it is now G1.", searches[k].number));
            }
        }
        let airfoils = if major < 2 {
            // Format 1: one airfoil, which every run and search fitted.
            let id = new_id();
            runs.iter_mut().for_each(|r| r.airfoil = id.clone());
            searches.iter_mut().for_each(|s| s.airfoil = id.clone());
            vec![ProjectAirfoil { id, data: decode_airfoil(Part { json: &json, place: "Airfoil" }.field("airfoil")?, "Airfoil")? }]
        } else {
            let list = Part { json: &json, place: "Airfoil list" };
            let airfoils = match airfoils {
                Some(read) => read,
                None => airfoils_of_list().all(list.list("airfoils")?),
            };
            let airfoils: Vec<ProjectAirfoil> = airfoils.done(&mut warnings)?;
            let mut ids: HashSet<&str> = HashSet::new();
            if let Some(i) = airfoils.iter().position(|a| !ids.insert(a.id.as_str())) {
                bail!("Airfoil {}: another airfoil has its id.", i + 1);
            }
            if let Some(i) = runs.iter().position(|r| !ids.contains(r.airfoil.as_str())) {
                bail!("Run {}: its airfoil is not in the project.", i + 1);
            }
            // A search fitted the airfoil of its runs.
            let mut fitted: HashMap<&str, &str> = HashMap::new();
            for run in &runs {
                if let Some(search) = run.search.as_deref() {
                    fitted.entry(search).or_insert(run.airfoil.as_str());
                }
            }
            // (One without runs, which only the import keeps, keeps the
            // airfoil it names.)
            for s in &mut searches {
                if let Some(airfoil) = fitted.get(s.search_id.as_str()) {
                    s.airfoil = airfoil.to_string();
                }
            }
            airfoils
        };
        // The check of the airfoils, where the steps did not make it (the
        // text read whole, the one airfoil of format 1).
        if let Some(check) = check {
            let checked = !whole && major >= 2;
            let first = if checked { unfit } else { airfoils.iter().find_map(|a| check(&a.data).err()) };
            if let Some(e) = first {
                return Err(e);
            }
        }
        let mut project = ProjectFile { metadata, airfoils, runs, searches };
        if !importing {
            project.save_continuity_as_fitted();
        }
        Ok(LoadedProject { project, warnings })
    }
}

// A migration of the reader, kept with the others.
impl ProjectFile {
    /// Brings the runs and searches to the continuity they were fitted
    /// with: those of projects written before runs saved it. Nothing
    /// changes for one that has it.
    fn save_continuity_as_fitted(&mut self) {
        let junctions_of = |run: &OptimizationRun| run.result.section_control_points.len().saturating_sub(1);
        let runs: Vec<Option<SplineConfig>> = self
            .runs
            .iter()
            .map(|r| r.spline_config.split_at_corners.then(|| self.config_as_fitted(&r.airfoil, &r.spline_config, junctions_of(r))))
            .collect();
        // A search: of the fit it ended on.
        let searches: Vec<Option<SplineConfig>> = self
            .searches
            .iter()
            .map(|s| {
                let ended_on = self.runs.iter().find(|r| r.run_id == s.result_run)?;
                s.spline_config.split_at_corners.then(|| self.config_as_fitted(&s.airfoil, &s.spline_config, junctions_of(ended_on)))
            })
            .collect();
        for (run, config) in self.runs.iter_mut().zip(runs) {
            if let Some(config) = config {
                run.spline_config = config;
            }
        }
        for (search, config) in self.searches.iter_mut().zip(searches) {
            if let Some(config) = config {
                search.spline_config = config;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::tests::{larger_project, project, with_search};

    #[test]
    fn reports_keep_their_shape_keys_or_their_absence() {
        for (keys, shape) in [
            (false, None),
            (true, None),
            (true, Some(ShapeReport { max_thickness: 0.12, max_thickness_x: 0.3, max_camber: 0.02, max_camber_x: 0.4 })),
        ] {
            let mut p = project();
            p.runs[0].result.report = Some(Report {
                max_deviation: 1e-5,
                rms_deviation: 1e-6,
                section_max_deviation: vec![1e-5, 9e-6],
                control_points: 3,
                section_control_points: vec![2, 2],
                section_interior_knots: vec![0, 0],
                degree: 5,
                tolerance: None,
                tolerance_metric: ToleranceMetric::MaxDeviation,
                precision_floor: None,
                fairness: None,
                shape,
                shape_measured: keys,
            });
            let text = project_text(&p);
            // A report saved before the shape keys (Python passes it through).
            assert_eq!(text.contains("\"max_thickness\""), keys, "{keys} {shape:?}");
            let loaded = parse_project(&text).unwrap().project;
            assert_eq!(loaded.runs[0].result.report, p.runs[0].result.report);
        }
    }


    #[test]
    fn round_trip() {
        let mut p = project();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.asfproj");
        save_project(&mut p, &path).unwrap();
        let loaded = load_project(&path).unwrap();
        assert_eq!(loaded.project, p);
        assert!(loaded.warnings.is_empty());
    }

    #[test]
    fn retired_optimizer_and_infinity() {
        let text = project_text(&project()).replace("\"gn-varpro\"", "\"bfgs\"").replace("\"rms_error\": 1e-07", "\"rms_error\": Infinity");
        let loaded = parse_project(&text).unwrap();
        assert_eq!(loaded.project.runs[0].optimization_config.optimizer, OptimizerType::VarPro);
        assert_eq!(loaded.warnings, vec!["Optimizer 'bfgs' was retired; showing the run as VarPro LM."]);
        assert_eq!(loaded.project.runs[0].result.rms_error, f64::INFINITY);
    }

    #[test]
    fn non_finite_numbers_are_strings() {
        let mut p = project();
        p.runs[0].result.final_error = f64::NAN;
        p.runs[0].result.rms_error = f64::NEG_INFINITY;
        let text = project_text(&p);
        assert!(text.contains("\"final_error\": \"NaN\"") && text.contains("\"rms_error\": \"-Infinity\""));
        assert!(serde_json::from_str::<serde_json::Value>(&text).is_ok());
        let r = &parse_project(&text).unwrap().project.runs[0].result;
        assert!(r.final_error.is_nan() && r.rms_error == f64::NEG_INFINITY);
    }

    /// The project's text with `change` applied to its JSON.
    fn edited(change: impl Fn(&mut serde_json::Value)) -> String {
        let mut json: serde_json::Value = serde_json::from_str(&project_text(&project())).unwrap();
        change(&mut json);
        json.to_string()
    }

    /// The project as format 1 held it (one airfoil, which the runs do not
    /// name, with the copies it carried), with `change` applied.
    fn format_1(project: &ProjectFile, version: &str, change: impl Fn(&mut serde_json::Value)) -> String {
        let mut json: serde_json::Value = serde_json::from_str(&project_text(project)).unwrap();
        json["format_version"] = version.into();
        json["metadata"]["format_version"] = version.into();
        let mut airfoil = json["airfoils"][0].take();
        let map = json.as_object_mut().unwrap();
        map.remove("airfoils");
        if map["tolerance_searches"].as_array().unwrap().is_empty() {
            map.remove("tolerance_searches");
        }
        airfoil.as_object_mut().unwrap().remove("airfoil_id");
        airfoil["num_sections"] = 7.into();
        airfoil["sections"] = serde_json::json!([]);
        json["airfoil"] = airfoil;
        let unnamed = |list: &mut serde_json::Value| {
            for item in list.as_array_mut().into_iter().flatten() {
                item.as_object_mut().unwrap().remove("airfoil");
            }
        };
        unnamed(&mut json["optimization_runs"]);
        unnamed(&mut json["tolerance_searches"]);
        for run in json["optimization_runs"].as_array_mut().unwrap() {
            run["result"]["degree"] = 9.into();
            let h = run["loss_history"].take();
            let records: Vec<_> = (0..h["iter"].as_array().unwrap().len())
                .map(|i| serde_json::json!({"iter": h["iter"][i], "error": h["error"][i], "time": h["time"][i]}))
                .collect();
            run["loss_history"] = records.into();
        }
        change(&mut json);
        json.to_string()
    }

    #[test]
    fn format_1_is_read() {
        let p = project();
        let loaded = parse_project(&format_1(&p, "1.2.0", |_| {})).unwrap().project;
        // One airfoil, which every run names; the copies are not read.
        assert_eq!(loaded.airfoils.len(), 1);
        assert_eq!(loaded.airfoils[0].data, p.airfoils[0].data);
        assert_eq!(loaded.runs[0].airfoil, loaded.airfoils[0].id);
        assert_eq!(loaded.runs[0].result.degree, 5);
        assert_eq!(loaded.runs[0].loss_history, p.runs[0].loss_history);
        assert_eq!(loaded.metadata.format_version, "1.2.0");
        // Written in this format, and read back the same.
        let text = project_text(&loaded);
        assert!(text.starts_with("{\n  \"format_version\": \"2.0.0\""), "{text}");
        let json: serde_json::Value = serde_json::from_str(&text).unwrap();
        let keys = |v: &serde_json::Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>().join(" ");
        assert_eq!(keys(&json["airfoils"][0]), "airfoil_id name filename precision coordinates junction_indices");
        assert_eq!(keys(&json["metadata"]), "created modified app_version platform");
        assert!(json["optimization_runs"][0]["result"].get("degree").is_none());
        let again = parse_project(&text).unwrap().project;
        assert_eq!((&again.airfoils, &again.runs), (&loaded.airfoils, &loaded.runs));
        assert_eq!(parse_project(&format_1(&p, "1.2.0", |j| j["airfoil"] = serde_json::Value::Null)).unwrap_err().0, "Airfoil: it is not an object.");
    }

    #[test]
    fn junction_indices_split_the_coordinates() {
        let junctions = |v: serde_json::Value| parse_project(&edited(|j| j["airfoils"][0]["junction_indices"] = v.clone()));
        for bad in [serde_json::json!([0]), serde_json::json!([20]), serde_json::json!([5, 5]), serde_json::json!([8, 4])] {
            assert_eq!(junctions(bad.clone()).unwrap_err().0, "Airfoil 1: the junction indices do not split the coordinates.", "{bad}");
        }
        assert_eq!(junctions(serde_json::json!([3, 6])).unwrap().project.airfoils[0].data.sections.len(), 3);
    }

    /// A project holds several airfoils; every run and search names its own.
    #[test]
    fn several_airfoils_round_trip() {
        let mut p = project();
        let first = p.airfoils[0].id.clone();
        let other = AirfoilData::new(bspline_varpro::airfoil::Naca4::new("2412", true).unwrap().points(11), 2, "naca2412", "NACA 2412", 6).unwrap();
        let second = p.add_airfoil(other.clone());
        assert_ne!(first, second);
        // The same airfoil again, however it is split, is the one it holds.
        assert_eq!(p.add_airfoil(other.resplit(Split::from(1)).unwrap()), second);
        assert_eq!(p.airfoils.len(), 2);
        assert_eq!(p.airfoil(&second).unwrap().num_sections(), 2);
        let mut run = p.runs[0].clone();
        run.run_id = new_id();
        run.number = 0;
        run.airfoil = second.clone();
        p.runs.push(run);
        number_runs(&mut p.runs, 0);
        let loaded = parse_project(&project_text(&p)).unwrap().project;
        assert_eq!(loaded, p);
        assert_eq!(loaded.airfoil_runs(&second).map(|r| r.number).collect::<Vec<_>>(), vec![2]);
        assert_eq!(loaded.airfoil(&first).unwrap().name, "NACA 0012");
        // A run names an airfoil of the project; ids are the airfoils' own.
        let text = |change: &dyn Fn(&mut serde_json::Value)| {
            let mut json: serde_json::Value = serde_json::from_str(&project_text(&p)).unwrap();
            change(&mut json);
            parse_project(&json.to_string()).unwrap_err().0
        };
        assert_eq!(text(&|j| j["optimization_runs"][1]["airfoil"] = "gone".into()), "Run 2: its airfoil is not in the project.");
        assert_eq!(text(&|j| j["airfoils"][1]["airfoil_id"] = j["airfoils"][0]["airfoil_id"].clone()), "Airfoil 2: another airfoil has its id.");
        assert_eq!(text(&|j| { j["airfoils"][1].as_object_mut().unwrap().remove("airfoil_id"); }), "Airfoil 2: the 'airfoil_id' field is missing.");
    }

    #[test]
    fn the_loss_history_is_three_lists() {
        let text = project_text(&project());
        assert!(text.contains("\"loss_history\": {\n        \"iter\": [1],\n        \"error\": [0.5],\n        \"time\": [0.0]\n      }"), "{text}");
        let uneven = edited(|j| j["optimization_runs"][0]["loss_history"]["time"] = serde_json::json!([]));
        assert_eq!(parse_project(&uneven).unwrap_err().0, "Run 1 loss history: its lists differ in length.");
    }

    /// An airfoil cut at its corners says what every junction is, and
    /// settings that cut there say so; without corners both are written as
    /// before, and read as made without.
    #[test]
    fn corner_cuts_round_trip() {
        use crate::geometry::{Seam, Split};
        let config = SplineConfig { num_sections: 4, ..SplineConfig::default() };
        assert!(config.split_at_corners);
        // An airfoil cut at a corner behind its nose, as projects of before
        // keep theirs: it stays as it is kept.
        let cut = crate::geometry::tests::cut_at_every_corner(crate::geometry::tests::saratov(), Split::at_corners(4, 7), "saratov", "Saratov");
        assert_eq!(cut.seams[2], Seam { corner: true, layout: Some(2) });
        let mut p = project();
        p.airfoils[0].data = cut.clone();
        p.runs[0].spline_config = config.clone();
        let text = project_text(&p);
        let loaded = parse_project(&text).unwrap().project;
        assert_eq!((&loaded.airfoils[0].data, &loaded.runs[0].spline_config), (&cut, &config));
        assert_eq!(loaded.airfoils[0].data.split, Split::at_corners(4, 7));
        // Cut by the count alone, with settings that leave corners alone:
        // the junction indices and no other keys.
        let plain = SplineConfig { split_at_corners: false, ..config.clone() };
        p.airfoils[0].data = cut.resplit(plain.split()).unwrap();
        p.runs[0].spline_config = plain.clone();
        let text = project_text(&p);
        assert!(!text.contains("corner") && !text.contains("layout"), "{text}");
        let loaded = parse_project(&text).unwrap().project;
        assert_eq!((&loaded.airfoils[0].data, &loaded.runs[0].spline_config), (&p.airfoils[0].data, &plain));
        assert_eq!(loaded.airfoils[0].data.split, Split::from(4));
        // What the junctions are has to describe them.
        let json = |change: &dyn Fn(&mut serde_json::Value)| {
            let mut p = project();
            p.airfoils[0].data = cut.clone();
            let mut json: serde_json::Value = serde_json::from_str(&project_text(&p)).unwrap();
            change(&mut json["airfoils"][0]);
            parse_project(&json.to_string())
        };
        assert_eq!(json(&|_| {}).unwrap().project.airfoils[0].data, cut);
        let wrong: [&dyn Fn(&mut serde_json::Value); 5] = [
            &|a| a["corner_junctions"] = serde_json::json!([false, false]),
            &|a| a["layout_junctions"] = serde_json::json!([0, 1, 1]),
            &|a| a["layout_junctions"] = serde_json::json!([0, 1, 3]),
            &|a| a["layout_junctions"] = serde_json::json!([null, 0, 1]),
            &|a| a["layout_sections"] = 2.into(),
        ];
        for change in wrong {
            assert_eq!(json(change).unwrap_err().0, "Airfoil 1: the corner and layout junctions do not describe the junction indices.");
        }
        assert_eq!(json(&|a| a["corner_junctions"] = serde_json::json!([0, 0, 1])).unwrap_err().0, "Airfoil 1: 'corner_junctions' holds something other than true or false.");
    }

    #[test]
    fn errors_name_the_part() {
        let text = project_text(&project()).replace("\"degree\": 5,", "");
        assert_eq!(parse_project(&text).unwrap_err().0, "Run 1 spline settings: the 'degree' field is missing.");
        assert_eq!(parse_project("[1]").unwrap_err().0, "The file is not a project file: it holds no project.");
        let newer = project_text(&project()).replacen("\"2.0.0\"", "\"3.0.0\"", 1);
        assert_eq!(parse_project(&newer).unwrap_err().0, "Project file version 3.0.0 is not supported. Please update the application.");
    }

    #[test]
    fn older_tolerance_runs_were_fitted_with_old_smoothing() {
        let tolerance_run = |version: &str| {
            format_1(&project(), version, |j| {
                j["optimization_runs"][0]["optimization_config"]["tolerance"] = 1e-5.into();
                j["optimization_runs"][0]["optimization_config"]["smoothing_weight"] = 1e-3.into();
            })
        };
        let smoothing = |text: &str| parse_project(text).unwrap().project.runs[0].optimization_config.smoothing_weight;
        assert_eq!(smoothing(&tolerance_run("1.0.0")), OLD_TOLERANCE_SMOOTHING);
        assert_eq!(smoothing(&tolerance_run("1.1.0")), 1e-3);
        // A fixed-count run always used its own weight.
        let fixed = format_1(&project(), "1.0.0", |j| {
            j["optimization_runs"][0]["optimization_config"]["tolerance"] = serde_json::Value::Null;
            j["optimization_runs"][0]["optimization_config"]["smoothing_weight"] = 1e-3.into();
        });
        assert_eq!(smoothing(&fixed), 1e-3);
        // Saving writes the current format, so the weight is kept as loaded.
        let mut p = parse_project(&tolerance_run("1.0.0")).unwrap().project;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.asfproj");
        save_project(&mut p, &path).unwrap();
        let again = load_project(&path).unwrap().project;
        assert_eq!(again.metadata.format_version, FORMAT_VERSION);
        assert_eq!(again.runs[0].optimization_config.smoothing_weight, OLD_TOLERANCE_SMOOTHING);
    }


    #[test]
    fn version_less_files_are_format_1() {
        // The Python app's first files had no format_version anywhere.
        let versionless = format_1(&project(), "1.0.0", |j| {
            let map = j.as_object_mut().unwrap();
            map.remove("format_version");
            map["metadata"].as_object_mut().unwrap().remove("format_version");
            j["optimization_runs"][0]["optimization_config"]["tolerance"] = 1e-5.into();
            j["optimization_runs"][0]["optimization_config"]["smoothing_weight"] = 1e-3.into();
        });
        assert!(!versionless.contains("format_version"));
        let loaded = parse_project(&versionless).unwrap().project;
        assert_eq!(loaded.metadata.format_version, "1.0.0");
        // So it gets format 1.0's migrations: its tolerance fit used the old smoothing, and
        // grew from the fewest control points.
        let run = &loaded.runs[0];
        assert_eq!(run.optimization_config.smoothing_weight, OLD_TOLERANCE_SMOOTHING);
        assert_eq!(run.spline_config.num_control_points, run.spline_config.minimum_control_points());
    }

    #[test]
    fn searches_and_their_runs_round_trip() {
        let p = with_search(project());
        let text = project_text(&p);
        assert!(text.contains("\"tolerance_metric\": \"rms_deviation\""));
        let loaded = parse_project(&text).unwrap();
        assert_eq!(loaded.project, p);
        assert_eq!(p.search_runs("s1").count(), 1);
        // A search without runs is dropped; a run naming a missing search
        // is a run of its own.
        let text = edited(|j| j["optimization_runs"][0]["search"] = "gone".into());
        let lone = parse_project(&text).unwrap().project;
        assert!(lone.runs[0].search.is_none() && lone.searches.is_empty());
        // Format 1 held the searches of its one airfoil.
        let old = parse_project(&format_1(&p, "1.2.0", |_| {})).unwrap().project;
        assert_eq!(old.searches[0].airfoil, old.airfoils[0].id);
        assert_eq!(old.runs.iter().filter(|r| r.airfoil == old.airfoils[0].id).count(), 2);
    }


    /// A run saves the continuity it was fitted with: G0 where its airfoil
    /// has a sharp nose. Runs of projects written before, which saved their
    /// settings, are brought to it when they are read.
    #[test]
    fn runs_have_the_continuity_they_were_fitted_with() {
        use crate::geometry::tests::{cut_at_every_corner, cut_nose, saratov, wedge};
        let settings = SplineConfig::default();
        assert!(settings.split_at_corners && settings.continuity == ContinuityMode::G3);
        let section = |n: usize| vec![vec![Vec2::new(1.0, 0.0), Vec2::new(0.1, 0.06)]; n];
        // (the airfoil as the project keeps it, the sections of its run)
        let kept = [
            ("sharp", AirfoilData::new(wedge(0.005, None), settings.split(), "sharp", "", 5).unwrap(), 2),
            ("round", AirfoilData::new(bspline_varpro::airfoil::Naca4::new("2412", true).unwrap().points(81), settings.split(), "round", "", 5).unwrap(), 2),
            // Of before: a ridge behind a round nose, a nose cut off straight.
            ("ridge", cut_at_every_corner(saratov(), settings.split(), "ridge", ""), 3),
            ("blunt", cut_at_every_corner(cut_nose(), settings.split(), "blunt", ""), 3),
        ];
        let mut p = ProjectFile::default();
        for (_, airfoil, sections) in &kept {
            let id = p.add_airfoil(airfoil.clone());
            let mut run = project().runs[0].clone();
            (run.run_id, run.number, run.airfoil) = (new_id(), 0, id);
            run.spline_config = settings.clone();
            run.result.section_control_points = section(*sections);
            run.result.section_knots = vec![vec![0.0, 0.0, 1.0, 1.0]; *sections];
            run.result.degree = 1;
            p.runs.push(run);
        }
        number_runs(&mut p.runs, 0);
        let fitted = |p: &ProjectFile| -> Vec<(String, Vec<String>)> {
            p.runs.iter().map(|r| (r.spline_config.continuity_label(), p.junction_continuity(r))).collect()
        };
        let specs = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        // As written before: every run with its settings, G3.
        assert_eq!(fitted(&p).iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["G3", "G3", "G3", "G3"]);
        let read = parse_project(&project_text(&p)).unwrap().project;
        assert_eq!(
            fitted(&read),
            [
                ("G0".to_string(), specs(&["G0"])),
                ("G3".to_string(), specs(&["G3"])),
                // A corner beside the layout's junction has no place in the
                // settings; the curve has it.
                ("G3".to_string(), specs(&["G3", "G0"])),
                ("G0".to_string(), specs(&["G0", "G0"])),
            ]
        );
        assert!(read.runs.iter().all(|r| r.spline_config.split_at_corners && r.spline_config.junction_continuity.is_empty()));
        assert_eq!(read.airfoils, p.airfoils);
        // Read again, nothing changes; and a new fit of these settings
        // saves the same.
        let again = parse_project(&project_text(&read)).unwrap().project;
        assert_eq!(again, read);
        for (run, saved) in p.runs.iter().zip(&read.runs) {
            let junctions = run.result.section_control_points.len() - 1;
            assert_eq!(read.config_as_fitted(&run.airfoil, &settings, junctions), saved.spline_config);
            assert_eq!(read.config_as_fitted(&run.airfoil, &saved.spline_config, junctions), saved.spline_config);
        }
    }

    /// Fits do not grow any more. A tolerance fit of a project written
    /// while they could, that grew, started from the fewest control points:
    /// that is its start count now.
    #[test]
    fn a_fit_that_grew_started_from_the_fewest() {
        let p = with_search(project());
        let set = p.searches[0].spline_config.num_control_points;
        let fewest = p.searches[0].spline_config.minimum_control_points();
        assert!(fewest < set, "{fewest} {set}");
        let text = project_text(&p);
        assert!(!text.contains("grow_control_points"), "not written any more");
        let counts = |text: &str| {
            let read = parse_project(text).unwrap().project;
            (read.searches[0].spline_config.num_control_points, read.runs.iter().map(|r| r.spline_config.num_control_points).collect::<Vec<_>>())
        };
        // Of today: the counts as they are saved.
        assert_eq!(counts(&text), (set, vec![set, set]));
        // Written while fits could grow: the search that says it grew
        // started from the fewest; its fits and other runs have their count.
        let said = |grew: bool| {
            let mut json: serde_json::Value = serde_json::from_str(&text).unwrap();
            for list in ["optimization_runs", "tolerance_searches"] {
                for item in json[list].as_array_mut().unwrap() {
                    item["optimization_config"]["grow_control_points"] = grew.into();
                }
            }
            json.to_string()
        };
        assert_eq!(counts(&said(true)), (fewest, vec![set, set]));
        assert_eq!(counts(&said(false)), (set, vec![set, set]));
        // Format 1 did not have to say: a tolerance run of Python's grew.
        let old = |version: &str| format_1(&p, version, |j| j["optimization_runs"][0]["optimization_config"]["tolerance"] = 1e-4.into());
        assert_eq!(counts(&old("1.0.0")).1, [fewest, set]);
        assert_eq!(counts(&old("1.2.0")).1, [fewest, set]);
    }

    /// Bezier settings are kept: of a run and of a search, in a key written
    /// only for them.
    #[test]
    fn bezier_settings_round_trip() {
        let mut p = with_search(project());
        let plain = project_text(&p);
        assert!(!plain.contains("bezier"));
        let bezier = SplineConfig { degree: 8, num_control_points: 9, bezier: true, ..SplineConfig::default() };
        p.runs[1].spline_config = bezier.clone();
        p.searches[0].spline_config = bezier.clone();
        let text = project_text(&p);
        assert_eq!(text.matches("\"bezier\": true").count(), 2, "{text}");
        let read = parse_project(&text).unwrap().project;
        assert_eq!((&read.runs[0].spline_config, &read.runs[1].spline_config, &read.searches[0].spline_config), (&p.runs[0].spline_config, &bezier, &bezier));
        // A count that is not the degree's is no Bezier curve.
        let wrong = text.replacen("\"num_control_points\": 9", "\"num_control_points\": 12", 1);
        let said = parse_project(&wrong).unwrap_err().0;
        assert!(said.ends_with("A Bezier curve of degree 8 has 9 control points, got 12."), "{said}");
    }

    /// The project of `text` read whole, not in steps.
    fn whole(text: &str, check: Option<fn(&AirfoilData) -> Result<()>>) -> Result<LoadedProject> {
        let mut reader = ProjectReader::new(text.to_string());
        reader.check = check;
        reader.whole = true;
        reader.at = At::Done;
        reader.finish()
    }

    /// What reading gave, with the ids format 1 has made for its airfoil left out.
    fn outcome(read: Result<LoadedProject>) -> std::result::Result<LoadedProject, String> {
        let mut loaded = read.map_err(|e| e.0)?;
        let p = &mut loaded.project;
        if p.metadata.format_version.starts_with("1.") {
            p.airfoils.iter_mut().for_each(|a| a.id.clear());
            p.runs.iter_mut().for_each(|r| r.airfoil.clear());
            p.searches.iter_mut().for_each(|s| s.airfoil.clear());
        }
        Ok(loaded)
    }


    /// Reading in steps gives what reading the text whole gives, the
    /// project or the error, whatever is wrong with the text.
    #[test]
    fn reading_in_steps_reads_what_reading_whole_does() {
        fn not_2412(a: &AirfoilData) -> Result<()> {
            if a.filename == "naca2412" {
                bail!("{} does not split.", a.filename);
            }
            Ok(())
        }
        // Compared as text: a NaN read is not equal to itself.
        let same = |text: &str| {
            let said = |read: Result<LoadedProject>| format!("{:?}", outcome(read));
            let (steps, all) = (said(parse_project(text)), said(whole(text, None)));
            assert!(steps == all, "in steps: {steps:.300}
whole: {all:.300}
of: {text}");
            let (steps, all) = (said(ProjectReader::new(text.to_string()).checking(not_2412).read()), said(whole(text, Some(not_2412))));
            assert!(steps == all, "checked in steps: {steps:.300}
whole: {all:.300}
of: {text}");
        };
        let p = larger_project();
        let pretty = project_text(&p);
        // Its members in another order (sorted), on one line.
        let compact = serde_json::from_str::<serde_json::Value>(&pretty).unwrap().to_string();
        let old = format_1(&p, "1.2.0", |_| {});
        assert_eq!(parse_project(&pretty).unwrap().project, p);
        assert_eq!(parse_project(&compact).unwrap().project, p);
        for (text, every) in [(&pretty, 7), (&compact, 2), (&old, 5)] {
            same(text);
            assert!(outcome(parse_project(text)).is_ok());
            // Cut off anywhere; a character left out or another in its place.
            for i in (0..text.len()).step_by(every) {
                same(&text[..i]);
                same(&format!("{}{}", &text[..i], &text[i + 1..]));
            }
            for (k, i) in (0..text.len()).step_by(every).enumerate() {
                let other = ["\"", ",", "]", "[", "{", "}", ":", " ", "N", "\\", "1"][k % 11];
                same(&format!("{}{other}{}", &text[..i], &text[i + 1..]));
            }
        }
        // Members named twice, lists that are none, what is not a project.
        let edit = |change: &dyn Fn(&mut String)| {
            let mut text = compact.clone();
            change(&mut text);
            text
        };
        let before_end = |text: &mut String, member: &str| text.insert_str(text.len() - 1, member);
        let run = &compact[compact.find("\"optimization_runs\":[").unwrap() + 21..];
        let run = &run[..value_end(run.as_bytes(), 0).unwrap()];
        for text in [
            edit(&|t| before_end(t, ",\"optimization_runs\":[]")),
            edit(&|t| before_end(t, ",\"optimization_runs\":null")),
            edit(&|t| before_end(t, ",\"optimization_runs\":{}")),
            edit(&|t| before_end(t, &format!(",\"optimization_runs\":[{run}]"))),
            edit(&|t| before_end(t, ",\"airfoils\":[]")),
            edit(&|t| before_end(t, ",\"airfoils\":7")),
            edit(&|t| before_end(t, ",\"tolerance_searches\":null")),
            edit(&|t| before_end(t, ",\"tolerance_searches\":[{}]")),
            edit(&|t| before_end(t, ",\"format_version\":\"3.0.0\"")),
            edit(&|t| before_end(t, ",\"format_version\":\"1.0.0\"")),
            edit(&|t| before_end(t, ",\"format_version\":\"1.0.0\",\"airfoil\":{}")),
            edit(&|t| before_end(t, ",\"more\":[1,{\"a\":\"]\\\"}\"}]")),
            edit(&|t| before_end(t, ",\"more\":[1,]")),
            edit(&|t| before_end(t, ",")),
            edit(&|t| t.push_str(" x")),
            edit(&|t| t.push_str(" \n")),
            edit(&|t| t.insert_str(0, " \r\n\t")),
            edit(&|t| *t = t.replace("\"optimization_runs\":[", "\"optimization_runs\":[,")),
            edit(&|t| *t = t.replace("\"optimization_runs\":[", "\"optimization_runs\":[{},")),
            edit(&|t| *t = t.replace("\"airfoils\":[", "\"airfoils\":[7,")),
            edit(&|t| *t = t.replace("\"final_error\":1.5e-7", "\"final_error\":NaN")),
            edit(&|t| *t = t.replace("\"final_error\":1.5e-7", "\"final_error\":-Infinity")),
            edit(&|t| *t = t.replace("NACA 2412", "N\u{e4}CA \\\" \\\\")),
            "[1]".to_string(),
            "{}".to_string(),
            "{ }".to_string(),
            "\"project\"".to_string(),
            "NaN".to_string(),
            String::new(),
        ] {
            same(&text);
        }
        // The first airfoil that does not pass the check is the error, after
        // those of the file itself.
        let check = |text: &str| ProjectReader::new(text.to_string()).checking(not_2412).read().map_err(|e| e.0);
        assert_eq!(check(&pretty).unwrap_err(), "naca2412 does not split.");
        let gone = pretty.replace("\"airfoil\": \"", "\"airfoil\": \"gone");
        assert_eq!(check(&gone).unwrap_err(), "Run 1: its airfoil is not in the project.");
        let one = project();
        assert_eq!(check(&project_text(&one)).unwrap().project, one);
    }

    /// A step reads an item of a list; the share read grows to the whole.
    #[test]
    fn a_step_reads_an_item() {
        let p = larger_project();
        let text = project_text(&p);
        let mut reader = ProjectReader::new(text.clone());
        assert_eq!(reader.progress(), 0.0);
        let (mut steps, mut last) = (0, 0.0);
        while reader.advance() {
            steps += 1;
            assert!(reader.progress() > last, "{steps}");
            last = reader.progress();
        }
        assert_eq!(reader.progress(), 1.0);
        // The braces, format version and metadata; each list's bracket and items.
        assert_eq!(steps, 2 + 2 + (1 + 2 + 1) + (1 + 3 + 1) + (1 + 1 + 1));
        assert_eq!(reader.finish().unwrap().project, p);
        // A text that is no project is read whole at the end.
        let mut reader = ProjectReader::new("[1, 2]".into());
        assert!(!reader.advance());
        assert_eq!(reader.progress(), 1.0);
        assert_eq!(reader.finish().unwrap_err().0, "The file is not a project file: it holds no project.");
    }

    /// An airfoil without points is what is wrong with its file, said as
    /// that: it did not get as far as its sections.
    #[test]
    fn an_airfoil_without_points_is_an_error() {
        for points in ["[]", "[[1.0, 0.0]]"] {
            let mut json: serde_json::Value = serde_json::from_str(&project_text(&project())).unwrap();
            let airfoil = &mut json["airfoils"][0];
            airfoil["coordinates"] = serde_json::from_str(points).unwrap();
            airfoil["junction_indices"] = serde_json::json!([]);
            let said = parse_project(&json.to_string()).unwrap_err().0;
            assert_eq!(said, "Airfoil 1: 'coordinates' holds fewer than two points.", "{points}");
        }
    }

    /// The steps of the writer write the text the file has as one JSON
    /// object, an item of a list a step; the share written grows to the
    /// whole, and the text is of the project as it was at the start.
    #[test]
    fn a_step_writes_an_item() {
        let whole = |p: &ProjectFile| {
            let m = &p.metadata;
            let airfoils = Json::Array(p.airfoils.iter().map(encode_project_airfoil).collect());
            obj(vec![
                ("format_version", string(FORMAT_VERSION)),
                (
                    "metadata",
                    obj(vec![
                        ("created", string(&m.created)),
                        ("modified", string(&m.modified)),
                        ("app_version", string(&m.app_version)),
                        ("platform", string(&m.platform)),
                    ]),
                ),
                ("airfoils", airfoils),
                ("optimization_runs", Json::Array(p.runs.iter().map(encode_run).collect())),
                ("tolerance_searches", Json::Array(p.searches.iter().map(encode_search).collect())),
            ])
            .to_text()
        };
        let mut without_lists = larger_project();
        without_lists.airfoils.clear();
        without_lists.runs.clear();
        without_lists.searches.clear();
        let mut without_searches = larger_project();
        without_searches.runs.iter_mut().for_each(|r| r.search = None);
        without_searches.searches.clear();
        for p in [project(), larger_project(), without_searches, without_lists] {
            assert_eq!(project_text(&p), whole(&p));
        }

        let mut p = larger_project();
        p.metadata.modified = "then".into();
        let mut writer = ProjectWriter::new(&mut p);
        assert_ne!(p.metadata.modified, "then", "saved now");
        let saved = p.clone();
        // What happens to the project meanwhile is not in the text.
        p.runs.clear();
        assert_eq!(writer.progress(), 0.0);
        let (mut steps, mut last) = (0, 0.0);
        while writer.advance() {
            steps += 1;
            assert!(writer.progress() >= last && writer.progress() < 1.0, "{steps}");
            // Past the head, every step writes an item.
            assert!(steps == 1 || writer.progress() > last, "{steps}");
            last = writer.progress();
        }
        // The head, then two airfoils, three runs and a search; the last
        // step, the search, ends the text.
        assert_eq!(steps, 1 + 2 + 3);
        assert_eq!(writer.progress(), 1.0);
        let text = writer.finish();
        assert_eq!(text, whole(&saved));
        assert_eq!(parse_project(&text).unwrap().project, saved);
        // All at once, and without items.
        assert_eq!(ProjectWriter::new(&mut p).finish(), whole(&p));
        let mut empty = ProjectFile::default();
        let mut writer = ProjectWriter::new(&mut empty);
        assert_eq!(writer.progress(), 1.0);
        while writer.advance() {}
        assert_eq!(writer.finish(), whole(&empty));
    }

    /// Python's layout, with a list of plain values on one line.
    #[test]
    fn layout() {
        let point = || Json::Array(vec![Json::Float(1e-7), Json::Int(2)]);
        let text = Json::Object(vec![
            ("a".into(), point()),
            ("b".into(), Json::Array(vec![])),
            ("c".into(), Json::Array(vec![point(), point()])),
            ("d".into(), Json::Array(vec![Json::Str("G3".into()), Json::Null, Json::Bool(true), Json::Float(f64::INFINITY)])),
        ])
        .to_text();
        assert_eq!(
            text,
            "{\n  \"a\": [1e-07, 2],\n  \"b\": [],\n  \"c\": [\n    [1e-07, 2],\n    [1e-07, 2]\n  ],\n  \"d\": [\"G3\", null, true, \"Infinity\"]\n}"
        );
    }
}
